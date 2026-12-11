//! WP10.2b: zones and `EnterZone`, named objects (binding, `Destroyed`, `ObjectStanding`),
//! `AllDestroyed`, `Built`. Each event alone with the literal tick it fires at; the persistent
//! `Time` delayed by a condition (nit B of the #189 review); the checksum of a world with zones and
//! a bound object.

use super::*;
use crate::buildings::Side;
use crate::orders::Order;
use crate::production::{BuildSpeed, ProductionRules, ProductionTable, UnitBuild};
use crate::world::MAX_MAP_SIDE;

const RIFLE: Kind = ot::RIFLEMAN;
const BARN: Kind = ot::BARN;
const FACTORY: Kind = Kind(1);
const MAN: Kind = Kind(2);

fn mid(x: i32, y: i32) -> Vec2 {
    Vec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF)
}

fn zone(x0: u32, y0: u32, x1: u32, y1: u32) -> Zone {
    Zone {
        min: Cell::new(x0, y0),
        max: Cell::new(x1, y1),
    }
}

fn object(owner: PlayerId, kind: Kind, x: u32, y: u32, is_structure: bool) -> NamedObject {
    NamedObject {
        owner,
        kind,
        cell: Cell::new(x, y),
        is_structure,
    }
}

fn enter(zone: u16, player: PlayerId) -> Event {
    Event::EnterZone { zone, player }
}

/// Rules with one variable (a counter, index 0).
fn world_rules(
    zones: Vec<Zone>,
    objects: Vec<NamedObject>,
    triggers: Vec<Trigger>,
) -> TriggerRules {
    TriggerRules::new(zones, objects, vec![0], triggers).unwrap()
}

/// Units, buildings, weapons and repair; no match rules, so the stage runs from tick 0 and nothing
/// but a command removes an entity (or `reap`, with a world that has destruction rules).
fn field(r: TriggerRules) -> World {
    ot::fresh_for(None, ot::RULES).with_triggers(r).unwrap()
}

fn spawn(w: &mut World, tick: u64, owner: PlayerId, x: i32, y: i32) {
    ot::send(
        w,
        tick,
        Command::SpawnUnit {
            kind: RIFLE,
            pos: mid(x, y),
            owner,
        },
    );
}

fn walk(w: &mut World, tick: u64, slot: u32, x: i32, y: i32) {
    ot::send(
        w,
        tick,
        Command::Order {
            ids: vec![ot::id(slot)],
            order: Order::Move(mid(x, y)),
            queued: false,
        },
    );
}

fn despawn(w: &mut World, tick: u64, slot: u32) {
    ot::send(w, tick, Command::Despawn { id: ot::id(slot) });
}

fn counted(lifetime: Lifetime, event: Event) -> Trigger {
    trig(lifetime, &[event], &[], &[add(0, 1)])
}

// ---- the rules ----------------------------------------------------------------------------------

#[test]
fn zone_and_object_rules_are_checked() {
    let z = zone(0, 0, 1, 1);
    let o = object(P0, BARN, 1, 1, true);
    let new = |zones: Vec<Zone>, objects: Vec<NamedObject>, triggers: Vec<Trigger>| {
        TriggerRules::new(zones, objects, vec![], triggers)
    };
    let with = |e: Event| vec![trig(Lifetime::Once, &[e], &[], &[])];
    // The counts: the limit is allowed, one more is not.
    assert!(new(vec![z; MAX_ZONES], vec![], vec![]).is_ok());
    assert_eq!(
        new(vec![z; MAX_ZONES + 1], vec![], vec![]),
        Err(TriggerError::TooManyZones)
    );
    assert!(new(vec![], vec![o; MAX_OBJECTS], vec![]).is_ok());
    assert_eq!(
        new(vec![], vec![o; MAX_OBJECTS + 1], vec![]),
        Err(TriggerError::TooManyObjects)
    );
    // Corner order: a one-cell zone is fine, a flipped corner is not (the second zone is named).
    assert!(new(vec![zone(5, 7, 5, 7)], vec![], vec![]).is_ok());
    assert_eq!(
        new(vec![z, zone(6, 0, 5, 3)], vec![], vec![]),
        Err(TriggerError::ZoneCorners { zone: 1 })
    );
    assert_eq!(
        new(vec![z, zone(0, 4, 3, 3)], vec![], vec![]),
        Err(TriggerError::ZoneCorners { zone: 1 })
    );
    // The bound: the last cell of the largest map is inside, the next one is not.
    let last = MAX_MAP_SIDE - 1;
    assert!(new(vec![zone(0, 0, last, last)], vec![], vec![]).is_ok());
    for bad in [zone(0, 0, MAX_MAP_SIDE, 0), zone(0, 0, 0, MAX_MAP_SIDE)] {
        assert_eq!(
            new(vec![z, bad], vec![], vec![]),
            Err(TriggerError::ZoneOutOfBounds { zone: 1 })
        );
    }
    assert!(new(vec![], vec![object(P0, BARN, last, last, true)], vec![]).is_ok());
    for (x, y) in [(MAX_MAP_SIDE, 0), (0, MAX_MAP_SIDE)] {
        assert_eq!(
            new(vec![], vec![o, object(P0, BARN, x, y, true)], vec![]),
            Err(TriggerError::ObjectOutOfBounds { object: 1 })
        );
    }
    // The indices of the events and the condition.
    assert!(new(vec![z], vec![], with(enter(0, P0))).is_ok());
    assert_eq!(
        new(vec![z], vec![], with(enter(1, P0))),
        Err(TriggerError::UnknownZone { trigger: 0 })
    );
    assert_eq!(
        new(vec![], vec![], with(enter(0, P0))),
        Err(TriggerError::UnknownZone { trigger: 0 })
    );
    assert!(new(vec![], vec![o], with(Event::Destroyed(0))).is_ok());
    assert_eq!(
        new(vec![], vec![o], with(Event::Destroyed(1))),
        Err(TriggerError::UnknownObject { trigger: 0 })
    );
    let standing = |object| {
        vec![trig(
            Lifetime::Once,
            &[Event::Always],
            &[Condition::ObjectStanding(object)],
            &[],
        )]
    };
    assert!(new(vec![], vec![o], standing(0)).is_ok());
    assert_eq!(
        new(vec![], vec![o], standing(1)),
        Err(TriggerError::UnknownObject { trigger: 0 })
    );
}

// ---- EnterZone ----------------------------------------------------------------------------------

/// A unit walks into a zone, out and in again: two edges, two firings of a persistent trigger, in
/// the tick the unit's position first lies in the zone, not in the ticks it stays inside.
#[test]
fn a_unit_walking_in_out_and_in_fires_twice() {
    let r = world_rules(
        vec![zone(10, 10, 12, 10)],
        vec![],
        vec![counted(Lifetime::Persistent, enter(0, P0))],
    );
    let mut w = field(r);
    spawn(&mut w, 0, P0, 6, 10);
    // Where the unit is, from the world, after each tick: the firing must be in the tick of the entry.
    let inside = |w: &World| {
        let (x, y) = w.get(ot::id(0)).unwrap().pos.cell();
        (10..=12).contains(&x) && y == 10
    };
    let mut entries = Vec::new();
    let mut was_inside = false;
    let mut fired = 0;
    for t in 0..260u64 {
        match t {
            1 => walk(&mut w, t, 0, 11, 10),
            80 => walk(&mut w, t, 0, 6, 10),
            160 => walk(&mut w, t, 0, 11, 10),
            _ => {}
        }
        w.step();
        let now = inside(&w);
        let fires = w.trigger_fired(0).unwrap();
        // The firing and the entry are the same tick.
        assert_eq!(fires - fired, u32::from(now && !was_inside), "tick {t}");
        if now && !was_inside {
            entries.push(t);
        }
        fired = fires;
        was_inside = now;
    }
    assert_eq!(entries.len(), 2, "two entries: {entries:?}");
    assert_eq!(w.trigger_fired(0), Some(2));
    assert_eq!(w.trigger_variables(), &[2]);
    // The literal ticks of the two entries.
    assert_eq!(entries, vec![ENTRY_1, ENTRY_2]);
}
/// The unit walks three and a half cells at a tenth of a cell per tick from tick 1 and ends tick 35
/// on the west edge of the zone; the second walk starts at tick 160 and enters in tick 193 (the
/// literal numbers were read off the run; the firing and the position agree in every tick of it).
const ENTRY_1: u64 = 35;
const ENTRY_2: u64 = 193;

/// A unit standing in the zone at the start happens at the first evaluation (all levels start false).
#[test]
fn a_unit_inside_at_the_start_fires_at_the_first_evaluation() {
    let r = world_rules(
        vec![zone(10, 10, 12, 10)],
        vec![],
        vec![counted(Lifetime::Persistent, enter(0, P0))],
    );
    let mut w = field(r);
    spawn(&mut w, 0, P0, 11, 10);
    assert_eq!(firings(&mut w, 0, 10, |_, _| {}), vec![0]);
}

/// Both corners are inside, and so is every cell between; one cell outside on any side is not.
#[test]
fn the_corners_of_a_zone_count() {
    for x in 7..=14 {
        for y in 7..=14 {
            let r = world_rules(
                vec![zone(9, 10, 12, 13)],
                vec![],
                vec![counted(Lifetime::Once, enter(0, P0))],
            );
            let mut w = field(r);
            spawn(&mut w, 0, P0, x, y);
            let got = firings(&mut w, 0, 2, |_, _| {});
            let inside = (9..=12).contains(&x) && (10..=13).contains(&y);
            assert_eq!(got == vec![0], inside, "cell ({x}, {y})");
        }
    }
}

/// A zone that reaches past the edge of the map counts the cells inside the map; two zones that
/// overlap both see a unit in the overlap and each only its own cells.
#[test]
fn zones_past_the_map_edge_and_overlapping_zones() {
    let triggers = || {
        vec![
            counted(Lifetime::Persistent, enter(0, P0)),
            counted(Lifetime::Persistent, enter(1, P0)),
        ]
    };
    // The map is 40 by 40 cells. Zone 0 runs to cell 1000; zone 1 overlaps it on (38..=39, 38..=39).
    let mk = || {
        field(world_rules(
            vec![zone(36, 36, 1000, 1000), zone(30, 30, 39, 39)],
            vec![],
            triggers(),
        ))
    };
    for (x, y, want) in [
        (39, 39, (1, 1)),
        (36, 36, (1, 1)),
        (35, 39, (0, 1)),
        (39, 35, (0, 1)),
        (30, 30, (0, 1)),
        (29, 30, (0, 0)),
    ] {
        let mut w = mk();
        spawn(&mut w, 0, P0, x, y);
        w.step();
        assert_eq!(
            (w.trigger_fired(0), w.trigger_fired(1)),
            (Some(want.0), Some(want.1)),
            "cell ({x}, {y})"
        );
    }
}

/// A unit of another player and a structure inside the zone do not raise the level; the unit of the
/// player does, and each player's event looks at its own units.
#[test]
fn only_a_unit_of_the_player_counts() {
    let triggers = || {
        vec![
            counted(Lifetime::Persistent, enter(0, P0)),
            counted(Lifetime::Persistent, enter(0, P1)),
        ]
    };
    let mk = || field(world_rules(vec![zone(10, 10, 12, 12)], vec![], triggers()));
    // A structure of player 0 and a unit of player 1 inside: player 0's event stays false.
    let mut w = mk();
    ot::place(&mut w, 0, BARN, P0, 11, 11);
    spawn(&mut w, 0, P1, 10, 10);
    let mut seen = Vec::new();
    for _ in 0..5 {
        w.step();
        seen.push((w.trigger_fired(0).unwrap(), w.trigger_fired(1).unwrap()));
    }
    assert_eq!(
        seen,
        vec![(0, 1); 5],
        "player 1's unit counts for player 1 only"
    );
    // The structure of player 1 does not count for player 1 either.
    let mut w = mk();
    ot::place(&mut w, 0, BARN, P1, 11, 11);
    for _ in 0..5 {
        w.step();
    }
    assert_eq!((w.trigger_fired(0), w.trigger_fired(1)), (Some(0), Some(0)));
    // The control: a unit of player 0 inside fires player 0's event.
    let mut w = mk();
    spawn(&mut w, 0, P0, 12, 12);
    w.step();
    assert_eq!((w.trigger_fired(0), w.trigger_fired(1)), (Some(1), Some(0)));
}

/// A unit that is removed while inside makes the level fall; the next one to come makes a new edge.
#[test]
fn a_removed_unit_no_longer_stands_in_the_zone() {
    let r = world_rules(
        vec![zone(10, 10, 12, 10)],
        vec![],
        vec![counted(Lifetime::Persistent, enter(0, P0))],
    );
    let mut w = field(r);
    spawn(&mut w, 0, P0, 11, 10);
    despawn(&mut w, 3, 0);
    spawn(&mut w, 6, P0, 11, 10);
    // Tick 0 the first edge; the unit leaves in tick 3 (level false in tick 3); the new unit
    // appears in tick 6 and makes the second edge in the same tick.
    assert_eq!(firings(&mut w, 0, 10, |_, _| {}), vec![0, 6]);
}

/// The stage runs after the movement of the tick: the firing is in the tick a unit ends in the zone.
/// (A stage placed before the movement would fire one tick late; the walking test above compares
/// the firing with the position after the step.)
#[test]
fn zone_occupancy_is_not_state_only_the_level_bit_is() {
    let r = world_rules(
        vec![zone(10, 10, 12, 10)],
        vec![],
        vec![counted(Lifetime::Persistent, enter(0, P0))],
    );
    let mut w = field(r);
    spawn(&mut w, 0, P0, 11, 10);
    w.step();
    assert_eq!(
        state(&w, 0).levels,
        1,
        "the level of the event is the one bit kept"
    );
    let t = w.triggers.as_ref().unwrap();
    // Everything else the stage holds is the rules, the variables, the bound objects and the flags.
    assert!(t.bound.is_empty() && t.evaluated && !t.changed);
}

// ---- named objects ------------------------------------------------------------------------------

/// A structure and a unit are bound in the first step; what cannot be bound counts as destroyed and
/// is named by `unbound_objects`.
#[test]
fn objects_are_bound_in_the_first_step() {
    let objects = vec![
        object(P0, BARN, 5, 5, true),   // 0: the barn of player 0 (slot 0)
        object(P0, RIFLE, 7, 7, false), // 1: the rifleman at the middle of (7, 7) (slot 1)
        object(P1, BARN, 5, 5, true),   // 2: wrong owner
        object(P0, ot::HQ, 5, 5, true), // 3: wrong kind
        object(P0, BARN, 20, 20, true), // 4: nothing there
        object(P0, RIFLE, 8, 8, false), // 5: no unit there
        object(P1, RIFLE, 7, 7, false), // 6: wrong owner
        object(P0, RIFLE, 5, 5, false), // 7: a unit looked for where a structure stands
    ];
    let r = world_rules(vec![], objects, vec![]);
    let mut w = field(r);
    assert_eq!(
        w.unbound_objects(),
        vec![0, 1, 2, 3, 4, 5, 6, 7],
        "before the first step"
    );
    ot::place(&mut w, 0, BARN, P0, 5, 5);
    spawn(&mut w, 0, P0, 7, 7);
    w.step();
    assert_eq!(w.trigger_object(0), Some(ot::id(0)));
    assert_eq!(w.trigger_object(1), Some(ot::id(1)));
    assert_eq!(w.unbound_objects(), vec![2, 3, 4, 5, 6, 7]);
    for k in 2..8 {
        assert_eq!(w.trigger_object(k), None, "object {k}");
    }
    assert_eq!(w.trigger_object(8), None, "no such object");
    // Not bound again later: a unit that appears afterwards is nobody's object.
    spawn(&mut w, 1, P0, 8, 8);
    w.step();
    assert_eq!(w.unbound_objects(), vec![2, 3, 4, 5, 6, 7]);
}

/// Two objects of the same kind and cell are two different units, in slot order.
#[test]
fn two_objects_on_one_cell_bind_two_units() {
    let objects = vec![object(P0, RIFLE, 7, 7, false); 3];
    let mut w = field(world_rules(vec![], objects, vec![]));
    spawn(&mut w, 0, P0, 7, 7);
    spawn(&mut w, 0, P0, 7, 7);
    w.step();
    assert_eq!(w.trigger_object(0), Some(ot::id(0)));
    assert_eq!(w.trigger_object(1), Some(ot::id(1)));
    assert_eq!(w.unbound_objects(), vec![2]);
}

/// A unit that is not in the middle of its cell is not found, one that moved is not either (the
/// binding is in the first step, before anything moved).
#[test]
fn a_unit_is_found_by_the_middle_of_its_cell() {
    let mut w = field(world_rules(
        vec![],
        vec![object(P0, RIFLE, 7, 7, false)],
        vec![],
    ));
    ot::send(
        &mut w,
        0,
        Command::SpawnUnit {
            kind: RIFLE,
            pos: Vec2::new(Fx::from_int(7), Fx::from_int(7)),
            owner: P0,
        },
    );
    w.step();
    assert_eq!(w.unbound_objects(), vec![0]);
}

#[test]
fn an_object_that_could_not_be_bound_is_destroyed_and_does_not_stand() {
    let r = world_rules(
        vec![],
        vec![object(P0, BARN, 20, 20, true)],
        vec![
            counted(Lifetime::Once, Event::Destroyed(0)),
            trig(
                Lifetime::Persistent,
                &[Event::Always],
                &[Condition::ObjectStanding(0)],
                &[add(0, 100)],
            ),
        ],
    );
    let mut w = field(r);
    assert_eq!(firings(&mut w, 0, 4, |_, _| {}), vec![0]);
    // The condition never held: the counter only has the one from the first trigger.
    assert_eq!(w.trigger_variables(), &[1]);
    assert_eq!(w.trigger_fired(1), Some(0));
}

/// `Destroyed` is true when the bound entity is gone by any way: a command, a kill (zero hit points
/// in a world with destruction) or a sale (after its sale time). `ObjectStanding` goes false first
/// for a structure being sold.
#[test]
fn destroyed_covers_a_despawn_a_kill_and_a_sale() {
    // Two players with construction centres (the match begins in the outcome check of tick 0, so
    // the stage runs from tick 1), a barn each way, and a rifleman each way.
    let objects = vec![
        object(P0, BARN, 8, 8, true),     // 0: sold
        object(P0, BARN, 10, 8, true),    // 1: despawned
        object(P0, RIFLE, 8, 12, false),  // 2: killed
        object(P0, RIFLE, 10, 12, false), // 3: despawned
        object(P0, BARN, 12, 8, true),    // 4: stays
    ];
    let destroyed = |k| counted(Lifetime::Once, Event::Destroyed(k));
    let r = world_rules(
        vec![],
        objects,
        vec![
            destroyed(0),
            destroyed(1),
            destroyed(2),
            destroyed(3),
            destroyed(4),
        ],
    );
    let mut w = ot::fresh_for(Some(&[P0, P1]), ot::RULES)
        .with_triggers(r)
        .unwrap();
    ot::place(&mut w, 0, ot::HQ, P0, 4, 30); // slot 0
    ot::place(&mut w, 0, ot::HQ, P1, 20, 30); // slot 1
    ot::place(&mut w, 0, BARN, P0, 8, 8); // slot 2
    ot::place(&mut w, 0, BARN, P0, 10, 8); // slot 3
    ot::place(&mut w, 0, BARN, P0, 12, 8); // slot 4
    spawn(&mut w, 0, P0, 8, 12); // slot 5
    spawn(&mut w, 0, P0, 10, 12); // slot 6
    // The sale at tick 5 takes `SELL_TICKS` (10) ticks.
    ot::send(
        &mut w,
        5,
        Command::Sell {
            structure: ot::id(2),
        },
    );
    despawn(&mut w, 7, 3);
    despawn(&mut w, 9, 6);
    let mut when = [None; 5];
    for _ in 0..40 {
        let t = w.tick().0;
        if t == 12 {
            // Zero hit points: `reap` removes the rifleman in this very tick.
            w.entities.hp[5] = 0;
        }
        w.step();
        for (k, at) in when.iter_mut().enumerate() {
            if at.is_none() && w.trigger_fired(k) == Some(1) {
                *at = Some(t);
            }
        }
    }
    assert_eq!(when[4], None, "the barn that stays");
    assert_eq!(when[1], Some(7), "despawn by a command");
    assert_eq!(when[3], Some(9), "despawn by a command");
    assert_eq!(when[2], Some(12), "a kill");
    assert_eq!(when[0], Some(SALE_GONE), "a sale, once the barn leaves");
}
const SALE_GONE: u64 = 15;

/// `ObjectStanding` for a structure follows `World::stands`: false while it is being sold, while it
/// is under construction and once it is gone; for a unit, alive.
#[test]
fn object_standing_follows_the_object() {
    let objects = vec![
        object(P0, BARN, 8, 8, true),    // 0: sold at tick 6
        object(P0, BARN, 10, 8, true),   // 1: under construction from tick 3 to 6
        object(P0, RIFLE, 8, 12, false), // 2: despawned at tick 8
    ];
    let holds = |k| {
        trig(
            Lifetime::Persistent,
            &[Event::Always],
            &[Condition::ObjectStanding(k)],
            &[add(k, 1)],
        )
    };
    let r = TriggerRules::new(
        vec![],
        objects,
        vec![0, 0, 0],
        vec![holds(0), holds(1), holds(2)],
    )
    .unwrap();
    let mut w = field(r);
    ot::place(&mut w, 0, BARN, P0, 8, 8);
    ot::place(&mut w, 0, BARN, P0, 10, 8);
    spawn(&mut w, 0, P0, 8, 12);
    ot::send(
        &mut w,
        6,
        Command::Sell {
            structure: ot::id(0),
        },
    );
    despawn(&mut w, 8, 2);
    let mut rows = Vec::new();
    for _ in 0..20 {
        let t = w.tick().0;
        if t == 3 {
            w.entities.build_left[1] = 3;
        }
        let before = w.trigger_variables().to_vec();
        w.step();
        let after = w.trigger_variables();
        rows.push((t, (0..3).map(|k| after[k] - before[k]).collect::<Vec<_>>()));
    }
    let stands = |k: usize| -> Vec<u64> {
        rows.iter()
            .filter(|(_, d)| d[k] == 1)
            .map(|(t, _)| *t)
            .collect()
    };
    // The barn being sold stops standing in the tick of the Sell command (tick 6): its counter ran
    // in ticks 0..=5 only.
    assert_eq!(stands(0), (0..=5).collect::<Vec<u64>>());
    // Under construction with 3 ticks to go from the step of tick 3; it completes in tick 5 (the
    // stage runs after construction), so it stands again from tick 5 on
    assert_eq!(
        stands(1),
        vec![
            0, 1, 2, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19
        ]
    );
    // The unit is alive up to the despawn of tick 8 (the stage runs after it).
    assert_eq!(stands(2), (0..=7).collect::<Vec<u64>>());
}

// ---- AllDestroyed -------------------------------------------------------------------------------

/// Fires in the tick the last thing of the player leaves, not earlier; the world is asked at the
/// first evaluation and in ticks where `changed` is set (here: a removal) only.
#[test]
fn all_destroyed_fires_when_the_last_thing_leaves() {
    let r = world_rules(
        vec![],
        vec![],
        vec![counted(Lifetime::Once, Event::AllDestroyed(P1))],
    );
    let mut w = field(r);
    ot::place(&mut w, 0, BARN, P1, 20, 20); // slot 0: a structure that stands
    spawn(&mut w, 0, P1, 22, 22); // slot 1: an armed unit
    spawn(&mut w, 0, P0, 5, 5); // slot 2: another player's, never counts
    despawn(&mut w, 5, 1); // the unit leaves: the barn still stands
    despawn(&mut w, 8, 0); // the last thing leaves
    let got = firings(&mut w, 0, 14, |_, _| {});
    // Scans: the first evaluation (tick 0), tick 5 and tick 8 (a removal each), no other.
    assert_eq!(got, vec![8]);
    assert_eq!(w.triggers.as_ref().unwrap().scans, 3);
}

/// The first evaluation looks: a player who has nothing at the start fires at once (the level
/// starts false). Ticks where `changed` is not set do not look again.
#[test]
fn all_destroyed_at_the_first_evaluation_and_no_scan_unless_changed() {
    let r = world_rules(
        vec![],
        vec![],
        vec![
            counted(Lifetime::Persistent, Event::AllDestroyed(P1)),
            counted(Lifetime::Persistent, Event::AllDestroyed(P0)),
        ],
    );
    let mut w = field(r);
    spawn(&mut w, 0, P0, 5, 5);
    for t in 0..30 {
        w.step();
        assert!(
            !w.triggers.as_ref().unwrap().changed,
            "false between steps (tick {t})"
        );
    }
    // Player 1 has nothing: its edge was at tick 0 and stays true. Player 0 has a rifleman.
    assert_eq!((w.trigger_fired(0), w.trigger_fired(1)), (Some(1), Some(0)));
    // Two events, two players: two scans at the first evaluation, none in the 29 quiet ticks.
    assert_eq!(w.triggers.as_ref().unwrap().scans, 2);
    // A removal makes the next evaluation look again.
    despawn(&mut w, 30, 0);
    w.step();
    assert_eq!(w.trigger_fired(1), Some(1), "player 0 has nothing left");
    assert_eq!(w.triggers.as_ref().unwrap().scans, 4);
}

/// The rule of `Goal::NothingLeft` in time: a structure that is being sold stands no more from the
/// tick of the Sell command, so the trigger fires in that very tick (the match looks then too), not
/// when the sale is over and not at some later removal. An unrelated birth and death of another
/// player, at other ticks, does not move the firing tick.
#[test]
fn all_destroyed_is_the_rule_of_nothing_left() {
    const SELL_AT: u64 = 4;
    // (born, died) of player 0's unit: before the sale, during it, after the barn has left (the sale
    // ends in tick 14); None for no unrelated event at all.
    for unrelated in [None, Some((1, 2)), Some((5, 9)), Some((16, 18))] {
        let r = world_rules(
            vec![],
            vec![],
            vec![counted(Lifetime::Once, Event::AllDestroyed(P1))],
        );
        let mut w = field(r);
        ot::place(&mut w, 0, BARN, P1, 20, 20);
        w.schedule(
            Tick(SELL_AT),
            P1,
            Command::Sell {
                structure: ot::id(0),
            },
        )
        .unwrap();
        if let Some((born, died)) = unrelated {
            spawn(&mut w, born, P0, 5, 5);
            // Slot 1 while the barn holds slot 0; the freed slot 0 (generation 1) after tick 14 is over.
            let id = if born < 14 {
                ot::id(1)
            } else {
                EntityId::new(0, 1)
            };
            ot::send(&mut w, died, Command::Despawn { id });
        }
        assert_eq!(
            firings(&mut w, 0, 20, |_, _| {}),
            vec![SELL_AT],
            "unrelated events {unrelated:?}"
        );
    }
}

/// The level follows the last look, and a gain makes a look: a player who has nothing, then
/// something again, then nothing again makes the edge twice (a persistent trigger fires twice).
#[test]
fn all_destroyed_fires_again_after_the_player_owns_something_again() {
    let r = world_rules(
        vec![],
        vec![],
        vec![counted(Lifetime::Persistent, Event::AllDestroyed(P1))],
    );
    let mut w = field(r);
    spawn(&mut w, 0, P1, 20, 20); // slot 0
    despawn(&mut w, 5, 0); // nothing left: the edge
    spawn(&mut w, 10, P1, 22, 22); // a gain, in the freed slot 0 (generation 1)
    ot::send(
        &mut w,
        15,
        Command::Despawn {
            id: EntityId::new(0, 1),
        },
    ); // nothing left again
    assert_eq!(firings(&mut w, 0, 20, |_, _| {}), vec![5, 15]);
    assert_eq!(w.trigger_variables(), &[2]);
}

/// The same for a structure that is completed (no spawn in that tick): the level falls when it
/// stands, so the next loss is an edge again. The unfinished barn is made by hand: three ticks of
/// construction left from the step of tick 3, so it is complete in tick 5 (the step of that tick).
#[test]
fn all_destroyed_looks_again_when_a_structure_is_completed() {
    let r = world_rules(
        vec![],
        vec![],
        vec![counted(Lifetime::Persistent, Event::AllDestroyed(P1))],
    );
    let mut w = field(r);
    ot::place(&mut w, 0, BARN, P1, 20, 20); // slot 0
    spawn(&mut w, 0, P1, 22, 22); // slot 1
    w.schedule(
        Tick(10),
        P1,
        Command::Sell {
            structure: ot::id(0),
        },
    )
    .unwrap();
    let got = firings(&mut w, 0, 14, |w, t| {
        if t == 3 {
            // The unit dies in this step and the barn is not complete: nothing left.
            w.entities.build_left[0] = 3;
            w.despawn(ot::id(1));
        }
    });
    // Nothing left in tick 3; the barn stands again from tick 5 (a look: the level falls); the
    // sale of tick 10 makes it nothing left again: the second edge.
    assert_eq!(got, vec![3, 10]);
}

/// One scan per asked player and look: many events on one player share it.
#[test]
fn all_destroyed_is_asked_once_per_player_and_look() {
    let r = world_rules(
        vec![],
        vec![],
        vec![
            counted(Lifetime::Persistent, Event::AllDestroyed(P1)),
            counted(Lifetime::Persistent, Event::AllDestroyed(P1)),
            trig(
                Lifetime::Persistent,
                &[Event::AllDestroyed(P1), Event::AllDestroyed(P0)],
                &[],
                &[add(0, 1)],
            ),
        ],
    );
    let mut w = field(r);
    spawn(&mut w, 0, P0, 5, 5); // slot 0
    w.step();
    // Player 1 and player 0 are each asked once, though four events name them.
    assert_eq!(w.triggers.as_ref().unwrap().scans, 2);
    despawn(&mut w, 1, 0);
    w.step();
    assert_eq!(w.triggers.as_ref().unwrap().scans, 4);
}

/// A named object dies and another entity takes its slot: the id of the object is stale, so
/// `Destroyed` stays true and `ObjectStanding` stays false, whatever stands in the slot now.
#[test]
fn a_named_object_stays_destroyed_when_its_slot_is_reused() {
    let r = TriggerRules::new(
        vec![],
        vec![object(P0, RIFLE, 7, 7, false)],
        vec![0, 0],
        vec![
            trig(
                Lifetime::Persistent,
                &[Event::Destroyed(0)],
                &[],
                &[add(0, 1)],
            ),
            trig(
                Lifetime::Persistent,
                &[Event::Always],
                &[Condition::ObjectStanding(0)],
                &[add(1, 1)],
            ),
        ],
    )
    .unwrap();
    let mut w = field(r);
    spawn(&mut w, 0, P0, 7, 7); // slot 0, the object
    despawn(&mut w, 5, 0);
    spawn(&mut w, 6, P0, 7, 7); // the freed slot 0, generation 1, on the same cell and kind
    for _ in 0..12 {
        w.step();
    }
    assert_eq!(w.entities.generation[0], 1, "the slot was reused");
    assert!(w.entities.alive[0]);
    // Destroyed: one edge (tick 5), and the level is still true for the live slot.
    assert_eq!(w.trigger_fired(0), Some(1));
    assert_eq!(state(&w, 0).levels, 1);
    // It stood in ticks 0 to 4 and never again.
    assert_eq!(w.trigger_variables(), &[1, 5]);
}

/// Binding by kind: a unit of another kind on the cell is not the object.
#[test]
fn a_unit_of_another_kind_on_the_cell_is_not_the_object() {
    // A unit of a kind outside the tables, made directly (a command only makes unit kinds).
    const OTHER: Kind = Kind(9);
    let hq_unit = |w: &mut World| {
        w.spawn(OTHER, mid(7, 7), P0).unwrap();
    };
    let mut w = field(world_rules(
        vec![],
        vec![object(P0, RIFLE, 7, 7, false)],
        vec![],
    ));
    hq_unit(&mut w);
    w.step();
    assert_eq!(w.unbound_objects(), vec![0]);
    // The control: an object of that kind does bind the same unit (the test is about the kind).
    let mut w = field(world_rules(
        vec![],
        vec![object(P0, OTHER, 7, 7, false)],
        vec![],
    ));
    hq_unit(&mut w);
    w.step();
    assert!(w.unbound_objects().is_empty());
}

/// A trigger that is done watches nothing: the units are not walked for its zone.
#[test]
fn a_trigger_that_is_done_does_not_make_the_stage_walk_the_units() {
    let r = world_rules(
        vec![zone(10, 10, 12, 10)],
        vec![],
        vec![counted(Lifetime::Once, enter(0, P0))],
    );
    let mut w = field(r);
    spawn(&mut w, 0, P0, 11, 10);
    for _ in 0..10 {
        w.step();
    }
    assert_eq!(w.trigger_fired(0), Some(1));
    assert_eq!(
        w.triggers.as_ref().unwrap().walks,
        1,
        "only the tick it fired in"
    );
}

/// In a world with a match the stage is skipped until the match begins: what changed in those
/// ticks does not stay set (the flag is scratch, false after every step).
#[test]
fn the_change_flag_is_cleared_in_the_ticks_the_stage_does_not_run() {
    let r = rules(
        &[0],
        vec![counted(Lifetime::Persistent, Event::AllDestroyed(P1))],
    );
    let mut w = match_world(r);
    spawn(&mut w, 1, P0, 5, 5);
    for t in 0..3 {
        w.step();
        assert!(!w.match_begun(), "tick {t}");
        assert!(
            !w.triggers.as_ref().unwrap().changed,
            "the stage skipped tick {t}"
        );
    }
}

// ---- Built --------------------------------------------------------------------------------------

/// A factory, a man to make, two players; no match, no money.
fn factory_world(r: TriggerRules) -> World {
    let fp = Footprint {
        width: 1,
        height: 1,
    };
    let man = UnitStats {
        kind: MAN,
        hp: 10,
        movement_class: Some(1),
        speed_per_tick: Fx::from_ratio(1, 10),
        turn_per_tick: 8,
        size: Fx::from_ratio(1, 2),
        footprint: None,
        weapon_range: Fx::ZERO,
        turret_per_tick: 0,
    };
    let factory = UnitStats {
        kind: FACTORY,
        hp: 50,
        movement_class: None,
        speed_per_tick: Fx::ZERO,
        turn_per_tick: 0,
        size: Fx::ZERO,
        footprint: Some(fp),
        ..man
    };
    let building = BuildingStats {
        kind: FACTORY,
        footprint: fp,
        function: BuildingFunction::InfantryFactory,
        exit_side: Some(Side::PosX),
        build_ticks: 10,
        cost: Some(10),
        power: 0,
        factions: 1,
        requires: Vec::new(),
        build_radius: 0,
    };
    let table = ProductionTable::new(
        vec![UnitBuild {
            kind: MAN,
            factory: BuildingFunction::InfantryFactory,
            cost: 5,
            build_ticks: 10,
            factions: 1,
            requires: Vec::new(),
        }],
        Vec::new(),
    )
    .unwrap();
    World::new(WorldConfig::new(1).with_map_size(32, 32))
        .unwrap()
        .with_units(UnitTable::new(vec![man, factory]).unwrap())
        .unwrap()
        .with_buildings(BuildingTable::new(vec![building]).unwrap())
        .unwrap()
        .with_production(
            ProductionRules {
                queue_limit: 3,
                exit_radius: 2,
                build_speed: BuildSpeed::FULL,
            },
            table,
        )
        .unwrap()
        .with_player_factions(&[(P0, 1), (P1, 1)])
        .unwrap()
        .with_triggers(r)
        .unwrap()
}

fn place_factory(w: &mut World, tick: u64, owner: PlayerId, x: u32) {
    ot::send(
        w,
        tick,
        Command::PlaceStructure {
            kind: FACTORY,
            cell: Cell::new(x, 10),
            owner,
        },
    );
}

fn built(player: PlayerId, kind: Kind) -> Event {
    Event::Built { player, kind }
}

/// A start object placed at tick 0 is not a completion; a structure that is completed is, in its
/// tick, for its owner and its kind only.
#[test]
fn built_fires_for_a_completed_structure_and_not_for_a_start_object() {
    let r = || {
        world_rules(
            vec![],
            vec![],
            vec![
                counted(Lifetime::Persistent, built(P0, FACTORY)),
                counted(Lifetime::Persistent, built(P1, FACTORY)),
                counted(Lifetime::Persistent, built(P0, MAN)),
            ],
        )
    };
    // The start objects alone: nothing in 20 ticks.
    let mut w = factory_world(r());
    place_factory(&mut w, 0, P0, 10);
    place_factory(&mut w, 0, P1, 14);
    for _ in 0..20 {
        w.step();
    }
    assert_eq!(
        (w.trigger_fired(0), w.trigger_fired(1), w.trigger_fired(2)),
        (Some(0), Some(0), Some(0)),
        "a start object is not a completion"
    );
    // The factory of player 0 under construction from tick 1 with 3 ticks to go completes in tick 3 of the run
    let mut w = factory_world(r());
    place_factory(&mut w, 0, P0, 10);
    place_factory(&mut w, 0, P1, 14);
    let mut got: [Vec<u64>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for _ in 0..8 {
        let t = w.tick().0;
        if t == 1 {
            w.entities.build_left[0] = 3;
        }
        let before: Vec<u32> = (0..3).map(|k| w.trigger_fired(k).unwrap()).collect();
        w.step();
        for k in 0..3 {
            if w.trigger_fired(k).unwrap() != before[k] {
                got[k].push(t);
            }
        }
    }
    assert_eq!(got[0], vec![3], "the owner's completion, in its tick");
    assert!(
        got[1].is_empty(),
        "another player's completion does not count"
    );
    assert!(got[2].is_empty(), "another kind does not count");
}

/// The event is momentary: two structures that complete in consecutive ticks fire a persistent
/// trigger in both (no false-to-true edge between them).
#[test]
fn built_happens_in_every_tick_it_is_true() {
    let r = world_rules(
        vec![],
        vec![],
        vec![counted(Lifetime::Persistent, built(P0, FACTORY))],
    );
    let mut w = factory_world(r);
    place_factory(&mut w, 0, P0, 10);
    place_factory(&mut w, 0, P0, 14);
    let got = firings(&mut w, 0, 8, |w, t| {
        if t == 1 {
            w.entities.build_left[0] = 3;
            w.entities.build_left[1] = 4;
        }
    });
    assert_eq!(got, vec![3, 4]);
    assert_eq!(w.trigger_variables(), &[2]);
}

/// A produced unit fires `Built` in the tick it is put on the map, for the owner of the factory.
#[test]
fn built_fires_for_a_produced_unit() {
    let r = world_rules(
        vec![],
        vec![],
        vec![
            counted(Lifetime::Persistent, built(P0, MAN)),
            counted(Lifetime::Persistent, built(P1, MAN)),
        ],
    );
    let mut w = factory_world(r);
    place_factory(&mut w, 0, P0, 10);
    ot::send(
        &mut w,
        1,
        Command::QueueUnit {
            factory: ot::id(0),
            kind: MAN,
        },
    );
    let got = firings(&mut w, 0, 30, |_, _| {});
    assert_eq!(got, vec![PRODUCED_AT]);
    assert_eq!(w.trigger_fired(1), Some(0), "the other player's event");
}
const PRODUCED_AT: u64 = 10;

// ---- Time delayed by a condition (nit B of the review of #189) -----------------------------------

/// A persistent `Time(5)` whose firing waits for a condition: the next firing is at that firing's
/// tick plus 5, not 5 after the tick the event happened.
#[test]
fn a_persistent_time_delayed_by_a_condition_restarts_from_the_firing() {
    let r = rules(
        &[0],
        vec![trig(
            Lifetime::Persistent,
            &[Event::Time(5)],
            &[Condition::VariableAtLeast {
                variable: 0,
                value: 1,
            }],
            &[],
        )],
    );
    let mut w = plain(r);
    let got = firings(&mut w, 0, 26, |w, t| {
        if t == 12 {
            w.triggers.as_mut().unwrap().variables[0] = 1;
        }
    });
    // The event happens at tick 5 (pending), the condition holds from tick 12: it fires then, and
    // again 5 ticks after that firing.
    assert_eq!(got, vec![12, 17, 22]);
}

// ---- checksum -----------------------------------------------------------------------------------

/// A small world with a zone, two named objects and all the world events.
fn pinned_world() -> World {
    let r = world_rules(
        vec![zone(10, 10, 12, 10)],
        vec![
            object(P0, BARN, 8, 8, true),
            object(P0, RIFLE, 8, 12, false),
        ],
        vec![
            counted(Lifetime::Persistent, enter(0, P0)),
            counted(Lifetime::Once, Event::Destroyed(1)),
            counted(Lifetime::Once, Event::AllDestroyed(P1)),
            counted(Lifetime::Persistent, built(P0, BARN)),
            trig(
                Lifetime::Persistent,
                &[Event::Time(4)],
                &[Condition::ObjectStanding(0)],
                &[add(0, 10)],
            ),
        ],
    );
    let mut w = field(r);
    ot::place(&mut w, 0, BARN, P0, 8, 8);
    spawn(&mut w, 0, P0, 8, 12);
    spawn(&mut w, 0, P0, 11, 10);
    despawn(&mut w, 6, 1);
    w
}

#[test]
fn a_world_with_zones_and_a_bound_object_has_a_pinned_checksum() {
    let mut w = pinned_world();
    for _ in 0..20 {
        w.step();
    }
    // Entered at 0 (the unit starts inside, +1), the rifleman object removed at 6 (+1), player 1
    // has nothing from the first evaluation (+1), the barn stands: Time(4) fires at 4, 8, 12, 16 (+10 each).
    assert_eq!(w.trigger_variables(), &[3 + 4 * 10]);
    assert_eq!(w.trigger_fired(1), Some(1));
    assert_eq!(w.trigger_fired(2), Some(1));
    assert_eq!(w.checksum(), PINNED_WORLD);
}
const PINNED_WORLD: u64 = 0xba3d_9ef9_95c9_a668;

/// Every part of the world events is in the hash: each zone corner, each field of an object, each
/// event and condition variant, the bound ids and the flag that the stage has evaluated.
#[test]
fn zones_objects_and_the_bound_ids_are_in_the_checksum() {
    let base = pinned_world().checksum();
    let from_rules = |f: &dyn Fn(&mut TriggerRules)| {
        let mut r = world_rules(
            vec![zone(10, 10, 12, 10)],
            vec![
                object(P0, BARN, 8, 8, true),
                object(P0, RIFLE, 8, 12, false),
            ],
            vec![counted(Lifetime::Persistent, enter(0, P0))],
        );
        f(&mut r);
        field(r).checksum()
    };
    let zero = from_rules(&|_| {});
    type Case<'a> = (&'a str, &'a dyn Fn(&mut TriggerRules));
    let cases: [Case; 14] = [
        ("zone min x", &|r| r.zones[0].min.x = 9),
        ("zone min y", &|r| r.zones[0].min.y = 9),
        ("zone max x", &|r| r.zones[0].max.x = 13),
        ("zone max y", &|r| r.zones[0].max.y = 11),
        ("a zone more", &|r| r.zones.push(zone(1, 1, 1, 1))),
        ("object owner", &|r| r.objects[0].owner = P1),
        ("object kind", &|r| r.objects[0].kind = ot::HQ),
        ("object x", &|r| r.objects[0].cell.x = 9),
        ("object y", &|r| r.objects[0].cell.y = 9),
        ("object structure", &|r| r.objects[1].is_structure = true),
        ("an object more", &|r| {
            r.objects.push(object(P0, BARN, 1, 1, true))
        }),
        ("enter zone player", &|r| {
            r.triggers[0].events[0] = enter(0, P1)
        }),
        ("enter to destroyed", &|r| {
            r.triggers[0].events[0] = Event::Destroyed(0)
        }),
        ("destroyed to all destroyed", &|r| {
            r.triggers[0].events[0] = Event::AllDestroyed(P0)
        }),
    ];
    let mut seen = vec![zero];
    for (name, f) in cases {
        let c = from_rules(f);
        assert!(!seen.contains(&c), "{name} is not in the checksum");
        seen.push(c);
    }
    // The rest of the event and condition variants differ too.
    let ev = |e: Event| {
        let mut r = world_rules(
            vec![zone(1, 1, 1, 1)],
            vec![object(P0, BARN, 1, 1, true)],
            vec![],
        );
        r.triggers.push(trig(Lifetime::Once, &[e], &[], &[]));
        field(r).checksum()
    };
    let events = [
        ev(Event::Destroyed(0)),
        ev(Event::AllDestroyed(P0)),
        ev(built(P0, BARN)),
        ev(built(P1, BARN)),
        ev(built(P0, ot::HQ)),
        ev(enter(0, P0)),
    ];
    for (i, a) in events.iter().enumerate() {
        assert!(!events[..i].contains(a), "event variant {i}");
    }
    let cond = |c: Condition| {
        let mut r = world_rules(vec![], vec![object(P0, BARN, 1, 1, true)], vec![]);
        r.triggers
            .push(trig(Lifetime::Once, &[Event::Always], &[c], &[]));
        field(r).checksum()
    };
    assert_ne!(
        cond(Condition::ObjectStanding(0)),
        cond(Condition::MoneyAtLeast {
            player: P0,
            credits: 0
        })
    );
    // The state: the bound ids, the first-evaluation flag and the rules digest.
    let mut w = pinned_world();
    w.step();
    let moved = w.checksum();
    let changed = |f: &dyn Fn(&mut Triggers)| {
        let mut v = w.clone();
        f(v.triggers.as_mut().unwrap());
        v.checksum()
    };
    let mut seen = vec![moved];
    for (name, c) in [
        (
            "bound id",
            changed(&|t| t.bound[0] = Some(EntityId::new(9, 0))),
        ),
        (
            "bound generation",
            changed(&|t| t.bound[0] = Some(EntityId::new(0, 1))),
        ),
        ("bound none", changed(&|t| t.bound[0] = None)),
        ("evaluated", changed(&|t| t.evaluated = false)),
    ] {
        assert!(!seen.contains(&c), "{name} is not in the checksum");
        seen.push(c);
    }
    assert_ne!(base, moved);
}

/// The stored digest is the hash of the rules (nit A of the review of #189): it follows the rules
/// of the world it was made for.
#[test]
fn the_digest_is_the_hash_of_the_rules() {
    let w = pinned_world();
    let t = w.triggers.as_ref().unwrap();
    let mut h = Fnv1a64::new();
    t.rules.write_hash(&mut h);
    assert_eq!(t.digest, h.finish());
    // And it differs between two rule sets.
    let other = plain(rules(&[1], vec![]));
    assert_ne!(other.triggers.as_ref().unwrap().digest, t.digest);
}

/// The scratch flag and the counter of the test are not state: equal worlds, equal checksums.
#[test]
fn changed_is_scratch_it_is_not_part_of_equality_or_the_hash() {
    let mut a = pinned_world();
    a.step();
    let mut b = a.clone();
    b.triggers.as_mut().unwrap().changed = true;
    b.triggers.as_mut().unwrap().scans += 5;
    assert!(a == b);
    assert_eq!(a.checksum(), b.checksum());
}

/// `AllDestroyed` fires in the same tick as the `NothingLeft` defeat of the same player, in a match
/// world with three players: when the last thing is sold, despawned or killed (structure or unit).
#[test]
fn all_destroyed_fires_in_the_tick_of_the_nothing_left_defeat() {
    use crate::outcome::{Goal, Goals, MatchRules};
    let p2 = PlayerId(2);
    // 0: the HQ is sold last, 1: despawned last, 2: killed last; 3: the unit is killed last.
    for variant in 0..4 {
        let mr = MatchRules::new(&[P0, P1, p2])
            .unwrap()
            .with_goals(
                P1,
                Goals::new(&[Goal::NothingLeft], &[Goal::LastInMatch]).unwrap(),
            )
            .unwrap();
        let r = world_rules(
            vec![],
            vec![],
            vec![counted(Lifetime::Once, Event::AllDestroyed(P1))],
        );
        let mut w = ot::fresh_with_rules(mr).with_triggers(r).unwrap();
        ot::place(&mut w, 0, HQ, P0, 4, 30); // slot 0
        ot::place(&mut w, 0, HQ, P1, 20, 30); // slot 1
        ot::place(&mut w, 0, HQ, p2, 30, 10); // slot 2
        spawn(&mut w, 0, P1, 10, 10); // slot 3, armed
        let mut fired = None;
        for _ in 0..40 {
            let t = w.tick().0;
            match (variant, t) {
                (0..=2, 3) => w
                    .schedule(Tick(3), P0, Command::Despawn { id: ot::id(3) })
                    .unwrap(),
                (3, 3) => w
                    .schedule(Tick(3), P0, Command::Despawn { id: ot::id(1) })
                    .unwrap(),
                (0, 7) => w
                    .schedule(
                        Tick(7),
                        P1,
                        Command::Sell {
                            structure: ot::id(1),
                        },
                    )
                    .unwrap(),
                (1, 7) => w
                    .schedule(Tick(7), P0, Command::Despawn { id: ot::id(1) })
                    .unwrap(),
                (2, 7) => w.entities.hp[1] = 0,
                (3, 7) => w.entities.hp[3] = 0,
                _ => {}
            }
            let was = w.trigger_fired(0).unwrap();
            w.step();
            if fired.is_none() && w.trigger_fired(0).unwrap() != was {
                fired = Some(Tick(t));
            }
        }
        let defeat = w.defeat_tick(P1);
        assert!(defeat.is_some(), "variant {variant}");
        assert_eq!(fired, defeat, "variant {variant}");
    }
}

mod saving;
