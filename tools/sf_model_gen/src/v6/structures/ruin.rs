//! What a destroyed building leaves (WP11.14l-1, `docs/rules/ruin_models.md`): [`rubble_heap`], the shared piece, and the
//! neutral rubble models made of it ([`STEMS`]), one per footprint of `wrecks.ron`. A heap is a low uneven mound with a
//! ragged outline that runs out into the ground, the corners of the building still standing on it with broken tops,
//! tilted shards of floor slab, bent girders and charred timber, and a spill of brick and concrete lumps round the
//! walls. There is no plate under it and no player colour on it.
//!
//! The numbers are the `ruin` block of `assets/design/structures_v6.ron` ([`Ruin`]). Whole numbers only, every place
//! and size from a hash of the heap's seed, so the bytes are the same on every platform. A coarser level keeps the same
//! walls and the same outline points, fewer of them.

use serde::Deserialize;

use super::config::{ExtraMaterial, SURFACES};
use super::geom::Spot;
use super::{Config, Palette, paint};
use crate::kit::{
    Lod, Mat, Mesh, Model, Node, ONE, P, Tri, cos64, cuboid, loft, on_circle, scale, sin64,
};
use crate::paint::charts::isqrt;
use crate::paint::noise::value;
use crate::stages::hash;
use crate::v6::kit::arch_config::ArchConfig;

/// The models of this file, in the order they are written.
pub const STEMS: [&str; 6] = [
    "neutral_rubble_1x1",
    "neutral_rubble_2x2",
    "neutral_rubble_2x3",
    "neutral_rubble_3x4",
    "neutral_rubble_4x4",
    "neutral_rubble_4x5",
];

/// The `ruin` block.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Ruin {
    /// Materials only the ruins have, after the structures' own.
    pub materials: Vec<ExtraMaterial>,
    /// The side of the image of one heap.
    pub side: u32,
    pub mound: Mound,
    pub wall: Wall,
    pub shard: Shard,
    pub lump: Lump,
    pub beam: Beam,
    /// The soot round a fire: radius and tone (per mille) in the middle.
    pub soot: (i32, u16),
    /// The four flat stones on the footprint's corners: side and height.
    pub corner_mm: (i32, i32),
    pub heaps: Vec<Heap>,
}

/// The mound. Shares are per mille of the outline's distance from the middle.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Mound {
    /// Points round the outline per level; the first divides 64, the others divide the first.
    pub points: (i32, i32, i32),
    /// The rings inside the outline per level, from the outside in.
    pub rings: (Vec<i32>, Vec<i32>, Vec<i32>),
    /// How far the outline is pulled in at most by its hash, and three points of every four besides.
    pub ragged_permille: i32,
    pub bite_permille: i32,
    /// How uneven the top is (per mille of its height, either way) and how far its humps lie apart.
    pub rough_permille: i32,
    pub hump_mm: i32,
}

/// The walls still standing.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Wall {
    pub thick_mm: i32,
    /// Pieces an arm is broken into along its length, per level.
    pub teeth: (i32, i32, i32),
    /// The height left at the end of an arm, per mille of the corner's.
    pub end_permille: i32,
    /// How far a tooth stands out or is bitten in (per mille of the corner's height), and the slope of its top.
    pub jag_permille: i32,
    pub slope_mm: i32,
}

/// The slab shards: radius (least, most), thickness, tilt (sixty-fourths, at most).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Shard {
    pub radius_mm: (i32, i32),
    pub thick_mm: i32,
    pub tilt: i32,
}

/// The lumps of brick and concrete: length (least, most), how far from a wall they roll, the share lying by a wall and
/// the share of brick (per mille).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Lump {
    pub length_mm: (i32, i32),
    pub roll_mm: i32,
    pub by_wall_permille: i32,
    pub brick_permille: i32,
}

/// The beams: length (least, most), section (half width, height) of the steel and of the timber, and how far the steel
/// is bent up.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Beam {
    pub length_mm: (i32, i32),
    pub steel_mm: (i32, i32),
    pub timber_mm: (i32, i32),
    pub bend_mm: i32,
}

/// A wall corner still standing: its place (x, z), its height, the length of its arm along x and along z towards the
/// middle (0: no such arm) and whether it is brick (else concrete).
pub type Corner = (i32, i32, i32, i32, i32, bool);

/// One heap. Places are per mille of the footprint's half side.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Heap {
    pub cells: (i32, i32),
    pub seed: u32,
    pub peak_mm: i32,
    pub walls: Vec<Corner>,
    /// Counts per level.
    pub shards: (u32, u32, u32),
    pub lumps: (u32, u32, u32),
    pub steel: (u32, u32, u32),
    pub timber: (u32, u32, u32),
    /// Where it burns: a fire and its smoke each.
    pub fires: Vec<(i32, i32)>,
    /// Larger heaps (WP11.14l-2), all optional: how much bigger its slabs, lumps and girders are than those of the
    /// block (per mille; 1000: as they are), the extra hills (and hollows) of the mound and its rings at the finest level
    /// (empty: those of the block). A heap that leaves them out is the heap of 11.14l-1, byte for byte.
    #[serde(default = "thousand")]
    pub grow_permille: i32,
    #[serde(default)]
    pub humps: Vec<Hump>,
    #[serde(default)]
    pub rings: Vec<i32>,
}

fn thousand() -> i32 {
    1000
}

/// A hill (height above 0) or a hollow (below 0) in the mound: place (x, z) per mille of the half sides, radius and
/// height in mm.
pub type Hump = (i32, i32, i32, i32);

impl Heap {
    /// The file stem.
    pub fn stem(&self) -> String {
        format!("neutral_rubble_{}x{}", self.cells.0, self.cells.1)
    }
}

/// The materials the pieces are made of: `materials` has each of them.
const MATERIALS: [&str; 6] = [
    "ruin_rubble",
    "ruin_brick",
    "ruin_concrete",
    "ruin_plaster",
    "ruin_rust",
    "ruin_char",
];

/// How much longer a lump is on the coarser levels, in tenths.
const LUMP_FAR: i32 = 13;

/// What is wrong with the block, on cells of `cell_mm` (empty: nothing).
pub fn check(r: &Ruin, cell_mm: i32) -> Vec<String> {
    let mut e = Vec::new();
    for m in &r.materials {
        if m.surface == "team" || !SURFACES.contains(&m.surface.as_str()) {
            e.push(format!(
                "ruin.materials `{}`: surface `{}`",
                m.name, m.surface
            ));
        }
    }
    for name in MATERIALS {
        if r.materials.iter().filter(|m| m.name == name).count() != 1 {
            e.push(format!("ruin.materials: `{name}` must be there once"));
        }
    }
    let p = r.mound.points;
    if p.0 < 8 || p.1 < 6 || p.2 < 5 || 64 % p.0 != 0 || p.0 % p.1 != 0 || p.0 % p.2 != 0 {
        e.push(format!(
            "ruin.mound.points {p:?}: at least 8, 6 and 5; the first divides 64, the others the first"
        ));
    }
    for ring in [&r.mound.rings.0, &r.mound.rings.1, &r.mound.rings.2] {
        let falls = ring.windows(2).all(|w| w[1] < w[0]);
        if !falls || ring.first().is_none_or(|&v| v >= 1000) || ring.last().is_none_or(|&v| v < 1) {
            e.push(format!("ruin.mound.rings {ring:?}: falling, 999 to 1"));
        }
    }
    let (ragged, bite) = (r.mound.ragged_permille, r.mound.bite_permille);
    if !(0..=600).contains(&ragged) || !(0..=600 - ragged).contains(&bite) {
        e.push("ruin.mound: ragged and bite together 0 to 600".into());
    }
    let mut within = |name: &str, v: i32, lo: i32, hi: i32| {
        if !(lo..=hi).contains(&v) {
            e.push(format!("ruin.{name} = {v}: must be {lo} to {hi}"));
        }
    };
    within("mound.rough_permille", r.mound.rough_permille, 0, 1000);
    within("mound.hump_mm", r.mound.hump_mm, 100, 10_000);
    let w = &r.wall;
    within("wall.thick_mm", w.thick_mm, 100, 1000);
    within("wall.teeth.0", w.teeth.0, 1, 16);
    within("wall.teeth.1", w.teeth.1, 1, w.teeth.0);
    within("wall.teeth.2", w.teeth.2, 1, w.teeth.1);
    within("wall.end_permille", w.end_permille, 0, 1000);
    within("wall.jag_permille", w.jag_permille, 0, 1000);
    within("wall.slope_mm", w.slope_mm, 0, 1000);
    let mut pair = |name: &str, (least, most): (i32, i32), lo: i32, hi: i32| {
        within(name, least, lo, hi);
        within(name, most, least, hi);
    };
    pair("shard.radius_mm", r.shard.radius_mm, 100, 3000);
    pair("lump.length_mm", r.lump.length_mm, 50, 2000);
    pair("beam.length_mm", r.beam.length_mm, 200, 8000);
    within("shard.thick_mm", r.shard.thick_mm, 20, 600);
    within("shard.tilt", r.shard.tilt, 0, 15);
    within("lump.roll_mm", r.lump.roll_mm, 0, 5000);
    within("lump.by_wall_permille", r.lump.by_wall_permille, 0, 1000);
    within("lump.brick_permille", r.lump.brick_permille, 0, 1000);
    for (name, (wide, high)) in [
        ("beam.steel_mm", r.beam.steel_mm),
        ("beam.timber_mm", r.beam.timber_mm),
    ] {
        within(name, wide, 20, 600);
        within(name, high, 20, 600);
    }
    within("beam.bend_mm", r.beam.bend_mm, 0, 1000);
    within("soot radius", r.soot.0, 1, 10_000);
    within("soot tone", r.soot.1.into(), 1, 1000);
    within("side", r.side as i32, 256, 2048);
    within("corner_mm.0", r.corner_mm.0, 40, 1000);
    within("corner_mm.1", r.corner_mm.1, 0, 50);
    for h in &r.heaps {
        let mut bad = |what: &str| e.push(format!("ruin.heaps {}: {what}", h.stem()));
        if !(1..=8).contains(&h.cells.0) || !(1..=8).contains(&h.cells.1) {
            bad("cells 1 to 8 each way");
            continue;
        }
        let half = (h.cells.0 * cell_mm / 2, h.cells.1 * cell_mm / 2);
        let inside = |x: i32, z: i32| x.abs() <= 1000 && z.abs() <= 1000;
        if !(100..=3000).contains(&h.peak_mm) {
            bad("peak_mm 100 to 3000");
        }
        // Only a large heap carries a wall over 2.6 m.
        let tallest = if h.grow_permille > 1000 { 3000 } else { 2600 };
        if h.walls
            .iter()
            .any(|w| !(600..=tallest).contains(&w.2) || !inside(w.0, w.1))
        {
            bad(&format!(
                "a wall stands 600 to {tallest} mm, in the footprint"
            ));
        }
        if !(1000..=3000).contains(&h.grow_permille) {
            bad("grow_permille 1000 to 3000");
        }
        if h.humps
            .iter()
            .any(|u| !inside(u.0, u.1) || u.2 < 500 || u.3.abs() > 2500)
        {
            bad("humps in the footprint, radius 500 up, height 2500 at most either way");
        }
        // As the block's own: a ring outside the one before it folds the mound over itself.
        if h.rings.iter().any(|q| !(1..1000).contains(q))
            || h.rings.windows(2).any(|w| w[1] >= w[0])
        {
            bad("its rings: falling, 999 to 1");
        }
        let arm = |len: i32, half: i32| (0..=2 * half).contains(&len);
        if h.walls
            .iter()
            .any(|w| !arm(w.3, half.0) || !arm(w.4, half.1))
        {
            bad("an arm is 0 or longer and no longer than the footprint");
        }
        if h.lumps != (0, 0, 0) {
            if h.walls.is_empty() {
                bad("lumps fall off walls, and `walls` is empty");
            }
            if r.lump.length_mm.1 * LUMP_FAR / 10 > half.0.min(half.1) {
                bad("a lump is longer than the half side");
            }
        }
        if h.fires.is_empty() || !h.fires.iter().all(|f| inside(f.0, f.1)) {
            bad("at least one fire, in the footprint");
        }
    }
    e
}

fn pick(v: (u32, u32, u32), lod: Lod) -> u32 {
    [v.0, v.1, v.2][usize::from(lod.0)]
}

/// A hash as a number.
fn h(seed: u32) -> i32 {
    hash(seed) as i32
}

/// A hashed number from `lo` to `hi`.
fn span(seed: u32, (lo, hi): (i32, i32)) -> i32 {
    lo + (hi - lo) * h(seed) / 999
}

/// `p` turned by `k` sixty-fourths about `axis`.
fn turned(p: P, axis: usize, k: i32) -> P {
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let (s, c) = (sin64(k), cos64(k));
    let mut out = p;
    out[a] = scale(p[a], c) - scale(p[b], s);
    out[b] = scale(p[a], s) + scale(p[b], c);
    out
}

/// Tilt a piece about x and z, turn it about y by a hash and put it at `at`.
fn put(mut m: Mesh, tilt: (i32, i32), yaw: u32, at: P) -> Mesh {
    let yaw = h(yaw) * 64 / 1000;
    for v in m.tris.iter_mut().flat_map(|t| t.v.iter_mut()) {
        *v = turned(turned(turned(*v, 0, tilt.0), 2, tilt.1), 1, yaw);
    }
    m.moved(at)
}

/// The height of the highest of `tris` over `(x, z)`; `None` beside them.
pub fn surface_at(tris: &[Tri], x: i32, z: i32) -> Option<i32> {
    let (px, pz) = (i64::from(x), i64::from(z));
    let mut top = None;
    for t in tris {
        let v = t.v.map(|p| p.map(i64::from));
        let edge =
            |a: [i64; 3], b: [i64; 3]| (b[0] - a[0]) * (pz - a[2]) - (b[2] - a[2]) * (px - a[0]);
        let w = [edge(v[1], v[2]), edge(v[2], v[0]), edge(v[0], v[1])];
        let area: i64 = w.iter().sum();
        if area == 0 || !(w.iter().all(|&e| e >= 0) || w.iter().all(|&e| e <= 0)) {
            continue;
        }
        let y = ((w[0] * v[0][1] + w[1] * v[1][1] + w[2] * v[2][1]) / area) as i32;
        top = top.max(Some(y));
    }
    top
}

/// Builds the pieces of one heap at one level.
struct Yard<'a> {
    r: &'a Ruin,
    h: &'a Heap,
    pal: &'a Palette,
    lod: Lod,
    half: (i32, i32),
}

impl Yard<'_> {
    /// A place given per mille of the half sides.
    fn at(&self, x: i32, z: i32) -> [i32; 2] {
        [x * self.half.0 / 1000, z * self.half.1 / 1000]
    }

    /// The outline of the mound at point `k` of the finest level: a rectangle with well rounded corners, torn.
    fn rim(&self, k: i32) -> [i32; 2] {
        let m = &self.r.mound;
        let [c, s] = on_circle(ONE, k, m.points.0 as u32);
        // Between a circle and the rectangle.
        // A large heap is rounder: a rim that is near a rectangle has corners of 90 degrees.
        let square = if self.h.grow_permille > 1000 { 3 } else { 6 };
        let far = (c.abs().max(s.abs()) * square + ONE * (10 - square)) / 10;
        let pull = if self.h.grow_permille > 1000 {
            // A large heap's rim is a line of lobes of uneven size: pulls at anchors that lie 3 to 5 points apart, the
            // points between on the straight line from one to the next; a few anchors reach all the way out (every third, from a place that depends on the seed), tongues of
            // spill where a wall fell outwards, and the anchors next to them are drawn in so that the tongue stands out.
            const ANCHORS: [i32; 8] = [0, 3, 8, 11, 16, 19, 25, 28];
            let n = m.points.0;
            let shift = (self.h.seed % 8) as i32;
            let kk = (k - shift).rem_euclid(n);
            let i = ANCHORS.iter().rposition(|&a| a <= kk).unwrap_or(0);
            let value = |i: usize| -> i32 {
                let i = i % ANCHORS.len();
                let own = h(self.h.seed ^ (i as u32 * 131 + 9));
                let tongue = |i: usize| {
                    let i = i % ANCHORS.len();
                    i as u32 % 3 == self.h.seed % 3 && i != 7
                };
                if tongue(i) {
                    0
                } else {
                    let base = 30 + own * 110 / 1000;
                    if tongue(i + 1) || tongue(i + ANCHORS.len() - 1) {
                        base.max(100)
                    } else {
                        base
                    }
                }
            };
            let (a0, a1) = (ANCHORS[i], ANCHORS.get(i + 1).copied().unwrap_or(n));
            let (p0, p1) = (value(i), value(i + 1));
            let t = kk - a0;
            1000 - (p0 * (a1 - a0 - t) + p1 * t) / (a1 - a0)
        } else {
            1000 - m.ragged_permille * h(self.h.seed ^ (k as u32 * 37 + 5)) / 1000
                - m.bite_permille * i32::from(k % 4 != 0)
        };
        let along = |v: i32, half: i32| {
            (i64::from(v) * i64::from(half) * i64::from(pull) / 1000 / i64::from(far)) as i32
        };
        [along(c, self.half.0), along(s, self.half.1)]
    }

    fn mound(&self) -> Mesh {
        let m = &self.r.mound;
        let lod = usize::from(self.lod.0);
        let n = [m.points.0, m.points.1, m.points.2][lod];
        let rings = if lod == 0 && !self.h.rings.is_empty() {
            &self.h.rings
        } else {
            [&m.rings.0, &m.rings.1, &m.rings.2][lod]
        };
        let step = m.points.0 / n;
        let mat = self.pal.mat("ruin_rubble");
        let up = [0, 1, 0];
        // A dome that runs out flat at the rim, with humps and hollows of `hump_mm`: by place, so every level has them.
        let height = |share: i32, [x, z]: [i32; 2]| {
            let full = self.h.peak_mm * (1000 - share * share / 1000) / 1000;
            let j = value([x, 0, z], [m.hump_mm; 3], self.h.seed) - 512;
            let base = full * (1000 + j * m.rough_permille / 512) / 1000;
            // The hills and hollows of a large heap, by place, so every level has them.
            let extra: i32 = self
                .h
                .humps
                .iter()
                .map(|&(hx, hz, rad, up)| {
                    let [cx, cz] = self.at(hx, hz);
                    let (dx, dz) = (i64::from(x - cx), i64::from(z - cz));
                    let r2 = i64::from(rad) * i64::from(rad);
                    let t = ((r2 - dx * dx - dz * dz).max(0) * 1000 / r2) as i32;
                    up * (t * t / 1000) / 1000
                })
                .sum();
            if self.h.humps.is_empty() {
                base
            } else {
                (base + extra).max(60)
            }
        };
        let ring = |share: i32| -> Vec<P> {
            (0..n)
                .map(|i| {
                    let [x, z] = self.rim(i * step).map(|v| v * share / 1000);
                    let y = if share == 1000 {
                        0
                    } else {
                        height(share, [x, z])
                    };
                    [x, y, z]
                })
                .collect()
        };
        let mut out = Mesh::new();
        let mut outer = ring(1000);
        let next = |i: usize| (i + 1) % n as usize;
        for &share in rings {
            let inner = ring(share);
            for i in 0..n as usize {
                out.face(&[outer[i], outer[next(i)], inner[next(i)]], mat, up);
                out.face(&[outer[i], inner[next(i)], inner[i]], mat, up);
            }
            outer = inner;
        }
        let top = [0, height(0, [0, 0]), 0];
        for i in 0..n as usize {
            out.face(&[outer[i], outer[next(i)], top], mat, up);
        }
        out
    }

    /// One arm of a standing corner: `axis` 0 runs along x, 1 along z, from `corner` towards the middle.
    fn arm(&self, corner: [i32; 2], axis: usize, len: i32, wall: &Corner, seed: u32) -> Mesh {
        let w = &self.r.wall;
        let (high, brick) = (wall.2, wall.5);
        let teeth = [w.teeth.0, w.teeth.1, w.teeth.2][usize::from(self.lod.0)];
        let sign = corner.map(|c| if c < 0 { -1 } else { 1 });
        let [outside, inside, broken] = if brick {
            ["arch_brick", "ruin_plaster", "arch_brick"]
        } else {
            ["ruin_concrete"; 3]
        }
        .map(|n| self.pal.mat(n));
        // `a` along the arm, `o` from the outer face inwards.
        let world = |a: i32, y: i32, o: i32| -> P {
            let mut q = corner;
            q[axis] -= sign[axis] * a;
            q[1 - axis] -= sign[1 - axis] * o;
            [q[0], y, q[1]]
        };
        let dir = |along: i32, out: i32| -> [i64; 3] {
            let mut q = [0i64; 2];
            q[axis] = i64::from(-sign[axis] * along);
            q[1 - axis] = i64::from(sign[1 - axis] * out);
            [q[0], 0, q[1]]
        };
        // The finest level's teeth; a coarser one takes the mean of those it joins.
        let fine = w.teeth.0;
        let tooth = |k: i32| {
            let fall = high * (1000 - (1000 - w.end_permille) * k / (fine - 1).max(1)) / 1000;
            let jag = if k == 0 {
                0
            } else {
                (h(seed ^ (k as u32 * 17 + 3)) - 500) * w.jag_permille / 500
            };
            (fall + high * jag / 1000).max(150)
        };
        let edge = |k: i32| {
            let j = if k == 0 || k == fine {
                0
            } else {
                (h(seed ^ (k as u32 * 29 + 7)) - 500) * len / fine / 1600
            };
            len * k / fine + j
        };
        let t = w.thick_mm;
        let start = if axis == 0 { 0 } else { t };
        // The upright face across the wall at `a` between two heights.
        let step = |m: &mut Mesh, a: i32, lo: i32, hi: i32, along: i32| {
            m.face(
                &[
                    world(a, lo, 0),
                    world(a, lo, t),
                    world(a, hi, t),
                    world(a, hi, 0),
                ],
                broken,
                dir(along, 0),
            );
        };
        let mut m = Mesh::new();
        let (mut before, mut a0) = (0, start);
        for i in 0..teeth {
            let (k0, k1) = (fine * i / teeth, fine * (i + 1) / teeth);
            let a1 = edge(k1).max(a0 + 60);
            let (y0, y1) = if teeth == 1 {
                // From far an arm is one slanted piece, or its corner would sink to the mean.
                (high, tooth(fine - 1))
            } else {
                let y = if k0 == 0 {
                    high
                } else {
                    (k0..k1).map(tooth).sum::<i32>() / (k1 - k0)
                };
                let lean = (h(seed ^ (k0 as u32 * 41 + 11)) - 350) * w.slope_mm / 500;
                // The corner itself is the highest point.
                (y, (y - lean).clamp(120, high.max(121)))
            };
            for (o, mat, out) in [(0, outside, 1), (t, inside, -1)] {
                m.face(
                    &[
                        world(a0, 0, o),
                        world(a1, 0, o),
                        world(a1, y1, o),
                        world(a0, y0, o),
                    ],
                    mat,
                    dir(0, out),
                );
            }
            m.face(
                &[
                    world(a0, y0, 0),
                    world(a1, y1, 0),
                    world(a1, y1, t),
                    world(a0, y0, t),
                ],
                broken,
                [0, 1, 0],
            );
            if y0 > before {
                step(&mut m, a0, before, y0, -1);
            } else {
                step(&mut m, a0, y0, before, 1);
            }
            (before, a0) = (y1, a1);
        }
        step(&mut m, a0, 0, before, 1);
        m
    }

    fn walls(&self) -> Mesh {
        let mut m = Mesh::new();
        for (i, w) in self.h.walls.iter().enumerate() {
            let c = self.at(w.0, w.1);
            let seed = self.h.seed.wrapping_mul(7).wrapping_add(i as u32 * 401);
            for (axis, len) in [(0, w.3), (1, w.4)] {
                if len > 0 {
                    m.add(self.arm(c, axis, len, w, seed ^ (axis as u32 * 977)));
                }
            }
        }
        m
    }

    /// A hashed place inside the ragged outline, `reach` per mille of the way out at most.
    fn spot(&self, s: u32, reach: i32) -> [i32; 2] {
        let k = h(s ^ 0x51) * self.r.mound.points.0 / 1000;
        // The square root spreads them evenly over the ground.
        let share = isqrt(i128::from(hash(s ^ 0x77)) * 1000) as i32 * reach / 1000;
        self.rim(k).map(|v| v * share / 1000)
    }

    fn ground(&self, mound: &Mesh, [x, z]: [i32; 2]) -> i32 {
        surface_at(&mound.tris, x, z).unwrap_or(0)
    }

    fn shards(&self, mound: &Mesh) -> Mesh {
        let c = &self.r.shard;
        let mat = self.pal.mat("ruin_concrete");
        let sides = if self.lod.0 == 0 { 6 } else { 4 };
        let mut out = Mesh::new();
        for i in 0..pick(self.h.shards, self.lod) {
            let s = self.h.seed.wrapping_mul(13).wrapping_add(i * 61 + 900);
            let at = self.spot(s, 700);
            // The first are the biggest: a coarser level keeps those.
            let r = c.radius_mm.1 - (c.radius_mm.1 - c.radius_mm.0) * i.min(10) as i32 / 10;
            let r = (r * self.h.grow_permille / 1000).min(self.half.0 * 2 / 5);
            let ring = |share: i32| -> Vec<[i32; 2]> {
                (0..sides)
                    .map(|k| {
                        let rr = r * (680 + h(s ^ (k as u32 * 19 + 2)) * 320 / 1000) / 1000;
                        let [x, z] = on_circle(rr * share / 1000, k * 64 / sides, 64);
                        [x, z * 3 / 4]
                    })
                    .collect()
            };
            let piece = loft(
                &[(ring(1000), 0), (ring(930), c.thick_mm)],
                &[mat],
                Some(mat),
                (self.lod.0 == 0).then_some(mat),
            );
            let tilt = |salt: u32| (h(s ^ salt) - 500) * c.tilt / 500;
            let (tx, tz) = (tilt(0x31), tilt(0x32));
            // Its low edge bites into the heap.
            let y = self.ground(mound, at) + r * (tx.abs() + tz.abs()) / 40;
            // The slabs of a large heap are older and dirtier: darker, and from one to the next more different.
            let tone = if self.h.grow_permille > 1000 {
                640 + hash(s ^ 0x33) as u16 / 4
            } else {
                820 + hash(s ^ 0x33) as u16 / 6
            };
            out.add(put(piece, (tx, tz), s ^ 0x34, [at[0], y, at[1]]).toned(tone));
        }
        out
    }

    /// Where lump `s` lies: fallen off a wall, along one of its arms and mostly outwards, or anywhere on the heap.
    fn lump_at(&self, i: u32, s: u32) -> [i32; 2] {
        let c = &self.r.lump;
        if h(s ^ 0x41) >= c.by_wall_permille {
            return self.spot(s, 1000);
        }
        let (x, z, _, ax, az, _) = self.h.walls[i as usize % self.h.walls.len()];
        let mut at = self.at(x, z);
        let axis = usize::from(ax == 0 || (az > 0 && h(s ^ 0x42) < 500));
        let len = [ax, az][axis];
        at[axis] -= at[axis].signum() * len * h(s ^ 0x43) / 770;
        let roll = c.roll_mm * h(s ^ 0x44) / 1000 * h(s ^ 0x45) / 1000 + 60;
        let out = if h(s ^ 0x46) < 650 {
            roll
        } else {
            -roll - self.r.wall.thick_mm
        };
        at[1 - axis] += at[1 - axis].signum() * out;
        at
    }

    fn lumps(&self, mound: &Mesh) -> Mesh {
        let c = &self.r.lump;
        let mut out = Mesh::new();
        for i in 0..pick(self.h.lumps, self.lod) {
            let s = self.h.seed.wrapping_mul(29).wrapping_add(i * 83 + 3000);
            let l = span(s ^ 0x47, c.length_mm) * (1000 + self.h.grow_permille) / 2000;
            // Fewer and a little bigger from further off.
            let l = if self.lod.0 > 0 { l * LUMP_FAR / 10 } else { l };
            let [x, z] = self.lump_at(i, s);
            let at = [
                x.clamp(-self.half.0 + l, self.half.0 - l),
                z.clamp(-self.half.1 + l, self.half.1 - l),
            ];
            let (hx, hz) = (l / 2, l * (22 + h(s ^ 0x48) / 60) / 100);
            let high = l * (30 + h(s ^ 0x49) / 50) / 100;
            let kind = h(s ^ 0x4a);
            let mat = if kind < c.brick_permille {
                "ruin_brick"
            } else if kind < c.brick_permille + (1000 - c.brick_permille) * 7 / 10 {
                "ruin_concrete"
            } else {
                "ruin_char"
            };
            let tilt = |salt: u32| (h(s ^ salt) - 500) * 6 / 500;
            let y = self.ground(mound, at) - high / 5;
            let tone = 700 + (hash(s ^ 0x4b) * 3 / 10) as u16;
            let block = cuboid([-hx, 0, -hz], [hx, high, hz], self.pal.mat(mat));
            let tilts = (tilt(0x4c), tilt(0x4d));
            out.add(put(block, tilts, s ^ 0x4e, [at[0], y, at[1]]).toned(tone));
        }
        out
    }

    /// Each beam by itself.
    fn beams(&self, mound: &Mesh) -> Vec<Mesh> {
        let c = &self.r.beam;
        let mut out = Vec::new();
        for (steel, count) in [(true, self.h.steel), (false, self.h.timber)] {
            for i in 0..pick(count, self.lod) {
                let salt = i * 97 + 7000 + u32::from(steel) * 501;
                let s = self.h.seed.wrapping_mul(43).wrapping_add(salt);
                let len = (span(s ^ 0x61, c.length_mm) * self.h.grow_permille / 1000)
                    .min(self.half.0 * 11 / 10);
                let at = self.spot(s, 520);
                let (e, b) = (len / 2, c.bend_mm * self.h.grow_permille / 1000);
                let (section, mat, line) = if !steel {
                    (c.timber_mm, "ruin_char", vec![(-e, 0), (e, 0)])
                } else if self.lod.0 == 0 {
                    let line = vec![(-e, 0), (-e / 4, b), (e * 2 / 5, b * 7 / 10), (e, -b / 3)];
                    (c.steel_mm, "ruin_rust", line)
                } else {
                    (c.steel_mm, "ruin_rust", vec![(-e, 0), (0, b), (e, -b / 3)])
                };
                // One end lies in the heap, the other sticks out of it.
                let tilt = 2 + h(s ^ 0x62) * 4 / 1000;
                let wide = (1000 + self.h.grow_permille) / 2;
                let section = (section.0 * wide / 1000, section.1 * wide / 1000);
                let m = girder(&line, section, self.pal.mat(mat));
                let tilts = (h(s ^ 0x63) / 250, tilt);
                let m = put(m, tilts, s ^ 0x64, [at[0], 0, at[1]]);
                // The heap falls away under it: its lowest point is in the heap where that point is.
                let points = m.tris.iter().flat_map(|t| t.v);
                let low = points.min_by_key(|p| p[1]).unwrap_or_default();
                let bite = self.ground(mound, [low[0], low[2]]) - low[1] - section.1 / 3;
                let y = (self.ground(mound, at) + len * tilt / 26).min(bite);
                out.push(m.moved([0, y, 0]));
            }
        }
        out
    }

    /// Four flat stones on the footprint's corners: every heap reaches exactly as far as its footprint, so the game
    /// draws it at its own size.
    fn corners(&self) -> Mesh {
        let (side, y) = self.r.corner_mm;
        let mat = self.pal.mat("st_earth");
        let mut m = Mesh::new();
        for (sx, sz) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            let (x, z) = (sx * self.half.0, sz * self.half.1);
            let stone = [[x, y, z], [x - sx * side, y, z], [x, y, z - sz * side]];
            m.face(&stone, mat, [0, 1, 0]);
        }
        m
    }
}

/// A beam along x through `line` (place and height of its ends and joints) of half width `w` and height `h`, closed at
/// the ends.
fn girder(line: &[(i32, i32)], (w, h): (i32, i32), mat: Mat) -> Mesh {
    let ring = |(x, y): (i32, i32)| [[x, y, -w], [x, y, w], [x, y + h, w], [x, y + h, -w]];
    let mut m = Mesh::new();
    for p in line.windows(2) {
        let (a, b) = (ring(p[0]), ring(p[1]));
        let sides = [[0, -1, 0], [0, 0, 1], [0, 1, 0], [0, 0, -1]];
        for (i, out) in sides.into_iter().enumerate() {
            let j = (i + 1) % 4;
            m.face(&[a[i], a[j], b[j], b[i]], mat, out);
        }
    }
    m.face(&ring(line[0]), mat, [-1, 0, 0]);
    m.face(&ring(line[line.len() - 1]), mat, [1, 0, 0]);
    m
}

/// What [`rubble_heap`] makes.
pub struct Pile {
    pub mesh: Mesh,
    /// The mound of this level, and with the slab shards on it: what a fire stands on.
    pub mound: Mesh,
    pub bed: Mesh,
    /// Each beam of this level by itself.
    pub beams: Vec<Mesh>,
    /// `fx_fire_<n>` and `fx_smoke_<n>`, each on the bed of the finest level: never on the tip of a wall or a beam.
    pub anchors: Vec<(String, P)>,
    /// The soot round the fires.
    pub soot: Vec<Spot>,
}

/// The shared piece: heap `h` over a footprint of half sides `half` (mm) at level `lod`, standing on y = 0.
pub fn rubble_heap(r: &Ruin, h: &Heap, pal: &Palette, half: (i32, i32), lod: Lod) -> Pile {
    let at = |lod: Lod| {
        let y = Yard {
            r,
            h,
            pal,
            lod,
            half,
        };
        let mound = y.mound();
        let shards = y.shards(&mound);
        let beams = y.beams(&mound);
        let bed = mound.clone().with(shards.clone());
        let mut m = y.walls();
        m.add(shards);
        m.add(y.lumps(&mound));
        for b in &beams {
            m.add(b.clone());
        }
        m.add(y.corners());
        // Nothing reaches under the ground.
        for v in m.tris.iter_mut().flat_map(|t| t.v.iter_mut()) {
            v[1] = v[1].max(0);
        }
        m.tris.retain(|t| t.normal() != [0, 0, 0]);
        Pile {
            mesh: mound.clone().with(m),
            mound,
            bed,
            beams,
            anchors: Vec::new(),
            soot: Vec::new(),
        }
    };
    let whole = at(Lod(0));
    let mut anchors = Vec::new();
    let mut soot = Vec::new();
    for (i, f) in h.fires.iter().enumerate() {
        let (x, z) = (f.0 * half.0 / 1000, f.1 * half.1 / 1000);
        let c = [x, surface_at(&whole.bed.tris, x, z).unwrap_or(0), z];
        anchors.push((format!("fx_fire_{i}"), c));
        anchors.push((format!("fx_smoke_{i}"), c));
        // On the smallest heap it leaves the rim as it is.
        let (r, tone) = (r.soot.0.min(half.0 * 11 / 20), r.soot.1);
        soot.push(Spot::Ball { c, r, tone });
    }
    let pile = if lod.0 == 0 { whole } else { at(lod) };
    Pile {
        anchors,
        soot,
        ..pile
    }
}

/// The loose pieces of heap `h` only, for a building that still stands (WP11.14l-4): the mound, the shards, the lumps
/// and the beams, without walls or corner stones. `h.walls` says where the walls stand that the lumps fell off.
pub fn rubble_bed(r: &Ruin, h: &Heap, pal: &Palette, half: (i32, i32), lod: Lod) -> Mesh {
    let y = Yard {
        r,
        h,
        pal,
        lod,
        half,
    };
    let mound = y.mound();
    let mut m = mound.clone().with(y.shards(&mound)).with(y.lumps(&mound));
    for b in y.beams(&mound) {
        m.add(b);
    }
    for v in m.tris.iter_mut().flat_map(|t| t.v.iter_mut()) {
        v[1] = v[1].max(0);
    }
    m.tris.retain(|t| t.normal() != [0, 0, 0]);
    m
}

/// The config and its palette, which has the ruins' materials behind the structures' own.
pub fn setup(k: &ArchConfig, c: &Config) -> (Config, Palette) {
    (c.clone(), Palette::new(k, c))
}

/// Heap `h` as a model, and its soot. `c` and `pal` are [`setup`]'s.
pub fn model(c: &Config, pal: &Palette, h: &Heap) -> (Model, Vec<Spot>) {
    let half = (h.cells.0 * c.cell_mm / 2, h.cells.1 * c.cell_mm / 2);
    let m = Model::new(&h.stem(), pal.materials.clone(), |lod| {
        let pile = rubble_heap(&c.ruin, h, pal, half, lod);
        let mut body = Node::part("body", [0, 0, 0], pile.mesh);
        for (n, p) in &pile.anchors {
            body = body.child(Node::empty(n, *p));
        }
        vec![body]
    });
    (m, rubble_heap(&c.ruin, h, pal, half, Lod(0)).soot)
}

/// Every heap of the config, painted: the model and its files.
pub fn paint_all(k: &ArchConfig, c: &Config) -> Vec<(Model, paint::PaintedSet)> {
    let (c, pal) = setup(k, c);
    let paint = |h| {
        let (m, soot) = model(&c, &pal, h);
        let set = paint::paint_set(std::slice::from_ref(&m), &[soot], &c, c.ruin.side);
        (m, set)
    };
    c.ruin.heaps.iter().map(paint).collect()
}

/// The files: per heap a glTF file and the one image it names.
pub fn files() -> Vec<(String, Vec<u8>)> {
    paint_all(&ArchConfig::shipped(), &Config::shipped())
        .into_iter()
        .flat_map(|(_, p)| {
            let mut out = p.glbs;
            out.push((p.png_name, p.png));
            out
        })
        .collect()
}
