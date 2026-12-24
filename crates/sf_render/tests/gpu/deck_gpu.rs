//! The deck of a bridge (WP11.18c4) in the picture: planks across the bridge whichever way it runs, a crisp edge on the line of
//! its cells, a beam only where water is beside it, wheel lanes over the planks, and not a pixel of the ground further off
//! than the two metres its cells reach. Without its tile a bridge is the painted look as before.
//!
//! Same adapter rules as `terrain_types_screenshot.rs`.

use std::path::PathBuf;
use std::sync::LazyLock;

use glam::Vec3;
use glam::camera::rh;
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_data::terrain_weights::WeightMask;
use sf_render::image::Rgba8;
use sf_render::scene::Lighting;
use sf_render::terrain_look::TerrainLooks;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet, srgb_to_linear};
use sf_render::{GpuOptions, Renderer};

const SIZE: u32 = 480;
/// Pixels per metre: the pictures show 24 m each way, from straight above round the middle of the map.
const PX_PER_M: f32 = 20.0;
const CELLS: u32 = 16;
const SIDE: u32 = CELLS * 4;
const GRASS: u8 = 0;
const ROAD: u8 = 1;
const WATER: u8 = 2;
const ROCK: u8 = 3;
const ORE: u8 = 4;
const BRIDGE: u8 = 5;

static SPLAT: LazyLock<SplatSet> = LazyLock::new(|| {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    SplatSet::load(&assets, SPLAT_MANIFEST_PATH).expect("the splat tiles")
});

/// A bridge two cells wide (28 to 36 m across the map) and six long (20 to 44 m) with `beside` along it and `ends` past it.
fn bridge(along_x: bool, beside: u8, ends: u8) -> Map {
    let ids = (0..CELLS * CELLS)
        .map(|i| {
            let (x, z) = (i % CELLS, i / CELLS);
            let (t, a) = if along_x { (x, z) } else { (z, x) };
            match ((5..11).contains(&t), (7..9).contains(&a)) {
                (true, true) => BRIDGE,
                (true, false) => beside,
                (false, _) => ends,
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

/// The shipped looks with one number of the deck changed.
fn looks(from: &str, to: &str) -> TerrainLooks {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/config/terrain_look.ron"
    );
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(text.matches(from).count(), 1, "{from}");
    TerrainLooks::from_ron(&text.replace(from, to)).unwrap()
}

fn renderer(size: u32) -> Renderer {
    if std::env::var("SF_TEST_GPU").as_deref() == Ok("hardware") {
        Renderer::headless(size, size, &GpuOptions::test_hardware())
    } else {
        Renderer::headless(size, size, &GpuOptions::software()).or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(size, size, &GpuOptions::test_hardware())
        })
    }
    .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

fn picture(map: &Map, set: SplatSet, looks: Option<TerrainLooks>) -> Rgba8 {
    let mut r = renderer(SIZE);
    r.set_scene(&[]);
    r.set_terrain_looks(looks);
    r.set_terrain_splat_weights(Some(WeightMask::from_raw(
        SIDE,
        SIDE,
        vec![0; (SIDE * SIDE * 4) as usize],
    )));
    r.set_terrain_splat(Some(set));
    r.set_terrain(map);
    let mid = SIDE as f32 / 2.0;
    let eye = Vec3::new(mid, 50.0, mid);
    let view = rh::view::look_at_mat4(eye, Vec3::new(mid, 0.0, mid), Vec3::NEG_Z);
    let half = SIZE as f32 / PX_PER_M / 2.0;
    let proj = rh::proj::directx::orthographic(-half, half, -half, half, 1.0, 100.0);
    r.set_view_proj(proj * view);
    r.render_to_image().expect("render")
}

fn shipped(map: &Map) -> Rgba8 {
    picture(map, SPLAT.clone(), None)
}

/// Every pixel with its place in metres from the middle of the map: along the bridge and across it.
fn places(along_x: bool) -> impl Iterator<Item = (usize, f32, f32)> {
    (0..SIZE * SIZE).map(move |i| {
        let m = |v: u32| (v as f32 + 0.5) / PX_PER_M - SIZE as f32 / PX_PER_M / 2.0;
        let (x, z) = (m(i % SIZE), m(i / SIZE));
        let (t, a) = if along_x { (x, z) } else { (z, x) };
        (i as usize, t, a)
    })
}

fn px(img: &Rgba8, i: usize) -> [f32; 3] {
    std::array::from_fn(|k| f32::from(img.pixels[i * 4 + k]))
}

fn luma(p: [f32; 3]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

/// Walking along the bridge one steps from plank to plank; walking across it one follows them.
#[test]
fn the_planks_lie_across_the_bridge() {
    for along_x in [true, false] {
        let img = shipped(&bridge(along_x, WATER, ROAD));
        let (to_x, to_z) = (1usize, SIZE as usize);
        let (next_along, next_across) = if along_x { (to_x, to_z) } else { (to_z, to_x) };
        let (mut along, mut across) = (0.0, 0.0);
        for (i, t, a) in places(along_x) {
            if t.abs() < 9.0 && a.abs() < 2.8 {
                let l = luma(px(&img, i));
                along += (l - luma(px(&img, i + next_along))).abs();
                across += (l - luma(px(&img, i + next_across))).abs();
            }
        }
        assert!(
            along >= 1.4 * across,
            "along x {along_x}: steps along {along:.0}, across {across:.0}"
        );
    }
}

/// Over water the deck ends on the line of its cells: 15 cm inside it is timber, 15 cm outside water, which has little red.
#[test]
fn the_deck_ends_on_the_line_of_its_cells() {
    let img = shipped(&bridge(true, WATER, ROAD));
    let (mut wrong, mut n) = (0, 0);
    for (i, t, a) in places(true) {
        let from_edge = a.abs() - 4.0;
        if t.abs() < 9.0 && (0.15..0.6).contains(&from_edge.abs()) {
            let [r, _, b] = px(&img, i);
            n += 1;
            wrong += u32::from((r > 0.8 * b) != (from_edge < 0.0));
        }
    }
    assert!(n > 10_000 && wrong * 200 <= n, "{wrong} of {n}");
}

/// Under the torn ends on land lies the ground of the cells beside, all over: no black hole where their narrow blend has ended, and
/// no water at the corners, which has little red.
#[test]
fn no_hole_shows_at_the_torn_ends() {
    for (along_x, ends) in [ROAD, GRASS, ROCK, ORE]
        .into_iter()
        .flat_map(|ends| [(true, ends), (false, ends)])
    {
        let img = shipped(&bridge(along_x, WATER, ends));
        let dark = places(along_x)
            .filter(|(_, t, a)| (10.6..12.0).contains(&t.abs()) && a.abs() < 3.0)
            .filter(|(i, ..)| luma(px(&img, *i)) < 8.0)
            .count();
        assert!(
            dark == 0,
            "along x {along_x}, ends {ends}: {dark} black pixels"
        );
        let water = places(along_x)
            .filter(|(_, t, a)| (10.0..11.9).contains(&t.abs()) && a.abs() < 3.9)
            .filter(|(i, ..)| {
                let [r, _, b] = px(&img, *i);
                r <= 0.8 * b
            })
            .count();
        assert!(
            water == 0,
            "along x {along_x}, ends {ends}: {water} pixels of water"
        );
    }
}

/// CIELAB of a colour in linear light.
fn lab(l: [f32; 3]) -> [f32; 3] {
    let f = |t: f32| {
        if t > 216.0 / 24389.0 {
            t.cbrt()
        } else {
            (24389.0 / 27.0 * t + 16.0) / 116.0
        }
    };
    let x = f((0.4124 * l[0] + 0.3576 * l[1] + 0.1805 * l[2]) / 0.95047);
    let y = f(0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]);
    let z = f((0.0193 * l[0] + 0.1192 * l[1] + 0.9505 * l[2]) / 1.08883);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// The body tests (`terrain_readability.rs`) take the colours of a deck from `SplatSet::deck_texels`, a copy of `lay_deck` on
/// the processor: over the lane of a bridge, clear of the beam, the damp of the sides and the ends, the shader draws the same mean.
#[test]
fn the_deck_has_the_colour_the_body_tests_take_for_it() {
    // One lane of 6 m on this bridge of 8 m; the damp goes in to 1.23 m from the side.
    let lit = Lighting::default().lit(Vec3::Y).to_array();
    // A lift of 1 multiplies nothing: with another one the shader must follow too.
    for lift in [1.0f32, 0.8] {
        let looks = looks("lift: 1.0,", &format!("lift: {lift:.1},"));
        let texels = SPLAT.deck_texels(looks.deck().unwrap(), &looks.road().unwrap().lanes);
        let texels = texels.expect("the tile of the deck");
        let n = texels.len() as f32;
        let told: [f32; 3] =
            std::array::from_fn(|k| texels.iter().map(|t| t[k]).sum::<f32>() / n * lit[k]);
        for along_x in [true, false] {
            let img = picture(
                &bridge(along_x, WATER, ROAD),
                SPLAT.clone(),
                Some(looks.clone()),
            );
            let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
            for (i, t, a) in places(along_x) {
                if t.abs() < 9.0 && a.abs() < 2.7 {
                    for (s, c) in sum.iter_mut().zip(&img.pixels[i * 4..]) {
                        *s += srgb_to_linear(*c);
                    }
                    n += 1.0;
                }
            }
            let (drawn, told) = (lab(sum.map(|s| s / n)), lab(told));
            let off = (0..3)
                .map(|k| (drawn[k] - told[k]).powi(2))
                .sum::<f32>()
                .sqrt();
            println!(
                "lift {lift}, along x {along_x}: {drawn:.1?}, told {told:.1?}, {off:.2} dE apart"
            );
            assert!(
                off <= 2.0,
                "lift {lift}, along x {along_x}: {drawn:?}, told {told:?}, {off:.2} dE apart"
            );
        }
    }
}

/// Only the chunks with a shore or a bridge are drawn with the code for them (`terrain_gpu::waterside`): the picture is the one of a
/// map drawn with that code everywhere, also where a shore begins on the border of a chunk.
#[test]
fn the_chunks_without_a_shore_need_no_code_for_it() {
    const WIDE: u32 = 24;
    // Water from the border of a chunk (8 cells) on, a bridge that ends on the next border, and every ground on dry chunks.
    let ids = (0..WIDE * WIDE)
        .map(|i| match (i % WIDE, i / WIDE) {
            (8..16, 3) => BRIDGE,
            (8..16, 0..8) => WATER,
            (_, 3) => ROAD,
            (0..12, 12..16) => ROCK,
            (2..7, 18..22) => ORE,
            _ => GRASS,
        })
        .collect();
    let side = WIDE * 4;
    let map = Map::from_parts(
        side,
        side,
        64.0,
        vec!["grass".into()],
        vec![0; ((side + 1) * (side + 1)) as usize],
        vec![0; (side * side) as usize],
    )
    .expect("map")
    .with_terrain(
        TerrainLayer::new(WIDE, WIDE, ids).expect("layer"),
        &TerrainTypes::embedded(),
    )
    .expect("terrain");
    let mut r = renderer(960);
    r.set_scene(&[]);
    let weights = (0..side * side).flat_map(|i| [0, (i % 97) as u8, 0, 0]);
    r.set_terrain_splat_weights(Some(WeightMask::from_raw(side, side, weights.collect())));
    r.set_terrain_splat(Some(SPLAT.clone()));
    r.set_terrain(&map);
    // Ruts too: they are in both.
    let use_of = |i: u32| ((i % side) % 5 * 20) as u8;
    let wear: Vec<u8> = (0..side * side).map(use_of).collect();
    let ruts = wear.iter().flat_map(|w| [*w, 200]).collect::<Vec<u8>>();
    r.write_terrain_use_rect([0, 0, side, side], &wear, &ruts);
    let mid = side as f32 / 2.0;
    let view = rh::view::look_at_mat4(
        Vec3::new(mid, 50.0, mid),
        Vec3::new(mid, 0.0, mid),
        Vec3::NEG_Z,
    );
    let proj = rh::proj::directx::orthographic(-mid, mid, -mid, mid, 1.0, 100.0);
    r.set_view_proj(proj * view);
    let mut shot = |all: bool| {
        r.draw_all_terrain_as_waterside(all);
        r.render_to_image().expect("render")
    };
    let (own, all) = (shot(false), shot(true));
    let most = |img: &Rgba8, other: &Rgba8| {
        let pairs = img.pixels.iter().zip(&other.pixels);
        pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap()
    };
    assert_eq!(most(&own, &all), 0, "the two shaders differ");
}

/// The beam lies along water only: on a bridge over dry ground its width changes nothing. Over water it is a little
/// lighter than the planks, no white line, with a dark line of shadow behind it.
#[test]
fn the_beam_lies_along_water() {
    let without = || Some(looks("beam_m: 0.33", "beam_m: 0.0"));
    let dry = bridge(true, GRASS, ROAD);
    assert!(
        shipped(&dry) == picture(&dry, SPLAT.clone(), without()),
        "a beam over dry ground"
    );
    let wet = bridge(true, WATER, ROAD);
    let (with, none) = (shipped(&wet), picture(&wet, SPLAT.clone(), without()));
    let mean = |img: &Rgba8, lo: f32, hi: f32| {
        let v: Vec<f32> = places(true)
            .filter(|(_, t, a)| t.abs() < 9.0 && (lo..hi).contains(&(4.0 - a.abs())))
            .map(|(i, ..)| luma(px(img, i)))
            .collect();
        v.iter().sum::<f32>() / v.len() as f32
    };
    let (beam, planks) = (mean(&with, 0.05, 0.28), mean(&none, 0.05, 0.28));
    assert!(
        beam >= planks * 1.15,
        "the beam {beam:.1}, planks there {planks:.1}"
    );
    let (foot, deck) = (mean(&with, 0.36, 0.5), mean(&with, 0.05, 2.0));
    assert!(foot <= 0.7 * beam, "beam {beam:.1}, its foot {foot:.1}");
    assert!(beam >= 1.05 * deck, "beam {beam:.1}, deck {deck:.1}");
    let middle = mean(&with, 1.2, 4.0);
    assert!(beam <= 1.12 * middle, "beam {beam:.1}, middle {middle:.1}");
}

/// Four metres of planks do not come back: along the bridge no shift by a tile or two gives the same planks again.
#[test]
fn the_planks_do_not_repeat() {
    let img = shipped(&bridge(true, WATER, ROAD));
    // The mean light of each line across the middle of the deck, 0.05 m apart, over 18 m.
    let mut line = vec![(0.0f32, 0u32); 360];
    for (i, t, a) in places(true) {
        if t.abs() < 9.0 && a.abs() < 3.0 {
            let l = &mut line[((t + 9.0) * PX_PER_M) as usize];
            (l.0, l.1) = (l.0 + luma(px(&img, i)), l.1 + 1);
        }
    }
    let line: Vec<f32> = line.iter().map(|(s, n)| s / *n as f32).collect();
    let mean = line.iter().sum::<f32>() / line.len() as f32;
    let alike = |shift: usize| {
        let of = |f: &dyn Fn(usize) -> f32| (0..line.len() - shift).map(f).sum::<f32>();
        let d = |i: usize| line[i] - mean;
        of(&|i| d(i) * d(i + shift))
            / (of(&|i| d(i).powi(2)) * of(&|i| d(i + shift).powi(2))).sqrt()
    };
    let (one, two) = (alike(80), alike(160));
    println!("a tile on {one:.2}, two tiles on {two:.2}");
    assert!(one.max(two) <= 0.6, "{one:.2} {two:.2}");
}

/// The wheel bands lie on the deck where the road map says, one lane on this narrow bridge, and change nothing else.
#[test]
fn the_lanes_run_over_the_deck() {
    let map = bridge(true, WATER, ROAD);
    let with = shipped(&map);
    let none = picture(
        &map,
        SPLAT.clone(),
        Some(looks(
            "worn_tint: (1.12, 1.105, 1.075)",
            "worn_tint: (1.0, 1.0, 1.0)",
        )),
    );
    // Per 0.2 m across the bridge, how much lighter the bands make it.
    let mut gain = [(0.0f32, 0u32); 20];
    for (i, t, a) in places(true) {
        if t.abs() < 9.0 && a.abs() < 3.0 {
            let g = &mut gain[(a.abs() / 0.2) as usize];
            g.0 += luma(px(&with, i)) - luma(px(&none, i));
            g.1 += 1;
        }
    }
    let gain: Vec<f32> = gain[..15].iter().map(|(s, n)| s / *n as f32).collect();
    let (best, most) = gain
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap();
    // The middle of a band lies at half the gauge, 1.05 m.
    assert!((4..=6).contains(&best) && *most >= 1.5, "{gain:?}");
    assert!(gain[13] <= 0.2 * most, "{gain:?}");
}

/// Further than two metres from the deck, half a cell, every pixel is what it is with the painted deck, and without the tile the
/// bridge is the painted one whatever the numbers of the deck say.
#[test]
fn nothing_beside_the_deck_changes() {
    let painted = || SplatSet {
        deck: None,
        ..SPLAT.clone()
    };
    for (beside, ends) in [(WATER, ROAD), (WATER, GRASS), (GRASS, WATER)] {
        let map = bridge(true, beside, ends);
        let (with, without) = (shipped(&map), picture(&map, painted(), None));
        let mut on_deck = 0;
        for (i, t, a) in places(true) {
            let off = (t.abs() - 12.0).max(0.0).hypot((a.abs() - 4.0).max(0.0));
            let same = px(&with, i) == px(&without, i);
            assert!(same || off <= 2.05, "{beside} {ends}: ({t:.2}, {a:.2})");
            on_deck += u32::from(!same && off == 0.0);
        }
        assert!(on_deck > 10_000, "the deck is not drawn: {on_deck}");
    }
    let map = bridge(true, WATER, ROAD);
    let other = Some(looks("beam_m: 0.33", "beam_m: 0.8"));
    assert!(picture(&map, painted(), None) == picture(&map, painted(), other));
}
