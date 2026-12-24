//! The map choice through the real runner (WP15.1b-2, docs/rules/menus.md "The map choice"). Runners are built as
//! in `save_tests.rs` (no window, the sim stepped by hand); the frame's own call (`apply_to_game`) is made by hand.

use std::time::Duration;

use sf_sim::Tick;

use super::save_tests::runner;
use super::*;
use crate::menu::{Change, Event, Item, Outcome, Screen};

const WAIT: Duration = Duration::from_secs(120);

/// The levels the start is compared at: the lowest and the highest, which differ in the AI profile and in the
/// income bonus.
const LEVELS: [&str; 2] = ["easy", "unfair"];

fn listed() -> Vec<crate::map_list::MapRow> {
    let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
    crate::map_list::read_list(&assets)
}

/// The checksum after 40 more ticks, and the tick it was taken at.
fn checksum_after_40(r: &Runner) -> (u64, Tick) {
    let target = Tick(r.sim.latest().tick().0 + 40);
    r.sim.advance(40);
    let snap = r.sim.wait_for_tick(target, WAIT).expect("ticks run");
    (snap.checksum().expect("a checksum"), snap.tick())
}

/// "Start" of the setup screen is the match `--match <file> --ai <level>`: the options are the same and so is the
/// checksum at tick 40, for every listed map at two levels, from the start menu's unplayed scene.
#[test]
fn starting_a_listed_map_is_the_same_match_as_the_command_line() {
    let rows = listed();
    assert!(rows.iter().all(|r| r.is_ready()), "{rows:?}");
    for (i, row) in rows.iter().enumerate() {
        for level in LEVELS {
            let mut menu = runner("--menu start");
            assert!(menu.pristine);
            menu.apply_to_game(vec![Outcome::ListMaps]);
            assert_eq!(menu.menu.map_rows(), rows.as_slice());
            let left = menu.apply_to_game(vec![Outcome::StartSkirmish { map: i, level }]);
            assert!(left.is_empty());
            let flag = runner(&format!("--match {} --ai {level}", row.match_file));
            let at = format!("{} at {level}", row.id);
            assert_eq!(menu.options.scene, Scene::Match, "{at}");
            assert_eq!(menu.options.match_file, flag.options.match_file, "{at}");
            assert_eq!(menu.options.ai_level, flag.options.ai_level, "{at}");
            assert!(!menu.pristine && !menu.options.menu, "{at}");
            assert_eq!(checksum_after_40(&menu), checksum_after_40(&flag), "{at}");
        }
    }
}

/// The same from a pristine scene that already is the file asked for (`--menu start --match m2_ai --ai easy`): it is
/// started as it stands and still equals the command line; and another level or another map builds anew.
#[test]
fn a_pristine_scene_is_reused_only_for_the_map_and_level_asked_for() {
    let rows = listed();
    let second = rows
        .iter()
        .position(|r| r.match_file == "m2_ai")
        .expect("m2 is listed");
    let mut same = runner("--menu start --match m2_ai --ai easy");
    same.apply_to_game(vec![Outcome::ListMaps]);
    same.apply_to_game(vec![Outcome::StartSkirmish {
        map: second,
        level: "easy",
    }]);
    let flag = runner("--match m2_ai --ai easy");
    assert_eq!(checksum_after_40(&same), checksum_after_40(&flag));
    // Another map from a pristine m2 scene is that map, not the one that stood there.
    let first = rows
        .iter()
        .position(|r| r.match_file == "m1_ai")
        .expect("m1 is listed");
    let mut other = runner("--menu start --match m2_ai --ai easy");
    other.apply_to_game(vec![Outcome::ListMaps]);
    other.apply_to_game(vec![Outcome::StartSkirmish {
        map: first,
        level: "easy",
    }]);
    assert_eq!(other.options.match_file, Some(Some(PathBuf::from("m1_ai"))));
    assert_eq!(
        checksum_after_40(&other),
        checksum_after_40(&runner("--match m1_ai --ai easy"))
    );
}

/// The whole way by clicks: "Match against the computer" opens the setup screen and asks for the list; Choose and
/// Start play that map at the level on the screen; Back and Esc return one level; the choice is saved at once; a
/// restart keeps the map and the level.
#[test]
fn the_setup_screen_by_clicks_starts_the_chosen_map() {
    let dir = std::env::temp_dir().join(format!("sf_map_choice_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("settings.ron");
    let mut r = runner("--menu start");
    r.store = crate::settings::Store::new(Some(file.clone()));
    r.menu.open_start();

    let outs = r.menu.handle(Event::Click(Item::StartAiMatch));
    assert_eq!(outs, [Outcome::ListMaps]);
    assert_eq!(r.menu.screen(), Some(Screen::Skirmish));
    r.apply_to_game(outs);
    assert!(r.menu.map_rows().len() >= 2);
    // Back and Esc each return one level, to the start menu.
    assert!(r.menu.handle(Event::Click(Item::Back)).is_empty());
    assert_eq!(r.menu.screen(), Some(Screen::Start));
    let outs = r.menu.handle(Event::Click(Item::StartAiMatch));
    r.apply_to_game(outs);
    assert!(r.menu.handle(Event::Escape).is_empty());
    assert_eq!(r.menu.screen(), Some(Screen::Start));

    // Choose the second map, then Start.
    let outs = r.menu.handle(Event::Click(Item::StartAiMatch));
    r.apply_to_game(outs);
    let second = r
        .menu
        .map_rows()
        .iter()
        .position(|row| row.match_file == "m2_ai")
        .unwrap();
    let outs = r.menu.handle(Event::Click(Item::PickMap(second)));
    assert_eq!(outs, [Outcome::Changed(Change::SkirmishMap)]);
    assert!(r.apply_change_without_window(Change::SkirmishMap));
    let text = std::fs::read_to_string(&file).expect("saved at once");
    assert!(text.contains("m2"), "{text}");
    let level = r.menu.ai_level();
    let outs = r.menu.handle(Event::Click(Item::StartSkirmish));
    assert_eq!(outs, [Outcome::StartSkirmish { map: second, level }]);
    assert!(!r.menu.is_open());
    r.apply_to_game(outs);
    assert_eq!(r.options.match_file, Some(Some(PathBuf::from("m2_ai"))));
    assert_eq!(r.options.ai_level.as_deref(), Some(level));
    // A restart is the same map at the same level.
    r.apply_to_game(vec![Outcome::Restart]);
    assert_eq!(r.options.match_file, Some(Some(PathBuf::from("m2_ai"))));
    assert_eq!(r.options.ai_level.as_deref(), Some(level));
    std::fs::remove_dir_all(&dir).ok();
}

/// A start for a row that is gone or cannot be played starts nothing and leaves the scene as it was.
#[test]
fn a_start_for_a_row_that_does_not_exist_starts_nothing() {
    let mut r = runner("--menu start");
    r.apply_to_game(vec![Outcome::ListMaps]);
    let before = r.options.clone();
    r.apply_to_game(vec![Outcome::StartSkirmish {
        map: 999,
        level: "easy",
    }]);
    assert_eq!(r.options.match_file, before.match_file);
    assert!(r.pristine);
}

/// A match that cannot be built after all (its file is gone since the list was read) brings the start menu back and
/// says so there, without a path.
#[test]
fn a_start_that_fails_says_so_on_the_start_menu() {
    let mut r = runner("--menu start");
    r.menu.open_start();
    let outs = r.menu.handle(Event::Click(Item::StartAiMatch));
    r.apply_to_game(outs);
    let mut rows = r.menu.map_rows().to_vec();
    rows[0].match_file = "no_such_match".into();
    r.menu.set_map_rows(rows);
    let outs = r.menu.handle(Event::Click(Item::StartSkirmish));
    assert_eq!(outs.len(), 1);
    r.apply_to_game(outs);
    assert_eq!(r.menu.screen(), Some(Screen::Start));
    let fit = crate::menu::Fit {
        rows: 12,
        columns: 2,
    };
    let notice = r.menu.model(fit).unwrap().notice.expect("a line");
    assert_eq!(
        (notice.text.as_str(), notice.warn),
        ("This map cannot be played", true)
    );
}

/// Saving, loading and watching keep the map for a listed map other than `m1`: the save of `m2_ai` loaded from the
/// list plays on as the match that was never saved, and watched from the start it proves itself.
#[test]
fn a_save_of_another_listed_map_loads_and_watches_as_that_map() {
    use super::quick_save_tests::{click, dir, game, open_list, saves_at};
    use super::save_tests::step_to;
    let d = dir("map_choice_m2");
    let mut r = game("--match m2_ai --ai easy", &d, 0);
    saves_at(&mut r, &[100]);
    step_to(&mut r, 140);
    let played = r.sim.latest().checksum().expect("a checksum");
    open_list(&mut r);
    let rows = r.menu.save_rows();
    assert_eq!(rows[0].info.as_ref().unwrap().match_stem(), "m2_ai");
    click(&mut r, Item::LoadRow(0));
    assert!(!r.menu.is_open());
    step_to(&mut r, 140);
    assert_eq!(r.sim.latest().checksum(), Some(played), "loaded");
    open_list(&mut r);
    click(&mut r, Item::WatchRow(0));
    assert!(r.replay.is_some());
    r.sim.start();
    step_to(&mut r, 100);
    assert_eq!(
        r.poll_replay(),
        Some(crate::sim_thread::ReplayVerdict::Proven),
        "watched"
    );
}
