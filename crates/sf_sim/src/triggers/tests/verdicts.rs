//! WP10.2d: the trigger actions `Win` and `Lose` into the outcome. The consequences of
//! `docs/rules/triggers.md` ("Verdicts"), each in the default path of the outcome and in the goals
//! path; the checks of `World::with_triggers`; the bytes of the two actions in the rules hash, the
//! pinned digest of a world with a `Win` trigger and the resume from a save.

use super::*;
use crate::outcome::{Goal, Goals, MatchResult, MatchRules, Ruling, Verdict};
use crate::save::tests::settled;
use sf_math::hash::Fnv1a64;

const P2: PlayerId = PlayerId(2);

/// A trigger that fires once at tick `t` (`Time(t)`, the match has begun at tick 0).
fn at(t: u32, actions: &[Action]) -> Trigger {
    trig(Lifetime::Once, &[Event::Time(t)], &[], actions)
}

/// The goals of the second path: not the default (a victory goal that always holds), so `decide_goals`
/// runs; the defeat and the win by being the last are as in the default.
fn other_goals() -> Goals {
    Goals::new(
        &[Goal::NoStanding(BuildingFunction::Anchor)],
        &[Goal::LastInMatch, Goal::NoStanding(BuildingFunction::Radar)],
    )
    .unwrap()
}

fn match_rules(players: &[PlayerId], goals: bool) -> MatchRules {
    let mut m = MatchRules::new(players).unwrap();
    if goals {
        for &p in players {
            m = m.with_goals(p, other_goals()).unwrap();
        }
    }
    assert_eq!(m.default_goals(), !goals);
    m
}

/// A match of `players`, each with a construction centre from tick 0 (slot `k` for the `k`-th); with
/// `goals` every player has [`other_goals`], so the outcome takes the goals path.
fn vworld(players: &[PlayerId], goals: bool, triggers: Vec<Trigger>) -> World {
    let mut w = ot::fresh_with_rules(match_rules(players, goals))
        .with_triggers(rules(&[], triggers))
        .unwrap();
    for (k, &p) in players.iter().enumerate() {
        ot::place(&mut w, 0, HQ, p, 4 + 8 * k as u32, 30);
    }
    w
}

fn sell(w: &mut World, tick: u64, player: PlayerId, slot: u32) {
    w.schedule(
        Tick(tick),
        player,
        Command::Sell {
            structure: EntityId::new(slot, 0),
        },
    )
    .unwrap();
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
        // The verdicts never outlive the step that made them.
        assert!(w.outcome.as_deref().unwrap().rulings.is_empty());
    }
}

fn result(w: &World) -> Option<(u64, Verdict)> {
    w.match_result().map(|r| (r.tick.0, r.verdict))
}

fn defeats(w: &World) -> Vec<(u8, u64)> {
    w.defeats().iter().map(|d| (d.0.0, d.1.0)).collect()
}

/// `Win(p)`: every other player is defeated in that tick, `p` wins in that tick, with its centre
/// standing and nobody having attacked.
#[test]
fn win_defeats_every_other_player_and_wins() {
    for goals in [false, true] {
        let mut w = vworld(&[P0, P1, P2], goals, vec![at(10, &[Action::Win(P1)])]);
        run(&mut w, 10);
        assert_eq!(result(&w), None, "goals {goals}");
        assert!(w.defeats().is_empty());
        run(&mut w, 1);
        assert_eq!(result(&w), Some((10, Verdict::Won(P1))), "goals {goals}");
        assert_eq!(defeats(&w), vec![(0, 10), (2, 10)], "goals {goals}");
        // Every other player of the match is defeated, the winner is not, and its centre stands.
        for p in [P0, P2] {
            assert_eq!(w.defeat_tick(p), Some(Tick(10)));
        }
        assert_eq!(w.defeat_tick(P1), None);
        assert!(w.stands(EntityId::new(0, 0)) && w.stands(EntityId::new(1, 0)));
        assert_eq!(w.trigger_fired(0), Some(1));
    }
}

/// `Lose(p)`: `p` is defeated in that tick; with two players the other one wins.
#[test]
fn lose_defeats_the_player_in_that_tick() {
    for goals in [false, true] {
        let mut w = vworld(&[P0, P1], goals, vec![at(10, &[Action::Lose(P0)])]);
        run(&mut w, 12);
        assert_eq!(result(&w), Some((10, Verdict::Won(P1))), "goals {goals}");
        assert_eq!(defeats(&w), vec![(0, 10)]);
        // With three players one defeat does not decide the match.
        let mut w = vworld(&[P0, P1, P2], goals, vec![at(10, &[Action::Lose(P1)])]);
        run(&mut w, 12);
        assert_eq!(result(&w), None, "goals {goals}");
        assert_eq!(defeats(&w), vec![(1, 10)]);
    }
}

/// Two `Win`s for different players in one tick: each defeats the other, nobody is left, a draw.
#[test]
fn two_wins_for_different_players_in_one_tick_are_a_draw() {
    for goals in [false, true] {
        for players in [&[P0, P1][..], &[P0, P1, P2][..]] {
            let mut w = vworld(
                players,
                goals,
                vec![at(10, &[Action::Win(P0)]), at(10, &[Action::Win(P1)])],
            );
            run(&mut w, 12);
            assert_eq!(result(&w), Some((10, Verdict::Draw)), "goals {goals}");
            let all: Vec<(u8, u64)> = players.iter().map(|p| (p.0, 10)).collect();
            assert_eq!(defeats(&w), all);
        }
        // The same player twice is no conflict.
        let mut w = vworld(
            &[P0, P1],
            goals,
            vec![at(10, &[Action::Win(P0)]), at(10, &[Action::Win(P0)])],
        );
        run(&mut w, 12);
        assert_eq!(result(&w), Some((10, Verdict::Won(P0))));
    }
}

/// A trigger `Lose` and a goal defeat of the other player in the same tick are decided together: a
/// draw. The stage runs before the check of the tick; with the stage after it the match would be
/// won by player 0 in tick 10 and the `Lose` come too late.
#[test]
fn a_lose_and_a_goal_defeat_in_one_tick_are_a_draw() {
    for goals in [false, true] {
        // Without the trigger player 1's sale hands player 0 the win.
        let mut base = vworld(&[P0, P1], goals, vec![]);
        sell(&mut base, 10, P1, 1);
        run(&mut base, 12);
        assert_eq!(result(&base), Some((10, Verdict::Won(P0))), "goals {goals}");
        // With it nobody is left.
        let mut w = vworld(&[P0, P1], goals, vec![at(10, &[Action::Lose(P0)])]);
        sell(&mut w, 10, P1, 1);
        run(&mut w, 12);
        assert_eq!(result(&w), Some((10, Verdict::Draw)), "goals {goals}");
        assert_eq!(defeats(&w), vec![(0, 10), (1, 10)]);
        // And a `Win` against the goal defeat of its own player: the sale defeats the player the
        // trigger wants to win, nobody is left.
        let mut w = vworld(&[P0, P1], goals, vec![at(10, &[Action::Win(P1)])]);
        sell(&mut w, 10, P1, 1);
        run(&mut w, 12);
        assert_eq!(result(&w), Some((10, Verdict::Draw)), "goals {goals}");
    }
}

/// A verdict and a goal check in one tick give one defeat tick per player, not two.
#[test]
fn a_verdict_and_a_goal_defeat_of_one_player_give_one_defeat() {
    for goals in [false, true] {
        let mut w = vworld(
            &[P0, P1, P2],
            goals,
            vec![at(10, &[Action::Lose(P0), Action::Lose(P0)])],
        );
        sell(&mut w, 10, P0, 0);
        run(&mut w, 12);
        assert_eq!(defeats(&w), vec![(0, 10)], "goals {goals}");
        assert_eq!(result(&w), None);
        // `Win` for another player defeats the same player once as well.
        let mut w = vworld(&[P0, P1, P2], goals, vec![at(10, &[Action::Win(P1)])]);
        sell(&mut w, 10, P0, 0);
        run(&mut w, 12);
        assert_eq!(defeats(&w), vec![(0, 10), (2, 10)], "goals {goals}");
        assert_eq!(result(&w), Some((10, Verdict::Won(P1))));
    }
}

/// A verdict for a player that is already defeated does nothing: its defeat tick stays, and a `Win`
/// of a defeated player defeats nobody.
#[test]
fn a_verdict_for_a_defeated_player_does_nothing() {
    for goals in [false, true] {
        for a in [Action::Lose(P2), Action::Win(P2)] {
            let mut w = vworld(&[P0, P1, P2], goals, vec![at(10, &[a])]);
            sell(&mut w, 5, P2, 2);
            run(&mut w, 12);
            assert_eq!(w.trigger_fired(0), Some(1), "the trigger fired");
            assert_eq!(defeats(&w), vec![(2, 5)], "{a:?} goals {goals}");
            assert_eq!(result(&w), None, "{a:?} goals {goals}");
        }
    }
}

/// After the result the stage does not run any more, so a verdict never changes a decided match; and
/// the outcome itself ignores rulings once decided (handed to it directly).
#[test]
fn a_verdict_after_the_result_does_nothing() {
    for goals in [false, true] {
        let mut w = vworld(&[P0, P1], goals, vec![at(10, &[Action::Lose(P0)])]);
        sell(&mut w, 5, P1, 1);
        run(&mut w, 12);
        assert_eq!(result(&w), Some((5, Verdict::Won(P0))));
        assert_eq!(
            w.trigger_fired(0),
            Some(0),
            "the stage stopped at the result"
        );
        assert_eq!(defeats(&w), vec![(1, 5)]);
        // Handed over directly: the check takes them and leaves the result alone.
        let before = w.clone();
        let o = w.outcome.as_deref_mut().unwrap();
        o.rulings.push(Ruling::Lose(P0));
        o.rulings.push(Ruling::Win(P1));
        w.step();
        assert_eq!(result(&w), Some((5, Verdict::Won(P0))));
        assert_eq!(w.defeats(), before.defeats());
        assert!(w.outcome.as_deref().unwrap().rulings.is_empty());
    }
}

/// `Win(p)` and `Lose(p)` for the same player in one tick, in either order and in one or two
/// triggers: `Win` defeats everyone else, `Lose` defeats `p`: nobody is left, a draw.
#[test]
fn win_and_lose_for_the_same_player_in_one_tick_are_a_draw() {
    for goals in [false, true] {
        for a in [
            [Action::Win(P0), Action::Lose(P0)],
            [Action::Lose(P0), Action::Win(P0)],
        ] {
            for triggers in [vec![at(10, &a)], vec![at(10, &a[..1]), at(10, &a[1..])]] {
                let mut w = vworld(&[P0, P1, P2], goals, triggers);
                run(&mut w, 12);
                assert_eq!(result(&w), Some((10, Verdict::Draw)), "{a:?} goals {goals}");
                assert_eq!(defeats(&w), vec![(0, 10), (1, 10), (2, 10)]);
            }
        }
    }
}

/// A verdict trigger whose event happens before the match has begun decides nothing: the stage does
/// not run, so the trigger does not fire (and is not spent) until the tick after the match began.
#[test]
fn a_verdict_trigger_does_not_run_before_the_match_has_begun() {
    for goals in [false, true] {
        let trigger = trig(Lifetime::Once, &[Event::Always], &[], &[Action::Win(P0)]);
        let mut w = ot::fresh_with_rules(match_rules(&[P0, P1], goals))
            .with_triggers(rules(&[], vec![trigger]))
            .unwrap();
        ot::place(&mut w, 0, HQ, P0, 4, 30);
        ot::place(&mut w, 5, HQ, P1, 12, 30);
        // The match begins in the check of tick 5; ticks 0 to 5 have no stage.
        run(&mut w, 6);
        assert!(w.match_begun());
        assert_eq!(w.trigger_fired(0), Some(0), "goals {goals}");
        assert_eq!(result(&w), None);
        run(&mut w, 1);
        assert_eq!(w.trigger_fired(0), Some(1));
        assert_eq!(result(&w), Some((6, Verdict::Won(P0))), "goals {goals}");
        assert_eq!(defeats(&w), vec![(1, 6)]);
    }
}

/// The result of a tick does not depend on the order of its verdicts (they only add to the set of
/// players defeated in that tick): every order of a set of verdicts gives the same result, whether
/// they sit in one trigger or in several.
#[test]
fn the_order_of_the_verdicts_of_a_tick_does_not_change_the_result() {
    let cases: [&[Action]; 5] = [
        &[Action::Win(P0), Action::Lose(P0)],
        &[Action::Win(P0), Action::Win(P1)],
        &[Action::Lose(P1), Action::Win(P0)],
        &[Action::Lose(P0), Action::Lose(P1)],
        &[Action::Lose(P2), Action::Win(P1), Action::Lose(P1)],
    ];
    for goals in [false, true] {
        for case in cases {
            let outcome = |order: Vec<Trigger>| {
                let mut w = vworld(&[P0, P1, P2], goals, order);
                run(&mut w, 12);
                (result(&w), defeats(&w))
            };
            let forward: Vec<Trigger> = case.iter().map(|a| at(10, &[*a])).collect();
            let mut backward = forward.clone();
            backward.reverse();
            let mut reversed_actions = case.to_vec();
            reversed_actions.reverse();
            let want = outcome(forward);
            // One literal: `Win(P0)` then `Win(P1)` defeat each other and player 2: a draw.
            if case == [Action::Win(P0), Action::Win(P1)] {
                assert_eq!(
                    want,
                    (Some((10, Verdict::Draw)), vec![(0, 10), (1, 10), (2, 10)])
                );
            }
            assert_eq!(outcome(backward), want, "{case:?} goals {goals}");
            assert_eq!(outcome(vec![at(10, case)]), want, "{case:?} goals {goals}");
            assert_eq!(
                outcome(vec![at(10, &reversed_actions)]),
                want,
                "{case:?} goals {goals}"
            );
        }
    }
}

/// `Win(p)` is a win even when the victory goals of `p` do not say so: the trigger decides. With an
/// empty victory list (which never decides by itself) the match still ends.
#[test]
fn a_win_counts_whatever_the_victory_goals_of_the_player_say() {
    let no_victory = || {
        let none = Goals::new(&[Goal::NoStanding(BuildingFunction::Anchor)], &[]).unwrap();
        MatchRules::new(&[P0, P1])
            .unwrap()
            .with_goals(P0, none.clone())
            .unwrap()
            .with_goals(P1, none)
            .unwrap()
    };
    let mut w = ot::fresh_with_rules(no_victory())
        .with_triggers(rules(&[], vec![at(10, &[Action::Win(P0)])]))
        .unwrap();
    ot::place(&mut w, 0, HQ, P0, 4, 30);
    ot::place(&mut w, 0, HQ, P1, 12, 30);
    run(&mut w, 12);
    assert_eq!(result(&w), Some((10, Verdict::Won(P0))));
    assert_eq!(defeats(&w), vec![(1, 10)]);
    // A victory goal that does not hold at the tick of the `Win`: player 0 would win by owning no
    // standing construction centre, and it owns one. The trigger wins anyway (decision Tijmen
    // 11-12-2026); the goals never defeat anyone here.
    let unmet = || {
        let g = Goals::new(&[], &[Goal::NoStanding(BuildingFunction::Anchor)]).unwrap();
        MatchRules::new(&[P0, P1])
            .unwrap()
            .with_goals(P0, g.clone())
            .unwrap()
            .with_goals(P1, g)
            .unwrap()
    };
    let mut w = ot::fresh_with_rules(unmet());
    ot::place(&mut w, 0, HQ, P0, 4, 30);
    ot::place(&mut w, 0, HQ, P1, 12, 30);
    run(&mut w, 12);
    assert_eq!(
        result(&w),
        None,
        "without the trigger the unmet goal decides nothing"
    );
    let mut w = ot::fresh_with_rules(unmet())
        .with_triggers(rules(&[], vec![at(10, &[Action::Win(P0)])]))
        .unwrap();
    ot::place(&mut w, 0, HQ, P0, 4, 30);
    ot::place(&mut w, 0, HQ, P1, 12, 30);
    run(&mut w, 12);
    assert_eq!(result(&w), Some((10, Verdict::Won(P0))));
    assert_eq!(defeats(&w), vec![(1, 10)]);
    // Without the trigger and with the other centre sold, nothing decides: this is why.
    let mut w = ot::fresh_with_rules(no_victory());
    ot::place(&mut w, 0, HQ, P0, 4, 30);
    ot::place(&mut w, 0, HQ, P1, 12, 30);
    sell(&mut w, 10, P1, 1);
    run(&mut w, 12);
    assert_eq!(result(&w), None);
}

/// A world with `Win` or `Lose` needs match rules and a player that takes part.
#[test]
fn win_and_lose_need_match_rules_and_a_player_of_the_match() {
    let with = |a: Action| rules(&[], vec![at(5, &[a])]);
    for a in [Action::Win(P0), Action::Lose(P1)] {
        // No match rules: refused, with its own error.
        assert_eq!(
            ot::fresh_for(None, ot::RULES).with_triggers(with(a)).err(),
            Some(ConfigError::TriggerVerdictNoMatch)
        );
        // A player of the match: fine.
        assert!(
            ot::fresh_for(Some(&[P0, P1]), ot::RULES)
                .with_triggers(with(a))
                .is_ok()
        );
    }
    for a in [Action::Win(P2), Action::Lose(PlayerId(9))] {
        let (Action::Win(p) | Action::Lose(p)) = a else {
            unreachable!()
        };
        assert_eq!(
            ot::fresh_for(Some(&[P0, P1]), ot::RULES)
                .with_triggers(with(a))
                .err(),
            Some(ConfigError::TriggerVerdictPlayer(p)),
            "{a:?}"
        );
    }
    // The player is found in a later action of a later trigger too.
    let late = rules(
        &[0],
        vec![at(5, &[add(0, 1)]), at(6, &[add(0, 1), Action::Lose(P2)])],
    );
    assert_eq!(
        ot::fresh_for(Some(&[P0, P1]), ot::RULES)
            .with_triggers(late)
            .err(),
        Some(ConfigError::TriggerVerdictPlayer(P2))
    );
    // Rules without verdicts still build in a world without a match.
    assert!(plain(rules(&[0], vec![at(5, &[add(0, 1)])])).has_triggers());
    // The messages say what is wrong.
    assert!(
        ConfigError::TriggerVerdictNoMatch
            .to_string()
            .contains("match rules")
    );
    assert!(
        ConfigError::TriggerVerdictPlayer(P2)
            .to_string()
            .contains("player 2")
    );
}

// ---- hash and save ------------------------------------------------------------------------------

/// The bytes of the two actions in the rules hash, as literals: tag 2 and 3, then the player. The
/// tags 0 and 1 of the variable actions are unchanged (their pins are `pinned_rules` and the digests
/// of `saving.rs`, which did not move).
#[test]
fn the_bytes_of_win_and_lose_in_the_rules_hash_are_pinned() {
    let r = rules(
        &[0],
        vec![trig(
            Lifetime::Once,
            &[Event::Always],
            &[],
            &[Action::Win(P1), Action::Lose(P0)],
        )],
    );
    let mut got = Fnv1a64::new();
    r.write_hash(&mut got);
    let mut want = Fnv1a64::new();
    want.write_u64(0); // zones
    want.write_u64(0); // objects
    want.write_u64(1); // variables
    want.write_i32(0);
    want.write_u64(1); // triggers
    want.write_u8(0); // Once
    want.write_u64(1); // events
    want.write_u8(0); // Always
    want.write_u64(0); // conditions
    want.write_u64(2); // actions
    want.write_u8(2); // Win
    want.write_u8(1);
    want.write_u8(3); // Lose
    want.write_u8(0);
    assert_eq!(got.finish(), want.finish());
}

/// Win, Lose, the player and a missing action are different rules digests, and a save of one world
/// does not load onto a world with other verdicts.
#[test]
fn win_and_lose_are_in_the_rules_digest() {
    let digest = |a: &[Action]| {
        ot::fresh_for(Some(&[P0, P1]), ot::RULES)
            .with_triggers(rules(&[], vec![at(5, a)]))
            .unwrap()
            .rules_digest()
    };
    let all = [
        digest(&[Action::Win(P0)]),
        digest(&[Action::Win(P1)]),
        digest(&[Action::Lose(P0)]),
        digest(&[Action::Lose(P1)]),
        digest(&[]),
        digest(&[Action::Win(P0), Action::Lose(P1)]),
        digest(&[Action::Lose(P1), Action::Win(P0)]),
    ];
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            assert_ne!(a, b);
        }
    }
    let build = |a: Action| {
        ot::fresh_for(Some(&[P0, P1]), ot::RULES)
            .with_triggers(rules(&[], vec![at(5, &[a])]))
            .unwrap()
    };
    let mut w = build(Action::Win(P0));
    ot::place(&mut w, 0, HQ, P0, 4, 30);
    ot::place(&mut w, 0, HQ, P1, 12, 30);
    run(&mut w, 3);
    let bytes = w.save().unwrap();
    for other in [Action::Win(P1), Action::Lose(P0)] {
        assert_eq!(
            World::restore(build(other), &bytes).err(),
            Some(SaveError::Rules)
        );
    }
    assert!(World::restore(build(Action::Win(P0)), &bytes).is_ok());
}

/// A world with a `Win` trigger: the digest of its rules and its checksum after the win, as literals.
/// New in WP10.2d; the pins of every earlier world did not move (see the PR).
#[test]
fn a_world_with_a_win_trigger_has_pinned_digest_and_checksum() {
    let mut w = vworld(&[P0, P1], false, vec![at(10, &[Action::Win(P0)])]);
    assert_eq!(w.rules_digest(), 0x9572_7cac_f86a_8d20);
    run(&mut w, 20);
    assert_eq!(result(&w), Some((10, Verdict::Won(P0))));
    assert_eq!(w.checksum(), 0xa51a_7a0e_ff63_6b2b);
}

/// A world whose `Win` fires after a save point continues, from the save, to the same result and
/// the same checksums as the uninterrupted run, in both paths and at save points before, at and
/// after the firing; the saves resave byte-equal.
#[test]
fn a_win_that_fires_after_the_save_point_resumes_to_the_same_result() {
    for goals in [false, true] {
        let triggers = || {
            vec![
                at(30, &[Action::Win(P2)]),
                at(30, &[Action::Lose(P0)]),
                trig(
                    Lifetime::Persistent,
                    &[Event::Time(7)],
                    &[],
                    &[Action::Lose(P1)],
                ),
            ]
        };
        let build = || vworld(&[P0, P1, P2], goals, triggers());
        let fresh = || {
            ot::fresh_with_rules(match_rules(&[P0, P1, P2], goals))
                .with_triggers(rules(&[], triggers()))
                .unwrap()
        };
        let mut straight = build();
        let want: Vec<u64> = (0..45).map(|_| straight.step().checksum).collect();
        // Player 1 falls at tick 7 (the persistent trigger); at tick 30 `Win(P2)` defeats player 0
        // and `Lose(P0)` agrees.
        assert_eq!(result(&straight), Some((30, Verdict::Won(P2))));
        assert_eq!(defeats(&straight), vec![(1, 7), (0, 30)], "goals {goals}");
        for save_at in [1u64, 6, 7, 20, 29, 30, 31, 44] {
            let mut w = build();
            for _ in 0..save_at {
                w.step();
            }
            let bytes = w.save().unwrap();
            let mut back = World::restore(fresh(), &bytes).unwrap();
            assert_eq!(back.save().unwrap(), bytes, "resave at {save_at}");
            assert_eq!(settled(back.clone()), settled(w.clone()), "at {save_at}");
            for t in save_at..45 {
                assert_eq!(
                    back.step().checksum,
                    want[t as usize],
                    "goals {goals}, saved at {save_at}, tick {t}"
                );
            }
            assert_eq!(
                back.match_result(),
                Some(MatchResult {
                    tick: Tick(30),
                    verdict: Verdict::Won(P2)
                })
            );
            assert_eq!(defeats(&back), defeats(&straight));
        }
    }
}
