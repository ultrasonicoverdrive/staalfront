//! Base-colour textures (WP11.7b) on a hand-built textured GLB: a flat quad
//! with known UVs and a generated texture, loaded by the engine's own loader
//! and drawn by the engine's own renderer offscreen.
//!
//! - orientation: the image's top-left texel lands on the quad corner with
//!   UV (0, 0), the top row of the image at `v = 0` (no V flip);
//! - colour space: a texel of sRGB `c` draws like an untextured quad whose
//!   base colour factor is the linear value of `c` (the texture is sRGB);
//! - mips: a 1-texel checker drawn 8 times smaller is an even grey, not a
//!   pattern of black and white pixels;
//! - the cache: the same image in two parts uploads once, two different
//!   images twice;
//! - the loader refuses an external image URI, an oversized texture, a skin
//!   and an animation clip, each with its own message.

use glam::{Mat4, Vec3};
use sf_render::glb::writer::{self, Image, Node, Prim, Scene};
use sf_render::glb::{self, AxisConvention, GlbError, LoadedModel, load_glb};
use sf_render::model::{BUILTIN_MESHES, MeshId};
use sf_render::scene::Instance;
use sf_render::texture;
use sf_render::{GpuOptions, Renderer};

const SIZE: u32 = 64;
/// Quadrant colours of the orientation texture, sRGB: top-left, top-right,
/// bottom-left, bottom-right of the image.
const QUADRANTS: [[u8; 3]; 4] = [[200, 30, 30], [30, 180, 40], [40, 50, 210], [128, 128, 128]];

fn renderer() -> Renderer {
    let mut r = Renderer::headless(SIZE, SIZE, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(
                SIZE,
                SIZE,
                &GpuOptions {
                    backends: sf_render::wgpu::Backends::PRIMARY,
                    ..GpuOptions::default()
                },
            )
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_background([0, 0, 0]);
    r
}

/// The horizontal unit quad of `MeshData::plane` (counter-clockwise from
/// `+Y`), UV `u = x + 0.5`, `v = z + 0.5`.
fn quad(material: usize, uvs: bool) -> Prim {
    let positions = vec![
        [-0.5, 0.0, -0.5],
        [-0.5, 0.0, 0.5],
        [0.5, 0.0, 0.5],
        [0.5, 0.0, -0.5],
    ];
    let uv = positions.iter().map(|p| [p[0] + 0.5, p[2] + 0.5]).collect();
    Prim {
        normals: vec![[0.0, 1.0, 0.0]; 4],
        positions,
        indices: vec![0, 1, 2, 0, 2, 3],
        material,
        uvs: uvs.then_some(uv),
        ..Prim::default()
    }
}

/// A model whose parts are `parts` (name, primitive), each its own part node.
fn scene(materials: Vec<(String, [f32; 3])>, parts: Vec<(&str, Prim)>) -> Scene {
    let mut nodes = vec![Node {
        name: "m_LOD0".into(),
        ..Node::default()
    }];
    for (name, prim) in parts {
        let at = nodes.len();
        nodes[0].children.push(at);
        nodes.push(Node {
            name: format!("{name}_LOD0"),
            children: vec![at + 1],
            ..Node::default()
        });
        nodes.push(Node {
            name: format!("{name}_mesh_LOD0"),
            prim: Some(prim),
            ..Node::default()
        });
    }
    Scene {
        materials,
        nodes,
        roots: vec![0],
        version: "2.0".into(),
        ..Scene::default()
    }
}

fn png(width: u32, height: u32, texel: impl Fn(u32, u32) -> [u8; 3]) -> Image {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let [r, g, b] = texel(x, y);
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    Image::Embedded {
        bytes: texture::encode_png(width, height, &rgba),
        mime: "image/png".into(),
    }
}

/// 64x64, one colour per quadrant ([`QUADRANTS`]).
fn quadrant_image() -> Image {
    png(64, 64, |x, y| {
        QUADRANTS[(usize::from(y >= 32) * 2) + usize::from(x >= 32)]
    })
}

/// 64x64 checker of single texels, black and white.
fn checker_image() -> Image {
    png(
        64,
        64,
        |x, y| if (x + y) % 2 == 0 { [255; 3] } else { [0; 3] },
    )
}

fn textured(image: Image) -> Scene {
    let mut s = scene(
        vec![("cloth".into(), [1.0; 3])],
        vec![("body", quad(0, true))],
    );
    s.images = vec![image];
    s.base_textures = vec![(0, 0)];
    s
}

fn load(s: &Scene) -> Result<LoadedModel, GlbError> {
    load_glb(&writer::write(s), &AxisConvention::ENGINE)
}

/// Draw the first mesh of `model` at `at` (scaled by `scale`), seen straight
/// down: screen right is `+X`, screen up is `-Z`, so `v` grows downwards.
/// `half` is half the width of the view in metres.
fn draw(r: &mut Renderer, model: &LoadedModel, at: Vec3, scale: f32, half: f32) -> [[u8; 4]; 4096] {
    let set = glb::model_set(std::slice::from_ref(model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    let view =
        glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 10.0, 0.0), Vec3::ZERO, Vec3::NEG_Z);
    let proj = glam::camera::rh::proj::directx::orthographic(-half, half, -half, half, 0.1, 20.0);
    r.set_view_proj(proj * view);
    let model_m = Mat4::from_translation(at) * Mat4::from_scale(Vec3::splat(scale));
    r.set_mesh_instances(
        MeshId(BUILTIN_MESHES as u16),
        &[Instance {
            model: model_m.to_cols_array_2d(),
            color: [1.0; 4],
        }],
    );
    let img = r.render_to_image().unwrap();
    let mut out = [[0u8; 4]; 4096];
    for y in 0..SIZE {
        for x in 0..SIZE {
            out[(y * SIZE + x) as usize] = img.pixel(x, y);
        }
    }
    out
}

fn px(img: &[[u8; 4]; 4096], x: u32, y: u32) -> [u8; 4] {
    img[(y * SIZE + x) as usize]
}

fn srgb_to_linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn close(a: [u8; 4], b: [u8; 4], tol: u8) -> bool {
    (0..3).all(|i| a[i].abs_diff(b[i]) <= tol)
}

#[test]
fn the_texture_is_upright_and_srgb() {
    let model = load(&textured(quadrant_image())).unwrap();
    let mesh = &model.levels[0].parts[0].mesh;
    assert_eq!(mesh.uvs.len(), mesh.vertices.len());
    let tex = mesh.texture.as_ref().expect("a texture");
    assert_eq!((tex.width(), tex.height()), (64, 64));
    // Decoded rows top first: texel (0, 0) is the top-left quadrant.
    assert_eq!(&tex.rgba()[..3], &QUADRANTS[0]);

    let mut r = renderer();
    let img = draw(&mut r, &model, Vec3::ZERO, 1.0, 0.5);
    // The untextured reference: one quad per quadrant colour, its base colour
    // factor the linear value of the sRGB texel, so the vertex-colour path
    // draws what the textured path must draw.
    let centres = [(16, 16), (48, 16), (16, 48), (48, 48)];
    for (q, &(x, y)) in QUADRANTS.iter().zip(&centres) {
        let factor = q.map(srgb_to_linear);
        let reference = load(&scene(
            vec![("flat".into(), factor)],
            vec![("body", quad(0, false))],
        ))
        .unwrap();
        let want = px(&draw(&mut r, &reference, Vec3::ZERO, 1.0, 0.5), 32, 32);
        let got = px(&img, x, y);
        assert!(
            close(got, want, 2),
            "quadrant {q:?} at ({x}, {y}): textured {got:?}, untextured reference {want:?}"
        );
    }
}

#[test]
fn a_far_checker_samples_the_mips() {
    let model = load(&textured(checker_image())).unwrap();
    let mut r = renderer();
    // 64 texels on 8 pixels: the 8x8 level. The quad is moved by half a texel
    // so that without mips every pixel centre would hit one texel squarely.
    let half_texel = 0.5 / 64.0;
    let img = draw(
        &mut r,
        &model,
        Vec3::new(half_texel, 0.0, half_texel),
        1.0,
        4.0,
    );
    assert_eq!(r.texture_stats().last_mip_levels, 7, "64x64 has 7 levels");
    // The quad covers pixels 28..36; look at its inside.
    let inside: Vec<u8> = (29..35)
        .flat_map(|y| (29..35).map(move |x| (x, y)))
        .map(|(x, y)| px(&img, x, y)[1])
        .collect();
    // Averaged in linear light, half white and half black is linear 0.5: what an untextured quad
    // with base colour factor 0.5 draws. Without mips every pixel hits one texel (all white here).
    let reference = load(&scene(
        vec![("grey".into(), [0.5; 3])],
        vec![("body", quad(0, false))],
    ))
    .unwrap();
    let want = px(&draw(&mut r, &reference, Vec3::ZERO, 1.0, 0.5), 32, 32)[1];
    assert!(
        inside.iter().all(|&g| g.abs_diff(want) <= 4),
        "a minified checker must be the grey of linear 0.5 ({want}) through the mips, got {inside:?}"
    );
}

#[test]
fn equal_images_upload_once_and_different_ones_twice() {
    let two = |second: Image| {
        let mut s = scene(
            vec![("a".into(), [1.0; 3]), ("b".into(), [1.0; 3])],
            vec![("left", quad(0, true)), ("right", quad(1, true))],
        );
        s.images = vec![quadrant_image(), second];
        s.base_textures = vec![(0, 0), (1, 1)];
        load(&s).unwrap()
    };
    let same = two(quadrant_image());
    let differ = two(checker_image());
    let meshes = |m: &LoadedModel| {
        m.levels[0]
            .parts
            .iter()
            .map(|p| p.mesh.clone())
            .collect::<Vec<_>>()
    };
    // Bytes per loaded set: equal content counts once, 64x64 with 7 levels.
    let one = (64 * 64 + 32 * 32 + 16 * 16 + 64 + 16 + 4 + 1) * 4;
    assert_eq!(texture::texture_bytes(&meshes(&same)), one);
    assert_eq!(texture::texture_bytes(&meshes(&differ)), 2 * one);

    let mut r = renderer();
    let white = r.texture_stats();
    assert_eq!((white.textures, white.uploads, white.bytes), (1, 1, 4));
    r.set_model_meshes(&meshes(&same));
    let s = r.texture_stats();
    assert_eq!(s.uploads, 2, "white + one image: {s:?}");
    assert!(s.cache_hits >= 1, "{s:?}");
    assert_eq!(s.bytes, 4 + one);
    // Loading the same set again hits the cache for both meshes.
    r.set_model_meshes(&meshes(&same));
    assert_eq!(r.texture_stats().uploads, 2);
    r.set_model_meshes(&meshes(&differ));
    let d = r.texture_stats();
    assert_eq!(d.uploads, 3, "a different image is a new upload: {d:?}");
    assert_eq!(d.textures, 3);
}

#[test]
fn the_loader_refuses_what_it_cannot_draw_with_a_message() {
    let message = |s: &Scene| load(s).unwrap_err().to_string();

    let mut uri = textured(quadrant_image());
    uri.images = vec![Image::Uri("cloth.png".into())];
    let m = message(&uri);
    assert!(m.contains("external image URI (cloth.png)"), "{m}");

    let big = textured(png(texture::MAX_TEXTURE_SIDE * 2, 1, |_, _| [9; 3]));
    let m = message(&big);
    assert!(m.contains("texture 4096x1 is larger than 2048x2048"), "{m}");

    let mut skin = textured(quadrant_image());
    skin.extra_json = ",\"skins\":[{\"joints\":[0]}]".into();
    assert!(message(&skin).contains("skins"), "{}", message(&skin));

    let mut clip = textured(quadrant_image());
    clip.extra_json = ",\"animations\":[{\"channels\":[],\"samplers\":[]}]".into();
    assert!(
        message(&clip).contains("animation clips"),
        "{}",
        message(&clip)
    );

    let jpeg = textured(Image::Embedded {
        bytes: vec![0xff, 0xd8, 0xff, 0xe0, 0, 0],
        mime: "image/jpeg".into(),
    });
    assert!(message(&jpeg).contains("JPEG"), "{}", message(&jpeg));

    // One part, a textured and an untextured (not team) material.
    let mut mixed = scene(
        vec![("cloth".into(), [1.0; 3]), ("steel".into(), [0.3; 3])],
        vec![("body", quad(1, false))],
    );
    mixed.nodes[2].prim = None;
    mixed.nodes.push(Node {
        name: "a_LOD0".into(),
        prim: Some(quad(0, true)),
        ..Node::default()
    });
    mixed.nodes.push(Node {
        name: "b_LOD0".into(),
        prim: Some(quad(1, false)),
        ..Node::default()
    });
    mixed.nodes[1].children = vec![3, 4];
    mixed.images = vec![quadrant_image()];
    mixed.base_textures = vec![(0, 0)];
    let m = message(&mixed);
    assert!(
        m.contains("textured and untextured materials in one part"),
        "{m}"
    );

    // A textured primitive without TEXCOORD_0.
    let mut no_uv = textured(quadrant_image());
    no_uv.nodes[2].prim = Some(quad(0, false));
    let m = message(&no_uv);
    assert!(m.contains("TEXCOORD_0"), "{m}");
}

#[test]
fn a_team_part_next_to_a_textured_one_keeps_its_uvs_at_zero() {
    let mut s = scene(
        vec![("cloth".into(), [1.0; 3]), ("team".into(), [1.0; 3])],
        vec![("body", quad(0, true))],
    );
    // Team primitive merged into the textured part.
    s.nodes.push(Node {
        name: "flag_LOD0".into(),
        prim: Some(quad(1, false)),
        ..Node::default()
    });
    s.nodes[1].children.push(3);
    s.images = vec![quadrant_image()];
    s.base_textures = vec![(0, 0)];
    let m = load(&s).unwrap();
    let mesh = &m.levels[0].parts[0].mesh;
    assert_eq!(mesh.vertices.len(), 8);
    assert_eq!(mesh.uvs.len(), 8);
    assert!(mesh.uvs[4..].iter().all(|uv| *uv == [0.0, 0.0]));
}

/// The vertex-colour path is unchanged bit for bit: the built-in test scene
/// plus a glTF model with team colour and plain materials, drawn with the
/// shipped shader, equals the same frame drawn with the shader as it was
/// before textures (no texture factor). Every untextured mesh samples the
/// white texel, which is exactly 1.0.
#[test]
fn untextured_meshes_draw_bit_identically_to_the_shader_without_textures() {
    let mut r = renderer();
    r.set_background([90, 140, 200]);
    r.set_scene(&sf_render::scene::test_scene());
    let axes = AxisConvention::ENGINE;
    let model = load_glb(&writer::write(&writer::orientation(&axes)), &axes).unwrap();
    let set = glb::model_set(std::slice::from_ref(&model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    for i in 0..set.extra_meshes().len() {
        r.set_mesh_instances(
            MeshId((BUILTIN_MESHES + i) as u16),
            &[Instance {
                model: (Mat4::from_translation(Vec3::new(0.0, 0.0, 1.5))
                    * Mat4::from_scale(Vec3::splat(0.8)))
                .to_cols_array_2d(),
                color: [0.2, 0.4, 0.9, 1.0],
            }],
        );
    }
    let now = r.render_to_image().unwrap();
    let before = sf_render::EMBEDDED_SHADER.replace("in.color * base * lit", "in.color * lit");
    assert_ne!(before, sf_render::EMBEDDED_SHADER);
    r.reload_shader(&before).unwrap();
    let old = r.render_to_image().unwrap();
    assert!(
        old == now,
        "the untextured frame changed with the texture factor"
    );
    assert_eq!(r.texture_stats().uploads, 1, "only the white texel");
}
