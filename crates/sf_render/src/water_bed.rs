//! The water lies lower than the land (WP11.19c, `docs/rules/water_look.md`): the height of the bed and of the surface of the water over
//! it, one number per vertex of the ground, made once per map. Presentation only; the heights of the map itself do not change.
//!
//! The mesh of the ground, the ground the camera and the cursor work against ([`crate::TerrainGround`]), the water and the grass read
//! this one table. The water comes to lie `drop_m` under the land it borders on. The bank falls from the height of the land to the
//! water where `water.wgsl` draws its edge ([`edge_m`] is that edge), so what is painted along the shore stays on it.
//!
//! A bridge keeps the height of the land: the bed runs on under it and its deck is a flat piece of its own, so the land it ends at stays
//! level too.

use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;

use crate::terrain_look::TerrainLooks;
use crate::water::WaterLook;
use crate::wear::value_noise;

/// Metres of one gameplay cell.
const CELL: usize = sf_math::render_bridge::METRES_PER_CELL as usize;

/// What the edge of the water depends on: `edge` of `terrain_look.ron`, as `water.wgsl` gets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shore {
    /// Half the blend between two cells and how far the border wanders, in cells.
    pub ramp: f32,
    pub wobble: f32,
    /// How far noise tears the border, metres.
    pub ragged_m: f32,
}

/// What a cell is to the water.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Land,
    Water,
    Deck,
}

/// The heights of the bed, of the water over it and which cells are a deck.
#[derive(Clone, Debug)]
pub struct WaterBed {
    /// Size in metres.
    width: usize,
    depth: usize,
    /// `(width + 1) * (depth + 1)` heights, row by row: the bed, and what one sees or stands on: the water, or the bank out of it.
    bed: Vec<f32>,
    top: Vec<f32>,
    /// The vertices of the land at the end of a bridge, which keep their height.
    level: Vec<bool>,
    /// Per gameplay cell.
    deck: Vec<bool>,
}

fn smoothstep(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where the water of `water.wgsl` ends: how far out over the water from its drawn edge the point `p` (metres) lies, negative on
/// the land, seen from near by; it is only worth anything within about 2 m of the shore. `kind` tells what a cell is. The same
/// steps as `shore_line` and `fs_main` there; a test draws both.
pub fn edge_m(p: [f32; 2], shore: Shore, kind: impl Fn(i32, i32) -> Kind) -> f32 {
    let cell = CELL as f32;
    let q = p.map(|v| v / cell - 0.5);
    let base = q.map(|v| v.floor() as i32);
    let b = [q[0] - base[0] as f32, q[1] - base[1] as f32];
    let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| kind(base[0] + x, base[1] + y));
    if !four.contains(&Kind::Land) {
        return FAR_OUT;
    }
    if !four.contains(&Kind::Water) {
        return -FAR_OUT;
    }
    let n = [
        value_noise(p[0] * 0.9, p[1] * 0.9),
        value_noise(p[0] * 0.9 + 31.7, p[1] * 0.9 + 17.3),
    ];
    let r = shore.ramp.clamp(0.001, 0.5);
    let w: [f32; 2] = std::array::from_fn(|i| {
        let window = 4.0 * b[i] * (1.0 - b[i]);
        let f = (b[i] + (n[i] - 0.5) * 2.0 * shore.wobble * window).clamp(0.0, 1.0);
        smoothstep(0.5 - r, 0.5 + r, f)
    });
    let shares = |w: [f32; 2]| {
        [
            (1.0 - w[0]) * (1.0 - w[1]),
            w[0] * (1.0 - w[1]),
            (1.0 - w[0]) * w[1],
            w[0] * w[1],
        ]
    };
    let mut w4 = shares(w);
    if four.contains(&Kind::Deck) {
        // `without_deck`: the shares of the deck go to the rest.
        let own = four[usize::from(b[0] >= 0.5) + 2 * usize::from(b[1] >= 0.5)];
        let wide = shares(b);
        for i in 0..4 {
            let gone = four[i] == Kind::Deck || (four[i] == Kind::Water && own == Kind::Deck);
            w4[i] = if gone { 0.0 } else { w4[i] + 1e-3 * wide[i] };
        }
        let sum = w4.iter().sum::<f32>().max(1e-7);
        w4 = w4.map(|v| v / sum);
    }
    let liquid: f32 = (0..4)
        .filter(|&i| four[i] == Kind::Water)
        .map(|i| w4[i])
        .sum();
    let along = 0.5 - ((1.0 - 2.0 * liquid).clamp(-1.0, 1.0).asin() / 3.0).sin();
    let askew = [p[0] * 0.848 + p[1] * 0.530, p[1] * 0.848 - p[0] * 0.530];
    let tear = 0.65 * value_noise(askew[0] * 0.9 + 3.0, askew[1] * 0.9 + 61.0)
        + 0.35 * value_noise(askew[0] * 3.1, askew[1] * 3.1)
        - 0.5;
    let reach = (shore.ramp * cell).max(0.01);
    let line = (along * 2.0 - 1.0) * reach;
    let room = 1.0 - (line / reach) * (line / reach);
    let line = line + 2.0 * shore.ragged_m * tear * room;
    let line_of_terrain = line;
    // How far a cell of land or water lies from the deck beside it.
    let from_deck = {
        let (i, j) = (usize::from(b[0] >= 0.5), usize::from(b[1] >= 0.5));
        let d = b.map(|v| (v - 0.5).abs() * cell);
        let deck = |i: usize, j: usize| four[i + 2 * j] == Kind::Deck;
        let far = |is: bool, m: f32| if is { m } else { FAR_OUT };
        if deck(i, j) {
            FAR_OUT
        } else {
            far(deck(1 - i, j), d[0])
                .min(far(deck(i, 1 - j), d[1]))
                .min(far(deck(1 - i, 1 - j), d[0].hypot(d[1])))
        }
    };
    let skew = [p[0] * 0.64 - p[1] * 0.77, p[0] * 0.77 + p[1] * 0.64];
    let warp = value_noise(skew[0] * 0.23 + 11.0, skew[1] * 0.23 + 47.0);
    let wander = 0.65
        * (value_noise(skew[0] * 0.29 + 3.0 * warp, skew[1] * 0.29 + 3.0 * warp) - 0.5)
        + 0.35 * (value_noise(skew[0] * 1.3 + 5.0 * warp, skew[1] * 1.3 + 5.0 * warp) - 0.5);
    let free =
        smoothstep(-reach, -0.6 * reach, line_of_terrain) * smoothstep(0.0, 0.5 * cell, from_deck);
    line + (0.6 + 1.1 * wander) * free * (1.0 - smoothstep(1.0, 3.0, line))
}

/// What [`edge_m`] says where there is no shore within reach.
const FAR_OUT: f32 = 12.0;

/// How far the bed lies under the land at a point `out_m` out from the edge of the water.
fn dip(look: &crate::water::Bed, out_m: f32) -> f32 {
    look.drop_m * smoothstep(-look.bank_m, 0.0, out_m)
        + look.deep_m * smoothstep(0.0, look.shelf_m, out_m)
}

impl WaterBed {
    /// The bed of the water of `map`; `None` when the map has none or `look` lets it lie at the height of the land.
    pub fn new(
        map: &Map,
        types: &TerrainTypes,
        looks: &TerrainLooks,
        look: &WaterLook,
    ) -> Option<WaterBed> {
        let layer = map.terrain().filter(|_| look.bed.drop_m > 0.0)?;
        let water = types.id_of(&look.terrain)?;
        if !layer.ids().contains(&water) {
            return None;
        }
        let joins: Vec<u8> = look.joins.iter().filter_map(|n| types.id_of(n)).collect();
        let (w, h) = (layer.width() as i32, layer.height() as i32);
        let kinds: Vec<Kind> = layer
            .ids()
            .iter()
            .map(|&id| match id {
                _ if id == water => Kind::Water,
                _ if joins.contains(&id) => Kind::Deck,
                _ => Kind::Land,
            })
            .collect();
        // As the shader: a cell beyond the edge of the map is the nearest one on it.
        let kind = |x: i32, y: i32| kinds[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
        let (width, depth) = (map.width() as usize, map.height() as usize);
        let row = width + 1;
        // The land a bridge ends at.
        let mut level = vec![false; row * (depth + 1)];
        for (cx, cy) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
            let ends = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(dx, dy)| kind(cx + dx, cy + dy) == Kind::Deck);
            if kind(cx, cy) == Kind::Land && ends {
                let (x0, z0) = (cx as usize * CELL, cy as usize * CELL);
                for z in z0..=(z0 + CELL).min(depth) {
                    level[z * row + x0..=z * row + (x0 + CELL).min(width)].fill(true);
                }
            }
        }
        let shore = looks.shore();
        let mut bed = Vec::with_capacity(level.len());
        let mut top = Vec::with_capacity(level.len());
        for z in 0..=depth {
            for x in 0..=width {
                let land = map.vertex_height(x as i64, z as i64);
                let under = match level[z * row + x] {
                    true => 0.0,
                    false => dip(&look.bed, edge_m([x as f32, z as f32], shore, kind)),
                };
                bed.push(land - under);
                top.push(land - under.min(look.bed.drop_m));
            }
        }
        Some(WaterBed {
            width,
            depth,
            bed,
            top,
            level,
            deck: kinds.iter().map(|&k| k == Kind::Deck).collect(),
        })
    }

    fn at(&self, x: i64, z: i64) -> usize {
        let x = x.clamp(0, self.width as i64) as usize;
        z.clamp(0, self.depth as i64) as usize * (self.width + 1) + x
    }

    /// The height of the bed at a vertex.
    pub fn bed_height(&self, x: i64, z: i64) -> f32 {
        self.bed[self.at(x, z)]
    }

    /// The height of what one sees or stands on at a vertex: the water, or the bank out of it. The deck of a bridge is apart.
    pub fn top_height(&self, x: i64, z: i64) -> f32 {
        self.top[self.at(x, z)]
    }

    /// Whether the vertex belongs to the land at the end of a bridge, which keeps its height.
    pub(crate) fn is_level(&self, x: i64, z: i64) -> bool {
        self.level[self.at(x, z)]
    }

    /// Whether the square metre whose corner of least x and z is `(x, z)` is a deck.
    pub fn is_deck(&self, x: usize, z: usize) -> bool {
        self.deck[z / CELL * (self.width / CELL) + x / CELL]
    }

    /// The lowest point of the bed.
    pub fn lowest(&self) -> f32 {
        self.bed.iter().copied().fold(f32::MAX, f32::min)
    }

    /// The heights one sees or stands on, row by row.
    pub(crate) fn tops(&self) -> &[f32] {
        &self.top
    }
}

#[cfg(test)]
mod tests;
