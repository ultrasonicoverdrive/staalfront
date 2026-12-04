//! Quick save, quick load and autosave through the real runner (WP13.3a, `docs/rules/save.md` "WP13.3a").
//! Runners are built as in `save_tests.rs` (no window, the sim stepped by hand); the frame's own calls
//! (`tick_autosave`, `poll_files`, `quick_keys`, `apply_to_game`) are made by hand.

use std::path::PathBuf;

use sf_headless::savefile;
use sf_sim::Tick;

use super::save_tests::{runner, step_to};
use super::*;
use crate::menu_look::MenuLook;
use crate::quick_save::{Autosave, Kind, SaveFiles};
use crate::settings::Settings;

/// A scratch directory of its own, removed when the test ends.
struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dir(name: &str) -> Dir {
    let d = std::env::temp_dir().join(format!("sf_game_quick_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Dir(d)
}

/// A match as the game plays it (started, not the start menu's unplayed scene), saving into `dir/saves`, with an
/// autosave every `minutes` minutes of game time (0 = off).
fn game(line: &str, dir: &Dir, minutes: u32) -> Runner {
    let mut r = runner(line);
    r.pristine = false;
    r.saves = Some(SaveFiles::in_dir(
        dir.0.join("saves"),
        &MenuLook::embedded().saves,
    ));
    r.menu.set_settings(Settings {
        autosave_minutes: minutes,
        ..Settings::default()
    });
    r
}

fn words() -> &'static crate::menu_look::Words {
    &MenuLook::embedded().words
}

/// Polls until every save asked for is written; returns how each went.
fn settle(r: &mut Runner) -> Vec<Result<SaveDone, String>> {
    let until = Instant::now() + Duration::from_secs(300);
    let mut done = Vec::new();
    while !r.pending_files.is_empty() {
        done.extend(r.poll_files());
        assert!(Instant::now() < until, "a save was not answered");
        std::thread::sleep(Duration::from_millis(1));
    }
    // File times differ by more than a clock tick between two saves.
    std::thread::sleep(Duration::from_millis(30));
    done
}

/// The tick a save file holds.
fn tick_of(path: &std::path::Path) -> u64 {
    savefile::read_header(&std::fs::read(path).unwrap())
        .unwrap()
        .tick
        .0
}

fn files(r: &Runner) -> SaveFiles {
    r.saves.clone().unwrap()
}

/// What a game looks like from outside, to see that a refused load left it alone.
fn outside(r: &Runner) -> String {
    format!(
        "tick {:?} checksum {:?} snapshot {:p} load {:?} identity {:?}",
        r.sim.latest().tick(),
        r.sim.latest().checksum(),
        Arc::as_ptr(&r.snap),
        r.options.load,
        r.save_identity
    )
}

// --- Quick save and quick load -------------------------------------------------------------------------------

/// Quick save writes `quick.sfsg` in the saves folder at the save point, says "Game saved", and a quick load
/// brings the match back at that tick.
#[test]
fn quick_save_writes_the_file_says_so_and_quick_load_brings_it_back() {
    let d = dir("roundtrip");
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 300);
    assert!(r.quick_save().is_ok());
    let done = settle(&mut r);
    assert_eq!(done.len(), 1);
    let saved = done[0].as_ref().expect("written");
    assert_eq!(saved.path, d.0.join("saves/quick.sfsg"));
    assert_eq!(saved.tick, Tick(300));
    assert_eq!(tick_of(&saved.path), 300);
    assert_eq!(r.notice_line(Instant::now()).as_deref(), Some("Game saved"));
    assert_eq!(r.hitch.saves().len(), 1, "in the hitch log");
    // The game goes on; the load goes back to the save.
    step_to(&mut r, 450);
    assert!(r.quick_load().is_ok());
    assert_eq!(r.sim.latest().tick(), Tick(300));
    assert_eq!(
        r.notice_line(Instant::now()).as_deref(),
        Some("Game loaded")
    );
    assert!(!r.menu.is_open());
}

/// The newest of the quick save and the autosaves is loaded: an autosave newer than the quick save, then a
/// quick save newer than the autosaves.
#[test]
fn quick_load_takes_the_newest_file() {
    let d = dir("newest");
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 100);
    r.quick_save().unwrap();
    settle(&mut r);
    step_to(&mut r, 200);
    r.request_file(Kind::Auto);
    settle(&mut r);
    assert_eq!(
        (
            tick_of(&files(&r).quick_path()),
            tick_of(&files(&r).auto_path(0))
        ),
        (100, 200)
    );
    step_to(&mut r, 260);
    r.quick_load().unwrap();
    assert_eq!(r.sim.latest().tick(), Tick(200), "the newer autosave");
    // A quick save made now (tick 200 again, after the load) is the newest.
    r.pristine = false;
    r.saves = Some(files_of(&d));
    step_to(&mut r, 230);
    r.quick_save().unwrap();
    settle(&mut r);
    step_to(&mut r, 240);
    r.quick_load().unwrap();
    assert_eq!(r.sim.latest().tick(), Tick(230), "the newer quick save");
}

fn files_of(d: &Dir) -> SaveFiles {
    SaveFiles::in_dir(d.0.join("saves"), &MenuLook::embedded().saves)
}

/// A refused load leaves the running match untouched and shows the reason: a damaged newest file, a save of
/// another match, and no save at all.
#[test]
fn a_refused_quick_load_leaves_the_running_match_alone_and_says_why() {
    let d = dir("refused");
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 60);
    // No file yet.
    let before = outside(&r);
    assert_eq!(r.quick_load(), Err(words().save_none.clone()));
    assert_eq!(outside(&r), before);
    assert_eq!(
        r.notice_line(Instant::now()).as_deref(),
        Some("No saved game found")
    );
    // A damaged file.
    std::fs::create_dir_all(files(&r).dir()).unwrap();
    r.quick_save().unwrap();
    settle(&mut r);
    let path = files(&r).quick_path();
    let mut bytes = std::fs::read(&path).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 1;
    std::fs::write(&path, &bytes).unwrap();
    let before = outside(&r);
    let e = r.quick_load().unwrap_err();
    assert!(e.contains("damaged"), "{e}");
    assert_eq!(outside(&r), before, "a damaged file changes nothing");
    let line = r.notice_line(Instant::now()).unwrap();
    assert!(line.starts_with("Load failed: "), "{line}");
    // A file cut short, and one that is no save at all.
    for bad in [&bytes[..10], &b"not a save"[..]] {
        std::fs::write(&path, bad).unwrap();
        let before = outside(&r);
        assert!(r.quick_load().is_err());
        assert_eq!(outside(&r), before);
    }
    // And the game plays on.
    step_to(&mut r, 70);
}

// --- Where it is refused -------------------------------------------------------------------------------------

/// The sandbox, the crowd scene and a `--replay` refuse both keys with a short reason, write nothing and ask
/// nothing of the sim thread; an autosave never runs there either.
#[test]
fn the_sandbox_the_crowd_and_a_replay_refuse_saving_and_loading() {
    let d = dir("refusals");
    let assets = sf_engine::AssetRoot::resolve().root().display().to_string();
    let record = d.0.join("empty.ron");
    std::fs::write(
        &record,
        format!(
            "Scenario(name: \"recorded_match\", seed: 1, map: (width: 96, height: 96), \
             game: Some((assets: \"{}\", match_path: \"matches/m1_ai.ron\", speed_raw: 98304)), \
             ticks: 10, recorded: [])",
            assets.replace('\\', "/")
        ),
    )
    .unwrap();
    let cases = [
        ("--sandbox", words().save_not_match.clone()),
        ("--crowd", words().save_not_match.clone()),
        (
            &format!("--match m1_ai --replay {}", record.display()),
            words().save_replay.clone(),
        ),
    ];
    for (line, reason) in cases {
        let mut r = game(line, &d, 1);
        // A file that a load could take is there: still refused.
        std::fs::create_dir_all(files(&r).dir()).unwrap();
        std::fs::write(files(&r).quick_path(), b"x").unwrap();
        r.autosave = Autosave::every_ticks(Some(1), 0);
        step_to(&mut r, 20);
        assert_eq!(r.quick_save(), Err(reason.clone()), "{line}");
        assert_eq!(r.quick_load(), Err(reason.clone()), "{line}");
        assert_eq!(r.notice_line(Instant::now()), Some(reason), "{line}");
        r.tick_autosave();
        assert!(
            r.pending_files.is_empty(),
            "{line}: nothing was asked of the sim"
        );
        assert!(!files(&r).auto_path(0).exists(), "{line}");
        assert_eq!(std::fs::read(files(&r).quick_path()).unwrap(), b"x");
    }
}

/// No folder for saves (the benchmark and the demo have no settings file): both refuse with that reason.
#[test]
fn without_a_settings_folder_nothing_is_saved() {
    let d = dir("nofolder");
    let mut r = game("--match m1_ai", &d, 1);
    r.saves = None;
    step_to(&mut r, 5);
    assert_eq!(r.quick_save(), Err(words().save_no_folder.clone()));
    assert_eq!(r.quick_load(), Err(words().save_no_folder.clone()));
    assert!(r.pending_files.is_empty());
}

/// With a menu open the keys do nothing but say so; with the menu closed they act. A key a rebinding waits for
/// is not a quick key.
#[test]
fn the_quick_keys_with_a_menu_open_only_say_so() {
    let d = dir("menu_open");
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 30);
    r.menu.open_pause();
    r.quick_keys(true, false, true);
    r.quick_keys(false, true, true);
    assert!(r.pending_files.is_empty() && !files(&r).dir().exists());
    assert_eq!(
        r.notice_line(Instant::now()),
        Some(words().save_menu_open.clone())
    );
    // Closed: the key saves.
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 30);
    r.quick_keys(true, false, false);
    assert_eq!(settle(&mut r).len(), 1);
    assert!(files(&r).quick_path().exists());
    // No key, nothing.
    r.quick_keys(false, false, false);
    assert!(r.pending_files.is_empty());
}

/// The pause menu's "Quick save" is the key's action: the file is written while the game is held, and the
/// menu says "Game saved" under its buttons. "Load latest save" loads and closes the menu.
#[test]
fn the_pause_menu_entries_do_what_the_keys_do() {
    let d = dir("pause");
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 80);
    let out = r.menu.open_pause();
    assert!(r.apply_to_game(out).is_empty());
    assert!(r.apply_to_game(vec![Outcome::QuickSave]).is_empty());
    assert_eq!(settle(&mut r).len(), 1);
    assert_eq!(tick_of(&files(&r).quick_path()), 80);
    let notice = r
        .menu
        .model(crate::menu::Fit {
            rows: 12,
            columns: 1,
        })
        .unwrap()
        .notice;
    assert_eq!(notice.map(|n| n.text), Some("Game saved".to_owned()));
    // The entry is live once a file exists.
    r.menu.set_live(crate::menu::Live {
        can_load: r.can_quick_load(),
        ..Default::default()
    });
    assert!(r.can_quick_load());
    assert!(r.apply_to_game(vec![Outcome::QuickLoad]).is_empty());
    assert_eq!(r.sim.latest().tick(), Tick(80));
    assert!(!r.menu.is_open(), "a good load closes the pause menu");
    // A refused load from the menu keeps it open.
    let out = r.menu.open_pause();
    r.apply_to_game(out);
    std::fs::write(files(&r).quick_path(), b"garbage").unwrap();
    r.apply_to_game(vec![Outcome::QuickLoad]);
    assert!(r.menu.is_open());
    let shown = r
        .menu
        .model(crate::menu::Fit {
            rows: 12,
            columns: 1,
        })
        .unwrap();
    assert!(shown.notice.unwrap().text.starts_with("Load failed: "));
}

// --- Autosave ------------------------------------------------------------------------------------------------

/// Autosave every minute of game time (1200 ticks), counted in sim ticks: nothing before, one at the interval,
/// and a rotating set of three files from which the oldest is overwritten.
#[test]
fn autosave_follows_game_ticks_and_rotates_through_three_files() {
    let d = dir("rotate");
    let mut r = game("--match m1_ai", &d, 1);
    let mut when = Vec::new();
    r.tick_autosave(); // the game starts: the first interval counts from tick 0
    for t in (50..=4_900u64).step_by(50) {
        step_to(&mut r, t);
        r.tick_autosave();
        if !r.pending_files.is_empty() {
            when.push(t);
            settle(&mut r);
        }
    }
    assert_eq!(
        when,
        [1_250, 2_450, 3_650, 4_850],
        "one every 1200 ticks of game time"
    );
    // Rotation: 1, 2, 3, then the oldest again (auto1 holds the fourth).
    let f = files(&r);
    assert_eq!(
        [
            tick_of(&f.auto_path(0)),
            tick_of(&f.auto_path(1)),
            tick_of(&f.auto_path(2))
        ],
        [4_850, 2_450, 3_650]
    );
    assert!(!f.quick_path().exists());
    assert_eq!(f.latest(), Some(f.auto_path(0)));
    assert_eq!(r.hitch.saves().len(), 4);
    assert_eq!(r.notice_line(Instant::now()).as_deref(), Some("Autosaved"));
}

/// 0 minutes is off: no autosave in a long run. A game held by a menu does not count time either.
#[test]
fn autosave_is_off_at_zero_minutes_and_a_held_game_counts_no_time() {
    let d = dir("off");
    let mut r = game("--match m1_ai", &d, 0);
    for t in (100..=2_500u64).step_by(100) {
        step_to(&mut r, t);
        r.tick_autosave();
    }
    assert!(r.pending_files.is_empty() && !files(&r).dir().exists());
    // On, and the same tick asked again and again (a held game): once.
    r.menu.set_settings(Settings {
        autosave_minutes: 1,
        ..Settings::default()
    });
    r.tick_autosave();
    assert!(
        r.pending_files.is_empty(),
        "counts from the tick it was switched on"
    );
    step_to(&mut r, 3_700);
    r.tick_autosave();
    r.tick_autosave();
    r.tick_autosave();
    assert_eq!(r.pending_files.len(), 1);
    settle(&mut r);
}

// --- Determinism ---------------------------------------------------------------------------------------------

/// The checksums of every tick from 0 to `end` of a game that autosaves (every minute: tick 1200 and 2400) and
/// of one that never saves are the same: a save only reads the world. On `m1` and on `m1_ai` (the computer
/// opponent). A quick save in the middle too.
#[test]
fn saving_does_not_change_the_simulation() {
    let end = 2_500;
    for line in ["--match m1", "--match m1_ai"] {
        let d = dir("determinism");
        let mut saving = game(line, &d, 1);
        let mut plain = game(line, &d, 0);
        saving.tick_autosave(); // counts from tick 0
        for t in (50..=end).step_by(50) {
            step_to(&mut saving, t);
            saving.tick_autosave();
            if t == 1_800 {
                saving.quick_save().unwrap();
            }
            settle(&mut saving);
            step_to(&mut plain, t);
        }
        assert_eq!(
            saving.hitch.saves().len(),
            3,
            "{line}: two autosaves and a quick save"
        );
        let a = saving.sim.stop().clone();
        let b = plain.sim.stop().clone();
        let wrong: Vec<u64> = (0..end)
            .filter(|&t| a.checksum_after(Tick(t)) != b.checksum_after(Tick(t)))
            .collect();
        assert!(
            wrong.is_empty(),
            "{line}: {} ticks differ, first {:?}",
            wrong.len(),
            wrong.first()
        );
        assert!(
            a.checksum_after(Tick(end - 1)).is_some(),
            "{line}: the run reached the end"
        );
        assert_eq!(a.commands.len(), b.commands.len(), "{line}: the same log");
    }
}
