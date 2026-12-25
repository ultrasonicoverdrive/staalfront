//! Pictures of the rock outcrop kit of art set v6 (WP11.20d-1): a turntable of every piece, and one rock area of the map
//! m2 dressed by the joining rules, in the light, the ground, the tufts and the shadows of the game, each beside the same view without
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

const KIT: [&str; 6] = [
    "neutral_outcrop_ledge_a",
    "neutral_outcrop_ledge_b",
    "neutral_outcrop_corner",
    "neutral_outcrop_knoll",
    "neutral_outcrop_scree",
    "neutral_outcrop_cap",
];
const A: usize = 0;
const B: usize = 1;
const CORNER: usize = 2;
const KNOLL: usize = 3;
const SCREE: usize = 4;
const CAP: usize = 5;
const TANK: usize = 6;
const MAN: usize = 7;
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

/// The rock of m2 in [`AREA`].
const BENCH: Rock = Rock {
    name: "m2",
    at: (44, 20),
    cells: &["####"; 6],
};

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

fn m2() -> Map {
    Map::load(&assets().join("maps/m2")).unwrap()
}

struct Stage {
    r: Renderer,
    inst: Instancer,
    map: Map,
}

impl Stage {
    /// A map with the ground, the tufts and the picture effects of the game. `flat`: the kit without its image, to measure what that costs.
    fn on(map: Map, w: u32, h: u32, options: &GpuOptions, flat: bool) -> Option<Stage> {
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
        if flat {
            let levels = models.iter_mut().flat_map(|m| &mut m.levels);
            for part in levels.flat_map(|l| &mut l.parts) {
                std::sync::Arc::make_mut(&mut part.mesh).texture = None;
            }
        }
        models.push(load("meridian_heavy_tank"));
        models.push(load("meridian_rifleman"));
        models.extend(PROPS.iter().map(|p| load(&format!("neutral_prop_{p}"))));
        let size = (map.width() as f32, map.height() as f32);
        let mut inst = Instancer::new(Style::embedded(), size);
        inst.set_models(glb::model_set(&models, &[60.0, 30.0]).unwrap());
        Some(Stage { r, inst, map })
    }

    /// On the software adapter, else on the video card (docs/conventions.md, "Test GPU options").
    fn any(map: &Map, w: u32, h: u32) -> Stage {
        Stage::on(map.clone(), w, h, &GpuOptions::software(), false)
            .or_else(|| Stage::on(map.clone(), w, h, &GpuOptions::test_hardware(), false))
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
    let mut s = Stage::any(&m2(), 960, 540);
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
    let mut s = Stage::any(&m2(), w, h);
    let mut before = props();
    before.extend(on_area(&SCALE));
    let mut after = before.clone();
    after.extend(on_area(&Placer::new(&BENCH).place()));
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

/// On four rocks: caps, ledges, corners and knolls stand inside the rock and `clear_north_mm` from its north border (what
/// that hides on which part of the screen: `docs/rules/ground_dress.md`), and there are enough of them to cover the rock.
/// The low scree may lie over the border.
#[test]
fn the_placing_keeps_to_the_rock() {
    let text = std::fs::read_to_string(assets().join("config/outcrop_kit.ron")).unwrap();
    let kit: Kit = ron::from_str(&text).unwrap();
    // The least pieces beside the scree, and the most points in a hundred that may lie bare (`covers` counts only the
    // inner 80 % of a piece). Measured: 23 and 22, 4 and 44, 19 and 30, 55 and 14.
    let want = [(20, 25), (4, 47), (16, 33), (48, 17)];
    let mut bad = Vec::new();
    for (rock, (least, most_bare)) in std::iter::once(&BENCH).chain(&ROCKS).zip(want) {
        let mut placer = Placer::new(rock);
        let points = std::mem::take(&mut placer.bare);
        let all = Placer::new(rock).place();
        let puts: Vec<&Put> = all.iter().filter(|p| p.0 != SCREE).collect();
        let open = |at: &&(f32, f32)| !puts.iter().any(|p| placer.covers(**p, **at));
        let bare = points.iter().filter(open).count() * 100 / points.len();
        println!("{}: {} pieces, {bare} % bare", rock.name, puts.len());
        if puts.len() < least || bare > most_bare {
            bad.push(format!(
                "{}: {} pieces, {bare} % bare",
                rock.name,
                puts.len()
            ));
        }
        for put @ &&(shape, x, z, f) in &puts {
            assert_eq!(f % 16, 0, "{put:?}: the file knows sixteen turns");
            let file = format!("set_v6/{}.glb", KIT[shape]);
            let p = kit.pieces.iter().find(|p| p.file == file).unwrap();
            let turn = usize::from(f / 16);
            let m = |mm: i32| mm as f32 / 1000.0;
            let reach = |more: usize| m(p.south_mm[(turn + more) % 16]);
            let ends = [
                ("south", x, z + reach(0)),
                ("east", x + reach(4), z),
                ("north", x, z - reach(8).max(m(p.clear_north_mm[turn]))),
                ("west", x - reach(12), z),
            ];
            let off = ends.iter().filter(|e| !rock.on(e.1, e.2));
            bad.extend(off.map(|e| format!("{}: {put:.2?} over the {} border", rock.name, e.0)));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Every piece draws at every level: something else than the bare ground where it stands.
#[test]
fn the_files_load_and_draw_something() {
    let mut s = Stage::any(&m2(), 480, 270);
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

/// The median times of the frame, shadow, scene and occlusion passes with `puts` in view.
fn times(s: &mut Stage, tag: &mut u64) -> [f64; 4] {
    let first = *tag + 10;
    let mut ms = Vec::new();
    while ms.len() < 60 && *tag < first + 600 {
        s.r.set_gpu_frame_tag(*tag);
        *tag += 1;
        s.r.render().unwrap();
        let wait = sf_render::wgpu::PollType::wait_indefinitely();
        s.r.gpu().device.poll(wait).unwrap();
        let got = s.r.take_gpu_pass_times().into_iter();
        ms.extend(got.filter(|t| t.0 >= first).map(|t| t.1));
    }
    let pass: [fn(&sf_render::PassTimes) -> f64; 4] =
        [|t| t.frame_ms, |t| t.shadow_ms, |t| t.scene_ms, |t| t.ao_ms];
    pass.map(|p| median(ms.iter().map(p).collect()))
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

/// What two dressed rocks of 4 x 6 cells in view cost the GPU, by turns with none: as they are, without their image, and
/// without the sun shadow; with the pixels they cover. A measurement, not a test that can fail; needs an adapter with
/// timestamp queries.
#[test]
#[ignore = "measures the GPU; run alone with --ignored --nocapture"]
fn gpu_time_of_two_rocks() {
    let without = props();
    let rock = Placer::new(&BENCH).place();
    let mut with = without.clone();
    for east in [165.0, 187.0] {
        with.extend(rock.iter().map(|p| (p.0, p.1 + east, p.2 + 168.0, p.3)));
    }
    for (name, flat, shadow) in [
        ("as shipped", false, true),
        ("no image", true, true),
        ("no sun shadow", false, false),
    ] {
        let options = GpuOptions::test_hardware();
        let Some(mut s) = Stage::on(m2(), 1920, 1080, &options, flat) else {
            println!("no hardware adapter: no GPU time measured");
            return;
        };
        if !s.r.enable_gpu_timing() {
            println!("the adapter has no timestamp queries: no GPU time measured");
            return;
        }
        s.light("clear_day");
        if !shadow {
            s.r.set_sun_shadow(None);
        }
        let mut tag = 0;
        for zoom in [0.30, 0.60] {
            let mut shots = Vec::new();
            for puts in [&without, &with] {
                s.set(puts, (184.0, 180.0), zoom, 0.0);
                shots.push(s.shot());
            }
            let pairs = shots[0].pixels.chunks(4).zip(shots[1].pixels.chunks(4));
            let covered = pairs.filter(|(a, b)| a != b).count() as f64;
            let mut rounds = [(); 4].map(|()| [Vec::new(), Vec::new()]);
            for _ in 0..9 {
                for (k, puts) in [&without, &with].into_iter().enumerate() {
                    s.set(puts, (184.0, 180.0), zoom, 0.0);
                    for (r, ms) in rounds.iter_mut().zip(times(&mut s, &mut tag)) {
                        r[k].push(ms);
                    }
                }
            }
            println!(
                "{name}, zoom {zoom}: {} pieces, {covered} pixels",
                rock.len() * 2
            );
            for (pass, r) in ["frame", "shadow", "scene", "ao"].iter().zip(rounds) {
                let [a, b] = r.map(median);
                let each = (b - a) / covered * 100_000.0;
                println!("  {pass}: {a:.3} -> {b:.3} ms, {each:+.3} ms per 100,000 pixels");
            }
        }
    }
}

/// A rock area: its north-west cell and its cells, a row to a string.
struct Rock {
    name: &'static str,
    at: (u32, u32),
    cells: &'static [&'static str],
}

/// The smallest area, an outline with bays and noses, and a big one, on open grass.
const ROCKS: [Rock; 3] = [
    Rock {
        name: "2x2",
        at: (14, 38),
        cells: &["##", "##"],
    },
    Rock {
        name: "6x5",
        at: (24, 38),
        cells: &["..##..", ".####.", "######", "#####.", "..###."],
    },
    Rock {
        name: "8x8",
        at: (38, 36),
        cells: &["########"; 8],
    },
];

impl Rock {
    /// Whether a point (metres from the corner of the area) lies on rock.
    fn on(&self, x: f32, z: f32) -> bool {
        let cell = |v: f32| (v / METRES_PER_CELL).floor();
        let (x, z) = (cell(x), cell(z));
        x >= 0.0 && z >= 0.0 && self.rock(x as usize, z as usize)
    }

    fn rock(&self, x: usize, z: usize) -> bool {
        self.cells
            .get(z)
            .is_some_and(|r| r.as_bytes().get(x) == Some(&b'#'))
    }

    fn open(&self, x: usize, z: usize, side: usize) -> bool {
        let (dx, dz) = [(0, 1), (1, 0), (0, -1), (-1, 0)][side / 4];
        let (x, z) = (x as i32 + dx, z as i32 + dz);
        x < 0 || z < 0 || !self.rock(x as usize, z as usize)
    }
}

/// The joining rules of the kit (module comment of `tools/sf_model_gen/src/v6/outcrop/mod.rs`) as a plain greedy cover, for
/// the pictures. It follows a part of them (`docs/rules/ground_dress.md` says which). Directions are sixteenths counted from
/// south over east.
struct Placer<'a> {
    kit: Kit,
    rock: &'a Rock,
    puts: Vec<Put>,
    /// The points of the rock (every half metre) that no piece covers yet.
    bare: Vec<(f32, f32)>,
}

fn way(k: usize) -> (f32, f32) {
    (k as f32 / 16.0 * std::f32::consts::TAU).sin_cos()
}

impl Placer<'_> {
    fn new(rock: &Rock) -> Placer<'_> {
        let text = std::fs::read_to_string(assets().join("config/outcrop_kit.ron")).unwrap();
        let points = (0..64).flat_map(|z| (0..64).map(move |x| (x, z)));
        Placer {
            kit: ron::from_str(&text).unwrap(),
            rock,
            puts: Vec::new(),
            bare: points
                .map(|(x, z)| (x as f32 * 0.5 + 0.25, z as f32 * 0.5 + 0.25))
                .filter(|p| rock.on(p.0, p.1))
                .collect(),
        }
    }

    fn piece(&self, shape: usize) -> &Piece {
        let file = format!("set_v6/{}.glb", KIT[shape]);
        self.kit.pieces.iter().find(|p| p.file == file).unwrap()
    }

    /// Whether a piece keeps to the rock and `clear_north_mm` from its north border.
    fn fits(&self, (shape, x, z, f): Put) -> bool {
        let p = self.piece(shape);
        let turn = usize::from(f / 16);
        let inside = |k: usize| {
            let far = p.south_mm[(turn + k) % 16] as f32 / 1000.0;
            self.rock.on(x + way(k).0 * far, z + way(k).1 * far)
        };
        let north = z - p.clear_north_mm[turn] as f32 / 1000.0;
        (0..16).all(inside) && [-1.5, 0.0, 1.5].iter().all(|d| self.rock.on(x + d, north))
    }

    /// Whether a piece covers a point: within the box its reaches make, the loose rim left out.
    fn covers(&self, (shape, x, z, f): Put, at: (f32, f32)) -> bool {
        let p = self.piece(shape);
        (0..16).all(|k| {
            let far = p.south_mm[(usize::from(f / 16) + k) % 16] as f32 / 1000.0;
            (at.0 - x) * way(k).0 + (at.1 - z) * way(k).1 <= far * 0.8
        })
    }

    /// The direction in which the rock ends first.
    fn outward(&self, x: f32, z: f32) -> usize {
        let far = |k: &usize| {
            (1..80).find(|i| {
                let d = *i as f32 * 0.5;
                !self.rock.on(x + way(*k).0 * d, z + way(*k).1 * d)
            })
        };
        (0..16).min_by_key(far).unwrap()
    }

    /// Keep putting down the piece that covers most bare rock, until the best covers less than `least` square metres.
    fn cover(&mut self, shapes: &[(usize, f32)], least: f32) {
        loop {
            let mut best: Option<(f32, Put)> = None;
            for i in 0..32 * 32 {
                let (x, z) = ((i % 32) as f32 + 0.5, (i / 32) as f32 + 0.5);
                if !self.rock.on(x, z) {
                    continue;
                }
                let out = self.outward(x, z) as i32;
                for (n, &(shape, weight)) in shapes.iter().enumerate() {
                    let turn = if shape == CAP {
                        i * 11 / 3 % 16
                    } else {
                        (16 - out + (i * 7 + n as i32) % 3 - 1).rem_euclid(16)
                    };
                    let put = (shape, x, z, turn as u8 * 16);
                    let again =
                        |p: &Put| p.0 == shape && p.3 == put.3 && (p.1 - x).hypot(p.2 - z) < 8.0;
                    if !self.fits(put) || self.puts.iter().any(again) {
                        continue;
                    }
                    let new = self.bare.iter().filter(|p| self.covers(put, **p)).count();
                    let gain = new as f32 * 0.25;
                    if gain >= least && best.is_none_or(|b| gain * weight > b.0) {
                        best = Some((gain * weight, put));
                    }
                }
            }
            let Some((_, put)) = best else { return };
            let bare = std::mem::take(&mut self.bare);
            self.bare = bare.into_iter().filter(|p| !self.covers(put, *p)).collect();
            self.puts.push(put);
        }
    }

    fn place(mut self) -> Vec<Put> {
        let (w, d) = (self.rock.cells[0].len(), self.rock.cells.len());
        // The broad cap of the middle, then the border and what is left of the middle.
        self.cover(&[(CAP, 1.0)], 22.0);
        self.cover(&[(B, 1.0), (A, 1.0)], 7.0);
        self.cover(&[(CORNER, 1.2), (B, 1.0), (A, 1.0)], 2.0);
        // A knoll here and there where the rock is broad.
        let mut knolls: Vec<Put> = Vec::new();
        for i in (0..32 * 32).map(|i| (i * 397 + 211) % 1024) {
            let (x, z) = ((i % 32) as f32 + 0.5, (i / 32) as f32 + 0.5);
            let put = (KNOLL, x, z, ((i * 5) % 16) as u8 * 16);
            let broad = (0..16).all(|k| self.rock.on(x + way(k).0 * 6.0, z + way(k).1 * 6.0));
            let far = knolls.iter().all(|p| (p.1 - x).hypot(p.2 - z) > 11.0);
            if broad && far && self.fits(put) {
                knolls.push(put);
            }
        }
        self.puts.extend(knolls);
        // The foot.
        let m = METRES_PER_CELL;
        for (x, z) in (0..d).flat_map(|z| (0..w).map(move |x| (x, z))) {
            for side in [0, 4, 8, 12] {
                if self.rock.rock(x, z) && self.rock.open(x, z, side) {
                    let (s, c) = way(side);
                    let out = 2.0 - ((x * 3 + z * 5) % 4) as f32 * 0.35;
                    let at = (
                        (x as f32 + 0.5) * m + s * out,
                        (z as f32 + 0.5) * m + c * out,
                    );
                    let turn = (16 - side as i32 + (x + z) as i32 % 3 - 1).rem_euclid(16);
                    self.puts.push((SCREE, at.0, at.1, turn as u8 * 16));
                }
            }
        }
        self.puts
    }
}

/// m2 with grass where the bench of rocks is, and the rock of [`ROCKS`] in it.
fn map_with_rocks() -> Map {
    let map = m2();
    let types = sf_data::terrain::TerrainTypes::embedded();
    let layer = map.terrain().unwrap();
    let (w, h) = (layer.width(), layer.height());
    let mut ids = layer.ids().to_vec();
    let grass = layer.get(41, 45).unwrap();
    let stone = layer.get(45, 22).unwrap();
    for z in 32..50 {
        for x in 8..50 {
            ids[(z * w + x) as usize] = grass;
        }
    }
    for r in &ROCKS {
        for z in 0..8 {
            for x in (0..8).filter(|&x| r.rock(x as usize, z as usize)) {
                ids[((r.at.1 + z) * w + r.at.0 + x) as usize] = stone;
            }
        }
    }
    let layer = sf_data::terrain::TerrainLayer::new(w, h, ids).unwrap();
    map.with_terrain(layer, &types).unwrap()
}

/// What the placer makes of three outlines (pictures only, nothing is asserted): `<area>_<light>_<zoom>.png`, a tank
/// and a man beside each.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn rocks_of_other_outlines() {
    let dir = out_dir();
    let mut s = Stage::any(&map_with_rocks(), 1920, 1080);
    for rock in &ROCKS {
        let (w, d) = (
            rock.cells[0].len() as f32 * 4.0,
            rock.cells.len() as f32 * 4.0,
        );
        let corner = (rock.at.0 as f32 * 4.0, rock.at.1 as f32 * 4.0);
        let mut puts = Placer::new(rock).place();
        println!("{}: {} pieces", rock.name, puts.len());
        puts.extend([(TANK, -5.0, d - 3.0, 40), (MAN, w * 0.5, d + 2.2, 64)]);
        for p in &mut puts {
            (p.1, p.2) = (p.1 + corner.0, p.2 + corner.1);
        }
        let mid = (f64::from(corner.0 + w / 2.0), f64::from(corner.1 + d / 2.0));
        for light in ["clear_day", "low_dusk"] {
            s.light(light);
            for zoom in [0.12, 0.30] {
                let south = if zoom < 0.2 && d > 20.0 { 7.0 } else { 1.0 };
                s.set(&puts, (mid.0, mid.1 + south), zoom, 0.0);
                let name = format!("{}_{light}_{:03}.png", rock.name, (zoom * 100.0) as u32);
                sf_render::image::write_png(&dir.join(name), &s.shot()).unwrap();
            }
        }
    }
}
