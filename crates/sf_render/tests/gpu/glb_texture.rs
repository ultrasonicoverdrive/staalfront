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
//!   no mesh uses and an animation clip without a skin (WP11.7e-1), each with
//!   its own message.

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
            Renderer::headless(SIZE, SIZE, &GpuOptions::test_hardware())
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
    draw_tinted(r, model, at, scale, half, [1.0; 4])
}

/// [`draw`] with the instance (player) colour `color`.
fn draw_tinted(
    r: &mut Renderer,
    model: &LoadedModel,
    at: Vec3,
    scale: f32,
    half: f32,
    color: [f32; 4],
) -> [[u8; 4]; 4096] {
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
            color,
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
    // The stats describe the loaded set: loading it again gives the same numbers, not twice them.
    r.set_model_meshes(&meshes(&same));
    assert_eq!(r.texture_stats(), s);
    r.set_model_meshes(&meshes(&differ));
    let d = r.texture_stats();
    assert_eq!(d.uploads, 3, "a different image is a new upload: {d:?}");
    assert_eq!((d.textures, d.bytes), (3, 4 + 2 * one));
    // A set without textures releases them all: only the white texel stays.
    r.set_model_meshes::<sf_render::mesh::MeshData>(&[]);
    assert_eq!(r.texture_stats(), white);
}

/// Two different images forced onto one content key still upload twice: the
/// cache compares the texels on a key hit.
#[test]
fn a_key_collision_is_two_uploads_not_one_picture() {
    let model = |image: Image| {
        let m = load(&textured(image)).unwrap();
        let mut mesh = (*m.levels[0].parts[0].mesh).clone();
        let t = (**mesh.texture.as_ref().unwrap()).clone().with_key(7);
        mesh.texture = Some(std::sync::Arc::new(t));
        mesh
    };
    let (a, b) = (model(quadrant_image()), model(checker_image()));
    assert_eq!(
        a.texture.as_ref().unwrap().key(),
        b.texture.as_ref().unwrap().key()
    );
    let mut r = renderer();
    r.set_model_meshes(&[a, b]);
    let s = r.texture_stats();
    assert_eq!((s.uploads, s.textures, s.cache_hits), (3, 3, 0), "{s:?}");
}

/// A textured mesh whose UVs do not match its vertices is a bug, not a quiet
/// draw of texel (0, 0).
#[test]
#[should_panic(expected = "a textured mesh with 0 UVs for 4 vertices")]
fn a_textured_mesh_without_its_uvs_is_refused_at_upload() {
    let m = load(&textured(quadrant_image())).unwrap();
    let mut mesh = (*m.levels[0].parts[0].mesh).clone();
    mesh.uvs.clear();
    let mut r = renderer();
    r.set_model_meshes(&[mesh]);
}

/// UVs outside 0..1 repeat (glTF's default wrap): with `u, v` in 0..2 the
/// top-left quadrant shows up at both a quarter and five quarters.
#[test]
fn uvs_outside_the_unit_square_repeat() {
    let mut s = textured(quadrant_image());
    if let Some(p) = &mut s.nodes[2].prim {
        p.uvs = Some(
            p.positions
                .iter()
                .map(|q| [(q[0] + 0.5) * 2.0, (q[2] + 0.5) * 2.0])
                .collect(),
        );
    }
    let model = load(&s).unwrap();
    let mut r = renderer();
    let img = draw(&mut r, &model, Vec3::ZERO, 1.0, 0.5);
    // Pixel 8 is u = 0.25, pixel 40 is u = 1.25: both in the top-left quadrant.
    let (a, b) = (px(&img, 8, 8), px(&img, 40, 40));
    assert!(close(a, b, 2), "{a:?} vs {b:?}");
    assert!(
        a[0] > 150 && a[2] < 60,
        "the top-left (red) quadrant: {a:?}"
    );
}

/// Images that no material uses as base colour are not decoded: a JPEG normal
/// map or a 4096 image beside a PNG base colour does not stop the load.
#[test]
fn images_of_other_slots_are_not_decoded() {
    for unused in [
        Image::Embedded {
            bytes: vec![0xff, 0xd8, 0xff, 0xe0, 0, 0],
            mime: "image/jpeg".into(),
        },
        png(4096, 1, |_, _| [1; 3]),
    ] {
        let mut s = textured(quadrant_image());
        s.images.push(unused);
        let m = load(&s).unwrap();
        assert!(m.levels[0].parts[0].mesh.texture.is_some());
    }
}

/// Rewrite the JSON chunk of a GLB (tests: members the writer cannot write).
fn patch(glb: &[u8], f: impl FnOnce(String) -> String) -> Vec<u8> {
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json = String::from_utf8(glb[20..20 + json_len].to_vec()).unwrap();
    let mut json = f(json.trim_end().to_owned()).into_bytes();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let rest = &glb[20 + json_len..];
    let mut out = Vec::new();
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&((20 + json.len() + rest.len()) as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(rest);
    out
}

/// The branches of the one-texture-per-part rule, each with its message.
#[test]
fn the_part_rules_for_textures() {
    let message = |s: &Scene| load(s).unwrap_err().to_string();
    // Two leaf primitives in part `body`: materials and UVs per leaf.
    let part = |first: Prim, second: Prim, materials: Vec<(String, [f32; 3])>| {
        let mut s = scene(materials, vec![("body", first)]);
        s.nodes.push(Node {
            name: "second_LOD0".into(),
            prim: Some(second),
            ..Node::default()
        });
        s.nodes[1].children.push(3);
        s
    };
    let cloth_team = || vec![("cloth".into(), [1.0; 3]), ("team".into(), [1.0; 3])];

    // Team first, then textured: the team vertices get zero UVs backfilled.
    let mut s = part(quad(1, false), quad(0, true), cloth_team());
    s.images = vec![quadrant_image()];
    s.base_textures = vec![(0, 0)];
    let m = load(&s).unwrap();
    let mesh = &m.levels[0].parts[0].mesh;
    assert_eq!((mesh.vertices.len(), mesh.uvs.len()), (8, 8));
    assert!(mesh.uvs[..4].iter().all(|uv| *uv == [0.0, 0.0]));
    assert_eq!(
        mesh.uvs[4..],
        [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]
    );

    // Untextured (not team) first, then textured: refused.
    let mut s = part(
        quad(1, false),
        quad(0, true),
        vec![("cloth".into(), [1.0; 3]), ("steel".into(), [0.3; 3])],
    );
    s.images = vec![quadrant_image()];
    s.base_textures = vec![(0, 0)];
    assert!(message(&s).contains("part body: textured and untextured materials in one part"));

    // Two different textures in one part.
    let mut s = part(
        quad(0, true),
        quad(1, true),
        vec![("a".into(), [1.0; 3]), ("b".into(), [1.0; 3])],
    );
    s.images = vec![quadrant_image(), checker_image()];
    s.base_textures = vec![(0, 0), (1, 1)];
    assert!(message(&s).contains("part body: two different base-colour textures"));

    // A texture on the team material.
    let mut s = textured(quadrant_image());
    s.materials[0].0 = "team".into();
    assert!(message(&s).contains("a base-colour texture on the team material"));

    // TEXCOORD_1.
    let bytes = patch(&writer::write(&textured(quadrant_image())), |j| {
        j.replace(
            "\"baseColorTexture\":{\"index\":0}",
            "\"baseColorTexture\":{\"index\":0,\"texCoord\":1}",
        )
    });
    let e = load_glb(&bytes, &AxisConvention::ENGINE)
        .unwrap_err()
        .to_string();
    assert!(e.contains("TEXCOORD_1 (only TEXCOORD_0)"), "{e}");

    // A texture coordinate that is not finite.
    let mut s = textured(quadrant_image());
    if let Some(p) = &mut s.nodes[2].prim {
        p.uvs.as_mut().unwrap()[1] = [f32::NAN, 0.0];
    }
    assert!(message(&s).contains("a texture coordinate is not finite"));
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
    assert!(
        message(&skin).contains("skins: a skin that no mesh node uses"),
        "{}",
        message(&skin)
    );

    let mut clip = textured(quadrant_image());
    clip.extra_json = ",\"animations\":[{\"channels\":[],\"samplers\":[]}]".into();
    assert!(
        message(&clip)
            .contains("animation clips without a skin (only skinned models are animated)"),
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

/// The white texel multiplies by exactly 1.0: the built-in test scene plus a
/// glTF model with team colour and plain materials, drawn with the shipped
/// shader, equals byte for byte the same frame on the same pipeline with the
/// texture factor taken out of the shader. This is not main's shader or
/// pipeline; the comparison with main rests on the goldens (with their
/// tolerance), which all pass unchanged. Shown on software adapters only (lavapipe here
/// and on Linux CI, WARP on Windows CI); a hardware driver is not covered.
#[test]
fn the_white_texel_multiplies_by_exactly_one() {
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
    let before = sf_render::EMBEDDED_SHADER.replace("albedo * lit", "in.color * lit");
    assert_ne!(before, sf_render::EMBEDDED_SHADER);
    r.reload_shader(&before).unwrap();
    let old = r.render_to_image().unwrap();
    assert!(
        old == now,
        "the untextured frame changed with the texture factor"
    );
    assert_eq!(r.texture_stats().uploads, 1, "only the white texel");
}

/// Team colour is never textured: a `team` quad in a textured part (its UVs
/// are zero, so it would sample the red top-left texel) draws exactly like an
/// untextured team quad with the same player colour.
#[test]
fn team_vertices_are_never_textured() {
    let blue = [0.2, 0.4, 0.9, 1.0];
    let materials = || vec![("cloth".into(), [1.0; 3]), ("team".into(), [1.0; 3])];
    // Part `body`: the team quad at the origin, the textured quad out of view at x = 5.
    let mut s = scene(materials(), vec![("body", quad(1, false))]);
    s.nodes.push(Node {
        name: "cloth_LOD0".into(),
        translation: [5.0, 0.0, 0.0],
        prim: Some(quad(0, true)),
        ..Node::default()
    });
    s.nodes[1].children.push(3);
    s.images = vec![quadrant_image()];
    s.base_textures = vec![(0, 0)];
    let textured = load(&s).unwrap();
    assert!(textured.levels[0].parts[0].mesh.texture.is_some());
    let plain = load(&scene(materials(), vec![("body", quad(1, false))])).unwrap();
    assert!(plain.levels[0].parts[0].mesh.texture.is_none());

    let mut r = renderer();
    let a = draw_tinted(&mut r, &textured, Vec3::ZERO, 1.0, 0.5, blue);
    let b = draw_tinted(&mut r, &plain, Vec3::ZERO, 1.0, 0.5, blue);
    for (x, y) in [(8, 8), (32, 32), (56, 56)] {
        let (got, want) = (px(&a, x, y), px(&b, x, y));
        assert_eq!(got, want, "team pixel ({x}, {y}) in a textured part");
        assert!(want[2] > want[0], "the player blue: {want:?}");
    }
}

// ---------------------------------------------------------------- team mask (WP11.7c)

/// Player colours (linear RGB, instance colour) the mask tests draw with.
const BLUE: [f32; 3] = [0.2, 0.4, 0.9];
const ORANGE: [f32; 3] = [0.95, 0.45, 0.05];
/// sRGB grey of the bright and the dark half of the masked bottom-left quadrant.
const BRIGHT: u8 = 255;
const DARK: u8 = 120;

/// 64x64 RGBA image of the mask test model, one quadrant each:
/// top-left opaque red cloth, top-right masked (alpha 0) in white,
/// bottom-left masked in a bright left half and a dark right half (folds
/// painted into the team region), bottom-right opaque green cloth.
fn mask_image() -> Image {
    let mut rgba = Vec::new();
    for y in 0..64u32 {
        for x in 0..64u32 {
            let px: [u8; 4] = match (x >= 32, y >= 32) {
                (false, false) => [QUADRANTS[0][0], QUADRANTS[0][1], QUADRANTS[0][2], 255],
                (true, false) => [255, 255, 255, 0],
                (false, true) => {
                    let g = if x < 16 { BRIGHT } else { DARK };
                    [g, g, g, 0]
                }
                (true, true) => [QUADRANTS[1][0], QUADRANTS[1][1], QUADRANTS[1][2], 255],
            };
            rgba.extend_from_slice(&px);
        }
    }
    Image::Embedded {
        bytes: texture::encode_png(64, 64, &rgba),
        mime: "image/png".into(),
    }
}

fn rgba(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 1.0]
}

/// What the vertex-colour path draws for a quad whose base colour factor is
/// `factor` (linear): the reference for "texture x vertex colour" and for the
/// masked texels, both without any texture.
fn flat(r: &mut Renderer, factor: [f32; 3]) -> [u8; 4] {
    let m = load(&scene(
        vec![("flat".into(), factor)],
        vec![("body", quad(0, false))],
    ))
    .unwrap();
    px(&draw(r, &m, Vec3::ZERO, 1.0, 0.5), 32, 32)
}

/// The masked texels take the player colour, the unmasked keep the texture,
/// with two player colours; the brightness painted into the masked region
/// survives.
#[test]
fn the_mask_texels_take_the_player_colour_and_the_rest_keeps_the_texture() {
    let model = load(&textured(mask_image())).unwrap();
    assert!(
        model.levels[0].parts[0]
            .mesh
            .texture
            .as_ref()
            .unwrap()
            .has_mask()
    );
    let mut r = renderer();
    let blue = draw_tinted(&mut r, &model, Vec3::ZERO, 1.0, 0.5, rgba(BLUE));
    let orange = draw_tinted(&mut r, &model, Vec3::ZERO, 1.0, 0.5, rgba(ORANGE));

    let white = [1.0f32; 3];
    let grey = |g: u8| [srgb_to_linear(g); 3];
    let times = |c: [f32; 3], s: [f32; 3]| [c[0] * s[0], c[1] * s[1], c[2] * s[2]];
    let top_right = (48, 16);
    let bright = (8, 48);
    let dark = (24, 48);
    let cloth_red = (16, 16);
    let cloth_green = (48, 48);

    for (img, player, name) in [(&blue, BLUE, "blue"), (&orange, ORANGE, "orange")] {
        for ((x, y), shade) in [
            (top_right, white),
            (bright, grey(BRIGHT)),
            (dark, grey(DARK)),
        ] {
            let want = flat(&mut r, times(player, shade));
            let got = px(img, x, y);
            assert!(
                close(got, want, 2),
                "{name} team texel ({x}, {y}): drawn {got:?}, player colour x texel {want:?}"
            );
        }
        for ((x, y), q) in [(cloth_red, QUADRANTS[0]), (cloth_green, QUADRANTS[1])] {
            let want = flat(&mut r, q.map(srgb_to_linear));
            let got = px(img, x, y);
            assert!(
                close(got, want, 2),
                "{name} cloth texel ({x}, {y}): drawn {got:?}, texture {want:?}"
            );
        }
    }
    // The unmasked texels do not depend on the player colour, the masked ones do.
    for (x, y) in [cloth_red, cloth_green] {
        assert_eq!(px(&blue, x, y), px(&orange, x, y), "cloth ({x}, {y})");
    }
    for (x, y) in [top_right, bright, dark] {
        assert_ne!(px(&blue, x, y), px(&orange, x, y), "team ({x}, {y})");
    }
    // The painted brightness survives on the team region: the dark half is
    // darker than the bright half in every channel, for both colours.
    for img in [&blue, &orange] {
        let (b, d) = (px(img, bright.0, bright.1), px(img, dark.0, dark.1));
        assert!((0..3).all(|i| d[i] < b[i]), "dark {d:?} vs bright {b:?}");
    }
    // The player colour dominates the masked texels (blue stays blue).
    let t = px(&blue, top_right.0, top_right.1);
    assert!(t[2] > t[0] && t[2] > t[1], "{t:?}");
    let t = px(&orange, top_right.0, top_right.1);
    assert!(t[0] > t[1] && t[1] > t[2], "{t:?}");
}

/// Rec. 709 luminance of a linear colour: the weights of the shader, written out here as
/// literals so that a change of the shader's weights fails the tests below.
fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn linear_to_srgb(l: f32) -> u8 {
    let c = if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A 1x1 texture of the texel `rgba` on a quad whose material factor is `factor`, drawn at
/// the player colour `player`: the middle pixel.
fn one_texel(r: &mut Renderer, factor: [f32; 3], rgba: [u8; 4], player: [f32; 3]) -> [u8; 4] {
    let image = Image::Embedded {
        bytes: texture::encode_png(1, 1, &rgba),
        mime: "image/png".into(),
    };
    let mut s = scene(
        vec![("cloth".into(), factor)],
        vec![("body", quad(0, true))],
    );
    s.images = vec![image];
    s.base_textures = vec![(0, 0)];
    let model = load(&s).unwrap();
    px(
        &draw_tinted(r, &model, Vec3::ZERO, 1.0, 0.5, rgba_of(player)),
        32,
        32,
    )
}

fn rgba_of(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 1.0]
}

/// The brightness of the masked texel sets the brightness of the player colour, and its hue
/// does not: a red texel and the grey of the same luminance draw the same, with the Rec. 709
/// weights (any other weights summing to 1 give another colour).
#[test]
fn the_masked_texel_gives_its_luminance_and_not_its_hue() {
    let mut r = renderer();
    let texel = [200u8, 60, 60];
    let lin = texel.map(srgb_to_linear);
    let y = luma(lin);
    for player in [BLUE, ORANGE] {
        let want = flat(&mut r, player.map(|c| c * y));
        let got = one_texel(&mut r, [1.0; 3], [texel[0], texel[1], texel[2], 0], player);
        assert!(
            close(got, want, 2),
            "red texel: {got:?}, player x luminance {want:?}"
        );
        let g = linear_to_srgb(y);
        let grey = one_texel(&mut r, [1.0; 3], [g, g, g, 0], player);
        assert!(
            close(got, grey, 2),
            "red {got:?} vs grey {grey:?} of equal luminance"
        );
    }
}

/// Baked shading in the vertex colour (a coloured factor stands for COLOR_0 x factor) darkens
/// the team region by its luminance, hue not carried: the player colour is not drawn at full
/// strength where the vertices are shaded.
#[test]
fn the_vertex_colour_shades_the_team_region() {
    let mut r = renderer();
    let factor = [0.8, 0.4, 0.2];
    let y = luma(factor);
    for player in [BLUE, ORANGE] {
        let got = one_texel(&mut r, factor, [255, 255, 255, 0], player);
        let want = flat(&mut r, player.map(|c| c * y));
        assert!(close(got, want, 2), "{got:?} vs {want:?}");
        let full = flat(&mut r, player);
        assert_ne!(got, full, "the shading must show");
    }
}

/// A mask is `1 - alpha`: a half-transparent coloured texel is half way between the texture
/// (times the vertex colour) and the player colour times the texel's luminance, in each
/// channel, by the exact value of the alpha.
#[test]
fn a_half_mask_blends_texture_and_player_colour() {
    let mut r = renderer();
    let texel = [200u8, 60, 60];
    let lin = texel.map(srgb_to_linear);
    let m = 1.0 - 128.0 / 255.0;
    let y = luma(lin);
    let factor = [0, 1, 2].map(|i| (1.0 - m) * lin[i] + m * BLUE[i] * y);
    let want = flat(&mut r, factor);
    let got = one_texel(&mut r, [1.0; 3], [texel[0], texel[1], texel[2], 128], BLUE);
    assert!(close(got, want, 2), "{got:?} vs {want:?}");
}

/// Team vertices never read the mask: a `team` quad in a part whose texture
/// is fully masked (its UVs are zero, so it would sample the masked top-left
/// texel) draws exactly like an untextured team quad.
#[test]
fn team_vertices_ignore_the_mask() {
    let materials = || vec![("cloth".into(), [1.0; 3]), ("team".into(), [1.0; 3])];
    // 1x1 mid-grey texel, fully masked.
    let masked = Image::Embedded {
        bytes: texture::encode_png(1, 1, &[128, 128, 128, 0]),
        mime: "image/png".into(),
    };
    let mut s = scene(materials(), vec![("body", quad(1, false))]);
    s.nodes.push(Node {
        name: "cloth_LOD0".into(),
        translation: [5.0, 0.0, 0.0],
        prim: Some(quad(0, true)),
        ..Node::default()
    });
    s.nodes[1].children.push(3);
    s.images = vec![masked];
    s.base_textures = vec![(0, 0)];
    let with_mask = load(&s).unwrap();
    let plain = load(&scene(materials(), vec![("body", quad(1, false))])).unwrap();
    let mut r = renderer();
    let a = draw_tinted(&mut r, &with_mask, Vec3::ZERO, 1.0, 0.5, rgba(BLUE));
    let b = draw_tinted(&mut r, &plain, Vec3::ZERO, 1.0, 0.5, rgba(BLUE));
    for (x, y) in [(8, 8), (32, 32), (56, 56)] {
        assert_eq!(px(&a, x, y), px(&b, x, y), "team pixel ({x}, {y})");
    }
}

/// An image without an alpha channel, or an opaque one, has no mask: the
/// model draws as in WP11.7b.
#[test]
fn an_opaque_texture_has_no_mask() {
    let model = load(&textured(quadrant_image())).unwrap();
    assert!(
        !model.levels[0].parts[0]
            .mesh
            .texture
            .as_ref()
            .unwrap()
            .has_mask()
    );
}

/// The loader's refusals around the mask, each with its message.
#[test]
fn the_loader_refuses_a_mask_that_says_two_things() {
    let masked = writer::write(&textured(mask_image()));
    // alphaMode OPAQUE (the default) loads; BLEND is refused. MASK is cutout foliage since WP11.11g
    // (the alpha is coverage there, see `foliage_gpu.rs`) and loads.
    assert!(load_glb(&masked, &AxisConvention::ENGINE).is_ok());
    let mask = patch(&masked, |j| {
        j.replace(
            "\"name\":\"cloth\",",
            "\"name\":\"cloth\",\"alphaMode\":\"MASK\",",
        )
    });
    let cutout = load_glb(&mask, &AxisConvention::ENGINE).unwrap();
    assert!(cutout.levels[0].parts[0].mesh.is_cutout());
    {
        let mode = "BLEND";
        let bytes = patch(&masked, |j| {
            assert!(j.contains("\"name\":\"cloth\","));
            j.replace(
                "\"name\":\"cloth\",",
                &format!("\"name\":\"cloth\",\"alphaMode\":\"{mode}\","),
            )
        });
        let m = load_glb(&bytes, &AxisConvention::ENGINE)
            .unwrap_err()
            .to_string();
        assert!(
            m.contains("team mask") && m.contains(mode) && m.contains("set alphaMode to OPAQUE"),
            "{m}"
        );
    }
    // An opaque image on a BLEND material has no mask to contradict: accepted.
    let opaque = writer::write(&textured(quadrant_image()));
    let bytes = patch(&opaque, |j| {
        j.replace(
            "\"name\":\"cloth\",",
            "\"name\":\"cloth\",\"alphaMode\":\"BLEND\",",
        )
    });
    assert!(load_glb(&bytes, &AxisConvention::ENGINE).is_ok());

    // A texture on the team material is still refused, now pointing at the mask.
    let mut s = scene(
        vec![("team".into(), [1.0; 3])],
        vec![("body", quad(0, true))],
    );
    s.images = vec![mask_image()];
    s.base_textures = vec![(0, 0)];
    let m = load(&s).unwrap_err().to_string();
    assert!(
        m.contains("team material") && m.contains("alpha channel"),
        "{m}"
    );
}

/// The picture of `docs/screenshots/wp11.7c/team_mask.png` (written when
/// `SF_SAVE_SHOTS=<dir>` is set; the checks run always): three panels at 4x,
/// left the texture colour channels as painted (alpha dropped), then the
/// model with a blue and with an orange player colour.
#[test]
fn the_team_mask_picture() {
    let model = load(&textured(mask_image())).unwrap();
    let mut r = renderer();
    let blue = draw_tinted(&mut r, &model, Vec3::ZERO, 1.0, 0.5, rgba(BLUE));
    let orange = draw_tinted(&mut r, &model, Vec3::ZERO, 1.0, 0.5, rgba(ORANGE));
    let tex = model.levels[0].parts[0].mesh.texture.clone().unwrap();
    let side = SIZE as usize;
    let scale = 4usize;
    let (w, h) = (3 * side * scale, side * scale);
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let (panel, px_x) = (x / (side * scale), (x / scale) % side);
            let px_y = y / scale;
            let p: [u8; 4] = match panel {
                0 => {
                    let at = (px_y * side + px_x) * 4;
                    let t = tex.rgba();
                    [t[at], t[at + 1], t[at + 2], 255]
                }
                1 => blue[px_y * side + px_x],
                _ => orange[px_y * side + px_x],
            };
            out[(y * w + x) * 4..][..4].copy_from_slice(&[p[0], p[1], p[2], 255]);
        }
    }
    // Panels differ only where the mask is: the unmasked quadrants are equal.
    for (x, y) in [(16, 16), (48, 48)] {
        assert_eq!(blue[y * side + x], orange[y * side + x]);
    }
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("team_mask.png"),
            texture::encode_png(w as u32, h as u32, &out),
        )
        .unwrap();
    }
}

/// WP11.12l-3: a glb loaded by its path reads a base-colour image named by a bare `.png` URI from its own folder
/// (the five states of a structure ship one image); the bytes of the same glb (`load_glb`) still refuse it, and no
/// URI with a path, a scheme, an escape or another extension is ever read.
#[test]
fn a_glb_read_by_path_takes_a_sibling_png_and_nothing_else() {
    let dir = std::env::temp_dir().join(format!("sf_glb_sibling_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let Image::Embedded {
        bytes: png_bytes, ..
    } = quadrant_image()
    else {
        unreachable!()
    };
    std::fs::write(dir.join("cloth_basecolor.png"), &png_bytes).unwrap();
    let mut s = textured(quadrant_image());
    s.images = vec![Image::Uri("cloth_basecolor.png".into())];
    let path = dir.join("m.glb");
    std::fs::write(&path, writer::write(&s)).unwrap();
    let by_path = glb::load_glb_file(&path, &AxisConvention::ENGINE).expect("a sibling png");
    let embedded = load(&textured(quadrant_image())).unwrap();
    let tex = |m: &LoadedModel| m.levels[0].parts[0].mesh.texture.clone().unwrap();
    assert!(
        *tex(&by_path) == *tex(&embedded),
        "the same texels as embedded"
    );
    let refused = load(&s).unwrap_err().to_string();
    assert!(
        refused.contains("external image URI (cloth_basecolor.png)"),
        "{refused}"
    );
    for bad in [
        "../cloth_basecolor.png",
        "sub/cloth_basecolor.png",
        "sub\\cloth_basecolor.png",
        "C:cloth_basecolor.png",
        "file:cloth_basecolor.png",
        "%2e%2e.png",
        "cloth_basecolor.jpg",
        ".png",
        ".hidden.png",
        "a..png",
    ] {
        assert!(glb::sibling_image_name(bad).is_err(), "{bad}");
        let mut b = textured(quadrant_image());
        b.images = vec![Image::Uri(bad.into())];
        let p = dir.join("bad.glb");
        std::fs::write(&p, writer::write(&b)).unwrap();
        let e = glb::load_glb_file(&p, &AxisConvention::ENGINE)
            .unwrap_err()
            .to_string();
        // A backslash is not even valid JSON as the test writer puts it: the parser refuses that file first.
        assert!(
            e.contains("only a bare `.png` file name")
                || (bad.contains('\\') && e.contains("not a valid glTF")),
            "{bad}: {e}"
        );
    }
    assert_eq!(glb::sibling_image_name("a.png").unwrap(), "a.png");
    // A missing sibling is an I/O error naming the file.
    let mut gone = textured(quadrant_image());
    gone.images = vec![Image::Uri("gone.png".into())];
    std::fs::write(&path, writer::write(&gone)).unwrap();
    let e = glb::load_glb_file(&path, &AxisConvention::ENGINE)
        .unwrap_err()
        .to_string();
    assert!(e.contains("gone.png"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}
