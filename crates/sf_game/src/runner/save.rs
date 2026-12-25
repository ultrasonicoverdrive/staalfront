//! Saving a match to a file and loading it back (WP13.1e-3, `docs/rules/save.md` "Saving and loading in the
//! game"): the runner's side of `--save-at TICK FILE` and `--load FILE`.
//!
//! * **Save.** The sim thread saves at the save point of the tick asked for (`SimHandle::request_save_at`) and
//!   hands over its [`SaveParts`]; [`Runner::poll_save`] takes them once per frame, adds the identity (section
//!   `I`) and the host state (section `H`: ghosts and camera, [`crate::save_host`]), builds the file with
//!   `savefile::write_bytes` and queues it for the writer thread (WP13.3b-3, [`super::writer`]), which writes it
//!   with [`write_atomic`]. Nothing of this runs on the sim thread, and the parts are never paired with the
//!   main thread's snapshot (`SaveParts::tick` is the save's tick).
//! * **Load.** A load is the restart path, not a message to the running thread: a new runner is built for the
//!   save ([`Runner::load`]: `match_fresh`, `savefile::load`, `SimHandle::spawn_restored`) and only when every
//!   part of it passed does it replace the running scene (`replace_scene`). A refused load leaves the game that
//!   runs as it was: the same thread, the same tick, the same caches.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sf_headless::savefile::{self, Identity, Loaded, SaveKind};
use sf_sim::World;

use super::writer::{Job, Meta, Tag, Written};
use super::{Runner, make_map};
use crate::args::{Options, Scene};
use crate::save_host::{self, HostState};
use crate::sim_thread::SaveParts;

/// Why `--load` with `--replay` is refused.
pub(super) const LOAD_WITH_REPLAY: &str =
    "--load cannot be used with --replay: a replay plays a file from the match's start";

/// A save that was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveDone {
    /// The file.
    pub path: PathBuf,
    /// The tick of the save.
    pub tick: sf_sim::Tick,
    /// The size of the file.
    pub bytes: usize,
    /// How long the sim thread stood still for the world and AI saves (`SaveParts::took`).
    pub sim: Duration,
    /// How long the main thread took to build the file and write it.
    pub file: Duration,
}

/// Who a match of the match file `file` is in a save file: the match path relative to the assets (as the record
/// names it), the AI level of `--ai`, the local player, and the seed, map size and speed of `world`.
pub(super) fn match_identity(
    file: &Path,
    assets: &Path,
    ai_level: Option<String>,
    world: &World,
) -> Identity {
    let name = crate::record::match_path_text(file, assets);
    Identity::of(
        SaveKind::Match,
        &name,
        ai_level,
        crate::commands::LOCAL_PLAYER.0,
        world,
    )
}

pub(super) fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("cannot read save file {}: {e}", path.display()))
}

/// Reads the save file at `path` onto the fresh world and AIs of the match `identity` says: all or nothing.
pub(super) fn read_save(
    path: &Path,
    identity: &Identity,
    world: World,
    ais: Vec<sf_ai::Ai>,
) -> Result<(Loaded, HostState), String> {
    let bytes = read_file(path)?;
    let loaded = savefile::load(&bytes, identity, world, ais)
        .map_err(|e| format!("cannot load {}: {e}", path.display()))?;
    let host = save_host::decode(&loaded.host)
        .map_err(|e| format!("cannot load {}: the host state: {e}", path.display()))?;
    Ok((loaded, host))
}

/// Before anything is built for `--load FILE`: reads the file's section `I` and takes from it the match and the
/// AI level that were not given on the command line (`--match`, `--ai`); given ones stay and are checked against
/// the file by the load. Refuses a file that cannot be read, is damaged, is of another format or is not a match.
pub fn prepare_load(options: &mut Options) -> Result<(), String> {
    let Some(path) = options.load.clone() else {
        return Ok(());
    };
    if options.replay.is_some() {
        return Err(LOAD_WITH_REPLAY.to_owned());
    }
    let bytes = read_file(&path)?;
    let header = savefile::read_header(&bytes)
        .map_err(|e| format!("cannot load {}: {e}", path.display()))?;
    take_identity(options, &path, header, "load")
}

/// What a save file's section `I` gives the options before anything is built (`--load`, and `--replay` of a
/// save file, WP13.2a): the scene is a match, and the match file and the AI level are the file's unless given;
/// given ones stay and are checked against the file when it is read. Refuses a file that is not of a match.
pub(super) fn take_identity(
    options: &mut Options,
    path: &Path,
    header: savefile::Header,
    verb: &str,
) -> Result<(), String> {
    if header.identity.kind != SaveKind::Match {
        return Err(format!(
            "cannot {verb} {}: it is the save of a scenario, not of a match",
            path.display()
        ));
    }
    options.scene = Scene::Match;
    // A bare `--match` names no file: the file's own is taken (`--match NAME` is checked against it).
    if options
        .match_file
        .as_ref()
        .and_then(Option::as_deref)
        .is_none()
    {
        let assets = sf_engine::AssetRoot::resolve().root().to_path_buf();
        let file = saved_match_path(&header.identity.name, &assets).ok_or_else(|| {
            format!(
                "cannot {verb} {}: {}",
                path.display(),
                SAVED_PATH_OUTSIDE_ASSETS
            )
        })?;
        options.match_file = Some(Some(file));
    }
    if options.ai_level.is_none() {
        options.ai_level = header.identity.ai_level;
    }
    Ok(())
}

/// Why a match path in section `I` is not followed on `--load` without `--match` (WP13.1h).
pub(super) const SAVED_PATH_OUTSIDE_ASSETS: &str =
    "the save names its match by a path outside the assets; give --match";

/// The match file a save's section `I` names, under `assets` (WP13.1h): only a relative path of plain names. An
/// absolute path, a drive or root, or a `..` would let a hand-made file make `--load` read any file on the disk;
/// it is `None`, and the player gives `--match` (the load then checks the name against the file as before).
pub(super) fn saved_match_path(name: &str, assets: &Path) -> Option<PathBuf> {
    use std::path::Component;
    let rel = Path::new(name);
    let plain = !name.is_empty()
        && !name.contains('\\')
        && rel
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    plain.then(|| assets.join(rel))
}

/// Where [`write_atomic`] puts the bytes before they take the file's name: beside it, in the same directory.
pub fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    path.with_file_name(format!(".{name}.{}.tmp", std::process::id()))
}

/// Writes `bytes` to `path` so that `path` holds either its old content or all of the new: the bytes go to a
/// temporary file in the same directory ([`temp_path`]), are flushed to the disk, and the file is then renamed
/// over `path`. A write that fails leaves `path` as it was and removes the temporary file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = temp_path(path);
    let written = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written?;
    // The rename itself on the disk (a directory can be opened and flushed on Unix only).
    #[cfg(unix)]
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty())
        && let Ok(dir) = std::fs::File::open(dir)
    {
        let _ = dir.sync_all();
    }
    Ok(())
}

/// What a write that ended says: the file, or why it failed.
pub(super) fn done_of(w: Written) -> Result<SaveDone, String> {
    w.result.map(|()| SaveDone {
        path: w.meta.path,
        tick: w.meta.tick,
        bytes: w.meta.bytes,
        sim: w.meta.sim,
        file: w.took,
    })
}

impl Runner {
    /// The save asked for with `--save-at`. Once the sim thread has handed it over, the file is built here and
    /// queued for the writer thread ([`SaveWriter`]); the result is the end of that write, said on the console
    /// and noted in the hitch log with its cost. `None` while there is nothing to report (no save asked, not
    /// answered yet, or still being written). Called once per frame; the tests call it by hand.
    pub(super) fn poll_save(&mut self) -> Option<Result<SaveDone, String>> {
        self.poll_writes();
        if let Some(answer) = self.pending_save.as_ref().and_then(|p| p.0.try_take()) {
            let (_, path) = self.pending_save.take()?;
            let queued = answer
                .map_err(|e| e.to_string())
                .and_then(|parts| self.encode_save(&parts, &path, Tag::SaveAt));
            match queued {
                Ok(job) => self.writer.submit(job),
                Err(e) => return Some(self.report_save_at(&path, Err(e))),
            }
        }
        let i = self.landed.iter().position(|w| w.meta.tag == Tag::SaveAt)?;
        let w = self.landed.remove(i);
        let path = w.meta.path.clone();
        Some(self.report_save_at(&path, done_of(w)))
    }

    /// The end of a `--save-at` save: the console line and the hitch note.
    fn report_save_at(
        &mut self,
        path: &Path,
        done: Result<SaveDone, String>,
    ) -> Result<SaveDone, String> {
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
            }
            Err(e) => {
                eprintln!("sf_game: save to {}: {e}", path.display());
                let line = format!("save to {} refused: {e}", path.display());
                self.hitch.note(|| line);
            }
        }
        done
    }

    /// Says that the `--save-at` still waiting will not be written (the game ends or is replaced first).
    pub(super) fn warn_pending_save(&mut self, why: &str) {
        if let Some((_, path)) = self.pending_save.take() {
            eprintln!(
                "sf_game: --save-at: {} was not written: {why}",
                path.display()
            );
        }
    }

    /// Takes the writes that ended from the writer thread (never waits) into `landed`, where `poll_save` and
    /// `poll_files` each take their own.
    pub(super) fn poll_writes(&mut self) {
        let ended = self.writer.poll();
        self.landed.extend(ended);
    }

    /// Waits for every write queued, joins the writer thread and reports each result (a scene change and the
    /// exit: no file is left half written and no result is lost). A `--save-at` result goes to the console as
    /// `poll_save` would say it.
    pub(super) fn finish_writes(&mut self) {
        let ended = self.writer.finish();
        self.landed.extend(ended);
        while let Some(i) = self.landed.iter().position(|w| w.meta.tag == Tag::SaveAt) {
            let w = self.landed.remove(i);
            let path = w.meta.path.clone();
            let _ = self.report_save_at(&path, done_of(w));
        }
        // Only what was written is told; asks still waiting are not queued here (the scene change drops them).
        self.poll_files_with(false);
    }

    /// The save file of `parts` with this game's identity and host state, built for the writer thread to put
    /// on the disk at `path`.
    pub(super) fn encode_save(
        &self,
        parts: &SaveParts,
        path: &Path,
        tag: Tag,
    ) -> Result<Job, String> {
        let identity = self
            .save_identity
            .as_ref()
            .ok_or_else(|| "only a match can be saved".to_owned())?;
        let began = Instant::now();
        let focus = self.camera.focus();
        let host = HostState::of(&self.ghosts, (focus.x, focus.y), self.camera.zoom());
        let bytes = savefile::write_bytes(
            identity,
            parts.rules_digest,
            parts.tick,
            parts.checksum,
            &parts.world,
            &parts.ais,
            &parts.log,
            &save_host::encode(&host),
        )
        .map_err(|e| e.to_string())?;
        Ok(Job {
            meta: Meta {
                tag,
                path: path.to_path_buf(),
                tick: parts.tick,
                bytes: bytes.len(),
                sim: parts.took,
                began,
            },
            data: bytes,
        })
    }

    /// Loads the save file at `path` over the running game: the match and the AI level are the file's. See
    /// [`Runner::load_with`].
    pub fn load(&mut self, path: &Path) -> Result<(), String> {
        // A replay the player started from a menu is left by a load (the new game is a played one); one from the
        // command line is not.
        if self.replay.as_ref().is_some_and(|r| !r.from_menu) {
            return Err(LOAD_WITH_REPLAY.to_owned());
        }
        let mut options = self.options.clone();
        options.replay = None;
        options.match_file = None;
        options.ai_level = None;
        options.waves = None;
        options.load = Some(path.to_path_buf());
        self.load_with(options)
    }

    /// Plays the game of `options.load` from its save instead of the running one, with the match and level of
    /// `options` (as `--load` with `--match`/`--ai` does: given ones must be the file's). All or nothing: the new
    /// scene is built first, and only then does it replace the running one, so a refused load leaves the running
    /// game as it was (same thread, same tick, same caches) and says why. Like a restart, the game that ends
    /// keeps its own record (`--record` writes it as `FILE.restartN`), and the loaded one records on.
    pub(super) fn load_with(&mut self, mut options: Options) -> Result<(), String> {
        if options.replay.is_some() {
            return Err(LOAD_WITH_REPLAY.to_owned());
        }
        options.menu = false;
        options.open_menu = None;
        options.save_at = None;
        prepare_load(&mut options)?;
        let map = make_map(&options)?;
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
            return Err(crate::menu_look::MenuLook::embedded()
                .loading
                .failed
                .clone());
        }
        Ok(())
    }
}
