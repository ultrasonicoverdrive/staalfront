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
//! Run: `cargo test --release -p sf_headless --test trigger_perf -- --nocapture`.
//!
//! The clock is read here, around `World::step`, and nowhere in `sf_sim`.

use std::time::{Duration, Instant};

use sf_bridge::{movement_table, terrain_defs, unit_table};
use sf_data::movement::MovementCosts;
use sf_data::terrain::TerrainTypes;
use sf_data::units::UnitDefs;
use sf_math::{Fx, Vec2};
use sf_sim::triggers::{
    Action, Condition, Event, Lifetime, NamedObject, Trigger, TriggerRules, Zone,
};
use sf_sim::{Cell, Command, EntityId, Kind, PlayerId, Terrain, World, WorldConfig};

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
    let defs = UnitDefs::embedded();
    let types = TerrainTypes::embedded();
    let costs = MovementCosts::from_defs(&defs, &types).unwrap();
    let layer = vec![0_u8; (MAP * MAP) as usize];
    let terrain = Terrain::from_layer(MAP, MAP, &layer, &terrain_defs(&types, &costs)).unwrap();
    World::with_terrain(
        WorldConfig::new(0x7E44_0102).with_map_size(MAP, MAP),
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
    let zones: Vec<Zone> = (0..16)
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
    TriggerRules::new(zones, objects, vec![0; 4], t).unwrap()
}

/// 1,000 units in a block; the first eight are the named ones.
fn build(with_triggers: bool) -> World {
    let mut w = world();
    if with_triggers {
        w = w.with_triggers(rules()).unwrap();
    }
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
    w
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
