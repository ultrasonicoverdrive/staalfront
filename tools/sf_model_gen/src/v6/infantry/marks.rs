//! What the painter adds to a man without a triangle (WP11.13b-1): folds in his cloth, marks (eyes, a brow, the shadow
//! under a helmet, pockets, a buckle) and the lines between his fingers. All are gains per mille on the paint; the
//! numbers are in `assets/design/infantry_v6.ron` (`paint.folds`, `paint.marks`, `paint.fingers`).

use super::config::{Config, Folds, Mark};
use super::{V, between, cross, dot, unit};
use crate::kit::P;
use crate::paint::noise::{fbm, ramp};

/// The most a texel is lightened, per mille.
const MOST: i32 = 2000;

/// Half the width of a limb, about, mm: where the inside of a bend is from its joint.
const INSIDE_MM: f64 = 90.0;

/// The least of what he holds that must be square to his forearm to lay the fingers along it.
const ACROSS: f64 = 0.3;

struct Bend<'a> {
    of: &'a super::config::Gather,
    at: P,
    /// Along the limb and up, out of the bend, and across both.
    axes: [V; 3],
}

struct Hand {
    at: P,
    /// Out along the forearm, and along the row of knuckles.
    out: V,
    row: V,
}

pub(super) struct Marks<'a> {
    c: &'a Config,
    fold_mats: Vec<u8>,
    bends: Vec<Bend<'a>>,
    /// Material, centre and the mark.
    marks: Vec<(u8, P, &'a Mark)>,
    finger_mat: u8,
    hands: Vec<Hand>,
    seed: u32,
}

fn square(v: V, to: V) -> V {
    let k = dot(v, to);
    [0, 1, 2].map(|q| v[q] - to[q] * k)
}

fn on(p: P, at: P, axis: V) -> i32 {
    dot(between(at, p), axis).round() as i32
}

impl<'a> Marks<'a> {
    /// `c` is the resolved file of a figure.
    pub(super) fn new(c: &'a Config, seed: u32) -> Self {
        let mat = |n: &String| {
            let at = c.materials.iter().position(|(m, _)| m == n);
            at.expect("checked when the file loads") as u8
        };
        let mut marks = Vec::new();
        for m in &c.paint.marks {
            let j = c.joints[&m.j];
            let sides: &[i32] = if m.both { &[1, -1] } else { &[1] };
            for side in sides {
                let at = [j[0] + m.d[0], j[1] + m.d[1], j[2] + m.d[2] * side];
                marks.push((mat(&m.mat), at, m));
            }
        }
        let bends = c.paint.folds.gathers.iter().map(|g| {
            let [a, at, b] = [&g.from, &g.at, &g.to].map(|j| c.joints[j]);
            let mut along = unit(between(a, b));
            // Up the limb: the light is on the upper side of a fold.
            if along[1] < 0.0 {
                along = along.map(|v| -v);
            }
            let out = unit(square(between(a, at), along));
            Bend {
                of: g,
                at,
                axes: [along, out, cross(along, out)],
            }
        });
        let f = &c.paint.fingers;
        let held = c
            .joints
            .get("grip")
            .map_or([1.0, 0.0, 0.0], |g| unit(between(*g, c.tip())));
        let hands = f.hands.iter().map(|(hand, elbow)| {
            let at = c.joints[hand];
            let out = unit(between(c.joints[elbow], at));
            let row = square(held, out);
            let row = if dot(row, row).sqrt() < ACROSS {
                square([0.0, 1.0, 0.0], out)
            } else {
                row
            };
            Hand {
                at,
                out,
                row: unit(row),
            }
        });
        Self {
            c,
            fold_mats: c.paint.folds.mats.iter().map(mat).collect(),
            bends: bends.collect(),
            marks,
            finger_mat: mat(&f.mat),
            hands: hands.collect(),
            seed: seed.wrapping_add(0xf01d),
        }
    }

    /// The gain on the paint of material `mat` at `p`, on a part of the node `node`.
    pub(super) fn gain(&self, node: &str, mat: u8, p: P) -> i32 {
        let mut gain = 1000;
        if self.fold_mats.contains(&mat) {
            gain += self.folds(node, p);
        }
        for (m, at, mark) in &self.marks {
            if *m == mat {
                gain = gain * inside(p, *at, mark) / 1000;
            }
        }
        if mat == self.finger_mat {
            gain = gain * self.fingers(p) / 1000;
        }
        gain.clamp(0, MOST)
    }

    fn folds(&self, node: &str, p: P) -> i32 {
        let f: &Folds = &self.c.paint.folds;
        let mut sum = 0;
        for (i, b) in self.bends.iter().enumerate() {
            if b.of.node != node {
                continue;
            }
            let [s, q, c] = b.axes.map(|a| on(p, b.at, a));
            let near = 1000 - ramp(s.abs(), 0, b.of.reach_mm);
            if near == 0 {
                continue;
            }
            let fan = f64::from(b.of.fan_mm);
            let spread = 2.0 * fan / (fan + (f64::from(q) + INSIDE_MM).max(0.0));
            let seed = self.seed.wrapping_add(i as u32);
            let cell = [b.of.wide_mm, b.of.long_mm, b.of.long_mm];
            // The height of the cloth `up` mm further up the limb.
            let h = |up: i32| {
                let t = (f64::from(s + up) * spread).round() as i32;
                fbm([t, c, q], cell, 1, seed)
            };
            sum += (h(-f.step_mm) - h(f.step_mm)) * f.depth / 1000 * near / 1000;
        }
        let b = &f.belt;
        if b.node == node {
            let away = p[1] - self.c.joints[&b.at][1];
            let near = 1000 - ramp(away.abs(), 0, b.reach_mm);
            let cell = [b.wide_mm, b.long_mm, b.wide_mm];
            let h = fbm(p, cell, 1, self.seed.wrapping_add(99)) - 512;
            sum += h * f.depth / 1000 * near / 2000;
        }
        sum.clamp(-f.most, f.most)
    }

    fn fingers(&self, p: P) -> i32 {
        let f = &self.c.paint.fingers;
        let Some(h) = self
            .hands
            .iter()
            .find(|h| (0..3).all(|k| (p[k] - h.at[k]).abs() <= f.reach_mm))
        else {
            return 1000;
        };
        let past = on(p, h.at, h.out) - f.from_mm;
        if past < 0 {
            return 1000;
        }
        // From the nearest line, in tenths of a millimetre: four fingers have a line in the middle of the row.
        let s = (dot(between(h.at, p), h.row) * 10.0).round() as i32;
        let pitch = f.pitch_mm * 10;
        let off = (s + pitch / 2).rem_euclid(pitch) - pitch / 2;
        let line = f.line + (1000 - f.line) * ramp(off.abs(), f.line_mm * 3, f.line_mm * 7) / 1000;
        if past < f.knuckle_mm {
            line * f.knuckle / 1000
        } else {
            line
        }
    }
}

/// The gain of one mark at `p`: whole up to `soft` of the radius, none from the edge on.
fn inside(p: P, at: P, m: &Mark) -> i32 {
    // The distance from the centre, per mille of the radius that way.
    let q = [0, 1, 2].map(|k| i64::from(p[k] - at[k]) * 1000 / i64::from(m.r[k]));
    if q.iter().any(|v| v.abs() >= 1000) {
        return 1000;
    }
    let d = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).isqrt() as i32;
    m.gain + (1000 - m.gain) * ramp(d, m.soft, 1000) / 1000
}
