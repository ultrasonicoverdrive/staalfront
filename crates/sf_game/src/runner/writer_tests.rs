//! The save writer thread (WP13.3b-3, `docs/rules/save.md` "WP13.3b-3"): the write is off the render thread, a
//! write in flight counts as "a save is being made", a second save is queued behind it, a scene change and the
//! exit wait for it, and a failed write says why. No test sleeps on the clock: a gate holds the writer where a
//! test needs it, and the hook `before_join` opens it when the runner begins to wait for the thread.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering as Atomic};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;

use sf_headless::savefile;
use sf_sim::Tick;

use super::quick_save_tests::{
    click, dir, files, game, open_list, outside, rows_of, settle, words,
};
use super::save_tests::{runner, step_to, wait_save};
use super::writer::{Gate, SaveWriter};
use super::*;
use crate::menu::Item;
use crate::quick_save::Kind;
use crate::runner::quick_save::PendingFile;

/// How a gated writer worked: the threads that wrote, and whether the last write was complete.
#[derive(Default)]
struct Trace {
    threads: Mutex<Vec<(ThreadId, Option<String>)>>,
    wrote: AtomicBool,
}

/// A writer whose writes wait for `gate`, then write as the game does (`write_atomic`). Opening happens through
/// the returned gate, or by the hook when the runner joins the thread.
fn gated(r: &mut Runner, gate: &Gate) -> Arc<Trace> {
    let trace = Arc::new(Trace::default());
    let (t, g) = (Arc::clone(&trace), gate.clone());
    let mut writer = SaveWriter::with_write(move |path: &Path, bytes: &[u8]| {
        g.wait();
        t.threads.lock().unwrap().push((
            std::thread::current().id(),
            std::thread::current().name().map(str::to_owned),
        ));
        let done = write_atomic(path, bytes);
        t.wrote.store(done.is_ok(), Atomic::SeqCst);
        done
    });
    let opener = gate.clone();
    writer.before_join = Some(Box::new(move || opener.open()));
    r.writer = writer;
    trace
}

/// Polls until every save asked for is on its way (the sim thread has answered and the writer has the file), but
/// not until it is written: with the gate closed the writes stay in flight.
fn until_queued(r: &mut Runner) {
    let until = Instant::now() + Duration::from_secs(300);
    while !r.pending_files.is_empty() {
        r.poll_files();
        assert!(Instant::now() < until, "a save was not answered");
        std::thread::yield_now();
    }
}

/// Polls until nothing is being made any more; returns how each save went.
fn until_written(r: &mut Runner) -> Vec<Result<SaveDone, String>> {
    let until = Instant::now() + Duration::from_secs(300);
    let mut done = Vec::new();
    while r.save_being_made() {
        done.extend(r.poll_files());
        assert!(Instant::now() < until, "a write did not end");
        std::thread::yield_now();
    }
    done
}

fn tick_of(path: &Path) -> u64 {
    savefile::read_header(&std::fs::read(path).unwrap())
        .unwrap()
        .tick
        .0
}

/// The file is written by the writer thread, not by the render thread, and the player gets the same words.
#[test]
fn the_file_is_written_off_the_render_thread() {
    let d = dir("writer_thread");
    let mut r = game("--match m1_ai", &d, 0);
    let gate = Gate::closed();
    let trace = gated(&mut r, &gate);
    step_to(&mut r, 100);
    r.quick_save().unwrap();
    until_queued(&mut r);
    assert!(
        !files(&r).quick_path().exists(),
        "built and queued, not written yet"
    );
    gate.open();
    let done = until_written(&mut r);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].as_ref().unwrap().tick, Tick(100));
    assert!(files(&r).quick_path().exists());
    let threads = trace.threads.lock().unwrap();
    assert_eq!(threads.len(), 1);
    assert_ne!(threads[0].0, std::thread::current().id());
    assert_eq!(threads[0].1.as_deref(), Some("sf-save-writer"));
    assert_eq!(
        r.notice_line(Instant::now()),
        Some("Game saved".to_owned()),
        "the words of a save are as before"
    );
}

/// Quick load is refused while the write is in flight, leaves the game alone, and works once the file is there.
#[test]
fn a_load_is_refused_while_a_write_is_in_flight_and_works_after() {
    let d = dir("writer_load");
    let mut r = game("--match m1_ai", &d, 0);
    step_to(&mut r, 100);
    r.quick_save().unwrap();
    settle(&mut r);
    let gate = Gate::closed();
    gated(&mut r, &gate);
    step_to(&mut r, 200);
    r.quick_save().unwrap();
    until_queued(&mut r);
    assert!(r.pending_files.is_empty(), "the sim thread has answered");
    assert_eq!(r.writer.in_flight(), 1);
    step_to(&mut r, 260);
    let before = outside(&r);
    assert_eq!(r.quick_load(), Err(words().save_busy.clone()));
    assert_eq!(outside(&r), before, "the older file was not loaded");
    // The list refuses a load of its file too; and a file that is being written cannot be deleted.
    open_list(&mut r);
    let rows = rows_of(&r);
    assert_eq!(rows.len(), 1);
    assert!(click(&mut r, Item::LoadRow(0)).is_empty());
    assert_eq!(outside(&r), before, "the list did not load either");
    assert!(click(&mut r, Item::DeleteRow(0)).is_empty());
    assert!(click(&mut r, Item::DeleteRow(0)).is_empty());
    assert!(files(&r).quick_path().exists(), "not deleted");
    gate.open();
    until_written(&mut r);
    assert_eq!(tick_of(&files(&r).quick_path()), 200);
    r.quick_load().unwrap();
    assert_eq!(r.sim.latest().tick(), Tick(200), "the newer file");
}

/// The choice for a second save while one is in flight: it is queued behind it and written after it (the last
/// quick save stays), and an autosave never takes the slot of an autosave still in flight.
#[test]
fn a_second_save_in_flight_is_queued_and_an_autosave_takes_another_slot() {
    let d = dir("writer_queue");
    let mut r = game("--match m1_ai", &d, 0);
    let gate = Gate::closed();
    gated(&mut r, &gate);
    step_to(&mut r, 100);
    r.quick_save().unwrap();
    r.request_file(Kind::Auto);
    until_queued(&mut r);
    step_to(&mut r, 200);
    r.quick_save().unwrap();
    r.request_file(Kind::Auto);
    until_queued(&mut r);
    let f = files(&r);
    assert_eq!(
        r.writer.paths_in_flight(),
        [
            f.quick_path(),
            f.auto_path(0),
            f.quick_path(),
            f.auto_path(1)
        ],
        "four writes in flight, in order; the second autosave is in the next slot"
    );
    gate.open();
    let done = until_written(&mut r);
    assert_eq!(done.len(), 4);
    assert!(done.iter().all(Result::is_ok));
    assert_eq!(tick_of(&f.quick_path()), 200, "the later quick save stays");
    assert_eq!(tick_of(&f.auto_path(0)), 100);
    assert_eq!(tick_of(&f.auto_path(1)), 200);
}

/// Saves are queued in the order they were asked for, whichever answer is there first: a save that is answered
/// does not pass an earlier one that still waits (WP13.3c; else the older of two quick saves is written last).
#[test]
fn an_answered_save_does_not_pass_an_earlier_one_that_waits() {
    let d = dir("writer_order");
    let mut r = game("--match m1_ai", &d, 0);
    let gate = Gate::closed();
    gated(&mut r, &gate);
    step_to(&mut r, 100);
    // The first ask is answered at tick 200 only, the second one before the next tick.
    r.pending_files.push(PendingFile {
        request: r.sim.request_save_at(Tick(200)),
        kind: Kind::Quick,
    });
    r.request_file(Kind::Auto);
    step_to(&mut r, 150);
    r.poll_files();
    assert_eq!(r.writer.in_flight(), 0, "the second waits for the first");
    assert_eq!(r.pending_files.len(), 2);
    step_to(&mut r, 200);
    until_queued(&mut r);
    let f = files(&r);
    assert_eq!(
        r.writer.paths_in_flight(),
        [f.quick_path(), f.auto_path(0)],
        "in the order they were asked for"
    );
    gate.open();
    assert!(until_written(&mut r).iter().all(Result::is_ok));
    assert_eq!(tick_of(&f.quick_path()), 200);
    assert_eq!(tick_of(&f.auto_path(0)), 100);
}

/// A scene change waits for the write: when it returns the file is whole, the result is told, nothing is in flight.
#[test]
fn a_scene_change_waits_for_the_write() {
    let d = dir("writer_restart");
    let mut r = game("--match m1_ai", &d, 0);
    let gate = Gate::closed();
    let trace = gated(&mut r, &gate);
    step_to(&mut r, 100);
    r.quick_save().unwrap();
    until_queued(&mut r);
    assert_eq!(r.writer.in_flight(), 1);
    assert!(r.apply_to_game(vec![Outcome::Restart]).is_empty());
    assert!(
        trace.wrote.load(Atomic::SeqCst),
        "the restart returned after the write"
    );
    assert_eq!(r.writer.in_flight(), 0);
    assert!(r.landed.is_empty());
    assert_eq!(tick_of(&files(&r).quick_path()), 100);
    assert_eq!(r.hitch.saves().len(), 1, "the result was told, not lost");
}

/// The exit (the runner's end) joins the thread: a write that was queued is on the disk when the runner is gone.
#[test]
fn the_end_of_the_runner_waits_for_the_write() {
    let d = dir("writer_exit");
    let mut r = game("--match m1_ai", &d, 0);
    let gate = Gate::closed();
    let trace = gated(&mut r, &gate);
    step_to(&mut r, 100);
    r.quick_save().unwrap();
    until_queued(&mut r);
    let path = files(&r).quick_path();
    assert!(!path.exists());
    drop(r);
    assert!(trace.wrote.load(Atomic::SeqCst));
    assert_eq!(tick_of(&path), 100);
}

/// A write that fails comes back as the error text the player reads, and nothing is saved.
#[test]
fn a_failed_write_reports_its_error() {
    let d = dir("writer_fail");
    let mut r = game("--match m1_ai", &d, 0);
    let gate = Gate::closed();
    gated(&mut r, &gate);
    step_to(&mut r, 100);
    r.quick_save().unwrap();
    until_queued(&mut r);
    // The folder goes away while the write waits: the write cannot make its temporary file.
    std::fs::remove_dir_all(files(&r).dir()).unwrap();
    gate.open();
    let done = until_written(&mut r);
    assert_eq!(done.len(), 1);
    let why = done[0].as_ref().unwrap_err();
    assert!(why.starts_with("cannot write "), "{why}");
    let line = r.notice_line(Instant::now()).unwrap();
    assert!(line.starts_with("Save failed: cannot write "), "{line}");
    assert!(r.hitch.saves().is_empty());
    assert_eq!(r.writer.in_flight(), 0);
}

/// `--save-at` goes through the writer thread too, and a path in a folder that does not exist says why.
#[test]
fn a_save_at_into_a_missing_folder_reports_the_write_error() {
    let d = dir("writer_save_at");
    let file = d.0.join("no_such_folder").join("a.sfsave");
    let mut r = runner(&format!("--match m1_ai --save-at 100 {}", file.display()));
    step_to(&mut r, 150);
    let why = wait_save(&mut r).unwrap_err();
    assert!(why.starts_with("cannot write "), "{why}");
    assert!(!file.exists());
}

/// The open list shows the file after its write has landed, not before.
#[test]
fn the_list_shows_a_new_file_only_after_the_write_lands() {
    let d = dir("writer_list");
    let mut r = game("--match m1_ai --ai normal", &d, 0);
    let gate = Gate::closed();
    gated(&mut r, &gate);
    step_to(&mut r, 100);
    std::fs::create_dir_all(files(&r).dir()).unwrap();
    open_list(&mut r);
    assert!(rows_of(&r).is_empty());
    let reads = r.list_reads;
    r.quick_save().unwrap();
    until_queued(&mut r);
    assert!(rows_of(&r).is_empty(), "queued is not written");
    assert_eq!(r.list_reads, reads, "the list was not read for it");
    gate.open();
    until_written(&mut r);
    assert_eq!(rows_of(&r).len(), 1, "the landed file shows");
    assert_eq!(r.list_reads, reads + 1);
}

/// A writer thread that dies (the write panics once) does not leave "A save is still being made" stuck: the lost
/// save is told as failed, nothing is in flight, and the next quick save is written by a new thread.
#[test]
fn a_dead_writer_thread_reports_the_lost_saves_and_the_next_save_works() {
    let d = dir("writer_dead");
    let mut r = game("--match m1_ai", &d, 0);
    let first = Arc::new(AtomicBool::new(true));
    r.writer = SaveWriter::with_write(move |path: &Path, bytes: &[u8]| {
        assert!(
            !first.swap(false, Atomic::SeqCst),
            "the write hook panics once"
        );
        write_atomic(path, bytes)
    });
    step_to(&mut r, 100);
    r.quick_save().unwrap();
    let done = until_written(&mut r);
    assert_eq!(done.len(), 1);
    let why = done[0].as_ref().unwrap_err();
    assert!(why.ends_with("the save writer thread stopped"), "{why}");
    let line = r.notice_line(Instant::now()).unwrap();
    assert!(line.starts_with("Save failed: cannot write "), "{line}");
    assert!(!r.save_being_made(), "a load is not refused for ever");
    assert!(!files(&r).quick_path().exists());
    r.quick_save().unwrap();
    let done = until_written(&mut r);
    assert_eq!(done.len(), 1);
    assert!(done[0].is_ok(), "a new thread wrote it");
    assert_eq!(tick_of(&files(&r).quick_path()), 100);
}

/// `on_exit` needs a window and is not run by a test: this pins, in its source, that it finishes the writes.
#[test]
fn on_exit_finishes_the_writes() {
    let src = include_str!("../runner.rs");
    let body = src
        .split("fn on_exit(&mut self, ctx: &mut Context) {")
        .nth(1)
        .expect("the runner has an on_exit");
    let body = body.split("\n    }\n").next().unwrap();
    assert!(body.contains("self.finish_writes();"), "{body}");
}
