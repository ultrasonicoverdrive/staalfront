//! WP11.11g: cutout (alpha-tested) foliage on the GPU, and the wind that sways it, on hand-built GLBs.
//!
//! * The loader reads `alphaMode` `MASK` + `alphaCutoff` and `COLOR_0` alpha as the sway weight, and
//!   refuses what cannot be drawn (cutoff out of range, no texture, an opaque texture in the same part).
//! * The cutout pipeline drops the texels under the cutoff (the background shows through), draws both
//!   faces and lights a leaf by the normal of its crown turned to the viewer.
//! * The sun shadow of a leaf card has the holes of the card, and sways with it.
//! * The wind moves a vertex by its weight (the picture agrees with `foliage::sway_offset`), a vertex
//!   without a weight stays put, a calm wind is the still picture.
//! * MSAA 4: accepted by validation, alpha to coverage anti-aliases the leaf edge, 4 then 1 is the old
//!   picture. Goldens of a small grove at 1 and 4 samples with its shadow.
//!
//! Regenerate the goldens with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test foliage_gpu`; the
//! pictures of the PR with `SF_SAVE_SHOTS=<dir>`.

use std::collections::BTreeSet;
use std::path::PathBuf;

use glam::{Mat4, Vec3};
use sf_data::foliage_look::{Cost, FoliageLook};
use sf_data::light_look::LightLook;
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::foliage::{WindFrame, sway_offset};
use sf_render::glb::writer::{self, Colors, Image, Node, Prim, Scene};
use sf_render::glb::{self, AxisConvention, GlbError, LoadedModel, load_glb};
use sf_render::image::{self, Rgba8, Tolerance, compare};
use sf_render::model::{BUILTIN_MESHES, MeshId};
use sf_render::scene::{Instance, Lighting, MeshKind, SceneObject};
use sf_render::sun_shadow::SunShadow;
use sf_render::{
    FrameView, Frustum, GpuOptions, Instancer, ModelSet, Motion, Renderer, Style, texture,
};

const SIZE: u32 = 64;
const BIG: u32 = 256;

const TOLERANCE: Tolerance = Tolerance {
    channel: 16,
    max_ratio: 0.03,
};

fn renderer_of(w: u32, h: u32) -> Renderer {
    let mut r = Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_background([0, 0, 0]);
    r
}

// ---------------------------------------------------------------------------------------------
// Hand-built models

const LEAF: [u8; 3] = [40, 170, 40];
const MAGENTA: [u8; 3] = [255, 0, 255];

fn png(width: u32, height: u32, texel: impl Fn(u32, u32) -> [u8; 4]) -> Image {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            rgba.extend_from_slice(&texel(x, y));
        }
    }
    Image::Embedded {
        bytes: texture::encode_png(width, height, &rgba),
        mime: "image/png".into(),
    }
}

/// A leaf disc (radius 26 texels, alpha 255), a ring round it (radius 26 to 29, alpha 100, in the leaf's
/// own colour: a texture is filtered, so the ring must not have a colour of its own) and
/// transparent magenta outside, so a texel that was not dropped shows in the picture.
fn disc_image() -> Image {
    png(64, 64, |x, y| {
        let (dx, dy) = (x as f32 + 0.5 - 32.0, y as f32 + 0.5 - 32.0);
        let r = (dx * dx + dy * dy).sqrt();
        if r < 26.0 {
            [LEAF[0], LEAF[1], LEAF[2], 255]
        } else if r < 29.0 {
            [LEAF[0], LEAF[1], LEAF[2], 100]
        } else {
            [MAGENTA[0], MAGENTA[1], MAGENTA[2], 0]
        }
    })
}

/// The left half leaf (alpha 255), the right half transparent magenta.
fn halves_image() -> Image {
    png(64, 64, |x, _| {
        if x < 32 {
            [LEAF[0], LEAF[1], LEAF[2], 255]
        } else {
            [MAGENTA[0], MAGENTA[1], MAGENTA[2], 0]
        }
    })
}

/// A card of `s` in -1..1 across and `t` in 0..2 up, laid out by `at(s, t)` with the normal `normal`
/// (counter-clockwise from the normal's side), `u = (s + 1) / 2`, `v = 1 - t / 2`. With `weights` the
/// sway weight (`COLOR_0` alpha) is `t / 2`.
fn card(at: impl Fn(f32, f32) -> [f32; 3], normal: [f32; 3], weights: bool) -> Prim {
    let corners = [(-1.0, 0.0), (1.0, 0.0), (1.0, 2.0), (-1.0, 2.0)];
    let colors = weights.then(|| {
        Colors::U8(
            corners
                .iter()
                .map(|&(_, t)| [255, 255, 255, (t * 127.5) as u8])
                .collect(),
        )
    });
    Prim {
        positions: corners.iter().map(|&(s, t)| at(s, t)).collect(),
        normals: vec![normal; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        material: 0,
        uvs: Some(
            corners
                .iter()
                .map(|&(s, t)| [(s + 1.0) / 2.0, 1.0 - t / 2.0])
                .collect(),
        ),
        colors,
        ..Prim::default()
    }
}

/// A model with one part `leaf` holding `prim`; `mask` makes material 0 `alphaMode` `MASK` (with the
/// cutoff when given).
fn model_scene(prim: Prim, image: Image, mask: Option<Option<f32>>) -> Scene {
    let nodes = vec![
        Node {
            name: "m_LOD0".into(),
            children: vec![1],
            ..Node::default()
        },
        Node {
            name: "leaf_LOD0".into(),
            children: vec![2],
            ..Node::default()
        },
        Node {
            name: "leaf_mesh_LOD0".into(),
            prim: Some(prim),
            ..Node::default()
        },
    ];
    Scene {
        materials: vec![("leaves".into(), [1.0; 3])],
        nodes,
        roots: vec![0],
        version: "2.0".into(),
        images: vec![image],
        base_textures: vec![(0, 0)],
        masks: mask.into_iter().map(|c| (0, c)).collect(),
        ..Scene::default()
    }
}

fn front_card(weights: bool) -> Prim {
    card(|s, t| [s, t, 0.0], [0.0, 0.0, 1.0], weights)
}

fn load(s: &Scene) -> Result<LoadedModel, GlbError> {
    load_glb(&writer::write(s), &AxisConvention::ENGINE)
}

fn cutout_card(cutoff: Option<f32>) -> LoadedModel {
    load(&model_scene(front_card(true), disc_image(), Some(cutoff))).unwrap()
}

// ---------------------------------------------------------------------------------------------
// The loader

#[test]
fn the_loader_reads_the_cutoff_and_the_sway_weights() {
    let m = cutout_card(Some(0.3));
    let mesh = &m.levels[0].parts[0].mesh;
    assert!(mesh.is_cutout());
    assert_eq!(mesh.foliage.len(), mesh.vertices.len());
    // Corners (-1,0), (1,0), (1,2), (-1,2): weight t / 2 in `COLOR_0` alpha (a u8: 0 and 255).
    let want = [0.0, 0.0, 1.0, 1.0];
    for (f, w) in mesh.foliage.iter().zip(want) {
        assert_eq!(f[1], 0.3, "the file's alphaCutoff");
        assert!((f[0] - w).abs() < 1e-6, "{f:?} vs {w}");
    }
    // The glTF default cutoff is 0.5.
    let m = cutout_card(None);
    assert!(
        m.levels[0].parts[0]
            .mesh
            .foliage
            .iter()
            .all(|f| f[1] == 0.5)
    );
    // An alpha texture on an OPAQUE material is the team mask: it loads and is no foliage.
    let plain = load(&model_scene(front_card(false), disc_image(), None)).unwrap();
    assert!(!plain.levels[0].parts[0].mesh.is_cutout());
}

#[test]
fn without_colour_alpha_there_is_no_sway() {
    // No COLOR_0 at all: weight 0 everywhere.
    let none = load(&model_scene(front_card(false), disc_image(), Some(None))).unwrap();
    let mesh = &none.levels[0].parts[0].mesh;
    assert!(mesh.foliage.iter().all(|f| *f == [0.0, 0.5]));
    // A VEC3 COLOR_0 (it reads as alpha 1, but it has no alpha channel): weight 0 as well.
    let mut prim = front_card(false);
    prim.colors = Some(Colors::F32(vec![[1.0; 3]; 4]));
    let vec3 = load(&model_scene(prim, disc_image(), Some(None))).unwrap();
    let mesh = &vec3.levels[0].parts[0].mesh;
    assert!(mesh.foliage.iter().all(|f| f[0] == 0.0));
}

#[test]
fn the_loader_refuses_what_cannot_be_drawn() {
    let range = FoliageLook::embedded().cutout;
    let err = |s: &Scene| load(s).unwrap_err().to_string();
    // A cutoff outside foliage_look.ron's range, on both sides; its ends are fine.
    for bad in [0.0, range.cutoff_min - 0.01, range.cutoff_max + 0.01, 1.0] {
        let m = err(&model_scene(
            front_card(true),
            disc_image(),
            Some(Some(bad)),
        ));
        assert!(
            m.contains("alphaCutoff") && m.contains("foliage_look.ron"),
            "{bad}: {m}"
        );
    }
    for ok in [range.cutoff_min, range.cutoff_max] {
        let s = model_scene(front_card(true), disc_image(), Some(Some(ok)));
        assert!(load(&s).is_ok(), "{ok}");
    }
    // MASK needs the texture's alpha.
    let mut s = model_scene(front_card(false), disc_image(), Some(None));
    s.base_textures.clear();
    s.images.clear();
    s.nodes[2].prim.as_mut().unwrap().uvs = None;
    let m = err(&s);
    assert!(m.contains("MASK but no base-colour texture"), "{m}");
    // BLEND with transparent texels stays refused, pointing at both ways out.
    let mut s = model_scene(front_card(false), disc_image(), None);
    s.blends = vec![0];
    let m = err(&s);
    assert!(m.contains("BLEND") && m.contains("MASK"), "{m}");
    // The team material cannot be MASK.
    let mut s = model_scene(front_card(false), disc_image(), Some(None));
    s.materials[0].0 = "team".into();
    s.base_textures.clear();
    s.images.clear();
    s.nodes[2].prim.as_mut().unwrap().uvs = None;
    assert!(err(&s).contains("MASK"), "{}", err(&s));
}

#[test]
fn a_part_is_cutout_or_opaque_textured_never_both() {
    // Two materials on one texture: 0 MASK, 1 OPAQUE (the alpha would be coverage and team mask).
    let mut a = front_card(true);
    a.material = 0;
    let mut b = front_card(false);
    b.material = 1;
    for (first, second) in [(a.clone(), b.clone()), (b, a)] {
        let mut s = model_scene(first, disc_image(), Some(None));
        s.nodes[1].children.push(3);
        s.nodes.push(Node {
            name: "more_mesh_LOD0".into(),
            prim: Some(second),
            ..Node::default()
        });
        s.materials.push(("bark".into(), [1.0; 3]));
        s.base_textures.push((1, 0));
        let m = load(&s).unwrap_err().to_string();
        assert!(m.contains("cutout") && m.contains("one part"), "{m}");
    }
}

#[test]
fn a_team_vertex_in_a_cutout_part_is_never_dropped() {
    // The team primitive before the leaves (the vertices already in the part get cutoff 0) and after
    // them (it is pushed with cutoff 0): two code paths of the loader.
    for (order, want) in [
        (vec![3, 2], [0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 0.5]),
        (vec![2, 3], [0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0]),
    ] {
        let mut team = front_card(false);
        team.material = 1;
        team.uvs = None;
        let mut s = model_scene(front_card(true), disc_image(), Some(None));
        s.nodes[1].children = order;
        s.nodes.push(Node {
            name: "team_mesh_LOD0".into(),
            prim: Some(team),
            ..Node::default()
        });
        s.materials.push(("team".into(), [1.0; 3]));
        let m = load(&s).unwrap();
        let mesh = &m.levels[0].parts[0].mesh;
        assert_eq!(mesh.vertices.len(), 8);
        assert!(mesh.is_cutout());
        let cutoffs: Vec<f32> = mesh.foliage.iter().map(|f| f[1]).collect();
        assert_eq!(cutoffs, want);
        assert_eq!(mesh.uvs.len(), 8);
    }
}

// ---------------------------------------------------------------------------------------------
// The picture

/// Draw `model` once with `at`, orthographic from `eye` towards `(0, 1, 0)`, `1.3` m to the view's edge.
fn draw_with(r: &mut Renderer, model: &LoadedModel, eye: Vec3, at: Mat4) -> Rgba8 {
    let set = glb::model_set(std::slice::from_ref(model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::new(0.0, 1.0, 0.0), Vec3::Y);
    let proj = glam::camera::rh::proj::directx::orthographic(-1.3, 1.3, -1.3, 1.3, 0.1, 40.0);
    r.set_view_proj(proj * view);
    r.set_mesh_instances(
        MeshId(BUILTIN_MESHES as u16),
        &[Instance {
            model: at.to_cols_array_2d(),
            color: [1.0; 4],
        }],
    );
    r.render_to_image().unwrap()
}

fn front_view(r: &mut Renderer, model: &LoadedModel) -> Rgba8 {
    draw_with(r, model, Vec3::new(0.0, 1.0, 10.0), Mat4::IDENTITY)
}

fn rgb(img: &Rgba8, x: u32, y: u32) -> [u8; 3] {
    let p = img.pixel(x, y);
    [p[0], p[1], p[2]]
}

/// Pixel of the world point `(x, y)` of the front view (the card in the plane `z = 0`).
fn at_px(x: f32, y: f32) -> (u32, u32) {
    let half = 1.3;
    (
        ((x / half * 0.5 + 0.5) * SIZE as f32) as u32,
        ((0.5 - (y - 1.0) / half * 0.5) * SIZE as f32) as u32,
    )
}

fn is_leaf_green(p: [u8; 3]) -> bool {
    p[1] > p[0] + 40 && p[1] > p[2] + 40
}

#[test]
fn dropped_texels_show_what_is_behind_and_kept_ones_the_leaf() {
    let mut r = renderer_of(SIZE, SIZE);
    let img = front_view(&mut r, &cutout_card(None));
    // The disc's middle is leaf; the corner of the card (transparent magenta) is the background.
    let (cx, cy) = at_px(0.0, 1.0);
    assert!(is_leaf_green(rgb(&img, cx, cy)), "{:?}", rgb(&img, cx, cy));
    let (kx, ky) = at_px(-0.9, 0.1);
    assert_eq!(rgb(&img, kx, ky), [0, 0, 0], "the corner is dropped");
    // No pixel of the picture is magenta: a dropped texel (alpha 0) is gone, not tinted.
    for y in 0..SIZE {
        for x in 0..SIZE {
            let p = rgb(&img, x, y);
            assert!(
                !(p[0] > 60 && p[2] > 60 && p[1] < 30),
                "magenta ({x}, {y}): {p:?}"
            );
        }
    }
}

#[test]
fn the_cutoff_of_the_file_decides_which_texels_stay() {
    let mut r = renderer_of(SIZE, SIZE);
    // The ring has alpha 100 / 255 = 0.39: kept under cutoff 0.3, dropped under 0.5.
    let kept = front_view(&mut r, &cutout_card(Some(0.3)));
    let dropped = front_view(&mut r, &cutout_card(Some(0.5)));
    let lit = |img: &Rgba8| {
        (0..SIZE)
            .flat_map(|y| (0..SIZE).map(move |x| (x, y)))
            .filter(|&(x, y)| rgb(img, x, y) != [0, 0, 0])
            .count()
    };
    // The ring is 3 texels wide round a disc of 26, about 520 texels, which at 49 pixels on 64 texels
    // are about 300 pixels.
    let (a, b) = (lit(&kept), lit(&dropped));
    assert!(
        a > b + 100,
        "the ring shows at cutoff 0.3 ({a} pixels) and not at 0.5 ({b})"
    );
}

/// Draw `model` at the origin from `eye` towards `(0, 1, 0)` with a perspective camera that shows `1.3` m to the
/// view's edge at 10 m: the shader's eye is the point the picture is taken from, as in the game.
fn perspective_view(r: &mut Renderer, model: &LoadedModel, eye: Vec3) -> Rgba8 {
    let set = glb::model_set(std::slice::from_ref(model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::new(0.0, 1.0, 0.0), Vec3::Y);
    let fov = 2.0 * (1.3f32 / 10.0).atan();
    let proj = glam::camera::rh::proj::directx::perspective(fov, 1.0, 0.1, 40.0);
    r.set_view_proj(proj * view);
    r.set_mesh_instances(
        MeshId(BUILTIN_MESHES as u16),
        &[Instance {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            color: [1.0; 4],
        }],
    );
    r.render_to_image().unwrap()
}

#[test]
fn both_faces_are_drawn_and_the_normal_of_the_crown_is_turned_to_the_viewer() {
    let mut r = renderer_of(SIZE, SIZE);
    // The sun travels along -z: it lights a normal that points to +z (1.1 against the ambient 0.1).
    r.set_lighting(Lighting {
        direction: Vec3::new(0.0, 0.0, -1.0),
        color: Vec3::ONE,
        ambient: Vec3::splat(0.1),
        ambient_ground: Vec3::splat(0.1),
        ..Lighting::default()
    });
    let (cx, cy) = at_px(0.0, 1.0);
    let (front_eye, back_eye) = (Vec3::new(0.0, 1.0, 10.0), Vec3::new(0.0, 1.0, -10.0));
    // The leaves carry the normal of the crown, not of the card: whether the normal points to the viewer says which
    // light a leaf gets, and which face of the card is seen says nothing. `sun` is the card's normal sign.
    let seen = |r: &mut Renderer, sign: f32, eye: Vec3| {
        let prim = card(|s, t| [s, t, 0.0], [0.0, 0.0, sign], true);
        let model = load(&model_scene(prim, disc_image(), Some(None))).unwrap();
        rgb(&perspective_view(r, &model, eye), cx, cy)
    };
    let lit = |p: [u8; 3]| is_leaf_green(p) && p[1] > 150;
    let dim = |p: [u8; 3]| is_leaf_green(p) && p[1] > 10 && p[1] < 80;
    // A normal to +z (the sun side): bright from the front; from behind it points away from the viewer, is turned
    // to -z and gets the ambient only.
    let (a, b) = (seen(&mut r, 1.0, front_eye), seen(&mut r, 1.0, back_eye));
    assert!(lit(a), "+z normal seen from +z: {a:?}");
    assert!(dim(b), "+z normal seen from -z: {b:?}");
    // A normal to -z (the crown turns its back to the sun): the face the viewer sees at +z is lit all the same,
    // because the normal points away from the viewer and is turned to him; from -z it points at the viewer and
    // stays, so it is dim. The flip of the back face (the old rule) says the opposite.
    let (c, d) = (seen(&mut r, -1.0, front_eye), seen(&mut r, -1.0, back_eye));
    assert!(dim(d), "-z normal seen from -z: {d:?}");
    assert!(lit(c), "-z normal seen from +z: {c:?}");
}

#[test]
fn a_model_without_sway_weights_does_not_move_in_the_wind() {
    let mut strong = FoliageLook::embedded();
    strong.wind.strength_m = 1.0;
    strong.wind.direction_deg = 0.0;
    let mut r = renderer_of(SIZE, SIZE);
    let still = load(&model_scene(front_card(false), disc_image(), Some(None))).unwrap();
    let calm = front_view(&mut r, &still);
    r.set_wind(WindFrame::new(&strong, 0.4, 0.0));
    let windy = front_view(&mut r, &still);
    assert!(calm.pixels == windy.pixels, "weight 0 stays, bit for bit");
}

/// The mean x (pixels) of the leaf-green pixels in the rows of the world heights `y0..y1`.
fn mean_x(img: &Rgba8, y0: f32, y1: f32) -> f32 {
    let (_, top) = at_px(0.0, y1);
    let (_, bottom) = at_px(0.0, y0);
    let (mut sum, mut n) = (0.0, 0.0);
    for y in top..=bottom {
        for x in 0..SIZE {
            if is_leaf_green(rgb(img, x, y)) {
                sum += x as f32;
                n += 1.0;
            }
        }
    }
    sum / n
}

#[test]
fn the_wind_moves_a_tip_as_the_cpu_says_and_leaves_the_foot_alone() {
    let mut look = FoliageLook::embedded();
    look.wind.direction_deg = 0.0; // along +x: screen right in the front view
    look.wind.strength_m = 0.6;
    look.wind.droop = 0.0;
    look.wind.flutter = 0.0;
    let mut r = renderer_of(SIZE, SIZE);
    let model = cutout_card(None);
    let calm = front_view(&mut r, &model);
    // The time of the strongest lean at the probe (the CPU function the shader copies).
    let probe = Vec3::new(0.0, 1.7, 0.0);
    let (mut best_t, mut best) = (0.0, f32::MIN);
    for i in 0..200 {
        let t = f64::from(i) * 0.05;
        let o = sway_offset(&WindFrame::new(&look, t, 0.0), probe, 1.7 / 2.0).x;
        if o > best {
            (best_t, best) = (t, o);
        }
    }
    assert!(best > 0.3, "the strongest push at the probe: {best}");
    let frame = WindFrame::new(&look, best_t, 0.0);
    r.set_wind(frame);
    let windy = front_view(&mut r, &model);
    let per_m = SIZE as f32 / 2.6;
    for (y0, y1) in [(1.5, 1.9), (1.0, 1.4), (0.2, 0.6)] {
        let yc = (y0 + y1) / 2.0;
        let want = sway_offset(&frame, Vec3::new(0.0, yc, 0.0), yc / 2.0).x * per_m;
        let got = mean_x(&windy, y0, y1) - mean_x(&calm, y0, y1);
        println!("rows {y0}..{y1}: moved {got:.2} px, the CPU says {want:.2} px");
        assert!((got - want).abs() < 1.5, "rows {y0}..{y1}: {got} vs {want}");
    }
    // The top moves a lot.
    let top = mean_x(&windy, 1.5, 1.9) - mean_x(&calm, 1.5, 1.9);
    assert!(top > 3.0, "the tip leans downwind: {top}");
}

// ---------------------------------------------------------------------------------------------
// The sun shadow

fn top_down(r: &mut Renderer, half: f32) {
    let view =
        glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 12.0, 0.0), Vec3::ZERO, Vec3::NEG_Z);
    let proj = glam::camera::rh::proj::directx::orthographic(-half, half, -half, half, 0.1, 30.0);
    r.set_view_proj(proj * view);
}

fn day_shadow() -> SunShadow {
    let look = LightLook::embedded();
    SunShadow::from_params(&look.preset("day").unwrap().shadow, &look.shadow_map)
}

/// The ground under a leaf card that stands in the plane `x = 0`, 0.5 m up (left half leaf, right half
/// hole), lit by a sun that travels (0.6, -0.8, 0): the shadow falls on `x = 0.75 y`.
fn shadow_picture(r: &mut Renderer, frame: WindFrame) -> Rgba8 {
    let leaf_plane = card(|s, t| [0.0, t, s], [1.0, 0.0, 0.0], true);
    let model = load(&model_scene(leaf_plane, halves_image(), Some(None))).unwrap();
    let set = glb::model_set(std::slice::from_ref(&model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    r.set_scene(&[SceneObject {
        mesh: MeshKind::Plane,
        transform: Mat4::from_scale(Vec3::new(30.0, 1.0, 30.0)),
        color: [0.5, 0.5, 0.5],
    }]);
    r.set_lighting(Lighting {
        direction: Vec3::new(0.6, -0.8, 0.0),
        ..Lighting::default()
    });
    r.set_sun_shadow(Some(day_shadow()));
    r.set_wind(frame);
    top_down(r, 4.0);
    r.set_mesh_instances(
        MeshId(BUILTIN_MESHES as u16),
        &[Instance {
            model: Mat4::from_translation(Vec3::new(0.0, 0.5, 0.0)).to_cols_array_2d(),
            color: [1.0; 4],
        }],
    );
    r.render_to_image().unwrap()
}

/// Brightness of the ground at a world point of the top-down view (centre (0, 0), 4 m to the edge,
/// screen right +x, screen down +z).
fn ground_level(img: &Rgba8, x: f32, z: f32) -> f32 {
    let px = ((x / 4.0 * 0.5 + 0.5) * SIZE as f32) as u32;
    let py = ((z / 4.0 * 0.5 + 0.5) * SIZE as f32) as u32;
    let mut sum = 0.0;
    for dy in 0..3 {
        for dx in 0..3 {
            let p = img.pixel(px + dx - 1, py + dy - 1);
            sum += (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 3.0;
        }
    }
    sum / 9.0
}

#[test]
fn the_shadow_of_a_leaf_card_has_its_holes() {
    let mut r = renderer_of(SIZE, SIZE);
    let img = shadow_picture(&mut r, WindFrame::CALM);
    // z = -0.5 is the leaf half (u < 0.5): in shadow; z = +0.5 the hole: lit like the open ground.
    let leaf = ground_level(&img, 1.1, -0.5);
    let hole = ground_level(&img, 1.1, 0.5);
    let open = ground_level(&img, -2.0, -0.5);
    println!("shadow of the leaf {leaf:.1}, of the hole {hole:.1}, open ground {open:.1}");
    assert!(
        leaf < open * 0.85,
        "the leaf half casts a shadow: {leaf} vs {open}"
    );
    assert!(
        (hole - open).abs() < open * 0.05,
        "the hole casts none: {hole} vs {open}"
    );
    let stats = r.draw_stats();
    assert_eq!(stats.cutout_draw_calls, 1, "{stats:?}");
    assert!(
        stats.sun_shadow_draw_calls >= 2,
        "the ground and the cutout card went into the shadow map: {stats:?}"
    );
}

#[test]
fn the_shadow_sways_with_the_leaves() {
    let mut look = FoliageLook::embedded();
    look.wind.direction_deg = 0.0;
    look.wind.strength_m = 1.0;
    look.wind.droop = 0.0;
    let mut r = renderer_of(SIZE, SIZE);
    let calm = shadow_picture(&mut r, WindFrame::CALM);
    let tip = |f: &WindFrame| sway_offset(f, Vec3::new(0.0, 2.5, 0.0), 1.0).x;
    let frame = (0..200)
        .map(|i| WindFrame::new(&look, f64::from(i) * 0.05, 0.0))
        .max_by(|a, b| tip(a).total_cmp(&tip(b)))
        .unwrap();
    let windy = shadow_picture(&mut r, frame);
    // The shadow's far end (x = 0.75 * 2.5 = 1.9 m at the top) moves along +x with the tips.
    let moved = tip(&frame);
    assert!(moved > 0.3, "{moved}");
    let probe = 1.95 + moved * 0.5;
    let (c, w) = (
        ground_level(&calm, probe, -0.5),
        ground_level(&windy, probe, -0.5),
    );
    println!("ground at x {probe:.2}: calm {c:.1}, windy {w:.1}");
    assert!(w < c * 0.85, "the shadow moved with the leaves: {c} -> {w}");
}

// ---------------------------------------------------------------------------------------------
// MSAA

fn render_checked(r: &mut Renderer) -> Rgba8 {
    let scope = r
        .gpu()
        .device
        .push_error_scope(sf_render::wgpu::ErrorFilter::Validation);
    let img = r.render_to_image().expect("render");
    if let Some(e) = pollster::block_on(scope.pop()) {
        panic!("wgpu validation error: {e}");
    }
    img
}

fn distinct(img: &Rgba8) -> usize {
    let mut set = BTreeSet::new();
    for y in 0..img.height {
        for x in 0..img.width {
            set.insert(img.pixel(x, y));
        }
    }
    set.len()
}

#[test]
fn four_samples_are_accepted_and_alpha_to_coverage_softens_the_edge() {
    let model = cutout_card(None);
    let mut r = renderer_of(128, 128);
    // The 128-pixel view: the same card.
    let one = front_view(&mut r, &model);
    assert_eq!(r.set_msaa(4), 4);
    let scope = r
        .gpu()
        .device
        .push_error_scope(sf_render::wgpu::ErrorFilter::Validation);
    let a2c = front_view(&mut r, &model);
    if let Some(e) = pollster::block_on(scope.pop()) {
        panic!("wgpu validation error: {e}");
    }
    assert_eq!(r.draw_stats().cutout_draw_calls, 1);
    // Without alpha to coverage the discard decides per pixel, as at 1 sample.
    let mut hard = *r.foliage_look();
    hard.cutout.alpha_to_coverage = false;
    r.set_foliage_look(hard);
    let discard = front_view(&mut r, &model);
    let (n1, na, nd) = (distinct(&one), distinct(&a2c), distinct(&discard));
    println!("distinct colours: 1 sample {n1}, 4 samples a2c {na}, 4 samples discard {nd}");
    assert!(
        na >= nd + 4,
        "alpha to coverage gives the edge more shades: {na} vs {nd}"
    );
    // The same leaf: the middle of the card agrees with the single-sample picture.
    let (a, b) = (rgb(&one, 64, 64), rgb(&a2c, 64, 64));
    assert!(
        a.iter().zip(b).all(|(p, q)| p.abs_diff(q) <= 3),
        "{a:?} vs {b:?}"
    );
    // 4 then 1 is the old picture, bit for bit.
    assert_eq!(r.set_msaa(1), 1);
    let back = front_view(&mut r, &model);
    assert!(back.pixels == one.pixels, "4 then 1 is the picture of 1");
}

// ---------------------------------------------------------------------------------------------
// The grove: goldens at 1 and 4 samples, with its shadow

/// A tree: a trunk of two crossed bark cards (sway weight 0) and a crown of three crossed leaf cards
/// (weight from 0.2 at their foot to 1 at their top), one atlas: bark in the left 12 columns (opaque
/// brown), a transparent gap, a leaf blob with holes on the rest (alpha 255 inside, 0 outside, the leaf's
/// own colour everywhere so the mips do not bleed a foreign colour into the edge). The islands are
/// padded: the card's UVs stay inside them, because the sampler filters across an island's edge.
fn tree_model() -> LoadedModel {
    let atlas = png(64, 64, |x, y| {
        if x < 12 {
            return [90, 62, 38, 255];
        }
        let (dx, dy) = (
            (x as f32 + 0.5 - 42.0) / 20.0,
            (y as f32 + 0.5 - 32.0) / 30.0,
        );
        let hole = |cx: f32, cy: f32| {
            let (hx, hy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            hx * hx + hy * hy < 25.0
        };
        let inside = (dx * dx + dy * dy) < 1.0
            && !hole(34.0, 22.0)
            && !hole(46.0, 40.0)
            && !hole(38.0, 48.0);
        let shade = 120 + ((x * 7 + y * 13) % 60) as u8;
        [30, shade, 30, if inside { 255 } else { 0 }]
    });
    let mut prim = Prim {
        material: 0,
        uvs: Some(Vec::new()),
        colors: Some(Colors::U8(Vec::new())),
        ..Prim::default()
    };
    let mut quad = |yaw: f32, half: f32, y0: f32, y1: f32, uv: [f32; 4], w: [u8; 2]| {
        let (c, s) = (yaw.cos(), yaw.sin());
        let base = prim.positions.len() as u32;
        for (side, y, v, weight) in [
            (-1.0f32, y0, uv[3], w[0]),
            (1.0, y0, uv[3], w[0]),
            (1.0, y1, uv[1], w[1]),
            (-1.0, y1, uv[1], w[1]),
        ] {
            prim.positions.push([side * half * c, y, side * half * s]);
            prim.normals.push([-s, 0.0, c]);
            let u = if side < 0.0 { uv[0] } else { uv[2] };
            prim.uvs.as_mut().unwrap().push([u, v]);
            if let Some(Colors::U8(colors)) = &mut prim.colors {
                colors.push([255, 255, 255, weight]);
            }
        }
        prim.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };
    for k in 0..2 {
        let yaw = k as f32 * std::f32::consts::FRAC_PI_2;
        quad(yaw, 0.16, 0.0, 1.5, [0.03, 0.0, 0.15, 1.0], [0, 0]);
    }
    for (k, (y0, y1)) in [(0.9, 3.5), (1.3, 3.9), (1.7, 4.3)].into_iter().enumerate() {
        let yaw = k as f32 * std::f32::consts::FRAC_PI_3;
        quad(yaw, 1.5, y0, y1, [0.3125, 0.0, 0.96875, 1.0], [51, 255]);
    }
    load(&model_scene(prim, atlas, Some(Some(0.5)))).unwrap()
}

/// Five trees of different size and turn on a ground, the `day` light and shadow and the shipped wind
/// at `time_s`, seen from the south-east above.
fn grove(r: &mut Renderer, samples: u32, time_s: f64, wind: bool) -> Rgba8 {
    let model = tree_model();
    let set = glb::model_set(std::slice::from_ref(&model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    let look = LightLook::embedded();
    r.set_lighting(Lighting::from_params(&look.preset("day").unwrap().light));
    r.set_sun_shadow(Some(day_shadow()));
    r.set_scene(&[SceneObject {
        mesh: MeshKind::Plane,
        transform: Mat4::from_scale(Vec3::new(40.0, 1.0, 40.0)),
        color: [0.18, 0.30, 0.10],
    }]);
    r.set_background([150, 175, 200]);
    r.set_msaa(samples);
    let foliage = FoliageLook::embedded();
    r.set_wind(if wind {
        WindFrame::new(&foliage, time_s, 0.0)
    } else {
        WindFrame::CALM
    });
    let eye = Vec3::new(9.0, 7.5, 12.0);
    let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::new(0.0, 1.8, 0.0), Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(40f32.to_radians(), 1.0, 0.1, 100.0);
    r.set_view_proj(proj * view);
    let tree = |x: f32, z: f32, yaw: f32, scale: f32| Instance {
        model: (Mat4::from_translation(Vec3::new(x, 0.0, z))
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_scale(Vec3::splat(scale)))
        .to_cols_array_2d(),
        color: [1.0; 4],
    };
    r.set_mesh_instances(
        MeshId(BUILTIN_MESHES as u16),
        &[
            tree(0.0, 0.0, 0.3, 1.0),
            tree(-3.2, 1.8, 1.1, 0.8),
            tree(3.0, -2.2, 2.0, 1.15),
            tree(-1.0, -3.6, 0.7, 0.9),
            tree(2.6, 3.0, 2.6, 0.7),
        ],
    );
    render_checked(r)
}

fn golden(name: &str, actual: &Rgba8) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("SF_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        image::write_png(&path, actual).expect("write golden");
        return;
    }
    let golden = image::read_png(&path).expect("golden (SF_UPDATE_GOLDEN=1 makes it)");
    let diff = compare(actual, &golden, TOLERANCE.channel).expect("same size");
    println!(
        "{name}: {} of {} pixels differ, max channel {}",
        diff.differing, diff.total, diff.max_channel
    );
    assert!(diff.within(TOLERANCE), "{name}");
}

#[test]
fn the_grove_at_one_sample_matches_the_golden() {
    let mut r = renderer_of(BIG, BIG);
    let img = grove(&mut r, 1, 0.8, true);
    assert_eq!(r.draw_stats().cutout_instances, 5);
    golden("foliage_msaa1_256.png", &img);
}

#[test]
fn the_grove_at_four_samples_matches_the_golden_and_is_the_same_picture() {
    let mut r = renderer_of(BIG, BIG);
    let one = grove(&mut r, 1, 0.8, true);
    let four = grove(&mut r, 4, 0.8, true);
    golden("foliage_msaa4_256.png", &four);
    // The same grove: only the edges differ (alpha to coverage and the resolve).
    let diff = compare(&one, &four, 40).unwrap();
    println!(
        "1 against 4 samples: {} of {} pixels differ",
        diff.differing, diff.total
    );
    assert!(diff.differing * 10 < diff.total, "{diff:?}");
    assert!(distinct(&four) > distinct(&one));
    // 4 then 1 is the picture of 1.
    let again = grove(&mut r, 1, 0.8, true);
    assert!(again.pixels == one.pixels);
}

#[test]
fn the_wind_changes_the_grove_and_calm_is_the_still_picture() {
    let mut r = renderer_of(BIG, BIG);
    let calm = grove(&mut r, 1, 0.0, false);
    let windy = grove(&mut r, 1, 0.8, true);
    let later = grove(&mut r, 1, 1.9, true);
    assert!(calm.pixels != windy.pixels && windy.pixels != later.pixels);
}

// ---------------------------------------------------------------------------------------------
// What a wood costs (WP11.20w-1): the cures of `foliage_look.ron`, `cost`

/// The shipped look with every cure off, then changed by `f`.
fn with_cost(f: impl Fn(&mut Cost)) -> FoliageLook {
    let mut look = FoliageLook::embedded();
    look.cost = Cost::NONE;
    f(&mut look.cost);
    look
}

/// The right half leaf (alpha 255), the left half transparent magenta: [`halves_image`] the other way round.
fn other_halves_image() -> Image {
    png(64, 64, |x, _| {
        if x < 32 {
            [MAGENTA[0], MAGENTA[1], MAGENTA[2], 0]
        } else {
            [LEAF[0], LEAF[1], LEAF[2], 255]
        }
    })
}

/// A card in the plane `x = 0` whose finest level has its leaf half at `z < 0` and whose coarser level has it at
/// `z > 0`, so that a picture says which of the two drew it and which cast its shadow.
fn two_level_card() -> ModelSet {
    let leaf_plane = || card(|s, t| [0.0, t, s], [1.0, 0.0, 0.0], true);
    let level = |image| {
        load(&model_scene(leaf_plane(), image, Some(None)))
            .unwrap()
            .levels
            .remove(0)
    };
    let model = LoadedModel {
        name: "two".into(),
        levels: vec![level(halves_image()), level(other_halves_image())],
    };
    glb::model_set(&[model], &glb::DEFAULT_SWITCH_PX).unwrap()
}

/// The two-level card on the ground of [`shadow_picture`], drawn by an instancer at its finest level with the look
/// `look`: from above (its shadow) and from the west (the card itself).
fn two_level_pictures(r: &mut Renderer, look: FoliageLook) -> (Rgba8, Rgba8) {
    let middle = Vec3::new(32.0, 0.0, 32.0);
    r.set_foliage_look(look);
    r.set_scene(&[SceneObject {
        mesh: MeshKind::Plane,
        transform: Mat4::from_translation(middle) * Mat4::from_scale(Vec3::new(30.0, 1.0, 30.0)),
        color: [0.5, 0.5, 0.5],
    }]);
    r.set_lighting(Lighting {
        direction: Vec3::new(0.6, -0.8, 0.0),
        ..Lighting::default()
    });
    r.set_sun_shadow(Some(day_shadow()));
    r.set_wind(WindFrame::CALM);
    let mut units = Instancer::new(Style::embedded(), (64.0, 64.0));
    units.set_models(two_level_card());
    let at = Vec2::new(metres_to_cells(middle.x), metres_to_cells(middle.z));
    // A structure, like a map prop: no contact shadow under it.
    let still =
        Motion::from_fixed(0, 0, at, at, Facing::new(0), Facing::new(0)).with_structure(true);
    units.update_tick([still]);
    let mut shot = |r: &mut Renderer, view_proj: Mat4| {
        let frustum = Frustum::from_view_proj(view_proj);
        // No eye: the finest level.
        units.build_frame(&FrameView::models_only(&frustum, 1.0), |_, _| 0.5);
        assert_eq!(units.stats().per_lod[0], 1);
        r.upload_units(&units);
        r.set_view_proj(view_proj);
        render_checked(r)
    };
    let proj = |h: f32| glam::camera::rh::proj::directx::orthographic(-h, h, -h, h, 0.1, 30.0);
    let above = glam::camera::rh::view::look_at_mat4(middle + Vec3::Y * 12.0, middle, Vec3::NEG_Z);
    let card = middle + Vec3::Y * 1.5;
    let west = glam::camera::rh::view::look_at_mat4(card - Vec3::X * 12.0, card, Vec3::Y);
    (shot(r, proj(4.0) * above), shot(r, proj(1.3) * west))
}

#[test]
fn a_coarser_level_casts_the_shadow_and_the_finest_is_still_the_one_you_see() {
    let mut r = renderer_of(SIZE, SIZE);
    let own = two_level_pictures(&mut r, with_cost(|_| {}));
    let coarse = two_level_pictures(&mut r, with_cost(|c| c.shadow_level = 1));
    // On the ground at x = 1.1: the leaf half of the finest level is at z = -0.5, that of the coarser at +0.5. The
    // half that is a hole casts nothing in both.
    for (picture, leaf, hole) in [(&own.0, -0.5, 0.5), (&coarse.0, 0.5, -0.5)] {
        let open = ground_level(picture, -2.0, -0.5);
        let (dark, lit) = (
            ground_level(picture, 1.1, leaf),
            ground_level(picture, 1.1, hole),
        );
        println!("leaf at z {leaf}: {dark:.1}, hole {lit:.1}, open {open:.1}");
        assert!(dark < open * 0.85, "z {leaf}: {dark} against {open}");
        assert!((lit - open).abs() < open * 0.05, "z {hole}: {lit}");
    }
    // The card itself, seen from the west (screen right is +z): the finest level's leaf half in both.
    for picture in [&own.1, &coarse.1] {
        let left = rgb(picture, SIZE / 4, SIZE / 2);
        let right = rgb(picture, 3 * SIZE / 4, SIZE / 2);
        assert!(is_leaf_green(left), "z < 0: {left:?}");
        assert!(!is_leaf_green(right), "z > 0: {right:?}");
    }
    // And back: the look is followed without a new model set.
    let again = two_level_pictures(&mut r, with_cost(|_| {}));
    assert!(again.0.pixels == own.0.pixels);
}

#[test]
fn fewer_shadow_taps_keep_the_grove_and_reach_the_shader() {
    let mut r = renderer_of(BIG, BIG);
    let mut with = |taps: u8| {
        r.set_foliage_look(with_cost(|c| c.shadow_taps = taps));
        grove(&mut r, 4, 0.8, true)
    };
    let (nine, four, one) = (with(9), with(4), with(1));
    // Four taps: nearly the same leaves, the mean brightness kept; but not the same picture, so the number
    // arrives. One tap is another picture again.
    assert!(nine.pixels != four.pixels && four.pixels != one.pixels);
    let diff = compare(&nine, &four, TOLERANCE.channel).unwrap();
    println!(
        "9 against 4 taps: {} of {} pixels differ, max channel {}",
        diff.differing, diff.total, diff.max_channel
    );
    assert!(diff.within(TOLERANCE), "{diff:?}");
    let mean = |img: &Rgba8| {
        let mut sum = 0.0;
        for y in 0..BIG {
            for x in 0..BIG {
                sum += rgb(img, x, y).iter().map(|&c| f64::from(c)).sum::<f64>();
            }
        }
        sum / f64::from(3 * BIG * BIG)
    };
    let (a, b) = (mean(&nine), mean(&four));
    assert!((a - b).abs() < 0.5, "mean brightness {a} against {b}");
}

/// The edge of a shadow on a leaf says how often the map is asked: with the taps three texels apart (`softness` 3, as
/// `grey_day`), nine leave two steps in it (a third and two thirds of the shadow), four one step (the half) and one
/// tap no step at all.
#[test]
fn the_steps_in_the_edge_of_a_shadow_on_a_leaf_are_those_of_the_number_of_taps() {
    let mut r = renderer_of(BIG, BIG);
    let flat = card(|s, t| [s, 1.0, t - 1.0], [0.0, 1.0, 0.0], true);
    let model = load(&model_scene(flat, disc_image(), Some(None))).unwrap();
    // A roof 1 m above the leaf, up to x = -0.5; the sun comes in under it.
    r.set_scene(&[SceneObject {
        mesh: MeshKind::Cube,
        transform: Mat4::from_translation(Vec3::new(-2.5, 2.05, 0.0))
            * Mat4::from_scale(Vec3::new(4.0, 0.1, 6.0)),
        color: [0.5, 0.5, 0.5],
    }]);
    r.set_lighting(Lighting {
        direction: Vec3::new(0.6, -0.8, 0.0),
        ..Lighting::default()
    });
    // A coarse map, texels of 6 cm (four to five pixels), so that a step is seen; the offset keeps the leaf out of
    // its own shadow at that size.
    let mut sun = day_shadow();
    sun.softness = 3.0;
    sun.map.size = 128;
    sun.map.extent_step = 8.0;
    sun.map.normal_offset = 4.0;
    r.set_sun_shadow(Some(sun));
    r.set_wind(WindFrame::CALM);
    let set = glb::model_set(std::slice::from_ref(&model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    let view =
        glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 12.0, 0.0), Vec3::ZERO, Vec3::NEG_Z);
    let proj =
        glam::camera::rh::proj::directx::perspective(2.0 * (2.0f32 / 12.0).atan(), 1.0, 0.1, 30.0);
    r.set_view_proj(proj * view);
    r.set_mesh_instances(
        MeshId(BUILTIN_MESHES as u16),
        &[Instance {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            color: [1.0; 4],
        }],
    );
    // The leaf's row through its middle from beside the roof to its lit side, as the share of the shadow (1 = dark).
    let mut edge = |taps: u8| -> Vec<f32> {
        r.set_foliage_look(with_cost(|c| c.shadow_taps = taps));
        let img = render_checked(&mut r);
        let column = |x: f32| ((x / (2.0 * 11.0 / 12.0) * 0.5 + 0.5) * BIG as f32) as u32;
        let light: Vec<f32> = (column(-0.4)..column(0.7))
            .map(|x| {
                let c = f32::from(img.pixel(x, BIG / 2)[1]) / 255.0;
                ((c + 0.055) / 1.055).powf(2.4)
            })
            .collect();
        let (dark, lit) = (light[0], light[light.len() - 1]);
        assert!(dark < lit * 0.85, "a shadow: {dark} against {lit}");
        light.iter().map(|l| (lit - l) / (lit - dark)).collect()
    };
    let near = |edge: &[f32], share: f32| -> usize {
        edge.iter().filter(|&&e| (e - share).abs() < 0.07).count()
    };
    let steps = |edge: &[f32]| [1.0 / 3.0, 0.5, 2.0 / 3.0].map(|share| near(edge, share));
    // How many pixels are neither dark nor lit.
    let width = |edge: &[f32]| edge.iter().filter(|e| (0.07..0.93).contains(*e)).count();
    let edges = [edge(9), edge(4), edge(1)];
    let [nine, four, one] = [&edges[0], &edges[1], &edges[2]].map(|e| steps(e));
    let widths = [&edges[0], &edges[1], &edges[2]].map(|e| width(e));
    println!("pixels of the edge at 9, 4 and 1 taps: {widths:?}");
    println!("pixels at a third, half and two thirds: 9 {nine:?}, 4 {four:?}, 1 {one:?}");
    assert!(
        nine[0] >= 6 && nine[2] >= 6 && nine[1] <= 4,
        "nine {nine:?}"
    );
    assert!(
        four[1] >= 10 && four[0] <= 4 && four[2] <= 4,
        "four {four:?}"
    );
    assert!(one.iter().all(|&n| n <= 3), "one {one:?}");
    // The four blur nearly as wide as the nine (2 x 2.45 + 1 texels against 2 x 3 + 1).
    assert!(widths[1] * 10 >= widths[0] * 7, "{widths:?}");
}

/// A leaf in the open takes no part of the sun away at any number of taps: the four taps weigh a quarter each and
/// the nine a ninth, so a card with nothing over it is as bright with 1, 4 and 9.
#[test]
fn a_leaf_in_the_open_is_as_bright_at_every_number_of_shadow_taps() {
    let mut r = renderer_of(SIZE, SIZE);
    let flat = card(|s, t| [s, 1.0, t - 1.0], [0.0, 1.0, 0.0], true);
    let model = load(&model_scene(flat, disc_image(), Some(None))).unwrap();
    let set = glb::model_set(std::slice::from_ref(&model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    r.set_scene(&[]);
    r.set_lighting(Lighting {
        direction: Vec3::new(0.0, -1.0, 0.0),
        ..Lighting::default()
    });
    r.set_sun_shadow(Some(day_shadow()));
    // A perspective camera: the leaf is turned to the viewer by the point the picture is taken from.
    let view =
        glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 12.0, 0.0), Vec3::ZERO, Vec3::NEG_Z);
    let proj =
        glam::camera::rh::proj::directx::perspective(2.0 * (2.0f32 / 12.0).atan(), 1.0, 0.1, 30.0);
    r.set_view_proj(proj * view);
    r.set_mesh_instances(
        MeshId(BUILTIN_MESHES as u16),
        &[Instance {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            color: [1.0; 4],
        }],
    );
    let mut centre = Vec::new();
    for taps in [9u8, 4, 1] {
        r.set_foliage_look(with_cost(|c| c.shadow_taps = taps));
        let img = r.render_to_image().unwrap();
        centre.push(rgb(&img, SIZE / 2, SIZE / 2));
    }
    println!("leaf at 9, 4, 1 taps: {centre:?}");
    assert!(is_leaf_green(centre[0]), "{centre:?}");
    for c in &centre[1..] {
        for i in 0..3 {
            assert!(c[i].abs_diff(centre[0][i]) <= 2, "{centre:?}");
        }
    }
}

/// The pictures of `docs/screenshots/wp11.11g/` (written when `SF_SAVE_SHOTS=<dir>` is set).
#[test]
fn the_pictures() {
    let Some(dir) = std::env::var_os("SF_SAVE_SHOTS").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = renderer_of(BIG, BIG);
    for (samples, t, wind, name) in [
        (1, 0.0, false, "grove_calm_msaa1.png"),
        (4, 0.0, false, "grove_calm_msaa4.png"),
        (4, 0.8, true, "grove_wind_t0.8s_msaa4.png"),
        (4, 1.9, true, "grove_wind_t1.9s_msaa4.png"),
    ] {
        let img = grove(&mut r, samples, t, wind);
        image::write_png(&dir.join(name), &img).unwrap();
    }
}

// ---------------------------------------------------------------------------------------------
// A tree changes level while the camera zooms

/// A shipped tree in the middle of a map of 448 m, seen by the match camera, as the game draws it: the instancer keeps
/// its level from frame to frame and its shadow comes from the caster of the shipped look.
struct ZoomedTree {
    units: Instancer,
    camera: sf_render::Camera,
    /// The diameter of the tree's box and the height of its middle, metres.
    diameter: f32,
    middle: f32,
}

const TREE_AT: f32 = 224.0;

impl ZoomedTree {
    /// The tree of `neutral_prop_<name>.glb`.
    fn new(name: &str) -> ZoomedTree {
        use sf_render::glam::DVec2;
        use sf_render::icons::IconShape;
        use sf_render::zoom::CameraSettings;
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let text = std::fs::read_to_string(assets.join(glb::MODELS_CONFIG)).unwrap();
        let file = glb::parse_pack_file(&text).unwrap();
        let path = format!("set_v6/neutral_prop_{name}.glb");
        let set = glb::load_pack_model_in(&file, &path, IconShape::Square.into(), &assets, None)
            .unwrap()
            .set;
        let bounds = set.models()[0].bounds().copied().unwrap();
        let mut units = Instancer::new(Style::embedded(), (2.0 * TREE_AT, 2.0 * TREE_AT));
        units.set_models(set);
        let at = Vec2::new(metres_to_cells(TREE_AT), metres_to_cells(TREE_AT));
        let tree = Motion::from_fixed(0, 0, at, at, Facing::new(0), Facing::new(0));
        units.update_tick([tree.with_structure(true)]);
        let size = DVec2::splat(f64::from(2.0 * TREE_AT));
        let config = CameraSettings::embedded().camera_config(size);
        ZoomedTree {
            units,
            camera: sf_render::Camera::new(config, 1920, 1080),
            diameter: (bounds.max - bounds.min).length(),
            middle: 0.5 * bounds.max.y,
        }
    }

    /// The next frame, at `zoom`: the level it is drawn at and the projected size of its diameter in pixels.
    /// Nothing is drawn yet.
    fn frame(&mut self, zoom: f64) -> (u8, f32) {
        self.camera.set_zoom(zoom);
        let view_proj = self.camera.view_proj();
        let frustum = Frustum::from_view_proj(view_proj);
        let eye = sf_render::EyeView::from_view_proj(view_proj, 1080.0);
        let view = FrameView::new(&frustum, 1.0, eye, sf_render::Blend::MODELS, 1.0);
        let stats = self.units.build_frame(&view, |_, _| 0.0);
        let level = stats.per_lod.iter().position(|&n| n == 1).unwrap();
        let middle = Vec3::new(TREE_AT, self.middle, TREE_AT);
        let px = eye.projected_px(self.diameter, (middle - eye.eye).length());
        (level as u8, px)
    }
}

/// Pictures of the plants (pine, oak, sapling, hedge, left to right) at zoom 0.12, 0.30 and 0.60, each on the level its
/// switch sizes give, from the assets of `SF_ASSETS_BEFORE` (a checkout of main) and from these: written to
/// `SF_SAVE_SHOTS` as `plants_<before|after>_<zoom>.png`. Nothing to check, only for the pictures of the PR.
#[test]
fn the_pictures_of_the_plants_before_and_after() {
    use sf_render::glam::DVec2;
    use sf_render::icons::IconShape;
    use sf_render::model::EyeView;
    use sf_render::zoom::CameraSettings;
    use sf_render::{Camera, CameraConfig};
    let (Some(dir), Some(before)) = (
        std::env::var_os("SF_SAVE_SHOTS").map(PathBuf::from),
        std::env::var_os("SF_ASSETS_BEFORE").map(PathBuf::from),
    ) else {
        return;
    };
    let after = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let hysteresis = Style::embedded().lod_settings().hysteresis;
    let mut r = renderer_of(1920, 1080);
    r.set_msaa(4);
    for (which, assets) in [("before", before), ("after", after)] {
        let text = std::fs::read_to_string(assets.join(glb::MODELS_CONFIG)).unwrap();
        let file = glb::parse_pack_file(&text).unwrap();
        let mut set: Option<ModelSet> = None;
        for name in ["pine", "broadleaf", "sapling", "hedge"] {
            let path = format!("set_v6/neutral_prop_{name}.glb");
            let one =
                glb::load_pack_model_in(&file, &path, IconShape::Square.into(), &assets, None)
                    .unwrap()
                    .set;
            set = Some(match set {
                Some(all) => all.concat(&one).unwrap(),
                None => one,
            });
        }
        let set = set.unwrap();
        r.set_model_meshes(set.extra_meshes());
        let cfg: CameraConfig = CameraSettings::embedded().camera_config(DVec2::new(448.0, 448.0));
        let mut camera = Camera::new(cfg, 1920, 1080);
        camera.set_focus(DVec2::new(224.0, 224.0));
        r.set_scene(&[SceneObject {
            mesh: MeshKind::Plane,
            transform: Mat4::from_translation(Vec3::new(224.0, 0.0, 224.0))
                * Mat4::from_scale(Vec3::new(300.0, 1.0, 300.0)),
            color: [0.22, 0.30, 0.14],
        }]);
        r.set_background([150, 175, 200]);
        let look = LightLook::embedded();
        r.set_lighting(Lighting::from_params(&look.preset("day").unwrap().light));
        r.set_sun_shadow(Some(day_shadow()));
        for zoom in [0.12, 0.30, 0.60] {
            camera.set_zoom(zoom);
            r.set_view_proj(camera.view_proj());
            let view = EyeView::new(camera.eye().as_vec3(), 1080.0, camera.config().fov_y as f32);
            // The spacing grows with the size of what is on the ground at that zoom: the plants stand 7 m apart.
            for (i, chain) in set.models().iter().enumerate() {
                let b = chain.bounds().copied().unwrap();
                let (diameter, middle) = ((b.max - b.min).length(), 0.5 * (b.max.y + b.min.y));
                let distance = (camera.eye().y - f64::from(middle)) / camera.pitch().sin();
                let px = view.projected_px(diameter, distance as f32);
                let level = chain.select(px, None, hysteresis);
                let x = 224.0 + (i as f32 - 1.5) * 7.0;
                r.set_mesh_instances(
                    chain.level(level).mesh,
                    &[Instance {
                        model: Mat4::from_translation(Vec3::new(x, 0.0, 224.0)).to_cols_array_2d(),
                        color: [1.0; 4],
                    }],
                );
            }
            let img = r.render_to_image().unwrap();
            std::fs::create_dir_all(&dir).unwrap();
            image::write_png(&dir.join(format!("plants_{which}_{zoom:.2}.png")), &img).unwrap();
            for chain in set.models() {
                for l in 0..3u8.min(chain.len() as u8) {
                    r.set_mesh_instances(chain.level(l).mesh, &[]);
                }
            }
        }
    }
}

/// The share of the square round the tree's projected disc (its side is the diameter of the tree's box) that is
/// covered, and the mean colour of what covers it.
fn crown_numbers(img: &Rgba8, px: f32) -> (f32, [f32; 3]) {
    let (mut n, mut sum) = (0u64, [0u64; 3]);
    for p in img.pixels.chunks_exact(4) {
        if p[..3].iter().any(|&c| c > 6) {
            n += 1;
            for i in 0..3 {
                sum[i] += u64::from(p[i]);
            }
        }
    }
    let mean = sum.map(|s| s as f32 / n.max(1) as f32);
    (n as f32 / (px * px), mean)
}

/// Six steps of zoom round the zoom at which a tree changes level: how much the crown's mean colour (per channel, of
/// 255) and its cover (share of the square of the tree's diameter) differ between two steps, in the light of `day`
/// with its sun shadow, on black. Pictures with `SF_SAVE_SHOTS`, as a strip. Measured (software adapter): across the change
/// the oak's mean colour moves 1.6 and its cover 0.008, the pine's 1.3 and 0.002; between steps on one level at most
/// 0.7 and 0.002.
#[test]
fn a_tree_changes_level_between_zoom_030_and_060_without_a_jump_in_colour_or_cover() {
    let mut r = renderer_of(1920, 1080);
    r.set_msaa(4);
    let look = LightLook::embedded();
    r.set_lighting(Lighting::from_params(&look.preset("day").unwrap().light));
    r.set_sun_shadow(Some(day_shadow()));
    r.set_wind(WindFrame::CALM);
    for (name, colour_jump, cover_jump) in [("broadleaf", 3.0, 0.01), ("pine", 3.0, 0.01)] {
        // Where the level changes: the first of the fine steps of 0.005 on level 1. Nothing is drawn for it.
        let mut tree = ZoomedTree::new(name);
        let scan: Vec<f64> = (0..=60).map(|i| 0.30 + f64::from(i) * 0.005).collect();
        let change = scan
            .iter()
            .position(|&z| tree.frame(z).0 == 1)
            .expect("a level change");
        assert!(change > 0, "{name}: on level 1 already at zoom 0.30");
        let z = scan[change];
        let mut tree = ZoomedTree::new(name);
        let steps: Vec<(u8, Rgba8, f32)> = [-0.075, -0.045, -0.015, 0.015, 0.045, 0.075]
            .iter()
            .map(|d| {
                let (level, px) = tree.frame(z + d);
                r.upload_units(&tree.units);
                r.set_view_proj(tree.camera.view_proj());
                (level, r.render_to_image().unwrap(), px)
            })
            .collect();
        assert_eq!(
            steps.iter().map(|s| s.0).collect::<Vec<_>>(),
            [0, 0, 0, 1, 1, 1],
            "{name} z {z}"
        );
        let numbers: Vec<(f32, [f32; 3])> =
            steps.iter().map(|s| crown_numbers(&s.1, s.2)).collect();
        let mut line = format!("{name}: change at zoom {z:.3}");
        let (mut worst_colour, mut worst_cover) = (0.0f32, 0.0f32);
        for pair in numbers.windows(2) {
            let colour = (0..3)
                .map(|i| (pair[0].1[i] - pair[1].1[i]).abs())
                .fold(0.0, f32::max);
            let cover = (pair[0].0 - pair[1].0).abs();
            line += &format!(" | d colour {colour:.1} d cover {cover:.3}");
            worst_colour = worst_colour.max(colour);
            worst_cover = worst_cover.max(cover);
        }
        println!("{line}");
        if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
            // A strip of the six steps, each cut to 360 x 360 round the middle of what is drawn.
            let (w, h) = (360usize, 360usize);
            let mut strip = vec![0u8; w * 6 * h * 4];
            for (k, (_, img, _)) in steps.iter().enumerate() {
                let (x0, y0) = (960 - w / 2, 540 - h / 2 - 40);
                for y in 0..h {
                    let from = ((y0 + y) * 1920 + x0) * 4;
                    let to = (y * w * 6 + k * w) * 4;
                    strip[to..to + w * 4].copy_from_slice(&img.pixels[from..from + w * 4]);
                }
            }
            let strip = Rgba8::new((w * 6) as u32, h as u32, strip);
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            image::write_png(&dir.join(format!("level_change_{name}.png")), &strip).unwrap();
        }
        assert!(worst_colour <= colour_jump, "{name}: colour {worst_colour}");
        assert!(worst_cover <= cover_jump, "{name}: cover {worst_cover}");
    }
}
