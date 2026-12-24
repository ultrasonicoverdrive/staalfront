//! `m3`, the open map (docs/rules/maps.md). 96 x 96 cells, half turn: (x, y) and (95-x, 95-y).
//!
//! ```text
//!   south-west   base A: construction centre on (18, 80), own ore fields r 3 round (36, 80) and (3, 69)
//!   north-east   base B, the half turn of A: centre on (74, 12)
//!   middle       one large contested ore field (radius 5) with a square ring road round it (x and y 32..63,
//!                two cells wide) and a road from the ring to each base
//!   corners      a contested field (radius 3) in the south-east, round (76, 74), and its half turn in the
//!                north-west
//!   rocks        six irregular lumps of 16 cells; the rest is open grass
//! ```
//!
//! The roads, rocks and ore below are one half; the canvas writes the other. The roads bend lightly, and rocks and
//! ore are grown with noise from [`SEED`]. The places were found by a search over start cells, ore offsets and rocks
//! and the seed by a second one over outlines, both for even results of the computer against itself (maps.md).

use super::{Canvas, Disc, Layout, Rect, Symmetry};

const W: u32 = 96;
const H: u32 = 96;
const SYMMETRY: Symmetry = Symmetry::Rot;
const CENTRE_A: (u32, u32) = (18, 80);

const ROCKS: [Rect; 3] = [
    Rect::new(15, 50, 18, 53),
    Rect::new(76, 50, 79, 53),
    Rect::new(40, 27, 43, 30),
];

const OWN_ORE: [Disc; 2] = [Disc::new(36, 80, 3), Disc::new(3, 69, 3)];

/// One of each pair; `layout` adds the images.
const CONTESTED_ORE: [Disc; 2] = [Disc::new(48, 48, 5), Disc::new(76, 74, 3)];

pub fn layout() -> Layout {
    Layout {
        name: "m3",
        w: W,
        h: H,
        symmetry: SYMMETRY,
        base_a: Rect::new(0, 64, 39, 95),
        centre_a: CENTRE_A,
        centre_b: Layout::centre_image(SYMMETRY, W, H, CENTRE_A),
        own_ore: OWN_ORE.to_vec(),
        contested_ore: CONTESTED_ORE
            .iter()
            .flat_map(|d| [*d, d.image(SYMMETRY, W, H)])
            .collect(),
        // Open ground: no route is a passage that could be closed alone.
        crossings: Vec::new(),
    }
}

/// The noise seed of the committed outlines.
pub const SEED: u32 = 5;

/// The cells round each start that are as before the outlines: the construction centre with 3 cells round it.
const START: Rect = Rect::new(
    CENTRE_A.0 - 3,
    CENTRE_A.1 - 3,
    CENTRE_A.0 + 6,
    CENTRE_A.1 + 6,
);

/// How far the rims of the ore fields are bent. The computer player leaves more games undecided on fields with
/// a ragged rim (maps.md), so these are bent less than on the other maps.
const ORE_ROUGH: i64 = 30;
const MIDDLE_ROUGH: i64 = 60;

/// The size of each rock in cells; its middle is that of its rectangle in `ROCKS`.
const ROCK_CELLS: usize = 16;

pub fn paint(canvas: &mut Canvas, layout: &Layout, seed: u32) {
    let fixed = Canvas::new(layout.w, layout.h, layout.symmetry);
    canvas.freeze_from(&fixed, &[START]);
    // The ring round the middle field (its north and west side; the other two are their images) and the road
    // from base A to the ring.
    canvas.bent_road(true, (32, 63), 32, 2, 1, 2, seed ^ 11);
    canvas.bent_road(false, (32, 63), 32, 2, 1, 2, seed ^ 12);
    canvas.bent_road(false, (62, 76), 19, 3, 1, 3, seed ^ 13);
    canvas.bent_road(true, (19, 33), 62, 2, 1, 4, seed ^ 14);
    for (n, r) in ROCKS.iter().enumerate() {
        let centre = (i64::from(r.x0 + r.x1), i64::from(r.y0 + r.y1));
        canvas.patch(centre, ROCK_CELLS, canvas.rock, seed ^ (20 + n as u32), 160);
    }
    for (n, d) in OWN_ORE.iter().chain(&CONTESTED_ORE).enumerate() {
        if d.x == W / 2 {
            // The middle field is its own image.
            let cells = 92;
            let centre = (i64::from(W - 1), i64::from(H - 1));
            canvas.patch(centre, cells, canvas.ore, seed ^ 30, MIDDLE_ROUGH);
        } else {
            canvas.ore_patch(*d, 1000, ORE_ROUGH, seed ^ (31 + n as u32));
        }
    }
    canvas.fill_slivers();
}
