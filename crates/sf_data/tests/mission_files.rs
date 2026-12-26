//! WP10.1a: the mission format against the files that exist (every shipped and every frozen match file)
//! and against the example mission fixture.

use std::path::{Path, PathBuf};

use sf_data::map::Map;
use sf_data::mission::{Action, Condition, Event, Goal, Goals, Lifetime, MissionDef, TeamOrder};
use sf_data::units::{BuildingFunction, UnitDefs};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn match_files() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(repo().join("assets/matches"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "ron"))
        .collect();
    for dir in std::fs::read_dir(repo().join("assets/scenarios")).unwrap() {
        let m = dir.unwrap().path().join("match.ron");
        if m.is_file() {
            files.push(m);
        }
    }
    files.sort();
    files
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

#[test]
fn the_files_to_compare_are_all_there() {
    // 18 shipped match files (m1, m1_ai, m1_duel, the props demo of WP11.14i, m1_props of WP11.14e, m2_ai, m2_duel from WP15.1a, m3_ai, m3_duel, m4_ai, m4_duel, m5_ai, m5_duel from WP15.1b-1, m6_ai, m6_duel, m7_ai, m7_duel from WP15.1d, and test_m1_ai_bare of WP11.14g, for tests) and 15 frozen copies (11 at the time of WP10.1a, plus ai_bounce and ai_harvest_raid from WP9.3a-1, plus ai_vs_passive_easy and _hard from WP9.4a); a vanished file must not make the
    // equality test below pass on nothing.
    let files = match_files();
    let frozen = files.iter().filter(|p| p.ends_with("match.ron")).count();
    assert_eq!(files.len() - frozen, 18, "assets/matches/*.ron");
    assert_eq!(frozen, 15, "assets/scenarios/*_defs/match.ron");
}

#[test]
fn every_shipped_and_frozen_match_file_loads_as_a_mission_with_the_defaults() {
    // A match file has no goals, zones, variables, teams, triggers or names: read as a mission it gets
    // the defaults and means what it meant (WP10.1c: the mission is the only type that reads it).
    for path in match_files() {
        let text = read(&path);
        let at = path.display().to_string();
        let new = MissionDef::from_ron(&text).unwrap_or_else(|e| panic!("{at}: {e}"));
        assert!(!new.name.is_empty(), "{at}: name");
        assert!(new.players.len() >= 2, "{at}: players");
        for n in &new.players {
            assert!(!n.objects.is_empty(), "{at}: player {} objects", n.id);
            for (i, o) in n.objects.iter().enumerate() {
                assert_eq!(o.name, None, "{at}: player {} object {i} name", n.id);
            }
            // What a match file cannot say is the default.
            assert_eq!(n.goals, Goals::default(), "{at}: player {} goals", n.id);
            assert!(new.objectives.is_empty() && new.roster.is_empty(), "{at}");
            assert!(n.goals.is_default());
        }
        assert!(new.zones.is_empty(), "{at}: zones");
        assert!(new.variables.is_empty(), "{at}: variables");
        assert!(new.teams.is_empty(), "{at}: teams");
        assert!(new.triggers.is_empty(), "{at}: triggers");
    }
}

#[test]
fn the_shipped_match_files_pass_the_mission_check() {
    let defs = UnitDefs::embedded();
    for name in [
        "m1",
        "m1_ai",
        "m1_duel",
        "m2_ai",
        "m2_duel",
        "m3_ai",
        "m3_duel",
        "m4_ai",
        "m4_duel",
        "m5_ai",
        "m5_duel",
        "m6_ai",
        "m6_duel",
        "m7_ai",
        "m7_duel",
        "props_demo",
        "m1_props",
        "test_m1_ai_bare",
    ] {
        let text = read(&repo().join(format!("assets/matches/{name}.ron")));
        let new = MissionDef::from_ron(&text).unwrap();
        let map = Map::load(&repo().join("assets/maps").join(&new.map)).unwrap();
        new.check(&defs, map.size_in_cells())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn the_example_mission_parses_and_passes_check() {
    let text = read(&repo().join("crates/sf_data/tests/fixtures/mission_example.ron"));
    let m = MissionDef::from_ron(&text).unwrap();
    let map = Map::load(&repo().join("assets/maps").join(&m.map)).unwrap();
    m.check(&UnitDefs::embedded(), map.size_in_cells()).unwrap();

    // Literal pins of what it says.
    assert_eq!(
        (m.name.as_str(), m.map.as_str(), m.seed),
        ("example", "m1", 7)
    );
    assert_eq!(m.players[0].goals, Goals::default());
    let g = &m.players[1].goals;
    // Canonical order: sorted, whatever the file said.
    assert_eq!(
        g.defeat,
        vec![
            Goal::NoStanding {
                function: BuildingFunction::Anchor
            },
            Goal::NoStandingRoles {
                roles: vec!["barracks".to_string(), "power_plant".to_string()]
            },
        ]
    );
    assert_eq!(g.victory, vec![Goal::LastInMatch]);
    assert_eq!(m.players[0].objects[0].name.as_deref(), Some("hq"));
    assert_eq!(m.players[1].objects[1].name.as_deref(), Some("plant"));
    assert_eq!(m.zones.len(), 2);
    assert_eq!(
        (m.zones[0].name.as_str(), m.zones[0].min, m.zones[0].max),
        ("ford", (40, 40), (44, 46))
    );
    assert_eq!(
        m.variables
            .iter()
            .map(|v| (v.name.as_str(), v.start))
            .collect::<Vec<_>>(),
        vec![("alarm", 0), ("wave", 1)]
    );
    assert_eq!(m.teams.len(), 1);
    assert_eq!(
        m.teams[0].members,
        vec![("light_tank".to_string(), 2), ("rifleman".to_string(), 4)]
    );
    assert_eq!(m.teams[0].orders.len(), 6);
    assert_eq!(m.teams[0].orders[4], TeamOrder::Wait { ticks: 40 });
    assert_eq!(m.teams[0].orders[5], TeamOrder::Loop { to: 0 });
    // Triggers keep the order of the file (it is the order they are evaluated in).
    let names: Vec<&str> = m.triggers.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["first_alarm", "time_up", "give_up"]);
    assert_eq!(m.triggers[0].lifetime, Lifetime::Once);
    assert_eq!(m.triggers[1].lifetime, Lifetime::Persistent);
    assert_eq!(
        m.triggers[0].events,
        vec![
            Event::EnterZone {
                zone: "ford".to_string(),
                player: 0
            },
            Event::Destroyed {
                object: "plant".to_string()
            }
        ]
    );
    assert_eq!(m.triggers[0].conditions.len(), 2);
    assert_eq!(
        m.triggers[0].conditions[0],
        Condition::VariableIs {
            variable: "alarm".to_string(),
            value: 0
        }
    );
    assert_eq!(
        m.triggers[2].actions,
        vec![Action::Win { player: 1 }, Action::Lose { player: 0 }]
    );
    assert_eq!(
        m.triggers[2].events[3],
        Event::TeamDestroyed {
            team: "raid".to_string()
        }
    );
    assert!(m.triggers[2].conditions.is_empty());
    assert_eq!(m.players[1].objects.len(), 3);
}

fn first_mission() -> String {
    read(&repo().join("assets/missions/f1_m01.ron"))
}

/// The first mission with `from` replaced by `to`, read and checked against the shipped definitions.
fn changed(from: &str, to: &str) -> Result<MissionDef, String> {
    let text = first_mission();
    assert_eq!(text.matches(from).count(), 1, "{from}");
    let def = MissionDef::from_ron(&text.replace(from, to)).map_err(|e| e.to_string())?;
    let defs = UnitDefs::embedded();
    def.check(&defs, (64, 64)).map_err(|e| e.to_string())?;
    Ok(def)
}

/// WP12.8-8: the objectives and the roster of the shipped mission.
#[test]
fn the_first_mission_has_two_objectives_and_a_roster() {
    let def = MissionDef::from_ron(&first_mission()).unwrap();
    let read: Vec<_> = def
        .objectives
        .iter()
        .map(|o| (o.id.as_str(), o.text.as_str(), o.variable.as_str()))
        .collect();
    assert_eq!(
        read,
        [
            (
                "a",
                "Establish a base: build a power plant and a barracks.",
                "objective_a"
            ),
            (
                "b",
                "Secure the road junction and hold it against the eastern patrols.",
                "objective_b"
            ),
        ]
    );
    assert_eq!(
        def.roster,
        [
            "power_plant",
            "barracks",
            "refinery",
            "rifleman",
            "harvester"
        ]
    );
}

/// WP12.8-8: a wrong objective or roster is refused when the file is read, with what is wrong and where.
#[test]
fn a_wrong_objective_or_roster_is_refused_with_the_reason() {
    let bad = |from: &str, to: &str, what: &[&str]| {
        let e = changed(from, to).expect_err(to);
        for w in what {
            assert!(e.contains(w), "{e:?} should say {w:?}");
        }
    };
    let b = "(id: \"b\", text: \"Secure the road junction and hold it against the eastern patrols.\", variable: \"objective_b\")";
    let with = |id: &str, text: &str, variable: &str| {
        format!("(id: \"{id}\", text: \"{text}\", variable: \"{variable}\")")
    };
    changed(b, &with("b", &"x".repeat(120), "objective_b")).expect("the longest text");
    bad(
        b,
        &with("a", "Hold.", "objective_b"),
        &["objectives[1]", "\"a\""],
    );
    bad(
        b,
        &with("", "Hold.", "objective_b"),
        &["objectives[1]", "id"],
    );
    bad(
        b,
        &with("b", "  ", "objective_b"),
        &["objectives[1]", "text must not be empty"],
    );
    let long = with("b", &"x".repeat(121), "objective_b");
    bad(b, &long, &["objectives[1]", "text length", "120"]);
    bad(
        b,
        &with("b", "Hold.", "objective_c"),
        &["objectives[1]", "objective_c"],
    );
    let nine: Vec<String> = (0..9)
        .map(|i| with(&format!("o{i}"), "Hold.", "objective_b"))
        .collect();
    bad(b, &nine.join(", "), &["objectives", "8"]);

    // The variable of an objective holds a state and nothing else.
    let done = "SetVariable(variable: \"objective_a\", value: 2)";
    changed(done, &done.replace('2', "3")).expect("failed is a state");
    bad(
        done,
        &done.replace('2', "4"),
        &["base_ready", "objective_a", "no state"],
    );
    bad(
        done,
        "AddVariable(variable: \"objective_a\", amount: 1)",
        &["base_ready", "AddVariable", "objective_a"],
    );
    bad(
        "(name: \"objective_b\"),",
        "(name: \"objective_b\", start: 5),",
        &["variable", "objective_b", "no state"],
    );
    // With the raid's members in front: the follow-up group of WP12.8-9 has the same first orders.
    let team = "members: [(\"rifleman\", 5), (\"light_tank\", 1)],\n            orders: [\n                \
                SetVariable(variable: \"raid_here\", value: 1),\n                AttackMove";
    bad(
        team,
        &team.replace("raid_here\", value: 1", "objective_b\", value: -1"),
        &["raid", "objective_b", "no state"],
    );

    bad(
        "\"rifleman\", \"harvester\"]",
        "\"rifleman\", \"tank\"]",
        &["roster[4]", "\"tank\""],
    );
    bad(
        "\"rifleman\", \"harvester\"]",
        "\"rifleman\", \"rifleman\"]",
        &["roster[4]", "rifleman"],
    );
    bad(
        "\"rifleman\", \"harvester\"]",
        "\"construction_center\"]",
        &["roster[3]", "construction_center", "build"],
    );
}

/// WP12.8-9: wrong level credits or a level variable that would not work are refused when the file is read.
#[test]
fn wrong_level_credits_or_a_written_difficulty_are_refused() {
    let bad = |from: &str, to: &str, what: &[&str]| {
        let e = changed(from, to).expect_err(to);
        for w in what {
            assert!(e.contains(w), "{e:?} should say {w:?}");
        }
    };
    let c = "(level: 0, player: 0, credits: 3500)";
    changed(c, "(level: 2, player: 0, credits: 2500)").expect("Hard");
    for level in [1, 7] {
        let to = format!("(level: {level}, player: 0, credits: 3500)");
        bad(c, &to, &["level_credits[0]", "must be 0"]);
    }
    bad(
        c,
        "(level: 0, player: 9, credits: 3500)",
        &["level_credits[0]", "9"],
    );
    bad(
        c,
        "(level: 0, player: 0, credits: 3500), (level: 0, player: 0, credits: 100)",
        &["level_credits[1]", "twice"],
    );
    bad(
        c,
        "(level: 0, player: 0, credits: 1000000001)",
        &["level_credits[0]", "limit"],
    );
    let v = "(name: \"difficulty\", start: 1),";
    bad(
        v,
        &format!("{v} (name: \"after\"),"),
        &["difficulty", "last"],
    );
    bad(
        v,
        "(name: \"difficulty\", start: 2),",
        &["difficulty", "start at 1"],
    );
    let done = "SetVariable(variable: \"objective_a\", value: 2)";
    for write in [
        "SetVariable(variable: \"difficulty\", value: 2)",
        "AddVariable(variable: \"difficulty\", amount: 1)",
    ] {
        bad(done, write, &["base_ready", "nothing writes"]);
    }
    let team = "members: [(\"rifleman\", 5), (\"light_tank\", 1)],\n            orders: [\n                \
                SetVariable(variable: \"raid_here\", value: 1)";
    bad(
        team,
        &team.replace("raid_here", "difficulty"),
        &["raid", "nothing writes"],
    );
}
