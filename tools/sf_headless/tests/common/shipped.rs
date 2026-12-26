//! The game's world from the shipped data, and a seat driver that reacts to what stands (WP0.14).
//!
//! Shared by `tests/playable.rs` (and, later, the economy probe of WP15.2b). No tests of its own. A test program
//! that uses it declares it with `#[path = "common/shipped.rs"] mod shipped;`, so the other programs that read
//! `common/mod.rs` do not compile it.
//!
//! The world is the one `sf_game --match` starts with, made through the public API of `sf_headless` (a recorded
//! game with no commands: `GameSpec`, `render_recording`, `Scenario::build_world`), so the unit definitions are
//! the shipped `assets/config/unit_defs.ron` and every other rule is the shipped config compiled into the build.
//! The computer opponents are `sf_ai::match_ais` with the shipped profiles, as the game's sim thread has them.
//!
//! The driver plays a seat the way a player does, by state and never by tick number: "when no structure of mine
//! is going up and the credits allow, put up the next structure of the walk", "when a factory is idle, queue the
//! next unit". The walk over the tech tree comes from the definitions (`requires`), so a new role is covered with
//! no edit here.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use sf_ai::Ai;
use sf_data::map::Map;
use sf_data::mission::MissionDef;
use sf_data::units::{BuildingFunction, Faction, SimBuildingDef, UnitDefs};
use sf_headless::scenario::{GameSpec, Scenario, render_recording};
use sf_headless::tournament::GAME_SPEED_RAW;
use sf_math::Fx;
use sf_sim::{Cell, Command, EntityId, Kind, PlacementError, PlacementPreview, PlayerId, World};

/// The shipped assets, absolute.
pub fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets")
        .canonicalize()
        .expect("the assets directory")
}

/// The shipped unit definitions, read from the files (as the game reads them).
pub fn defs() -> UnitDefs {
    let assets = assets();
    UnitDefs::load(&assets.join("config"), &assets).expect("the shipped unit definitions load")
}

/// The match files under `assets/matches`, sorted by name.
pub fn match_files() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(assets().join("matches"))
        .expect("assets/matches")
        .map(|e| e.expect("a directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "ron"))
        .collect();
    files.sort();
    files
}

/// A match being played: the world, the match file it came from and the computer opponents.
pub struct Game {
    pub world: Box<World>,
    pub def: MissionDef,
    pub defs: UnitDefs,
    pub ais: Vec<Ai>,
}

/// Reads a match file.
pub fn read_match(path: &Path) -> MissionDef {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    MissionDef::from_ron(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The game's world for the match at `match_path` (a shipped file or a scratch one that names a shipped map), on
/// the shipped assets, after its first tick, with the computer opponents of the file when `with_ais`.
pub fn game(match_path: &Path, with_ais: bool) -> Game {
    game_at(match_path, with_ais, sf_bridge::Difficulty::Normal)
}

/// [`game`] at a level of a campaign mission, as a record of such a game is loaded (WP12.8-9).
pub fn game_at(match_path: &Path, with_ais: bool, level: sf_bridge::Difficulty) -> Game {
    let assets = assets();
    let def = sf_bridge::with_difficulty(&read_match(match_path), level);
    let map_dir = assets.join("maps").join(&def.map);
    let map = Map::load(&map_dir).unwrap_or_else(|e| panic!("{}: {e}", map_dir.display()));
    let cells = map.size_in_cells();
    let spec = GameSpec {
        assets: assets.to_string_lossy().into_owned(),
        match_path: match_path.to_string_lossy().into_owned(),
        speed_raw: GAME_SPEED_RAW,
        ai_level: level.tag().map(str::to_owned),
        props: None,
    };
    let text = render_recording(&def.name, def.seed, cells, &spec, 1, &[]).expect("a record");
    let scenario = Scenario::load_text(&assets.join("playable.ron"), &text)
        .unwrap_or_else(|e| panic!("{}: {e}", match_path.display()));
    let world = Box::new(
        scenario
            .build_world()
            .unwrap_or_else(|e| panic!("{}: {e}", match_path.display())),
    );
    let defs = defs();
    let ais = if with_ais {
        sf_ai::match_ais(&def, &defs, def.seed, &|name| {
            std::fs::read_to_string(assets.join("ai").join(format!("{name}.ron")))
                .map_err(|e| e.to_string())
        })
        .expect("the computer opponents of the match")
    } else {
        Vec::new()
    };
    Game {
        world,
        def,
        defs,
        ais,
    }
}

impl Game {
    /// One tick: the computer opponents think when they are due (as the game's sim thread does), the commands
    /// `seat` gives are scheduled for this tick, then the world steps.
    pub fn step(&mut self, seat: Option<(PlayerId, &[Command])>) {
        let now = self.world.tick();
        let mut wanted = Vec::new();
        for ai in &mut self.ais {
            if ai.due(now) {
                wanted.clear();
                ai.think(&self.world, &mut wanted);
                for command in wanted.drain(..) {
                    self.world
                        .schedule(now, ai.player(), command)
                        .expect("an AI command is scheduled");
                }
            }
        }
        if let Some((player, commands)) = seat {
            for command in commands {
                self.world
                    .schedule(now, player, command.clone())
                    .expect("a seat command is scheduled");
            }
        }
        self.world.step();
    }

    /// The faction of `player` in the match file.
    pub fn faction(&self, player: PlayerId) -> Faction {
        self.def
            .players
            .iter()
            .find(|p| p.id == player.0)
            .map(|p| p.faction)
            .expect("a player of the match")
    }

    /// The role name of `kind`, for messages.
    pub fn name(&self, kind: Kind) -> String {
        name(&self.defs, kind)
    }
}

/// The role name of `kind`, for messages.
pub fn name(defs: &UnitDefs, kind: Kind) -> String {
    defs.unit_by_kind(kind.0)
        .map_or_else(|| format!("kind {}", kind.0), |u| u.id.clone())
}

// --- What a seat has ----------------------------------------------------------------------------------------

/// The entities of `player` of `kind`, ascending by slot.
pub fn owned(world: &World, player: PlayerId, kind: Kind) -> Vec<EntityId> {
    world
        .snapshot()
        .iter()
        .filter(|v| v.owner == player && v.kind == kind)
        .map(|v| v.id)
        .collect()
}

/// The standing structures of `player` of `kind` (complete, with hit points).
pub fn standing(world: &World, player: PlayerId, kind: Kind) -> Vec<EntityId> {
    owned(world, player, kind)
        .into_iter()
        .filter(|&id| world.stands(id))
        .collect()
}

/// Whether a structure of `player` is under construction.
pub fn building_now(world: &World, player: PlayerId) -> bool {
    let snapshot = world.snapshot();
    world
        .constructions()
        .any(|(id, _)| snapshot.get(id).is_some_and(|v| v.owner == player))
}

/// The power the standing structures of `player` make minus what they use, by their definitions. (The world's
/// own count, `World::power_of`, is taken at the start of a step, so it misses a plant that completed in the last
/// one, and the driver would buy a second.)
pub fn power_left(world: &World, defs: &UnitDefs, player: PlayerId) -> i64 {
    world
        .snapshot()
        .iter()
        .filter(|v| v.owner == player && world.stands(v.id))
        .filter_map(|v| defs.sim_building(v.kind.0))
        .map(|b| i64::from(b.power))
        .sum()
}

/// The whole cells in `x` (rounded down).
fn whole_cells(x: Fx) -> i64 {
    x.raw() / Fx::from_int(1).raw()
}

// --- The tech tree ------------------------------------------------------------------------------------------

/// The structures `faction` can buy (a price, the faction's bit, not the base anchor), ascending by kind.
pub fn buyable_structures(defs: &UnitDefs, faction: Faction) -> Vec<&SimBuildingDef> {
    defs.sim_buildings()
        .iter()
        .filter(|b| b.cost.is_some() && b.factions & faction.bit() != 0)
        .filter(|b| b.function != BuildingFunction::Anchor)
        .collect()
}

/// The units `faction` can buy from a factory (a price and a factory function), ascending by kind.
pub fn buyable_units(defs: &UnitDefs, faction: Faction) -> Vec<Kind> {
    defs.sim_units()
        .iter()
        .filter(|u| u.cost.is_some() && u.produced_by.is_some() && u.available_to(faction))
        .map(|u| Kind(u.kind))
        .collect()
}

/// The walk over the tech tree: the structures of `wanted` and every buyable structure they need, each after the
/// structures it requires (depth first over `requires`, ties by kind). A requirement that cannot be bought (the
/// construction centre) is left out: the seat starts with it.
pub fn tech_walk(defs: &UnitDefs, faction: Faction, wanted: &[Kind]) -> Vec<Kind> {
    fn visit(
        kind: u16,
        buyable: &BTreeMap<u16, &SimBuildingDef>,
        seen: &mut BTreeSet<u16>,
        order: &mut Vec<Kind>,
    ) {
        let Some(b) = buyable.get(&kind) else {
            return;
        };
        if !seen.insert(kind) {
            return;
        }
        for &r in &b.requires {
            visit(r, buyable, seen, order);
        }
        order.push(Kind(kind));
    }
    let buyable: BTreeMap<u16, &SimBuildingDef> = buyable_structures(defs, faction)
        .into_iter()
        .map(|b| (b.kind, b))
        .collect();
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    for k in wanted {
        visit(k.0, &buyable, &mut seen, &mut order);
    }
    order
}

/// The buyable structures of `faction` whose function is one of `functions`, ascending by kind.
pub fn structures_with(
    defs: &UnitDefs,
    faction: Faction,
    functions: &[BuildingFunction],
) -> Vec<Kind> {
    buyable_structures(defs, faction)
        .into_iter()
        .filter(|b| functions.contains(&b.function))
        .map(|b| Kind(b.kind))
        .collect()
}

// --- Where to build -----------------------------------------------------------------------------------------

/// A site for `kind` near the anchors of `player` that the game's own rule accepts
/// (`World::preview_placement`), with one free cell round the footprint (so no structure covers another's exit
/// or dock), off the rectangles of `avoid`, and that `accept` likes. The site nearest to the first anchor wins;
/// ties by row, then column. With `early` a site whose only fault is a missing prerequisite counts too (to reserve
/// it before the prerequisite stands).
pub fn site(
    world: &World,
    defs: &UnitDefs,
    player: PlayerId,
    kind: Kind,
    accept: &dyn Fn(&PlacementPreview) -> bool,
    avoid: &[Rect],
    early: bool,
) -> Option<Cell> {
    let b = defs.sim_building(kind.0)?;
    let (fw, fh) = (i64::from(b.footprint.0), i64::from(b.footprint.1));
    let (map_w, map_h) = world.map_size();
    let (map_w, map_h) = (i64::from(map_w), i64::from(map_h));
    let snapshot = world.snapshot();
    let anchors: Vec<(i64, i64, i64, i64, i64)> = defs
        .sim_buildings()
        .iter()
        .filter(|a| a.function == BuildingFunction::Anchor)
        .flat_map(|a| {
            standing(world, player, Kind(a.kind))
                .into_iter()
                .map(move |id| (id, whole_cells(a.build_radius)))
        })
        .filter_map(|(id, radius)| {
            snapshot.get(id)?;
            let cell = world.cell_of(id)?;
            let f = world.footprint_of(id)?;
            Some((
                i64::from(cell.x),
                i64::from(cell.y),
                i64::from(f.width),
                i64::from(f.height),
                radius,
            ))
        })
        .collect();
    let &(ax, ay, aw, ah, _) = anchors.first()?;
    let mut candidates = Vec::new();
    for &(x0, y0, w0, h0, r) in &anchors {
        for y in (y0 - r - fh)..=(y0 + h0 + r) {
            for x in (x0 - r - fw)..=(x0 + w0 + r) {
                if x < 0 || y < 0 || x + fw > map_w || y + fh > map_h {
                    continue;
                }
                // Doubled centres, so the distance stays whole.
                let dx = (2 * x + fw) - (2 * ax + aw);
                let dy = (2 * y + fh) - (2 * ay + ah);
                candidates.push((dx * dx + dy * dy, y, x));
            }
        }
    }
    candidates.sort_unstable();
    candidates.dedup();
    let occupied_round = |x: i64, y: i64| {
        ((y - 1)..=(y + fh)).any(|cy| {
            ((x - 1)..=(x + fw)).any(|cx| {
                cx >= 0
                    && cy >= 0
                    && cx < map_w
                    && cy < map_h
                    && world.is_occupied(Cell::new(cx as u32, cy as u32))
            })
        })
    };
    let overlaps = |x: i64, y: i64| {
        avoid
            .iter()
            .any(|&(rx, ry, rw, rh)| x < rx + rw && rx < x + fw && y < ry + rh && ry < y + fh)
    };
    candidates.into_iter().find_map(|(_, y, x)| {
        if occupied_round(x, y) || overlaps(x, y) {
            return None;
        }
        let cell = Cell::new(x as u32, y as u32);
        let preview = world.preview_placement(kind, cell, player);
        let fits = match preview.verdict {
            Ok(()) => true,
            Err(PlacementError::MissingPrerequisite(_)) => early,
            Err(_) => false,
        };
        (fits && accept(&preview)).then_some(cell)
    })
}

/// A rectangle of cells: x, y, width, height.
pub type Rect = (i64, i64, i64, i64);

// --- The seat driver ----------------------------------------------------------------------------------------

/// A structure the driver could not put up, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stuck {
    /// No site within reach that the game accepts.
    NoSite(Kind),
}

/// A demand on the site of one kind (the shipyard on the shore): the kind and the test.
pub type Demand = (Kind, fn(&World, &PlacementPreview) -> bool);

/// Puts up structures for one seat, one at a time, in the order of a tech walk. Before a structure that uses
/// power it puts up a power plant when the power left would go below zero. It starts a structure only when
/// nothing of the seat is going up and the credits cover the price.
pub struct Builder {
    pub player: PlayerId,
    pub faction: Faction,
    /// What should stand, in the order of the walk.
    pub walk: Vec<Kind>,
    /// Sites with a special demand.
    pub demands: Vec<Demand>,
    /// (tick the command was sent, kind, cell) of every structure ordered.
    pub ordered: Vec<(u64, Kind, Cell)>,
    /// What could not be put up.
    pub stuck: Vec<Stuck>,
    /// The sites of the kinds with a demand, found on the first tick and kept free of everything else (with one
    /// cell round them): the shore is short, and the vessel factory comes late in the tree.
    pub reserved: Option<Vec<(Kind, Cell)>>,
    /// The tick of the last order; nothing new is sent for two ticks after it.
    last: Option<u64>,
}

impl Builder {
    pub fn new(player: PlayerId, faction: Faction, walk: Vec<Kind>) -> Builder {
        Builder {
            player,
            faction,
            walk,
            demands: Vec::new(),
            ordered: Vec::new(),
            stuck: Vec::new(),
            reserved: None,
            last: None,
        }
    }

    /// The first structure of the walk that does not stand yet (and is not given up), if any.
    pub fn next(&self, world: &World) -> Option<Kind> {
        self.walk.iter().copied().find(|&k| {
            standing(world, self.player, k).is_empty() && !self.stuck.contains(&Stuck::NoSite(k))
        })
    }

    /// Whether every structure of the walk stands.
    pub fn done(&self, world: &World) -> bool {
        self.walk
            .iter()
            .all(|&k| !standing(world, self.player, k).is_empty())
    }

    /// The commands of this tick (appended to `out`).
    pub fn think(&mut self, world: &World, defs: &UnitDefs, out: &mut Vec<Command>) {
        let now = world.tick().0;
        if self.reserved.is_none() {
            let mut reserved = Vec::new();
            for &(kind, demand) in &self.demands {
                let accept = |p: &PlacementPreview| demand(world, p);
                if let Some(cell) = site(world, defs, self.player, kind, &accept, &[], true) {
                    reserved.push((kind, cell));
                }
            }
            self.reserved = Some(reserved);
        }
        if self.last.is_some_and(|t| now < t + 2) || building_now(world, self.player) {
            return;
        }
        let Some(mut kind) = self.next(world) else {
            return;
        };
        let Some(b) = defs.sim_building(kind.0) else {
            return;
        };
        if b.power < 0
            && power_left(world, defs, self.player) + i64::from(b.power) < 0
            && let Some(&plant) =
                structures_with(defs, self.faction, &[BuildingFunction::PowerPlant]).first()
        {
            kind = plant;
        }
        let cost = defs
            .sim_building(kind.0)
            .and_then(|b| b.cost)
            .map_or(0, u64::from);
        if world.credits(self.player) < cost {
            return;
        }
        let demand = self
            .demands
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, d)| *d);
        let accept = |p: &PlacementPreview| demand.is_none_or(|d| d(world, p));
        let reserved = self.reserved.as_deref().unwrap_or(&[]);
        let own = reserved.iter().find(|(k, _)| *k == kind).map(|&(_, c)| c);
        let avoid: Vec<Rect> = reserved
            .iter()
            .filter(|(k, _)| *k != kind)
            .filter_map(|&(k, c)| {
                let (w, h) = defs.sim_building(k.0)?.footprint;
                Some((
                    i64::from(c.x) - 1,
                    i64::from(c.y) - 1,
                    i64::from(w) + 2,
                    i64::from(h) + 2,
                ))
            })
            .collect();
        let found = own
            .filter(|&c| {
                let p = world.preview_placement(kind, c, self.player);
                p.verdict.is_ok() && accept(&p)
            })
            .or_else(|| site(world, defs, self.player, kind, &accept, &avoid, false));
        match found {
            Some(cell) => {
                out.push(Command::BuildStructure { kind, cell });
                self.ordered.push((now, kind, cell));
                self.last = Some(now);
            }
            None => self.stuck.push(Stuck::NoSite(kind)),
        }
    }
}

/// The factories of `player` that stand, with their building function, ascending by slot.
pub fn factories(
    world: &World,
    defs: &UnitDefs,
    player: PlayerId,
) -> Vec<(EntityId, BuildingFunction)> {
    world
        .snapshot()
        .iter()
        .filter(|v| v.owner == player && world.stands(v.id))
        .filter_map(|v| {
            let f = defs.sim_building(v.kind.0)?.function;
            matches!(
                f,
                BuildingFunction::InfantryFactory
                    | BuildingFunction::VehicleFactory
                    | BuildingFunction::VesselFactory
            )
            .then_some((v.id, f))
        })
        .collect()
}

/// Whether the structures `kind` requires all stand for `player`.
pub fn requirements_stand(world: &World, defs: &UnitDefs, player: PlayerId, kind: Kind) -> bool {
    defs.sim_unit(kind.0).is_some_and(|u| {
        u.requires
            .iter()
            .all(|&r| !standing(world, player, Kind(r)).is_empty())
    })
}

/// The factory function that builds `kind`.
pub fn factory_of(defs: &UnitDefs, kind: Kind) -> Option<BuildingFunction> {
    defs.sim_unit(kind.0)?.produced_by
}
