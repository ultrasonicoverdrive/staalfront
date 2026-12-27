//! Where the parts of the wooden bridge stand (WP11.19c, `docs/rules/bridge_kit.md`): worked out from the terrain layer of a map alone, for a
//! bridge of any width, length and shape. Presentation only.
//!
//! * Along every edge of a bridge cell with water beside it stands a section, one of four looks by a hash of the cell and the edge.
//! * Where such a row ends at anything but the next section, a post closes it; where it goes round a corner of the bridge, the piece
//!   for that corner.
//! * Every second section of a row lies on a float, counted from its western or northern end, so both sides of a bridge have
//!   theirs in the same places.
//! * At every edge with land beside it lies a cheek.
//! * A dry ditch (`ditches` of a props file) beside a bridge counts as the drop, like water, but no float lies in it. The deck of
//!   such a bridge is level with the higher ground round it ([`level_over_ditches`]), in the picture only.
//!
//! Beyond the edge of the map there is nothing, neither water nor land.

use sf_data::map::Map;
use sf_data::props::Patch;
use sf_data::terrain::{TerrainLayer, TerrainTypes};

use crate::terrain_look::TerrainLooks;
use crate::water::WaterLook;

/// The parts of the kit, in the order of [`PARTS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Side,
    SideGap,
    SidePatched,
    SideSlack,
    End,
    CornerOuter,
    CornerInner,
    Float,
    Cheek,
}

/// Every part and its model under `assets/`.
pub const PARTS: [(Part, &str); 9] = [
    (Part::Side, "set_v6/neutral_bridge_side.glb"),
    (Part::SideGap, "set_v6/neutral_bridge_side_gap.glb"),
    (Part::SidePatched, "set_v6/neutral_bridge_side_patched.glb"),
    (Part::SideSlack, "set_v6/neutral_bridge_side_slack.glb"),
    (Part::End, "set_v6/neutral_bridge_side_end.glb"),
    (
        Part::CornerOuter,
        "set_v6/neutral_bridge_side_corner_outer.glb",
    ),
    (
        Part::CornerInner,
        "set_v6/neutral_bridge_side_corner_inner.glb",
    ),
    (Part::Float, "set_v6/neutral_bridge_float_end.glb"),
    (Part::Cheek, "set_v6/neutral_bridge_ramp_cheek.glb"),
];

/// One part of a bridge on the map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub part: Part,
    /// The cell of the bridge it belongs to.
    pub cell: (u32, u32),
    /// Its origin in half cells (x east, z south).
    pub at: (u32, u32),
    /// Which way its outer side points, 1/256 turns: 0 south, 64 west, 128 north, 192 east.
    pub facing: u8,
    /// Metres it is raised over the deck, so that two kerbs that cross do not lie in one plane; below 0 it is sunk (a cheek).
    pub raised_m: f32,
}

/// The part of a float that shows beside the bridge: half its width, and how far it reaches from the edge of the cell, metres.
const FLOAT_M: [f32; 2] = [0.9, 2.5];

impl Placed {
    /// The cell whose fog the part shares: a cheek lies on the land before the bridge, everything else belongs to the bridge.
    pub fn seen_with(&self) -> (u32, u32) {
        let side = SIDES.iter().find(|s| s.2 == self.facing);
        let (x, y) = side
            .filter(|_| self.part == Part::Cheek)
            .map_or((0, 0), |s| s.0);
        (
            self.cell.0.wrapping_add_signed(x),
            self.cell.1.wrapping_add_signed(y),
        )
    }

    /// The rectangle of the ground a float covers, from least to greatest x and z in metres; `None` for the other parts.
    pub fn hull(&self) -> Option<[[f32; 2]; 2]> {
        let (out, along, _) = SIDES.iter().find(|s| s.2 == self.facing)?;
        let at = [self.at.0, self.at.1]
            .map(|v| v as f32 * sf_math::render_bridge::METRES_PER_CELL * 0.5);
        let [half, reach] = FLOAT_M;
        let (out, along) = ([out.0, out.1], [along.0, along.1]);
        let corner = |side: f32, far: f32| -> [f32; 2] {
            std::array::from_fn(|k| at[k] + along[k] as f32 * side * half + out[k] as f32 * far)
        };
        let (a, b) = (corner(-1.0, 0.0), corner(1.0, reach));
        let pick = |f: fn(f32, f32) -> f32| [f(a[0], b[0]), f(a[1], b[1])];
        (self.part == Part::Float).then(|| [pick(f32::min), pick(f32::max)])
    }
}

type Way = (i32, i32);
/// The four sides of a cell: the way out over the edge, and the way along it the part's own x points.
const SIDES: [(Way, Way, u8); 4] = [
    ((0, 1), (1, 0), 0),
    ((-1, 0), (0, 1), 64),
    ((0, -1), (-1, 0), 128),
    ((1, 0), (0, -1), 192),
];

/// How far the upper of two crossing kerbs is raised, metres.
const CROSSING_M: f32 = 0.005;

/// How many of 16 sections are of each look: plain, a gap, patched, a slack rope.
const LOOKS: [(Part, u32); 4] = [
    (Part::Side, 6),
    (Part::SideGap, 3),
    (Part::SidePatched, 4),
    (Part::SideSlack, 3),
];

fn look_of(cell: (i32, i32), facing: u8) -> Part {
    let mut n = crate::terrain::hash(
        0x1119_c001 ^ u32::from(facing),
        cell.0 as u32,
        cell.1 as u32,
    ) >> 9
        & 15;
    for (part, share) in LOOKS {
        if n < share {
            return part;
        }
        n -= share;
    }
    Part::Side
}

/// How deep a cheek lies in the mud that the ground draws round it, metres: each its own, so that a row of them does not repeat.
fn sunk_m(cell: (i32, i32), facing: u8) -> f32 {
    let n = crate::terrain::hash(
        0x1119_c002 ^ u32::from(facing),
        cell.0 as u32,
        cell.1 as u32,
    ) >> 9
        & 3;
    [0.0, 0.010, 0.018, 0.026][n as usize]
}

/// Every part of the bridges of `map`: the one answer for the models that stand there and for the foam the water has round their floats. The
/// type of a bridge is that of the planks (`deck.terrain`), which the load check holds to the type the water runs on under. `ditches` are the
/// dry drops of the map.
pub fn on(
    map: &Map,
    types: &TerrainTypes,
    looks: &TerrainLooks,
    water: &WaterLook,
    ditches: &[Patch],
) -> Vec<Placed> {
    let ids = looks
        .deck()
        .and_then(|deck| Some((types.id_of(&deck.terrain)?, types.id_of(&water.terrain)?)));
    match (map.terrain(), ids) {
        (Some(layer), Some((deck, water))) => parts_over(layer, deck, water, ditches),
        _ => Vec::new(),
    }
}

/// The map of the picture: under every bridge that stands over a dry ditch the ground is level with the highest ground on or right round
/// that bridge, so the deck crosses the ditch instead of dipping into it. Other bridges and maps stay as they are.
pub fn level_over_ditches(map: &Map, deck: u8, ditches: &[Patch]) -> Option<Map> {
    let layer = map.terrain()?;
    let (w, h) = (layer.width() as i32, layer.height() as i32);
    let is_deck = |x: i32, y: i32| {
        (0..w).contains(&x) && (0..h).contains(&y) && layer.get(x as u32, y as u32) == Some(deck)
    };
    let dry = |x: i32, y: i32| {
        !is_deck(x, y) && x >= 0 && y >= 0 && ditches.iter().any(|d| d.holds(x as u32, y as u32))
    };
    let cell = sf_math::render_bridge::METRES_PER_CELL as usize;
    let row = map.width() as usize + 1;
    let mut heights = map.heights().to_vec();
    let mut done = vec![false; (w * h) as usize];
    let mut changed = false;
    for start in 0..w * h {
        let (x, y) = (start % w, start / w);
        if done[start as usize] || !is_deck(x, y) {
            continue;
        }
        done[start as usize] = true;
        let mut bridge = vec![(x, y)];
        let mut next = 0;
        while let Some(&(x, y)) = bridge.get(next) {
            next += 1;
            for (out, ..) in SIDES {
                let (nx, ny) = (x + out.0, y + out.1);
                if is_deck(nx, ny) && !done[(ny * w + nx) as usize] {
                    done[(ny * w + nx) as usize] = true;
                    bridge.push((nx, ny));
                }
            }
        }
        if !bridge
            .iter()
            .any(|&(x, y)| SIDES.iter().any(|(o, ..)| dry(x + o.0, y + o.1)))
        {
            continue;
        }
        // The vertices of a cell and `round` metres round it.
        let vertices = |(x, y): (i32, i32), round: usize| {
            let (x0, z0) = (x as usize * cell, y as usize * cell);
            (z0.saturating_sub(round)..=(z0 + cell + round).min(map.height() as usize)).flat_map(
                move |z| {
                    (x0.saturating_sub(round)..=(x0 + cell + round).min(row - 1))
                        .map(move |x| z * row + x)
                },
            )
        };
        let top = bridge
            .iter()
            .flat_map(|&c| vertices(c, cell))
            .map(|i| map.heights()[i])
            .max()?;
        for i in bridge.iter().flat_map(|&c| vertices(c, 0)) {
            heights[i] = top;
        }
        changed = true;
    }
    if !changed {
        return None;
    }
    let level = Map::from_parts(
        map.width(),
        map.height(),
        map.height_scale(),
        map.materials().to_vec(),
        heights,
        map.cells().to_vec(),
    )
    .and_then(|m| m.with_terrain(layer.clone(), &TerrainTypes::embedded()));
    level.ok()
}

/// Every part of the bridges of `layer`: `deck` is the type of a bridge, `water` that of the water. In the order of the cells.
pub fn parts(layer: &TerrainLayer, deck: u8, water: u8) -> Vec<Placed> {
    parts_over(layer, deck, water, &[])
}

/// [`parts`] with the dry ditches of the map.
pub fn parts_over(layer: &TerrainLayer, deck: u8, water: u8, ditches: &[Patch]) -> Vec<Placed> {
    let at = |x: i32, y: i32| {
        (x >= 0 && y >= 0)
            .then(|| layer.get(x as u32, y as u32))
            .flatten()
    };
    let wet = |x: i32, y: i32| at(x, y) == Some(water);
    let drop = |x: i32, y: i32| {
        wet(x, y)
            || at(x, y).is_some_and(|t| t != deck)
                && ditches.iter().any(|d| d.holds(x as u32, y as u32))
    };
    let is_section =
        |x: i32, y: i32, out: (i32, i32)| at(x, y) == Some(deck) && drop(x + out.0, y + out.1);
    let mut placed = Vec::new();
    for y in 0..layer.height() as i32 {
        for x in 0..layer.width() as i32 {
            if at(x, y) != Some(deck) {
                continue;
            }
            for (out, along, facing) in SIDES {
                let mut put = |part, halves: i32, raised_m| {
                    // From the middle of the cell half a cell out, and `halves` half cells along the edge.
                    let place = |c: i32, o: i32, a: i32| (2 * c + 1 + o + halves * a) as u32;
                    placed.push(Placed {
                        part,
                        cell: (x as u32, y as u32),
                        at: (place(x, out.0, along.0), place(y, out.1, along.1)),
                        facing,
                        raised_m,
                    });
                };
                if !is_section(x, y, out) {
                    let beside = at(x + out.0, y + out.1);
                    if beside.is_some_and(|t| t != deck) {
                        put(Part::Cheek, 0, -sunk_m((x, y), facing));
                    }
                    continue;
                }
                let mut inner = false;
                for way in [1, -1] {
                    let (nx, ny) = (x + way * along.0, y + way * along.1);
                    if is_section(nx, ny, out) {
                        continue;
                    }
                    let round = at(nx + out.0, ny + out.1);
                    if at(nx, ny) == Some(deck) && round == Some(deck) {
                        inner = true;
                        if way == 1 {
                            put(Part::CornerInner, 1, 0.0);
                        }
                    } else if drop(nx, ny) {
                        // The next section stands on another side of this cell; it closes the corner once.
                        if way == 1 {
                            put(Part::CornerOuter, 1, 0.0);
                        }
                    } else {
                        put(Part::End, way, 0.0);
                    }
                }
                let raised = if inner && facing % 128 == 0 {
                    CROSSING_M
                } else {
                    0.0
                };
                put(look_of((x, y), facing), 0, raised);
                // The place in the row, from its western or northern end.
                let back = (-along.0.abs(), -along.1.abs());
                let before = (1..)
                    .take_while(|i| is_section(x + i * back.0, y + i * back.1, out))
                    .count();
                let alone = before == 0 && !is_section(x - back.0, y - back.1, out);
                if !inner && (before % 2 == 1 || alone) && wet(x + out.0, y + out.1) {
                    put(Part::Float, 0, 0.0);
                }
            }
        }
    }
    placed
}

#[cfg(test)]
mod tests;
