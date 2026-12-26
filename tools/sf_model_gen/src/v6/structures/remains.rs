//! The cold ruin of a structure (WP11.14l-5, `docs/rules/structures_v6.md`, "The cold ruin"): what [`State::Ruin`]
//! (`super::states`) leaves of a recipe. It is built new, not cut out of the recipe: the finished building is only asked
//! where its walls stand, what they are made of and where their openings are ([`wall_lines`]), so the ruin stands exactly
//! where the building stood and a window leaves a notch where the window was. On that:
//!
//! - **stumps** of the walls ([`stumps`]): closed pieces with slanted tops, high at the corners and low between them,
//!   bare brick under the break where the plaster fell off;
//! - a low bed of rubble and ash inside the walls and `spill_mm` past them, with charred beams fallen across;
//! - the **yard** as `yards` of the block lists it: the slab in cracked, heaved plates and the wrecks of what stood on it.
//!
//! No player colour and no lamps. Whole numbers only; every place and size is a hash of the structure's seed.

use serde::Deserialize;

use super::config::{Loose, Wreck};
use super::geom::{Spot, centroid};
use super::ruin::surface_at;
use super::states::{Setup, rubble_of, volumes};
use crate::kit::{Lod, Mat, Mesh, P, PLAIN, Tone, Tri, cos64, on_circle, scale, sin64};
use crate::stages::hash;
use crate::v6::props::geo::tube;

/// The `remains` block. Millimetres; shares are per mille.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Remains {
    /// The side of the image of one ruin.
    pub side: u32,
    pub walls: Stumps,
    /// How far the rubble spills past the walls, and its heap in every volume.
    pub spill_mm: i32,
    pub bed: Loose,
    /// What fell outwards: a slope of rubble along the foot of every wall, this far out and this high against the wall,
    /// a point every `skirt_pitch_mm`, and the lumps on it per level for the whole structure.
    pub skirt_mm: (i32, i32),
    pub skirt_high_mm: (i32, i32),
    pub skirt_pitch_mm: i32,
    pub skirt_lumps: (u32, u32, u32),
    /// Charred beams lying from a wall into the shell, per level, for every volume (a smaller one its share); half thickness.
    pub beams: (u32, u32, u32),
    pub beam_half_mm: i32,
    /// The scorched floor: tone in the middle of a volume, reach past its half diagonal.
    pub floor_tone: u16,
    pub floor_reach_permille: i32,
    /// The scorch marks of the yard.
    pub scorch_tone: u16,
    /// Where it still smokes: places in the first volume, per mille of its half sides. A fire and its smoke each.
    pub fires: Vec<(i32, i32)>,
    pub slab: Slab,
    pub yards: Vec<Yard>,
}

/// The stumps of the walls.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Stumps {
    /// The heights left, per mille of the roof level: never under or over `limits`; at a corner; between the corners;
    /// how much more the back wall keeps in its middle (the camera looks at its inside).
    pub limits_permille: (i32, i32),
    pub corner_permille: (i32, i32),
    pub middle_permille: (i32, i32),
    pub back_permille: i32,
    /// The share of the pieces between the corners that is blown out down to the least height.
    pub blown_permille: u32,
    /// How far from a corner the wall has fallen to its middle height.
    pub corner_reach_mm: i32,
    /// The same of a tall corner (`Yard::tall`), per mille of that.
    pub tall_reach_permille: i32,
    /// The length of a piece, and how much its top falls along it.
    pub piece_mm: (i32, i32),
    pub slope_mm: (i32, i32),
    /// The bare brick under the break of a plastered wall.
    pub bare_mm: (i32, i32),
    pub tone: (i32, i32),
}

/// The yard's slab: plates of about this size, the crack between two, how far a corner of one is heaved up and how far
/// the outer edge is broken away.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Slab {
    pub plate_mm: i32,
    pub crack_mm: i32,
    pub heave_mm: i32,
    pub ragged_mm: i32,
    /// The share of the plates that is gone (earth and dust show).
    pub gone_permille: i32,
    /// The tones of the plates and of the bed in the cracks.
    pub tone: (i32, i32),
    pub bed_tone: i32,
    /// Dirt painted on the slab: spots, their radius and tone.
    pub dirt_spots: u32,
    pub dirt_radius_mm: (i32, i32),
    pub dirt_tone: u16,
    /// Small chips of brick and concrete lying on it, and dark cracks across its plates, per level (0, 1).
    pub chips: (u32, u32),
    pub cracks: (u32, u32),
}

/// A slab: x range, z range, height.
pub type Apron = ((i32, i32), (i32, i32), i32);

/// The yard of one structure (its record id).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Yard {
    pub id: String,
    /// x range, z range and height of its slab; `None`: no slab.
    pub slab: Option<Apron>,
    /// The corners that still stand tall: the volume, the corner (bit 0: the +x one, bit 1: the +z one), its height per
    /// mille of the roof level.
    pub tall: Vec<(usize, usize, i32)>,
    /// Scorch marks: x, z, radius.
    pub scorch: Vec<(i32, i32, i32)>,
    /// What lies there, and the coarsest level that still has it.
    pub litter: Vec<(u8, Litter)>,
}

/// A wrecked thing in a yard. `turn` is in sixty-fourths about the upright; heights are over the slab.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Litter {
    /// A burnt post or girder from one point to the other.
    Beam { from: P, to: P, half: i32 },
    /// A bent steel bar from one point over the second to the third.
    Bar { from: P, knee: P, to: P, half: i32 },
    /// A lattice lying on the ground, half as wide at its far end.
    Lattice {
        from: (i32, i32),
        to: (i32, i32),
        half: i32,
        bays: i32,
    },
    /// A tank torn open at one end, sunk in.
    Drum {
        at: (i32, i32),
        turn: i32,
        len: i32,
        radius: i32,
    },
    /// A machine crushed and burnt out, its lid beside it.
    Engine { at: (i32, i32), turn: i32, size: P },
    /// Loose burnt planks round a point.
    Planks { at: (i32, i32), reach: i32, n: u32 },
    /// Lumps of brick and concrete round a point.
    Lumps { at: (i32, i32), reach: i32, n: u32 },
    /// A rib of a vault: an arc of half span `half` and height `rise` in the plane turned by `turn`, standing from one
    /// foot as far as `upto` per mille of the arc, laid over by `tilt` per mille (1000: flat on the ground).
    Rib {
        at: (i32, i32),
        turn: i32,
        half: i32,
        rise: i32,
        upto: i32,
        tilt: i32,
    },
    /// The torn foot of a round tank or stack, `height` at its highest.
    Ring {
        at: (i32, i32),
        radius: i32,
        height: i32,
    },
    /// A bent roof sheet of half length and half width `size`.
    Sheet {
        at: (i32, i32),
        turn: i32,
        size: (i32, i32),
    },
    /// A low heap of ash.
    Ash {
        at: (i32, i32),
        radius: i32,
        height: i32,
    },
}

/// What is wrong with the block (empty: nothing). `half` gives the half sides of a record's footprint.
pub fn check(r: &Remains, half: impl Fn(&str) -> Option<(i32, i32)>) -> Vec<String> {
    let mut e = Vec::new();
    let mut within = |name: &str, v: i32, lo: i32, hi: i32| {
        if !(lo..=hi).contains(&v) {
            e.push(format!("remains.{name} = {v}: must be {lo} to {hi}"));
        }
    };
    let w = &r.walls;
    for (name, v, lo, hi) in [
        ("side", r.side as i32, 256, 2048),
        ("spill_mm", r.spill_mm, 0, 2000),
        ("beam_half_mm", r.beam_half_mm, 20, 200),
        ("floor_tone", r.floor_tone.into(), 300, 1000),
        ("floor_reach_permille", r.floor_reach_permille, 100, 3000),
        ("scorch_tone", r.scorch_tone.into(), 300, 1000),
        ("walls.limits_permille.0", w.limits_permille.0, 20, 500),
        (
            "walls.limits_permille.1",
            w.limits_permille.1,
            w.limits_permille.0 + 1,
            900,
        ),
        ("walls.back_permille", w.back_permille, 0, 500),
        ("walls.blown_permille", w.blown_permille as i32, 0, 600),
        ("skirt_mm.0", r.skirt_mm.0, 100, 1500),
        ("skirt_mm.1", r.skirt_mm.1, r.skirt_mm.0, 1500),
        ("skirt_high_mm.0", r.skirt_high_mm.0, 50, 1000),
        (
            "skirt_high_mm.1",
            r.skirt_high_mm.1,
            r.skirt_high_mm.0,
            1000,
        ),
        ("skirt_pitch_mm", r.skirt_pitch_mm, 300, 5000),
        ("walls.corner_reach_mm", w.corner_reach_mm, 300, 10_000),
        (
            "walls.tall_reach_permille",
            w.tall_reach_permille,
            1000,
            3000,
        ),
        ("slab.plate_mm", r.slab.plate_mm, 800, 6000),
        ("slab.crack_mm", r.slab.crack_mm, 0, 300),
        ("slab.heave_mm", r.slab.heave_mm, 0, 300),
        ("slab.ragged_mm", r.slab.ragged_mm, 0, 800),
        ("slab.gone_permille", r.slab.gone_permille, 0, 500),
        ("bed.peak_mm", r.bed.peak_mm, 100, 2000),
        ("slab.bed_tone", r.slab.bed_tone, 300, 1000),
        ("slab.dirt_tone", r.slab.dirt_tone.into(), 300, 1000),
        ("slab.dirt_spots", r.slab.dirt_spots as i32, 0, 200),
    ] {
        within(name, v, lo, hi);
    }
    for (name, (least, most), lo, hi) in [
        (
            "walls.corner_permille",
            w.corner_permille,
            w.limits_permille.0,
            w.limits_permille.1,
        ),
        (
            "walls.middle_permille",
            w.middle_permille,
            w.limits_permille.0,
            w.limits_permille.1,
        ),
        ("slab.tone", r.slab.tone, 300, 1000),
        ("slab.dirt_radius_mm", r.slab.dirt_radius_mm, 50, 3000),
        ("walls.piece_mm", w.piece_mm, 200, 5000),
        ("walls.slope_mm", w.slope_mm, 30, 1500),
        ("walls.bare_mm", w.bare_mm, 0, 3000),
        ("walls.tone", w.tone, 300, 1000),
    ] {
        within(name, least, lo, hi);
        within(name, most, least, hi);
    }
    if w.corner_permille.0 <= w.middle_permille.1 {
        e.push("remains.walls: the corners stand higher than the middles".into());
    }
    if r.fires.is_empty()
        || r.fires.len() > 2
        || r.fires.iter().any(|f| f.0.abs() > 900 || f.1.abs() > 900)
    {
        e.push("remains.fires: one or two, inside the first volume".into());
    }
    for y in &r.yards {
        let Some((hx, hz)) = half(&y.id) else {
            e.push(format!("remains.yards `{}`: no such record", y.id));
            continue;
        };
        let inside = |x: i32, z: i32| x.abs() <= hx && z.abs() <= hz;
        if let Some(((x0, x1), (z0, z1), h)) = y.slab
            && !(x0 < x1 && z0 < z1 && inside(x0, z0) && inside(x1, z1) && (20..=500).contains(&h))
        {
            e.push(format!(
                "remains.yards `{}`: the slab leaves the footprint",
                y.id
            ));
        }
        if y.tall
            .iter()
            .any(|t| t.1 > 3 || !(w.corner_permille.0..=w.limits_permille.1).contains(&t.2))
        {
            e.push(format!("remains.yards `{}`: a tall corner", y.id));
        }
        for (i, (_, l)) in y.litter.iter().enumerate() {
            let ok = match *l {
                Litter::Beam { from, to, half } => {
                    inside(from[0], from[2]) && inside(to[0], to[2]) && half > 0
                }
                Litter::Bar {
                    from,
                    knee,
                    to,
                    half,
                } => [from, knee, to].iter().all(|p| inside(p[0], p[2])) && half > 0,
                Litter::Lattice {
                    from,
                    to,
                    half,
                    bays,
                } => inside(from.0, from.1) && inside(to.0, to.1) && half > 0 && bays > 0,
                Litter::Drum {
                    at, len, radius, ..
                } => inside(at.0, at.1) && len > 0 && radius > 0,
                Litter::Engine { at, size, .. } => {
                    inside(at.0, at.1) && size.iter().all(|&s| s > 0)
                }
                Litter::Planks { at, reach, .. } | Litter::Lumps { at, reach, .. } => {
                    inside(at.0, at.1) && reach > 0
                }
                Litter::Rib {
                    at,
                    half,
                    rise,
                    upto,
                    tilt,
                    ..
                } => {
                    inside(at.0, at.1)
                        && half > 0
                        && rise > 0
                        && (1..=1000).contains(&upto)
                        && (0..=1000).contains(&tilt)
                }
                Litter::Ring { at, radius, height } | Litter::Ash { at, radius, height } => {
                    inside(at.0, at.1) && radius > 0 && height > 0
                }
                Litter::Sheet { at, size, .. } => inside(at.0, at.1) && size.0 > 0 && size.1 > 0,
            };
            if !ok {
                e.push(format!("remains.yards `{}`: litter {i}: {l:?}", y.id));
            }
        }
    }
    e
}

/// A hashed number from `lo` to `hi`.
fn span(seed: u32, (lo, hi): (i32, i32)) -> i32 {
    lo + (hi - lo) * hash(seed) as i32 / 999
}

fn hashed_tone(seed: u32, range: (i32, i32)) -> Tone {
    span(seed, range) as Tone
}

/// The outer face of one wall of a building, found on its finished model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallLine {
    pub vol: usize,
    /// The wall runs along `k` (0 x, 2 z) from `lo` to `hi`; its outer face is at `at` and looks to `sign` along the
    /// other axis.
    pub k: usize,
    pub lo: i32,
    pub hi: i32,
    pub at: i32,
    pub sign: i32,
    pub mat: Mat,
}

/// The materials a wall can be of.
const WALLS: [&str; 10] = [
    "arch_plaster",
    "arch_plaster_dark",
    "arch_brick",
    "arch_stone",
    "arch_planks",
    "arch_planks_old",
    "arch_corrugated",
    "st_concrete",
    "st_plate",
    "st_plate_dark",
];

/// Where the walls of the finished building stand: on every side of every volume the plane and the material that most of
/// the outward wall lies in; none where another volume has the wall (a fifth of the side or less is wall: the ends of its other two).
pub fn wall_lines(set: &Setup) -> Vec<WallLine> {
    let whole = set.finished();
    let mats: Vec<Mat> = WALLS.iter().map(|n| set.pal.mat(n)).collect();
    let mut out = Vec::new();
    for (vi, (lo, hi)) in volumes(&whole).iter().enumerate() {
        for (k, sign) in [(0, 1), (0, -1), (2, 1), (2, -1)] {
            let o: usize = k ^ 2;
            let edge = if sign > 0 { hi[o] } else { lo[o] };
            // Area per plane and material.
            let mut found: Vec<(i32, Mat, i64)> = Vec::new();
            for t in &whole.body.tris {
                let (n, c) = (t.normal(), centroid(t));
                let near = (edge - c[o]) * sign;
                if !mats.contains(&t.mat)
                    || n[o] * i64::from(sign) <= 0
                    || n[1] != 0
                    || n[k] != 0
                    || !(-60..=1100).contains(&near)
                    || !(lo[k]..=hi[k]).contains(&c[k])
                    || c[1] > hi[1]
                {
                    continue;
                }
                match found.iter_mut().find(|f| f.0 == c[o] && f.1 == t.mat) {
                    Some(f) => f.2 += n[o].abs(),
                    None => found.push((c[o], t.mat, n[o].abs())),
                }
            }
            let Some(&(at, mat, area)) = found.iter().max_by_key(|f| (f.2, f.0)) else {
                continue;
            };
            let side = i64::from(hi[k] - lo[k]) * i64::from(hi[1] - lo[1].max(0));
            // `area` is twice the area of the triangles.
            if area * 5 / 2 <= side {
                continue;
            }
            let on = whole
                .body
                .tris
                .iter()
                .filter(|t| t.mat == mat && t.v.iter().all(|p| p[o] == at));
            let ks: Vec<i32> = on
                .flat_map(|t| t.v.map(|p| p[k]))
                .filter(|v| (lo[k] - 60..=hi[k] + 60).contains(v))
                .collect();
            out.push(WallLine {
                vol: vi,
                k,
                lo: *ks.iter().min().unwrap_or(&lo[k]),
                hi: *ks.iter().max().unwrap_or(&hi[k]),
                at,
                sign,
                mat,
            });
        }
    }
    out
}

/// One piece of a stump: from `a.0` to `a.1` along its wall, as high as `h.0` and `h.1` at its ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub line: WallLine,
    pub a: (i32, i32),
    pub h: (i32, i32),
}

/// The height up to which the wall `l` is closed at `a` (an opening starts there), `top` at most.
fn closed_to(faces: &[Tri], l: &WallLine, a: i32, top: i32) -> i32 {
    const STEP: i32 = 100;
    // The face as a floor plan: along the wall and up.
    let there = |y: i32| {
        faces.iter().any(|t| {
            let v = t.v.map(|p| [i64::from(p[l.k]), i64::from(p[1])]);
            let q = [i64::from(a), i64::from(y)];
            let side = |p: [i64; 2], r: [i64; 2]| {
                (r[0] - p[0]) * (q[1] - p[1]) - (r[1] - p[1]) * (q[0] - p[0])
            };
            let w = [side(v[0], v[1]), side(v[1], v[2]), side(v[2], v[0])];
            w.iter().all(|&e| e >= 0) || w.iter().all(|&e| e <= 0)
        })
    };
    // A joint between two blocks of the kit is not an opening: two steps in a row must be open.
    (1..=top / STEP)
        .map(|i| i * STEP)
        .find(|&y| !there(y) && !there(y + STEP))
        .map_or(top, |y| if y == STEP { 0 } else { y - STEP / 2 })
}

/// The pieces of the stumps at `lod`: the same break at every level, a coarser one joins the pieces.
pub fn pieces(set: &Setup, lod: Lod) -> Vec<Piece> {
    let w = &set.c.remains.walls;
    let level = set.roof_level();
    let whole = set.finished();
    let vols = volumes(&whole);
    let share = |s: i32| level * s / 1000;
    let mut out = Vec::new();
    for (li, l) in wall_lines(set).into_iter().enumerate() {
        let (seed, vol) = (set.seed() ^ (li as u32 * 1009 + 17), vols[l.vol]);
        let o = l.k ^ 2;
        // A corner has one height, whichever of its two walls asks.
        let corner = |high: bool| {
            let c = usize::from(high) << (l.k / 2) | usize::from(l.sign > 0) << (o / 2);
            let tall = yard_of(set).and_then(|y| y.tall.iter().find(|t| (t.0, t.1) == (l.vol, c)));
            let s = set.seed() ^ (l.vol as u32 * 97 + c as u32 * 31 + 5);
            tall.map_or_else(|| share(span(s, w.corner_permille)), |t| share(t.2))
        };
        let (c0, c1) = (corner(false), corner(true));
        // The back wall stands higher in its middle.
        let back = l.k == 0 && l.sign < 0;
        let (length, mid) = (l.hi - l.lo, (l.lo + l.hi) / 2);
        let at = |a: i32, s: u32| {
            let (c, d) = if a < mid {
                (c0, a - l.lo)
            } else {
                (c1, l.hi - a)
            };
            // A tall fragment is wider too.
            let grown = if c > share(w.corner_permille.1) {
                w.tall_reach_permille
            } else {
                1000
            };
            let reach = (w.corner_reach_mm * grown / 1000).min(length / 2).max(1);
            let bump = if back {
                share(w.back_permille) * (1000 - 2000 * (a - mid).abs() / length.max(1)).max(0)
                    / 1000
            } else {
                0
            };
            // Here and there it is blown out down to the ground stones.
            let blown = hash(s ^ 0x44) < w.blown_permille;
            let m = if blown {
                share(w.limits_permille.0)
            } else {
                share(span(s, w.middle_permille)) + bump
            };
            c + (m - c) * d.min(reach) / reach
        };
        // Boards do not all lie in one plane.
        let proud = if timber(set) { 80 } else { 0 };
        let mut faces: Vec<Tri> = whole
            .body
            .tris
            .iter()
            .filter(|t| t.mat == l.mat && t.v.iter().all(|p| (p[o] - l.at).abs() <= proud))
            .copied()
            .collect();
        // A wall on a raised floor starts there, not on the ground.
        let floor = whole
            .frames
            .iter()
            .find(|f| f.vol == l.vol)
            .map_or(0, |f| f.floor);
        if timber(set) {
            faces
                .iter_mut()
                .for_each(|t| t.v.iter_mut().for_each(|p| p[1] -= floor));
        }
        let (low, high) = (
            share(w.limits_permille.0),
            share(w.limits_permille.1).min(vol.1[1]),
        );
        // Where the wall is closed how far up, in steps along it.
        const STEP: i32 = 100;
        let mut runs: Vec<(i32, i32, i32)> = Vec::new();
        for i in 0..length / STEP {
            let (a0, a1) = (l.lo + i * STEP, l.lo + (i + 1) * STEP);
            let a1 = if a1 + STEP > l.hi { l.hi } else { a1 };
            let closed = |a: i32| closed_to(&faces, &l, a, high);
            // Between two boards is no opening: a timber wall is asked beside the joint too.
            let y = if timber(set) {
                let mid = (a0 + a1) / 2;
                closed(mid - 170).max(closed(mid)).max(closed(mid + 170))
            } else {
                closed((a0 + a1) / 2)
            };
            match runs.last_mut() {
                Some(r) if r.2 == y => r.1 = a1,
                _ => runs.push((a0, a1, y)),
            }
        }
        let mut mine: Vec<Piece> = Vec::new();
        let mut n = 0;
        for (a0, a1, open) in runs {
            if open < low {
                continue;
            }
            let long = span(seed ^ (a0 as u32), w.piece_mm);
            let parts = ((a1 - a0 + long / 2) / long).max(1);
            for i in 0..parts {
                n += 1;
                let s = seed ^ (n * 7919);
                let jog = |i: i32| {
                    if i == 0 || i == parts {
                        0
                    } else {
                        (hash(seed ^ (a0 as u32) ^ (i as u32 * 53)) as i32 - 500) * long / 1600
                    }
                };
                let a = (
                    a0 + (a1 - a0) * i / parts + jog(i),
                    a0 + (a1 - a0) * (i + 1) / parts + jog(i + 1),
                );
                let y = at((a.0 + a.1) / 2, s ^ 0x11).clamp(low, high.min(open));
                let fall = span(s ^ 0x22, w.slope_mm).min(y - low / 2) / 2;
                // It falls away from the corner; in the middle either way.
                let down = if (a.0 + a.1) / 2 - l.lo < length / 3 {
                    true
                } else if l.hi - (a.0 + a.1) / 2 < length / 3 {
                    false
                } else {
                    hash(s ^ 0x33) < 500
                };
                let cap = high.min(open);
                let (p, q) = ((y + fall).min(cap), (y - fall).min(cap - 60));
                let mut h = if down { (p, q) } else { (q, p) };
                if a.0 == l.lo {
                    h.0 = c0.min(cap);
                }
                if a.1 == l.hi {
                    h.1 = c1.min(cap);
                }
                mine.push(Piece { line: l, a, h });
            }
        }
        out.extend(match lod.0 {
            0 => mine,
            1 => joined(&mine, 2),
            _ => joined(&mine, mine.len().div_ceil(2).max(1)),
        });
    }
    out
}

/// `n` pieces in a row as one, never over an opening down to the ground.
fn joined(p: &[Piece], n: usize) -> Vec<Piece> {
    let mut out: Vec<(Piece, usize)> = Vec::new();
    for q in p {
        match out.last_mut() {
            Some((r, k)) if *k < n && r.a.1 == q.a.0 => {
                (r.a.1, r.h.1) = (q.a.1, q.h.1);
                *k += 1;
            }
            _ => out.push((*q, 1)),
        }
    }
    out.into_iter().map(|q| q.0).collect()
}

/// Whether the structure is built of timber: charred planks and roof sheets, no brick.
fn timber(set: &Setup) -> bool {
    set.c.record(set.s.record).wreck == Wreck::Timber
}

/// The stumps of a timber wall: boards side by side, each broken off at its own height to a splinter.
fn boards(set: &Setup, lod: Lod) -> Mesh {
    let char = set.pal.mat("ruin_char");
    let whole = set.finished();
    let mut m = Mesh::new();
    let wide = [350, 750, 100_000][usize::from(lod.0)];
    for (i, p) in pieces(set, lod).iter().enumerate() {
        let l = p.line;
        let o = l.k ^ 2;
        let frame = whole.frames.iter().find(|f| f.vol == l.vol);
        let t = frame.map_or_else(|| set.k.d("wall.thick"), |f| f.wall);
        // The heights are over the floor: under it the bed would hide them.
        let floor = frame.map_or(0, |f| f.floor);
        let ((a0, a1), (h0, h1)) = (p.a, p.h);
        let n = ((a1 - a0 + wide / 2) / wide).max(1);
        for j in 0..n {
            let s = set.seed() ^ (i as u32 * 613 + j as u32 * 47 + 41);
            let (b0, b1) = (a0 + (a1 - a0) * j / n, a0 + (a1 - a0) * (j + 1) / n);
            let h = h0 + (h1 - h0) * (2 * j + 1) / (2 * n);
            // The ends of the wall keep their height: the corner posts.
            let post = (j == 0 && a0 == l.lo) || (j == n - 1 && a1 == l.hi);
            let h = if post {
                h
            } else {
                h * span(s, (550, 1150)) / 1000
            };
            let tip = span(s ^ 0x5, (-260, 260));
            let (y0, y1) = ((h + tip).max(60) + floor, (h - tip).max(60) + floor);
            let gap = if lod.0 == 0 { 18 } else { 0 };
            let c = std::array::from_fn(|c| {
                let a = if c & 1 == 0 { b0 + gap } else { b1 - gap };
                let y = match (c & 2 != 0, c & 1 == 0) {
                    (false, _) => 0,
                    (true, true) => y0,
                    (true, false) => y1,
                };
                let mut q = [0, y, 0];
                q[l.k] = a;
                q[o] = l.at - l.sign * if c & 4 == 0 { 0 } else { t };
                q
            });
            let mat = if hash(s ^ 0x9) < 450 { char } else { l.mat };
            let mut b = hull8(c, mat);
            b.tris.retain(|t| t.normal()[1] >= 0);
            m.add(b.toned(hashed_tone(s ^ 0xb, (640, 1000))));
        }
    }
    m
}

/// The stumps: every piece a closed block with a slanted top as wide as the wall is thick.
fn stumps(set: &Setup, lod: Lod) -> Mesh {
    let w = &set.c.remains.walls;
    let brick = set.pal.mat("arch_brick");
    let plastered = ["arch_plaster", "arch_plaster_dark"].map(|n| set.pal.mat(n));
    let inner = set.pal.mat("arch_plaster_dark");
    let whole = set.finished();
    let mut m = Mesh::new();
    let all = pieces(set, lod);
    for (i, p) in all.iter().enumerate() {
        let l = p.line;
        let o = l.k ^ 2;
        let thick = whole.frames.iter().find(|f| f.vol == l.vol).map(|f| f.wall);
        let t = thick.unwrap_or_else(|| set.k.d("wall.thick"));
        let s = set.seed() ^ (i as u32 * 613 + 41);
        let tone = hashed_tone(s, w.tone);
        // `out` 0 on the outer face, 1 on the inner one.
        let q = |a: i32, y: i32, out: i32| -> P {
            let mut q = [0, y, 0];
            q[l.k] = a;
            q[o] = l.at - l.sign * t * out;
            q
        };
        let dir = |k: usize, d: i32| {
            let mut n = [0i64; 3];
            n[k] = i64::from(d);
            n
        };
        let plaster = plastered.contains(&l.mat);
        // What the wall is of under its plaster.
        let core = if plaster { brick } else { l.mat };
        let mut b = Mesh::new();
        let ((a0, a1), (h0, h1)) = (p.a, p.h);
        let bare = |salt: u32, h: i32| {
            if plaster && lod.0 == 0 {
                (h - span(s ^ salt, w.bare_mm)).max(0)
            } else {
                h
            }
        };
        for (side, mat, sign) in [
            (0, l.mat, l.sign),
            (1, if plaster { inner } else { core }, -l.sign),
        ] {
            let (b0, b1) = (bare(0x61 + side, h0), bare(0x71 + side, h1));
            let (side, n) = (side as i32, dir(o, sign));
            b.face(
                &[
                    q(a0, 0, side),
                    q(a1, 0, side),
                    q(a1, b1, side),
                    q(a0, b0, side),
                ],
                mat,
                n,
            );
            if (b0, b1) != (h0, h1) {
                b.face(
                    &[
                        q(a0, b0, side),
                        q(a1, b1, side),
                        q(a1, h1, side),
                        q(a0, h0, side),
                    ],
                    core,
                    n,
                );
            }
        }
        b.face(
            &[q(a0, h0, 0), q(a1, h1, 0), q(a1, h1, 1), q(a0, h0, 1)],
            core,
            [0, 1, 0],
        );
        // Its ends, down to what the neighbour covers.
        for (a, h, d) in [(a0, h0, -1), (a1, h1, 1)] {
            let next = all
                .iter()
                .find(|r| r.line == l && if d < 0 { r.a.1 == a } else { r.a.0 == a });
            let from = next.map_or(0, |r| if d < 0 { r.h.1 } else { r.h.0 });
            if from < h {
                b.face(
                    &[q(a, from, 0), q(a, from, 1), q(a, h, 1), q(a, h, 0)],
                    core,
                    dir(l.k, d),
                );
            }
        }
        m.add(b.toned(tone));
    }
    m
}

/// The charred beams across the shells: from the top of a wall down onto the rubble on the other side.
fn beams(set: &Setup, bed: &Mesh, lod: Lod) -> Mesh {
    let r = &set.c.remains;
    let char = set.pal.mat("ruin_char");
    let whole = set.finished();
    let vols = volumes(&whole);
    let near = pieces(set, Lod(0));
    let largest = vols.iter().map(|(lo, hi)| hi[0] - lo[0]).max().unwrap_or(1);
    let count = [r.beams.0, r.beams.1, r.beams.2][usize::from(lod.0)];
    let mut m = Mesh::new();
    for (vi, (lo, hi)) in vols.iter().enumerate() {
        let walls: Vec<&Piece> = near
            .iter()
            .filter(|p| p.line.vol == vi && p.a.1 - p.a.0 > 300)
            .collect();
        if walls.is_empty() {
            continue;
        }
        for i in 0..(count * (hi[0] - lo[0]) as u32).div_ceil(largest as u32) {
            let s = set.seed() ^ (vi as u32 * 401 + i * 89 + 3);
            // One after another round the building.
            let p = walls[(i as usize * walls.len() / 3 + hash(s) as usize % 3) % walls.len()];
            let (l, o) = (p.line, p.line.k ^ 2);
            let mut top = [0; 3];
            top[l.k] = (p.a.0 + p.a.1) / 2;
            top[o] = l.at - l.sign * 150;
            top[1] = (p.h.0 + p.h.1) / 2 + r.beam_half_mm;
            let mut low = top;
            let deep = hi[o] - lo[o];
            low[o] -= l.sign * (deep * span(s ^ 0x5, (450, 820)) / 1000);
            low[l.k] =
                (top[l.k] + span(s ^ 0x7, (-1700, 1700))).clamp(lo[l.k] + 600, hi[l.k] - 600);
            low[1] = surface_at(&bed.tris, low[0], low[2]).unwrap_or(0) + r.beam_half_mm / 2;
            let half = r.beam_half_mm * span(s ^ 0x9, (850, 1250)) / 1000;
            m.add(tube(
                top,
                low,
                half,
                half * 9 / 10,
                4,
                char,
                hashed_tone(s ^ 0xb, (620, 1000)),
            ));
        }
    }
    m
}

/// The slab in plates between crooked cracks, some gone; the outer edge broken.
fn slab(set: &Setup, ((x0, x1), (z0, z1), h): Apron, lod: Lod) -> Mesh {
    let s = &set.c.remains.slab;
    let (concrete, ash) = (set.pal.mat("st_concrete"), set.pal.mat("ruin_ash"));
    let up = [0, 1, 0];
    let (nx, nz) = (
        ((x1 - x0) / s.plate_mm).max(2),
        ((z1 - z0) / s.plate_mm).max(2),
    );
    let r = |i: i32, k: i32, salt: u32| {
        hash(set.seed() ^ (i as u32 * 71 + k as u32 * 1013) ^ (salt << 9)) as i32
    };
    // The crossings of the cracks: inside they wander, the outer ones are bitten in.
    let node = |i: i32, k: i32| -> [i32; 2] {
        let one = |n: i32, of: i32, a: i32, b: i32, salt: u32| {
            let at = a + (b - a) * n / of;
            let v = r(i, k, salt);
            if n == 0 {
                at + s.ragged_mm * v / 1000
            } else if n == of {
                at - s.ragged_mm * v / 1000
            } else {
                at + (v - 500) * (b - a) / of / 2600
            }
        };
        [one(i, nx, x0, x1, 1), one(k, nz, z0, z1, 2)]
    };
    // The bed under it shows in the cracks and where a plate is gone: out to the same broken edge.
    let mut m = Mesh::new();
    let mid = [(x0 + x1) / 2, 12, (z0 + z1) / 2];
    let corner = |i: i32, k: i32| (i == 0 || i == nx) && (k == 0 || k == nz);
    let gone = |i: i32, k: i32| r(i, k, 3) < s.gone_permille;
    let between =
        |a: [i32; 2], b: [i32; 2], t: i32| [0, 1].map(|j| a[j] + (b[j] - a[j]) * t / 1000);
    let round: Vec<(i32, i32)> = (0..nx)
        .map(|i| (i, 0))
        .chain((0..nz).map(|k| (nx, k)))
        .chain((0..nx).map(|i| (nx - i, nz)))
        .chain((0..nz).map(|k| (0, nz - k)))
        .collect();
    // The corners of the bed are worn off and its edge between two nodes runs in and out.
    let mut rim: Vec<[i32; 2]> = Vec::new();
    for (n, &(i, k)) in round.iter().enumerate() {
        let (b, c) = (
            round[(n + round.len() - 1) % round.len()],
            round[(n + 1) % round.len()],
        );
        let (p, before, after) = (node(i, k), node(b.0, b.1), node(c.0, c.1));
        if corner(i, k) {
            rim.push(between(p, before, 280 + r(i, k, 12) * 300 / 1000));
            let cut = between(p, between(before, after, 500), 330 + r(i, k, 13) / 6);
            rim.push(cut);
            rim.push(between(p, after, 280 + r(i, k, 14) * 300 / 1000));
        } else {
            rim.push(p);
        }
        if !corner(c.0, c.1) && !corner(i, k) {
            let q = between(p, after, 300 + r(i, k, 15) * 400 / 1000);
            let to = [mid[0], mid[2]];
            // Now a tongue of dirt past the slab, now a bite out of it.
            rim.push(between(q, to, r(i, k, 16) * 110 / 1000 - 50));
        }
    }
    if lod.0 < 2 {
        for (a, b) in rim.iter().zip(rim.iter().cycle().skip(1)) {
            m.face(&[[a[0], 12, a[1]], [b[0], 12, b[1]], mid], ash, up);
        }
    }
    let mut m = m.toned(s.bed_tone as Tone);
    // A coarser level takes the plates two by two (level 1) or all as one.
    let step = match lod.0 {
        0 => 1,
        1 => 2,
        _ => nx.max(nz),
    };
    let (mut i, step) = (0, step);
    while i < nx {
        let mut k = 0;
        while k < nz {
            let (i1, k1) = ((i + step).min(nx), (k + step).min(nz));
            let mut c = vec![node(i, k), node(i1, k), node(i1, k1), node(i, k1)];
            let at = [(i, k), (i1, k), (i1, k1), (i, k1)];
            // A corner of the slab is broken off at an angle: a little, or down to the last third of its plate.
            if lod.0 < 2
                && let Some(j) = at.iter().position(|q| corner(q.0, q.1))
            {
                let least = if gone(i, k) { 640 } else { 260 };
                let cut = |salt: u32| least + r(i, k, salt) * 300 / 1000;
                let (p, a, b) = (c[j], c[(j + 3) % 4], c[(j + 1) % 4]);
                c.splice(j..=j, [between(p, a, cut(17)), between(p, b, cut(18))]);
            } else if lod.0 == 0 && gone(i, k) {
                k = k1;
                continue;
            }
            let mid = [0, 1].map(|a| c.iter().map(|p| p[a]).sum::<i32>() / c.len() as i32);
            let top: Vec<P> = c
                .iter()
                .enumerate()
                .map(|(j, p)| {
                    // Drawn in by half a crack.
                    let pull = |a: usize| p[a] - (p[a] - mid[a]).signum() * s.crack_mm / 2;
                    let lift = if lod.0 == 0 {
                        s.heave_mm * r(i, k, 4 + j as u32) / 1000
                    } else {
                        0
                    };
                    [pull(0), h + lift, pull(1)]
                })
                .collect();
            let mut plate = Mesh::new();
            plate.face(&top, concrete, up);
            if lod.0 < 2 {
                for j in 0..top.len() {
                    let (a, b) = (top[j], top[(j + 1) % top.len()]);
                    let out = [
                        i64::from(a[0] + b[0] - 2 * mid[0]),
                        0,
                        i64::from(a[2] + b[2] - 2 * mid[1]),
                    ];
                    plate.face(&[a, b, [b[0], 0, b[2]], [a[0], 0, a[2]]], concrete, out);
                }
            }
            m.add(plate.toned(hashed_tone(r(i, k, 9) as u32, s.tone)));
            k = k1;
        }
        i += step;
    }
    // Chips of brick and concrete and dark cracks, on the plates as they lie.
    let count = |n: (u32, u32)| [n.0, n.1, 0][usize::from(lod.0)];
    let plates = m.clone();
    let on = |x: i32, z: i32| surface_at(&plates.tris, x, z).unwrap_or(h) + 8;
    let place = |i: u32, salt: u32| {
        let v = set.seed() ^ (i * 977 + salt);
        let x = span(v, (x0 + 500, x1 - 500));
        (v, x, span(v ^ 0x21, (z0 + 500, z1 - 500)))
    };
    let chips = ["ruin_brick", "ruin_concrete", "ruin_char"].map(|n| set.pal.mat(n));
    for i in 0..count(s.chips) {
        let (v, x, z) = place(i, 3);
        let (long, turn) = (span(v ^ 0x3, (90, 260)), span(v ^ 0x4, (0, 63)));
        let y = on(x, z);
        let at = |k: i32, up: i32| {
            let [a, b] = on_circle(long, (turn + k) % 64, 64);
            [x + a, y - 8 + up, z + b]
        };
        let top = [x, y + long / 2, z];
        for (a, b) in [(0, 21), (21, 43), (43, 0)] {
            let out = [
                i64::from(at(a, 0)[0] + at(b, 0)[0] - 2 * x),
                i64::from(long),
                i64::from(at(a, 0)[2] + at(b, 0)[2] - 2 * z),
            ];
            let mut f = Mesh::new();
            f.face(&[at(a, 0), at(b, 0), top], chips[i as usize % 3], out);
            m.add(f.toned(hashed_tone(v ^ 0x8, (600, 900))));
        }
    }
    let char = set.pal.mat("ruin_char");
    for i in 0..count(s.cracks) {
        let (v, x, z) = place(i, 11);
        let turn = span(v ^ 0x6, (0, 63));
        let [dx, dz] = on_circle(span(v ^ 0x7, (500, 1100)), turn, 64);
        let [wx, wz] = on_circle(45, (turn + 16) % 64, 64);
        let p = |x: i32, z: i32| [x, on(x, z) + 10, z];
        let a = p(x - dx, z - dz);
        let b = p(x + wx, z + wz);
        let c = p(x + dx, z + dz);
        let d = p(x - wx, z - wz);
        let mut f = Mesh::new();
        f.face(&[a, b, c], char, up);
        f.face(&[a, c, d], char, up);
        m.add(f.toned(600));
    }
    m
}

/// A closed body on eight corners (bit 0 x, 1 y, 2 z of the corner's number), its faces each in two triangles.
fn hull8(c: [P; 8], mat: Mat) -> Mesh {
    let mid = [0, 1, 2].map(|k| c.iter().map(|p| i64::from(p[k])).sum::<i64>() / 8);
    let mut m = Mesh::new();
    for f in [
        [0, 1, 3, 2],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 3, 7, 5],
    ] {
        for t in [[f[0], f[1], f[2]], [f[0], f[2], f[3]]] {
            let p = t.map(|i| c[i]);
            let out =
                [0, 1, 2].map(|k| p.iter().map(|q| i64::from(q[k])).sum::<i64>() / 3 - mid[k]);
            m.face(&p, mat, out);
        }
    }
    m
}

/// `(x, z)` turned by `turn` sixty-fourths and moved to `at`.
fn placed(at: (i32, i32), turn: i32, p: P) -> P {
    let (s, c) = (sin64(turn), cos64(turn));
    [
        at.0 + scale(p[0], c) + scale(p[2], s),
        p[1],
        at.1 + scale(p[2], c) - scale(p[0], s),
    ]
}

/// One wrecked thing, standing on y = 0.
fn wrecked(set: &Setup, l: &Litter, seed: u32, lod: Lod) -> Mesh {
    let [char, rust, olive, dark, ash] = [
        "ruin_char",
        "ruin_rust",
        "st_olive",
        "arch_dark",
        "ruin_ash",
    ]
    .map(|n| set.pal.mat(n));
    let r = |salt: u32| hash(seed ^ (salt * 131)) as i32;
    let mut m = Mesh::new();
    match *l {
        Litter::Beam { from, to, half } => {
            m.add(tube(
                from,
                to,
                half,
                half * 8 / 10,
                4,
                char,
                hashed_tone(seed, (700, 1000)),
            ));
        }
        Litter::Bar {
            from,
            knee,
            to,
            half,
        } => {
            m.add(tube(from, knee, half, half, 4, rust, PLAIN));
            m.add(tube(knee, to, half, half, 4, rust, PLAIN));
        }
        Litter::Lattice {
            from,
            to,
            half,
            bays,
        } => {
            // Two chords on the ground and two over them, crushed towards the far end.
            let (dx, dz) = (i64::from(to.0 - from.0), i64::from(to.1 - from.1));
            let len = crate::paint::charts::isqrt(i128::from(dx * dx + dz * dz)).max(1) as i64;
            let at = |t: i32, side: i32, up: bool| -> P {
                let wide = i64::from(half) * i64::from(2 * bays - t) / i64::from(2 * bays)
                    * i64::from(side);
                let y = if up {
                    half * 2 * (3 * bays - 2 * t) / (3 * bays)
                } else {
                    40
                };
                [
                    from.0 + (dx * i64::from(t) / i64::from(bays) - dz * wide / len) as i32,
                    y,
                    from.1 + (dz * i64::from(t) / i64::from(bays) + dx * wide / len) as i32,
                ]
            };
            let (leg, bar) = ((half / 11).max(25), (half / 18).max(18));
            for (side, up) in [(-1, false), (1, false), (-1, true), (1, true)] {
                m.add(tube(
                    at(0, side, up),
                    at(bays, side, up),
                    leg,
                    leg,
                    3,
                    rust,
                    PLAIN,
                ));
            }
            if lod.0 < 2 {
                for t in 0..=bays {
                    m.add(tube(
                        at(t, -1, true),
                        at(t, 1, true),
                        bar,
                        bar,
                        3,
                        rust,
                        PLAIN,
                    ));
                    if lod.0 == 0 {
                        m.add(tube(
                            at(t, -1, false),
                            at(t, -1, true),
                            bar,
                            bar,
                            3,
                            rust,
                            PLAIN,
                        ));
                        m.add(tube(
                            at(t, 1, false),
                            at(t, 1, true),
                            bar,
                            bar,
                            3,
                            rust,
                            PLAIN,
                        ));
                        if t < bays {
                            let s = if t % 2 == 0 { 1 } else { -1 };
                            m.add(tube(
                                at(t, -s, true),
                                at(t + 1, s, true),
                                bar,
                                bar,
                                3,
                                rust,
                                PLAIN,
                            ));
                            m.add(tube(
                                at(t, 1, t % 2 == 0),
                                at(t + 1, 1, t % 2 != 0),
                                bar,
                                bar,
                                3,
                                rust,
                                PLAIN,
                            ));
                        }
                    }
                }
            }
        }
        Litter::Drum {
            at,
            turn,
            len,
            radius,
        } => {
            let sides = if lod.0 == 0 { 10 } else { 6 };
            // Rings from the closed end to the torn one: place along it, share of the radius, how far it is sunk in.
            let rings = [
                (-len / 2, 860, 0),
                (-len / 6, 1000, 260),
                (len / 5, 1000, 420),
                (len / 2, 900, 120),
            ];
            let ring = |(x, share, sunk): (i32, i32, i32), torn: bool| -> Vec<P> {
                (0..sides)
                    .map(|j| {
                        let [z, y] =
                            on_circle(radius * share / 1000, j as i32 * 64 / sides as i32, 64);
                        // The top is pressed in.
                        let y = if y > 0 { y * (1000 - sunk) / 1000 } else { y };
                        let bite = if torn { len * r(40 + j) / 4500 } else { 0 };
                        placed(at, turn, [x - bite, (y + radius * 9 / 10).max(0), z])
                    })
                    .collect()
            };
            let all: Vec<Vec<P>> = rings
                .iter()
                .enumerate()
                .map(|(i, &g)| ring(g, i == 3))
                .collect();
            for (i, w) in all.windows(2).enumerate() {
                let axis = [0, 1, 2].map(|k| {
                    w.iter().flatten().map(|p| i64::from(p[k])).sum::<i64>() / (2 * sides as i64)
                });
                for j in 0..sides as usize {
                    let n = (j + 1) % sides as usize;
                    for t in [[w[0][j], w[0][n], w[1][n]], [w[0][j], w[1][n], w[1][j]]] {
                        let c =
                            [0, 1, 2].map(|k| t.iter().map(|p| i64::from(p[k])).sum::<i64>() / 3);
                        let out = [0, 1, 2].map(|k| c[k] - axis[k]);
                        let burnt = i > 0;
                        let mut f = Mesh::new();
                        f.face(&t, if burnt { rust } else { olive }, out);
                        m.add(f.toned(if burnt { 860 } else { 620 }));
                        if i == 2 {
                            // Its inside shows through the torn end.
                            let mut f = Mesh::new();
                            f.face(&t, dark, out.map(|v| -v));
                            m.add(f);
                        }
                    }
                }
            }
            let back = placed(at, turn, [-1000, 0, 0]);
            let out = [i64::from(back[0] - at.0), 0, i64::from(back[2] - at.1)];
            let mut f = Mesh::new();
            f.face(&all[0], olive, out);
            m.add(f.toned(560));
        }
        Litter::Engine { at, turn, size } => {
            let (hx, hy, hz) = (size[0] / 2, size[1], size[2] / 2);
            let corner = |i: usize, grow: i32| -> P {
                let sx = if i & 1 == 0 { -1 } else { 1 };
                let sz = if i & 4 == 0 { -1 } else { 1 };
                // The top is crushed, each corner its own way, and pushed to one side.
                let (y, off) = if i & 2 == 0 {
                    (0, 0)
                } else {
                    (
                        hy * (420 + r(i as u32) * 480 / 1000) / 1000,
                        hx * (r(9) - 300) / 1800,
                    )
                };
                placed(at, turn, [sx * (hx + grow) + off, y, sz * (hz + grow)])
            };
            let c = std::array::from_fn(|i| corner(i, 0));
            m.add(hull8(c, rust).toned(780));
            if lod.0 == 0 {
                // The hole where the lid was: a dark face just over the top, smaller than it.
                let top = [2usize, 3, 7, 6].map(|i| c[i]);
                let mid = [0, 1, 2].map(|k| top.iter().map(|p| p[k]).sum::<i32>() / 4);
                for t in [[0, 1, 2], [0, 2, 3]] {
                    let p = t.map(|i: usize| {
                        let q = [0, 1, 2].map(|k| {
                            mid[k] + (top[i][k] - mid[k]) * (380 + r(20 + i as u32) / 2) / 1000
                        });
                        [q[0], q[1] + 60, q[2]]
                    });
                    m.face(&p, dark, [0, 1, 0]);
                }
                // The lid, bent, leaning on its side.
                let lid = |x: i32, y: i32, z: i32| placed(at, turn, [x, y, z]);
                let z = hz + 60;
                let q = [
                    [
                        lid(-hx * 8 / 10, hy / 2, z),
                        lid(hx * 7 / 10, hy * 4 / 10, z),
                    ],
                    [
                        lid(-hx * 9 / 10, hy / 5, z + 420),
                        lid(hx * 8 / 10, hy / 4, z + 380),
                    ],
                    [
                        lid(-hx * 9 / 10, 25, z + 900),
                        lid(hx * 6 / 10, 25, z + 1000),
                    ],
                ];
                for w in q.windows(2) {
                    for up in [1, -1] {
                        for t in [[w[0][0], w[0][1], w[1][1]], [w[0][0], w[1][1], w[1][0]]] {
                            m.face(&t, olive, [0, up, 0]);
                        }
                    }
                }
            }
        }
        Litter::Planks { at, reach, n } => {
            for i in 0..if lod.0 == 0 { n } else { n / 3 } {
                let r = |salt: u32| r(salt + i * 17);
                let (x, z) = (
                    at.0 + (r(1) - 500) * reach / 500,
                    at.1 + (r(2) - 500) * reach / 500,
                );
                let (long, wide, y) = (500 + r(3) * 7 / 10, 60 + r(4) / 16, 10 + i as i32 * 14);
                let turn = r(5) * 64 / 1000;
                let tip = r(6) * 260 / 1000;
                let c = std::array::from_fn(|i| {
                    let sx = if i & 1 == 0 { -1 } else { 1 };
                    let sz = if i & 4 == 0 { -1 } else { 1 };
                    let up = y + if i & 2 == 0 { 0 } else { 45 } + if sx > 0 { tip } else { 0 };
                    placed((x, z), turn, [sx * long, up, sz * wide])
                });
                m.add(hull8(c, char).toned(hashed_tone(seed ^ i, (700, 1000))));
            }
        }
        Litter::Lumps { at, reach, n } => {
            let mats = ["ruin_brick", "ruin_concrete", "ruin_brick"].map(|n| set.pal.mat(n));
            for i in 0..if lod.0 == 0 { n } else { n / 4 } {
                let r = |salt: u32| r(salt + i * 23);
                let (x, z) = (
                    at.0 + (r(1) - 500) * reach / 500,
                    at.1 + (r(2) - 500) * reach / 500,
                );
                let c = brick([x, 0, z], 90 + r(3) * 170 / 1000, seed ^ (i * 23));
                m.add(hull8(c, mats[i as usize % 3]).toned(hashed_tone(seed ^ i, (650, 950))));
            }
        }
        Litter::Rib {
            at,
            turn,
            half,
            rise,
            upto,
            tilt,
        } => {
            let n = [6, 4, 2][usize::from(lod.0)];
            let point = |i: i32| {
                let a = 32 * upto * i / (1000 * n);
                let y = scale(rise, sin64(a));
                // Bent out of its plane, more towards the broken end.
                let bend = (r(60 + i as u32) - 500) * half / 3000 * i / n;
                placed(
                    at,
                    turn,
                    [
                        -scale(half, cos64(a)),
                        y * (1000 - tilt) / 1000 + 60,
                        y * tilt / 1000 + bend,
                    ],
                )
            };
            for i in 0..n {
                m.add(tube(point(i), point(i + 1), 115, 100, 3, rust, PLAIN));
            }
        }
        Litter::Ring { at, radius, height } => {
            let n: i32 = [14, 9, 5][usize::from(lod.0)];
            let high = |j: i32| {
                let j = (j % n) as u32;
                height * (180 + r(80 + j) * r(80 + j) / 1000 * 820 / 1000) / 1000
            };
            let at_ring = |j: i32, rad: i32, y: i32| {
                let [x, z] = on_circle(rad, j % n * 64 / n, 64);
                [at.0 + x, y, at.1 + z]
            };
            for j in 0..n {
                let (a, b) = (j, j + 1);
                let [ox, oz] = on_circle(1000, (2 * j + 1) * 32 / n, 64);
                let out = [i64::from(ox), 0, i64::from(oz)];
                for (rad, mat, sign, tone) in [(radius, rust, 1, 800), (radius - 90, dark, -1, 900)]
                {
                    let mut f = Mesh::new();
                    f.face(
                        &[
                            at_ring(a, rad, 0),
                            at_ring(b, rad, 0),
                            at_ring(b, rad, high(b)),
                            at_ring(a, rad, high(a)),
                        ],
                        mat,
                        out.map(|v| v * sign),
                    );
                    // From far only the outside.
                    if lod.0 < 2 || sign > 0 {
                        m.add(f.toned(tone));
                    }
                }
                if lod.0 >= 2 {
                    continue;
                }
                m.face(
                    &[
                        at_ring(a, radius, high(a)),
                        at_ring(b, radius, high(b)),
                        at_ring(b, radius - 90, high(b)),
                        at_ring(a, radius - 90, high(a)),
                    ],
                    rust,
                    [0, 1, 0],
                );
            }
        }
        Litter::Sheet { at, turn, size } => {
            let n: i32 = [4, 2, 1][usize::from(lod.0)];
            let p = |i: i32, side: i32| {
                let y = 30 + r(90 + (i * 3 + side) as u32) * 320 / 1000;
                placed(
                    at,
                    turn,
                    [-size.0 + 2 * size.0 * i / n, y, size.1 * (2 * side - 1)],
                )
            };
            let sheet = set.k.mat("arch_corrugated");
            let mat = if r(91) < 500 { sheet } else { rust };
            for i in 0..n {
                let mut f = Mesh::new();
                f.face(
                    &[p(i, 0), p(i + 1, 0), p(i + 1, 1), p(i, 1)],
                    mat,
                    [0, 1, 0],
                );
                m.add(f.toned(hashed_tone(seed ^ i as u32, (480, 760))));
            }
        }
        Litter::Ash { at, radius, height } => {
            let n = [12, 8, 6][usize::from(lod.0)];
            let ring = |share: i32, y: i32| -> Vec<P> {
                (0..n)
                    .map(|j| {
                        let k = j * 64 / n;
                        let [x, z] = on_circle(
                            radius * share / 1000 * (680 + r(k as u32) * 320 / 1000) / 1000,
                            k,
                            64,
                        );
                        [at.0 + x, y, at.1 + z]
                    })
                    .collect()
            };
            let (a, b) = (ring(1000, 0), ring(520, height * 7 / 10));
            let top = [at.0, height, at.1];
            for j in 0..n as usize {
                let k = (j + 1) % n as usize;
                m.face(&[a[j], a[k], b[k]], ash, [0, 1, 0]);
                m.face(&[a[j], b[k], b[j]], ash, [0, 1, 0]);
                m.face(&[b[j], b[k], top], ash, [0, 1, 0]);
            }
        }
    }
    m
}

/// The yard of `set`'s structure, when the block has one.
fn yard_of<'a>(set: &'a Setup) -> Option<&'a Yard> {
    set.c.remains.yards.iter().find(|y| y.id == set.s.record)
}

/// The bed of rubble and ash in and round the walls.
fn bed(set: &Setup, lod: Lod) -> Mesh {
    let r = &set.c.remains;
    let mut whole = set.finished();
    // Burnt down to the ground: no raised floor is left (the bed would stand as a platform over the stumps).
    for f in whole.frames.iter_mut().filter(|_| timber(set)) {
        f.floor = 0;
    }
    let mut m = rubble_of(set, &whole, &volumes(&whole), lod, &r.bed, r.spill_mm);
    let (dust, ash) = (set.pal.mat("ruin_rubble"), set.pal.mat("ruin_ash"));
    let masonry = ["ruin_brick", "ruin_concrete", "ruin_plaster"].map(|n| set.pal.mat(n));
    let (wood, char) = (timber(set), set.pal.mat("ruin_char"));
    let earth = set.pal.mat("st_earth");
    for t in &mut m.tris {
        if t.mat == dust || (wood && t.mat == earth) {
            t.mat = ash;
        } else if wood && masonry.contains(&t.mat) {
            t.mat = char;
        }
    }
    m
}

/// What fell along the foot of the walls ([`Remains::skirt_mm`]): a slope of brick rubble outside and (levels 0 and 1) a
/// lower one inside, its rim running in and out, and loose brick on it and past it.
fn skirt(set: &Setup, lod: Lod) -> Mesh {
    let r = &set.c.remains;
    let dust = set.pal.mat(if timber(set) {
        "ruin_ash"
    } else {
        "ruin_rubble"
    });
    let mats = [
        "ruin_brick",
        "ruin_brick",
        "arch_brick",
        "ruin_brick",
        "ruin_concrete",
    ]
    .map(|n| set.pal.mat(n));
    let wood = timber(set);
    let mats = if wood {
        [
            "ruin_char",
            "arch_planks_old",
            "ruin_char",
            "ruin_rust",
            "ruin_char",
        ]
        .map(|n| set.pal.mat(n))
    } else {
        mats
    };
    let whole = set.finished();
    let vols = volumes(&whole);
    let lines = wall_lines(set);
    let foot = set.half();
    let mut m = Mesh::new();
    let step = [1, 2, 4][usize::from(lod.0)];
    let sides: &[i32] = if lod.0 < 2 { &[1, -1] } else { &[1] };
    for (li, l) in lines.iter().enumerate() {
        let o = l.k ^ 2;
        let wall = whole.frames.iter().find(|f| f.vol == l.vol).map(|f| f.wall);
        let wall = wall.unwrap_or_else(|| set.k.d("wall.thick"));
        // At an end that is another volume's wall the slope stops against it; at a free one it runs round the corner.
        let taken = |a: i32| {
            vols.iter().enumerate().any(|(i, (lo, hi))| {
                let p = l.at + l.sign * 100;
                i != l.vol && (lo[l.k]..=hi[l.k]).contains(&a) && (lo[o]..=hi[o]).contains(&p)
            })
        };
        let n = ((l.hi - l.lo) / r.skirt_pitch_mm).max(1);
        for &side in sides {
            let at = |i: i32| {
                let (lo, hi) = if side > 0 {
                    (l.lo, l.hi)
                } else {
                    (l.lo + wall, l.hi - wall)
                };
                lo + (hi - lo) * i / n
            };
            // The foot against the wall and the rim at point `i`; the two walls of a corner share its rim.
            let point = |i: i32| -> (P, P) {
                let end = i32::from(i == n) - i32::from(i == 0);
                let own = li as u32 * 773 + i as u32 * 59 + 7 + (side + 1) as u32 * 4001;
                let c = [(at(i), l.at), (l.at, at(i))][l.k / 2];
                let shared = (c.0 as u32).wrapping_mul(31) ^ (c.1 as u32).wrapping_mul(57);
                let s = set.seed() ^ if end == 0 { own } else { shared };
                let (mut out, high) = (span(s, r.skirt_mm), span(s ^ 0x3, r.skirt_high_mm));
                // A tongue, then a bay.
                if end == 0 && i % 2 == 0 {
                    out = r.skirt_mm.0 + (out - r.skirt_mm.0) / 3;
                }
                if side > 0 {
                    // Where the footprint ends close by the rim runs in and out inside it, never along its edge.
                    let room = [foot.0, 0, foot.1][o] - l.at.abs();
                    let near = room * span(s ^ 0xd, (450, 960)) / 1000;
                    if l.at.signum() == l.sign {
                        out = out.min(near);
                    }
                }
                let face = if side > 0 { l.at } else { l.at - l.sign * wall };
                let (mut a, mut b) = ([0; 3], [0; 3]);
                (a[l.k], a[o], a[1]) = (at(i), face, high);
                (b[l.k], b[o]) = (at(i), face + l.sign * side * out);
                if end == 0 {
                    b[l.k] += (hash(s ^ 0x9) as i32 - 500) * r.skirt_pitch_mm / 1500;
                } else if !taken(at(i) + end * 200) || side < 0 {
                    // Round the corner on the slant, so the rim has no square corner.
                    b[o] = face + l.sign * side * out * 6 / 10;
                    b[l.k] += end * side * out * 6 / 10;
                }
                if side < 0 {
                    b[1] = whole.ground + r.skirt_high_mm.0 / 2;
                }
                for (k, f) in [(0, foot.0), (2, foot.1)] {
                    b[k] = b[k].clamp(-f, f);
                }
                (a, b)
            };
            let mut i = 0;
            while i < n {
                let j = (i + step).min(n);
                let ((a, ra), (b, rb)) = (point(i), point(j));
                m.face(&[a, b, rb], dust, [0, 1, 0]);
                m.face(&[a, rb, ra], dust, [0, 1, 0]);
                i = j;
            }
        }
    }
    let slope = m.clone();
    let count = [r.skirt_lumps.0, r.skirt_lumps.1, r.skirt_lumps.2][usize::from(lod.0)];
    let long: i32 = lines.iter().map(|l| l.hi - l.lo).sum();
    for i in 0..count {
        let s = set.seed() ^ (i * 211 + 19);
        // Spread along the foot of all the walls in turn.
        let mut a = long * (i as i32) / count as i32 + span(s, (0, long / count as i32));
        let Some(l) = lines.iter().find(|l| {
            let here = a < l.hi - l.lo;
            if !here {
                a -= l.hi - l.lo;
            }
            here
        }) else {
            continue;
        };
        let mut p = [0; 3];
        p[l.k] = l.lo + a;
        // Two of three outside, some past the rim.
        let far = span(s ^ 0x5, (80, r.skirt_mm.1 * 13 / 10));
        p[l.k ^ 2] = l.at + l.sign * if i % 3 == 2 { -400 - far * 7 / 10 } else { far };
        let half = span(s ^ 0x7, (100, 240));
        // Whole inside the footprint: one cut off by its edge would be a flat sliver.
        for (k, f) in [(0, foot.0), (2, foot.1)] {
            p[k] = p[k].clamp(2 * half - f, f - 2 * half);
        }
        p[1] = surface_at(&slope.tris, p[0], p[2]).unwrap_or(0) - 30;
        // Of timber: broken boards in place of lumps.
        let body = if wood {
            board(p, half, s)
        } else {
            brick(p, half, s)
        };
        let mut b = hull8(body, mats[i as usize % 5]);
        b.tris.retain(|t| t.normal()[1] >= 0);
        m.add(b.toned(hashed_tone(s ^ 0x9, (700, 1000))));
    }
    m
}

/// The corners of a broken lump of half length `l` standing at `p`, turned by a hash.
fn brick(p: P, l: i32, seed: u32) -> [P; 8] {
    let turn = span(seed ^ 0x15, (0, 63));
    std::array::from_fn(|i| {
        let sx = if i & 1 == 0 { -1 } else { 1 };
        let sz = if i & 4 == 0 { -1 } else { 1 };
        let up = if i & 2 == 0 {
            0
        } else {
            l * span(seed ^ (i as u32 * 7 + 0x25), (600, 1100)) / 1000
        };
        let q = placed((p[0], p[2]), turn, [sx * l, up, sz * l * 6 / 10]);
        [q[0], p[1] + up, q[2]]
    })
}

/// The corners of a broken board about three times `l` long, lying at `p`.
fn board(p: P, l: i32, seed: u32) -> [P; 8] {
    let turn = span(seed ^ 0x15, (0, 63));
    std::array::from_fn(|i| {
        let sx = if i & 1 == 0 { -1 } else { 1 };
        let sz = if i & 4 == 0 { -1 } else { 1 };
        let up = if i & 2 == 0 { 0 } else { 70 };
        let y = p[1] + up + if sx > 0 { l / 2 } else { 0 };
        let q = placed((p[0], p[2]), turn, [sx * l * 2, y, sz * l / 3]);
        [q[0], y.max(0), q[2]]
    })
}

/// The ruin of `set` at `lod` and its anchors, `fx_fire_<n>` and `fx_smoke_<n>` on the bed of the finest level.
pub fn ruin(set: &Setup, lod: Lod) -> (Mesh, Vec<(String, P)>) {
    let r = &set.c.remains;
    let ground = bed(set, lod);
    let mut m = if timber(set) {
        boards(set, lod)
    } else {
        stumps(set, lod)
    };
    m.add(beams(set, &ground, lod));
    m.add(skirt(set, lod));
    if let Some(y) = yard_of(set) {
        let h = y.slab.map_or(0, |s| s.2);
        if let Some(s) = y.slab {
            m.add(slab(set, s, lod));
        }
        for (i, (upto, l)) in y.litter.iter().enumerate() {
            if lod.has(*upto) {
                let seed = set.seed() ^ (i as u32 * 7877 + 77);
                m.add(wrecked(set, l, seed, lod).moved([0, h, 0]));
            }
        }
    }
    m.add(ground);
    let (hx, hz) = set.half();
    for v in m.tris.iter_mut().flat_map(|t| t.v.iter_mut()) {
        *v = [v[0].clamp(-hx, hx), v[1].max(0), v[2].clamp(-hz, hz)];
    }
    m.tris.retain(|t| t.normal() != [0, 0, 0]);
    if lod.0 >= 2 {
        // The undersides are never seen from far.
        m.tris.retain(|t| t.normal()[1] >= 0);
    }
    let near = bed(set, Lod(0));
    let (lo, hi) = volumes(&set.finished())[0];
    let mut anchors = Vec::new();
    for (i, f) in r.fires.iter().enumerate() {
        let at = |k: usize, s: i32| (lo[k] + hi[k]) / 2 + (hi[k] - lo[k]) / 2 * s / 1000;
        let (x, z) = (at(0, f.0), at(2, f.1));
        let p = [x, surface_at(&near.tris, x, z).unwrap_or(0), z];
        anchors.push((format!("fx_fire_{i}"), p));
        anchors.push((format!("fx_smoke_{i}"), p));
    }
    (m, anchors)
}

/// The scorched ground: round the middle of every volume, and the marks of the yard.
pub fn scorch(set: &Setup) -> Vec<Spot> {
    let r = &set.c.remains;
    let whole = set.finished();
    let mut v: Vec<Spot> = volumes(&whole)
        .iter()
        .map(|(lo, hi)| {
            let half = (hi[0] - lo[0]).max(hi[2] - lo[2]) / 2;
            Spot::Ball {
                c: [(lo[0] + hi[0]) / 2, whole.ground, (lo[2] + hi[2]) / 2],
                r: half * r.floor_reach_permille / 1000,
                tone: r.floor_tone,
            }
        })
        .collect();
    if let Some(y) = yard_of(set) {
        let h = y.slab.map_or(0, |s| s.2);
        if let Some(((x0, x1), (z0, z1), h)) = y.slab {
            let s = &r.slab;
            v.extend((0..s.dirt_spots).map(|i| {
                let v = set.seed() ^ (i * 617 + 29);
                Spot::Ball {
                    c: [span(v, (x0, x1)), h, span(v ^ 0x31, (z0, z1))],
                    r: span(v ^ 0x52, s.dirt_radius_mm),
                    tone: s.dirt_tone,
                }
            }));
        }
        v.extend(y.scorch.iter().map(|&(x, z, rad)| Spot::Ball {
            c: [x, h, z],
            r: rad,
            tone: r.scorch_tone,
        }));
    }
    v
}

/// The ruin of `set` as a model and its files: one glTF file and an image of its own, so the files of the other states
/// do not move.
pub fn paint_ruin(set: &Setup) -> (crate::kit::Model, super::paint::PaintedSet) {
    use super::states::{State, derive, spots};
    let m = derive(set, State::Ruin);
    let soot = spots(set, State::Ruin);
    let p = super::paint::paint_set(std::slice::from_ref(&m), &[soot], set.c, set.c.remains.side);
    (m, p)
}
