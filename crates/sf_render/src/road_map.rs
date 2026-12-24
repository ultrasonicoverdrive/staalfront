//! Where the roads run (WP11.18c3): the wheel bands, the damp middle and the edge of a road follow the road, not the
//! cells it is stored in. Made once per map from its terrain layer; presentation only.
//!
//! The line of a road is the middle of its cells seen through a soft window, so a staircase of cells becomes a slanting
//! road and a corner becomes a bend. A road as wide as several lanes gets several.

use sf_data::terrain::TerrainLayer;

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
/// What the channels hold: the edge from -2 to 2 m, the distance to the middle of the lane from 0 to 4 m.
pub const EDGE_M: f32 = 2.0;
pub const LANE_M: f32 = 4.0;

/// One RGBA8 texel per metre: R how far inside the edge, G how far from the middle of the lane, B and A the direction
/// (x, z) in which that distance grows.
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
        self.on(
            (p[0] / CELL).floor() as i32,
            (p[1] / CELL).floor() as i32,
        )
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

/// Draw the map of the roads: `road` is the type drawn as a road, `joins` the types its line runs on over (a bridge),
/// `lane_m` about how wide one lane is. `None` when the map has no road.
pub fn build(layer: &TerrainLayer, road: u8, joins: &[u8], lane_m: f32) -> Option<RoadMap> {
    if !layer.ids().contains(&road) {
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
        }
    }
    // The width jumps where a staircase steps: smooth it along the road.
    for _ in 0..2 {
        let from = wide.clone();
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let i = (y * width as i32 + x) as usize;
                if across[i].is_none() {
                    continue;
                }
                let (mut sum, mut n) = (0.0, 0.0);
                for oy in -3..=3 {
                    for ox in -3..=3 {
                        let (px, py) = (x + ox, y + oy);
                        if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                            continue;
                        }
                        let v = from[(py * width as i32 + px) as usize];
                        if v > 0.0 {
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
        let edge = (half - off.abs()).clamp(cell - IN_M, cell + OUT_M);
        // Lanes side by side fill the width.
        let lanes = (wide[i] / lane_m).round().max(1.0);
        let pitch = wide[i] / lanes;
        let from_mid = (off + half).rem_euclid(pitch) - pitch / 2.0;
        let way = if from_mid < 0.0 { -1.0 } else { 1.0 };
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        rgba[i * 4..i * 4 + 4].copy_from_slice(&[
            byte(edge / (2.0 * EDGE_M) + 0.5),
            byte(from_mid.abs() / LANE_M),
            byte(n[0] * way * 0.5 + 0.5),
            byte(n[1] * way * 0.5 + 0.5),
        ]);
    }
    Some(RoadMap {
        width,
        height,
        rgba,
    })
}
