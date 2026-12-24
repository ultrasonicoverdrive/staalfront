//! WP12.8-2: mission teams. The limits of the rules and their bytes in the hash; where the members come
//! (search order, ground per movement class, too little room, waiting for room); one life at a time,
//! `TeamDestroyed`, `TeamAlive`, `DisbandTeam`; the order list step by step with the literal tick each
//! step ends at; the arrival rule with its limit; the bound on loops; and the patrol of the first
//! mission as a whole.

use super::*;
use crate::armor::ArmorTable;
use crate::movement::{ClassCosts, Cost, MovementTable};
use crate::orders::{GuardTarget, Order};
use crate::outcome::{MatchResult, MatchRules, Verdict};
use crate::path::RouteState;
use crate::targeting::TargetingConfig;
use crate::terrain::{Terrain, TerrainDef, TerrainFlags, TerrainId};
use crate::triggers::teams::{
    MARCH_LIMIT_TICKS, MAX_TEAM_SIZE, MAX_TEAM_TICKS, MAX_TEAMS, under_way,
};
use crate::weapons::{Loadout, Mount, ProjectileKind, WeaponStats, WeaponTable};

const RIFLEMAN: Kind = ot::RIFLEMAN;

fn zone(x0: u32, y0: u32, x1: u32, y1: u32) -> Zone {
    Zone {
        min: Cell::new(x0, y0),
        max: Cell::new(x1, y1),
    }
}

/// The zone of one cell.
fn spot(x: u32, y: u32) -> Zone {
    zone(x, y, x, y)
}

fn team(owner: PlayerId, members: &[(Kind, u32)], orders: &[TeamOrder]) -> Team {
    Team {
        owner,
        members: members.to_vec(),
        orders: orders.to_vec(),
    }
}

/// Fires once at tick `t` (0 is the first tick).
fn once(t: u32, actions: &[Action]) -> Trigger {
    let event = if t == 0 {
        Event::Always
    } else {
        Event::Time(t)
    };
    trig(Lifetime::Once, &[event], &[], actions)
}

const SPAWN: Action = Action::SpawnTeam { team: 0, zone: 0 };

fn set(variable: u16, value: i32) -> TeamOrder {
    TeamOrder::SetVariable { variable, value }
}

fn with(zones: Vec<Zone>, triggers: Vec<Trigger>, teams: Vec<Team>) -> TriggerRules {
    TriggerRules::with_teams(zones, vec![], vec![0, 0], triggers, teams).unwrap()
}

/// Riflemen (two cells per second), huts and weapons on 40 by 40 cells, no match.
fn field(r: TriggerRules) -> World {
    ot::fresh_for(None, ot::RULES).with_triggers(r).unwrap()
}

/// One team of `n` riflemen of player 1 that comes round zone 0 at tick 0 (the first).
fn squad(zones: Vec<Zone>, n: u32, orders: &[TeamOrder]) -> World {
    field(with(
        zones,
        vec![once(0, &[SPAWN])],
        vec![team(P1, &[(RIFLEMAN, n)], orders)],
    ))
}

fn members(w: &World) -> Vec<EntityId> {
    w.trigger_team(0).unwrap().members.to_vec()
}

fn pos(w: &World, id: EntityId) -> Vec2 {
    w.entities.pos[w.live_index(id).unwrap()]
}

fn cells(w: &World) -> Vec<(i32, i32)> {
    members(w).iter().map(|&id| pos(w, id).cell()).collect()
}

fn run_to(w: &mut World, tick: u64) {
    while w.tick().0 < tick {
        w.step();
    }
}

/// Steps until variable `v` is not zero any more; the tick that set it. Fails after `limit`.
fn tick_set(w: &mut World, v: usize, limit: u64) -> u64 {
    while w.tick().0 <= limit {
        let t = w.tick().0;
        w.step();
        if w.trigger_variables()[v] != 0 {
            return t;
        }
    }
    panic!("variable {v} is still zero after tick {limit}");
}

fn kill_all(w: &mut World) {
    for id in members(w) {
        assert!(w.despawn(id));
    }
}

// ---- the rules ----------------------------------------------------------------------------------

/// Mutations: any bound of `teams::check` moved by one, or a check left out.
#[test]
fn the_limits_of_a_team_are_checked() {
    let check = |teams: Vec<Team>| {
        TriggerRules::with_teams(vec![spot(1, 1)], vec![], vec![0], vec![], teams).map(|_| ())
    };
    let men = |m: &[(Kind, u32)]| check(vec![team(P1, m, &[])]);
    let orders = |o: &[TeamOrder]| check(vec![team(P1, &[(RIFLEMAN, 1)], o)]);
    let bad_men = Err(TriggerError::TeamMembers { team: 0 });
    let bad_order = |step| Err(TriggerError::TeamOrder { team: 0, step });

    let one = team(P1, &[(RIFLEMAN, 1)], &[]);
    assert_eq!(MAX_TEAMS, 64);
    assert_eq!(check(vec![one.clone(); 64]), Ok(()));
    assert_eq!(check(vec![one; 65]), Err(TriggerError::TooManyTeams));

    assert_eq!(MAX_TEAM_SIZE, 256);
    assert_eq!(men(&[]), bad_men);
    assert_eq!(men(&[(RIFLEMAN, 0)]), bad_men);
    assert_eq!(men(&[(RIFLEMAN, 200), (RIFLEMAN, 56)]), Ok(()));
    assert_eq!(men(&[(RIFLEMAN, 200), (RIFLEMAN, 57)]), bad_men);
    assert_eq!(men(&[(RIFLEMAN, u32::MAX), (RIFLEMAN, 1)]), bad_men);
    assert_eq!(men(&[(RIFLEMAN, 1); 32]), Ok(()));
    assert_eq!(men(&[(RIFLEMAN, 1); 33]), bad_men);

    assert_eq!(orders(&[TeamOrder::Wait(1); 32]), Ok(()));
    assert_eq!(
        orders(&[TeamOrder::Wait(1); 33]),
        Err(TriggerError::TooManyTeamOrders { team: 0 })
    );
    assert_eq!(MAX_TEAM_TICKS, 1_000_000);
    let wait = TeamOrder::Wait(1);
    for (order, ok) in [
        (TeamOrder::MoveTo(0), true),
        (TeamOrder::MoveTo(1), false),
        (TeamOrder::AttackMove(0), true),
        (TeamOrder::AttackMove(1), false),
        (TeamOrder::Guard(0), false),
        (TeamOrder::Guard(1_000_000), true),
        (TeamOrder::Guard(1_000_001), false),
        (TeamOrder::Wait(0), false),
        (TeamOrder::Wait(1_000_001), false),
        (TeamOrder::Loop(0), true),
        (TeamOrder::Loop(1), true),
        (TeamOrder::Loop(2), false),
        (TeamOrder::Guard(1), true),
        (TeamOrder::Wait(1_000_000), true),
        (set(0, MAX_VALUE), true),
        (set(0, MAX_VALUE + 1), false),
        (set(0, -MAX_VALUE), true),
        (set(0, -MAX_VALUE - 1), false),
        (set(1, 0), false),
    ] {
        let want = if ok { Ok(()) } else { bad_order(1) };
        assert_eq!(orders(&[wait, order]), want, "{order:?}");
    }
}

/// Mutation: one of the three `known_team` checks left out.
#[test]
fn a_trigger_names_a_team_the_rules_have() {
    let check = |t: Trigger| {
        TriggerRules::with_teams(
            vec![spot(1, 1)],
            vec![],
            vec![],
            vec![t],
            vec![team(P1, &[(RIFLEMAN, 1)], &[])],
        )
        .map(|_| ())
    };
    let event = |e| check(trig(Lifetime::Once, &[e], &[], &[]));
    let condition = |c| check(trig(Lifetime::Once, &[Event::Always], &[c], &[]));
    let action = |a| check(once(0, &[a]));
    let unknown = Err(TriggerError::UnknownTeam { trigger: 0 });
    assert_eq!(event(Event::TeamDestroyed(0)), Ok(()));
    assert_eq!(event(Event::TeamDestroyed(1)), unknown);
    assert_eq!(condition(Condition::TeamAlive(0)), Ok(()));
    assert_eq!(condition(Condition::TeamAlive(1)), unknown);
    assert_eq!(action(SPAWN), Ok(()));
    assert_eq!(action(Action::SpawnTeam { team: 1, zone: 0 }), unknown);
    assert_eq!(
        action(Action::SpawnTeam { team: 0, zone: 1 }),
        Err(TriggerError::UnknownZone { trigger: 0 })
    );
    assert_eq!(action(Action::DisbandTeam(0)), Ok(()));
    assert_eq!(action(Action::DisbandTeam(1)), unknown);
}

/// Mutations: no check in `with_triggers`; a structure accepted; `with_units` allowed afterwards.
#[test]
fn the_members_are_mobile_units_of_the_unit_table() {
    let with_kind = |kind| {
        let men = team(P1, &[(RIFLEMAN, 1)], &[]);
        let r = with(vec![], vec![], vec![men, team(P1, &[(kind, 1)], &[])]);
        ot::fresh_for(None, ot::RULES).with_triggers(r).map(|_| ())
    };
    assert_eq!(with_kind(RIFLEMAN), Ok(()));
    assert_eq!(with_kind(ot::BARN), Err(ConfigError::TriggerTeam(1)));
    assert_eq!(with_kind(Kind(999)), Err(ConfigError::TriggerTeam(1)));
    let w = squad(vec![spot(1, 1)], 1, &[]);
    assert_eq!(
        w.with_units(ot::units()).map(|_| ()),
        Err(ConfigError::Triggers)
    );
}

/// Mutations: no check of the owner; only the first team looked at.
#[test]
fn the_owner_of_a_team_takes_part_in_the_match() {
    let owned_by = |p| {
        with(
            vec![],
            vec![],
            vec![
                team(P1, &[(RIFLEMAN, 1)], &[]),
                team(p, &[(RIFLEMAN, 1)], &[]),
            ],
        )
    };
    let build = |players: Option<&[PlayerId]>, p| {
        ot::fresh_for(players, ot::RULES)
            .with_triggers(owned_by(p))
            .map(|_| ())
    };
    let stranger = PlayerId(2);
    let refused = ConfigError::TriggerTeamOwner(1);
    assert_eq!(build(Some(&[P0, P1]), P0), Ok(()));
    assert_eq!(build(Some(&[P0, P1]), stranger), Err(refused));
    assert!(refused.to_string().contains("team 1"));
    // Without a match nobody is known, so nobody is refused.
    assert_eq!(build(None, stranger), Ok(()));
}

/// The tags of the team vocabulary and the bytes of a team at the end of the rules hash, as literals.
/// Rules without teams end where they ended (the pins of the older tests say the same).
/// Mutation: any tag or field of `write_rules_hash` changed or left out.
#[test]
fn the_bytes_of_the_teams_in_the_rules_hash_are_pinned() {
    let r = TriggerRules::with_teams(
        vec![spot(3, 4)],
        vec![],
        vec![9],
        vec![trig(
            Lifetime::Once,
            &[Event::TeamDestroyed(0)],
            &[Condition::TeamAlive(0)],
            &[SPAWN, Action::DisbandTeam(0)],
        )],
        vec![team(
            P1,
            &[(Kind(5), 7)],
            &[
                TeamOrder::MoveTo(0),
                TeamOrder::AttackMove(0),
                TeamOrder::Guard(11),
                TeamOrder::Wait(12),
                TeamOrder::Loop(2),
                set(0, -3),
            ],
        )],
    )
    .unwrap();
    let mut got = Fnv1a64::new();
    r.write_hash(&mut got);
    let mut want = Fnv1a64::new();
    want.write_u64(1); // zones
    for v in [3, 4, 3, 4] {
        want.write_u32(v);
    }
    want.write_u64(0); // objects
    want.write_u64(1); // variables
    want.write_i32(9);
    want.write_u64(1); // triggers
    want.write_u8(0); // Once
    want.write_u64(1);
    want.write_u8(8); // TeamDestroyed
    want.write_u32(0);
    want.write_u64(1);
    want.write_u8(5); // TeamAlive
    want.write_u32(0);
    want.write_u64(2);
    want.write_u8(9); // SpawnTeam
    want.write_u32(0);
    want.write_u32(0);
    want.write_u8(10); // DisbandTeam
    want.write_u32(0);
    want.write_bytes(b"teams/v1");
    want.write_u64(1);
    want.write_u8(1); // the owner
    want.write_u64(1);
    want.write_u32(5);
    want.write_u32(7);
    want.write_u64(6);
    for (tag, n) in [(0, 0), (1, 0), (2, 11), (3, 12), (4, 2)] {
        want.write_u8(tag);
        want.write_u32(n);
    }
    want.write_u8(5);
    want.write_u32(0);
    want.write_i32(-3);
    assert_eq!(got.finish(), want.finish());
}

/// Mutation: a field of `TeamState` not hashed (each is changed alone here).
#[test]
fn every_field_of_the_team_state_is_in_the_checksum() {
    let fresh = |f: &dyn Fn(&mut TeamState)| {
        let mut w = squad(vec![spot(10, 10)], 2, &[TeamOrder::Wait(9)]);
        run_to(&mut w, 3);
        f(&mut w.triggers.as_mut().unwrap().teams[0]);
        w.checksum()
    };
    let mut seen = vec![fresh(&|_| {})];
    type Change<'a> = (&'a str, &'a dyn Fn(&mut TeamState));
    let cases: [Change; 10] = [
        ("spawned", &|s| s.spawned = false),
        ("waiting", &|s| s.waiting = Some(0)),
        ("members", &|s| {
            s.members.pop();
        }),
        ("member order", &|s| s.members.reverse()),
        ("step", &|s| s.step = 1),
        ("begun", &|s| s.begun = false),
        ("since", &|s| s.since = Tick(2)),
        ("place", &|s| s.place = Some(0)),
        ("came", &|s| s.came = None),
        ("the tick of came", &|s| s.came = Some(Tick(1))),
    ];
    for (name, f) in cases {
        let c = fresh(f);
        assert!(!seen.contains(&c), "{name} is not in the checksum");
        seen.push(c);
    }
}

/// Mutation: the gate in `check_unsaved_sections` left out.
#[test]
fn a_world_with_teams_refuses_to_save() {
    let mut w = squad(vec![spot(10, 10)], 1, &[]);
    assert!(matches!(w.save(), Err(SaveError::Unsupported("teams"))));
    w.step();
    let e = w.save().unwrap_err();
    assert_eq!(e.to_string(), "the teams state cannot be saved yet");
    let mut without = field(rules(&[0], vec![]));
    without.step();
    assert!(without.save().is_ok());
}

// ---- where they come ----------------------------------------------------------------------------

/// The middle cell of the zone first, then ring by ring, each row by row from the north-west; not on a
/// structure, not where a unit stands, one to a cell, not off the map.
/// Mutations: another order in a ring; `taken` ignored; the slot not used up; the middle rounded up.
#[test]
fn the_members_come_round_the_middle_of_the_zone_in_a_fixed_order() {
    // The middle of columns 8 to 13 is column 10 (rounded down).
    let mut w = squad(vec![zone(8, 8, 13, 13)], 4, &[]);
    w.step();
    assert_eq!(cells(&w), [(10, 10), (9, 9), (10, 9), (11, 9)]);
    let first = members(&w)[0];
    assert_eq!(
        pos(&w, first),
        Vec2::from_ints(10, 10) + Vec2::new(Fx::HALF, Fx::HALF)
    );
    assert_eq!(w.entities.owner[w.live_index(first).unwrap()], P1);

    let mut w = squad(vec![zone(8, 8, 13, 13)], 4, &[]);
    ot::place(&mut w, 0, ot::BARN, P0, 10, 10);
    let stands = Vec2::from_ints(9, 9) + Vec2::new(Fx::HALF, Fx::HALF);
    ot::send(
        &mut w,
        0,
        Command::SpawnUnit {
            kind: RIFLEMAN,
            pos: stands,
            owner: P1,
        },
    );
    w.step();
    assert_eq!(cells(&w), [(10, 9), (11, 9), (9, 10), (11, 10)]);

    let mut w = squad(vec![spot(0, 0)], 4, &[]);
    w.step();
    assert_eq!(cells(&w), [(0, 0), (1, 0), (0, 1), (1, 1)]);
}

/// The middle of a zone that reaches past the edge of the map (40 by 40) is put on the map: the nearest
/// cell, in either direction. Mutation: one of the two clamps in `zone_middle` left out (the nearest ring
/// round the middle outside would then begin nine rows or columns to the north-west).
#[test]
fn the_middle_of_a_zone_past_the_edge_is_on_the_map() {
    for (z, want) in [
        (zone(36, 10, 60, 10), (39, 10)),
        (zone(10, 36, 10, 60), (10, 39)),
        (zone(200, 300, 220, 310), (39, 39)),
    ] {
        let mut w = squad(vec![z], 1, &[]);
        w.step();
        assert_eq!(cells(&w), [want]);
    }
}

const SOLDIER: Kind = Kind(12);
const TANK: Kind = Kind(19);
const HUT: Kind = Kind(40);
const CENTRE: Kind = Kind(41);
const FOOT: u16 = 1;
const TRACKED: u16 = 2;
/// Terrain types of the tests: open ground, ground only soldiers enter, ground nobody enters.
const GRASS: u8 = 0;
const WOOD: u8 = 1;
const WATER: u8 = 2;

/// A rifleman, a light tank, a hut and a construction centre with the numbers of the shipped roles.
fn patrol_units() -> UnitTable {
    let base = UnitStats {
        kind: SOLDIER,
        hp: 50,
        movement_class: Some(FOOT),
        speed_per_tick: per_tick(Fx::from_ratio(7, 10)),
        turn_per_tick: 16,
        size: Fx::from_ratio(4, 10),
        footprint: None,
        weapon_range: Fx::from_int(4),
        turret_per_tick: 0,
    };
    let structure = |kind, hp, side| UnitStats {
        kind,
        hp,
        movement_class: None,
        speed_per_tick: Fx::ZERO,
        turn_per_tick: 0,
        size: Fx::ZERO,
        footprint: Some(Footprint {
            width: side,
            height: side,
        }),
        weapon_range: Fx::ZERO,
        turret_per_tick: 0,
    };
    UnitTable::new(vec![
        base,
        UnitStats {
            kind: TANK,
            hp: 400,
            movement_class: Some(TRACKED),
            speed_per_tick: per_tick(Fx::from_int(2)),
            turn_per_tick: 10,
            size: Fx::from_ratio(12, 10),
            weapon_range: Fx::from_int(5),
            turret_per_tick: 12,
            ..base
        },
        structure(HUT, 100, 1),
        structure(CENTRE, 1500, 4),
    ])
    .unwrap()
}

/// 40 by 40 cells whose terrain `at` gives per cell, no match.
fn ground(at: impl Fn(u32, u32) -> u8, r: TriggerRules) -> World {
    let ids: Vec<u8> = (0..40 * 40).map(|i| at(i % 40, i / 40)).collect();
    let defs = [GRASS, WOOD, WATER].map(|id| TerrainDef {
        id: TerrainId(id),
        flags: TerrainFlags::OPEN,
    });
    let open = Cost::Speed(1000);
    let class = |class, wood| ClassCosts {
        class,
        costs: vec![
            (TerrainId(GRASS), open),
            (TerrainId(WOOD), wood),
            (TerrainId(WATER), Cost::Impassable),
        ],
    };
    let movement =
        MovementTable::new(vec![class(FOOT, open), class(TRACKED, Cost::Impassable)]).unwrap();
    let terrain = Terrain::from_layer(40, 40, &ids, &defs).unwrap();
    World::with_terrain(WorldConfig::new(7).with_map_size(40, 40), terrain)
        .unwrap()
        .with_units(patrol_units())
        .unwrap()
        .with_movement(movement)
        .unwrap()
        .with_triggers(r)
        .unwrap()
}

/// The lines go in file order and each kind takes the first cells it can stand on: the tank passes over
/// the wood, the soldiers after it take the cells it left.
/// Mutation: one cell order for all members (a cell the tank cannot use is lost to the soldiers).
#[test]
fn every_member_stands_on_ground_its_class_can_enter() {
    let wood = |x: u32, y: u32| u8::from((8..=12).contains(&x) && (8..=12).contains(&y));
    let r = with(
        vec![spot(10, 10)],
        vec![once(0, &[SPAWN])],
        vec![team(P1, &[(TANK, 1), (SOLDIER, 2)], &[])],
    );
    let mut w = ground(wood, r);
    w.step();
    assert_eq!(cells(&w), [(7, 7), (10, 10), (9, 9)]);
}

/// One cell a tank can stand on: the second tank and the tank of the next line find none, the soldier after
/// them does. Mutation: a line that ran out of cells ends the search for every class.
#[test]
fn a_class_without_room_does_not_take_the_room_of_another() {
    let r = with(
        vec![spot(10, 10)],
        vec![once(0, &[SPAWN])],
        vec![team(P1, &[(TANK, 2), (TANK, 1), (SOLDIER, 1)], &[])],
    );
    let mut w = ground(|x, y| u8::from((x, y) != (12, 12)), r);
    w.step();
    assert_eq!(cells(&w), [(12, 12), (10, 10)]);
    assert_eq!(
        w.entities.kind[w.live_index(members(&w)[1]).unwrap()],
        SOLDIER
    );
}

/// Two free cells within reach for five soldiers: two come, the other three never do, not even when one of
/// the two has gone and left its cell free; the team is a team of two, then of one.
/// Mutations: the radius one larger (the third cell is 17 away); the rest tried again later.
#[test]
fn who_finds_no_room_is_left_out() {
    let islands = |x: u32, y: u32| match (x, y) {
        (10, 10) | (12, 10) | (27, 10) => GRASS,
        _ => WATER,
    };
    let r = with(
        vec![spot(10, 10)],
        vec![
            once(0, &[SPAWN]),
            trig(Lifetime::Once, &[Event::TeamDestroyed(0)], &[], &[]),
        ],
        vec![team(P1, &[(SOLDIER, 5)], &[])],
    );
    let mut w = ground(islands, r);
    w.step();
    assert_eq!(cells(&w), [(10, 10), (12, 10)]);
    assert!(w.despawn(members(&w)[1]));
    run_to(&mut w, 50);
    assert_eq!(w.len(), 1);
    assert_eq!(cells(&w), [(10, 10)]);
    kill_all(&mut w);
    w.step();
    assert_eq!(w.trigger_fired(1), Some(1));
}

/// Room for nobody: the team waits, is neither alive nor destroyed, and team 0 tries again in every
/// twentieth tick: the hut goes before tick 25, they come at 40, not before. A second `SpawnTeam` at tick
/// 30 changes nothing. Mutations: a try every tick (25); the second `SpawnTeam` tries at once (30);
/// `TeamDestroyed` without `spawned`.
#[test]
fn a_team_without_room_waits_for_it() {
    let r = with(
        vec![spot(10, 10)],
        vec![
            once(0, &[SPAWN]),
            once(30, &[SPAWN]),
            trig(
                Lifetime::Persistent,
                &[Event::TeamDestroyed(0)],
                &[],
                &[add(0, 1)],
            ),
        ],
        vec![team(P1, &[(SOLDIER, 1)], &[])],
    );
    let mut w = ground(|x, y| if (x, y) == (10, 10) { GRASS } else { WATER }, r);
    ot::place(&mut w, 0, HUT, P0, 10, 10);
    run_to(&mut w, 25);
    let t = w.trigger_team(0).unwrap();
    assert!(t.waiting && !t.spawned && t.members.is_empty());
    let hut = w.occupant_at(Cell::new(10, 10)).unwrap();
    assert!(w.despawn(hut));
    run_to(&mut w, 40);
    assert!(members(&w).is_empty());
    w.step();
    assert_eq!(cells(&w), [(10, 10)]);
    let t = w.trigger_team(0).unwrap();
    assert!(!t.waiting && t.spawned);
    assert_eq!(w.trigger_variables()[0], 0);
}

/// Three teams wait since tick 0, each for a cell under a hut of its own; the huts go before tick 5; team
/// `k` tries where `tick + k` is a multiple of 20: they come in the ticks 20, 19 and 18, in that order of index.
/// Mutation: all waiting teams try in the same tick.
#[test]
fn waiting_teams_take_turns() {
    let spots = [(5, 5), (30, 5), (5, 30)];
    let spawn = |k| Action::SpawnTeam { team: k, zone: k };
    let r = with(
        spots.iter().map(|&(x, y)| spot(x, y)).collect(),
        vec![once(0, &[spawn(0), spawn(1), spawn(2)])],
        vec![team(P1, &[(SOLDIER, 1)], &[]); 3],
    );
    let land = |x, y| {
        if spots.contains(&(x, y)) {
            GRASS
        } else {
            WATER
        }
    };
    let mut w = ground(land, r);
    for (x, y) in spots {
        ot::place(&mut w, 0, HUT, P0, x, y);
    }
    run_to(&mut w, 5);
    for (x, y) in spots {
        let hut = w.occupant_at(Cell::new(x, y)).unwrap();
        assert!(w.despawn(hut));
    }
    let mut came = [0; 3];
    while w.tick().0 <= 20 {
        let t = w.tick().0;
        w.step();
        for (k, at) in came.iter_mut().enumerate() {
            if *at == 0 && w.trigger_team(k).unwrap().spawned {
                *at = t;
            }
        }
    }
    assert_eq!(came, [20, 19, 18]);
}

/// A `Destroy` of the same pass frees its cell before the team comes, whichever action stands first.
/// Mutation: `run_teams` before `destroy_by_trigger`.
#[test]
fn a_team_comes_after_what_the_pass_destroyed() {
    let r = TriggerRules::with_teams(
        vec![spot(20, 20)],
        vec![NamedObject {
            owner: P1,
            kind: ot::BARN,
            cell: Cell::new(20, 20),
            is_structure: true,
        }],
        vec![],
        vec![once(5, &[SPAWN, Action::Destroy(0)])],
        vec![team(P1, &[(RIFLEMAN, 1)], &[])],
    )
    .unwrap();
    let mut w = ot::fresh_for(Some(&[P0, P1]), ot::RULES)
        .with_triggers(r)
        .unwrap();
    ot::place(&mut w, 0, HQ, P0, 4, 4);
    ot::place(&mut w, 0, HQ, P1, 12, 30);
    ot::place(&mut w, 0, ot::BARN, P1, 20, 20);
    run_to(&mut w, 6);
    assert_eq!(cells(&w), [(20, 20)]);
}

// ---- alive, destroyed, disbanded ----------------------------------------------------------------

/// `SpawnTeam` at ticks 10, 20, 30, …: the one at 20 finds the team alive and does nothing; it dies before
/// tick 25 (`TeamDestroyed` in 25), comes again at 30 and dies before tick 35 (again). Not once before it ever came.
/// Mutations: `TeamDestroyed` without `spawned` (0); a `SpawnTeam` for a living team; no second life.
#[test]
fn a_team_has_one_life_at_a_time_and_is_destroyed_at_each_end() {
    let r = || {
        with(
            vec![spot(10, 10)],
            vec![
                trig(Lifetime::Persistent, &[Event::Time(10)], &[], &[SPAWN]),
                trig(Lifetime::Persistent, &[Event::TeamDestroyed(0)], &[], &[]),
                trig(
                    Lifetime::Persistent,
                    &[Event::Always],
                    &[Condition::TeamAlive(0)],
                    &[],
                ),
            ],
            vec![team(P1, &[(RIFLEMAN, 2)], &[])],
        )
    };
    let kill = |w: &mut World, t: u64| match t {
        // One of two: the team lives on.
        22 => assert!(w.despawn(members(w)[0])),
        25 | 35 => kill_all(w),
        _ => {}
    };
    assert_eq!(firings(&mut field(r()), 1, 39, kill), [25, 35]);
    // The pass comes before the team: alive from the tick after it came.
    let alive: Vec<u64> = (11..25).chain(31..35).collect();
    assert_eq!(firings(&mut field(r()), 2, 39, kill), alive);
    let mut w = field(r());
    firings(&mut w, 0, 24, kill);
    assert_eq!((w.len(), members(&w).len()), (1, 1));
}

/// Follow-up groups: the end of the team brings it back in the same tick, and each new group is dead before
/// the next tick. Every end is seen, so the chain goes on; the group of tick 7 lives and nothing fires.
/// Mutation: only the edge of the level counts (it stays true from tick 5 on: fires in 5 only).
#[test]
fn a_group_that_dies_within_a_tick_does_not_break_the_chain() {
    let r = with(
        vec![spot(10, 10)],
        vec![
            once(0, &[SPAWN]),
            trig(
                Lifetime::Persistent,
                &[Event::TeamDestroyed(0)],
                &[],
                &[SPAWN],
            ),
        ],
        vec![team(P1, &[(RIFLEMAN, 2)], &[])],
    );
    let mut w = field(r);
    let fired = firings(&mut w, 1, 20, |w, t| {
        if (5..=7).contains(&t) {
            kill_all(w);
        }
    });
    assert_eq!(fired, [5, 6, 7]);
    assert_eq!(members(&w).len(), 2);
}

/// `DisbandTeam` at tick 10: the units stay and go on, the list stops, the team is neither alive nor
/// destroyed, not even when they die later, and it can come again while they live.
/// Mutations: `spawned` kept; the units removed; the list kept.
#[test]
fn a_disbanded_team_leaves_its_units_behind() {
    let r = with(
        vec![spot(10, 10), spot(30, 10)],
        vec![
            once(0, &[SPAWN]),
            once(10, &[Action::DisbandTeam(0)]),
            trig(Lifetime::Persistent, &[Event::TeamDestroyed(0)], &[], &[]),
            once(60, &[SPAWN]),
        ],
        vec![team(
            P1,
            &[(RIFLEMAN, 1)],
            &[TeamOrder::MoveTo(1), TeamOrder::Wait(5), set(0, 1)],
        )],
    );
    let mut w = field(r);
    w.step();
    let man = members(&w)[0];
    run_to(&mut w, 11);
    let t = w.trigger_team(0).unwrap();
    assert!(!t.spawned && t.members.is_empty());
    assert!(matches!(w.order_of(man), Some(Order::Move(_))));
    run_to(&mut w, 60);
    assert!(
        pos(&w, man).x > Fx::from_int(13),
        "it walked on without its team"
    );
    assert!(w.despawn(man));
    w.step();
    assert_eq!(w.trigger_fired(2), Some(0));
    assert_eq!(cells(&w), [(10, 10)]);
    assert_eq!(w.trigger_variables()[0], 0);
}

/// Mutation: `DisbandTeam` leaves `waiting`.
#[test]
fn a_disbanded_team_stops_waiting_for_room() {
    let r = with(
        vec![spot(10, 10)],
        vec![once(0, &[SPAWN]), once(5, &[Action::DisbandTeam(0)])],
        vec![team(P1, &[(TANK, 1)], &[])],
    );
    let mut w = ground(|_, _| WOOD, r);
    run_to(&mut w, 5);
    assert!(w.trigger_team(0).unwrap().waiting);
    w.step();
    assert!(!w.trigger_team(0).unwrap().waiting);
}

/// Player 1 has nothing at tick 0 (the event fires), gets a team at 10 and loses it before 15: the event
/// fires again, so the stage looked in tick 11 too. Mutation: `after_spawn` left out.
#[test]
fn all_destroyed_sees_a_team_come_and_go() {
    let r = with(
        vec![spot(10, 10)],
        vec![
            once(10, &[SPAWN]),
            trig(Lifetime::Persistent, &[Event::AllDestroyed(P1)], &[], &[]),
        ],
        vec![team(P1, &[(RIFLEMAN, 1)], &[])],
    );
    let fired = firings(&mut field(r), 1, 20, |w, t| {
        if t == 15 {
            kill_all(w);
        }
    });
    assert_eq!(fired, [0, 15]);
}

// ---- the list -----------------------------------------------------------------------------------

/// Begun in tick 0: a wait of 5 is over in tick 5, a guard of 7 after it in tick 12; the triggers see a
/// variable of the list one tick later. Mutations: `lasted > ticks`; the teams run before the pass.
#[test]
fn waits_and_guards_last_their_ticks_and_variables_are_seen_a_tick_later() {
    let list = [
        TeamOrder::Wait(5),
        set(0, 1),
        TeamOrder::Guard(7),
        set(1, 1),
    ];
    let r = with(
        vec![spot(10, 10)],
        vec![
            once(0, &[SPAWN]),
            trig(
                Lifetime::Once,
                &[Event::Always],
                &[Condition::VariableAtLeast {
                    variable: 0,
                    value: 1,
                }],
                &[],
            ),
        ],
        vec![team(P1, &[(RIFLEMAN, 1)], &list)],
    );
    let mut w = field(r.clone());
    assert_eq!(tick_set(&mut w, 0, 20), 5);
    assert_eq!(tick_set(&mut w, 1, 20), 12);
    assert_eq!(w.trigger_team(0).unwrap().step, 4);
    assert_eq!(firings(&mut field(r), 1, 20, |_, _| {}), [6]);
}

/// A tank and two soldiers go twenty cells and one soldier dies on the way. The tank (two cells per second)
/// is there after about 200 ticks; the step is over when the other, much slower soldier has come too, after
/// about 570 ticks. Mutation: over when the first member has come (`any` for `all`). That the dead do not hold it needs
/// no rule of its own: they have left the list before it runs.
#[test]
fn a_march_is_over_when_every_living_member_has_come() {
    let r = with(
        vec![spot(10, 10), spot(30, 10)],
        vec![once(0, &[SPAWN])],
        vec![team(
            P1,
            &[(TANK, 1), (SOLDIER, 2)],
            &[TeamOrder::MoveTo(1), set(0, 1)],
        )],
    );
    let mut w = ground(|_, _| GRASS, r);
    run_to(&mut w, 50);
    assert!(w.despawn(members(&w)[1]));
    run_to(&mut w, 400);
    let (tank, soldier) = (members(&w)[0], members(&w)[1]);
    assert_eq!(w.order_of(tank), Some(Order::Idle), "the tank has come");
    assert_eq!(w.trigger_variables()[0], 0, "the soldier has not");
    let t = tick_set(&mut w, 0, 900);
    assert!((500..=700).contains(&t), "{t}");
    let there = Vec2::from_ints(30, 10) + Vec2::new(Fx::HALF, Fx::HALF);
    let off = pos(&w, soldier).distance_squared(there);
    assert!(off <= Fx::from_int(9), "{off:?}");
}

/// Water from north to south: nobody can reach the zone. They stop on the near bank and the list goes on,
/// long before the limit. Mutation: a stranded unit counts as on its way.
#[test]
fn a_zone_nobody_can_reach_does_not_hold_the_list() {
    let river = |x: u32, _| if (20..23).contains(&x) { WATER } else { GRASS };
    let r = with(
        vec![spot(14, 10), spot(30, 10)],
        vec![once(0, &[SPAWN])],
        vec![team(
            P1,
            &[(SOLDIER, 1)],
            &[TeamOrder::AttackMove(1), set(0, 1)],
        )],
    );
    let mut w = ground(river, r);
    let t = tick_set(&mut w, 0, 1500);
    assert!(t < MARCH_LIMIT_TICKS);
    let x = pos(&w, members(&w)[0]).x;
    assert!(x > Fx::from_int(18) && x < Fx::from_int(20), "{x:?}");
}

/// One that never comes (it is sent up and down all the time) holds the team for exactly the limit.
/// Mutations: no limit; the limit counted from the spawn of the team (it waits 10 ticks first).
#[test]
fn a_member_that_never_comes_holds_the_list_no_longer_than_the_limit() {
    let zones = vec![spot(10, 10), spot(30, 10)];
    let list = [TeamOrder::Wait(10), TeamOrder::MoveTo(1), set(0, 1)];
    let mut w = squad(zones, 2, &list);
    run_to(&mut w, 11);
    let lost = members(&w)[0];
    assert_eq!(MARCH_LIMIT_TICKS, 6000);
    while w.trigger_variables()[0] == 0 {
        let t = w.tick().0;
        assert!(t <= 6010, "still on its way");
        if t % 40 == 20 {
            let y = if t % 80 == 20 { 5 } else { 35 };
            ot::send(
                &mut w,
                t,
                Command::Order {
                    ids: vec![lost],
                    order: Order::Move(Vec2::from_ints(5, y)),
                    queued: false,
                },
            );
        }
        w.step();
    }
    assert_eq!(w.tick().0 - 1, 6010);
}

/// Who came guards where it stands; who was left behind (stopped at tick 20, so not on its way) guards the
/// place. After the list the guard stays. Mutations: everyone guards the middle; everyone where it is.
#[test]
fn a_guard_holds_the_place_the_team_went_to() {
    let zones = vec![spot(10, 10), spot(30, 10)];
    let list = [TeamOrder::MoveTo(1), set(0, 1), TeamOrder::Guard(50)];
    let mut w = squad(zones, 2, &list);
    w.step();
    let (left, came) = (members(&w)[0], members(&w)[1]);
    ot::send(&mut w, 20, Command::Stop { ids: vec![left] });
    tick_set(&mut w, 0, 400);
    let there = Vec2::from_ints(30, 10) + Vec2::new(Fx::HALF, Fx::HALF);
    let guard = |at| Some(Order::Guard(GuardTarget::Point(at)));
    assert_eq!(w.order_of(left), guard(there));
    assert_eq!(w.order_of(came), guard(pos(&w, came)));
    let end = w.tick().0 + 60;
    run_to(&mut w, end);
    assert_eq!(w.trigger_team(0).unwrap().step, 3);
    assert_eq!(w.order_of(left), guard(there));
}

/// Both stop before they get there, one exactly 8 cells from the middle of the zone, the other the smallest
/// step farther: the first guards where it stands, the second the middle.
/// Mutations: `HOLD_NEAR` changed; `>=` for `>`.
#[test]
fn eight_cells_from_the_place_is_near() {
    let zones = vec![spot(10, 10), spot(20, 10)];
    let mut w = squad(zones, 2, &[TeamOrder::MoveTo(1), TeamOrder::Guard(50)]);
    w.step();
    let ids = members(&w);
    let there = Vec2::from_ints(20, 10) + Vec2::new(Fx::HALF, Fx::HALF);
    let near = there - Vec2::new(Fx::from_int(8), Fx::ZERO);
    let far = there + Vec2::new(Fx::from_int(8) + Fx::EPSILON, Fx::ZERO);
    for (&id, at) in ids.iter().zip([near, far]) {
        let i = w.live_index(id).unwrap();
        w.entities.pos[i] = at;
    }
    ot::send(&mut w, 1, Command::Stop { ids: ids.clone() });
    w.step();
    let guard = |at| Some(Order::Guard(GuardTarget::Point(at)));
    assert_eq!(pos(&w, ids[0]), near);
    assert_eq!(w.order_of(ids[0]), guard(near));
    assert_eq!(w.order_of(ids[1]), guard(there));
}

/// A list that only loops ends its tick at the second `Loop` and stays there; with a wait in it the wait
/// begins anew each time. Mutation: `looped` never set (the test does not end).
#[test]
fn a_loop_without_progress_ends_within_the_tick() {
    for (list, step) in [
        (vec![TeamOrder::Loop(0)], 0),
        (vec![set(0, 1), TeamOrder::Loop(0)], 1),
    ] {
        let mut w = squad(vec![spot(10, 10)], 1, &list);
        for _ in 0..5 {
            w.step();
            assert_eq!(w.trigger_team(0).unwrap().step, step);
        }
    }
    let list = [TeamOrder::Wait(3), TeamOrder::Loop(0)];
    let mut w = squad(vec![spot(10, 10)], 1, &list);
    let began: Vec<u64> = (0..8)
        .map(|_| {
            w.step();
            w.triggers.as_ref().unwrap().teams[0].since.0
        })
        .collect();
    assert_eq!(began, [0, 0, 0, 3, 3, 3, 6, 6]);
}

/// Up and down between two zones for ever. Mutation: `Loop` goes on with the next step.
#[test]
fn a_patrol_walks_its_round_again() {
    let zones = vec![spot(10, 10), spot(20, 10)];
    let list = [
        TeamOrder::MoveTo(1),
        TeamOrder::MoveTo(0),
        TeamOrder::Loop(0),
    ];
    let mut w = squad(zones, 1, &list);
    let mut turns = Vec::new();
    let mut last = 0;
    for _ in 0..800 {
        w.step();
        let step = w.trigger_team(0).unwrap().step;
        if step != last {
            last = step;
            turns.push(cells(&w)[0].0);
        }
    }
    assert!(turns.len() >= 4, "{turns:?}");
    for (k, &x) in turns.iter().enumerate() {
        let want = if k % 2 == 0 { 20 } else { 10 };
        assert!((x - want).abs() <= 1, "{turns:?}");
    }
}

// ---- the patrol of the first mission ------------------------------------------------------------

/// Bullets against infantry, vehicles and structures at 100, 40 and 20 percent, shells at 40, 100 and 60 percent.
fn patrol_weapons() -> WeaponTable {
    let rifle = WeaponStats {
        kind: 1,
        range: Fx::from_int(4),
        min_range: Fx::ZERO,
        reload_ticks: 20,
        burst: 1,
        burst_delay_ticks: 0,
        damage: 6,
        damage_type: 0,
        projectile: ProjectileKind::Instant,
        projectile_speed_per_tick: Fx::ZERO,
        flight_height: Fx::ZERO,
        guide_turn_per_tick: 0,
        splash_radius: Fx::ZERO,
        splash_inner: Fx::ZERO,
        friendly_fire: true,
        mount: Mount::Hull,
        fire_arc: 16,
    };
    let cannon = WeaponStats {
        kind: 2,
        range: Fx::from_int(5),
        reload_ticks: 40,
        damage: 35,
        damage_type: 3,
        mount: Mount::Turret,
        ..rifle
    };
    let armor = ArmorTable::new(
        vec![0, 3],
        vec![1, 2, 4],
        vec![
            (0, 1, 100),
            (0, 2, 40),
            (0, 4, 20),
            (3, 1, 40),
            (3, 2, 100),
            (3, 4, 60),
        ],
        vec![(SOLDIER, 1), (TANK, 2), (HUT, 4), (CENTRE, 4)],
    )
    .unwrap();
    let carries = |unit, weapon| Loadout {
        unit,
        weapons: vec![weapon],
    };
    WeaponTable::new(
        vec![rifle, cannon],
        vec![carries(SOLDIER, 1), carries(TANK, 2)],
    )
    .unwrap()
    .with_armor(armor)
    .unwrap()
}

/// 64 by 64 open cells with the patrol's units, weapons and buildings and a match between two players.
fn front(r: TriggerRules) -> World {
    let building = |kind, side, function| BuildingStats {
        kind,
        footprint: Footprint {
            width: side,
            height: side,
        },
        function,
        exit_side: None,
        build_ticks: 0,
        cost: None,
        power: 0,
        factions: 1,
        requires: Vec::new(),
        build_radius: if function == BuildingFunction::Anchor {
            8
        } else {
            0
        },
    };
    let buildings = BuildingTable::new(vec![
        building(HUT, 1, BuildingFunction::None),
        building(CENTRE, 4, BuildingFunction::Anchor),
    ])
    .unwrap();
    World::new(WorldConfig::new(7).with_map_size(64, 64))
        .unwrap()
        .with_units(patrol_units())
        .unwrap()
        .with_weapons(patrol_weapons())
        .unwrap()
        .with_targeting(TargetingConfig::DEFAULT)
        .unwrap()
        .with_destruction(crate::destruction::DestructionConfig::DEFAULT)
        .unwrap()
        .with_buildings(buildings)
        .unwrap()
        .with_player_factions(&[(P0, 1), (P1, 1)])
        .unwrap()
        .with_match(MatchRules::new(&[P0, P1]).unwrap())
        .unwrap()
        .with_triggers(r)
        .unwrap()
}

/// [`front`] with a construction centre of each player in the south, out of everybody's way.
fn quiet_front(r: TriggerRules) -> World {
    let mut w = front(r);
    ot::place(&mut w, 0, CENTRE, P0, 4, 56);
    ot::place(&mut w, 0, CENTRE, P1, 56, 56);
    w
}

/// An attack-move with a hut on the way: while a member shoots at it (it follows the order `Pursue` and
/// will resume the march) the step goes on, and it ends on arrival. The fight lasts hundreds of ticks:
/// two rifles do 1 damage each per 20 ticks to a hut of 100 hit points.
/// Mutation: `Pursue` does not count as on its way.
#[test]
fn a_member_that_still_fights_is_on_its_way() {
    let mut w = quiet_front(with(
        vec![spot(20, 10), spot(40, 10)],
        vec![once(0, &[SPAWN])],
        vec![team(
            P1,
            &[(SOLDIER, 2)],
            &[TeamOrder::AttackMove(1), set(0, 1)],
        )],
    ));
    ot::place(&mut w, 0, HUT, P0, 30, 10);
    w.step();
    let hut = w.occupant_at(Cell::new(30, 10)).unwrap();
    let mut all_fought = 0;
    while w.hp_of(hut).is_some() {
        assert!(w.tick().0 < 5000, "the hut stands");
        w.step();
        assert_eq!(w.trigger_variables()[0], 0, "arrived in the fight");
        let fights = |&id: &EntityId| matches!(w.order_of(id), Some(Order::Pursue(_)));
        all_fought += u32::from(members(&w).iter().all(fights));
    }
    assert!(all_fought > 200, "{all_fought}");
    let fallen = w.tick().0;
    let t = tick_set(&mut w, 0, MARCH_LIMIT_TICKS - 1);
    // About fourteen cells to go, at less than one per second.
    assert!(t > fallen + 200, "{t}, the hut fell in {fallen}");
    let there = Vec2::from_ints(40, 10) + Vec2::new(Fx::HALF, Fx::HALF);
    for id in members(&w) {
        let off = pos(&w, id).distance_squared(there);
        assert!(off <= Fx::from_int(4), "{off:?}");
    }
}

/// Every order and route state a member can be in, by hand. Mutations: `Pursue` left out; what it resumes
/// not looked at; the half `unreachable` of the stranded rule left out (one that a body in its way strands
/// would count as arrived).
#[test]
fn who_is_on_its_way() {
    let mut w = squad(vec![spot(10, 10)], 1, &[]);
    w.step();
    let id = members(&w)[0];
    let i = w.live_index(id).unwrap();
    let p = Vec2::from_ints(20, 20);
    let guard = Order::Guard(GuardTarget::Point(p));
    let (go, attack, chase) = (Order::Move(p), Order::AttackMove(p), Order::Pursue(id));
    for (order, resume, want) in [
        (go, None, true),
        (attack, None, true),
        (Order::Idle, None, false),
        (guard, None, false),
        (chase, Some(attack), true),
        (chase, Some(go), true),
        (chase, Some(guard), false),
        (chase, Some(Order::Idle), false),
        (chase, None, false),
    ] {
        w.entities.order[i] = order;
        w.entities.eng[i].resume = resume;
        for (state, unreachable, stops) in [
            (RouteState::Stranded, true, true),
            (RouteState::Stranded, false, false),
            (RouteState::Active, true, false),
        ] {
            w.entities.route[i].state = state;
            w.entities.route[i].unreachable = unreachable;
            assert_eq!(
                under_way(&w.entities, i),
                want && !stops,
                "{order:?}, then {resume:?}; {state:?}, unreachable {unreachable}"
            );
        }
    }
}

/// The last member is shot by a tank and the team comes again in that same tick, in the slot of the dead
/// one: it knows nothing of the shot, so it stands idle and does not go for the tank.
/// Mutation: `return_fire` looks at the slot only, not at the generation.
#[test]
fn a_member_in_the_slot_of_a_dead_one_does_not_fire_back_for_it() {
    let r = with(
        vec![spot(20, 10)],
        vec![
            once(0, &[SPAWN]),
            trig(
                Lifetime::Persistent,
                &[Event::TeamDestroyed(0)],
                &[],
                &[SPAWN],
            ),
        ],
        vec![team(P1, &[(SOLDIER, 1)], &[])],
    );
    let mut w = quiet_front(r);
    ot::send(
        &mut w,
        0,
        Command::SpawnUnit {
            kind: TANK,
            pos: Vec2::from_ints(23, 10) + Vec2::new(Fx::HALF, Fx::HALF),
            owner: P0,
        },
    );
    // The match begins at the end of the first tick; the team comes in the second.
    run_to(&mut w, 2);
    let mut old = members(&w)[0];
    let mut again = 0;
    while again < 3 {
        assert!(w.tick().0 < 2000, "the tank shot {again} of them");
        w.step();
        let new = members(&w)[0];
        if new != old {
            // The same slot, and somebody was shot in it in this very tick.
            assert_eq!(new.index(), old.index());
            assert!(w.arsenal.attacks.iter().any(|&(victim, _)| victim == old));
            assert_eq!(w.order_of(new), Some(Order::Idle));
            old = new;
            again += 1;
        }
    }
}

/// Four riflemen and a light tank come at the east edge at tick 100, attack-move to the junction in the
/// middle, guard it for 90 seconds and attack-move on to the base of player 0 in the south-west: a
/// construction centre, a hut on the way and one rifleman.
fn patrol() -> World {
    let r = TriggerRules::with_teams(
        vec![
            zone(60, 30, 63, 34), // the east edge
            zone(30, 30, 34, 34), // the junction
            zone(6, 54, 10, 58),  // the base
        ],
        vec![],
        vec![],
        vec![
            once(100, &[SPAWN]),
            trig(Lifetime::Once, &[Event::TeamDestroyed(0)], &[], &[]),
        ],
        vec![team(
            P1,
            &[(SOLDIER, 4), (TANK, 1)],
            &[
                TeamOrder::AttackMove(1),
                TeamOrder::Guard(1800),
                TeamOrder::AttackMove(2),
            ],
        )],
    )
    .unwrap();
    let mut w = front(r);
    ot::place(&mut w, 0, CENTRE, P0, 6, 54);
    ot::place(&mut w, 0, HUT, P0, 16, 48);
    ot::place(&mut w, 0, CENTRE, P1, 56, 4);
    ot::send(
        &mut w,
        0,
        Command::SpawnUnit {
            kind: SOLDIER,
            pos: Vec2::from_ints(12, 52),
            owner: P0,
        },
    );
    w
}

/// The whole of it, ended by the loss of the centre of player 0 (the match rules' default defeat).
/// Mutations: the last `AttackMove` given as a `Move` (the order is read in the tick it is given); `TeamOrder::Guard`
/// over at once; arrival never true (the first step then ends at the limit).
#[test]
fn the_patrol_takes_the_junction_guards_it_and_destroys_the_base() {
    let mut w = patrol();
    w.step();
    let hut = w.occupant_at(Cell::new(16, 48)).unwrap();
    let centre = w.occupant_at(Cell::new(6, 54)).unwrap();
    let junction = Vec2::from_ints(32, 32) + Vec2::new(Fx::HALF, Fx::HALF);
    let mut steps: Vec<u64> = Vec::new();
    let mut hut_gone = None;
    while w.match_result().is_none() {
        let t = w.tick().0;
        assert!(t < 15_000, "no end; steps {steps:?}, hut {hut_gone:?}");
        w.step();
        let team = w.trigger_team(0).unwrap();
        if t < 100 {
            assert!(!team.spawned);
            continue;
        }
        if t == 100 {
            // Four riflemen and a tank round (61, 32), the soldiers first.
            assert_eq!(
                cells(&w),
                [(61, 32), (60, 31), (61, 31), (62, 31), (60, 32)]
            );
        }
        if team.step > steps.len() {
            steps.push(t);
        }
        // An attack-move, not a move, in the tick the first and the last step begin.
        let march = |x, y| Order::AttackMove(Vec2::from_ints(x, y) + Vec2::splat(Fx::HALF));
        for (begins, order) in [
            (t == 100, march(32, 32)),
            (steps.get(1) == Some(&t), march(8, 56)),
        ] {
            if begins {
                assert_eq!(team.members.len(), 5);
                for &id in team.members {
                    assert_eq!(w.order_of(id), Some(order), "tick {t}");
                }
            }
        }
        if steps.len() == 1 {
            // Nobody is about, so nobody leaves the junction.
            assert_eq!(team.members.len(), 5);
            for &id in team.members {
                let off = pos(&w, id).distance_squared(junction);
                assert!(off <= Fx::from_int(64), "{id:?} is {off:?} away at {t}");
            }
        }
        if hut_gone.is_none() && w.hp_of(hut).is_none() {
            hut_gone = Some(t);
        }
    }
    let [came, left, ..] = steps[..] else {
        panic!("{steps:?}");
    };
    assert!(came < 100 + MARCH_LIMIT_TICKS, "it arrived: {came}");
    assert_eq!(left, came + 1800);
    let end = w.match_result().unwrap();
    assert!(hut_gone.is_some_and(|t| t > left && t < end.tick.0));
    assert_eq!(w.hp_of(centre), None);
    assert_eq!(end.verdict, Verdict::Won(P1));
    assert_eq!(w.defeat_tick(P0), Some(end.tick));
    assert_eq!(w.trigger_fired(1), Some(0), "the team lives");
}

/// The same patrol twice: the same checksum after every hundredth tick and the same end.
#[test]
fn the_patrol_runs_the_same_twice() {
    let run = || -> (Vec<u64>, Option<MatchResult>) {
        let mut w = patrol();
        let mut sums = Vec::new();
        for t in 0..6000 {
            w.step();
            if t % 100 == 0 {
                sums.push(w.checksum());
            }
        }
        (sums, w.match_result())
    };
    assert_eq!(run(), run());
}
