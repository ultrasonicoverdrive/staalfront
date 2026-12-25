//! Set v6, category `outcrop` (WP11.20d-1): the models of a rock mass that rises out of the grass, built by our own
//! generator (`docs/rules/ground_dress.md`). `ledge_a` and `ledge_b` are long steps of layered stone (the outer, lower one
//! and the inner, higher one), `corner` a rounded nose for the ends and outer corners, `knoll` the broad high middle and
//! `scree` the low stones round the foot. Every piece stands on the ground by itself (y = 0), closed on all sides, with
//! broken ends: pieces join by standing in one another, not edge to edge.
//!
//! How pieces join, for whoever places them (the hand-made rock in `crates/sf_render/tests/gpu/outcrop_kit_pictures.rs`
//! follows it; `assets/config/outcrop_kit.ron` has the distances):
//! - turn in steps of a sixteenth, the outer side toward the nearest border, a step or two off the line of the border;
//! - along a border `ledge_a` and `ledge_b` by turns, origins 4 to 5.5 m apart, so each stands 1 to 3 m in the next and no
//!   joint shows; a `corner` at every outer corner and where a run ends;
//! - every piece but the scree keeps inside the rock (`south_mm`) and clear of its north border (`clear_north_mm`);
//! - a second row of ledges 3 to 4 m further in, then a `knoll` where there is room for its larger distances (from an area
//!   of 4 x 4 cells; at 2 x 2 cells one ledge with corners against it is enough);
//! - fill the middle: a gap between pieces shows as a pit;
//! - never the same piece at the same turn within 8 m;
//! - `scree` along the foot, its large stones (-z) against the rock, over the border and onto the grass.
//!
//! Frame (millimetres): +y is up, y = 0 the ground, +z the outward side of a ledge, a corner and the scree, x along it.
//!
//! How a rock is made: an outline is cut into blocks (the cells round a table of points), blocks of one *slab* share a
//! flat, slightly tilted top; the outer side goes up in courses that step back a little, with a chipped rim; between two
//! slabs is an open joint over a dark floor. Sizes, places and colours are in `assets/design/outcrop_v6.ron`. Whole
//! numbers, and `f64` with `+ - * /` and `sqrt` only, so the bytes are the same on every platform.

use serde::Deserialize;

use crate::kit::{Lod, Mat, Material, Mesh, Model, Node, P, Tone, Tri};

use super::props::geo::{hm, jit, tri};
use super::props::{Config, compact};

pub mod paint;

/// The shipped numbers.
pub const OUTCROP_RON: &str = include_str!("../../../../../assets/design/outcrop_v6.ron");

/// The stems of every model, sorted.
pub const STEMS: [&str; 5] = [
    "neutral_outcrop_corner",
    "neutral_outcrop_knoll",
    "neutral_outcrop_ledge_a",
    "neutral_outcrop_ledge_b",
    "neutral_outcrop_scree",
];

/// The shipped numbers, parsed.
///
/// # Panics
/// When the file does not parse (a test pins it).
pub fn config() -> Config {
    Config::parse(OUTCROP_RON).unwrap_or_else(|e| panic!("assets/design/outcrop_v6.ron: {e}"))
}

type V2 = [f64; 2];

fn unit(v: V2) -> V2 {
    let l = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if l > 0.0 {
        [v[0] / l, v[1] / l]
    } else {
        [0.0; 2]
    }
}

fn plus(a: V2, b: V2, k: f64) -> V2 {
    [a[0] + b[0] * k, a[1] + b[1] * k]
}

/// The unit normal of the edge from `a` to `b` that points into a polygon walked with its inside on the right hand of
/// (x, z), which is how [`cells`] keeps every polygon.
fn inward(a: V2, b: V2) -> V2 {
    unit([a[1] - b[1], b[0] - a[0]])
}

/// The outline of a piece: the points of the table, long edges cut and pushed in or out so no side is one plane.
fn outline(c: &Config, name: &str, seed: u32, lod: Lod) -> Vec<V2> {
    let raw: Vec<V2> = c
        .t(&format!("{name}.outline"))
        .iter()
        .map(|r| [f64::from(r[0]), f64::from(r[1])])
        .collect();
    let step = f64::from(c.d(&format!("{name}.step")));
    let push = c.d("side.push");
    if lod.0 > 0 {
        return raw;
    }
    let mut out = Vec::new();
    for (i, &a) in raw.iter().enumerate() {
        let b = raw[(i + 1) % raw.len()];
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
        let n = (len / step).round().max(1.0) as u32;
        out.push(a);
        for k in 1..n {
            let h = i as u32 * 16 + k;
            let t = (f64::from(k) + f64::from(jit(seed, h, 220)) / 1000.0) / f64::from(n);
            let p = plus(a, d, t);
            out.push(plus(p, inward(a, b), f64::from(jit(seed, h + 500, push))));
        }
    }
    out
}

/// One block: its polygon as indices into the shared points, and for every edge the block on the other side.
struct Cell {
    slab: usize,
    pts: Vec<usize>,
    across: Vec<Option<usize>>,
}

/// Cut the outline into the cells nearest to each of `sites`. Points that nearly fall together (110 mm) are one point, so
/// neighbours share their corners exactly. Distance across counts `stretch` times, so the blocks lie along the piece.
fn cells(outline: &[V2], sites: &[(V2, usize)], stretch: f64) -> (Vec<V2>, Vec<Cell>) {
    let mut points: Vec<V2> = Vec::new();
    let mut id = |p: V2| -> usize {
        let near = |q: &V2| (q[0] - p[0]).abs() < 110.0 && (q[1] - p[1]).abs() < 110.0;
        points.iter().position(near).unwrap_or_else(|| {
            points.push(p);
            points.len() - 1
        })
    };
    let mut out = Vec::new();
    for (i, &(s, slab)) in sites.iter().enumerate() {
        // `(point, what lies across the edge that starts here)`.
        let mut poly: Vec<(V2, Option<usize>)> = outline.iter().map(|&p| (p, None)).collect();
        for (j, &(o, _)) in sites.iter().enumerate() {
            if i == j {
                continue;
            }
            let (mid, n) = (
                [(s[0] + o[0]) / 2.0, (s[1] + o[1]) / 2.0],
                [s[0] - o[0], (s[1] - o[1]) * stretch],
            );
            let side = |p: V2| (p[0] - mid[0]) * n[0] + (p[1] - mid[1]) * n[1];
            let mut next = Vec::new();
            for k in 0..poly.len() {
                let ((a, tag), (b, _)) = (poly[k], poly[(k + 1) % poly.len()]);
                let (da, db) = (side(a), side(b));
                let cut = || plus(a, [b[0] - a[0], b[1] - a[1]], da / (da - db));
                if da >= 0.0 {
                    next.push((a, tag));
                    if db < 0.0 {
                        next.push((cut(), Some(j)));
                    }
                } else if db >= 0.0 {
                    next.push((cut(), tag));
                }
            }
            poly = next;
        }
        let (mut pts, mut across): (Vec<usize>, Vec<Option<usize>>) = (Vec::new(), Vec::new());
        for (p, tag) in poly {
            let k = id(p);
            if pts.last() == Some(&k) {
                *across.last_mut().unwrap() = tag;
            } else {
                pts.push(k);
                across.push(tag);
            }
        }
        while pts.len() > 1 && pts.first() == pts.last() {
            pts.pop();
            across.pop();
        }
        assert!(pts.len() >= 3, "block {i} at {s:?} has no area");
        out.push(Cell { slab, pts, across });
    }
    (points, out)
}

/// Break the long joints between two slabs: a point near the middle of each, pushed aside, shared by both blocks.
fn break_joints(c: &Config, points: &mut Vec<V2>, blocks: &mut [Cell], seed: u32) {
    let (least, push) = (f64::from(c.d("joint.break")), c.d("joint.push"));
    let slab: Vec<usize> = blocks.iter().map(|b| b.slab).collect();
    let mut made: Vec<((usize, usize), usize)> = Vec::new();
    for b in blocks {
        let mut k = 0;
        while k < b.pts.len() {
            let (p, q) = (b.pts[k], b.pts[(k + 1) % b.pts.len()]);
            let (a, z) = (points[p], points[q]);
            let d = [z[0] - a[0], z[1] - a[1]];
            let long = (d[0] * d[0] + d[1] * d[1]).sqrt() > least;
            if long && b.across[k].is_some_and(|j| slab[j] != b.slab) {
                let key = (p.min(q), p.max(q));
                let mid = made
                    .iter()
                    .find(|m| m.0 == key)
                    .map(|m| m.1)
                    .unwrap_or_else(|| {
                        let h = seed + (key.0 * 64 + key.1) as u32;
                        // Seen from the lower index, so both blocks get the same point.
                        let (a, z) = (points[key.0], points[key.1]);
                        let d = [z[0] - a[0], z[1] - a[1]];
                        let on = plus(a, d, 0.5 + f64::from(jit(h, 1, 180)) / 1000.0);
                        points.push(plus(on, inward(a, z), f64::from(jit(h, 2, push))));
                        made.push((key, points.len() - 1));
                        points.len() - 1
                    });
                b.pts.insert(k + 1, mid);
                b.across.insert(k + 1, b.across[k]);
                k += 1;
            }
            k += 1;
        }
    }
}

/// The flat top of a slab: height at its middle and slope per mille along x and z.
#[derive(Clone, Copy)]
struct Slab {
    mid: V2,
    top: f64,
    tilt: V2,
}

impl Slab {
    fn y(&self, p: V2) -> f64 {
        self.top
            + (self.tilt[0] * (p[0] - self.mid[0]) + self.tilt[1] * (p[1] - self.mid[1])) / 1000.0
    }
}

fn mm(p: V2, y: f64) -> P {
    [p[0].round() as i32, y.round() as i32, p[1].round() as i32]
}

fn quad(m: &mut Mesh, q: [P; 4], mat: Mat, tone: Tone, out: V2, up: i64) {
    let o = [(out[0] * 1000.0) as i64, up, (out[1] * 1000.0) as i64];
    tri(m, q[0], q[1], q[2], mat, tone, o);
    tri(m, q[0], q[2], q[3], mat, tone, o);
}

/// A point every corner of `rim` can be joined to without a triangle folding over: the middle, or the first that will do
/// on the way from there to a corner.
fn fan_middle(rim: &[P]) -> Option<V2> {
    let at = |p: &P| [f64::from(p[0]), f64::from(p[2])];
    let sum = rim.iter().fold([0.0; 2], |a, p| plus(a, at(p), 1.0));
    let mid = sum.map(|v| v / rim.len() as f64);
    let good = |o: &V2| {
        (0..rim.len()).all(|i| {
            let (a, b) = (at(&rim[i]), at(&rim[(i + 1) % rim.len()]));
            (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]) > 2000.0
        })
    };
    let toward = |k: usize| {
        let p = at(&rim[k % rim.len()]);
        plus(
            mid,
            [p[0] - mid[0], p[1] - mid[1]],
            (k / rim.len()) as f64 / 10.0,
        )
    };
    (0..rim.len() * 10).map(toward).find(good)
}

/// Twice the area of the triangle `o`, `a`, `b`; more than 0 when it does not fold over.
fn turn(o: V2, a: V2, b: V2) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// A polygon of any shape cut into triangles ear by ear, as indices; `None` when its rim crosses itself.
fn ears(rim: &[V2]) -> Option<Vec<[usize; 3]>> {
    let mut left: Vec<usize> = (0..rim.len()).collect();
    let mut out = Vec::new();
    while left.len() > 3 {
        let n = left.len();
        let at = |i: usize| [left[(i + n - 1) % n], left[i], left[(i + 1) % n]];
        let ear = (0..n).find(|&i| {
            let [o, a, b] = at(i).map(|k| rim[k]);
            let inside =
                |p: V2| turn(o, a, p) >= 0.0 && turn(a, b, p) >= 0.0 && turn(b, o, p) >= 0.0;
            let others = left.iter().filter(|k| !at(i).contains(k));
            turn(o, a, b) > 500.0 && !others.into_iter().any(|&k| inside(rim[k]))
        })?;
        out.push(at(ear));
        left.remove(ear);
    }
    out.push([left[0], left[1], left[2]]);
    (turn(rim[left[0]], rim[left[1]], rim[left[2]]) > 0.0).then_some(out)
}

/// The points of a top seen from above.
fn plan(rim: &[P]) -> Vec<V2> {
    rim.iter()
        .map(|p| [f64::from(p[0]), f64::from(p[2])])
        .collect()
}

/// An upright wall of any outline (the end of a stepped side) cut into triangles that look along `out`.
fn wall(m: &mut Mesh, ring: &[P], mat: Mat, tone: Tone, out: V2) {
    // Seen from outside: along the wall, and down.
    let flat = |p: &P| {
        [
            f64::from(p[0]) * -out[1] + f64::from(p[2]) * out[0],
            f64::from(p[1]),
        ]
    };
    let mut ring = ring.to_vec();
    ring.dedup();
    let around = |r: &[P]| -> f64 {
        (1..r.len() - 1)
            .map(|i| turn(flat(&r[0]), flat(&r[i]), flat(&r[i + 1])))
            .sum()
    };
    if around(&ring) < 0.0 {
        ring.reverse();
    }
    let o = [(out[0] * 1000.0) as i64, 100, (out[1] * 1000.0) as i64];
    let fan = || (1..ring.len() - 1).map(|i| [0, i, i + 1]).collect();
    let seen: Vec<V2> = ring.iter().map(flat).collect();
    for [a, b, c] in ears(&seen).unwrap_or_else(fan) {
        tri(m, ring[a], ring[b], ring[c], mat, tone, o);
    }
}

/// The rings of an outer side from the ground up: `(height, how far in from the outline, less than 0 for
/// out)`.
fn courses(c: &Config, name: &str, seed: u32, slab: usize, top: f64, lod: Lod) -> Vec<(f64, f64)> {
    let rim = f64::from(c.d("rim.drop"));
    if lod.0 > 0 {
        let back = f64::from(c.d("side.far_back"));
        return vec![(-40.0, -back), (top, 0.0)];
    }
    let (bed, out) = (f64::from(c.d(&format!("{name}.bed"))), c.d("bed.back"));
    let n = ((top - rim) / bed).round().max(1.0) as u32;
    let mut rings = vec![(-40.0, 0.0)];
    let mut back = 0.0;
    for k in 1..n {
        // The beds run through the whole piece, a little shifted in every slab.
        let y = (top - rim) * f64::from(k) / f64::from(n)
            + f64::from(jit(seed + slab as u32 * 31, k, c.d("bed.shift")));
        back += f64::from(c.d("bed.lean"));
        rings.push((y, back));
        // Mostly a sheer face, now and then a shelf.
        let h = hm(seed + slab as u32 * 17, 90 + k);
        back += f64::from(out * (100 + h * h / 1000) / 1000);
        back = back.min(f64::from(c.d("bed.most_back")));
        rings.push((y + f64::from(c.d("bed.lip")), back));
    }
    back += f64::from(c.d("bed.lean"));
    rings.push((top - rim, back));
    rings.push((top, back + f64::from(c.d("rim.back"))));
    // Counted from the top, which keeps the outline: the courses under it stand out.
    let last = rings[rings.len() - 1].1;
    rings.iter().map(|r| (r.0, r.1 - last)).collect()
}

/// A mass of layered stone from the tables `<name>.outline`, `.blocks` (`[x, z, slab, last level]`) and `.slabs`
/// (`[top, tilt x, tilt z, tone]`).
fn mass(c: &Config, name: &str, lod: Lod) -> Mesh {
    let seed = c.d(&format!("{name}.seed")) as u32;
    let edge = outline(c, name, seed, lod);
    let sites: Vec<(V2, usize)> = c
        .t(&format!("{name}.blocks"))
        .iter()
        .filter(|r| r[3] >= i32::from(lod.0))
        .map(|r| ([f64::from(r[0]), f64::from(r[1])], r[2] as usize))
        .collect();
    let stretch = f64::from(c.d("joint.stretch")) / 1000.0;
    let (mut pts, mut blocks) = cells(&edge, &sites, stretch);
    if lod.0 == 0 {
        break_joints(c, &mut pts, &mut blocks, seed);
    }
    let (pts, blocks) = (pts, blocks);
    let rows = c.t(&format!("{name}.slabs"));
    let slabs: Vec<Slab> = (0..rows.len())
        .map(|s| {
            let of: Vec<V2> = sites.iter().filter(|b| b.1 == s).map(|b| b.0).collect();
            let n = of.len().max(1) as f64;
            let sum = of.iter().fold([0.0; 2], |a, b| plus(a, *b, 1.0));
            Slab {
                mid: [sum[0] / n, sum[1] / n],
                top: f64::from(rows[s][0]),
                tilt: [f64::from(rows[s][1]), f64::from(rows[s][2])],
            }
        })
        .collect();
    let rock = c.mat("rock");
    // The inward normals of a slab's rim at a point: of the outer side and of the joints.
    let mut lean = vec![vec![[[0.0; 2]; 2]; pts.len()]; slabs.len()];
    for b in &blocks {
        for (k, across) in b.across.iter().enumerate() {
            let (p, q) = (b.pts[k], b.pts[(k + 1) % b.pts.len()]);
            let kind = match across {
                None => 0,
                Some(j) if blocks[*j].slab != b.slab => 1,
                Some(_) => continue,
            };
            let n = inward(pts[p], pts[q]);
            for v in [p, q] {
                lean[b.slab][v][kind] = plus(lean[b.slab][v][kind], n, 1.0);
            }
        }
    }
    let gap = f64::from(c.d(if lod.0 == 0 {
        "joint.half"
    } else {
        "joint.half_far"
    }));
    let chip = f64::from(c.d("joint.chip"));
    let drop = f64::from(c.d("rim.drop"));
    let low = slabs.iter().map(|s| s.top).fold(f64::MAX, f64::min);
    let floor = low - f64::from(c.d("joint.depth"));
    // The corner `v` of slab `s` moved in by `out` from the outer side (of what is cut off the top the share `keep` is left) and by `joint`
    // from the joints, at height `y`.
    let at = |s: usize, keep: f64, v: usize, out: f64, joint: f64, y: f64| -> P {
        let (l, slab) = (lean[s][v], &slabs[s]);
        // No course keeps its line, and here and there a corner has broken off.
        let (wild, drop) = if l[0] == [0.0; 2] || lod.0 > 0 {
            (0.0, 0.0)
        } else {
            let h = seed + v as u32;
            let line = out * f64::from(jit(h, 5, 600)) / 1000.0;
            let own = f64::from(jit(h, y as u32 / 16 + 7, c.d("side.wild")));
            let gone = y >= slab.top && hm(h, 6) < c.d("rim.broken");
            let cut = if gone { f64::from(c.d("rim.cut")) } else { 0.0 };
            (line + own + cut, cut * 0.45)
        };
        let y = y - drop;
        let back = if out + wild > 0.0 {
            (out + wild) * keep
        } else {
            out + wild
        };
        let p = plus(plus(pts[v], unit(l[0]), back), unit(l[1]), joint);
        mm(
            p,
            y + (slab.y(p) - slab.top) * (y / slab.top).clamp(0.0, 1.0),
        )
    };
    // A small block cannot give up as much of its top as a big one: each slab keeps the largest share of its broken
    // corners with which none of its tops folds over.
    let keep: Vec<f64> = (0..slabs.len())
        .map(|s| {
            let back = courses(c, name, seed, s, slabs[s].top, lod)
                .last()
                .unwrap()
                .1;
            let good = |share: &f64| {
                blocks.iter().filter(|b| b.slab == s).all(|b| {
                    let rim: Vec<P> = b
                        .pts
                        .iter()
                        .map(|&v| {
                            let joint = if lean[s][v][1] == [0.0; 2] {
                                0.0
                            } else {
                                gap + chip
                            };
                            at(s, *share, v, back, joint, slabs[s].top)
                        })
                        .collect();
                    fan_middle(&rim).is_some() || ears(&plan(&rim)).is_some()
                })
            };
            let shares = [1.0, 0.8, 0.6, 0.45, 0.3, 0.15];
            shares.into_iter().find(good).unwrap_or(0.0)
        })
        .collect();
    let mut m = Mesh::new();
    for b in &blocks {
        let slab = &slabs[b.slab];
        let tone = |k: u32| -> Tone {
            (rows[b.slab][3] + jit(seed + b.slab as u32, k, c.d("side.tone"))).clamp(1, 1400)
                as Tone
        };
        let rings = courses(c, name, seed, b.slab, slab.top, lod);
        let keep = keep[b.slab];
        let at = |v: usize, out: f64, joint: f64, y: f64| at(b.slab, keep, v, out, joint, y);
        let outer = |v: usize| lean[b.slab][v][0] != [0.0; 2];
        // The column of points of a corner, from the bottom to the rim of the top.
        let column = |v: usize| -> Vec<P> {
            if outer(v) {
                let last = rings.len() - 1;
                rings
                    .iter()
                    .enumerate()
                    .map(|(i, r)| at(v, r.1, if i == last { gap + chip } else { gap }, r.0))
                    .collect()
            } else if lean[b.slab][v][1] == [0.0; 2] {
                vec![at(v, 0.0, 0.0, slab.top)]
            } else if lod.0 == 0 {
                vec![
                    at(v, 0.0, gap, floor),
                    at(v, 0.0, gap, slab.top - drop),
                    at(v, 0.0, gap + chip, slab.top),
                ]
            } else {
                vec![at(v, 0.0, gap, floor), at(v, 0.0, gap, slab.top)]
            }
        };
        let cols: Vec<Vec<P>> = b.pts.iter().map(|&v| column(v)).collect();
        for (k, across) in b.across.iter().enumerate() {
            let k1 = (k + 1) % b.pts.len();
            let out = inward(pts[b.pts[k]], pts[b.pts[k1]]).map(|v| -v);
            let (p, q) = (&cols[k], &cols[k1]);
            match across {
                None => {
                    for r in 0..rings.len() - 1 {
                        let t = tone(b.pts[k] as u32 * 8 + r as u32);
                        quad(&mut m, [p[r], q[r], q[r + 1], p[r + 1]], rock, t, out, 300);
                    }
                }
                Some(j) if blocks[*j].slab != b.slab => {
                    // A joint: only what stands over the neighbour and a hand deep under it is seen.
                    let t = tone(b.pts[k] as u32 * 8 + 5);
                    let (np, nq) = (p.len(), q.len());
                    // The chipped rim, then the wall under it after it.
                    let (mut ring, chipped) = (Vec::new(), lod.0 == 0);
                    if chipped {
                        quad(
                            &mut m,
                            [p[np - 2], q[nq - 2], q[nq - 1], p[np - 1]],
                            rock,
                            t,
                            out,
                            300,
                        );
                    }
                    let cut = usize::from(chipped);
                    ring.extend(q[..nq - cut].iter().copied());
                    ring.extend(p[..np - cut].iter().rev().copied());
                    wall(&mut m, &ring, rock, t, out);
                }
                Some(_) => {}
            }
        }
        // The top: a fan round the middle.
        let rim: Vec<P> = cols.iter().map(|c| *c.last().unwrap()).collect();
        let t = rows[b.slab][3].clamp(1, 1400) as Tone;
        if lod.0 > 0 {
            for i in 1..rim.len() - 1 {
                tri(&mut m, rim[0], rim[i], rim[i + 1], rock, t, [0, 1, 0]);
            }
        } else {
            if let Some(mid) = fan_middle(&rim) {
                let y =
                    slab.y(mid) + f64::from(jit(seed, b.pts[0] as u32 + 900, c.d("top.uneven")));
                for i in 0..rim.len() {
                    let q = rim[(i + 1) % rim.len()];
                    tri(&mut m, mm(mid, y), rim[i], q, rock, t, [0, 1, 0]);
                }
            } else {
                let cut = ears(&plan(&rim))
                    .unwrap_or_else(|| panic!("{name}: the top crosses itself: {rim:?}"));
                for k in cut {
                    let [o, a, b] = k.map(|k| rim[k]);
                    tri(&mut m, o, a, b, rock, t, [0, 1, 0]);
                }
            }
        }
    }
    // The floor of the joints.
    if lod.0 < 2 {
        let raw = c.t(&format!("{name}.outline"));
        let ring: Vec<P> = raw
            .iter()
            .map(|r| [r[0] * 86 / 100, floor as i32 + 20, r[1] * 86 / 100])
            .collect();
        for i in 1..ring.len() - 1 {
            tri(
                &mut m,
                ring[0],
                ring[i],
                ring[i + 1],
                c.mat("joint"),
                1000,
                [0, 1, 0],
            );
        }
    }
    m
}

/// A loose stone or a flake that lies on a top: an uneven flat-topped polygon of `n` corners, `half` wide, from `y0` to
/// `y1`, with a chipped rim when `rim`.
#[allow(clippy::too_many_arguments)]
fn slab_stone(
    mid: [i32; 2],
    half: [i32; 2],
    y: [i32; 2],
    n: u32,
    rim: bool,
    seed: u32,
    mat: Mat,
    tone: i32,
) -> Mesh {
    let corner = |k: u32, share: i32, y: i32, tilt: i32| -> P {
        let turn = (k * 64 / n) as i32 + jit(seed, k, 64 / n as i32 / 3) + jit(seed, 77, 8);
        let r = share + jit(seed, k + 20, 200);
        let x = crate::kit::cos64(turn) as i64 * i64::from(half[0]) * i64::from(r) / 1000;
        let z = crate::kit::sin64(turn) as i64 * i64::from(half[1]) * i64::from(r) / 1000;
        let one = i64::from(crate::kit::ONE);
        let (x, z) = ((x / one) as i32, (z / one) as i32);
        let slope = (x * jit(seed, 50, tilt) + z * jit(seed, 51, tilt)) / 1000;
        [mid[0] + x, y + slope, mid[1] + z]
    };
    let h = y[1] - y[0];
    let mut rings = vec![(1000, y[0], 0)];
    if rim {
        rings.push((960, y[1] - h * 35 / 100, 130));
        rings.push((760, y[1], 160));
    } else {
        rings.push((820, y[1], 160));
    }
    let mut m = Mesh::new();
    let ring = |r: usize| -> Vec<P> {
        (0..n)
            .map(|k| corner(k, rings[r].0, rings[r].1, rings[r].2))
            .collect()
    };
    for r in 0..rings.len() - 1 {
        let (a, b) = (ring(r), ring(r + 1));
        for k in 0..n as usize {
            let k1 = (k + 1) % n as usize;
            let out = [
                f64::from(a[k][0] + a[k1][0] - 2 * mid[0]),
                f64::from(a[k][2] + a[k1][2] - 2 * mid[1]),
            ];
            let t = (tone + jit(seed, 30 + k as u32, 70)).clamp(1, 1400) as Tone;
            quad(&mut m, [a[k], a[k1], b[k1], b[k]], mat, t, unit(out), 200);
        }
    }
    let top = ring(rings.len() - 1);
    for i in 1..top.len() - 1 {
        tri(
            &mut m,
            top[0],
            top[i],
            top[i + 1],
            mat,
            tone as Tone,
            [0, 1, 0],
        );
    }
    m
}

/// The loose stones of a piece, table `<name>.stones`: `[x, z, half x, half z, y0, y1, corners, rim, last level]`.
fn stones(c: &Config, name: &str, lod: Lod) -> Mesh {
    let seed = c.d(&format!("{name}.seed")) as u32;
    let mut m = Mesh::new();
    for (i, r) in c.t(&format!("{name}.stones")).iter().enumerate() {
        if r[8] < i32::from(lod.0) {
            continue;
        }
        let (n, rim) = match lod.0 {
            0 => (r[6], r[7] > 0),
            1 => (r[6].min(5), false),
            _ => (4, false),
        };
        m.add(slab_stone(
            [r[0], r[1]],
            [r[2], r[3]],
            [r[4], r[5]],
            n as u32,
            rim,
            seed + i as u32 * 7 + 3,
            c.mat("rock"),
            1000 + jit(seed, i as u32 + 40, 110),
        ));
    }
    m
}

/// What the placing has to know of a piece, measured on its finest level.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    /// The model file in `assets/set_v6`.
    pub file: String,
    /// The highest point.
    pub height_mm: i32,
    /// How far it reaches south of its origin for each of the sixteen turns; to the east 4 further on, north 8, west 12.
    pub south_mm: [i32; 16],
    /// [`clear_north`] for each of the sixteen turns.
    pub clear_north_mm: [i32; 16],
}

/// `assets/config/outcrop_kit.ron`: the pieces as the placing reads them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReachFile {
    pub pieces: Vec<Reach>,
}

/// Measure a model for [`ReachFile`].
pub fn reach(m: &Model) -> Reach {
    let tris = m.lods[0].world_tris();
    let points = || tris.iter().flat_map(|t| t.v);
    Reach {
        file: format!("set_v6/{}.glb", m.stem),
        height_mm: points().map(|v| v[1]).max().unwrap_or(0),
        south_mm: std::array::from_fn(|k| points().map(|v| south(v, k as u32)).max().unwrap_or(0)),
        clear_north_mm: std::array::from_fn(|k| clear_north(&tris, k as u32)),
    }
}

/// How far a piece needs to stand from the north border of the rock when it is turned by `turn` sixteenths (the engine's
/// facing, 16 of 256 steps each): the most any point is higher than it is south of the piece's origin. At a pitch of 45
/// degrees a piece that stands this far (mm) south of the border hides nothing beyond it.
pub fn clear_north(tris: &[Tri], turn: u32) -> i32 {
    let over = tris.iter().flat_map(|t| t.v).map(|v| v[1] - south(v, turn));
    over.max().unwrap_or(0)
}

/// How far south of the origin a point lies when the piece is turned by `turn` sixteenths.
fn south(v: P, turn: u32) -> i32 {
    let (s, c) = (
        i64::from(crate::kit::sin64(turn as i32 * 4)),
        i64::from(crate::kit::cos64(turn as i32 * 4)),
    );
    ((i64::from(v[0]) * s + i64::from(v[2]) * c) / i64::from(crate::kit::ONE)) as i32
}

/// A piece at a level.
pub fn build(c: &Config, stem: &str, lod: Lod) -> Mesh {
    let name = stem
        .strip_prefix("neutral_outcrop_")
        .expect("a stem of the kit");
    let mut m = Mesh::new();
    if name != "scree" {
        m.add(mass(c, name, lod));
    }
    m.add(stones(c, name, lod));
    let top = m.tris.iter().flat_map(|t| t.v.map(|v| v[1])).max();
    let limit = c.d(&format!("{name}.max_height"));
    assert!(top <= Some(limit), "{stem} reaches {top:?}, over {limit}");
    m
}

fn materials(c: &Config) -> Vec<Material> {
    let slot = |(n, srgb): &(String, [u8; 3])| Material {
        name: n.clone(),
        srgb: *srgb,
    };
    c.materials.iter().map(slot).collect()
}

/// Every model of the category, sorted by stem (the order of [`STEMS`]).
pub fn all(c: &Config) -> Vec<Model> {
    let _ = paint::Nums::new(c);
    STEMS
        .iter()
        .map(|stem| {
            let mut m = Model::new(stem, materials(c), |lod| {
                vec![Node::part("body", [0, 0, 0], build(c, stem, lod))]
            });
            compact(&mut m);
            m
        })
        .collect()
}

/// The files of this category: `(file name, GLB bytes)`, every model painted.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let c = config();
    all(&c)
        .iter()
        .map(|m| (format!("{}.glb", m.stem), paint::glb(m, &c)))
        .collect()
}
