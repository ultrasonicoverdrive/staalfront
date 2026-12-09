//! Quick save, quick load and autosave through the real runner (WP13.3a, `docs/rules/save.md` "WP13.3a").
//! Runners are built as in `save_tests.rs` (no window, the sim stepped by hand); the frame's own calls
//! (`tick_autosave`, `poll_files`, `quick_keys`, `apply_to_game`) are made by hand.

use std::path::PathBuf;

use sf_engine::input::{ActionState, Bindings, InputState};
use sf_engine::winit::event::ElementState;
use sf_engine::winit::keyboard::KeyCode;
use sf_headless::savefile;
use sf_sim::{PlayerId, Tick};

use super::save_tests::{human_script, runner, step_to};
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
        for saved in r.poll_files() {
            // Each file gets its own, explicit modification time, later than every earlier one of the run: the
            // order of the files never depends on the clock's resolution.
            if let Ok(d) = &saved {
                stamp(&d.path);
            }
            done.push(saved);
        }
        assert!(Instant::now() < until, "a save was not answered");
        std::thread::sleep(Duration::from_millis(1));
    }
    done
}

/// Sets the modification time of `path` to one second after the last one `stamp` gave (any test, any thread).
fn stamp(path: &std::path::Path) {
    static CLOCK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1_000_000);
    let at = std::time::UNIX_EPOCH
        + Duration::from_secs(CLOCK.fetch_add(1, std::sync::atomic::Ordering::SeqCst));
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(at)
        .unwrap();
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
             ticks: 100, recorded: [])",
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
    r.quick_keys(true, false, false, true);
    r.quick_keys(false, true, false, true);
    assert!(r.pending_files.is_empty() && !files(&r).dir().exists());
    assert_eq!(
        r.notice_line(Instant::now()),
        Some(words().save_menu_open.clone())
    );
    // Closed: the key saves.
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 30);
    r.quick_keys(true, false, false, false);
    assert_eq!(settle(&mut r).len(), 1);
    assert!(files(&r).quick_path().exists());
    // No key, nothing.
    r.quick_keys(false, false, false, false);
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
        // `--record` makes the sim thread keep the log of the commands it ran; the human's opening of the
        // pinned `match` scenario is sent into both runs a tick ahead, as clicks are.
        let line = format!("{line} --record {}", d.0.join("record.ron").display());
        let mut saving = game(&line, &d, 1);
        let mut plain = game(&line, &d, 0);
        let script = human_script();
        saving.tick_autosave(); // counts from tick 0
        for t in (50..=end).step_by(50) {
            for (tick, command) in script.iter().filter(|(c, _)| *c > t - 50 && *c <= t) {
                saving
                    .sim
                    .send_at(Tick(*tick), PlayerId(0), command.clone());
                plain.sim.send_at(Tick(*tick), PlayerId(0), command.clone());
            }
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
        assert!(
            !a.commands.is_empty(),
            "{line}: the match put commands in the log"
        );
        assert!(
            !a.commands.is_empty(),
            "{line}: the log holds the commands that were sent ({})",
            a.commands.len()
        );
        assert_eq!(a.commands, b.commands, "{line}: the same command log");
    }
}

// --- Saves asked for and the game that ends --------------------------------------------------------------------

/// A save asked for that the sim thread has not answered when the game is replaced is not written: said once
/// and counted, never silent (the fresh scene's empty list used to replace it before it was looked at).
#[test]
fn a_pending_save_at_a_scene_change_is_said_and_dropped() {
    let d = dir("dropped");
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 100);
    r.quick_save().unwrap();
    r.request_file(Kind::Auto);
    assert_eq!(r.pending_files.len(), 2);
    assert_eq!(r.dropped_files, 0);
    assert!(r.apply_to_game(vec![Outcome::Restart]).is_empty());
    assert_eq!(r.dropped_files, 2, "both were reported as not written");
    assert!(r.pending_files.is_empty());
    assert!(
        !files(&r).dir().exists(),
        "nothing was written for the old game"
    );
    // A scene change with nothing waiting says nothing.
    assert!(r.apply_to_game(vec![Outcome::Restart]).is_empty());
    assert_eq!(r.dropped_files, 2);
}

/// A quick load and a restart count the autosave from the tick of the game they start: the old schedule
/// (counted from the game that ended) is gone.
#[test]
fn a_quick_load_and_a_restart_count_the_autosave_from_the_new_games_tick() {
    let d = dir("autosave_reset");
    let mut r = game("--match m1_ai", &d, 1);
    step_to(&mut r, 100);
    r.quick_save().unwrap();
    settle(&mut r);
    step_to(&mut r, 1_000);
    r.tick_autosave();
    assert_eq!(r.autosave.next(), 1_000 + 1_200, "counted from tick 1000");
    r.quick_load().unwrap();
    assert_eq!(r.sim.latest().tick(), Tick(100));
    assert_eq!(
        r.autosave.next(),
        100 + 1_200,
        "a load counts from the loaded tick"
    );
    // The same game keeps its schedule.
    r.pristine = false;
    step_to(&mut r, 700);
    r.tick_autosave();
    assert_eq!(r.autosave.next(), 100 + 1_200);
    // Restart: from tick 0.
    assert!(r.apply_to_game(vec![Outcome::Restart]).is_empty());
    // A new match has run its first tick (the starting objects) when the frame first shows it.
    assert_eq!(r.sim.latest().tick(), Tick(1));
    assert_eq!(r.snap.tick().0, 1);
    assert_eq!(
        r.autosave.next(),
        1 + 1_200,
        "a restart counts from its tick"
    );
    assert_eq!(r.autosave.every(), Some(1_200));
}

/// F5 then F9 before the sim thread has answered: the load is refused with a short reason (it would take an
/// older file in silence), the match is untouched; once the file is written the load takes it.
#[test]
fn a_quick_load_right_after_a_quick_save_waits_for_the_file() {
    let d = dir("busy");
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 100);
    r.quick_save().unwrap();
    settle(&mut r);
    step_to(&mut r, 200);
    r.quick_save().unwrap();
    assert_eq!(r.pending_files.len(), 1);
    let before = outside(&r);
    assert_eq!(r.quick_load(), Err(words().save_busy.clone()));
    assert_eq!(outside(&r), before, "the older file was not loaded");
    assert_eq!(
        r.notice_line(Instant::now()),
        Some("A save is still being made".to_owned())
    );
    assert_eq!(r.pending_files.len(), 1, "the save is still on its way");
    settle(&mut r);
    step_to(&mut r, 260);
    r.quick_load().unwrap();
    assert_eq!(r.sim.latest().tick(), Tick(200), "the newer file");
}

// --- A match that has a result ------------------------------------------------------------------------------------

/// Takes the opponent's objects (the 11 of `m1`) out of the world at the next tick so the match is decided.
fn decide(r: &mut Runner) {
    let now = r.sim.latest().tick().0;
    for slot in 1..=11 {
        let id = sf_sim::EntityId::new(slot, 0);
        r.sim
            .send_at(Tick(now + 1), PlayerId(0), sf_sim::Command::Despawn { id });
    }
    step_to(r, now + 30);
    assert!(r.snap.match_result().is_some(), "the match has a result");
}

/// Once the match has a result the autosave stops and a quick save is refused with a short reason; a quick load
/// still works (the saved game is from before the end).
#[test]
fn after_the_match_result_nothing_is_saved_but_a_load_still_works() {
    let d = dir("over");
    // Control: undecided, the autosave comes at its tick.
    let mut r = game("--match m1", &d, 1);
    r.tick_autosave();
    step_to(&mut r, 1_300);
    r.tick_autosave();
    assert_eq!(r.pending_files.len(), 1, "undecided: the autosave is due");
    settle(&mut r);
    // Decided: the same tick, no autosave.
    let mut r = game("--match m1", &d, 1);
    step_to(&mut r, 50);
    r.tick_autosave();
    r.quick_save().unwrap();
    settle(&mut r);
    decide(&mut r);
    let over = words().save_over.clone();
    step_to(&mut r, 1_400);
    r.tick_autosave();
    assert!(r.pending_files.is_empty(), "no autosave after the result");
    assert_eq!(r.quick_save(), Err(over.clone()));
    assert!(r.pending_files.is_empty());
    assert_eq!(r.notice_line(Instant::now()), Some(over));
    r.quick_keys(true, false, false, false);
    assert!(
        r.pending_files.is_empty(),
        "the key is refused the same way"
    );
    // The save made before the end still loads.
    assert!(r.quick_load().is_ok());
    assert_eq!(r.sim.latest().tick(), Tick(50));
    assert!(r.snap.match_result().is_none());
}

// --- The keys ---------------------------------------------------------------------------------------------------

/// The action state of a frame where `keys` went down, under `bindings`.
fn pressed(bindings: &Bindings, keys: &[KeyCode]) -> ActionState {
    let mut input = InputState::new();
    input.set_window_size(800, 600);
    for &k in keys {
        input.key_event(k, ElementState::Pressed, false);
    }
    let mut state = ActionState::default();
    state.update(&input, bindings);
    state
}

/// The mapping from the engine's actions to the two quick keys is the function the frame calls: F5 saves, F9
/// loads, nothing else does, and a rebound key follows the player's binding.
#[test]
fn the_actions_map_to_the_right_quick_key() {
    let b = Bindings::builtin();
    assert_eq!(quick_save::quick_pressed(&pressed(&b, &[])), (false, false));
    assert_eq!(
        quick_save::quick_pressed(&pressed(&b, &[KeyCode::F5])),
        (true, false)
    );
    assert_eq!(
        quick_save::quick_pressed(&pressed(&b, &[KeyCode::F9])),
        (false, true)
    );
    assert_eq!(
        quick_save::quick_pressed(&pressed(&b, &[KeyCode::F6])),
        (false, false)
    );
    // Through the runner: F5 asks for a save, F9 loads it.
    let d = dir("keys");
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 40);
    r.quick_keys_from(&pressed(&b, &[KeyCode::F5]), false, false);
    assert_eq!(r.pending_files.len(), 1);
    assert_eq!(r.pending_files[0].kind, Kind::Quick);
    settle(&mut r);
    step_to(&mut r, 90);
    r.quick_keys_from(&pressed(&b, &[KeyCode::F9]), false, false);
    assert_eq!(r.sim.latest().tick(), Tick(40), "F9 loaded the save");
    // A rebound key: the player's binding, not F5.
    let mut s = Settings::default();
    s.rebind(&b, Action::QuickSave, KeyCode::F6).unwrap();
    let mine = s.effective_bindings(&b);
    r.pristine = false;
    r.quick_keys_from(&pressed(&mine, &[KeyCode::F5]), false, false);
    assert!(r.pending_files.is_empty(), "F5 is no longer the key");
    r.quick_keys_from(&pressed(&mine, &[KeyCode::F6]), false, false);
    assert_eq!(r.pending_files.len(), 1);
}

/// A key the rebinding waits for is not a quick key. Giving the quick save its own key again ends the wait in
/// the menu's own handling, and the same frame's actions still show F5 pressed: no save, no line on the screen.
/// Another action cannot take F5 at all (it is in use) and the wait goes on.
#[test]
fn a_key_taken_by_a_rebinding_is_not_a_quick_key() {
    use crate::menu::{Event, Item};
    let b = Bindings::builtin();
    let d = dir("capture");
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 30);
    r.menu.set_shipped(b.clone());
    let out = r.menu.open_pause();
    r.apply_to_game(out);
    let out = r.menu.handle(Event::Click(Item::OpenSettings));
    r.apply_to_game(out);
    // The quick save is given F5 again: the wait ends, as the frame's menu handling does.
    let out = r.menu.handle(Event::Click(Item::Rebind(Action::QuickSave)));
    r.apply_to_game(out);
    let was_capturing = r.menu.capturing().is_some();
    assert!(was_capturing);
    let out = r.menu.handle(Event::Key(KeyCode::F5));
    r.apply_to_game(out);
    assert_eq!(r.menu.capturing(), None, "F5 ended the wait");
    r.notice = None;
    r.quick_keys_from(
        &pressed(&b, &[KeyCode::F5]),
        was_capturing,
        r.menu.is_open(),
    );
    assert!(r.pending_files.is_empty(), "no quick save");
    assert_eq!(
        r.notice_line(Instant::now()),
        None,
        "and no line on the screen"
    );
    // Without the guard the same frame would have said "Close the menu ...": the guard is what stops it.
    r.quick_keys_from(&pressed(&b, &[KeyCode::F5]), false, r.menu.is_open());
    assert_eq!(
        r.notice_line(Instant::now()),
        Some(words().save_menu_open.clone())
    );
    // Another action wanting F5: refused, the wait goes on, still nothing.
    r.notice = None;
    let out = r.menu.handle(Event::Click(Item::Rebind(Action::OrderStop)));
    r.apply_to_game(out);
    let was_capturing = r.menu.capturing().is_some();
    r.menu.handle(Event::Key(KeyCode::F5));
    assert_eq!(r.menu.capturing(), Some(Action::OrderStop));
    r.quick_keys_from(&pressed(&b, &[KeyCode::F5]), was_capturing, true);
    assert!(r.pending_files.is_empty());
    assert_eq!(r.notice_line(Instant::now()), None);
}

// --- Where the file cannot be written ----------------------------------------------------------------------------

/// A saves folder that cannot be made (its parent is a file): the save fails with the reason on the screen
/// and in the result, nothing is written and the game goes on.
#[test]
fn a_saves_folder_that_cannot_be_made_fails_the_save_and_says_why() {
    let d = dir("nofolder_made");
    let blocker = d.0.join("blocker");
    std::fs::write(&blocker, b"a file, not a folder").unwrap();
    let mut r = game("--match m1_ai", &d, 0);
    r.saves = Some(SaveFiles::in_dir(
        blocker.join("saves"),
        &MenuLook::embedded().saves,
    ));
    step_to(&mut r, 20);
    r.quick_save().unwrap();
    let done = settle(&mut r);
    assert_eq!(done.len(), 1);
    let e = done[0].as_ref().unwrap_err();
    assert!(e.starts_with("cannot make "), "{e}");
    let line = r.notice_line(Instant::now()).unwrap();
    assert!(line.starts_with("Save failed: cannot make "), "{line}");
    assert!(r.hitch.saves().is_empty(), "nothing was saved");
    assert_eq!(std::fs::read(&blocker).unwrap(), b"a file, not a folder");
    // The game goes on.
    step_to(&mut r, 30);
}
