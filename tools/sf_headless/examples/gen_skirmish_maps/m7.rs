//! `m7` (WP15.1d, docs/rules/maps.md "m7"): a wide river. 224 x 224 cells, half turn.
//!
//! ```text
//!   river     twenty rows wide across the middle (y 102..121), wider round two islands
//!   crossings four: a bridge west of the western island (x 50..57), a route over that island (two bridges)
//!             and their half turns
//!   arms      from the river down the west side of base A, then east below it: water for its shipyard
//!   bases     A in the south-west, construction centre on (56, 160); B in the north-east on (164, 60)
//!   ore       each base: two fields of radius 4 to its north; contested fields round the map and one on each
//!             island
//!   roads     from base to base over an island, with branches to the direct bridges
//! ```
//!
//! The banks, arms, islands, rocks, roads and ore rims are drawn with noise from [`SEED`]; the bridges are
//! straight.

use super::draw::{hash, noise, wander};
use super::{Canvas, Crossing, Disc, Layout, Rect, Symmetry};

const W: u32 = 224;
const H: u32 = 224;
/// The noise seed of the committed outlines.
pub const SEED: u32 = 7;
/// The column of the middle of the western island (its half turn is the eastern one).
const ISLAND_X: u32 = 84;
/// The radius of the round field each ore patch has as many cells as (the islands' fields are smaller).
const ORE_R: u32 = 4;
/// The river, first and last row.
const RIVER: (u32, u32) = (102, 121);
/// Half axes of an island and of the water round it.
const ISLAND: (i64, i64) = (13, 9);
const ISLAND_WATER: (i64, i64) = (26, 25);

fn disc(x: i64, y: i64, r: u32) -> Disc {
    Disc::new(x as u32, y as u32, r)
}

pub fn layout() -> Layout {
    let symmetry = Symmetry::Rot;
    let (bx, by) = (56, 160);
    let centre_a = (bx as u32, by as u32);
    let own = vec![disc(bx - 8, by - 16, ORE_R), disc(bx + 15, by - 12, ORE_R)];
    let ix = i64::from(ISLAND_X);
    let side = [
        disc(bx + 34, by + 26, ORE_R),
        disc(bx - 36, by + 34, ORE_R),
        disc(bx + 40, by - 24, ORE_R),
        disc(24, 18, ORE_R),
        disc(78, 16, ORE_R),
        disc(46, 48, ORE_R),
        disc(160, 12, ORE_R),
        disc(10, 146, ORE_R),
        disc(112, 40, ORE_R),
        disc(ix + 8, 111, 3),
        disc(206, 148, ORE_R),
    ];
    let mut contested = Vec::new();
    for d in side {
        contested.push(d);
        contested.push(d.image(symmetry, W, H));
    }
    let west = Rect::new(50, 98, 57, 125);
    let isle = Rect::new(ISLAND_X - 4, 84, ISLAND_X + 3, 139);
    Layout {
        name: "m7",
        w: W,
        h: H,
        symmetry,
        base_a: Rect::new(
            centre_a.0 - 13,
            centre_a.1 - 13,
            centre_a.0 + 16,
            centre_a.1 + 16,
        ),
        centre_a,
        centre_b: Layout::centre_image(symmetry, W, H, centre_a),
        own_ore: own,
        contested_ore: contested,
        crossings: vec![
            Crossing {
                name: "west",
                rect: west,
            },
            Crossing {
                name: "west island",
                rect: isle,
            },
            Crossing {
                name: "east island",
                rect: isle.image(symmetry, W, H),
            },
            Crossing {
                name: "east",
                rect: west.image(symmetry, W, H),
            },
        ],
    }
}

/// The cells of the ellipse with half axes `(a, b)` round (cx, the middle row), its edge roughened.
fn ellipse(canvas: &mut Canvas, cx: i64, (a, b): (i64, i64), terrain: u8, seed: u32, rough: i64) {
    for y in 0..H {
        for x in 0..W {
            let dx = 2 * i64::from(x) - 2 * cx;
            let dy = 2 * i64::from(y) - i64::from(H - 1);
            let lobe = (noise(seed, i64::from(x), i64::from(y), 5) - 500) * rough / 250;
            let grain = match hash(seed ^ 9, i64::from(x), i64::from(y)) {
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

pub fn paint(canvas: &mut Canvas, layout: &Layout, seed: u32) {
    let (water, grass, rock) = (canvas.water, canvas.grass, canvas.rock);
    let (bx, by) = (layout.centre_a.0, layout.centre_a.1);
    // The north bank of the river; the half turn gives the south bank.
    for x in 0..W {
        let bank = i64::from(RIVER.0) - wander(seed, x, 13, 3);
        for y in bank as u32..=111 {
            canvas.put(x, y, water);
        }
    }
    // The arm of the river to each base: the ships' way to its shipyard.
    for y in RIVER.1..=by + 24 {
        let west = i64::from(bx) - 25 + wander(seed ^ 2, y, 9, 2);
        let east = i64::from(bx) - 13 + wander(seed ^ 3, y, 7, 1).min(0);
        for x in west..east {
            canvas.put(x as u32, y, water);
        }
    }
    // The foot of each arm, under the base: the water its shipyard builds on.
    for x in (bx - 25)..=(bx + 10) {
        let top = i64::from(by) + 17 + wander(seed ^ 4, x, 7, 1).max(0);
        let bottom = i64::from(by) + 27 + wander(seed ^ 5, x, 9, 2);
        let tip = i64::from((bx + 10 - x).min(3));
        for y in top..=bottom - (3 - tip) {
            canvas.put(x, y as u32, water);
        }
    }
    let ix = i64::from(ISLAND_X);
    ellipse(canvas, ix, ISLAND_WATER, water, seed ^ 6, 2);
    ellipse(canvas, ix, ISLAND, grass, seed ^ 7, 1);
    // The core of the island is solid, so the road over it meets no hole.
    ellipse(canvas, ix, (ISLAND.0 - 3, ISLAND.1 - 1), grass, 0, 0);
    let rocks: [(i64, i64, usize); 10] = [
        (20, 60, 50),
        (64, 46, 34),
        (108, 74, 40),
        (170, 76, 22),
        (40, 82, 24),
        (160, 30, 30),
        (16, 208, 30),
        (100, 206, 24),
        (196, 188, 40),
        (130, 160, 36),
    ];
    for (n, (x, y, cells)) in rocks.into_iter().enumerate() {
        let near = |r: Rect| {
            let r = Rect::new(r.x0 - 6, r.y0 - 6, r.x1 + 6, r.y1 + 6);
            r.contains(x as u32, y as u32)
        };
        if near(layout.base_a) || near(layout.base_a.image(layout.symmetry, W, H)) {
            continue;
        }
        canvas.patch((2 * x, 2 * y), cells, rock, seed ^ (40 + n as u32), 220);
    }
    for (n, d) in layout
        .own_ore
        .iter()
        .chain(layout.contested_ore.iter().step_by(2))
        .enumerate()
    {
        canvas.ore_patch(*d, 1000, 80, seed ^ (30 + n as u32));
    }
    // A road from base to base over an island, and from each head of the direct bridge a branch that joins it;
    // the half turn gives the road over the other island. The bridges themselves are straight.
    for c in &layout.crossings[..2] {
        canvas.road(c.rect);
    }
    let ix = ISLAND_X;
    let south = [(bx + 4, by - 8), (ix - 1, 146), (ix - 1, 136)];
    let north = [
        (ix - 1, 87),
        (ix, 76),
        (104, 64),
        (138, 48),
        (224 - bx - 12, 224 - by - 4),
    ];
    let branches = [
        [(53, 124), (49, 140), (62, 152)],
        [(53, 97), (60, 84), (ix - 1, 82)],
    ];
    let roads = [&south[..], &north, &branches[0], &branches[1]];
    for (n, road) in roads.into_iter().enumerate() {
        canvas.path_road(road, 3, 3, seed ^ (60 + n as u32));
    }
    canvas.fill_slivers();
    drain(canvas);
}

/// Water that no ship can reach from the western end of the river, a pocket the noise or a road left, is grass.
fn drain(canvas: &mut Canvas) {
    let wet = |c: &Canvas, x: u32, y: u32| c.get(x, y) == c.water || c.get(x, y) == c.bridge;
    let mut reached = vec![false; (W * H) as usize];
    let mut stack = vec![(0, RIVER.0 + 8)];
    while let Some((x, y)) = stack.pop() {
        if x >= W || y >= H || reached[(y * W + x) as usize] || !wet(canvas, x, y) {
            continue;
        }
        reached[(y * W + x) as usize] = true;
        stack.extend([
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ]);
    }
    for y in 0..H {
        for x in 0..W {
            if canvas.get(x, y) == canvas.water && !reached[(y * W + x) as usize] {
                canvas.put(x, y, canvas.grass);
            }
        }
    }
}
