//! The match files as missions (WP10.1c): `MatchDef` is gone, `MissionDef` reads every match file. These are
//! the checks of the old match type, kept on the one that replaced it: the shipped first matches are pinned,
//! the controller defaults, the shape and the roles are checked.

use sf_data::map::Map;
use sf_data::mission::{Controller, MissionDef, MissionObject, MissionPlayer};
use sf_data::units::{Faction, UnitDefs};

fn object(role: &str, x: u32, y: u32) -> String {
    format!("(role: \"{role}\", cell: ({x}, {y}))")
}

/// A file whose second player starts with a construction center far from everything, and then with
/// `second_objects` (which may be empty).
fn file(second_objects: &str) -> String {
    let cc = object("construction_center", 60, 60);
    let objects = if second_objects.is_empty() {
        cc
    } else {
        format!("{cc}, {second_objects}")
    };
    file_with_second(&objects)
}

/// A file whose second player starts with exactly `second_objects`.
fn file_with_second(second_objects: &str) -> String {
    format!(
        "(name: \"t\", map: \"m1\", seed: 1, players: [\
         (id: 0, faction: Meridian, credits: 10, objects: [{}]),\
         (id: 1, faction: Veyran, credits: 0, objects: [{second_objects}])])",
        object("construction_center", 4, 4)
    )
}

#[test]
fn the_shipped_first_match_is_pinned() {
    // The literal values of assets/matches/m1.ron: a change to the file fails here, on purpose.
    let m = MissionDef::embedded();
    assert_eq!(
        (m.name.as_str(), m.map.as_str(), m.seed),
        ("m1", "m1", 458_758)
    );
    assert_eq!(m.players.len(), 2);
    let (p0, p1) = (&m.players[0], &m.players[1]);
    assert_eq!(
        (p0.id, p0.faction, p0.credits),
        (0, Faction::Meridian, 4000)
    );
    assert_eq!((p1.id, p1.faction, p1.credits), (1, Faction::Veyran, 0));
    let list = |p: &MissionPlayer| -> Vec<(String, u32, u32)> {
        p.objects
            .iter()
            .map(|o| (o.role.clone(), o.cell.0, o.cell.1))
            .collect()
    };
    assert_eq!(list(p0), vec![("construction_center".to_string(), 12, 68)]);
    assert_eq!(
        list(p1),
        vec![
            ("power_plant".to_string(), 76, 20),
            ("refinery".to_string(), 70, 26),
            ("barracks".to_string(), 80, 14),
            ("defence_tower".to_string(), 66, 22),
            ("harvester".to_string(), 74, 31),
            ("rifleman".to_string(), 64, 24),
            ("rifleman".to_string(), 64, 26),
            ("rifleman".to_string(), 66, 28),
            ("rifleman".to_string(), 68, 20),
            ("light_tank".to_string(), 62, 22),
            ("construction_center".to_string(), 72, 14),
        ]
    );
    assert_eq!(m.props.as_deref(), Some("props.ron"));
}

/// WP9.1d: a file that does not say who plays a player means what every file meant before.
#[test]
fn the_controller_defaults_to_standard_and_the_shipped_first_match_has_only_standard_players() {
    assert_eq!(Controller::default(), Controller::Standard);
    for p in &MissionDef::embedded().players {
        assert_eq!(p.controller, Controller::Standard, "player {}", p.id);
    }
    let m = MissionDef::from_ron(&file(&object("power_plant", 40, 40))).unwrap();
    assert!(
        m.players
            .iter()
            .all(|p| p.controller == Controller::Standard)
    );
    // Written out, it is the same.
    let text = file(&object("power_plant", 40, 40))
        .replace("credits: 0,", "credits: 0, controller: Standard,");
    assert_eq!(MissionDef::from_ron(&text).unwrap(), m);
}

#[test]
fn the_shipped_match_with_an_ai_is_pinned() {
    // The literal values of assets/matches/m1_ai.ron.
    let m = MissionDef::embedded_ai();
    assert_eq!(
        (m.name.as_str(), m.map.as_str(), m.seed),
        ("m1_ai", "m1", 458_758)
    );
    assert_eq!(m.players.len(), 2);
    let (p0, p1) = (&m.players[0], &m.players[1]);
    assert_eq!(
        (p0.id, p0.faction, p0.credits),
        (0, Faction::Meridian, 4000)
    );
    assert_eq!((p1.id, p1.faction, p1.credits), (1, Faction::Veyran, 4000));
    assert_eq!(p0.controller, Controller::Standard);
    assert_eq!(
        p1.controller,
        Controller::Ai {
            profile: "normal".to_string()
        }
    );
    // The same start of the human as in m1, and one construction centre on the cell of m1's.
    assert_eq!(p0.objects, MissionDef::embedded().players[0].objects);
    assert_eq!(
        p1.objects,
        vec![MissionObject {
            role: "construction_center".to_string(),
            cell: (72, 14),
            name: None
        }]
    );
    assert_eq!(m.props.as_deref(), Some("props.ron"));
    let map = Map::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/maps")
            .join(&m.map),
    )
    .unwrap();
    m.check(&UnitDefs::embedded(), map.size_in_cells()).unwrap();
    // The profile it names is shipped: the file under assets/ai.
    let profile =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/ai/normal.ron");
    assert!(profile.is_file());
}

#[test]
fn an_ai_controller_is_read_and_its_profile_name_is_checked() {
    let ai = |profile: &str| {
        file(&object("power_plant", 40, 40)).replace(
            "credits: 0,",
            &format!("credits: 0, controller: Ai(profile: \"{profile}\"),"),
        )
    };
    // Lower-case letters, digits and '_' are all fine.
    for ok in ["normal", "hard_2", "a1", "_x9"] {
        MissionDef::from_ron(&ai(ok)).unwrap_or_else(|e| panic!("{ok}: {e}"));
    }
    let m = MissionDef::from_ron(&ai("normal")).unwrap();
    assert_eq!(
        m.players[1].controller,
        Controller::Ai {
            profile: "normal".to_string()
        }
    );
    assert_eq!(m.players[0].controller, Controller::Standard);
    // A name that could leave the directory, or is empty, is refused naming the profile.
    for bad in ["", "../x", "a/b", "n.ron", "N", "a b"] {
        let e = MissionDef::from_ron(&ai(bad)).unwrap_err().to_string();
        assert!(
            e.contains("ai profile") && e.contains("player 1"),
            "{bad:?}: {e}"
        );
    }
    // An unknown field of the controller, or a variant that is not one, is a read error.
    assert!(MissionDef::from_ron(&ai("normal").replace("profile:", "prof:")).is_err());
    // WP10.1c (the gap listed in mission.md since WP10.1a): an extra field next to the profile is refused too.
    let extra = ai("normal").replace("profile: \"normal\"", "profile: \"normal\", x: 1");
    assert!(extra.contains("x: 1"));
    let e = MissionDef::from_ron(&extra).unwrap_err().to_string();
    assert!(e.contains("x"), "{e}");
    let e = MissionDef::from_ron(
        &file(&object("power_plant", 40, 40))
            .replace("credits: 0,", "credits: 0, controller: Human,"),
    );
    assert!(e.is_err());
}

#[test]
fn the_shipped_first_match_fits_the_shipped_definitions_and_its_map() {
    let m = MissionDef::embedded();
    let map = Map::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/maps")
            .join(&m.map),
    )
    .unwrap();
    assert_eq!(map.size_in_cells(), (96, 96));
    m.check(&UnitDefs::embedded(), map.size_in_cells()).unwrap();
}

#[test]
fn a_small_file_parses_and_checks() {
    let text = file(&object("power_plant", 40, 40));
    let m = MissionDef::from_ron(&text).unwrap();
    m.check(&UnitDefs::embedded(), (96, 96)).unwrap();
}

#[test]
fn the_shape_is_checked() {
    let bad = |text: String, what: &str| {
        let e = MissionDef::from_ron(&text).unwrap_err().to_string();
        assert!(e.contains(what), "{e:?} should mention {what:?}");
    };
    let ok = object("power_plant", 40, 40);
    bad(file(&ok).replace("id: 1", "id: 0"), "listed twice");
    bad(file(&ok).replace("Veyran", "Neutral"), "Neutral");
    bad(
        file(&ok).replace("credits: 0", "credits: 1000000001"),
        "above the limit",
    );
    bad(file_with_second(""), "starts with nothing");
    bad(file(&ok).replace("m1", "../x"), "map");
    bad(
        file(&ok).replace("map: \"m1\"", "map: \"a/b\""),
        "without '/'",
    );
    bad(file(&ok).replace("name: \"t\"", "name: \" \""), "name");
    bad(file(&ok).replace("seed: 1", "seed: 1, extra: 2"), "extra");
    // One player is not a match.
    bad(
        format!(
            "(name: \"t\", map: \"m1\", seed: 1, players: [(id: 0, faction: Meridian, credits: 0, objects: [{}])])",
            object("construction_center", 4, 4)
        ),
        "2 to 8",
    );
}

#[test]
fn a_player_without_a_construction_center_is_a_load_error() {
    // WP7.7: a player is defeated when it owns no standing construction center, so a player that
    // starts without one could only ever lose.
    let defs = UnitDefs::embedded();
    let check = |text: String| MissionDef::from_ron(&text).unwrap().check(&defs, (96, 96));
    // The second player has a power plant and an army, but no construction center.
    let e = check(file_with_second(&format!(
        "{}, {}",
        object("power_plant", 60, 60),
        object("rifleman", 50, 50)
    )))
    .unwrap_err();
    assert!(
        e.0.contains("player 1") && e.0.contains("construction center"),
        "{e}"
    );
    // And the first.
    let text = file("").replace(
        "(role: \"construction_center\", cell: (4, 4))",
        "(role: \"rifleman\", cell: (4, 4))",
    );
    let e = check(text).unwrap_err();
    assert!(e.0.contains("player 0"), "{e}");
    // With one each it is fine, wherever in the list it stands.
    let ok = format!(
        "{}, {}",
        object("rifleman", 50, 50),
        object("construction_center", 60, 60)
    );
    assert!(check(file_with_second(&ok)).is_ok());
}

#[test]
fn the_roles_are_checked_against_the_definitions() {
    let defs = UnitDefs::embedded();
    let check = |second: &str| {
        MissionDef::from_ron(&file(second))
            .unwrap()
            .check(&defs, (96, 96))
    };
    assert!(
        check(&object("nonesuch", 40, 40))
            .unwrap_err()
            .0
            .contains("no such role")
    );
    // A Meridian-only role for the Veyran player.
    assert!(
        check(&object("sniper", 40, 40))
            .unwrap_err()
            .0
            .contains("not open to the faction")
    );
    // A vessel cannot start a match, and an object (neutral) belongs to nobody.
    assert!(
        check(&object("ore_field", 40, 40))
            .unwrap_err()
            .0
            .contains("not open to the faction")
    );
    assert!(
        check(&object("gunboat", 40, 40))
            .unwrap_err()
            .0
            .contains("only structures")
    );
    // Outside the map, also by the footprint (a power plant is 2 by 3).
    assert!(
        check(&object("power_plant", 95, 10))
            .unwrap_err()
            .0
            .contains("outside")
    );
    assert!(
        check(&object("power_plant", 10, 94))
            .unwrap_err()
            .0
            .contains("outside")
    );
    assert!(check(&object("power_plant", 94, 93)).is_ok());
    // Two structures on one cell: the construction center of player 0 is 4 by 4 at (4, 4).
    assert!(
        check(&object("power_plant", 7, 6))
            .unwrap_err()
            .0
            .contains("overlaps")
    );
    assert!(check(&object("power_plant", 8, 6)).is_ok());
}

/// WP0.14: every seat of every shipped match file (every `.ron` file under `assets/matches`) that does not start with a harvester dock
/// can pay for the opening: the cheapest power plant and the cheapest harvester dock of its faction, by the shipped
/// definitions. Driven by the data: a new match file or a new price is covered with no edit here.
#[test]
fn the_opening_is_affordable_in_every_shipped_match() {
    use sf_data::units::BuildingFunction;
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let defs = UnitDefs::load(&assets.join("config"), &assets).unwrap();
    let cheapest = |function: BuildingFunction, faction: Faction| {
        defs.sim_buildings()
            .iter()
            .filter(|b| b.function == function && b.factions & faction.bit() != 0)
            .filter_map(|b| b.cost)
            .min()
            .map(u64::from)
    };
    let mut files: Vec<_> = std::fs::read_dir(assets.join("matches"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "ron"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    let mut checked = 0;
    for file in &files {
        let m = MissionDef::from_ron(&std::fs::read_to_string(file).unwrap()).unwrap();
        for p in &m.players {
            let has_dock = p.objects.iter().any(|o| {
                defs.kind_of(&o.role)
                    .and_then(|k| defs.sim_building(k))
                    .is_some_and(|b| b.function == BuildingFunction::HarvesterDock)
            });
            if has_dock {
                continue;
            }
            let plant = cheapest(BuildingFunction::PowerPlant, p.faction).expect("a power plant");
            let dock = cheapest(BuildingFunction::HarvesterDock, p.faction).expect("a dock");
            assert!(
                p.credits >= plant + dock,
                "{}: player {} starts with {} credits, the opening costs {plant} + {dock}",
                file.display(),
                p.id,
                p.credits
            );
            checked += 1;
        }
    }
    // The shipped files have eleven such seats today (m1, m1_props and props_demo one each, the four duels and AI
    // matches two each); fewer means a file was not read.
    assert!(checked >= 11, "{checked} seats checked");
}
