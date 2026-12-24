//! Pictures of the debug gizmo lines (WP1.18, `docs/rules/debug_gizmos.md`), on the software adapter
//! (no `SF_TEST_GPU`): `debug_gizmos::fill` is not reached by `--shots` (gizmos are off there), so this
//! ignored writer calls it directly and saves JPEGs to `docs/screenshots/wp1.18/` with
//! `cargo test -p sf_game --test gpu -- gizmo_pictures --ignored`.
//!
//! No external image crate is a workspace dependency (`Cargo.toml`/`Cargo.lock` are out of scope for
//! this package), so [`write_jpg`] is a small baseline encoder: 4:4:4 (no chroma subsampling), the
//! standard Annex K quantisation and Huffman tables, one scan.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sf_data::light_look::LightLook;
use sf_data::map::{Map, generate::generate_cells};
use sf_data::units::UnitDefs;
use sf_game::debug_gizmos::{self, GizmoToggles};
use sf_game::looks::Looks;
use sf_game::playfield::{make_world, with_buildings, with_combat, with_movement};
use sf_game::population::Population;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_game::runner;
use sf_game::sandbox;
use sf_game::sim_snapshot::SimSnapshot;
use sf_render::camera::DVec2;
use sf_render::image::Rgba8;
use sf_render::model::EyeView;
use sf_render::sun_shadow::SunShadow;
use sf_render::{
    Camera, CameraConfig, FrameView, Frustum, GpuOptions, Ground, Instancer, ModelSet, Renderer,
    Style, TerrainGround,
};
use sf_sim::{World, WorldConfig};

const W: u32 = 640;
const H: u32 = 360;
const CELLS: u32 = 64;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn icon_set() -> sf_render::IconAtlas {
    sf_render::IconAtlas::load(&assets().join("icons"))
}

fn renderer(map: &Map) -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(W, H, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_terrain(map);
    r.set_icon_atlas(&icon_set());
    r
}

/// A sandboxed base of each side, stepped a few ticks, as `barrel_pitch_screenshot.rs` builds it.
fn scene() -> (Map, Arc<TerrainGround>, World, Looks, Instancer) {
    let map = generate_cells(CELLS, CELLS, 1);
    let ground = Arc::new(TerrainGround::new(&map));
    let defs = UnitDefs::embedded();
    let config = WorldConfig::new(1).with_map_size(CELLS, CELLS);
    let world = make_world(config, &map)
        .unwrap()
        .with_units(sf_bridge::unit_table(&defs).unwrap())
        .unwrap();
    let mut world = with_combat(with_movement(with_buildings(world, &defs), &defs), &defs);
    sandbox::schedule(&mut world, &defs);
    for _ in 0..3 {
        world.step();
    }
    let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
    let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
    let roster = Roster::build(&defs, &base, &icon_set(), &assets(), &models_ron, true)
        .expect("the roster builds");
    let placeholders = roster.style(&base);
    let pack = roster.pack().expect("the roles use glTF models");
    let style = pack.style_after(&placeholders).unwrap();
    let set = ModelSet::from_style(&placeholders)
        .concat(&pack.set)
        .unwrap();
    let mut instancer = Instancer::new(placeholders, (map.width() as f32, map.height() as f32));
    instancer.set_style_and_models(style, set);
    instancer.set_height_range(ground.min_height() as f32, ground.max_height() as f32);
    let looks = Looks::Roster {
        roster: Box::new(roster),
        crowd: Population::new(None),
    };
    (map, ground, world, looks, instancer)
}

/// One picture: builds the frame at `zoom`, fills the gizmos `toggles` ask for, hands them to the
/// renderer and returns the rendered picture. `haze` turns the haze on; `sun` turns the sun shadow on;
/// `focus` is the camera's focus in metres, the map's centre when `None`.
#[allow(clippy::too_many_arguments)]
fn picture(
    toggles: GizmoToggles,
    zoom: f64,
    haze: bool,
    sun: bool,
    msaa: u32,
    focus: Option<[f32; 2]>,
) -> (Rgba8, sf_render::gizmo::Gizmos) {
    let (map, ground, world, looks, mut instancer) = scene();
    let snap = SimSnapshot::capture(&world);
    let motions: Vec<_> = runner::motions_of(&looks, &snap).collect();

    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, W, H);
    cam.set_ground(ground.clone());
    cam.set_zoom(zoom);
    let focus = focus.unwrap_or([map.width() as f32 * 0.5, map.height() as f32 * 0.5]);
    cam.set_focus(DVec2::new(f64::from(focus[0]), f64::from(focus[1])));
    let vp = cam.view_proj();
    let blend = sf_render::CameraSettings::embedded()
        .zoom
        .blend(cam.zoom() as f32);

    let mut r = renderer(&map);
    if msaa > 1 {
        assert_eq!(r.set_msaa(msaa), msaa, "MSAA {msaa} is supported");
    }
    r.set_view_proj(vp);
    if haze {
        r.set_haze_light(LightLook::embedded().preset("day").unwrap().haze);
        r.set_haze(Some(sf_data::haze_look::HazeLook::test_look()))
            .unwrap();
        r.set_focus_distance(Some(cam.distance() as f32 * 0.6));
    }
    if sun {
        let look = LightLook::embedded();
        r.set_sun_shadow(Some(SunShadow::from_params(
            &look.preset("day").unwrap().shadow,
            &look.shadow_map,
        )));
    }

    let height = |x: f32, z: f32| ground.height(f64::from(x), f64::from(z)) as f32;
    instancer.update_tick(motions);
    let frustum = Frustum::from_view_proj(vp);
    let eye = EyeView::from_view_proj(vp, H as f32);
    instancer.build_frame(&FrameView::new(&frustum, 1.0, eye, blend, 1.0), height);
    r.upload_units(&instancer);
    r.set_effects(&[]);
    // A first frame so the sun fit and the terrain's chunk selection are current.
    r.render_to_image().expect("render");

    let debug_look = sf_data::debug_look::DebugLook::embedded();
    let mut gizmos = sf_render::gizmo::Gizmos::new(debug_look.gizmos.max_lines as usize);
    debug_gizmos::fill(
        &mut gizmos,
        &toggles,
        &debug_look,
        &snap,
        1.0,
        &map,
        vp,
        r.ground_range(),
        instancer.shadow_instances(),
        r.sun_light_frame(),
        &r.terrain_chunk_boxes(),
    );
    r.set_gizmos(&gizmos.lines, debug_look.gizmos.depth_pull);
    let img = r.render_to_image().expect("render");
    (img, gizmos)
}

/// Where a unit with a contact shadow stands, in metres (the sandbox's own units, not structures):
/// `scene()` is deterministic (a fixed seed), so a second build finds the same spot the picture's own
/// `scene()` call will draw. Used to frame `haze_islands.jpg` on units close enough to tell their
/// island outlines apart, rather than the map's centre (which can land between the two bases, on
/// empty ground).
fn first_unit_focus_metres() -> [f32; 2] {
    let (_, _, world, _, _) = scene();
    let snap = SimSnapshot::capture(&world);
    let view = snap
        .views()
        .iter()
        .enumerate()
        .find(|&(i, v)| v.has_stats && !snap.is_structure_at(i))
        .map(|(_, v)| *v)
        .expect("the sandbox has at least one mobile unit");
    sf_math::render_bridge::vec2_cells_to_metres(view.pos)
}

fn save(name: &str, img: &Rgba8) {
    // Pictures are written only when asked for, as the plan says (`SF_SAVE_SHOTS=1`).
    if std::env::var_os("SF_SAVE_SHOTS").is_none() {
        return;
    }
    let dir = assets().join("..").join("docs/screenshots/wp1.18");
    std::fs::create_dir_all(&dir).expect("screenshot directory");
    write_jpg(&dir.join(name), img);
}

#[test]
#[ignore = "writes docs/screenshots/wp1.18/ pictures; run with --ignored on the software adapter"]
fn ranges_and_footprints() {
    let toggles = GizmoToggles {
        weapon_range: true,
        body_radius: true,
        footprints: true,
        ..GizmoToggles::default()
    };
    let (img, gizmos) = picture(toggles, 0.4, false, false, 1, None);
    assert!(
        !gizmos.lines.is_empty(),
        "the sandbox has armed units and structures"
    );
    save("ranges_footprints.jpg", &img);
}

#[test]
#[ignore = "writes docs/screenshots/wp1.18/ pictures; run with --ignored on the software adapter"]
fn haze_islands() {
    let toggles = GizmoToggles {
        haze_islands: true,
        ..GizmoToggles::default()
    };
    // Framed close on a unit cluster (not the map's centre, which can land on empty ground between
    // the two bases): close enough that several distinct island outlines are clearly visible.
    let focus = first_unit_focus_metres();
    let (img, gizmos) = picture(toggles, 0.12, true, false, 1, Some(focus));
    assert!(
        !gizmos.lines.is_empty(),
        "the sandbox has units with contact shadows"
    );
    save("haze_islands.jpg", &img);
}

#[test]
#[ignore = "writes docs/screenshots/wp1.18/ pictures; run with --ignored on the software adapter"]
fn sun_fit() {
    let toggles = GizmoToggles {
        sun_fit: true,
        ..GizmoToggles::default()
    };
    // A far zoom, so the light's fitted box and the camera footprint are both well inside the picture.
    let (img, gizmos) = picture(toggles, 0.95, false, true, 1, None);
    assert_eq!(gizmos.lines.len(), 16, "12 box edges + 4 footprint edges");
    save("sun_fit.jpg", &img);
}

#[test]
#[ignore = "writes docs/screenshots/wp1.18/ pictures; run with --ignored on the software adapter"]
fn line_1x_4x() {
    let toggles = GizmoToggles {
        weapon_range: true,
        ..GizmoToggles::default()
    };
    let (base, _) = picture(GizmoToggles::default(), 0.4, false, false, 1, None);
    let (img1, _) = picture(toggles, 0.4, false, false, 1, None);
    let (img4, _) = picture(toggles, 0.4, false, false, 4, None);
    // Crop around the middle of a gizmo line's own pixels (found against the gizmo-off picture), 1x
    // beside 4x, so a line's edge is compared directly.
    let (cw, ch) = (160u32, 160u32);
    let mut sum = (0u64, 0u64, 0u64);
    for y in 0..H {
        for x in 0..W {
            if base.pixel(x, y) != img1.pixel(x, y) {
                sum.0 += 1;
                sum.1 += u64::from(x);
                sum.2 += u64::from(y);
            }
        }
    }
    assert!(sum.0 > 0, "the weapon range toggle must draw something");
    let (cx, cy) = ((sum.1 / sum.0) as u32, (sum.2 / sum.0) as u32);
    let ox = cx.saturating_sub(cw / 2).min(W - cw);
    let oy = cy.saturating_sub(ch / 2).min(H - ch);
    let crop = |img: &Rgba8| -> Vec<u8> {
        let mut out = Vec::with_capacity((cw * ch * 4) as usize);
        for y in oy..oy + ch {
            for x in ox..ox + cw {
                out.extend_from_slice(&img.pixel(x, y));
            }
        }
        out
    };
    let mut combined = vec![0u8; (cw * 2 * ch * 4) as usize];
    let left = crop(&img1);
    let right = crop(&img4);
    for y in 0..ch {
        let row = (cw * 2 * 4) as usize * y as usize;
        let src = (cw * 4) as usize * y as usize;
        combined[row..row + (cw * 4) as usize].copy_from_slice(&left[src..src + (cw * 4) as usize]);
        combined[row + (cw * 4) as usize..row + (cw * 2 * 4) as usize]
            .copy_from_slice(&right[src..src + (cw * 4) as usize]);
    }
    let img = Rgba8::new(cw * 2, ch, combined);
    save("line_1x_4x.jpg", &img);
}

// -------------------------------------------------------------------------------------------------
// A small baseline JPEG encoder (4:4:4, one scan, the standard Annex K tables): no workspace crate
// decodes or encodes JPEG, and `Cargo.toml`/`Cargo.lock` are out of scope for this package.

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const QUANT_LUMA: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

const QUANT_CHROMA: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_LUMA_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_CHROMA_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
#[rustfmt::skip]
const AC_LUMA_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12,
    0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08,
    0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16,
    0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39,
    0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59,
    0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79,
    0x7A, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98,
    0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7,
    0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6,
    0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5,
    0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4,
    0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2,
    0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA,
    0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];
const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
#[rustfmt::skip]
const AC_CHROMA_VALUES: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21,
    0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71,
    0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91,
    0xA1, 0xB1, 0xC1, 0x09, 0x23, 0x33, 0x52, 0xF0,
    0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34,
    0xE1, 0x25, 0xF1, 0x17, 0x18, 0x19, 0x1A, 0x26,
    0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38,
    0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
    0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58,
    0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
    0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78,
    0x79, 0x7A, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
    0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96,
    0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5,
    0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4,
    0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3,
    0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2,
    0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA,
    0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9,
    0xEA, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];

/// Code and length per symbol (0..256), built from `bits` (codes of each length 1..=16) and `values`
/// (the symbols in code order), the standard JPEG Annex C algorithm.
fn build_huffman(bits: &[u8; 16], values: &[u8]) -> ([u16; 256], [u8; 256]) {
    let mut codes = [0u16; 256];
    let mut sizes = [0u8; 256];
    let mut code: u16 = 0;
    let mut k = 0usize;
    for len in 1..=16u8 {
        for _ in 0..bits[usize::from(len) - 1] {
            let sym = usize::from(values[k]);
            codes[sym] = code;
            sizes[sym] = len;
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    (codes, sizes)
}

/// The number of bits needed for `abs(value)`, and its JPEG variable-length-integer bits.
fn vli(value: i32) -> (u8, u32) {
    if value == 0 {
        return (0, 0);
    }
    let mut size = 0u8;
    let mut t = value.unsigned_abs();
    while t > 0 {
        size += 1;
        t >>= 1;
    }
    let bits = if value < 0 {
        (value - 1) as u32 & ((1u32 << size) - 1)
    } else {
        value as u32
    };
    (size, bits)
}

#[derive(Default)]
struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    nbits: u8,
}

impl BitWriter {
    fn push(&mut self, bits: u32, size: u8) {
        if size == 0 {
            return;
        }
        self.acc = (self.acc << size) | (bits & ((1u32 << size) - 1));
        self.nbits += size;
        while self.nbits >= 8 {
            self.nbits -= 8;
            let byte = ((self.acc >> self.nbits) & 0xFF) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0x00);
            }
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.nbits > 0 {
            self.push(0x7F, 8 - self.nbits);
        }
        self.out
    }
}

/// Forward 2D DCT-II of an 8x8 block (already level-shifted by -128), the direct formula.
fn dct8x8(block: &[f32; 64]) -> [f32; 64] {
    use std::f32::consts::PI;
    let mut cos: [[f32; 8]; 8] = [[0.0; 8]; 8];
    for (x, row) in cos.iter_mut().enumerate() {
        for (u, c) in row.iter_mut().enumerate() {
            *c = ((2 * x + 1) as f32 * u as f32 * PI / 16.0).cos();
        }
    }
    let mut out = [0.0f32; 64];
    for u in 0..8 {
        for v in 0..8 {
            let mut sum = 0.0f32;
            for x in 0..8 {
                for y in 0..8 {
                    sum += block[x * 8 + y] * cos[x][u] * cos[y][v];
                }
            }
            let cu = if u == 0 {
                std::f32::consts::FRAC_1_SQRT_2
            } else {
                1.0
            };
            let cv = if v == 0 {
                std::f32::consts::FRAC_1_SQRT_2
            } else {
                1.0
            };
            out[u * 8 + v] = 0.25 * cu * cv * sum;
        }
    }
    out
}

fn quantize(coeffs: &[f32; 64], table: &[u16; 64]) -> [i32; 64] {
    let mut out = [0i32; 64];
    for i in 0..64 {
        out[i] = (coeffs[i] / f32::from(table[i])).round() as i32;
    }
    out
}

/// One 8x8 block's DC (differential against `prev_dc`, updated) and AC coefficients, Huffman-encoded.
#[allow(clippy::too_many_arguments)]
fn encode_block(
    bw: &mut BitWriter,
    block: &[i32; 64],
    prev_dc: &mut i32,
    dc_codes: &[u16; 256],
    dc_sizes: &[u8; 256],
    ac_codes: &[u16; 256],
    ac_sizes: &[u8; 256],
) {
    let zz: Vec<i32> = ZIGZAG.iter().map(|&i| block[i]).collect();
    let diff = zz[0] - *prev_dc;
    *prev_dc = zz[0];
    let (size, bits) = vli(diff);
    bw.push(
        u32::from(dc_codes[usize::from(size)]),
        dc_sizes[usize::from(size)],
    );
    bw.push(bits, size);
    let acs = &zz[1..64];
    let last_nonzero = acs.iter().rposition(|&v| v != 0);
    let mut run = 0u8;
    match last_nonzero {
        Some(last) => {
            for &v in &acs[..=last] {
                if v == 0 {
                    run += 1;
                    if run == 16 {
                        bw.push(u32::from(ac_codes[0xF0]), ac_sizes[0xF0]);
                        run = 0;
                    }
                    continue;
                }
                let (size, bits) = vli(v);
                let sym = usize::from((run << 4) | size);
                bw.push(u32::from(ac_codes[sym]), ac_sizes[sym]);
                bw.push(bits, size);
                run = 0;
            }
            if last != acs.len() - 1 {
                bw.push(u32::from(ac_codes[0]), ac_sizes[0]);
            }
        }
        None => bw.push(u32::from(ac_codes[0]), ac_sizes[0]),
    }
}

fn be16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

/// The Annex K table scaled to quality `q` (1..=100, the standard IJG formula): thin one-pixel debug
/// lines are high frequency detail that the unscaled (quality ~50) tables blur away almost entirely, so
/// pictures use a high quality.
fn scaled_quant(table: &[u16; 64], q: u32) -> [u16; 64] {
    let s = if q < 50 { 5000 / q.max(1) } else { 200 - q * 2 };
    let mut out = [0u16; 64];
    for i in 0..64 {
        let v = (u32::from(table[i]) * s + 50) / 100;
        out[i] = v.clamp(1, 255) as u16;
    }
    out
}

/// Writes `img` as a baseline JPEG at `path` (4:4:4, quality 90, the Annex K tables scaled to it).
fn write_jpg(path: &Path, img: &Rgba8) {
    const QUALITY: u32 = 90;
    let quant_luma = scaled_quant(&QUANT_LUMA, QUALITY);
    let quant_chroma = scaled_quant(&QUANT_CHROMA, QUALITY);
    let (w, h) = (img.width, img.height);
    let (pw, ph) = (w.div_ceil(8) * 8, h.div_ceil(8) * 8);
    let at = |x: u32, y: u32| img.pixel(x.min(w - 1), y.min(h - 1));
    let mut out = Vec::new();
    out.extend_from_slice(&[0xFF, 0xD8]);
    out.extend_from_slice(&[0xFF, 0xE0]);
    be16(&mut out, 16);
    out.extend_from_slice(b"JFIF\0");
    out.extend_from_slice(&[1, 1, 0]);
    be16(&mut out, 1);
    be16(&mut out, 1);
    out.extend_from_slice(&[0, 0]);
    for (id, table) in [(0u8, &quant_luma), (1u8, &quant_chroma)] {
        out.extend_from_slice(&[0xFF, 0xDB]);
        be16(&mut out, 67);
        out.push(id);
        for &idx in &ZIGZAG {
            out.push(table[idx].min(255) as u8);
        }
    }
    out.extend_from_slice(&[0xFF, 0xC0]);
    be16(&mut out, 17);
    out.push(8);
    be16(&mut out, h as u16);
    be16(&mut out, w as u16);
    out.push(3);
    for (id, q) in [(1u8, 0u8), (2, 1), (3, 1)] {
        out.push(id);
        out.push(0x11);
        out.push(q);
    }
    for (class, id, bits, values) in [
        (0u8, 0u8, &DC_LUMA_BITS[..], &DC_LUMA_VALUES[..]),
        (1, 0, &AC_LUMA_BITS[..], &AC_LUMA_VALUES[..]),
        (0, 1, &DC_CHROMA_BITS[..], &DC_CHROMA_VALUES[..]),
        (1, 1, &AC_CHROMA_BITS[..], &AC_CHROMA_VALUES[..]),
    ] {
        out.extend_from_slice(&[0xFF, 0xC4]);
        be16(&mut out, 2 + 1 + 16 + values.len() as u16);
        out.push((class << 4) | id);
        out.extend_from_slice(bits);
        out.extend_from_slice(values);
    }
    out.extend_from_slice(&[0xFF, 0xDA]);
    be16(&mut out, 12);
    out.push(3);
    for (id, td_ta) in [(1u8, 0x00u8), (2, 0x11), (3, 0x11)] {
        out.push(id);
        out.push(td_ta);
    }
    out.extend_from_slice(&[0, 63, 0]);

    let (dc_luma_codes, dc_luma_sizes) = build_huffman(&DC_LUMA_BITS, &DC_LUMA_VALUES);
    let (ac_luma_codes, ac_luma_sizes) = build_huffman(&AC_LUMA_BITS, &AC_LUMA_VALUES);
    let (dc_chroma_codes, dc_chroma_sizes) = build_huffman(&DC_CHROMA_BITS, &DC_CHROMA_VALUES);
    let (ac_chroma_codes, ac_chroma_sizes) = build_huffman(&AC_CHROMA_BITS, &AC_CHROMA_VALUES);

    let mut bw = BitWriter::default();
    let (mut prev_y, mut prev_cb, mut prev_cr) = (0i32, 0i32, 0i32);
    for by in (0..ph).step_by(8) {
        for bx in (0..pw).step_by(8) {
            let (mut yb, mut cbb, mut crb) = ([0.0f32; 64], [0.0f32; 64], [0.0f32; 64]);
            for dy in 0..8u32 {
                for dx in 0..8u32 {
                    let p = at(bx + dx, by + dy);
                    let (r, g, b) = (f32::from(p[0]), f32::from(p[1]), f32::from(p[2]));
                    let i = (dy * 8 + dx) as usize;
                    yb[i] = 0.299 * r + 0.587 * g + 0.114 * b - 128.0;
                    cbb[i] = -0.168736 * r - 0.331264 * g + 0.5 * b;
                    crb[i] = 0.5 * r - 0.418688 * g - 0.081312 * b;
                }
            }
            let yq = quantize(&dct8x8(&yb), &quant_luma);
            let cbq = quantize(&dct8x8(&cbb), &quant_chroma);
            let crq = quantize(&dct8x8(&crb), &quant_chroma);
            encode_block(
                &mut bw,
                &yq,
                &mut prev_y,
                &dc_luma_codes,
                &dc_luma_sizes,
                &ac_luma_codes,
                &ac_luma_sizes,
            );
            encode_block(
                &mut bw,
                &cbq,
                &mut prev_cb,
                &dc_chroma_codes,
                &dc_chroma_sizes,
                &ac_chroma_codes,
                &ac_chroma_sizes,
            );
            encode_block(
                &mut bw,
                &crq,
                &mut prev_cr,
                &dc_chroma_codes,
                &dc_chroma_sizes,
                &ac_chroma_codes,
                &ac_chroma_sizes,
            );
        }
    }
    out.extend_from_slice(&bw.finish());
    out.extend_from_slice(&[0xFF, 0xD9]);
    std::fs::write(path, &out).expect("write jpg");
}
