//! Which missions of a campaign the player has won, and the small file that keeps it (WP12.8-6,
//! `docs/rules/menus.md` "The campaign").
//!
//! The file lies beside the settings file (its name is `campaign.file` of `menu_look.ron`) and holds a format number and, per campaign, the
//! ids of the missions won. It is written once when a mission is won ([`ProgressStore::win`]) and read when the
//! campaign screen opens. It is read again before each write and its wins are kept, so a second game that runs beside
//! this one loses nothing it wrote before. There is no lock: of two wins written in the same moment one can be lost.
//!
//! A file that cannot be used never stops the game; the screen says so. There are two kinds. **What it says is no use**
//! (broken, or of a newer format): it is written over only after a copy of it was made under a free name. **It cannot be
//! read at all** (another program holds it, no permission): what it says is unknown, so it is never written over. In both
//! kinds the wins this session knows of stay; a win that could not be written goes along with the next one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::runner::write_atomic;

/// The number of the file's format. A file with a higher number is of a newer game.
pub const FORMAT: u32 = 1;

/// The most copies of unusable files that are kept; with all names taken nothing is written over.
const MAX_COPIES: u32 = 99;

/// What the file holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    /// [`FORMAT`] of the game that wrote it.
    pub format: u32,
    /// Per campaign id, the ids of the missions won. An id this game does not know is kept as it is.
    pub done: BTreeMap<String, BTreeSet<String>>,
}

impl Default for Progress {
    fn default() -> Progress {
        Progress {
            format: FORMAT,
            done: BTreeMap::new(),
        }
    }
}

impl Progress {
    fn has(&self, campaign: &str, mission: &str) -> bool {
        self.done.get(campaign).is_some_and(|m| m.contains(mission))
    }

    fn add(&mut self, campaign: &str, mission: &str) {
        self.done
            .entry(campaign.to_owned())
            .or_default()
            .insert(mission.to_owned());
    }

    fn merge(&mut self, other: &Progress) {
        for (campaign, missions) in &other.done {
            self.done
                .entry(campaign.clone())
                .or_default()
                .extend(missions.iter().cloned());
        }
    }

    /// Takes out what `other` has.
    fn remove(&mut self, other: &Progress) {
        for (campaign, missions) in &mut self.done {
            missions.retain(|m| !other.has(campaign, m));
        }
    }

    fn is_empty(&self) -> bool {
        self.done.values().all(BTreeSet::is_empty)
    }
}

/// Why the progress shown is not simply what the file says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The file was read and is not a progress file.
    Broken,
    /// The file is of a newer format.
    Newer,
    /// The file is there and cannot be read now, so nobody knows what it says.
    Unreadable,
    /// A win could not be written: it counts until the game is left.
    Unsaved,
}

/// What reading the file gave.
#[derive(Debug, PartialEq, Eq)]
enum Read {
    Missing,
    Good(Progress),
    Newer(u32),
    Broken(String),
    Unreadable(String),
}

/// Only the number, whatever else a newer game put in the file.
#[derive(Deserialize)]
struct Head {
    format: u32,
}

fn parse(text: &str) -> Read {
    let head: Head = match ron::from_str(text) {
        Ok(head) => head,
        Err(e) => return Read::Broken(e.to_string()),
    };
    if head.format > FORMAT {
        return Read::Newer(head.format);
    }
    if head.format == 0 {
        return Read::Broken("format 0".to_owned());
    }
    match ron::from_str(text) {
        Ok(progress) => Read::Good(progress),
        Err(e) => Read::Broken(e.to_string()),
    }
}

fn read(path: &Path) -> Read {
    judge(std::fs::read(path))
}

/// What the bytes of the file, or the error of reading them, mean. Only bytes can be broken: an error says nothing about
/// what is in the file.
fn judge(bytes: std::io::Result<Vec<u8>>) -> Read {
    match bytes {
        Ok(bytes) => match std::str::from_utf8(&bytes) {
            Ok(text) => parse(text),
            Err(e) => Read::Broken(e.to_string()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Read::Missing,
        Err(e) => Read::Unreadable(e.to_string()),
    }
}

/// Copies the unusable file at `path` to the first free name `NAME.old-N.ron` beside it.
fn keep_copy(path: &Path) -> Result<PathBuf, String> {
    let to = (1..=MAX_COPIES)
        .map(|n| path.with_extension(format!("old-{n}.ron")))
        .find(|to| !to.exists())
        .ok_or("no free name for a copy")?;
    // On the disk before the file itself is written over, and whole or not there at all.
    std::fs::read(path)
        .and_then(|bytes| write_atomic(&to, &bytes))
        .map_err(|e| format!("cannot copy it: {e}"))?;
    Ok(to)
}

/// Writes `progress` to `path` as the saved games are written ([`write_atomic`]): the old file stays until all of the new
/// one is on the disk.
fn write(path: &Path, progress: &Progress) -> Result<(), String> {
    let text = ron::ser::to_string_pretty(progress, ron::ser::PrettyConfig::default())
        .map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_atomic(path, text.as_bytes()).map_err(|e| e.to_string())
}

/// The progress of this session and where it is kept.
#[derive(Debug, Default)]
pub struct ProgressStore {
    /// `None` = a run that keeps nothing (a benchmark, screenshots, no settings folder).
    path: Option<PathBuf>,
    /// What the file said when it was last read or written.
    disk: Progress,
    /// Wins that are not in the file, as far as this session knows.
    session: Progress,
    trouble: Option<Trouble>,
}

impl ProgressStore {
    /// Keeps the progress at `path`; nothing is read yet.
    pub fn new(path: Option<PathBuf>) -> ProgressStore {
        ProgressStore {
            path,
            ..ProgressStore::default()
        }
    }

    /// The progress file `name` beside the settings file `settings`; nothing is kept when that is the settings file
    /// itself (the player may give the settings file any name).
    pub fn beside(settings: &Path, name: &str) -> ProgressStore {
        let path = settings.with_file_name(name);
        ProgressStore::new((path != settings).then_some(path))
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// What is wrong, for the line on the campaign screen.
    pub fn trouble(&self) -> Option<Trouble> {
        self.trouble
    }

    /// The missions of `campaign` that were won, in the file or in this session.
    pub fn done(&self, campaign: &str) -> BTreeSet<String> {
        let mut all = self.disk.clone();
        all.merge(&self.session);
        all.done.remove(campaign).unwrap_or_default()
    }

    /// Reads the file again. Writes nothing, whatever the file is. The reason of an unusable file goes to stderr.
    pub fn refresh(&mut self) {
        if let Some(found) = self.path.as_deref().map(read) {
            self.take(found);
        }
    }

    /// Takes over what reading the file gave. A good file is the truth. Any other one takes no win away that this session
    /// knows of.
    fn take(&mut self, found: Read) {
        let (disk, trouble) = match found {
            Read::Missing => (None, None),
            Read::Good(progress) => (Some(progress), None),
            Read::Newer(format) => {
                eprintln!(
                    "sf_game: the campaign progress is of format {format}, this game reads {FORMAT}"
                );
                (None, Some(Trouble::Newer))
            }
            Read::Broken(e) => {
                eprintln!("sf_game: the campaign progress is broken: {e}");
                (None, Some(Trouble::Broken))
            }
            Read::Unreadable(e) => {
                eprintln!("sf_game: cannot read the campaign progress now: {e}");
                // It most likely still says what it said.
                self.trouble = Some(if self.session.is_empty() {
                    Trouble::Unreadable
                } else {
                    Trouble::Unsaved
                });
                return;
            }
        };
        match disk {
            Some(disk) => {
                self.session.remove(&disk);
                self.disk = disk;
            }
            // The wins read earlier are in no file now: they are written with the next win.
            None => self.session.merge(&std::mem::take(&mut self.disk)),
        }
        self.trouble = trouble.or((!self.session.is_empty()).then_some(Trouble::Unsaved));
    }

    /// `mission` of `campaign` was won: writes the file, once, with every win of this session that is not in it. When
    /// there is none, nothing is written. A broken or newer file is copied first. When it cannot be read, or the copy or
    /// the write fails, the file stays as it is, the win counts for this session and [`ProgressStore::trouble`] says
    /// [`Trouble::Unsaved`].
    pub fn win(&mut self, campaign: &str, mission: &str) {
        let found = self.path.as_deref().map(read);
        self.win_over(found, campaign, mission);
    }

    /// [`ProgressStore::win`] with what reading the file just gave (`None` = there is no file to keep it in).
    fn win_over(&mut self, found: Option<Read>, campaign: &str, mission: &str) {
        let unreadable = matches!(found, Some(Read::Unreadable(_)));
        if let Some(found) = found {
            self.take(found);
        }
        if !self.disk.has(campaign, mission) {
            self.session.add(campaign, mission);
        }
        if self.session.is_empty() {
            return;
        }
        let Some(path) = self.path.clone() else {
            return;
        };
        if unreadable {
            self.trouble = Some(Trouble::Unsaved);
            return;
        }
        let unusable = matches!(self.trouble, Some(Trouble::Broken | Trouble::Newer));
        let mut all = self.disk.clone();
        all.merge(&self.session);
        let written = if unusable {
            keep_copy(&path).map(|to| {
                eprintln!(
                    "sf_game: the old campaign progress is kept as {}",
                    to.display()
                );
            })
        } else {
            Ok(())
        }
        .and_then(|()| write(&path, &all));
        match written {
            Ok(()) => {
                self.disk = all;
                self.session = Progress::default();
                self.trouble = None;
            }
            Err(e) => {
                eprintln!("sf_game: cannot save the campaign progress: {e}");
                self.trouble = Some(Trouble::Unsaved);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for a test, removed when the test ends.
    struct Dir(PathBuf);

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn dir(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("sf_progress_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn at(d: &Dir) -> PathBuf {
        d.0.join("campaign.ron")
    }

    fn files(d: &Dir) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&d.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn list(store: &ProgressStore) -> Vec<String> {
        store.done("f1").into_iter().collect()
    }

    #[test]
    fn a_win_is_written_beside_the_settings_and_read_again() {
        let d = dir("round");
        let mut a = ProgressStore::beside(&d.0.join("settings.ron"), "campaign.ron");
        assert_eq!(a.path(), Some(at(&d).as_path()));
        a.refresh();
        assert_eq!((list(&a), a.trouble()), (vec![], None));
        assert!(files(&d).is_empty(), "reading writes nothing");
        a.win("f1", "F1-M01");
        assert_eq!(files(&d), ["campaign.ron"], "no temporary file stays");
        let text = std::fs::read_to_string(at(&d)).unwrap();
        assert!(text.contains("format: 1"), "{text}");
        let mut b = ProgressStore::new(Some(at(&d)));
        assert_eq!(list(&b), [""; 0], "nothing is read before it is asked for");
        b.refresh();
        assert_eq!((list(&b), b.trouble()), (vec!["F1-M01".to_owned()], None));
        assert!(b.done("f2").is_empty(), "each campaign has its own");
        // Settings kept in a file of that very name are never written over.
        let same = ProgressStore::beside(&at(&d), "campaign.ron");
        assert_eq!(same.path(), None);
    }

    /// The same mission won again does not touch the file.
    #[test]
    fn a_second_win_of_the_same_mission_writes_nothing() {
        let d = dir("second");
        // The same content written another way: a write would change the bytes.
        let own = "/* mine */ (format: 1, done: {\"f1\": [\"F1-M01\"]})";
        std::fs::write(at(&d), own).unwrap();
        let mut s = ProgressStore::new(Some(at(&d)));
        s.win("f1", "F1-M01");
        assert_eq!(std::fs::read_to_string(at(&d)).unwrap(), own);
        s.win("f1", "F1-M02");
        assert_eq!(list(&s), ["F1-M01", "F1-M02"]);
        assert_ne!(std::fs::read_to_string(at(&d)).unwrap(), own);
    }

    /// Two games open, one win after the other: what the other one wrote since is kept.
    #[test]
    fn a_win_keeps_what_is_on_the_disk() {
        let d = dir("two");
        let mut a = ProgressStore::new(Some(at(&d)));
        let mut b = ProgressStore::new(Some(at(&d)));
        a.refresh();
        b.refresh();
        a.win("f1", "F1-M01");
        b.win("f1", "F1-M02");
        a.refresh();
        assert_eq!(list(&a), ["F1-M01", "F1-M02"]);
    }

    /// A broken or newer file: nothing crashes, nothing is written by looking, and a win keeps a copy of it, byte for
    /// byte, under a name that was free.
    #[test]
    fn an_unusable_file_is_copied_before_it_is_written_over() {
        for (name, bytes, trouble) in [
            (
                "broken",
                &b"(format: 1, done: {\"f1\": ["[..],
                Trouble::Broken,
            ),
            ("no_number", &b"(done: {})"[..], Trouble::Broken),
            ("zero", &b"(format: 0, done: {})"[..], Trouble::Broken),
            ("not_text", &b"\xff\xfe\x00"[..], Trouble::Broken),
            ("empty", &b""[..], Trouble::Broken),
            (
                "newer",
                &b"(format: 2, done: [\"another shape\"], stars: 3)"[..],
                Trouble::Newer,
            ),
        ] {
            let d = dir(name);
            std::fs::write(at(&d), bytes).unwrap();
            std::fs::write(d.0.join("campaign.old-1.ron"), "an older copy").unwrap();
            let mut s = ProgressStore::new(Some(at(&d)));
            s.refresh();
            assert_eq!((s.trouble(), list(&s)), (Some(trouble), vec![]), "{name}");
            assert_eq!(std::fs::read(at(&d)).unwrap(), bytes, "{name}: only read");
            s.win("f1", "F1-M01");
            assert_eq!(s.trouble(), None, "{name}");
            assert_eq!(
                std::fs::read(d.0.join("campaign.old-2.ron")).unwrap(),
                bytes,
                "{name}: the copy"
            );
            assert_eq!(
                std::fs::read(d.0.join("campaign.old-1.ron")).unwrap(),
                b"an older copy",
                "{name}: a copy is never written over"
            );
            s.refresh();
            assert_eq!((s.trouble(), list(&s)), (None, vec!["F1-M01".to_owned()]));
        }
    }

    fn on_disk(d: &Dir) -> Vec<String> {
        let mut s = ProgressStore::new(Some(at(d)));
        s.refresh();
        assert_eq!(s.trouble(), None);
        list(&s)
    }

    /// A file held for a moment by another program: it is not written over and not copied, the wins stay known, and the
    /// next win writes the one that was not stored too. Also in a game that had not read the file before.
    #[test]
    fn an_error_of_reading_never_leads_to_writing_over_the_file() {
        for known in [true, false] {
            let d = dir(if known { "held_known" } else { "held_new" });
            let before = "/* as it was */ (format: 1, done: {\"f1\": [\"F1-M01\", \"F1-M02\"]})";
            std::fs::write(at(&d), before).unwrap();
            let held = || judge(Err(std::io::ErrorKind::PermissionDenied.into()));
            assert!(matches!(held(), Read::Unreadable(_)));
            let mut s = ProgressStore::new(Some(at(&d)));
            if known {
                s.refresh();
            }
            // Looking at the list while it is held: the wins stay, the trouble is said.
            s.take(held());
            assert_eq!(s.trouble(), Some(Trouble::Unreadable));
            assert_eq!(list(&s).len(), if known { 2 } else { 0 });
            // A win of a mission that is in the file has nothing to store.
            if known {
                s.win_over(Some(held()), "f1", "F1-M02");
                assert_eq!(s.trouble(), Some(Trouble::Unreadable));
            }
            s.win_over(Some(held()), "f1", "F1-M03");
            assert_eq!(s.trouble(), Some(Trouble::Unsaved));
            assert_eq!(list(&s).len(), if known { 3 } else { 1 });
            assert_eq!(files(&d), ["campaign.ron"], "no copy");
            assert_eq!(std::fs::read_to_string(at(&d)).unwrap(), before);
            // Held again when the list opens: the win that is not stored is what matters.
            s.take(held());
            assert_eq!(s.trouble(), Some(Trouble::Unsaved));
            s.win("f1", "F1-M04");
            assert_eq!(s.trouble(), None);
            assert_eq!(on_disk(&d), ["F1-M01", "F1-M02", "F1-M03", "F1-M04"]);
            assert_eq!(files(&d), ["campaign.ron"], "nothing was broken");
        }
    }

    /// The file goes bad, or goes away, while the game runs: the wins read before that are written again.
    #[test]
    fn wins_read_earlier_in_the_session_outlive_a_file_that_goes_bad() {
        for (name, now) in [
            ("bad_later", Some("")),
            ("newer_later", Some("(format: 2)")),
            ("gone_later", None),
        ] {
            let d = dir(name);
            std::fs::write(at(&d), "(format: 1, done: {\"f1\": [\"F1-M01\"]})").unwrap();
            let mut s = ProgressStore::new(Some(at(&d)));
            s.refresh();
            match now {
                Some(text) => std::fs::write(at(&d), text).unwrap(),
                None => std::fs::remove_file(at(&d)).unwrap(),
            }
            s.refresh();
            assert_eq!(list(&s), ["F1-M01"], "{name}");
            assert!(s.trouble().is_some(), "{name}");
            s.win("f1", "F1-M02");
            assert_eq!(on_disk(&d), ["F1-M01", "F1-M02"], "{name}");
            let copy = std::fs::read_to_string(d.0.join("campaign.old-1.ron")).ok();
            assert_eq!(copy.as_deref(), now, "{name}: the copy");
        }
    }

    /// The write fails (a full disk, a folder that cannot be written; here a folder stands where the temporary file goes):
    /// the old file stays whole, and the win goes along with the next write, also when that one is for a mission the file
    /// has by then.
    #[test]
    fn a_failed_write_keeps_the_file_and_the_win_goes_with_the_next_one() {
        let d = dir("full");
        let before = "/* as it was */ (format: 1, done: {\"f1\": [\"F1-M01\"]})";
        std::fs::write(at(&d), before).unwrap();
        let blocked =
            d.0.join(format!(".campaign.ron.{}.tmp", std::process::id()));
        std::fs::create_dir(&blocked).unwrap();
        let mut s = ProgressStore::new(Some(at(&d)));
        s.win("f1", "F1-M02");
        assert_eq!(
            (s.trouble(), list(&s)),
            (
                Some(Trouble::Unsaved),
                vec!["F1-M01".to_owned(), "F1-M02".to_owned()]
            )
        );
        assert_eq!(std::fs::read_to_string(at(&d)).unwrap(), before);
        std::fs::remove_dir(&blocked).unwrap();
        assert_eq!(files(&d), ["campaign.ron"], "nothing is left behind");
        // The first mission is played and won again: it is in the file, the second is not.
        s.win("f1", "F1-M01");
        assert_eq!(s.trouble(), None);
        assert_eq!(on_disk(&d), ["F1-M01", "F1-M02"]);
    }

    /// No copy, no write: with every name for a copy taken a broken file stays.
    #[test]
    fn without_a_free_name_for_the_copy_a_broken_file_stays() {
        let d = dir("names");
        std::fs::write(at(&d), "broken").unwrap();
        for n in 1..=99 {
            std::fs::write(d.0.join(format!("campaign.old-{n}.ron")), "").unwrap();
        }
        let mut s = ProgressStore::new(Some(at(&d)));
        s.win("f1", "F1-M01");
        assert_eq!(s.trouble(), Some(Trouble::Unsaved));
        assert_eq!(list(&s), ["F1-M01"]);
        assert_eq!(std::fs::read_to_string(at(&d)).unwrap(), "broken");
    }

    /// A real file error, through the disk: the win counts for the session and is written with the next one that can be.
    #[test]
    fn a_folder_in_the_place_of_the_file_stays_and_the_win_counts_for_the_session() {
        let d = dir("folder");
        // It can be neither read nor renamed over.
        std::fs::create_dir(at(&d)).unwrap();
        std::fs::write(at(&d).join("keep"), "x").unwrap();
        let mut s = ProgressStore::new(Some(at(&d)));
        s.win("f1", "F1-M01");
        assert_eq!(
            (s.trouble(), list(&s)),
            (Some(Trouble::Unsaved), vec!["F1-M01".to_owned()])
        );
        assert!(at(&d).join("keep").exists());
        std::fs::remove_dir_all(at(&d)).unwrap();
        s.refresh();
        assert_eq!(s.trouble(), Some(Trouble::Unsaved), "still not written");
        s.win("f1", "F1-M02");
        assert_eq!(s.trouble(), None);
        let mut again = ProgressStore::new(Some(at(&d)));
        again.refresh();
        assert_eq!(list(&again), ["F1-M01", "F1-M02"], "both are written now");
    }

    #[test]
    fn without_a_place_the_progress_lasts_as_long_as_the_session() {
        let mut s = ProgressStore::new(None);
        s.win("f1", "F1-M01");
        s.refresh();
        assert_eq!((list(&s), s.trouble()), (vec!["F1-M01".to_owned()], None));
    }

    /// A mission id this game does not know stays in the file.
    #[test]
    fn unknown_ids_are_kept() {
        let d = dir("unknown");
        std::fs::write(
            at(&d),
            "(format: 1, done: {\"f2\": [\"F2-M07\"], \"f1\": [\"F1-M42\"]}, later: 5)",
        )
        .unwrap();
        let mut s = ProgressStore::new(Some(at(&d)));
        s.win("f1", "F1-M01");
        s.refresh();
        assert_eq!(list(&s), ["F1-M01", "F1-M42"]);
        assert!(s.done("f2").contains("F2-M07"));
    }
}
