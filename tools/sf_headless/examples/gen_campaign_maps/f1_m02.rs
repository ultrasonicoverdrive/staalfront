//! `f1_m02` (WP12.9-4, docs/rules/mission_f1_m02.md): "The Silent Relay", after section C of
//! `content/missions/F1-M02.md`. 64 x 64 cells, the rows 48..63 are rock: the playable area is rows 0..47.
//!
//! ```text
//!   start     in a tree line at the west edge, rows 20..29
//!   path      from the start to the west gate, between broken farm walls, with three patches of scrub
//!   compound  a fence round 14 x 12 cells east of the middle, a gate to the west and one to the north
//!   yard      north-east of the compound, beside the north road: workshop, the second set, the fuel depot
//!   road      from the north edge down into the compound, a spur into the yard
//!   channel   rows 46 and 47 from edge to edge, sunk, with a footbridge south of the compound
//! ```

use std::collections::BTreeSet;
use std::fmt::Write as _;

use sf_data::map::Map;
use sf_data::props::{Blocks, PropDefs};
use sf_data::terrain::{TerrainLayer, TerrainTypes};

use super::shape::{Cell, ellipse, lattice, middle, wobble};

/// Cells to a side.
const SIDE: i32 = 64;
/// Every noise of the map has this seed plus a number of its own.
const SEED: u32 = 1202;
/// The first row that nothing enters.
pub const PLAYABLE_ROWS: i32 = 48;

/// A rectangle of cells, both corners included.
pub type Area = (Cell, Cell);

/// The zones of the design (and the three patches of scrub), for the mission file.
pub const ZONES: [(&str, Area); 10] = [
    ("z_start", ((0, 20), (7, 29))),
    ("z_service_path", ((8, 22), (37, 29))),
    ("z_scrub_west", ((14, 27), (17, 29))),
    ("z_scrub_middle", ((23, 22), (26, 24))),
    ("z_scrub_east", ((33, 27), (36, 29))),
    ("z_channel", ((0, 46), (63, 47))),
    ("z_compound", ((38, 20), (51, 31))),
    ("z_service_yard", ((49, 7), (60, 16))),
    ("z_north_road", ((42, 0), (47, 19))),
    ("z_exit", ((43, 46), (46, 47))),
];

/// The named points. `p_mast` and `p_water_tower` are the top-left cells of 2 x 2 structures;
/// `p_patrol_mast` is where the patrol stands when the design says "P_MAST".
pub const POINTS: [(&str, Cell); 9] = [
    ("p_player_start", (4, 25)),
    ("p_west_gate", (38, 26)),
    ("p_north_gate", (44, 20)),
    ("p_patrol_mast", (43, 26)),
    ("p_mast", (44, 25)),
    ("p_water_tower", (58, 8)),
    ("p_workshop", (54, 12)),
    ("p_north_entry", (44, 2)),
    ("p_exit", (44, 46)),
];

/// The structures of the mission, 2 x 2 each, by the top-left cell: the mast, the hidden second set and the
/// fuel depot.
pub const STRUCTURES: [(&str, Cell); 3] = [
    ("obj_mast", (44, 25)),
    ("obj_hidden_set", (58, 8)),
    ("fuel_depot", (58, 11)),
];

/// Where the units of the mission stand: who, and their cells.
pub const STANDS: [(&str, &[Cell]); 6] = [
    (
        "player",
        &[
            (3, 24),
            (4, 24),
            (5, 24),
            (6, 24),
            (3, 25),
            (4, 25),
            (5, 25),
            (6, 25),
        ],
    ),
    ("t_gate_west", &[(39, 25), (39, 27)]),
    ("t_gate_north", &[(43, 21), (46, 21)]),
    ("t_compound_patrol", &[(40, 26), (41, 26), (42, 26)]),
    ("t_yard_guard", &[(52, 12), (56, 12)]),
    ("obj_technicians", &[(53, 12), (54, 12), (55, 12)]),
];

/// The fence: its corners, and the two gates in it.
const FENCE: Area = ((38, 20), (51, 31));
pub const GATES: [Area; 2] = [((38, 25), (38, 27)), ((43, 20), (46, 20))];

const ROADS: [Area; 2] = [((43, 0), (45, 22)), ((46, 12), (50, 13))];
const BRIDGE: Area = ((44, 46), (45, 47));

/// Metres for the highest value of the height file.
const HEIGHT_SCALE: f32 = 8.0;
/// The ground, in millimetres above the bed of the channel.
const GROUND: i64 = 1200;

/// The props with a chosen place: kind, cell, facing.
const BY_HAND: [(&str, Cell, u8); 67] = [
    // The guard hut at the west gate and the sandbags at the north gate.
    ("house_small", (39, 22), 0),
    ("sandbag_wall", (42, 21), 64),
    ("sandbag_wall", (42, 22), 64),
    ("sandbag_wall", (47, 21), 64),
    ("sandbag_wall", (47, 22), 64),
    // Two equipment huts in the south of the compound.
    ("house_small", (40, 28), 0),
    ("house_small", (48, 28), 0),
    // The workshop.
    ("house_large", (53, 9), 0),
    // What stands for the water tower: walls north and east of the second set.
    ("stone_wall", (58, 7), 0),
    ("stone_wall", (59, 7), 0),
    ("stone_wall", (60, 7), 0),
    ("stone_wall", (60, 8), 64),
    ("stone_wall", (60, 9), 64),
    // What stands for the three parked trucks.
    ("stone_wall", (50, 15), 0),
    ("stone_wall", (51, 15), 0),
    ("stone_wall", (53, 15), 0),
    ("stone_wall", (54, 15), 0),
    ("stone_wall", (56, 15), 0),
    ("stone_wall", (57, 15), 0),
    // The back of the yard.
    ("stone_wall", (50, 6), 0),
    ("stone_wall", (51, 6), 0),
    ("stone_wall", (52, 6), 0),
    ("stone_wall", (53, 6), 0),
    ("stone_wall", (54, 6), 0),
    ("stone_wall", (55, 6), 0),
    ("stone_wall", (56, 6), 0),
    ("stone_wall", (57, 6), 0),
    ("stone_wall", (61, 9), 64),
    ("stone_wall", (61, 10), 64),
    ("stone_wall", (61, 11), 64),
    ("stone_wall", (61, 12), 64),
    ("stone_wall", (61, 13), 64),
    // The ruins of the old farm walls along the service path, north and south of its middle.
    ("stone_wall", (11, 22), 0),
    ("stone_wall", (12, 22), 0),
    ("stone_wall", (13, 22), 0),
    ("stone_wall", (11, 23), 64),
    ("stone_wall", (11, 28), 64),
    ("stone_wall", (11, 29), 0),
    ("stone_wall", (12, 29), 0),
    ("stone_wall", (19, 23), 0),
    ("stone_wall", (20, 23), 0),
    ("stone_wall", (21, 23), 0),
    ("stone_wall", (21, 24), 64),
    ("stone_wall", (19, 29), 0),
    ("stone_wall", (20, 29), 0),
    ("stone_wall", (20, 28), 64),
    ("stone_wall", (29, 22), 0),
    ("stone_wall", (30, 22), 0),
    ("stone_wall", (30, 23), 64),
    ("stone_wall", (29, 28), 0),
    ("stone_wall", (30, 28), 0),
    ("stone_wall", (31, 28), 0),
    // Rocks in the open ground.
    ("rock_large", (15, 13), 0),
    ("rock_large", (28, 17), 64),
    ("rock_large", (12, 36), 128),
    ("rock_large", (58, 27), 0),
    ("rock_large", (26, 41), 192),
    ("rock_small", (17, 14), 20),
    ("rock_small", (14, 12), 100),
    ("rock_small", (30, 18), 200),
    ("rock_small", (27, 16), 60),
    ("rock_small", (13, 38), 160),
    ("rock_small", (57, 29), 40),
    ("rock_small", (25, 42), 220),
    ("rock_small", (36, 41), 80),
    ("rock_small", (55, 42), 10),
    ("rock_small", (6, 36), 140),
];

/// The tree line round the start: every cell of these stretches carries a tree. The way out to the path is
/// the column 8 between the rows 24 and 27, the way out to the channel is south between the columns 3 and 4.
const TREE_LINE: [Area; 5] = [
    ((0, 19), (8, 19)),
    ((8, 20), (8, 23)),
    ((8, 28), (8, 29)),
    ((0, 30), (2, 30)),
    ((5, 30), (8, 30)),
];

/// Copses: middle and radii.
const COPSES: [(Cell, (i64, i64)); 12] = [
    ((9, 7), (5, 4)),
    ((24, 9), (4, 3)),
    ((35, 4), (4, 3)),
    ((3, 13), (3, 3)),
    ((34, 14), (3, 3)),
    ((20, 17), (5, 2)),
    ((19, 37), (5, 3)),
    ((34, 37), (4, 3)),
    ((8, 41), (3, 2)),
    ((57, 36), (5, 4)),
    ((51, 41), (4, 2)),
    ((58, 21), (3, 3)),
];

/// No tree of a copse here: the zones the mission plays in, with room round them, and the north bank of
/// the channel.
const CLEAR: [Area; 7] = [
    ((0, 18), (9, 31)),
    ((8, 21), (37, 30)),
    ((37, 19), (52, 32)),
    ((48, 5), (62, 18)),
    ((41, 0), (48, 19)),
    ((0, 44), (63, 63)),
    ((42, 32), (47, 45)),
];

const GRASS: &str = "grass";
const ROAD: &str = "road";
const ROCK: &str = "rock";
const BRIDGE_TERRAIN: &str = "bridge";

fn index((x, y): Cell) -> usize {
    (y * SIDE + x) as usize
}

fn cells() -> impl Iterator<Item = Cell> {
    (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y)))
}

pub fn within((x, y): Cell, ((x0, y0), (x1, y1)): Area) -> bool {
    (x0..=x1).contains(&x) && (y0..=y1).contains(&y)
}

fn area(((x0, y0), (x1, y1)): Area) -> impl Iterator<Item = Cell> {
    (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (x, y)))
}

pub fn zone(name: &str) -> Area {
    ZONES
        .iter()
        .find(|z| z.0 == name)
        .unwrap_or_else(|| panic!("no zone {name}"))
        .1
}

pub fn point(name: &str) -> Cell {
    POINTS
        .iter()
        .find(|p| p.0 == name)
        .unwrap_or_else(|| panic!("no point {name}"))
        .1
}

/// The name of the terrain type of every cell, row by row.
pub fn terrain() -> Vec<&'static str> {
    cells()
        .map(|c| {
            if c.1 >= PLAYABLE_ROWS {
                ROCK
            } else if within(c, BRIDGE) {
                BRIDGE_TERRAIN
            } else if within(c, zone("z_channel")) || ROADS.iter().any(|&road| within(c, road)) {
                // The channel has a concrete floor: the road type, which infantry walks on.
                ROAD
            } else {
                GRASS
            }
        })
        .collect()
}

/// The height of the ground in millimetres at the vertex `x` metres from the west and `z` from the north edge: the
/// channel (rows 46 and 47, metres 184 to 192) lies lower than everything else, with a sloping bank whose brow
/// wanders along it.
fn height(x: i64, z: i64) -> i64 {
    // The brow of the north bank stands 2 to 4 m north of the flat bed.
    let brow = 182 + lattice(SEED + 8, x.div_euclid(5), 0) % 3 - 1;
    match z {
        186..=190 => 0,
        191 => GROUND / 4,
        192 => GROUND / 2,
        _ if z > 192 || z <= brow => GROUND,
        _ => GROUND * (186 - z) / (186 - brow),
    }
}

/// The finished map: the terrain, the relief, one material.
pub fn map(names: Vec<&'static str>) -> Map {
    let types = TerrainTypes::embedded();
    let ids = names
        .iter()
        .map(|name| types.id_of(name).expect("a shipped terrain type"))
        .collect();
    // One height a metre, four to a cell.
    let metres = SIDE as u32 * 4;
    let scale = HEIGHT_SCALE as i64 * 1000;
    let heights = (0..=i64::from(metres))
        .flat_map(|z| (0..=i64::from(metres)).map(move |x| (x, z)))
        .map(|(x, z)| {
            u16::try_from((height(x, z) * 65535).div_euclid(scale)).expect("below the scale")
        })
        .collect();
    let layer = TerrainLayer::new(SIDE as u32, SIDE as u32, ids).expect("an id per cell");
    Map::from_parts(
        metres,
        metres,
        HEIGHT_SCALE,
        vec!["grass".to_string()],
        heights,
        vec![0; (metres * metres) as usize],
    )
    .expect("a valid map")
    .with_terrain(layer, &types)
    .expect("a valid layer")
}

/// One prop as it goes into the file.
pub struct Placed {
    kind: &'static str,
    cell: Cell,
    facing: u8,
}

/// The props while they are put down, one at a time.
struct Dressing<'a> {
    terrain: &'a [&'static str],
    defs: PropDefs,
    /// The cells a prop or a structure or a unit is on.
    used: BTreeSet<Cell>,
    /// Of those, the cells a man cannot enter.
    solid: BTreeSet<Cell>,
    props: Vec<Placed>,
}

impl Dressing<'_> {
    /// Puts a prop down on free grass, or refuses it.
    fn put(&mut self, kind: &'static str, at: Cell, facing: u8) -> bool {
        let def = self.defs.get(kind).expect("a shipped prop");
        let ((w, h), solid) = (def.footprint, def.blocks == Blocks::All);
        let body: Vec<Cell> = (0..i32::from(h))
            .flat_map(|b| (0..i32::from(w)).map(move |a| (at.0 + a, at.1 + b)))
            .collect();
        if body.iter().any(|&c| {
            !(0..SIDE).contains(&c.0)
                || !(0..SIDE).contains(&c.1)
                || self.terrain[index(c)] != GRASS
                || self.used.contains(&c)
        }) {
            return false;
        }
        if solid {
            self.solid.extend(body.iter().copied());
        }
        self.used.extend(body);
        self.props.push(Placed {
            kind,
            cell: at,
            facing,
        });
        true
    }

    /// Whether a solid thing on `at` would leave a cell of the playable area that no walk from the start in
    /// four directions reaches.
    fn shuts_in(&self, at: Cell) -> bool {
        let free = |c: Cell| {
            (0..SIDE).contains(&c.0)
                && (0..PLAYABLE_ROWS).contains(&c.1)
                && c != at
                && !self.solid.contains(&c)
        };
        let start = point("p_player_start");
        let mut seen = BTreeSet::from([start]);
        let mut next = vec![start];
        while let Some((x, y)) = next.pop() {
            for n in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if free(n) && seen.insert(n) {
                    next.push(n);
                }
            }
        }
        cells().filter(|&c| free(c)).count() != seen.len()
    }

    fn must(&mut self, kind: &'static str, at: Cell, facing: u8) {
        assert!(self.put(kind, at, facing), "{kind} at {at:?} has no room");
    }

    /// The fence round the compound, with its gates. A road cell of the ring is inside the north gate.
    fn fence(&mut self) {
        let ((x0, y0), (x1, y1)) = FENCE;
        for c in area(FENCE) {
            let (along_x, along_y) = (c.1 == y0 || c.1 == y1, c.0 == x0 || c.0 == x1);
            if (along_x || along_y) && !GATES.iter().any(|&gate| within(c, gate)) {
                self.must("fence", c, if along_x { 0 } else { 64 });
            }
        }
    }

    /// Scrub: low bushes (hedge pieces, which infantry stands in) on every cell of the three patches.
    fn scrub(&mut self) {
        for (name, patch) in ZONES {
            if name.starts_with("z_scrub") {
                for c in area(patch) {
                    self.must("hedge", c, (pick(SEED + 1, c) % 256) as u8);
                }
            }
        }
    }

    fn tree_line(&mut self) {
        for c in TREE_LINE.into_iter().flat_map(area) {
            let kind = if pick(SEED + 2, c) < 400 {
                "broadleaf"
            } else {
                "pine"
            };
            self.must(kind, c, (pick(SEED + 3, c) % 256) as u8);
        }
    }

    fn copses(&mut self) {
        for (at, radius) in COPSES {
            for c in cells().filter(|&c| !CLEAR.iter().any(|&a| within(c, a))) {
                let p = middle(c);
                let far = ellipse(p, at, radius) + wobble(SEED + 4, p, 2, 600);
                let trees = if far < 450 { 560 } else { 320 };
                if far > 1000 || pick(SEED + 5, c) >= trees {
                    continue;
                }
                let kind = match pick(SEED + 6, c) {
                    v if v < 300 => "sapling",
                    v if v < 650 => "pine",
                    _ => "broadleaf",
                };
                // No tree that would shut a man out of some cell.
                if !self.shuts_in(c) {
                    self.put(kind, c, (pick(SEED + 7, c) % 256) as u8);
                }
            }
        }
    }
}

fn pick(seed: u32, (x, y): Cell) -> i64 {
    lattice(seed, i64::from(x), i64::from(y))
}

/// The cells of the mission's structures.
pub fn structure_cells() -> impl Iterator<Item = Cell> {
    STRUCTURES
        .into_iter()
        .flat_map(|(_, (x, y))| area(((x, y), (x + 1, y + 1))))
}

/// The props of the map, in the order they are made.
pub fn props(terrain: &[&'static str]) -> Vec<Placed> {
    let mut d = Dressing {
        terrain,
        defs: PropDefs::embedded(),
        // Nothing stands where a structure or a unit of the mission does.
        used: structure_cells()
            .chain(STANDS.into_iter().flat_map(|(_, at)| at.iter().copied()))
            .collect(),
        // The structures; the walls, houses and trees of the list join them as they are put down.
        solid: structure_cells().collect(),
        props: Vec::new(),
    };
    d.fence();
    d.scrub();
    for (kind, at, facing) in BY_HAND {
        d.must(kind, at, facing);
    }
    d.tree_line();
    d.copses();
    d.props
}

/// The props file.
pub fn render(props: &[Placed]) -> String {
    let mut out = String::from(
        "// The props of the map f1_m02 (WP12.9-4, docs/rules/mission_f1_m02.md). Written by\n\
         //   cargo run -p sf_headless --example gen_campaign_maps -- f1_m02 assets/maps/f1_m02\n\
         // change the generator, not this file (a test compares the two).\n(\n    props: [\n",
    );
    for p in props {
        let (x, y) = p.cell;
        writeln!(
            out,
            "        (def: \"{}\", cell: ({x}, {y}), facing: {}),",
            p.kind, p.facing
        )
        .expect("a string takes text");
    }
    // For the picture alone (WP12.9-8): the channel is drawn as a ditch and the hedges of the patches as scrub.
    let patch = |((x0, y0), (x1, y1)): Area| {
        format!(
            "(cell: ({x0}, {y0}), size: ({}, {}))",
            x1 - x0 + 1,
            y1 - y0 + 1
        )
    };
    let list = |out: &mut String, name: &str, wanted: &str| {
        writeln!(out, "    ],\n    {name}: [").expect("a string takes text");
        for (_, area) in ZONES.iter().filter(|z| z.0.starts_with(wanted)) {
            writeln!(out, "        {},", patch(*area)).expect("a string takes text");
        }
    };
    list(&mut out, "ditches", "z_channel");
    list(&mut out, "scrub", "z_scrub");
    out.push_str("    ],\n)\n");
    out
}
