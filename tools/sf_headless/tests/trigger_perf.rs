//! What the trigger stage costs (WP10.2b): 1,000 units standing still on a 96 by 96 map, inside and
//! around 16 zones, 64 triggers with `EnterZone`, `Destroyed`, `AllDestroyed`, `Built`, `Time`,
//! `MoneyAtLeast` and `Always` events and conditions on variables and named objects, and a unit
//! spawned or despawned in every tick, so that `AllDestroyed` looks every tick (the worst case). The
//! units stand still so that a tick is cheap and the stage stands out of the noise.
//! Budget of the design memo (WP10.2): mean at most 20 microseconds per tick for the stage. The
//! assertion is loose (ten times that, release builds only: a debug build is far slower); the
//! numbers are printed, and the PR reports them.
//!
//! The stage runs inside `World::step`, so the clock cannot sit around it. Two worlds are built
//! the same way, one with the triggers; the triggers' actions only write variables, so both
//! worlds do exactly the same work apart from the stage (and the section of the checksum that
//! hashes its state). Both are stepped every tick, in alternating order, each step timed; the
//! cost of the stage is the mean difference of the two. The same two runs also give the mean
//! tick without triggers, to put the number in proportion.
//!
//! **Teams (WP12.8-2).** Three cases with the same trigger rules in both worlds and teams in one of them, so
//! the difference is what the teams cost: a mission with four patrols of five units; the most the rules
//! allow (64 teams of 256 units, 32 orders each, all taken in every tick); and 64 teams of every ground,
//! hover and water class that never find room. The world without teams gets the same units and orders by
//! command, one tick later (the teams act at the end of a tick, commands run at the start of the next), so
//! both have the same bodies in the same places. That is asserted.
//!
//! Run: `cargo test --release -p sf_headless --test trigger_perf -- --nocapture`.
//!
//! The clock is read here, around `World::step`, and nowhere in `sf_sim`.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use sf_bridge::{movement_table, terrain_defs, unit_table};
use sf_data::movement::MovementCosts;
use sf_data::terrain::TerrainTypes;
use sf_data::units::UnitDefs;
use sf_math::{Fx, Vec2};
use sf_sim::triggers::{
    Action, Condition, Event, Lifetime, NamedObject, Team, TeamOrder, Trigger, TriggerRules, Zone,
};
use sf_sim::{Cell, Command, EntityId, Kind, Order, PlayerId, Terrain, World, WorldConfig};

/// The shipped rifleman and light tank.
const RIFLEMAN: Kind = Kind(12);
const LIGHT_TANK: Kind = Kind(19);

const UNITS: u32 = 1000;
const MAP: u32 = 96;
/// Units in a row of the starting block; the block is 4 cells from the west and north edges.
const ROW: u32 = 50;
/// The named objects are the first units: `(4 + k, 4)` is the middle of unit `k`'s cell.
const OBJECTS: u32 = 8;

fn world() -> World {
    world_of(MAP, |_, _| 0)
}

/// An empty world of `side` by `side` cells whose terrain type `at` gives per cell.
fn world_of(side: u32, at: impl Fn(u32, u32) -> u8) -> World {
    let defs = UnitDefs::embedded();
    let types = TerrainTypes::embedded();
    let costs = MovementCosts::from_defs(&defs, &types).unwrap();
    let layer: Vec<u8> = (0..side * side).map(|i| at(i % side, i / side)).collect();
    let terrain = Terrain::from_layer(side, side, &layer, &terrain_defs(&types, &costs)).unwrap();
    World::with_terrain(
        WorldConfig::new(0x7E44_0102).with_map_size(side, side),
        terrain,
    )
    .unwrap()
    .with_units(unit_table(&defs).unwrap())
    .unwrap()
    .with_movement(movement_table(&costs).unwrap())
    .unwrap()
}

fn cell(x: u32, y: u32) -> Vec2 {
    Vec2::new(
        Fx::from_int(x as i32) + Fx::HALF,
        Fx::from_int(y as i32) + Fx::HALF,
    )
}

fn player_of(k: u32) -> PlayerId {
    PlayerId((k % 2) as u8)
}

fn trig(
    lifetime: Lifetime,
    events: &[Event],
    conditions: &[Condition],
    actions: &[Action],
) -> Trigger {
    Trigger {
        lifetime,
        events: events.to_vec(),
        conditions: conditions.to_vec(),
        actions: actions.to_vec(),
    }
}

/// 16 zones (a 4 by 4 grid of 8 by 8 cells over the map), 8 named units, 64 triggers.
fn rules() -> TriggerRules {
    rules_with(&[], &[])
}

/// [`rules`] with the zones `places` after the sixteen and the teams, team `k` brought into place
/// `k % places.len()` in the first tick.
fn rules_with(places: &[Zone], teams: &[Team]) -> TriggerRules {
    let mut zones: Vec<Zone> = (0..16)
        .map(|z| {
            let (x, y) = (4 + (z % 4) * 24, 4 + (z / 4) * 24);
            Zone {
                min: Cell::new(x, y),
                max: Cell::new(x + 7, y + 7),
            }
        })
        .collect();
    let objects: Vec<NamedObject> = (0..OBJECTS)
        .map(|k| NamedObject {
            owner: player_of(k),
            kind: if k.is_multiple_of(3) {
                LIGHT_TANK
            } else {
                RIFLEMAN
            },
            cell: Cell::new(4 + k, 4),
            is_structure: false,
        })
        .collect();
    let add = |variable, amount| Action::AddVariable { variable, amount };
    let mut t = Vec::new();
    // 16 + 8 zone events.
    for z in 0..16u16 {
        t.push(trig(
            Lifetime::Persistent,
            &[Event::EnterZone {
                zone: z,
                player: PlayerId(0),
            }],
            &[],
            &[add(0, 1)],
        ));
    }
    for z in 0..8u16 {
        t.push(trig(
            Lifetime::Persistent,
            &[Event::EnterZone {
                zone: z * 2,
                player: PlayerId(1),
            }],
            &[],
            &[add(0, 1)],
        ));
    }
    // 8 named objects destroyed.
    for o in 0..OBJECTS as u16 {
        t.push(trig(
            Lifetime::Persistent,
            &[Event::Destroyed(o)],
            &[],
            &[add(1, 1)],
        ));
    }
    // 4 players with nothing left (no weapons table: no unit is armed, so every scan walks every slot
    // without an early exit, the worst case; players 2 and 3 have no unit at all).
    for p in 0..4u8 {
        t.push(trig(
            Lifetime::Persistent,
            &[Event::AllDestroyed(PlayerId(p))],
            &[],
            &[add(1, 1)],
        ));
    }
    // 8 `Built`: nothing is built in this world, so these test the reports of the tick when empty.
    for (p, kind) in [
        (0, RIFLEMAN),
        (0, LIGHT_TANK),
        (0, Kind(0)),
        (0, Kind(1)),
        (1, RIFLEMAN),
        (1, LIGHT_TANK),
        (1, Kind(0)),
        (1, Kind(1)),
    ] {
        t.push(trig(
            Lifetime::Persistent,
            &[Event::Built {
                player: PlayerId(p),
                kind,
            }],
            &[],
            &[add(2, 1)],
        ));
    }
    // 8 `Time` events, firing every 25 to 200 ticks.
    for n in 1..=8u32 {
        t.push(trig(
            Lifetime::Persistent,
            &[Event::Time(25 * n)],
            &[],
            &[add(2, 1)],
        ));
    }
    // 4 money events with two conditions each.
    for p in 0..4u8 {
        t.push(trig(
            Lifetime::Persistent,
            &[Event::MoneyAtLeast {
                player: PlayerId(p),
                credits: 1,
            }],
            &[
                Condition::VariableAtLeast {
                    variable: 0,
                    value: 0,
                },
                Condition::ObjectStanding(u16::from(p)),
            ],
            &[add(3, 1)],
        ));
    }
    // 8 that fire every tick, with conditions on variables and on objects standing.
    for o in 0..8u16 {
        t.push(trig(
            Lifetime::Persistent,
            &[Event::Always],
            &[
                Condition::VariableAtMost {
                    variable: 3,
                    value: 1_000_000,
                },
                Condition::ObjectStanding(o),
            ],
            &[add(3, 1)],
        ));
    }
    assert_eq!(t.len(), 64);
    zones.extend_from_slice(places);
    for k in 0..teams.len() {
        let zone = 16 + (k % places.len()) as u16;
        t.push(trig(
            Lifetime::Once,
            &[Event::Always],
            &[],
            &[Action::SpawnTeam {
                team: k as u16,
                zone,
            }],
        ));
    }
    TriggerRules::with_teams(zones, objects, vec![0; 4], t, teams.to_vec()).unwrap()
}

/// 1,000 units in a block; the first eight are the named ones.
fn build(with_triggers: bool) -> World {
    let mut w = world();
    if with_triggers {
        w = w.with_triggers(rules()).unwrap();
    }
    place_units(&mut w);
    w
}

fn place_units(w: &mut World) {
    // All sent by player 0, so that the slots are in the order of `k`.
    for k in 0..UNITS {
        let kind = if k.is_multiple_of(3) {
            LIGHT_TANK
        } else {
            RIFLEMAN
        };
        w.schedule(
            w.tick(),
            PlayerId(0),
            Command::SpawnUnit {
                kind,
                pos: cell(4 + k % ROW, 4 + k / ROW),
                owner: player_of(k),
            },
        )
        .unwrap();
    }
}

/// The cells where a unit is spawned and despawned in turn, one per tick: inside zones 5, 10 and 15
/// and between zones.
const CHURN: [(u32, u32); 4] = [(31, 31), (55, 55), (79, 79), (66, 20)];

/// The commands before tick `t`, the same for both worlds. The units stand still; every tick one
/// unit is spawned or despawned (so `AllDestroyed` looks every tick, the worst case), and the
/// named units are removed one every ten ticks.
fn commands(w: &mut World, t: u64) {
    if t == 0 {
        return;
    }
    let (x, y) = CHURN[(t as usize / 2) % CHURN.len()];
    let here = cell(x, y);
    let standing = w.snapshot().iter().find(|e| e.pos == here).map(|e| e.id);
    match standing {
        Some(id) => w
            .schedule(w.tick(), PlayerId(0), Command::Despawn { id })
            .unwrap(),
        None => w
            .schedule(
                w.tick(),
                PlayerId(0),
                Command::SpawnUnit {
                    kind: RIFLEMAN,
                    pos: cell(x, y),
                    owner: PlayerId((t % 4) as u8),
                },
            )
            .unwrap(),
    }
    if t.is_multiple_of(10) && t / 10 <= u64::from(OBJECTS) {
        w.schedule(
            w.tick(),
            PlayerId(0),
            Command::Despawn {
                id: EntityId::new((t / 10 - 1) as u32, 0),
            },
        )
        .unwrap();
    }
}

struct Cost {
    ticks: u64,
    without: Duration,
    with: Duration,
    /// Per tick, the time of the world with triggers minus that of the world without, in ns.
    diffs: Vec<i64>,
}

impl Cost {
    fn tick_without_micros(&self) -> f64 {
        self.without.as_secs_f64() * 1e6 / self.ticks as f64
    }

    /// The median over the ticks of the per-tick difference, in micro-seconds: less moved by the
    /// few ticks a busy machine stretches than the mean.
    fn stage_median_micros(&self) -> f64 {
        let mut d = self.diffs.clone();
        d.sort_unstable();
        d[d.len() / 2] as f64 / 1e3
    }

    /// The mean cost of the stage (and the hash of its state) per tick: the difference of the means.
    fn stage_micros(&self) -> f64 {
        (self.with.as_secs_f64() - self.without.as_secs_f64()) * 1e6 / self.ticks as f64
    }
}

fn measure(ticks: u64) -> (Cost, World, World) {
    let mut plain = build(false);
    let mut trig = build(true);
    let (mut without, mut with) = (Duration::ZERO, Duration::ZERO);
    let mut diffs = Vec::new();
    for t in 0..ticks {
        let (before_without, before_with) = (without, with);
        commands(&mut plain, t);
        commands(&mut trig, t);
        // Alternate which world goes first, so neither always meets the cache cold.
        let order = if t.is_multiple_of(2) {
            [false, true]
        } else {
            [true, false]
        };
        for with_triggers in order {
            let (w, spent) = if with_triggers {
                (&mut trig, &mut with)
            } else {
                (&mut plain, &mut without)
            };
            let started = Instant::now();
            w.step();
            *spent += started.elapsed();
        }
        diffs.push(
            (with - before_with).as_nanos() as i64 - (without - before_without).as_nanos() as i64,
        );
    }
    (
        Cost {
            ticks,
            without,
            with,
            diffs,
        },
        plain,
        trig,
    )
}

#[test]
fn the_trigger_stage_costs_microseconds_with_a_thousand_units() {
    let ticks = if cfg!(debug_assertions) { 60 } else { 5000 };
    let (cost, plain, w) = measure(ticks);
    println!(
        "trigger stage cost: {UNITS} units, 16 zones, 64 triggers, {ticks} ticks: mean tick \
         without triggers {:.1} us, the stage (with the hash of its state) {:.2} us per tick (median of the \
         per-tick differences {:.2} us)",
        cost.tick_without_micros(),
        cost.stage_micros(),
        cost.stage_median_micros()
    );
    // The triggers really ran: zone edges, removals and the first-evaluation `AllDestroyed`.
    let fired: Vec<u32> = (0..64).map(|i| w.trigger_fired(i).unwrap()).collect();
    println!("fired per trigger: {fired:?}");
    assert!(fired[..24].iter().any(|&f| f > 0), "no unit entered a zone");
    let destroyed = fired[24..32].iter().filter(|&&f| f > 0).count();
    assert!(
        destroyed >= ticks.min(80) as usize / 10 - 1,
        "{destroyed} named units destroyed"
    );
    assert!(fired[32..36].iter().all(|&f| f > 0), "AllDestroyed");
    assert!(w.unbound_objects().is_empty(), "every named unit is bound");
    // Both worlds did the same work: the same entities in the same places.
    let all = |w: &World| -> Vec<_> { w.snapshot().iter().map(|e| (e.id, e.pos)).collect() };
    assert_eq!(all(&plain), all(&w), "the two worlds differ");
    assert!(all(&w).len() > 900, "{} units", all(&w).len());
    if !cfg!(debug_assertions) {
        // Ten times the memo's budget: the container is noisy and shared.
        assert!(
            cost.stage_micros() <= 200.0,
            "mean {:.1} us per tick",
            cost.stage_micros()
        );
    }
}

// ---- the teams (WP12.8-2) -----------------------------------------------------------------------

/// The zone of one cell.
fn spot(x: u32, y: u32) -> Zone {
    Zone {
        min: Cell::new(x, y),
        max: Cell::new(x, y),
    }
}

fn team(k: usize, members: &[(Kind, u32)], orders: &[TeamOrder]) -> Team {
    Team {
        owner: PlayerId((k % 2) as u8),
        members: members.to_vec(),
        orders: orders.to_vec(),
    }
}

/// Gives the world without teams what the teams of `with` did in the tick that just ran: the units that
/// came, in the order they came, then the marches that began. `seen` is the step every team was at.
fn mirror(plain: &mut World, with: &World, teams: &[Team], places: &[Zone], seen: &mut [usize]) {
    let all: BTreeMap<EntityId, (Kind, Vec2)> = if seen.contains(&usize::MAX) {
        with.snapshot()
            .iter()
            .map(|e| (e.id, (e.kind, e.pos)))
            .collect()
    } else {
        BTreeMap::new()
    };
    let mut commands = Vec::new();
    for (k, t) in teams.iter().enumerate() {
        let view = with.trigger_team(k).unwrap();
        if view.spawned && seen[k] == usize::MAX {
            for id in view.members {
                let (kind, pos) = all[id];
                commands.push(Command::SpawnUnit {
                    kind,
                    pos,
                    owner: t.owner,
                });
            }
        }
    }
    for (k, t) in teams.iter().enumerate() {
        let view = with.trigger_team(k).unwrap();
        if !view.spawned || seen[k] == view.step {
            continue;
        }
        seen[k] = view.step;
        if let Some(TeamOrder::MoveTo(zone)) = t.orders.get(view.step) {
            let at = places[usize::from(*zone) - 16].min;
            commands.push(Command::Order {
                ids: view.members.to_vec(),
                order: Order::Move(cell(at.x, at.y)),
                queued: false,
            });
        }
    }
    for c in commands {
        plain.schedule(plain.tick(), PlayerId(0), c).unwrap();
    }
}

struct TeamCost {
    /// What the tick in which the teams come costs more, in microseconds.
    first: f64,
    /// Mean and median over the later ticks of what a tick with teams costs more, in microseconds.
    mean: f64,
    median: f64,
    /// The mean of those ticks without teams, in microseconds.
    tick: f64,
}

/// Steps a world with the teams and one without them side by side. `base` makes an empty world. The means
/// begin two ticks after the teams came, when the other world has the same units.
fn measure_teams(
    base: impl Fn() -> World,
    places: &[Zone],
    teams: &[Team],
    ticks: u64,
) -> (TeamCost, World) {
    let build = |teams: &[Team]| {
        let mut w = base().with_triggers(rules_with(places, teams)).unwrap();
        place_units(&mut w);
        w
    };
    let (mut plain, mut with) = (build(&[]), build(teams));
    let mut seen = vec![usize::MAX; teams.len()];
    let timed = |w: &mut World| {
        let started = Instant::now();
        w.step();
        started.elapsed().as_nanos() as i64
    };
    let (mut first, mut without, mut diffs) = (0, 0, Vec::new());
    for t in 0..ticks {
        let (a, b) = if t.is_multiple_of(2) {
            let a = timed(&mut plain);
            (a, timed(&mut with))
        } else {
            let b = timed(&mut with);
            (timed(&mut plain), b)
        };
        mirror(&mut plain, &with, teams, places, &mut seen);
        if t == 0 {
            first = b - a;
        } else if t > 1 {
            without += a;
            diffs.push(b - a);
        }
    }
    // The same bodies in the same places: the difference is the teams and nothing else.
    let all = |w: &World| -> Vec<_> { w.snapshot().iter().map(|e| (e.id, e.pos)).collect() };
    assert!(all(&plain) == all(&with), "the two worlds differ");
    let n = diffs.len() as f64;
    let mean = diffs.iter().sum::<i64>() as f64 / n / 1e3;
    diffs.sort_unstable();
    let cost = TeamCost {
        first: first as f64 / 1e3,
        mean,
        median: diffs[diffs.len() / 2] as f64 / 1e3,
        tick: without as f64 / n / 1e3,
    };
    (cost, with)
}

fn report(what: &str, ticks: u64, c: &TeamCost) {
    println!(
        "team cost, {what}, {ticks} ticks: mean tick without teams {:.1} us, the teams {:.2} us per tick \
         (median {:.2} us), {:.1} us in the tick they come",
        c.tick, c.mean, c.median, c.first
    );
}

/// Four patrols of four riflemen and a light tank that walk up and down for ever: a mission of the size of
/// the first one.
#[test]
fn four_patrols_cost_microseconds() {
    let places: Vec<Zone> = (0..8)
        .map(|z| spot(12 + (z % 4) * 22, 40 + (z / 4) * 30))
        .collect();
    let teams: Vec<Team> = (0..4)
        .map(|k| {
            let zone = 16 + k as u16;
            team(
                k,
                &[(RIFLEMAN, 4), (LIGHT_TANK, 1)],
                &[
                    TeamOrder::MoveTo(zone + 4),
                    TeamOrder::Wait(20),
                    TeamOrder::MoveTo(zone),
                    TeamOrder::Wait(20),
                    TeamOrder::Loop(0),
                ],
            )
        })
        .collect();
    let ticks = if cfg!(debug_assertions) { 60 } else { 5000 };
    let (cost, w) = measure_teams(world, &places, &teams, ticks);
    report("4 teams of 5", ticks, &cost);
    for k in 0..4 {
        assert_eq!(w.trigger_team(k).unwrap().members.len(), 5);
    }
    if !cfg!(debug_assertions) {
        assert!(cost.mean <= 200.0, "mean {:.1} us per tick", cost.mean);
    }
}

/// The side of the map of the two largest cases, and their 48 places (with the sixteen zones of the
/// rules the most there can be), south of the 1,000 standing units.
const WIDE: u32 = 256;

fn wide_places() -> Vec<Zone> {
    (0..48)
        .map(|z| spot(17 + (z % 8) * 31, 60 + (z / 8) * 33))
        .collect()
}

/// 64 teams of 256 units, and in every tick each takes its whole list: a wait that is over, the loop and
/// thirty variables.
#[test]
fn the_largest_teams_the_rules_allow_stay_far_below_a_tick() {
    let mut orders = vec![
        TeamOrder::SetVariable {
            variable: 2,
            value: 1,
        };
        30
    ];
    orders.push(TeamOrder::Wait(1));
    orders.push(TeamOrder::Loop(0));
    let teams: Vec<Team> = (0..64)
        .map(|k| team(k, &[(RIFLEMAN, 256)], &orders))
        .collect();
    let ticks = if cfg!(debug_assertions) { 8 } else { 500 };
    let base = || world_of(WIDE, |_, _| 0);
    let (cost, w) = measure_teams(base, &wide_places(), &teams, ticks);
    report("64 teams of 256", ticks, &cost);
    for k in 0..64 {
        assert_eq!(w.trigger_team(k).unwrap().members.len(), 256, "team {k}");
    }
    if !cfg!(debug_assertions) {
        // A tenth of a tick of 50 ms.
        assert!(cost.mean <= 5000.0, "mean {:.1} us per tick", cost.mean);
    }
}

/// 64 teams of 32 lines on rock, which no ground, hover or water unit enters: every search fails after it
/// tried every cell for every class.
#[test]
fn teams_that_never_find_room_stay_far_below_a_tick() {
    const ROCK: u8 = 3;
    // On foot, tracked, wheeled, hover, water.
    let kinds = [RIFLEMAN, LIGHT_TANK, Kind(22), Kind(25), Kind(28)];
    let lines: Vec<(Kind, u32)> = (0..32).map(|l| (kinds[l % 5], 8)).collect();
    let teams: Vec<Team> = (0..64).map(|k| team(k, &lines, &[])).collect();
    let ticks = if cfg!(debug_assertions) { 25 } else { 2000 };
    let base = || world_of(WIDE, |_, y| if y < 30 { 0 } else { ROCK });
    let (cost, w) = measure_teams(base, &wide_places(), &teams, ticks);
    report("64 teams without room", ticks, &cost);
    for k in 0..64 {
        assert!(w.trigger_team(k).unwrap().waiting, "team {k}");
    }
    if !cfg!(debug_assertions) {
        assert!(cost.mean <= 5000.0, "mean {:.1} us per tick", cost.mean);
    }
}
