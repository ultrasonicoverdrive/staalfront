//! What a full screen of grass costs the GPU (WP11.18c1, a measurement, not a test that can fail): map `m1` with the
//! shipped ground, no tufts, 1920 x 1080, 4 samples, the game's camera at zoom 0.12 and 0.30 over the widest stretch of
//! grass, in the lights `day` and `clear_day` with their grade, sun shadow and haze. Prints the lowest and the median of
//! the medians of the rounds of the scene pass and of the frame: another program on the GPU can only make a round slower.
//!
//! Needs a real GPU with timestamp queries (`GpuOptions::test_hardware`); without, it says so and returns:
//!
//! `cargo test --release -p sf_render --test gpu ground_cost -- --ignored --nocapture`

use std::path::PathBuf;

use sf_data::grade_look::GradeLook;
use sf_data::haze_look::HazeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;
use sf_render::camera::DVec2;
use sf_render::scene::Lighting;
use sf_render::sun_shadow::SunShadow;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};

const FRAMES: usize = 60;
const WARM_UP: usize = 10;
const ROUNDS: usize = 7;

/// The median scene and frame ms of [`FRAMES`] frames. `tag` numbers the frames over the whole run, so that a late
/// result of the setting before is not taken for one of this.
fn measure(r: &mut Renderer, tag: &mut u64) -> [f64; 2] {
    let first = *tag + WARM_UP as u64;
    let (mut scene, mut frame) = (Vec::new(), Vec::new());
    while scene.len() < FRAMES && *tag < first + 10 * FRAMES as u64 {
        r.set_gpu_frame_tag(*tag);
        *tag += 1;
        r.render().unwrap();
        let wait = sf_render::wgpu::PollType::wait_indefinitely();
        r.gpu().device.poll(wait).unwrap();
        for (_, t) in r.take_gpu_pass_times().into_iter().filter(|t| t.0 >= first) {
            scene.push(t.scene_ms);
            frame.push(t.frame_ms);
        }
    }
    [scene, frame].map(median)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

/// The middle of the cell with the most grass round it.
fn widest_grass(map: &Map) -> DVec2 {
    let terrain = map.terrain().unwrap();
    let grass = TerrainTypes::embedded().id_of("grass").unwrap();
    let (w, h) = (map.width() / 4, map.height() / 4);
    let others: Vec<(i64, i64)> = (0..w * h)
        .map(|i| (i % w, i / w))
        .filter(|(x, z)| terrain.get(*x, *z) != Some(grass))
        .map(|(x, z)| (i64::from(x), i64::from(z)))
        .collect();
    let room = |x: u32, z: u32| {
        let (x, z) = (i64::from(x), i64::from(z));
        let edge = x.min(z).min(i64::from(w) - x).min(i64::from(h) - z);
        others
            .iter()
            .map(|(a, b)| (a - x).pow(2) + (b - z).pow(2))
            .min()
            .unwrap_or(i64::MAX)
            .min(edge * edge)
    };
    let (x, z) = (0..w * h)
        .map(|i| (i % w, i / w))
        .max_by_key(|(x, z)| room(*x, *z))
        .unwrap();
    DVec2::new(f64::from(x) * 4.0 + 2.0, f64::from(z) * 4.0 + 2.0)
}

#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_screen_of_grass_costs() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let map = Map::load(&assets.join("maps/m1")).unwrap();
    let Ok(mut r) = Renderer::headless(1920, 1080, &GpuOptions::test_hardware()) else {
        println!("no hardware adapter: nothing measured");
        return;
    };
    if !r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: nothing measured");
        return;
    }
    r.set_scene(&[]);
    r.set_msaa(4);
    r.set_terrain_splat(Some(SplatSet::load(&assets, SPLAT_MANIFEST_PATH).unwrap()));
    r.set_terrain(&map);
    r.set_haze(Some(HazeLook::embedded())).unwrap();
    let (lights, grades) = (LightLook::embedded(), GradeLook::embedded());
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let focus = widest_grass(&map);
    println!("focus {focus:?}");
    let cases: Vec<(f64, &str)> = [0.12, 0.3]
        .into_iter()
        .flat_map(|z| ["day", "clear_day"].map(|l| (z, l)))
        .collect();
    let mut times = vec![Vec::new(); cases.len()];
    let mut tag = 0;
    for _ in 0..ROUNDS {
        for ((zoom, light), t) in cases.iter().zip(&mut times) {
            let p = lights.preset(light).unwrap();
            r.set_lighting(Lighting::from_params(&p.light));
            r.set_grade(*grades.preset(&p.grade).unwrap());
            r.set_sun_shadow(Some(SunShadow::from_params(&p.shadow, &lights.shadow_map)));
            r.set_haze_light(p.haze);
            let mut cam = Camera::new(cfg.clone(), 1920, 1080);
            cam.set_zoom(*zoom);
            cam.set_focus(focus);
            r.set_view_proj(cam.view_proj());
            t.push(measure(&mut r, &mut tag));
        }
    }
    println!("zoom light      | scene ms: lowest median | frame ms: lowest median");
    for ((zoom, light), t) in cases.iter().zip(times) {
        let [s, f] = [0, 1].map(|k| {
            let v: Vec<f64> = t.iter().map(|x| x[k]).collect();
            (v.iter().copied().fold(f64::MAX, f64::min), median(v))
        });
        println!(
            "{zoom:.2} {light:10} | {:>16.3} {:>6.3} | {:>16.3} {:>6.3}",
            s.0, s.1, f.0, f.1
        );
    }
}
