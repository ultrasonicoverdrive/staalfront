//! Quick save, quick load and autosave (WP13.3a): where the files are, which one the next autosave
//! overwrites, which one a quick load takes, and when an autosave is due. Rules in `docs/rules/save.md`
//! ("WP13.3a").
//!
//! Presentation and host only: nothing here reaches `sf_sim`. The save itself is the sim thread's
//! (`SimHandle::request_save`, a message answered between two ticks, which only reads the world); the files
//! are written off the sim thread by the runner (`runner/quick_save.rs`). Every name and number is
//! `assets/config/menu_look.ron` (`saves`, `defaults.autosave_minutes`).

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sf_headless::savefile::{self, Header, SaveFileError, SaveKind};
use sf_math::TICKS_PER_SECOND;

use crate::menu_look::{FileKind, MenuLook, SavesLook};

/// The extension of a save file: part of the file format (like its magic `SFSG`), not a look.
pub const EXTENSION: &str = "sfsg";

/// Why a save was made, which says which file it goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The quick-save key or the pause menu's entry: the quick-save file.
    Quick,
    /// An autosave: the slot that was written longest ago, worked out when the file is written (so two saves
    /// in flight never choose the same one).
    Auto,
    /// The last finished match (WP13.2c): the file `last_match.sfsg`. It is written once, at the first frame that
    /// shows the result, and is a replay only: no quick load takes it.
    Last,
}

/// The folder of the saved games and the names of the files in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFiles {
    dir: PathBuf,
    quick: String,
    auto: Vec<String>,
    last: String,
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
            last: look.last_file.clone(),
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

    /// The file of the last finished match (WP13.2c).
    pub fn last_path(&self) -> PathBuf {
        self.dir.join(&self.last)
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
            Kind::Last => self.last_path(),
        }
    }

    /// The file a save of `kind` goes to now, when the writes to the files in `busy` have been handed to the
    /// writer thread and are not on the disk yet (WP13.3b-3): an autosave does not take the slot of such a
    /// write (its file still shows the old time, so it would look the oldest), so two autosaves in flight go
    /// to two slots. With every slot busy there is nothing to avoid and the choice is `path_of`'s (the writes
    /// then follow each other on the thread, the last one stays).
    pub fn path_avoiding(&self, kind: Kind, busy: &[PathBuf]) -> PathBuf {
        match kind {
            Kind::Quick => self.quick_path(),
            Kind::Last => self.last_path(),
            Kind::Auto => {
                // Every slot has a write in flight: there is nothing to avoid, the plain choice stands.
                if (0..self.slots()).all(|slot| busy.contains(&self.auto_path(slot))) {
                    return self.path_of(Kind::Auto);
                }
                let written = self.auto_times();
                // A busy slot counts as written after every file there is (also after one with a time in
                // the future, which a clock that was set back leaves behind).
                let newest = written
                    .iter()
                    .flatten()
                    .copied()
                    .fold(SystemTime::now(), SystemTime::max);
                let times: Vec<Option<SystemTime>> = written
                    .into_iter()
                    .enumerate()
                    .map(|(slot, t)| {
                        if busy.contains(&self.auto_path(slot)) {
                            Some(newest)
                        } else {
                            t
                        }
                    })
                    .collect();
                self.auto_path(oldest_slot(&times, &|slot| tick_of(&self.auto_path(slot))))
            }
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

    /// The slot the next autosave overwrites: an empty one first, else the one written longest ago; two written
    /// at the same time (the file system's clock is coarse) are told apart by the tick in their header (WP13.3b-1).
    pub fn next_auto(&self) -> usize {
        oldest_slot(&self.auto_times(), &|slot| tick_of(&self.auto_path(slot)))
    }

    /// The newest save file of the match `name` played at AI level `ai_level` (the identity of section `I`), the
    /// quick save or an autosave, never the last match's replay file (WP13.2c); `None` when there is none. Newest is the modification time, then the tick in the
    /// header, then the slot (the quick save first). A file whose header cannot be read, or that is another
    /// match's, is not a candidate (WP13.3b-1: F9 stays within the running match).
    pub fn newest_of(&self, name: &str, ai_level: Option<&str>) -> Option<PathBuf> {
        let mut best: Option<(PathBuf, SystemTime, u64)> = None;
        for path in
            std::iter::once(self.quick_path()).chain((0..self.slots()).map(|s| self.auto_path(s)))
        {
            let Some(time) = modified(&path) else {
                continue;
            };
            let Some(header) = std::fs::read(&path)
                .ok()
                .and_then(|b| savefile::read_offered(&b).ok())
            else {
                continue;
            };
            if header.identity.name != name || header.identity.ai_level.as_deref() != ai_level {
                continue;
            }
            let tick = header.tick.0;
            if best
                .as_ref()
                .is_none_or(|(_, t, k)| (time, tick) > (*t, *k))
            {
                best = Some((path, time, tick));
            }
        }
        best.map(|(p, _, _)| p)
    }
}

/// The header of the save file at `path`, `None` when it cannot be read or is not a save file this build reads.
fn header_of(path: &Path) -> Option<Header> {
    savefile::read_header(&std::fs::read(path).ok()?).ok()
}

/// The tick a save file holds, 0 when its header cannot be read (so an unreadable file counts as the oldest).
fn tick_of(path: &Path) -> u64 {
    header_of(path).map_or(0, |h| h.tick.0)
}

/// When the file at `path` was last written, `None` when it is not a readable file.
fn modified(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    meta.modified().ok()
}

/// The slot to overwrite: the first with no file, else the one with the oldest time; slots with the same time are
/// told apart by `tick_of` (the lower tick is the older save), then the lowest index. `tick_of` is only asked
/// when two slots have the oldest time.
pub fn oldest_slot(times: &[Option<SystemTime>], tick_of: &dyn Fn(usize) -> u64) -> usize {
    if let Some(i) = times.iter().position(Option::is_none) {
        return i;
    }
    let Some(oldest) = times.iter().min() else {
        return 0;
    };
    let tied: Vec<usize> = (0..times.len()).filter(|&i| times[i] == *oldest).collect();
    match tied.as_slice() {
        [only] => *only,
        _ => tied
            .iter()
            .copied()
            .min_by_key(|&i| (tick_of(i), i))
            .unwrap_or(0),
    }
}

/// The ticks of the game time `tick` as `mm:ss` (20 ticks to the second; minutes keep counting past 99).
pub fn game_time(tick: u64) -> String {
    let secs = tick / u64::from(TICKS_PER_SECOND);
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

/// The UTC date (`YYYY-MM-DD`) and time (`HH:MM`) of `t`. UTC because the standard library knows no local time
/// zone and the game takes no dependency for one; the list says "UTC" beside it.
pub fn utc_date_time(t: SystemTime) -> (String, String) {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Days since 1970-01-01 to a civil date (Hinnant's algorithm, in unsigned integers: 1970 onward).
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (
        format!("{year:04}-{month:02}-{day:02}"),
        format!("{:02}:{:02}", rest / 3_600, rest % 3_600 / 60),
    )
}

/// Why a file of the load list cannot be loaded, or that it can (as far as its header says).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowStatus {
    /// The header reads and the match file is there: the row has a Load button. (A changed rules digest shows
    /// only at the load itself.)
    Ok,
    /// Written by an older format of this game.
    Older,
    /// Written by a newer format.
    Newer,
    /// Cannot be read, fails its hash, or is no save of a match.
    Damaged,
    /// The match the save names is not among the assets.
    MatchMissing,
}

/// What the header of a row tells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowInfo {
    /// The match as section `I` names it (a path relative to the assets).
    pub name: String,
    /// The AI level, `None` for a match without a computer opponent.
    pub ai_level: Option<String>,
    /// The ticks the game had run.
    pub tick: u64,
}

impl RowInfo {
    /// The match's file name without its folder and extension (`m1_ai` for `matches/m1_ai.ron`).
    pub fn match_stem(&self) -> &str {
        let file = self.name.rsplit(['/', '\\']).next().unwrap_or(&self.name);
        file.rsplit_once('.').map_or(file, |(stem, _)| stem)
    }
}

/// One row of the load list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveRow {
    pub path: PathBuf,
    /// The file's name in the folder.
    pub file: String,
    pub kind: FileKind,
    /// What the player reads for the file (`saves.names`, else the file name).
    pub label: String,
    /// When the file was written.
    pub modified: Option<SystemTime>,
    /// From the header; `None` when the header could not be read.
    pub info: Option<RowInfo>,
    pub status: RowStatus,
}

impl SaveRow {
    /// The tick the file holds (0 when its header could not be read).
    pub fn tick(&self) -> u64 {
        self.info.as_ref().map_or(0, |i| i.tick)
    }
}

/// A button a row can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAction {
    Load,
    /// Play the save from the start of its match as a replay (WP13.2c).
    Watch,
    Delete,
}

/// The buttons of a row, left to right, by what kind of file it is and whether it can be loaded: a row that can be
/// read has Watch from start (every save holds its match's whole log, WP13.2c), and Load unless it is the last
/// match's file, which is a replay only; every row can be deleted. The one place that decides it.
pub fn row_actions(kind: FileKind, status: RowStatus) -> Vec<RowAction> {
    match (kind, status) {
        (FileKind::LastMatch, RowStatus::Ok) => vec![RowAction::Watch, RowAction::Delete],
        (_, RowStatus::Ok) => vec![RowAction::Load, RowAction::Watch, RowAction::Delete],
        (_, RowStatus::Older | RowStatus::Newer | RowStatus::Damaged | RowStatus::MatchMissing) => {
            vec![RowAction::Delete]
        }
    }
}

/// The status and, when the header reads, the info of the save file at `path`. `match_exists` says whether the
/// match a save names is among the assets.
fn read_row(path: &Path, match_exists: &dyn Fn(&str) -> bool) -> (RowStatus, Option<RowInfo>) {
    let Ok(bytes) = std::fs::read(path) else {
        return (RowStatus::Damaged, None);
    };
    match savefile::read_offered(&bytes) {
        Ok(h) if h.identity.kind != SaveKind::Match => (RowStatus::Damaged, None),
        Ok(h) => {
            let missing = !match_exists(&h.identity.name);
            let info = RowInfo {
                name: h.identity.name,
                ai_level: h.identity.ai_level,
                tick: h.tick.0,
            };
            let status = if missing {
                RowStatus::MatchMissing
            } else {
                RowStatus::Ok
            };
            (status, Some(info))
        }
        Err(SaveFileError::Version { found, reads, .. }) => {
            let status = if found < reads {
                RowStatus::Older
            } else {
                RowStatus::Newer
            };
            (status, None)
        }
        Err(_) => (RowStatus::Damaged, None),
    }
}

/// Where a file comes in a full tie, as F9 chooses (`SaveFiles::newest_of`): the quick save, then the autosave
/// slots in slot order (their place in `auto_files`, not their name), then any other file. The last number only
/// orders files of one kind, and only an autosave has a slot.
fn tie_rank(kind: FileKind, file: &str, auto_files: &[String]) -> (u8, usize) {
    match kind {
        FileKind::Quick => (0, 0),
        FileKind::Auto => (
            1,
            auto_files
                .iter()
                .position(|f| f == file)
                .unwrap_or(auto_files.len()),
        ),
        FileKind::LastMatch => (2, 0),
        FileKind::Other => (3, 0),
    }
}

/// Newest first: modification time, then the tick in the header, then the quick save before the autosave slots
/// (in slot order, `auto_files` as `SaveFiles` names them) before any other file, then the file name.
pub fn sort_rows(rows: &mut [SaveRow], auto_files: &[String]) {
    rows.sort_by(|a, b| -> Ordering {
        b.modified
            .cmp(&a.modified)
            .then(b.tick().cmp(&a.tick()))
            // A full tie (same time, same tick): the order F9 chooses in (`SaveFiles::newest_of` keeps the first
            // of the quick save, then the autosave slots by slot index), then the name.
            .then_with(|| {
                tie_rank(a.kind, &a.file, auto_files).cmp(&tie_rank(b.kind, &b.file, auto_files))
            })
            .then_with(|| a.file.cmp(&b.file))
    });
}

/// Every `*.sfsg` file in `dir` as a row, newest first, each header read once (the list reads when it opens, never
/// per frame). A folder that is not there has no rows. `match_exists` says whether a match path of a save is
/// among the assets.
pub fn read_rows(dir: &Path, look: &MenuLook, match_exists: &dyn Fn(&str) -> bool) -> Vec<SaveRow> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let is_save = path.extension().and_then(|e| e.to_str()) == Some(EXTENSION);
        let Some(modified) = modified(&path).filter(|_| is_save) else {
            continue;
        };
        let file = entry.file_name().to_string_lossy().into_owned();
        let (kind, label) = look.save_name(&file);
        let (status, info) = read_row(&path, match_exists);
        rows.push(SaveRow {
            path,
            file,
            kind,
            label,
            modified: Some(modified),
            info,
            status,
        });
    }
    sort_rows(&mut rows, &look.saves.auto_files);
    rows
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
