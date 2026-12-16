//! WP10.2c: saving the trigger state (section `T`, `docs/rules/save.md`). The round trip and the
//! resume on a world with zones, named objects, variables and fired triggers; every restore check
//! with its own `Corrupt` case; the rules digest with and without triggers.

use super::*;
use crate::save::tests::{sections, settled};

/// The rules digest of a world without trigger rules is the one it had before WP10.2c, byte for
/// byte: no flag byte for the triggers (WP13.3b-2 migrates a v6 save by inserting an empty `T`
/// only). Measured on main at 0bcb1cc (WP10.2b) with this test.
#[test]
fn a_world_without_triggers_keeps_its_rules_digest() {
    let bare = World::new(WorldConfig::new(7).with_map_size(40, 40)).unwrap();
    let m = ot::fresh_for(Some(&[P0, P1]), ot::RULES);
    assert_eq!(bare.rules_digest(), 0xf83f_6598_4d06_49b5);
    assert_eq!(m.rules_digest(), 0x9e70_f88c_87a7_09d5);
}

/// Zone 0 is the row of `a_unit_walking_in_out_and_in_fires_twice`; object 0 a barn of player 0,
/// object 1 a rifleman of player 0, object 2 a rifleman of player 1 that is never there (unbound).
fn saving_rules(start: i32) -> TriggerRules {
    TriggerRules::new(
        vec![zone(10, 10, 12, 10)],
        vec![
            object(P0, BARN, 4, 4, true),
            object(P0, RIFLE, 20, 20, false),
            object(P1, RIFLE, 35, 35, false),
        ],
        vec![start, 5, -3],
        vec![
            // 0: every entry of the walker.
            counted(Lifetime::Persistent, enter(0, P0)),
            // 1: once, when the rifleman (object 1) is gone.
            trig(
                Lifetime::Once,
                &[Event::Destroyed(1)],
                &[],
                &[Action::SetVariable {
                    variable: 1,
                    value: 9,
                }],
            ),
            // 2: pending from tick 10 on, never fires (variable 0 is above 0 from tick 35).
            trig(
                Lifetime::Persistent,
                &[Event::Time(10)],
                &[Condition::VariableAtMost {
                    variable: 0,
                    value: 0,
                }],
                &[add(2, 1)],
            ),
            // 3: player 1 has nothing: fires at the first evaluation, its level stays up.
            trig(
                Lifetime::Persistent,
                &[Event::AllDestroyed(P1), Event::Destroyed(2)],
                &[],
                &[add(0, 100)],
            ),
            // 4: once, at tick 0, while the barn stands.
            trig(
                Lifetime::Once,
                &[Event::Always],
                &[Condition::ObjectStanding(0)],
                &[add(2, -1)],
            ),
        ],
    )
    .unwrap()
}

fn saving_fresh() -> World {
    field(saving_rules(0))
}

/// The commands of the saving world, sent before the step of tick `t`.
fn saving_commands(w: &mut World, t: u64) {
    match t {
        0 => {
            ot::place(w, 0, BARN, P0, 4, 4); // slot 0: object 0
            spawn(w, 0, P0, 20, 20); // slot 1: object 1
            spawn(w, 0, P0, 6, 10); // slot 2: the walker
        }
        1 => walk(w, t, 2, 11, 10),
        40 => despawn(w, t, 1),
        80 => walk(w, t, 2, 6, 10),
        160 => walk(w, t, 2, 11, 10),
        _ => {}
    }
}

/// The saving world after `ticks` steps.
fn saving_world(ticks: u64) -> World {
    let mut w = saving_fresh();
    for t in 0..ticks {
        saving_commands(&mut w, t);
        w.step();
    }
    w
}

/// `restore(fresh, save(w)) == w` and a byte-equal resave after every tick up to 220 (ticks 1, 7,
/// 33 and 97 among them), and the restored world goes on with the original's checksum tick for
/// tick.
#[test]
fn a_world_with_triggers_round_trips_after_every_tick() {
    let mut w = saving_fresh();
    let mut covered: Vec<&'static str> = Vec::new();
    for t in 0..220u64 {
        let bytes = w.save().expect("a world with triggers saves");
        let back = World::restore(saving_fresh(), &bytes).unwrap_or_else(|e| panic!("{t}: {e}"));
        assert_eq!(back.save().unwrap(), bytes, "resave at tick {t}");
        assert_eq!(settled(back.clone()), settled(w.clone()), "tick {t}");
        for n in w.save_coverage() {
            if n.starts_with("triggers.") && !covered.contains(&n) {
                covered.push(n);
            }
        }
        // Go on with the restored world: the run below is the one the original would make.
        w = back;
        saving_commands(&mut w, t);
        w.step();
    }
    // What the run went through: the two entries, the rifleman gone, trigger 2 pending, player 1's
    // edge at tick 0, the barn standing at tick 0, the unbound object.
    assert_eq!(w.trigger_fired(0), Some(2));
    assert_eq!(w.trigger_fired(1), Some(1));
    assert_eq!(w.trigger_fired(2), Some(0));
    assert_eq!(w.trigger_fired(3), Some(1));
    assert_eq!(w.trigger_fired(4), Some(1));
    assert_eq!(w.trigger_variables(), &[102, 9, -4]);
    assert!(state(&w, 2).pending);
    assert_eq!(w.unbound_objects(), vec![2]);
    covered.sort_unstable();
    assert_eq!(
        covered,
        vec![
            "triggers.bound",
            "triggers.done",
            "triggers.evaluated",
            "triggers.fired",
            "triggers.levels",
            "triggers.pending",
            "triggers.since",
            "triggers.variables",
        ]
    );
    // The same run without saves ends in the same world.
    assert_eq!(settled(saving_world(220)), settled(w));
}

/// A world restored at tick 1, 7, 33 or 97 goes on with the checksum of the original, tick for tick.
#[test]
fn a_restored_world_with_triggers_continues_like_the_original() {
    for at in [1u64, 7, 33, 97] {
        let mut original = saving_world(at);
        let bytes = original.save().unwrap();
        let mut back = World::restore(saving_fresh(), &bytes).unwrap();
        assert_eq!(back.checksum(), original.checksum(), "at {at}");
        assert_eq!(back.save().unwrap(), bytes, "resave at {at}");
        for t in at..220 {
            saving_commands(&mut original, t);
            saving_commands(&mut back, t);
            original.step();
            back.step();
            assert_eq!(
                back.checksum(),
                original.checksum(),
                "saved at {at}, tick {t}"
            );
        }
    }
}

/// Section `T` follows `V` (the empty section `p` of the props comes last since format 8), and is empty in a
/// world without trigger rules.
#[test]
fn section_t_comes_after_v_and_is_empty_without_triggers() {
    let tags = |b: &[u8]| sections(b).iter().map(|s| s.0).collect::<Vec<_>>();
    let with = saving_world(50).save().unwrap();
    assert_eq!(tags(&with), b"WEQXDPFMOHCUIGVTp".to_vec());
    let t = sections(&with)[15];
    assert_eq!(t.0, b'T');
    assert!(t.2 > 0, "the section holds the state");
    let mut bare = World::new(WorldConfig::new(7).with_map_size(40, 40)).unwrap();
    for _ in 0..5 {
        bare.step();
    }
    let without = bare.save().unwrap();
    assert_eq!(tags(&without), b"WEQXDPFMOHCUIGVTp".to_vec());
    assert_eq!(sections(&without)[15].2, 0);
    // The section's bytes after its tag and length: none, so only the empty section `p` follows.
    let (_, start, _) = sections(&without)[15];
    assert_eq!(start + 5, without.len());
}

/// The trigger rules are in the rules digest: a save restores only onto a world built from the same
/// triggers, and not onto one without (nor one without onto one with).
#[test]
fn the_trigger_rules_are_in_the_rules_digest() {
    let bytes = saving_world(50).save().unwrap();
    assert!(World::restore(saving_fresh(), &bytes).is_ok());
    // Another start value: other rules.
    assert_eq!(
        World::restore(field(saving_rules(1)), &bytes),
        Err(SaveError::Rules)
    );
    assert_ne!(
        field(saving_rules(1)).rules_digest(),
        saving_fresh().rules_digest()
    );
    // No triggers at all.
    let none = || ot::fresh_for(None, ot::RULES);
    assert_eq!(World::restore(none(), &bytes), Err(SaveError::Rules));
    let mut plain_world = none();
    plain_world.step();
    assert_eq!(
        World::restore(saving_fresh(), &plain_world.save().unwrap()),
        Err(SaveError::Rules)
    );
    // Empty trigger rules are rules too.
    let empty = || field(TriggerRules::new(vec![], vec![], vec![], vec![]).unwrap());
    assert_ne!(empty().rules_digest(), none().rules_digest());
}

type Case = (&'static str, &'static str, fn(&mut Triggers, bool, u32));

/// One case per restore check of WP10.2c, on the saving world after tick 100 (slots 0..3; trigger
/// 0 fired once at 35, 1 done at 40, 2 pending and never fired, 3 fired at 0, 4 done at 0). The
/// value at its bound restores (`true`), the one past it is refused with the message. The third
/// argument is the slot count.
fn trigger_cases() -> Vec<Case> {
    vec![
        (
            "the trigger counts are not the rules'",
            "variables",
            |t, at, _| {
                if !at {
                    t.variables.push(0);
                }
            },
        ),
        (
            "the trigger counts are not the rules'",
            "bound",
            |t, at, _| {
                if !at {
                    t.bound.pop();
                }
            },
        ),
        (
            "the trigger counts are not the rules'",
            "state",
            |t, at, _| {
                if !at {
                    t.state.push(TriggerState::default());
                }
            },
        ),
        (
            "a trigger variable outside its bound",
            "above",
            |t, at, _| {
                t.variables[1] = MAX_VALUE + i32::from(!at);
            },
        ),
        (
            "a trigger variable outside its bound",
            "below",
            |t, at, _| {
                t.variables[2] = -MAX_VALUE - i32::from(!at);
            },
        ),
        (
            "a trigger level of an event the trigger does not have",
            "levels",
            // Trigger 3 has two events: bit 1 is its last.
            |t, at, _| t.state[3].levels = if at { 0b11 } else { 0b111 },
        ),
        (
            "a trigger done that is not a Once trigger fired once",
            "done persistent",
            |t, at, _| t.state[0].done = !at,
        ),
        (
            "a trigger done that is not a Once trigger fired once",
            "done fired twice",
            |t, at, _| t.state[1].fired = if at { 1 } else { 2 },
        ),
        (
            "a Once trigger that fired and is not done",
            "once not done",
            |t, at, _| t.state[4].done = at,
        ),
        ("a trigger pending and done", "pending", |t, at, _| {
            t.state[4].pending = !at;
        }),
        (
            "a trigger armed at a tick that does not fit its firings",
            "since of a fired trigger",
            // Saved after tick 99 ran, so `now` is tick 100 here
            |t, at, _| t.state[0].since = Tick(if at { 99 } else { 100 }),
        ),
        (
            "a trigger armed at a tick that does not fit its firings",
            "since of a trigger that never fired",
            |t, at, _| t.state[2].since = Tick(u64::from(!at)),
        ),
        (
            "a bound object outside the entity slots",
            "index",
            // At the bound object 1 names the walker (slot 2, a rifleman of player 0 like object 1).
            |t, at, slots| t.bound[1] = Some(EntityId::new(slots - u32::from(at), 0)),
        ),
        (
            "a bound object newer than its slot",
            "generation",
            // Slot 1 was freed at tick 40, so its generation is one
            |t, at, _| t.bound[1] = Some(EntityId::new(1, 1 + u32::from(!at))),
        ),
        (
            "a trigger state before the first step or evaluation",
            "not evaluated",
            |t, at, _| t.evaluated = at,
        ),
        (
            "a bound object that is not the object's owner and kind",
            "bound kind",
            // Object 0 is the barn of slot 0; past the bound it names the walker (slot 2, a unit).
            |t, at, _| t.bound[0] = Some(EntityId::new(if at { 0 } else { 2 }, 0)),
        ),
        (
            "a bound object that is not the object's owner and kind",
            "bound owner",
            // Object 2 is a rifleman of player 1 and unbound; past the bound it names the walker
            // (slot 2, alive): a rifleman and a unit like object 2, but of player 0
            |t, at, _| t.bound[2] = if at { None } else { Some(EntityId::new(2, 0)) },
        ),
        (
            "two objects bound to one entity",
            "bound twice",
            // Object 1's id is stale (slot 1 was freed); past the bound object 2 has it too.
            |t, at, _| t.bound[2] = if at { None } else { t.bound[1] },
        ),
    ]
}

/// The two halves of "at rest" before the first evaluation, each on its own: the variables at their
/// start values, and every trigger state at its default.
#[test]
fn both_halves_of_at_rest_are_checked() {
    let base = saving_world(100);
    let rest = |w: &mut World| {
        let t = w.triggers.as_deref_mut().unwrap();
        t.evaluated = false;
        t.state.fill(TriggerState::default());
        t.variables = vec![0, 5, -3];
    };
    let mut ok = base.clone();
    rest(&mut ok);
    assert!(World::restore(saving_fresh(), &ok.save().unwrap()).is_ok());
    let msg = Err(SaveError::Corrupt(
        "a trigger state before the first step or evaluation",
    ));
    let mut vars = ok.clone();
    vars.triggers.as_deref_mut().unwrap().variables[0] = 1;
    assert_eq!(World::restore(saving_fresh(), &vars.save().unwrap()), msg);
    let mut state = ok.clone();
    state.triggers.as_deref_mut().unwrap().state[2].pending = true;
    assert_eq!(World::restore(saving_fresh(), &state.save().unwrap()), msg);
}

/// The rules digest of the saving world, a world with trigger rules: a literal, so the bytes the
/// triggers add (the tag `triggers` and the stored digest) cannot change unseen.
#[test]
fn the_rules_digest_of_a_world_with_triggers_is_pinned() {
    assert_eq!(saving_fresh().rules_digest(), 0x7166_fff6_d954_41d5);
}

/// Every cut of the file inside section `T` and a flip of every byte of it: never a panic; a world
/// that is restored runs on.
#[test]
fn every_cut_and_flip_of_section_t_is_refused_or_runs() {
    let bytes = saving_world(100).save().unwrap();
    let (tag, start, len) = sections(&bytes)[15];
    assert_eq!((tag, start + len + 5), (b'T', bytes.len()));
    let (mut refused, mut ran) = (0, 0);
    for cut in start..bytes.len() {
        assert!(
            World::restore(saving_fresh(), &bytes[..cut]).is_err(),
            "cut {cut}"
        );
        refused += 1;
    }
    for at in start..start + len {
        for mask in [0x01u8, 0x80, 0xff] {
            let mut b = bytes.clone();
            b[at] ^= mask;
            match World::restore(saving_fresh(), &b) {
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

/// A trigger with the most events (16): every level bit is its own, all sixteen restore, and the
/// check does not shift past the width of `levels`.
#[test]
fn a_trigger_with_sixteen_events_restores_every_level() {
    let fresh = || {
        let events: Vec<Event> = (1..=16).map(Event::Time).collect();
        plain(rules(
            &[],
            vec![trig(Lifetime::Persistent, &events, &[], &[])],
        ))
    };
    let mut w = fresh();
    for _ in 0..30 {
        w.step();
    }
    w.triggers.as_deref_mut().unwrap().state[0].levels = u16::MAX;
    let back = World::restore(fresh(), &w.save().unwrap()).unwrap();
    assert_eq!(back.triggers.as_deref().unwrap().state[0].levels, u16::MAX);
}

#[test]
fn every_trigger_restore_check_has_its_case() {
    let base = saving_world(100);
    let slots = base.entities.len() as u32;
    assert_eq!(slots, 3);
    assert_eq!(base.entities.generation[1], 1, "slot 1 freed once");
    let t = base.triggers.as_deref().unwrap();
    assert_eq!(
        t.state
            .iter()
            .map(|s| (s.fired, s.since.0))
            .collect::<Vec<_>>(),
        vec![(1, ENTRY_1), (1, 40), (0, 0), (1, 0), (1, 0)]
    );
    for (what, name, change) in trigger_cases() {
        let mut ok = base.clone();
        change(ok.triggers.as_deref_mut().unwrap(), true, slots);
        let mut back = World::restore(saving_fresh(), &ok.save().unwrap())
            .unwrap_or_else(|e| panic!("{name} at its bound: {e}"));
        for _ in 0..10 {
            back.step();
        }
        let mut bad = base.clone();
        change(bad.triggers.as_deref_mut().unwrap(), false, slots);
        assert_eq!(
            World::restore(saving_fresh(), &bad.save().unwrap()),
            Err(SaveError::Corrupt(what)),
            "{name}"
        );
    }
}

/// The kind term on its own: object 0 (a barn of player 0, a structure) bound to a headquarters of
/// player 0 (a structure of the same owner, another kind) is refused; bound to its own barn it
/// restores.
#[test]
fn a_bound_object_of_another_kind_is_refused() {
    let mut w = saving_world(100);
    ot::place(&mut w, 100, ot::HQ, P0, 5, 4);
    w.step();
    // The headquarters takes slot 1, freed at tick 40, so generation 1
    let hq = 1;
    assert_eq!(w.entities.generation[hq as usize], 1);
    assert_eq!(w.entities.kind[hq as usize], ot::HQ);
    assert_eq!(w.entities.owner[hq as usize], P0);
    assert!(w.entities.alive[hq as usize]);
    assert_ne!(w.entities.cell[hq as usize], NO_CELL);
    let mut ok = w.clone();
    ok.triggers.as_deref_mut().unwrap().bound[0] = Some(EntityId::new(0, 0));
    World::restore(saving_fresh(), &ok.save().unwrap()).unwrap();
    let mut bad = w.clone();
    bad.triggers.as_deref_mut().unwrap().bound[0] = Some(EntityId::new(hq, 1));
    assert_eq!(
        World::restore(saving_fresh(), &bad.save().unwrap()),
        Err(SaveError::Corrupt(
            "a bound object that is not the object's owner and kind"
        ))
    );
}

/// The structure term on its own: an object declared as a unit of player 0 of the barn's kind is
/// never bound (no unit has that kind); a save that binds it to the barn (same owner, same kind, but
/// a structure) is refused. Unbound it restores.
#[test]
fn a_bound_object_with_another_structure_flag_is_refused() {
    let rules = || {
        TriggerRules::new(
            vec![],
            vec![object(P0, BARN, 4, 4, false)],
            vec![0],
            vec![counted(Lifetime::Persistent, Event::Always)],
        )
        .unwrap()
    };
    let mut w = field(rules());
    ot::place(&mut w, 0, BARN, P0, 4, 4);
    for _ in 0..3 {
        w.step();
    }
    assert_eq!(w.triggers.as_deref().unwrap().bound[0], None);
    assert_eq!(w.entities.kind[0], BARN);
    assert_eq!(w.entities.owner[0], P0);
    assert_ne!(w.entities.cell[0], NO_CELL);
    World::restore(field(rules()), &w.save().unwrap()).unwrap();
    let mut bad = w.clone();
    bad.triggers.as_deref_mut().unwrap().bound[0] = Some(EntityId::new(0, 0));
    assert_eq!(
        World::restore(field(rules()), &bad.save().unwrap()),
        Err(SaveError::Corrupt(
            "a bound object that is not the object's owner and kind"
        ))
    );
}

/// The checks of tick 0: a fresh world with triggers saves and restores, and one with a bound
/// object or an evaluation at tick 0 is refused; an unknown tag of a bound object too.
#[test]
fn a_trigger_state_at_tick_zero_and_an_unknown_tag_are_checked() {
    let w = saving_fresh();
    let bytes = w.save().unwrap();
    assert_eq!(
        settled(World::restore(saving_fresh(), &bytes).unwrap()),
        settled(w)
    );
    let mut bad = saving_fresh();
    bad.triggers.as_deref_mut().unwrap().bound[0] = Some(EntityId::new(0, 0));
    // No slot at tick 0: the slot check comes first.
    assert_eq!(
        World::restore(saving_fresh(), &bad.save().unwrap()),
        Err(SaveError::Corrupt(
            "a bound object outside the entity slots"
        ))
    );
    let mut bad = saving_fresh();
    bad.triggers.as_deref_mut().unwrap().evaluated = true;
    assert_eq!(
        World::restore(saving_fresh(), &bad.save().unwrap()),
        Err(SaveError::Corrupt(
            "a trigger state before the first step or evaluation"
        ))
    );
    // The first bound tag: after the count and the three variables, and the count of the objects.
    let mut bytes = saving_world(5).save().unwrap();
    let (_, start, _) = sections(&bytes)[15];
    let tag = start + 4 + 3 * 4 + 4;
    assert_eq!(bytes[tag], 1);
    bytes[tag] = 2;
    assert_eq!(
        World::restore(saving_fresh(), &bytes),
        Err(SaveError::Corrupt("unknown bound object tag"))
    );
}
