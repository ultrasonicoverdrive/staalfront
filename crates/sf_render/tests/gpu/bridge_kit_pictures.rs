//! Pictures of the bridge kit of art set v6 (WP11.19b): a turntable of the eight parts and one assembled stretch,
//! drawn by the engine's renderer offscreen over a flat map. Ignored unless asked, because it only writes pictures:
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test gpu bridge_kit_pictures -- --ignored`
//!
//! The parts are drawn as instances of a model set (the same files the game loads), one instance per part.

use std::path::PathBuf;

use sf_data::grade_look::GradeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_math::render_bridge::{METRES_PER_CELL, metres_to_cells};
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::glb::{self, AxisConvention};
use sf_render::image::Rgba8;
use sf_render::scene::Lighting;
use sf_render::{
    Camera, CameraConfig, Frustum, GpuOptions, Instancer, Motion, Renderer, Style, UnitId,
};

const STEMS: [&str; 8] = [
    "neutral_bridge_side",
    "neutral_bridge_side_gap",
    "neutral_bridge_side_patched",
    "neutral_bridge_side_slack",
    "neutral_bridge_side_corner_outer",
    "neutral_bridge_side_corner_inner",
    "neutral_bridge_float_end",
    "neutral_bridge_ramp_cheek",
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

/// Where the pictures are taken: cell 32, 32 of the map, in metres.
fn mid() -> f32 {
    32.0 * METRES_PER_CELL
}

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn turntable_of_the_eight_parts() {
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
            let near = if stem.contains("corner") { 4.5 } else { 6.0 };
            let img = s.draw(&[(i, mid(), mid(), f)], focus, 0.0, near);
            blit(&mut sheet, &img, (k as u32 % 2) * 960, (k as u32 / 2) * 540);
        }
        sf_render::image::write_png(&dir.join(format!("turn_{stem}.png")), &sheet).unwrap();
    }
}

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn an_assembled_stretch() {
    let dir = out_dir();
    let (cx, cz) = (mid(), mid());
    let at = |i: usize, x: f32, z: f32, f: u8| -> Put { (i, cx + x, cz + z, f) };
    // Indices into STEMS: 0 side, 1 gap, 2 patched, 3 slack, 4 outer corner, 5 inner corner, 6 float, 7 cheek.
    let puts: Vec<Put> = vec![
        // The south edge, water to the south (+z of the part points south: facing 0).
        at(1, -4.0, 0.0, 0),
        at(0, 0.0, 0.0, 0),
        at(2, 4.0, 0.0, 0),
        at(6, -4.0, 0.0, 0),
        at(6, 4.0, 0.0, 0),
        // Outer corner at the east end, then the east edge going north, water to the east.
        at(4, 6.0, 0.0, 0),
        at(3, 6.0, -2.0, 192),
        at(0, 6.0, -6.0, 192),
        // The bank at the end of that edge: the cheek, +z onto the bank (north).
        at(7, 6.0, -10.0, 128),
        // Inner corner to the west: an edge A (outward south) and an edge B going south (outward west).
        at(0, -8.0, 0.0, 0),
        at(5, -6.0, 0.0, 0),
        at(0, -6.0, 2.0, 64),
        at(7, -6.0, 4.0, 0),
    ];
    for (drop, tag) in [(0.0, "bank"), (1.4, "water")] {
        let mut s = Shot::new(1920, 1080, drop);
        for (zoom, name) in [(0.0, "close"), (0.30, "zoom030"), (0.12, "zoom012")] {
            let near = if zoom > 0.0 {
                CameraConfig::default().min_distance
            } else {
                12.0
            };
            let img = s.draw(&puts, (cx + 0.0, cz - 2.0), zoom, near);
            sf_render::image::write_png(&dir.join(format!("stretch_{tag}_{name}.png")), &img)
                .unwrap();
        }
    }
}
