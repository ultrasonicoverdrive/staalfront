//! The last match as a replay and the menu entries that play it (WP13.2c, `docs/rules/save.md` "WP13.2c",
//! `docs/rules/menus.md`). Runners are built as in `quick_save_tests.rs`; the frame's own calls
//! (`poll_last_match`, `poll_files`, `apply_to_game`) are made by hand. Every file is made in the test: nothing is
//! pinned.

use sf_headless::savefile;
use sf_sim::Tick;

use super::quick_save_tests::{
    LINE, click, decide, dir, files, game, model_of, open_list, outside, saves_at, settle, words,
};
use super::save_tests::step_to;
use super::*;
use crate::menu::{Item, Row, Screen};
use crate::quick_save::{Kind, RowStatus};
use crate::sim_thread::ReplayVerdict;

/// A finished match of `m1` (no computer opponent: the human takes the 11 objects of the other side out of the
/// world), the frame after its result showed.
fn finished(d: &super::quick_save_tests::Dir) -> Runner {
    let mut r = game("--match m1", d, 0);
    step_to(&mut r, 50);
    decide(&mut r);
    r
}

/// The writes that ended for `r` since the last call, until none is on its way.
fn written(r: &mut Runner) -> Vec<Result<SaveDone, String>> {
    settle(r)
}

/// The first frame with a result asks one save; the frames after it ask none, whatever happens to the match; the
/// file is an ordinary save at the tick of the ask, written with no "Game saved" over the banner; F5 and the
/// autosave stay refused.
#[test]
fn the_result_writes_the_last_match_once() {
    let d = dir("last_once");
    let mut r = game("--match m1", &d, 1);
    step_to(&mut r, 50);
    // Before the result: nothing, however many frames.
    for _ in 0..5 {
        r.poll_last_match();
    }
    assert!(r.pending_files.is_empty(), "no result, no file");
    decide(&mut r);
    let at = r.snap.tick();
    r.poll_last_match();
    assert_eq!(
        r.pending_files.len(),
        1,
        "the first frame with a result asks"
    );
    // Frames while the ask is open, and after the file is written: no second one.
    r.poll_last_match();
    r.poll_last_match();
    assert_eq!(r.pending_files.len(), 1);
    let done = written(&mut r);
    assert_eq!(done.len(), 1, "one write");
    let saved = done[0].as_ref().expect("written");
    assert_eq!(saved.path, files(&r).last_path());
    assert!(saved.path.ends_with("saves/last_match.sfsg"));
    assert!(saved.tick >= at, "taken at a save point after the result");
    assert_eq!(
        savefile::read_header(&std::fs::read(&saved.path).unwrap())
            .unwrap()
            .tick,
        saved.tick,
        "an ordinary save file"
    );
    assert_eq!(r.notice_line(Instant::now()), None, "no banner of its own");
    let hitch_saves = r.hitch.saves().len();
    step_to(&mut r, 1_400);
    for _ in 0..10 {
        r.poll_last_match();
        r.poll_files();
        r.tick_autosave();
    }
    assert!(r.pending_files.is_empty() && r.writer.in_flight() == 0);
    assert_eq!(r.hitch.saves().len(), hitch_saves, "no second write");
    // The refusals that stay: F5 and the autosave.
    assert_eq!(r.quick_save(), Err(words().save_over.clone()));
    assert!(!files(&r).quick_path().exists());
    // A restart is a new match: its result writes again.
    r.begin(None, None);
    assert!(!r.last_match_asked, "a new game has not had its result");
}

/// A match without a result, the sandbox and a scene with no folder write no last match.
#[test]
fn no_last_match_without_a_result_a_match_or_a_folder() {
    let d = dir("last_none");
    let mut r = game("--match m1", &d, 0);
    step_to(&mut r, 200);
    r.poll_last_match();
    assert!(r.pending_files.is_empty() && !r.last_match_asked);
    // No settings folder: the result is noticed (once) and nothing is asked.
    decide(&mut r);
    r.saves = None;
    r.poll_last_match();
    assert!(r.pending_files.is_empty());
    assert!(
        r.last_match_asked,
        "the result was seen, not asked again later"
    );
    assert!(!d.0.join("saves").exists());
}

/// A write that fails says "Save failed: ..." as any save does.
#[test]
fn a_failed_last_match_write_says_save_failed() {
    let d = dir("last_fail");
    let mut r = finished(&d);
    // The saves folder is a file: it cannot be made.
    std::fs::write(d.0.join("saves"), b"in the way").unwrap();
    r.poll_last_match();
    let until = Instant::now() + Duration::from_secs(300);
    let mut ended = Vec::new();
    while ended.is_empty() {
        ended = r.poll_files();
        assert!(Instant::now() < until, "the ask was not answered");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(ended[0].is_err());
    let line = r.notice_line(Instant::now()).expect("it says so");
    assert!(line.starts_with("Save failed: "), "{line}");
}

/// F9 and the quick-load choice never name the last match's file, newer or not, and with only that file there
/// is nothing to load.
#[test]
fn quick_load_never_picks_the_last_match() {
    let d = dir("last_f9");
    let mut r = game("--match m1_ai", &d, 0);
    saves_at(&mut r, &[100]);
    step_to(&mut r, 200);
    r.request_file(Kind::Last);
    settle(&mut r);
    let f = files(&r);
    assert!(f.last_path().is_file());
    let tick_of = |p: std::path::PathBuf| {
        savefile::read_header(&std::fs::read(p).unwrap())
            .unwrap()
            .tick
            .0
    };
    assert_eq!(tick_of(f.last_path()), 200);
    let id = r.save_identity.clone().unwrap();
    assert_eq!(
        f.newest_of(&id.name, id.ai_level.as_deref()),
        Some(f.quick_path()),
        "the last match is newer and of the same match, and still not chosen"
    );
    step_to(&mut r, 260);
    r.quick_load().unwrap();
    assert_eq!(
        r.sim.latest().tick(),
        Tick(100),
        "the quick save, not the replay file"
    );
    // Only the replay file: F9 has nothing, and the game is left alone.
    std::fs::remove_file(f.quick_path()).unwrap();
    r.pristine = false;
    let before = outside(&r);
    assert_eq!(r.quick_load(), Err(words().save_none.clone()));
    assert_eq!(outside(&r), before);
}

/// The last match's file replays through the game to its checksum (`Proven`), from the start of the match, with no
/// computer running; a replay writes no last match of its own, however many frames show its result; and a
/// game loaded from the file (already decided) writes none either.
#[test]
fn the_last_match_replays_to_proven() {
    let d = dir("last_proven");
    let mut r = finished(&d);
    r.poll_last_match();
    let saved = written(&mut r).remove(0).unwrap();
    let end = saved.tick;
    let played = r.sim.stop().clone();

    // The replay runs in its own folder: a write there would be seen.
    let d2 = dir("last_proven_replay");
    let mut w = game(
        &format!("--match --replay {}", saved.path.display()),
        &d2,
        0,
    );
    assert!(w.replay.is_some());
    step_to(&mut w, end.0);
    assert_eq!(w.poll_replay(), Some(ReplayVerdict::Proven));
    assert!(w.snap.match_result().is_some(), "it shows the result again");
    for _ in 0..5 {
        w.poll_last_match();
    }
    assert!(w.pending_files.is_empty(), "a replay writes no last match");
    assert!(!w.last_match_asked);
    assert!(!files(&w).last_path().exists());
    let exit = w.sim.stop().clone();
    let wrong = super::save_tests::differing(&exit, &played, 0, end.0);
    assert!(
        wrong.is_empty(),
        "{} ticks differ: {:?}",
        wrong.len(),
        wrong.first()
    );

    // Loaded as a game: it is decided at once and the file is not written again.
    let d3 = dir("last_proven_load");
    let mut l = game("--match m1", &d3, 0);
    step_to(&mut l, 5);
    l.load(&saved.path).unwrap();
    l.pull_snapshot(Instant::now());
    assert!(l.snap.match_result().is_some(), "decided at once");
    for _ in 0..5 {
        l.poll_last_match();
    }
    assert!(l.pending_files.is_empty() && l.writer.in_flight() == 0);
    assert!(
        !files(&l).last_path().exists(),
        "not written again after a load"
    );
}

/// Writes a finished match's file for the tests of the menu and returns its folder's runner, a game that is not
/// the finished one (so the menu entries start a replay over it).
fn with_last_match(name: &str) -> (super::quick_save_tests::Dir, Runner) {
    let d = dir(name);
    let mut r = finished(&d);
    r.poll_last_match();
    written(&mut r);
    let mut shown = game("--match m1_ai", &d, 0);
    step_to(&mut shown, 30);
    (d, shown)
}

fn start_item(r: &Runner, item: Item) -> crate::menu::Control {
    r.menu
        .model(crate::menu::Fit {
            rows: 12,
            columns: 1,
        })
        .unwrap()
        .buttons
        .into_iter()
        .find(|c| c.item == item)
        .unwrap_or_else(|| panic!("{item:?} is not on the start menu"))
}

/// "Watch last game" is on the start menu and greyed out (and does nothing) without the file; it is enabled when
/// the file is there, also when it was written after the menu opened.
#[test]
fn watch_last_game_is_greyed_out_without_a_file() {
    let d = dir("watch_grey");
    let mut r = game("--match m1", &d, 0);
    step_to(&mut r, 20);
    r.menu.open_start();
    r.refresh_last_match();
    let entry = start_item(&r, Item::WatchLast);
    assert_eq!(entry.text, "Watch last game");
    assert!(!entry.enabled, "no file, greyed out");
    let before = outside(&r);
    assert!(
        click(&mut r, Item::WatchLast).is_empty(),
        "a click does nothing"
    );
    assert_eq!(outside(&r), before);
    assert_eq!(r.menu.screen(), Some(Screen::Start));
    assert!(r.replay.is_none() && r.notice_line(Instant::now()).is_none());

    // The file appears while the menu is open (a result written behind it): the menu is told when the write ends.
    step_to(&mut r, 30);
    r.request_file(Kind::Last);
    settle(&mut r);
    assert!(files(&r).last_path().is_file());
    assert!(start_item(&r, Item::WatchLast).enabled, "the file is there");

    // The file goes (deleted outside the game): the next refresh greys it out again.
    std::fs::remove_file(files(&r).last_path()).unwrap();
    r.refresh_last_match();
    assert!(!start_item(&r, Item::WatchLast).enabled);
    // A folder that is not known: greyed out as well.
    r.saves = None;
    r.refresh_last_match();
    assert!(!start_item(&r, Item::WatchLast).enabled);
}

/// The entry plays the last match from the start: the menu closes, the replay runs and proves, and the pause menu
/// has no such entry.
#[test]
fn watch_last_game_plays_the_file_and_closes_the_menu() {
    let (_d, mut r) = with_last_match("watch_ok");
    r.menu.open_start();
    r.refresh_last_match();
    let saved_tick = savefile::read_header(&std::fs::read(files(&r).last_path()).unwrap())
        .unwrap()
        .tick;
    assert!(start_item(&r, Item::WatchLast).enabled);
    click(&mut r, Item::WatchLast);
    assert!(!r.menu.is_open(), "the replay runs");
    assert!(r.replay.is_some());
    assert_eq!(
        r.options.replay.as_deref(),
        Some(files(&r).last_path().as_path())
    );
    assert!(!r.pristine);
    r.sim.start();
    step_to(&mut r, saved_tick.0);
    assert_eq!(r.poll_replay(), Some(ReplayVerdict::Proven));
    assert!(r.notice_line(Instant::now()).is_none(), "no refusal text");
    // A match started from the menu afterwards is a game again: the last match's file can be written for it.
    r.begin(Some(Scene::Match), None);
    assert!(r.replay.is_none());
}

/// A refused replay (a damaged file, a file of another version, the wrong kind of file) leaves the start menu
/// open on its entry and the running game untouched, and says why in the menu's words.
#[test]
fn a_refused_replay_from_the_menu_leaves_the_start_menu_open() {
    let (_d, mut r) = with_last_match("watch_refused");
    let path = files(&r).last_path();
    let good = std::fs::read(&path).unwrap();
    let mut damaged = good.clone();
    let mid = damaged.len() / 2;
    damaged[mid] ^= 1;
    let cases: [(&str, Vec<u8>); 3] = [
        ("damaged", damaged),
        ("cut", good[..good.len() / 3].to_vec()),
        ("not a save", b"not a save file at all".to_vec()),
    ];
    for (what, bytes) in cases {
        std::fs::write(&path, bytes).unwrap();
        r.menu.open_start();
        r.refresh_last_match();
        let before = outside(&r);
        click(&mut r, Item::WatchLast);
        assert_eq!(outside(&r), before, "{what}: the game is as it was");
        assert!(r.replay.is_none() && r.options.replay.is_none(), "{what}");
        assert_eq!(
            r.menu.screen(),
            Some(Screen::Start),
            "{what}: the start menu stays"
        );
        let said = model_of(&r)
            .notice
            .unwrap_or_else(|| panic!("{what}: it says why"));
        assert!(said.warn, "{what}");
        assert!(
            said.text.starts_with("Cannot watch: "),
            "{what}: {}",
            said.text
        );
        assert!(
            !said.text.contains("--replay"),
            "{what}: no command line text"
        );
    }
    // The same file from a list row: the list stays open, the game is untouched.
    std::fs::write(&path, b"SFSG but not a save").unwrap();
    open_list(&mut r);
    let before = outside(&r);
    let at = r
        .menu
        .save_rows()
        .iter()
        .position(|row| row.path == path)
        .unwrap();
    // A damaged row has no Watch: nothing happens.
    assert!(click(&mut r, Item::WatchRow(at)).is_empty());
    assert_eq!(outside(&r), before);
    // A good one that is spoiled after the list was read: refused at the click.
    std::fs::write(&path, &good).unwrap();
    open_list(&mut r);
    std::fs::write(&path, b"spoiled after the list was read").unwrap();
    let at = r
        .menu
        .save_rows()
        .iter()
        .position(|row| row.path == path)
        .unwrap();
    click(&mut r, Item::WatchRow(at));
    assert_eq!(outside(&r), before, "the list's watch is refused too");
    assert_eq!(r.menu.screen(), Some(Screen::Saves), "the list stays open");
    let said = model_of(&r).notice.unwrap();
    assert!(
        said.warn && said.text.starts_with("Cannot watch: "),
        "{}",
        said.text
    );
}

/// The list marks the last match's row "replay only", gives it Watch from start and Delete and no Load, and a
/// Load asked for anyway (the menu's click or the runner's) is refused with its own words; every other readable
/// row gets Load, Watch from start and Delete; Delete of the last match works.
#[test]
fn the_list_marks_the_last_match_replay_only_and_refuses_load() {
    let d = dir("list_last");
    let mut r = finished(&d);
    r.poll_last_match();
    written(&mut r);
    // A quick save of an earlier game in the same folder.
    let mut earlier = game(LINE, &d, 0);
    saves_at(&mut earlier, &[100]);
    drop(earlier);
    open_list(&mut r);
    let rows = r.menu.save_rows();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.status == RowStatus::Ok));
    let shown = model_of(&r);
    let mut seen = Vec::new();
    for row in &shown.rows {
        let Row::Setting { label, controls } = row else {
            panic!("a row");
        };
        let texts: Vec<&str> = controls.iter().map(|c| c.text.as_str()).collect();
        seen.push((label.clone(), texts[2..].join(" | ")));
        if label == "Last match" {
            assert!(
                !controls.iter().any(|c| matches!(c.item, Item::LoadRow(_))),
                "no Load button"
            );
            assert!(!controls[2].enabled, "the mark is a label");
        }
    }
    seen.sort();
    assert_eq!(
        seen,
        [
            (
                "Last match".to_owned(),
                "replay only | Watch from start | Delete".to_owned()
            ),
            (
                "Quick save".to_owned(),
                "Load | Watch from start | Delete".to_owned()
            ),
        ]
    );
    let at = r
        .menu
        .save_rows()
        .iter()
        .position(|row| row.label == "Last match")
        .unwrap();
    // A click on its Load does nothing in the menu; the runner refuses it in the menu's own words.
    let before = outside(&r);
    assert!(click(&mut r, Item::LoadRow(at)).is_empty());
    r.load_from_list(at);
    assert_eq!(outside(&r), before, "nothing was loaded");
    let said = model_of(&r).notice.unwrap();
    assert!(said.warn);
    assert_eq!(said.text, words().load_replay_only);
    assert_eq!(r.menu.screen(), Some(Screen::Saves));
    // Delete works and the start menu's entry follows.
    r.delete_from_list(at);
    assert!(!files(&r).last_path().exists());
    assert_eq!(r.menu.save_rows().len(), 1);
    r.menu.open_start();
    assert!(!start_item(&r, Item::WatchLast).enabled);
}

/// Watch from start on the row of a quick save plays that save's match from its start to the saved tick.
#[test]
fn a_list_row_watches_a_save_from_the_start() {
    let d = dir("list_watch");
    let mut r = game(LINE, &d, 0);
    saves_at(&mut r, &[300]);
    step_to(&mut r, 360);
    open_list(&mut r);
    click(&mut r, Item::WatchRow(0));
    assert!(!r.menu.is_open(), "the replay runs");
    assert!(r.replay.is_some());
    r.sim.start();
    step_to(&mut r, 300);
    assert_eq!(r.poll_replay(), Some(ReplayVerdict::Proven));
    // In a replay nothing is saved, and a load from its list is still refused with the menu's text.
    assert!(r.quick_save().is_err());
}
