//! WP10.2a: the trigger core. Each event, condition and action alone with the literal tick it
//! fires at; the firing rule (edge, latch, re-arm, `Time` from `since`) as a table; file order in a
//! tick; the place of the stage in the step; the checksum section `t`; the save gate.

use super::*;
use crate::buildings::{BuildingFunction, BuildingStats, BuildingTable};
use crate::command::Command;
use crate::harvest::tests::RULES as HARVEST;
use crate::ids::{EntityId, Kind, per_tick};
use crate::money::MoneyRules;
use crate::power::PowerRules;
use crate::save::SaveError;
use crate::save::outcome_tests::{self as ot, HQ};
use crate::terrain::Cell;
use crate::units::{Footprint, UnitStats, UnitTable};
use crate::world::WorldConfig;
use sf_math::{Fx, Vec2};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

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

fn rules(variables: &[i32], triggers: Vec<Trigger>) -> TriggerRules {
    TriggerRules::new(variables.to_vec(), triggers).unwrap()
}

fn add(variable: u16, amount: i32) -> Action {
    Action::AddVariable { variable, amount }
}

/// A world without match rules: the stage runs from the first tick (0).
fn plain(r: TriggerRules) -> World {
    World::new(WorldConfig::new(7).with_map_size(40, 40))
        .unwrap()
        .with_triggers(r)
        .unwrap()
}

const HARV: Kind = Kind(1);
const HUT: Kind = Kind(2);
const DEPOT: Kind = Kind(3);

/// Money (player 0 starts with `credits`) and power (a hut uses 30, nothing makes any); no match.
fn economy(credits: u64, r: TriggerRules) -> World {
    let structure = |kind| UnitStats {
        kind,
        hp: 100,
        movement_class: None,
        speed_per_tick: Fx::ZERO,
        turn_per_tick: 0,
        size: Fx::ZERO,
        footprint: Some(Footprint {
            width: 1,
            height: 1,
        }),
        weapon_range: Fx::ZERO,
        turret_per_tick: 0,
    };
    let units = UnitTable::new(vec![
        UnitStats {
            kind: HARV,
            hp: 100,
            movement_class: Some(0),
            speed_per_tick: per_tick(Fx::from_int(2)),
            turn_per_tick: 255,
            size: Fx::from_ratio(4, 10),
            footprint: None,
            weapon_range: Fx::ZERO,
            turret_per_tick: 0,
        },
        structure(HUT),
        structure(DEPOT),
    ])
    .unwrap();
    let b = |kind, power| BuildingStats {
        kind,
        footprint: Footprint {
            width: 1,
            height: 1,
        },
        function: BuildingFunction::None,
        exit_side: None,
        build_ticks: 0,
        cost: None,
        power,
        factions: 1,
        requires: Vec::new(),
        build_radius: 0,
    };
    World::new(WorldConfig::new(7).with_map_size(40, 40))
        .unwrap()
        .with_units(units)
        .unwrap()
        .with_buildings(BuildingTable::new(vec![b(HUT, -30), b(DEPOT, 0)]).unwrap())
        .unwrap()
        .with_player_factions(&[(P0, 1), (P1, 1)])
        .unwrap()
        .with_harvest(HARVEST, &[HARV])
        .unwrap()
        .with_storage(&[(DEPOT, 5000)])
        .unwrap()
        .with_money(MoneyRules { credits_per_ore: 1 }, &[(P0, credits)])
        .unwrap()
        .with_power(PowerRules {
            shortage_floor_permille: 250,
            defence_cutoff_permille: 1000,
        })
        .unwrap()
        .with_triggers(r)
        .unwrap()
}

fn give(w: &mut World, player: PlayerId, n: u64) {
    w.harvest
        .as_deref_mut()
        .unwrap()
        .set_money(1, &[(player, n)]);
}

fn state(w: &World, i: usize) -> TriggerState {
    w.triggers.as_ref().unwrap().state[i]
}

/// Steps `ticks` times, calling `before(w, tick)` before each step; the ticks at which trigger
/// `index` fired.
fn firings(
    w: &mut World,
    index: usize,
    ticks: u64,
    mut before: impl FnMut(&mut World, u64),
) -> Vec<u64> {
    let mut out = Vec::new();
    for _ in 0..ticks {
        let t = w.tick().0;
        before(w, t);
        let was = w.trigger_fired(index).unwrap();
        w.step();
        if w.trigger_fired(index).unwrap() != was {
            out.push(t);
        }
    }
    out
}

fn fires(r: TriggerRules, index: usize, ticks: u64) -> Vec<u64> {
    firings(&mut plain(r), index, ticks, |_, _| {})
}

// ---- the rules ----------------------------------------------------------------------------------

#[test]
fn the_rules_refuse_every_index_and_range_out_of_bounds() {
    let ok = || trig(Lifetime::Once, &[Event::Always], &[], &[]);
    let one = |t: Trigger| TriggerRules::new(vec![0], vec![t]);
    assert_eq!(
        TriggerRules::new(vec![0; MAX_VARIABLES + 1], vec![]),
        Err(TriggerError::TooManyVariables)
    );
    assert!(TriggerRules::new(vec![0; MAX_VARIABLES], vec![]).is_ok());
    assert_eq!(
        TriggerRules::new(vec![0, MAX_VALUE + 1], vec![]),
        Err(TriggerError::StartOutOfRange { variable: 1 })
    );
    assert_eq!(
        TriggerRules::new(vec![-MAX_VALUE - 1], vec![]),
        Err(TriggerError::StartOutOfRange { variable: 0 })
    );
    assert!(TriggerRules::new(vec![MAX_VALUE, -MAX_VALUE], vec![]).is_ok());
    assert_eq!(
        TriggerRules::new(vec![], vec![ok(); MAX_TRIGGERS + 1]),
        Err(TriggerError::TooManyTriggers)
    );
    assert!(TriggerRules::new(vec![], vec![ok(); MAX_TRIGGERS]).is_ok());
    let t = 0;
    assert_eq!(
        one(trig(Lifetime::Once, &[], &[], &[])),
        Err(TriggerError::Events { trigger: t })
    );
    assert_eq!(
        one(trig(
            Lifetime::Once,
            &[Event::Always; MAX_EVENTS + 1],
            &[],
            &[]
        )),
        Err(TriggerError::Events { trigger: t })
    );
    assert!(one(trig(Lifetime::Once, &[Event::Always; MAX_EVENTS], &[], &[])).is_ok());
    let c = Condition::VariableIs {
        variable: 0,
        value: 0,
    };
    assert_eq!(
        one(trig(
            Lifetime::Once,
            &[Event::Always],
            &[c; MAX_CONDITIONS + 1],
            &[]
        )),
        Err(TriggerError::TooManyConditions { trigger: t })
    );
    assert!(
        one(trig(
            Lifetime::Once,
            &[Event::Always],
            &[c; MAX_CONDITIONS],
            &[]
        ))
        .is_ok()
    );
    assert_eq!(
        one(trig(
            Lifetime::Once,
            &[Event::Always],
            &[],
            &[add(0, 1); MAX_ACTIONS + 1]
        )),
        Err(TriggerError::TooManyActions { trigger: t })
    );
    assert!(
        one(trig(
            Lifetime::Once,
            &[Event::Always],
            &[],
            &[add(0, 1); MAX_ACTIONS]
        ))
        .is_ok()
    );
    // A variable index one past the end, in every condition and action that names one; the second
    // trigger, so the index is reported.
    let bad_conditions = [
        Condition::VariableIs {
            variable: 1,
            value: 0,
        },
        Condition::VariableAtLeast {
            variable: 1,
            value: 0,
        },
        Condition::VariableAtMost {
            variable: 1,
            value: 0,
        },
    ];
    for c in bad_conditions {
        assert_eq!(
            TriggerRules::new(
                vec![0],
                vec![ok(), trig(Lifetime::Once, &[Event::Always], &[c], &[])]
            ),
            Err(TriggerError::UnknownVariable { trigger: 1 }),
            "{c:?}"
        );
    }
    for a in [
        Action::SetVariable {
            variable: 1,
            value: 0,
        },
        add(1, 0),
    ] {
        assert_eq!(
            TriggerRules::new(
                vec![0],
                vec![ok(), trig(Lifetime::Once, &[Event::Always], &[], &[a])]
            ),
            Err(TriggerError::UnknownVariable { trigger: 1 }),
            "{a:?}"
        );
    }
    // Values one past the bound, both ways.
    for v in [MAX_VALUE + 1, -MAX_VALUE - 1] {
        for c in [
            Condition::VariableIs {
                variable: 0,
                value: v,
            },
            Condition::VariableAtLeast {
                variable: 0,
                value: v,
            },
            Condition::VariableAtMost {
                variable: 0,
                value: v,
            },
        ] {
            assert_eq!(
                one(trig(Lifetime::Once, &[Event::Always], &[c], &[])),
                Err(TriggerError::ValueOutOfRange { trigger: 0 })
            );
        }
        for a in [
            Action::SetVariable {
                variable: 0,
                value: v,
            },
            add(0, v),
        ] {
            assert_eq!(
                one(trig(Lifetime::Once, &[Event::Always], &[], &[a])),
                Err(TriggerError::ValueOutOfRange { trigger: 0 })
            );
        }
    }
    // A world without variables: any variable index is unknown.
    assert_eq!(
        TriggerRules::new(
            vec![],
            vec![trig(Lifetime::Once, &[Event::Always], &[], &[add(0, 1)])]
        ),
        Err(TriggerError::UnknownVariable { trigger: 0 })
    );
}

#[test]
fn with_triggers_is_given_once_before_the_start_and_after_the_match_rules() {
    let r = || rules(&[], vec![]);
    assert!(plain(r()).with_triggers(r()).is_err(), "twice is refused");
    let mut w = World::new(WorldConfig::new(7).with_map_size(40, 40)).unwrap();
    w.step();
    assert_eq!(w.with_triggers(r()).err(), Some(ConfigError::Triggers));
    let w = ot::fresh_for(None, ot::RULES)
        .with_destruction(crate::destruction::DestructionConfig::DEFAULT)
        .unwrap()
        .with_triggers(r())
        .unwrap();
    assert_eq!(
        w.with_match(crate::outcome::MatchRules::new(&[P0, P1]).unwrap())
            .err(),
        Some(ConfigError::Match),
        "match rules after the triggers are refused"
    );
    let w = ot::fresh_for(Some(&[P0, P1]), ot::RULES).with_triggers(r());
    assert!(w.is_ok());
}

// ---- events -------------------------------------------------------------------------------------

#[test]
fn always_fires_at_tick_zero_once_and_every_tick_persistent() {
    let once = rules(
        &[0],
        vec![trig(Lifetime::Once, &[Event::Always], &[], &[add(0, 1)])],
    );
    let mut w = plain(once);
    assert_eq!(firings(&mut w, 0, 5, |_, _| {}), vec![0]);
    assert_eq!(w.trigger_variables(), &[1]);
    let s = state(&w, 0);
    assert!(s.done && !s.pending && s.fired == 1 && s.since == Tick(0));
    let persistent = rules(
        &[0],
        vec![trig(
            Lifetime::Persistent,
            &[Event::Always],
            &[],
            &[add(0, 1)],
        )],
    );
    let mut w = plain(persistent);
    assert_eq!(firings(&mut w, 0, 5, |_, _| {}), vec![0, 1, 2, 3, 4]);
    assert_eq!(w.trigger_variables(), &[5]);
    assert_eq!(state(&w, 0).since, Tick(4));
    assert!(!state(&w, 0).done);
}

#[test]
fn time_fires_at_the_tick_it_is_reached_and_restarts_from_since() {
    let t = |life, n| rules(&[], vec![trig(life, &[Event::Time(n)], &[], &[])]);
    // `>=`: Time(5) at tick 5, not at 6 or later
    assert_eq!(fires(t(Lifetime::Once, 5), 0, 20), vec![5]);
    // Persistent: counted again from the tick it fired.
    assert_eq!(fires(t(Lifetime::Persistent, 4), 0, 13), vec![4, 8, 12]);
    // Time(0) is true from the first evaluation and never goes false: one edge, one firing.
    assert_eq!(fires(t(Lifetime::Persistent, 0), 0, 5), vec![0]);
}

#[test]
fn money_at_least_fires_at_the_threshold_inclusive() {
    let ev = |credits| {
        rules(
            &[],
            vec![trig(
                Lifetime::Once,
                &[Event::MoneyAtLeast {
                    player: P0,
                    credits,
                }],
                &[],
                &[],
            )],
        )
    };
    let mut w = economy(1000, ev(1000));
    assert_eq!(firings(&mut w, 0, 5, |_, _| {}), vec![0]);
    // One credit short until tick 7, when one more arrives.
    let mut w = economy(1000, ev(1001));
    let got = firings(&mut w, 0, 12, |w, t| {
        if t == 7 {
            give(w, P0, 1);
        }
    });
    assert_eq!(got, vec![7]);
    // Another player's money does not count.
    let mut w = economy(
        1000,
        rules(
            &[],
            vec![trig(
                Lifetime::Once,
                &[Event::MoneyAtLeast {
                    player: P1,
                    credits: 1,
                }],
                &[],
                &[],
            )],
        ),
    );
    assert_eq!(firings(&mut w, 0, 5, |_, _| {}), Vec::<u64>::new());
}

#[test]
fn power_shortage_fires_one_tick_after_the_consumer_arrives() {
    let r = rules(
        &[],
        vec![trig(
            Lifetime::Persistent,
            &[Event::PowerShortage(P0)],
            &[],
            &[],
        )],
    );
    let mut w = economy(0, r);
    let hut = |w: &mut World, t: u64| {
        w.schedule(
            Tick(t),
            P0,
            Command::PlaceStructure {
                kind: HUT,
                cell: Cell::new(10, 10),
                owner: P0,
            },
        )
        .unwrap();
    };
    hut(&mut w, 2);
    w.schedule(
        Tick(6),
        P0,
        Command::Despawn {
            id: EntityId::new(0, 0),
        },
    )
    .unwrap();
    hut(&mut w, 9);
    // Power is recounted at the start of a step, before the commands: the hut placed in tick 2
    // counts from tick 3, its removal in tick 6 from tick 7 on.
    assert_eq!(firings(&mut w, 0, 15, |_, _| {}), vec![3, 10]);
}

// ---- conditions ---------------------------------------------------------------------------------

#[test]
fn each_condition_holds_at_its_bound_and_not_past_it() {
    let at = |c: Condition, start: i32| {
        fires(
            rules(
                &[start],
                vec![trig(Lifetime::Once, &[Event::Always], &[c], &[])],
            ),
            0,
            3,
        )
    };
    let is = |value| Condition::VariableIs { variable: 0, value };
    let least = |value| Condition::VariableAtLeast { variable: 0, value };
    let most = |value| Condition::VariableAtMost { variable: 0, value };
    let none: Vec<u64> = Vec::new();
    assert_eq!(at(is(5), 5), vec![0]);
    assert_eq!(at(is(5), 4), none);
    assert_eq!(at(is(5), 6), none);
    assert_eq!(at(least(5), 5), vec![0]);
    assert_eq!(at(least(5), 6), vec![0]);
    assert_eq!(at(least(5), 4), none);
    assert_eq!(at(most(-5), -5), vec![0]);
    assert_eq!(at(most(-5), -6), vec![0]);
    assert_eq!(at(most(-5), -4), none);
    let money = |credits| {
        let c = Condition::MoneyAtLeast {
            player: P0,
            credits,
        };
        let mut w = economy(
            1000,
            rules(&[], vec![trig(Lifetime::Once, &[Event::Always], &[c], &[])]),
        );
        firings(&mut w, 0, 3, |_, _| {})
    };
    assert_eq!(money(1000), vec![0]);
    assert_eq!(money(1001), none);
}

// ---- actions ------------------------------------------------------------------------------------

#[test]
fn set_and_add_run_in_order_and_add_clamps() {
    let set = |value| Action::SetVariable { variable: 0, value };
    let mut w = plain(rules(
        &[7, 0],
        vec![trig(
            Lifetime::Once,
            &[Event::Always],
            &[],
            &[add(0, 3), set(-2), add(0, 5), add(1, -4)],
        )],
    ));
    w.step();
    assert_eq!(w.trigger_variables(), &[3, -4]);
    // The clamp, both ways, and staying at the bound when pushed again.
    let mut w = plain(rules(
        &[MAX_VALUE - 2, -MAX_VALUE + 2, 0],
        vec![trig(
            Lifetime::Persistent,
            &[Event::Always],
            &[],
            &[
                add(0, MAX_VALUE),
                add(1, -MAX_VALUE),
                add(2, MAX_VALUE),
                add(2, MAX_VALUE),
            ],
        )],
    ));
    w.step();
    assert_eq!(w.trigger_variables(), &[MAX_VALUE, -MAX_VALUE, MAX_VALUE]);
    w.step();
    assert_eq!(w.trigger_variables(), &[MAX_VALUE, -MAX_VALUE, MAX_VALUE]);
    let mut w = plain(rules(
        &[MAX_VALUE - 2],
        vec![trig(
            Lifetime::Persistent,
            &[Event::Always],
            &[],
            &[add(0, 1)],
        )],
    ));
    for _ in 0..5 {
        w.step();
    }
    assert_eq!(w.trigger_variables(), &[MAX_VALUE]);
}

// ---- the firing rule ----------------------------------------------------------------------------

/// One row: before each tick, the credits of player 0 (the event `MoneyAtLeast(0, 1000)`) and
/// variable 0 (the condition `VariableIs(0, 1)`); then whether the trigger fired.
#[test]
fn the_firing_rule_as_a_table() {
    struct Row {
        credits: u64,
        var: i32,
        fired: bool,
        why: &'static str,
    }
    let row = |credits, var, fired, why| Row {
        credits,
        var,
        fired,
        why,
    };
    let table = [
        row(999, 1, false, "level false"),
        row(1000, 1, true, "edge, condition holds: fires"),
        row(1000, 1, false, "level stays true: no edge, no firing"),
        row(999, 1, false, "level drops"),
        row(1000, 0, false, "edge, condition false: pending"),
        row(1000, 0, false, "still pending, condition still false"),
        row(1000, 1, true, "latched: fires when the condition holds"),
        row(1000, 1, false, "fired: needs a new edge"),
        row(999, 0, false, "level drops"),
        row(1000, 1, true, "re-armed: a new edge fires again"),
    ];
    let r = rules(
        &[0, 0],
        vec![trig(
            Lifetime::Persistent,
            &[Event::MoneyAtLeast {
                player: P0,
                credits: 1000,
            }],
            &[Condition::VariableIs {
                variable: 0,
                value: 1,
            }],
            &[add(1, 1)],
        )],
    );
    let mut w = economy(999, r);
    for (t, row) in table.iter().enumerate() {
        let have = w.credits(P0);
        if row.credits > have {
            give(&mut w, P0, row.credits - have);
        } else {
            assert!(w.pay(P0, have - row.credits));
        }
        w.triggers.as_mut().unwrap().variables[0] = row.var;
        let was = w.trigger_fired(0).unwrap();
        w.step();
        assert_eq!(
            w.trigger_fired(0).unwrap() != was,
            row.fired,
            "tick {t}: {}",
            row.why
        );
    }
    assert_eq!(w.trigger_fired(0), Some(3));
    let s = state(&w, 0);
    assert_eq!(
        (s.since, s.pending, s.levels, s.done),
        (Tick(9), false, 1, false)
    );
}

/// A `Once` trigger whose two events both happen: fires once.
#[test]
fn a_once_trigger_fires_once_whatever_happens_after() {
    let r = rules(
        &[0],
        vec![trig(
            Lifetime::Once,
            &[Event::Time(2), Event::Time(4), Event::Always],
            &[],
            &[add(0, 1)],
        )],
    );
    assert_eq!(fires(r.clone(), 0, 10), vec![0]);
    let mut w = plain(r);
    for _ in 0..10 {
        w.step();
    }
    assert_eq!(w.trigger_variables(), &[1]);
    // A done trigger is no longer evaluated: its levels stay as they were at its firing.
    assert_eq!(state(&w, 0).levels, 0b100);
}

// ---- order --------------------------------------------------------------------------------------

#[test]
fn a_later_trigger_sees_a_write_in_the_same_tick_an_earlier_one_in_the_next() {
    let when = |value| Condition::VariableIs { variable: 0, value };
    let r = rules(
        &[0, 0, 0],
        vec![
            trig(Lifetime::Once, &[Event::Always], &[when(1)], &[add(1, 1)]),
            trig(
                Lifetime::Once,
                &[Event::Always],
                &[],
                &[Action::SetVariable {
                    variable: 0,
                    value: 1,
                }],
            ),
            trig(Lifetime::Once, &[Event::Always], &[when(1)], &[add(2, 1)]),
        ],
    );
    let mut w = plain(r.clone());
    let mut seen = Vec::new();
    for _ in 0..3 {
        let t = w.tick().0;
        let before: Vec<u32> = (0..3).map(|i| w.trigger_fired(i).unwrap()).collect();
        w.step();
        for (i, b) in before.iter().enumerate() {
            if w.trigger_fired(i).unwrap() != *b {
                seen.push((i, t));
            }
        }
    }
    assert_eq!(seen, vec![(1, 0), (2, 0), (0, 1)]);
}

/// Two players; player 0's construction centre at tick 0, player 1's at tick 3 (the match begins
/// at tick 3); player 1 sells its own at tick 20 (defeated, player 0 wins at tick 20).
fn match_world(r: TriggerRules) -> World {
    let mut w = ot::fresh_for(Some(&[P0, P1]), ot::RULES)
        .with_triggers(r)
        .unwrap();
    ot::place(&mut w, 0, HQ, P0, 4, 30);
    ot::place(&mut w, 3, HQ, P1, 20, 30);
    w.schedule(
        Tick(20),
        P1,
        Command::Sell {
            structure: EntityId::new(1, 0),
        },
    )
    .unwrap();
    w
}

#[test]
fn the_stage_runs_after_the_match_began_until_and_including_the_tick_of_the_result() {
    let r = rules(
        &[0],
        vec![trig(
            Lifetime::Persistent,
            &[Event::Always],
            &[],
            &[add(0, 1)],
        )],
    );
    let mut w = match_world(r);
    let got = firings(&mut w, 0, 40, |_, _| {});
    // Begun in the outcome check of tick 3, after the stage: the stage first runs in tick 4; the
    // result of tick 20 is decided after the stage of tick 20: it runs then, not in tick 21 too.
    assert!(w.match_begun());
    assert_eq!(w.match_result().map(|r| r.tick), Some(Tick(20)));
    assert_eq!(got, (4..=20).collect::<Vec<u64>>());
    assert_eq!(w.trigger_variables(), &[17]);
    let probe: Vec<u64> = w
        .triggers
        .as_ref()
        .unwrap()
        .probe
        .iter()
        .map(|p| p.0.0)
        .collect();
    assert_eq!(probe, (4..=20).collect::<Vec<u64>>());
}

#[test]
fn the_stage_runs_after_the_dead_are_removed() {
    let r = rules(
        &[],
        vec![trig(Lifetime::Persistent, &[Event::Always], &[], &[])],
    );
    let mut w = match_world(r);
    ot::send(
        &mut w,
        5,
        Command::SpawnUnit {
            kind: ot::RIFLEMAN,
            pos: Vec2::new(Fx::from_int(30), Fx::from_int(4)),
            owner: P0,
        },
    );
    for _ in 0..8 {
        w.step();
    }
    // The rifleman (slot 2) at zero hit points: removed by `reap` in tick 8 (slot 2).
    w.entities.hp[2] = 0;
    w.step();
    w.step();
    let probe = &w.triggers.as_ref().unwrap().probe;
    // Ticks 4..=9: two centres, the rifleman from tick 5; in tick 8 the stage already sees it gone.
    assert_eq!(
        probe.as_slice(),
        &[
            (Tick(4), 2),
            (Tick(5), 3),
            (Tick(6), 3),
            (Tick(7), 3),
            (Tick(8), 2),
            (Tick(9), 2)
        ]
    );
}

// ---- checksum and save --------------------------------------------------------------------------

/// The pins of two worlds without triggers. The same values come out of the code of origin/main
/// at WP10.1b, PR 187 (run there before this WP's changes): a world without trigger rules hashes as before.
#[test]
fn worlds_without_triggers_hash_as_before() {
    let mut bare = World::new(WorldConfig::new(7).with_map_size(40, 40)).unwrap();
    for _ in 0..50 {
        bare.step();
    }
    assert_eq!(bare.checksum(), 0xcfa7_393f_9997_d8ae);
    let mut m = ot::fresh_for(Some(&[P0, P1]), ot::RULES);
    ot::place(&mut m, 0, HQ, P0, 4, 30);
    ot::place(&mut m, 3, HQ, P1, 20, 30);
    m.schedule(
        Tick(20),
        P1,
        Command::Sell {
            structure: EntityId::new(1, 0),
        },
    )
    .unwrap();
    for _ in 0..50 {
        m.step();
    }
    assert_eq!(m.checksum(), 0xa8b6_a0bd_38b5_661e);
}

fn pinned_rules() -> TriggerRules {
    rules(
        &[3, -1],
        vec![
            trig(
                Lifetime::Persistent,
                &[Event::Time(4)],
                &[Condition::VariableAtMost {
                    variable: 1,
                    value: 0,
                }],
                &[add(0, 2)],
            ),
            trig(
                Lifetime::Once,
                &[Event::Always],
                &[Condition::VariableAtLeast {
                    variable: 0,
                    value: 7,
                }],
                &[Action::SetVariable {
                    variable: 1,
                    value: 9,
                }],
            ),
        ],
    )
}

#[test]
fn a_world_with_triggers_has_a_pinned_checksum() {
    let mut w = plain(pinned_rules());
    for _ in 0..20 {
        w.step();
    }
    // Trigger 0 fires at 4 and 8 (3 -> 5 -> 7); trigger 1 then at 8 (7 >= 7) and sets variable 1
    // to 9, so trigger 0 is pending from tick 12 and never fires again.
    assert_eq!(w.trigger_variables(), &[7, 9]);
    assert_eq!(w.trigger_fired(0), Some(2));
    assert_eq!(w.trigger_fired(1), Some(1));
    assert!(state(&w, 0).pending);
    assert_eq!(w.checksum(), 0xa294_6947_0526_d1f2);
}

#[test]
fn every_state_field_and_the_rules_are_in_the_checksum() {
    let mut w = plain(pinned_rules());
    for _ in 0..3 {
        w.step();
    }
    let base = w.checksum();
    let changed = |f: &dyn Fn(&mut Triggers)| {
        let mut v = w.clone();
        f(v.triggers.as_mut().unwrap());
        v.checksum()
    };
    type Case<'a> = (&'a str, &'a dyn Fn(&mut Triggers));
    let cases: [Case; 7] = [
        ("variables", &|t| t.variables[1] += 1),
        ("done", &|t| t.state[1].done = !t.state[1].done),
        ("pending", &|t| t.state[0].pending = !t.state[0].pending),
        ("levels", &|t| t.state[0].levels ^= 1),
        ("since", &|t| t.state[0].since = Tick(1)),
        ("fired", &|t| t.state[0].fired += 1),
        ("rules", &|t| t.rules.variables[0] += 1),
    ];
    let mut seen = vec![base];
    for (name, f) in cases {
        let c = changed(f);
        assert!(!seen.contains(&c), "{name} is not in the checksum");
        seen.push(c);
    }
    // done and pending share a byte: both at once differs from each alone.
    let both = changed(&|t| {
        t.state[0].done = true;
        t.state[0].pending = !t.state[0].pending;
    });
    assert!(!seen.contains(&both));
}

#[test]
fn a_world_with_triggers_is_not_saved_yet() {
    let mut w = plain(rules(&[], vec![]));
    assert_eq!(w.save(), Err(SaveError::Unsupported("triggers")));
    w.step();
    assert_eq!(w.save(), Err(SaveError::Unsupported("triggers")));
    let w = World::new(WorldConfig::new(7).with_map_size(40, 40)).unwrap();
    assert!(w.save().is_ok());
}
