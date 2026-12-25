//! Where the water is and which way it runs (WP11.19a): made once per map from its terrain layer, read by `water.wgsl`.
//! Presentation only.
//!
//! A body of water that reaches the edge of the map is a river or a sea: it has a current, away from the end that lies
//! farthest along it, round islands and through bends. A body that does not is a pond and has none. Types the water runs on under
//! (a bridge) belong to the body, so the current goes through and their edge is no shore.
//!
//! The line of the shore ([`ShoreLine`], WP11.19c) is worked out here once: everything that has to do with it, the water, its foam, the
//! mud of the bank and the slope of the ground, reads this one line.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use sf_data::terrain::TerrainLayer;

use crate::water::Line;
use crate::wear::value_noise;

#[cfg(test)]
mod tests;

/// Metres of one gameplay cell.
const CELL: i32 = sf_math::render_bridge::METRES_PER_CELL as i32;
/// The distances the red channel holds: this far onto the land and this far out. The same names in `water.wgsl` (a test
/// compares).
pub const LAND_M: f32 = 4.0;
pub const FAR_M: f32 = 12.0;
pub const HULL_IN_M: f32 = 1.0;
pub const HULL_OUT_M: f32 = 3.0;
/// The width of the mouth where a current comes in, cells, and how often its slope is evened out: often enough for water about
/// ten cells wide.
const MOUTH_CELLS: u32 = 8;
const SWEEPS: usize = 80;

/// The line of the shore of a map: how far out over the water every square metre lies, negative on the land. The cells give it as steps of
/// 4 m; here it is rounded off and wanders on a slower wave than theirs, never more than [`Line::most_m`] from the border of the
/// cells, so that what stands on a cell stands in what is drawn there. At a bridge it is that border exactly.
#[derive(Clone, Debug)]
pub struct ShoreLine {
    width: usize,
    height: usize,
    /// The middle of every square metre, row by row.
    out_m: Vec<f32>,
}

/// The farthest a distance is measured, metres: the blur of the line sees past what the texture holds.
const SIGHT_M: usize = 13;
/// From where to where, metres from a bridge, the line leaves the border of the cells.
const BRIDGE_M: [f32; 2] = [2.0, 7.0];

/// How far the middle of every square metre lies from the nearest one that is `there`, up to [`SIGHT_M`].
fn far_from(there: &[bool], w: usize, h: usize) -> Vec<f32> {
    let sight = SIGHT_M as f32;
    let mut along = vec![sight; w * h];
    for (row, out) in there.chunks(w).zip(along.chunks_mut(w)) {
        let mut scan = |xs: &mut dyn Iterator<Item = usize>| {
            let mut steps = sight + 1.0;
            for x in xs {
                steps = if row[x] { 0.0 } else { steps + 1.0 };
                out[x] = out[x].min((steps - 0.5).max(0.0));
            }
        };
        scan(&mut (0..w));
        scan(&mut (0..w).rev());
    }
    let mut out = vec![sight * sight; w * h];
    for y in 0..h {
        for k in y.saturating_sub(SIGHT_M)..(y + SIGHT_M + 1).min(h) {
            let up = (k.abs_diff(y) as f32 - 0.5).max(0.0);
            let near = &along[k * w..(k + 1) * w];
            for (o, a) in out[y * w..(y + 1) * w].iter_mut().zip(near) {
                *o = o.min(a * a + up * up);
            }
        }
    }
    out.iter().map(|v| v.sqrt()).collect()
}

/// The mean over `2 r + 1` metres each way, thrice: near enough a round blur.
fn blur(v: &mut [f32], w: usize, h: usize, r: usize) {
    let r = r as i64;
    let n = (2 * r + 1) as f32;
    let mut pass = |step: usize, len: usize, starts: &mut dyn Iterator<Item = usize>| {
        let from = v.to_vec();
        for s in starts {
            let at = |i: i64| from[s + (i.clamp(0, len as i64 - 1) as usize) * step];
            let mut sum: f32 = (-r..=r).map(at).sum();
            for i in 0..len as i64 {
                v[s + i as usize * step] = sum / n;
                sum += at(i + r + 1) - at(i - r);
            }
        }
    };
    for _ in 0..3 {
        pass(1, w, &mut (0..h).map(|y| y * w));
        pass(w, h, &mut (0..w));
    }
}

fn smoothstep(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl ShoreLine {
    pub fn new(layer: &TerrainLayer, water: u8, joins: &[u8], look: &Line) -> ShoreLine {
        let cell = CELL as usize;
        let (w, h) = (layer.width() as usize, layer.height() as usize);
        let (width, height) = (w * cell, h * cell);
        let far = |is: &dyn Fn(u8) -> bool| {
            let there: Vec<bool> = (0..width * height)
                .map(|i| is(layer.ids()[i / width / cell * w + i % width / cell]))
                .collect();
            far_from(&there, width, height)
        };
        let deck = |id: u8| joins.contains(&id);
        // On the water the land is what counts, on the land the water, and under a bridge both: it has no shore of its own.
        let to_land = far(&|id| id != water && !deck(id));
        let to_water = far(&|id| id == water);
        let cells: Vec<f32> = to_land.iter().zip(&to_water).map(|(l, w)| l - w).collect();
        let mut out_m = cells.clone();
        blur(&mut out_m, width, height, usize::from(look.round_m));
        let bridges = layer.ids().iter().any(|&id| deck(id));
        let to_deck = bridges.then(|| far(&deck));
        for (i, out) in out_m.iter_mut().enumerate() {
            let p = [(i % width) as f32 + 0.5, (i / width) as f32 + 0.5];
            // Crossways to the cells, or the wave would keep step with them.
            let q = [p[0] * 0.64 - p[1] * 0.77, p[0] * 0.77 + p[1] * 0.64].map(|v| v / look.wave_m);
            let slow = 0.65 * value_noise(q[0] + 3.0, q[1] + 11.0)
                + 0.35 * value_noise(q[0] * 2.3 + 41.0, q[1] * 2.3 + 5.0);
            let free = (*out + 2.0 * look.wander_m * (slow - 0.5))
                .clamp(cells[i] - look.most_m, cells[i] + look.most_m);
            let k = to_deck
                .as_ref()
                .map_or(1.0, |d| smoothstep(BRIDGE_M[0], BRIDGE_M[1], d[i]));
            *out = cells[i] + (free - cells[i]) * k;
        }
        ShoreLine {
            width,
            height,
            out_m,
        }
    }

    /// What the texture holds at texel `(x, z)`, the middle of a square metre; the nearest one beyond the edge of the map.
    pub(crate) fn texel(&self, x: i64, z: i64) -> f32 {
        let x = x.clamp(0, self.width as i64 - 1) as usize;
        let z = z.clamp(0, self.height as i64 - 1) as usize;
        self.out_m[z * self.width + x]
    }

    /// How far out over the water the point `(x, z)` lies, as the shaders read it from their texture.
    pub fn at(&self, x: f32, z: f32) -> f32 {
        let (x, z) = (x - 0.5, z - 0.5);
        let (x0, z0) = (x.floor(), z.floor());
        let get = |dx: f32, dz: f32| {
            let x = (x0 + dx).clamp(0.0, self.width as f32 - 1.0) as usize;
            let z = (z0 + dz).clamp(0.0, self.height as f32 - 1.0) as usize;
            self.out_m[z * self.width + x]
        };
        let (fx, fz) = (x - x0, z - z0);
        (get(0.0, 0.0) * (1.0 - fx) + get(1.0, 0.0) * fx) * (1.0 - fz)
            + (get(0.0, 1.0) * (1.0 - fx) + get(1.0, 1.0) * fx) * fz
    }
}

/// One RGBA8 texel per metre: R the distance to the shore (-[`LAND_M`] on the land to [`FAR_M`] on the water), G and B the current
/// (x, z; 128 + 127 x, length 1 at most, 0 on a pond and on land), A how
/// far it is to the nearest thing that floats (-[`HULL_IN_M`] inside it to [`HULL_OUT_M`]; 255 where there is none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaterMap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Per cell whether the water pass has something to draw there: water, or a cell that touches it.
    wet: Vec<bool>,
    cells: [u32; 2],
}

impl WaterMap {
    /// Whether water may be seen in the rectangle of the ground from `min` to `max` (x, z in metres).
    pub fn wet_in(&self, min: [f32; 2], max: [f32; 2]) -> bool {
        let cell = |v: f32, n: u32| ((v / CELL as f32).floor().max(0.0) as u32).min(n - 1);
        let [w, h] = self.cells;
        // A rectangle that ends on the border of a cell does not hold that cell.
        (cell(min[1], h)..=cell(max[1] - 1e-3, h)).any(|y| {
            (cell(min[0], w)..=cell(max[0] - 1e-3, w)).any(|x| self.wet[(y * w + x) as usize])
        })
    }

    /// The distance to the shore a texel holds, metres.
    pub fn shore_m(&self, x: u32, y: u32) -> f32 {
        let at = ((y * self.width + x) * 4) as usize;
        f32::from(self.rgba[at]) / 255.0 * (LAND_M + FAR_M) - LAND_M
    }

    /// Things that float: rectangles of the ground from `min` to `max` (x, z in metres).
    pub fn stand_in(&mut self, hulls: &[[[f32; 2]; 2]]) {
        for [min, max] in hulls {
            let from = min.map(|v| (v - HULL_OUT_M).floor().max(0.0) as u32);
            let to = |k: usize, n: u32| ((max[k] + HULL_OUT_M).ceil().max(0.0) as u32).min(n);
            for y in from[1]..to(1, self.height) {
                for x in from[0]..to(0, self.width) {
                    let p = [x as f32 + 0.5, y as f32 + 0.5];
                    let out = [0, 1].map(|k| (min[k] - p[k]).max(p[k] - max[k]));
                    let far = out[0].max(0.0).hypot(out[1].max(0.0)) + out[0].max(out[1]).min(0.0);
                    let byte = (far + HULL_IN_M) / (HULL_IN_M + HULL_OUT_M) * 255.0;
                    let at = ((y * self.width + x) * 4 + 3) as usize;
                    self.rgba[at] = self.rgba[at].min(byte.round().clamp(0.0, 255.0) as u8);
                }
            }
        }
    }

    /// The current a texel holds.
    pub fn current(&self, x: u32, y: u32) -> [f32; 2] {
        let at = ((y * self.width + x) * 4) as usize;
        [1, 2].map(|k| (f32::from(self.rgba[at + k]) - 128.0) / 127.0)
    }
}

/// The eight neighbours of a cell and how far they lie: 5 straight on, 7 across a corner.
const AROUND: [(i32, i32, u32); 8] = [
    (1, 0, 5),
    (-1, 0, 5),
    (0, 1, 5),
    (0, -1, 5),
    (1, 1, 7),
    (1, -1, 7),
    (-1, 1, 7),
    (-1, -1, 7),
];

struct Grid {
    w: i32,
    h: i32,
    body: Vec<bool>,
}

impl Grid {
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        ((0..self.w).contains(&x) && (0..self.h).contains(&y)).then(|| (y * self.w + x) as usize)
    }

    /// The neighbours of cell `i` in the same body. Two cells that touch by a corner only are joined through water beside it.
    fn next(&self, i: usize) -> impl Iterator<Item = (usize, (i32, i32, u32))> + '_ {
        let (x, y) = (i as i32 % self.w, i as i32 / self.w);
        let is = move |dx: i32, dy: i32| self.at(x + dx, y + dy).filter(|&k| self.body[k]);
        AROUND.iter().filter_map(move |&(dx, dy, far)| {
            let open = dx == 0 || dy == 0 || (is(dx, 0).is_some() && is(0, dy).is_some());
            is(dx, dy).filter(|_| open).map(|k| (k, (dx, dy, far)))
        })
    }

    /// How far every cell of the body of `from` lies from the nearest of them by water; `u32::MAX` elsewhere. And the cells, near
    /// ones first.
    fn far_from(&self, from: &[usize]) -> (Vec<u32>, Vec<usize>) {
        let mut far = vec![u32::MAX; self.body.len()];
        let mut order = Vec::new();
        let mut open: BinaryHeap<_> = from.iter().map(|&i| Reverse((0, i))).collect();
        for &i in from {
            far[i] = 0;
        }
        while let Some(Reverse((d, i))) = open.pop() {
            if d > far[i] {
                continue;
            }
            order.push(i);
            for (k, (_, _, step)) in self.next(i) {
                if d + step < far[k] {
                    far[k] = d + step;
                    open.push(Reverse((d + step, k)));
                }
            }
        }
        (far, order)
    }

    /// The current of every cell: a unit vector, or nothing on a pond and on land.
    fn currents(&self) -> Vec<[f32; 2]> {
        let mut out = vec![[0.0f32; 2]; self.body.len()];
        let mut done = vec![false; self.body.len()];
        for first in 0..self.body.len() {
            if !self.body[first] || done[first] {
                continue;
            }
            let (_, cells) = self.far_from(&[first]);
            for &i in &cells {
                done[i] = true;
            }
            let on_edge = |i: usize| {
                let (x, y) = (i as i32 % self.w, i as i32 / self.w);
                x == 0 || y == 0 || x == self.w - 1 || y == self.h - 1
            };
            // The spring: of the cells on the edge of the map the one farthest from where the body was first met.
            let Some(&spring) = cells.iter().rev().find(|&&i| on_edge(i)) else {
                continue;
            };
            // It comes in over the width of a river, not at one cell of it.
            let (far, _) = self.far_from(&[spring]);
            let mouth: Vec<usize> = cells
                .iter()
                .copied()
                .filter(|&i| on_edge(i) && far[i] <= MOUTH_CELLS * 5)
                .collect();
            let (far, cells) = self.far_from(&mouth);
            // The way by water hugs the inside of every bend. Evened out between neighbours, with no water through the banks,
            // it becomes a slope whose direction follows the banks.
            let mut level: Vec<f32> = far.iter().map(|&v| v as f32).collect();
            for _ in 0..SWEEPS {
                for &i in cells.iter().filter(|&&i| far[i] > 0) {
                    let (mut sum, mut n) = (0.0, 0.0);
                    for (k, (dx, dy, _)) in self.next(i) {
                        if dx == 0 || dy == 0 {
                            sum += level[k];
                            n += 1.0;
                        }
                    }
                    if n > 0.0 {
                        level[i] = sum / n;
                    }
                }
            }
            for &i in &cells {
                let mut way = [0.0f32; 2];
                for (k, (dx, dy, step)) in self.next(i) {
                    let rise = (level[k] - level[i]) / step as f32;
                    way[0] += rise * dx as f32;
                    way[1] += rise * dy as f32;
                }
                out[i] = way;
            }
            // The steps of the banks show in the directions: smooth them over the cells round about, water only.
            for _ in 0..2 {
                let from = out.clone();
                for &i in &cells {
                    let (x, y) = (i as i32 % self.w, i as i32 / self.w);
                    let mut sum = [0.0f32; 2];
                    for (ox, oy) in (-2..=2).flat_map(|oy| (-2..=2).map(move |ox| (ox, oy))) {
                        if let Some(k) = self.at(x + ox, y + oy).filter(|&k| far[k] != u32::MAX) {
                            sum = [sum[0] + from[k][0], sum[1] + from[k][1]];
                        }
                    }
                    let long = sum[0].hypot(sum[1]).max(1e-6);
                    out[i] = sum.map(|v| v / long);
                }
            }
        }
        out
    }
}

/// Draw the map of the water: `water` is the type that is water, `joins` the types it runs on under. `None` when the map has
/// no water. `line` is its shore.
pub fn build(layer: &TerrainLayer, water: u8, joins: &[u8], line: &ShoreLine) -> Option<WaterMap> {
    if !layer.ids().contains(&water) {
        return None;
    }
    let (w, h) = (layer.width() as i32, layer.height() as i32);
    let grid = Grid {
        w,
        h,
        body: layer
            .ids()
            .iter()
            .map(|i| *i == water || joins.contains(i))
            .collect(),
    };
    let grid = &grid;
    let currents = grid.currents();
    let (width, height) = (w * CELL, h * CELL);
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for texel in rgba.chunks_exact_mut(4) {
        texel.copy_from_slice(&[0, 128, 128, 255]);
    }
    let mut wet = vec![false; (w * h) as usize];
    for cy in 0..h {
        for cx in 0..w {
            let touched = (-1..=1)
                .flat_map(|oy| (-1..=1).map(move |ox| (cx + ox, cy + oy)))
                .any(|(x, y)| grid.at(x, y).is_some_and(|i| grid.body[i]));
            wet[(cy * w + cx) as usize] = touched;
            if !touched {
                continue;
            }
            for t in 0..CELL * CELL {
                let (px, py) = (cx * CELL + t % CELL, cy * CELL + t / CELL);
                let p = [px as f32 + 0.5, py as f32 + 0.5];
                let shore = line.out_m[(py * width + px) as usize].clamp(-LAND_M, FAR_M);
                let way = blended(&currents, w, h, p);
                let at = ((py * width + px) * 4) as usize;
                let byte = |v: f32| (128.0 + 127.0 * v.clamp(-1.0, 1.0)).round() as u8;
                rgba[at] = ((shore + LAND_M) / (LAND_M + FAR_M) * 255.0).round() as u8;
                rgba[at + 1] = byte(way[0]);
                rgba[at + 2] = byte(way[1]);
            }
        }
    }
    Some(WaterMap {
        width: width as u32,
        height: height as u32,
        rgba,
        wet,
        cells: [w as u32, h as u32],
    })
}

/// The current at `p` between the middles of the four nearest cells; the cells of the edge go on past the map. Land has none,
/// so the water is slower along its banks.
fn blended(currents: &[[f32; 2]], w: i32, h: i32, p: [f32; 2]) -> [f32; 2] {
    let q = p.map(|v| v / CELL as f32 - 0.5);
    let base = q.map(f32::floor);
    let f = [q[0] - base[0], q[1] - base[1]];
    let mut sum = [0.0; 2];
    for (ox, oy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let k =
            (if ox == 0 { 1.0 - f[0] } else { f[0] }) * (if oy == 0 { 1.0 - f[1] } else { f[1] });
        let x = (base[0] as i32 + ox).clamp(0, w - 1);
        let y = (base[1] as i32 + oy).clamp(0, h - 1);
        let c = currents[(y * w + x) as usize];
        sum = [sum[0] + k * c[0], sum[1] + k * c[1]];
    }
    sum
}
