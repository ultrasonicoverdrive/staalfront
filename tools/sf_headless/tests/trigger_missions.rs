//! Mission triggers in the simulation (WP10.2e, `docs/rules/triggers.md`): the scenarios `trigger_hold`,
//! `trigger_ford`, `trigger_actions` and `trigger_teams` (WP12.8-4), their checksums pinned, and what each shows, with literal ticks. See
//! `assets/scenarios/trigger_hold.ron`, `trigger_ford.ron` and the missions in their `_defs` directories.
//!
//! A tick here is the tick of `StepReport::tick` and of `MatchResult::tick`: the one the stage ran in.

mod common;

use common::scenario_path;
use sf_headless::cli::parse_checksum;
use sf_headless::run::{RunOptions, run};
use sf_headless::scenario::Scenario;
use sf_math::{Fx, Vec2};
use sf_sim::{Command, EntityId, MatchResult, Order, PlayerId, Tick, Verdict, World};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn scenario(name: &str) -> Scenario {
    Scenario::load(&scenario_path(&format!("{name}.ron"))).unwrap()
}

fn pinned(name: &str) -> u64 {
    let text = std::fs::read_to_string(scenario_path(&format!("{name}.expected"))).unwrap();
    parse_checksum(&text).unwrap()
}

fn alive(w: &World, slot: u32) -> bool {
    w.is_alive(EntityId::new(slot, 0))
}

/// The cell column of the unit in `slot`.
fn column(w: &World, slot: u32) -> i64 {
    w.snapshot()
        .get(EntityId::new(slot, 0))
        .unwrap()
        .pos
        .x
        .floor_int()
}

#[test]
fn the_final_checksums_are_the_pinned_values() {
    for name in [
        "trigger_hold",
        "trigger_ford",
        "trigger_actions",
        "trigger_teams",
        "trigger_neutral",
        "trigger_detected",
    ] {
        let s = scenario(name);
        let outcome = run(&s, &RunOptions::for_scenario(&s)).unwrap();
        assert_eq!(outcome.final_checksum, pinned(name), "{name}");
    }
}

#[test]
fn a_mission_file_with_triggers_is_read_by_the_one_type_that_reads_match_files() {
    // WP10.1c: `MatchDef` is gone; the mission files of both scenarios load as the `MissionDef` the game,
    // the AI and the headless tool read, and they have the triggers the pins above depend on.
    for (name, triggers) in [("trigger_hold_defs", 2), ("trigger_ford_defs", 2)] {
        let path = scenario_path(&format!("{name}/mission.ron"));
        let text = std::fs::read_to_string(path).unwrap();
        let m = sf_data::mission::MissionDef::from_ron(&text).unwrap();
        assert_eq!(m.triggers.len(), triggers, "{name}");
    }
}

// ---- trigger_hold ---------------------------------------------------------------------------------

/// `Once Time(600) -> Win(0)`: `Time` counts from the start (tick 0), `tick - since >= 600`, and the stage
/// runs in the step of tick 600, so the verdict is decided in that very step.
const HOLD_WON: u64 = 600;

#[test]
fn hold_is_won_by_the_clock_with_the_base_of_player_1_standing() {
    let s = scenario("trigger_hold");
    assert_eq!(s.ticks, 700);
    let mut w = s.build_world().unwrap();
    for _ in 0..s.ticks {
        let report = w.step();
        if report.tick.0 < HOLD_WON {
            assert_eq!(w.match_result(), None, "tick {}", report.tick.0);
            assert_eq!(w.trigger_fired(0), Some(0));
        }
    }
    assert_eq!(
        w.match_result(),
        Some(MatchResult {
            tick: Tick(HOLD_WON),
            verdict: Verdict::Won(P0),
        })
    );
    // Player 1 is defeated in that tick by the trigger, not by what it owns: its construction centre
    // (slot 1) stands, and so does player 0's (slot 0).
    assert_eq!(w.defeats(), &[(P1, Tick(HOLD_WON))]);
    assert!(alive(&w, 0) && alive(&w, 1));
    assert!(w.stands(EntityId::new(1, 0)));
    // The clock trigger fired once; the one that waits for "hq" to fall never.
    assert_eq!(w.trigger_fired(0), Some(1));
    assert_eq!(w.trigger_fired(1), Some(0));
    assert!(w.trigger_variables().is_empty());
    assert!(w.unbound_objects().is_empty());
}

#[test]
fn a_named_object_the_start_commands_did_not_make_is_refused_by_name() {
    // The same scenario with player 1's construction centre on water: the world refuses the placement,
    // the object "hq" is not bound, and a trigger would see it destroyed from the first tick.
    let path = scenario_path("trigger_hold.ron");
    let text = std::fs::read_to_string(&path).unwrap().replace(
        "match_file: Some(\"mission.ron\")",
        "match_file: Some(\"mission_unbound.ron\")",
    );
    let s = Scenario::load_text(&path, &text).unwrap();
    let e = run(&s, &RunOptions::for_scenario(&s))
        .map(|_| ())
        .unwrap_err();
    let e = e.to_string();
    assert!(
        e.contains("\"hq\"") && e.contains("not made by the start commands"),
        "{e}"
    );
}

/// The scenario `trigger_hold` with the mission whose "hq" stands on water (`mission_unbound.ron`).
fn unbound() -> Scenario {
    let path = scenario_path("trigger_hold.ron");
    let text = std::fs::read_to_string(&path).unwrap().replace(
        "match_file: Some(\"mission.ron\")",
        "match_file: Some(\"mission_unbound.ron\")",
    );
    Scenario::load_text(&path, &text).unwrap()
}

#[test]
fn replay_log_refuses_an_unbound_named_object() {
    // WP10.1c (nits of #202): `run::drive` was the only path that refused. A replay of a log builds the same world
    // and steps it, so it refuses too, naming the object, at the first step.
    let s = unbound();
    let e = match sf_headless::run::replay_log(&s, &[], Tick(5)) {
        Ok(_) => panic!("the replay refuses"),
        Err(e) => e.to_string(),
    };
    assert!(
        e.contains("\"hq\"") && e.contains("not made by the start commands"),
        "{e}"
    );
    // The mission that is right replays to the tick asked for.
    let ok = scenario("trigger_hold");
    let w = sf_headless::run::replay_log(&ok, &[], Tick(5)).unwrap();
    assert_eq!(w.tick(), Tick(5));
}

#[test]
fn a_game_scenario_refuses_an_unbound_named_object() {
    // WP10.1c: the world of a recorded game (`scenario/game.rs`, also the tournament's) is stepped once where it is
    // built; a named object the start commands did not make is refused there, naming it.
    let temp = common::TempDir::new("unbound_game");
    let dir = temp.path().to_path_buf();
    let assets = scenario_path("..");
    let mission = scenario_path("trigger_hold_defs/mission_unbound.ron");
    let text = |match_path: &std::path::Path| {
        format!(
            "Scenario(name: \"recorded_unbound\", seed: 1, map: (width: 96, height: 96), \
             game: Some((assets: \"{}\", match_path: \"{}\", speed_raw: 98304)), ticks: 20, recorded: [])",
            assets.display().to_string().replace('\\', "/"),
            match_path.display().to_string().replace('\\', "/")
        )
    };
    let write = |name: &str, match_path: &std::path::Path| {
        let file = dir.join(name);
        std::fs::write(&file, text(match_path)).unwrap();
        Scenario::load(&file).unwrap()
    };
    let e = match write("unbound.ron", &mission).build_world() {
        Ok(_) => panic!("a named object the start commands did not make is refused"),
        Err(e) => e.to_string(),
    };
    assert!(
        e.contains("\"hq\"") && e.contains("not made by the start commands"),
        "{e}"
    );
    // The mission that is right builds.
    let good = scenario_path("trigger_hold_defs/mission.ron");
    let w = write("good.ron", &good).build_world().unwrap();
    assert_eq!(w.tick(), Tick(1));
}

#[test]
fn a_game_scenario_plays_the_goals_of_its_mission() {
    // WP10.1c: the world of a recorded game has the mission's goals (`mission_rules`), not the default ones:
    // `goal_roles` starts player 1 without a construction centre; under the default goals the match never
    // begins (`goal_roles.rs`), with the mission's goal player 1 falls when its power plants and barracks do.
    let temp = common::TempDir::new("goals_game");
    let mission = scenario_path("goal_roles_defs/mission.ron");
    let text = format!(
        "Scenario(name: \"recorded_goals\", seed: 1, map: (width: 96, height: 96), \
         game: Some((assets: \"{}\", match_path: \"{}\", speed_raw: 98304)), ticks: 3000, recorded: [])",
        scenario_path("..").display().to_string().replace('\\', "/"),
        mission.display().to_string().replace('\\', "/")
    );
    let file = temp.path().join("goals.ron");
    std::fs::write(&file, text).unwrap();
    let mut w = Scenario::load(&file).unwrap().build_world().unwrap();
    let target = Vec2::new(Fx::from_int(78) + Fx::HALF, Fx::from_int(18) + Fx::HALF);
    let attack = Command::Order {
        ids: (1..=6).map(|slot| EntityId::new(slot, 0)).collect(),
        order: Order::AttackMove(target),
        queued: false,
    };
    w.schedule(w.tick(), P0, attack).unwrap();
    for _ in 0..3000 {
        w.step();
        if w.match_result().is_some() {
            break;
        }
    }
    let result = w.match_result().expect("player 1's goal is met");
    assert_eq!(result.verdict, Verdict::Won(P0));
    assert_eq!(w.defeats()[0].0, P1);
}

// ---- trigger_ford ---------------------------------------------------------------------------------

/// The ticks in which the persistent trigger counted a crossing: the walker (slot 1) reaches column 64,
/// the west edge of the zone `ford` (columns 64..=68), the first time and, after the move out at tick
/// 200 and back in at tick 400, the second time.
const FORD_CROSSINGS: [u64; 2] = [130, 531];
/// One tick after the second crossing: the `Once Always` trigger comes first in the file.
const FORD_WON: u64 = 532;

#[test]
fn ford_counts_two_crossings_and_wins_one_tick_after_the_second() {
    let s = scenario("trigger_ford");
    assert_eq!(s.ticks, 600);
    let mut w = s.build_world().unwrap();
    let mut counted = Vec::new();
    let mut won = None;
    let mut seen_out = false;
    let mut seen_in_between = false;
    let mut before = 0;
    for _ in 0..s.ticks {
        let report = w.step();
        let t = report.tick.0;
        let fired = w.trigger_fired(1).unwrap();
        if fired > before {
            counted.push(t);
            before = fired;
        }
        if won.is_none() && w.trigger_fired(0) == Some(1) {
            won = Some(t);
        }
        // An edge, not a level: the variable only moves in the ticks of a crossing.
        let crossings = w.trigger_variables()[0];
        assert_eq!(
            crossings,
            counted.len() as i32,
            "tick {t}: one count per crossing"
        );
        // The walker stands in the zone from its first entry to its way out (it is at column 64 or more
        // from tick 130 on), out of it in between, and the other player's unit and structure stay.
        let x = column(&w, 1);
        // The tick before each count the walker is still west of the zone.
        if t == 129 || t == 530 {
            assert!(x < 64, "tick {t}: column {x}");
        }
        if t == 130 {
            assert!(x >= 64, "column {x}");
        }
        if (131..=200).contains(&t) {
            assert!(x >= 64, "tick {t}: column {x}");
            seen_in_between = true;
        }
        if (300..=500).contains(&t) {
            assert!(x < 64, "tick {t}: column {x}");
            seen_out = true;
        }
        assert!(alive(&w, 3) && alive(&w, 4), "tick {t}");
        assert_eq!(column(&w, 4), 65);
    }
    assert!(seen_out && seen_in_between);
    assert_eq!(counted, FORD_CROSSINGS);
    assert_eq!(w.trigger_variables(), &[2]);
    assert_eq!(w.trigger_fired(1), Some(2));
    assert_eq!(w.trigger_fired(0), Some(1));
    assert_eq!(won, Some(FORD_WON));
    assert_eq!(FORD_WON, FORD_CROSSINGS[1] + 1);
    assert_eq!(
        w.match_result(),
        Some(MatchResult {
            tick: Tick(FORD_WON),
            verdict: Verdict::Won(P0),
        })
    );
    assert_eq!(w.defeats(), &[(P1, Tick(FORD_WON))]);
    assert_eq!(w.credits(P0), 500);
    assert!(w.unbound_objects().is_empty());
}

// ---- trigger_actions (WP10.3a) ------------------------------------------------------------------

/// The tick the walker enters `ford`: `demolish` fires, destroys the plant after the pass and forces
/// `report` in the same pass.
const ACTIONS_ENTER: u64 = 130;

/// `trigger_actions`: the opening at tick 10 (a message, the far corner revealed for player 0, the
/// camera note), the plant (slot 3) destroyed after the pass of tick 130 with `report` forced in that
/// pass, `Destroyed` seen in tick 131 and the win in the same tick (the win trigger comes after it in the
/// file). The notes as the log has them.
#[test]
fn actions_destroy_force_message_reveal_and_camera_at_their_ticks() {
    use sf_sim::triggers::TriggerNote;
    let s = scenario("trigger_actions");
    assert_eq!(s.ticks, 400);
    assert_eq!(
        s.match_messages,
        vec!["Take the ford.", "Charges set.", "The plant is down."]
    );
    let mut w = s.build_world().unwrap();
    let far = sf_sim::Cell::new(90, 90);
    let mut notes = Vec::new();
    for _ in 0..s.ticks {
        let before = w.visibility(P0, far);
        let report = w.step();
        let t = report.tick.0;
        notes.extend_from_slice(w.trigger_notes());
        if t < 10 {
            assert_eq!(before, sf_sim::Visibility::Shroud, "tick {t}");
        }
        if t >= 10 {
            assert_eq!(w.visibility(P0, far), sf_sim::Visibility::Fog, "tick {t}");
            assert_eq!(
                w.visibility(P1, far),
                sf_sim::Visibility::Shroud,
                "tick {t}"
            );
        }
        if t < ACTIONS_ENTER {
            assert!(alive(&w, 3), "tick {t}");
            assert_eq!(w.trigger_fired(2), Some(0));
        }
        if t == ACTIONS_ENTER {
            assert!(!alive(&w, 3), "destroyed after the pass of tick {t}");
            assert_eq!(w.trigger_fired(1), Some(1));
            assert_eq!(w.trigger_fired(2), Some(1), "forced in the same pass");
            assert_eq!(
                w.trigger_fired(3),
                Some(0),
                "Destroyed is seen in the next pass"
            );
            assert_eq!(w.trigger_variables(), &[1]);
            assert_eq!(w.deaths().len(), 1);
            assert!(w.deaths()[0].killer.is_none());
        }
        if t == ACTIONS_ENTER + 1 {
            assert_eq!(w.trigger_fired(3), Some(1));
            assert_eq!(w.trigger_variables(), &[11]);
        }
    }
    assert_eq!(
        notes,
        vec![
            TriggerNote::Message {
                tick: Tick(10),
                text: 0
            },
            TriggerNote::Camera {
                tick: Tick(10),
                zone: 0,
                player: P0
            },
            TriggerNote::Message {
                tick: Tick(ACTIONS_ENTER),
                text: 1
            },
            TriggerNote::Message {
                tick: Tick(ACTIONS_ENTER + 1),
                text: 2
            },
        ]
    );
    assert_eq!(
        w.match_result(),
        Some(MatchResult {
            tick: Tick(ACTIONS_ENTER + 1),
            verdict: Verdict::Won(P0),
        })
    );
    assert_eq!(w.tally_of(PlayerId(1)).losses, 1);
    let outcome = run(&s, &RunOptions::for_scenario(&s)).unwrap();
    assert_eq!(outcome.final_checksum, pinned("trigger_actions"));
    assert_eq!(outcome.notes, notes);
    let log = sf_headless::log::render(
        &outcome,
        &sf_headless::log::Host {
            os: "test",
            arch: "test",
            debug_assertions: true,
            elapsed_micros: 0,
        },
    );
    assert!(
        log.contains("{\"tick\": 130, \"message\": 1, \"text\": \"Charges set.\"}"),
        "{log}"
    );
    assert!(
        log.contains("{\"tick\": 10, \"camera\": 0, \"player\": 0}"),
        "{log}"
    );
}

// ---- trigger_teams (WP12.8-4) ---------------------------------------------------------------------

/// The tick the patrol comes: `Time(40)`.
const PATROL_COMES: u64 = 40;
/// The tick the patrol has arrived at the corner, the tick it is destroyed (the reserve comes in that tick)
/// and the tick the reserve is destroyed (player 0 wins in that tick).
const PATROL_AT_CORNER: u64 = 312;
const PATROL_DOWN: u64 = 858;
const RESERVE_DOWN: u64 = 1937;

/// The largest distance along x or y of a member of team `k` from the middle of `cell`, in whole cells.
fn spread(w: &World, k: usize, cell: (i64, i64)) -> i64 {
    w.trigger_team(k)
        .unwrap()
        .members
        .iter()
        .map(|&id| {
            let pos = w.get(id).unwrap().pos;
            (pos.x.floor_int() - cell.0)
                .abs()
                .max((pos.y.floor_int() - cell.1).abs())
        })
        .max()
        .unwrap()
}

/// `trigger_teams`: the patrol (team 0) comes at its time on the road, walks to the corner, attacks the post
/// and falls in the fight; the reserve (team 1) comes in the very tick of `TeamDestroyed`, walks the same way
/// and falls; player 0 wins in that tick. The sentry (team 2) walks its loop all the time.
#[test]
fn teams_a_patrol_comes_walks_fights_and_a_follow_up_comes() {
    let s = scenario("trigger_teams");
    let mut w = s.build_world().unwrap();
    // The five light tanks of the post, slots 1 to 5, and what they start with.
    let post = |w: &World| -> u32 {
        (1..=5)
            .map(|i| w.hp_of(EntityId::new(i, 0)).unwrap_or(0))
            .sum()
    };
    let mut full = 0;
    let (mut at_corner, mut patrol_down, mut reserve_down) = (0, 0, 0);
    let (mut rounds, mut sentry_step) = (0, 0);
    let mut seen_at_corner_again = false;
    for _ in 0..s.ticks {
        let t = w.step().tick.0;
        let size = |k: usize| w.trigger_team(k).unwrap().members.len();
        if t == 0 {
            full = post(&w);
            assert_eq!(full, 5 * 400);
        }
        if t < PATROL_COMES {
            assert_eq!([size(0), size(1), size(2)], [0, 0, 0], "tick {t}");
            continue;
        }
        if t == PATROL_COMES {
            assert_eq!([size(0), size(1), size(2)], [4, 0, 1]);
            assert!(spread(&w, 0, (59, 41)) <= 2, "round the middle of the road");
            assert_eq!(post(&w), full, "nobody is hurt yet");
        }
        // The patrol: step 2 is the wait after the variable.
        if at_corner == 0 && w.trigger_team(0).unwrap().step == 2 {
            at_corner = t;
            assert_eq!(w.trigger_variables(), &[1, 0]);
            assert!(
                spread(&w, 0, (53, 45)) <= 4,
                "tick {t}: the patrol is there"
            );
            assert_eq!(size(0), 4, "nobody shot at it on the way");
        }
        if patrol_down == 0 && w.trigger_fired(1) == Some(1) {
            patrol_down = t;
            assert_eq!([size(0), size(1)], [0, 5], "the reserve comes at once");
            assert!(spread(&w, 1, (59, 41)) <= 2);
            assert!(post(&w) < full, "the patrol hurt the post");
        }
        if patrol_down == 0 {
            assert_eq!(size(1), 0, "tick {t}: no reserve before the patrol fell");
        }
        // Step 1 of the reserve is the guard at the corner.
        if !seen_at_corner_again && w.trigger_team(1).unwrap().step == 1 {
            seen_at_corner_again = true;
            assert!(spread(&w, 1, (53, 45)) <= 4, "tick {t}");
        }
        if w.match_result().is_some() {
            reserve_down = t;
            break;
        }
        let step = w.trigger_team(2).unwrap().step;
        rounds += u32::from(step < sentry_step);
        sentry_step = step;
        assert_eq!(size(2), 1, "tick {t}: nobody meets the sentry");
    }
    assert!(seen_at_corner_again);
    assert!(rounds >= 2, "{rounds} rounds of the sentry");
    assert_eq!(
        [at_corner, patrol_down, reserve_down],
        [PATROL_AT_CORNER, PATROL_DOWN, RESERVE_DOWN]
    );
    assert_eq!(
        w.match_result(),
        Some(MatchResult {
            tick: Tick(RESERVE_DOWN),
            verdict: Verdict::Won(P0),
        })
    );
    assert_eq!(w.trigger_variables(), &[1, 1]);
    // Every trigger ran once. The sentry was let go: the team is gone, its scout stands.
    assert!((0..4).all(|i| w.trigger_fired(i) == Some(1)));
    let sentry = w.trigger_team(2).unwrap();
    assert!(!sentry.spawned && sentry.members.is_empty());
    assert!(alive(&w, 11));
    // Nine fell: the patrol's four and the reserve's five.
    assert_eq!(w.tally_of(P1).losses, 9);
}

#[test]
fn a_neutral_rifleman_and_the_one_next_to_it_never_fire() {
    let s = scenario("trigger_neutral");
    let mut w = s.build_world().unwrap();
    let hp = |w: &World| [1, 3].map(|i| w.hp_of(EntityId::new(i, 0)));
    w.step();
    let full = hp(&w);
    assert!(full.iter().all(Option::is_some), "{full:?}");
    for _ in 1..s.ticks {
        w.step();
    }
    assert_eq!(w.neutral_players(), &[PlayerId(2)]);
    assert_eq!(hp(&w), full);
}

#[test]
fn both_headless_loaders_tell_the_world_who_is_neutral() {
    let temp = common::TempDir::new("neutral_loaders");
    let slashed = |p: &std::path::Path| p.display().to_string().replace('\\', "/");
    // The world of a recorded game.
    let game = temp.path().join("game.ron");
    std::fs::write(
        &game,
        format!(
            "Scenario(name: \"recorded_neutral\", seed: 1, map: (width: 96, height: 96), \
             game: Some((assets: \"{}\", match_path: \"{}\", speed_raw: 98304)), ticks: 20, recorded: [])",
            slashed(&scenario_path("..")),
            slashed(&scenario_path("trigger_hold_defs/mission_neutral.ron"))
        ),
    )
    .unwrap();
    // A scenario with a match file next to its definitions.
    let path = scenario_path("trigger_hold.ron");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\"mission.ron\"", "\"mission_neutral.ron\"");
    for scenario in [
        Scenario::load(&game).unwrap(),
        Scenario::load_text(&path, &text).unwrap(),
    ] {
        let mut w = scenario.build_world().unwrap();
        for _ in 0..100 {
            w.step();
        }
        assert_eq!(w.neutral_players(), &[PlayerId(2)], "{}", scenario.name);
        assert_eq!(w.match_players(), &[P0, P1], "{}", scenario.name);
    }
}

// ---- trigger_detected -----------------------------------------------------------------------------

#[test]
fn detected_counts_once_by_sight_and_once_by_a_hit_after_the_pause() {
    let s = scenario("trigger_detected");
    let mut w = s.build_world().unwrap();
    let mut counts = Vec::new();
    let mut hurt = None;
    for _ in 0..s.ticks {
        let before = w.trigger_variables().first().copied().unwrap_or(0);
        let t = w.step().tick.0;
        let now = w.trigger_variables()[0];
        if now != before {
            counts.push((t, now));
        }
        if hurt.is_none() && w.hp_of(EntityId::new(3, 0)).is_some_and(|hp| hp < 50) {
            hurt = Some(t);
        }
    }
    // The first by sight alone (nobody is hurt yet), the second by the first hit, past the pause.
    assert_eq!(counts, [(229, 1), (666, 2)]);
    assert_eq!(hurt, Some(666));
}
