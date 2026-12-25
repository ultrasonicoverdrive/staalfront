//! Where the water is and which way it runs (WP11.19a): made once per map from its terrain layer, read by `water.wgsl`.
//! Presentation only.
//!
//! A body of water that reaches the edge of the map is a river or a sea: it has a current, away from the end that lies
//! farthest along it, round islands and through bends. A body that does not is a pond and has none. Types the water runs on under
//! (a bridge) belong to the body, so the current goes through and their edge is no shore.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use sf_data::terrain::TerrainLayer;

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
/// no water.
pub fn build(layer: &TerrainLayer, water: u8, joins: &[u8]) -> Option<WaterMap> {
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
    let reach = FAR_M as i32 / CELL;
    let mut others = Vec::new();
    for cy in 0..h {
        for cx in 0..w {
            let here = grid.body[(cy * w + cx) as usize];
            let beside = |r: i32, what: bool| {
                (-r..=r)
                    .flat_map(move |oy| (-r..=r).map(move |ox| (cx + ox, cy + oy)))
                    .filter_map(move |(x, y)| grid.at(x, y).map(|i| (x, y, i)))
                    .filter(move |&(_, _, i)| grid.body[i] == what)
            };
            let touched = beside(1, true).next().is_some();
            wet[(cy * w + cx) as usize] = touched;
            if !touched {
                continue;
            }
            // The cells of the other kind that may hold the nearest shore.
            others.clear();
            others.extend(beside(if here { reach } else { 1 }, !here).map(|(x, y, _)| (x, y)));
            for t in 0..CELL * CELL {
                let (px, py) = (cx * CELL + t % CELL, cy * CELL + t / CELL);
                let p = [px as f32 + 0.5, py as f32 + 0.5];
                let gap = |v: f32, c: i32| {
                    let low = (c * CELL) as f32;
                    (low - v).max(v - low - CELL as f32).max(0.0)
                };
                let near = others
                    .iter()
                    .map(|&(x, y)| gap(p[0], x).hypot(gap(p[1], y)))
                    .fold(FAR_M, f32::min);
                let shore = if here { near } else { -near.min(LAND_M) };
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
