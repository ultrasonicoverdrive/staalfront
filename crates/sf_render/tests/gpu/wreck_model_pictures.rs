//! Pictures of the burnt-out tanks of art set v6 (WP11.12n-2, WP11.12n-5) in the ground, the light and the shadows of the game:
//! a turntable of each and both beside the living tanks at three zooms in two lights.
//!
//! `the_wrecks_draw_and_are_no_living_tank` is an ordinary test. The others are `#[ignore]`d: they write PNGs. Run them
//! one at a time:
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test gpu wreck_model_pictures -- --ignored --test-threads 1`

use std::path::PathBuf;

use sf_data::ao_look::AoLook;
use sf_data::bloom_look::BloomLook;
use sf_data::grade_look::GradeLook;
use sf_data::haze_look::HazeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::glb::{self, AxisConvention};
use sf_render::image::Rgba8;
use sf_render::scene::Lighting;
use sf_render::sun_shadow::SunShadow;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::tufts::TuftSet;
use sf_render::{
    Camera, CameraConfig, Frustum, GpuOptions, Instancer, Motion, Renderer, Style, UnitId,
};

/// Each wreck after its living tank.
const STEMS: [&str; 28] = [
    "meridian_heavy_tank",
    "meridian_wreck_heavy_tank",
    "veyran_heavy_tank",
    "veyran_wreck_heavy_tank",
    "meridian_light_tank",
    "meridian_wreck_light_tank",
    "veyran_light_tank",
    "veyran_wreck_light_tank",
    "meridian_siege_artillery",
    "meridian_wreck_siege_artillery",
    "veyran_siege_artillery",
    "veyran_wreck_siege_artillery",
    "meridian_harvester",
    "meridian_wreck_harvester",
    "veyran_harvester",
    "veyran_wreck_harvester",
    "meridian_light_transport",
    "meridian_wreck_light_transport",
    "meridian_amphibious_transport",
    "meridian_wreck_amphibious_transport",
    "meridian_repair_truck",
    "meridian_wreck_repair_truck",
    "veyran_repair_truck",
    "veyran_wreck_repair_truck",
    "veyran_transport_truck",
    "veyran_wreck_transport_truck",
    "neutral_supply_truck",
    "neutral_wreck_supply_truck",
];

/// Which model, where in metres from [`LAWN`] (x east, z south), facing.
type Put = (usize, f32, f32, u8);

/// A spot of open grass on m2.
const LAWN: (f32, f32) = (164.0, 180.0);

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

struct Stage {
    r: Renderer,
    inst: Instancer,
    map: Map,
}

impl Stage {
    fn on(w: u32, h: u32, options: &GpuOptions) -> Option<Stage> {
        let map = Map::load(&assets().join("maps/m2")).unwrap();
        let mut r = Renderer::headless(w, h, options).ok()?;
        r.set_scene(&[]);
        r.set_msaa(4);
        let splat = SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).unwrap();
        r.set_terrain_splat(Some(splat));
        let tufts = TuftSet::load(&assets(), "terrain/tufts/tufts_manifest.ron").unwrap();
        r.set_terrain_tufts(Some(tufts));
        r.set_terrain(&map);
        r.set_ao(Some(AoLook::embedded())).unwrap();
        r.set_haze(Some(HazeLook::embedded())).unwrap();
        r.set_bloom(Some(BloomLook::embedded())).unwrap();
        let models = STEMS.map(|s| {
            let path = assets().join(format!("set_v6/{s}.glb"));
            glb::load_glb_file(&path, &AxisConvention::ENGINE)
                .unwrap_or_else(|e| panic!("{s}: {e}"))
        });
        let size = (map.width() as f32, map.height() as f32);
        let mut inst = Instancer::new(Style::embedded(), size);
        inst.set_models(glb::model_set(&models, &[60.0, 30.0]).unwrap());
        Some(Stage { r, inst, map })
    }

    /// On the software adapter, else on the video card (docs/conventions.md, "Test GPU options").
    fn any(w: u32, h: u32) -> Stage {
        Stage::on(w, h, &GpuOptions::software())
            .or_else(|| Stage::on(w, h, &GpuOptions::test_hardware()))
            .expect("NO GPU ADAPTER AVAILABLE")
    }

    fn light(&mut self, name: &str) {
        let (lights, grades) = (LightLook::embedded(), GradeLook::embedded());
        let p = lights.preset(name).unwrap();
        self.r.set_lighting(Lighting::from_params(&p.light));
        self.r.set_grade(*grades.preset(&p.grade).unwrap());
        let sun = SunShadow::from_params(&p.shadow, &lights.shadow_map);
        self.r.set_sun_shadow(Some(sun));
        self.r.set_haze_light(p.haze);
        self.r.set_bloom_light(p.bloom);
    }

    /// Draw `puts`; `near` is the closest eye distance (0: the game's).
    fn shot(&mut self, puts: &[Put], zoom: f64, near: f64) -> Rgba8 {
        let units = puts.iter().enumerate().map(|(i, &(shape, x, z, f))| {
            let p = Vec2::new(metres_to_cells(LAWN.0 + x), metres_to_cells(LAWN.1 + z));
            Motion::from_fixed(shape as u16, 0, p, p, Facing::new(f), Facing::new(f))
                .with_no_icon(true)
                .with_id(UnitId::from_parts(i as u32 + 1, 0))
        });
        self.inst.update_tick(units);
        let base = CameraConfig::default();
        let cfg = CameraConfig {
            map_size: DVec2::new(f64::from(self.map.width()), f64::from(self.map.height())),
            min_distance: if near > 0.0 { near } else { base.min_distance },
            ..base
        };
        let (w, h) = self.r.size();
        let mut cam = Camera::new(cfg, w, h);
        cam.set_zoom(zoom);
        cam.set_focus(DVec2::new(f64::from(LAWN.0), f64::from(LAWN.1)));
        self.r.set_view_proj(cam.view_proj());
        let (map, frustum) = (&self.map, Frustum::from_view_proj(cam.view_proj()));
        self.inst.build(&frustum, 0.0, |x, z| map.height_at(x, z));
        self.r.upload_units(&self.inst);
        self.r.render_to_image().expect("render")
    }
}

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS to the output folder");
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn blit(dst: &mut Rgba8, src: &Rgba8, ox: u32, oy: u32) {
    for y in 0..src.height {
        let d = ((oy + y) * dst.width + ox) as usize * 4;
        let s = (y * src.width) as usize * 4;
        let n = src.width as usize * 4;
        dst.pixels[d..d + n].copy_from_slice(&src.pixels[s..s + n]);
    }
}

/// Each wreck from four sides, close: `turn_<stem>.png`.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn turntable_of_the_wrecks() {
    let dir = out_dir();
    let mut s = Stage::any(960, 540);
    s.light("clear_day");
    for (i, stem) in STEMS.iter().enumerate() {
        let mut sheet = Rgba8::new(1920, 1080, vec![0; 1920 * 1080 * 4]);
        for k in 0..4u32 {
            let img = s.shot(&[(i, 0.0, 0.0, (k * 64 + 24) as u8)], 0.0, 13.0);
            blit(&mut sheet, &img, (k % 2) * 960, (k / 2) * 540);
        }
        sf_render::image::write_png(&dir.join(format!("turn_{stem}.png")), &sheet).unwrap();
    }
}

/// Two living tanks and two wrecks of each side at the three zooms in two lights: `<light>_<zoom>.png`.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_wrecks_beside_the_living_tanks() {
    let dir = out_dir();
    let mut s = Stage::any(1920, 1080);
    let puts = [
        (0, -14.0, -5.0, 20),
        (1, -4.5, -5.0, 20),
        (1, 5.0, -5.0, 150),
        (0, 14.0, -5.0, 150),
        (2, -14.0, 5.0, 230),
        (3, -4.5, 5.0, 230),
        (3, 5.0, 5.0, 100),
        (2, 14.0, 5.0, 100),
    ];
    for light in ["clear_day", "low_dusk"] {
        s.light(light);
        for zoom in [0.12, 0.30, 0.60] {
            let name = format!("{light}_{:03}.png", (zoom * 100.0_f64).round() as u32);
            let img = s.shot(&puts, zoom, 0.0);
            sf_render::image::write_png(&dir.join(name), &img).unwrap();
        }
    }
}

/// Heavy and light wrecks side by side, most with the torn side to the camera: `sizes_<zoom>.png`.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_light_wrecks_beside_the_heavy_ones() {
    let dir = out_dir();
    let mut s = Stage::any(1920, 1080);
    s.light("clear_day");
    let puts = [
        (1, -9.5, -4.5, 140),
        (5, 0.0, -4.5, 140),
        (3, 9.5, -4.5, 120),
        (7, -9.5, 4.5, 120),
        (3, 0.0, 4.5, 20),
        (7, 9.5, 4.5, 20),
    ];
    for (zoom, near) in [(0.0, 26.0), (0.17, 0.0)] {
        let img = s.shot(&puts, zoom, near);
        let name = format!("sizes_{:03}.png", (zoom * 100.0_f64).round() as u32);
        sf_render::image::write_png(&dir.join(name), &img).unwrap();
    }
}

/// The siege artillery and the harvester, living beside wreck, Meridian above and Veyran below: `others_<zoom>.png`.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_siege_and_harvester_wrecks_beside_the_living_ones() {
    let dir = out_dir();
    let mut s = Stage::any(1920, 1080);
    s.light("clear_day");
    let puts = [
        (8, -13.5, -4.5, 40),
        (9, -4.5, -4.5, 40),
        (12, 4.5, -4.5, 40),
        (13, 13.5, -4.5, 40),
        (10, -13.5, 4.5, 90),
        (11, -4.5, 4.5, 90),
        (14, 4.5, 4.5, 90),
        (15, 13.5, 4.5, 90),
    ];
    for (zoom, near) in [(0.0, 26.0), (0.17, 0.0)] {
        let img = s.shot(&puts, zoom, near);
        let name = format!("others_{:03}.png", (zoom * 100.0_f64).round() as u32);
        sf_render::image::write_png(&dir.join(name), &img).unwrap();
    }
}

/// Each wheeled wreck right of its living vehicle, close: `wheeled_<stem>.png`; and the Meridian carrier and two
/// trucks as wrecks on the grass at the game's zooms, beside a living one: `grass_<zoom>.png`.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_wheeled_wrecks_beside_the_living_ones() {
    let dir = out_dir();
    let mut s = Stage::any(1600, 800);
    s.light("clear_day");
    for i in (16..STEMS.len()).step_by(2) {
        let mut sheet = Rgba8::new(1600, 1600, vec![0; 1600 * 1600 * 4]);
        for (row, facing) in [(0, 40), (1, 100)] {
            let puts = [(i, -4.2, 0.0, facing), (i + 1, 4.2, 0.0, facing)];
            blit(&mut sheet, &s.shot(&puts, 0.0, 20.0), 0, row * 800);
        }
        let name = format!("wheeled_{}.png", STEMS[i + 1]);
        sf_render::image::write_png(&dir.join(name), &sheet).unwrap();
    }
    // Only one headless renderer can exist at a time.
    drop(s);
    let mut s = Stage::any(1920, 1080);
    s.light("clear_day");
    let puts = [
        (17, -9.0, -3.0, 30),
        (25, 0.0, -3.0, 100),
        (27, 9.0, -3.0, 220),
        (16, -5.0, 5.0, 30),
        (24, 5.0, 5.0, 100),
    ];
    for zoom in [0.12, 0.30] {
        let name = format!("grass_{:03}.png", (zoom * 100.0_f64).round() as u32);
        sf_render::image::write_png(&dir.join(name), &s.shot(&puts, zoom, 0.0)).unwrap();
    }
}

/// Every wreck draws at every level, and otherwise than its living tank.
#[test]
fn the_wrecks_draw_and_are_no_living_tank() {
    let mut s = Stage::any(480, 270);
    s.light("clear_day");
    let differing = |a: &Rgba8, b: &Rgba8| {
        let pairs = a.pixels.chunks(4).zip(b.pixels.chunks(4));
        pairs
            .filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 12))
            .count()
    };
    for zoom in [0.0, 0.3, 0.6] {
        let bare = s.shot(&[], zoom, 0.0);
        for wreck in (1..STEMS.len()).step_by(2) {
            let img = s.shot(&[(wreck, 0.0, 0.0, 20)], zoom, 0.0);
            let living = s.shot(&[(wreck - 1, 0.0, 0.0, 20)], zoom, 0.0);
            let (a, b) = (differing(&img, &bare), differing(&img, &living));
            println!(
                "{} at {zoom}: {a} pixels drawn, {b} other than the living tank",
                STEMS[wreck]
            );
            assert!(a >= 6 && b * 3 >= a, "{} at {zoom}: {a}, {b}", STEMS[wreck]);
        }
    }
}
