//! What the grass tufts cost the GPU (WP11.11j2, a measurement, not a test that can fail): map `m1` with the
//! shipped ground and tufts, 1920 x 1080, with the tufts off and on, at 1 and 4 samples, with the eye 20 m,
//! 60 m and 100 m from the ground it looks at. Prints the median GPU time of the scene pass and of the
//! frame, the tufts drawn, and the count of the scatter on three maps.
//!
//! Needs a real GPU with timestamp queries (`GpuOptions::test_hardware`); without, it says so and returns:
//!
//! `cargo test --release -p sf_render --test gpu tufts_cost -- --ignored --nocapture`

use std::path::PathBuf;

use glam::Vec3;
use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;
use sf_data::terrain_weights::{TerrainWeights, generate};
use sf_render::terrain_look::TerrainLooks;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::tufts::{TuftField, TuftSet};
use sf_render::{GpuOptions, Renderer};

const FRAMES: usize = 120;
const WARM_UP: usize = 20;

/// The median scene and frame ms of [`FRAMES`] frames after the warm-up. `tag` numbers the frames over the
/// whole run, so that a late result of the setting before is not taken for one of this.
fn measure(r: &mut Renderer, tag: &mut u64) -> [f64; 2] {
    let first = *tag + WARM_UP as u64;
    let (mut scene, mut frame) = (Vec::new(), Vec::new());
    while scene.len() < FRAMES && *tag < first + 10 * FRAMES as u64 {
        r.set_gpu_frame_tag(*tag);
        *tag += 1;
        r.render().unwrap();
        // Wait for the frame: nothing else frees what it used, and the times come back.
        let wait = sf_render::wgpu::PollType::wait_indefinitely();
        r.gpu().device.poll(wait).unwrap();
        for (_, t) in r.take_gpu_pass_times().into_iter().filter(|t| t.0 >= first) {
            scene.push(t.scene_ms);
            frame.push(t.frame_ms);
        }
    }
    [scene, frame].map(|mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
    })
}

#[test]
#[ignore = "a measurement, run by hand"]
fn what_the_tufts_cost() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let set = TuftSet::load(&assets, "terrain/tufts/tufts_manifest.ron").unwrap();
    let (types, looks) = (TerrainTypes::embedded(), TerrainLooks::embedded());
    let (look, splat) = (looks.tufts().unwrap(), looks.splat().unwrap());
    let load = |name: &str| Map::load(&assets.join("maps").join(name)).unwrap();
    let big = sf_data::map::generate::generate_cells(256, 256, 1);
    for (name, map) in [("m1", load("m1")), ("m2", load("m2")), ("1024 m", big)] {
        let mask = generate(&map, &types, &TerrainWeights::embedded());
        let field = TuftField::scatter(&map, &types, &splat.family, &mask, look, &set);
        println!(
            "{name} ({} x {} m): {} tufts in {} chunks",
            map.width(),
            map.height(),
            field.instances().len(),
            field.chunks().len()
        );
    }
    let Ok(mut r) = Renderer::headless(1920, 1080, &GpuOptions::test_hardware()) else {
        println!("no hardware adapter: nothing measured");
        return;
    };
    if !r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: nothing measured");
        return;
    }
    let map = load("m1");
    r.set_scene(&[]);
    r.set_terrain_splat(Some(SplatSet::load(&assets, SPLAT_MANIFEST_PATH).unwrap()));
    // The grass north-west of the lake, as in the splat's golden.
    let (x, z) = (map.width() as f32 * 0.42, map.height() as f32 * 0.34);
    let focus = Vec3::new(x, map.height_at(x, z), z);
    println!("msaa   eye    tufts calls | scene ms: off     on | frame ms: off     on");
    let mut tag = 0;
    for round in 0..3 {
        for msaa in [1, 4] {
            r.set_msaa(msaa);
            for dist in [20.0, 60.0, 100.0] {
                let eye = focus + Vec3::new(0.0, 0.77, 0.64) * dist;
                let view = glam::camera::rh::view::look_at_mat4(eye, focus, Vec3::Y);
                let proj = glam::camera::rh::proj::directx::perspective(
                    40f32.to_radians(),
                    1920.0 / 1080.0,
                    0.5,
                    900.0,
                );
                r.set_view_proj(proj * view);
                let [off, on] = [false, true].map(|on| {
                    r.set_terrain_tufts(on.then(|| set.clone()));
                    r.set_terrain(&map);
                    measure(&mut r, &mut tag)
                });
                let s = r.draw_stats();
                println!(
                    "{msaa:>4} {dist:>5} {:>8} {:>5} | {:>13.3} {:>6.3} | {:>13.3} {:>6.3}  (round {round})",
                    s.tuft_instances, s.tuft_draw_calls, off[0], on[0], off[1], on[1]
                );
            }
        }
    }
}
