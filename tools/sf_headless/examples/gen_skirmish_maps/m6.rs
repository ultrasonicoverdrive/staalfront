//! `m6` (WP15.1d, docs/rules/maps.md "m6"): open land for large tank armies. 224 x 224 cells, half turn.
//!
//! ```text
//!   ridges    two ridges of rock on the diagonal from north-west to south-east, one in each half
//!   routes    three broad ways between the bases: through the middle gap, round the north-western end and
//!             round the south-eastern one
//!   bases     A in the south-west, construction centre on (48, 172); B in the north-east on (172, 48)
//!   ore       each base: two fields of radius 4 north-west and north-east of its centre; eleven contested fields and
//!             their images
//!   roads     one from base to base over each outer route
//! ```
//!
//! Ridges, spurs, loose rocks, roads and ore rims are drawn with noise from [`SEED`].

use super::draw::{hash, wander};
use super::{Canvas, Crossing, Disc, Layout, Rect, Symmetry};

const W: u32 = 224;
const H: u32 = 224;
/// Half the middle gap and the far end of the ridges, in steps along the diagonal from the middle of the map;
/// half the thickness of a ridge in cells.
const GAP: i64 = 14;
const END: i64 = 70;
const THICK: i64 = 4;
/// The radius of the round field each ore patch has as many cells as.
const ORE_R: u32 = 4;
/// The noise seed of the committed outlines.
pub const SEED: u32 = 15;

fn disc(x: i64, y: i64, r: u32) -> Disc {
    Disc::new(x as u32, y as u32, r)
}

pub fn layout() -> Layout {
    let symmetry = Symmetry::Rot;
    let (bx, by) = (48, 172);
    let centre_a = (bx as u32, by as u32);
    let own = vec![disc(bx - 10, by - 15, ORE_R), disc(bx + 12, by - 14, ORE_R)];
    let side = [
        disc(bx + 26, by + 26, ORE_R),
        disc(bx - 28, by + 8, ORE_R),
        disc(bx + 12, by - 40, ORE_R),
        disc(24, 24, ORE_R),
        disc(60, 96, ORE_R),
        disc(104, 111, ORE_R),
        disc(96, 16, ORE_R),
        disc(212, 12, ORE_R),
        disc(116, 40, ORE_R),
        disc(16, 116, ORE_R),
        disc(136, 166, ORE_R),
    ];
    let mut contested = Vec::new();
    for d in side {
        contested.push(d);
        contested.push(d.image(symmetry, W, H));
    }
    let centre = Rect::new(96, 96, 127, 127);
    let corner = Rect::new(0, 0, 46, 46);
    Layout {
        name: "m6",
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
                name: "centre",
                rect: centre,
            },
            Crossing {
                name: "north-west",
                rect: corner,
            },
            Crossing {
                name: "south-east",
                rect: corner.image(symmetry, W, H),
            },
        ],
    }
}

pub fn paint(canvas: &mut Canvas, layout: &Layout, seed: u32) {
    let rock = canvas.rock;
    // The two ridges on the diagonal from north-west to south-east; the half turn gives the second.
    for y in 0..H {
        for x in 0..W {
            // Twice the place along the diagonal from the middle, and the distance off it.
            let s = i64::from(x + y) - i64::from(W - 1);
            let d = i64::from(y) - i64::from(x);
            if s > 0 {
                continue;
            }
            let along = (-s) / 2;
            if !(GAP..=END).contains(&along) {
                continue;
            }
            let t = along as u32;
            let off = wander(seed, t, 17, 6);
            let tip = (along - GAP).min(END - along);
            let half = (THICK + wander(seed ^ 1, t, 9, 2)).min(1 + tip / 2);
            let grain = if hash(seed ^ 2, i64::from(x), i64::from(y)) < 250 {
                1
            } else {
                0
            };
            if (d - off).abs() <= half + grain {
                canvas.put(x, y, rock);
            }
        }
    }
    // Spurs of hills that stand out into each half: (from, to), thickest in the middle.
    let spurs: [((i64, i64), (i64, i64)); 2] = [((8, 92), (34, 100)), ((112, 190), (122, 164))];
    for (n, ((ax, ay), (bx, by))) in spurs.into_iter().enumerate() {
        let len = (bx - ax).abs().max((by - ay).abs());
        for i in 0..=len {
            let off = wander(seed ^ (70 + n as u32), i as u32, 9, 2);
            let (mut x, mut y) = (ax + (bx - ax) * i / len, ay + (by - ay) * i / len);
            if (bx - ax).abs() > (by - ay).abs() {
                y += off;
            } else {
                x += off;
            }
            let half = 3.min(1 + i.min(len - i) / 3);
            for dy in -half..=half {
                for dx in -half..=half {
                    if dx * dx + dy * dy <= half * half {
                        canvas.put((x + dx) as u32, (y + dy) as u32, rock);
                    }
                }
            }
        }
    }
    // Spurs of hills in each half and loose rocks: (x, y, cells).
    let rocks: [(i64, i64, usize); 14] = [
        (22, 108, 60),
        (48, 72, 40),
        (84, 138, 46),
        (94, 178, 60),
        (138, 196, 34),
        (18, 140, 30),
        (90, 112, 24),
        (70, 50, 22),
        (30, 214, 14),
        (122, 150, 36),
        (10, 64, 24),
        (164, 208, 20),
        (84, 206, 16),
        (62, 118, 30),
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
    // A road from base to base over the north-western route, its corner cut; the half turn gives the one over the
    // south-eastern route.
    let (bx, by) = (layout.centre_a.0, layout.centre_a.1);
    let road = [
        (bx, by - 12),
        (bx - 12, by - 30),
        (32, 112),
        (35, 52),
        (41, 41),
        (53, 34),
        (108, 31),
        (W - bx - 20, H - by - 4),
    ];
    canvas.path_road(&road, 3, 3, seed ^ 60);
    for (n, d) in layout
        .own_ore
        .iter()
        .chain(layout.contested_ore.iter().step_by(2))
        .enumerate()
    {
        canvas.ore_patch(*d, 1000, 80, seed ^ (30 + n as u32));
    }
    canvas.fill_slivers();
}
