//! What the painter adds to a man without a triangle (WP11.13b-1): folds in his cloth, and marks (eyes, a brow, the shadow
//! under a helmet, pockets, a buckle). Both are gains per mille on the paint; the numbers are in
//! `assets/design/infantry_v6.ron` (`paint.folds`, `paint.marks`).

use super::config::{Config, Folds, Mark};
use crate::kit::P;
use crate::paint::noise::{fbm, ramp};

/// The most a texel is lightened, per mille.
const MOST: i32 = 2000;

pub(super) struct Marks<'a> {
    folds: &'a Folds,
    fold_mats: Vec<u8>,
    gathers: Vec<P>,
    /// Material, centre and the mark.
    marks: Vec<(u8, P, &'a Mark)>,
    seed: u32,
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
        let folds = &c.paint.folds;
        Self {
            folds,
            fold_mats: folds.mats.iter().map(mat).collect(),
            gathers: folds.joints.iter().map(|j| c.joints[j]).collect(),
            marks,
            seed: seed.wrapping_add(0xf01d),
        }
    }

    /// The gain on the paint of material `mat` at `p`.
    pub(super) fn gain(&self, mat: u8, p: P) -> i32 {
        let mut gain = 1000;
        if self.fold_mats.contains(&mat) {
            gain += self.fold(p);
        }
        for (m, at, mark) in &self.marks {
            if *m == mat {
                gain = gain * inside(p, *at, mark) / 1000;
            }
        }
        gain.clamp(0, MOST)
    }

    /// Light (over 0) on the slope of a fold that looks up, dark under it.
    fn fold(&self, p: P) -> i32 {
        let f = self.folds;
        let near = self
            .gathers
            .iter()
            .map(|j| {
                let d = [0, 1, 2].map(|k| i64::from(p[k] - j[k]));
                (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).isqrt() as i32
            })
            .min()
            .unwrap_or(i32::MAX);
        let depth = f.open + (1000 - f.open) * (1000 - ramp(near, 0, f.reach_mm)) / 1000;
        // The folds run aslant, alike on both sides of him, and wander: level ones look like the rings of a hose.
        let wander = fbm(p, [f.long_mm; 3], 1, self.seed.wrapping_add(7)) - 512;
        let slant = (p[0] + p[2].abs()) * f.slant / 1000 + wander * f.wander_mm / 512;
        let h = |up: i32| {
            let cell = [f.long_mm, f.wide_mm, f.long_mm];
            fbm([p[0], p[1] + slant + up, p[2]], cell, 3, self.seed)
        };
        let slope = h(-f.step_mm) - h(f.step_mm);
        (slope * f.depth / 1000).clamp(-f.most, f.most) * depth / 1000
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
