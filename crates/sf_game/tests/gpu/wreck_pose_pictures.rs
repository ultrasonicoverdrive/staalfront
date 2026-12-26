//! Pictures of the four ways a tank is broken (WP11.12n-4, WP11.12n-5), both sides, in the ground, the light and the shadows of
//! the game. All `#[ignore]`d: they write PNGs. Run them one at a time:
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_game --test gpu wreck_pose_pictures -- --ignored --test-threads 1`

use std::path::PathBuf;

use sf_data::ao_look::AoLook;
use sf_data::bloom_look::BloomLook;
use sf_data::grade_look::GradeLook;
use sf_data::haze_look::HazeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_game::wreck_looks::{WreckLooks, WreckWay};
use sf_game::wreck_pose::WayPoses;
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

/// The wrecks, Meridian first within each kind (the light tanks since WP11.12n-5).
const STEMS: [&str; 6] = [
    "meridian_wreck_heavy_tank",
    "veyran_wreck_heavy_tank",
    "meridian_wreck_light_tank",
    "veyran_wreck_light_tank",
    "meridian_wreck_siege_artillery",
    "veyran_wreck_siege_artillery",
];

/// The four ways, in the order of the columns.
const WAYS: [WreckWay; 4] = [
    WreckWay::TurretOff,
    WreckWay::TurretTwisted,
    WreckWay::BarrelDroop,
    WreckWay::SideTorn,
];

/// Which model, where in metres from [`LAWN`] (x east, z south), facing, way and variant.
type Put = (usize, f32, f32, u8, WreckWay, usize);

/// A spot of open grass on m2.
const LAWN: (f32, f32) = (164.0, 180.0);

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

struct Stage {
    r: Renderer,
    inst: Instancer,
    map: Map,
    poses: Vec<WayPoses>,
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
        let looks = &WreckLooks::shipped().poses;
        let poses = models.iter().map(|m| WayPoses::of(m, looks)).collect();
        Some(Stage {
            r,
            inst,
            map,
            poses,
        })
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
        let units = puts
            .iter()
            .enumerate()
            .map(|(i, &(shape, x, z, f, way, v))| {
                let p = Vec2::new(metres_to_cells(LAWN.0 + x), metres_to_cells(LAWN.1 + z));
                Motion::from_fixed(shape as u16, 0, p, p, Facing::new(f), Facing::new(f))
                    .with_no_icon(true)
                    .with_wreck(self.poses[shape].get(way, v))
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

/// The ways from left to right, two variants of each: `ways_<side>_<variant>_012.png` with one side, `ways_<variant>_030.png`
/// with Meridian above and Veyran below.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_four_ways_side_by_side() {
    let dir = out_dir();
    let mut s = Stage::any(1920, 1080);
    s.light("clear_day");
    let row = |i: usize, z: f32, v: usize| -> Vec<Put> {
        let at = |k: usize| [-7.5, -1.0, 5.0, 11.0][k];
        (0..4).map(|k| (i, at(k), z, 60, WAYS[k], v)).collect()
    };
    for v in [2, 5] {
        for (i, stem) in STEMS.iter().enumerate().take(4) {
            let img = s.shot(&row(i, 0.0, v), 0.12, 0.0);
            let name = format!("ways_{stem}_{v}_012.png");
            sf_render::image::write_png(&dir.join(name), &img).unwrap();
        }
        for (i, kind) in ["heavy", "light"].iter().enumerate() {
            let both = [row(2 * i, -7.0, v), row(2 * i + 1, 7.0, v)].concat();
            let img = s.shot(&both, 0.30, 0.0);
            sf_render::image::write_png(&dir.join(format!("ways_{kind}_{v}_030.png")), &img)
                .unwrap();
        }
        // Heavy over light, at the zoom the game is played at.
        let sizes = [row(1, -5.0, v), row(3, 5.0, v)].concat();
        let img = s.shot(&sizes, 0.17, 0.0);
        sf_render::image::write_png(&dir.join(format!("sizes_{v}_017.png")), &img).unwrap();
    }
}

/// The turret that lies beside the hull, close, from eight sides, each another variant: `off_<stem>.png`.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_turret_beside_the_hull_close() {
    let dir = out_dir();
    let mut s = Stage::any(640, 540);
    s.light("clear_day");
    for (i, stem) in STEMS.iter().enumerate().take(4) {
        for (row, way) in WAYS[..3].iter().enumerate() {
            let mut sheet = Rgba8::new(2560, 1080, vec![0; 2560 * 1080 * 4]);
            for k in 0..8u32 {
                let facing = (k * 32 + 12) as u8;
                let img = s.shot(&[(i, 0.0, 0.0, facing, *way, k as usize)], 0.0, 15.0);
                blit(&mut sheet, &img, (k % 4) * 640, (k / 4) * 540);
            }
            sf_render::image::write_png(&dir.join(format!("close{row}_{stem}.png")), &sheet)
                .unwrap();
        }
    }
}

/// The siege artillery's wreck has no turret to throw: its other three ways, `ways_siege_017.png`, Meridian above.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_ways_of_the_siege_wrecks() {
    let dir = out_dir();
    let mut s = Stage::any(1920, 1080);
    s.light("clear_day");
    let row = |i: usize, z: f32| -> Vec<Put> {
        (1..4)
            .map(|k| (i, -16.0 + k as f32 * 8.0, z, 60, WAYS[k], 5))
            .collect()
    };
    let img = s.shot(&[row(4, -5.0), row(5, 5.0)].concat(), 0.17, 0.0);
    sf_render::image::write_png(&dir.join("ways_siege_017.png"), &img).unwrap();
}
