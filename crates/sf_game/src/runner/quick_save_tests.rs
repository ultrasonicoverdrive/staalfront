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
use crate::menu::{Event, Item, Screen};
use crate::menu_look::MenuLook;
use crate::quick_save::{Autosave, Kind, SaveFiles};
use crate::settings::Settings;

/// A scratch directory of its own, removed when the test ends.
pub(super) struct Dir(pub(super) PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) fn dir(name: &str) -> Dir {
    let d = std::env::temp_dir().join(format!("sf_game_quick_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Dir(d)
}

/// A match as the game plays it (started, not the start menu's unplayed scene), saving into `dir/saves`, with an
/// autosave every `minutes` minutes of game time (0 = off).
pub(super) fn game(line: &str, dir: &Dir, minutes: u32) -> Runner {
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

pub(super) fn words() -> &'static crate::menu_look::Words {
    &MenuLook::embedded().words
}

/// Polls until every save asked for is written; returns how each went.
pub(super) fn settle(r: &mut Runner) -> Vec<Result<SaveDone, String>> {
    let until = Instant::now() + Duration::from_secs(300);
    let mut done = Vec::new();
    while r.save_being_made() {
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

pub(super) fn files(r: &Runner) -> SaveFiles {
    r.saves.clone().unwrap()
}

/// What a game looks like from outside, to see that a refused load left it alone.
pub(super) fn outside(r: &Runner) -> String {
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
        Some("No saved game of this match; use Load game")
    );
    // A file with a good header and a world that is not: it is the match's own, so F9 takes it, and the load is
    // refused with the reason; the game is untouched.
    std::fs::create_dir_all(files(&r).dir()).unwrap();
    r.quick_save().unwrap();
    settle(&mut r);
    let path = files(&r).quick_path();
    let good = std::fs::read(&path).unwrap();
    // The first byte of the world section (after the magic, the version and section `I`): "not a world save".
    let mid = good.len() / 2;
    let first_world_byte = 8 + 5 + u32::from_le_bytes(good[9..13].try_into().unwrap()) as usize + 5;
    let mut spoiled = good.clone();
    spoiled[first_world_byte] ^= 1;
    std::fs::write(&path, rehashed(spoiled)).unwrap();
    let before = outside(&r);
    let e = r.quick_load().unwrap_err();
    assert!(e.contains("cannot load"), "{e}");
    assert_eq!(outside(&r), before, "a refused load changes nothing");
    let line = r.notice_line(Instant::now()).unwrap();
    assert!(line.starts_with("Load failed: "), "{line}");
    // A file that fails its hash, one cut short and one that is no save at all have no header to say whose they
    // are: F9 does not take them (the list shows them as damaged), and says there is no save of this match.
    let mut flipped = good.clone();
    flipped[mid] ^= 1;
    for bad in [&flipped[..], &good[..10], &b"not a save"[..]] {
        std::fs::write(&path, bad).unwrap();
        let before = outside(&r);
        assert_eq!(r.quick_load(), Err(words().save_none.clone()));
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
    let record = d.0.join("empty.ron");
    std::fs::write(&record, crate::record::without_commands(100)).unwrap();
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

/// `--match` with the waves of the wood bench (`--waves`, WP11.20w-1).
fn waves_line() -> String {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/bench/m2_wood_fight.ron");
    format!("--match --waves {}", file.display())
}

/// A match with `--waves` is in no file: its command log does not hold the waves, so what is saved would play
/// another match. F5, F9 and the autosave are refused, the sim thread hands out no save, and with no identity the
/// last match is not written either (`no_last_match_in_a_scene_without_an_identity`). A restart is that match again.
#[test]
fn a_match_with_waves_is_never_saved() {
    let d = dir("waves");
    let mut r = game(&waves_line(), &d, 1);
    for round in ["started", "restarted"] {
        assert!(r.options.waves.is_some() && r.skirmish_units > 0, "{round}");
        assert_eq!(r.save_identity, None, "{round}");
        r.autosave = Autosave::every_ticks(Some(1), 0);
        step_to(&mut r, 20);
        let refused = Err(words().save_not_match.clone());
        assert_eq!(r.quick_save(), refused, "{round}");
        assert_eq!(r.quick_load(), refused, "{round}");
        r.tick_autosave();
        assert!(r.pending_files.is_empty(), "{round}: nothing was asked");
        assert_eq!(
            r.sim.save(Duration::from_secs(60)),
            Err(crate::sim_thread::SimSaveError::NotAMatch),
            "{round}"
        );
        r.begin(None, None);
    }
    assert!(!files(&r).dir().exists(), "no file");
}

/// What a menu starts after a match with `--waves` has none: a new match, over the running one and over the start
/// menu's unplayed scene, is the plain match to the checksum and can be saved; so are a load and a watched replay.
#[test]
fn a_scene_started_from_the_menu_has_no_waves() {
    let d = dir("waves_menu");
    let mut plain = game("--match", &d, 0);
    step_to(&mut plain, 40);
    plain.quick_save().unwrap();
    settle(&mut plain);
    let saved = files(&plain).quick_path();
    let written = std::fs::read(&saved).unwrap();
    step_to(&mut plain, 60);
    let want = plain.sim.latest().checksum();
    assert!(want.is_some());
    let same_match = |r: &mut Runner, what: &str| {
        assert_eq!(r.options.waves, None, "{what}");
        assert_eq!(r.save_identity, plain.save_identity, "{what}");
        step_to(r, 60);
        assert_eq!(r.sim.latest().checksum(), want, "{what}");
    };
    // Control: with the waves it is another world.
    let mut r = game(&waves_line(), &d, 0);
    step_to(&mut r, 60);
    assert_ne!(r.sim.latest().checksum(), want);
    r.begin(Some(Scene::Match), None);
    same_match(&mut r, "over the running match");
    assert!(r.quick_save().is_ok());
    settle(&mut r);
    // The scene under the start menu has not run a tick, but it holds the waves: it is not played as it stands.
    let mut r = runner(&waves_line());
    assert!(r.pristine);
    r.begin(Some(Scene::Match), None);
    same_match(&mut r, "from the start menu");
    // The file of tick 40 again: the match above wrote its own over it, and a replay ends where its file does.
    std::fs::write(&saved, &written).unwrap();
    let mut r = game(&waves_line(), &d, 0);
    r.load(&saved).unwrap();
    same_match(&mut r, "loaded");
    let mut r = game(&waves_line(), &d, 0);
    r.watch(&saved).unwrap();
    assert_eq!(r.options.waves, None, "watched");
    step_to(&mut r, 40);
    assert_eq!(
        r.poll_replay(),
        Some(crate::sim_thread::ReplayVerdict::Proven)
    );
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
/// menu says "Game saved" under its buttons. "Load game" opens the list, and Load on its row loads and closes the menu.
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
    // "Load game" opens the list; its row is the file just written, and Load brings the game back to it.
    let out = r.menu.handle(Event::Click(Item::OpenSaves));
    assert_eq!(out, [Outcome::ListSaves]);
    assert!(r.apply_to_game(out).is_empty());
    assert_eq!(r.menu.save_rows().len(), 1);
    assert!(click(&mut r, Item::LoadRow(0)).is_empty());
    assert_eq!(r.sim.latest().tick(), Tick(80));
    assert!(!r.menu.is_open(), "a good load closes the menu");
    // A load that is refused (the file was spoiled after the list was read) keeps the list open and says why.
    let out = r.menu.open_pause();
    r.apply_to_game(out);
    let out = r.menu.handle(Event::Click(Item::OpenSaves));
    r.apply_to_game(out);
    std::fs::write(files(&r).quick_path(), b"garbage").unwrap();
    let before = outside(&r);
    click(&mut r, Item::LoadRow(0));
    assert_eq!(outside(&r), before, "the game is untouched");
    assert_eq!(r.menu.screen(), Some(Screen::Saves));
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
    let id = r.save_identity.clone().unwrap();
    assert_eq!(
        f.newest_of(&id.name, id.ai_level.as_deref()),
        Some(f.auto_path(0)),
        "the newest of the match"
    );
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
pub(super) fn decide(r: &mut Runner) {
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

// --- WP13.3b-1: the load list, F9 within the running match, the slot tie-break --------------------------------

/// Clicks `item` on the runner's menu and does what the menu then asks of the game.
pub(super) fn click(r: &mut Runner, item: Item) -> Vec<Outcome> {
    let out = r.menu.handle(Event::Click(item));
    r.apply_to_game(out)
}

/// Opens the pause menu over the running match and its list of saved games.
pub(super) fn open_list(r: &mut Runner) {
    let out = r.menu.open_pause();
    r.apply_to_game(out);
    assert_eq!(click(r, Item::OpenSaves), []);
}

/// The match the list is read for: with a computer opponent at "normal".
pub(super) const LINE: &str = "--match m1_ai --ai normal";

/// [`LINE`] with the same match without props: a save of the world formats before props existed can only be of a match
/// without them ([`as_world_format`]).
pub(super) const BARE_LINE: &str = "--match test_m1_ai_bare --ai normal";

/// The match of [`BARE_LINE`] is the shipped one but for its name and its props.
#[test]
fn the_bare_match_of_the_tests_is_the_shipped_one_without_props() {
    let mut shipped = sf_data::mission::MissionDef::embedded_ai();
    let path = crate::matchplay::file_path(
        Some(std::path::Path::new("test_m1_ai_bare")),
        sf_engine::AssetRoot::resolve().root(),
    );
    assert_eq!(shipped.props.take().as_deref(), Some("props.ron"));
    shipped.name = "test_m1_ai_bare".to_owned();
    assert_eq!(crate::matchplay::load(&path).unwrap(), shipped);
}

/// Saves the running match to the quick file at each of `ticks` (the match is stepped there) and returns the
/// bytes of each save; the file ends up holding the last one.
pub(super) fn saves_at(r: &mut Runner, ticks: &[u64]) -> Vec<Vec<u8>> {
    ticks
        .iter()
        .map(|&t| {
            step_to(r, t);
            r.quick_save().unwrap();
            settle(r);
            std::fs::read(files(r).quick_path()).unwrap()
        })
        .collect()
}

/// Gives `path` the modification time `secs` seconds after the epoch.
fn set_time(path: &std::path::Path, secs: u64) {
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

/// `bytes` with the trailer hash made right again, so that only what was changed under it can be wrong.
fn rehashed(mut bytes: Vec<u8>) -> Vec<u8> {
    let n = bytes.len() - 8;
    let mut hash = sf_math::hash::Fnv1a64::new();
    hash.write_bytes(&bytes[..n]);
    bytes[n..].copy_from_slice(&hash.finish().to_le_bytes());
    bytes
}

/// `bytes` with the container version `version`: a file the writer of another version of the game could have
/// left.
fn with_container_version(bytes: &[u8], version: u32) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[4..8].copy_from_slice(&version.to_le_bytes());
    rehashed(out)
}

/// The rows of the open list as `(label, status, tick)`.
pub(super) fn rows_of(r: &Runner) -> Vec<(String, crate::quick_save::RowStatus, u64)> {
    r.menu
        .save_rows()
        .iter()
        .map(|row| (row.label.clone(), row.status, row.tick()))
        .collect()
}

pub(super) fn model_of(r: &Runner) -> crate::menu::Model {
    r.menu
        .model(crate::menu::Fit {
            rows: 12,
            columns: 1,
        })
        .unwrap()
}

/// The list shows a row for each `*.sfsg` of the folder, newest first, with the kind, the match, the level, the
/// game time and the date; other files in the folder are not rows; a file with a name of its own shows under it.
#[test]
fn the_list_shows_every_save_file_newest_first_with_kind_match_level_and_game_time() {
    let d = dir("list_rows");
    let mut r = game(LINE, &d, 0);
    let first = saves_at(&mut r, &[100]);
    step_to(&mut r, 200);
    r.request_file(Kind::Auto);
    settle(&mut r);
    step_to(&mut r, 300);
    r.request_file(Kind::Auto);
    settle(&mut r);
    // A file with a name of its own, and files that are not saved games.
    std::fs::write(files(&r).dir().join("mine.sfsg"), &first[0]).unwrap();
    stamp(&files(&r).dir().join("mine.sfsg"));
    for other in ["notes.txt", ".quick.sfsg.7.tmp"] {
        std::fs::write(files(&r).dir().join(other), b"x").unwrap();
    }
    open_list(&mut r);
    use crate::quick_save::RowStatus::Ok;
    assert_eq!(
        rows_of(&r),
        [
            ("mine.sfsg".to_owned(), Ok, 100),
            ("Autosave 2".to_owned(), Ok, 300),
            ("Autosave 1".to_owned(), Ok, 200),
            ("Quick save".to_owned(), Ok, 100),
        ],
        "newest written first; the file with a name of its own shows under it"
    );
    let shown = model_of(&r);
    let texts: Vec<String> = ["Autosave 2", "Autosave 1", "Quick save"]
        .iter()
        .map(|label| {
            let Some(crate::menu::Row::Setting { controls, .. }) =
                shown.rows.iter().find(|row| {
                    matches!(row, crate::menu::Row::Setting { label: l, .. } if l.as_str() == *label)
                })
            else {
                panic!("no row {label}")
            };
            controls[0].text.clone()
        })
        .collect();
    assert_eq!(
        texts,
        [
            "m1_ai, Normal, 00:15",
            "m1_ai, Normal, 00:10",
            "m1_ai, Normal, 00:05"
        ]
    );
    // The match files of the assets are there, so every row can load.
    assert_eq!(r.list_reads, 1);
}

/// Two files with the same modification time are ordered by the tick in their header, the higher first, whatever
/// their names say (here the name order is the other way round).
#[test]
fn files_written_at_the_same_time_are_listed_by_their_tick() {
    let d = dir("list_ties");
    let mut r = game(LINE, &d, 0);
    let saved = saves_at(&mut r, &[100, 300]);
    let f = files(&r);
    // `auto1` holds tick 100 and `quick` tick 300: by name auto1 would come first, by tick quick does.
    std::fs::write(f.auto_path(0), &saved[0]).unwrap();
    std::fs::write(f.quick_path(), &saved[1]).unwrap();
    set_time(&f.auto_path(0), 5_000);
    set_time(&f.quick_path(), 5_000);
    open_list(&mut r);
    let labels: Vec<_> = rows_of(&r).into_iter().map(|(l, _, t)| (l, t)).collect();
    assert_eq!(
        labels,
        [
            ("Quick save".to_owned(), 300),
            ("Autosave 1".to_owned(), 100)
        ]
    );
    // A later time beats a higher tick.
    set_time(&f.auto_path(0), 5_001);
    r.refresh_saves();
    assert_eq!(rows_of(&r)[0].0, "Autosave 1");
}

/// A file of another version, a damaged one, a cut one and one whose match is not in the assets each show their
/// status in place of Load, and offer no load.
#[test]
fn a_file_that_cannot_load_shows_why_instead_of_a_load_button() {
    let d = dir("list_status");
    let mut r = game(LINE, &d, 0);
    let good = saves_at(&mut r, &[100]).remove(0);
    let f = files(&r);
    let mut damaged = good.clone();
    let mid = damaged.len() / 2;
    damaged[mid] ^= 1;
    let cases: [(std::path::PathBuf, Vec<u8>); 5] = [
        (f.quick_path(), good.clone()),
        (f.auto_path(0), with_container_version(&good, 0)),
        (f.auto_path(1), with_container_version(&good, 99)),
        (f.auto_path(2), damaged),
        (f.dir().join("cut.sfsg"), good[..good.len() / 3].to_vec()),
    ];
    for (i, (path, bytes)) in cases.iter().enumerate() {
        std::fs::write(path, bytes).unwrap();
        set_time(path, 9_000 - i as u64);
    }
    open_list(&mut r);
    use crate::quick_save::RowStatus::{Damaged, Newer, Ok, Older};
    assert_eq!(
        rows_of(&r),
        [
            ("Quick save".to_owned(), Ok, 100),
            ("Autosave 1".to_owned(), Older, 0),
            ("Autosave 2".to_owned(), Newer, 0),
            ("Autosave 3".to_owned(), Damaged, 0),
            ("cut.sfsg".to_owned(), Damaged, 0),
        ]
    );
    // The rows that cannot load have no Load in the model and a click on one does nothing.
    let shown = model_of(&r);
    let loads: Vec<bool> = shown
        .rows
        .iter()
        .map(|row| match row {
            crate::menu::Row::Setting { controls, .. } => {
                controls.iter().any(|c| matches!(c.item, Item::LoadRow(_)))
            }
            _ => panic!("a row"),
        })
        .collect();
    assert_eq!(loads, [true, false, false, false, false]);
    let before = outside(&r);
    for i in 1..5 {
        assert!(click(&mut r, Item::LoadRow(i)).is_empty());
    }
    assert_eq!(outside(&r), before);
    assert!(r.menu.is_open());
    // A match that is not among the assets: the header is fine, the row cannot load.
    let missing = crate::quick_save::read_rows(f.dir(), MenuLook::embedded(), &|_| false);
    assert!(
        missing
            .iter()
            .filter(|row| row.info.is_some())
            .all(|row| row.status == crate::quick_save::RowStatus::MatchMissing)
    );
    assert!(missing.iter().any(|row| row.info.is_some()));
}

/// Delete needs two clicks; after the second the file is gone and the list is read again.
#[test]
fn delete_takes_two_clicks_and_the_list_refreshes() {
    let d = dir("list_delete");
    let mut r = game(LINE, &d, 0);
    let saved = saves_at(&mut r, &[100]);
    let f = files(&r);
    std::fs::write(f.auto_path(0), &saved[0]).unwrap();
    stamp(&f.auto_path(0));
    open_list(&mut r);
    assert_eq!(r.menu.save_rows().len(), 2);
    assert_eq!(r.menu.save_rows()[0].file, "auto1.sfsg");
    // The first click asks and touches nothing.
    assert!(click(&mut r, Item::DeleteRow(0)).is_empty());
    assert!(f.auto_path(0).exists(), "still there after one click");
    assert_eq!(r.menu.save_rows().len(), 2);
    assert_eq!(r.list_reads, 1);
    // The second click deletes that file, and only that one.
    assert!(click(&mut r, Item::DeleteRow(0)).is_empty());
    assert!(!f.auto_path(0).exists(), "gone after the second");
    assert!(f.quick_path().exists());
    assert_eq!(r.list_reads, 2, "the list was read again");
    assert_eq!(
        rows_of(&r)
            .into_iter()
            .map(|(l, _, _)| l)
            .collect::<Vec<_>>(),
        ["Quick save"]
    );
    assert_eq!(
        model_of(&r).notice.map(|n| n.text),
        Some("Deleted auto1.sfsg".to_owned())
    );
    // A click elsewhere between the two takes the question back.
    click(&mut r, Item::DeleteRow(0));
    click(&mut r, Item::Noop);
    click(&mut r, Item::DeleteRow(0));
    assert!(f.quick_path().exists());
    // A file that cannot be deleted (it went away behind the list's back) says so and the list is read again.
    std::fs::remove_file(f.quick_path()).unwrap();
    click(&mut r, Item::DeleteRow(0));
    let n = model_of(&r).notice.unwrap();
    assert!(
        n.warn && n.text.starts_with("Cannot delete quick.sfsg: "),
        "{}",
        n.text
    );
    assert!(r.menu.save_rows().is_empty());
}

/// The list reads the folder once when it opens (and once after a delete): the menu's frames, the model and other
/// outcomes do not read it, and a file that appears meanwhile shows when the list is opened again.
#[test]
fn the_list_is_read_once_and_not_every_frame() {
    let d = dir("list_once");
    let mut r = game(LINE, &d, 0);
    saves_at(&mut r, &[100]);
    assert_eq!(r.list_reads, 0);
    open_list(&mut r);
    assert_eq!(r.list_reads, 1);
    // Frames: the model is built again and again, the live state is set, other outcomes are applied.
    for _ in 0..30 {
        let _ = model_of(&r);
        r.menu.set_live(crate::menu::Live::default());
        r.apply_to_game(vec![Outcome::Resumed]);
        // The calls the frame itself makes (`render`): the answered saves, the autosave timer, the quick keys.
        assert!(r.poll_files().is_empty());
        r.tick_autosave();
        r.quick_keys(false, false, false, true);
    }
    click(&mut r, Item::Noop);
    assert_eq!(r.list_reads, 1, "nothing reads the folder per frame");
    // A file that appears meanwhile is not shown until the list is opened again.
    std::fs::copy(files(&r).quick_path(), files(&r).auto_path(0)).unwrap();
    assert_eq!(rows_of(&r).len(), 1);
    click(&mut r, Item::Back);
    assert_eq!(click(&mut r, Item::OpenSaves), []);
    assert_eq!((r.list_reads, rows_of(&r).len()), (2, 2));
}

/// Load from the list in a running match: the game goes back to the file's tick, the menu closes and the game
/// goes on; a refused load (the file was spoiled after the list was read) leaves the running game untouched.
#[test]
fn load_from_the_list_in_a_running_match_and_a_refused_load_changes_nothing() {
    let d = dir("list_load");
    let mut r = game(LINE, &d, 0);
    saves_at(&mut r, &[100]);
    step_to(&mut r, 260);
    open_list(&mut r);
    // Spoiled after the list was read: refused, everything as it was, the list stays and says why.
    let good = std::fs::read(files(&r).quick_path()).unwrap();
    let mut spoiled = good.clone();
    let mid = spoiled.len() / 2;
    spoiled[mid] ^= 1;
    std::fs::write(files(&r).quick_path(), &spoiled).unwrap();
    let before = outside(&r);
    click(&mut r, Item::LoadRow(0));
    assert_eq!(outside(&r), before, "a refused load leaves the game alone");
    assert_eq!(r.sim.latest().tick(), Tick(260));
    assert_eq!(r.menu.screen(), Some(Screen::Saves));
    let line = model_of(&r).notice.unwrap();
    assert!(
        line.warn && line.text.starts_with("Load failed: "),
        "{}",
        line.text
    );
    // The good file loads.
    std::fs::write(files(&r).quick_path(), &good).unwrap();
    click(&mut r, Item::LoadRow(0));
    assert_eq!(r.sim.latest().tick(), Tick(100));
    assert!(!r.menu.is_open(), "a good load closes the menu");
    assert_eq!(
        r.notice_line(Instant::now()).as_deref(),
        Some("Game loaded")
    );
    assert!(!r.pristine);
}

/// The list loads anything, also a file of another match than the one that runs.
#[test]
fn the_list_loads_a_file_of_another_match_than_the_running_one() {
    let d = dir("list_other");
    let mut a = game(LINE, &d, 0);
    saves_at(&mut a, &[120]);
    let a_identity = a.save_identity.clone().unwrap();
    let mut b = game("--match m1", &d, 0);
    step_to(&mut b, 40);
    assert_ne!(b.save_identity.as_ref().unwrap(), &a_identity);
    open_list(&mut b);
    click(&mut b, Item::LoadRow(0));
    assert_eq!(b.sim.latest().tick(), Tick(120));
    assert_eq!(
        b.save_identity,
        Some(a_identity),
        "it plays the file's match now"
    );
}

/// The list loads from the start menu, where no match has run: the scene under the menu is replaced by the
/// saved game. A refused load there leaves the start menu and its untouched scene as they were.
#[test]
fn the_list_loads_from_the_start_menu_where_no_match_runs() {
    let d = dir("list_start");
    let mut a = game(LINE, &d, 0);
    saves_at(&mut a, &[140]);
    let a_identity = a.save_identity.clone().unwrap();
    drop(a);
    let mut r = runner("--match m1");
    r.saves = Some(files_of(&d));
    assert!(r.pristine, "the start menu's scene has not run");
    r.menu.open_start();
    click(&mut r, Item::OpenSaves);
    assert_eq!(r.menu.stack(), [Screen::Start, Screen::Saves]);
    // Refused (spoiled after the list was read): the pristine scene stays pristine.
    let good = std::fs::read(files(&r).quick_path()).unwrap();
    let mut spoiled = good.clone();
    let mid = spoiled.len() / 2;
    spoiled[mid] ^= 1;
    std::fs::write(files(&r).quick_path(), &spoiled).unwrap();
    let before = outside(&r);
    click(&mut r, Item::LoadRow(0));
    assert_eq!(outside(&r), before);
    assert!(r.pristine, "a refused load does not start the scene");
    assert_eq!(r.menu.stack(), [Screen::Start, Screen::Saves]);
    // The good file: the saved game replaces the scene and the menu closes.
    std::fs::write(files(&r).quick_path(), &good).unwrap();
    click(&mut r, Item::LoadRow(0));
    assert!(!r.pristine);
    assert!(!r.menu.is_open());
    assert_eq!(r.sim.latest().tick(), Tick(140));
    assert_eq!(r.save_identity, Some(a_identity));
    // And it is a match like any other: it can be saved again.
    assert!(r.quick_save().is_ok());
}

/// F9 loads the newest file of the running match; a file of another match is not taken, however new it is.
#[test]
fn f9_takes_only_a_file_of_the_running_match() {
    let d = dir("f9_identity");
    // A file of another match (m1, no computer) is all there is: refused with the notice, nothing changes.
    let mut other = game("--match m1", &d, 0);
    saves_at(&mut other, &[60]);
    drop(other);
    let mut r = game(LINE, &d, 0);
    step_to(&mut r, 30);
    let before = outside(&r);
    assert_eq!(r.quick_load(), Err(words().save_none.clone()));
    assert_eq!(outside(&r), before);
    assert_eq!(
        r.notice_line(Instant::now()).as_deref(),
        Some("No saved game of this match; use Load game")
    );
    // The same match at another computer level is another match too.
    let mut easy = game("--match m1_ai --ai easy", &d, 0);
    saves_at(&mut easy, &[70]);
    drop(easy);
    assert!(r.quick_load().is_err(), "another level is another game");
    assert_eq!(outside(&r), before);
    // Files of both matches: the running match's own autosave is older than the other match's quick save, and
    // it is the one that loads.
    r.request_file(Kind::Auto);
    settle(&mut r);
    let mut newer_other = game("--match m1", &d, 0);
    saves_at(&mut newer_other, &[80]);
    assert_eq!(
        tick_of(&files(&r).quick_path()),
        80,
        "the other match's file is the newest"
    );
    step_to(&mut r, 50);
    r.quick_load().unwrap();
    assert_eq!(
        r.sim.latest().tick(),
        Tick(30),
        "its own file, not the newer one"
    );
}

/// Files of both matches in the folder, and the newest of the running match's two is taken (by modification
/// time, the tick only for equal times).
#[test]
fn f9_takes_the_newest_of_the_running_matchs_files() {
    let d = dir("f9_newest");
    let mut r = game(LINE, &d, 0);
    let saved = saves_at(&mut r, &[100, 300]);
    let f = files(&r);
    std::fs::write(f.quick_path(), &saved[1]).unwrap();
    std::fs::write(f.auto_path(0), &saved[0]).unwrap();
    // The tick-100 file is newer by time: it wins over the higher tick.
    set_time(&f.quick_path(), 5_000);
    set_time(&f.auto_path(0), 5_001);
    let id = r.save_identity.clone().unwrap();
    assert_eq!(
        f.newest_of(&id.name, id.ai_level.as_deref()),
        Some(f.auto_path(0))
    );
}

/// A tie in the modification time is broken by the tick in the header: the highest tick is the newest file for
/// F9 and the lowest the oldest slot for an autosave, whatever the slot numbers say.
#[test]
fn equal_modification_times_are_broken_by_the_tick_for_both_the_oldest_and_the_newest_slot() {
    let d = dir("slot_ties");
    let mut r = game(LINE, &d, 0);
    let saved = saves_at(&mut r, &[100, 200, 300, 400]);
    let f = files(&r);
    let id = r.save_identity.clone().unwrap();
    let put = |path: std::path::PathBuf, tick_index: usize| {
        std::fs::write(&path, &saved[tick_index]).unwrap();
        set_time(&path, 7_000);
    };
    // Autosave slots hold ticks 200, 100, 300, all written in the same second: slot 2 (tick 100) is the oldest.
    std::fs::remove_file(f.quick_path()).unwrap();
    put(f.auto_path(0), 1);
    put(f.auto_path(1), 0);
    put(f.auto_path(2), 2);
    assert_eq!(
        f.next_auto(),
        1,
        "the lowest tick goes first, not slot 0, not the highest"
    );
    assert_eq!(f.path_of(Kind::Auto), f.auto_path(1));
    // The quick save (300) and the slots (100, 400, 200), all in the same second: the highest tick is newest.
    put(f.quick_path(), 2);
    put(f.auto_path(0), 0);
    put(f.auto_path(1), 3);
    put(f.auto_path(2), 1);
    assert_eq!(
        f.newest_of(&id.name, id.ai_level.as_deref()),
        Some(f.auto_path(1)),
        "the highest tick is the newest, not the first listed, not the lowest"
    );
    // F9 follows it.
    step_to(&mut r, 410);
    r.quick_load().unwrap();
    assert_eq!(r.sim.latest().tick(), Tick(400));
}

/// A save asked for in the frame before the result is shown is not refused (the refusal reads the snapshot the frame
/// shows), so a file can hold a match that is already decided. It loads with the result at once: the first
/// snapshot after the load has the result and the match is over, not played on.
#[test]
fn a_save_made_when_the_match_is_decided_loads_with_the_result_at_once() {
    let d = dir("result_save");
    let mut r = game("--match m1", &d, 0);
    step_to(&mut r, 20);
    decide(&mut r);
    let result = r.snap.match_result();
    let at = r.sim.latest().tick();
    // Asked for directly: what the frame before the banner would have done.
    r.request_file(Kind::Quick);
    // The write must have succeeded here, not show up later as a missing file at the load.
    let done = settle(&mut r);
    assert!(
        matches!(done.as_slice(), [Ok(_)]),
        "one save written: {:?}",
        done.iter()
            .map(|d| d.as_ref().map(|_| ()))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        r.quick_save(),
        Err(words().save_over.clone()),
        "now it is refused"
    );
    let mut fresh = game("--match m1", &d, 0);
    step_to(&mut fresh, 5);
    assert!(fresh.snap.match_result().is_none());
    fresh.quick_load().unwrap();
    fresh.pull_snapshot(Instant::now());
    assert_eq!(
        fresh.snap.match_result(),
        result,
        "the banner is there at once"
    );
    assert!(fresh.snap.tick() >= at);
}

// --- WP13.3b-1 review round: what a read of the list and of F9 costs ------------------------------------------

/// Run by hand in release (`cargo test --release -p sf_game --lib -- --ignored list_open_cost --nocapture`):
/// the time the frame thread spends opening the list over 20 files of a match late in its game, and the time
/// F9 takes to choose among the four files of the match. The numbers are in `docs/rules/save.md`.
#[test]
#[ignore = "a measurement, not a check"]
fn list_open_cost() {
    let d = dir("list_cost");
    let mut r = game(LINE, &d, 0);
    let bytes = saves_at(&mut r, &[12_000]).remove(0);
    let f = files(&r);
    for i in 0..16 {
        let p = f.dir().join(format!("extra{i:02}.sfsg"));
        std::fs::write(&p, &bytes).unwrap();
        stamp(&p);
    }
    for slot in 0..3 {
        std::fs::write(f.auto_path(slot), &bytes).unwrap();
    }
    let mut times = Vec::new();
    for _ in 0..7 {
        let at = Instant::now();
        r.refresh_saves();
        times.push(at.elapsed().as_secs_f64() * 1e3);
    }
    let mut f9 = Vec::new();
    let id = r.save_identity.clone().unwrap();
    for _ in 0..7 {
        let at = Instant::now();
        let _ = f.newest_of(&id.name, id.ai_level.as_deref());
        f9.push(at.elapsed().as_secs_f64() * 1e3);
    }
    println!(
        "list_open_cost: {} rows, {} bytes a file, open (ms, 7 runs) {times:.2?}, F9 choice (ms) {f9:.2?}",
        r.menu.save_rows().len(),
        bytes.len()
    );
}

// --- WP13.3b-1 review round ---------------------------------------------------------------------------------

/// Writes a match record that a `--replay` can start from.
fn replay_record(d: &Dir) -> PathBuf {
    let record = d.0.join("empty.ron");
    std::fs::write(&record, crate::record::without_commands(100)).unwrap();
    record
}

/// A load from the list in a `--replay` is refused with the menu's own text (`words.save_replay`), never the
/// command line's "--load cannot be used with --replay"; the replay goes on untouched and the list stays open.
#[test]
fn the_list_refuses_a_load_in_a_replay_with_the_menus_own_text() {
    let d = dir("list_replay");
    let mut maker = game(LINE, &d, 0);
    saves_at(&mut maker, &[100]);
    let record = replay_record(&d);
    let mut r = game(
        &format!("--match m1_ai --replay {}", record.display()),
        &d,
        0,
    );
    step_to(&mut r, 20);
    open_list(&mut r);
    assert_eq!(r.menu.save_rows().len(), 1);
    let before = outside(&r);
    assert!(click(&mut r, Item::LoadRow(0)).is_empty());
    assert_eq!(outside(&r), before, "the replay was not touched");
    let n = model_of(&r).notice.expect("it says why");
    assert!(n.warn);
    assert_eq!(n.text, words().save_replay);
    assert!(!n.text.contains("--load"), "no command line text in a menu");
    assert!(r.menu.is_open(), "the list stays open");
}

/// The list may load a match over the sandbox and over the crowd scene (F9 refuses there: no match runs). It is
/// what the list is for.
#[test]
fn the_list_loads_a_match_over_the_sandbox_and_the_crowd_scene() {
    for line in ["--sandbox", "--crowd"] {
        let d = dir("list_sandbox");
        let mut maker = game(LINE, &d, 0);
        saves_at(&mut maker, &[100]);
        let mut r = game(line, &d, 0);
        step_to(&mut r, 10);
        assert_eq!(
            r.quick_load(),
            Err(words().save_not_match.clone()),
            "{line}"
        );
        open_list(&mut r);
        assert!(click(&mut r, Item::LoadRow(0)).is_empty(), "{line}");
        assert_eq!(r.sim.latest().tick(), Tick(100), "{line}");
        assert_eq!(
            r.save_identity.as_ref().map(|i| i.name.clone()),
            Some("matches/m1_ai.ron".to_owned()),
            "{line}"
        );
        assert!(!r.menu.is_open(), "{line}");
        assert_eq!(
            r.notice_line(Instant::now()).as_deref(),
            Some("Game loaded")
        );
    }
}

/// A load from the list waits while a save is not written yet, as F9 does, and changes nothing.
#[test]
fn the_list_refuses_a_load_while_a_save_is_not_written_yet() {
    let d = dir("list_busy");
    let mut r = game(LINE, &d, 0);
    saves_at(&mut r, &[100]);
    step_to(&mut r, 150);
    open_list(&mut r);
    r.request_file(Kind::Auto);
    let before = outside(&r);
    assert!(click(&mut r, Item::LoadRow(0)).is_empty());
    assert_eq!(outside(&r), before);
    assert_eq!(model_of(&r).notice.unwrap().text, words().save_busy);
    settle(&mut r);
}

/// A write that ends while the list is open shows in the list (it is read again then, and only then); a file
/// that is still being written cannot be deleted, and the write is not undone by a delete.
#[test]
fn the_open_list_follows_a_write_and_a_file_being_written_cannot_be_deleted() {
    let d = dir("list_pending");
    let mut r = game(LINE, &d, 0);
    step_to(&mut r, 100);
    std::fs::create_dir_all(files(&r).dir()).unwrap();
    open_list(&mut r);
    assert_eq!(r.menu.save_rows().len(), 0);
    assert_eq!(r.list_reads, 1);
    // A quick save asked for: the list does not know it yet; the write ends, the list shows the file.
    r.request_file(Kind::Quick);
    assert_eq!(r.list_reads, 1, "asking reads nothing");
    for _ in 0..3 {
        r.poll_files();
        std::thread::sleep(Duration::from_millis(1));
    }
    let until = Instant::now() + Duration::from_secs(300);
    while r.save_being_made() {
        r.poll_files();
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(rows_of(&r).len(), 1, "the finished write shows");
    assert_eq!(r.list_reads, 2, "read once more, at the end of the write");
    // Frames with nothing to write do not read it.
    r.poll_files();
    r.poll_files();
    assert_eq!(r.list_reads, 2);
    // Delete of the file while a new write of it is pending: refused, the file stays, the write ends.
    r.request_file(Kind::Quick);
    assert!(click(&mut r, Item::DeleteRow(0)).is_empty());
    assert!(click(&mut r, Item::DeleteRow(0)).is_empty());
    assert!(files(&r).quick_path().exists(), "not deleted");
    let n = model_of(&r).notice.unwrap();
    assert!(n.warn);
    assert_eq!(
        n.text,
        "quick.sfsg is still being saved; try again in a moment"
    );
    settle(&mut r);
    assert!(files(&r).quick_path().exists());
    assert_eq!(rows_of(&r).len(), 1);
    // Once it is written, the delete works.
    click(&mut r, Item::DeleteRow(0));
    click(&mut r, Item::DeleteRow(0));
    assert!(!files(&r).quick_path().exists());
}

/// A file that went away behind the list's back: Delete says "Cannot delete" and the list is read again.
#[test]
fn deleting_a_file_that_is_already_gone_says_so_and_reads_the_list_again() {
    let d = dir("list_gone");
    let mut r = game(LINE, &d, 0);
    saves_at(&mut r, &[100]);
    open_list(&mut r);
    std::fs::remove_file(files(&r).quick_path()).unwrap();
    click(&mut r, Item::DeleteRow(0));
    click(&mut r, Item::DeleteRow(0));
    let n = model_of(&r).notice.unwrap();
    assert!(
        n.warn && n.text.starts_with("Cannot delete quick.sfsg: "),
        "{}",
        n.text
    );
    assert_eq!(r.list_reads, 2);
    assert!(r.menu.save_rows().is_empty());
}

/// Same modification time and same tick: the top row of the list is the file F9 takes (the quick save), also
/// when an autosave has the same state.
#[test]
fn a_full_tie_puts_the_file_f9_takes_on_top_of_the_list() {
    let d = dir("list_full_tie");
    let mut r = game(LINE, &d, 0);
    let bytes = saves_at(&mut r, &[100]).remove(0);
    let f = files(&r);
    for slot in 0..3 {
        std::fs::write(f.auto_path(slot), &bytes).unwrap();
    }
    for path in [
        f.quick_path(),
        f.auto_path(0),
        f.auto_path(1),
        f.auto_path(2),
    ] {
        set_time(&path, 5_000);
    }
    open_list(&mut r);
    let id = r.save_identity.clone().unwrap();
    let f9 = f.newest_of(&id.name, id.ai_level.as_deref()).unwrap();
    assert_eq!(f9, f.quick_path(), "F9 takes the quick save of a full tie");
    assert_eq!(r.menu.save_rows()[0].path, f9, "the list shows it first");
    let order: Vec<_> = r.menu.save_rows().iter().map(|r| r.file.clone()).collect();
    assert_eq!(
        order,
        ["quick.sfsg", "auto1.sfsg", "auto2.sfsg", "auto3.sfsg"]
    );
}

/// `x` with every byte of `from` (the first place it is) replaced by `to`, same length, and the hash made right.
fn with_text_replaced(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    let at = bytes.windows(from.len()).position(|w| w == from).unwrap();
    let mut out = bytes.to_vec();
    out[at..at + to.len()].copy_from_slice(to);
    rehashed(out)
}

/// Where section `I` ends in `bytes`: after the magic, the version and its own 5-byte head and `len` bytes.
fn identity_end(bytes: &[u8]) -> usize {
    13 + u32::from_le_bytes(bytes[9..13].try_into().unwrap()) as usize
}

/// A save whose match is not among the assets shows `MatchMissing` through the Runner's own read of the list;
/// a save of a scenario (not a match) is damaged for the game; the world format and the AI format of a file,
/// older or newer than ours, give "older version" and "newer version" as the container version does.
/// WP13.1g: a file of another host version is not offered: "older version" or "newer version" on the list,
/// and F9 passes it over for an older file it can load.
#[test]
fn a_file_of_another_host_version_is_not_offered() {
    let d = dir("list_host2");
    let mut r = game(BARE_LINE, &d, 0);
    let good = saves_at(&mut r, &[100, 200]);
    let host = |bytes: &[u8], v: u32| {
        let mut b = bytes.to_vec();
        let mut at = 8;
        while b[at] != b'H' {
            at += 5 + u32::from_le_bytes(b[at + 1..at + 5].try_into().unwrap()) as usize;
        }
        b[at + 5..at + 9].copy_from_slice(&v.to_le_bytes());
        rehashed(b)
    };
    let f = files(&r);
    let cases = [
        (f.quick_path(), host(&good[1], 2)),
        (f.auto_path(0), host(&good[1], 4)),
        (f.auto_path(1), good[0].clone()),
    ];
    for (i, (path, bytes)) in cases.iter().enumerate() {
        std::fs::write(path, bytes).unwrap();
        set_time(path, 9_000 - i as u64);
    }
    step_to(&mut r, 260);
    open_list(&mut r);
    use crate::quick_save::RowStatus::{Newer, Ok, Older};
    assert_eq!(
        rows_of(&r),
        [
            ("Quick save".to_owned(), Older, 0),
            ("Autosave 1".to_owned(), Newer, 0),
            ("Autosave 2".to_owned(), Ok, 100),
        ]
    );
    r.quick_load().unwrap();
    assert_eq!(r.sim.latest().tick(), Tick(100));
}

#[test]
fn the_list_shows_a_missing_match_a_scenario_save_and_the_formats_through_the_runner() {
    use crate::quick_save::RowStatus::{Damaged, MatchMissing, Newer, Ok, Older};
    let d = dir("list_more_status");
    let mut r = game(LINE, &d, 0);
    let good = saves_at(&mut r, &[100]).remove(0);
    let f = files(&r);
    let end = identity_end(&good);
    let world_format = |v: u32| {
        let mut b = good.clone();
        b[end - 32..end - 28].copy_from_slice(&v.to_le_bytes());
        rehashed(b)
    };
    let ai_format = |v: u32| {
        let mut b = good.clone();
        b[end - 28..end - 24].copy_from_slice(&v.to_le_bytes());
        rehashed(b)
    };
    let mut scenario = good.clone();
    scenario[13] = 0;
    let cases: [(&str, Vec<u8>); 8] = [
        ("quick.sfsg", good.clone()),
        (
            "nomatch.sfsg",
            with_text_replaced(&good, b"m1_ai", b"m1_zz"),
        ),
        ("scenario.sfsg", rehashed(scenario)),
        ("world_old.sfsg", world_format(0)),
        ("world_new.sfsg", world_format(999)),
        ("ai_old.sfsg", ai_format(0)),
        ("ai_new.sfsg", ai_format(999)),
        ("auto1.sfsg", good.clone()),
    ];
    for (i, (name, bytes)) in cases.iter().enumerate() {
        let p = f.dir().join(name);
        std::fs::write(&p, bytes).unwrap();
        set_time(&p, 9_000 - i as u64);
    }
    open_list(&mut r);
    let status: Vec<_> = r
        .menu
        .save_rows()
        .iter()
        .map(|row| (row.file.clone(), row.status))
        .collect();
    assert_eq!(
        status,
        [
            ("quick.sfsg".to_owned(), Ok),
            ("nomatch.sfsg".to_owned(), MatchMissing),
            ("scenario.sfsg".to_owned(), Damaged),
            ("world_old.sfsg".to_owned(), Older),
            ("world_new.sfsg".to_owned(), Newer),
            ("ai_old.sfsg".to_owned(), Older),
            ("ai_new.sfsg".to_owned(), Newer),
            ("auto1.sfsg".to_owned(), Ok),
        ]
    );
    // None of the rows that cannot load has a Load button, and a click on one does nothing.
    let before = outside(&r);
    for i in 1..7 {
        assert!(click(&mut r, Item::LoadRow(i)).is_empty());
    }
    assert_eq!(outside(&r), before);
}

/// With no folder for saved games the list says so, not "No saved games yet".
#[test]
fn the_list_without_a_saves_folder_says_so() {
    let d = dir("list_nofolder");
    let mut r = game(LINE, &d, 0);
    r.saves = None;
    step_to(&mut r, 5);
    open_list(&mut r);
    let shown = model_of(&r);
    assert_eq!(shown.rows.len(), 1);
    match &shown.rows[0] {
        crate::menu::Row::Note(t) => assert_eq!(t, &words().save_no_folder),
        _ => panic!("a note"),
    }
    // And with a folder that is empty: the other note.
    let mut r = game(LINE, &d, 0);
    step_to(&mut r, 5);
    open_list(&mut r);
    match &model_of(&r).rows[0] {
        crate::menu::Row::Note(t) => assert_eq!(t, &words().saves_empty),
        _ => panic!("a note"),
    }
}

/// The sections of a save file (`SFSG`, the container version, then tag, length and body each, then the hash).
fn file_sections(bytes: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let mut out = Vec::new();
    let mut at = 8;
    while at < bytes.len() - 8 {
        let len = u32::from_le_bytes(bytes[at + 1..at + 5].try_into().unwrap()) as usize;
        out.push((bytes[at], bytes[at + 5..at + 5 + len].to_vec()));
        at += 5 + len;
    }
    out
}

/// `bytes` (a format-9 save file of a match without trigger rules and props) as the build before WP10.2c wrote it:
/// world format 6 in the world header and in its copy in `I`, 15 world sections, no sections `T` and `p`. Made here,
/// never committed (WP13.3b-2, WP11.14d). `format` is the number put in both places, whatever the layout.
pub(super) fn as_world_format(bytes: &[u8], format: u32) -> Vec<u8> {
    let mut out = bytes[..8].to_vec();
    for (tag, mut body) in file_sections(bytes) {
        let n = body.len();
        if tag == b'I' {
            body[n - 32..n - 28].copy_from_slice(&format.to_le_bytes());
        }
        if tag == b'W' {
            assert_eq!(
                &body[n - 10..],
                &[b'T', 0, 0, 0, 0, b'p', 0, 0, 0, 0],
                "no trigger state and no props"
            );
            body.truncate(n - 10);
            body[4..8].copy_from_slice(&format.to_le_bytes());
            body[24..28].copy_from_slice(&15u32.to_le_bytes());
        }
        out.push(tag);
        out.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&body);
    }
    out.extend_from_slice(&[0; 8]);
    rehashed(out)
}

/// WP13.3b-2: a save of world format 6 shows as loadable on the list (no "older version"), loads to a running
/// match at its tick, and saved again it is the format-9 file of the same game; F9 finds it too. A world format
/// older than 6 shows "older version", one newer than 9 "newer version".
#[test]
fn a_world_format_6_file_loads_from_the_list_and_with_f9() {
    let d = dir("list_v6");
    let mut r = game(BARE_LINE, &d, 0);
    let v7 = saves_at(&mut r, &[100]).remove(0);
    let v6 = as_world_format(&v7, 6);
    assert_eq!(savefile::read_header(&v6).unwrap().world_format, 6);
    let f = files(&r);
    let cases = [
        (f.quick_path(), v6.clone()),
        (f.auto_path(0), as_world_format(&v7, 5)),
        (f.auto_path(1), as_world_format(&v7, 10)),
    ];
    for (i, (path, bytes)) in cases.iter().enumerate() {
        std::fs::write(path, bytes).unwrap();
        set_time(path, 9_000 - i as u64);
    }
    step_to(&mut r, 260);
    open_list(&mut r);
    use crate::quick_save::RowStatus::{Newer, Ok, Older};
    assert_eq!(
        rows_of(&r),
        [
            ("Quick save".to_owned(), Ok, 100),
            ("Autosave 1".to_owned(), Older, 0),
            ("Autosave 2".to_owned(), Newer, 0),
        ]
    );
    assert_eq!(words().saves_status_older, "older version");
    assert_eq!(words().saves_status_newer, "newer version");
    click(&mut r, Item::LoadRow(0));
    assert_eq!(r.sim.latest().tick(), Tick(100));
    assert!(!r.menu.is_open(), "a good load closes the menu");
    assert_eq!(
        r.notice_line(Instant::now()).as_deref(),
        Some("Game loaded")
    );
    // The old file is not rewritten by the load; the next save writes format 9, the same file as before.
    assert_eq!(std::fs::read(f.quick_path()).unwrap(), v6);
    r.quick_save().unwrap();
    settle(&mut r);
    assert!(std::fs::read(f.quick_path()).unwrap() == v7, "the resave");
    // F9 takes a format-6 file of the running match.
    for path in [f.auto_path(0), f.auto_path(1)] {
        std::fs::remove_file(path).unwrap();
    }
    std::fs::write(f.quick_path(), &v6).unwrap();
    step_to(&mut r, 180);
    r.quick_load().unwrap();
    assert_eq!(r.sim.latest().tick(), Tick(100));
    // The match goes on.
    step_to(&mut r, 140);
    assert_eq!(r.sim.latest().tick(), Tick(140));
}
