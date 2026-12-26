//! The props of the maps (WP11.14g): woods, copses, hedges, fences, rocks and farms, scattered by rules.
//!
//! `cargo run -p sf_headless --example gen_map_props` writes `assets/maps/<map>/<file>` for every map listed in
//! `assets/design/map_props.ron`; with `-- --check` it writes nothing and fails when a file differs. The rules, the
//! seeds and the groups placed by hand are all in that file: a new map is a new entry there, not code. What the rules
//! promise is in `docs/rules/props.md` ("Props on the maps"); `tests/map_props.rs` holds every listed map to it.
//!
//! Integers and one seeded generator (`sf_math::Rng`) only, so the files are the same on every machine. In order:
//! the routes that must stay open are found on the bare map, the cells that must stay clear are marked, and then the
//! groups are placed, one prop at a time, through `Scatter::put`. That function refuses a prop that would stand on
//! a clear cell or close a passage (the free cells beside its footprint must stay connected round it), and on a
//! symmetric map (a half turn or a mirror) it places the prop and its image or neither.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sf_data::map::Map;
use sf_data::mission::MissionDef;
use sf_data::props::PropDefs;
use sf_data::terrain::TerrainTypes;
use sf_data::units::UnitDefs;
use sf_math::Rng;

/// Where the rules are, under `assets`.
pub const RULES: &str = "design/map_props.ron";

/// A cell, or an offset between two cells.
pub type At = (i32, i32);
/// Prop kinds with their weights.
pub type Mix = Vec<(String, u32)>;

const FAR: i32 = 1 << 20;
const NO_WAY: i64 = i64::MAX;

/// The rules file; the comments there say what every number does.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub ground: Vec<String>,
    pub clear: Clear,
    pub lanes: Lanes,
    pub tall: Vec<String>,
    pub yard_copses: YardCopses,
    pub woods: Vec<WoodKind>,
    pub wood: WoodRule,
    pub field: FieldRule,
    pub farm: FarmRule,
    pub road_hedge: RoadHedge,
    pub foot: Foot,
    pub copse: CopseRule,
    pub per_10000: Counts,
    pub tries: u32,
    pub maps: Vec<MapRule>,
}

/// What stays free of props, in cells round it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clear {
    pub yard: i32,
    pub reach: i32,
    pub objects: i32,
    pub lane: i32,
    pub ore: i32,
    pub road: i32,
    pub bridge: i32,
    pub water: i32,
    pub edge: i32,
    pub tall_south: i32,
    pub front: Front,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lanes {
    pub ways: u32,
    pub apart: i32,
    pub room: i32,
    pub field_share: i64,
}

/// The ground before a start position, where who attacks it gathers: round the straight line to every other start position,
/// `from` to `to` cells along it, `width` cells to each side.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Front {
    pub from: i32,
    pub to: i32,
    pub width: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct YardCopses {
    pub count: u32,
    pub least: usize,
    pub spots: Vec<At>,
    pub shape: Vec<At>,
    pub kinds: Mix,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WoodKind {
    pub name: String,
    pub heart: Mix,
    pub rim: Mix,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WoodRule {
    pub radius: At,
    pub heart: i32,
    pub heart_chance: i32,
    pub rim_chance: i32,
    pub lump: i32,
    pub clearing: i32,
    pub apart: i32,
    pub least_free: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldRule {
    pub width: At,
    pub height: At,
    pub gate: i32,
    pub fence: u32,
    pub corner_tree: u32,
    pub ploughed: u32,
    pub least_free: i32,
    pub near_farm: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FarmRule {
    pub apart: i32,
    pub size: At,
    pub plan: Vec<(String, At, u32)>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadHedge {
    pub offset: i32,
    pub past: i32,
    pub run: i32,
    pub gap: i32,
    pub sapling: u32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Foot {
    pub lump: i32,
    pub near: u32,
    pub far: u32,
    pub kinds: Mix,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopseRule {
    pub radius: i32,
    pub chance: u32,
    pub least_free: i32,
    pub kinds: Mix,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    pub farms: u64,
    pub fields: u64,
    pub woods: u64,
    pub copses: u64,
}

/// Whether one half of the map is an image of the other, and which image: a property of the map, not of the tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Symmetry {
    None,
    /// (x, y) and (w-1-x, h-1-y).
    HalfTurn,
    /// (x, y) and (x, h-1-y): the north is the south in a mirror.
    MirrorNorthSouth,
    /// (x, y) and (w-1-x, y): the west is the east in a mirror.
    MirrorWestEast,
}

impl Symmetry {
    /// Whether x and whether y are turned round.
    fn flips(self) -> (bool, bool) {
        match self {
            Symmetry::None => (false, false),
            Symmetry::HalfTurn => (true, true),
            Symmetry::MirrorNorthSouth => (false, true),
            Symmetry::MirrorWestEast => (true, false),
        }
    }

    /// The anchor (the cell with the lowest x and y) of the image of a rectangle of `size` cells anchored at
    /// `at`, on a map of `map` cells. A single cell is a rectangle of 1 x 1.
    pub fn image(self, map: At, at: At, size: At) -> At {
        let (fx, fy) = self.flips();
        (
            if fx { map.0 - size.0 - at.0 } else { at.0 },
            if fy { map.1 - size.1 - at.1 } else { at.1 },
        )
    }

    /// The facing of the image of a prop with `facing` (256 steps, 0 along +x, 64 along +y, which is south).
    pub fn facing(self, facing: u32) -> u32 {
        let f = facing % 256;
        match self {
            Symmetry::None => f,
            Symmetry::HalfTurn => (f + 128) % 256,
            Symmetry::MirrorNorthSouth => (256 - f) % 256,
            Symmetry::MirrorWestEast => (256 + 128 - f) % 256,
        }
    }
}

/// A group with a place chosen by a person.
#[derive(Clone, Debug, Deserialize)]
pub enum ByHand {
    Wood(At, i32, String),
    Copse(At),
    Field(At, At),
    Farm(At, bool),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapRule {
    pub map: String,
    pub file: String,
    pub seed: u64,
    pub symmetry: Symmetry,
    pub matches: Vec<String>,
    pub seeded: u64,
    pub by_hand: Vec<ByHand>,
}

fn range(name: &str, v: impl Into<i64>, lo: i64, hi: i64) -> Result<(), String> {
    let v = v.into();
    if (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name}: {v} is outside {lo} to {hi}"))
    }
}

impl Rules {
    /// Reads and checks a rules file; the error names the field.
    pub fn from_ron(text: &str) -> Result<Rules, String> {
        let r: Rules = ron::from_str(text).map_err(|e| e.to_string())?;
        r.check_numbers()?;
        r.check_names()?;
        r.check_maps()?;
        Ok(r)
    }

    fn check_numbers(&self) -> Result<(), String> {
        let c = &self.clear;
        for (name, v) in [
            ("clear.yard", c.yard),
            ("clear.reach", c.reach),
            ("clear.objects", c.objects),
            ("clear.lane", c.lane),
            ("clear.ore", c.ore),
            ("clear.road", c.road),
            ("clear.bridge", c.bridge),
            ("clear.water", c.water),
            ("clear.edge", c.edge),
            ("clear.tall_south", c.tall_south),
            ("clear.front.from", c.front.from),
            ("clear.front.to", c.front.to),
            ("clear.front.width", c.front.width),
            ("lanes.apart", self.lanes.apart),
            ("lanes.room", self.lanes.room),
        ] {
            range(name, v, 0, 64)?;
        }
        // A lane is open to the widest vehicle only when `room` cells beside its middle line are free.
        range("clear.lane", c.lane, i64::from(self.lanes.room) + 1, 64)?;
        range("lanes.ways", self.lanes.ways, 1, 4)?;
        range("lanes.field_share", self.lanes.field_share, 1000, 100_000)?;
        for (name, (lo, hi), least, most) in [
            ("wood.radius", self.wood.radius, 2, 14),
            ("field.width", self.field.width, 5, 30),
            ("field.height", self.field.height, 5, 30),
        ] {
            range(name, lo, least, most)?;
            range(name, hi, i64::from(lo), most)?;
        }
        range("farm.size", self.farm.size.0, 1, 30)?;
        range("farm.size", self.farm.size.1, 1, 30)?;
        range("farm.apart", self.farm.apart, 1, 256)?;
        range("wood.heart", self.wood.heart, 1, 999)?;
        range("wood.lump", self.wood.lump, 0, 1000)?;
        range("wood.clearing", self.wood.clearing, 0, 1000)?;
        range("wood.apart", self.wood.apart, 0, 64)?;
        range("field.gate", self.field.gate, 3, 5)?;
        range("field.near_farm", self.field.near_farm, 0, 50)?;
        range("copse.radius", self.copse.radius, 1, 6)?;
        range("road_hedge.offset", self.road_hedge.offset, 1, 10)?;
        range("road_hedge.past", self.road_hedge.past, 0, 100)?;
        range("road_hedge.run", self.road_hedge.run, 1, 100)?;
        range("road_hedge.gap", self.road_hedge.gap, 3, 100)?;
        range("tries", self.tries, 1, 10_000)?;
        for (name, v) in [
            ("wood.heart_chance", self.wood.heart_chance),
            ("wood.rim_chance", self.wood.rim_chance),
            ("wood.least_free", self.wood.least_free),
            ("field.least_free", self.field.least_free),
            ("copse.least_free", self.copse.least_free),
            ("foot.lump", self.foot.lump),
        ] {
            range(name, v, 1, 1000)?;
        }
        for (name, v) in [
            ("field.fence", self.field.fence),
            ("field.corner_tree", self.field.corner_tree),
            ("field.ploughed", self.field.ploughed),
            ("road_hedge.sapling", self.road_hedge.sapling),
            ("foot.near", self.foot.near),
            ("foot.far", self.foot.far),
            ("copse.chance", self.copse.chance),
        ] {
            range(name, v, 0, 1000)?;
        }
        Ok(())
    }

    fn check_names(&self) -> Result<(), String> {
        let defs = PropDefs::embedded();
        let known = |name: &str, kind: &str| match defs.get(kind) {
            Some(_) => Ok(()),
            None => Err(format!("{name}: \"{kind}\" is not in prop_defs.ron")),
        };
        for kind in &self.tall {
            known("tall", kind)?;
        }
        for (kind, ..) in &self.farm.plan {
            known("farm.plan", kind)?;
        }
        let mut mixes = vec![
            ("yard_copses.kinds", &self.yard_copses.kinds),
            ("foot.kinds", &self.foot.kinds),
            ("copse.kinds", &self.copse.kinds),
        ];
        for w in &self.woods {
            mixes.push(("woods.heart", &w.heart));
            mixes.push(("woods.rim", &w.rim));
        }
        for (name, mix) in mixes {
            for (kind, weight) in mix {
                known(name, kind)?;
                range(name, *weight, 1, 1000)?;
            }
            if mix.is_empty() {
                return Err(format!("{name}: an empty list"));
            }
        }
        if self.woods.is_empty() {
            return Err("woods: an empty list".into());
        }
        let types = TerrainTypes::embedded();
        for name in &self.ground {
            if types.id_of(name).is_none() {
                return Err(format!("ground: \"{name}\" is not a terrain type"));
            }
        }
        Ok(())
    }

    fn check_maps(&self) -> Result<(), String> {
        let mut files = BTreeSet::new();
        for m in &self.maps {
            if m.seeded > 5000 {
                return Err(format!("maps.seeded: {} is above 5000", m.seeded));
            }
            if !files.insert((&m.map, &m.file)) {
                return Err(format!("maps: {}/{} is listed twice", m.map, m.file));
            }
            for g in &m.by_hand {
                match g {
                    ByHand::Wood(_, radius, kind) => {
                        range("by_hand: the radius of a Wood", *radius, 1, 40)?;
                        if !self.woods.iter().any(|w| &w.name == kind) {
                            return Err(format!("by_hand: \"{kind}\" is not among the woods"));
                        }
                    }
                    ByHand::Field(_, (w, h)) => {
                        range("by_hand: the width of a Field", *w, 5, 60)?;
                        range("by_hand: the height of a Field", *h, 5, 60)?;
                    }
                    ByHand::Copse(_) | ByHand::Farm(..) => {}
                }
            }
        }
        Ok(())
    }
}

/// A starting object of a match: its footprint, and whether it is a construction centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Object {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub centre: bool,
}

impl Object {
    /// The Chebyshev distance of a cell to the footprint: 0 on it.
    pub fn gap(&self, x: i32, y: i32) -> i32 {
        (self.x - x)
            .max(x - (self.x + self.w - 1))
            .max(self.y - y)
            .max(y - (self.y + self.h - 1))
            .max(0)
    }

    /// The middle cell (of an even side the higher of the two).
    pub fn middle(&self) -> At {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

/// One prop as it goes into the file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Placed {
    pub kind: String,
    pub x: i32,
    pub y: i32,
    pub facing: u8,
}

/// The bare map as the tool sees it.
#[derive(Clone)]
pub struct Ground {
    pub w: i32,
    pub h: i32,
    /// The name of the terrain type of every cell, row by row.
    pub names: Vec<String>,
}

impl Ground {
    /// Reads the terrain of a map.
    pub fn of(map: &Map) -> Result<Ground, String> {
        let layer = map.terrain().ok_or("the map has no terrain layer")?;
        let types = TerrainTypes::embedded();
        let names = layer
            .ids()
            .iter()
            .map(|id| types.get(*id).map(|t| t.name.clone()))
            .collect::<Option<Vec<_>>>()
            .ok_or("a cell of an unknown terrain type")?;
        Ok(Ground {
            w: i32::try_from(layer.width()).map_err(|e| e.to_string())?,
            h: i32::try_from(layer.height()).map_err(|e| e.to_string())?,
            names,
        })
    }

    pub fn is(&self, i: usize, names: &[&str]) -> bool {
        names.contains(&self.names[i].as_str())
    }

    pub fn passable(&self, i: usize) -> bool {
        !self.is(i, &["water", "rock"])
    }

    /// The Chebyshev distance of every cell to the nearest cell with a seed.
    pub fn distance(&self, seed: impl Fn(usize) -> bool) -> Vec<i32> {
        let (w, h) = (self.w, self.h);
        let mut d: Vec<i32> = (0..self.names.len())
            .map(|i| if seed(i) { 0 } else { FAR })
            .collect();
        let step = |d: &mut Vec<i32>, x: i32, y: i32, beside: [At; 4]| {
            let mut best = d[(y * w + x) as usize];
            for (dx, dy) in beside {
                let (nx, ny) = (x + dx, y + dy);
                if (0..w).contains(&nx) && (0..h).contains(&ny) {
                    best = best.min(d[(ny * w + nx) as usize] + 1);
                }
            }
            d[(y * w + x) as usize] = best;
        };
        for y in 0..h {
            for x in 0..w {
                step(&mut d, x, y, [(-1, 0), (0, -1), (-1, -1), (1, -1)]);
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                step(&mut d, x, y, [(1, 0), (0, 1), (-1, 1), (1, 1)]);
            }
        }
        d
    }
}

const ROUND: [At; 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// The scatter of one map.
pub struct Scatter<'a> {
    rules: &'a Rules,
    map: &'a MapRule,
    pub ground: Ground,
    pub objects: Vec<Object>,
    rng: Rng,
    size: BTreeMap<String, At>,
    /// A coarse field of random numbers (one per 3 x 3 cells): it makes lumps instead of an even sprinkle.
    lumps: Vec<i32>,
    /// How many cells a cell is from the nearest cell that cannot be passed, or from outside the map.
    pub wide: Vec<i32>,
    /// The cells of each ore field.
    pub fields: Vec<Vec<usize>>,
    /// The middle lines of the routes that stay open.
    pub routes: Vec<Vec<usize>>,
    lane: Vec<bool>,
    keep: Vec<bool>,
    reach: Vec<bool>,
    no_tall: Vec<bool>,
    taken: Vec<bool>,
    reserved: Vec<bool>,
    pub props: Vec<Placed>,
    /// The name of a group and the number of props before it.
    pub groups: Vec<(String, usize)>,
    /// The ploughed plots: north-west cell, size, furrows along x.
    pub ploughed: Vec<(At, At, bool)>,
}

impl<'a> Scatter<'a> {
    /// The map with its routes and clear cells, and nothing on it yet.
    pub fn new(
        rules: &'a Rules,
        map: &'a MapRule,
        ground: Ground,
        objects: Vec<Object>,
    ) -> Result<Scatter<'a>, String> {
        let n = ground.names.len();
        if ground.w < 32 || ground.h < 32 {
            return Err("a map smaller than 32 x 32 cells".into());
        }
        let of = |i: usize| {
            let at = (i as i32 % ground.w, i as i32 / ground.w);
            let (x, y) = map.symmetry.image((ground.w, ground.h), at, (1, 1));
            (y * ground.w + x) as usize
        };
        if map.symmetry != Symmetry::None
            && let Some(i) = (0..n).find(|&i| ground.names[i] != ground.names[of(i)])
        {
            let what = match map.symmetry {
                Symmetry::HalfTurn => "half turn",
                _ => "mirror",
            };
            return Err(format!(
                "symmetry: {:?}, but the terrain of cell ({}, {}) differs from that of its {what}",
                map.symmetry,
                i as i32 % ground.w,
                i as i32 / ground.w
            ));
        }
        let mut rng = Rng::new(map.seed);
        let lumps = (0..(ground.w / 3 + 1) * (ground.h / 3 + 1))
            .map(|_| (rng.next_u32() % 1000) as i32)
            .collect();
        let size = PropDefs::embedded()
            .props
            .iter()
            .map(|d| {
                let (w, h) = d.footprint;
                (d.id.clone(), (i32::from(w), i32::from(h)))
            })
            .collect();
        let mut s = Scatter {
            rules,
            map,
            ground,
            objects,
            rng,
            size,
            lumps,
            wide: Vec::new(),
            fields: Vec::new(),
            routes: Vec::new(),
            lane: vec![false; n],
            keep: vec![false; n],
            reach: vec![false; n],
            no_tall: vec![false; n],
            taken: vec![false; n],
            reserved: vec![false; n],
            props: Vec::new(),
            groups: Vec::new(),
            ploughed: Vec::new(),
        };
        s.find_lanes();
        s.mark_clear();
        Ok(s)
    }

    fn symmetric(&self) -> bool {
        self.map.symmetry != Symmetry::None
    }

    /// The anchor of the image of a rectangle of cells.
    fn image(&self, at: At, size: At) -> At {
        self.map
            .symmetry
            .image((self.ground.w, self.ground.h), at, size)
    }

    /// The index of the image of a cell.
    fn image_of(&self, i: usize) -> usize {
        let (x, y) = self.image(self.at(i), (1, 1));
        self.i(x, y)
    }

    /// Whether a mirror would lay the image of this rectangle across it without covering it: two groups there
    /// would run through each other. A half turn keeps the old behaviour (m2 is written with it).
    fn across_the_axis(&self, (x, y): At, (w, h): At) -> bool {
        if !matches!(
            self.map.symmetry,
            Symmetry::MirrorNorthSouth | Symmetry::MirrorWestEast
        ) {
            return false;
        }
        let (a, b) = self.image((x, y), (w, h));
        (a, b) != (x, y) && a < x + w && x < a + w && b < y + h && y < b + h
    }

    fn on(&self, x: i32, y: i32) -> bool {
        (0..self.ground.w).contains(&x) && (0..self.ground.h).contains(&y)
    }

    /// The index of a cell.
    pub fn i(&self, x: i32, y: i32) -> usize {
        (y * self.ground.w + x) as usize
    }

    /// The cell of an index.
    pub fn at(&self, i: usize) -> At {
        (i as i32 % self.ground.w, i as i32 / self.ground.w)
    }

    fn below(&mut self, n: i32) -> i32 {
        (self.rng.next_u32() % n as u32) as i32
    }

    fn chance(&mut self, permille: u32) -> bool {
        self.rng.next_u32() % 1000 < permille
    }

    fn turn(&mut self) -> u32 {
        self.rng.next_u32() % 256
    }

    fn pick(&mut self, mix: &Mix) -> String {
        let total: u32 = mix.iter().map(|k| k.1).sum();
        let mut roll = self.rng.next_u32() % total;
        for (kind, weight) in mix {
            if roll < *weight {
                return kind.clone();
            }
            roll -= weight;
        }
        unreachable!("the roll is below the sum of the weights")
    }

    fn lump(&self, x: i32, y: i32) -> i32 {
        self.lumps[((y / 3) * (self.ground.w / 3 + 1) + x / 3) as usize]
    }

    /// The construction centres.
    pub fn sites(&self) -> Vec<Object> {
        self.objects.iter().copied().filter(|o| o.centre).collect()
    }

    // ---- what stays open -----------------------------------------------------------------

    /// The cheapest ways from a cell over ground three cells wide, preferring wider ground: the cost of every cell
    /// and the cell before it.
    fn ways_from(&self, start: usize, shut: &[bool]) -> (Vec<i64>, Vec<Option<usize>>) {
        let n = self.ground.names.len();
        let mut cost = vec![NO_WAY; n];
        let mut from = vec![None; n];
        let mut queue = BinaryHeap::from([Reverse((0i64, start))]);
        cost[start] = 0;
        while let Some(Reverse((c, i))) = queue.pop() {
            if c > cost[i] {
                continue;
            }
            let (x, y) = self.at(i);
            for (dx, dy) in ROUND {
                let (nx, ny) = (x + dx, y + dy);
                if !self.on(nx, ny) {
                    continue;
                }
                let j = self.i(nx, ny);
                if self.wide[j] < 2 || shut[j] {
                    continue;
                }
                let corner = dx != 0 && dy != 0;
                if corner && (self.wide[self.i(nx, y)] < 2 || self.wide[self.i(x, ny)] < 2) {
                    continue;
                }
                let length = if corner { 14 } else { 10 };
                let next = c + length * i64::from(8 - self.wide[j].min(4));
                if next < cost[j] {
                    cost[j] = next;
                    from[j] = Some(i);
                    queue.push(Reverse((next, j)));
                }
            }
        }
        (cost, from)
    }

    fn walk(from: &[Option<usize>], to: usize) -> Vec<usize> {
        let mut path = vec![to];
        let mut at = to;
        while let Some(before) = from[at] {
            path.push(before);
            at = before;
        }
        path.reverse();
        path
    }

    fn find_lanes(&mut self) {
        let (w, h) = (self.ground.w, self.ground.h);
        let n = self.ground.names.len();
        let from_wall = self.ground.distance(|i| !self.ground.passable(i));
        self.wide = (0..n)
            .map(|i| {
                let (x, y) = self.at(i);
                from_wall[i].min(x + 1).min(y + 1).min(w - x).min(h - y)
            })
            .collect();
        let starts: Vec<usize> = self
            .sites()
            .iter()
            .map(|o| self.i(o.middle().0, o.middle().1))
            .collect();
        let open = vec![false; n];
        for (k, &a) in starts.iter().enumerate() {
            for &b in &starts[k + 1..] {
                let mut used = vec![false; n];
                for way in 0..self.rules.lanes.ways {
                    let shut: Vec<bool> = if way == 0 {
                        open.clone()
                    } else {
                        let d = self.ground.distance(|i| used[i]);
                        d.iter().map(|&d| d <= self.rules.lanes.apart).collect()
                    };
                    let (cost, from) = self.ways_from(a, &shut);
                    if cost[b] == NO_WAY {
                        break;
                    }
                    let path = Self::walk(&from, b);
                    let third = path.len() / 3;
                    for &i in &path[third..path.len() - third] {
                        used[i] = true;
                        if self.symmetric() {
                            used[self.image_of(i)] = true;
                        }
                    }
                    self.routes.push(path);
                }
            }
        }
        self.fields = self.ore_fields();
        let reach: Vec<_> = starts.iter().map(|&s| self.ways_from(s, &open)).collect();
        for field in &self.fields {
            // The nearest cell of the field from every start position.
            let ends: Vec<(i64, usize)> = reach
                .iter()
                .filter_map(|(cost, _)| field.iter().map(|&i| (cost[i], i)).min())
                .collect();
            let Some(best) = ends.iter().map(|e| e.0).min().filter(|&c| c < NO_WAY) else {
                continue;
            };
            for ((_, from), (cost, i)) in reach.iter().zip(ends) {
                if cost < NO_WAY && cost * 1000 <= best * self.rules.lanes.field_share {
                    self.routes.push(Self::walk(from, i));
                }
            }
        }
        let cells: Vec<usize> = self.routes.iter().flatten().copied().collect();
        for i in cells {
            self.lane[i] = true;
            if self.symmetric() {
                let j = self.image_of(i);
                self.lane[j] = true;
            }
        }
    }

    fn ore_fields(&self) -> Vec<Vec<usize>> {
        let n = self.ground.names.len();
        let mut seen = vec![false; n];
        let mut fields = Vec::new();
        for first in 0..n {
            if seen[first] || !self.ground.is(first, &["ore"]) {
                continue;
            }
            seen[first] = true;
            let mut field = vec![first];
            let mut next = 0;
            while next < field.len() {
                let (x, y) = self.at(field[next]);
                next += 1;
                for (dx, dy) in ROUND {
                    if self.on(x + dx, y + dy) {
                        let j = self.i(x + dx, y + dy);
                        if !seen[j] && self.ground.is(j, &["ore"]) {
                            seen[j] = true;
                            field.push(j);
                        }
                    }
                }
            }
            fields.push(field);
        }
        fields
    }

    /// The cells of the straight lines between the start positions that lie before one of them ([`Front`]).
    fn fronts(&self) -> Vec<bool> {
        let front = self.rules.clear.front;
        let mut line = vec![false; self.ground.names.len()];
        let middles: Vec<At> = self.sites().iter().map(Object::middle).collect();
        for &a in &middles {
            for &b in middles.iter().filter(|&&b| b != a) {
                let long = apart(a, b);
                for k in front.from..=front.to.min(long) {
                    let on = |a: i32, b: i32| a + (b - a) * k / long;
                    line[self.i(on(a.0, b.0), on(a.1, b.1))] = true;
                }
            }
        }
        line
    }

    fn mark_clear(&mut self) {
        let c = &self.rules.clear;
        let fronts = self.fronts();
        let g = &self.ground;
        let n = g.names.len();
        let lane = g.distance(|i| self.lane[i]);
        let ore = g.distance(|i| g.is(i, &["ore"]));
        let road = g.distance(|i| g.is(i, &["road"]));
        let bridge = g.distance(|i| g.is(i, &["bridge"]));
        let water = g.distance(|i| g.is(i, &["water"]));
        let front = g.distance(|i| fronts[i]);
        let mut keep = vec![false; n];
        let mut reach = vec![false; n];
        for i in 0..n {
            let (x, y) = self.at(i);
            keep[i] = !self.rules.ground.contains(&g.names[i])
                || x.min(y).min(g.w - 1 - x).min(g.h - 1 - y) < c.edge
                || lane[i] < c.lane
                || front[i] <= c.front.width
                || ore[i] <= c.ore
                || road[i] <= c.road
                || bridge[i] <= c.bridge
                || water[i] <= c.water;
            for o in &self.objects {
                let gap = o.gap(x, y);
                if o.centre {
                    keep[i] |= gap <= c.yard;
                    reach[i] |= gap <= c.reach;
                } else {
                    keep[i] |= gap <= c.objects;
                }
            }
        }
        if self.symmetric() {
            for i in 0..n {
                let j = self.image_of(i);
                let (k, r) = (keep[i] || keep[j], reach[i] || reach[j]);
                (keep[i], keep[j]) = (k, k);
                (reach[i], reach[j]) = (r, r);
            }
        }
        let in_use =
            |i: usize| lane[i] <= self.rules.lanes.room || g.is(i, &["ore", "road", "bridge"]);
        let no_tall = (0..n)
            .map(|i| {
                let (x, y) = self.at(i);
                (1..=c.tall_south).any(|dy| {
                    (-1..=1).any(|dx| self.on(x + dx, y - dy) && in_use(self.i(x + dx, y - dy)))
                })
            })
            .collect();
        (self.keep, self.reach, self.no_tall) = (keep, reach, no_tall);
    }

    // ---- one prop --------------------------------------------------------------------------

    fn shut(&self, x: i32, y: i32) -> bool {
        !self.on(x, y) || !self.ground.passable(self.i(x, y)) || self.taken[self.i(x, y)]
    }

    /// Whether the free cells beside a footprint stay connected along the ring round it: then a prop there closes no
    /// passage and no pocket, whatever stands farther away.
    fn passes(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        let mut ring: Vec<At> = Vec::new();
        ring.extend((x - 1..x + w).map(|i| (i, y - 1)));
        ring.extend((y - 1..y + h).map(|j| (x + w, j)));
        ring.extend((x..=x + w).rev().map(|i| (i, y + h)));
        ring.extend((y..=y + h).rev().map(|j| (x - 1, j)));
        let free: Vec<bool> = ring.iter().map(|&(a, b)| !self.shut(a, b)).collect();
        let Some(first) = free.iter().position(|f| !f) else {
            return true;
        };
        let corner = |(a, b): At| (a == x - 1 || a == x + w) && (b == y - 1 || b == y + h);
        // Runs of free cells along the ring, counted when one of them lies beside the footprint and not at a corner.
        let (mut runs, mut beside) = (0, false);
        for k in 1..=ring.len() {
            let i = (first + k) % ring.len();
            if free[i] {
                beside |= !corner(ring[i]);
            } else {
                runs += i32::from(beside);
                beside = false;
            }
        }
        runs <= 1
    }

    fn can(&self, kind: &str, x: i32, y: i32, yard: bool) -> bool {
        let (w, h) = self.size[kind];
        let tall = self.rules.tall.iter().any(|t| t == kind);
        for cy in y..y + h {
            for cx in x..x + w {
                if !self.on(cx, cy) {
                    return false;
                }
                let i = self.i(cx, cy);
                if self.taken[i]
                    || self.keep[i]
                    || (self.reach[i] && !yard)
                    || (tall && self.no_tall[i])
                {
                    return false;
                }
            }
        }
        self.passes(x, y, w, h)
    }

    fn take(&mut self, kind: &str, x: i32, y: i32, taken: bool) {
        let (w, h) = self.size[kind];
        for cy in y..y + h {
            for cx in x..x + w {
                let i = self.i(cx, cy);
                self.taken[i] = taken;
            }
        }
    }

    fn add(&mut self, kind: &str, x: i32, y: i32, facing: u32) {
        self.props.push(Placed {
            kind: kind.to_owned(),
            x,
            y,
            facing: (facing % 256) as u8,
        });
    }

    /// Places a prop and, on a symmetric map, its image (cells and facing); both or neither. A prop whose image
    /// would lie on it, on the axis of the map, is refused.
    fn put(&mut self, kind: &str, x: i32, y: i32, facing: u32, yard: bool) -> bool {
        if !self.can(kind, x, y, yard) {
            return false;
        }
        self.take(kind, x, y, true);
        if self.symmetric() {
            let (tx, ty) = self.image((x, y), self.size[kind]);
            if !self.can(kind, tx, ty, yard) {
                self.take(kind, x, y, false);
                return false;
            }
            self.take(kind, tx, ty, true);
            self.add(kind, x, y, facing);
            self.add(kind, tx, ty, self.map.symmetry.facing(facing));
        } else {
            self.add(kind, x, y, facing);
        }
        true
    }

    fn begin(&mut self, name: String) {
        self.groups.push((name, self.props.len()));
    }

    /// Ends a group; one without a prop is forgotten.
    fn end(&mut self) {
        if self.groups.last().is_some_and(|g| g.1 == self.props.len()) {
            self.groups.pop();
        }
    }

    /// Keeps the cells of a farm or field free of the groups that come after it.
    fn reserve(&mut self, (x0, y0): At, (x1, y1): At) {
        for y in y0.max(0)..y1.min(self.ground.h) {
            for x in x0.max(0)..x1.min(self.ground.w) {
                let i = self.i(x, y);
                self.reserved[i] = true;
                if self.symmetric() {
                    let j = self.image_of(i);
                    self.reserved[j] = true;
                }
            }
        }
    }

    fn open(&self, x: i32, y: i32) -> bool {
        self.on(x, y) && {
            let i = self.i(x, y);
            !self.keep[i] && !self.reach[i] && !self.taken[i] && !self.reserved[i]
        }
    }

    // ---- the groups ------------------------------------------------------------------------

    fn yard_copses(&mut self) {
        let rule = &self.rules.yard_copses;
        for site in self.sites() {
            let (mx, my) = site.middle();
            let mut have = 0;
            for &(dx, dy) in &rule.spots {
                if have == rule.count {
                    break;
                }
                let (cx, cy) = (mx + dx, my + dy);
                // On a symmetric map the first centre has given the second its copses.
                let near = |p: &Placed| (p.x - cx).abs().max((p.y - cy).abs()) <= 2;
                if self.props.iter().any(near) {
                    have += 1;
                    continue;
                }
                let fit: Vec<At> = rule
                    .shape
                    .iter()
                    .map(|&(a, b)| (cx + a, cy + b))
                    .filter(|&(x, y)| self.can("sapling", x, y, true))
                    .collect();
                if fit.len() < rule.least {
                    continue;
                }
                self.begin(format!("yard copse at ({cx}, {cy})"));
                for (x, y) in fit {
                    let kind = self.pick(&rule.kinds);
                    let t = self.turn();
                    if !self.put(&kind, x, y, t, true) {
                        self.put("sapling", x, y, t, true);
                    }
                }
                self.end();
                have += 1;
            }
        }
    }

    fn farm(&mut self, (x0, y0): At, turned: bool) {
        let rule = &self.rules.farm;
        let (w, h) = rule.size;
        self.begin(format!("farm at ({x0}, {y0})"));
        self.reserve((x0 - 1, y0 - 1), (x0 + w + 1, y0 + h + 1));
        for (kind, (u, v), facing) in &rule.plan {
            let (pw, ph) = self.size[kind];
            let (u, v, facing) = if turned {
                (w - pw - u, h - ph - v, facing + 128)
            } else {
                (*u, *v, *facing)
            };
            self.put(kind, x0 + u, y0 + v, facing, false);
        }
        self.end();
    }

    fn field(&mut self, (x0, y0): At, (w, h): At) {
        if self.across_the_axis((x0, y0), (w, h)) {
            return;
        }
        let rule = &self.rules.field;
        self.begin(format!("field at ({x0}, {y0}), {w} x {h}"));
        self.reserve((x0 - 1, y0 - 1), (x0 + w + 1, y0 + h + 1));
        let gates_west_east = self.below(2) == 1;
        let ploughed = self.chance(rule.ploughed);
        // North, south, west, east.
        let sides = [0; 4].map(|_| {
            if self.chance(rule.fence) {
                "fence"
            } else {
                "hedge"
            }
        });
        let gate = |length: i32| {
            let first = (length - rule.gate) / 2;
            first..first + rule.gate
        };
        for y in 0..h {
            for x in 0..w {
                let (on_x, on_y) = (x == 0 || x == w - 1, y == 0 || y == h - 1);
                if !on_x && !on_y {
                    continue;
                }
                if on_x && on_y && self.chance(rule.corner_tree) {
                    let t = self.turn();
                    if self.put("broadleaf", x0 + x, y0 + y, t, false) {
                        continue;
                    }
                }
                let in_gate = if gates_west_east {
                    on_x && gate(h).contains(&y)
                } else {
                    on_y && gate(w).contains(&x)
                };
                if in_gate {
                    continue;
                }
                let side = if on_y {
                    usize::from(y != 0)
                } else {
                    2 + usize::from(x != 0)
                };
                let along = if on_y { 0 } else { 64 };
                self.put(sides[side], x0 + x, y0 + y, along, false);
            }
        }
        // A plot placed by hand may lie over a road or rock: that ground is not ploughed.
        let grass = (y0 + 1..y0 + h - 1).all(|y| {
            (x0 + 1..x0 + w - 1).all(|x| {
                self.on(x, y) && self.rules.ground.contains(&self.ground.names[self.i(x, y)])
            })
        });
        if ploughed && grass {
            // From gate to gate: a plough turns as seldom as it can, and drives in where the hedge is open.
            self.ploughed
                .push(((x0 + 1, y0 + 1), (w - 2, h - 2), gates_west_east));
            // The furrows of the image run the same way: a mirror and a half turn keep a line level or upright.
            let plot = (w - 2, h - 2);
            let turned = self.image((x0 + 1, y0 + 1), plot);
            if self.symmetric() && turned != (x0 + 1, y0 + 1) {
                self.ploughed.push((turned, plot, gates_west_east));
            }
        }
        self.end();
    }

    fn wood(&mut self, (cx, cy): At, r: i32, name: &str) {
        let rule = &self.rules.wood;
        let Some(mix) = self.rules.woods.iter().find(|w| w.name == name) else {
            return;
        };
        self.begin(format!("{name} wood at ({cx}, {cy}), radius {r}"));
        // From the middle out, so the heart is closed before the rim is tried.
        let mut cells: Vec<(i32, i32, i32)> = Vec::new();
        for dy in -r..=r {
            for dx in -r..=r {
                let d = dx * dx + dy * dy;
                if d <= r * r {
                    cells.push((d, cy + dy, cx + dx));
                }
            }
        }
        cells.sort_unstable();
        for (d, y, x) in cells {
            let out = d * 1000 / (r * r);
            let roll = self.below(1000);
            let t = self.turn();
            if !self.open(x, y) {
                continue;
            }
            let heart = out <= rule.heart;
            let mut chance = rule.heart_chance;
            if heart && self.lump(x, y) < rule.clearing {
                chance = rule.rim_chance / 2;
            }
            if !heart {
                chance -= ((rule.heart_chance - rule.rim_chance) * (out - rule.heart))
                    .div_euclid(1000 - rule.heart);
                chance += (rule.lump * (self.lump(x, y) - 500)).div_euclid(500);
            }
            if roll >= chance {
                continue;
            }
            let kind = self.pick(if heart { &mix.heart } else { &mix.rim });
            self.put(&kind, x, y, t, false);
        }
        self.end();
    }

    fn copse(&mut self, (cx, cy): At) {
        let rule = &self.rules.copse;
        let r = rule.radius;
        self.begin(format!("copse at ({cx}, {cy})"));
        for y in cy - r..=cy + r {
            for x in cx - r..=cx + r {
                let d = (x - cx) * (x - cx) + (y - cy) * (y - cy);
                let stands = self.chance(rule.chance);
                let t = self.turn();
                if d > r * r || (d > 0 && !stands) || !self.open(x, y) {
                    continue;
                }
                let kind = self.pick(&rule.kinds);
                self.put(&kind, x, y, t, false);
            }
        }
        self.end();
    }

    fn road(&self, x: i32, y: i32) -> bool {
        self.on(x, y) && self.ground.is(self.i(x, y), &["road", "bridge"])
    }

    /// The number of road cells in a row through a cell of road.
    fn road_length(&self, (x, y): At, (dx, dy): At) -> i32 {
        let mut cells = 1;
        for sign in [1, -1] {
            let mut k = 1;
            while self.road(x + dx * sign * k, y + dy * sign * k) {
                k += 1;
            }
            cells += k - 1;
        }
        cells
    }

    /// The direction a road runs in, for every cell of a road and of the line it would follow on: along x or along y
    /// (none where it is as wide as it is long).
    fn tracks(&self) -> Vec<Option<At>> {
        let n = self.ground.names.len();
        let mut track: Vec<Option<At>> = vec![None; n];
        for (i, track) in track.iter_mut().enumerate() {
            let (x, y) = self.at(i);
            if self.road(x, y) {
                let along_x = self.road_length((x, y), (1, 0));
                *track = match along_x.cmp(&self.road_length((x, y), (0, 1))) {
                    Ordering::Greater => Some((1, 0)),
                    Ordering::Less => Some((0, 1)),
                    Ordering::Equal => None,
                };
            }
        }
        for i in 0..n {
            let (x, y) = self.at(i);
            let Some((dx, dy)) = track[i].filter(|_| self.road(x, y)) else {
                continue;
            };
            for sign in [1, -1] {
                if self.road(x + dx * sign, y + dy * sign) {
                    continue;
                }
                for k in 1..=self.rules.road_hedge.past {
                    let (a, b) = (x + dx * sign * k, y + dy * sign * k);
                    if !self.on(a, b)
                        || !self.rules.ground.contains(&self.ground.names[self.i(a, b)])
                    {
                        break;
                    }
                    track[self.i(a, b)] = Some((dx, dy));
                }
            }
        }
        track
    }

    /// Hedges on both sides of every road, and of the line it would follow on.
    fn road_hedges(&mut self) {
        let rule = &self.rules.road_hedge;
        let track = self.tracks();
        let from_track = self.ground.distance(|i| track[i].is_some());
        self.begin("hedges along the roads".to_owned());
        for (i, &d) in from_track.iter().enumerate() {
            if d != rule.offset {
                continue;
            }
            let (x, y) = self.at(i);
            let beside = |(ox, oy): At, way: At| {
                [(x + ox, y + oy), (x - ox, y - oy)]
                    .iter()
                    .any(|&(a, b)| self.on(a, b) && track[self.i(a, b)] == Some(way))
            };
            let along_y = beside((rule.offset, 0), (0, 1));
            let along_x = beside((0, rule.offset), (1, 0));
            if !(along_x || along_y) || !self.open(x, y) {
                continue;
            }
            let (mut step, side) = if along_y {
                (y, self.ground.h)
            } else {
                (x, self.ground.w)
            };
            // The gaps of the hedge must fall on the same cells in both halves.
            let (flips_x, flips_y) = self.map.symmetry.flips();
            if (along_y && flips_y) || (!along_y && flips_x) {
                step = step.min(side - 1 - step);
            }
            if step % (rule.run + rule.gap) >= rule.run {
                continue;
            }
            let kind = if self.chance(rule.sapling) {
                "sapling"
            } else {
                "hedge"
            };
            self.put(kind, x, y, if along_y { 64 } else { 0 }, false);
        }
        self.end();
    }

    /// Loose rock at the foot of the rock ground.
    fn foot(&mut self) {
        let rule = &self.rules.foot;
        let from_rock = self.ground.distance(|i| self.ground.is(i, &["rock"]));
        self.begin("loose rock at the foot of the rock ground".to_owned());
        for (i, &d) in from_rock.iter().enumerate() {
            if d != 1 && d != 2 {
                continue;
            }
            let (x, y) = self.at(i);
            let stands = self.chance(if d == 1 { rule.near } else { rule.far });
            let mut t = self.turn();
            if self.lump(x, y) >= rule.lump || !stands || !self.open(x, y) {
                continue;
            }
            let kind = self.pick(&rule.kinds);
            if kind == "rock_large" {
                t = t / 64 * 64;
            }
            if !self.put(&kind, x, y, t, false) {
                self.put("rock_small", x, y, t, false);
            }
        }
        self.end();
    }

    // ---- where the seed puts them ----------------------------------------------------------

    /// Per mille of the cells that are open.
    fn share(&self, cells: impl Iterator<Item = At>) -> i32 {
        let (mut open, mut all) = (0, 0);
        for (x, y) in cells {
            all += 1;
            open += i32::from(self.open(x, y));
        }
        open * 1000 / all
    }

    /// The best of `tries` places, when its score is at least `least`; the first of equals.
    fn best<T>(&mut self, least: i32, mut one: impl FnMut(&mut Self) -> (i32, T)) -> Option<T> {
        let mut best: Option<(i32, T)> = None;
        for _ in 0..self.rules.tries {
            let (score, place) = one(self);
            if score >= least && best.as_ref().is_none_or(|b| score > b.0) {
                best = Some((score, place));
            }
        }
        best.map(|b| b.1)
    }

    /// How many groups of a kind the seed places.
    fn count(&self, per_10000: u64) -> u64 {
        let area = self
            .ground
            .names
            .iter()
            .filter(|t| self.rules.ground.contains(t))
            .count() as u64;
        let whole = (per_10000 * area * self.map.seeded + 5_000_000) / 10_000_000;
        whole / if self.symmetric() { 2 } else { 1 }
    }

    fn seeded_farms(&mut self) -> Vec<At> {
        let rule = &self.rules.farm;
        let (w, h) = (self.ground.w, self.ground.h);
        let (fw, fh) = rule.size;
        let mut farms: Vec<At> = Vec::new();
        for _ in 0..self.count(self.rules.per_10000.farms) {
            let place = self.best(1000, |s| {
                let at = (s.below(w - fw), s.below(h - fh));
                let turned = s.below(2) == 1;
                if farms.iter().any(|&f| apart(at, f) < rule.apart)
                    || s.across_the_axis(at, (fw, fh))
                {
                    return (0, (at, turned));
                }
                let cells = plot((fw, fh)).map(|(a, b)| (at.0 + a, at.1 + b));
                (s.share(cells), (at, turned))
            });
            if let Some((at, turned)) = place {
                self.farm(at, turned);
                farms.push(at);
                if self.symmetric() {
                    farms.push(self.image(at, (fw, fh)));
                }
            }
        }
        farms
    }

    fn seeded_fields(&mut self, farms: &[At]) {
        let rules = self.rules;
        let rule = &rules.field;
        let (w, h) = (self.ground.w, self.ground.h);
        for _ in 0..self.count(rules.per_10000.fields) {
            let place = self.best(1, |s| {
                let fw = rule.width.0 + s.below(rule.width.1 - rule.width.0 + 1);
                let fh = rule.height.0 + s.below(rule.height.1 - rule.height.0 + 1);
                let at = (s.below(w - fw), s.below(h - fh));
                let place = (at, (fw, fh));
                let border = plot((fw, fh))
                    .filter(|&(a, b)| a == 0 || a == fw - 1 || b == 0 || b == fh - 1)
                    .map(|(a, b)| (at.0 + a, at.1 + b));
                let share = s.share(border);
                let whole = plot((fw, fh)).all(|(a, b)| {
                    let i = s.i(at.0 + a, at.1 + b);
                    rules.ground.contains(&s.ground.names[i]) && !s.reserved[i]
                });
                if !whole || share < rule.least_free || s.across_the_axis(at, (fw, fh)) {
                    return (0, place);
                }
                let away = farms.iter().map(|&f| apart(at, f)).fold(20, i32::min);
                (1000 + share - rule.near_farm * away, place)
            });
            if let Some((at, size)) = place {
                self.field(at, size);
            }
        }
    }

    fn seeded_woods(&mut self) {
        let rules = self.rules;
        let rule = &rules.wood;
        let (w, h) = (self.ground.w, self.ground.h);
        let mut woods: Vec<(At, i32)> = Vec::new();
        for turn in 0..self.count(rules.per_10000.woods) {
            let place = self.best(rule.least_free, |s| {
                let r = rule.radius.0 + s.below(rule.radius.1 - rule.radius.0 + 1);
                let (x, y) = (s.below(w), s.below(h));
                let too_near = |&((a, b), q): &(At, i32)| {
                    (x - a) * (x - a) + (y - b) * (y - b) < (r + q + rule.apart).pow(2)
                };
                if woods.iter().any(too_near) {
                    return (0, ((x, y), r));
                }
                let cells = plot((2 * r + 1, 2 * r + 1))
                    .map(|(a, b)| (a - r, b - r))
                    .filter(|&(a, b)| a * a + b * b <= r * r)
                    .map(|(a, b)| (x + a, y + b));
                (s.share(cells), ((x, y), r))
            });
            if let Some((at, r)) = place {
                let kind = &rules.woods[turn as usize % rules.woods.len()].name;
                self.wood(at, r, kind);
                woods.push((at, r));
                if self.symmetric() {
                    woods.push((self.image(at, (1, 1)), r));
                }
            }
        }
    }

    fn seeded_copses(&mut self) {
        let rules = self.rules;
        let (w, h) = (self.ground.w, self.ground.h);
        let r = rules.copse.radius + 1;
        for _ in 0..self.count(rules.per_10000.copses) {
            let place = self.best(rules.copse.least_free, |s| {
                let (x, y) = (s.below(w), s.below(h));
                let cells = plot((2 * r + 1, 2 * r + 1)).map(|(a, b)| (x + a - r, y + b - r));
                (s.share(cells), (x, y))
            });
            if let Some(at) = place {
                self.copse(at);
            }
        }
    }

    /// Places every group of the map.
    pub fn run(mut self) -> Scatter<'a> {
        let map = self.map;
        self.yard_copses();
        for group in &map.by_hand {
            match group {
                ByHand::Wood(at, r, kind) => self.wood(*at, *r, kind),
                ByHand::Copse(at) => self.copse(*at),
                ByHand::Field(at, size) => self.field(*at, *size),
                ByHand::Farm(at, turned) => self.farm(*at, *turned),
            }
        }
        if map.seeded > 0 {
            self.road_hedges();
            let farms = self.seeded_farms();
            self.seeded_fields(&farms);
            self.foot();
            self.seeded_woods();
            self.seeded_copses();
        }
        self
    }

    /// The text of the props file.
    pub fn render(&self) -> String {
        let mut out = format!(
            "// The props of the map {} (WP11.14g, docs/rules/props.md \"Props on the maps\"). Written by\n\
             //   cargo run -p sf_headless --example gen_map_props\n\
             // from assets/design/map_props.ron: change the rules there, not this file (a test compares the two).\n\
             (\n",
            self.map.map
        );
        out.push_str("    props: [\n");
        let mut groups = self.groups.iter().peekable();
        for (i, p) in self.props.iter().enumerate() {
            if let Some((name, _)) = groups.next_if(|g| g.1 == i) {
                let _ = writeln!(out, "        // {name}");
            }
            let _ = writeln!(
                out,
                "        (def: \"{}\", cell: ({}, {}), facing: {}),",
                p.kind, p.x, p.y, p.facing
            );
        }
        out.push_str("    ],\n    ploughed: [\n");
        for ((x, y), (w, h), along_x) in &self.ploughed {
            let _ = writeln!(
                out,
                "        (cell: ({x}, {y}), size: ({w}, {h}), along_x: {along_x}),"
            );
        }
        out.push_str("    ],\n)\n");
        out
    }
}

/// The cells of a plot of this size, from (0, 0).
fn plot((w, h): At) -> impl Iterator<Item = At> {
    (0..w).flat_map(move |a| (0..h).map(move |b| (a, b)))
}

/// The Chebyshev distance of two cells.
fn apart(a: At, b: At) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

/// Every starting object of the match files, each once.
pub fn objects_of(assets: &Path, matches: &[String]) -> Result<Vec<Object>, String> {
    let units = UnitDefs::embedded();
    let mut out = Vec::new();
    for name in matches {
        let path = assets.join("matches").join(format!("{name}.ron"));
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let def = MissionDef::from_ron(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        for o in def.players.iter().flat_map(|p| &p.objects) {
            let (w, h) = units
                .unit(&o.role)
                .and_then(|u| u.footprint.as_ref())
                .map_or((1, 1), |f| (i32::from(f.width), i32::from(f.height)));
            let object = Object {
                x: o.cell.0 as i32,
                y: o.cell.1 as i32,
                w,
                h,
                centre: o.role == "construction_center",
            };
            if !out.contains(&object) {
                out.push(object);
            }
        }
    }
    Ok(out)
}

/// Reads the rules under `assets`.
pub fn load_rules(assets: &Path) -> Result<Rules, String> {
    let path = assets.join(RULES);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Rules::from_ron(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The scatter of one map of the rules, from the files under `assets`.
pub fn scatter<'a>(
    assets: &Path,
    rules: &'a Rules,
    map: &'a MapRule,
) -> Result<Scatter<'a>, String> {
    let dir = assets.join("maps").join(&map.map);
    let at = |e: String| format!("map {}: {e}", map.map);
    let ground = Ground::of(&Map::load(&dir).map_err(|e| at(e.to_string()))?).map_err(at)?;
    let objects = objects_of(assets, &map.matches)?;
    Ok(Scatter::new(rules, map, ground, objects).map_err(at)?.run())
}

fn main() {
    let check = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--check") => true,
        Some(_) => {
            eprintln!("usage: gen_map_props [--check]");
            std::process::exit(2);
        }
    };
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let rules = load_rules(&assets).expect("the rules");
    let mut same = true;
    for map in &rules.maps {
        let done = scatter(&assets, &rules, map).expect("a map");
        let path = assets.join("maps").join(&map.map).join(&map.file);
        let text = done.render();
        let name = format!("maps/{}/{}", map.map, map.file);
        if check {
            let equal = std::fs::read_to_string(&path).is_ok_and(|t| t == text);
            println!("{name}: {}", if equal { "the same" } else { "DIFFERS" });
            same &= equal;
        } else {
            std::fs::write(&path, text).expect("write the props file");
            println!(
                "{name}: {} props in {} groups, {} routes kept open",
                done.props.len(),
                done.groups.len(),
                done.routes.len()
            );
        }
    }
    if !same {
        std::process::exit(1);
    }
}
