//! What cutout foliage costs the GPU (WP11.11g, a measurement, not a test that can fail): 4,000 trees of
//! three crossed leaf cards and a trunk (one mesh, one instanced draw call), seen from a camera high
//! over the whole stand and from one close to a few of them, with and without the sun shadow, at 1 and
//! 4 samples. Prints the mean GPU time of the shadow pass and of the scene pass over 120 frames (the
//! renderer's own timestamps, [`Renderer::enable_gpu_timing`]) for two sets of the same geometry:
//!
//! * **cutout**: the shipped path (alpha test, both faces, wind, the shadow caster with the alpha test;
//!   alpha to coverage at 4 samples).
//! * **opaque**: the same mesh drawn by the ordinary opaque pipeline (`foliage` cleared, the texture
//!   opaque: every card is a full quad, no test, one-sided, the plain caster). More pixels, no discard.
//!
//! Needs a real GPU with timestamp queries (`GpuOptions::test_hardware`); without, it says so and
//! returns. Relative timings only (PLAN §13); alternate the runs by hand for a verdict:
//!
//! `cargo test --release -p sf_render --test foliage_cost -- --ignored --nocapture`
//!
//! With `SF_FOLIAGE_GLB=set_v6/neutral_prop_broadleaf.glb` (a path under `assets/`, WP11.12o round 3) the trees are
//! that real prop model instead (its three levels, switched by screen size as in the game); "opaque" is then the same
//! model with its cutout cleared (the ordinary pipeline, every card a full quad).

use glam::{Mat4, Vec3};
use sf_data::foliage_look::FoliageLook;
use sf_data::light_look::LightLook;
use sf_render::foliage::WindFrame;
use sf_render::glb::writer::{self, Colors, Image, Node, Prim, Scene};
use sf_render::glb::{self, AxisConvention, LoadedModel, load_glb};
use sf_render::model::{BUILTIN_MESHES, MeshId};
use sf_render::scene::{Instance, Lighting, MeshKind, SceneObject};
use sf_render::sun_shadow::SunShadow;
use sf_render::{GpuOptions, Renderer, texture};

const TREES: usize = 4000;
const FRAMES: usize = 120;
const WARM_UP: usize = 20;

fn atlas(opaque: bool) -> Image {
    let mut rgba = Vec::new();
    for y in 0..64u32 {
        for x in 0..64u32 {
            let (dx, dy) = (
                (x as f32 + 0.5 - 32.0) / 30.0,
                (y as f32 + 0.5 - 32.0) / 30.0,
            );
            let inside =
                dx * dx + dy * dy < 1.0 && ((x / 6 + y / 6) % 4 != 0 || dx * dx + dy * dy < 0.3);
            let shade = 110 + ((x * 7 + y * 13) % 70) as u8;
            rgba.extend_from_slice(&[30, shade, 30, if inside || opaque { 255 } else { 0 }]);
        }
    }
    Image::Embedded {
        bytes: texture::encode_png(64, 64, &rgba),
        mime: "image/png".into(),
    }
}

fn tree(opaque: bool) -> LoadedModel {
    if let Ok(rel) = std::env::var("SF_FOLIAGE_GLB") {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets")
            .join(rel);
        let mut model = glb::load_glb_file(&path, &AxisConvention::ENGINE).unwrap();
        if opaque {
            for part in model.levels.iter_mut().flat_map(|l| l.parts.iter_mut()) {
                std::sync::Arc::make_mut(&mut part.mesh).foliage.clear();
            }
        }
        return model;
    }
    let mut prim = Prim {
        material: 0,
        uvs: Some(Vec::new()),
        colors: Some(Colors::U8(Vec::new())),
        ..Prim::default()
    };
    for k in 0..3 {
        let yaw = k as f32 * std::f32::consts::FRAC_PI_3;
        let (c, s) = (yaw.cos(), yaw.sin());
        let (y0, y1) = (1.0 + 0.4 * k as f32, 3.6 + 0.4 * k as f32);
        let base = prim.positions.len() as u32;
        for (side, y, v, w) in [
            (-1.0f32, y0, 1.0, 51u8),
            (1.0, y0, 1.0, 51),
            (1.0, y1, 0.0, 255),
            (-1.0, y1, 0.0, 255),
        ] {
            prim.positions.push([side * 1.5 * c, y, side * 1.5 * s]);
            prim.normals.push([-s, 0.0, c]);
            prim.uvs
                .as_mut()
                .unwrap()
                .push([if side < 0.0 { 0.0 } else { 1.0 }, v]);
            if let Some(Colors::U8(col)) = &mut prim.colors {
                col.push([255, 255, 255, w]);
            }
        }
        prim.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let scene = Scene {
        materials: vec![("leaves".into(), [1.0; 3])],
        nodes: vec![
            Node {
                name: "t_LOD0".into(),
                children: vec![1],
                ..Node::default()
            },
            Node {
                name: "tree_LOD0".into(),
                children: vec![2],
                ..Node::default()
            },
            Node {
                name: "tree_mesh_LOD0".into(),
                prim: Some(prim),
                ..Node::default()
            },
        ],
        roots: vec![0],
        version: "2.0".into(),
        images: vec![atlas(opaque)],
        base_textures: vec![(0, 0)],
        masks: if opaque { vec![] } else { vec![(0, Some(0.5))] },
        ..Scene::default()
    };
    load_glb(&writer::write(&scene), &AxisConvention::ENGINE).unwrap()
}

fn forest() -> Vec<Instance> {
    let side = (TREES as f32).sqrt().ceil() as usize;
    (0..TREES)
        .map(|i| {
            let (gx, gz) = ((i % side) as f32, (i / side) as f32);
            let jitter = ((i * 2654435761) % 1000) as f32 / 1000.0;
            let at = Vec3::new(
                (gx - side as f32 / 2.0) * 3.0 + jitter,
                0.0,
                (gz - side as f32 / 2.0) * 3.0 - jitter,
            );
            Instance {
                model: (Mat4::from_translation(at)
                    * Mat4::from_rotation_y(jitter * std::f32::consts::TAU)
                    * Mat4::from_scale(Vec3::splat(0.8 + 0.4 * jitter)))
                .to_cols_array_2d(),
                color: [1.0; 4],
            }
        })
        .collect()
}

/// Mean (shadow ms, scene ms) of the frames after the warm-up.
fn measure(r: &mut Renderer) -> (f64, f64, f64) {
    let mut shadow = Vec::new();
    let mut scene = Vec::new();
    let mut frame = Vec::new();
    for i in 0..(FRAMES + WARM_UP) {
        r.set_gpu_frame_tag(i as u64);
        r.render().unwrap();
        for (tag, t) in r.take_gpu_pass_times() {
            if tag as usize >= WARM_UP {
                shadow.push(t.shadow_ms);
                scene.push(t.scene_ms);
                frame.push(t.frame_ms);
            }
        }
    }
    // The results arrive frames late: drain the rest.
    for _ in 0..8 {
        r.render().unwrap();
        for (tag, t) in r.take_gpu_pass_times() {
            if tag as usize >= WARM_UP {
                shadow.push(t.shadow_ms);
                scene.push(t.scene_ms);
                frame.push(t.frame_ms);
            }
        }
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    (mean(&shadow), mean(&scene), mean(&frame))
}

#[test]
#[ignore = "a measurement, run by hand"]
fn what_cutout_foliage_costs() {
    let Ok(mut r) = Renderer::headless(1280, 720, &GpuOptions::test_hardware()) else {
        println!("no hardware adapter: nothing measured");
        return;
    };
    if !r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: nothing measured");
        return;
    }
    println!("adapter: {:?}", r.gpu().adapter.get_info());
    let light = LightLook::embedded();
    r.set_lighting(Lighting::from_params(&light.preset("day").unwrap().light));
    r.set_scene(&[SceneObject {
        mesh: MeshKind::Plane,
        transform: Mat4::from_scale(Vec3::new(400.0, 1.0, 400.0)),
        color: [0.18, 0.30, 0.10],
    }]);
    let look = FoliageLook::embedded();
    r.set_wind(WindFrame::new(&look, 1.0, 0.0));
    let instances = forest();
    let shadow = SunShadow::from_params(&light.preset("day").unwrap().shadow, &light.shadow_map);
    let cameras = [
        (
            "far (all 4000 in view)",
            Vec3::new(0.0, 150.0, 120.0),
            Vec3::ZERO,
        ),
        (
            "near (a few hundred)",
            Vec3::new(0.0, 18.0, 30.0),
            Vec3::new(0.0, 2.0, 0.0),
        ),
    ];
    println!("trees: {TREES}, {FRAMES} frames after {WARM_UP} warm-up, 1280x720, ms per frame");
    println!(
        "{:<24} {:>3} {:>7} {:>8} | {:>9} {:>9} {:>9}",
        "camera", "msaa", "shadow", "set", "shadow ms", "scene ms", "frame ms"
    );
    for round in 0..2 {
        for (name, eye, target) in cameras {
            let view = glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y);
            let proj = glam::camera::rh::proj::directx::perspective(
                40f32.to_radians(),
                1280.0 / 720.0,
                0.5,
                600.0,
            );
            r.set_view_proj(proj * view);
            for samples in [1, 4] {
                r.set_msaa(samples);
                for sun in [false, true] {
                    r.set_sun_shadow(sun.then_some(shadow));
                    for opaque in [false, true] {
                        let model = tree(opaque);
                        let set =
                            glb::model_set(std::slice::from_ref(&model), &glb::DEFAULT_SWITCH_PX)
                                .unwrap();
                        r.set_model_meshes(set.extra_meshes());
                        r.set_mesh_instances(MeshId(BUILTIN_MESHES as u16), &instances);
                        let (sh, sc, fr) = measure(&mut r);
                        println!(
                            "{name:<24} {samples:>4} {:>7} {:>8} | {sh:>9.3} {sc:>9.3} {fr:>9.3}  (round {round})",
                            if sun { "on" } else { "off" },
                            if opaque { "opaque" } else { "cutout" },
                        );
                    }
                }
            }
        }
    }
}
