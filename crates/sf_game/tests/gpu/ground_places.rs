//! What the ground of four places costs the GPU (WP11.18c4, a measurement, not a test that can fail): open ground, a bridge, a shore and the base of `docs/screenshots/wp11.18c2/base.ron` after 600 ticks, 1920 x 1080,
//! 4 samples, light `clear_day` with its grade, sun shadow and haze, the game's camera at zoom 0.12 and 0.30. Only the ground is drawn: no models, no tufts, no
//! decals. Prints the lowest and the median of the medians of the rounds of the scene pass.
//!
//! Needs a real GPU with timestamp queries; without, it says so and returns:
//!
//! `cargo test --release -p sf_game --test gpu ground_places -- --ignored --nocapture`

use std::path::PathBuf;

use sf_data::decal_look::DecalLook;
use sf_data::grade_look::GradeLook;
use sf_data::haze_look::HazeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_data::mission::MissionDef;
use sf_data::units::UnitDefs;
use sf_game::matchplay;
use sf_game::sim_snapshot::SimSnapshot;
use sf_game::wear_feed::WearFeed;
use sf_render::camera::DVec2;
use sf_render::scene::Lighting;
use sf_render::sun_shadow::SunShadow;
use sf_render::terrain_look::TerrainLooks;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};
use sf_sim::WorldConfig;

const FRAMES: usize = 60;
const WARM_UP: usize = 10;
const ROUNDS: usize = 5;
const ZOOMS: [f64; 2] = [0.12, 0.3];

/// The map, the look at its ground, metres, and whether the base stands and drives there.
const PLACES: [(&str, &str, [f64; 2], bool); 4] = [
    ("open", "m2", [60.0, 200.0], false),
    ("bridge", "m2", [224.0, 118.0], false),
    ("shore", "m2", [208.0, 166.0], false),
    ("base", "m1", [300.0, 108.0], true),
];

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

fn scene_ms(r: &mut Renderer, tag: &mut u64) -> f64 {
    let first = *tag + WARM_UP as u64;
    let mut scene = Vec::new();
    while scene.len() < FRAMES && *tag < first + 10 * FRAMES as u64 {
        r.set_gpu_frame_tag(*tag);
        *tag += 1;
        r.render().unwrap();
        let wait = sf_render::wgpu::PollType::wait_indefinitely();
        r.gpu().device.poll(wait).unwrap();
        let times = r.take_gpu_pass_times().into_iter();
        scene.extend(times.filter(|t| t.0 >= first).map(|t| t.1.scene_ms));
    }
    median(scene)
}

/// Plays the base for 600 ticks and gives the renderer the ground in use.
fn play_base(map: &Map, r: &mut Renderer) {
    let def = include_str!("../../../../docs/screenshots/wp11.18c2/base.ron");
    let def = MissionDef::from_ron(def).unwrap();
    let defs = UnitDefs::embedded();
    let cells = map.size_in_cells();
    let config = WorldConfig::new(def.seed).with_map_size(cells.0, cells.1);
    let world = sf_game::playfield::make_world(config, map).unwrap();
    let mut world = matchplay::configure(world, &def, &defs).unwrap();
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    let mut feed = WearFeed::new(&DecalLook::embedded().wear, &defs);
    feed.start(map, &Default::default());
    for _ in 0..600 {
        world.step();
        feed.frame(&SimSnapshot::capture(&world), &mut |rect, wear, ruts| {
            r.write_terrain_use_rect(rect, wear, ruts);
        });
    }
}

#[test]
#[ignore = "a measurement, run by hand"]
fn what_the_ground_of_a_place_costs() {
    let maps = ["m1", "m2"].map(|m| (m, Map::load(&assets().join("maps").join(m)).unwrap()));
    let map_of = |name: &str| &maps.iter().find(|m| m.0 == name).unwrap().1;
    let Ok(mut r) = Renderer::headless(1920, 1080, &GpuOptions::test_hardware()) else {
        println!("no hardware adapter: no GPU time measured");
        return;
    };
    if !r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: no GPU time measured");
        return;
    }
    r.set_scene(&[]);
    r.set_msaa(4);
    let looks = TerrainLooks::embedded();
    r.set_terrain_ore_ground(Some(looks.resource().unwrap().ground));
    r.set_terrain_splat_look(Some(looks.splat().unwrap().clone()));
    r.set_terrain_splat(Some(
        SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).unwrap(),
    ));
    r.set_haze(Some(HazeLook::embedded())).unwrap();
    let (lights, grades) = (LightLook::embedded(), GradeLook::embedded());
    let p = lights.preset("clear_day").unwrap();
    r.set_lighting(Lighting::from_params(&p.light));
    r.set_grade(*grades.preset(&p.grade).unwrap());
    r.set_sun_shadow(Some(SunShadow::from_params(&p.shadow, &lights.shadow_map)));
    r.set_haze_light(p.haze);
    let mut times = vec![Vec::new(); PLACES.len() * ZOOMS.len()];
    let mut tag = 0;
    for _ in 0..ROUNDS {
        for ((_, map, focus, base), times) in PLACES.iter().zip(times.chunks_exact_mut(ZOOMS.len()))
        {
            let map = map_of(map);
            r.set_terrain(map);
            if *base {
                play_base(map, &mut r);
            }
            let size = DVec2::new(f64::from(map.width()), f64::from(map.height()));
            let config = CameraConfig {
                map_size: size,
                ..CameraConfig::default()
            };
            for (zoom, t) in ZOOMS.iter().zip(times) {
                let mut cam = Camera::new(config, 1920, 1080);
                cam.set_zoom(*zoom);
                cam.set_focus(DVec2::new(focus[0], focus[1]));
                r.set_view_proj(cam.view_proj());
                t.push(scene_ms(&mut r, &mut tag));
            }
        }
    }
    println!("place   zoom | scene ms: lowest median");
    let cases = PLACES
        .iter()
        .flat_map(|p| ZOOMS.iter().map(move |z| (p.0, z)));
    for ((name, zoom), t) in cases.zip(times) {
        let low = t.iter().copied().fold(f64::MAX, f64::min);
        println!("{name:7} {zoom:.2} | {low:.3} {:.3}", median(t));
    }
}
