use super::*;
use crate::camera::DVec3;
use crate::ground::{Ground, TerrainGround};
use crate::terrain_look::TerrainLooks;

fn m2() -> (Map, WaterBed) {
    let map = crate::terrain::tests::shipped_map("m2");
    let looks = TerrainLooks::embedded();
    let bed = WaterBed::new(&map, &TerrainTypes::embedded(), looks.water().unwrap()).unwrap();
    (map, bed)
}

/// Terrain ids of the shipped types.
const WATER: u8 = 2;
const BRIDGE: u8 = 5;

/// Whether every cell within one of `(x, y)` is of the type `id`.
fn all_round(map: &Map, x: u32, y: u32, id: u8) -> bool {
    let layer = map.terrain().unwrap();
    (x - 1..=x + 1).all(|a| (y - 1..=y + 1).all(|b| layer.get(a, b) == Some(id)))
}

/// Boats stand 0.6 m under the land, vehicles on a bridge and at its ends at the height of the land.
#[test]
fn boats_lie_low_and_bridges_do_not() {
    let (map, bed) = m2();
    let ground = TerrainGround::with_water(&map, Some(&bed));
    let layer = map.terrain().unwrap();
    let (mut water, mut decks) = (0, 0);
    for (x, y) in (1..layer.height() - 1).flat_map(|y| (1..layer.width() - 1).map(move |x| (x, y)))
    {
        let at = |dx: f64, dz: f64| ground.height(f64::from(x) * 4.0 + dx, f64::from(y) * 4.0 + dz);
        if all_round(&map, x, y, WATER) {
            assert!(
                (at(2.0, 2.0) + 0.6).abs() < 1e-6,
                "water {x}, {y}: {}",
                at(2.0, 2.0)
            );
            water += 1;
        }
        if layer.get(x, y) == Some(BRIDGE) {
            for (dx, dz) in [(0.1, 0.1), (3.9, 0.1), (2.0, 2.0), (0.1, 3.9), (3.9, 3.9)] {
                assert_eq!(at(dx, dz), 0.0, "deck {x}, {y}");
            }
            for (nx, ny) in [(x - 1, y), (x + 1, y)] {
                if ![Some(BRIDGE), Some(WATER)].contains(&layer.get(nx, ny)) {
                    let h = ground.height(f64::from(nx) * 4.0 + 2.0, f64::from(ny) * 4.0 + 2.0);
                    assert_eq!(h, 0.0, "the land at the end, {nx}, {ny}");
                }
            }
            decks += 1;
        }
    }
    assert!(water > 100 && decks == 48, "{water}, {decks}");
}

/// What the cursor points at on the water, seen from any side, is the cell drawn there.
#[test]
fn a_ray_at_the_water_finds_the_cell_it_is_drawn_in() {
    let (map, bed) = m2();
    let ground = TerrainGround::with_water(&map, Some(&bed));
    let layer = map.terrain().unwrap();
    let mut hits = 0;
    for (x, y) in (1..layer.height() - 1).flat_map(|y| (1..layer.width() - 1).map(move |x| (x, y)))
    {
        if !all_round(&map, x, y, WATER) {
            continue;
        }
        for (dx, dz) in [(0.2, 0.2), (3.8, 0.2), (2.0, 2.0), (0.2, 3.8), (3.8, 3.8)] {
            let p = DVec3::new(f64::from(x) * 4.0 + dx, -0.6, f64::from(y) * 4.0 + dz);
            for from in [DVec3::new(0.0, 60.0, 45.0), DVec3::new(30.0, 60.0, -20.0)] {
                let eye = p + from;
                let t = ground.raycast(eye, -from).expect("a hit");
                let q = eye - from * t;
                assert!((q - p).length() < 1e-3, "{p} drawn, {q} hit");
                assert_eq!(((q.x / 4.0) as u32, (q.z / 4.0) as u32), (x, y));
                hits += 1;
            }
        }
    }
    assert!(hits > 1000, "{hits}");
}

/// The map itself keeps its heights, and a look without a drop makes no bed.
#[test]
fn without_a_drop_there_is_no_bed() {
    let (map, _) = m2();
    let looks = TerrainLooks::embedded();
    let mut look = looks.water().unwrap().clone();
    look.bed.drop_m = 0.0;
    assert!(WaterBed::new(&map, &TerrainTypes::embedded(), &look).is_none());
    assert_eq!(TerrainGround::new(&map).height(262.0, 200.0), 0.0);
}

/// `HIDDEN_FROM_M` and `UNDER_M` of the mesh belong to the shipped look: from there on the water hides all of its bed, torn edge included, and the
/// bed lies deeper than the shape of the mesh may rise.
#[test]
fn the_mesh_is_free_only_where_the_water_hides_it() {
    use crate::terrain::{HIDDEN_FROM_M, UNDER_M};
    let looks = TerrainLooks::embedded();
    let look = looks.water().unwrap();
    assert_eq!(look.edge_cover, 1.0, "or the bed shows out to cover_m");
    let hides = look.hides_from_m() + look.line.tear_m;
    assert!(hides <= HIDDEN_FROM_M, "{hides}");
    let deep = dip(&look.bed, HIDDEN_FROM_M) - look.bed.drop_m;
    assert!(deep > UNDER_M, "{deep}");
}

/// What the line of the shore and the bed cost on the largest map with water, for whoever reads the log. No limit: it depends on the machine and on
/// the build.
#[test]
fn what_the_line_of_a_large_map_costs() {
    let map = crate::terrain::tests::shipped_map("m7");
    let looks = TerrainLooks::embedded();
    let look = looks.water().unwrap();
    let ms = |f: &mut dyn FnMut()| {
        let best = (0..3).map(|_| {
            let began = std::time::Instant::now();
            f();
            began.elapsed().as_secs_f64() * 1e3
        });
        best.fold(f64::MAX, f64::min)
    };
    let layer = map.terrain().unwrap();
    let line = ms(&mut || {
        std::hint::black_box(ShoreLine::new(layer, WATER, &[BRIDGE], &look.line));
    });
    let bed = ms(&mut || {
        std::hint::black_box(WaterBed::new(&map, &TerrainTypes::embedded(), look));
    });
    let build = if cfg!(debug_assertions) {
        "with debug assertions"
    } else {
        "release"
    };
    println!("m7, {build}: the line {line:.0} ms, with the bed {bed:.0} ms");
    assert!(bed > 0.0);
}
