//! The second skirmish map (WP15.1a, `assets/matches/m2_ai.ron` and `m2_duel.ron`).
//!
//! `cargo run -p sf_headless --example gen_map_m2 -- assets/maps/m2` writes a flat 112 x 112 cell map
//! (448 x 448 m, one material, no relief). Every feature is drawn through `put`, which writes the cell **and its
//! half turn** (180 degrees round the centre: (x, y) and (W-1-x, H-1-y)), so the map is point symmetric by
//! construction and the two start sites are the same place seen from opposite sides (this takes away the compass
//! bias that `m1` has, docs/rules/ai.md WP9.6a; a test checks it cell by cell). The layout:
//!
//! ```text
//!   north-west  base A: open ground x 4..33, y 4..38; construction centre on (12, 10); ore fields r 3
//!               round (27, 14) and (10, 30)
//!   south-east  base B, the half turn of A: x 78..107, y 73..107; construction centre on (96, 98) (the half
//!               turn of the 4 x 4 footprint); ore round (84, 97) and (101, 81)
//!   middle      a river, eight cells wide (x 52..59, the whole height of the map): nothing on foot or on
//!               wheels crosses it except on the two bridges, a road of three cells (y 28..30 in the north,
//!               y 81..83 in the south) that runs from x 44 to x 67 and crosses the water on bridge cells
//!   chokepoints each bridge head is a gap of seven cells (y 26..32 / 79..85) between two rock blocks
//!               (x 44..47 and x 64..67, six cells each way); behind them a rock block on every bank
//!   neutral     one ore field r 3 on each bank in the middle of the map, round (40, 56) and (71, 55): the
//!               one on the west bank is nearer A's way south, the other B's way north (half turns of each
//!               other), and each is a long way from the base of the player it is nearer to
//! ```
//!
//! Each base has two ore fields of equal size, so the map has (by symmetry) the same ore on both sides.
//! Everything is integer arithmetic, so the files are the same on every machine.

use std::path::PathBuf;

use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};

pub const W: u32 = 112;
pub const H: u32 = 112;

/// Base A (x0, y0, x1, y1, inclusive); base B is its half turn. Both keep their ground free of rock and water.
pub const BASE_A: (u32, u32, u32, u32) = (4, 4, 33, 38);

/// Construction centres (the cell of the 4 x 4 footprint with the lowest x and y).
pub const CENTRE_A: (u32, u32) = (12, 10);
pub const CENTRE_B: (u32, u32) = (W - 4 - CENTRE_A.0, H - 4 - CENTRE_A.1);

/// The centres of the ore discs of base A, and of the neutral fields (all of radius 3; the half turns follow).
pub const ORE_A: [(i32, i32); 2] = [(27, 14), (10, 30)];
pub const ORE_NEUTRAL: [(i32, i32); 1] = [(40, 56)];

/// The map, as it is drawn (and as `tests/map_m2.rs` draws it again to compare with the files).
pub fn draw() -> Map {
    let types = TerrainTypes::embedded();
    let id = |name: &str| types.id_of(name).expect("a shipped terrain type");
    let (grass, water, rock, ore, road, bridge) = (
        id("grass"),
        id("water"),
        id("rock"),
        id("ore"),
        id("road"),
        id("bridge"),
    );
    let mut ids = vec![grass; (W * H) as usize];
    let (bx0, by0, bx1, by1) = BASE_A;
    let in_base = |x: u32, y: u32| {
        let (mx, my) = (W - 1 - x, H - 1 - y);
        let inside = |x: u32, y: u32| (bx0..=bx1).contains(&x) && (by0..=by1).contains(&y);
        inside(x, y) || inside(mx, my)
    };
    // One cell and its half turn; the bases are left alone when `keep_bases`.
    let mut put = |x: u32, y: u32, terrain: u8, keep_bases: bool| {
        if x >= W || y >= H || (keep_bases && in_base(x, y)) {
            return;
        }
        ids[(y * W + x) as usize] = terrain;
        ids[((H - 1 - y) * W + (W - 1 - x)) as usize] = terrain;
    };
    // The river, its two roads and the bridge cells where a road crosses the water.
    for y in 0..H {
        for x in 52..=59 {
            put(x, y, water, true);
        }
    }
    for y in 28..=30 {
        for x in 44..=67 {
            put(
                x,
                y,
                if (52..=59).contains(&x) { bridge } else { road },
                true,
            );
        }
    }
    // The rock blocks on both sides of each bridge head, and the blocks of rock in the open ground.
    let mut rects: Vec<(u32, u32, u32, u32)> = Vec::new();
    for (x0, x1) in [(44, 47), (64, 67)] {
        rects.push((x0, 20, x1, 25));
        rects.push((x0, 33, x1, 38));
    }
    rects.extend([
        (20, 44, 23, 47),
        (14, 54, 17, 57),
        (30, 62, 33, 65),
        (36, 8, 39, 11),
        (68, 44, 71, 47),
        (64, 56, 66, 59),
        (84, 28, 87, 31),
    ]);
    for (x0, y0, x1, y1) in rects {
        for y in y0..=y1 {
            for x in x0..=x1 {
                put(x, y, rock, true);
            }
        }
    }
    // The ore: discs of radius 3 (not onto the road, the bridge or the rock).
    let mut fields: Vec<(i32, i32)> = ORE_A.to_vec();
    fields.extend(ORE_NEUTRAL);
    for (cx, cy) in fields {
        for y in 0..H as i32 {
            for x in 0..W as i32 {
                let (dx, dy) = (x - cx, y - cy);
                if dx * dx + dy * dy <= 9 {
                    put(x as u32, y as u32, ore, false);
                }
            }
        }
    }

    // One material sample per metre, four per cell side: all grass.
    let (mw, mh) = (W * 4, H * 4);
    let layer = TerrainLayer::new(W, H, ids).expect("W x H ids");
    Map::from_parts(
        mw,
        mh,
        0.0,
        vec!["grass".to_string()],
        vec![0; ((mw + 1) * (mh + 1)) as usize],
        vec![0; (mw * mh) as usize],
    )
    .expect("a valid flat map")
    .with_terrain(layer, &types)
    .expect("a valid layer")
}

fn main() {
    let Some(dir) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: gen_map_m2 <map_dir>");
        std::process::exit(2);
    };
    let map = draw();
    map.save(&dir).expect("write the map");
    println!("wrote the {W}x{H} cell map to {}", dir.display());
}
