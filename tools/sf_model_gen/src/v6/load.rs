//! The ore in the bin of a harvester (`docs/rules/vehicle_look.md`, "The load of the harvester"): a mound of broken
//! chunks in small broken ore, the node `load` of the model. The model holds the heap of a full bin; the game sinks and
//! narrows it with the load. Every number is in `assets/design/model_paint_vehicle.ron` (`load`); the colour is the
//! ore's one colour, `resource.stone_color` of `assets/config/terrain_look.ron`.

use serde::Deserialize;

use super::kit::config::{LoadModel, Lump};
use crate::kit::{Lod, Mat, Material, Mesh, Node, P, cos64, scale, sin64};
use crate::paint::charts::LOAD_NODE;
use crate::palette::slot::{ORE, ORE_BED, ORE_LIGHT};

/// The file that holds the ore's colour.
const TERRAIN_LOOK_RON: &str = include_str!("../../../../assets/config/terrain_look.ron");

/// The colour of the ore's stones, as the ground, the crystals and the loads have it.
///
/// # Panics
/// When the shipped file has no `resource.stone_color` (a test reads it).
pub fn stone_color() -> [u8; 3] {
    /// The one field this module reads; the renderer's loader checks the whole file.
    #[derive(Deserialize)]
    struct Look {
        resource: Resource,
    }
    #[derive(Deserialize)]
    struct Resource {
        stone_color: [u8; 3],
    }
    let look: Look = ron::from_str(TERRAIN_LOOK_RON).expect("assets/config/terrain_look.ron");
    look.resource.stone_color
}

/// The three material slots of a load, in the order of [`ORE`], [`ORE_LIGHT`], [`ORE_BED`]: they follow the seven of
/// [`crate::palette::Palette::materials_with_stowage`].
pub fn materials(l: &LoadModel, stone: [u8; 3]) -> [Material; 3] {
    let shade = |name: &str, (r, g, b): (i32, i32, i32)| {
        let c = |k: usize, f: i32| (i32::from(stone[k]) * f / 1000).clamp(0, 255) as u8;
        Material {
            name: name.to_owned(),
            srgb: [c(0, r), c(1, g), c(2, b)],
        }
    };
    [
        shade("ore", l.stone),
        shade("ore_light", l.light),
        shade("ore_bed", l.bed),
    ]
}

/// The node `load` of a level: the heap of a full bin.
pub fn node(l: &LoadModel, lod: Lod) -> Node {
    let mut m = bed(l, lod);
    let count = match lod.0 {
        0 => l.lumps.len(),
        1 => l.far_lumps.0,
        _ => l.far_lumps.1,
    };
    for (i, p) in l.lumps.iter().take(count).enumerate() {
        let sides = match lod.0 {
            0 if i < l.five_sided => 5,
            0 | 1 => 4,
            _ => 3,
        };
        m.add(lump(i, p, sides));
    }
    Node::part(LOAD_NODE, [l.at.0, l.at.1, 0], m)
}

/// The small broken ore: a ridge along the bin that falls to the walls. The coarsest level keeps the ends and the valley.
fn bed(l: &LoadModel, lod: Lod) -> Mesh {
    let last = l.bed_crest.len() - 1;
    let xs: Vec<(i32, i32)> = if lod.has(1) {
        l.bed_crest.clone()
    } else {
        vec![l.bed_crest[0], l.bed_crest[last / 2], l.bed_crest[last]]
    };
    let end = xs.len() - 1;
    let row = |i: usize| -> [P; 3] {
        let (x, crest) = xs[i];
        // The corners of the bin are cut, so the corners of the bed are pulled in.
        let cut = if i == 0 || i == end { l.bed_corner } else { 0 };
        let side = l.bed_half_z - cut;
        let sx = x - cut * x.signum();
        [[sx, 0, -side], [x, crest, 0], [sx, 0, side]]
    };
    let mut m = Mesh::new();
    for i in 0..end {
        let (a, b) = (row(i), row(i + 1));
        for k in 0..2 {
            m.face(&[a[k], a[k + 1], b[k + 1], b[k]], ORE_BED, [0, 1, 0]);
        }
    }
    m
}

/// A fixed spread of the corners of a lump: `lo..=hi` from the lump's number and the corner's.
fn jitter(lump: usize, corner: usize, lo: i32, hi: i32) -> i32 {
    let mut x = (lump as u32).wrapping_mul(0x9E37_79B1)
        ^ (corner as u32)
            .wrapping_mul(0x85EB_CA6B)
            .wrapping_add(0x5BD1_E995);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    lo + ((x >> 8) % (hi - lo + 1) as u32) as i32
}

/// One broken chunk: a foot of `sides` corners, a smaller, uneven and tilted top, no two alike. Open below.
fn lump(i: usize, l: &Lump, sides: usize) -> Mesh {
    let (x, y, z) = l.at;
    let mat: Mat = if l.light { ORE_LIGHT } else { ORE };
    let on = |r: i32, a: i32, h: i32| -> P { [x + scale(r, cos64(a)), h, z + scale(r, sin64(a))] };
    let (mut foot, mut top): (Vec<P>, Vec<P>) = (Vec::new(), Vec::new());
    for k in 0..sides {
        let j = |n: usize, lo: i32, hi: i32| jitter(i, n + k, lo, hi);
        let a = l.turn + (k * 64 / sides) as i32 + j(0, -2, 2);
        let r0 = l.r * j(10, 900, 1100) / 1000;
        let r1 = l.r * j(20, 520, 820) / 1000;
        let p = on(r1, a + j(30, -2, 2), y + l.h * j(40, 640, 1000) / 1000);
        let q = on(r1, a + j(50, -2, 2), 0);
        foot.push(on(r0, a, y));
        top.push([p[0], p[1], q[2]]);
    }
    let mut m = Mesh::new();
    for k in 0..sides {
        let n = (k + 1) % sides;
        // Outward: from the middle of the lump through the middle of this side.
        let out = [
            i64::from(foot[k][0] + foot[n][0] - 2 * x),
            0,
            i64::from(foot[k][2] + foot[n][2] - 2 * z),
        ];
        m.face(&[foot[k], top[k], top[n]], mat, out);
        m.face(&[foot[k], top[n], foot[n]], mat, out);
    }
    m.face(&top, mat, [0, 1, 0]);
    m
}
