//! Quick save, quick load and autosave in a match: the runner's side (WP13.3a, `docs/rules/save.md`
//! "WP13.3a").
//!
//! * **Save.** The key (`Action::QuickSave`), the pause menu's entry and the autosave timer all do the same:
//!   [`Runner::request_file`] asks the sim thread for a save (`SimHandle::request_save`, answered between two
//!   ticks, held or not; it only reads the world), and [`Runner::poll_files`] builds the file once per frame
//!   with the same `encode_save` that `--save-at` uses and queues it for the writer thread (WP13.3b-3,
//!   `runner/writer.rs`), which writes it atomically, off the sim thread and off the render thread.
//! * **Load.** [`Runner::quick_load`] takes the newest of the quick save and the autosaves *of the running match*
//!   (same match file and AI level, from the header) and goes through [`Runner::load`], the path of `--load`: a
//!   refused load leaves the running match as it was. The load list (WP13.3b-1, [`Runner::refresh_saves`],
//!   [`Runner::load_from_list`], [`Runner::delete_from_list`]) reads every `*.sfsg` of the folder once when it
//!   opens, loads any of them (also from the start menu, where no match runs) and deletes on the player's second
//!   click.
//! * **The last match** (WP13.2c). The first frame that shows a result asks one save of the match
//!   ([`Runner::poll_last_match`]) and writes it to `last_match.sfsg` through the same writer thread; it goes past
//!   [`Runner::save_refusal`] (that refuses F5 and the autosave once the match is over) and is never written in a
//!   replay. The file is a replay only: [`SaveFiles::newest_of`] never names it, the load list refuses its Load
//!   and offers Watch from start ([`Runner::watch`], [`Runner::watch_from_list`], [`Runner::watch_last`]).
//! * **Autosave.** [`Runner::tick_autosave`] asks once per frame whether the game time (sim ticks) has gone
//!   `autosave_minutes` on since the last one.
//! * **Where it is refused.** The keys: the sandbox, the crowd scene, a `--replay`, a run with no settings
//!   folder and any open menu: a short reason, nothing else. A save (key, menu entry, autosave) is also refused
//!   once the match has a result; a quick load is refused while a save asked for is not written yet. The load
//!   list (WP13.3b-1) refuses a `--replay` (with the menu's own text, never the command line's) and a load
//!   while a save is not written yet, and no more: it may load a match over the sandbox or the crowd scene and
//!   from the start menu, where no match runs. Its Delete is refused for a file that is still being written,
//!   and the open list is read again when a write ends.

use std::time::{Duration, Instant};

use sf_engine::input::{Action, ActionState};

use super::save::done_of;
use super::save::saved_match_path;
use super::writer::{Job, Tag, Written};
use super::{Runner, SaveDone};
use crate::menu_look::{FileKind, MenuLook, fill};
use crate::quick_save::{self, Autosave, Kind, SaveFiles};
use crate::sim_thread::{SaveParts, SaveRequest};

/// Whether the match a save names is among the assets (the list's `MatchMissing` status).
fn match_in_assets(assets: &std::path::Path, name: &str) -> bool {
    saved_match_path(name, assets).is_some_and(|p| p.is_file())
}

/// A save that was asked of the sim thread and waits for its answer.
pub(super) struct PendingFile {
    pub(super) request: SaveRequest,
    pub(super) kind: Kind,
}

/// Which of the two quick keys went down this frame: `(save, load)`.
pub(super) fn quick_pressed(actions: &ActionState) -> (bool, bool) {
    (
        actions.pressed(Action::QuickSave),
        actions.pressed(Action::QuickLoad),
    )
}

impl Runner {
    /// Why this scene cannot be saved or loaded, `None` when it can. Not about menus.
    fn scene_refusal(&self) -> Option<String> {
        let w = &MenuLook::embedded().words;
        if self.replay.is_some() {
            Some(w.save_replay.clone())
        } else if self.save_identity.is_none() || self.pristine {
            Some(w.save_not_match.clone())
        } else if self.saves.is_none() {
            Some(w.save_no_folder.clone())
        } else {
            None
        }
    }

    /// Why a save (not a load) is refused: the scene, or a match that has a result (the saved game could only be
    /// played to the end again). `None` when it can be saved.
    fn save_refusal(&self) -> Option<String> {
        self.scene_refusal().or_else(|| {
            self.snap
                .match_result()
                .map(|_| MenuLook::embedded().words.save_over.clone())
        })
    }

    /// Says `text` on the screen for `saves.notice_ms`, and on the menu's list of buttons if one is open.
    pub(super) fn say_notice(&mut self, text: String, warn: bool) {
        self.menu.say(text.clone(), warn);
        self.notice = Some((text, Instant::now()));
    }

    /// The line in the notice strip about the last save or load, while it lasts.
    pub(super) fn notice_line(&self, now: Instant) -> Option<String> {
        let (text, at) = self.notice.as_ref()?;
        let shown = Duration::from_millis(MenuLook::embedded().saves.notice_ms);
        (now.duration_since(*at) < shown).then(|| text.clone())
    }

    /// Asks the sim thread for a save of `kind`; the file is written by [`Runner::poll_files`].
    pub(super) fn request_file(&mut self, kind: Kind) {
        let request = self.sim.request_save();
        self.pending_files.push(PendingFile { request, kind });
    }

    /// Quick save: the running match is saved to the quick-save file at the next save point. Refused with the
    /// reason (also on the screen) in a scene that cannot be saved.
    pub(super) fn quick_save(&mut self) -> Result<(), String> {
        if let Some(why) = self.save_refusal() {
            self.say_notice(why.clone(), true);
            return Err(why);
        }
        self.request_file(Kind::Quick);
        Ok(())
    }

    /// Quick load: the newest save file (quick save or autosave) of the running match replaces it; a file of
    /// another match is not taken (the list loads those). A refused load leaves the match as it was and says why.
    pub(super) fn quick_load(&mut self) -> Result<(), String> {
        let w = &MenuLook::embedded().words;
        if let Some(why) = self.scene_refusal() {
            self.say_notice(why.clone(), true);
            return Err(why);
        }
        // A save asked for and not yet written would be older than the file a load takes: the load waits
        // for the player to ask again, it does not load the older state in silence.
        if self.save_being_made() {
            let why = w.save_busy.clone();
            self.say_notice(why.clone(), true);
            return Err(why);
        }
        let found = self
            .save_identity
            .as_ref()
            .zip(self.saves.as_ref())
            .and_then(|(id, files)| files.newest_of(&id.name, id.ai_level.as_deref()));
        let Some(path) = found else {
            let why = w.save_none.clone();
            self.say_notice(why.clone(), true);
            return Err(why);
        };
        match self.load(&path) {
            Ok(()) => {
                // The loaded game runs; a pause menu that was open over the old one closes.
                self.close_menu_over_load();
                self.say_notice(w.load_done.clone(), false);
                println!("quick load: {}", path.display());
                Ok(())
            }
            Err(e) => {
                self.say_notice(fill(&w.load_failed, &[("why", &e)]), true);
                Err(e)
            }
        }
    }

    /// The load list opens (or a file of it was deleted): reads the saves folder once and hands the rows to the
    /// menu, which only shows them. Never called per frame.
    pub(super) fn refresh_saves(&mut self) {
        self.list_reads += 1;
        let rows = match &self.saves {
            Some(files) => {
                let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
                let exists = |name: &str| match_in_assets(&assets, name);
                quick_save::read_rows(files.dir(), MenuLook::embedded(), &exists)
            }
            None => Vec::new(),
        };
        self.menu.set_no_saves_folder(self.saves.is_none());
        self.menu.set_save_rows(rows);
        self.refresh_last_match();
    }

    /// Tells the menu whether the last match's file is there (the start menu's "Watch last game" is greyed out
    /// without it). One `metadata` call, made when the folder changes or the start menu opens, never per frame.
    pub(super) fn refresh_last_match(&mut self) {
        let present = self
            .saves
            .as_ref()
            .is_some_and(|files| files.last_path().is_file());
        self.menu.set_last_match(present);
    }

    /// The saves of one frame, in the order the frame makes them: the `--save-at` file once the sim thread has handed it
    /// over, the files of answered quick saves and autosaves (WP13.3a), the last match (WP13.2c) and the autosave
    /// timer. The one call of `render`.
    pub(super) fn poll_saving(&mut self) {
        self.poll_save();
        self.poll_files();
        self.poll_last_match();
        self.tick_autosave();
    }

    /// A scene change (Restart, a new game, Load, Watch) in the frame that asked for the last match: the sim thread
    /// is waited for (it answers between two ticks, a few milliseconds; two seconds at most) and the file is
    /// queued, so the result is not lost; `finish_writes` then writes and tells it.
    pub(super) fn settle_last_match(&mut self) {
        let (last, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending_files)
            .into_iter()
            .partition(|p| p.kind == Kind::Last);
        self.pending_files = rest;
        for pending in last {
            let queued = pending
                .request
                .wait(Duration::from_secs(2))
                .map_err(|e| e.to_string())
                .and_then(|parts| self.queue_file(&parts, Kind::Last));
            match queued {
                Ok(job) => self.writer.submit(job),
                Err(e) => eprintln!("sf_game: the last match was not written: {e}"),
            }
        }
    }

    /// Once per frame: the first frame that shows a result asks one save of the match for `last_match.sfsg`
    /// (WP13.2c). Once per match: the flag is set at the ask, whatever comes of it, and a game loaded already
    /// finished starts with it set. Never in a replay, and nothing in a scene that cannot be saved.
    pub(super) fn poll_last_match(&mut self) {
        if self.last_match_asked || self.replay.is_some() || self.snap.match_result().is_none() {
            return;
        }
        self.last_match_asked = true;
        if self.save_identity.is_some() && self.saves.is_some() {
            self.request_file(Kind::Last);
        }
    }

    /// Plays the save at `path` from the start of its match as a replay (`--replay`, WP13.2a/b), over the running
    /// game or from the start menu. The match and AI level are the file's. All or nothing like [`Runner::load`]:
    /// the new scene is built first, a refusal (other rules, another version, a damaged or unreadable file)
    /// leaves the game that runs, or the start menu, as it was and returns why.
    pub fn watch(&mut self, path: &std::path::Path) -> Result<(), String> {
        let mut options = self.options.clone();
        options.match_file = None;
        options.ai_level = None;
        options.waves = None;
        options.load = None;
        options.scene = crate::args::Scene::Match;
        options.replay = Some(path.to_path_buf());
        options.menu = false;
        options.open_menu = None;
        options.save_at = None;
        super::replay::prepare_replay(&mut options)?;
        let map = super::make_map(&options)?;
        let fresh = Runner::build(
            options.clone(),
            map,
            self.lod,
            &mut self.pack,
            self.failed.clone(),
            self.sim_config.clone(),
        )?;
        if self.options.record.is_some() {
            self.record_restarts += 1;
            let exit = self.sim.stop().clone();
            self.write_record(&exit, Some(self.record_restarts));
        }
        self.replace_scene(fresh, options);
        self.attach_scene();
        self.apply_look_settings();
        self.pristine = false;
        if !self.play() {
            return Err(MenuLook::embedded().loading.failed.clone());
        }
        if let Some(replay) = self.replay.as_mut() {
            replay.from_menu = true;
        }
        Ok(())
    }

    /// The menu's Watch: runs [`Runner::watch`] and closes the menu when the replay runs; a refusal says why on
    /// the menu that asked (the list or the start menu stays open).
    fn watch_file(&mut self, path: &std::path::Path) {
        let w = &MenuLook::embedded().words;
        match self.watch(path) {
            Ok(()) => {
                self.close_menu_over_load();
                println!("watch: {}", path.display());
            }
            Err(e) => {
                // The reason names the file by its name, not its path, and has one verb ("cannot replay" is
                // the wording of the command line).
                let name = path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let why = e.replace(&path.display().to_string(), &name);
                let why = why.strip_prefix("cannot replay ").unwrap_or(&why);
                self.say_notice(fill(&w.watch_failed, &[("why", why)]), true);
            }
        }
    }

    /// The Watch from start button of row `index` of the load list.
    pub(super) fn watch_from_list(&mut self, index: usize) {
        if let Some(path) = self.menu.save_row(index).map(|r| r.path.clone()) {
            self.watch_file(&path);
        }
    }

    /// The start menu's "Watch last game".
    pub(super) fn watch_last(&mut self) {
        let Some(path) = self.saves.as_ref().map(SaveFiles::last_path) else {
            let why = MenuLook::embedded().words.save_no_folder.clone();
            self.say_notice(why, true);
            return;
        };
        self.watch_file(&path);
    }

    /// Whether a save is still on its way to `path` (asked of the sim thread and not answered, or queued for the
    /// writer thread and not written yet).
    fn is_being_written(&self, path: &std::path::Path) -> bool {
        self.saves.as_ref().is_some_and(|files| {
            self.writer.paths_in_flight().iter().any(|p| p == path)
                || self
                    .pending_files
                    .iter()
                    .any(|p| files.path_of(p.kind) == path)
        })
    }

    /// The Load button of row `index` of the list: loads that file over the running game, or from the start
    /// menu where none runs (`Runner::load` needs no match). A refused load leaves everything as it was, the
    /// list stays open and says why; a good one closes the menu.
    pub(super) fn load_from_list(&mut self, index: usize) {
        let w = &MenuLook::embedded().words;
        let Some((path, kind)) = self.menu.save_row(index).map(|r| (r.path.clone(), r.kind)) else {
            return;
        };
        // The last match's file is a replay only: it holds a finished game that could only be played to its end.
        if kind == FileKind::LastMatch {
            self.say_notice(w.load_replay_only.clone(), true);
            return;
        }
        // The refusals of F9 that apply to a list: a replay (with the menu's own text; `Runner::load` would
        // say the command line's) and a save that is not written yet (it would be older than what loads).
        let refusal = if self.replay.as_ref().is_some_and(|r| !r.from_menu) {
            Some(w.save_replay.clone())
        } else if self.save_being_made() {
            Some(w.save_busy.clone())
        } else {
            None
        };
        if let Some(why) = refusal {
            self.say_notice(why, true);
            return;
        }
        match self.load(&path) {
            Ok(()) => {
                self.close_menu_over_load();
                self.say_notice(w.load_done.clone(), false);
                println!("load: {}", path.display());
            }
            Err(e) => self.say_notice(fill(&w.load_failed, &[("why", &e)]), true),
        }
    }

    /// The confirmed Delete of row `index`: removes the file (no undo), reads the folder again and says what
    /// happened on the list.
    pub(super) fn delete_from_list(&mut self, index: usize) {
        let w = &MenuLook::embedded().words;
        let Some((path, file)) = self
            .menu
            .save_row(index)
            .map(|r| (r.path.clone(), r.file.clone()))
        else {
            return;
        };
        // A file that is still being written would come back when the write ends.
        if self.is_being_written(&path) {
            let why = fill(&w.saves_delete_busy, &[("name", &file)]);
            self.say_notice(why, true);
            return;
        }
        let result = std::fs::remove_file(&path);
        self.refresh_saves();
        match result {
            Ok(()) => self.say_notice(fill(&w.saves_deleted, &[("name", &file)]), false),
            Err(e) => self.say_notice(
                fill(
                    &w.saves_delete_failed,
                    &[("name", &file), ("why", &e.to_string())],
                ),
                true,
            ),
        }
    }

    /// The quick keys of this frame, from the engine's actions (the function the frame calls, so a test of the
    /// mapping tests the game's own). `was_capturing`: a rebinding was waiting for a key when the frame began,
    /// so the key the menu took is not a quick key (the menu may have ended the wait by taking it, and the
    /// action state of the frame still shows the old binding). `menu_open`: a menu is open, so the game behind
    /// it gets no keys; the keys then do nothing but say so.
    pub(super) fn quick_keys_from(
        &mut self,
        actions: &ActionState,
        was_capturing: bool,
        menu_open: bool,
    ) {
        let (save, load) = quick_pressed(actions);
        self.quick_keys(save, load, was_capturing, menu_open);
    }

    pub(super) fn quick_keys(
        &mut self,
        save: bool,
        load: bool,
        was_capturing: bool,
        menu_open: bool,
    ) {
        if !(save || load) || was_capturing {
            return;
        }
        if menu_open {
            let why = MenuLook::embedded().words.save_menu_open.clone();
            self.say_notice(why, true);
            return;
        }
        if save {
            let _ = self.quick_save();
        } else {
            let _ = self.quick_load();
        }
    }

    /// Once per frame: asks for an autosave when the game time has gone `autosave_minutes` on since the last
    /// one (counted in sim ticks of the snapshot the frame shows, never by a clock). Nothing where a save is
    /// refused, and nothing while the game is held (no tick passes).
    pub(super) fn tick_autosave(&mut self) {
        let tick = self.snap.tick().0;
        self.autosave
            .set_minutes(self.menu.settings().autosave_minutes, tick);
        if self.save_refusal().is_none() && self.autosave.due(tick) {
            self.request_file(Kind::Auto);
        }
    }

    /// Once per frame: queues the saves the sim thread has answered for the writer thread (the file is built and
    /// its slot chosen here, only the write is the thread's), and tells the writes that ended: the console
    /// line, the hitch log and the line on the screen. Returns how each one that ended went (a save that could
    /// not even be queued counts as ended).
    pub(super) fn poll_files(&mut self) -> Vec<Result<SaveDone, String>> {
        self.poll_files_with(true)
    }

    /// `poll_files`; with `queue` false the answered asks are left alone (a scene change tells what was
    /// written and drops the asks that are still waiting).
    pub(super) fn poll_files_with(&mut self, queue: bool) -> Vec<Result<SaveDone, String>> {
        self.poll_writes();
        let w = &MenuLook::embedded().words;
        let mut ended: Vec<(Kind, Result<SaveDone, String>)> = Vec::new();
        let mut waiting = Vec::new();
        for pending in std::mem::take(&mut self.pending_files) {
            // In the order they were asked for: an answer that comes between two looks of this loop must not
            // pass an earlier ask, or the older of two quick saves is written last and stays.
            if !queue || !waiting.is_empty() {
                waiting.push(pending);
                continue;
            }
            let Some(answer) = pending.request.try_take() else {
                waiting.push(pending);
                continue;
            };
            // A second save answered while a write is in flight is queued behind it, and an autosave does not
            // choose the slot of a write still in flight (`SaveFiles::path_avoiding`).
            let queued = answer
                .map_err(|e| e.to_string())
                .and_then(|parts| self.queue_file(&parts, pending.kind));
            match queued {
                Ok(job) => self.writer.submit(job),
                Err(e) => ended.push((pending.kind, Err(e))),
            }
        }
        waiting.append(&mut self.pending_files);
        self.pending_files = waiting;
        let (mine, rest): (Vec<Written>, Vec<Written>) = std::mem::take(&mut self.landed)
            .into_iter()
            .partition(|w| matches!(w.meta.tag, Tag::File(_)));
        self.landed = rest;
        for written in mine {
            // The partition above kept only the writes of quick saves and autosaves.
            let Tag::File(kind) = written.meta.tag else {
                unreachable!("only `Tag::File` writes were kept by the partition");
            };
            ended.push((kind, done_of(written)));
        }
        let mut out = Vec::new();
        for (kind, done) in ended {
            match &done {
                Ok(d) => {
                    let line = format!(
                        "save: tick {} to {} ({} bytes): sim thread {:.1} ms, file {:.1} ms",
                        d.tick.0,
                        d.path.display(),
                        d.bytes,
                        d.sim.as_secs_f64() * 1e3,
                        d.file.as_secs_f64() * 1e3
                    );
                    println!("{line}");
                    self.hitch.saved(d.tick.0, d.bytes as u64, d.sim, d.file);
                    self.hitch.note(|| line);
                    // The last match writes itself: no "Game saved" over the banner of the result.
                    let said = match kind {
                        Kind::Quick => Some(&w.save_done),
                        Kind::Auto => Some(&w.save_auto),
                        Kind::Last => None,
                    };
                    if let Some(said) = said {
                        self.say_notice(said.clone(), false);
                    }
                }
                Err(e) => {
                    eprintln!("sf_game: save: {e}");
                    self.say_notice(fill(&w.save_failed, &[("why", e)]), true);
                }
            }
            out.push(done);
        }
        // The open list shows what is on disk: a write that ended changes it, so it is read again (once per
        // frame at most, and only on a frame where a write ended).
        if !out.is_empty() && self.menu.screen() == Some(crate::menu::Screen::Saves) {
            self.refresh_saves();
        }
        if !out.is_empty() {
            self.refresh_last_match();
        }
        out
    }

    /// The file of the save `parts` as a job for the writer thread: the folder is made, the slot chosen (an
    /// autosave never takes the slot of a write still in flight) and the bytes built.
    fn queue_file(&self, parts: &SaveParts, kind: Kind) -> Result<Job, String> {
        let files = self
            .saves
            .as_ref()
            .ok_or_else(|| MenuLook::embedded().words.save_no_folder.clone())?;
        std::fs::create_dir_all(files.dir())
            .map_err(|e| format!("cannot make {}: {e}", files.dir().display()))?;
        let path = files.path_avoiding(kind, &self.writer.paths_in_flight());
        self.encode_save(parts, &path, Tag::File(kind))
    }

    /// Whether a save is being made: asked of the sim thread and not answered, or built and still on its way to
    /// the disk. The load refuses while it is (it would take an older file than the one that is coming).
    pub(super) fn save_being_made(&self) -> bool {
        !self.pending_files.is_empty() || self.writer.in_flight() > 0
    }

    /// A new game replaces the running one: the saves still waiting belong to the sim thread that ends. Says
    /// so and forgets them.
    pub(super) fn drop_pending_files(&mut self) {
        if !self.pending_files.is_empty() {
            eprintln!(
                "sf_game: {} save(s) asked for were not written: the game they were asked for ended",
                self.pending_files.len()
            );
            self.dropped_files += self.pending_files.len();
        }
        self.pending_files.clear();
    }

    /// The autosave counts from the tick of the game the frame shows (a new, restarted or loaded game).
    pub(super) fn reset_autosave(&mut self) {
        self.autosave = Autosave::new(self.menu.settings().autosave_minutes, self.snap.tick().0);
    }
}
