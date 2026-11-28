//! What textures cost the draw loop (WP11.7b, a measurement, not a test that can fail): the
//! renderer records a frame of 200 and of 500 units, every unit a different mesh of art set v5
//! (one draw call each, the worst case for the per-mesh UV buffer and the material check), at
//! 64x64 so the software rasteriser adds little. Prints the mean time of `render()` over 200
//! frames, five rounds. Only uses API that existed before WP11.7b, so the same file measures the
//! old renderer for the before/after numbers in the PR.
//!
//! `xvfb-run -a cargo test --release -p sf_render --test texture_cost -- --ignored --nocapture`

use std::path::PathBuf;
use std::time::Instant;

use glam::{Mat4, Vec3};
use sf_render::glb::{self, AxisConvention};
use sf_render::model::{BUILTIN_MESHES, MeshId};
use sf_render::scene::Instance;
use sf_render::{GpuOptions, Renderer};

#[test]
#[ignore = "a measurement, run by hand"]
fn what_the_material_switch_costs_per_frame() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/set_v5");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "glb"))
        .collect();
    files.sort();
    let models: Vec<_> = files
        .iter()
        .map(|f| glb::load_glb_file(f, &AxisConvention::ENGINE).unwrap())
        .collect();
    let set = glb::model_set(&models, &glb::DEFAULT_SWITCH_PX).unwrap();
    let meshes = set.extra_meshes().len();
    let mut r = Renderer::headless(64, 64, &GpuOptions::software()).unwrap();
    r.set_scene(&[]);
    r.set_model_meshes(set.extra_meshes());
    let view =
        glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 80.0, 0.0), Vec3::ZERO, Vec3::NEG_Z);
    let proj = glam::camera::rh::proj::directx::orthographic(-60.0, 60.0, -60.0, 60.0, 1.0, 200.0);
    r.set_view_proj(proj * view);
    for round in 0..5 {
        let mut line = format!("round {round}:");
        for units in [200usize, 500] {
            for m in 0..meshes {
                r.set_mesh_instances(MeshId((BUILTIN_MESHES + m) as u16), &[]);
            }
            // One instance per mesh, mesh i % meshes; meshes beyond `meshes` get a second instance.
            let mut per: Vec<Vec<Instance>> = vec![Vec::new(); meshes];
            for i in 0..units {
                let at = Vec3::new(
                    (i % 25) as f32 * 4.5 - 54.0,
                    0.0,
                    (i / 25) as f32 * 4.5 - 54.0,
                );
                per[i % meshes].push(Instance {
                    model: (Mat4::from_translation(at) * Mat4::from_scale(Vec3::splat(0.4)))
                        .to_cols_array_2d(),
                    color: [0.2, 0.4, 0.9, 1.0],
                });
            }
            for (m, list) in per.iter().enumerate() {
                r.set_mesh_instances(MeshId((BUILTIN_MESHES + m) as u16), list);
            }
            for _ in 0..20 {
                r.render().unwrap();
            }
            let _ = r.render_to_image().unwrap();
            let began = Instant::now();
            for _ in 0..200 {
                r.render().unwrap();
            }
            let _ = r.render_to_image().unwrap();
            let per_frame = began.elapsed().as_secs_f64() * 1e3 / 201.0;
            line += &format!(
                " {units} units ({} draws): {per_frame:.3} ms/frame;",
                r.draw_stats().total_draw_calls()
            );
        }
        println!("{line}");
    }
}
