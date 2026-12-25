//! Pictures of the bridge kit of art set v6 (WP11.19b): a turntable of the nine parts over a flat map, and the kit along
//! the bridge of `assets/maps/bridge` (as it is, and turned to run north to south), drawn by the engine's renderer offscreen. Ignored unless asked, because it only writes pictures:
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test gpu bridge_kit_pictures -- --ignored`
//!
//! The parts are drawn as instances of a model set (the same files the game loads), one instance per part.
//!
//! `the_nine_files_load_and_draw_something` is an ordinary test (small picture, no file written). The three picture tests
//! below are `#[ignore]`d on purpose: they only write PNGs for a person to look at (a 1920 x 1080 sheet per part and the
//! stretches at three zooms), assert nothing about pixels, and take long on a software adapter. Run them one at a time
//! (two renderers at once hang) with `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test gpu bridge_kit_pictures -- --ignored --test-threads 1`.

use std::path::PathBuf;

use sf_data::grade_look::GradeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_data::terrain_weights::WeightMask;
use sf_math::render_bridge::{METRES_PER_CELL, metres_to_cells};
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::glam::{Mat4, Vec3};
use sf_render::glb::{self, AxisConvention};
use sf_render::image::Rgba8;
use sf_render::scene::Lighting;
use sf_render::terrain_look::TerrainLooks;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::{
    Camera, CameraConfig, Frustum, GpuOptions, Instancer, Motion, Renderer, Style, UnitId,
};

const STEMS: [&str; 9] = [
    "neutral_bridge_side",
    "neutral_bridge_side_gap",
    "neutral_bridge_side_patched",
    "neutral_bridge_side_slack",
    "neutral_bridge_side_corner_outer",
    "neutral_bridge_side_corner_inner",
    "neutral_bridge_float_end",
    "neutral_bridge_ramp_cheek",
    "neutral_bridge_side_end",
];

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn flat_map() -> Map {
    let map = Map::load(&assets().join("maps/bridge")).expect("bridge map");
    // Flat at the height of the ground under the middle of the pictures (a dry spot of the shipped map).
    let h = map.heights()[32 * (map.width() as usize + 1) + 32];
    Map::from_parts(
        map.width(),
        map.height(),
        map.height_scale(),
        map.materials().to_vec(),
        vec![h; map.heights().len()],
        vec![4; map.cells().len()],
    )
    .expect("flat copy")
}

/// One part to draw: index into `STEMS`, place in metres (x east, z south), facing in 1/256 turns.
type Put = (usize, f32, f32, u8);

struct Shot {
    r: Renderer,
    inst: Instancer,
    map: Map,
    w: u32,
    h: u32,
    /// The deck top (where the parts stand) over the ground, in metres.
    lift_m: f32,
}

impl Shot {
    fn new(w: u32, h: u32, lift_m: f32) -> Shot {
        let map = flat_map();
        let models: Vec<_> = STEMS
            .iter()
            .map(|s| {
                glb::load_glb_file(
                    &assets().join(format!("set_v6/{s}.glb")),
                    &AxisConvention::ENGINE,
                )
                .unwrap()
            })
            .collect();
        let set = glb::model_set(&models, &[60.0, 30.0]).unwrap();
        let preset = LightLook::embedded().preset("day").unwrap().clone();
        let mut r = Renderer::headless(w, h, &GpuOptions::software())
            .or_else(|_| Renderer::headless(w, h, &GpuOptions::test_hardware()))
            .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
        r.set_scene(&[]);
        r.set_terrain(&map);
        r.set_lighting(Lighting::from_params(&preset.light));
        r.set_grade(*GradeLook::embedded().preset(&preset.grade).unwrap());
        let mut inst = Instancer::new(Style::embedded(), (map.width() as f32, map.height() as f32));
        inst.set_models(set);
        Shot {
            r,
            inst,
            map,
            w,
            h,
            lift_m,
        }
    }

    /// Draw `puts` with the camera on `focus` (metres) at `zoom`; `near` is the closest eye distance.
    fn draw(&mut self, puts: &[Put], focus: (f32, f32), zoom: f64, near: f64) -> Rgba8 {
        let motions: Vec<Motion> = puts
            .iter()
            .enumerate()
            .map(|(i, &(shape, x, z, f))| {
                let p = Vec2::new(metres_to_cells(x), metres_to_cells(z));
                Motion::from_fixed(shape as u8, 0, p, p, Facing::new(f), Facing::new(f))
                    .with_structure(true)
                    .with_id(UnitId::from_parts(i as u32 + 1, 0))
            })
            .collect();
        self.inst.update_tick(motions);
        let cfg = CameraConfig {
            map_size: DVec2::new(
                f64::from(self.map.width()) * f64::from(METRES_PER_CELL),
                f64::from(self.map.height()) * f64::from(METRES_PER_CELL),
            ),
            far_margin: 0.25,
            min_distance: near,
            ..CameraConfig::default()
        };
        let mut cam = Camera::new(cfg, self.w, self.h);
        cam.set_zoom(zoom);
        // The parts stand `lift_m` over the ground the camera looks at, which moves them up the picture.
        cam.set_focus(DVec2::new(
            f64::from(focus.0),
            f64::from(focus.1 - self.lift_m),
        ));
        self.r.set_view_proj(cam.view_proj());
        let map = &self.map;
        let lift = self.lift_m;
        self.inst
            .build(&Frustum::from_view_proj(cam.view_proj()), 0.0, |x, z| {
                map.height_at(x, z) + lift
            });
        self.r.upload_units(&self.inst);
        self.r.render_to_image().expect("render")
    }
}

fn blit(dst: &mut Rgba8, src: &Rgba8, ox: u32, oy: u32) {
    for y in 0..src.height {
        let d = ((oy + y) * dst.width + ox) as usize * 4;
        let s = (y * src.width) as usize * 4;
        let n = src.width as usize * 4;
        dst.pixels[d..d + n].copy_from_slice(&src.pixels[s..s + n]);
    }
}

fn out_dir() -> PathBuf {
    let dir = PathBuf::from(
        std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS to the output folder"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The parts of less than half a metre, which the camera goes closer to.
fn is_small(stem: &str) -> bool {
    stem.contains("corner") || stem == "neutral_bridge_side_end"
}

/// Where the pictures are taken: cell 32, 32 of the map, in metres.
fn mid() -> f32 {
    32.0 * METRES_PER_CELL
}

/// Every one of the nine committed files loads through the engine's loader and puts pixels on the screen: a part drawn
/// alone differs from the same view without it in at least 300 pixels of a 480 x 270 picture.
#[test]
fn the_nine_files_load_and_draw_something() {
    let mut s = Shot::new(480, 270, 1.4);
    for (i, stem) in STEMS.iter().enumerate() {
        let lz = match *stem {
            "neutral_bridge_float_end" => 1.25,
            "neutral_bridge_ramp_cheek" => 0.8,
            s if s.contains("corner") => 0.2,
            _ => 0.1,
        };
        let near = if is_small(stem) { 4.5 } else { 6.0 };
        let focus = (mid(), mid() + lz);
        let empty = s.draw(&[], focus, 0.0, near);
        let img = s.draw(&[(i, mid(), mid(), 0)], focus, 0.0, near);
        let differs = img
            .pixels
            .chunks(4)
            .zip(empty.pixels.chunks(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(differs >= 300, "{stem}: only {differs} pixels differ");
    }
}

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn turntable_of_the_nine_parts() {
    let dir = out_dir();
    // The deck top 1.4 m over the ground, so the fascia and the float show whole (the deck top is y = 0).
    let mut s = Shot::new(960, 540, 1.4);
    for (i, stem) in STEMS.iter().enumerate() {
        let mut sheet = Rgba8::new(1920, 1080, vec![0; 1920 * 1080 * 4]);
        for (k, f) in [0u8, 64, 128, 192].into_iter().enumerate() {
            // Where the middle of the part is, in its own x and z, so it stays in the picture while it turns.
            let (lx, lz) = match *stem {
                "neutral_bridge_float_end" => (0.0, 1.25),
                "neutral_bridge_ramp_cheek" => (0.0, 0.8),
                s if s.contains("corner") => (0.2, 0.2),
                _ => (0.0, 0.1),
            };
            let t = f64::from(f) / 256.0 * std::f64::consts::TAU;
            let (c, sn) = (t.cos() as f32, t.sin() as f32);
            let focus = (mid() + lx * c - lz * sn, mid() + lx * sn + lz * c);
            let near = if is_small(stem) { 4.5 } else { 6.0 };
            let img = s.draw(&[(i, mid(), mid(), f)], focus, 0.0, near);
            blit(&mut sheet, &img, (k as u32 % 2) * 960, (k as u32 / 2) * 540);
        }
        sf_render::image::write_png(&dir.join(format!("turn_{stem}.png")), &sheet).unwrap();
    }
}

/// How far the water lies under the deck, metres.
const DROP_M: f32 = 0.6;

/// The shipped bridge map with every vertex at `height_m` and a road on both banks.
fn level_map(height_m: f32) -> Map {
    let map = Map::load(&assets().join("maps/bridge")).expect("bridge map");
    let types = map.terrain().expect("terrain");
    let road = TerrainTypes::embedded().id_of("road").unwrap();
    let mut ids = types.ids().to_vec();
    for z in 31..34 {
        for x in (30..44).chain(50..64) {
            ids[(z * types.width() + x) as usize] = road;
        }
    }
    let types = TerrainLayer::new(types.width(), types.height(), ids).unwrap();
    let h = (height_m / map.height_scale() * 65535.0).round() as u16;
    Map::from_parts(
        map.width(),
        map.height(),
        map.height_scale(),
        map.materials().to_vec(),
        vec![h; map.heights().len()],
        map.cells().to_vec(),
    )
    .expect("flat copy")
    .with_terrain(types, &TerrainTypes::embedded())
    .expect("terrain")
}

fn renderer(map: &Map, w: u32, h: u32) -> Renderer {
    let mut r = Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|_| Renderer::headless(w, h, &GpuOptions::test_hardware()))
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    let preset = LightLook::embedded().preset("day").unwrap().clone();
    r.set_scene(&[]);
    let (mw, mh) = (map.width(), map.height());
    r.set_terrain_splat_weights(Some(WeightMask::from_raw(
        mw,
        mh,
        vec![0; (mw * mh * 4) as usize],
    )));
    r.set_terrain_splat(Some(
        SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).expect("the splat tiles"),
    ));
    // Water in the brown-green of the goal, which is another package's work: the picture is about the kit.
    let look = std::fs::read_to_string(assets().join("config/terrain_look.ron")).unwrap();
    let (teal, brown) = ("color: (48, 92, 90)", "color: (62, 64, 44)");
    assert_eq!(look.matches(teal).count(), 1);
    r.set_terrain_looks(Some(
        TerrainLooks::from_ron(&look.replace(teal, brown)).unwrap(),
    ));
    r.set_terrain(map);
    r.set_lighting(Lighting::from_params(&preset.light));
    r.set_grade(*GradeLook::embedded().preset(&preset.grade).unwrap());
    r
}

/// The same map with east-west and north-south exchanged, so its bridge runs north to south: cells x 31 to 33, z 44 to 49.
fn turned(map: &Map) -> Map {
    let swap = |w: u32, h: u32, v: &[u8]| -> Vec<u8> {
        (0..w)
            .flat_map(|x| (0..h).map(move |z| (z * w + x) as usize))
            .map(|i| v[i])
            .collect()
    };
    let t = map.terrain().expect("terrain");
    let types = TerrainLayer::new(
        t.height(),
        t.width(),
        swap(t.width(), t.height(), t.ids()),
    )
    .unwrap();
    Map::from_parts(
        map.height(),
        map.width(),
        map.height_scale(),
        map.materials().to_vec(),
        // Level, so every vertex has the height of the first.
        vec![map.heights()[0]; map.heights().len()],
        swap(map.width(), map.height(), map.cells()),
    )
    .expect("turned copy")
    .with_terrain(types, &TerrainTypes::embedded())
    .expect("terrain")
}

/// The index behind `STEMS` of the vehicle that shows the height of the bank.
const TANK: usize = STEMS.len();

/// A picture: name, zoom, the closest eye distance (0 for the game's own), what the camera looks at (metres).
type View = (&'static str, f64, f64, (f64, f64));

/// The kit along the real bridge (cells x 44 to 49, z 31 to 33).
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn an_assembled_stretch() {
    let (west, east, north, south) = (176.0f32, 200.0, 124.0, 136.0);
    // Indices into STEMS: 0 side, 1 gap, 2 patched, 3 slack, 6 float, 7 cheek, 8 end post.
    let mut puts: Vec<Put> = Vec::new();
    for (i, look) in [0, 1, 0, 2, 3, 0].into_iter().enumerate() {
        let x = west + 2.0 + 4.0 * i as f32;
        puts.push((look, x, south, 0));
        puts.push(([2, 0, 3, 0, 1, 0][i], x, north, 128));
        if i % 2 == 1 {
            puts.push((6, x, south, 0));
            puts.push((6, x, north, 128));
        }
    }
    for i in 0..3 {
        let z = north + 2.0 + 4.0 * i as f32;
        puts.push((7, east, z, 192));
        puts.push((7, west, z, 64));
    }
    for x in [west, east] {
        puts.push((8, x, south, 0));
        puts.push((8, x, north, 128));
    }
    let views = [
        ("stretch_close", 0.0, 11.0, (190.0, 135.6)),
        ("stretch_bank", 0.0, 11.0, (199.0, 133.0)),
        ("stretch_zoom012", 0.12, 0.0, (188.0, 132.0)),
        ("stretch_zoom030", 0.30, 0.0, (188.0, 132.0)),
    ];
    put_together(&puts, &views, false);
}

/// The kit along the same bridge turned to run north to south, its south end (z = 200) toward the camera, with a heavy
/// tank standing at y = 0 on the bank, half on the sill and the mud, to show how far they reach up its tracks.
#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_south_end_of_a_north_south_bridge() {
    let (west, east, north, south) = (124.0f32, 136.0, 176.0, 200.0);
    let mut puts: Vec<Put> = Vec::new();
    for (i, look) in [0, 2, 0, 3, 1, 0].into_iter().enumerate() {
        let z = north + 2.0 + 4.0 * i as f32;
        puts.push((look, east, z, 192));
        puts.push(([1, 0, 3, 0, 2, 0][i], west, z, 64));
        if i % 2 == 1 {
            puts.push((6, east, z, 192));
            puts.push((6, west, z, 64));
        }
    }
    for i in 0..3 {
        let x = west + 2.0 + 4.0 * i as f32;
        puts.push((7, x, south, 0));
        puts.push((7, x, north, 128));
    }
    for z in [north, south] {
        puts.push((8, east, z, 192));
        puts.push((8, west, z, 64));
    }
    puts.push((TANK, 130.0, 202.5, 192));
    let views = [
        ("south_end_zoom012", 0.12, 0.0, (130.0, 197.0)),
        ("south_end_zoom030", 0.30, 0.0, (130.0, 197.0)),
        ("south_end_post", 0.0, 6.0, (135.5, 199.8)),
        ("south_end_bank", 0.0, 9.0, (130.0, 201.0)),
    ];
    put_together(&puts, &views, true);
}

/// Draw `puts` along the bridge with the water 0.6 m under the deck, one picture per view. The engine draws deck and
/// water at one height today, so a picture is put together from two: the whole map at the height of the deck, and at the
/// height of the water; a pixel whose line of sight meets the height of the deck over a dry cell or the deck is taken from
/// the first, any other from the second. The kit stands at the same place in both.
fn put_together(puts: &[Put], shots: &[View; 4], north_south: bool) {
    let dir = out_dir();
    const W: u32 = 1920;
    const H: u32 = 1080;
    const HIGH_M: f32 = 2.0;
    let map_at = |height_m: f32| {
        let map = level_map(height_m);
        if north_south { turned(&map) } else { map }
    };
    let models: Vec<_> = STEMS
        .iter()
        .copied()
        .chain(["meridian_heavy_tank"])
        .map(|s| {
            glb::load_glb_file(
                &assets().join(format!("set_v6/{s}.glb")),
                &AxisConvention::ENGINE,
            )
            .unwrap()
        })
        .collect();
    let set = glb::model_set(&models, &[60.0, 30.0]).unwrap();
    let types = map_at(HIGH_M).terrain().unwrap().clone();
    let water = TerrainTypes::embedded().id_of("water").unwrap();
    let motions: Vec<Motion> = puts
        .iter()
        .enumerate()
        .map(|(i, &(shape, x, z, f))| {
            let p = Vec2::new(metres_to_cells(x), metres_to_cells(z));
            Motion::from_fixed(shape as u8, 0, p, p, Facing::new(f), Facing::new(f))
                .with_structure(true)
                .with_id(UnitId::from_parts(i as u32 + 1, 0))
        })
        .collect();
    let vps = (*shots).map(|(_, zoom, near, focus)| {
        let defaults = CameraConfig::default();
        let cfg = CameraConfig {
            map_size: if north_south {
                DVec2::new(256.0, 384.0)
            } else {
                DVec2::new(384.0, 256.0)
            },
            far_margin: 0.25,
            min_distance: if near > 0.0 {
                near
            } else {
                defaults.min_distance
            },
            ..defaults
        };
        let mut cam = Camera::new(cfg, W, H);
        cam.set_zoom(zoom);
        cam.set_focus(DVec2::new(focus.0, focus.1));
        // The camera looks at height 0: lift it with the deck.
        cam.view_proj() * Mat4::from_translation(Vec3::new(0.0, -HIGH_M, 0.0))
    });
    // One renderer at a time.
    let layers: Vec<Vec<Rgba8>> = [HIGH_M, HIGH_M - DROP_M]
        .into_iter()
        .map(|ground| {
            let map = map_at(ground);
            let mut r = renderer(&map, W, H);
            let mut inst =
                Instancer::new(Style::embedded(), (map.width() as f32, map.height() as f32));
            inst.set_models(set.clone());
            inst.update_tick(motions.clone());
            vps.iter()
                .map(|vp| {
                    r.set_view_proj(*vp);
                    inst.build(&Frustum::from_view_proj(*vp), 0.0, |_, _| HIGH_M);
                    r.upload_units(&inst);
                    r.render_to_image().expect("render")
                })
                .collect()
        })
        .collect();
    for (k, &(name, zoom, ..)) in shots.iter().enumerate() {
        let (vp, img) = (vps[k], [&layers[0][k], &layers[1][k]]);
        let back = vp.inverse();
        let mut out = img[1].clone();
        for i in 0..(W * H) as usize {
            let (px, py) = ((i as u32 % W) as f32 + 0.5, (i as u32 / W) as f32 + 0.5);
            let at = |depth: f32| {
                back.project_point3(Vec3::new(
                    px / W as f32 * 2.0 - 1.0,
                    1.0 - py / H as f32 * 2.0,
                    depth,
                ))
            };
            let (a, b) = (at(0.2), at(0.8));
            let p = a + (b - a) * ((HIGH_M - a.y) / (b.y - a.y));
            let (cx, cz) = ((p.x / 4.0).floor(), (p.z / 4.0).floor());
            let dry = cx < 0.0
                || cz < 0.0
                || cx >= types.width() as f32
                || cz >= types.height() as f32
                || types.get(cx as u32, cz as u32) != Some(water);
            if dry {
                out.pixels[i * 4..i * 4 + 4].copy_from_slice(&img[0].pixels[i * 4..i * 4 + 4]);
            }
        }
        sf_render::image::write_png(&dir.join(format!("{name}.png")), &out).unwrap();
        if zoom > 0.2 {
            // The kit alone, at twice its size.
            let (cw, ch) = (W / 2, H / 2);
            let mut big = Rgba8::new(W, H, vec![0; (W * H * 4) as usize]);
            for i in 0..(W * H) as usize {
                let (x, y) = (i as u32 % W / 2 + cw / 2, i as u32 / W / 2 + ch / 2);
                let j = (y * W + x) as usize * 4;
                big.pixels[i * 4..i * 4 + 4].copy_from_slice(&out.pixels[j..j + 4]);
            }
            sf_render::image::write_png(&dir.join(format!("{name}_2x.png")), &big).unwrap();
        }
    }
}
