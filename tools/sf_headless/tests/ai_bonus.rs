//! WP9.4b-2, the income bonus of the unfair level in the headless worlds (`docs/rules/ai.md`, "The unfair level
//! (WP9.4b-2)"): the bonus of `assets/config/ai_bonus.ron` follows the profile on each computer seat into the
//! world of a recorded game (`scenario::game::configure`, with `game.ai_level`) and into the worlds of the
//! tournament, whichever start site a seat has. Level 0 leaves the world as it was.

mod common;

use std::path::{Path, PathBuf};

use common::TempDir;
use sf_headless::run::{RunOptions, SavePoint, replay_log, resume, run_full, run_saving};
use sf_headless::savefile::{self, Identity};
use sf_headless::scenario::{GameSpec, Scenario, render_recording};
use sf_headless::tournament::{load_setup_with, prepare_sited};
use sf_sim::{PlayerId, Tick};

/// The permille of the unfair level in the shipped `ai_bonus.ron`, as a literal (`sf_data::ai_bonus` pins the
/// file; this is what the worlds must get).
const UNFAIR: u32 = 250;
/// The length of the recorded games, in ticks.
const TICKS: u64 = 40;

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn duel_path() -> PathBuf {
    assets().join("matches/m1_duel.ron")
}

fn words(list: &[&str]) -> [String; 2] {
    [list[0].to_owned(), list[1].to_owned()]
}

/// The world of a recorded game of `m1_ai` at `level`, as a scenario file `sf_headless` loads.
fn recorded(dir: &TempDir, level: Option<&str>) -> (String, Scenario) {
    let game = GameSpec {
        assets: assets()
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        match_path: "matches/m1_ai.ron".into(),
        speed_raw: 98_304,
        ai_level: level.map(str::to_owned),
        props: None,
    };
    let text = render_recording("bonus", 7, (96, 96), &game, TICKS, &[]).unwrap();
    let path = dir.join(&format!("{}.ron", level.unwrap_or("file")));
    std::fs::write(&path, &text).unwrap();
    (text, Scenario::load(&path).unwrap())
}

/// A record made at a level carries it and its world has the level's bonus on the computer seat (player 1 of
/// `m1_ai`) and none on the human; a record with no level has the file's profile (normal) and reads and writes as
/// every record did before: no `ai_level` key at all.
#[test]
fn a_record_at_a_level_builds_the_world_with_its_income_bonus() {
    let dir = TempDir::new("ai_bonus_record");
    let bonus = |s: &Scenario| {
        let w = s.build_fresh_world().unwrap();
        (
            w.income_bonus(PlayerId(0)),
            w.income_bonus(PlayerId(1)),
            w.rules_digest(),
        )
    };
    let (text, none) = recorded(&dir, None);
    assert!(!text.contains("ai_level"), "an old-form record: {text}");
    let none = bonus(&none);
    assert_eq!((none.0, none.1), (0, 0));
    for level in ["easy", "normal", "hard"] {
        let (text, s) = recorded(&dir, Some(level));
        assert!(
            text.contains(&format!("ai_level:Some(\"{level}\")")),
            "{text}"
        );
        let got = bonus(&s);
        assert_eq!((got.0, got.1), (0, 0), "{level}");
        assert_eq!(
            got.2, none.2,
            "{level}: no bonus, the rules digest of the file's own"
        );
    }
    let (text, s) = recorded(&dir, Some("unfair"));
    assert!(text.contains("ai_level:Some(\"unfair\")"), "{text}");
    let got = bonus(&s);
    assert_eq!((got.0, got.1), (0, UNFAIR));
    assert_ne!(got.2, none.2, "the bonus is part of the rules digest");
    // The built world after its first tick (what the game's sim thread starts with) has it too.
    assert_eq!(s.build_world().unwrap().income_bonus(PlayerId(1)), UNFAIR);
}

/// WP11.14g: a record carries the number of its match's props and loads with it; the same record without the number (as
/// every record of `m1_ai` from before the map had props) or with another one is refused, and the message says why. The
/// record of a match without props has no such key, so the old ones of those matches read as they did.
#[test]
fn a_record_of_other_props_is_refused_by_name() {
    let dir = TempDir::new("record_props");
    let (text, s) = recorded(&dir, None);
    let digest = s.game.as_ref().unwrap().props.expect("m1_ai has props");
    let key = format!(",props:Some({digest})");
    assert!(text.contains(&key), "{text}");
    for (other, says) in [
        (String::new(), "it was made without any"),
        (format!(",props:Some({})", digest ^ 1), "are not the ones"),
    ] {
        let path = dir.join("other.ron");
        std::fs::write(&path, text.replace(&key, &other)).unwrap();
        let e = Scenario::load(&path).unwrap_err().to_string();
        assert!(e.contains(says) && e.contains("another game"), "{e}");
    }
    let bare = GameSpec {
        assets: assets().to_string_lossy().into_owned(),
        match_path: "matches/m1_duel.ron".into(),
        speed_raw: 98_304,
        ai_level: None,
        props: None,
    };
    let text = render_recording("bare", 7, (96, 96), &bare, TICKS, &[]).unwrap();
    assert!(!text.contains("props"), "{text}");
    let path = dir.join("bare.ron");
    std::fs::write(&path, &text).unwrap();
    assert_eq!(Scenario::load(&path).unwrap().game.unwrap().props, None);
}

/// `--profiles A,B`: the bonus of the profile on a seat goes with that seat, on either start site (the tournament
/// swaps the start objects and keeps the controller, the credits and the bonus with the seat).
#[test]
fn the_tournament_gives_the_bonus_to_the_seat_with_the_unfair_profile_on_either_site() {
    for (names, want) in [
        (["unfair", "hard"], [UNFAIR, 0]),
        (["hard", "unfair"], [0, UNFAIR]),
        (["hard", "normal"], [0, 0]),
        (["unfair", "unfair"], [UNFAIR, UNFAIR]),
    ] {
        let setup = load_setup_with(&assets(), &duel_path(), Some(&words(&names))).unwrap();
        for swapped in [false, true] {
            let factions = setup.file_factions();
            let p = prepare_sited(&setup, factions, swapped, 1, 2).unwrap();
            let got = [PlayerId(0), PlayerId(1)].map(|id| p.world.income_bonus(id));
            assert_eq!(got, want, "{names:?}, sites swapped: {swapped}");
        }
    }
    // The profile file of the level exists and the AI made from it is the level's.
    let setup =
        load_setup_with(&assets(), &duel_path(), Some(&words(&["unfair", "hard"]))).unwrap();
    assert_eq!(setup.profile_names(), ["unfair", "hard"]);
}

/// The round trip of a game at the unfair level through the save file (`docs/rules/save.md`, "WP9.4b-2"): a save
/// taken mid-game loads onto a fresh world of the same record, its replay reaches the saved checksum and the
/// resumed run ends where the plain run ends. A save of a game without the bonus does not load onto the unfair
/// world (`SaveError::Rules`, the bonus is in the rules digest), and the other way round.
#[test]
fn a_game_at_the_unfair_level_saves_loads_replays_and_resumes() {
    let dir = TempDir::new("ai_bonus_save");
    let (_, unfair) = recorded(&dir, Some("unfair"));
    let (_, plain) = recorded(&dir, None);
    let options = RunOptions::for_scenario(&unfair);
    let end = run_full(&unfair, &options).unwrap().outcome.final_checksum;

    let save = |scenario: &Scenario, at: u64| {
        let fresh = scenario.build_fresh_world().unwrap();
        let identity = Identity::of_scenario(scenario, &fresh);
        let mut bytes = None;
        run_saving(
            scenario,
            &RunOptions {
                ticks: at + 1,
                every: 1000,
            },
            |p: SavePoint<'_>| {
                if p.world.tick().0 == at {
                    bytes = Some(savefile::write(&identity, p.world, p.ais, p.log).unwrap());
                }
            },
            |_, _| {},
        )
        .unwrap();
        bytes.unwrap()
    };
    let load = |scenario: &Scenario, bytes: &[u8]| {
        let fresh = scenario.build_fresh_world().unwrap();
        let identity = Identity::of_scenario(scenario, &fresh);
        savefile::load(bytes, &identity, fresh, scenario.ais.clone())
    };

    let bytes = save(&unfair, 20);
    let loaded = load(&unfair, &bytes).unwrap();
    let replayed = replay_log(&unfair, &loaded.log, Tick(20)).unwrap();
    assert_eq!(replayed.checksum(), loaded.header.checksum);
    let resumed = resume(&unfair, &options, loaded, |_| {}, |_, _| {}).unwrap();
    assert_eq!(resumed.outcome.final_checksum, end);
    // The rules digest tells the two worlds apart: neither save loads onto the other's world.
    assert!(
        load(&plain, &bytes).is_err(),
        "an unfair save onto a plain world"
    );
    let plain_bytes = save(&plain, 20);
    assert!(
        load(&unfair, &plain_bytes).is_err(),
        "a plain save onto an unfair world"
    );
    assert!(load(&plain, &plain_bytes).is_ok());
}
