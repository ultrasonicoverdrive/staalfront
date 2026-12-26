use super::*;
use sf_data::sidebar_look::SidebarLook;
use sf_data::units::Faction;
use sf_sim::{BuildSpeed, Kind};

use crate::sidebar::{Situation, Tab, model};

fn mission(roster: &str) -> MissionDef {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let text = std::fs::read_to_string(root.join("missions/f1_m01.ron")).unwrap();
    let shipped = r#"roster: ["power_plant", "barracks", "refinery", "rifleman", "harvester"]"#;
    assert_eq!(text.matches(shipped).count(), 1);
    MissionDef::from_ron(&text.replace(shipped, &format!("roster: [{roster}]"))).unwrap()
}

fn offered(roster: &str) -> (UnitDefs, BuildMode, Catalog) {
    let defs = UnitDefs::embedded();
    let mut build = BuildMode::for_faction(&defs, Faction::Meridian);
    let look = SidebarLook::embedded();
    let mut catalog = Catalog::build(&defs, Faction::Meridian, &look, BuildSpeed::FULL);
    restrict(&mission(roster), &defs, &mut build, &mut catalog);
    (defs, build, catalog)
}

fn ids(catalog: &Catalog) -> Vec<&str> {
    catalog.entries().iter().map(|e| e.id.as_str()).collect()
}

/// The roster is all that the tabs, the build key and the command buttons have; a role outside it cannot be chosen
/// and still has its name.
#[test]
fn only_the_roster_is_on_offer() {
    let names = r#""power_plant", "barracks", "refinery", "rifleman", "harvester""#;
    let (defs, mut build, catalog) = offered(names);
    let kind = |id: &str| Kind(defs.kind_of(id).unwrap());
    let mut have = ids(&catalog);
    have.sort_unstable();
    let wanted = [
        "barracks",
        "harvester",
        "power_plant",
        "refinery",
        "rifleman",
    ];
    assert_eq!(have, wanted);
    let mut keyed = Vec::new();
    for _ in 0..4 {
        build.cycle();
        keyed.extend(build.chosen().map(|c| c.id.clone()));
    }
    keyed.sort_unstable();
    assert_eq!(keyed, ["barracks", "power_plant", "refinery"], "then none");
    assert!(!build.choose("vehicle_factory") && !build.choose_kind(kind("vehicle_factory")));
    assert!(catalog.offers(kind("rifleman")) && !catalog.offers(kind("rocket_trooper")));
    assert_eq!(catalog.name_of(kind("vehicle_factory")), "vehicle factory");
}

/// An empty roster takes nothing away.
#[test]
fn without_a_roster_everything_is_on_offer() {
    let (defs, build, catalog) = offered("");
    let look = SidebarLook::embedded();
    let all = Catalog::build(&defs, Faction::Meridian, &look, BuildSpeed::FULL);
    assert_eq!(catalog, all);
    let plain = BuildMode::for_faction(&defs, Faction::Meridian);
    assert_eq!(build.choices(), plain.choices());
}

/// An empty tab says "needs a barracks" only when the mission lets the player build one.
#[test]
fn a_tab_the_mission_has_nothing_for_says_so() {
    let look = SidebarLook::embedded();
    let hints = |roster: &str| {
        let (_, _, catalog) = offered(roster);
        let sit = Situation::default();
        Tab::ALL.map(|tab| {
            let hint = model(&catalog, &sit, tab, None, None, &look).empty_hint;
            hint.expect("nothing stands, so every tab is empty")
        })
    };
    let (anchor, barracks, factory) = (
        "Needs a construction centre",
        "Needs a barracks",
        "Needs a vehicle factory",
    );
    let not = "Not in this mission";
    let shipped = r#""power_plant", "barracks", "refinery", "rifleman", "harvester""#;
    assert_eq!(hints(shipped), [anchor, barracks, not, not]);
    // The factory without anything to build in it is nothing either.
    let tanks = r#""power_plant", "vehicle_factory", "barracks", "light_tank""#;
    assert_eq!(hints(tanks), [anchor, not, factory, not]);
    assert_eq!(hints(""), [anchor, barracks, factory, "Needs a shipyard"]);
}

/// A role the side of the player cannot have is refused when the match is loaded, with the name.
#[test]
fn a_roster_of_the_other_side_is_refused() {
    let defs = UnitDefs::embedded();
    let check = |roster: &str| {
        let local = crate::commands::LOCAL_PLAYER;
        crate::matchplay::check(&mission(roster), &defs, (64, 64), local)
    };
    assert_eq!(check(r#""rifleman""#), Ok(()));
    let e = check(r#""rifleman", "medic""#).unwrap_err();
    assert!(e.contains("roster") && e.contains("\"medic\""), "{e}");
}

/// F1-M02 has no base: nothing is on offer, and every tab says so.
#[test]
fn the_second_mission_offers_nothing_to_build() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let text = std::fs::read_to_string(root.join("missions/f1_m02.ron")).unwrap();
    let def = MissionDef::from_ron(&text).unwrap();
    let defs = UnitDefs::embedded();
    let look = SidebarLook::embedded();
    let mut build = BuildMode::for_faction(&defs, Faction::Meridian);
    let mut catalog = Catalog::build(&defs, Faction::Meridian, &look, BuildSpeed::FULL);
    restrict(&def, &defs, &mut build, &mut catalog);
    build.cycle();
    assert!(build.chosen().is_none(), "the build key has nothing");
    let sit = Situation::default();
    for tab in Tab::ALL {
        let view = model(&catalog, &sit, tab, None, None, &look);
        assert_eq!(view.empty_hint.as_deref(), Some("Not in this mission"));
    }
    let local = crate::commands::LOCAL_PLAYER;
    assert_eq!(
        crate::matchplay::check(&def, &defs, (64, 64), local),
        Ok(())
    );
}
