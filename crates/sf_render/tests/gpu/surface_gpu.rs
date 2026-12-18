//! WP11.11h: the detail image (normal x y, roughness, metal) and the PBR-lite shading on the GPU,
//! on hand-built GLBs.
//!
//! * The loader reads a `normalTexture` named `sf_detail*` as the part's detail image and refuses
//!   what cannot be drawn (a standard normal map, no base texture, another size).
//! * A model without the image is the old picture, bit for bit; so is a model with the image while the
//!   look is off.
//! * The green channel is up in the picture and the red one to the right: a bump is brighter on the
//!   side the sun is on, in both directions.
//! * A flat metal plate has its sun highlight where the mirror direction says (CPU mirror
//!   `surface::sun_specular`), and the sun shadow takes it away.
//! * Far away a bumpy shiny plate does not shimmer with the sub-pixel position of the camera.
//! * A team vertex in a part with the image keeps the plain path: its colour is that of the look off
//!   (sweep fix).
//! * Goldens of a riveted plate with and without the image, at 1 and 4 samples.
//!
//! Regenerate the goldens with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test surface_gpu`; the
//! pictures of the PR with `SF_SAVE_SHOTS=<dir>`.

use std::path::PathBuf;

use glam::{Mat4, Vec3, Vec4};
use sf_data::light_look::LightLook;
use sf_data::surface_look::SurfaceLook;
use sf_render::glb::writer::{self, Image, Node, Prim, Scene};
use sf_render::glb::{self, AxisConvention, GlbError, LoadedModel, load_glb};
use sf_render::image::{self, Rgba8, Tolerance, compare};
use sf_render::model::{BUILTIN_MESHES, MeshId};
use sf_render::scene::{Instance, Lighting};
use sf_render::sun_shadow::SunShadow;
use sf_render::surface::sun_specular;
use sf_render::{GpuOptions, Renderer, texture};

const SIZE: u32 = 128;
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
// Hand-built models: a square plate of 4 m lying in the xz plane (normal +y), `u = (x + 2) / 4`,
// `v = (z + 2) / 4`: the top row of the images is the plate's far (-z) edge, screen up from the
// south.

const TEX: u32 = 64;

fn image_of(texel: impl Fn(u32, u32) -> [u8; 4]) -> Image {
    let mut rgba = Vec::new();
    for y in 0..TEX {
        for x in 0..TEX {
            rgba.extend_from_slice(&texel(x, y));
        }
    }
    Image::Embedded {
        bytes: texture::encode_png(TEX, TEX, &rgba),
        mime: "image/png".into(),
    }
}

/// sRGB bytes of a grey whose linear value is about 0.5 (`to_linear(188)`).
const GREY: [u8; 4] = [188, 188, 188, 255];

fn grey_image() -> Image {
    image_of(|_, _| GREY)
}

/// The byte of a normal component.
fn nb(v: f32) -> u8 {
    ((v.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u8
}

/// A detail texel from a normal's x and y (image axes: x right, y up in the picture), roughness, metal.
fn dt(nx: f32, ny: f32, rough: f32, metal: f32) -> [u8; 4] {
    [
        nb(nx),
        nb(ny),
        (rough * 255.0).round() as u8,
        (metal * 255.0).round() as u8,
    ]
}

fn flat_image(rough: f32, metal: f32) -> Image {
    image_of(|_, _| dt(0.0, 0.0, rough, metal))
}

/// One dome over the middle: the normal tilts outwards by up to 0.8 at 0.45 of the plate from its middle.
fn dome_image(rough: f32) -> Image {
    image_of(|x, y| {
        let (dx, dy) = (
            (x as f32 + 0.5) / TEX as f32 - 0.5,
            (y as f32 + 0.5) / TEX as f32 - 0.5,
        );
        let r = (dx * dx + dy * dy).sqrt();
        if r < 0.45 {
            // Outwards in the picture: right is +x, a larger v (lower in the picture) is -y.
            dt(dx / 0.45 * 0.8, -dy / 0.45 * 0.8, rough, 0.0)
        } else {
            dt(0.0, 0.0, rough, 0.0)
        }
    })
}

fn plate_prim() -> Prim {
    let corners = [(-2.0, 2.0), (2.0, 2.0), (2.0, -2.0), (-2.0, -2.0)];
    Prim {
        // Counter-clockwise seen from +y: (-2, +2), (2, +2), (2, -2), (-2, -2) (x right, z down).
        positions: corners.iter().map(|&(x, z)| [x, 0.0, z]).collect(),
        normals: vec![[0.0, 1.0, 0.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        material: 0,
        uvs: Some(
            corners
                .iter()
                .map(|&(x, z)| [(x + 2.0) / 4.0, (z + 2.0) / 4.0])
                .collect(),
        ),
        ..Prim::default()
    }
}

fn plate_scene(base: Image, detail: Option<Image>) -> Scene {
    let nodes = vec![
        Node {
            name: "plate_LOD0".into(),
            children: vec![1],
            ..Node::default()
        },
        Node {
            name: "top_LOD0".into(),
            children: vec![2],
            ..Node::default()
        },
        Node {
            name: "top_mesh_LOD0".into(),
            prim: Some(plate_prim()),
            ..Node::default()
        },
    ];
    let mut scene = Scene {
        materials: vec![("plate".into(), [1.0; 3])],
        nodes,
        roots: vec![0],
        version: "2.0".into(),
        images: vec![base],
        base_textures: vec![(0, 0)],
        ..Scene::default()
    };
    if let Some(d) = detail {
        scene.images.push(d);
        scene.normal_textures = vec![(0, 1)];
        scene.image_names = vec![(1, "sf_detail_plate".into())];
    }
    scene
}

fn load(s: &Scene) -> Result<LoadedModel, GlbError> {
    load_glb(&writer::write(s), &AxisConvention::ENGINE)
}

fn plate(detail: Option<Image>) -> LoadedModel {
    load(&plate_scene(grey_image(), detail)).unwrap()
}

// ---------------------------------------------------------------------------------------------
// The loader

#[test]
fn the_loader_reads_the_detail_image_of_the_normal_texture_slot() {
    let m = plate(Some(dome_image(0.7)));
    let mesh = &m.levels[0].parts[0].mesh;
    let d = mesh.detail.as_ref().expect("the detail image");
    assert_eq!((d.width(), d.height()), (TEX, TEX));
    // The centre texel is flat, rough 0.7 (179), no metal; a texel to the right of it tilts to +x.
    let at = |x: u32, y: u32| {
        let i = ((y * TEX + x) * 4) as usize;
        [
            d.rgba()[i],
            d.rgba()[i + 1],
            d.rgba()[i + 2],
            d.rgba()[i + 3],
        ]
    };
    assert_eq!(at(32, 32)[2..], [179, 0]);
    assert!(at(48, 32)[0] > 128 + 30 && at(16, 32)[0] < 128 - 30);
    // And a texel below the middle (larger v) tilts to -y: a smaller G.
    assert!(at(32, 48)[1] < 128 - 30 && at(32, 16)[1] > 128 + 30);
    // Without a normalTexture there is none.
    assert!(plate(None).levels[0].parts[0].mesh.detail.is_none());
}

#[test]
fn the_loader_refuses_what_cannot_be_drawn() {
    // A standard normal map: the name does not start with sf_detail.
    let mut s = plate_scene(grey_image(), Some(dome_image(0.7)));
    s.image_names = vec![(1, "normal_map".into())];
    let e = load(&s).unwrap_err().to_string();
    assert!(e.contains("sf_detail"), "{e}");
    let mut s = plate_scene(grey_image(), Some(dome_image(0.7)));
    s.image_names.clear();
    assert!(load(&s).is_err(), "an unnamed image is not a detail image");
    // No base-colour texture on the material.
    let mut s = plate_scene(grey_image(), Some(dome_image(0.7)));
    s.base_textures.clear();
    let e = load(&s).unwrap_err().to_string();
    assert!(e.contains("base-colour"), "{e}");
    // Another size than the base-colour image.
    let small = Image::Embedded {
        bytes: texture::encode_png(32, 32, &vec![128u8; 32 * 32 * 4]),
        mime: "image/png".into(),
    };
    let e = load(&plate_scene(grey_image(), Some(small)))
        .unwrap_err()
        .to_string();
    assert!(e.contains("same size"), "{e}");
    // The same image as the base colour.
    let mut s = plate_scene(grey_image(), Some(dome_image(0.7)));
    s.normal_textures = vec![(0, 0)];
    s.image_names = vec![(0, "sf_detail".into())];
    assert!(load(&s).is_err());
    // An image without alpha (metal would read as 1).
    let mut rgb = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut rgb, TEX, TEX);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&vec![128u8; (TEX * TEX * 3) as usize])
            .unwrap();
    }
    let e = load(&plate_scene(
        grey_image(),
        Some(Image::Embedded {
            bytes: rgb,
            mime: "image/png".into(),
        }),
    ))
    .unwrap_err()
    .to_string();
    assert!(e.contains("RGBA"), "{e}");
}

// ---------------------------------------------------------------------------------------------
// The picture

fn perspective(eye: Vec3, target: Vec3) -> Mat4 {
    let view = glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(30f32.to_radians(), 1.0, 0.1, 100.0);
    proj * view
}

fn project(vp: Mat4, p: Vec3, size: u32) -> (u32, u32) {
    let c = vp * Vec4::new(p.x, p.y, p.z, 1.0);
    let (x, y) = (c.x / c.w, c.y / c.w);
    (
        ((x * 0.5 + 0.5) * size as f32) as u32,
        ((0.5 - y * 0.5) * size as f32) as u32,
    )
}

fn sun(to_light: Vec3, color: f32, ambient: f32) -> Lighting {
    Lighting {
        direction: -to_light.normalize(),
        color: Vec3::splat(color),
        ambient: Vec3::splat(ambient),
        ambient_ground: Vec3::splat(ambient),
        ..Lighting::default()
    }
}

/// Draw `model` once at the origin from `eye` towards `target`.
fn draw(r: &mut Renderer, model: &LoadedModel, vp: Mat4) -> Rgba8 {
    let set = glb::model_set(std::slice::from_ref(model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    r.set_view_proj(vp);
    r.set_mesh_instances(
        MeshId(BUILTIN_MESHES as u16),
        &[Instance {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            color: [1.0; 4],
        }],
    );
    r.render_to_image().unwrap()
}

/// Mean of the three channels of the 3 x 3 pixels round `(x, y)`, in sRGB bytes.
fn level(img: &Rgba8, (x, y): (u32, u32)) -> f32 {
    let mut sum = 0.0;
    for dy in 0..3 {
        for dx in 0..3 {
            let p = img.pixel(x + dx - 1, y + dy - 1);
            sum += (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 3.0;
        }
    }
    sum / 9.0
}

fn eye_above() -> Vec3 {
    Vec3::new(0.0, 7.0, 3.0)
}

#[test]
fn a_model_without_the_image_is_the_old_picture_bit_for_bit() {
    let lighting = sun(Vec3::new(0.6, 0.5, 0.2), 0.9, 0.2);
    let vp = perspective(eye_above(), Vec3::ZERO);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(lighting);
    let plain = plate(None);
    let on = draw(&mut r, &plain, vp);
    // The look off: the same mesh through the same pipeline.
    let mut off_look = SurfaceLook::embedded();
    off_look.enabled = false;
    r.set_surface_look(off_look);
    let off = draw(&mut r, &plain, vp);
    assert!(
        on.pixels == off.pixels,
        "no image: the look changes nothing"
    );
    // A model that has the image, with the look off, is the plain plate: the image is not even
    // uploaded (`detail_bytes` 0).
    let with = plate(Some(dome_image(0.5)));
    let shaded_off = draw(&mut r, &with, vp);
    assert!(
        shaded_off.pixels == off.pixels,
        "the look off: the image is not read"
    );
    assert_eq!(r.texture_stats().detail_bytes, 0);
    // And with the look on the image does change the picture, and costs the bytes of its mips.
    r.set_surface_look(SurfaceLook::embedded());
    let shaded = draw(&mut r, &with, vp);
    assert!(shaded.pixels != off.pixels);
    let d = with.levels[0].parts[0].mesh.detail.as_ref().unwrap();
    assert_eq!(r.texture_stats().detail_bytes, d.gpu_bytes());
}

#[test]
fn the_bump_is_brighter_on_the_side_the_sun_is_on_in_both_directions() {
    let vp = perspective(eye_above(), Vec3::ZERO);
    let flat = plate(Some(flat_image(0.9, 0.0)));
    let dome = plate(Some(dome_image(0.9)));
    // A low sun from +x, then one from -z (the plate's top edge in the images).
    for (to_light, bright, dark, what) in [
        (
            Vec3::new(0.9, 0.35, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(-1.0, 0.0, 0.0),
            "red channel: right is +x",
        ),
        (
            Vec3::new(0.0, 0.35, -0.9),
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::new(0.0, 0.0, 1.0),
            "green channel: up in the picture is -z",
        ),
    ] {
        let mut r = renderer_of(SIZE, SIZE);
        r.set_lighting(sun(to_light, 1.0, 0.05));
        let reference = draw(&mut r, &flat, vp);
        let bumped = draw(&mut r, &dome, vp);
        let at = |d: Vec3| project(vp, d * 0.8, SIZE);
        let (b, d) = (at(bright), at(dark));
        let (rb, rd) = (level(&reference, b), level(&reference, d));
        let (gb, gd) = (level(&bumped, b), level(&bumped, d));
        println!("{what}: flat {rb:.1} / {rd:.1}, bump {gb:.1} / {gd:.1}");
        assert!(
            gb > rb + 20.0,
            "{what}: the slope facing the sun is brighter than the flat plate: {gb} vs {rb}"
        );
        assert!(
            gd < rd - 20.0,
            "{what}: the slope facing away is darker than the flat plate: {gd} vs {rd}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Paint and bare metal

/// The linear red value at the plate's middle for a flat plate of `rough` and `metal` under a sun
/// of 0.5 from (0.5, 0.7, 0.5) and an ambient of 0.1, seen from (0, 7, 3) (not near the mirror).
fn middle_of(rough: f32, metal: f32) -> f32 {
    let vp = perspective(eye_above(), Vec3::ZERO);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(sun(Vec3::new(0.5, 0.7, 0.5), 0.5, 0.1));
    let img = draw(&mut r, &plate(Some(flat_image(rough, metal))), vp);
    let at = project(vp, Vec3::ZERO, SIZE);
    lin(&img, at.0, at.1)
}

#[test]
fn paint_is_lambert_and_bare_metal_has_no_diffuse_light() {
    let l = Vec3::new(0.5, 0.7, 0.5).normalize();
    let grey = srgb_to_linear(188);
    let lambert = grey * (0.1 + 0.5 * l.y);
    let paint = middle_of(1.0, 0.0);
    let metal = middle_of(0.5, 1.0);
    println!("paint {paint:.4} (Lambert {lambert:.4}), metal {metal:.4}");
    assert!(
        (paint - lambert).abs() < 0.08 * lambert,
        "rough paint is the Lambert colour plus a little sheen: {paint} vs {lambert}"
    );
    assert!(
        metal < 0.2 * lambert,
        "metal has no diffuse term and the highlight is elsewhere: {metal} vs {lambert}"
    );
}

// ---------------------------------------------------------------------------------------------
// The sun's highlight

fn srgb_to_linear(b: u8) -> f32 {
    let c = f32::from(b) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The mirror geometry: the highlight of a flat plate at `p` under a sun at `to_light`, seen from
/// `p + mirror * 8`.
struct Mirror {
    p: Vec3,
    l: Vec3,
    v: Vec3,
    eye: Vec3,
}

fn mirror() -> Mirror {
    let l = Vec3::new(0.5, 0.7, 0.5).normalize();
    let v = Vec3::new(-l.x, l.y, -l.z);
    let p = Vec3::new(0.3, 0.0, 0.2);
    Mirror {
        p,
        l,
        v,
        eye: p + v * 8.0,
    }
}

/// The picture of the flat metal plate (grey, roughness `rough`) with `look`, from the mirror's eye,
/// looking a little beside `p` so that the highlight is not in the middle of the picture.
fn mirror_picture(
    rough: f32,
    look: SurfaceLook,
    shadow: bool,
    sun_colour: f32,
) -> (Rgba8, (u32, u32)) {
    let m = mirror();
    let vp = perspective(m.eye, m.p + Vec3::new(0.4, 0.0, -0.3));
    let mut r = renderer_of(SIZE, SIZE);
    r.set_surface_look(look);
    r.set_lighting(sun(m.l, sun_colour, 0.0));
    let model = plate(Some(flat_image(rough, 1.0)));
    let set = glb::model_set(std::slice::from_ref(&model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    r.set_view_proj(vp);
    let mut instances = vec![Instance {
        model: Mat4::IDENTITY.to_cols_array_2d(),
        color: [1.0; 4],
    }];
    if shadow {
        let l = LightLook::embedded();
        r.set_sun_shadow(Some(SunShadow::from_params(
            &l.preset("day").unwrap().shadow,
            &l.shadow_map,
        )));
        // A small plate 1 m up on the sun's ray to the mirror point, out of the eye's way.
        let q = m.p + m.l / m.l.y;
        instances.push(Instance {
            model: (Mat4::from_translation(Vec3::new(q.x, 1.0, q.z))
                * Mat4::from_scale(Vec3::new(0.25, 1.0, 0.25)))
            .to_cols_array_2d(),
            color: [1.0; 4],
        });
    }
    r.set_mesh_instances(MeshId(BUILTIN_MESHES as u16), &instances);
    let img = r.render_to_image().unwrap();
    (img, project(vp, m.p, SIZE))
}

fn sharp_look() -> SurfaceLook {
    SurfaceLook {
        min_roughness: 0.05,
        ..SurfaceLook::embedded()
    }
}

/// The linear value of the red channel at a pixel.
fn lin(img: &Rgba8, x: u32, y: u32) -> f32 {
    srgb_to_linear(img.pixel(x, y)[0])
}

/// The brightest red value in the 9 x 9 pixels round `at`.
fn window_max(img: &Rgba8, at: (u32, u32)) -> f32 {
    let mut best = 0.0f32;
    for y in at.1 - 4..=at.1 + 4 {
        for x in at.0 - 4..=at.0 + 4 {
            best = best.max(lin(img, x, y));
        }
    }
    best
}

#[test]
fn a_mirror_flat_metal_plate_has_its_highlight_at_the_mirror_pixel_with_the_cpu_value() {
    let m = mirror();
    let (img, at) = mirror_picture(0.2, sharp_look(), false, 0.01);
    // The centre of the pixels above half the peak is the mirror pixel (within 2.5 px).
    let peak = (4..SIZE - 4)
        .flat_map(|y| (4..SIZE - 4).map(move |x| (x, y)))
        .map(|(x, y)| lin(&img, x, y))
        .fold(0.0f32, f32::max);
    let (mut sx, mut sy, mut sw) = (0.0, 0.0, 0.0);
    for y in 4..SIZE - 4 {
        for x in 4..SIZE - 4 {
            let v = lin(&img, x, y);
            if v > peak * 0.5 {
                sx += (x as f32 + 0.5) * v;
                sy += (y as f32 + 0.5) * v;
                sw += v;
            }
        }
    }
    let (cx, cy) = (sx / sw, sy / sw);
    println!("centre ({cx:.1}, {cy:.1}), mirror pixel {at:?}, peak {peak:.4}");
    assert!(
        (cx - (at.0 as f32 + 0.5)).abs() < 2.5 && (cy - (at.1 as f32 + 0.5)).abs() < 2.5,
        "the highlight is at ({cx:.1}, {cy:.1}), the mirror pixel is {at:?}"
    );
    // The value at the mirror pixel: sun 0.01 x the CPU highlight, F0 = the plate's linear grey (a
    // metal takes its albedo as F0).
    let f0 = srgb_to_linear(188);
    let want = 0.01 * sun_specular(Vec3::Y, m.v, m.l, 0.2, f0, 0.05);
    let got = window_max(&img, at);
    println!("CPU {want:.4}, GPU {got:.4}");
    assert!(
        (got - want).abs() < 0.2 * want,
        "the GPU highlight {got} vs the CPU copy {want}"
    );
}

#[test]
fn the_roughness_floor_widens_a_too_sharp_highlight() {
    let at_peak = |look: SurfaceLook| {
        let (img, at) = mirror_picture(0.1, look, false, 0.001);
        window_max(&img, at)
    };
    let sharp = at_peak(sharp_look());
    let floored = at_peak(SurfaceLook::embedded());
    println!("peak with a floor of 0.05: {sharp:.4}, with the shipped 0.25: {floored:.4}");
    assert!(sharp > 4.0 * floored, "{sharp} vs {floored}");
}

#[test]
fn the_sun_shadow_takes_the_highlight_away() {
    let (lit, at) = mirror_picture(0.3, sharp_look(), false, 0.1);
    let (dark, _) = mirror_picture(0.3, sharp_look(), true, 0.1);
    let l = LightLook::embedded();
    let strength = l.preset("day").unwrap().shadow.strength;
    let (a, b) = (
        srgb_to_linear(lit.pixel(at.0, at.1)[0]),
        srgb_to_linear(dark.pixel(at.0, at.1)[0]),
    );
    println!("lit {a:.4}, shadowed {b:.4}, strength {strength}");
    assert!(
        b < a * (1.0 - strength + 0.15),
        "the shadowed highlight is only the unshadowed share: {b} vs {a}"
    );
}

#[test]
fn a_bump_cannot_light_a_face_that_turns_away_from_the_sun() {
    // The sun is below the plate's horizon (it shines on the underside): the plate faces away. The
    // dome tilts parts of its surface towards the sun, but the geometry shades them.
    let vp = perspective(eye_above(), Vec3::ZERO);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(sun(Vec3::new(0.9, -0.1, 0.0), 1.0, 0.0));
    let dome = plate(Some(dome_image(0.9)));
    let img = draw(&mut r, &dome, vp);
    let p = project(vp, Vec3::new(0.8, 0.0, 0.0), SIZE);
    let v = level(&img, p);
    assert!(v < 8.0, "no ambient, no sun on this face: {v}");
}

// ---------------------------------------------------------------------------------------------
// Shimmer

/// The flicker of a far plate: the standard deviation of a pixel across 8 sub-pixel shifts of the
/// camera, summed over the plate and divided by the sum of the pixels' means (the share of its light
/// that flickers; a highlight that is rare and sharp has a large share, a wide dim one a small one).
fn shimmer(look: SurfaceLook, detail: Image) -> f32 {
    let model = plate(Some(detail));
    let mut r = renderer_of(SIZE, SIZE);
    r.set_surface_look(look);
    r.set_lighting(sun(Vec3::new(0.3, 0.8, 0.2), 0.3, 0.0));
    // The plate seen from 12 m: 4 m of it is about 77 of the 128 pixels, a texel about a pixel and a
    // quarter. The camera moves over one pixel (0.05 m at this distance) in 8 steps, each a different
    // fraction of a pixel in both directions.
    let pixel = 0.052;
    let mut shots = Vec::new();
    for i in 0..8 {
        let shift = Vec3::new(i as f32 / 8.0, 0.0, ((i * 3) % 8) as f32 / 8.0) * pixel;
        let eye = Vec3::new(0.0, 9.0, 8.0) + shift;
        shots.push(draw(&mut r, &model, perspective(eye, shift)));
    }
    let centre = SIZE / 2;
    let mut total = 0.0;
    let mut light = 0.0;
    for y in centre - 20..centre + 20 {
        for x in centre - 20..centre + 20 {
            let values: Vec<f32> = shots
                .iter()
                .map(|s| {
                    let p = s.pixel(x, y);
                    srgb_to_linear(p[1])
                })
                .collect();
            let mean = values.iter().sum::<f32>() / 8.0;
            let var = values.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / 8.0;
            total += var.sqrt();
            light += mean;
        }
    }
    total / light.max(1e-6)
}

/// Fine noise: a normal that changes from texel to texel, shiny bare metal (no diffuse light, so that
/// what flickers is the highlight).
fn noisy_image(rough: f32) -> Image {
    image_of(|x, y| {
        let h = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)) % 1000;
        let h2 = (x.wrapping_mul(83_492_791) ^ y.wrapping_mul(2_654_435_761)) % 1000;
        dt(
            (h as f32 / 1000.0 - 0.5) * 1.4,
            (h2 as f32 / 1000.0 - 0.5) * 1.4,
            rough,
            1.0,
        )
    })
}

#[test]
fn a_far_shiny_bumpy_plate_does_not_shimmer() {
    let guarded = shimmer(SurfaceLook::embedded(), noisy_image(0.1));
    let unguarded = shimmer(
        SurfaceLook {
            min_roughness: 0.05,
            specular_aa: 0.0,
            ..SurfaceLook::embedded()
        },
        noisy_image(0.1),
    );
    println!("shimmer: guarded {guarded:.4}, unguarded {unguarded:.4}");
    assert!(
        guarded * 1.5 < unguarded,
        "the roughness floor and the specular anti-aliasing calm the flicker: {guarded} vs {unguarded}"
    );
}

// ---------------------------------------------------------------------------------------------
// Goldens: a riveted plate, painted on the right, bare steel on the left

fn riveted_image() -> Image {
    image_of(|x, y| {
        let (u, v) = ((x as f32 + 0.5) / TEX as f32, (y as f32 + 0.5) / TEX as f32);
        // The left third is bare steel (metal 1, roughness 0.35), the rest paint (0.7).
        let (rough, metal) = if u < 0.34 { (0.35, 1.0) } else { (0.7, 0.0) };
        // A row of rivets: domes of radius 0.045 at v = 0.5, every 1/6 of the plate.
        let cell = (u * 6.0).fract() - 0.5;
        let dx = cell / 6.0;
        let dy = v - 0.5;
        let r = (dx * dx + dy * dy).sqrt();
        let rivet = 0.045;
        if r < rivet {
            dt(dx / rivet * 0.9, -dy / rivet * 0.9, rough, metal)
        } else {
            dt(0.0, 0.0, rough, metal)
        }
    })
}

fn riveted_picture(r: &mut Renderer, with_detail: bool, samples: u32) -> Rgba8 {
    assert_eq!(r.set_msaa(samples), samples);
    // A low sun from the right and a little behind the camera.
    r.set_lighting(sun(Vec3::new(0.8, 0.3, 0.45), 1.0, 0.18));
    let model = plate(with_detail.then(riveted_image));
    let vp = perspective(Vec3::new(1.0, 4.0, 5.0), Vec3::new(0.0, 0.0, 0.0));
    draw(r, &model, vp)
}

fn golden(name: &str, actual: &Rgba8) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        image::write_png(&PathBuf::from(dir).join(name), actual).expect("write shot");
    }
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
fn the_plate_without_the_image_matches_its_golden() {
    let mut r = renderer_of(BIG, BIG);
    let img = riveted_picture(&mut r, false, 1);
    golden("surface_plain_msaa1_256.png", &img);
}

#[test]
fn the_riveted_plate_at_one_sample_matches_the_golden() {
    let mut r = renderer_of(BIG, BIG);
    let img = riveted_picture(&mut r, true, 1);
    golden("surface_detail_msaa1_256.png", &img);
}

#[test]
fn the_riveted_plate_at_four_samples_matches_the_golden_and_the_rivets_show() {
    let mut r = renderer_of(BIG, BIG);
    let four = riveted_picture(&mut r, true, 4);
    golden("surface_detail_msaa4_256.png", &four);
    let plain = riveted_picture(&mut r, false, 4);
    // The picture with the image differs from the plain one on the rivets and the steel.
    let diff = compare(&four, &plain, 16).unwrap();
    assert!(diff.differing > 200, "{} pixels differ", diff.differing);
    // Leave the scene as other tests expect: 1 sample.
    r.set_msaa(1);
}

/// A part with the detail image and a `team` primitive (zero uv, no texel of its own): the team
/// fragments take the plain path, so their colour is the one with the look off, bit for bit, while the
/// textured plate around them does change. Sweep fix of WP11.11h (before it, the team colour was shaded
/// as bare metal by the image's texel at uv (0, 0)).
#[test]
fn a_team_vertex_in_a_part_with_the_image_keeps_the_plain_path() {
    // Bare metal everywhere: a team fragment on the surface path would lose its diffuse light.
    let mut scene = plate_scene(grey_image(), Some(flat_image(0.3, 1.0)));
    scene.materials.push(("team".into(), [1.0; 3]));
    let corners = [(-0.6, 0.6), (0.6, 0.6), (0.6, -0.6), (-0.6, -0.6)];
    let team = Prim {
        positions: corners.iter().map(|&(x, z)| [x, 0.3, z]).collect(),
        normals: vec![[0.0, 1.0, 0.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        material: 1,
        ..Prim::default()
    };
    scene.nodes.push(Node {
        name: "team_mesh_LOD0".into(),
        prim: Some(team),
        ..Node::default()
    });
    let child = scene.nodes.len() - 1;
    scene.nodes[1].children.push(child);
    let model = load(&scene).unwrap();
    assert_eq!(model.levels[0].parts.len(), 1, "one part: plate and team");
    assert!(model.levels[0].parts[0].mesh.detail.is_some());

    let vp = perspective(eye_above(), Vec3::ZERO);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(sun(Vec3::new(0.6, 0.5, 0.2), 0.9, 0.2));
    let on = draw(&mut r, &model, vp);
    let mut off_look = SurfaceLook::embedded();
    off_look.enabled = false;
    r.set_surface_look(off_look);
    let off = draw(&mut r, &model, vp);
    let team_px = project(vp, Vec3::new(0.0, 0.3, 0.0), SIZE);
    let plate_px = project(vp, Vec3::new(1.5, 0.0, 1.5), SIZE);
    println!(
        "team {:.1} / {:.1}, plate {:.1} / {:.1} (on / off)",
        level(&on, team_px),
        level(&off, team_px),
        level(&on, plate_px),
        level(&off, plate_px)
    );
    for dy in 0..5 {
        for dx in 0..5 {
            let (x, y) = (team_px.0 + dx - 2, team_px.1 + dy - 2);
            assert_eq!(on.pixel(x, y), off.pixel(x, y), "team pixel ({x}, {y})");
            let p = on.pixel(x, y);
            assert!(p[0] > 60, "the team colour is lit: {p:?}");
        }
    }
    assert!(
        (level(&on, plate_px) - level(&off, plate_px)).abs() > 10.0,
        "the plate itself is shaded by the image"
    );
}

/// A textured part whose uv does not change over a triangle has no tangent frame: a fully tilted
/// texel there would give a random tangent from the interpolation noise (streaks), or a zero shading
/// normal (NaN after `normalize`). The shader keeps the geometric normal instead: the picture is the
/// one of a flat texel. Sweep fix of WP11.11h.
#[test]
fn a_degenerate_uv_frame_keeps_the_geometric_normal() {
    let frozen = |detail: Image| {
        let mut scene = plate_scene(grey_image(), Some(detail));
        if let Some(p) = &mut scene.nodes[2].prim {
            p.uvs = Some(vec![[0.5, 0.5]; 4]);
        }
        load(&scene).unwrap()
    };
    let tilted = frozen(image_of(|_, _| dt(1.0, 0.0, 0.6, 0.0)));
    let flat = frozen(flat_image(0.6, 0.0));
    let vp = perspective(eye_above(), Vec3::ZERO);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(sun(Vec3::new(0.6, 0.5, 0.2), 0.9, 0.2));
    let a = draw(&mut r, &tilted, vp);
    let b = draw(&mut r, &flat, vp);
    let centre = project(vp, Vec3::ZERO, SIZE);
    println!(
        "tilted {:.1}, flat {:.1}",
        level(&a, centre),
        level(&b, centre)
    );
    let diff = compare(&a, &b, 2).unwrap();
    assert_eq!(diff.differing, 0, "max channel {}", diff.max_channel);
    assert!(level(&b, centre) > 40.0, "the plate is lit");
}
