//! Where the roads run (WP11.18c3): the wheel bands, the damp middle and the edge of a road follow the road, not the
//! cells it is stored in. Made once per map from its terrain layer; presentation only.
//!
//! The line of a road is the middle of its cells seen through a soft window, so a staircase of cells becomes a slanting
//! road and a corner becomes a bend. A road as wide as several lanes gets several. Where a road has no one direction (a
//! crossing, a junction, a square yard) it has no bands and no damp strip: nothing there says which way they would run.

use sf_data::terrain::TerrainLayer;

use crate::terrain_look::Lanes;
use crate::wear::value_noise;

#[cfg(test)]
mod tests;

/// Metres of one gameplay cell.
const CELL: f32 = sf_math::render_bridge::METRES_PER_CELL;
/// The windows, standard deviations in metres: a wide one for the direction (a short wide road must still know which
/// way it runs), a narrow one for the middle.
const DIRECTION_M: f32 = 9.0;
const MIDDLE_M: f32 = 4.5;
/// Steps towards the middle: the window slides sideways until it stands still.
const STEPS: u32 = 8;
/// How far the edge may lie outside and inside the outline of the cells, metres: the road the game knows stays the road
/// the player sees.
const OUT_M: f32 = 1.3;
const IN_M: f32 = 1.0;
/// The texels round a cell that are worked out, metres: the shader blends over half a cell.
const RIM_M: i32 = 3;
/// How much longer than wide the road round a place is (0 = as wide as long, 1 = a line). Under the first number it has no
/// direction. Under the second, where a bend and a junction are alike, it has none if it is this far across: that looks
/// down the arm of a junction, or over a yard.
const NO_WAY: f32 = 0.2;
const ONE_WAY: f32 = 0.6;
const ACROSS_M: f32 = 15.0;
/// How far round such a place the bands fade out, metres.
const CROSSING_M: i32 = 3;
/// What the channels hold: the edge from -2 to 2 m, the distance to the middle of the lane from 0 to 4 m, and the length
/// of the way it grows where the bands are worn away. The same names in `terrain.wgsl` (a test compares).
pub const EDGE_M: f32 = 2.0;
pub const LANE_M: f32 = 4.0;
pub const LANE_WORN: f32 = 0.3;

/// One RGBA8 texel per metre: R how far inside the edge, G how far from the middle of the lane, B and A the direction
/// (x, z) in which that distance grows. The length of that direction says how much of the wheel bands is left, from 1 down
/// to [`LANE_WORN`]; it is 0 where the road has no one direction, and the distance is then [`LANE_M`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoadMap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

struct Cells<'a> {
    layer: &'a TerrainLayer,
    line: &'a [u8],
}

impl Cells<'_> {
    /// Whether the line of the road runs over the cell; the cells of the rim go on past the map.
    fn on(&self, x: i32, y: i32) -> bool {
        let (w, h) = (self.layer.width() as i32, self.layer.height() as i32);
        self.layer
            .get(x.clamp(0, w - 1) as u32, y.clamp(0, h - 1) as u32)
            .is_some_and(|id| self.line.contains(&id))
    }

    fn at(&self, p: [f32; 2]) -> bool {
        self.on((p[0] / CELL).floor() as i32, (p[1] / CELL).floor() as i32)
    }

    /// Weight, mean and spread of the cells of the line seen from `p` through a window of `sigma` metres.
    fn window(&self, p: [f32; 2], sigma: f32) -> Option<([f32; 2], [f32; 3])> {
        let reach = (2.5 * sigma / CELL).ceil() as i32;
        let (cx, cy) = ((p[0] / CELL).floor() as i32, (p[1] / CELL).floor() as i32);
        let (mut w, mut m, mut s) = (0.0f32, [0.0f32; 2], [0.0f32; 3]);
        for y in cy - reach..=cy + reach {
            for x in cx - reach..=cx + reach {
                if !self.on(x, y) {
                    continue;
                }
                let d = [
                    (x as f32 + 0.5) * CELL - p[0],
                    (y as f32 + 0.5) * CELL - p[1],
                ];
                let k = (-(d[0] * d[0] + d[1] * d[1]) / (2.0 * sigma * sigma)).exp();
                w += k;
                m = [m[0] + k * d[0], m[1] + k * d[1]];
                s = [
                    s[0] + k * d[0] * d[0],
                    s[1] + k * d[0] * d[1],
                    s[2] + k * d[1] * d[1],
                ];
            }
        }
        (w > 1e-6).then(|| {
            let m = m.map(|v| v / w);
            let s = [
                s[0] / w - m[0] * m[0],
                s[1] / w - m[0] * m[1],
                s[2] / w - m[1] * m[1],
            ];
            (m, s)
        })
    }

    /// How far `p` lies inside the outline of the cells of the line, metres; outside it is negative. Up to a cell.
    fn inside(&self, p: [f32; 2]) -> f32 {
        let here = self.at(p);
        let (cx, cy) = ((p[0] / CELL).floor() as i32, (p[1] / CELL).floor() as i32);
        let mut near = CELL;
        for y in cy - 1..=cy + 1 {
            for x in cx - 1..=cx + 1 {
                if self.on(x, y) != here {
                    let gap = |v: f32, c: i32| {
                        let lo = c as f32 * CELL;
                        (lo - v).max(v - lo - CELL).max(0.0)
                    };
                    near = near.min(gap(p[0], x).hypot(gap(p[1], y)));
                }
            }
        }
        if here { near } else { -near }
    }
}

/// Which way the bridges of type `id` run: for every cell of the layer whether its bridge runs along x, `None` where there is
/// none. Cells that touch are one bridge and get one answer: it runs from where its line goes on (`joined`), so across it lie
/// more sides that border on something else.
pub fn decks(layer: &TerrainLayer, id: u8, joined: &[u8]) -> Vec<Option<bool>> {
    let (w, h) = (layer.width() as i32, layer.height() as i32);
    let mut along = vec![None; (w * h) as usize];
    let at = |x: i32, y: i32| {
        (x >= 0 && y >= 0)
            .then(|| layer.get(x as u32, y as u32))
            .flatten()
    };
    for first in 0..w * h {
        if along[first as usize].is_some() || at(first % w, first / w) != Some(id) {
            continue;
        }
        along[first as usize] = Some(true);
        let mut cells = vec![first];
        // Sides towards x and towards y that border on something else.
        let mut off = [0u32; 2];
        let mut next = 0;
        while let Some(&c) = cells.get(next) {
            next += 1;
            let (x, y) = (c % w, c / w);
            for (axis, dx, dy) in [(0, -1, 0), (0, 1, 0), (1, 0, -1), (1, 0, 1)] {
                let there = at(x + dx, y + dy);
                if there == Some(id) {
                    let n = (y + dy) * w + x + dx;
                    if along[n as usize].is_none() {
                        along[n as usize] = Some(true);
                        cells.push(n);
                    }
                } else if !there.is_some_and(|t| joined.contains(&t)) {
                    off[axis] += 1;
                }
            }
        }
        let along_x = off[1] >= off[0];
        for c in cells {
            along[c as usize] = Some(along_x);
        }
    }
    along
}

/// The lanes over the bridges of type `id`: they lie exactly along it and fill its width, whatever the road before it does.
fn deck_lanes(layer: &TerrainLayer, id: u8, road: u8, lanes: &Lanes, rgba: &mut [u8]) {
    let along = decks(layer, id, &[road]);
    let (w, h) = (layer.width() as i32, layer.height() as i32);
    let is = |x: i32, y: i32| {
        (0..w).contains(&x) && (0..h).contains(&y) && along[(y * w + x) as usize].is_some()
    };
    let cell = CELL as i32;
    for (i, along_x) in along.iter().enumerate() {
        let Some(along_x) = *along_x else { continue };
        let (cx, cy) = (i as i32 % w, i as i32 / w);
        let (sx, sy) = if along_x { (0, 1) } else { (1, 0) };
        // The cells of the bridge beside this one, on one side.
        let beside = |way: i32| {
            (0..w.max(h))
                .take_while(|k| is(cx + sx * (k + 1) * way, cy + sy * (k + 1) * way))
                .count() as f32
        };
        let (before, after) = (beside(-1), beside(1));
        let wide = (before + 1.0 + after) * CELL;
        for t in 0..cell * cell {
            let (tx, ty) = (t % cell, t / cell);
            let in_cell = (if along_x { ty } else { tx }) as f32 + 0.5;
            let off = before * CELL + in_cell - wide / 2.0;
            let (x, y) = (cx * cell + tx, cy * cell + ty);
            let to = ((y * w * cell + x) * 4) as usize;
            rgba[to..to + 4].copy_from_slice(&texel(
                [x as f32 + 0.5, y as f32 + 0.5],
                [sx as f32, sy as f32],
                off,
                wide,
                1.0,
                wide / 2.0 - off.abs(),
                lanes,
            ));
        }
    }
}

/// One texel: at `p`, `off` metres along `n` from the middle of a road `wide` metres across. `there` is how much of its lanes
/// there is at all, `edge` how far the place lies inside its edge.
fn texel(
    p: [f32; 2],
    n: [f32; 2],
    off: f32,
    wide: f32,
    there: f32,
    edge: f32,
    lanes: &Lanes,
) -> [u8; 4] {
    // Lanes side by side fill the width.
    // A second lane only from one and three quarters of a lane: a road that swells a little stays one lane, so its bands
    // do not jump and close in square corners.
    let count = (wide / lanes.lane_m + 0.25).floor().max(1.0);
    let pitch = wide / count;
    let from_mid = (off + wide / 2.0).rem_euclid(pitch) - pitch / 2.0;
    let way = if from_mid < 0.0 { -1.0 } else { 1.0 };
    // The bands wander a little and are worn away here and there.
    let wander = value_noise(p[0] * 0.31 + 3.0, p[1] * 0.31 + 47.0) - 0.5;
    let gone = (value_noise(p[0] * 0.23 + 71.0, p[1] * 0.23 + 9.0) - 0.45) / 0.4;
    let gone = gone.clamp(0.0, 1.0);
    let left = 1.0 - lanes.broken * gone * gone * (3.0 - 2.0 * gone);
    let lane = (from_mid.abs() + lanes.wobble_m * wander).max(0.0);
    // The distance is not faded with `there`: that bends the two bands together into a loop where they end. Their
    // strength (the length of the way) fades instead.
    let lane = if there > 0.0 {
        lane.min(LANE_M)
    } else {
        LANE_M
    };
    let length = way * there * (LANE_WORN + (1.0 - LANE_WORN) * left);
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [
        byte(edge / (2.0 * EDGE_M) + 0.5),
        byte(lane / LANE_M),
        byte(n[0] * length * 0.5 + 0.5),
        byte(n[1] * length * 0.5 + 0.5),
    ]
}

/// Draw the map of the roads: `road` is the type drawn as a road, `joins` the types its line runs on over (a bridge),
/// `lanes` about how wide one lane is, how far its bands wander and how much of them is gone in places. A bridge has its own
/// lanes ([`deck_lanes`]). `None` when the map has neither.
pub fn build(layer: &TerrainLayer, road: u8, joins: &[u8], lanes: &Lanes) -> Option<RoadMap> {
    if !layer.ids().iter().any(|i| *i == road || joins.contains(i)) {
        return None;
    }
    let mut line = vec![road];
    line.extend_from_slice(joins);
    let cells = Cells { layer, line: &line };
    let (width, height) = (layer.width() * CELL as u32, layer.height() * CELL as u32);
    let texels = (width * height) as usize;
    // Every texel in reach of a road: the way across, how far it lies from the middle, and how wide the road is.
    let mut across = vec![None::<([f32; 2], f32)>; texels];
    let mut wide = vec![0.0f32; texels];
    // Where the road has no one direction.
    let mut open = vec![false; texels];
    let near_road = |x: i32, y: i32| {
        let c = |v: i32| v.div_euclid(CELL as i32);
        (c(y - RIM_M)..=c(y + RIM_M)).any(|cy| {
            (c(x - RIM_M)..=c(x + RIM_M))
                .any(|cx| cx >= 0 && cy >= 0 && layer.get(cx as u32, cy as u32) == Some(road))
        })
    };
    for y in 0..height {
        for x in 0..width {
            if !near_road(x as i32, y as i32) {
                continue;
            }
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let Some((_, s)) = cells.window(p, DIRECTION_M) else {
                continue;
            };
            // The long axis of the spread is the way the road runs; across it stands `n`.
            let turn = 0.5 * (2.0 * s[1]).atan2(s[0] - s[2]);
            let long = (s[0] - s[2]).hypot(2.0 * s[1]) / (s[0] + s[2]).max(1e-3);
            let n = [-turn.sin(), turn.cos()];
            let mut mid = p;
            for _ in 0..STEPS {
                let Some((m, _)) = cells.window(mid, MIDDLE_M) else {
                    break;
                };
                let k = m[0] * n[0] + m[1] * n[1];
                mid = [mid[0] + n[0] * k, mid[1] + n[1] * k];
            }
            let off = (p[0] - mid[0]) * n[0] + (p[1] - mid[1]) * n[1];
            // Past the end of a road its width is measured at the end, not beside it.
            let along = [n[1], -n[0]];
            let foot = (0..=8)
                .flat_map(|i| [i as f32 * 0.5, i as f32 * -0.5])
                .map(|t| [mid[0] + along[0] * t, mid[1] + along[1] * t])
                .find(|&f| cells.at(f))
                .unwrap_or(mid);
            let run = |way: f32| {
                (1..64)
                    .map(|i| i as f32 * 0.5)
                    .find(|&t| !cells.at([foot[0] + n[0] * way * t, foot[1] + n[1] * way * t]))
                    .unwrap_or(32.0)
            };
            let i = (y * width + x) as usize;
            across[i] = Some((n, off));
            wide[i] = (run(1.0) + run(-1.0) - 0.5).max(CELL);
            open[i] = long < NO_WAY || long < ONE_WAY && wide[i] > ACROSS_M;
        }
    }
    // The width jumps where a staircase steps: smooth it along the road, without the places that have no width.
    for _ in 0..2 {
        let from = wide.clone();
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let i = (y * width as i32 + x) as usize;
                if across[i].is_none() || open[i] {
                    continue;
                }
                let (mut sum, mut n) = (0.0, 0.0);
                for oy in -3..=3 {
                    for ox in -3..=3 {
                        let (px, py) = (x + ox, y + oy);
                        if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                            continue;
                        }
                        let k = (py * width as i32 + px) as usize;
                        let v = from[k];
                        if v > 0.0 && !open[k] {
                            sum += v;
                            n += 1.0;
                        }
                    }
                }
                wide[i] = sum / n;
            }
        }
    }
    let mut rgba = vec![0u8; texels * 4];
    for (i, a) in across.iter().enumerate() {
        let Some((n, off)) = *a else { continue };
        let p = [
            (i as u32 % width) as f32 + 0.5,
            (i as u32 / width) as f32 + 0.5,
        ];
        let half = wide[i] / 2.0;
        let cell = cells.inside(p);
        // How much of them there is at all, by the distance to the nearest place without a direction.
        let (x, y) = (i as i32 % width as i32, i as i32 / width as i32);
        let near_open = (-CROSSING_M..=CROSSING_M)
            .flat_map(|oy| (-CROSSING_M..=CROSSING_M).map(move |ox| (ox, oy)))
            .filter(|&(ox, oy)| {
                let (px, py) = (x + ox, y + oy);
                (0..width as i32).contains(&px)
                    && (0..height as i32).contains(&py)
                    && open[(py * width as i32 + px) as usize]
            })
            .map(|(ox, oy)| (ox as f32).hypot(oy as f32))
            .fold(f32::MAX, f32::min);
        let there = ((near_open - 1.0) / CROSSING_M as f32).clamp(0.0, 1.0);
        // Without a direction there is no line to keep to: the edge is that of the cells.
        let line = (half - off.abs()).clamp(cell - IN_M, cell + OUT_M);
        let edge = cell + (line - cell) * there;
        rgba[i * 4..i * 4 + 4].copy_from_slice(&texel(p, n, off, wide[i], there, edge, lanes));
    }
    for &id in joins {
        deck_lanes(layer, id, road, lanes, &mut rgba);
    }
    Some(RoadMap {
        width,
        height,
        rgba,
    })
}
