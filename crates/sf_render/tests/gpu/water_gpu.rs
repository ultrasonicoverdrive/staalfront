//! Moving water (WP11.19a) in the picture: `water.wgsl` over the bed that `terrain.wgsl` draws. It covers the water and nothing
//! else, not the land and not the deck of a bridge; the same time is the same picture; the ripples go down the current and
//! the lines of foam run in to the shore; the shroud lies over it as over the ground; without a look, or without the splat, not
//! a pixel differs from before.
//!
//! Same adapter rules as `terrain_types_screenshot.rs`. One renderer a test, used again for its next picture.

use std::path::PathBuf;
use std::sync::LazyLock;

use glam::Vec3;
use glam::camera::rh;
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_data::terrain_weights::WeightMask;
use sf_render::image::Rgba8;
use sf_render::terrain_look::TerrainLooks;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::water::WaterLook;
use sf_render::{DebugView, FogShading, GpuOptions, Renderer};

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
    let mut r = if std::env::var("SF_TEST_GPU").as_deref() == Ok("hardware") {
        Renderer::headless(SIZE, SIZE, &GpuOptions::test_hardware())
    } else {
        Renderer::headless(SIZE, SIZE, &GpuOptions::software()).or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(SIZE, SIZE, &GpuOptions::test_hardware())
        })
    }
    .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_terrain_splat_weights(Some(WeightMask::from_raw(
        SIDE,
        SIDE,
        vec![0; (SIDE * SIDE * 4) as usize],
    )));
    r.set_terrain_splat(Some(SPLAT.clone()));
    let mid = SIDE as f32 / 2.0;
    let eye = Vec3::new(mid, 50.0, mid);
    let view = rh::view::look_at_mat4(eye, Vec3::new(mid, 0.0, mid), Vec3::NEG_Z);
    let half = SIZE as f32 / PX_PER_M / 2.0;
    let proj = rh::proj::directx::orthographic(-half, half, -half, half, 1.0, 100.0);
    r.set_view_proj(proj * view);
    r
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

/// A shore that is a straight line: neither the border nor its torn edge wanders.
fn straight_shore() -> TerrainLooks {
    changed(&[
        ("wobble_m: 0.7,", "wobble_m: 0.0,"),
        ("ragged_m: 0.45,", "ragged_m: 0.0,"),
    ])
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

/// The water covers the river and only it: past the 2 m that the line of the shore may wander not a pixel of the land differs, the
/// deck of a bridge is untouched, and all open water is another picture than the flat look.
#[test]
fn the_water_covers_the_river_and_nothing_else() {
    let mut r = renderer();
    let map = river(true);
    let flat = picture(&mut r, &map, None, 0.0);
    assert_eq!(r.draw_stats().water_draw_calls, 0);
    let moving = picture(&mut r, &map, Some(shipped()), 0.0);
    assert!(r.draw_stats().water_draw_calls > 0);
    let (mut land, mut deck, mut open, mut covered) = (0, 0, 0, 0);
    for (i, x, z) in places() {
        let changed = !same(&flat, &moving, i);
        if z.abs() > 10.0 {
            land += u32::from(changed);
        } else if x.abs() < 3.9 && z.abs() < 6.5 {
            deck += u32::from(changed);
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
    picture(&mut r, &dry, Some(shipped()), 0.0);
    assert_eq!(
        (r.terrain_water_bytes(), r.draw_stats().water_draw_calls),
        (0, 0)
    );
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

/// The bed's own foam lies still, so it is not drawn under moving water: the picture is the one of a bed that never had any.
#[test]
fn no_foam_lies_still_under_the_moving_water() {
    let mut r = renderer();
    let map = river(false);
    let with = picture(&mut r, &map, Some(still()), 0.0);
    let text = include_str!("../../../../assets/config/terrain_look.ron");
    assert_eq!(text.matches("shore_amount: 0.58,").count(), 1);
    let bare = text.replace("shore_amount: 0.58,", "shore_amount: 0.0,");
    r.set_terrain_looks(Some(TerrainLooks::from_ron(&bare).unwrap()));
    let never = picture(&mut r, &map, Some(still()), 0.0);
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
    let way = sf_render::water_map::build(layer, WATER, &[BRIDGE])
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

/// The lines of foam lie along the shore and run in to it, on both banks, at their speed.
#[test]
fn the_foam_runs_in_to_both_shores() {
    let mut r = renderer();
    r.set_terrain_looks(Some(straight_shore()));
    let map = river(false);
    let mut look = still();
    look.fronts.amount = 1.0;
    look.fronts.share = 1.0;
    look.fronts.reach_m = 6.0;
    let (spacing, speed) = (look.fronts.spacing_m, look.fronts.speed);
    // The mean light at each distance from a bank, and the lightest one between one and two spacings out.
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
            .filter(|&k| (spacing..2.0 * spacing).contains(&place(k)))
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
        assert!((a - 1.5 * spacing).abs() < 0.12, "{a}");
        assert!((a - b - 2.0 * speed).abs() < 0.12, "{a} to {b}");
    }
}

/// Outside the edge a dark line runs along the bank, `wet_m` wide and nowhere else; the edge itself is over in a few pixels.
#[test]
fn the_bank_is_dark_and_wet_along_the_edge_and_the_edge_is_crisp() {
    let mut r = renderer();
    r.set_terrain_looks(Some(straight_shore()));
    let map = river(false);
    // White water, so that every pixel in between the bank and the water is a pixel of the edge.
    let mut look = still();
    (look.deep, look.shallow, look.edge.light) = ([255; 3], [255; 3], 1.0);
    let wet = picture(&mut r, &map, Some(look.clone()), 0.0);
    look.edge.wet = 0.0;
    let dry = picture(&mut r, &map, Some(look.clone()), 0.0);
    let full = luma(px(&dry, (SIZE * SIZE / 2 + SIZE / 2) as usize));
    let (mut line, mut edge) = (0u32, 0u32);
    for (i, x, z) in places() {
        let (a, b) = (luma(px(&wet, i)), luma(px(&dry, i)));
        assert!(a <= b + 1.0, "lighter at {x:.2}, {z:.2}: {b} to {a}");
        if a < b - 2.0 {
            assert!((7.0..10.0).contains(&z.abs()), "wet at {x:.2}, {z:.2}");
            line += 1;
        }
        edge += u32::from((0.35 * full..0.95 * full).contains(&b));
    }
    // Two banks, SIZE columns each.
    let metres = |n: u32| n as f32 / (2 * SIZE) as f32 / PX_PER_M;
    let (line, edge) = (metres(line), metres(edge));
    println!("the wet line is {line:.2} m wide, the edge {edge:.2} m");
    assert!((0.25..0.75).contains(&line), "{line}");
    assert!((0.05..0.3).contains(&edge), "{edge}");
}

/// In the light of a low sun no wave turns blue: its far side keeps a share of the sun. The control has the waves take all of it.
#[test]
fn a_low_sun_makes_no_dents_in_the_water() {
    let mut r = renderer();
    let lights = sf_data::light_look::LightLook::embedded();
    let light = |name: &str| sf_render::scene::Lighting::from_params(&lights.preset(name).unwrap().light);
    let map = river(false);
    let mut look = shipped();
    (look.sky.base, look.sky.gain, look.glint.max, look.fronts.amount) = (0.0, 0.0, 0.0, 0.0);
    let mut blue = |light, full_sun| {
        look.full_sun = full_sun;
        r.set_lighting(light);
        let img = picture(&mut r, &map, Some(look.clone()), 1.0);
        let open = places().filter(|(_, _, z)| z.abs() < 6.0);
        open.filter(|(i, ..)| {
            let [red, _, blue] = px(&img, *i);
            blue > red
        })
        .count()
    };
    let dusk = light("low_dusk");
    let (now, all) = (blue(dusk, shipped().full_sun), blue(dusk, 0.05));
    println!("blue pixels at low dusk: {now}, with all of the slope {all}");
    assert!(all > 500, "the control has no blue: {all}");
    assert_eq!(now, 0);
}

/// By day the waves take the sun with all of their slope: the number for a low sun changes nothing there.
#[test]
fn the_light_of_the_day_keeps_all_of_the_waves() {
    let mut r = renderer();
    let lights = sf_data::light_look::LightLook::embedded();
    let day = &lights.preset("clear_day").unwrap().light;
    r.set_lighting(sf_render::scene::Lighting::from_params(day));
    let map = river(false);
    let now = picture(&mut r, &map, Some(shipped()), 1.0);
    let mut look = shipped();
    look.full_sun = 0.05;
    assert!(now == picture(&mut r, &map, Some(look), 1.0));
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
    // Fully seen is the clear picture; the filtered fog texture may be one ulp short of 1, which moves a
    // handful of pixels by one level (measured: 4 of 230400 on both adapters).
    let seen = fog(&mut r, [255, 255]);
    let off = seen
        .pixels
        .iter()
        .zip(&clear.pixels)
        .filter(|(a, b)| a != b)
        .count();
    let worst = seen
        .pixels
        .iter()
        .zip(&clear.pixels)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert!(
        off <= 64 && worst <= 1,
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
