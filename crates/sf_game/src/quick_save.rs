//! Quick save, quick load and autosave (WP13.3a): where the files are, which one the next autosave
//! overwrites, which one a quick load takes, and when an autosave is due. Rules in `docs/rules/save.md`
//! ("WP13.3a").
//!
//! Presentation and host only: nothing here reaches `sf_sim`. The save itself is the sim thread's
//! (`SimHandle::request_save`, a message answered between two ticks, which only reads the world); the files
//! are written off the sim thread by the runner (`runner/quick_save.rs`). Every name and number is
//! `assets/config/menu_look.ron` (`saves`, `defaults.autosave_minutes`).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sf_math::TICKS_PER_SECOND;

use crate::menu_look::SavesLook;

/// Why a save was made, which says which file it goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The quick-save key or the pause menu's entry: the quick-save file.
    Quick,
    /// An autosave: the slot that was written longest ago, worked out when the file is written (so two saves
    /// in flight never choose the same one).
    Auto,
}

/// The folder of the saved games and the names of the files in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFiles {
    dir: PathBuf,
    quick: String,
    auto: Vec<String>,
}

impl SaveFiles {
    /// The saved games beside the settings file `settings`: `<folder of settings.ron>/<saves.folder>`.
    pub fn beside(settings: &Path, look: &SavesLook) -> Option<SaveFiles> {
        let parent = settings.parent().filter(|p| !p.as_os_str().is_empty())?;
        Some(SaveFiles::in_dir(parent.join(&look.folder), look))
    }

    /// The saved games in `dir`.
    pub fn in_dir(dir: PathBuf, look: &SavesLook) -> SaveFiles {
        SaveFiles {
            dir,
            quick: look.quick_file.clone(),
            auto: look.auto_files.clone(),
        }
    }

    /// The folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The file of the quick save.
    pub fn quick_path(&self) -> PathBuf {
        self.dir.join(&self.quick)
    }

    /// The file of autosave slot `slot`.
    pub fn auto_path(&self, slot: usize) -> PathBuf {
        self.dir.join(&self.auto[slot])
    }

    /// The file a save of `kind` goes to now.
    pub fn path_of(&self, kind: Kind) -> PathBuf {
        match kind {
            Kind::Quick => self.quick_path(),
            Kind::Auto => self.auto_path(self.next_auto()),
        }
    }

    /// How many autosave slots there are.
    pub fn slots(&self) -> usize {
        self.auto.len()
    }

    /// The time each autosave slot's file was written, `None` for a slot with no file.
    fn auto_times(&self) -> Vec<Option<SystemTime>> {
        (0..self.slots())
            .map(|s| modified(&self.auto_path(s)))
            .collect()
    }

    /// The slot the next autosave overwrites: an empty one first, else the one written longest ago.
    pub fn next_auto(&self) -> usize {
        oldest_slot(&self.auto_times())
    }

    /// The newest save file there is, the quick save or an autosave; `None` when there is none.
    pub fn latest(&self) -> Option<PathBuf> {
        let mut found: Vec<(PathBuf, SystemTime)> = Vec::new();
        for path in
            std::iter::once(self.quick_path()).chain((0..self.slots()).map(|s| self.auto_path(s)))
        {
            if let Some(t) = modified(&path) {
                found.push((path, t));
            }
        }
        newest(found)
    }
}

/// When the file at `path` was last written, `None` when it is not a readable file.
fn modified(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    meta.modified().ok()
}

/// The slot to overwrite: the first with no file, else the one with the oldest time (the lowest index when two
/// are equal).
pub fn oldest_slot(times: &[Option<SystemTime>]) -> usize {
    if let Some(i) = times.iter().position(Option::is_none) {
        return i;
    }
    times
        .iter()
        .enumerate()
        .min_by_key(|(i, t)| (**t, *i))
        .map_or(0, |(i, _)| i)
}

/// The path with the newest time (the first listed when two are equal).
pub fn newest(found: Vec<(PathBuf, SystemTime)>) -> Option<PathBuf> {
    let mut best: Option<(PathBuf, SystemTime)> = None;
    for (path, time) in found {
        if best.as_ref().is_none_or(|(_, t)| time > *t) {
            best = Some((path, time));
        }
    }
    best.map(|(p, _)| p)
}

/// When the next autosave is due: counted in sim ticks (game time), never by a clock. `due` is asked once per
/// frame with the tick the game has reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Autosave {
    /// Ticks between two autosaves; `None` = autosave is off.
    every: Option<u64>,
    /// The tick from which the next one is due.
    next: u64,
}

impl Autosave {
    /// The ticks of `minutes` minutes of game time; `None` for 0 (off).
    pub fn ticks_of(minutes: u32) -> Option<u64> {
        (minutes > 0).then(|| u64::from(minutes) * 60 * u64::from(TICKS_PER_SECOND))
    }

    /// An autosave every `minutes` minutes of game time (0 = off), the first one that long after `tick`.
    pub fn new(minutes: u32, tick: u64) -> Autosave {
        Autosave::every_ticks(Autosave::ticks_of(minutes), tick)
    }

    /// An autosave every `ticks` ticks (`None` = off), the first one that long after `tick`.
    pub fn every_ticks(ticks: Option<u64>, tick: u64) -> Autosave {
        let every = ticks.filter(|&t| t > 0);
        Autosave {
            every,
            next: every.map_or(0, |e| tick.saturating_add(e)),
        }
    }

    /// The interval in ticks, `None` when off.
    pub fn every(&self) -> Option<u64> {
        self.every
    }

    /// The tick from which the next autosave is due (meaningless when off).
    pub fn next(&self) -> u64 {
        self.next
    }

    /// Takes a new interval (the settings changed) and counts from `tick` again; the same interval keeps the
    /// schedule.
    pub fn set_minutes(&mut self, minutes: u32, tick: u64) {
        if Autosave::ticks_of(minutes) != self.every {
            *self = Autosave::new(minutes, tick);
        }
    }

    /// Whether an autosave is due at `tick`; when it is, the next one is one interval after `tick`.
    pub fn due(&mut self, tick: u64) -> bool {
        match self.every {
            Some(every) if tick >= self.next => {
                self.next = tick.saturating_add(every);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
