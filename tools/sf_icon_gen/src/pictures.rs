//! The build pictures (WP11.17h, `docs/pipeline/hud_pictures.md`): each priced role's own model,
//! drawn offscreen by the engine's renderer and finished by a post step in integer arithmetic.
//!
//! The GPU part ([`draw`]) loads the model with the engine's loader, places its parts as the game
//! does at rest, points a fixed three-quarter orthographic camera at it, lights it with the recipe's
//! preset of `light_look.ron`, and draws it four times: on a black and on a white background (the
//! pixels that are equal in both are the model's, so the background comes out transparent without
//! any alpha in the pipeline) and with a white and a black team colour (where those differ is the
//! team area, the mask). The post step ([`finish`]) has no GPU and no floats: it crops to the
//! model, filters it down into the picture with the recipe's fill, keeps `saturation_pct` of the
//! saturation, adds the soft ground shadow and the one-pixel dark rim; [`stage`] lays that on its ground,
//! in its light (WP11.17m-1). Its output depends only on
//! the drawn bytes, so the same drawing always gives the same file; different adapters do not draw
//! the same bytes (see the pipeline page), which is why staleness is judged by the inputs' hash.
//!
//! One file per size holds the picture on top and its team mask under it (`w x 2h`): rgb of the mask
//! is the light on the team area as drawn with a white team colour, its alpha the team coverage. The
//! game draws the picture, then the mask tinted with the player's muted colour over it.

use std::collections::BTreeMap;
use std::sync::Arc;

use sf_data::pictures::filter::resample;
use sf_data::pictures::{Cut, Recipe};
use sf_render::glam::{Mat4, Vec3};
use sf_render::glb::LoadedModel;
use sf_render::mesh::MeshData;
use sf_render::model::{BUILTIN_MESHES, MeshId};
use sf_render::scene::{Instance, Lighting};
use sf_render::sun_shadow::SunShadow;
use sf_render::{RenderError, Renderer};

/// A drawing of one model at the render size: four RGBA8 images of the same view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub width: u32,
    pub height: u32,
    /// Neutral team colour, black background.
    pub on_black: Vec<u8>,
    /// Neutral team colour, white background.
    pub on_white: Vec<u8>,
    /// White team colour, black background.
    pub team_white: Vec<u8>,
    /// Black team colour, black background.
    pub team_black: Vec<u8>,
    /// Neutral and white team colour in the light from behind alone, black background.
    pub back: Vec<u8>,
    pub back_white: Vec<u8>,
}

/// A finished picture: straight (not premultiplied) sRGB RGBA8, `width x height`, and its mask of
/// the same size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub color: Vec<u8>,
    pub mask: Vec<u8>,
}

impl Picture {
    /// The file's pixels: the picture on top, the mask under it (`width x 2 height`).
    pub fn stacked(&self) -> Vec<u8> {
        let mut out = self.color.clone();
        out.extend_from_slice(&self.mask);
        out
    }

    /// Splits a stacked image (`width x 2 height`) back into picture and mask.
    pub fn from_stacked(width: u32, height2: u32, rgba: &[u8]) -> Option<Picture> {
        if !height2.is_multiple_of(2) || rgba.len() != (width * height2 * 4) as usize {
            return None;
        }
        let half = (width * height2 / 2 * 4) as usize;
        Some(Picture {
            width,
            height: height2 / 2,
            color: rgba[..half].to_vec(),
            mask: rgba[half..].to_vec(),
        })
    }
}

/// The render size of a recipe: its largest picture times the supersampling.
pub fn render_size(recipe: &Recipe) -> (u32, u32) {
    let (w, h) = recipe.largest();
    let k = u32::from(recipe.supersample);
    (u32::from(w) * k, u32::from(h) * k)
}

/// The parts of level 0 of `model` with their transforms in the model's frame (the rest pose: a
/// turret straight ahead), parents before children as the loader keeps them.
fn rest_parts(model: &LoadedModel) -> Vec<(usize, Mat4)> {
    let Some(level) = model.levels.first() else {
        return Vec::new();
    };
    let mut world: Vec<Mat4> = Vec::with_capacity(level.parts.len());
    for part in &level.parts {
        let parent = part
            .parent
            .and_then(|p| world.get(p).copied())
            .unwrap_or(Mat4::IDENTITY);
        world.push(parent * part.rest);
    }
    world.into_iter().enumerate().collect()
}

/// The corners of the box round level 0 of `model` at rest; `None` without a vertex.
pub fn bounds(model: &LoadedModel) -> Option<(Vec3, Vec3)> {
    let level = model.levels.first()?;
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for (i, m) in rest_parts(model) {
        for v in &level.parts[i].mesh.vertices {
            let p = m.transform_point3(Vec3::from_array(v.position));
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    (lo.x <= hi.x).then_some((lo, hi))
}

/// The shadow a model throws on itself in a picture of `recipe`: the engine's sun shadow, with a map of two metres
/// a side for a model that [`draw`] makes one metre long. `None` = the recipe has none.
pub fn self_shadow(recipe: &Recipe) -> Option<SunShadow> {
    let map = sf_data::light_look::ShadowMapParams {
        size: 2048,
        depth_bias: 2,
        slope_bias: 2.0,
        normal_offset: 1.5,
        caster_height: 2.0,
        extent_step: 2.0,
        blob_factor: 1.0,
    };
    (recipe.self_shadow_pct > 0).then(|| SunShadow {
        strength: f32::from(recipe.self_shadow_pct) / 100.0,
        softness: 1.0,
        ground: None,
        map,
    })
}

/// `model` turned `deg` degrees round its upright axis, from the camera of a portrait ([`Portrait::turn_of`]) as if that
/// went round it towards +Z with its light.
///
/// [`Portrait::turn_of`]: sf_data::pictures::Portrait::turn_of
pub fn turned(mut model: LoadedModel, deg: i16) -> LoadedModel {
    let turn = Mat4::from_rotation_y(f32::from(deg).to_radians());
    let parts = model.levels.iter_mut().flat_map(|l| &mut l.parts);
    for part in parts.filter(|p| p.parent.is_none()) {
        part.rest = turn * part.rest;
    }
    model
}

/// `model` shaded round: in level 0 every normal is the mean of the faces that meet in its place at no more than
/// `limit_deg` from it, each by its angle there. Where the faces meet at more, an edge stays an edge. For the
/// pictures alone: the game draws the model as it is.
pub fn smoothed(model: &LoadedModel, limit_deg: u8) -> LoadedModel {
    let mut out = model.clone();
    let Some(level) = out.levels.first_mut() else {
        return out;
    };
    let least = f32::from(limit_deg).to_radians().cos();
    for part in &mut level.parts {
        let normals = round_normals(&part.mesh, least);
        let mesh = Arc::make_mut(&mut part.mesh);
        for (v, n) in mesh.vertices.iter_mut().zip(normals) {
            v.normal = n;
        }
    }
    out
}

/// The normals of [`smoothed`] for one mesh; `least` = the cosine of the largest angle.
fn round_normals(mesh: &MeshData, least: f32) -> Vec<[f32; 3]> {
    // A place is a cell of half a millimetre: the vertices of two faces stand in the same one.
    let place = |p: [f32; 3]| p.map(|c| (c * 2000.0).round() as i32);
    let mut faces: BTreeMap<[i32; 3], Vec<(Vec3, f32)>> = BTreeMap::new();
    for t in mesh.indices.chunks_exact(3) {
        let at = [t[0], t[1], t[2]].map(|k| mesh.vertices[k as usize].position);
        let p = at.map(Vec3::from_array);
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        if normal == Vec3::ZERO {
            continue;
        }
        for (k, corner) in at.into_iter().enumerate() {
            let (a, b) = (p[(k + 1) % 3] - p[k], p[(k + 2) % 3] - p[k]);
            let angle = a.angle_between(b);
            faces
                .entry(place(corner))
                .or_default()
                .push((normal, angle));
        }
    }
    let round = |v: &sf_render::mesh::Vertex| {
        let own = Vec3::from_array(v.normal);
        let near = faces.get(&place(v.position)).into_iter().flatten();
        let sum: Vec3 = near
            .filter(|(n, _)| n.dot(own) >= least)
            .map(|(n, angle)| *n * *angle)
            .sum();
        sum.normalize_or(own).to_array()
    };
    mesh.vertices.iter().map(round).collect()
}

/// The joints of the heads in the skin of the `.glb` file `glb`, in the order of its joints: each named "head" or
/// ending in "_head" (one of a soldier, two of a crew). None for a model without a skeleton. Read from the JSON
/// chunk, where a loaded model has no names of joints.
pub fn head_joints(glb: &[u8]) -> Vec<u8> {
    let Some(Ok(len)) = glb.get(12..16).map(<[u8; 4]>::try_from) else {
        return Vec::new();
    };
    let end = 20 + u32::from_le_bytes(len) as usize;
    let json = String::from_utf8_lossy(glb.get(20..end).unwrap_or_default());
    let json: String = json.chars().filter(|c| !c.is_whitespace()).collect();
    let after =
        |text: &str, word: &str| text.find(word).map(|at| text[at + word.len()..].to_owned());
    let skin = after(&json, "\"skins\":[").and_then(|s| after(&s, "\"joints\":["));
    // The nodes of a scene are numbers, those of the file objects.
    let (Some(skin), Some(nodes)) = (skin, after(&json, "\"nodes\":[{")) else {
        return Vec::new();
    };
    // The name of every node, which may stand anywhere between its own braces but not in one inside.
    let mut names = vec![String::new()];
    let (mut depth, mut rest) = (1, nodes.as_str());
    while let Some(c) = rest.chars().next() {
        if let Some(named) = rest.strip_prefix("\"name\":\"").filter(|_| depth == 1) {
            let name = named.split('"').next().unwrap_or_default();
            if let Some(last) = names.last_mut() {
                name.clone_into(last);
            }
            rest = &named[name.len()..];
            continue;
        }
        match c {
            '{' => {
                depth += 1;
                if depth == 1 {
                    names.push(String::new());
                }
            }
            '}' => depth -= 1,
            ']' if depth == 0 => break,
            _ => {}
        }
        rest = &rest[c.len_utf8()..];
    }
    let joints = skin.split(']').next().unwrap_or_default().split(',');
    let name_of = |j: &str| names.get(j.parse::<usize>().ok()?);
    (0u8..=255)
        .zip(joints)
        .filter(|(_, j)| name_of(j).is_some_and(|n| n == "head" || n.ends_with("_head")))
        .map(|(i, _)| i)
        .collect()
}

/// From where to where across the drawing `width` wide with the camera `view` the heads of `model` stand: the
/// vertices that hang on one of the joints `heads`.
fn heads_across(model: &LoadedModel, heads: &[u8], view: Mat4, width: u32) -> Option<(f32, f32)> {
    let mut span: Option<(f32, f32)> = None;
    for (i, m) in rest_parts(model) {
        let mesh = &model.levels[0].parts[i].mesh;
        for (v, skin) in mesh.vertices.iter().zip(&mesh.skin) {
            if heads.contains(&skin.joints[0]) {
                let p = (view * m).project_point3(Vec3::from_array(v.position));
                let x = (p.x + 1.0) * 0.5 * width as f32;
                let (lo, hi) = span.unwrap_or((x, x));
                span = Some((lo.min(x), hi.max(x)));
            }
        }
    }
    span
}

/// The view-projection that frames `model` from the recipe's three-quarter view into a target of
/// `aspect` (width / height): orthographic, fitted to the model's vertices with a small margin.
pub fn camera(model: &LoadedModel, recipe: &Recipe, aspect: f32) -> Option<Mat4> {
    let level = model.levels.first()?;
    let parts = rest_parts(model);
    let (yaw, pitch) = (
        f32::from(recipe.yaw_deg).to_radians(),
        f32::from(recipe.pitch_deg).to_radians(),
    );
    let dir = Vec3::new(
        yaw.cos() * pitch.cos(),
        pitch.sin(),
        yaw.sin() * pitch.cos(),
    );
    let (lo, hi) = bounds(model)?;
    let centre = (lo + hi) * 0.5;
    let reach = (hi - lo).length().max(0.01);
    let view = sf_render::glam::camera::rh::view::look_at_mat4(
        centre + dir * reach * 2.0,
        centre,
        Vec3::Y,
    );
    let (mut vlo, mut vhi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for &(i, m) in &parts {
        for v in &level.parts[i].mesh.vertices {
            let p = view.transform_point3(m.transform_point3(Vec3::from_array(v.position)));
            vlo = vlo.min(p);
            vhi = vhi.max(p);
        }
    }
    // A margin of 4 % so no vertex touches the edge; the post step crops to the model anyway.
    let mut half_w = (vhi.x - vlo.x) * 0.52;
    let mut half_h = (vhi.y - vlo.y) * 0.52;
    if half_w / half_h.max(1e-6) > aspect {
        half_h = half_w / aspect;
    } else {
        half_w = half_h * aspect;
    }
    let (cx, cy) = ((vlo.x + vhi.x) * 0.5, (vlo.y + vhi.y) * 0.5);
    // View space looks down -Z: the model lies between -vhi.z and -vlo.z in front of the eye.
    let near = (-vhi.z - reach * 0.1).max(0.001);
    let far = -vlo.z + reach * 0.1;
    let proj = sf_render::glam::camera::rh::proj::directx::orthographic(
        cx - half_w,
        cx + half_w,
        cy - half_h,
        cy + half_h,
        near,
        far,
    );
    Some(proj * view)
}

/// An sRGB byte as linear light.
fn linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Draws `model` four times on `renderer` (a headless renderer of [`render_size`]): see [`Drawn`].
pub fn draw(
    renderer: &mut Renderer,
    model: &LoadedModel,
    recipe: &Recipe,
    lighting: Lighting,
) -> Result<Drawn, RenderError> {
    let (width, height) = renderer.size();
    let view_proj = camera(model, recipe, width as f32 / height as f32)
        .ok_or_else(|| RenderError::Readback("the model has no vertices".into()))?;
    let parts = rest_parts(model);
    let meshes: Vec<_> = model.levels[0]
        .parts
        .iter()
        .map(|p| p.mesh.clone())
        .collect();
    renderer.set_scene(&[]);
    renderer.set_model_meshes(&meshes);
    // The map of the shadow is fitted to a view of metres: a model that throws one is drawn one metre long.
    let shadow = self_shadow(recipe);
    let long = match (&shadow, bounds(model)) {
        (Some(_), Some((lo, hi))) => (hi - lo).length().max(0.01),
        _ => 1.0,
    };
    if shadow.is_some() {
        renderer.set_sun_shadow(shadow);
    }
    renderer.set_view_proj(view_proj * Mat4::from_scale(Vec3::splat(long)));
    let small = Mat4::from_scale(Vec3::splat(1.0 / long));
    let neutral = {
        let (r, g, b) = recipe.team_neutral;
        [linear(r), linear(g), linear(b), 1.0]
    };
    let mut shot =
        |team: [f32; 4], background: [u8; 3], light: Lighting| -> Result<Vec<u8>, RenderError> {
            renderer.set_lighting(light);
            renderer.set_background(background);
            for &(i, m) in &parts {
                renderer.set_mesh_instances(
                    MeshId((BUILTIN_MESHES + i) as u16),
                    &[Instance {
                        model: (small * m).to_cols_array_2d(),
                        color: team,
                    }],
                );
            }
            Ok(renderer.render_to_image()?.pixels)
        };
    let (white, black) = ([1.0; 4], [0.0, 0.0, 0.0, 1.0]);
    let on_black = shot(neutral, [0, 0, 0], lighting)?;
    let on_white = shot(neutral, [255, 255, 255], lighting)?;
    let team_white = shot(white, [0, 0, 0], lighting)?;
    let team_black = shot(black, [0, 0, 0], lighting)?;
    let behind = back_lighting(recipe, lighting);
    let back = shot(neutral, [0, 0, 0], behind)?;
    let back_white = shot(white, [0, 0, 0], behind)?;
    Ok(Drawn {
        width,
        height,
        on_black,
        on_white,
        team_white,
        team_black,
        back,
        back_white,
    })
}

/// Per render pixel: alpha 0 or 255 (the model covers it), the colour, and the team mask (0 or 255)
/// with the white-team colour.
struct Layers {
    width: u32,
    height: u32,
    /// Straight RGBA of the model, alpha 0 or 255.
    color: Vec<[u8; 4]>,
    /// RGB of the white-team drawing, alpha 255 where the team area is.
    mask: Vec<[u8; 4]>,
}

fn layers(d: &Drawn, threshold: u8) -> Layers {
    let n = (d.width * d.height) as usize;
    let mut color = Vec::with_capacity(n);
    let mut mask = Vec::with_capacity(n);
    for i in 0..n {
        let at = i * 4;
        let k = &d.on_black[at..at + 3];
        let w = &d.on_white[at..at + 3];
        // The background changes every pixel it shows through (black against white); the model's
        // pixels do not depend on it.
        let covered = k == w;
        // The light from behind comes on top, never past white.
        let lit = |of: &[u8], c: usize, by: &[u8]| {
            let (v, b) = (u32::from(of[c]), u32::from(by[at + c]));
            (v + b * (255 - v) / 255) as u8
        };
        color.push(if covered {
            [
                lit(k, 0, &d.back),
                lit(k, 1, &d.back),
                lit(k, 2, &d.back),
                255,
            ]
        } else {
            [0, 0, 0, 0]
        });
        let tw = &d.team_white[at..at + 3];
        let tb = &d.team_black[at..at + 3];
        let team = covered && (0..3).any(|c| tw[c].abs_diff(tb[c]) > threshold);
        mask.push(if team {
            let b = &d.back_white;
            [lit(tw, 0, b), lit(tw, 1, b), lit(tw, 2, b), 255]
        } else {
            [0, 0, 0, 0]
        });
    }
    Layers {
        width: d.width,
        height: d.height,
        color,
        mask,
    }
}

/// The box of the pixels with alpha above 0: `(x0, y0, x1, y1)`, ends exclusive.
pub fn alpha_box(width: u32, height: u32, rgba: &[u8]) -> Option<(u32, u32, u32, u32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..height {
        for x in 0..width {
            if rgba[((y * width + x) * 4 + 3) as usize] > 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    (x0 < x1).then_some((x0, y0, x1, y1))
}

/// Keeps `pct` percent of each pixel's saturation: the colour moves towards its luma
/// (`(77 r + 150 g + 29 b) / 256`).
pub fn desaturate(rgba: &mut [u8], pct: u8) {
    let k = i32::from(pct);
    for p in rgba.chunks_exact_mut(4) {
        let l = (77 * i32::from(p[0]) + 150 * i32::from(p[1]) + 29 * i32::from(p[2]) + 128) >> 8;
        for c in p.iter_mut().take(3) {
            let v = l + (i32::from(*c) - l) * k / 100;
            *c = v.clamp(0, 255) as u8;
        }
    }
}

/// `top` over `bottom`, straight alpha, integer.
fn over(top: [u8; 4], bottom: [u8; 4]) -> [u8; 4] {
    let ta = u32::from(top[3]);
    let ba = u32::from(bottom[3]) * (255 - ta) / 255;
    let a = ta + ba;
    if a == 0 {
        return [0; 4];
    }
    let mut out = [0u8; 4];
    for c in 0..3 {
        out[c] = ((u32::from(top[c]) * ta + u32::from(bottom[c]) * ba + a / 2) / a) as u8;
    }
    out[3] = a as u8;
    out
}

/// Under the model: the rim (the model's alpha grown by one pixel, 8 neighbours, in the rim colour)
/// and under that the ground shadow (an ellipse centred under the model's lowest row, `box` the
/// model's alpha box in the picture). Straight RGBA in place.
pub fn rim_and_shadow(width: u32, height: u32, rgba: &mut [u8], recipe: &Recipe, shadow: bool) {
    let Some((x0, _y0, x1, y1)) = alpha_box(width, height, rgba) else {
        return;
    };
    let src = rgba.to_vec();
    let alpha = |x: i64, y: i64| -> u32 {
        if x < 0 || y < 0 || x >= i64::from(width) || y >= i64::from(height) {
            0
        } else {
            u32::from(src[((y as u32 * width + x as u32) * 4 + 3) as usize])
        }
    };
    let (rc, ra) = (recipe.rim.color, u32::from(recipe.rim.alpha_pct));
    let sh = &recipe.shadow;
    // The ellipse: centre under the model's middle, at its lowest row; radii in pixels times 2 so
    // the centre may fall between pixels.
    let cx2 = i64::from(x0 + x1);
    let cy2 = i64::from(y1) * 2 - 2;
    let rx2 = (i64::from(x1 - x0) * i64::from(sh.width_pct) / 100).max(2);
    let ry2 = (i64::from(height) * 2 * i64::from(sh.height_pct) / 100 / 2).max(2);
    for y in 0..height {
        for x in 0..width {
            let (xi, yi) = (i64::from(x), i64::from(y));
            let mut grown = 0;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    grown = grown.max(alpha(xi + dx, yi + dy));
                }
            }
            let rim = [rc.0, rc.1, rc.2, (grown * ra / 100) as u8];
            // Shadow strength: 1 at the centre, 0 on the ellipse, quadratic in between (in 1/4096).
            let ex = (xi * 2 + 1 - cx2) * 4096 / rx2;
            let ey = (yi * 2 + 1 - cy2) * 4096 / ry2;
            let d = (ex * ex + ey * ey) / 4096;
            let s = if shadow && d < 4096 {
                let f = 4096 - d;
                (f * f / 4096 * i64::from(sh.alpha_pct) * 255 / 100 / 4096) as u8
            } else {
                0
            };
            let shadow = [sh.color.0, sh.color.1, sh.color.2, s];
            let at = ((y * width + x) * 4) as usize;
            let model = [src[at], src[at + 1], src[at + 2], src[at + 3]];
            let p = over(model, over(rim, shadow));
            rgba[at..at + 4].copy_from_slice(&p);
        }
    }
}

/// The columns `(from, to)` of a model in the columns `x0..x1` that stand between the margins of a picture when
/// at least `need` of them must and `fit` can.
fn columns(cut: Cut, (x0, x1): (u32, u32), crown: (u32, u32), fit: u64) -> (u32, u32) {
    let shown = fit.min(u64::from(x1 - x0)) as u32;
    let from = match cut {
        Cut::Nothing | Cut::Rear { .. } => x0,
        Cut::BesideTheCrown { .. } => {
            let middle = (crown.0 + crown.1) / 2;
            middle.saturating_sub(shown / 2).clamp(x0, x1 - shown)
        }
    };
    (from, from + shown)
}

/// The post step of a card: [`finish_cut`] with nothing cut off at the sides.
pub fn finish(
    drawn: &Drawn,
    recipe: &Recipe,
    width: u32,
    height: u32,
    top_pct: u8,
) -> Option<Picture> {
    finish_cut(drawn, recipe, (width, height), top_pct, Cut::Nothing)
}

/// Where the post step laid a drawing: the part `from` of it, `(x0, y0, x1, y1)`, on the part `to` of the picture,
/// `(x, y, width, height)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub from: (u32, u32, u32, u32),
    pub to: (u32, u32, u32, u32),
}

impl Placed {
    /// The column of the picture that shows the column `x` of the drawing.
    pub fn across(&self, x: f32) -> f32 {
        let wide = (self.from.2 - self.from.0).max(1) as f32;
        self.to.0 as f32 + (x - self.from.0 as f32) * self.to.2 as f32 / wide
    }
}

/// [`finish_placed`] without the place.
pub fn finish_cut(
    drawn: &Drawn,
    recipe: &Recipe,
    size: (u32, u32),
    top_pct: u8,
    cut: Cut,
) -> Option<Picture> {
    finish_placed(drawn, recipe, size, top_pct, cut).map(|(picture, _)| picture)
}

/// The post step: the model of `drawn` as a `width x height` picture with its mask. `top_pct` below
/// 100 keeps only that top part of the model (infantry, [`Recipe::infantry_top_pct`]), standing on
/// the picture's lower edge, without the ground shadow. A model that is wider than the picture may lose what
/// `cut` says at its sides; it runs on to the picture's edge there. `None` when the drawing shows no model.
pub fn finish_placed(
    drawn: &Drawn,
    recipe: &Recipe,
    (width, height): (u32, u32),
    top_pct: u8,
    cut: Cut,
) -> Option<(Picture, Placed)> {
    let l = layers(drawn, recipe.mask_threshold);
    let flat: Vec<u8> = l.color.iter().flatten().copied().collect();
    let (x0, y0, x1, mut y1) = alpha_box(l.width, l.height, &flat)?;
    let cropped = top_pct < 100;
    // The columns of the top of the model, where a figure has its head.
    let crown = match cut {
        Cut::BesideTheCrown { crown_pct, .. } => {
            let rows = ((y1 - y0) * u32::from(crown_pct) / 100).max(1);
            let at = (y0 * l.width * 4) as usize..((y0 + rows) * l.width * 4) as usize;
            let (a, _, b, _) = alpha_box(l.width, rows, &flat[at])?;
            (a, b)
        }
        Cut::Nothing | Cut::Rear { .. } => (x0, x0 + 1),
    };
    let (x0, x1) = if cropped {
        y1 = y0 + ((y1 - y0) * u32::from(top_pct) / 100).max(1);
        // The box of what is left: arms or a weapon may reach wider than the cut part.
        let rows = &flat[(y0 * l.width * 4) as usize..(y1 * l.width * 4) as usize];
        let (a, _, b, _) = alpha_box(l.width, y1 - y0, rows)?;
        (a, b)
    } else {
        (x0, x1)
    };
    // Room for the shadow under the model: its half height below the lowest row.
    let shadow_room = if cropped {
        0
    } else {
        u64::from(height) * u64::from(recipe.shadow.height_pct) / 100 / 2
    };
    let raise = u64::from(height) * u64::from(recipe.raise_pct) / 100;
    let fill = u64::from(recipe.fill_pct);
    let (bw, bh) = (u64::from(x1 - x0), u64::from(y1 - y0));
    let avail_w = u64::from(width) * fill / 100;
    let avail_h = (u64::from(height) * fill / 100)
        .saturating_sub(shadow_room)
        .max(1);
    // The columns that must stand between the margins.
    let need = match cut {
        Cut::Nothing => bw,
        Cut::Rear { wider_pct } | Cut::BesideTheCrown { wider_pct, .. } => (bw * 100)
            .div_ceil(100 + u64::from(wider_pct))
            .max(u64::from(crown.1 - crown.0)),
    };
    // Scale = min(avail_w / need, avail_h / bh), kept as the side that limits.
    let ((from, to), out_h) = if avail_w * bh <= avail_h * need {
        let shown = columns(cut, (x0, x1), crown, need);
        (shown, (bh * avail_w / need).max(1))
    } else {
        let fit = (avail_w * bh / avail_h).max(need);
        (columns(cut, (x0, x1), crown, fit), avail_h)
    };
    let shown = u64::from(to - from);
    let mut out_w = match avail_w * bh <= avail_h * need {
        true => avail_w,
        false => (shown * avail_h / bh).clamp(1, avail_w),
    };
    let mut ox = (u64::from(width) - out_w) / 2;
    // Where something is cut off the model runs on through the margin to the picture's edge.
    let (mut sx0, mut sx1) = (from, to);
    let (left, right) = (ox, u64::from(width) - ox - out_w);
    let margin = |px: u64| (px * shown).div_ceil(out_w) as u32;
    if from > x0 {
        sx0 = from.saturating_sub(margin(left)).max(x0);
    }
    if to < x1 {
        sx1 = (to + margin(right)).min(x1);
    }
    let run = |columns: u32, px: u64| (u64::from(columns) * out_w).div_ceil(shown).min(px);
    let (more_left, more_right) = (run(from - sx0, left), run(sx1 - to, right));
    ox -= more_left;
    out_w += more_left + more_right;
    let (x0, x1) = (sx0, sx1);
    let oy = if cropped {
        u64::from(height) - out_h
    } else {
        // Over the middle, with a row above it for its rim; a low one further down where the recipe has a place for
        // its foot.
        let foot = u64::from(height) * u64::from(recipe.foot_pct) / 100;
        ((u64::from(height) - out_h - shadow_room) / 2)
            .saturating_sub(raise)
            .max(2)
            .max(foot.saturating_sub(out_h))
    };
    let mut area = (ox as u32, oy as u32, out_w as u32, out_h as u32);
    let mut color = resample(&l.color, l.width, (x0, y0, x1, y1), width, height, area);
    if cropped {
        let right = clear_of_sign(&color, width, height, recipe).min(width - area.0 - area.2);
        if right > 0 {
            area.0 += right;
            color = resample(&l.color, l.width, (x0, y0, x1, y1), width, height, area);
        }
    }
    let mask = resample(&l.mask, l.width, (x0, y0, x1, y1), width, height, area);
    let mask = soft_mask(&mask, &color, width as usize);
    desaturate(&mut color, recipe.saturation_pct);
    rim_and_shadow(width, height, &mut color, recipe, !cropped);
    let picture = Picture {
        width,
        height,
        color,
        mask,
    };
    let placed = Placed {
        from: (x0, y0, x1, y1),
        to: area,
    };
    Some((picture, placed))
}

/// How far to the right a soldier has to move so that the sign of his role covers nothing of him: he holds his weapon out to
/// the left, where the sign stands ([`bake_glyph`]). One pixel of air between the two, for the rim.
fn clear_of_sign(color: &[u8], width: u32, height: u32, recipe: &Recipe) -> u32 {
    if recipe.glyph_pct == 0 {
        return 0;
    }
    let side = glyph_side(height, recipe.glyph_pct);
    let (gx, gy) = glyph_at(height, side, recipe.glyph_up_pct);
    let end = (gx + side + 1).min(width);
    let seen = |x: u32, y: u32| color[((y * width + x) * 4 + 3) as usize] >= 128;
    (0..end)
        .find(|&x| (gy..(gy + side).min(height)).any(|y| seen(x, y)))
        .map_or(0, |x| end - x)
}

/// The team mask with a soft edge: each pixel the mean of its 3 x 3 (1 2 1 each way), light by coverage, so
/// that a stripe one pixel wide stays a line when the graphics card makes the picture smaller. Never past
/// the outline of the model in `color`.
fn soft_mask(mask: &[u8], color: &[u8], w: usize) -> Vec<u8> {
    let h = mask.len() / 4 / w;
    let mut out = vec![0u8; mask.len()];
    for i in 0..w * h {
        let (x, y) = (i % w, i / w);
        let (mut sum, mut light) = (0u32, [0u32; 3]);
        for (dy, wy) in [(0usize, 1u32), (1, 2), (2, 1)] {
            for (dx, wx) in [(0usize, 1u32), (1, 2), (2, 1)] {
                let sy = (y + dy).saturating_sub(1).min(h - 1);
                let sx = (x + dx).saturating_sub(1).min(w - 1);
                let m = &mask[(sy * w + sx) * 4..][..4];
                let share = u32::from(m[3]) * wx * wy;
                sum += share;
                for (l, &v) in light.iter_mut().zip(m) {
                    *l += u32::from(v) * share;
                }
            }
        }
        for (o, l) in out[i * 4..].iter_mut().zip(light) {
            *o = (l + sum / 2).checked_div(sum).unwrap_or(0) as u8;
        }
        out[i * 4 + 3] = ((sum + 8) / 16).min(u32::from(color[i * 4 + 3])) as u8;
    }
    out
}

/// `a` to `b` by `t` of 4096.
fn lerp(a: i64, b: i64, t: i64) -> i64 {
    a + (b - a) * t / 4096
}

/// 0 to 4096 over `t` of 4096, slow at both ends.
fn smooth(t: i64) -> i64 {
    let t = t.clamp(0, 4096);
    t * t / 4096 * (3 * 4096 - 2 * t) / 4096
}

/// 0 to 4095 from two numbers and a seed.
fn hash(x: i64, y: i64, seed: u32) -> i64 {
    let mut h = seed ^ (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    i64::from((h ^ (h >> 15)) & 4095)
}

/// Soft spots `cell` (width, height) large at a place: -2048 to 2048, from the hash of the four lattice
/// points round it. Place and cell in the same unit.
fn spots(x: i64, y: i64, cell: (i64, i64), seed: u32) -> i64 {
    let at = |cx: i64, cy: i64| hash(cx, cy, seed) - 2048;
    let (cx, cy) = (x.div_euclid(cell.0), y.div_euclid(cell.1));
    let tx = smooth(x.rem_euclid(cell.0) * 4096 / cell.0);
    let ty = smooth(y.rem_euclid(cell.1) * 4096 / cell.1);
    let top = lerp(at(cx, cy), at(cx + 1, cy), tx);
    let low = lerp(at(cx, cy + 1), at(cx + 1, cy + 1), tx);
    lerp(top, low, ty)
}

/// Three channels, 1/16 of a grey level.
type Rgb = [i64; 3];

fn rgb(c: (u8, u8, u8)) -> Rgb {
    [c.0, c.1, c.2].map(|v| i64::from(v) * 16)
}

fn mix(a: Rgb, b: Rgb, t: i64) -> Rgb {
    std::array::from_fn(|c| lerp(a[c], b[c], t))
}

/// The seed of the picture with file stem `file`: every card has its own hills, clouds, horizon and sun.
fn seed_of(file: &str, scene: &sf_data::pictures::Scene) -> u32 {
    let name = file.bytes().fold(0x811C_9DC5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    name ^ scene.seed
}

/// The horizon and the sun a card with `seed` has: the horizon from the top, the sun's middle from the left and
/// from the top, percent.
fn view_of(scene: &sf_data::pictures::Scene, seed: u32) -> (u8, (u8, u8)) {
    let one_of = |n: i64| hash(n, 51, seed) as usize % 3;
    let horizon = scene.horizons_pct[one_of(1)];
    let (x, over) = scene.suns_pct[one_of(2)];
    (horizon, (x, horizon.saturating_sub(over)))
}

/// The scene one picture is laid in: its size, the colours of its side, whether it is the sea, its seed, its
/// horizon and its sun.
struct Backdrop<'a> {
    w: i64,
    h: i64,
    scene: &'a sf_data::pictures::Scene,
    air: &'a sf_data::pictures::Air,
    sea: bool,
    seed: u32,
    horizon_pct: u8,
    sun_at_pct: (u8, u8),
}

impl Backdrop<'_> {
    /// The horizon, 1/16 pixel from the top.
    fn horizon(&self) -> i64 {
        self.h * 16 * i64::from(self.horizon_pct) / 100
    }

    /// A soft bell round `at` (percent of the picture), 4096 in the middle: (1 - d / 8)^8 of the squared
    /// distance in radii.
    fn bell(&self, x: i64, y: i64, at: (u8, u8), radius: (u8, u8)) -> i64 {
        let far = |p: i64, size: i64, at: u8, r: u8| {
            let p = (p * 2 + 1) * 2048 / size;
            let d = (p - i64::from(at) * 4096 / 100) * 100 / i64::from(r);
            d * d / 4096
        };
        let d = far(x, self.w, at.0, radius.0) + far(y, self.h, at.1, radius.1);
        let mut bell = (4096 - d / 8).max(0);
        for _ in 0..3 {
            bell = bell * bell / 4096;
        }
        bell
    }

    /// How much of the pixel in row `y` lies under the line of `hills` over column `x` (0 to 4096), with
    /// `trees` on it, and how far down the hill it is.
    fn under(&self, x: i64, y: i64, hills: &sf_data::pictures::Hills, trees: bool) -> (i64, i64) {
        let seed = self.seed ^ if trees { 0x71 } else { 0xA3 };
        let cell = i64::from(hills.cell_px);
        let line = spots(x, 0, (cell, 1), seed) * 3 + spots(x, 0, ((cell / 3).max(1), 1), seed ^ 9);
        let foot = self.horizon() - self.h * 16 * i64::from(hills.over_pct) / 100;
        let rise = self.h * 16 * i64::from(hills.rise_pct) / 100;
        let hill = foot - rise * (line + 8192) / 16384;
        let mut top = hill;
        if trees {
            let (wide, high) = self.scene.trees_px;
            let wide = i64::from(wide);
            // Two rows of pointed crowns, one half a tree further, in groups.
            for row in 0..2 {
                let at = x * 2 + row * wide;
                let n = at.div_euclid(2 * wide);
                let side = (at.rem_euclid(2 * wide) - wide).abs();
                let group = (spots(x, 7, (wide * 7, 1), seed ^ 5) + 900).clamp(0, 1600);
                let tall = i64::from(high) * 16 * (hash(n, row, seed) + 2048) / 6144 * group / 1600;
                top = top.min(hill - tall * (wide - side) / wide);
            }
        }
        let cover = ((y + 1) * 16 - top).clamp(0, 16) * 256;
        (cover, ((y * 16 - top) * 4096 / rise.max(1)).clamp(0, 4096))
    }

    fn sky(&self, x: i64, y: i64) -> Rgb {
        let (s, a) = (self.scene, self.air);
        let down = (y * 16 * 4096 / self.horizon()).clamp(0, 4096);
        let mut c = mix(rgb(a.top), rgb(a.low), down * down / 4096);
        for (n, layer) in [(0, s.clouds.0), (1, s.clouds.1)] {
            let cell = (i64::from(layer.0), i64::from(layer.1));
            let v = spots(x, y, cell, self.seed ^ (0x31 + n)) * i64::from(layer.2) * 16 / 2048;
            // A cloud is lit by the low sun: more red than blue.
            c = [c[0] + v, c[1] + v * 15 / 16, c[2] + v * 13 / 16];
        }
        let sun = self.bell(x, y, self.sun_at_pct, s.glow_radius_pct);
        let glow = rgb(a.glow);
        std::array::from_fn(|k| c[k] + glow[k] * sun / 4096)
    }

    /// The ground or the sea, lying in perspective under the horizon.
    fn ground(&self, x: i64, y: i64) -> Rgb {
        let (s, a) = (self.scene, self.air);
        let below = (y * 16 + 8 - self.horizon()).max(8);
        let deep = (self.h * 16 - self.horizon()).max(1);
        let t = (below * 4096 / deep).clamp(0, 4096);
        // A place on the ground: as wide as on the picture at the lower edge, further apart up to the horizon.
        let depth = deep * 256 / below;
        let gx = (x * 2 + 1 - self.w) * 8 * depth / 256;
        let gy = depth * self.h / 24;
        let near = (t * 5 / 2).min(4096);
        let mut speck = 0;
        let (from, to) = if self.sea {
            // Waves: low and wide, in two directions.
            let one = spots(gx + gy * 2, gy * 2, (190, 34), self.seed ^ 0x11);
            let two = spots(gx - gy, gy * 2, (74, 15), self.seed ^ 0x12);
            speck += (one + two) * i64::from(s.waves) * 16 / 4096;
            (a.sea, a.deep)
        } else {
            for (n, (cell, levels)) in [(1, s.grain.0), (2, s.grain.1)] {
                let cell = i64::from(cell) * 16;
                let spot = spots(gx, gy * 2, (cell, cell), self.seed ^ n);
                speck += spot * i64::from(levels) * 16 / 2048;
            }
            // The two ruts of a track that comes from the horizon, a little bent.
            let bend = spots(0, gy, (1, 900), self.seed ^ 0x44) / 6;
            for rut in [620, 1180] {
                let off = (gx - rut - bend).abs();
                speck -= (150 - off).max(0) * i64::from(s.tracks) * 16 / 150;
            }
            (a.earth, a.foot)
        };
        let c = mix(rgb(from), rgb(to), t);
        let pool = self.bell(x, y, s.pool_at_pct, s.pool_radius_pct);
        let (low, high) = (i64::from(s.pool_low_pct), i64::from(s.pool_high_pct));
        let pool = low * 4096 / 100 + (high - low) * pool / 100;
        c.map(|v| v * pool / 4096 + speck * near / 4096)
    }

    /// The sea `down` pixels under the waterline of a hull (over it when negative): its mirror image, which
    /// the waves sway, and the foam against it. `calm` = how much of the hull touches the water here (0 to
    /// 4096); `hull(up, sway)` = its colour that high over the line.
    fn at_hull(
        &self,
        sea: Rgb,
        (x, down): (i64, i64),
        calm: i64,
        hull: impl Fn(i64, i64) -> Option<Rgb>,
    ) -> Rgb {
        let k = &self.scene.hull;
        let (reach, foam) = (i64::from(k.mirror_px), i64::from(k.foam_px));
        let mut c = sea;
        if (0..reach).contains(&down) {
            let sway = spots(x, down * 4, (22, 9), self.seed ^ 0x21) * down / (2048 * 5);
            // The sides of a hull are dark in the water: a third of their light, in the colour of the deep.
            if let Some(m) = hull(down * 3 / 2, sway) {
                let seen = mix(rgb(self.air.deep), m, 1100).map(|v| v / 2);
                let t = (reach - down) * 4096 / reach;
                c = mix(c, seen, t * i64::from(k.mirror_pct) / 100);
            }
        }
        // In soft tufts, wider in some places than in others, that fade into the water.
        let wide = foam * (spots(x, 0, (14, 1), self.seed ^ 0x22) + 4096) / 4096;
        let off = if down < 0 { -down * 2 } else { down };
        let cell = (i64::from(k.tuft_px.0), i64::from(k.tuft_px.1));
        let tuft = spots(x, down, cell, self.seed ^ 0x23) / 2 + 3072;
        let t = smooth((wide + 1 - off) * 4096 / (wide + 1)) * tuft / 4096;
        let white = rgb((206, 214, 212));
        mix(c, white, t * i64::from(k.foam_pct) / 100 * calm / 4096)
    }

    /// The scene at a pixel, and how much of it is ground a shadow can lie on (0 to 4096).
    fn at(&self, x: i64, y: i64) -> (Rgb, i64) {
        let (s, a) = (self.scene, self.air);
        let mut c = self.sky(x, y);
        let mist = |down: i64| down * i64::from(s.mist_pct) / 100;
        let (far, down) = self.under(x, y, &s.far, false);
        c = mix(c, mix(rgb(a.far), rgb(a.low), mist(down)), far);
        let (near, down) = self.under(x, y, &s.near, true);
        c = mix(c, mix(rgb(a.near), rgb(a.low), mist(down) / 2), near);
        // The ground comes out of the mist over a few rows.
        let land = ((y * 16 + 16 - self.horizon()) * 4096 / 64).clamp(0, 4096);
        c = mix(c, self.ground(x, y), land);
        // The corners.
        let off = |p: i64, size: i64| {
            let d = (p * 2 + 1 - size) * 4096 / size;
            d * d / 4096
        };
        let edge = ((off(x, self.w) + off(y, self.h)) / 2 - 900).max(0);
        let keep = 4096 - edge * i64::from(s.vignette_pct) / 100;
        (c.map(|v| (v * keep / 4096).max(0)), land)
    }
}

/// The outline `alpha` (`width` to a row), softened by three box means of `2 r + 1` pixels each way.
fn soften(alpha: &[u8], width: usize, r: usize) -> Vec<u32> {
    let mut a: Vec<u32> = alpha.iter().map(|&v| u32::from(v) * 16).collect();
    let height = a.len() / width;
    let n = (2 * r + 1) as u32;
    for _ in 0..3 {
        for (count, len, step, line) in [(height, width, 1, width), (width, height, width, 1)] {
            for i in 0..count {
                let row: Vec<u32> = (0..len).map(|k| a[i * line + k * step]).collect();
                for k in 0..len {
                    let sum: u32 = row[k.saturating_sub(r)..(k + r + 1).min(len)].iter().sum();
                    a[i * line + k * step] = sum / n;
                }
            }
        }
    }
    a
}

/// Per column the row where the water begins against a hull whose lowest rows are `low`, `draft` pixels up,
/// and how much of the hull touches it (0 to 4096). The line is a band stretched under the hull, so that it
/// runs straight from wheel to wheel; between the wheels, and at a bow that rises steeply, nothing touches.
fn waterline(low: &[Option<usize>], draft: i64) -> Vec<Option<(i64, i64)>> {
    let mut band: Vec<(i64, i64)> = Vec::new();
    for (x, y) in (0i64..)
        .zip(low)
        .filter_map(|(x, y)| Some((x, (*y)? as i64)))
    {
        while let [.., a, b] = band[..] {
            if (b.0 - a.0) * (y - a.1) < (x - a.0) * (b.1 - a.1) {
                break;
            }
            band.pop();
        }
        band.push((x, y));
    }
    let mut out = vec![None; low.len()];
    for (a, b) in band.iter().zip(band.iter().skip(1)) {
        let steep = (b.1 - a.1).abs() * 5 / (b.0 - a.0);
        for x in a.0..=b.0 {
            let row = a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0) + 1 - draft;
            let over = low[x as usize].map_or(64, |y| row - y as i64);
            let touch = (9 - steep).min(4 - over).clamp(0, 4) * 1024;
            out[x as usize] = Some((row, touch));
        }
    }
    out
}

/// Lays the cut-out `pic` in the scene of `faction` (WP11.17m-4): the sky, the hills, the ground or the sea,
/// the shadow the model throws on it, the model in the light of the picture, and the whole a little sharper.
/// `(role, file)` say which picture it is: every one has its own hills and clouds. The result has no
/// see-through pixel. The mask gets the same light, so the team area keeps the shape of the model.
pub fn stage(
    pic: &mut Picture,
    recipe: &Recipe,
    faction: sf_data::units::Faction,
    (role, file): (&str, &str),
) {
    let (w, h) = (pic.width as usize, pic.height as usize);
    let (t, g) = (&recipe.thrown, &recipe.grade);
    let seed = seed_of(file, &recipe.scene);
    let (horizon_pct, sun_at_pct) = view_of(&recipe.scene, seed);
    let draft = recipe.scene.draft_of(role);
    let back = Backdrop {
        w: w as i64,
        h: h as i64,
        scene: &recipe.scene,
        air: recipe.scene.air(faction),
        sea: draft.is_some(),
        seed,
        horizon_pct,
        sun_at_pct,
    };
    let outline: Vec<u8> = pic.color.chunks_exact(4).map(|p| p[3]).collect();
    // The outline laid down: its lowest row stays, its top leans away from the sun.
    let foot = alpha_box(pic.width, pic.height, &pic.color).map_or(h, |b| b.3 as usize) as i64;
    let laid: Vec<u8> = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            let up = (foot - 1 - y) * 100 / i64::from(t.flat_pct);
            let sx = x - up * i64::from(t.lean_pct) / 100;
            let inside = (0..foot).contains(&(foot - 1 - up)) && (0..w as i64).contains(&sx);
            match inside {
                true => outline[(foot - 1 - up) as usize * w + sx as usize],
                false => 0,
            }
        })
        .collect();
    let soft = soften(&laid, w, usize::from(t.blur_px));
    // The lowest row of the model in every column, where that is not far over the model's foot: a barrel or a
    // wing that sticks out does not touch the ground.
    let low: Vec<Option<usize>> = (0..w)
        .map(|x| (0..h).rev().find(|y| outline[y * w + x] > 127))
        .map(|y| y.filter(|&y| (foot as usize - y - 1) * 100 < 45 * h))
        .collect();
    let mut line = draft.map_or(Vec::new(), |d| waterline(&low, d));
    // The foam runs out beside a wheel over a few columns; it does not stop at one.
    let touch: Vec<i64> = line.iter().map(|l| l.map_or(0, |l| l.1)).collect();
    for (x, at) in line.iter_mut().enumerate() {
        if let Some((_, calm)) = at {
            let near = &touch[x.saturating_sub(4)..(x + 5).min(w)];
            *calm = near.iter().sum::<i64>() / 9;
        }
    }
    let gain = <[u8; 3]>::from(back.air.gain_pct).map(i64::from);
    let mut flat = vec![[0i64; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (ground, land) = back.at(x as i64, y as i64);
            let mut left =
                16 * 255 * 100 - i64::from(soft[i]) * i64::from(t.alpha_pct) * land / 4096;
            let reach = i64::from(t.contact_px);
            // The mean of the columns beside it, so that wheels and steps leave no comb.
            let near = (x.saturating_sub(3)..(x + 4).min(w)).filter_map(|k| {
                let down = y as i64 - low[k]? as i64;
                (0..reach).contains(&down).then(|| reach - down)
            });
            let touch = near.sum::<i64>() * 4096 / (7 * reach) * i64::from(t.contact_pct) / 100;
            let mut ground = ground;
            let mut a = i64::from(pic.color[i * 4 + 3]);
            if back.sea {
                // Nothing is thrown on the sea: the hull stands in it, with foam and its mirror image.
                left = 16 * 255 * 100;
                if let Some((row, calm)) = line.get(x).copied().flatten().filter(|_| land == 4096) {
                    let down = y as i64 - row;
                    let laid = back.at_hull(ground, (x as i64, down), calm, |up, sway| {
                        let sx = (x as i64 + sway).clamp(0, w as i64 - 1) as usize;
                        let sy = (row - 1 - up).max(0) as usize;
                        let p = &pic.color[(sy * w + sx) * 4..][..4];
                        (p[3] > 127).then(|| [p[0], p[1], p[2]].map(|v| i64::from(v) * 16))
                    });
                    // Up to the horizon the far end of a hull loses itself in the haze.
                    let off = y as i64 * 16 - back.horizon();
                    ground = mix(ground, laid, (off * 4096 / 400).clamp(0, 4096));
                    if down >= 0 {
                        a /= 5;
                        pic.mask[i * 4 + 3] /= 5;
                    }
                }
            } else {
                left = left * (4096 - touch) / 4096;
            }
            // From the upper left corner (0) to the lower right one (4096).
            let along = (x * 2048 / w + y * 2048 / h) as i64;
            let key = lerp(
                i64::from(g.key_pct) * 64,
                i64::from(g.key_far_pct) * 64,
                along,
            );
            let lit = |v: u8, c: usize| i64::from(v) * 16 * key / 6400 * gain[c] / 100;
            for c in 0..3 {
                let under = ground[c] * left / (16 * 255 * 100);
                let model = lit(pic.color[i * 4 + c], c).min(255 * 16);
                flat[i][c] = (model * a + under * (255 - a)) / 255;
                let m = lit(pic.mask[i * 4 + c], c);
                pic.mask[i * 4 + c] = ((m + 8) / 16).clamp(0, 255) as u8;
            }
        }
    }
    // Sharper: what a pixel has over the mean of its 3 x 3 (1 2 1 each way), `sharpen_pct` of it more. Then the
    // grain, which has no colour.
    for y in 0..h {
        for x in 0..w {
            let speck = (hash(x as i64, y as i64, seed ^ 0x67) - 2048) * i64::from(g.grain) / 128;
            for (c, &v) in flat[y * w + x].iter().enumerate() {
                let mut mean = 0;
                for (dy, wy) in [(0usize, 1i64), (1, 2), (2, 1)] {
                    for (dx, wx) in [(0usize, 1i64), (1, 2), (2, 1)] {
                        let sy = (y + dy).saturating_sub(1).min(h - 1);
                        let sx = (x + dx).saturating_sub(1).min(w - 1);
                        mean += flat[sy * w + sx][c] * wx * wy;
                    }
                }
                let v = v + (v - mean / 16) * i64::from(g.sharpen_pct) / 100 + speck;
                pic.color[(y * w + x) * 4 + c] = ((v + 8) / 16).clamp(0, 255) as u8;
            }
            pic.color[(y * w + x) * 4 + 3] = 255;
        }
    }
}

/// The glyph of a picture `height` pixels high: the strategic icon `icon` (`side x side` straight
/// RGBA, the 64 x 64 of `assets/icons`) filtered down by area to `height * pct / 100` pixels square.
/// In the two colours of `badge`: what is light in the icon the disc's, what is dark the sign's.
/// `(side, rgba)`.
pub fn glyph_pixels(
    icon: &[u8],
    icon_side: u32,
    height: u32,
    pct: u8,
    badge: &sf_data::pictures::Badge,
) -> (u32, Vec<u8>) {
    let side = glyph_side(height, pct);
    let img: Vec<[u8; 4]> = icon
        .chunks_exact(4)
        .map(|p| [p[0], p[1], p[2], p[3]])
        .collect();
    let mut out = resample(
        &img,
        icon_side,
        (0, 0, icon_side, icon_side),
        side,
        side,
        (0, 0, side, side),
    );
    let (disc, sign) = (badge.disc, badge.sign);
    for p in out.chunks_exact_mut(4) {
        let l =
            (77 * i64::from(p[0]) + 150 * i64::from(p[1]) + 29 * i64::from(p[2])) * 4096 / 65280;
        let mix = |s: u8, d: u8| lerp(i64::from(s), i64::from(d), l) as u8;
        p[0] = mix(sign.0, disc.0);
        p[1] = mix(sign.1, disc.1);
        p[2] = mix(sign.2, disc.2);
    }
    (side, out)
}

/// The side of the glyph of a picture `height` pixels high.
fn glyph_side(height: u32, pct: u8) -> u32 {
    (height * u32::from(pct) / 100).max(1)
}

/// Where the glyph of a picture `height` high lies: its top-left corner, one pixel per 44 of height in
/// from the left edge and `up_pct` of the height (at least that pixel) over the lower one.
pub fn glyph_at(height: u32, side: u32, up_pct: u8) -> (u32, u32) {
    let pad = (height / 44).max(1);
    let up = (height * u32::from(up_pct) / 100).max(pad);
    (pad, height.saturating_sub(side + up))
}

/// Bakes the role's strategic icon at the left of `pic` (WP11.17h fix round): the
/// glyph over the picture, and the team mask cleared under it (so the player's tint does not lie
/// over the sign). See [`glyph_pixels`].
pub fn bake_glyph(pic: &mut Picture, icon: &[u8], icon_side: u32, recipe: &Recipe) {
    let (side, g) = glyph_pixels(icon, icon_side, pic.height, recipe.glyph_pct, &recipe.badge);
    let (gx, gy) = glyph_at(pic.height, side, recipe.glyph_up_pct);
    for y in 0..side.min(pic.height - gy) {
        for x in 0..side.min(pic.width - gx) {
            let s = ((y * side + x) * 4) as usize;
            let top = [g[s], g[s + 1], g[s + 2], g[s + 3]];
            if top[3] == 0 {
                continue;
            }
            let at = (((gy + y) * pic.width + gx + x) * 4) as usize;
            let under = [
                pic.color[at],
                pic.color[at + 1],
                pic.color[at + 2],
                pic.color[at + 3],
            ];
            pic.color[at..at + 4].copy_from_slice(&over(top, under));
            let keep = 255 - u32::from(top[3]);
            pic.mask[at + 3] = (u32::from(pic.mask[at + 3]) * keep / 255) as u8;
        }
    }
}

/// Mean HSV-style saturation of the opaque-enough pixels (alpha at least 128), in 1/1000:
/// `(max - min) / max` per pixel.
pub fn mean_saturation(rgba: &[u8]) -> u32 {
    let (mut sum, mut n) = (0u64, 0u64);
    for p in rgba.chunks_exact(4) {
        if p[3] < 128 {
            continue;
        }
        let mx = u64::from(p[0].max(p[1]).max(p[2]));
        let mn = u64::from(p[0].min(p[1]).min(p[2]));
        sum += ((mx - mn) * 1000).checked_div(mx).unwrap_or(0);
        n += 1;
    }
    sum.checked_div(n).unwrap_or(0) as u32
}

/// The light of the pictures: the colours of the recipe's preset times its exposure, its own sun
/// direction.
pub fn picture_lighting(recipe: &Recipe, preset: &sf_data::light_look::LightParams) -> Lighting {
    let mut l = Lighting::from_params(preset);
    let (x, y, z) = recipe.sun_direction_pct;
    l.direction = Vec3::new(f32::from(x), f32::from(y), f32::from(z)) / 100.0;
    let k = f32::from(recipe.exposure_pct) / 100.0;
    l.color *= k;
    let sky = k * f32::from(recipe.ambient_pct) / 100.0;
    l.ambient *= sky;
    l.ambient_ground *= sky;
    l
}

/// The light from behind alone, with the muting of the team colour of `l`.
fn back_lighting(recipe: &Recipe, l: Lighting) -> Lighting {
    let b = &recipe.back_light;
    let (x, y, z) = b.direction_pct;
    let (r, g, bl) = b.color_pct;
    Lighting {
        direction: Vec3::new(f32::from(x), f32::from(y), f32::from(z)) / 100.0,
        color: Vec3::new(f32::from(r), f32::from(g), f32::from(bl)) / 100.0,
        ambient: Vec3::ZERO,
        ambient_ground: Vec3::ZERO,
        ..l
    }
}

/// One generated picture: its manifest entry and the PNG bytes of each size of the recipe.
#[derive(Clone, Debug)]
pub struct Made {
    pub entry: sf_data::pictures::Entry,
    /// `(file name, png bytes, picture)` per size, in the order of [`Recipe::all_sizes`]: the portrait last.
    pub files: Vec<(String, Vec<u8>, Picture)>,
    /// Where the model with its rim and its ground shadow is in each of them, `(x0, y0, x1, y1)`: a
    /// finished picture has no see-through pixel to measure it by.
    pub boxes: Vec<(u32, u32, u32, u32)>,
}

/// Renders every picture the shipped definitions ask for, from the files under `assets`, with the
/// recipe and light presets on disk there. `adapter` chooses the GPU.
pub fn generate(
    assets: &std::path::Path,
    adapter: &sf_render::GpuOptions,
    only: Option<&str>,
) -> Result<Vec<Made>, String> {
    use sf_data::pictures as p;
    let recipe_text = std::fs::read_to_string(assets.join(p::RECIPE_FILE))
        .map_err(|e| format!("{}: {e}", p::RECIPE_FILE))?;
    let recipe = Recipe::parse(&recipe_text).map_err(|e| format!("{}: {e}", p::RECIPE_FILE))?;
    let lights_text = std::fs::read_to_string(assets.join("config/light_look.ron"))
        .map_err(|e| format!("light_look.ron: {e}"))?;
    let lights = sf_data::light_look::LightLook::parse(&lights_text)?;
    let light = p::light_text(&recipe, &lights)?;
    let preset = lights.preset(&recipe.light).expect("light_text found it");
    let defs = sf_data::units::UnitDefs::load(&assets.join("config"), assets)
        .map_err(|e| e.to_string())?;
    // The cards and the portraits: the same steps with another camera, size and cut.
    let upright = recipe.for_portrait();
    let screen = |r: &Recipe| {
        let (w, h) = render_size(r);
        Renderer::headless(w, h, adapter).map_err(|e| e.to_string())
    };
    // One headless renderer exists at a time (`HeadlessSlot`): the card's is dropped before the portrait's is made.
    println!("adapter: {}", screen(&recipe)?.adapter_summary());
    let mut out = Vec::new();
    for w in p::wanted(&defs) {
        if only.is_some_and(|o| !o.split(',').any(|o| o == w.file)) {
            continue;
        }
        let path = assets.join(&w.model);
        let model = sf_render::glb::load_glb_file(&path, &sf_render::glb::AxisConvention::ENGINE)
            .map_err(|e| format!("{}: {e:?}", w.model))?;
        let figure = w.category == sf_data::units::Category::Infantry;
        let heads = match figure {
            true => head_joints(&std::fs::read(&path).map_err(|e| format!("{}: {e}", w.model))?),
            false => Vec::new(),
        };
        let mut focus_pct = recipe.portrait.front_focus_pct;
        let mut files = Vec::new();
        let mut boxes = Vec::new();
        let top = recipe.crop_pct(&w.role, w.category);
        let glyph = recipe.glyph(&w);
        let icon = match &glyph {
            Some(g) => {
                let img =
                    sf_render::image::read_png(&assets.join(g)).map_err(|e| format!("{g}: {e}"))?;
                if img.width != img.height {
                    return Err(format!("{g}: not square"));
                }
                Some(img)
            }
            None => None,
        };
        let cut = recipe.portrait_cut(&w.role, w.category);
        for (r, cut) in [(&recipe, Cut::Nothing), (&upright, cut)] {
            let lighting = picture_lighting(r, &preset.light);
            let mut shown = std::borrow::Cow::Borrowed(&model);
            let turn = recipe.portrait.turn_of(&w.file);
            if turn != 0 && r.sizes.contains(&recipe.portrait.size) {
                shown = std::borrow::Cow::Owned(turned(shown.into_owned(), turn));
            }
            if figure && r.smooth_deg > 0 {
                shown = std::borrow::Cow::Owned(smoothed(&shown, r.smooth_deg));
            }
            let drawn = {
                let mut renderer = screen(r)?;
                draw(&mut renderer, &shown, r, lighting).map_err(|e| e.to_string())?
            };
            let top = r.crop_pct(&w.role, w.category);
            for &(sw, sh) in &r.sizes {
                let size = (u32::from(sw), u32::from(sh));
                let (mut pic, placed) = finish_placed(&drawn, r, size, top, cut)
                    .ok_or_else(|| format!("{}: nothing drawn", w.model))?;
                if (sw, sh) == recipe.portrait.size {
                    focus_pct = focus_of(&shown, r, &heads, &placed).unwrap_or(focus_pct);
                }
                let cut_out = alpha_box(pic.width, pic.height, &pic.color);
                stage(&mut pic, r, w.faction, (&w.role, &w.file));
                if let Some(img) = icon.as_ref().filter(|_| r.glyph_pct > 0) {
                    bake_glyph(&mut pic, &img.pixels, img.width, r);
                }
                let png = sf_render::texture::encode_png(pic.width, pic.height * 2, &pic.stacked());
                files.push((p::picture_file(&w.file, (sw, sh)), png, pic));
                boxes.extend(cut_out);
            }
        }
        let hash = p::input_hash_on_disk(
            assets,
            &recipe_text,
            &light,
            top,
            &w.model,
            glyph.as_deref(),
        )?;
        let pngs = files
            .iter()
            .map(|(_, png, _)| p::hash_text(p::file_hash(png)))
            .collect();
        out.push(Made {
            entry: p::Entry {
                role: w.role,
                faction: w.faction,
                model: w.model,
                file: w.file,
                inputs: p::hash_text(hash),
                pngs,
                focus_pct,
            },
            files,
            boxes,
        });
    }
    Ok(out)
}

/// The middle of the heads of `model` in the portrait of `recipe` that the post step laid as `placed`, percent from
/// the left; `None` without a head.
fn focus_of(model: &LoadedModel, recipe: &Recipe, heads: &[u8], placed: &Placed) -> Option<u8> {
    let (w, h) = render_size(recipe);
    let view = camera(model, recipe, w as f32 / h as f32)?;
    let (lo, hi) = heads_across(model, heads, view, w)?;
    let middle = placed.across((lo + hi) * 0.5) * 100.0 / f32::from(recipe.largest().0);
    Some(middle.round().clamp(0.0, 100.0) as u8)
}

/// The text of `pictures.ron` for `entries`.
pub fn manifest_text(entries: &[sf_data::pictures::Entry]) -> String {
    let mut s = String::from(
        "// The build pictures (WP11.17h, docs/pipeline/hud_pictures.md). Written by\n\
         // `cargo run -p sf_icon_gen -- --pictures`; do not edit by hand. `inputs` is the hash of what the\n\
         // picture was made from (the model, the images it names, recipe.ron, the light preset and the\n\
         // crop); `pngs` the hash of each file as written, the cards' sizes and then the portrait's:\n\
         // sf_asset_check fails when either no longer matches the files. `focus_pct`: where across the\n\
         // portrait the head or the front is, for a frame narrower than the picture.\n(\n    pictures: [\n",
    );
    for e in entries {
        let pngs: Vec<String> = e.pngs.iter().map(|h| format!("\"{h}\"")).collect();
        s.push_str(&format!(
            "        (role: \"{}\", faction: {:?}, model: \"{}\", file: \"{}\", inputs: \"{}\", pngs: [{}], focus_pct: {}),\n",
            e.role,
            e.faction,
            e.model,
            e.file,
            e.inputs,
            pngs.join(", "),
            e.focus_pct
        ));
    }
    s.push_str("    ],\n)\n");
    s
}

/// `top` over an opaque `bottom`, both sRGB bytes, blended in linear light as the UI does on an sRGB
/// target.
fn over_opaque(top: [u8; 4], bottom: [u8; 3]) -> [u8; 3] {
    let a = f32::from(top[3]) / 255.0;
    let mut out = [0u8; 3];
    for c in 0..3 {
        let v = linear(top[c]) * a + linear(bottom[c]) * (1.0 - a);
        out[c] = sf_render::grade::linear_to_srgb8(v);
    }
    out
}

/// A picture as a tile shows it: on `well` (sRGB), its mask times `tint` (sRGB) over it.
pub fn composite(p: &Picture, well: [u8; 3], tint: [u8; 3]) -> Vec<[u8; 3]> {
    (0..(p.width * p.height) as usize)
        .map(|i| {
            let c = &p.color[i * 4..i * 4 + 4];
            let m = &p.mask[i * 4..i * 4 + 4];
            let base = over_opaque([c[0], c[1], c[2], c[3]], well);
            let tinted: [u8; 3] = std::array::from_fn(|k| {
                sf_render::grade::linear_to_srgb8(linear(m[k]) * linear(tint[k]))
            });
            over_opaque([tinted[0], tinted[1], tinted[2], m[3]], base)
        })
        .collect()
}

/// The contact sheet of `pictures` (name, picture): per picture its pixels at 1:1 and the same
/// at `zoom` times (each pixel a block; 0 = not again), on `well`, the team area in `tint`; `per_row` in a row.
/// Returns width, height and RGBA.
pub fn contact_sheet(
    pictures: &[(String, Picture)],
    well: [u8; 3],
    tint: [u8; 3],
    (zoom, per_row): (u32, u32),
) -> (u32, u32, Vec<u8>) {
    const GAP: u32 = 8;
    let (pw, ph) = pictures
        .first()
        .map_or((240, 176), |(_, p)| (p.width, p.height));
    let cell_w = GAP + pw + GAP + (zoom * pw + GAP) * zoom.min(1);
    let cell_h = GAP + zoom.max(1) * ph + GAP;
    let rows = (pictures.len() as u32).div_ceil(per_row).max(1);
    let (w, h) = (cell_w * per_row, cell_h * rows);
    let back = [44u8, 44, 40];
    let mut rgba: Vec<u8> = (0..w * h)
        .flat_map(|_| [back[0], back[1], back[2], 255])
        .collect();
    let mut put = |x: u32, y: u32, c: [u8; 3]| {
        let at = ((y * w + x) * 4) as usize;
        rgba[at..at + 3].copy_from_slice(&c);
    };
    for (n, (_, p)) in pictures.iter().enumerate() {
        let (cx, cy) = ((n as u32 % per_row) * cell_w, (n as u32 / per_row) * cell_h);
        let px = composite(p, well, tint);
        for y in 0..p.height {
            for x in 0..p.width {
                let c = px[(y * p.width + x) as usize];
                put(cx + GAP + x, cy + GAP + y, c);
                for dy in 0..zoom {
                    for dx in 0..zoom {
                        put(
                            cx + 2 * GAP + pw + x * zoom + dx,
                            cy + GAP + y * zoom + dy,
                            c,
                        );
                    }
                }
            }
        }
    }
    (w, h, rgba)
}

#[cfg(test)]
mod tests;
