//! WP10.5a: the campaign format. The shipped Meridian file loads and checks, and every check has a broken
//! in-memory campaign with its own message.

use std::path::{Path, PathBuf};

use sf_data::campaign::{Campaign, CampaignError, Interlude, roster_after};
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
            "(id: {:?}, title: {:?}, mission: {}, briefing: {:?}, unlocks: {}, planned_unlocks: {}, full_roster: {}),",
            m.id,
            m.title,
            opt(&m.mission),
            m.briefing,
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
        assert_eq!(m.mission, None, "no F1 mission file exists yet");
    }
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
        &["power_plant", "barracks"],
        &["engineer", "scout"],
        &["repair_truck"],
        &["defence_tower"],
        &["decoy_emplacement"],
        &["amphibious_transport"],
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
    assert_eq!(
        c.start_roster,
        ["construction_center", "refinery", "harvester", "rifleman"]
    );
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
    assert!(!roster_after(&c, &UnitDefs::embedded(), 10).contains(&"laser_cannon".to_string()));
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
    // A real match file is a mission: accepted.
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
    c.start_roster.push("rifleman".into());
    assert_eq!(parse_err(&c), "start_roster lists `rifleman` twice");
    let mut c = shipped();
    c.missions[0].title = "  ".into();
    assert_eq!(parse_err(&c), "mission F1-M01 title is empty");
}

#[test]
fn an_unknown_field_is_refused() {
    let text = std::fs::read_to_string(root().join("assets/campaigns/f1.ron")).unwrap();
    let bad = text.replacen("faction: Meridian,", "faction: Meridian, choices: [],", 1);
    assert!(Campaign::from_ron(&bad).is_err());
}

#[test]
fn the_roster_grows_mission_by_mission() {
    let c = shipped();
    let defs = UnitDefs::embedded();
    let start = roster_after(&c, &defs, 0);
    assert_eq!(
        start,
        ["construction_center", "harvester", "refinery", "rifleman"]
    );
    let after1 = roster_after(&c, &defs, 1);
    assert_eq!(
        after1,
        [
            "barracks",
            "construction_center",
            "harvester",
            "power_plant",
            "refinery",
            "rifleman"
        ]
    );
    // Sorted, without doubles, and each step only adds.
    let mut previous = start;
    for i in 0..=10 {
        let r = roster_after(&c, &defs, i);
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
    let r = roster_after(&c, &UnitDefs::embedded(), 2);
    assert_eq!(r.iter().filter(|k| *k == "barracks").count(), 1);
}

#[test]
fn the_full_roster_flag_gives_every_kind_of_the_faction() {
    let c = shipped();
    let defs = UnitDefs::embedded();
    // Before the flag's mission is won, no full roster.
    let at_last = roster_after(&c, &defs, 9);
    assert!(!at_last.contains(&"light_tank".to_string()));
    assert!(at_last.contains(&"siege_artillery".to_string()));
    // After it: every Meridian kind (and no Veyran-only or neutral kind).
    let all = roster_after(&c, &defs, 10);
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
    assert!(all.contains(&"light_tank".to_string()));
    assert!(all.contains(&"sniper".to_string()));
    assert!(!all.contains(&"medic".to_string()));
    assert!(!all.contains(&"civilian".to_string()));
    // An index past the end is the same as the end.
    assert_eq!(roster_after(&c, &defs, 99), all);
}
