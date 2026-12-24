//! `m3`, the open map (docs/rules/maps.md). 96 x 96 cells, half turn: (x, y) and (95-x, 95-y).
//!
//! ```text
//!   south-west   base A: construction centre on (18, 80), own ore fields r 3 round (36, 80) and (3, 69)
//!   north-east   base B, the half turn of A: centre on (74, 12)
//!   middle       one large contested ore field (radius 5) with a square ring road round it (x and y 32..63,
//!                two cells wide) and a road from the ring to each base
//!   corners      a contested field (radius 3) in the south-east, round (78, 76), and its half turn in the
//!                north-west
//!   rocks        six small blocks of 4 x 4 cells; the rest is open grass
//! ```
//!
//! The roads and rocks below are one half; the canvas writes the other. The numbers were found by a search
//! over start cells, ore offsets and rocks for even results of the computer against itself (maps.md).

use super::{Canvas, Disc, Layout, Rect, Symmetry};

const W: u32 = 96;
const H: u32 = 96;
const SYMMETRY: Symmetry = Symmetry::Rot;
const CENTRE_A: (u32, u32) = (18, 80);

/// The ring round the middle field (its north and west side; the other two are their images) and the road
/// from base A to the ring.
const ROADS: [Rect; 4] = [
    Rect::new(32, 32, 63, 33),
    Rect::new(32, 32, 33, 63),
    Rect::new(19, 64, 21, 76),
    Rect::new(19, 62, 33, 63),
];

const ROCKS: [Rect; 3] = [
    Rect::new(15, 50, 18, 53),
    Rect::new(76, 53, 79, 56),
    Rect::new(40, 27, 43, 30),
];

const OWN_ORE: [Disc; 2] = [Disc::new(36, 80, 3), Disc::new(3, 69, 3)];

/// One of each pair; `layout` adds the images.
const CONTESTED_ORE: [Disc; 2] = [Disc::new(48, 48, 5), Disc::new(78, 76, 3)];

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

pub fn paint(canvas: &mut Canvas, layout: &Layout) {
    for r in ROADS {
        canvas.road(r);
    }
    for r in ROCKS {
        canvas.rect(r, canvas.rock);
    }
    for d in layout.own_ore.iter().chain(&layout.contested_ore) {
        canvas.ore_field(*d);
    }
}
