//! WP12.8-4: saving the teams (section `T` since format 9, `docs/rules/save.md`): the round trip and the
//! resume of a world whose teams fight, guard, loop, are disbanded and follow one another, and of one whose
//! team waits for room; the bytes; every restore check with its own `Corrupt` case; the step 8 -> 9 of a
//! world with triggers; and the checksum of a world with teams as a literal.

use super::*;
use crate::save::migrate;
use crate::save::tests::{sections, settled};

fn team_of(w: &World, k: usize) -> TeamView<'_> {
    w.trigger_team(k).unwrap()
}

/// Zones: where team 0 and its follow-up come, where team 0 goes, and a corner (team 2).
/// Team 0 (two soldiers and a tank) comes at tick 10, attack-moves past a hut, guards, waits, writes variable 0,
/// walks back and begins again. Team 1 comes when team 0 is destroyed. Team 2 (one soldier of player 0) comes
/// at tick 20 and is disbanded at 60 (its soldier stays).
fn action() -> World {
    front(with(
        vec![spot(20, 10), spot(24, 10), spot(10, 40), spot(14, 40)],
        vec![
            once(10, &[SPAWN]),
            trig(
                Lifetime::Once,
                &[Event::TeamDestroyed(0)],
                &[],
                &[Action::SpawnTeam { team: 1, zone: 0 }],
            ),
            once(20, &[Action::SpawnTeam { team: 2, zone: 2 }]),
            once(60, &[Action::DisbandTeam(2)]),
        ],
        vec![
            team(
                P1,
                &[(SOLDIER, 2), (TANK, 1)],
                &[
                    TeamOrder::AttackMove(1),
                    TeamOrder::Guard(40),
                    TeamOrder::Wait(10),
                    set(0, 1),
                    TeamOrder::MoveTo(0),
                    TeamOrder::Loop(0),
                ],
            ),
            team(P1, &[(SOLDIER, 1)], &[]),
            team(P0, &[(SOLDIER, 1)], &[TeamOrder::MoveTo(3)]),
        ],
    ))
}

const ACTION_TICKS: u64 = 640;

/// What happens to the world of [`action`] from outside, before the step of tick `t`.
fn action_commands(w: &mut World, t: u64) {
    match t {
        0 => {
            ot::place(w, 0, CENTRE, P0, 4, 56);
            ot::place(w, 0, CENTRE, P1, 56, 56);
            ot::place(w, 0, HUT, P0, 27, 10);
        }
        600 => {
            for id in members(w) {
                ot::send(w, t, Command::Despawn { id });
            }
        }
        _ => {}
    }
}

/// One grass cell in the water with a hut on it: the team of one soldier waits from tick 0, the hut goes in
/// tick 24 and the soldier comes at the team's next turn (tick 40).
fn queue_for_room() -> World {
    let r = with(
        vec![spot(10, 10)],
        vec![once(0, &[SPAWN])],
        vec![team(P1, &[(SOLDIER, 1)], &[TeamOrder::Guard(500)])],
    );
    ground(|x, y| if (x, y) == (10, 10) { GRASS } else { WATER }, r)
}

fn queue_commands(w: &mut World, t: u64) {
    match t {
        0 => ot::place(w, 0, HUT, P0, 10, 10),
        24 => {
            let id = w.occupant_at(Cell::new(10, 10)).unwrap();
            ot::send(w, t, Command::Despawn { id });
        }
        _ => {}
    }
}

type Script = (fn() -> World, fn(&mut World, u64), u64);
const ACTION: Script = (action, action_commands, ACTION_TICKS);
const QUEUE: Script = (queue_for_room, queue_commands, 60);

/// The one cell of [`queue_for_room`] without its hut: the soldier comes in tick 0, is removed in tick 5, and a hut
/// goes up on the cell in tick 12, so the second life, asked for in tick 20, waits; the hut goes in tick 44 and the soldier
/// comes again at the team's next turn (tick 60).
fn second_life() -> World {
    let r = with(
        vec![spot(10, 10)],
        vec![once(0, &[SPAWN]), once(20, &[SPAWN])],
        vec![team(P1, &[(SOLDIER, 1)], &[TeamOrder::Guard(500)])],
    );
    ground(|x, y| if (x, y) == (10, 10) { GRASS } else { WATER }, r)
}

fn second_life_commands(w: &mut World, t: u64) {
    match t {
        5 => {
            for id in members(w) {
                ot::send(w, t, Command::Despawn { id });
            }
        }
        12 => ot::place(w, t, HUT, P0, 10, 10),
        44 => {
            let id = w.occupant_at(Cell::new(10, 10)).unwrap();
            ot::send(w, t, Command::Despawn { id });
        }
        _ => {}
    }
}

const SECOND: Script = (second_life, second_life_commands, 80);

/// The world of a script after `ticks` steps.
fn played((fresh, commands, _): Script, ticks: u64) -> World {
    let mut w = fresh();
    for t in 0..ticks {
        commands(&mut w, t);
        w.step();
    }
    w
}

/// `restore(fresh, save(w)) == w`, a byte-equal resave, and the run goes on with the restored world: after
/// every tick up to 80 and every fifth one after that. It ends as the run without saves does.
/// Mutation: any field of `TeamState` not written, or read into another.
#[test]
fn a_world_with_teams_round_trips_and_goes_on() {
    let mut covered: Vec<&'static str> = Vec::new();
    for script in [ACTION, QUEUE, SECOND] {
        let (fresh, commands, ticks) = script;
        let mut w = fresh();
        for t in 0..ticks {
            if t < 80 || t % 5 == 0 {
                let bytes = w.save().expect("a world with teams saves");
                let back = World::restore(fresh(), &bytes).unwrap_or_else(|e| panic!("{t}: {e}"));
                assert_eq!(back.save().unwrap(), bytes, "resave at tick {t}");
                assert_eq!(back.checksum(), w.checksum(), "tick {t}");
                assert_eq!(settled(back.clone()), settled(w.clone()), "tick {t}");
                covered.extend(w.save_coverage().iter().filter(|n| n.starts_with("teams.")));
                w = back;
            }
            commands(&mut w, t);
            w.step();
        }
        assert_eq!(settled(played(script, ticks)), settled(w));
    }
    covered.sort_unstable();
    covered.dedup();
    assert_eq!(
        covered,
        [
            "teams.begun",
            "teams.came",
            "teams.members",
            "teams.place",
            "teams.since",
            "teams.spawned",
            "teams.step",
            "teams.waiting",
        ]
    );
}

/// The runs above go through what they claim: the fight, the whole list and its loop, the follow-up, the
/// disbanded team; the wait for room with its turn (tick 40); and a second life that waits, with the tick the
/// first one came still known, and comes (tick 60).
#[test]
fn the_saved_worlds_go_through_a_life_of_a_team() {
    let (fresh, commands, ticks) = ACTION;
    let mut w = fresh();
    let (mut fought, mut steps) = (false, Vec::new());
    for t in 0..ticks {
        commands(&mut w, t);
        w.step();
        let team = team_of(&w, 0);
        fought |= team
            .members
            .iter()
            .any(|&id| matches!(w.order_of(id), Some(Order::Pursue(_))));
        if steps.last() != Some(&team.step) {
            steps.push(team.step);
        }
    }
    assert!(fought);
    assert!(steps.starts_with(&[0, 1, 2, 4, 0]), "{steps:?}");
    assert_eq!(w.trigger_variables()[0], 1);
    assert!(team_of(&w, 0).spawned && team_of(&w, 0).members.is_empty());
    assert_eq!(team_of(&w, 1).members.len(), 1);
    assert!(!team_of(&w, 2).spawned);
    assert!(team_of(&played(ACTION, 60), 2).spawned);

    assert!(team_of(&played(QUEUE, 40), 0).waiting);
    assert_eq!(cells(&played(QUEUE, 41)), [(10, 10)]);

    assert_eq!(cells(&played(SECOND, 5)), [(10, 10)]);
    let w = played(SECOND, 60);
    let state = &w.triggers.as_ref().unwrap().teams[0];
    assert_eq!((state.waiting, state.since), (Some(0), Tick(20)));
    assert_eq!(state.came, Some(Tick(0)), "of the first life");
    let w = played(SECOND, 61);
    assert_eq!(cells(&w), [(10, 10)]);
    assert_eq!(
        w.triggers.as_ref().unwrap().teams[0].came,
        Some(Tick(60)),
        "of the second"
    );
}

/// A save may name any tick but the very last. Seven teams wait, and the world is restored in the last tick that can
/// run (its number ends in 14 by twenties): team 6 has its turn there and comes, nobody else does.
/// Mutation: `(tick.0 + k)` in the turn of a waiting team, which overflows from team 2 on.
#[test]
fn a_waiting_team_has_its_turn_in_the_last_tick() {
    let spots: [(u32, u32); 7] = std::array::from_fn(|k| (5 + 4 * k as u32, 5));
    let fresh = || {
        let spawns: Vec<Action> = (0..7)
            .map(|k| Action::SpawnTeam { team: k, zone: k })
            .collect();
        let r = with(
            spots.iter().map(|&(x, y)| spot(x, y)).collect(),
            vec![once(0, &spawns)],
            vec![team(P1, &[(SOLDIER, 1)], &[]); 7],
        );
        let land = |x, y| {
            if spots.contains(&(x, y)) {
                GRASS
            } else {
                WATER
            }
        };
        ground(land, r)
    };
    let mut w = fresh();
    for (x, y) in spots {
        ot::place(&mut w, 0, HUT, P0, x, y);
    }
    run_to(&mut w, 2);
    for (x, y) in spots {
        let hut = w.occupant_at(Cell::new(x, y)).unwrap();
        assert!(w.despawn(hut));
    }
    assert!((0..7).all(|k| team_of(&w, k).waiting));
    let last = u64::MAX - 1;
    assert_eq!(last % 20, 14);
    let mut bytes = w.save().unwrap();
    bytes[16..24].copy_from_slice(&last.to_le_bytes());
    let mut back = World::restore(fresh(), &bytes).unwrap();
    back.step();
    let came: Vec<usize> = (0..7).filter(|&k| team_of(&back, k).spawned).collect();
    assert_eq!(came, [6]);
}

/// A world restored in the fight, on guard, near the end and while a team waits for room goes on with the
/// checksum of the original, tick for tick.
#[test]
fn a_restored_world_with_teams_continues_like_the_original() {
    for (script, saves) in [
        (ACTION, &[11u64, 70, 350, 601][..]),
        (QUEUE, &[1, 7, 39][..]),
    ] {
        let (fresh, commands, ticks) = script;
        for &at in saves {
            let mut original = played(script, at);
            let mut back = World::restore(fresh(), &original.save().unwrap()).unwrap();
            for t in at..ticks {
                commands(&mut original, t);
                commands(&mut back, t);
                original.step();
                back.step();
                assert_eq!(back.checksum(), original.checksum(), "from {at}, tick {t}");
            }
        }
    }
}

/// Section `T` of a small world with a team, byte for byte, and of the same rules without one: nothing is
/// written for no teams, so those worlds keep the bytes format 8 had.
#[test]
fn the_bytes_of_section_t_with_teams_are_pinned() {
    let zones = || vec![spot(10, 10), spot(20, 10)];
    let mut w = squad(zones(), 2, &[TeamOrder::MoveTo(1)]);
    run_to(&mut w, 3);
    let body = |w: &World| {
        let bytes = w.save().unwrap();
        let (tag, start, len) = sections(&bytes)[15];
        assert_eq!(tag, b'T');
        bytes[start..start + len].to_vec()
    };
    let head = |fired: u8| {
        let mut b = vec![2, 0, 0, 0]; // two variables, both 0
        b.extend([0; 8]);
        b.extend([0; 4]); // no objects
        b.extend([1, 0, 0, 0]); // one trigger
        b.extend([1, 0]); // done, not pending
        b.extend([1, 0]); // its level
        b.extend([0; 8]); // since tick 0
        b.extend([fired, 0, 0, 0]);
        b.push(1); // evaluated
        b
    };
    let mut want = head(1);
    want.push(1); // spawned
    want.push(0); // does not wait
    want.extend([2, 0, 0, 0]); // two members: slots 0 and 1, generation 0
    want.extend([0; 8]);
    want.extend([1, 0, 0, 0, 0, 0, 0, 0]);
    want.extend([0, 0]); // step 0
    want.push(1); // begun
    want.extend([0; 8]); // in tick 0
    want.extend([1, 1, 0]); // the place: zone 1
    want.push(1); // came
    want.extend([0; 8]); // in tick 0
    assert_eq!(body(&w), want);

    let mut without = field(with(zones(), vec![once(0, &[add(0, 0)])], vec![]));
    run_to(&mut without, 3);
    assert_eq!(body(&without), head(1));
}

/// A world with triggers and without teams that the build before WP12.8-4 saved (format 8: the same bytes
/// but the version word) migrates to what this build writes, and loads. A world with teams is not read
/// from a save of the same triggers without them: other rules.
#[test]
fn the_v8_save_of_a_world_with_triggers_loads() {
    let fresh =
        |teams: Vec<Team>| field(with(vec![spot(9, 9)], vec![once(2, &[add(0, 5)])], teams));
    let mut w = fresh(vec![]);
    run_to(&mut w, 5);
    let v9 = w.save().unwrap();
    let mut v8 = v9.clone();
    v8[4..8].copy_from_slice(&8u32.to_le_bytes());
    let migrated = migrate(&v8).unwrap();
    assert!(migrated[..] == v9[..]);
    let back = World::restore(fresh(vec![]), &migrated).unwrap();
    assert_eq!(back.trigger_variables(), [5, 0]);
    assert_eq!(back.checksum(), w.checksum());
    assert_eq!(
        World::restore(fresh(vec![team(P1, &[(RIFLEMAN, 1)], &[])]), &migrated),
        Err(SaveError::Rules)
    );
}

type Case = (&'static str, &'static str, fn(&mut Triggers, bool, u32));

/// Two or more cases per restore check, on [`action`] after 70 steps: team 0 is in the fight of its first step
/// (three members, since tick 10, on its way to zone 1), team 1 has not come, team 2 was disbanded at 60 and its
/// soldier is the entity made last. `true` gives a state at the bound, which restores; `false` the one past it.
fn team_cases() -> Vec<Case> {
    const REST: &str = "a team that is not on the map and not at rest";
    const CAME: &str = "a team that came at a tick that did not run";
    const SINCE: &str = "a team whose step began at a tick that does not fit";
    const STEP: &str = "a team at a step its list cannot stand at";
    const PLACE: &str = "a team at a place its list does not go to";
    const UNITS: &str = "a team member that is not one of the team's units";
    vec![
        (
            "a team waits for a zone that does not exist",
            "waiting",
            |t, at, _| {
                t.teams[1].waiting = Some(3 + u16::from(!at));
                t.teams[1].since = Tick(5);
            },
        ),
        (REST, "step", |t, at, _| {
            t.teams[2].step = u16::from(!at);
        }),
        (REST, "begun", |t, at, _| t.teams[2].begun = !at),
        (REST, "place", |t, at, _| {
            t.teams[2].place = (!at).then_some(3);
        }),
        (REST, "since", |t, at, _| {
            t.teams[2].since = Tick(if at { 0 } else { 60 });
        }),
        (REST, "members", |t, at, slots| {
            if !at {
                t.teams[2].members.push(EntityId::new(slots - 1, 0));
            }
        }),
        (REST, "waiting on the map", |t, at, _| {
            t.teams[0].waiting = (!at).then_some(0);
        }),
        (CAME, "in the last tick that ran", |t, at, _| {
            t.teams[2].came = Some(Tick(69 + u64::from(!at)));
        }),
        (CAME, "never", |t, at, _| {
            t.teams[0].came = at.then_some(Tick(10));
        }),
        (SINCE, "in the last tick that ran", |t, at, _| {
            t.teams[0].since = Tick(69 + u64::from(!at));
        }),
        (SINCE, "before it came", |t, at, _| {
            t.teams[0].since = Tick(10 - u64::from(!at));
        }),
        (SINCE, "a wait", |t, at, _| {
            t.teams[1].waiting = Some(0);
            t.teams[1].since = Tick(69 + u64::from(!at));
        }),
        (STEP, "a march that did not begin", |t, at, _| {
            t.teams[0].begun = at;
        }),
        (STEP, "a variable to write", |t, at, _| {
            t.teams[0].step = 2 + u16::from(!at);
        }),
        (STEP, "a loop that began", |t, at, _| {
            t.teams[0].step = 5;
            t.teams[0].begun = !at;
        }),
        (STEP, "the end that began", |t, at, _| {
            t.teams[0].step = 6;
            t.teams[0].begun = !at;
        }),
        (STEP, "past the end", |t, at, _| {
            t.teams[0].step = 6 + u16::from(!at);
            t.teams[0].begun = false;
        }),
        (PLACE, "another march's zone", |t, at, _| {
            t.teams[0].place = Some(u16::from(at));
        }),
        (PLACE, "a march without a place", |t, at, _| {
            t.teams[0].place = at.then_some(1);
        }),
        (PLACE, "a zone of no march", |t, at, _| {
            t.teams[0].step = 1;
            t.teams[0].place = Some(1 + u16::from(!at));
        }),
        (
            "a team with more members than its rules have",
            "one more",
            |t, at, _| {
                if !at {
                    t.teams[0].members.push(EntityId::new(0, 0));
                }
            },
        ),
        (
            "a team member outside the entity slots",
            "index",
            |t, at, slots| {
                t.teams[2] = TeamState {
                    spawned: true,
                    begun: true,
                    since: Tick(20),
                    place: Some(3),
                    came: Some(Tick(20)),
                    members: vec![EntityId::new(slots - u32::from(at), 0)],
                    ..TeamState::default()
                };
            },
        ),
        (
            "a team member newer than its slot",
            "generation",
            |t, at, _| {
                let id = t.teams[0].members[0];
                t.teams[0].members[0] = EntityId::new(id.index(), id.generation() + u32::from(!at));
            },
        ),
        (UNITS, "owner", |t, at, slots| {
            if !at {
                t.teams[0].members[0] = EntityId::new(slots - 1, 0);
            }
        }),
        (UNITS, "kind", |t, at, _| {
            // Team 1 is of soldiers: it gets a soldier or the tank, both from team 0
            let id = t.teams[0].members.remove(if at { 0 } else { 2 });
            t.teams[1].spawned = true;
            t.teams[1].came = Some(Tick(10));
            t.teams[1].members = vec![id];
        }),
        ("a unit twice in the teams", "in one team", |t, at, _| {
            if !at {
                t.teams[0].members[1] = t.teams[0].members[0];
            }
        }),
        ("a unit twice in the teams", "in two teams", |t, at, _| {
            t.teams[1].spawned = true;
            t.teams[1].came = Some(Tick(10));
            if !at {
                t.teams[1].members = vec![t.teams[0].members[0]];
            }
        }),
        (
            "a trigger state before the first step or evaluation",
            "a team before the first evaluation",
            |t, at, _| {
                t.evaluated = false;
                t.state.fill(TriggerState::default());
                t.teams[0] = TeamState::default();
                if at {
                    t.teams[2] = TeamState::default();
                }
            },
        ),
    ]
}

#[test]
fn every_team_restore_check_has_its_case() {
    let base = played(ACTION, 70);
    let slots = base.entities.len() as u32;
    let t = base.triggers.as_deref().unwrap();
    assert_eq!(t.teams[0].members.len(), 3);
    assert_eq!(
        t.teams[0].members.iter().map(|id| id.generation()).max(),
        Some(0)
    );
    assert_eq!((t.teams[0].step, t.teams[0].since), (0, Tick(10)));
    assert_eq!(t.teams[2].came, Some(Tick(20)));
    let last = slots as usize - 1;
    assert_eq!(
        (base.entities.owner[last], base.entities.kind[last]),
        (P0, SOLDIER)
    );
    for (what, name, change) in team_cases() {
        let mut ok = base.clone();
        change(ok.triggers.as_deref_mut().unwrap(), true, slots);
        let mut back = World::restore(action(), &ok.save().unwrap())
            .unwrap_or_else(|e| panic!("{name} at its bound: {e}"));
        for _ in 0..25 {
            back.step();
        }
        let mut bad = base.clone();
        change(bad.triggers.as_deref_mut().unwrap(), false, slots);
        assert_eq!(
            World::restore(action(), &bad.save().unwrap()),
            Err(SaveError::Corrupt(what)),
            "{name}"
        );
    }
}

/// Every cut of a save inside section `T` is refused; a change of any byte of it is refused or gives a world
/// that runs on: never a panic. With a team that fights and with one that waits for room.
#[test]
fn every_cut_and_flip_of_the_teams_is_refused_or_runs() {
    for (script, at) in [(ACTION, 70), (QUEUE, 10)] {
        let (fresh, ..) = script;
        let bytes = played(script, at).save().unwrap();
        let (tag, start, len) = sections(&bytes)[15];
        assert_eq!(tag, b'T');
        for cut in start..start + len {
            assert!(World::restore(fresh(), &bytes[..cut]).is_err(), "{cut}");
        }
        let (mut refused, mut ran) = (0, 0);
        for i in start..start + len {
            for mask in [0x01u8, 0x80, 0xff] {
                let mut b = bytes.clone();
                b[i] ^= mask;
                match World::restore(fresh(), &b) {
                    Err(_) => refused += 1,
                    Ok(mut w) => {
                        for _ in 0..5 {
                            w.step();
                        }
                        ran += 1;
                    }
                }
            }
        }
        assert!(refused > 0 && ran > 0, "refused {refused} ran {ran}");
    }
}

/// The bytes of the state of the teams in the checksum: the tag, the count, then per team its fields in this
/// order. Mutation: a tag, an order or a width of `write_state_hash` changed.
#[test]
fn the_bytes_of_the_team_state_in_the_checksum_are_pinned() {
    let teams = [
        TeamState {
            spawned: true,
            waiting: None,
            members: vec![EntityId::new(7, 2), EntityId::new(5, 1)],
            step: 3,
            begun: true,
            since: Tick(90),
            place: Some(4),
            came: Some(Tick(80)),
        },
        TeamState {
            waiting: Some(6),
            since: Tick(95),
            ..TeamState::default()
        },
    ];
    let mut got = Fnv1a64::new();
    crate::triggers::teams::write_state_hash(&teams, &mut got);
    let mut want = Fnv1a64::new();
    want.write_bytes(b"team-state/v1");
    want.write_u64(2);
    want.write_u8(0b11); // spawned, begun
    want.write_u8(0); // does not wait
    want.write_u64(2);
    for v in [7, 2, 5, 1] {
        want.write_u32(v);
    }
    want.write_u32(3);
    want.write_u64(90);
    want.write_u8(1);
    want.write_u32(4);
    want.write_u8(1);
    want.write_u64(80);
    want.write_u8(0);
    want.write_u8(1); // waits for zone 6
    want.write_u32(6);
    want.write_u64(0);
    want.write_u32(0);
    want.write_u64(95);
    want.write_u8(0);
    want.write_u8(0);
    assert_eq!(got.finish(), want.finish());
    let mut none = Fnv1a64::new();
    crate::triggers::teams::write_state_hash(&[], &mut none);
    assert_eq!(none.finish(), Fnv1a64::new().finish());
}

/// The checksum of a world with teams as a literal: [`action`] in the fight, with a disbanded team, and
/// [`queue_for_room`] while its team waits. The bytes behind it are pinned one by one in
/// `the_bytes_of_the_teams_in_the_rules_hash_are_pinned` and the test above.
#[test]
fn the_checksum_of_a_world_with_teams_is_pinned() {
    let got = [played(ACTION, 70).checksum(), played(QUEUE, 10).checksum()];
    assert_eq!(
        got,
        [0xd38f_1f22_acd2_fcfe, 0x248e_75f8_be41_5cb1],
        "{got:#018x?}"
    );
}
