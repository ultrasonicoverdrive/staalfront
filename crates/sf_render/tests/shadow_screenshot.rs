//! The contact shadow through the real renderer on a software adapter (WP11.7a): what it does to the
//! pixels (darkens the ground under a unit and only there, never lightens, follows the footprint and the
//! facing, not under a structure) and that all of them are one draw call.
//!
//! Every check renders the same frame twice, with the shadows on and with them off
//! (`Instancer::set_shadow_look`), so the difference is the shadow and nothing else. The frame goes
//! through the production path: `Instancer::build`, `Renderer::upload_units`, `render_to_image`.
//! Adapter rules as in `instancing_screenshot.rs`.

use std::path::PathBuf;

use glam::Vec3;
use sf_data::map::Map;
use sf_data::shadow_look::ShadowLook;
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::image::Rgba8;
use sf_render::pick::project_px;
use sf_render::{
    Camera, CameraConfig, DrawStats, Frustum, GpuOptions, Instancer, Motion, Renderer, Style,
    UnitId,
};

const W: u32 = 640;
const H: u32 = 360;

fn test_map() -> Map {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64");
    Map::load(&dir).expect("committed test map loads")
}

fn renderer(map: &Map) -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(
                W,
                H,
                &GpuOptions {
                    backends: sf_render::wgpu::Backends::PRIMARY,
                    ..GpuOptions::default()
                },
            )
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_terrain(map);
    r
}

fn camera(map: &Map, zoom: f64) -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        far_margin: 0.25,
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, W, H);
    c.set_zoom(zoom);
    c.set_focus(DVec2::new(32.0, 32.0));
    c
}

/// Shape 0 is a 6 x 3 m long box, shape 1 a 3 x 1.5 m one; both low, so the model hides little of the
/// shadow round it.
fn style() -> Style {
    Style::from_ron(
        "(palette: [(name: \"red\", srgb: (214, 40, 40))],
          shapes: [(mesh: Cube, size: (6.0, 0.4, 3.0)), (mesh: Cube, size: (3.0, 0.4, 1.5))])",
    )
    .unwrap()
}

fn instancer(map: &Map, shadows: bool) -> Instancer {
    let mut inst = Instancer::new(style(), (map.width() as f32, map.height() as f32));
    let heights = (0..=i64::from(map.height()))
        .flat_map(|z| (0..=i64::from(map.width())).map(move |x| (x, z)))
        .map(|(x, z)| map.vertex_height(x, z));
    let (lo, hi) = heights.fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(h), hi.max(h)));
    inst.set_height_range(lo, hi);
    let look = ShadowLook {
        enabled: shadows,
        ..ShadowLook::embedded()
    };
    inst.set_shadow_look(look);
    inst
}

fn unit(shape: u8, id: u32, at: (f32, f32), facing: u8) -> Motion {
    let p = Vec2::new(metres_to_cells(at.0), metres_to_cells(at.1));
    Motion::from_fixed(shape, 0, p, p, Facing::new(facing), Facing::new(facing))
        .with_id(UnitId::from_parts(id, 0))
}

/// One frame of `motions` as the game builds it; returns the picture, the draw counters and the
/// instancer (for the shadow instances it made).
fn render(
    map: &Map,
    zoom: f64,
    shadows: bool,
    motions: &[Motion],
) -> (Rgba8, DrawStats, Instancer) {
    let mut r = renderer(map);
    let mut inst = instancer(map, shadows);
    let cam = camera(map, zoom);
    inst.update_tick(motions.iter().copied());
    r.set_view_proj(cam.view_proj());
    inst.build(&Frustum::from_view_proj(cam.view_proj()), 0.0, |x, z| {
        map.height_at(x, z)
    });
    r.upload_units(&inst);
    let img = r.render_to_image().expect("render");
    // With `SF_SAVE_SHOTS=<dir>` the pictures are written there (looking at what a test saw).
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("shot directory");
        let tag = format!(
            "{}_{zoom}_{}",
            motions.len(),
            if shadows { "on" } else { "off" }
        );
        sf_render::image::write_png(&dir.join(format!("shadow_{tag}.png")), &img).expect("save");
    }
    (img, r.draw_stats(), inst)
}

/// The pixels that differ between two pictures of the same frame, `(x, y)`.
fn differing(a: &Rgba8, b: &Rgba8) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for y in 0..a.height {
        for x in 0..a.width {
            if a.pixel(x, y) != b.pixel(x, y) {
                out.push((x, y));
            }
        }
    }
    out
}

fn bbox(px: &[(u32, u32)]) -> (u32, u32, u32, u32) {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for &(x, y) in px {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    (x0, y0, x1, y1)
}

/// The screen box of the quad of the shadow `s` (its four corners at the terrain height the instance
/// carries), grown by `margin` pixels.
fn screen_box(cam: &Camera, s: &sf_render::ShadowInstance, margin: f32) -> (f32, f32, f32, f32) {
    let (sn, cs) = s.shape[2].sin_cos();
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (i, (a, c)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        let (along, across) = (a * s.shape[0], c * s.shape[1]);
        let p = Vec3::new(
            s.centre[0] + cs * along - sn * across,
            s.centre[1] + s.ground[i],
            s.centre[2] + sn * along + cs * across,
        );
        let (px, _) = project_px(&cam.view_proj(), p, [W as f32, H as f32]).expect("on screen");
        b = (
            b.0.min(px[0]),
            b.1.min(px[1]),
            b.2.max(px[0]),
            b.3.max(px[1]),
        );
    }
    (b.0 - margin, b.1 - margin, b.2 + margin, b.3 + margin)
}

#[test]
fn the_shadow_darkens_the_ground_under_the_unit_and_only_there() {
    let map = test_map();
    let motions = [unit(0, 1, (32.0, 32.0), 0)];
    let (on, stats, inst) = render(&map, 0.05, true, &motions);
    let (off, _, _) = render(&map, 0.05, false, &motions);
    assert_eq!(stats.shadow_instances, 1);
    let diff = differing(&on, &off);
    assert!(
        diff.len() > 100,
        "the shadow is nearly invisible: {}",
        diff.len()
    );
    // Never lighter than the picture without it (a dark colour over any terrain colour).
    for &(x, y) in &diff {
        let (a, b) = (on.pixel(x, y), off.pixel(x, y));
        assert!((0..3).all(|k| a[k] <= b[k]), "{x},{y}: {a:?} over {b:?}");
    }
    // All of it inside the screen box of the ellipse the instancer made, and the box is not much
    // bigger than what is darkened (the size is the footprint's, not something else).
    let cam = camera(&map, 0.05);
    let s = inst.shadow_instances()[0];
    let (bx0, by0, bx1, by1) = screen_box(&cam, &s, 2.0);
    let (x0, y0, x1, y1) = bbox(&diff);
    assert!(
        x0 as f32 >= bx0 && y0 as f32 >= by0 && x1 as f32 <= bx1 && y1 as f32 <= by1,
        "darkened {:?} outside the ellipse's box {:?}",
        (x0, y0, x1, y1),
        (bx0, by0, bx1, by1)
    );
    let (w, h) = ((x1 - x0) as f32, (y1 - y0) as f32);
    assert!(
        w > 0.6 * (bx1 - bx0 - 4.0) && h > 0.4 * (by1 - by0 - 4.0),
        "{w} x {h}"
    );
    // Centred on the unit: the middle of what is darkened is within a quarter of the ellipse's screen box
    // of its projected centre (the terrain hides part of the decal at a rise, so not exactly on it).
    let (cx, cy) = (0.5 * (bx0 + bx1), 0.5 * (by0 + by1));
    let (dx, dy) = (0.5 * (x0 + x1) as f32 - cx, 0.5 * (y0 + y1) as f32 - cy);
    assert!(
        dx.abs() < 0.25 * (bx1 - bx0) && dy.abs() < 0.25 * (by1 - by0),
        "off centre by {dx},{dy}"
    );
}

#[test]
fn the_size_follows_the_footprint_and_the_facing_turns_it() {
    let map = test_map();
    let extent = |shape: u8, facing: u8| {
        let m = [unit(shape, 1, (32.0, 32.0), facing)];
        let (on, _, _) = render(&map, 0.05, true, &m);
        let (off, _, _) = render(&map, 0.05, false, &m);
        let (x0, y0, x1, y1) = bbox(&differing(&on, &off));
        ((x1 - x0) as f32, (y1 - y0) as f32)
    };
    let (big_w, big_h) = extent(0, 0);
    let (small_w, small_h) = extent(1, 0);
    // The long box has about twice the footprint of the short one: its shadow is clearly larger both ways.
    assert!(
        big_w > 1.5 * small_w && big_h > 1.4 * small_h,
        "{big_w}x{big_h} vs {small_w}x{small_h}"
    );
    // Turned a quarter, the long axis lies the other way on the screen: the box of the darkened pixels
    // changes its proportions in the opposite sense.
    let (turned_w, turned_h) = extent(0, 64);
    let flat = big_w / big_h;
    let turned = turned_w / turned_h;
    assert!(
        (flat - turned).abs() > 0.3,
        "facing 0 gives {flat:.2}, a quarter turn {turned:.2}"
    );
}

#[test]
fn a_structure_gets_no_shadow() {
    let map = test_map();
    let m = [unit(0, 1, (32.0, 32.0), 0).with_structure(true)];
    let (on, stats, inst) = render(&map, 0.05, true, &m);
    let (off, _, _) = render(&map, 0.05, false, &m);
    assert_eq!(stats.shadow_instances, 0);
    assert_eq!(stats.shadow_draw_calls, 0);
    assert!(inst.shadow_instances().is_empty());
    assert!(differing(&on, &off).is_empty(), "a structure was shadowed");
}

#[test]
fn all_the_shadows_are_one_draw_call() {
    let map = test_map();
    // 200 units in a field round the focus, close enough to be drawn as models.
    let motions: Vec<_> = (0..200)
        .map(|i| {
            let (gx, gz) = ((i % 20) as f32, (i / 20) as f32);
            unit(
                1,
                i,
                (22.0 + gx * 1.0, 27.0 + gz * 1.0),
                (i * 7 % 256) as u8,
            )
        })
        .collect();
    let (_, with, _) = render(&map, 0.15, true, &motions);
    let (_, without, _) = render(&map, 0.15, false, &motions);
    assert!(with.dynamic_instances >= 100, "{with:?}");
    assert_eq!(with.shadow_instances, with.dynamic_instances);
    assert_eq!(with.shadow_draw_calls, 1);
    assert_eq!(without.shadow_instances, 0);
    assert_eq!(without.shadow_draw_calls, 0);
    // Everything else is the same; the shadows add exactly one call.
    assert_eq!(with.total_draw_calls(), without.total_draw_calls() + 1);
    assert_eq!(with.dynamic_draw_calls, without.dynamic_draw_calls);
}

/// What the shadows cost, by hand and alternating: the frame build (`Instancer::build`, which makes the
/// instances and samples the terrain five times per unit), the upload, and the whole offscreen frame on
/// the software adapter (a relative figure: the rasteriser is the CPU, so it counts the fill of the decals
/// in a way a real GPU does not).
/// `cargo test --release -p sf_render --test shadow_screenshot what_the_shadows_cost -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, run by hand in release"]
fn what_the_shadows_cost() {
    use std::time::Instant;
    let map = test_map();
    let mut r = renderer(&map);
    for count in [200_u32, 500] {
        let motions: Vec<_> = (0..count)
            .map(|i| {
                let (gx, gz) = ((i % 25) as f32, (i / 25) as f32);
                unit(
                    1,
                    i,
                    (14.0 + gx * 1.5, 18.0 + gz * 1.5),
                    (i * 7 % 256) as u8,
                )
            })
            .collect();
        let mut inst = instancer(&map, true);
        inst.update_tick(motions.iter().copied());
        let cam = camera(&map, 0.5);
        let frustum = Frustum::from_view_proj(cam.view_proj());
        r.set_view_proj(cam.view_proj());
        println!("--- {count} units");
        for round in 0..5 {
            let mut line = format!("round {round}:");
            for on in [false, true] {
                inst.set_shadow_look(ShadowLook {
                    enabled: on,
                    ..ShadowLook::embedded()
                });
                let began = Instant::now();
                for _ in 0..200 {
                    inst.build(&frustum, 0.0, |x, z| map.height_at(x, z));
                }
                let build = began.elapsed().as_secs_f64() * 1e6 / 200.0;
                let began = Instant::now();
                for _ in 0..200 {
                    r.upload_units(&inst);
                }
                let upload = began.elapsed().as_secs_f64() * 1e6 / 200.0;
                let began = Instant::now();
                for _ in 0..10 {
                    r.render_to_image().expect("render");
                }
                let frame = began.elapsed().as_secs_f64() * 1e3 / 10.0;
                line += &format!(
                    " shadows {}: build {build:.1} us, upload {upload:.1} us, frame {frame:.2} ms ({} shadows);",
                    if on { "on " } else { "off" },
                    inst.shadow_instances().len()
                );
            }
            println!("{line}");
        }
    }
}

/// A vessel on water goes through the instancer like any unit: its shadow is the vessel class's (opacity
/// and size of `shadow_look.ron`) and lies at the height the game's own ground gives on a water cell of
/// M1, plus the lift. No picture: the scripted `match` scenario has no vessel and a vessel scenario needs
/// a shore map; this checks the instance the renderer would draw.
#[test]
fn a_vessel_on_water_gets_the_vessel_shadow_at_the_water_height() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/m1");
    let map = Map::load(&dir).expect("M1 loads");
    let water = sf_data::terrain::TerrainTypes::embedded()
        .id_of("water")
        .unwrap();
    let layer = map.terrain().expect("M1 has a terrain layer");
    let (cw, ch) = (layer.width(), layer.height());
    // A water cell whose four neighbours are water too, so the whole ellipse lies on the water.
    let cell = (2..ch - 2)
        .flat_map(|y| (2..cw - 2).map(move |x| (x, y)))
        .find(|&(x, y)| {
            (x - 1..=x + 1).all(|i| (y - 1..=y + 1).all(|j| layer.get(i, j) == Some(water)))
        })
        .expect("M1 has a lake");
    let at = (cell.0 as f32 * 4.0 + 2.0, cell.1 as f32 * 4.0 + 2.0);
    let ground = sf_render::TerrainGround::new(&map);
    let height =
        |x: f32, z: f32| sf_render::Ground::height(&ground, f64::from(x), f64::from(z)) as f32;

    let mut inst = instancer(&map, true);
    let boat = unit(0, 1, at, 64).with_shadow_class(sf_render::ShadowClass::Vessel);
    inst.update_tick([boat]);
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, W, H);
    cam.set_zoom(0.2);
    cam.set_focus(DVec2::new(f64::from(at.0), f64::from(at.1)));
    let stats = inst.build(&Frustum::from_view_proj(cam.view_proj()), 0.0, height);
    assert_eq!(stats.models, 1);
    assert_eq!(stats.shadows, 1);
    let s = inst.shadow_instances()[0];
    let look = ShadowLook::embedded();
    // Opacity of the vessel class, centre on the unit, height = the game's ground there plus the lift.
    assert_eq!(s.centre[3], look.vessel.opacity);
    assert_eq!(s.shape[3], look.vessel.softness);
    assert_eq!((s.centre[0], s.centre[2]), at);
    assert!(
        (s.centre[1] - (height(at.0, at.1) + look.lift)).abs() < 1e-5,
        "{:?}",
        s.centre
    );
    // The ellipse is the vessel's: 6 x 3 m footprint times 1.7 / 2.
    assert!((s.shape[0] - 3.0 * look.vessel.size).abs() < 1e-5);
    assert!((s.shape[1] - 1.5 * look.vessel.size).abs() < 1e-5);
    assert!(
        (s.shape[2] - std::f32::consts::FRAC_PI_2).abs() < 1e-5,
        "facing 64 steps"
    );
    // Not the infantry's or the vehicle's numbers.
    assert_ne!(look.vessel.opacity, look.vehicle.opacity);
}
