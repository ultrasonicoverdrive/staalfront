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
//! The banks, coasts, island, rocks and ore rims are drawn with noise from [`SEED`]; the crossings with their
//! heads, the starts and a quay by each base ([`PROTECTED`]) are as straight as before the outlines.
//!
//! The vessels pass under the bridges. A shipyard can stand by the sea next to each base.

use super::draw::{hash, noise, wander};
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
/// The last column of the ground of base A: west of it the southern coast only recedes.
const BASE_EAST: u32 = 37;
/// The blocks of rock of one half.
const ROCKS: [Rect; 2] = [Rect::new(26, 66, 29, 68), Rect::new(46, 80, 49, 84)];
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

/// The noise seed of the committed outlines.
pub const SEED: u32 = 5;

/// What is as before the outlines: the crossings and their heads (each bridge road with 3 cells round it), the
/// starts (the construction centre with 3 cells round it) and a quay by each base where a shipyard can stand
/// (with the water in the exit radius), and a piece of the western coast whose image serves the eastern shipyard
/// places of base B. Every shipyard place of the straight coast stays that way. The canvas adds the images.
const PROTECTED: [Rect; 5] = [
    Rect::new(27, 46, 38, 65),
    Rect::new(50, 35, 61, 76),
    Rect::new(17, 85, 26, 94),
    Rect::new(9, 97, 32, 108),
    Rect::new(5, 79, 8, 84),
];

/// Every cell inside the ellipse with half axes `(a, b)` round the middle of the map, in doubled coordinates,
/// its edge roughened.
fn ellipse(canvas: &mut Canvas, (a, b): (i64, i64), terrain: u8, seed: u32, rough: i64) {
    for y in 0..H {
        for x in 0..W {
            let dx = 2 * i64::from(x) - i64::from(W - 1);
            let dy = 2 * i64::from(y) - i64::from(H - 1);
            // The cell and its half turn are the same here.
            let (cx, cy) = (x, y).min((W - 1 - x, H - 1 - y));
            let lobe = (noise(seed, i64::from(cx), i64::from(cy), 4) - 500) * rough / 250;
            let grain = match hash(seed ^ 9, i64::from(cx), i64::from(cy)) {
                0..80 if rough > 0 => 1,
                920.. if rough > 0 => -1,
                _ => 0,
            };
            let far = lobe.clamp(-rough, rough) + grain;
            let (a, b) = (a + far, b + far);
            if dx * dx * (2 * b) * (2 * b) + dy * dy * (2 * a) * (2 * a)
                <= (4 * a * b) * (4 * a * b)
            {
                canvas.put(x, y, terrain);
            }
        }
    }
}

/// The water as straight lines and roads: what the protected cells hold.
fn straight(canvas: &mut Canvas) {
    let water = canvas.water;
    canvas.rect(Rect::new(0, RIVER.0, SEA - 1, H - 1), water);
    canvas.rect(Rect::new(0, H - SEA, SOUTH_SEA_END, H - 1), water);
    canvas.rect(Rect::new(0, RIVER.0, W - 1, RIVER.1), water);
    ellipse(canvas, ISLAND_WATER, water, 0, 0);
    let grass = canvas.grass;
    ellipse(canvas, ISLAND, grass, 0, 0);
    canvas.road(WEST_ROAD);
    canvas.road(ISLAND_ROAD);
}

/// The sea and the river with wandering banks and coasts. The north bank and the western and southern coast are
/// drawn; the half turn gives the others.
fn water(canvas: &mut Canvas, seed: u32) {
    let water = canvas.water;
    // The north bank of the river, row by column. Wider towards the sea, where the corner is rounded.
    for x in 0..W {
        let calm = canvas.calm(x, RIVER.0, 3);
        let mouth = i64::from(SEA + 6).saturating_sub(i64::from(x)).clamp(0, 6) / 2;
        let lobe = wander(seed, x, 6, 2) * calm / 3;
        let grain = grain(seed ^ 1, x, calm);
        let bank = i64::from(RIVER.0) - (lobe + grain).max(-1) - mouth;
        for y in bank as u32..=RIVER.0 + 3 {
            canvas.put(x, y, water);
        }
    }
    // The western coast, column by row, and the southern one, row by column. In the base it never comes farther
    // inland than the straight line was.
    for y in RIVER.0..H {
        let calm = canvas.calm(SEA - 1, y, 2);
        let lobe = wander(seed ^ 2, y, 5, 2) * calm / 2 + grain(seed ^ 3, y, calm);
        // In the base the coast only recedes, so it wanders round a line one cell farther out.
        let inland = if (RIVER.0..70).contains(&y) {
            lobe
        } else {
            (lobe - calm).clamp(-4, 0)
        };
        let width = (i64::from(SEA) + inland).max(4);
        for x in 0..width as u32 {
            canvas.put(x, y, water);
        }
    }
    for x in 0..=SOUTH_SEA_END + 3 {
        let calm = canvas.calm(x, H - SEA, 2);
        let deep = wander(seed ^ 4, x, 5, 2) * calm / 2 + grain(seed ^ 5, x, calm);
        // In the base the coast only recedes; east of it the sea thins out to a rounded end.
        let width = if x <= BASE_EAST {
            i64::from(SEA) + (deep - calm).clamp(-4, 0)
        } else {
            let end = i64::from(x.saturating_sub(SOUTH_SEA_END - 6)) / 2;
            i64::from(SEA) + deep - end
        };
        for y in (i64::from(H) - width).max(0) as u32..H {
            canvas.put(x, y, water);
        }
    }
}

/// Single cells that stick out of a coast or cut into it.
fn grain(seed: u32, t: u32, calm: i64) -> i64 {
    match hash(seed, i64::from(t), 0) {
        0..130 if calm >= 2 => 1,
        870.. if calm >= 2 => -1,
        _ => 0,
    }
}

pub fn paint(canvas: &mut Canvas, layout: &Layout, seed: u32) {
    let mut fixed = Canvas::new(layout.w, layout.h, layout.symmetry);
    straight(&mut fixed);
    canvas.freeze_from(&fixed, &PROTECTED);
    let (grass, road, ore, rock) = (canvas.grass, canvas.road, canvas.ore, canvas.rock);
    water(canvas, seed);
    ellipse(canvas, ISLAND_WATER, canvas.water, seed ^ 6, 2);
    ellipse(canvas, ISLAND, grass, seed ^ 7, 2);
    canvas.road(WEST_ROAD);
    canvas.road(ISLAND_ROAD);
    for (n, r) in ROCKS.iter().enumerate() {
        let centre = (i64::from(r.x0 + r.x1), i64::from(r.y0 + r.y1));
        let cells = ((r.x1 - r.x0 + 1) * (r.y1 - r.y0 + 1)) as usize;
        canvas.patch(centre, cells, rock, seed ^ (20 + n as u32), 120);
    }
    for (n, d) in layout.own_ore.iter().chain([&SIDE_ORE]).enumerate() {
        canvas.ore_patch(*d, 1000, 80, seed ^ (30 + n as u32));
    }
    // The island's field also lies over the road, all of it in the protected cells.
    for y in 0..H {
        for x in 0..W {
            let over = fixed.get(x, y);
            let dx = 2 * i64::from(x) - i64::from(W - 1);
            let dy = 2 * i64::from(y) - i64::from(H - 1);
            if dx * dx + dy * dy <= ISLAND_ORE_REACH && (over == grass || over == road) {
                fixed.put(x, y, ore);
            }
        }
    }
    canvas.freeze_from(&fixed, &PROTECTED);
    canvas.fill_slivers();
}
