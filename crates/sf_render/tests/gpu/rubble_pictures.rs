//! Pictures of the rubble of set v6 (WP11.14l-1, WP11.14l-2) in the ground, the light and the shadows of the game: a
//! turntable of each of the six, the three small ones beside the heaps of set v5 they replace, and the three large ones
//! beside the 2 x 3, at three zooms.
//!
//! `the_rubble_draws_and_is_not_the_old_heap` is an ordinary test. The others are `#[ignore]`d: they write PNGs. Run them
//! one at a time:
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test gpu rubble_pictures -- --ignored --test-threads 1`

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

/// Each heap of set v6 after the one of set v5 it replaces (WP11.14l-2: the three large ones too).
const FILES: [&str; 12] = [
    "set_v5/neutral_rubble_1x1.glb",
    "set_v6/neutral_rubble_1x1.glb",
    "set_v5/neutral_rubble_2x2.glb",
    "set_v6/neutral_rubble_2x2.glb",
    "set_v5/neutral_rubble_2x3.glb",
    "set_v6/neutral_rubble_2x3.glb",
    "set_v5/neutral_rubble_3x4.glb",
    "set_v6/neutral_rubble_3x4.glb",
    "set_v5/neutral_rubble_4x4.glb",
    "set_v6/neutral_rubble_4x4.glb",
    "set_v5/neutral_rubble_4x5.glb",
    "set_v6/neutral_rubble_4x5.glb",
];

/// Which model, where in metres from [`LAWN`] (x east, z south), facing.
type Put = (usize, f32, f32, u8);

/// A spot of open grass on m2.
const LAWN: (f32, f32) = (164.0, 180.0);

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

pub(super) struct Stage {
    r: Renderer,
    inst: Instancer,
    map: Map,
}

impl Stage {
    fn on(w: u32, h: u32, options: &GpuOptions) -> Option<Stage> {
        Stage::with(&FILES.map(|s| assets().join(s)), w, h, options)
    }

    /// With the models of `files`.
    pub(super) fn with(files: &[PathBuf], w: u32, h: u32, options: &GpuOptions) -> Option<Stage> {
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
        let models: Vec<_> = files
            .iter()
            .map(|path| {
                glb::load_glb_file(path, &AxisConvention::ENGINE)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            })
            .collect();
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

    pub(super) fn light(&mut self, name: &str) {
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
    pub(super) fn shot(&mut self, puts: &[Put], zoom: f64, near: f64) -> Rgba8 {
        let units = puts.iter().enumerate().map(|(i, &(shape, x, z, f))| {
            let p = Vec2::new(metres_to_cells(LAWN.0 + x), metres_to_cells(LAWN.1 + z));
            Motion::from_fixed(shape as u16, 0, p, p, Facing::new(f), Facing::new(f))
                .with_no_icon(true)
                .with_structure(true)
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

pub(super) fn out_dir() -> PathBuf {
    let dir = std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS to the output folder");
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn blit(dst: &mut Rgba8, src: &Rgba8, ox: u32, oy: u32) {
    for y in 0..src.height {
        let d = ((oy + y) * dst.width + ox) as usize * 4;
        let s = (y * src.width) as usize * 4;
        let n = src.width as usize * 4;
        dst.pixels[d..d + n].copy_from_slice(&src.pixels[s..s + n]);
    }
}

/// Each heap of set v6 from four sides, close: `turn_<w>x<h>.png`.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn turntable_of_the_rubble() {
    let dir = out_dir();
    let mut s = Stage::any(960, 540);
    s.light("clear_day");
    for (i, near) in [
        (1, 11.0),
        (3, 18.0),
        (5, 22.0),
        (7, 30.0),
        (9, 36.0),
        (11, 42.0),
    ] {
        let mut sheet = Rgba8::new(1920, 1080, vec![0; 1920 * 1080 * 4]);
        for k in 0..4u32 {
            let img = s.shot(&[(i, 0.0, 0.0, (k * 64 + 24) as u8)], 0.0, near);
            blit(&mut sheet, &img, (k % 2) * 960, (k / 2) * 540);
        }
        let name = FILES[i].replace("set_v6/neutral_rubble_", "turn_");
        let name = name.replace(".glb", ".png");
        sf_render::image::write_png(&dir.join(name), &sheet).unwrap();
    }
}

/// The old heaps (behind) and the new ones (in front) at three zooms: `beside_<zoom>.png`.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_new_rubble_beside_the_old() {
    let dir = out_dir();
    let mut s = Stage::any(1920, 1080);
    s.light("clear_day");
    let puts = [
        (0, -10.0, -7.0, 0),
        (2, -1.0, -7.0, 0),
        (4, 10.0, -7.0, 0),
        (1, -10.0, 6.0, 0),
        (3, -1.0, 6.0, 0),
        (5, 10.0, 6.0, 0),
    ];
    for zoom in [0.12, 0.17, 0.30] {
        let name = format!("beside_{:03}.png", (zoom * 100.0_f64).round() as u32);
        let img = s.shot(&puts, zoom, 0.0);
        sf_render::image::write_png(&dir.join(name), &img).unwrap();
    }
}

/// The 2 x 3 heap and the three large ones in a row, at three zooms: `large_<zoom>.png` (WP11.14l-2). Zoom 0.12 beside
/// the 2 x 3 is where a large heap's picture is judged for blur.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_large_rubble_beside_the_2x3() {
    let dir = out_dir();
    let mut s = Stage::any(1920, 1080);
    s.light("clear_day");
    let puts = [
        (5, -27.0, 0.0, 0),
        (7, -13.0, 0.0, 0),
        (9, 5.0, 0.0, 0),
        (11, 25.0, 0.0, 0),
    ];
    for zoom in [0.12, 0.17, 0.30] {
        let name = format!("large_{:03}.png", (zoom * 100.0_f64).round() as u32);
        let img = s.shot(&puts, zoom, 0.0);
        sf_render::image::write_png(&dir.join(name), &img).unwrap();
    }
}

/// Every heap draws at every level (a level that is empty or under the ground draws nothing), and otherwise than the
/// heap it replaces (the old file copied over the new name).
#[test]
fn the_rubble_draws_and_is_not_the_old_heap() {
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
        for heap in [1, 3, 5, 7, 9, 11] {
            let img = s.shot(&[(heap, 0.0, 0.0, 0)], zoom, 0.0);
            let old = s.shot(&[(heap - 1, 0.0, 0.0, 0)], zoom, 0.0);
            let (a, b) = (differing(&img, &bare), differing(&img, &old));
            let file = FILES[heap];
            println!("{file} at {zoom}: {a} pixels drawn, {b} other than the old heap");
            assert!(a >= 6 && b * 3 >= a, "{file} at {zoom}: {a}, {b}");
        }
    }
}
