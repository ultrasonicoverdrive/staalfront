//! WP10.5a: the campaign format. The shipped Meridian file loads and checks, and every check has a broken
//! in-memory campaign with its own message.

use std::path::{Path, PathBuf};

use sf_data::campaign::{Campaign, CampaignError, Interlude, roster_for};
use sf_data::units::UnitDefs;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shipped() -> Campaign {
    let text = std::fs::read_to_string(root().join("assets/campaigns/f1.ron")).unwrap();
    Campaign::from_ron(&text).unwrap()
}

fn check(c: &Campaign) -> Result<(), CampaignError> {
    c.check(&UnitDefs::embedded(), &root())
}

fn message(r: Result<(), CampaignError>) -> String {
    r.expect_err("the campaign must be refused").0
}

fn parse_err(c: &Campaign) -> String {
    // Round-trip through the loader's own validation.
    message(c.clone().validate_for_test())
}

trait ValidateForTest {
    fn validate_for_test(self) -> Result<(), CampaignError>;
}
impl ValidateForTest for Campaign {
    fn validate_for_test(self) -> Result<(), CampaignError> {
        // `from_ron` is the public door: write the campaign back as RON text and read it again.
        Campaign::from_ron(&to_ron(&self)).map(|_| ())
    }
}

fn opt(s: &Option<String>) -> String {
    s.as_ref()
        .map_or("None".to_string(), |s| format!("Some({s:?})"))
}

fn list(v: &[String]) -> String {
    format!(
        "[{}]",
        v.iter()
            .map(|s| format!("{s:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn to_ron(c: &Campaign) -> String {
    let mut o = format!(
        "(id: {:?}, faction: {:?}, title: {:?}, start_roster: {}, missions: [",
        c.id,
        c.faction,
        c.title,
        list(&c.start_roster)
    );
    for m in &c.missions {
        o += &format!(
            "(id: {:?}, title: {:?}, place: {:?}, about: {:?}, mission: {}, briefing: {:?}, scene: {}, unlocks: {}, planned_unlocks: {}, full_roster: {}),",
            m.id,
            m.title,
            m.place,
            m.about,
            opt(&m.mission),
            m.briefing,
            opt(&m.scene),
            list(&m.unlocks),
            list(&m.planned_unlocks),
            m.full_roster
        );
    }
    o += "], interludes: [";
    for i in &c.interludes {
        o += &format!(
            "(title: {:?}, after: {}, before: {}, script: {}),",
            i.title,
            opt(&i.after),
            opt(&i.before),
            opt(&i.script)
        );
    }
    o += "])";
    o
}

#[test]
fn the_shipped_campaign_loads_and_checks() {
    let c = shipped();
    check(&c).unwrap();
    assert_eq!(c, Campaign::embedded_f1());
    assert_eq!(c.id, "f1");
    assert_eq!(c.missions.len(), 10);
    for (i, m) in c.missions.iter().enumerate() {
        assert_eq!(m.id, format!("F1-M{:02}", i + 1));
        assert!(root().join(&m.briefing).is_file(), "{}", m.briefing);
    }
}

/// WP12.8-6: the campaign names exactly the mission files that are there. The file of mission `nn` is
/// `assets/missions/f1_mnn.ron`; the day it lands, its row in `f1.ron` must name it (and [`Campaign::check`] loads it).
#[test]
fn every_mission_that_has_a_file_is_named_and_no_other() {
    let c = shipped();
    for (i, m) in c.missions.iter().enumerate() {
        let file = format!("assets/missions/f1_m{:02}.ron", i + 1);
        let want = root().join(&file).is_file().then(|| file.clone());
        assert_eq!(
            m.mission, want,
            "{}: change its `mission:` line in assets/campaigns/f1.ron",
            m.id
        );
    }
}

/// WP12.8-6: what the campaign screen says of each mission, pinned.
#[test]
fn the_places_and_the_lines_about_the_missions_are_pinned() {
    let c = shipped();
    let lines: Vec<(&str, &str)> = c
        .missions
        .iter()
        .map(|m| (m.place.as_str(), m.about.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            (
                "Road junction in the border farmland",
                "A garrison is cut off. Build a small base, clear the junction and keep the relay road open."
            ),
            (
                "Relay compound by the drainage channel",
                "A relay sends false orders. Bring a small team in unseen and silence it."
            ),
            (
                "The long valley road",
                "Bring a convoy with fuel and field radios through the valley to the forward garrison."
            ),
            (
                "Rail switchyard under the ridge",
                "Hold the yard until the demolition teams have cut the enemy's rail line."
            ),
            (
                "Dry farmland south of the fort",
                "Half of the fort is timber and canvas. Find out what is real and strike there."
            ),
            (
                "The valley below the dam",
                "The dam is giving way. Bring the engineers and the garrison out before the road is gone."
            ),
            (
                "Sensor station on the coast",
                "Blind the station that watches the coast while a second force draws its guards away."
            ),
            (
                "Plateau at North Ridge",
                "Hold the plateau through the night, with little ore, until the relief column comes."
            ),
            (
                "Foundry at the edge of Black Basin",
                "Burn the fuel depot first, then stop the yard that builds the enemy's armour."
            ),
            (
                "Command centre in Black Basin",
                "Take the regional command centre and save its archive before it is erased."
            ),
        ]
    );
}

#[test]
fn a_mission_needs_a_place_and_one_line_about_it() {
    use sf_data::campaign::{MAX_ABOUT, MAX_PLACE};
    assert_eq!((MAX_PLACE, MAX_ABOUT), (40, 100));
    let place = |text: String| {
        let mut c = shipped();
        c.missions[1].place = text;
        Campaign::from_ron(&to_ron(&c)).map(|_| ())
    };
    let about = |text: String| {
        let mut c = shipped();
        c.missions[1].about = text;
        Campaign::from_ron(&to_ron(&c)).map(|_| ())
    };
    assert_eq!(message(place(" ".into())), "mission F1-M02 place is empty");
    assert_eq!(message(about("".into())), "mission F1-M02 about is empty");
    assert_eq!(
        message(about("one\ntwo".into())),
        "mission F1-M02 about must be one line"
    );
    assert!(place("x".repeat(40)).is_ok() && about("x".repeat(100)).is_ok());
    assert_eq!(
        message(place("x".repeat(41))),
        "mission F1-M02 place is longer than 40 characters"
    );
    assert_eq!(
        message(about("x".repeat(101))),
        "mission F1-M02 about is longer than 100 characters"
    );
    // A file without them is refused, not shown with a hole in it.
    let text = to_ron(&shipped()).replacen("place: ", "plaats: ", 1);
    assert!(Campaign::from_ron(&text).is_err());
}

#[test]
fn a_mission_is_found_by_its_id() {
    let c = shipped();
    assert_eq!(c.index_of("F1-M01"), Some(0));
    assert_eq!(c.index_of("F1-M10"), Some(9));
    assert_eq!(c.index_of("F1-M11"), None);
}

#[test]
fn the_titles_and_unlocks_are_pinned() {
    let c = shipped();
    let titles: Vec<&str> = c.missions.iter().map(|m| m.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Ashes at First Light",
            "The Silent Relay",
            "The North Road",
            "Hold the Switchyard",
            "Paper Wolves",
            "The Broken Dam",
            "Black Glass",
            "The Long Night",
            "The Foundry",
            "A Quiet Horizon"
        ]
    );
    let unlocks: Vec<Vec<&str>> = c
        .missions
        .iter()
        .map(|m| m.unlocks.iter().map(String::as_str).collect())
        .collect();
    let want: [&[&str]; 10] = [
        &[
            "power_plant",
            "barracks",
            "refinery",
            "rifleman",
            "harvester",
        ],
        &["engineer", "scout"],
        &[
            "vehicle_factory",
            "light_tank",
            "rocket_trooper",
            "repair_truck",
            "light_transport",
        ],
        &["defence_tower"],
        &["decoy_emplacement"],
        &["amphibious_transport", "shipyard"],
        &["sniper"],
        &["heavy_tank", "radar"],
        &["siege_artillery", "advanced_defences"],
        &[],
    ];
    assert_eq!(unlocks, want);
    assert!(c.missions.iter().all(|m| m.planned_unlocks.is_empty()));
    let full: Vec<bool> = c.missions.iter().map(|m| m.full_roster).collect();
    assert_eq!(
        full,
        [
            false, false, false, false, false, false, false, false, false, true
        ]
    );
    assert_eq!(c.start_roster, ["construction_center"]);
    let it: Vec<(&str, Option<&str>, Option<&str>)> = c
        .interludes
        .iter()
        .map(|i| (i.title.as_str(), i.after.as_deref(), i.before.as_deref()))
        .collect();
    assert_eq!(
        it,
        [
            ("The Missing Manifest", Some("F1-M03"), None),
            ("Waterline", Some("F1-M06"), None),
            ("The Archive Key", None, Some("F1-M10")),
        ]
    );
}

#[test]
fn the_ron_writer_of_these_tests_round_trips() {
    // The broken-campaign tests go through `to_ron`; it must not change a good campaign.
    let c = shipped();
    assert_eq!(Campaign::from_ron(&to_ron(&c)).unwrap(), c);
}

#[test]
fn an_empty_mission_list_is_refused() {
    let mut c = shipped();
    c.missions.clear();
    c.interludes.clear();
    assert_eq!(parse_err(&c), "the campaign has no missions");
}

#[test]
fn a_duplicate_id_is_refused() {
    let mut c = shipped();
    c.missions[1].id = "F1-M01".into();
    assert_eq!(parse_err(&c), "mission id F1-M01 appears twice");
}

#[test]
fn a_bad_id_format_is_refused() {
    for bad in ["F1-M3", "f1-m03", "F1M03", "F1-M003", "X1-M03"] {
        let mut c = shipped();
        c.missions[2].id = bad.into();
        assert_eq!(
            parse_err(&c),
            format!("mission id `{bad}` is not of the form F<faction>-M<nn> (for example F1-M03)")
        );
    }
}

#[test]
fn a_wrong_faction_digit_or_position_is_refused() {
    let mut c = shipped();
    c.missions[2].id = "F2-M03".into();
    assert_eq!(
        parse_err(&c),
        "mission F2-M03 has faction digit 2, the campaign's faction is 1"
    );
    let mut c = shipped();
    c.missions.swap(0, 1);
    assert_eq!(
        parse_err(&c),
        "mission F1-M02 stands at position 1; ids must run F1-M01, M02, ... in order"
    );
}

#[test]
fn an_unknown_unlock_kind_is_refused() {
    let mut c = shipped();
    c.missions[0].unlocks.push("laser_cannon".into());
    assert_eq!(
        message(check(&c)),
        "mission F1-M01 unlocks: unknown kind `laser_cannon` (not in unit_defs.ron)"
    );
    let mut c = shipped();
    c.start_roster.push("laser_cannon".into());
    assert_eq!(
        message(check(&c)),
        "start_roster: unknown kind `laser_cannon` (not in unit_defs.ron)"
    );
}

#[test]
fn a_kind_of_the_other_faction_is_refused() {
    let mut c = shipped();
    c.missions[0].unlocks.push("medic".into()); // Veyran only
    assert_eq!(
        message(check(&c)),
        "mission F1-M01 unlocks: kind `medic` is not open to Meridian"
    );
}

#[test]
fn a_planned_unlock_is_not_checked_against_the_definitions() {
    let mut c = shipped();
    c.missions[4].planned_unlocks.push("laser_cannon".into());
    check(&c).unwrap();
    // ... but it is never part of a roster, and it cannot also be an unlock.
    assert!(!roster_for(&c, &UnitDefs::embedded(), 9).contains(&"laser_cannon".to_string()));
    c.missions[4]
        .planned_unlocks
        .push("decoy_emplacement".into());
    assert_eq!(
        parse_err(&c),
        "mission F1-M05: `decoy_emplacement` is both in unlocks and in planned_unlocks"
    );
}

#[test]
fn an_interlude_pointing_to_an_unknown_mission_is_refused() {
    let mut c = shipped();
    c.interludes[0].after = Some("F1-M11".into());
    assert_eq!(
        parse_err(&c),
        "interlude `The Missing Manifest` refers to unknown mission F1-M11"
    );
    let mut c = shipped();
    c.interludes[2].before = Some("F2-M10".into());
    assert_eq!(
        parse_err(&c),
        "interlude `The Archive Key` refers to unknown mission F2-M10"
    );
}

#[test]
fn an_interlude_needs_exactly_one_of_after_and_before() {
    let mut c = shipped();
    c.interludes[0].before = Some("F1-M04".into());
    assert_eq!(
        parse_err(&c),
        "interlude `The Missing Manifest` must have exactly one of `after` and `before`"
    );
    c.interludes[0] = Interlude {
        title: "The Missing Manifest".into(),
        after: None,
        before: None,
        script: None,
    };
    assert_eq!(
        parse_err(&c),
        "interlude `The Missing Manifest` must have exactly one of `after` and `before`"
    );
}

#[test]
fn a_missing_briefing_file_is_refused() {
    let mut c = shipped();
    c.missions[3].briefing = "content/briefings/F1-M99.fountain".into();
    assert_eq!(
        message(check(&c)),
        "mission F1-M04: briefing file `content/briefings/F1-M99.fountain` does not exist"
    );
    let mut c = shipped();
    c.missions[3].briefing = "../outside.fountain".into();
    assert_eq!(
        parse_err(&c),
        "mission F1-M04 briefing `../outside.fountain` must be a relative path under the root without `..`"
    );
}

#[test]
fn a_missing_interlude_script_is_refused() {
    let mut c = shipped();
    c.interludes[1].script = Some("content/briefings/nowhere.fountain".into());
    assert_eq!(
        message(check(&c)),
        "interlude `Waterline`: script file `content/briefings/nowhere.fountain` does not exist"
    );
}

#[test]
fn a_mission_path_must_exist_and_load() {
    // A real match file is a mission: accepted. (A stand-in until F1 mission files exist.)
    let mut c = shipped();
    c.missions[0].mission = Some("assets/matches/m1.ron".into());
    check(&c).unwrap();
    // A file that is not a mission: refused with the loader's message.
    let mut c = shipped();
    c.missions[0].mission = Some("assets/config/sim.ron".into());
    let m = message(check(&c));
    assert!(
        m.starts_with(
            "mission F1-M01: mission file `assets/config/sim.ron` does not load: mission file: "
        ),
        "{m}"
    );
    // A file that does not exist.
    let mut c = shipped();
    c.missions[0].mission = Some("assets/matches/nope.ron".into());
    let m = message(check(&c));
    assert!(
        m.starts_with("mission F1-M01: mission file `assets/matches/nope.ron` cannot be read: "),
        "{m}"
    );
    // A path outside assets/.
    let mut c = shipped();
    c.missions[0].mission = Some("content/campaign.md".into());
    assert_eq!(
        parse_err(&c),
        "mission F1-M01 mission file `content/campaign.md` must lie under assets/"
    );
}

#[test]
fn doubles_and_empty_names_are_refused() {
    let mut c = shipped();
    c.missions[0].unlocks.push("barracks".into());
    assert_eq!(
        parse_err(&c),
        "mission F1-M01 unlocks lists `barracks` twice"
    );
    let mut c = shipped();
    c.start_roster.push("construction_center".into());
    assert_eq!(
        parse_err(&c),
        "start_roster lists `construction_center` twice"
    );
    let mut c = shipped();
    c.missions[0].title = "  ".into();
    assert_eq!(parse_err(&c), "mission F1-M01 title is empty");
}

#[test]
fn the_roster_grows_mission_by_mission() {
    let c = shipped();
    let defs = UnitDefs::embedded();
    // Unlocks apply during their mission: index 0 already holds M01's row.
    assert_eq!(
        roster_for(&c, &defs, 0),
        [
            "barracks",
            "construction_center",
            "harvester",
            "power_plant",
            "refinery",
            "rifleman"
        ]
    );
    assert!(!roster_for(&c, &defs, 0).contains(&"engineer".to_string()));
    assert!(roster_for(&c, &defs, 1).contains(&"engineer".to_string()));
    assert!(!roster_for(&c, &defs, 6).contains(&"radar".to_string()));
    assert!(roster_for(&c, &defs, 7).contains(&"radar".to_string()));
    // Sorted, without doubles, and each step only adds.
    let mut previous = Vec::new();
    for i in 0..=10 {
        let r = roster_for(&c, &defs, i);
        let mut sorted = r.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(r, sorted, "index {i}");
        assert!(previous.iter().all(|k| r.contains(k)), "index {i}");
        previous = r;
    }
}

#[test]
fn a_repeated_unlock_in_two_missions_is_listed_once() {
    let mut c = shipped();
    c.missions[1].unlocks.push("barracks".into());
    let r = roster_for(&c, &UnitDefs::embedded(), 1);
    assert_eq!(r.iter().filter(|k| *k == "barracks").count(), 1);
}

#[test]
fn the_full_roster_flag_gives_every_kind_of_the_faction() {
    let c = shipped();
    let defs = UnitDefs::embedded();
    // Before the flag's mission, no full roster.
    let at_last = roster_for(&c, &defs, 8);
    assert!(!at_last.contains(&"ore_silo".to_string()));
    assert!(at_last.contains(&"siege_artillery".to_string()));
    // From the flag's mission on: every Meridian kind (and no Veyran-only or neutral kind).
    let all = roster_for(&c, &defs, 9);
    let want: Vec<String> = {
        let mut v: Vec<String> = defs
            .units()
            .iter()
            .filter(|u| u.factions.contains(&c.faction))
            .map(|u| u.id.clone())
            .collect();
        v.sort();
        v
    };
    assert_eq!(all, want);
    assert!(all.contains(&"ore_silo".to_string()));
    assert!(all.contains(&"sniper".to_string()));
    assert!(!all.contains(&"medic".to_string()));
    assert!(!all.contains(&"civilian".to_string()));
    // An index past the end is the same as the end.
    assert_eq!(roster_for(&c, &defs, 99), all);
}

// ---- the table of content/units.md --------------------------------------------------------------

/// The campaign mission after which `content/units.md` unlocks each buildable structure; the same numbers
/// as `UNLOCKED_AFTER` in `tests/buildings.rs` (kept in step by `the_table_is_the_one_of_buildings_rs`).
const UNLOCKED_AFTER: &[(&str, usize)] = &[
    ("power_plant", 1),
    ("barracks", 1),
    ("refinery", 1),
    ("vehicle_factory", 3),
    ("defence_tower", 4),
    ("fortified_bunker", 4),
    ("decoy_emplacement", 5),
    ("shipyard", 6),
    ("radar", 8),
    ("advanced_defences", 9),
];

fn mission_of(c: &Campaign, kind: &str) -> Option<usize> {
    c.missions
        .iter()
        .position(|m| m.unlocks.iter().any(|k| k == kind))
        .map(|i| i + 1)
}

#[test]
fn the_table_is_the_one_of_buildings_rs() {
    let text = std::fs::read_to_string(root().join("crates/sf_data/tests/buildings.rs")).unwrap();
    let start = text.find("const UNLOCKED_AFTER").unwrap();
    let block = &text[start..text[start..].find("];").unwrap() + start];
    let mut theirs: Vec<(String, usize)> = Vec::new();
    for line in block.lines().filter(|l| l.trim_start().starts_with("(\"")) {
        let inner = line.trim().trim_start_matches('(').trim_end_matches("),");
        let (id, n) = inner.split_once(',').unwrap();
        theirs.push((id.trim_matches('"').to_string(), n.trim().parse().unwrap()));
    }
    let ours: Vec<(String, usize)> = UNLOCKED_AFTER
        .iter()
        .map(|&(k, n)| (k.to_string(), n))
        .collect();
    assert_eq!(theirs, ours);
}

#[test]
fn f1_unlocks_the_structures_of_the_tech_tree_at_the_right_mission() {
    let c = shipped();
    let defs = UnitDefs::embedded();
    let table_has = |k: &str| UNLOCKED_AFTER.iter().any(|(i, _)| *i == k);
    for &(kind, n) in UNLOCKED_AFTER {
        let open_to_us = defs.unit(kind).unwrap().factions.contains(&c.faction);
        if open_to_us {
            assert_eq!(mission_of(&c, kind), Some(n), "{kind}");
        } else {
            assert_eq!(mission_of(&c, kind), None, "{kind} is not a Meridian kind");
        }
    }
    // Every structure F1 unlocks before M10 is in the table.
    for (i, m) in c.missions.iter().enumerate().take(9) {
        for k in &m.unlocks {
            let def = defs.unit(k).unwrap();
            if def.category == sf_data::units::Category::Structure {
                assert!(
                    table_has(k),
                    "M{:02}: structure {k} is not in the table",
                    i + 1
                );
            }
        }
    }
}

#[test]
fn every_unlocked_kind_has_its_prerequisites_in_the_same_roster() {
    let c = shipped();
    let defs = UnitDefs::embedded();
    for i in 0..c.missions.len() {
        let roster = roster_for(&c, &defs, i);
        for k in &roster {
            let def = defs.unit(k).unwrap();
            let mut needs: Vec<&String> = def.requires.iter().collect();
            if let Some(b) = &def.building {
                needs.extend(b.requires.iter());
            }
            for r in needs {
                assert!(
                    roster.contains(r),
                    "M{:02}: {k} needs {r}, which is not buildable then",
                    i + 1
                );
            }
        }
    }
}

// ---- every check has its own message ------------------------------------------------------------

#[test]
fn the_limits_are_refused() {
    let mut c = shipped();
    let m = c.missions[0].clone();
    c.missions = vec![m; 100];
    assert_eq!(parse_err(&c), "more than 99 missions");
    let mut c = shipped();
    let it = c.interludes[0].clone();
    c.interludes = vec![it; 65];
    assert_eq!(parse_err(&c), "more than 64 interludes");
    let mut c = shipped();
    c.title = "x".repeat(81);
    assert_eq!(parse_err(&c), "campaign title is longer than 80 characters");
    let mut c = shipped();
    c.missions[0].title = "x".repeat(81);
    assert_eq!(
        parse_err(&c),
        "mission F1-M01 title is longer than 80 characters"
    );
}

#[test]
fn faction_id_and_title_of_the_campaign_are_checked() {
    let mut c = shipped();
    c.faction = sf_data::units::Faction::Neutral;
    assert_eq!(parse_err(&c), "faction must be Meridian or Veyran");
    let mut c = shipped();
    c.id = String::new();
    assert_eq!(parse_err(&c), "campaign id is empty");
    let mut c = shipped();
    c.title = " ".into();
    assert_eq!(parse_err(&c), "campaign title is empty");
}

#[test]
fn name_lists_are_checked() {
    let mut c = shipped();
    c.missions[0].unlocks.push(String::new());
    assert_eq!(parse_err(&c), "mission F1-M01 unlocks has an empty name");
    let mut c = shipped();
    c.missions[0].planned_unlocks = vec!["x".into(), "x".into()];
    assert_eq!(
        parse_err(&c),
        "mission F1-M01 planned_unlocks lists `x` twice"
    );
    let mut c = shipped();
    c.interludes[0].title = String::new();
    assert_eq!(parse_err(&c), "interlude 0 title is empty");
}

#[test]
fn the_path_rules_each_have_a_message() {
    let rule = |what: &str, p: &str| {
        format!("{what} `{p}` must be a relative path under the root without `..`")
    };
    for bad in ["", "/etc/x", "a\\b", "a/../b"] {
        let mut c = shipped();
        c.missions[1].briefing = bad.into();
        assert_eq!(
            parse_err(&c),
            rule("mission F1-M02 briefing", bad),
            "{bad:?}"
        );
        let mut c = shipped();
        c.missions[1].mission = Some(bad.into());
        assert_eq!(
            parse_err(&c),
            rule("mission F1-M02 mission file", bad),
            "{bad:?}"
        );
        let mut c = shipped();
        c.interludes[0].script = Some(bad.into());
        assert_eq!(
            parse_err(&c),
            rule("interlude `The Missing Manifest` script", bad),
            "{bad:?}"
        );
    }
}

#[test]
fn a_start_roster_kind_of_another_faction_is_refused() {
    let mut c = shipped();
    c.start_roster.push("medic".into());
    assert_eq!(
        message(check(&c)),
        "start_roster: kind `medic` is not open to Meridian"
    );
}

#[test]
fn an_unknown_field_is_refused_with_its_name() {
    let text = std::fs::read_to_string(root().join("assets/campaigns/f1.ron")).unwrap();
    let top = text.replacen("faction: Meridian,", "faction: Meridian, choices: [],", 1);
    let e = Campaign::from_ron(&top).unwrap_err().0;
    assert!(
        e.contains("Unexpected field named `choices` in `Campaign`"),
        "{e}"
    );
    let mission = text.replacen("mission: None,", "mission: None, branch: 1,", 1);
    let e = Campaign::from_ron(&mission).unwrap_err().0;
    assert!(
        e.contains("Unexpected field named `branch` in `CampaignMission`"),
        "{e}"
    );
    let interlude = text.replacen(
        "(title: \"Waterline\",",
        "(title: \"Waterline\", mood: 1,",
        1,
    );
    let e = Campaign::from_ron(&interlude).unwrap_err().0;
    assert!(
        e.contains("Unexpected field named `mood` in `Interlude`"),
        "{e}"
    );
}
