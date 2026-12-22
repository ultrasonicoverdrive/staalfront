//! WP11.14b: props in the simulation (`docs/rules/props.md`), through the scenarios `props_shelling` and
//! `props_order`: real siege guns shell units among props on the map m1. WP11.14c: `props_crush` and
//! `props_crush_order`, vehicles driving through props that their class crushes.

mod common;

use common::scenario_path;
use sf_headless::cli::parse_checksum;
use sf_headless::run::{RunOptions, run};
use sf_headless::scenario::Scenario;
use sf_sim::props::{PropLeaves, PropView};
use sf_sim::{Cell, EntityId, World};

const SHELLING_EXPECTED: &str = include_str!("../../../assets/scenarios/props_shelling.expected");
const ORDER_EXPECTED: &str = include_str!("../../../assets/scenarios/props_order.expected");

const FOOT: u16 = 0;
const TRACKED: u16 = 2;

fn scenario(name: &str) -> Scenario {
    Scenario::load(&scenario_path(&format!("{name}.ron"))).unwrap()
}

fn world(name: &str) -> World {
    scenario(name).build_world().unwrap()
}

fn check(name: &str, expected: &str) {
    let s = scenario(name);
    let outcome = run(&s, &RunOptions::for_scenario(&s)).unwrap();
    assert_eq!(
        outcome.final_checksum,
        parse_checksum(expected).unwrap(),
        "{name}: {:#018x}",
        outcome.final_checksum
    );
}

#[test]
fn the_final_checksums_are_the_pinned_values() {
    check("props_shelling", SHELLING_EXPECTED);
    check("props_order", ORDER_EXPECTED);
}

/// The prop whose footprint starts at `(x, y)`.
fn prop_at(w: &World, x: u32, y: u32) -> PropView {
    (0..w.prop_count() as u32)
        .filter_map(|i| w.prop(i))
        .find(|p| p.cell == Cell::new(x, y))
        .unwrap_or_else(|| panic!("no prop at ({x}, {y})"))
}

fn cell_of(w: &World, slot: u32) -> Option<Cell> {
    w.get(EntityId::new(slot, 0)).and_then(|v| w.cell_at(v.pos))
}

#[test]
fn the_props_load_only_when_the_mission_names_a_props_file() {
    let w = world("props_shelling");
    assert_eq!(w.prop_count(), 17);
    assert_eq!(prop_at(&w, 72, 80).kind, 1, "a pine");
    // The same definitions and mission without the `props` field: no props, and no section `p`.
    let mut s = scenario("props_shelling");
    s.match_props = None;
    let bare = s.build_world().unwrap();
    assert_eq!(bare.prop_count(), 0);
    assert!(bare.prop_report().is_none());
    assert_ne!(bare.checksum(), w.checksum());
}

#[test]
fn shelling_fells_props_by_their_own_percentages_away_from_the_guns() {
    let mut w = world("props_shelling");
    let mut fell_at = Vec::new();
    for _ in 0..600 {
        w.step();
        let report = w.prop_report().unwrap();
        for f in &report.fell {
            fell_at.push((
                f.index,
                report.tick.0,
                f.direction,
                f.killer.map(|k| k.index()),
            ));
        }
        // Player 0's light tank never stands on a cell a standing prop keeps tracks out of.
        if let Some(c) = cell_of(&w, 4) {
            assert!(
                !w.prop_blocks(TRACKED, c),
                "tank on {c:?} at {:?}",
                w.tick()
            );
        }
    }
    // Pines and a sapling round the first rifleman: 150 percent of a 90 shell is 135, more than a pine's
    // 120; the broadleaf (150) stands. They fall away from gun 1 to their west: step 0.
    for (x, y) in [(72, 80), (74, 80), (73, 81)] {
        let p = prop_at(&w, x, y);
        assert_eq!(p.fell, Some(0), "({x}, {y})");
        assert_eq!(p.leaves, PropLeaves::Stump);
    }
    let broadleaf = prop_at(&w, 73, 79);
    assert_eq!((broadleaf.fell, broadleaf.hp), (None, 15));
    // The rock is never hurt.
    let rock = prop_at(&w, 71, 82);
    assert_eq!((rock.fell, rock.hp), (None, 0));
    assert!(w.prop_blocks(FOOT, Cell::new(72, 83)));
    // The stone wall takes 200 percent (180 a shell) and falls on the third, as rubble.
    let wall = prop_at(&w, 73, 85);
    assert_eq!(wall.leaves, PropLeaves::Rubble);
    assert_eq!(wall.fell_at.map(|t| t.0), Some(215));
    // Every fall is credited to a gun and each prop falls once.
    let mut indices: Vec<u32> = fell_at.iter().map(|f| f.0).collect();
    indices.dedup();
    assert_eq!(indices.len(), fell_at.len());
    // (WP11.14c: the one hedge the tank (slot 4) crushed on its way north is credited to it.)
    assert!(
        fell_at.iter().all(|f| matches!(f.3, Some(1 | 2 | 4))),
        "{fell_at:?}"
    );
    let crushed: Vec<_> = fell_at.iter().filter(|f| f.3 == Some(4)).collect();
    assert_eq!(crushed.len(), 1, "{fell_at:?}");
    assert_eq!(crushed[0].2, 12, "it drove north, step 12 is -y");
    // A fallen fence lets tracks through.
    assert!(prop_at(&w, 74, 86).fell.is_some());
    assert!(!w.prop_blocks(TRACKED, Cell::new(74, 86)));
    // The rifleman walked north through the hedge row (row 90); the tank crushed its way through it
    // (WP11.14c: a hedge is crushable by tracks; before, the tank went round).
    let rifleman = cell_of(&w, 3).unwrap();
    assert!(rifleman.y < 90, "{rifleman:?}");
    let tank = cell_of(&w, 4).unwrap();
    assert!(tank.y < 90, "{tank:?}");
    let row_fallen = (66..=70)
        .filter(|&x| prop_at(&w, x, 90).fell.is_some())
        .count();
    assert!(row_fallen >= 1, "the tank crushed a hedge of the row");
    // Player 1's tank on a hedge was refused, its rifleman on a hedge made (slot 9).
    assert_eq!(cell_of(&w, 9), Some(Cell::new(67, 90)));
    assert_eq!(w.get(EntityId::new(9, 0)).unwrap().kind.0, 12);
    assert!(w.get(EntityId::new(10, 0)).is_none());
    // The power plant on the pine at (20, 66) was refused.
    assert!(!w.is_occupied(Cell::new(20, 66)));
}

/// What a run looks like, prop by cell: the order of the props file must not change any of it.
fn trace(name: &str) -> Vec<String> {
    let mut w = world(name);
    let mut out = Vec::new();
    for _ in 0..600 {
        w.step();
        let mut props: Vec<String> = (0..w.prop_count() as u32)
            .map(|i| {
                let p = w.prop(i).unwrap();
                format!("{:?} {} {:?} {:?}", p.cell, p.hp, p.fell, p.fell_at)
            })
            .collect();
        props.sort();
        let units: Vec<String> = w
            .snapshot()
            .iter()
            .map(|v| format!("{:?} {:?} {:?} {}", v.id, v.pos, v.facing, v.hp))
            .collect();
        out.push(format!("{} | {}", props.join(";"), units.join(";")));
    }
    out
}

#[test]
fn the_order_of_the_props_file_changes_nothing_that_happens() {
    let a = trace("props_shelling");
    let b = trace("props_order");
    for (t, (x, y)) in a.iter().zip(&b).enumerate() {
        assert_eq!(x, y, "tick {t}");
    }
    // The checksums differ only through the digest of the placements.
    assert_ne!(
        parse_checksum(SHELLING_EXPECTED).unwrap(),
        parse_checksum(ORDER_EXPECTED).unwrap()
    );
}

// A game with props saves and restores since WP11.14d (`tests/save_props.rs`).

// ---- WP11.14c: crushing, through the scenario `props_crush` -----------------------------------------------

const CRUSH_EXPECTED: &str = include_str!("../../../assets/scenarios/props_crush.expected");
const CRUSH_ORDER_EXPECTED: &str =
    include_str!("../../../assets/scenarios/props_crush_order.expected");
const WHEELED: u16 = 1;

#[test]
fn the_crush_scenarios_are_pinned() {
    check("props_crush", CRUSH_EXPECTED);
    check("props_crush_order", CRUSH_ORDER_EXPECTED);
}

/// The tick `slot` first stands on row 84 or north of it, and every prop fall `(index, tick, direction,
/// killer slot)` on the way, over 500 ticks.
/// `(index, tick, direction, killer slot)` of a fall.
type Fall = (u32, u64, u8, Option<u32>);

fn crush_run(s: &Scenario) -> (Vec<Option<u64>>, Vec<Fall>, World) {
    let mut w = s.build_world().unwrap();
    let mut arrived = vec![None; 6];
    let mut falls = Vec::new();
    for _ in 0..500 {
        w.step();
        let report = w.prop_report().unwrap();
        for f in &report.fell {
            falls.push((
                f.index,
                report.tick.0,
                f.direction,
                f.killer.map(|k| k.index()),
            ));
        }
        for slot in 1..6 {
            // No unit ever stands on a cell that keeps its class out.
            if let Some(c) = cell_of(&w, slot) {
                let class = if slot == 4 {
                    FOOT
                } else if slot >= 3 {
                    WHEELED
                } else {
                    TRACKED
                };
                assert!(
                    !w.prop_blocks(class, c),
                    "slot {slot} on {c:?} at {:?}",
                    w.tick()
                );
                if c.y <= 84 && arrived[slot as usize].is_none() {
                    arrived[slot as usize] = Some(w.tick().0);
                }
            }
        }
    }
    (arrived, falls, w)
}

#[test]
fn vehicles_crush_what_their_class_crushes_and_it_falls_the_way_they_drive() {
    let s = scenario("props_crush");
    let (arrived, falls, w) = crush_run(&s);
    assert_eq!(w.prop_count(), 20);
    let by = |index: u32| falls.iter().find(|f| f.0 == index).copied();
    // Lane x 60: the tank (slot 1) crushed the sandbag wall, the fence and the sapling, one after the other
    // (hp / damage ticks each: 4, 2, 2 ticks of standing on them), going north (step 12, -y).
    let t = |i| by(i).unwrap_or_else(|| panic!("prop {i} stands: {falls:?}"));
    assert_eq!((t(0).2, t(0).3), (12, Some(1)));
    assert_eq!((t(1).2, t(1).3), (12, Some(1)));
    assert_eq!((t(2).2, t(2).3), (12, Some(1)));
    assert!(t(0).1 < t(1).1 && t(1).1 < t(2).1);
    assert_eq!(w.prop(2).unwrap().leaves, PropLeaves::Stump);
    // Lane x 66: the other tank (slot 2) crushed exactly one hedge of the row, going north; the pine stands.
    let hedges: Vec<_> = (3..=7).filter_map(by).collect();
    assert_eq!(hedges.len(), 1, "{falls:?}");
    assert_eq!((hedges[0].2, hedges[0].3), (12, Some(2)));
    assert_eq!(w.prop(8).unwrap().hp, 120, "the pine");
    // Lane x 72: the wheeled truck (slot 3) crushed exactly one fence of the row; it faced north-ish.
    let fences: Vec<_> = (9..=13).filter_map(by).collect();
    assert_eq!(fences.len(), 1, "{falls:?}");
    assert_eq!(fences[0].3, Some(3));
    assert!((10..=12).contains(&fences[0].2), "{}", fences[0].2);
    // Lane x 84: a row of sandbag walls wheels cannot cross: all stand, and the truck (slot 5) went round.
    for i in 14..=18 {
        let p = w.prop(i).unwrap();
        assert_eq!((p.fell, p.hp), (None, 100), "{i}");
    }
    // Lane x 78: infantry walk through a hedge and do not break it.
    let hedge = w.prop(19).unwrap();
    assert_eq!((hedge.fell, hedge.hp), (None, 60));
    // Everyone got there.
    assert!(arrived[1..].iter().all(Option::is_some), "{arrived:?}");
    // Nothing else fell.
    assert_eq!(falls.len(), 3 + 1 + 1, "{falls:?}");
}

#[test]
fn crushing_costs_time_set_in_the_data() {
    // The same drive without the props: the tanks (slots 1 and 2) are there sooner.
    let with = crush_run(&scenario("props_crush")).0;
    let mut bare = scenario("props_crush");
    bare.match_props = None;
    let mut w = bare.build_world().unwrap();
    let mut without: Vec<Option<u64>> = vec![None; 6];
    for _ in 0..500 {
        w.step();
        for slot in 1..3_u32 {
            if let Some(c) = cell_of(&w, slot)
                && c.y <= 84
                && without[slot as usize].is_none()
            {
                without[slot as usize] = Some(w.tick().0);
            }
        }
    }
    for slot in 1..3 {
        assert!(
            without[slot].unwrap() < with[slot].unwrap(),
            "slot {slot}: {without:?} against {with:?}"
        );
    }
}

#[test]
fn the_order_of_the_props_file_changes_nothing_that_is_crushed() {
    let trace = |name: &str| {
        let mut w = world(name);
        let mut out = Vec::new();
        for _ in 0..500 {
            w.step();
            let mut props: Vec<String> = (0..w.prop_count() as u32)
                .map(|i| {
                    let p = w.prop(i).unwrap();
                    format!("{:?} {} {:?} {:?}", p.cell, p.hp, p.fell, p.fell_at)
                })
                .collect();
            props.sort();
            let units: Vec<String> = w
                .snapshot()
                .iter()
                .map(|v| format!("{:?} {:?} {:?} {}", v.id, v.pos, v.facing, v.hp))
                .collect();
            out.push(format!("{} | {}", props.join(";"), units.join(";")));
        }
        out
    };
    let (a, b) = (trace("props_crush"), trace("props_crush_order"));
    for (t, (x, y)) in a.iter().zip(&b).enumerate() {
        assert_eq!(x, y, "tick {t}");
    }
    assert_ne!(
        parse_checksum(CRUSH_EXPECTED).unwrap(),
        parse_checksum(CRUSH_ORDER_EXPECTED).unwrap()
    );
}

// ---- WP11.14k: force fire (`props_force_fire`) ----

use sf_sim::{Command, Order, PlayerId};

/// Runs `props_force_fire` and returns, per prop index, the tick it fell in, with the killer slot.
fn force_fire_falls(w: &mut World, ticks: u32) -> Vec<(u32, u64, Option<u32>)> {
    let mut falls = Vec::new();
    for _ in 0..ticks {
        w.step();
        let report = w.prop_report().unwrap();
        for f in &report.fell {
            falls.push((f.index, report.tick.0, f.killer.map(|k| k.index())));
        }
    }
    falls
}

const FORCE_FIRE_EXPECTED: &str =
    include_str!("../../../assets/scenarios/props_force_fire.expected");

/// The order of the unit in slot `slot` of the world.
fn order(w: &World, slot: u32) -> Option<Order> {
    w.order_of(EntityId::new(slot, 0))
}

#[test]
fn the_force_fire_scenario_is_pinned() {
    check("props_force_fire", FORCE_FIRE_EXPECTED);
}

#[test]
fn force_fire_fells_props_by_their_own_percentages_and_credits_the_shooter() {
    let mut w = world("props_force_fire");
    let falls = force_fire_falls(&mut w, 600);
    // Slot 1 the light tank (a cannon, pine), 2 the siege gun (hedge in one shell, then the sapling by a ground
    // order), 3 the rifleman (a fence, 40 percent of 6 a bullet): each credited with its own prop.
    assert_eq!(
        falls,
        vec![
            (1, 29, Some(2)),
            (4, 126, Some(2)),
            (0, 214, Some(1)),
            (2, 281, Some(3))
        ]
    );
    // The orders end with the props, and the ground order never ends by itself.
    assert_eq!(order(&w, 1), Some(Order::Idle));
    assert_eq!(order(&w, 3), Some(Order::Idle));
    assert!(matches!(order(&w, 2), Some(Order::AttackGround(_))));
    // The rock took the order of tick 150 for nothing, the pine nobody shot at stands whole.
    assert_eq!(prop_at(&w, 72, 86).fell, None);
    let pine = prop_at(&w, 60, 70);
    assert_eq!((pine.fell, pine.hp), (None, 120));
    // The hedge fell away from the gun (west of it): step 0.
    assert_eq!(prop_at(&w, 70, 90).fell, Some(0));
}

#[test]
fn an_order_at_a_prop_that_cannot_be_hurt_or_does_not_exist_changes_nothing() {
    let mut w = world("props_force_fire");
    for _ in 0..151 {
        w.step();
    }
    // Tick 150 ordered the light tank at the rock (prop 3): refused, it still shoots the pine (prop 0).
    match order(&w, 1) {
        Some(Order::AttackProp { index, .. }) => assert_eq!(index, 0),
        other => panic!("{other:?}"),
    }
    // An index past the end, and a prop that fell, are refused too.
    let tank = vec![EntityId::new(1, 0)];
    let at = w.tick();
    for prop in [99, 1] {
        w.schedule(
            at,
            sf_sim::PlayerId(0),
            sf_sim::Command::Order {
                ids: tank.clone(),
                order: Order::AttackProp {
                    index: prop,
                    at: sf_math::Vec2::ZERO,
                    edge: sf_math::Fx::ZERO,
                },
                queued: false,
            },
        )
        .unwrap();
    }
    let report = w.step();
    assert_eq!(report.commands_ignored, 2);
    assert!(matches!(
        order(&w, 1),
        Some(Order::AttackProp { index: 0, .. })
    ));
}

#[test]
fn the_sender_cannot_give_a_force_fire_order_another_aim_than_the_props() {
    let mut w = world("props_force_fire");
    let at = w.tick();
    w.schedule(
        at,
        sf_sim::PlayerId(0),
        sf_sim::Command::Order {
            ids: vec![EntityId::new(1, 0)],
            order: Order::AttackProp {
                index: 0,
                at: sf_math::Vec2::from_ints(1, 1),
                edge: sf_math::Fx::from_int(40),
            },
            queued: false,
        },
    )
    .unwrap();
    w.step();
    // The pine stands on (70, 84): its middle is half a cell further, its edge half a cell.
    assert_eq!(
        order(&w, 1),
        Some(Order::AttackProp {
            index: 0,
            at: sf_math::Vec2::new(
                sf_math::Fx::from_ratio(141, 2),
                sf_math::Fx::from_ratio(169, 2)
            ),
            edge: sf_math::Fx::from_ratio(1, 2),
        })
    );
}

/// The record of a game and the replay of a save carry commands as `ExactCommand` text: the force-fire orders go through it
/// to the last bit, and a world fed the round-tripped commands ends on the checksum of the world fed the originals.
#[test]
fn the_force_fire_orders_survive_the_record_and_replay_the_same_world() {
    use sf_headless::scenario::ExactCommand;
    let aim = (
        sf_math::Vec2::new(
            sf_math::Fx::from_raw(70 * 65_536 + 32_768),
            sf_math::Fx::from_raw(84 * 65_536 + 32_769),
        ),
        sf_math::Fx::from_raw(32_768),
    );
    let commands = [
        Command::Order {
            ids: vec![EntityId::new(1, 0)],
            order: Order::AttackGround(aim.0),
            queued: true,
        },
        Command::Order {
            ids: vec![EntityId::new(1, 0)],
            order: Order::AttackProp {
                index: 0,
                at: aim.0,
                edge: aim.1,
            },
            queued: false,
        },
    ];
    let through_text = |c: &Command| -> Command {
        let text = ron::to_string(&ExactCommand::from_command(c)).unwrap();
        ron::from_str::<ExactCommand>(&text).unwrap().to_command()
    };
    for c in &commands {
        assert_eq!(&through_text(c), c);
    }
    let run = |round_trip: bool| {
        let mut w = world("props_force_fire");
        for (k, c) in commands.iter().enumerate() {
            let c = if round_trip {
                through_text(c)
            } else {
                c.clone()
            };
            w.schedule(sf_sim::Tick(1 + 10 * k as u64), PlayerId(0), c)
                .unwrap();
        }
        for _ in 0..300 {
            w.step();
        }
        w.checksum()
    };
    assert_eq!(run(false), run(true));
}

/// A force-fire order queued at a prop that falls before its turn is dropped (sweep K1, 17-12-2026): it never becomes
/// the current order and the unit never shoots at the spot; the order behind it starts instead.
#[test]
fn a_queued_order_at_a_prop_that_fell_is_dropped_and_the_next_one_starts() {
    let mut w = world("props_force_fire");
    for _ in 0..3 {
        w.step();
    }
    // The light tank (slot 1) shoots the pine (prop 0, down at tick 214); behind it the hedge (prop 1, felled by the
    // siege gun at tick 29) and then the fence (prop 2).
    let tank = EntityId::new(1, 0);
    let hedge_aim = match order(&w, 2) {
        Some(Order::AttackProp { index: 1, at, .. }) => at,
        other => panic!("the gun shoots the hedge: {other:?}"),
    };
    for prop in [1, 2] {
        w.schedule(
            w.tick(),
            PlayerId(0),
            Command::Order {
                ids: vec![tank],
                order: Order::AttackProp {
                    index: prop,
                    at: sf_math::Vec2::ZERO,
                    edge: sf_math::Fx::ZERO,
                },
                queued: true,
            },
        )
        .unwrap();
    }
    let mut fence_started = false;
    for _ in 0..400 {
        w.step();
        let now = order(&w, 1);
        assert!(
            !matches!(now, Some(Order::AttackProp { index: 1, .. })),
            "tick {}: the fallen hedge became the order",
            w.tick().0
        );
        assert!(
            !w.shots()
                .iter()
                .any(|s| s.attacker == tank && s.point == Some(hedge_aim)),
            "tick {}: a shot at the fallen hedge",
            w.tick().0
        );
        fence_started |= matches!(now, Some(Order::AttackProp { index: 2, .. }));
    }
    assert!(w.prop(1).unwrap().fell.is_some(), "the hedge fell");
    assert!(fence_started, "the fence was next");
}

/// WP5.7 with the shipped numbers: the siege artillery, the one unit the step back is for (slow, tracked, turns its
/// hull before it drives), ordered to fire at a point one cell in front of it.
#[test]
fn force_fire_too_close_makes_the_shipped_siege_artillery_step_back_and_fire() {
    use sf_data::movement::MovementCosts;
    use sf_data::terrain::TerrainTypes;
    use sf_data::units::UnitDefs;
    use sf_math::{Fx, Vec2};
    const MAP: u32 = 32;
    let defs = UnitDefs::embedded();
    let gun = defs
        .units()
        .iter()
        .find(|u| u.id == "siege_artillery")
        .unwrap()
        .kind;
    let types = TerrainTypes::embedded();
    let costs = MovementCosts::from_defs(&defs, &types).unwrap();
    let layer = vec![0_u8; (MAP * MAP) as usize];
    let terrain = sf_bridge::terrain_defs(&types, &costs);
    let mut w = World::with_terrain(
        sf_sim::WorldConfig::new(1).with_map_size(MAP, MAP),
        sf_sim::Terrain::from_layer(MAP, MAP, &layer, &terrain).unwrap(),
    )
    .unwrap()
    .with_units(sf_bridge::unit_table(&defs).unwrap())
    .unwrap()
    .with_movement(sf_bridge::movement_table(&costs).unwrap())
    .unwrap()
    .with_weapons(sf_bridge::weapon_table(&defs).unwrap())
    .unwrap();
    let owner = PlayerId(0);
    let spawn = Command::SpawnUnit {
        kind: sf_sim::Kind(gun),
        pos: Vec2::from_ints(16, 16),
        owner,
    };
    w.schedule(w.tick(), owner, spawn).unwrap();
    w.step();
    let id = EntityId::new(0, 0);
    // In front of the gun: it has to turn its hull right round first.
    let point = w.get(id).unwrap().pos + Vec2::from_facing(w.get(id).unwrap().facing, Fx::ONE);
    let order = Order::AttackGround(point);
    let force = Command::Order {
        ids: vec![id],
        order,
        queued: false,
    };
    w.schedule(w.tick(), owner, force).unwrap();
    let first_shot = (0..200).find(|_| w.step().shots > 0);
    assert!(first_shot.is_some(), "no shot in 200 ticks");
    let away = (w.get(id).unwrap().pos - point).length();
    assert!(
        away >= Fx::from_int(3) && away <= Fx::from_int(4),
        "{away:?}"
    );
    assert_eq!(w.order_of(id), Some(order));
}

const STEP_BACK_EXPECTED: &str = include_str!("../../../assets/scenarios/step_back.expected");

#[test]
fn the_step_back_scenario_is_pinned() {
    check("step_back", STEP_BACK_EXPECTED);
}

/// `step_back`: two siege guns on m1 fire at a point one cell away. The first drives straight back; the second has a
/// cliff behind it and goes along that.
#[test]
fn both_guns_of_the_step_back_scenario_get_out_of_the_minimum_range_and_fire() {
    let mut w = world("step_back");
    let mut shots = [0; 2];
    for _ in 0..300 {
        w.step();
        for s in w.shots() {
            shots[s.attacker.index() as usize] += 1;
        }
    }
    assert!(shots.iter().all(|&n| n > 0), "{shots:?}");
    for slot in [0, 1] {
        let Some(Order::AttackGround(point)) = order(&w, slot) else {
            panic!("gun {slot} gave its order up");
        };
        let pos = w.get(EntityId::new(slot, 0)).unwrap().pos;
        assert!(
            (pos - point).length() >= sf_math::Fx::from_int(3),
            "{pos:?}"
        );
    }
    assert_eq!(cell_of(&w, 0).map(|c| c.y), Some(70), "straight back");
    assert_eq!(cell_of(&w, 1).map(|c| c.x), Some(61), "along the cliff");
}
