//! The water lies lower than the land (WP11.19c, `docs/rules/water_look.md`): the height of the bed and of the surface of the water over
//! it, one number per vertex of the ground, made once per map. Presentation only; the heights of the map itself do not change.
//!
//! The mesh of the ground, the ground the camera and the cursor work against ([`crate::TerrainGround`]), the water and the grass read
//! this one table. The water comes to lie `drop_m` under the land it borders on. The bank falls from the height of the land to the
//! water at the one line of the shore ([`ShoreLine`]), where `water.wgsl` draws its edge too.
//!
//! A bridge keeps the height of the land: the bed runs on under it and its deck is a flat piece of its own, so the land it ends at stays
//! level too.

use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;

use crate::water::WaterLook;
use crate::water_map::ShoreLine;

/// Metres of one gameplay cell.
const CELL: usize = sf_math::render_bridge::METRES_PER_CELL as usize;

/// What a cell is to the water.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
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
    line: ShoreLine,
    /// The numbers it was made with.
    made_with: (crate::water::Bed, crate::water::Line),
}

fn smoothstep(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far the bed lies under the land at a point `out_m` out from the edge of the water.
fn dip(look: &crate::water::Bed, out_m: f32) -> f32 {
    look.drop_m * smoothstep(-look.bank_m, 0.0, out_m)
        + look.deep_m * smoothstep(0.0, look.shelf_m, out_m)
}

impl WaterBed {
    /// The bed of the water of `map`; `None` when the map has none or `look` lets it lie at the height of the land.
    pub fn new(map: &Map, types: &TerrainTypes, look: &WaterLook) -> Option<WaterBed> {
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
        let line = ShoreLine::new(layer, water, &joins, &look.line);
        let mut bed = Vec::with_capacity(level.len());
        let mut top = Vec::with_capacity(level.len());
        for z in 0..=depth {
            for x in 0..=width {
                let land = map.vertex_height(x as i64, z as i64);
                let under = match level[z * row + x] {
                    true => 0.0,
                    false => dip(&look.bed, line.at(x as f32, z as f32)),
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
            line,
            made_with: (look.bed, look.line),
        })
    }

    /// Whether this is a bed for a map of the size of `map` with the numbers of `look`. Which map it is only the caller knows.
    pub(crate) fn is_of(&self, map: &Map, look: &WaterLook) -> bool {
        (self.width, self.depth) == (map.width() as usize, map.height() as usize)
            && self.made_with == (look.bed, look.line)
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

    /// The line of the shore.
    pub fn line(&self) -> &ShoreLine {
        &self.line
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
