//! The road and the rock (WP11.18c3) in the picture: packed earth with wheel bands along it and tumbled slabs of stone, both
//! laid over the grass family by `terrain.wgsl` `eval_ground` when the splat tiles are loaded. The bands follow the road
//! whichever way it runs, the edge is frayed and does not repeat, the 4 m tiles do not show as a grid, and every other
//! ground is the same bit for bit. Without their tiles road and rock are the painted looks as before.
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
use sf_render::terrain_look::TerrainLooks;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::{GpuOptions, Renderer};

const W: u32 = 320;
const H: u32 = 320;
const GRASS: u8 = 0;
const ROAD: u8 = 1;
const WATER: u8 = 2;
const ROCK: u8 = 3;
const BRIDGE: u8 = 5;
const CELLS: u32 = 24;
const SIDE: u32 = CELLS * 4;
/// The most a field may be like itself one tile further, over what it is at other shifts; without the break it is near 1.
const GRID: f32 = 0.35;
/// Pixels per metre in the pictures from above, 32 m each way.
const PX_PER_M: u32 = 10;

static SPLAT: LazyLock<SplatSet> = LazyLock::new(|| {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    SplatSet::load(&assets, SPLAT_MANIFEST_PATH).expect("the splat tiles")
});

fn map_of(id: impl Fn(u32, u32) -> u8) -> Map {
    let ids = (0..CELLS * CELLS)
        .map(|i| id(i % CELLS, i / CELLS))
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

/// The ground of `map` from straight above round its middle. Under the grounds lies green grass alone, without fields,
/// so that what is not green is the road or the rock.
fn picture(map: &Map, set: Option<SplatSet>) -> Rgba8 {
    picture_with(map, set, None)
}

fn picture_with(map: &Map, set: Option<SplatSet>, looks: Option<TerrainLooks>) -> Rgba8 {
    let mut r = if std::env::var("SF_TEST_GPU").as_deref() == Ok("hardware") {
        Renderer::headless(W, H, &GpuOptions::test_hardware())
    } else {
        Renderer::headless(W, H, &GpuOptions::software()).or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(W, H, &GpuOptions::test_hardware())
        })
    }
    .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    let mut look = TerrainLooks::embedded().splat().unwrap().clone();
    look.repeat.vary_amount = 0.0;
    r.set_scene(&[]);
    r.set_terrain_looks(looks);
    r.set_terrain_splat_look(Some(look));
    r.set_terrain_splat_weights(Some(WeightMask::from_raw(
        SIDE,
        SIDE,
        vec![0; (SIDE * SIDE * 4) as usize],
    )));
    r.set_terrain_splat(set);
    r.set_terrain(map);
    let mid = SIDE as f32 / 2.0;
    let eye = Vec3::new(mid, 50.0, mid);
    let view = rh::view::look_at_mat4(eye, Vec3::new(mid, 0.0, mid), Vec3::NEG_Z);
    let half = W as f32 / PX_PER_M as f32 / 2.0;
    let proj = rh::proj::directx::orthographic(-half, half, -half, half, 1.0, 100.0);
    r.set_view_proj(proj * view);
    r.render_to_image().expect("render")
}

fn shipped(map: &Map) -> Rgba8 {
    picture(map, Some(SPLAT.clone()))
}

fn luma(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

fn spread(v: &[f32]) -> f32 {
    let m = v.iter().sum::<f32>() / v.len() as f32;
    (v.iter().map(|a| (a - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
}

/// Correlation of two rows of numbers, 1 = the same.
fn alike(pairs: &[(f32, f32)]) -> f32 {
    let n = pairs.len() as f32;
    let (ma, mb) = pairs
        .iter()
        .fold((0.0, 0.0), |(a, b), p| (a + p.0 / n, b + p.1 / n));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (a, b) in pairs {
        ab += (a - ma) * (b - mb);
        aa += (a - ma).powi(2);
        bb += (b - mb).powi(2);
    }
    ab / (aa * bb).sqrt()
}

/// Two cells of road through the middle of the map, along x or along z.
fn straight(along_x: bool) -> Map {
    map_of(|x, z| {
        let across = if along_x { z } else { x };
        if (11..13).contains(&across) {
            ROAD
        } else {
            GRASS
        }
    })
}

/// The wheel bands are dark ruts that run along a straight road, whichever way it lies: the mean light of a line along the road differs from
/// one line to the next more than that of a line across it.
#[test]
fn the_wheel_bands_follow_the_road() {
    for along_x in [true, false] {
        let img = shipped(&straight(along_x));
        // `t` along the road, `a` across it; the middle 6 of its 8 m, clear of the edge.
        let at = |t: u32, a: u32| {
            luma(if along_x {
                img.pixel(t, a)
            } else {
                img.pixel(a, t)
            })
        };
        let (from, to) = (W / 2 - 3 * PX_PER_M, W / 2 + 3 * PX_PER_M);
        let mean = |v: Vec<f32>| v.iter().sum::<f32>() / v.len() as f32;
        // In steps of 0.5 m, so that both ways hold the same number of pixels.
        let lines = |f: &dyn Fn(u32, u32) -> f32, n: u32| -> Vec<f32> {
            (0..n)
                .map(|i| mean((0..5).map(|k| f(i, k)).collect()))
                .collect()
        };
        let along = lines(
            &|i, k| mean((0..W).map(|t| at(t, from + i * 5 + k)).collect()),
            (to - from) / 5,
        );
        // Across the road over stretches as wide as the picture is long would be one number: take 0.5 m stretches.
        let across = lines(
            &|i, k| mean((from..to).map(|a| at(i * 5 + k, a)).collect()),
            W / 5,
        );
        let (a, c) = (spread(&along), spread(&across));
        println!("along x {along_x}: spread of the lines along the road {a:.2}, across it {c:.2}");
        assert!(a >= 4.0, "along x {along_x}: no bands ({a:.2})");
        // Water and stones lie across it in places, so the lines across are not even; the ruts still outdo them.
        assert!(a > c, "along x {along_x}: {a:.2} against {c:.2}");
        // Two dark ruts, about 1.05 m to both sides of the middle: darker than the strip between them and than the road
        // beside them. Lines of 0.5 m from -3 m on; the ruts wander, so each is the darkest line of its metre.
        let least =
            |lines: std::ops::Range<usize>| along[lines].iter().copied().fold(255.0, f32::min);
        let most = |lines: std::ops::Range<usize>| along[lines].iter().copied().fold(0.0, f32::max);
        let (left, right) = (least(2..5), least(7..10));
        let (between, beside) = (most(5..7), most(0..2).min(most(10..12)));
        println!(
            "  ruts {left:.1} and {right:.1}, between them {between:.1}, beside them {beside:.1}"
        );
        // One of the two is the deeper, and in places a rut is worn away: together they are darker than the strip.
        assert!((left + right) / 2.0 < between - 3.0);
        assert!(left < beside - 5.0 && right < beside - 5.0);
    }
}

/// How far the ground reaches over a straight border at the middle of the picture, metres, for every row; `plain` without
/// the noise of the edge.
fn border(kind: u8, plain: bool) -> Vec<f32> {
    let map = map_of(|x, _| if x < CELLS / 2 { kind } else { GRASS });
    let looks = plain.then(|| {
        let mut ron = include_str!("../../../../assets/config/terrain_look.ron").to_owned();
        for noise in ["edge_noise: 1.6", "edge_noise: 2.6"] {
            assert_eq!(ron.matches(noise).count(), 1);
            ron = ron.replace(noise, "edge_noise: 0.0");
        }
        TerrainLooks::from_ron(&ron).unwrap()
    });
    let img = picture_with(&map, Some(SPLAT.clone()), looks);
    let green = |p: [u8; 4]| i32::from(p[1]) > i32::from(p[0]) + 4;
    (0..H)
        .map(|y| {
            let own = (W / 2 - 40..W / 2 + 40)
                .filter(|&x| !green(img.pixel(x, y)))
                .count();
            own as f32 / PX_PER_M as f32 - 4.0
        })
        .collect()
}

/// The border of a road and of a field of rock is no line and no wave: over every stretch of 2 m it moves, and it is not
/// like itself one tile (4 m) further. It stays near the cells the game knows.
#[test]
fn the_borders_are_frayed_and_do_not_repeat() {
    for (name, kind, least) in [("road", ROAD, 0.08), ("rock", ROCK, 0.15)] {
        let edge = border(kind, false);
        let mut stretches: Vec<f32> = edge.chunks_exact(20).map(spread).collect();
        stretches.sort_by(f32::total_cmp);
        let half = stretches[stretches.len() / 2];
        let again: Vec<(f32, f32)> = edge
            .iter()
            .copied()
            .zip(edge[40..].iter().copied())
            .collect();
        let period = alike(&again);
        let far = edge.iter().fold(0.0f32, |a, e| a.max(e.abs()));
        println!(
            "{name}: moves {:.2} m over the calmest 2 m, {half:.2} over half of them; one tile further alike {period:.2}; farthest {far:.2} m",
            stretches[0]
        );
        // The noise of the edge does it: without, only the stones of the tile cut the line.
        let (moves, without) = (spread(&edge), spread(&border(kind, true)));
        println!("  over all of it {moves:.2} m, without the noise of the edge {without:.2} m");
        assert!(moves >= 1.3 * without, "{name}: {moves:.2}, {without:.2}");
        assert!(half >= least, "{name}: a line ({half:.2} m)");
        assert!(stretches[0] > 0.02, "{name}: a straight stretch");
        assert!(period < 0.5, "{name}: the edge repeats ({period:.2})");
        assert!(far <= 2.6, "{name}: {far:.2} m from its cells");
    }
}

/// Under the rock lies bare earth, up to where it ends (WP11.18c6): between its stones, from the heart of the field out to
/// half a metre before its border, no grass comes up. Until then the ground under a seam turned from earth to grass on the
/// line through the outermost cell centres, 2 m before the border.
#[test]
fn between_the_stones_of_a_rock_lies_earth_and_no_grass() {
    let img = shipped(&map_of(|x, _| if x < CELLS / 2 { ROCK } else { GRASS }));
    let share = |from_m: f32, to_m: f32| {
        let at = |m: f32| (W as f32 / 2.0 + m * PX_PER_M as f32) as u32;
        let green = (0..H)
            .flat_map(|y| (at(from_m)..at(to_m)).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = img.pixel(x, y);
                i32::from(p[1]) > i32::from(p[0]) + 4
            })
            .count();
        green as f32 / (H * (at(to_m) - at(from_m))) as f32
    };
    let (heart, rim, beside) = (share(-6.0, -2.0), share(-2.0, -0.5), share(3.0, 6.0));
    println!("green: heart {heart:.4}, rim {rim:.4}, beside the rock {beside:.4}");
    assert!(beside > 0.9, "the grass beside it is green: {beside}");
    assert!(heart < 0.001, "{heart}");
    assert!(rim < 0.001, "{rim}");
}

/// The rock with seams as wide as the look allows and `gone` of the stones gone in them.
fn wide_seams(gone: &str) -> Rgba8 {
    let shipped = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/config/terrain_look.ron"),
    )
    .unwrap();
    let numbers = "half: 0.03, soft: 0.28, piece_m: 7.0, gone: 0.80,";
    assert_eq!(shipped.matches(numbers).count(), 1);
    let text = shipped.replace(
        numbers,
        &format!("half: 0.3, soft: 0.28, piece_m: 7.0, gone: {gone},"),
    );
    let looks = TerrainLooks::from_ron(&text).unwrap();
    picture_with(&map_of(|_, _| ROCK), Some(SPLAT.clone()), Some(looks))
}

/// Which pixels are stone and not the dark earth of a seam.
fn stone_of(img: &Rgba8) -> Vec<bool> {
    (0..W * H)
        .map(|i| luma(img.pixel(i % W, i / W)) > 75.0)
        .collect()
}

/// Where two patches of the rock tile meet in a seam, a slab that lies in one of them only stays whole (WP11.18c6), so
/// less of the earth lies bare. When the patches were mixed first, the slab ended on the line where they meet (0.105 of the
/// picture was earth, 0.054 now).
#[test]
fn a_slab_in_a_seam_stays_whole_where_patches_meet() {
    let stone = stone_of(&wide_seams("0.55"));
    let earth = stone.iter().filter(|s| !**s).count() as f32 / stone.len() as f32;
    println!("earth {earth:.4}");
    assert!((0.03..0.075).contains(&earth), "{earth}");
}

/// The sides of a seam are torn finely (WP11.18c6), so that they do not cut a slab along a straight line: they are half as
/// long again as with the one coarse noise along the axes of the map (7,070 pixels, 10,390 now).
#[test]
fn the_sides_of_a_seam_are_torn() {
    let stone = stone_of(&wide_seams("1.0"));
    let at = |x: u32, y: u32| stone[(y * W + x) as usize];
    let sides = (0..H - 1)
        .flat_map(|y| (0..W - 1).map(move |x| (x, y)))
        .map(|(x, y)| u32::from(at(x, y) != at(x + 1, y)) + u32::from(at(x, y) != at(x, y + 1)))
        .sum::<u32>();
    println!("sides {sides}");
    assert!(sides > 8_800, "{sides}");
}

/// The light of the picture without what is slower than 2 m: the slow light and dark of the ground is meant and no tile.
fn fine(img: &Rgba8) -> Vec<f32> {
    let half = PX_PER_M as usize;
    let (w, h) = (W as usize, H as usize);
    // One box along the rows and one along the columns.
    let blur = |v: &[f32], step: usize, n: usize| -> Vec<f32> {
        (0..v.len())
            .map(|i| {
                let at = i / step % n;
                let (a, b) = (at.saturating_sub(half), (at + half).min(n - 1));
                let first = i - at * step;
                (a..=b).map(|k| v[first + k * step]).sum::<f32>() / (b - a + 1) as f32
            })
            .collect()
    };
    let light: Vec<f32> = (0..w * h)
        .map(|i| luma(img.pixel((i % w) as u32, (i / w) as u32)))
        .collect();
    let slow = blur(&blur(&light, 1, w), w, h);
    light.iter().zip(slow).map(|(a, b)| a - b).collect()
}

/// The 4 m tiles must not show as a grid: a field of road or rock is hardly more like itself one tile further than at any
/// other shift.
#[test]
fn road_and_rock_do_not_repeat_in_the_field() {
    let mut grids = Vec::new();
    for (name, kind) in [("road", ROAD), ("rock", ROCK)] {
        let v = fine(&shipped(&map_of(|_, _| kind)));
        let (w, h) = (W as usize, H as usize);
        let after = |(dx, dy): (usize, usize)| {
            let pairs: Vec<(f32, f32)> = (0..h - dy)
                .flat_map(|y| (0..w - dx).map(move |x| y * w + x))
                .map(|i| (v[i], v[i + dy * w + dx]))
                .collect();
            alike(&pairs)
        };
        let t = (4 * PX_PER_M) as usize;
        let tile = [(t, 0), (0, t), (t, t)].map(after);
        let other = [(29, 0), (0, 51), (33, 17), (67, 23)].map(after);
        let peak = tile.iter().copied().fold(f32::MIN, f32::max);
        let base = other.iter().map(|c| c.abs()).sum::<f32>() / 4.0;
        println!(
            "{name}: one tile further {tile:.3?}, other shifts {other:.3?}, grid {:.3}",
            peak - base
        );
        grids.push((name, peak - base));
    }
    assert!(
        grids.iter().all(|g| g.1 < GRID),
        "shows as a grid: {grids:?}"
    );
}

/// Every other ground is the same bit for bit with and without the tiles of road and rock, also beside a road that is out
/// of the picture; road and rock themselves are the painted ones without their tiles, bit for bit, and not with them.
#[test]
fn only_road_and_rock_are_drawn_differently() {
    // Without a road there are no lanes on a deck either (WP11.18c4), so both pictures are drawn without its tile.
    let full = || SplatSet {
        deck: None,
        ..SPLAT.clone()
    };
    let bare = || SplatSet {
        road: None,
        rock: None,
        ..full()
    };
    let kinds = [GRASS, WATER, BRIDGE, GRASS];
    let other = map_of(|x, y| match y {
        0..2 => ROAD,
        2..4 => ROCK,
        _ => kinds[((x / 3 + y / 3) % 4) as usize],
    });
    assert!(
        picture(&other, Some(full())) == picture(&other, Some(bare())),
        "other ground changed"
    );
    for kind in [ROAD, ROCK] {
        let field = map_of(|_, _| kind);
        let painted = picture(&field, None);
        assert!(painted == picture(&field, Some(bare())), "type {kind}");
        assert!(
            painted != shipped(&field),
            "the tile of type {kind} is drawn"
        );
    }
}
