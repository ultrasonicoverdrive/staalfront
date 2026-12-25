//! Pictures of the rock outcrop kit of art set v6 (WP11.20d-1): a turntable of every piece, and one rock area of the map
//! m2 dressed by hand, in the light, the ground, the tufts and the shadows of the game, each beside the same view without
//! the kit. The placing here is for the eye only: the rule that places the kit on a map is another work package.
//!
//! `the_files_load_and_draw_something` and `the_placing_keeps_to_the_rock` are ordinary tests. The others
//! are `#[ignore]`d: two only write PNGs, one measures the GPU. Run them one at a time:
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test gpu outcrop_kit_pictures -- --ignored --test-threads 1`

use std::path::PathBuf;

use sf_data::ao_look::AoLook;
use sf_data::bloom_look::BloomLook;
use sf_data::grade_look::GradeLook;
use sf_data::haze_look::HazeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_data::props::{PropDefs, PropsFile};
use sf_math::render_bridge::{METRES_PER_CELL, metres_to_cells};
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

const KIT: [&str; 5] = [
    "neutral_outcrop_ledge_a",
    "neutral_outcrop_ledge_b",
    "neutral_outcrop_corner",
    "neutral_outcrop_knoll",
    "neutral_outcrop_scree",
];
const A: usize = 0;
const B: usize = 1;
const CORNER: usize = 2;
const KNOLL: usize = 3;
const SCREE: usize = 4;
const TANK: usize = 5;
const MAN: usize = 6;
/// The props that stand round the rock on m2, behind the kit, the tank and the man.
const PROPS: [&str; 6] = [
    "rock_small",
    "rock_large",
    "sapling",
    "hedge",
    "pine",
    "broadleaf",
];

/// The rock area the pictures show: cells x 44 to 47, y 20 to 25 of m2, 16 x 24 m.
const AREA: [f32; 4] = [176.0, 80.0, 192.0, 104.0];

/// One model: which, where in metres from the north-west corner of [`AREA`] (x east, z south), facing.
type Put = (usize, f32, f32, u8);

/// The rock area dressed by hand.
const DRESSED: [Put; 28] = [
    // The south side, toward the camera.
    (CORNER, 2.7, 20.6, 32),
    (A, 6.8, 21.8, 0),
    (B, 11.2, 20.9, 240),
    (CORNER, 13.6, 18.9, 208),
    // The west and the east side.
    (B, 2.4, 15.6, 64),
    (A, 2.4, 9.8, 80),
    (A, 13.7, 14.4, 192),
    (B, 13.2, 8.8, 176),
    // The north side stands back from the border.
    (A, 8.6, 3.2, 128),
    (CORNER, 12.6, 4.6, 160),
    (CORNER, 3.8, 5.2, 96),
    // The middle.
    (A, 6.0, 18.4, 16),
    (B, 10.4, 17.4, 224),
    (KNOLL, 6.4, 14.6, 0),
    (KNOLL, 9.6, 10.8, 48),
    (B, 5.6, 9.0, 96),
    (A, 9.4, 6.8, 112),
    (B, 11.0, 13.9, 144),
    // The foot, some of it on the grass.
    (SCREE, 2.0, 23.0, 32),
    (SCREE, 7.0, 24.2, 0),
    (SCREE, 12.6, 23.4, 240),
    (SCREE, 0.2, 16.4, 64),
    (SCREE, 0.4, 9.0, 80),
    (SCREE, 15.9, 13.6, 192),
    (SCREE, 16.2, 18.8, 208),
    (SCREE, 15.4, 7.4, 176),
    (SCREE, 13.6, 2.6, 160),
    (SCREE, 7.4, 1.2, 128),
];

/// A tank and a man beside the rock, for the scale.
const SCALE: [Put; 2] = [(TANK, -4.6, 21.0, 40), (MAN, 18.6, 21.6, 64)];

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn load(stem: &str) -> glb::LoadedModel {
    let path = assets().join(format!("set_v6/{stem}.glb"));
    glb::load_glb_file(&path, &AxisConvention::ENGINE).unwrap_or_else(|e| panic!("{stem}: {e}"))
}

fn motion(i: usize, (shape, x, z, f): Put) -> Motion {
    let p = Vec2::new(metres_to_cells(x), metres_to_cells(z));
    Motion::from_fixed(shape as u8, 0, p, p, Facing::new(f), Facing::new(f))
        .with_structure(shape != TANK && shape != MAN)
        .with_no_icon(true)
        .with_id(UnitId::from_parts(i as u32 + 1, 0))
}

/// The props of the map as the game draws them, but in the middle of their cells.
fn props() -> Vec<Put> {
    let text = std::fs::read_to_string(assets().join("maps/m2/props.ron")).unwrap();
    let defs = PropDefs::embedded();
    let row = |p: &sf_data::props::PlacedProp| {
        let k = PROPS.iter().position(|s| *s == p.def)?;
        let (w, h) = defs.get(&p.def)?.footprint;
        let mid = |a: u32, n: u32| (a as f32 + n as f32 / 2.0) * METRES_PER_CELL;
        Some((
            MAN + 1 + k,
            mid(p.cell.0, u32::from(w)),
            mid(p.cell.1, u32::from(h)),
            p.facing,
        ))
    };
    PropsFile::from_ron(&text)
        .unwrap()
        .props
        .iter()
        .filter_map(row)
        .collect()
}

fn on_area(puts: &[Put]) -> Vec<Put> {
    let at = |&(s, x, z, f): &Put| (s, x + AREA[0], z + AREA[1], f);
    puts.iter().map(at).collect()
}

struct Stage {
    r: Renderer,
    inst: Instancer,
    map: Map,
}

impl Stage {
    /// The map m2 with the ground, the tufts and the picture effects of the game.
    fn new(w: u32, h: u32, options: &GpuOptions) -> Option<Stage> {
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
        let mut models: Vec<_> = KIT.iter().map(|s| load(s)).collect();
        models.push(load("meridian_heavy_tank"));
        models.push(load("meridian_rifleman"));
        models.extend(PROPS.iter().map(|p| load(&format!("neutral_prop_{p}"))));
        let size = (map.width() as f32, map.height() as f32);
        let mut inst = Instancer::new(Style::embedded(), size);
        inst.set_models(glb::model_set(&models, &[60.0, 30.0]).unwrap());
        Some(Stage { r, inst, map })
    }

    fn any(w: u32, h: u32) -> Stage {
        Stage::new(w, h, &GpuOptions::test_hardware())
            .or_else(|| Stage::new(w, h, &GpuOptions::software()))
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

    /// Put `puts` (metres on the map) before a camera that looks at `focus`; `near` is the closest eye distance (0: the
    /// game's).
    fn set(&mut self, puts: &[Put], focus: (f64, f64), zoom: f64, near: f64) {
        self.inst
            .update_tick(puts.iter().enumerate().map(|(i, p)| motion(i, *p)));
        let base = CameraConfig::default();
        let cfg = CameraConfig {
            map_size: DVec2::new(f64::from(self.map.width()), f64::from(self.map.height())),
            min_distance: if near > 0.0 { near } else { base.min_distance },
            ..base
        };
        let (w, h) = self.r.size();
        let mut cam = Camera::new(cfg, w, h);
        cam.set_zoom(zoom);
        cam.set_focus(DVec2::new(focus.0, focus.1));
        self.r.set_view_proj(cam.view_proj());
        let (map, frustum) = (&self.map, Frustum::from_view_proj(cam.view_proj()));
        self.inst.build(&frustum, 0.0, |x, z| map.height_at(x, z));
        self.r.upload_units(&self.inst);
    }

    fn shot(&mut self) -> Rgba8 {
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

/// A spot of open grass on m2.
const LAWN: (f32, f32) = (164.0, 180.0);

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn turntable_of_the_pieces() {
    let dir = out_dir();
    let mut s = Stage::any(960, 540);
    s.light("clear_day");
    for (i, stem) in KIT.iter().enumerate() {
        let mut sheet = Rgba8::new(1920, 1080, vec![0; 1920 * 1080 * 4]);
        for k in 0..4u32 {
            let put = (i, LAWN.0, LAWN.1, (k * 64) as u8);
            let near = if i == SCREE || i == CORNER { 6.5 } else { 10.0 };
            let focus = (f64::from(LAWN.0), f64::from(LAWN.1) - 0.5);
            s.set(&[put], focus, 0.0, near);
            blit(&mut sheet, &s.shot(), (k % 2) * 960, (k / 2) * 540);
        }
        sf_render::image::write_png(&dir.join(format!("turn_{stem}.png")), &sheet).unwrap();
    }
}

/// The dressed area at the three zooms in two lights: `<light>_<zoom>.png` with the kit, `_before.png` without, and
/// `_pair.png` with the middle of both side by side (before on the left).
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn a_dressed_rock_on_m2() {
    let dir = out_dir();
    let (w, h) = (1920, 1080);
    let mut s = Stage::any(w, h);
    let mut before = props();
    before.extend(on_area(&SCALE));
    let mut after = before.clone();
    after.extend(on_area(&DRESSED));
    for light in ["clear_day", "low_dusk"] {
        s.light(light);
        for (zoom, focus) in [
            (0.12, (183.0, 97.0)),
            (0.30, (184.0, 94.0)),
            (0.60, (184.0, 94.0)),
        ] {
            let name = format!("{light}_{:03}", (zoom * 100.0_f64).round() as u32);
            let mut pair = Rgba8::new(w, h, vec![0; (w * h * 4) as usize]);
            for (k, (puts, tail)) in [(&before, "_before"), (&after, "")].into_iter().enumerate() {
                s.set(puts, focus, zoom, 0.0);
                let img = s.shot();
                sf_render::image::write_png(&dir.join(format!("{name}{tail}.png")), &img).unwrap();
                let mut half = Rgba8::new(w / 2, h, vec![0; (w / 2 * h * 4) as usize]);
                for y in 0..h {
                    let a = ((y * w + w / 4) * 4) as usize;
                    let (b, n) = ((y * w / 2 * 4) as usize, (w / 2 * 4) as usize);
                    half.pixels[b..b + n].copy_from_slice(&img.pixels[a..a + n]);
                }
                blit(&mut pair, &half, k as u32 * w / 2, 0);
            }
            sf_render::image::write_png(&dir.join(format!("{name}_pair.png")), &pair).unwrap();
        }
    }
}

/// The part of `assets/config/outcrop_kit.ron` this file reads.
#[derive(serde::Deserialize)]
struct Kit {
    pieces: Vec<Piece>,
}

#[derive(serde::Deserialize)]
struct Piece {
    file: String,
    south_mm: [i32; 16],
    clear_north_mm: [i32; 16],
}

/// Ledges, corners and knolls stand inside the rock area and hide no ground north of it: units stand and drive there. The
/// low scree may lie over the border.
#[test]
fn the_placing_keeps_to_the_rock() {
    let text = std::fs::read_to_string(assets().join("config/outcrop_kit.ron")).unwrap();
    let kit: Kit = ron::from_str(&text).unwrap();
    let (w, d) = (AREA[2] - AREA[0], AREA[3] - AREA[1]);
    let mut bad = Vec::new();
    for put @ &(shape, x, z, f) in DRESSED.iter().filter(|p| p.0 != SCREE) {
        assert_eq!(f % 16, 0, "{put:?}: the file knows sixteen turns");
        let file = format!("set_v6/{}.glb", KIT[shape]);
        let p = kit.pieces.iter().find(|p| p.file == file).unwrap();
        let turn = usize::from(f / 16);
        let m = |mm: i32| mm as f32 / 1000.0;
        let reach = |more: usize| m(p.south_mm[(turn + more) % 16]);
        let room = [
            ("south", d - z - reach(0)),
            ("east", w - x - reach(4)),
            ("north", z - reach(8).max(m(p.clear_north_mm[turn]))),
            ("west", x - reach(12)),
        ];
        bad.extend(room.into_iter().filter(|r| r.1 < 0.0).map(|r| (*put, r)));
    }
    assert!(bad.is_empty(), "{bad:#.2?}");
}

/// Every piece draws at every level: something else than the bare ground where it stands.
#[test]
fn the_files_load_and_draw_something() {
    let mut s = Stage::any(480, 270);
    s.light("clear_day");
    let focus = (f64::from(LAWN.0), f64::from(LAWN.1));
    for zoom in [0.0, 0.3, 0.6] {
        s.set(&[], focus, zoom, 0.0);
        let bare = s.shot();
        for (i, stem) in KIT.iter().enumerate() {
            s.set(&[(i, LAWN.0, LAWN.1, 0)], focus, zoom, 0.0);
            let img = s.shot();
            let pairs = img.pixels.chunks(4).zip(bare.pixels.chunks(4));
            let other = pairs
                .filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 12))
                .count();
            println!("{stem} at {zoom}: {other} pixels");
            assert!(other >= 6, "{stem} at zoom {zoom}: {other} pixels");
        }
    }
}

/// What 60 pieces in view cost the GPU, by turns with none: the median of the rounds, for the frame and its passes. The
/// props of the map stand in both, so the shadow map is drawn in both. A measurement, not a test
/// that can fail; needs an adapter with timestamp queries.
#[test]
#[ignore = "measures the GPU; run alone with --ignored --nocapture"]
fn gpu_time_of_sixty_pieces() {
    const FRAMES: usize = 60;
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
    };
    let Some(mut s) = Stage::new(1920, 1080, &GpuOptions::test_hardware()) else {
        println!("no hardware adapter: no GPU time measured");
        return;
    };
    if !s.r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: no GPU time measured");
        return;
    }
    s.light("clear_day");
    // The dressed area twice and a bit, side by side, all in view.
    let without = props();
    let mut with = without.clone();
    with.extend((0..60).map(|i| {
        let (shape, x, z, f) = DRESSED[i % DRESSED.len()];
        (
            shape,
            x + 157.0 + 18.0 * (i / DRESSED.len()) as f32,
            z + 168.0,
            f,
        )
    }));
    let mut tag = 0;
    for zoom in [0.30, 0.60] {
        // Per pass, without and with.
        let mut rounds = [(); 4].map(|()| [Vec::new(), Vec::new()]);
        for _ in 0..9 {
            for (k, puts) in [&without, &with].into_iter().enumerate() {
                s.set(puts, (184.0, 180.0), zoom, 0.0);
                let first = tag + 10;
                let mut ms = Vec::new();
                while ms.len() < FRAMES && tag < first + 600 {
                    s.r.set_gpu_frame_tag(tag);
                    tag += 1;
                    s.r.render().unwrap();
                    let wait = sf_render::wgpu::PollType::wait_indefinitely();
                    s.r.gpu().device.poll(wait).unwrap();
                    let times = s.r.take_gpu_pass_times().into_iter();
                    ms.extend(times.filter(|t| t.0 >= first).map(|t| t.1));
                }
                let pass: [fn(&sf_render::PassTimes) -> f64; 4] =
                    [|t| t.frame_ms, |t| t.shadow_ms, |t| t.scene_ms, |t| t.ao_ms];
                for (rounds, pass) in rounds.iter_mut().zip(pass) {
                    rounds[k].push(median(ms.iter().map(pass).collect()));
                }
            }
        }
        for (name, r) in ["frame", "shadow", "scene", "ao"].iter().zip(rounds) {
            let [a, b] = r.map(median);
            println!(
                "zoom {zoom} {name}: {a:.3} ms without, {b:.3} ms with 60, {:+.3} ms",
                b - a
            );
        }
    }
}
