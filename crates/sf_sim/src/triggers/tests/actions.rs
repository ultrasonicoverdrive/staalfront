//! WP10.3a: the actions without teams. `Destroy` (after the pass, through the death path, seen by
//! `Destroyed` and `AllDestroyed` in the next pass), `ForceTrigger` (same pass, after the forcing
//! trigger, first in first out, at most once per trigger per pass), `Message` and `CameraTo` (notes
//! for the host, nothing in the world) and `RevealZone` (explored for good). Each with the literal
//! tick it acts at; the bytes in the rules hash; a save at every tick resumes the same run.

use super::*;
use crate::destruction::WreckKind;
use crate::vision::{Visibility, VisionRules};

const BARN: Kind = ot::BARN;

fn zone(x0: u32, y0: u32, x1: u32, y1: u32) -> Zone {
    Zone {
        min: Cell::new(x0, y0),
        max: Cell::new(x1, y1),
    }
}

fn at(t: u32, actions: &[Action]) -> Trigger {
    trig(Lifetime::Once, &[Event::Time(t)], &[], actions)
}

/// A match of players 0 and 1 with destruction and vision; player 1's barn at (20, 20) is the named
/// object 0; zone 0 is the corner (30, 30)-(33, 33), zone 1 reaches past the map edge.
fn arena(triggers: Vec<Trigger>) -> World {
    let mut w = fresh(triggers);
    ot::place(&mut w, 0, HQ, P0, 4, 4);
    ot::place(&mut w, 0, HQ, P1, 12, 30);
    ot::place(&mut w, 0, BARN, P1, 20, 20);
    w
}

/// [`arena`] before its start commands are scheduled (what a save restores onto).
fn fresh(triggers: Vec<Trigger>) -> World {
    let r = TriggerRules::new(
        vec![zone(30, 30, 33, 33), zone(38, 0, 45, 3)],
        vec![NamedObject {
            owner: P1,
            kind: BARN,
            cell: Cell::new(20, 20),
            is_structure: true,
        }],
        vec![0, 0],
        triggers,
    )
    .unwrap();
    ot::fresh_for(Some(&[P0, P1]), ot::RULES)
        .with_vision(VisionRules::new(3000, vec![]))
        .unwrap()
        .with_triggers(r)
        .unwrap()
}

/// Steps until (not including) `tick`.
fn run_to(w: &mut World, tick: u64) {
    while w.tick().0 < tick {
        w.step();
    }
}

// ---- the rules ----------------------------------------------------------------------------------

#[test]
fn the_new_actions_name_known_objects_zones_and_triggers() {
    let one = |a: Action| {
        TriggerRules::new(
            vec![zone(0, 0, 1, 1)],
            vec![NamedObject {
                owner: P0,
                kind: BARN,
                cell: Cell::new(1, 1),
                is_structure: true,
            }],
            vec![],
            vec![trig(Lifetime::Once, &[Event::Always], &[], &[a])],
        )
    };
    assert!(one(Action::Destroy(0)).is_ok());
    assert_eq!(
        one(Action::Destroy(1)),
        Err(TriggerError::UnknownObject { trigger: 0 })
    );
    assert!(one(Action::ForceTrigger(0)).is_ok());
    assert_eq!(
        one(Action::ForceTrigger(1)),
        Err(TriggerError::UnknownTrigger { trigger: 0 })
    );
    for ok in [
        Action::RevealZone {
            zone: 0,
            player: P1,
        },
        Action::CameraTo {
            zone: 0,
            player: P1,
        },
        Action::Message(u16::MAX),
    ] {
        assert!(one(ok).is_ok());
    }
    for bad in [
        Action::RevealZone {
            zone: 1,
            player: P1,
        },
        Action::CameraTo {
            zone: 1,
            player: P1,
        },
    ] {
        assert_eq!(one(bad), Err(TriggerError::UnknownZone { trigger: 0 }));
    }
}

/// Tags 4 to 8, then the index (and the player), as literals. The tags 0 to 3 did not move.
#[test]
fn the_bytes_of_the_new_actions_in_the_rules_hash_are_pinned() {
    let r = TriggerRules::new(
        vec![zone(0, 0, 1, 1)],
        vec![NamedObject {
            owner: P0,
            kind: BARN,
            cell: Cell::new(1, 1),
            is_structure: true,
        }],
        vec![],
        vec![trig(
            Lifetime::Once,
            &[Event::Always],
            &[],
            &[
                Action::Destroy(0),
                Action::ForceTrigger(0),
                Action::Message(9),
                Action::RevealZone {
                    zone: 0,
                    player: P1,
                },
                Action::CameraTo {
                    zone: 0,
                    player: P0,
                },
            ],
        )],
    )
    .unwrap();
    let mut got = Fnv1a64::new();
    r.write_hash(&mut got);
    let mut want = Fnv1a64::new();
    want.write_u64(1); // zones
    for v in [0, 0, 1, 1] {
        want.write_u32(v);
    }
    want.write_u64(1); // objects
    want.write_u8(0);
    want.write_u32(u32::from(BARN.0));
    want.write_u32(1);
    want.write_u32(1);
    want.write_u8(1);
    want.write_u64(0); // variables
    want.write_u64(1); // triggers
    want.write_u8(0); // Once
    want.write_u64(1);
    want.write_u8(0); // Always
    want.write_u64(0); // conditions
    want.write_u64(5); // actions
    want.write_u8(4); // Destroy
    want.write_u32(0);
    want.write_u8(5); // ForceTrigger
    want.write_u32(0);
    want.write_u8(6); // Message
    want.write_u32(9);
    want.write_u8(7); // RevealZone
    want.write_u32(0);
    want.write_u8(1);
    want.write_u8(8); // CameraTo
    want.write_u32(0);
    want.write_u8(0);
    assert_eq!(got.finish(), want.finish());
}

// ---- Destroy ------------------------------------------------------------------------------------

/// `Destroy` at tick 20: the barn dies after the pass of tick 20 (a death in the report of tick 20,
/// with rubble and no killer, a loss for player 1), `Destroyed` fires in tick 21; a second
/// `Destroy` of the gone barn does nothing; `AllDestroyed(1)` does not fire (the HQ stands).
#[test]
fn destroy_kills_after_the_pass_and_the_events_see_it_in_the_next() {
    let mut w = arena(vec![
        at(20, &[Action::Destroy(0)]),
        trig(Lifetime::Once, &[Event::Destroyed(0)], &[], &[add(0, 1)]),
        at(25, &[Action::Destroy(0)]),
        trig(
            Lifetime::Once,
            &[Event::AllDestroyed(P1)],
            &[],
            &[add(1, 1)],
        ),
    ]);
    run_to(&mut w, 20);
    let barn = w.trigger_object(0).unwrap();
    assert!(w.is_alive(barn));
    w.step(); // tick 20
    assert!(!w.is_alive(barn));
    assert_eq!(w.trigger_fired(1), Some(0), "not seen in the same pass");
    let d: Vec<_> = w.deaths().iter().filter(|d| d.victim == barn).collect();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].tick, Tick(20));
    assert_eq!(d[0].wreck, Some(WreckKind::Rubble));
    assert!(d[0].killer.is_none());
    assert_eq!(w.tally_of(P1).losses, 1);
    assert!(w.wrecks().iter().any(|r| r.kind == WreckKind::Rubble));
    w.step(); // tick 21
    assert_eq!(w.trigger_fired(1), Some(1));
    run_to(&mut w, 25);
    w.step(); // tick 25: the barn is gone, nothing dies
    assert_eq!(w.trigger_fired(2), Some(1));
    assert!(w.deaths().is_empty());
    assert_eq!(w.tally_of(P1).losses, 1);
    assert_eq!(w.trigger_fired(3), Some(0), "the HQ still stands");
    assert!(w.match_result().is_none());
}

/// The look of `AllDestroyed` in the tick after a `Destroy`: player 1's only object is the barn
/// (no HQ), the `Destroy` at tick 20 leaves it with nothing, and `AllDestroyed(1)` fires in tick 21,
/// although nothing else changed in tick 21; a world without destruction rules removes the object
/// plainly (no death in the report).
#[test]
fn all_destroyed_looks_in_the_tick_after_a_destroy() {
    let rules = || {
        TriggerRules::new(
            vec![],
            vec![NamedObject {
                owner: P1,
                kind: BARN,
                cell: Cell::new(20, 20),
                is_structure: true,
            }],
            vec![0],
            vec![
                at(20, &[Action::Destroy(0)]),
                trig(
                    Lifetime::Once,
                    &[Event::AllDestroyed(P1)],
                    &[],
                    &[add(0, 1)],
                ),
            ],
        )
        .unwrap()
    };
    for destruction in [true, false] {
        let mut w = if destruction {
            World::new(WorldConfig::new(7).with_map_size(40, 40))
                .unwrap()
                .with_units(ot::units())
                .unwrap()
                .with_weapons(ot::weapons())
                .unwrap()
                .with_destruction(crate::destruction::DestructionConfig::DEFAULT)
                .unwrap()
                .with_buildings(ot::buildings())
                .unwrap()
                .with_player_factions(&[(P0, 1), (P1, 1)])
                .unwrap()
                .with_triggers(rules())
                .unwrap()
        } else {
            ot::fresh_for(None, ot::RULES)
                .with_triggers(rules())
                .unwrap()
        };
        ot::place(&mut w, 0, BARN, P1, 20, 20);
        run_to(&mut w, 21);
        let barn = w.trigger_object(0).unwrap();
        assert!(!w.is_alive(barn));
        assert_eq!(w.deaths().len(), usize::from(destruction));
        assert_eq!(w.trigger_fired(1), Some(0));
        w.step(); // tick 21
        assert_eq!(w.trigger_fired(1), Some(1), "destruction {destruction}");
    }
}

// ---- ForceTrigger -------------------------------------------------------------------------------

/// Trigger 0 forces 1 and 2 before it sets `v0 = 1`; the forced ones run after all of 0's actions,
/// in queue order (1 sets 10, 2 adds 5) give 15; trigger 1 forces 2 and itself, 2 forces 1: a cycle,
/// each fires once in the pass. 1 is `Once` and is done; 2 is a persistent `Always` that was forced
/// in tick 3 and is not evaluated again in that pass: it fires by itself from tick 4 on.
#[test]
fn force_trigger_runs_after_the_forcing_trigger_once_per_pass() {
    let mut w = plain(rules(
        &[0],
        vec![
            at(
                3,
                &[
                    Action::ForceTrigger(1),
                    Action::ForceTrigger(2),
                    Action::SetVariable {
                        variable: 0,
                        value: 1,
                    },
                ],
            ),
            trig(
                Lifetime::Once,
                &[Event::Time(1000)],
                &[],
                &[
                    Action::SetVariable {
                        variable: 0,
                        value: 10,
                    },
                    Action::ForceTrigger(2),
                    Action::ForceTrigger(1),
                ],
            ),
            trig(
                Lifetime::Persistent,
                &[Event::Always],
                &[Condition::VariableAtLeast {
                    variable: 0,
                    value: 1,
                }],
                &[add(0, 5), Action::ForceTrigger(1)],
            ),
        ],
    ));
    run_to(&mut w, 4); // ticks 0..=3
    assert_eq!(w.trigger_variables(), &[15]);
    assert_eq!(w.trigger_fired(0), Some(1));
    assert_eq!(w.trigger_fired(1), Some(1));
    assert_eq!(w.trigger_fired(2), Some(1));
    assert!(state(&w, 1).done, "a forced Once trigger is done");
    assert_eq!(state(&w, 1).since, Tick(3));
    w.step(); // tick 4: 2 fires by itself; 1 is done, so its force does nothing
    assert_eq!(w.trigger_variables(), &[20]);
    assert_eq!(w.trigger_fired(1), Some(1));
    assert_eq!(w.trigger_fired(2), Some(2));
}

/// A trigger that forces only itself fires once per pass.
#[test]
fn a_trigger_that_forces_itself_fires_once_per_tick() {
    let r = rules(
        &[0],
        vec![trig(
            Lifetime::Persistent,
            &[Event::Always],
            &[],
            &[add(0, 1), Action::ForceTrigger(0)],
        )],
    );
    assert_eq!(fires(r, 0, 5), vec![0, 1, 2, 3, 4]);
}

// ---- Message and CameraTo -----------------------------------------------------------------------

#[test]
fn message_and_camera_are_notes_of_the_tick_and_nothing_else() {
    let mut w = arena(vec![
        at(
            30,
            &[
                Action::Message(7),
                Action::CameraTo {
                    zone: 0,
                    player: P1,
                },
                Action::ForceTrigger(1),
            ],
        ),
        trig(
            Lifetime::Once,
            &[Event::Time(5000)],
            &[],
            &[Action::Message(2)],
        ),
    ]);
    run_to(&mut w, 30);
    assert!(w.trigger_notes().is_empty());
    w.step();
    assert_eq!(
        w.trigger_notes(),
        &[
            TriggerNote::Message {
                tick: Tick(30),
                text: 7
            },
            TriggerNote::Camera {
                tick: Tick(30),
                zone: 0,
                player: P1
            },
            TriggerNote::Message {
                tick: Tick(30),
                text: 2
            },
        ]
    );
    w.step();
    assert!(w.trigger_notes().is_empty(), "notes last one step");
}

// ---- RevealZone ---------------------------------------------------------------------------------

/// Zone 0 is shroud for player 0 until the `RevealZone` of tick 10, then fog for good; player 1
/// gets nothing. Zone 1 reaches past the map: its cells inside are revealed, nothing panics. The
/// vision stays consistent (`vision_audit_current`).
#[test]
fn reveal_zone_lifts_the_shroud_for_the_player_for_good() {
    let mut w = arena(vec![at(
        10,
        &[
            Action::RevealZone {
                zone: 0,
                player: P0,
            },
            Action::RevealZone {
                zone: 1,
                player: P0,
            },
        ],
    )]);
    run_to(&mut w, 10);
    let c = Cell::new(31, 32);
    assert_eq!(w.visibility(P0, c), Visibility::Shroud);
    w.step();
    for (x, y) in [(30, 30), (33, 33), (31, 32), (39, 3), (38, 0)] {
        assert_eq!(
            w.visibility(P0, Cell::new(x, y)),
            Visibility::Fog,
            "{x},{y}"
        );
    }
    assert_eq!(w.visibility(P0, Cell::new(34, 34)), Visibility::Shroud);
    assert_eq!(w.visibility(P1, c), Visibility::Shroud);
    w.vision_audit_current().unwrap();
    run_to(&mut w, 40);
    assert_eq!(w.visibility(P0, c), Visibility::Fog);
}

/// A player that has never had an object gets a picture made by the reveal, and the world saves and
/// restores (the version is one, as the pass that makes a player gives it).
#[test]
fn reveal_for_a_player_without_objects_saves() {
    let mut w = arena(vec![at(
        4,
        &[Action::RevealZone {
            zone: 0,
            player: PlayerId(2),
        }],
    )]);
    run_to(&mut w, 5);
    assert_eq!(
        w.visibility(PlayerId(2), Cell::new(30, 30)),
        Visibility::Fog
    );
    let back = World::restore(
        fresh(vec![at(
            4,
            &[Action::RevealZone {
                zone: 0,
                player: PlayerId(2),
            }],
        )]),
        &w.save().unwrap(),
    )
    .unwrap();
    assert_eq!(back.checksum(), w.checksum());
}

// ---- save and replay ----------------------------------------------------------------------------

/// Every new action in one mission; a save after every tick restores onto a fresh world and runs
/// on to the same checksums and notes as the uninterrupted run.
#[test]
fn a_mission_with_every_new_action_resumes_from_every_tick() {
    let triggers = || {
        vec![
            at(
                6,
                &[
                    Action::Message(0),
                    Action::RevealZone {
                        zone: 0,
                        player: P0,
                    },
                    Action::ForceTrigger(1),
                ],
            ),
            trig(
                Lifetime::Once,
                &[Event::Time(9000)],
                &[],
                &[
                    Action::Destroy(0),
                    Action::CameraTo {
                        zone: 1,
                        player: P0,
                    },
                ],
            ),
            trig(
                Lifetime::Once,
                &[Event::Destroyed(0)],
                &[],
                &[add(0, 1), Action::Message(1)],
            ),
        ]
    };
    let mut full = arena(triggers());
    let mut sums = Vec::new();
    let mut notes = Vec::new();
    for _ in 0..12 {
        full.step();
        sums.push(full.checksum());
        notes.push(full.trigger_notes().to_vec());
    }
    assert_eq!(full.trigger_variables(), &[1, 0]);
    assert_eq!(full.trigger_fired(2), Some(1));
    for cut in 0..12 {
        let mut w = arena(triggers());
        for _ in 0..cut {
            w.step();
        }
        let mut back = World::restore(fresh(triggers()), &w.save().unwrap()).unwrap();
        for k in cut..12 {
            back.step();
            assert_eq!(back.checksum(), sums[k], "cut {cut} tick {k}");
            assert_eq!(
                back.trigger_notes(),
                notes[k].as_slice(),
                "cut {cut} tick {k}"
            );
        }
    }
}
