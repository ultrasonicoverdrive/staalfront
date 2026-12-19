//! Playable invariants on the shipped data (WP0.14, `docs/rules/match.md`, "Playable invariants").
//!
//! The pinned scenarios run on frozen copies of the definitions (the `_defs` directories under `assets/scenarios`), so an edit of the
//! shipped data cannot fail them. These tests run on the shipped definitions, the shipped config and the shipped
//! match files and maps, and they are driven by the data: the roles, the tech tree and the seats come from the
//! files, so a new role or a new match file is covered with no edit here. Nothing is pinned to a tick or a
//! checksum: a balance edit moves the ticks, and only a game that can no longer be won, lost, earned in or built
//! up fails.
//!
//! The seat driver (`common/shipped.rs`) reacts to state ("when nothing of mine is going up and the credits
//! allow, put up the next structure"), never to a tick number.

mod common;
#[path = "common/shipped.rs"]
mod shipped;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use common::TempDir;
use sf_data::map::Map;
use sf_data::units::{BuildingFunction, Faction, UnitDefs};
use sf_math::{Fx, Vec2};
use sf_sim::{
    Command, EntityId, FactoryStatus, Kind, Order, PlacementPreview, PlayerId, TerrainId, Verdict,
    World,
};
use shipped::{
    Builder, Game, Stuck, assets, buyable_structures, buyable_units, factories, factory_of, game,
    match_files, owned, requirements_stand, standing, structures_with, tech_walk,
};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

/// The ticks a won or lost match may take. The shipped normal AI beats the idle seat of `m1_ai` at about 13,000
/// (`crates/sf_game/tests/logic/ai_in_game.rs`); a bound well above leaves room for balance edits.
const MATCH_BOUND: u64 = 20_000;

/// The ticks a seat has to put up a plant and a refinery and then earn: at full power the two take 55 game
/// seconds (1,100 ticks), a harvester trip a few hundred more.
const EARN_BOUND: u64 = 6_000;

/// The ticks the whole tech tree of a faction may take to go up.
const BUILD_BOUND: u64 = 20_000;

/// The ticks every unit of a faction may take to come out, base included.
const PRODUCE_BOUND: u64 = 40_000;

/// The driver sends its army when this many armed units stand idle away from the enemy centre.
const WAVE: usize = 10;

/// How many kinds of armed infantry the driver makes on repeat: the cheapest ones.
const ARMY_KINDS: usize = 2;

/// How near (in cells) to the enemy centre an idle unit is ordered to attack the centre itself.
const NEAR: i32 = 10;

fn match_path(file: &str) -> PathBuf {
    assets().join("matches").join(file)
}

fn center(world: &World, id: EntityId) -> Vec2 {
    world.snapshot().get(id).expect("a live entity").pos
}

fn armed(defs: &UnitDefs, kind: Kind) -> bool {
    defs.sim_unit(kind.0)
        .is_some_and(|u| !u.weapons.is_empty() && u.footprint.is_none())
}

/// The construction centre(s) of `player`, by the anchor function of the definitions.
fn anchors(world: &World, defs: &UnitDefs, player: PlayerId) -> Vec<EntityId> {
    defs.sim_buildings()
        .iter()
        .filter(|b| b.function == BuildingFunction::Anchor)
        .flat_map(|b| owned(world, player, Kind(b.kind)))
        .collect()
}

// --- Won and lost -------------------------------------------------------------------------------------------

/// The human seat of `m1` played by the driver: a plant, a refinery and an infantry factory, every armed unit
/// the factory makes on repeat, and waves of attack-moves to the opponent's construction centre.
#[test]
fn a_shipped_match_can_be_won() {
    let mut g = game(&match_path("m1.ron"), true);
    let faction = g.faction(P0);
    let walk = tech_walk(
        &g.defs,
        faction,
        &structures_with(
            &g.defs,
            faction,
            &[
                BuildingFunction::HarvesterDock,
                BuildingFunction::InfantryFactory,
            ],
        ),
    );
    let mut builder = Builder::new(P0, faction, walk);
    let mut army: Vec<Kind> = buyable_units(&g.defs, faction)
        .into_iter()
        .filter(|&k| {
            factory_of(&g.defs, k) == Some(BuildingFunction::InfantryFactory) && armed(&g.defs, k)
        })
        .collect();
    army.sort_by_key(|k| (g.defs.sim_unit(k.0).and_then(|u| u.cost), k.0));
    army.truncate(ARMY_KINDS);
    assert!(!army.is_empty(), "the infantry factory makes an armed unit");
    let target = *anchors(&g.world, &g.defs, P1)
        .first()
        .expect("the opponent starts with a construction centre");
    let mut set_up = BTreeSet::new();
    let mut waves = 0;
    let mut cmds = Vec::new();
    while g.world.match_result().is_none() && g.world.tick().0 < MATCH_BOUND {
        cmds.clear();
        builder.think(&g.world, &g.defs, &mut cmds);
        // Every infantry factory gets the army on repeat once.
        for (id, f) in factories(&g.world, &g.defs, P0) {
            if f == BuildingFunction::InfantryFactory && set_up.insert(id) {
                for &k in &army {
                    cmds.push(Command::QueueUnit {
                        factory: id,
                        kind: k,
                    });
                }
                cmds.push(Command::SetRepeat {
                    factory: id,
                    on: true,
                });
            }
        }
        if g.world.tick().0.is_multiple_of(20) && g.world.is_alive(target) {
            let goal = center(&g.world, target);
            let idle: Vec<(EntityId, Vec2)> = g
                .world
                .snapshot()
                .iter()
                .filter(|v| v.owner == P0 && armed(&g.defs, v.kind))
                .filter(|v| g.world.order_of(v.id) == Some(Order::Idle))
                .map(|v| (v.id, v.pos))
                .collect();
            let near = Fx::from_int(NEAR);
            let (close, far): (Vec<_>, Vec<_>) = idle
                .into_iter()
                .partition(|(_, p)| (p.x - goal.x).abs() < near && (p.y - goal.y).abs() < near);
            if !close.is_empty() {
                cmds.push(Command::Order {
                    ids: close.iter().map(|(id, _)| *id).collect(),
                    order: Order::Attack(target),
                    queued: false,
                });
            }
            if far.len() >= WAVE {
                waves += 1;
                cmds.push(Command::Order {
                    ids: far.iter().map(|(id, _)| *id).collect(),
                    order: Order::AttackMove(goal),
                    queued: false,
                });
            }
        }
        g.step(Some((P0, &cmds)));
    }
    let result = g.world.match_result();
    println!(
        "m1: {result:?} after {} ticks, {waves} waves, structures ordered {:?}",
        g.world.tick().0,
        builder.ordered,
    );
    assert!(builder.stuck.is_empty(), "{:?}", builder.stuck);
    assert_eq!(
        result.map(|r| r.verdict),
        Some(Verdict::Won(P0)),
        "the human seat of m1 wins within {MATCH_BOUND} ticks"
    );
}

/// The human seat of `m1_ai` does nothing; the shipped normal AI on the other seat defeats it.
#[test]
fn a_shipped_match_can_be_lost() {
    let mut g = game(&match_path("m1_ai.ron"), true);
    assert!(!g.ais.is_empty(), "m1_ai has a computer opponent");
    while g.world.match_result().is_none() && g.world.tick().0 < MATCH_BOUND {
        g.step(None);
    }
    let result = g.world.match_result();
    println!("m1_ai: {result:?} after {} ticks", g.world.tick().0,);
    assert_eq!(
        result.map(|r| r.verdict),
        Some(Verdict::Won(P1)),
        "the idle human seat of m1_ai is defeated within {MATCH_BOUND} ticks"
    );
    assert!(g.world.defeat_tick(P0).is_some());
}

// --- Earning ------------------------------------------------------------------------------------------------

/// What one seat earned from its start state (read through `Debug`, in the messages).
#[derive(Debug)]
#[allow(dead_code)]
struct Earned {
    file: String,
    player: u8,
    start_credits: u64,
    /// The tick the plant and the refinery stood, if they did.
    built_at: Option<u64>,
    /// The lowest credits after that.
    low: Option<u64>,
    credits: u64,
    capacity: u64,
    delivered: u64,
    passed_at: Option<u64>,
    /// What each harvester of the seat does at the end (`World::harvester_of`).
    harvesters: Vec<String>,
}

fn earn(file: &Path, player: PlayerId, start_credits: u64) -> Earned {
    let mut g = game(file, false);
    let faction = g.faction(player);
    let walk = tech_walk(
        &g.defs,
        faction,
        &structures_with(&g.defs, faction, &[BuildingFunction::HarvesterDock]),
    );
    let mut builder = Builder::new(player, faction, walk);
    let mut e = Earned {
        file: file.file_name().unwrap().to_string_lossy().into_owned(),
        player: player.0,
        start_credits,
        built_at: None,
        low: None,
        credits: 0,
        capacity: 0,
        delivered: 0,
        passed_at: None,
        harvesters: Vec::new(),
    };
    let mut delivered_then = 0;
    let mut cmds = Vec::new();
    while g.world.tick().0 < EARN_BOUND {
        cmds.clear();
        builder.think(&g.world, &g.defs, &mut cmds);
        g.step(Some((player, &cmds)));
        let credits = g.world.credits(player);
        if e.built_at.is_none() && builder.done(&g.world) {
            e.built_at = Some(g.world.tick().0);
            delivered_then = g.world.ore_delivered(player);
        }
        if e.built_at.is_some() {
            e.low = Some(e.low.map_or(credits, |l| l.min(credits)));
            if g.world.ore_delivered(player) > delivered_then && Some(credits) > e.low {
                e.passed_at = Some(g.world.tick().0);
                break;
            }
        }
        if !builder.stuck.is_empty() {
            break;
        }
    }
    e.credits = g.world.credits(player);
    e.capacity = g.world.storage_capacity(player);
    e.delivered = g.world.ore_delivered(player);
    for kind in g.world.harvester_kinds().to_vec() {
        for id in owned(&g.world, player, kind) {
            e.harvesters.push(format!("{:?}", g.world.harvester_of(id)));
        }
    }
    e
}

/// Every seat of every shipped match that starts with credits puts up a power plant and a refinery and nothing
/// else, and then ore is delivered and its credits rise above the lowest point after the build.
#[test]
#[ignore = "WP15.2a: refinery storage 4000"]
fn every_seat_can_earn_from_its_start_state() {
    let mut results = Vec::new();
    for file in match_files() {
        let def = shipped::read_match(&file);
        for p in &def.players {
            if p.credits > 0 {
                results.push(earn(&file, PlayerId(p.id), p.credits));
            }
        }
    }
    for r in &results {
        println!("{r:?}");
    }
    assert!(
        !results.is_empty(),
        "a shipped match has a seat with credits"
    );
    let failed: Vec<&Earned> = results.iter().filter(|r| r.passed_at.is_none()).collect();
    assert!(
        failed.is_empty(),
        "seats that did not earn within {EARN_BOUND} ticks: {failed:#?}"
    );
}

// --- Building and producing ---------------------------------------------------------------------------------

/// The id of the shipped terrain type `water`.
fn water() -> TerrainId {
    TerrainId(
        sf_data::terrain::TerrainTypes::embedded()
            .id_of("water")
            .expect("a shipped terrain type water"),
    )
}

/// A vessel factory stands with its exit on the water.
fn exit_on_water(world: &World, p: &PlacementPreview) -> bool {
    p.exit
        .is_some_and(|e| world.terrain_at(e.cell) == Some(water()))
}

/// A start site on the shipped `m1` map for a construction centre from which a vessel factory can be built on the
/// shore: the 4 x 4 centre on buildable cells, a vessel factory site (buildable, its exit cell on water) two cells
/// from it, and of those the site with the most buildable cells within the centre's reach. Found from the map and
/// the definitions, not written down, so a change of the map or a footprint does not need an edit here.
fn shore_site(defs: &UnitDefs) -> (u32, u32) {
    let map = Map::load(&assets().join("maps/m1")).expect("the m1 map");
    let types = sf_data::terrain::TerrainTypes::embedded();
    let layer = map.terrain().expect("m1 has a terrain layer");
    let (w, h) = (layer.width() as i64, layer.height() as i64);
    let id_at = |x: i64, y: i64| {
        (x >= 0 && y >= 0 && x < w && y < h)
            .then(|| layer.get(x as u32, y as u32))
            .flatten()
    };
    let buildable = |x: i64, y: i64| {
        id_at(x, y)
            .and_then(|id| types.get(id))
            .is_some_and(|t| t.buildable)
    };
    let water = types.id_of("water").unwrap();
    let all_buildable = |x: i64, y: i64, fw: i64, fh: i64| {
        (y..y + fh).all(|cy| (x..x + fw).all(|cx| buildable(cx, cy)))
    };
    let anchor = defs
        .sim_buildings()
        .iter()
        .find(|b| b.function == BuildingFunction::Anchor)
        .expect("an anchor role");
    let (cw, ch) = (i64::from(anchor.footprint.0), i64::from(anchor.footprint.1));
    let reach = anchor.build_radius.raw() / Fx::from_int(1).raw();
    let yard = defs
        .sim_buildings()
        .iter()
        .find(|b| b.function == BuildingFunction::VesselFactory)
        .expect("a vessel factory role");
    let (yw, yh) = (i64::from(yard.footprint.0), i64::from(yard.footprint.1));
    let side = sf_bridge::building_side(yard.exit_side.expect("a factory has an exit side"));
    let mut best: Option<(i64, i64, i64)> = None;
    for sy in 0..h {
        for sx in 0..w {
            let (ex, ey) = sf_sim::exit_cell(
                sf_sim::Cell::new(sx as u32, sy as u32),
                sf_sim::Footprint {
                    width: yard.footprint.0,
                    height: yard.footprint.1,
                },
                side,
            );
            if id_at(ex, ey) != Some(water) || !all_buildable(sx, sy, yw, yh) {
                continue;
            }
            // Centres two cells west of the yard, level with it.
            let (x, y) = (sx - 2 - cw, sy);
            if !all_buildable(x, y, cw, ch) {
                continue;
            }
            let room = ((y - reach)..(y + ch + reach))
                .flat_map(|cy| ((x - reach)..(x + cw + reach)).map(move |cx| (cx, cy)))
                .filter(|&(cx, cy)| buildable(cx, cy))
                .count() as i64;
            if best.is_none_or(|(r, _, _)| room > r) {
                best = Some((room, x, y));
            }
        }
    }
    let (_, x, y) = best.expect("m1 has a shore a vessel factory can stand on");
    (x as u32, y as u32)
}

/// A scratch match on the shipped `m1` map: seat 0 of `faction` with only a construction centre at `site` and
/// plenty of credits, seat 1 of the other faction with its shipped centre and nothing else.
fn fixture(dir: &TempDir, faction: Faction, site: (u32, u32)) -> PathBuf {
    let other = match faction {
        Faction::Meridian => Faction::Veyran,
        _ => Faction::Meridian,
    };
    let text = format!(
        r#"(
    name: "playable_{faction:?}",
    map: "m1",
    seed: 1,
    players: [
        (id: 0, faction: {faction:?}, credits: 1000000,
         objects: [(role: "construction_center", cell: ({}, {}))]),
        (id: 1, faction: {other:?}, credits: 0,
         objects: [(role: "construction_center", cell: (72, 14))]),
    ],
)"#,
        site.0, site.1
    );
    let path = dir.join(&format!("playable_{faction:?}.ron"));
    std::fs::write(&path, text).unwrap();
    path
}

/// A builder for `structures` with the vessel factory's shore demand.
fn builder_for(defs: &UnitDefs, faction: Faction, structures: &[Kind]) -> Builder {
    let mut b = Builder::new(P0, faction, tech_walk(defs, faction, structures));
    for k in structures_with(defs, faction, &[BuildingFunction::VesselFactory]) {
        b.demands.push((k, exit_on_water));
    }
    b
}

fn faction_game(dir: &TempDir, faction: Faction) -> Game {
    let defs = shipped::defs();
    game(&fixture(dir, faction, shore_site(&defs)), false)
}

/// Every structure with a price, of both factions, is accepted by the placement rule and completes, in the order
/// of the tech tree, on the shipped map, with the shipped rules.
#[test]
fn every_buildable_structure_of_each_faction_goes_up() {
    let dir = TempDir::new("playable_build");
    for faction in [Faction::Meridian, Faction::Veyran] {
        let mut g = faction_game(&dir, faction);
        let all: Vec<Kind> = buyable_structures(&g.defs, faction)
            .iter()
            .map(|b| Kind(b.kind))
            .collect();
        let mut builder = builder_for(&g.defs, faction, &all);
        assert_eq!(
            builder.walk.len(),
            all.len(),
            "the walk covers every structure"
        );
        let mut refused = Vec::new();
        let mut cmds = Vec::new();
        while !builder.done(&g.world) && builder.stuck.is_empty() && g.world.tick().0 < BUILD_BOUND
        {
            cmds.clear();
            builder.think(&g.world, &g.defs, &mut cmds);
            g.step(Some((P0, &cmds)));
            refused.extend(
                g.world
                    .placement_rejections()
                    .iter()
                    .filter(|r| r.player == P0)
                    .copied(),
            );
        }
        let names: Vec<(u64, String)> = builder
            .ordered
            .iter()
            .map(|(t, k, _)| (*t, g.name(*k)))
            .collect();
        println!("{faction:?}: {} ticks, ordered {names:?}", g.world.tick().0,);
        assert!(
            builder.stuck.is_empty(),
            "{faction:?}: no site for {:?}",
            builder
                .stuck
                .iter()
                .map(|Stuck::NoSite(k)| g.name(*k))
                .collect::<Vec<_>>()
        );
        assert!(refused.is_empty(), "{faction:?}: refused {refused:?}");
        let missing: Vec<String> = all
            .iter()
            .filter(|&&k| standing(&g.world, P0, k).is_empty())
            .map(|&k| g.name(k))
            .collect();
        assert!(
            missing.is_empty(),
            "{faction:?}: not standing after {BUILD_BOUND} ticks: {missing:?}"
        );
    }
}

/// Every unit with a price, of both factions, is queued at a factory of its kind and comes out of it
/// (`World::produced`); no factory is left waiting for its exit. The vessel factory stands on the shore.
#[test]
fn every_producible_unit_of_each_faction_comes_out() {
    let dir = TempDir::new("playable_produce");
    for faction in [Faction::Meridian, Faction::Veyran] {
        let mut g = faction_game(&dir, faction);
        let units = buyable_units(&g.defs, faction);
        // The factories the units come from, and the structures the units require.
        let mut needed: Vec<Kind> = Vec::new();
        for &u in &units {
            let f = factory_of(&g.defs, u).unwrap();
            needed.extend(structures_with(&g.defs, faction, &[f]));
            needed.extend(
                g.defs
                    .sim_unit(u.0)
                    .unwrap()
                    .requires
                    .iter()
                    .map(|&r| Kind(r)),
            );
        }
        needed.sort();
        needed.dedup();
        let mut builder = builder_for(&g.defs, faction, &needed);
        let mut queued: BTreeMap<Kind, EntityId> = BTreeMap::new();
        let mut came_out: BTreeMap<Kind, u64> = BTreeMap::new();
        let mut cmds = Vec::new();
        while came_out.len() < units.len()
            && builder.stuck.is_empty()
            && g.world.tick().0 < PRODUCE_BOUND
        {
            cmds.clear();
            builder.think(&g.world, &g.defs, &mut cmds);
            for (id, f) in factories(&g.world, &g.defs, P0) {
                let busy = g
                    .world
                    .production_of(id)
                    .is_some_and(|v| !v.queue.is_empty());
                if busy {
                    continue;
                }
                if let Some(&k) = units.iter().find(|&&k| {
                    !queued.contains_key(&k)
                        && factory_of(&g.defs, k) == Some(f)
                        && requirements_stand(&g.world, &g.defs, P0, k)
                }) {
                    queued.insert(k, id);
                    cmds.push(Command::QueueUnit {
                        factory: id,
                        kind: k,
                    });
                }
            }
            g.step(Some((P0, &cmds)));
            for p in g.world.produced() {
                if p.owner == P0 && queued.get(&p.kind) == Some(&p.factory) {
                    came_out.entry(p.kind).or_insert(p.tick.0);
                }
            }
        }
        let waiting: Vec<(EntityId, String)> = factories(&g.world, &g.defs, P0)
            .into_iter()
            .filter(|(id, _)| {
                g.world
                    .production_of(*id)
                    .is_some_and(|v| v.status == FactoryStatus::WaitingForExit)
            })
            .map(|(id, _)| (id, g.name(g.world.snapshot().get(id).unwrap().kind)))
            .collect();
        let report: Vec<(String, u64)> = came_out.iter().map(|(k, t)| (g.name(*k), *t)).collect();
        println!(
            "{faction:?}: {} ticks, came out {report:?}",
            g.world.tick().0,
        );
        assert!(builder.stuck.is_empty(), "{faction:?}: {:?}", builder.stuck);
        let missing: Vec<String> = units
            .iter()
            .filter(|k| !came_out.contains_key(k))
            .map(|&k| {
                let at = queued.get(&k).and_then(|&id| g.world.production_of(id));
                format!("{} ({:?})", g.name(k), at.map(|v| v.status))
            })
            .collect();
        assert!(
            missing.is_empty(),
            "{faction:?}: did not come out within {PRODUCE_BOUND} ticks: {missing:?}"
        );
        assert!(
            waiting.is_empty(),
            "{faction:?}: waiting for the exit: {waiting:?}"
        );
    }
}
