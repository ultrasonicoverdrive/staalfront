//! `m4`, the ridges (docs/rules/maps.md). 96 x 96 cells, mirrored north to south: (x, y) and (x, 95-y).
//!
//! ```text
//!   south        base A: construction centre on (44, 81), own ore fields r 3 round (64, 84) and (34, 73)
//!   north        base B, the mirror of A: centre on (44, 11)
//!   middle       a line of rock ridges, eight cells thick (rows 44..51), with three passes: west
//!                (x 16..22, 7 cells), centre (x 44..51, 8) and east (x 73..79, 7), a road through each
//!   each side    three contested fields r 3 before the passes, round (45, 33), (79, 34), (10, 35) and
//!                their mirrors, and two small rock blocks
//! ```
//!
//! The rocks and roads below are one half; the canvas writes the other. The numbers were found by a search
//! over start cells, ore offsets, pass places and rocks for even results of the computer against itself.

use super::{Canvas, Crossing, Disc, Layout, Rect, Symmetry};

const W: u32 = 96;
const H: u32 = 96;
const SYMMETRY: Symmetry = Symmetry::MirrorY;
const CENTRE_A: (u32, u32) = (44, 81);

/// The north half of the ridge (rows 44..47), then the loose blocks in the south half.
const ROCKS: [Rect; 6] = [
    Rect::new(0, 44, 15, 47),
    Rect::new(23, 44, 43, 47),
    Rect::new(52, 44, 72, 47),
    Rect::new(80, 44, 95, 47),
    Rect::new(37, 60, 40, 63),
    Rect::new(63, 61, 66, 64),
];

/// One road through each pass.
const ROADS: [Rect; 3] = [
    Rect::new(18, 40, 20, 55),
    Rect::new(47, 40, 48, 55),
    Rect::new(75, 40, 77, 55),
];

const PASSES: [Crossing; 3] = [
    Crossing {
        name: "west",
        rect: Rect::new(16, 44, 22, 51),
    },
    Crossing {
        name: "centre",
        rect: Rect::new(44, 44, 51, 51),
    },
    Crossing {
        name: "east",
        rect: Rect::new(73, 44, 79, 51),
    },
];

const OWN_ORE: [Disc; 2] = [Disc::new(64, 84, 3), Disc::new(34, 73, 3)];

/// Those of one side of the ridge; `layout` adds the images.
const CONTESTED_ORE: [Disc; 3] = [
    Disc::new(45, 33, 3),
    Disc::new(79, 34, 3),
    Disc::new(10, 35, 3),
];

pub fn layout() -> Layout {
    Layout {
        name: "m4",
        w: W,
        h: H,
        symmetry: SYMMETRY,
        base_a: Rect::new(30, 66, 67, 95),
        centre_a: CENTRE_A,
        centre_b: Layout::centre_image(SYMMETRY, W, H, CENTRE_A),
        own_ore: OWN_ORE.to_vec(),
        contested_ore: CONTESTED_ORE
            .iter()
            .flat_map(|d| [*d, d.image(SYMMETRY, W, H)])
            .collect(),
        crossings: PASSES.to_vec(),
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
