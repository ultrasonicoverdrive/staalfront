//! Moving water (WP11.19a) in the picture: `water.wgsl` over the bed that `terrain.wgsl` draws. It covers the water and nothing
//! else, not the land and not the deck of a bridge; the same time is the same picture; the ripples go down the current and
//! the lines of foam run in to the shore; the shroud lies over it as over the ground; without a look, or without the splat, not
//! a pixel differs from before.
//!
//! Same adapter rules as `terrain_types_screenshot.rs`. One renderer a test, used again for its next picture.

use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use glam::Vec3;
use glam::camera::rh;
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_data::terrain_weights::WeightMask;
use sf_render::camera::DVec2;
use sf_render::image::Rgba8;
use sf_render::scene::Lighting;
use sf_render::terrain_look::TerrainLooks;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::water::WaterLook;
use sf_render::water_bed::WaterBed;
use sf_render::water_map::ShoreLine;
use sf_render::{
    Camera, CameraSettings, DebugView, FogShading, FrameView, Frustum, GpuOptions, Ground,
    Instancer, Motion, Renderer, ShadowClass, Style, TerrainGround, UnitId,
};

const SIZE: u32 = 480;
/// Pixels per metre: the pictures show 24 m each way, from straight above round the middle of the map.
const PX_PER_M: f32 = 20.0;
const CELLS: u32 = 16;
const SIDE: u32 = CELLS * 4;
const GRASS: u8 = 0;
const WATER: u8 = 2;
const BRIDGE: u8 = 5;

static SPLAT: LazyLock<SplatSet> = LazyLock::new(|| {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    SplatSet::load(&assets, SPLAT_MANIFEST_PATH).expect("the splat tiles")
});

/// A river of four cells along x, 8 m each way from the middle of the map, from edge to edge. With `bridge` one of two cells
/// (4 m each way) crosses it in the middle.
fn river(bridge: bool) -> Map {
    let ids = (0..CELLS * CELLS)
        .map(|i| {
            let (x, z) = (i % CELLS, i / CELLS);
            match ((6..10).contains(&z), bridge && (7..9).contains(&x)) {
                (true, true) => BRIDGE,
                (true, false) => WATER,
                (false, _) => GRASS,
            }
        })
        .collect();
    level_map(ids)
}

fn level_map(ids: Vec<u8>) -> Map {
    Map::from_parts(
        SIDE,
        SIDE,
        64.0,
        vec!["grass".into()],
        vec![0; ((SIDE + 1) * (SIDE + 1)) as usize],
        vec![0; (SIDE * SIDE) as usize],
    )
    .expect("map")
    .with_terrain(
        TerrainLayer::new(CELLS, CELLS, ids).expect("layer"),
        &TerrainTypes::embedded(),
    )
    .expect("terrain")
}

fn renderer() -> Renderer {
    let mut r = renderer_of(SIZE, SIZE);
    r.set_terrain_splat_weights(Some(WeightMask::from_raw(
        SIDE,
        SIDE,
        vec![0; (SIDE * SIDE * 4) as usize],
    )));
    look_down(&mut r, 1.0 / PX_PER_M);
    r
}

/// A renderer of `w` x `h` pixels with the splat, nothing in the scene and no camera yet.
fn renderer_of(w: u32, h: u32) -> Renderer {
    let mut r = if std::env::var("SF_TEST_GPU").as_deref() == Ok("hardware") {
        Renderer::headless(w, h, &GpuOptions::test_hardware())
    } else {
        Renderer::headless(w, h, &GpuOptions::software()).or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
    }
    .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_terrain_splat(Some(SPLAT.clone()));
    r
}

/// Looks at the middle of the map from straight above, a pixel `px_m` metres wide.
fn look_down(r: &mut Renderer, px_m: f32) {
    let mid = SIDE as f32 / 2.0;
    let eye = Vec3::new(mid, 50.0, mid);
    let view = rh::view::look_at_mat4(eye, Vec3::new(mid, 0.0, mid), Vec3::NEG_Z);
    let half = SIZE as f32 * px_m / 2.0;
    let proj = rh::proj::directx::orthographic(-half, half, -half, half, 1.0, 100.0);
    r.set_view_proj(proj * view);
}

/// The picture of `map` with this water at this time.
fn picture(r: &mut Renderer, map: &Map, water: Option<WaterLook>, time_s: f64) -> Rgba8 {
    r.set_terrain_water(water);
    r.set_terrain(map);
    r.set_water_time(time_s);
    r.render_to_image().expect("render")
}

fn shipped() -> WaterLook {
    TerrainLooks::embedded().water().unwrap().clone()
}

/// Water at the height of the land, without the bank, the mud and the kit of the low water (WP11.19c): what the water pass itself draws.
fn level(mut look: WaterLook) -> WaterLook {
    look.bed.drop_m = 0.0;
    look
}

/// The water without waves, sky, slow patches or foam: one colour.
fn still() -> WaterLook {
    let mut w = shipped();
    (w.ripple.slope, w.swell.slope, w.murk) = (0.0, 0.0, 0.0);
    (w.sky.base, w.sky.gain, w.fronts.amount) = (0.0, 0.0, 0.0);
    w.shallow = w.deep;
    w
}

/// The shipped looks with these pieces of the file replaced.
fn changed(pieces: &[(&str, &str)]) -> TerrainLooks {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/config/terrain_look.ron"
    );
    let mut text = std::fs::read_to_string(path).unwrap();
    for (from, to) in pieces {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text = text.replace(from, to);
    }
    TerrainLooks::from_ron(&text).unwrap()
}

/// A shore that is the border of the cells itself: the line does not wander and its edge is not torn.
fn straight(mut look: WaterLook) -> WaterLook {
    (look.line.wander_m, look.line.most_m, look.line.tear_m) = (0.0, 0.0, 0.0);
    look
}

/// A bed whose water, deep and by the shore, is a loud pink.
fn other_bed() -> TerrainLooks {
    changed(&[
        ("color: (48, 92, 90),", "color: (230, 40, 180),"),
        (
            "shallow: (0.060, 0.088, 0.066),",
            "shallow: (0.80, 0.02, 0.50),",
        ),
    ])
}

/// Every pixel with its place in metres from the middle of the map, x and z.
fn places() -> impl Iterator<Item = (usize, f32, f32)> {
    (0..SIZE * SIZE).map(move |i| {
        let m = |v: u32| (v as f32 + 0.5) / PX_PER_M - SIZE as f32 / PX_PER_M / 2.0;
        (i as usize, m(i % SIZE), m(i / SIZE))
    })
}

fn px(img: &Rgba8, i: usize) -> [f32; 3] {
    std::array::from_fn(|k| f32::from(img.pixels[i * 4 + k]))
}

fn luma(p: [f32; 3]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

fn same(a: &Rgba8, b: &Rgba8, i: usize) -> bool {
    a.pixels[i * 4..i * 4 + 4] == b.pixels[i * 4..i * 4 + 4]
}

/// The water covers the river and only it: past the mud of its bank not a pixel of the land differs, the
/// deck of a bridge is untouched, and all open water is another picture than the flat look.
#[test]
fn the_water_covers_the_river_and_nothing_else() {
    let mut r = renderer();
    let map = river(true);
    let flat = picture(&mut r, &map, None, 0.0);
    assert_eq!(r.draw_stats().water_draw_calls, 0);
    let moving = picture(&mut r, &map, Some(level(shipped())), 0.0);
    assert!(r.draw_stats().water_draw_calls > 0);
    let (mut land, mut deck, mut open, mut covered) = (0, 0, 0, 0);
    for (i, x, z) in places() {
        let changed = !same(&flat, &moving, i);
        if z.abs() > 11.3 {
            land += u32::from(changed);
        } else if x.abs() < 3.9 && z.abs() < 6.5 {
            // Two pipelines may round the last bit another way.
            let off = std::array::from_fn::<f32, 3, _>(|k| px(&flat, i)[k] - px(&moving, i)[k]);
            deck += u32::from(off.iter().any(|d| d.abs() > 1.0));
        } else if x.abs() > 4.2 && z.abs() < 6.0 {
            open += 1;
            covered += u32::from(changed);
        }
    }
    assert_eq!(
        (land, deck),
        (0, 0),
        "changed pixels of the land and of the deck"
    );
    assert!(
        open > 50_000 && covered * 100 >= open * 98,
        "{covered} of {open}"
    );
}

/// Without the splat there is no moving water: a look alone changes nothing.
#[test]
fn without_the_splat_the_water_stays_as_it_was() {
    let mut r = renderer();
    r.set_terrain_splat(None);
    let map = river(true);
    let without = picture(&mut r, &map, None, 0.0);
    let with = picture(&mut r, &map, Some(shipped()), 3.0);
    assert!(without == with);
    assert_eq!(r.terrain_water_bytes(), 0);
}

/// A map without water uploads and draws nothing for it.
#[test]
fn a_dry_map_draws_no_water() {
    let mut r = renderer();
    let dry = Map::from_parts(
        SIDE,
        SIDE,
        64.0,
        vec!["grass".into()],
        vec![0; ((SIDE + 1) * (SIDE + 1)) as usize],
        vec![0; (SIDE * SIDE) as usize],
    )
    .unwrap()
    .with_terrain(
        TerrainLayer::new(CELLS, CELLS, vec![GRASS; (CELLS * CELLS) as usize]).unwrap(),
        &TerrainTypes::embedded(),
    )
    .unwrap();
    let with = picture(&mut r, &dry, Some(shipped()), 0.0);
    assert_eq!(
        (r.terrain_water_bytes(), r.draw_stats().water_draw_calls),
        (0, 0)
    );
    // And no chunk of it knows of water: it is drawn as if the look did not exist.
    assert_eq!(r.waterside_chunks(), 0);
    let stats = r.draw_stats();
    assert!(with == picture(&mut r, &dry, None, 0.0));
    assert_eq!(stats, r.draw_stats());
}

#[test]
fn the_same_time_is_the_same_picture_and_a_later_one_is_not() {
    let mut r = renderer();
    let map = river(false);
    let first = picture(&mut r, &map, Some(shipped()), 3.0);
    r.set_water_time(3.5);
    let later = r.render_to_image().unwrap();
    r.set_water_time(3.0);
    let again = r.render_to_image().unwrap();
    assert!(first == again, "the same time");
    let moved = places()
        .filter(|(_, _, z)| z.abs() < 6.0)
        .filter(|(i, ..)| !same(&first, &later, *i))
        .count();
    assert!(moved > 50_000, "{moved} pixels moved in half a second");
}

/// A sea with an island of four cells across: chunks (8 cells) with a shore and chunks of nothing but water.
fn sea() -> Map {
    let ids = (0..CELLS * CELLS)
        .map(|i| (i % CELLS, i / CELLS))
        .map(|(x, z)| if x.max(z) < 4 { GRASS } else { WATER });
    level_map(ids.collect())
}

/// The bed is not worked out where the water hides it, and nothing in the picture tells: with a bridge, over chunks of nothing
/// but water, with an edge that shows the bed, close by and where a pixel is metres. A look that hides it only further out, and
/// a debug view, have all of it.
#[test]
fn the_bed_that_is_left_out_is_hidden() {
    let mut r = renderer();
    let mut clear = shipped();
    clear.edge_cover = 0.0;
    for (name, map) in [
        ("river", river(false)),
        ("bridge", river(true)),
        ("sea", sea()),
    ] {
        for px_m in [1.0 / PX_PER_M, 0.5, 0.95, 1.9, 6.0] {
            look_down(&mut r, px_m);
            for look in [shipped(), clear.clone()] {
                let left_out = picture(&mut r, &map, Some(look), 1.0);
                assert!(r.leaves_out_the_hidden_bed());
                r.work_out_the_hidden_bed();
                assert!(!r.leaves_out_the_hidden_bed());
                let whole = r.render_to_image().unwrap();
                assert!(left_out == whole, "{name}, {px_m} m a pixel");
            }
        }
    }
    // Water that hides its bed only further out leaves it out only there.
    look_down(&mut r, 1.0 / PX_PER_M);
    let mut far = shipped();
    (far.edge_cover, far.cover_m) = (0.0, 5.0);
    let left_out = picture(&mut r, &river(false), Some(far), 1.0);
    r.work_out_the_hidden_bed();
    assert!(left_out == r.render_to_image().unwrap());
    picture(&mut r, &sea(), Some(shipped()), 1.0);
    r.set_debug_view(DebugView {
        lod_tint: true,
        ..DebugView::default()
    });
    assert!(!r.leaves_out_the_hidden_bed());
}

/// The same as the game shows it: the river of `m2` and its south bridge, on the real slope of the land, from the camera of the
/// game and with 4 samples, where the levels of detail and the edges of the triangles come in; and the lake of `m1`, whose shore has corners.
#[test]
fn the_bed_that_is_left_out_is_hidden_from_the_camera_of_the_game() {
    let mut clear = shipped();
    clear.edge_cover = 0.0;
    let views = [
        ("m2", BRIDGE_AT, 0.12, shipped()),
        ("m2", BRIDGE_AT, 0.30, shipped()),
        ("m2", BRIDGE_AT, 0.12, clear.clone()),
        ("m2", BRIDGE_AT, 0.30, clear.clone()),
        ("m1", LAKE_AT, 0.30, clear.clone()),
    ];
    hides_all_it_leaves_out([1280, 720], &views);
}

/// The same in the widest window there is, 32:9, in whose upper corners the look is the flattest: from the ground up to where a pixel is too large.
#[test]
fn the_bed_that_is_left_out_is_hidden_in_the_widest_window() {
    let views = [0.0, 0.12, 0.30, 0.60].map(|zoom| ("m2", BRIDGE_AT, zoom, shipped()));
    hides_all_it_leaves_out([1280, 360], &views);
    hides_all_it_leaves_out([1280, 360], &[("m1", LAKE_AT, 0.0, shipped())]);
    // The near shore of a river (its line at 40 m) in the upper half of the window, where the eye looks in under the water the furthest.
    let views = [42.0, 45.0, 48.0, 51.0, 54.0].map(|z| ("river", [32.0, z], 0.0, shipped()));
    hides_all_it_leaves_out([1280, 360], &views);
}

/// The south bridge of `m2` and the lake of `m1`, metres.
const BRIDGE_AT: [f64; 2] = [224.0, 330.0];
const LAKE_AT: [f64; 2] = [186.0, 200.0];

/// A map that is shipped, or the [`river`] of these tests.
fn map_of_the_game(name: &str) -> Map {
    if name == "river" {
        return river(false);
    }
    let maps = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps");
    Map::load(&maps.join(name)).unwrap()
}

/// The camera of the game over `map`, with the settings that are shipped.
fn camera_of_the_game(map: &Map, [w, h]: [u32; 2], at: [f64; 2], zoom: f64) -> Camera {
    let size = DVec2::new(f64::from(map.width()), f64::from(map.height()));
    let mut cam = Camera::new(CameraSettings::embedded().camera_config(size), w, h);
    let bed = WaterBed::new(map, &TerrainTypes::embedded(), &shipped());
    cam.set_ground(Arc::new(TerrainGround::with_water(map, bed.as_ref())));
    cam.set_zoom(zoom);
    cam.set_focus(DVec2::new(at[0], at[1]));
    cam
}

/// Every one of `views` (map, place, zoom, water) is the same picture with the bed left out as with all of it, and nowhere on the map does what
/// lies behind it show.
fn hides_all_it_leaves_out([w, h]: [u32; 2], views: &[(&str, [f64; 2], f64, WaterLook)]) {
    let mut r = renderer_of(w, h);
    if r.set_msaa(4) != 4 {
        println!("the adapter has no 4 samples");
        return;
    }
    for (name, at, zoom, look) in views.iter().cloned() {
        let map = map_of_the_game(name);
        let cam = camera_of_the_game(&map, [w, h], at, zoom);
        r.set_view_proj(cam.view_proj());
        let edge_cover = look.edge_cover;
        let left_out = picture(&mut r, &map, Some(look), 1.0);
        assert!(r.leaves_out_the_hidden_bed());
        assert!(r.draw_stats().water_draw_calls > 0, "{name}, zoom {zoom}");
        r.work_out_the_hidden_bed();
        let whole = r.render_to_image().unwrap();
        // The largest difference of any channel in a pixel, for the message of a failure.
        let mut largest = 0.0f32;
        let other = (0..(w * h) as usize)
            .filter(|i| {
                let (a, b) = (px(&left_out, *i), px(&whole, *i));
                let d = a
                    .iter()
                    .zip(b)
                    .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
                largest = largest.max(d);
                // A step of 255 is rounding.
                if d > 1.0 {
                    println!(
                        "{name}: pixel {}, {}: {a:?}, not {b:?}",
                        i % w as usize,
                        i / w as usize
                    );
                }
                d > 1.0
            })
            .count();
        println!(
            "{name}, zoom {zoom}, cover {edge_cover}: {other} pixels differ, the largest difference of a channel is {largest} of 255"
        );
        assert!(
            other == 0,
            "{name}, zoom {zoom}, cover {edge_cover}: {other} pixels differ, the largest difference of a channel is {largest} of 255"
        );
        // Nor does it matter that the open water goes before the ground and the dry land is drawn without the code for shores.
        r.draw_open_water_last(true);
        r.draw_all_terrain_as_waterside(true);
        let in_turn = r.render_to_image().unwrap();
        let farthest = (left_out.pixels.iter().zip(&in_turn.pixels))
            .map(|(a, b)| a.abs_diff(*b))
            .max();
        r.draw_open_water_last(false);
        r.draw_all_terrain_as_waterside(false);
        assert!(
            farthest <= Some(1),
            "{name}, zoom {zoom}: {farthest:?} of 255"
        );
        // Behind the ground lies one loud colour and then another: a pixel that changes has a hole in it.
        let behind = [[255, 0, 255], [0, 255, 0]].map(|colour| {
            r.set_background(colour);
            r.render_to_image().unwrap()
        });
        let on_map = |i: usize| {
            let at = DVec2::new((i as u32 % w) as f64 + 0.5, (i as u32 / w) as f64 + 0.5);
            // The outermost metres are the edge of the ground itself.
            cam.ground_point(at).is_some_and(|p| {
                p.cmpgt(DVec2::splat(4.0)).all() && p.cmplt(cam.config().map_size - 4.0).all()
            })
        };
        let holes: Vec<usize> = (0..(w * h) as usize)
            .filter(|i| !same(&behind[0], &behind[1], *i) && on_map(*i))
            .collect();
        let first = holes.first().map(|i| (i % w as usize, i / w as usize));
        assert!(
            holes.is_empty(),
            "{name}, zoom {zoom}: {} holes, {first:?}",
            holes.len()
        );
    }
}

/// The bed's own foam lies still, so it is not drawn under moving water: the picture is the one of a bed that never had any. The
/// shipped water hides its bed; here its edge is clear, so that the bed shows.
#[test]
fn no_foam_lies_still_under_the_moving_water() {
    let mut r = renderer();
    let map = river(false);
    let mut clear = still();
    clear.edge_cover = 0.0;
    let with = picture(&mut r, &map, Some(clear.clone()), 0.0);
    let text = include_str!("../../../../assets/config/terrain_look.ron");
    assert_eq!(text.matches("shore_amount: 0.58,").count(), 1);
    let bare = text.replace("shore_amount: 0.58,", "shore_amount: 0.0,");
    r.set_terrain_looks(Some(TerrainLooks::from_ron(&bare).unwrap()));
    let never = picture(&mut r, &map, Some(clear), 0.0);
    assert!(with == never);
}

/// Between two pictures 0.4 s apart the ripples have moved down the current by its speed. The river runs along x; its map says
/// which way.
#[test]
fn the_ripples_go_down_the_current() {
    let mut r = renderer();
    let map = river(false);
    let mut look = still();
    look.ripple.slope = 0.4;
    look.sky.gain = 1.0;
    // Round the middle of a period one stretch of ripples is alone in the picture.
    let mid = f64::from(look.flow.period_s) / 2.0;
    let speed = look.flow.speed;
    let layer = map.terrain().unwrap();
    let line = ShoreLine::new(layer, WATER, &[BRIDGE], &look.line);
    let way = sf_render::water_map::build(layer, WATER, &[BRIDGE], &line)
        .unwrap()
        .current(SIDE / 2, SIDE / 2)[0];
    assert!(way.abs() > 0.9, "{way}");
    let before = picture(&mut r, &map, Some(look), mid - 0.2);
    r.set_water_time(mid + 0.2);
    let after = r.render_to_image().unwrap();
    let row = |img: &Rgba8, x: i32, z: u32| luma(px(img, (z * SIZE) as usize + x as usize));
    // The shift (pixels) at which the later picture is most like the earlier one.
    let unlike = |shift: i32| -> f64 {
        (SIZE / 2 - 60..SIZE / 2 + 60)
            .flat_map(|z| (40..SIZE as i32 - 40).map(move |x| (x, z)))
            .map(|(x, z)| f64::from(row(&after, x + shift, z) - row(&before, x, z)).powi(2))
            .sum()
    };
    let best = (-20..=20)
        .min_by(|a, b| unlike(*a).total_cmp(&unlike(*b)))
        .unwrap();
    let want = 0.4 * speed * way * PX_PER_M;
    println!("moved {best} px, the current goes {want:.1} px");
    assert!((best as f32 - want).abs() <= 1.5, "{best} against {want}");
}

/// A pond has no current; there the drift of the swell carries the ripples, or they would stand still and only fade into others.
#[test]
fn the_ripples_of_a_pond_go_with_the_drift() {
    let mut r = renderer();
    // 8 cells of water each way, land all round.
    let pond = |i: u32| (4..12).contains(&(i % CELLS)) && (4..12).contains(&(i / CELLS));
    let map = level_map(
        (0..CELLS * CELLS)
            .map(|i| if pond(i) { WATER } else { GRASS })
            .collect(),
    );
    let mut look = still();
    look.ripple.slope = 0.4;
    look.sky.gain = 1.0;
    // Round the middle of a period one stretch of ripples is alone in the picture.
    let mid = f64::from(look.flow.period_s) / 2.0;
    let way = glam::Vec2::from_angle(look.drift.direction_deg.to_radians());
    let want = way * 0.8 * look.drift.speed * PX_PER_M;
    let before = picture(&mut r, &map, Some(look), mid - 0.4);
    r.set_water_time(mid + 0.4);
    let after = r.render_to_image().unwrap();
    let at = |img: &Rgba8, x: i32, z: i32| luma(px(img, (z * SIZE as i32 + x) as usize));
    let unlike = |dx: i32, dz: i32| -> f64 {
        (140..340)
            .flat_map(|z| (140..340).map(move |x| (x, z)))
            .map(|(x, z)| f64::from(at(&after, x + dx, z + dz) - at(&before, x, z)).powi(2))
            .sum()
    };
    let (dx, dz) = (-10..=10)
        .flat_map(|dz| (-10..=10).map(move |dx| (dx, dz)))
        .min_by(|a, b| unlike(a.0, a.1).total_cmp(&unlike(b.0, b.1)))
        .unwrap();
    println!("moved {dx}, {dz} px, the drift goes {want:.1} px");
    let off = glam::Vec2::new(dx as f32, dz as f32) - want;
    assert!(off.abs().max_element() <= 1.5, "{dx} {dz} against {want}");
}

/// The lines of foam lie along the shore and run in to it, on both banks, at their speed.
#[test]
fn the_foam_runs_in_to_both_shores() {
    let mut r = renderer();
    let map = river(false);
    let mut look = straight(still());
    look.fronts.amount = 1.0;
    look.fronts.share = 1.0;
    look.fronts.reach_m = 6.0;
    (look.fronts.spacing_m, look.fronts.width_m) = (1.5, 0.16);
    let (spacing, speed) = (look.fronts.spacing_m, look.fronts.speed);
    // The mean light at each distance from a bank, and the lightest one between two and three spacings out: nearer
    // by, the edge that reaches over the bank moves the lines too.
    let line = |img: &Rgba8, bank: f32| {
        let mut sums = vec![(0.0f64, 0u32); 200];
        for (i, _, z) in places().filter(|p| p.2 * bank > 0.0) {
            let out = 8.0 - z.abs();
            if (0.0..8.0).contains(&out) {
                let s = &mut sums[(out * PX_PER_M) as usize];
                *s = (s.0 + f64::from(luma(px(img, i))), s.1 + 1);
            }
        }
        let place = |k: usize| (k as f32 + 0.5) / PX_PER_M;
        (0..sums.len())
            .filter(|&k| (2.0 * spacing..3.0 * spacing).contains(&place(k)))
            .max_by(|&a, &b| {
                let mean = |k: usize| sums[k].0 / f64::from(sums[k].1.max(1));
                mean(a).total_cmp(&mean(b))
            })
            .map(place)
            .unwrap()
    };
    let first = picture(&mut r, &map, Some(look), 0.0);
    r.set_water_time(2.0);
    let later = r.render_to_image().unwrap();
    for bank in [-1.0, 1.0] {
        let (a, b) = (line(&first, bank), line(&later, bank));
        println!("bank {bank}: a line at {a:.2} m, two seconds later {b:.2} m");
        assert!((a - 2.5 * spacing).abs() < 0.12, "{a}");
        assert!((a - b - 2.0 * speed).abs() < 0.12, "{a} to {b}");
    }
}

/// Outside the edge a dark line runs along the bank, `wet_m` wide and nowhere else; the edge itself is over in a few pixels.
#[test]
fn the_bank_is_dark_and_wet_along_the_edge_and_the_edge_is_crisp() {
    let mut r = renderer();
    let map = river(false);
    // White water, so that every pixel in between the bank and the water is a pixel of the edge.
    let mut look = straight(level(still()));
    (look.deep, look.shallow, look.edge.light) = ([255; 3], [255; 3], 1.0);
    let wet = picture(&mut r, &map, Some(look.clone()), 0.0);
    look.edge.wet = 0.0;
    let dry = picture(&mut r, &map, Some(look.clone()), 0.0);
    look.edge.soft_m *= 2.0;
    let softer = picture(&mut r, &map, Some(look.clone()), 0.0);
    look.edge.light = 0.5;
    let dim = picture(&mut r, &map, Some(look), 0.0);
    let full = luma(px(&dry, (SIZE * SIZE / 2 + SIZE / 2) as usize));
    let (mut line, mut edge, mut wider, mut dimmed) = (0u32, 0u32, 0u32, 0u32);
    for (i, x, z) in places() {
        let (a, b) = (luma(px(&wet, i)), luma(px(&dry, i)));
        assert!(a <= b + 1.0, "lighter at {x:.2}, {z:.2}: {b} to {a}");
        // The edge lies on the line, at 8 m; elsewhere the ground has light spots of its own.
        let by_line = (z.abs() - 8.0).abs() < 0.4;
        if a < b - 2.0 {
            assert!((7.0..10.0).contains(&z.abs()), "wet at {x:.2}, {z:.2}");
            line += 1;
        }
        let part = |l: f32| u32::from(by_line && (0.35 * full..0.95 * full).contains(&l));
        edge += part(b);
        wider += part(luma(px(&softer, i)));
        // The water keeps less of its light at the edge, and all of it further out.
        let d = luma(px(&dim, i));
        dimmed += u32::from(d < 0.9 * full && b > 0.98 * full);
        assert!(
            z.abs() > 4.0 || (d - b).abs() <= 1.0,
            "dim at {x:.2}, {z:.2}"
        );
    }
    // Two banks, SIZE columns each.
    let metres = |n: u32| n as f32 / (2 * SIZE) as f32 / PX_PER_M;
    let (line, edge) = (metres(line), metres(edge));
    let (wider, dimmed) = (metres(wider), metres(dimmed));
    println!(
        "the wet line is {line:.2} m wide, the edge {edge:.2} m, twice as soft {wider:.2} m, dimmed over {dimmed:.2} m"
    );
    assert!(dimmed > 0.3, "{dimmed}");
    // As wide as the look says: the line of the shore is in metres.
    assert!((0.25..0.5).contains(&line), "{line}");
    assert!(edge < 0.3 && wider > 1.3 * edge, "{edge}, {wider}");
}

/// In the light of a low sun the far sides of the waves are not dents: the darkest hundredth of the water keeps most of the light
/// of the middle. The control has the waves take all of the sun's slope.
#[test]
fn a_low_sun_makes_no_dents_in_the_water() {
    let mut r = renderer();
    let lights = sf_data::light_look::LightLook::embedded();
    let dusk = &lights.preset("low_dusk").unwrap().light;
    r.set_lighting(Lighting::from_params(dusk));
    let map = river(false);
    let mut look = shipped();
    (look.murk, look.glint.max, look.fronts.amount) = (0.0, 0.0, 0.0);
    let mut darkest = |full_sun| {
        look.full_sun = full_sun;
        let img = picture(&mut r, &map, Some(look.clone()), 1.0);
        let open = places().filter(|(_, _, z)| z.abs() < 4.0);
        let mut light: Vec<f32> = open.map(|(i, ..)| luma(px(&img, i))).collect();
        light.sort_by(f32::total_cmp);
        light[light.len() / 100] / light[light.len() / 2]
    };
    let (now, all) = (darkest(shipped().full_sun), darkest(0.05));
    println!("darkest hundredth to the middle: {now:.2}, with all of the slope {all:.2}");
    assert!(now > 0.85 && all < 0.75, "{now}, {all}");
}

/// By day the waves take the sun with all of their slope: the number for a low sun changes nothing there.
#[test]
fn the_light_of_the_day_keeps_all_of_the_waves() {
    let mut r = renderer();
    let lights = sf_data::light_look::LightLook::embedded();
    let day = &lights.preset("clear_day").unwrap().light;
    r.set_lighting(Lighting::from_params(day));
    let map = river(false);
    let now = picture(&mut r, &map, Some(shipped()), 1.0);
    let mut look = shipped();
    look.full_sun = 0.05;
    assert!(now == picture(&mut r, &map, Some(look), 1.0));
}

/// Looks at the middle of the map from `back` metres away, towards the sun and 45 degrees down, over 9 m of height at 60 m.
fn look_at_the_middle(r: &mut Renderer, light: &Lighting, back: f32) -> Vec3 {
    let to_sun = (-light.direction).normalize();
    let level = Vec3::new(-to_sun.x, 0.0, -to_sun.z).normalize();
    let to_eye = (level + Vec3::Y).normalize();
    let mid = Vec3::new(SIDE as f32 / 2.0, 0.0, SIDE as f32 / 2.0);
    let view = rh::view::look_at_mat4(mid + to_eye * back, mid, Vec3::Y);
    let fov = 2.0 * (4.5f32 / 60.0).atan();
    r.set_view_proj(rh::proj::directx::perspective(fov, 1.0, 1.0, back + 200.0) * view);
    to_eye
}

/// The mean of these colours (linear) and how far their light spreads round its own mean.
fn mean_and_spread(colours: &[Vec3]) -> (Vec3, f32) {
    let n = colours.len() as f32;
    let mean = colours.iter().sum::<Vec3>() / n;
    let light = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let square = |c: &Vec3| (light(*c) - light(mean)).powi(2);
    (mean, (colours.iter().map(square).sum::<f32>() / n).sqrt())
}

/// The tests of what reads against water take its colour from `water::open_water`, a copy on the processor: it has the mean and
/// the spread of what the shader draws, in a high and in a low sun, with one stretch of ripples and with two that blend, and
/// with the most light of a glint far down, and with the light on the slopes alone.
#[test]
fn the_shader_draws_the_colour_of_the_copy_on_the_processor() {
    let mut r = renderer();
    let lights = sf_data::light_look::LightLook::embedded();
    let map = river(false);
    let mut look = shipped();
    // One colour under one layer of small waves, so that the picture holds enough of them for a mean.
    look.shallow = look.deep;
    (look.murk, look.swell.slope, look.fronts.amount) = (0.0, 0.0, 0.0);
    look.ripple.tile_m = 5.0;
    let period = f64::from(look.flow.period_s);
    let most = look.glint.max;
    let sky = look.sky;
    for (name, part, max) in [
        ("clear_day", 0.5, 0.0),
        ("clear_day", 0.5, most),
        ("clear_day", 0.5, 0.05),
        ("clear_day", 0.25, most),
        ("low_dusk", 0.5, most),
        ("overcast", 0.5, most),
    ] {
        look.glint.max = max;
        // Without a glint without a sky too: what is left is the light on the slopes of the waves.
        look.sky = sky;
        if max == 0.0 {
            (look.sky.base, look.sky.gain) = (0.0, 0.0);
        }
        let light = Lighting::from_params(&lights.preset(name).unwrap().light);
        r.set_lighting(light);
        let to_eye = look_at_the_middle(&mut r, &light, 60.0);
        let img = picture(&mut r, &map, Some(look.clone()), part * period);
        let linear = |p: &[u8]| {
            Vec3::from_array(std::array::from_fn(|k| {
                sf_render::grade::srgb8_to_linear(p[k])
            }))
        };
        let drawn: Vec<Vec3> = img.pixels.chunks_exact(4).map(linear).collect();
        let told: Vec<Vec3> = sf_render::water::open_water(&look, &light, to_eye, 12.0, 2)
            .into_iter()
            .map(|c| c.min(Vec3::ONE))
            .collect();
        let ((drawn, wide), (told, told_wide)) = (mean_and_spread(&drawn), mean_and_spread(&told));
        println!(
            "{name} {part} {max}: drawn {drawn:.4} spread {wide:.4}, told {told:.4} spread {told_wide:.4}"
        );
        let off = (drawn / told - Vec3::ONE).abs().max_element();
        assert!(off < 0.06, "{name}: {drawn}, told {told}");
        let off = (wide / told_wide - 1.0).abs();
        assert!(
            off < 0.08,
            "{name} {part} {max}: spread {wide}, told {told_wide}"
        );
    }
}

/// Where a pixel is larger than a ripple the sun is gone from the water, so that it does not flicker; close by it is there.
#[test]
fn the_sun_is_gone_from_ripples_smaller_than_a_pixel() {
    let mut r = renderer();
    let light = Lighting::from_params(
        &sf_data::light_look::LightLook::embedded()
            .preset("clear_day")
            .unwrap()
            .light,
    );
    r.set_lighting(light);
    let map = river(false);
    let mut dull = shipped();
    dull.glint.max = 0.0;
    let mut differ = |back| {
        look_at_the_middle(&mut r, &light, back);
        let with = picture(&mut r, &map, Some(shipped()), 1.0);
        let without = picture(&mut r, &map, Some(dull.clone()), 1.0);
        (0..(SIZE * SIZE) as usize)
            .filter(|&i| !same(&with, &without, i))
            .count()
    };
    let (near, far) = (differ(60.0), differ(1200.0));
    println!("pixels with sun: {near} close by, {far} far off");
    assert!(near > 10_000);
    assert_eq!(far, 0);
}

/// Beside the deck of a bridge the water is darker than further off.
#[test]
fn the_water_is_dark_beside_the_deck() {
    let mut r = renderer();
    let img = picture(&mut r, &river(true), Some(still()), 0.0);
    let mean = |from: f32, to: f32| {
        let at = places().filter(|(_, x, z)| (from..to).contains(&x.abs()) && z.abs() < 5.0);
        let light: Vec<f32> = at.map(|(i, ..)| luma(px(&img, i))).collect();
        light.iter().sum::<f32>() / light.len() as f32
    };
    let (beside, off) = (mean(4.1, 4.3), mean(8.0, 10.0));
    println!("beside the deck {beside:.1}, off it {off:.1}");
    assert!(beside < 0.8 * off, "{beside} against {off}");
}

/// The bed's own water shows nowhere beside the moving one: with a bed of another colour it is the same picture.
#[test]
fn nothing_of_the_water_of_the_bed_shows() {
    let mut r = renderer();
    let map = river(true);
    let first = picture(&mut r, &map, Some(shipped()), 0.0);
    r.set_terrain_looks(Some(other_bed()));
    let other = picture(&mut r, &map, Some(shipped()), 0.0);
    let far = places()
        .filter(|(i, ..)| {
            let (a, b) = (px(&first, *i), px(&other, *i));
            (0..3).any(|k| (a[k] - b[k]).abs() > 8.0)
        })
        .count();
    println!("{far} pixels show the bed");
    assert_eq!(far, 0);
}

/// Where nothing was explored the water is shroud, as the ground is; where it is seen it is the picture without fog.
#[test]
fn the_shroud_and_the_fog_lie_over_the_water() {
    let mut r = renderer();
    let map = river(false);
    let clear = picture(&mut r, &map, Some(shipped()), 1.0);
    let shading = FogShading {
        dim: 0.5,
        tint: [0.1, 0.1, 0.1],
        shroud: [0.3, 0.0, 0.3],
    };
    let fog = |r: &mut Renderer, texel: [u8; 2]| {
        let texels = texel.repeat((CELLS * CELLS) as usize);
        assert!(r.set_fog((CELLS, CELLS), &texels, shading));
        r.render_to_image().unwrap()
    };
    let dark = fog(&mut r, [0, 0]);
    let one = &dark.pixels[..4];
    assert!(
        dark.pixels.chunks_exact(4).all(|p| p == one),
        "all of it is shroud"
    );
    let fogged = fog(&mut r, [255, 0]);
    let changed = places()
        .filter(|(_, _, z)| z.abs() < 6.0)
        .filter(|(i, ..)| !same(&fogged, &clear, *i))
        .count();
    assert!(changed > 100_000, "{changed}");
    // Fully seen is the clear picture, up to the rounding of one level in a few bytes. The fog mixes twice with a weight of 1,
    // and `mix(a, b, 1)` may be worked out as `a + (b - a)`, which is not always `b` to the last bit. On the land that never
    // reaches a byte, but the water is laid over the bed after it, and there a colour can lie right between two levels
    // (measured: 6 bytes of 921600, all on water).
    let seen = fog(&mut r, [255, 255]);
    let off = seen
        .pixels
        .iter()
        .zip(&clear.pixels)
        .filter(|(a, b)| a != b)
        .count();
    let on_land = places()
        .filter(|(i, _, z)| z.abs() > 10.0 && !same(&seen, &clear, *i))
        .count();
    // The bank of low water slopes: there a pixel may round the other way too.
    assert!(
        on_land <= 4,
        "the ground itself is the clear picture: {on_land}"
    );
    let worst = seen
        .pixels
        .iter()
        .zip(&clear.pixels)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert!(
        off <= 16 && worst <= 1,
        "seen: {off} bytes off by up to {worst}"
    );
}

/// The debug views of the terrain show its bed: the water is not drawn over them.
#[test]
fn a_debug_view_shows_the_bed() {
    let mut r = renderer();
    picture(&mut r, &river(false), Some(shipped()), 0.0);
    assert!(r.draw_stats().water_draw_calls > 0);
    for view in [
        DebugView {
            lod_tint: true,
            ..DebugView::default()
        },
        DebugView {
            grid_alpha: 1.0,
            ..DebugView::default()
        },
    ] {
        r.set_debug_view(view);
        r.render_to_image().unwrap();
        assert_eq!(r.draw_stats().water_draw_calls, 0, "{view:?}");
    }
}

/// The pipeline comes along with a new sample count, and 4 samples show the same water.
#[test]
fn the_water_is_drawn_with_four_samples_too() {
    let mut r = renderer();
    let map = river(false);
    let one = picture(&mut r, &map, Some(still()), 0.0);
    if r.set_msaa(4) != 4 {
        println!("the adapter has no 4 samples");
        return;
    }
    let four = r.render_to_image().unwrap();
    for (i, ..) in places().filter(|(_, _, z)| z.abs() < 5.0) {
        let (a, b) = (px(&one, i), px(&four, i));
        assert!((0..3).all(|k| (a[k] - b[k]).abs() <= 1.0), "{a:?} {b:?}");
    }
}

/// The water ends where the one line of the shore says, which the bed and the mud follow too, beside a bridge as well.
#[test]
fn the_water_ends_on_the_line_of_the_shore() {
    let mut r = renderer();
    let map = river(true);
    let mut look = still();
    (look.hull.foam, look.line.tear_m) = (0.0, 0.0);
    let line = ShoreLine::new(map.terrain().unwrap(), WATER, &[BRIDGE], &look.line);
    // The same ground with the water on it in two colours: what differs is water.
    let one = picture(&mut r, &map, Some(look.clone()), 0.0);
    look.deep = [230, 40, 180];
    look.shallow = look.deep;
    let two = picture(&mut r, &map, Some(look), 0.0);
    let mid = SIDE as f32 / 2.0;
    let (mut wet, mut land, mut wrong) = (0, 0, 0);
    for (i, x, z) in places().filter(|p| p.1.abs() > 4.5) {
        let out = line.at(mid + x, mid + z);
        // The edge is 0.125 m soft each way.
        if out.abs() < 0.25 {
            continue;
        }
        let drawn = !same(&one, &two, i);
        wet += u32::from(out > 0.0);
        land += u32::from(out < 0.0);
        wrong += u32::from(drawn != (out > 0.0));
    }
    assert!(wet > 50_000 && land > 10_000, "{wet}, {land}");
    assert_eq!(wrong, 0, "of {}", wet + land);
}

/// A float of a bridge has foam round it (WP11.19c, `hull.foam`): switching it off changes pixels, and only within `hull.width_m` of a float
/// (with a little for the soft end of the foam). The floats are the ones `sf_render::bridge` places, which the ground makes the foam from.
#[test]
fn a_float_has_foam_round_it() {
    let mut r = renderer();
    let map = river(true);
    let hulls: Vec<_> = sf_render::bridge::parts(map.terrain().unwrap(), BRIDGE, WATER)
        .iter()
        .filter_map(|p| p.hull())
        .collect();
    assert!(!hulls.is_empty(), "the bridge has floats");
    let mut look = still();
    assert!(
        look.hull.foam > 0.0,
        "the shipped look has foam round floats"
    );
    let with = picture(&mut r, &map, Some(look.clone()), 0.0);
    look.hull.foam = 0.0;
    let without = picture(&mut r, &map, Some(look.clone()), 0.0);
    let mid = SIDE as f32 / 2.0;
    let (mut near, mut far) = (0, 0);
    for (_, x, z) in places().filter(|&(i, ..)| !same(&with, &without, i)) {
        let p = [mid + x, mid + z];
        let out = hulls.iter().map(|[min, max]| {
            let o = [0, 1].map(|k| (min[k] - p[k]).max(p[k] - max[k]));
            o[0].max(0.0).hypot(o[1].max(0.0))
        });
        let off = out.fold(f32::MAX, f32::min);
        if off <= look.hull.width_m + 0.6 {
            near += 1;
        } else {
            far += 1;
        }
    }
    assert!(near > 100, "{near} pixels of foam round the floats");
    assert_eq!(far, 0, "pixels of foam that lie far from every float");
}

/// A bed that was worked out before is the one the ground is made with, and serves that ground alone: the next one has its own. One that was made with
/// other numbers is not used.
#[test]
fn a_bed_that_is_given_serves_one_ground() {
    let mut r = renderer();
    let types = TerrainTypes::embedded();
    let bed_of = |map: &Map| WaterBed::new(map, &types, &shipped()).map(Arc::new);
    let (bridge, open) = (river(true), river(false));
    let own = picture(&mut r, &bridge, Some(shipped()), 0.0);
    r.set_terrain_bed(bed_of(&bridge));
    assert!(own == picture(&mut r, &bridge, Some(shipped()), 0.0));
    // The bed of another map shows: it is the given one that is drawn.
    r.set_terrain_bed(bed_of(&open));
    assert!(own != picture(&mut r, &bridge, Some(shipped()), 0.0));
    assert!(own == picture(&mut r, &bridge, Some(shipped()), 0.0));
    let flat = picture(&mut r, &bridge, Some(level(shipped())), 0.0);
    r.set_terrain_bed(bed_of(&bridge));
    assert!(flat == picture(&mut r, &bridge, Some(level(shipped())), 0.0));
}

/// The planks make room for the kit only where the water lies low: with level water, without water and without the splat the deck is the old
/// painted one, beam and all.
#[test]
fn the_deck_is_painted_for_the_kit_only_over_low_water() {
    let mut r = renderer();
    let map = river(true);
    let none = picture(&mut r, &map, None, 0.0);
    let flat = picture(&mut r, &map, Some(level(shipped())), 0.0);
    let low = picture(&mut r, &map, Some(shipped()), 0.0);
    let differs = |a: &Rgba8, b: &Rgba8| {
        let on_deck = places().filter(|(_, x, z)| x.abs() < 3.9 && z.abs() < 6.5);
        let far = |i: usize| (0..3).any(|k| (px(a, i)[k] - px(b, i)[k]).abs() > 1.0);
        on_deck.filter(|p| far(p.0)).count()
    };
    assert_eq!(differs(&none, &flat), 0);
    assert!(differs(&none, &low) > 500, "{}", differs(&none, &low));
    r.set_terrain_splat(None);
    let bare = picture(&mut r, &map, None, 0.0);
    assert!(bare == picture(&mut r, &map, Some(shipped()), 0.0));
}

/// The bank of low water is dark mud: along the water the land is much darker than away from it, on both sides of the river, so it is not the light
/// on its slope that does it.
#[test]
fn the_bank_of_low_water_is_dark_mud() {
    let mut r = renderer();
    let map = river(false);
    let look = shipped();
    let bed = WaterBed::new(&map, &TerrainTypes::embedded(), &look).unwrap();
    let img = picture(&mut r, &map, Some(look), 0.0);
    let middle = SIDE as f32 / 2.0;
    // Of the north and of the south side: the light of the bank and of the land, and how many pixels.
    let mut sides = [[(0.0_f32, 0.0_f32); 2]; 2];
    for (i, x, z) in places() {
        let out = bed.line().at(x + middle, z + middle);
        let of = match out {
            _ if (-0.9..-0.4).contains(&out) => 0,
            _ if out < -3.5 => 1,
            _ => continue,
        };
        let (light, n) = &mut sides[usize::from(z > 0.0)][of];
        (*light, *n) = (*light + luma(px(&img, i)), *n + 1.0);
    }
    for (side, [bank, land]) in ["north", "south"].iter().zip(sides) {
        assert!(
            bank.1 > 2000.0 && land.1 > 2000.0,
            "{side}: {bank:?} {land:?}"
        );
        let share = (bank.0 / bank.1) / (land.0 / land.1);
        println!("{side}: the bank has {share:.2} of the light of the land");
        assert!(share < 0.8, "{side}: {share}");
    }
}

/// A boat keeps its contact shadow when the camera is far off: low water writes its depth a little nearer than it lies, and the shadow lies as much
/// nearer. As many pixels change by it as on the dry ground of the same place.
#[test]
fn a_boat_on_low_water_has_its_shadow_from_afar() {
    let [w, h] = [1280, 720];
    let mut r = renderer_of(w, h);
    let map = map_of_the_game("m2");
    let bed = WaterBed::new(&map, &TerrainTypes::embedded(), &shipped()).unwrap();
    // Open water north of the south bridge.
    let at = [224.0_f32, 300.0];
    assert!(bed.line().at(at[0], at[1]) > 5.0);
    let place = sf_math::Vec2::new(
        sf_math::render_bridge::metres_to_cells(at[0]),
        sf_math::render_bridge::metres_to_cells(at[1]),
    );
    let facing = sf_math::Facing::new(20);
    let boat = Motion::from_fixed(0, 0, place, place, facing, facing)
        .with_id(UnitId::from_parts(1, 0))
        .with_shadow_class(ShadowClass::Vessel);
    let look = sf_data::shadow_look::ShadowLook::embedded();
    for zoom in [0.3, 0.6] {
        let cam = camera_of_the_game(&map, [w, h], at.map(f64::from), zoom);
        r.set_view_proj(cam.view_proj());
        let frustum = Frustum::from_view_proj(cam.view_proj());
        let mut shadowed = |water: Option<WaterLook>, ground: &dyn Ground| {
            let pictures = [true, false].map(|enabled| {
                // The length and the width of a gunboat, low, so that it hides little of its shadow.
                let style = "(palette: [(name: \"a\", srgb: (186, 190, 218))],
                    shapes: [(mesh: Cube, size: (12.0, 0.4, 3.5))])";
                let size = (map.width() as f32, map.height() as f32);
                let mut inst = Instancer::new(Style::from_ron(style).unwrap(), size);
                inst.set_height_range(-1.0, 1.0);
                inst.set_shadow_look(sf_data::shadow_look::ShadowLook { enabled, ..look });
                inst.update_tick([boat]);
                inst.build_frame_on(&FrameView::models_only(&frustum, 0.0), ground);
                r.upload_units(&inst);
                picture(&mut r, &map, water.clone(), 0.0)
            });
            (0..(w * h) as usize)
                .filter(|i| !same(&pictures[0], &pictures[1], *i))
                .count()
        };
        let low = shadowed(
            Some(shipped()),
            &TerrainGround::with_water(&map, Some(&bed)),
        );
        let dry = shadowed(None, &TerrainGround::new(&map));
        println!(
            "zoom {zoom}: the shadow of a boat changes {low} pixels on low water, {dry} on dry ground"
        );
        assert!(
            dry > 100 && low * 10 > dry * 7,
            "zoom {zoom}: {low} and {dry}"
        );
    }
}

/// The open water is drawn before the ground, so that its bed is not worked out. It can be because it is opaque in every pixel, however large: what
/// lies behind the ground never comes through, and the picture is the one of water that is drawn last.
#[test]
fn the_open_water_goes_before_the_ground() {
    let mut r = renderer();
    // The colour behind the ground never comes through, also where a pixel is metres: the open water is opaque. With pixels of 10 m the ones of the
    // river have their middle 3 m from its shore, well within half a pixel.
    let river = river(false);
    let sea = sea();
    let views = [(&river, 10.0), (&sea, 3.0), (&sea, 0.5)];
    for (map, px_m) in views {
        picture(&mut r, map, Some(shipped()), 0.0);
        look_down(&mut r, px_m);
        let pictures = [[255, 0, 255], [0, 255, 0]].map(|colour| {
            r.set_background(colour);
            r.render_to_image().unwrap()
        });
        let half = SIDE as f32 / 2.0 - 1.0;
        let holes = places()
            .map(|(i, x, z)| (i, x * px_m * PX_PER_M, z * px_m * PX_PER_M))
            .filter(|(i, x, z)| {
                x.abs().max(z.abs()) < half - 2.0 * px_m && !same(&pictures[0], &pictures[1], *i)
            })
            .count();
        assert_eq!(holes, 0, "{px_m} m a pixel");
    }
    look_down(&mut r, 1.0 / PX_PER_M);
    let first = r.render_to_image().unwrap();
    let calls = r.draw_stats().water_draw_calls;
    r.draw_open_water_last(true);
    assert!(first == r.render_to_image().unwrap());
    assert_eq!(r.draw_stats().water_draw_calls, calls);
    assert!(calls >= 2, "{calls}: the open water and the edge");
}
