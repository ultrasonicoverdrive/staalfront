//! `m4`, the ridges (docs/rules/maps.md). 96 x 96 cells, mirrored north to south: (x, y) and (x, 95-y).
//!
//! ```text
//!   south        base A: construction centre on (46, 80), own ore fields r 3 round (64, 84) and (34, 73)
//!   north        base B, the mirror of A: centre on (46, 12)
//!   middle       a line of rock ridges with ragged sides round rows 44..51, with three passes: west
//!                (x 16..22, 7 cells), centre (x 44..51, 8) and east (x 73..79, 7), a road through each
//!   each side    three contested fields r 3 before the passes, round (45, 33), (79, 34), (10, 35) and
//!                their mirrors, and two small rock blocks
//! ```
//!
//! The rocks and roads below are one half; the canvas writes the other. The ridge edge, the rocks and the ore are
//! drawn with noise from [`SEED`]; the passes are as straight as their crossing rectangles. The places were found
//! by a search over start cells, ore offsets, pass places and rocks and the seed by a second one over outlines, both
//! for even results of the computer against itself (maps.md).

use super::draw::{hash, wander};
use super::{Canvas, Crossing, Disc, Layout, Rect, Symmetry};

const W: u32 = 96;
const H: u32 = 96;
const SYMMETRY: Symmetry = Symmetry::MirrorY;
const CENTRE_A: (u32, u32) = (46, 80);

/// The loose rocks of one side: where the middle of each is (the rock is grown round it).
const LOOSE_ROCKS: [Rect; 2] = [Rect::new(37, 60, 40, 63), Rect::new(63, 61, 66, 64)];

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

/// The noise seed of the committed outlines.
pub const SEED: u32 = 49;

/// The cells round a start that are as before the outlines: the construction centre with 3 cells round it.
const START: Rect = Rect::new(
    CENTRE_A.0 - 3,
    CENTRE_A.1 - 3,
    CENTRE_A.0 + 6,
    CENTRE_A.1 + 6,
);

/// The northern edge of the ridge wanders between these rows; its southern half is the mirror. The ridge
/// ends at the border may thin and thicken more.
const EDGE: (i64, i64) = (41, 46);
const EDGE_AT_BORDER: (i64, i64) = (40, 46);

/// The loose rocks of the south half: their size.
const ROCK_CELLS: usize = 16;

fn ridge(canvas: &mut Canvas, seed: u32) {
    for x in 0..W {
        if PASSES.iter().any(|p| p.rect.contains(x, p.rect.y0)) {
            continue;
        }
        let at_border = x.min(W - 1 - x) < 8;
        let (top, bottom) = if at_border { EDGE_AT_BORDER } else { EDGE };
        let lobe = wander(seed, x, 7, if at_border { 3 } else { 2 });
        let g = hash(seed ^ 1, i64::from(x), 0);
        let grain = if g < 150 {
            1
        } else if g >= 850 {
            -1
        } else {
            0
        };
        // The corner at a pass mouth is cut.
        let cut = i64::from(
            PASSES
                .iter()
                .any(|p| x + 1 == p.rect.x0 || x == p.rect.x1 + 1),
        );
        let edge = (44 + lobe + grain + cut).clamp(top, bottom);
        for y in edge as u32..=47 {
            canvas.put(x, y, canvas.rock);
        }
    }
}

pub fn paint(canvas: &mut Canvas, layout: &Layout, seed: u32) {
    let mut fixed = Canvas::new(layout.w, layout.h, layout.symmetry);
    for r in ROADS {
        fixed.road(r);
    }
    canvas.freeze_from(&fixed, &[START]);
    canvas.freeze_from(&fixed, &PASSES.map(|p| p.rect));
    // The roads are short and mostly in the passes: they stay straight.
    for r in ROADS {
        canvas.road(r);
    }
    ridge(canvas, seed ^ 2);
    for (n, r) in LOOSE_ROCKS.iter().enumerate() {
        let centre = (i64::from(r.x0 + r.x1), i64::from(r.y0 + r.y1));
        canvas.patch(centre, ROCK_CELLS, canvas.rock, seed ^ (20 + n as u32), 160);
    }
    for (n, d) in OWN_ORE.iter().chain(&CONTESTED_ORE).enumerate() {
        canvas.ore_patch(*d, 1000, 80, seed ^ (30 + n as u32));
    }
    canvas.fill_slivers();
}
