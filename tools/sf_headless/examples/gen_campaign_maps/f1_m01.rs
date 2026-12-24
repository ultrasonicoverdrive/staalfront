//! `f1_m01` (WP12.8-1, docs/rules/mission_f1_m01.md): "Ashes at First Light", after the sketch in section C of
//! `content/missions/F1-M01.md`. 64 x 64 cells, no symmetry.
//!
//! ```text
//!   start     south-west, construction centre on (6, 54), its middle on (8, 56)
//!   ore       25 cells on a low rise north of the start (25 x 120 = the 3000 credits of the document)
//!   roads     from the start to the crossroads at (32, 32), on to the east edge and to the north edge
//!   camp      a ring of farm walls round the crossroads with two open gaps (south-west, east); the north road
//!             is shut there by a fence gate
//!   farm      two barns between the ore and the road
//!   hills     broken rock and rising ground in the north, the road goes through
//! ```

use std::collections::BTreeSet;
use std::fmt::Write as _;

use sf_data::map::Map;
use sf_data::props::PropDefs;
use sf_data::terrain::{TerrainLayer, TerrainTypes};

use super::shape::{
    Cell, ONE, Point, UNIT, ellipse, from_line, lattice, middle, noise, smooth, wobble,
};

/// Cells to a side.
const SIDE: i32 = 64;
/// Every noise of the map has this seed plus a number of its own.
const SEED: u32 = 1201;

/// A rectangle of cells, both corners included.
type Area = (Cell, Cell);

const ROADS: [&[Cell]; 3] = [
    &[(13, 57), (17, 55), (19, 49), (25, 46), (26, 39), (32, 32)],
    &[(32, 32), (39, 33), (46, 30), (54, 33), (67, 32)],
    &[(32, 32), (34, 26), (32, 19), (35, 12), (34, -3)],
];
/// The middle of the ore, where it may lie, and how many cells it has.
const ORE_AT: Cell = (9, 37);
const ORE_AREA: Area = ((4, 33), (13, 40));
const ORE_CELLS: usize = 25;
/// Rock: middle and radii of each outcrop.
const OUTCROPS: [(Cell, (i64, i64)); 11] = [
    ((5, 29), (4, 2)),
    ((16, 31), (2, 2)),
    ((9, 17), (5, 2)),
    ((20, 13), (5, 2)),
    ((27, 17), (2, 2)),
    ((42, 15), (3, 3)),
    ((52, 11), (6, 3)),
    ((60, 19), (3, 2)),
    ((47, 6), (2, 2)),
    ((14, 6), (3, 2)),
    ((49, 56), (4, 2)),
];

/// Metres for the highest value of the height file.
const HEIGHT_SCALE: f32 = 8.0;
/// The rise under the ore and the hills in the north, in millimetres.
const ORE_RISE: i64 = 1400;
const HILL_RISE: i64 = 3000;

/// The camp: its middle, the radii of the wall and the open gaps in it.
const CAMP: Cell = (32, 32);
const CAMP_RADIUS: (i64, i64) = (7, 6);
pub const GAPS: [Area; 2] = [((25, 35), (29, 39)), ((36, 30), (40, 34))];

/// No prop here: the ground round the construction centre that is built on first.
const YARD: Area = ((3, 46), (15, 60));
/// No prop where a unit of the mission file starts (a test holds the two lists together).
const UNITS: [Cell; 12] = [
    (12, 54),
    (13, 55),
    (12, 56),
    (13, 57),
    (12, 58),
    (28, 34),
    (30, 35),
    (29, 31),
    (34, 30),
    (35, 34),
    (36, 32),
    (32, 33),
];

/// The props with a chosen place: kind, cell, facing.
const BY_HAND: [(&str, Cell, u8); 26] = [
    // The radio hut (a prop: MSG_07 needs no object).
    ("house_small", (30, 28), 0),
    // The two barns with what is left of their walls.
    ("house_large", (17, 38), 0),
    ("house_large", (20, 41), 128),
    ("stone_wall", (16, 40), 64),
    ("stone_wall", (16, 41), 64),
    ("stone_wall", (17, 42), 0),
    ("stone_wall", (18, 42), 0),
    ("stone_wall", (20, 37), 0),
    ("stone_wall", (21, 37), 0),
    ("stone_wall", (22, 38), 64),
    ("fence", (18, 44), 0),
    ("fence", (19, 44), 0),
    ("fence", (20, 44), 0),
    ("broadleaf", (15, 37), 40),
    ("broadleaf", (20, 40), 90),
    // Beside the two gaps of the camp.
    ("sandbag_wall", (26, 35), 0),
    ("sandbag_wall", (31, 36), 0),
    ("sandbag_wall", (32, 36), 0),
    ("sandbag_wall", (38, 29), 0),
    ("sandbag_wall", (39, 29), 0),
    ("sandbag_wall", (38, 35), 0),
    ("sandbag_wall", (39, 35), 0),
    // On the shoulders of the east road.
    ("tank_trap", (50, 28), 20),
    ("tank_trap", (52, 29), 90),
    ("tank_trap", (49, 33), 60),
    ("tank_trap", (51, 34), 130),
];

/// Copses: middle, radii, the tree that leads.
const COPSES: [(Cell, (i64, i64), &str); 13] = [
    ((44, 24), (3, 2), "broadleaf"),
    ((57, 25), (3, 2), "pine"),
    ((19, 24), (3, 3), "broadleaf"),
    ((43, 50), (5, 4), "broadleaf"),
    ((56, 46), (4, 3), "broadleaf"),
    ((32, 58), (3, 2), "broadleaf"),
    ((3, 23), (2, 3), "pine"),
    ((25, 6), (3, 2), "pine"),
    ((58, 5), (3, 2), "pine"),
    ((57, 58), (3, 2), "pine"),
    ((1, 49), (2, 3), "broadleaf"),
    ((5, 62), (3, 2), "broadleaf"),
    ((18, 60), (2, 3), "broadleaf"),
];

/// Hedgerows and fences across the fields.
const ROWS: [(&str, &[Cell]); 3] = [
    ("hedge", &[(29, 47), (33, 44), (37, 46), (41, 43)]),
    ("hedge", &[(23, 59), (26, 55), (28, 51)]),
    ("fence", &[(49, 41), (55, 39), (62, 40)]),
];

const GRASS: &str = "grass";
const ROAD: &str = "road";
const ROCK: &str = "rock";
const ORE: &str = "ore";

fn on_map((x, y): Cell) -> bool {
    (0..SIDE).contains(&x) && (0..SIDE).contains(&y)
}

fn index((x, y): Cell) -> usize {
    (y * SIDE + x) as usize
}

fn cells() -> impl Iterator<Item = Cell> {
    (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y)))
}

fn within((x, y): Cell, ((x0, y0), (x1, y1)): Area) -> bool {
    (x0..=x1).contains(&x) && (y0..=y1).contains(&y)
}

fn beside((x, y): Cell) -> [Cell; 4] {
    [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
}

/// The cells at most `r` from a cell, diagonals included, on the map.
fn round((x, y): Cell, r: i32) -> impl Iterator<Item = Cell> {
    (y - r..=y + r)
        .flat_map(move |b| (x - r..=x + r).map(move |a| (a, b)))
        .filter(|&c| on_map(c))
}

/// A point moved a little, more or less the same way as its neighbours: a straight line becomes a winding one.
fn warp(p: Point) -> Point {
    (
        p.0 + wobble(SEED + 1, p, 7, 22),
        p.1 + wobble(SEED + 2, p, 7, 22),
    )
}

/// The name of the terrain type of every cell, row by row.
pub fn terrain() -> Vec<&'static str> {
    let mut t = vec![GRASS; (SIDE * SIDE) as usize];
    for c in cells() {
        let p = middle(c);
        // Pulled up to almost three cells out of place, then frayed: a patch, not an ellipse or a block.
        let q = (
            p.0 + wobble(SEED + 7, p, 5, 44),
            p.1 + wobble(SEED + 8, p, 5, 44),
        );
        let rough = wobble(SEED + 3, p, 2, 620);
        if OUTCROPS
            .iter()
            .any(|&(at, r)| ellipse(q, at, r) + rough <= 1000)
        {
            t[index(c)] = ROCK;
        }
    }
    // Ground that is not part of an open block of 3 x 3 cells is a sliver no vehicle fits in: rock.
    loop {
        let open: BTreeSet<Cell> = cells()
            .filter(|&c| round(c, 1).filter(|&n| t[index(n)] != ROCK).count() == 9)
            .collect();
        let slivers: Vec<Cell> = cells()
            .filter(|&c| t[index(c)] != ROCK && !round(c, 1).any(|n| open.contains(&n)))
            .collect();
        if slivers.is_empty() {
            break;
        }
        for c in slivers {
            t[index(c)] = ROCK;
        }
    }
    for c in cells() {
        let p = middle(c);
        let half = 17 + wobble(SEED + 4, p, 3, 4);
        if ROADS
            .iter()
            .any(|road| from_line(warp(p), road) <= half * half)
        {
            t[index(c)] = ROAD;
        }
    }
    // The ore: the cells nearest to its middle, by a distance that the noise bends.
    let mut near: Vec<(i64, i32, i32)> = cells()
        .filter(|&c| within(c, ORE_AREA) && t[index(c)] == GRASS)
        .map(|c| {
            let p = middle(c);
            let far = ellipse(p, ORE_AT, (5, 4)) + wobble(SEED + 5, p, 4, 620);
            (far, c.1, c.0)
        })
        .collect();
    near.sort_unstable();
    for &(_, y, x) in &near[..ORE_CELLS] {
        t[index((x, y))] = ORE;
    }
    t
}

/// The height of the ground in millimetres. Zero round the start and in the camp.
fn height(p: Point) -> i64 {
    let ore = smooth(ONE - ellipse(p, (9, 36), (12, 6)), 700) * ORE_RISE;
    let north = smooth(23 * UNIT - p.1, 14 * UNIT) * (300 + noise(SEED + 6, p, 9));
    let north = north.div_euclid(ONE) * HILL_RISE;
    ore.div_euclid(ONE).max(north.div_euclid(ONE))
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
    let step = UNIT / 4;
    let heights = (0..=i64::from(metres))
        .flat_map(|y| (0..=i64::from(metres)).map(move |x| (x * step, y * step)))
        .map(|p| u16::try_from((height(p) * 65535).div_euclid(scale)).expect("below the scale"))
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
    /// The cells a prop stands on.
    used: BTreeSet<Cell>,
    /// Of those, the cells of hedgerows and fences along a line.
    rows: BTreeSet<Cell>,
    props: Vec<Placed>,
}

impl Dressing<'_> {
    fn is(&self, c: Cell, name: &str) -> bool {
        on_map(c) && self.terrain[index(c)] == name
    }

    fn road_within(&self, c: Cell, r: i32) -> bool {
        round(c, r).any(|n| self.is(n, ROAD))
    }

    /// Puts a prop down, or refuses it: only on free ground of the type `ground`, not in the yard, not on a
    /// starting unit, and never so that a free cell beside it is shut in on all four sides.
    fn put(&mut self, kind: &'static str, at: Cell, facing: u8, ground: &str) -> bool {
        let (w, h) = self.defs.get(kind).expect("a shipped prop").footprint;
        let body: Vec<Cell> = (0..i32::from(h))
            .flat_map(|b| (0..i32::from(w)).map(move |a| (at.0 + a, at.1 + b)))
            .collect();
        if body.iter().any(|&c| {
            !self.is(c, ground) || self.used.contains(&c) || within(c, YARD) || UNITS.contains(&c)
        }) {
            return false;
        }
        let free = |c: Cell| {
            on_map(c) && !self.is(c, ROCK) && !self.used.contains(&c) && !body.contains(&c)
        };
        let shut_in = |c: Cell| free(c) && !beside(c).into_iter().any(free);
        if body.iter().any(|&c| beside(c).into_iter().any(shut_in)) {
            return false;
        }
        self.used.extend(body);
        self.props.push(Placed {
            kind,
            cell: at,
            facing,
        });
        true
    }

    /// A prop that may stand any way round.
    fn loose(&mut self, kind: &'static str, at: Cell) {
        self.put(kind, at, (pick(SEED + 20, at) % 256) as u8, GRASS);
    }

    /// A piece of a hedge or fence: never a full block of 2 x 2.
    fn row(&mut self, kind: &'static str, at: Cell) {
        let (x, y) = at;
        let has = |c: Cell| self.rows.contains(&c);
        let block = [(-1, -1), (-1, 1), (1, -1), (1, 1)]
            .into_iter()
            .any(|(a, b)| has((x + a, y)) && has((x, y + b)) && has((x + a, y + b)));
        if block {
            return;
        }
        let along_x = has((x - 1, y)) || !has((x, y - 1));
        if self.put(kind, at, if along_x { 0 } else { 64 }, GRASS) {
            self.rows.insert(at);
        }
    }

    /// The farm walls round the camp, with its gaps, and the gate over the north road.
    fn ring(&mut self) {
        let inside = |c: Cell| {
            let p = middle(c);
            ellipse(p, CAMP, CAMP_RADIUS) + wobble(SEED + 10, p, 4, 260) <= 960
        };
        let wall: BTreeSet<Cell> = cells()
            .filter(|&c| inside(c) && !beside(c).into_iter().all(inside))
            .collect();
        for c in cells().filter(|c| wall.contains(c)) {
            if GAPS.iter().any(|&gap| within(c, gap)) {
                continue;
            }
            let along_x = wall.contains(&(c.0 - 1, c.1)) || wall.contains(&(c.0 + 1, c.1));
            let facing = if along_x { 0 } else { 64 };
            if self.is(c, ROAD) {
                self.put("fence", c, facing, ROAD);
            } else {
                self.put("stone_wall", c, facing, GRASS);
            }
        }
    }

    fn copses(&mut self) {
        for (at, radius, lead) in COPSES {
            let other = if lead == "broadleaf" {
                "pine"
            } else {
                "broadleaf"
            };
            for c in cells() {
                let p = middle(c);
                let far = ellipse(p, at, radius) + wobble(SEED + 11, p, 2, 600);
                let heart = far < 450;
                let (trees, saplings) = if heart { (620, 200) } else { (380, 560) };
                if far > 1000 || pick(SEED + 12, c) >= trees {
                    continue;
                }
                let kind = match pick(SEED + 13, c) {
                    v if v < saplings => "sapling",
                    v if v < 900 => lead,
                    _ => other,
                };
                self.loose(kind, c);
            }
        }
    }

    fn rows(&mut self) {
        for (kind, line) in ROWS {
            for c in cells() {
                let p = middle(c);
                if from_line(warp(p), line) <= 81 && noise(SEED + 16, p, 3) > 380 {
                    self.row(kind, c);
                }
            }
        }
        // Beside the roads, one cell off them, in stretches; not in the camp and not in the hills.
        for c in cells() {
            let p = middle(c);
            if (1..SIDE - 1).contains(&c.0)
                && (22..SIDE - 1).contains(&c.1)
                && self.road_within(c, 2)
                && !self.road_within(c, 1)
                && noise(SEED + 14, p, 5) > 560
                && ellipse(p, CAMP, (10, 9)) > ONE
            {
                self.row(if c.0 > 42 { "fence" } else { "hedge" }, c);
            }
        }
    }

    /// Loose rock at the foot of the outcrops.
    fn stones(&mut self) {
        for c in cells() {
            if (1..SIDE - 1).contains(&c.0)
                && (1..SIDE - 1).contains(&c.1)
                && round(c, 1).any(|n| self.is(n, ROCK))
                && !self.road_within(c, 2)
                && pick(SEED + 15, c) < 230
            {
                self.loose("rock_small", c);
            }
        }
    }
}

fn pick(seed: u32, (x, y): Cell) -> i64 {
    lattice(seed, i64::from(x), i64::from(y))
}

/// The props of the map, in the order they are made.
pub fn props(terrain: &[&'static str]) -> Vec<Placed> {
    let mut d = Dressing {
        terrain,
        defs: PropDefs::embedded(),
        used: BTreeSet::new(),
        rows: BTreeSet::new(),
        props: Vec::new(),
    };
    d.ring();
    for (kind, at, facing) in BY_HAND {
        assert!(
            d.put(kind, at, facing, GRASS),
            "{kind} at {at:?} has no room"
        );
    }
    d.copses();
    d.rows();
    d.stones();
    d.props
}

/// The props file.
pub fn render(props: &[Placed]) -> String {
    let mut out = String::from(
        "// The props of the map f1_m01 (WP12.8-1, docs/rules/mission_f1_m01.md). Written by\n\
         //   cargo run -p sf_headless --example gen_campaign_maps -- f1_m01 assets/maps/f1_m01\n\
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
    out.push_str("    ],\n)\n");
    out
}
