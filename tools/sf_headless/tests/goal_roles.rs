//! Mission goals in the simulation (WP10.1b, `docs/rules/mission.md`): the `goal_roles` scenario with its
//! checksum pinned, and what it shows. Player 1 starts without a construction centre and is defeated when
//! none of its power plants and barracks stands (`NoStandingRoles`); player 0 keeps the default goals and
//! wins as the last one left. See `assets/scenarios/goal_roles.ron` and `goal_roles_defs/mission.ron`.

mod common;

use common::scenario_path;
use sf_headless::cli::parse_checksum;
use sf_headless::run::{RunOptions, run};
use sf_headless::scenario::Scenario;
use sf_sim::{EntityId, Goal, Kind, MatchResult, PlayerId, Tick, Verdict};

const EXPECTED: &str = include_str!("../../../assets/scenarios/goal_roles.expected");

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
/// Player 1's two power plants and its barracks.
const TARGETS: [u32; 3] = [7, 8, 9];
/// The tick the last of them falls, and the match is decided.
const DECIDED: u64 = 742;

fn scenario() -> Scenario {
    Scenario::load(&scenario_path("goal_roles.ron")).unwrap()
}

#[test]
fn the_final_checksum_is_the_pinned_value() {
    let expected = parse_checksum(EXPECTED).unwrap();
    let s = scenario();
    let outcome = run(&s, &RunOptions::for_scenario(&s)).unwrap();
    assert_eq!(outcome.final_checksum, expected);
}

#[test]
fn the_mission_gives_player_1_its_roles_goal_and_player_0_the_default() {
    let s = scenario();
    let goals = s.match_goals.clone().unwrap().unwrap();
    // Only player 1's goals are not the default.
    assert_eq!(goals.len(), 1);
    let rules = s.build_world().unwrap();
    assert_eq!(rules.match_players(), &[P0, P1]);
    let (p, g1) = &goals[0];
    assert_eq!(*p, P1);
    // power_plant is kind 1, barracks kind 3 in the frozen definitions.
    assert_eq!(
        g1.defeat(),
        &[Goal::NoStandingKinds(vec![Kind(1), Kind(3)])]
    );
    assert_eq!(g1.victory(), &[Goal::LastInMatch]);
}

#[test]
fn player_1_falls_in_the_tick_its_last_power_plant_or_barracks_falls() {
    let s = scenario();
    let mut w = s.build_world().unwrap();
    let mut all_gone = None;
    for _ in 0..s.ticks {
        let report = w.step();
        if all_gone.is_none()
            && TARGETS
                .iter()
                .all(|&slot| !w.is_alive(EntityId::new(slot, 0)))
        {
            all_gone = Some(report.tick);
        }
        if w.match_result().is_none() {
            // Not decided while one of them stands.
            assert!(
                TARGETS
                    .iter()
                    .any(|&slot| w.is_alive(EntityId::new(slot, 0)))
            );
        }
    }
    let t = all_gone.expect("the tanks destroy all three");
    assert_eq!(t, Tick(DECIDED));
    assert!(w.match_begun());
    assert_eq!(w.defeats(), &[(P1, t)]);
    assert_eq!(
        w.match_result(),
        Some(MatchResult {
            tick: t,
            verdict: Verdict::Won(P0),
        })
    );
    // Player 0's construction centre is never touched.
    assert!(w.is_alive(EntityId::new(0, 0)));
    assert!(t > Tick(1));
}

#[test]
fn with_the_default_goals_the_same_world_has_no_result() {
    // Player 1 never owns a construction centre: under the default goals the match never begins.
    let mut s = scenario();
    s.match_goals = None;
    let mut w = s.build_world().unwrap();
    for _ in 0..s.ticks {
        w.step();
    }
    assert!(!w.match_begun());
    assert_eq!(w.match_result(), None);
    assert!(w.defeats().is_empty());
}

/// The `goal_roles` scenario with its match file replaced by `mission`, a fixture next to the frozen
/// definitions that differs from `mission.ron` only in its triggers or teams.
fn with_mission(mission: &str) -> Scenario {
    let path = scenario_path("goal_roles.ron");
    let text = std::fs::read_to_string(&path).unwrap().replace(
        "match_file: Some(\"mission.ron\")",
        &format!("match_file: Some(\"{mission}\")"),
    );
    assert!(text.contains(mission));
    Scenario::load_text(&path, &text).unwrap()
}

#[test]
fn the_same_path_with_the_plain_mission_builds() {
    assert!(with_mission("mission.ron").build_world().is_ok());
}

#[test]
fn a_mission_with_a_trigger_that_runs_builds_and_its_trigger_decides() {
    // WP10.2e: `mission_triggers.ron` (the same mission with `Once Time(10) -> Win(0)`) builds now; the
    // trigger wins the match for player 0 in tick 10, long before the tanks arrive.
    let s = with_mission("mission_triggers.ron");
    let mut w = s.build_world().unwrap();
    assert!(w.has_triggers());
    for _ in 0..20 {
        w.step();
    }
    assert_eq!(
        w.match_result(),
        Some(MatchResult {
            tick: Tick(10),
            verdict: Verdict::Won(P0),
        })
    );
    assert_eq!(w.trigger_fired(0), Some(1));
}

#[test]
fn a_mission_with_teams_builds_and_a_team_without_an_action_never_comes() {
    // WP12.8-4: `mission_teams.ron` (the same mission with a team nothing brings in) was refused until the
    // teams had a runtime and a place in the save.
    let s = with_mission("mission_teams.ron");
    let mut w = s.build_world().unwrap();
    for _ in 0..20 {
        w.step();
    }
    let team = w.trigger_team(0).unwrap();
    assert!(!team.spawned && !team.waiting && team.members.is_empty());
    assert!(w.trigger_team(1).is_none());
}
