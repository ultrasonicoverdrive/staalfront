//! Pictures of the moving water (WP11.19a) to choose its colour from, and what a screen of it costs. Both ignored: they write
//! files and measure, and cannot fail on what they see.
//!
//! `SF_SAVE_SHOTS=<dir> cargo test --release -p sf_render --test gpu water_pictures::three_waters -- --ignored --nocapture`
//!
//! writes per colour (A, B, C), place (the south bridge of `m2`, the lake of `m1`), light (`clear_day`, `low_dusk`) and zoom (0.12, 0.30,
//! 0.55) one picture, a sheet of three colours side by side for each, and `moments_*.png`: four moments half a second apart.
//!
//! `shipped_water` and `vessels_on_the_water` are run in the same way: the water of the game as it is, and the vessels on it.
//!
//! `cargo test --release -p sf_render --test gpu water_pictures::what_a_screen_of_water_costs -- --ignored --nocapture`

use std::path::{Path, PathBuf};

use sf_data::grade_look::GradeLook;
use sf_data::haze_look::HazeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::glb::{self, AxisConvention};
use sf_render::image::{Rgba8, write_png};
use sf_render::scene::Lighting;
use sf_render::sun_shadow::SunShadow;
use sf_render::terrain_look::TerrainLooks;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::tufts::TuftSet;
use sf_render::water::WaterLook;
use sf_render::{
    Camera, CameraConfig, Frustum, GpuOptions, Instancer, Motion, Renderer, Style, UnitId,
};

/// The colours to choose from: name, deep, shallow. A is the shipped one.
const WATERS: [(&str, [u8; 3], [u8; 3]); 2] = [
    ("a_brown", [60, 67, 38], [104, 98, 60]),
    ("b_brown", [50, 62, 40], [94, 88, 54]),
];
/// Name, map, the place looked at (metres).
const PLACES: [(&str, &str, [f64; 2]); 2] = [
    ("bridge", "m2", [224.0, 330.0]),
    ("lake", "m1", [186.0, 200.0]),
];
const ZOOMS: [f64; 3] = [0.12, 0.30, 0.55];

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn shipped() -> WaterLook {
    TerrainLooks::embedded().water().unwrap().clone()
}

fn light(r: &mut Renderer, name: &str) {
    let (lights, grades) = (LightLook::embedded(), GradeLook::embedded());
    let p = lights.preset(name).unwrap();
    r.set_lighting(Lighting::from_params(&p.light));
    r.set_grade(*grades.preset(&p.grade).unwrap());
    r.set_sun_shadow(Some(SunShadow::from_params(&p.shadow, &lights.shadow_map)));
    r.set_haze_light(p.haze);
}

fn look_at(r: &mut Renderer, map: &Map, zoom: f64, at: [f64; 2], [w, h]: [u32; 2]) -> glam::Mat4 {
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, w, h);
    cam.set_zoom(zoom);
    cam.set_focus(DVec2::new(at[0], at[1]));
    r.set_view_proj(cam.view_proj());
    cam.view_proj()
}

fn ground(r: &mut Renderer) {
    r.set_scene(&[]);
    r.set_msaa(4);
    r.set_haze(Some(HazeLook::embedded())).unwrap();
    r.set_terrain_splat(Some(
        SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).unwrap(),
    ));
    let tufts = TerrainLooks::embedded().tufts().unwrap().manifest.clone();
    r.set_terrain_tufts(Some(TuftSet::load(&assets(), &tufts).unwrap()));
}

/// The pictures side by side.
fn sheet(pictures: &[Rgba8]) -> Rgba8 {
    let (w, h) = (pictures[0].width, pictures[0].height);
    let row = (w * 4) as usize;
    let mut out = pictures[0].clone();
    out.width = w * pictures.len() as u32;
    out.pixels = (0..h as usize)
        .flat_map(|y| {
            pictures
                .iter()
                .flat_map(move |p| &p.pixels[y * row..(y + 1) * row])
        })
        .copied()
        .collect();
    out
}

fn save(dir: &Path, name: &str, img: &Rgba8) {
    write_png(&dir.join(format!("{name}.png")), img).unwrap();
}

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn three_waters() {
    let dir = PathBuf::from(
        std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS to the output folder"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let size = [1280, 720];
    let mut r = Renderer::headless(size[0], size[1], &GpuOptions::test_hardware())
        .or_else(|_| Renderer::headless(size[0], size[1], &GpuOptions::software()))
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    ground(&mut r);
    for (place, map, at) in PLACES {
        let map = Map::load(&assets().join("maps").join(map)).unwrap();
        let mut taken = Vec::new();
        for (name, deep, shallow) in WATERS {
            r.set_terrain_water(Some(WaterLook {
                deep,
                shallow,
                ..shipped()
            }));
            r.set_terrain(&map);
            for lit in ["clear_day", "low_dusk"] {
                light(&mut r, lit);
                for zoom in ZOOMS {
                    look_at(&mut r, &map, zoom, at, size);
                    r.set_water_time(10.0);
                    let img = r.render_to_image().expect("render");
                    let case = format!("{place}_{lit}_{:03.0}", zoom * 100.0);
                    save(&dir, &format!("{case}_{name}"), &img);
                    taken.push((case, img));
                }
            }
        }
        // The first third holds every case once, the others the same cases in the other colours.
        let cases = taken.len() / WATERS.len();
        for i in 0..cases {
            let row: Vec<Rgba8> = (0..WATERS.len())
                .map(|k| taken[i + k * cases].1.clone())
                .collect();
            save(&dir, &format!("sheet_{}", taken[i].0), &sheet(&row));
        }
        r.set_terrain_water(Some(shipped()));
        r.set_terrain(&map);
        light(&mut r, "clear_day");
        look_at(&mut r, &map, 0.12, at, size);
        let moments: Vec<Rgba8> = (0..4)
            .map(|k| {
                r.set_water_time(10.0 + 0.5 * f64::from(k));
                r.render_to_image().expect("render")
            })
            .collect();
        save(&dir, &format!("moments_{place}"), &sheet(&moments));
    }
}

const FRAMES: usize = 60;
const WARM_UP: usize = 10;
const ROUNDS: usize = 7;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

/// The median scene ms of [`FRAMES`] frames; `tag` numbers the frames over the whole run.
fn measure(r: &mut Renderer, tag: &mut u64) -> f64 {
    let first = *tag + WARM_UP as u64;
    let mut scene = Vec::new();
    while scene.len() < FRAMES && *tag < first + 10 * FRAMES as u64 {
        r.set_gpu_frame_tag(*tag);
        r.set_water_time(*tag as f64 / 60.0);
        *tag += 1;
        r.render().unwrap();
        let wait = sf_render::wgpu::PollType::wait_indefinitely();
        r.gpu().device.poll(wait).unwrap();
        let times = r.take_gpu_pass_times();
        scene.extend(
            times
                .into_iter()
                .filter(|t| t.0 >= first)
                .map(|t| t.1.scene_ms),
        );
    }
    median(scene)
}

/// The lowest median of the flat and of the moving water in one view, in turns.
fn flat_and_moving(
    r: &mut Renderer,
    map: &Map,
    zoom: f64,
    at: [f64; 2],
    tag: &mut u64,
) -> [f64; 2] {
    let mut best = [f64::MAX; 2];
    for _ in 0..ROUNDS {
        for (k, water) in [None, Some(shipped())].into_iter().enumerate() {
            r.set_terrain_water(water);
            r.set_terrain(map);
            look_at(r, map, zoom, at, [1920, 1080]);
            best[k] = best[k].min(measure(r, tag));
        }
    }
    best
}

/// Views on the way of the bench of `sf_demo` (`sf_game::bench::SEGMENTS`) over the map it generates: the ground and the water
/// alone, for where no window can be opened to fly it.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_the_water_costs_on_the_way_of_the_bench() {
    let Ok(mut r) = Renderer::headless(1920, 1080, &GpuOptions::test_hardware()) else {
        println!("no hardware adapter: nothing measured");
        return;
    };
    if !r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: nothing measured");
        return;
    }
    ground(&mut r);
    light(&mut r, "clear_day");
    let map = sf_data::map::generate::generate_cells(256, 256, 1);
    let mut tag = 0;
    for (zoom, x, z) in [
        (0.0, 515.0, 510.0),
        (0.25, 526.0, 518.0),
        (0.5, 521.0, 516.0),
        (1.0, 512.0, 512.0),
        (0.58, 606.0, 446.0),
        (0.15, 695.0, 390.0),
        (0.5, 406.0, 581.0),
        (0.0, 300.0, 650.0),
        (0.0, 430.0, 667.0),
        (0.01, 560.0, 685.0),
        (0.015, 690.0, 702.0),
        (0.02, 820.0, 720.0),
    ] {
        let [flat, moving] = flat_and_moving(&mut r, &map, zoom, [x, z], &mut tag);
        let more = moving - flat;
        println!("zoom {zoom:.3} at {x} {z} | {flat:.3} {moving:.3} {more:+.3}");
    }
}

/// 1920 x 1080, 4 samples, the middle of the lake, the river with its bridge and a view without water, with the flat look and with
/// moving water, in turns.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_screen_of_water_costs() {
    let size = [1920, 1080];
    let Ok(mut r) = Renderer::headless(size[0], size[1], &GpuOptions::test_hardware()) else {
        println!("no hardware adapter: nothing measured");
        return;
    };
    if !r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: nothing measured");
        return;
    }
    ground(&mut r);
    light(&mut r, "clear_day");
    let cases = [
        ("lake", "m1", [186.0, 178.0], 0.12),
        ("lake", "m1", [186.0, 178.0], 0.30),
        ("bridge", "m2", [224.0, 330.0], 0.12),
        ("bridge", "m2", [224.0, 330.0], 0.30),
        ("dry", "m2", [60.0, 200.0], 0.30),
    ];
    let mut tag = 0;
    println!("place  zoom | scene ms, lowest median: flat, moving, the difference");
    for (place, map, at, zoom) in cases {
        let map = Map::load(&assets().join("maps").join(map)).unwrap();
        let [flat, moving] = flat_and_moving(&mut r, &map, zoom, at, &mut tag);
        println!(
            "{place:6} {zoom:.2} | {flat:.3} {moving:.3} {:+.3} | {} water bytes",
            moving - flat,
            r.terrain_water_bytes()
        );
    }
}

/// The mean colour of the box x 42..58 %, y 3..30 % of the picture (deep water north of the bridge at zoom 0.30).
fn deep_box_mean(img: &Rgba8) -> [f64; 3] {
    let (w, h) = (img.width as usize, img.height as usize);
    let (x0, x1, y0, y1) = (w * 42 / 100, w * 58 / 100, h * 3 / 100, h * 30 / 100);
    let mut sum = [0.0; 3];
    for y in y0..y1 {
        for x in x0..x1 {
            for (c, s) in sum.iter_mut().enumerate() {
                *s += f64::from(img.pixels[(y * w + x) * 4 + c]);
            }
        }
    }
    let n = ((x1 - x0) * (y1 - y0)) as f64;
    sum.map(|s| s / n)
}

/// The shipped water in every place, light and zoom, and the mean colour of the deep water at zoom 0.30 on a clear day.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn shipped_water() {
    let dir = PathBuf::from(
        std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS to the output folder"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let size = [1280, 720];
    let mut r = Renderer::headless(size[0], size[1], &GpuOptions::software())
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    ground(&mut r);
    r.set_terrain_water(Some(shipped()));
    for (place, map, at) in PLACES {
        let map = Map::load(&assets().join("maps").join(map)).unwrap();
        r.set_terrain(&map);
        for lit in ["clear_day", "low_dusk"] {
            light(&mut r, lit);
            for zoom in ZOOMS {
                look_at(&mut r, &map, zoom, at, size);
                r.set_water_time(10.0);
                let img = r.render_to_image().expect("render");
                let case = format!("{place}_{lit}_{:03.0}", zoom * 100.0);
                save(&dir, &case, &img);
                if place == "bridge" && lit == "clear_day" && zoom == 0.30 {
                    println!("DEEP_BOX_MEAN {:?}", deep_box_mean(&img));
                }
            }
        }
    }
}

/// The lake of `m1` over 3 s, six pictures 0.6 s apart in two rows of three: does its water go somewhere, or does it breathe in place?
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn a_pond_over_three_seconds() {
    let dir = PathBuf::from(
        std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS to the output folder"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let size = [560, 400];
    let mut r = Renderer::headless(size[0], size[1], &GpuOptions::software())
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    ground(&mut r);
    r.set_terrain_water(Some(shipped()));
    let map = Map::load(&assets().join("maps/m1")).unwrap();
    r.set_terrain(&map);
    light(&mut r, "clear_day");
    look_at(&mut r, &map, 0.12, [186.0, 178.0], size);
    let taken: Vec<Rgba8> = (0..6)
        .map(|k| {
            r.set_water_time(10.0 + 0.6 * f64::from(k));
            r.render_to_image().expect("render")
        })
        .collect();
    let (mut strip, below) = (sheet(&taken[..3]), sheet(&taken[3..]));
    strip.height *= 2;
    strip.pixels.extend(below.pixels);
    save(&dir, "pond_3s", &strip);
}

/// Two gunboats and an amphibious transport on the river of `m2` by the south bridge, at zoom 0.12 and 0.30.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn vessels_on_the_water() {
    let dir = PathBuf::from(
        std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS to the output folder"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    // Model, player, place in metres, heading.
    let vessels = [
        ("veyran_gunboat", 1u8, [231.0f32, 311.0], 40u8),
        ("veyran_gunboat", 1, [218.0, 345.0], 200),
        ("meridian_amphibious_transport", 0, [231.0, 341.0], 230),
    ];
    let models: Vec<_> = vessels
        .iter()
        .map(|(stem, ..)| {
            let path = assets().join(format!("set_v6/{stem}.glb"));
            glb::load_glb_file(&path, &AxisConvention::ENGINE).unwrap()
        })
        .collect();
    let size = [1280, 720];
    let mut r = Renderer::headless(size[0], size[1], &GpuOptions::software())
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    ground(&mut r);
    r.set_terrain_water(Some(shipped()));
    r.set_water_time(10.0);
    let map = Map::load(&assets().join("maps/m2")).unwrap();
    r.set_terrain(&map);
    let mut inst = Instancer::new(Style::embedded(), (map.width() as f32, map.height() as f32));
    inst.set_models(glb::model_set(&models, &[60.0, 30.0]).unwrap());
    let motions = vessels.iter().enumerate().map(|(i, (_, player, at, way))| {
        let p = Vec2::new(metres_to_cells(at[0]), metres_to_cells(at[1]));
        let way = Facing::new(*way);
        Motion::from_fixed(i as u16, *player, p, p, way, way)
            .with_id(UnitId::from_parts(i as u32 + 1, 0))
    });
    inst.update_tick(motions);
    for lit in ["clear_day", "low_dusk"] {
        light(&mut r, lit);
        for zoom in [0.12, 0.30] {
            let seen = look_at(&mut r, &map, zoom, [224.0, 326.0], size);
            inst.build(&Frustum::from_view_proj(seen), 0.0, |x, z| {
                map.height_at(x, z)
            });
            r.upload_units(&inst);
            let img = r.render_to_image().expect("render");
            save(&dir, &format!("vessels_{lit}_{:03.0}", zoom * 100.0), &img);
        }
    }
}
