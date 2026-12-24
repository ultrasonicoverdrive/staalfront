//! `m5` (WP15.1b-1, docs/rules/maps.md "m5"): a river delta. 112 x 112 cells, half turn.
//!
//! ```text
//!   river     eight cells wide across the middle (y 52..59), splitting round an island (an ellipse with half
//!             axes 12 and 8 cells, in water with half axes 19 and 15)
//!   sea       along the west edge south of the river and along the west half of the south edge, eight cells
//!             wide; the other side is its half turn. River and both seas are one water body.
//!   crossings three routes, six cells wide: a bridge in the west (x 30..35), its half turn in the east
//!             (x 76..81), and the island route (x 53..58) over two bridges
//!   bases     A in the south-west, construction centre on (20, 88); B in the north-east on (88, 20)
//!   ore       each base: two fields of radius 4 round (41, 88) and (23, 73); neutral: radius 3 round
//!             (22, 26) and (89, 85); contested: the middle of the island
//! ```
//!
//! The vessels pass under the bridges. A shipyard can stand by the sea next to each base.

use super::{Canvas, Crossing, Disc, Layout, Rect, Symmetry};

const W: u32 = 112;
const H: u32 = 112;
/// Width of the sea strips.
const SEA: u32 = 8;
/// The river, first and last row.
const RIVER: (u32, u32) = (52, 59);
/// How far east the southern sea strip goes (last column).
const SOUTH_SEA_END: u32 = 44;
/// Half axes of the island and of the water round it.
const ISLAND: (i64, i64) = (12, 8);
const ISLAND_WATER: (i64, i64) = (19, 15);
/// First and last column of the western bridge road, and its rows.
const WEST_ROAD: Rect = Rect::new(30, 49, 35, 62);
/// The road over the island.
const ISLAND_ROAD: Rect = Rect::new(53, 38, 58, 73);
/// The blocks of rock of one half.
const ROCKS: [Rect; 2] = [Rect::new(26, 66, 29, 68), Rect::new(46, 82, 49, 86)];
/// The neutral field of one half.
const SIDE_ORE: Disc = Disc::new(22, 26, 3);
/// The island's ore lies within this squared distance of the middle of the map, in doubled cells (the middle
/// of an even-sized map falls between cells).
const ISLAND_ORE_REACH: i64 = 50;
/// A field of the layout that holds the island's ore (the other is its half turn).
const ISLAND_ORE: Disc = Disc::new(55, 55, 4);

pub fn layout() -> Layout {
    let symmetry = Symmetry::Rot;
    let centre_a = (20, 88);
    Layout {
        name: "m5",
        w: W,
        h: H,
        symmetry,
        base_a: Rect::new(8, 70, 37, 103),
        centre_a,
        centre_b: Layout::centre_image(symmetry, W, H, centre_a),
        own_ore: vec![Disc::new(41, 88, 4), Disc::new(23, 73, 4)],
        contested_ore: vec![
            ISLAND_ORE,
            ISLAND_ORE.image(symmetry, W, H),
            SIDE_ORE,
            SIDE_ORE.image(symmetry, W, H),
        ],
        crossings: vec![
            Crossing {
                name: "west",
                rect: WEST_ROAD,
            },
            Crossing {
                name: "east",
                rect: WEST_ROAD.image(symmetry, W, H),
            },
            Crossing {
                name: "island",
                rect: ISLAND_ROAD,
            },
        ],
    }
}

/// Every cell inside the ellipse with half axes `(a, b)` round the middle of the map, in doubled coordinates.
fn ellipse(canvas: &mut Canvas, (a, b): (i64, i64), terrain: u8) {
    for y in 0..H {
        for x in 0..W {
            let dx = 2 * i64::from(x) - i64::from(W - 1);
            let dy = 2 * i64::from(y) - i64::from(H - 1);
            if dx * dx * (2 * b) * (2 * b) + dy * dy * (2 * a) * (2 * a)
                <= (4 * a * b) * (4 * a * b)
            {
                canvas.put(x, y, terrain);
            }
        }
    }
}

pub fn paint(canvas: &mut Canvas, layout: &Layout) {
    let (grass, water, rock, road, ore) = (
        canvas.grass,
        canvas.water,
        canvas.rock,
        canvas.road,
        canvas.ore,
    );
    canvas.rect(Rect::new(0, RIVER.0, SEA - 1, H - 1), water);
    canvas.rect(Rect::new(0, H - SEA, SOUTH_SEA_END, H - 1), water);
    canvas.rect(Rect::new(0, RIVER.0, W - 1, RIVER.1), water);
    ellipse(canvas, ISLAND_WATER, water);
    ellipse(canvas, ISLAND, grass);
    canvas.road(WEST_ROAD);
    canvas.road(ISLAND_ROAD);
    for r in ROCKS {
        canvas.rect(r, rock);
    }
    for d in layout.own_ore.iter().chain([&SIDE_ORE]) {
        canvas.ore_field(*d);
    }
    // The island's field also lies over the road.
    for y in 0..H {
        for x in 0..W {
            let over = canvas.get(x, y);
            let dx = 2 * i64::from(x) - i64::from(W - 1);
            let dy = 2 * i64::from(y) - i64::from(H - 1);
            if dx * dx + dy * dy <= ISLAND_ORE_REACH && (over == grass || over == road) {
                canvas.put(x, y, ore);
            }
        }
    }
}
