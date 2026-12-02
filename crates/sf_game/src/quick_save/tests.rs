//! Where the saved games are, which autosave slot is overwritten, which file a quick load takes and when an
//! autosave is due (WP13.3a). The names and numbers come from the shipped `menu_look.ron`; the tests state them
//! as literals.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::*;
use crate::menu_look::MenuLook;

fn look() -> &'static SavesLook {
    &MenuLook::embedded().saves
}

/// A scratch folder of its own, removed when the test ends.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("sf_quick_save_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The base of the file times of a test: a fixed moment, so the tests need no clock.
fn base() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

/// Writes `path` with `bytes` and gives it the time `base + secs`.
fn write_at(path: &Path, secs: u64) {
    std::fs::write(path, b"x").unwrap();
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(base() + Duration::from_secs(secs))
        .unwrap();
}

#[test]
fn the_shipped_names_and_numbers_are_pinned() {
    let l = look();
    assert_eq!(l.folder, "saves");
    assert_eq!(l.quick_file, "quick.sfsg");
    assert_eq!(l.auto_files, ["auto1.sfsg", "auto2.sfsg", "auto3.sfsg"]);
    assert_eq!(l.notice_ms, 3000);
    assert_eq!(l.autosave_minutes_max, 60);
    assert_eq!(MenuLook::embedded().defaults.autosave_minutes, 5);
    // The sim runs at 20 ticks a second: five minutes are 6000 ticks.
    assert_eq!(Autosave::ticks_of(5), Some(6_000));
    assert_eq!(Autosave::ticks_of(1), Some(1_200));
    assert_eq!(Autosave::ticks_of(0), None);
}

#[test]
fn the_folder_lies_beside_the_settings_file() {
    let files = SaveFiles::beside(Path::new("/home/p/.config/staalfront/settings.ron"), look())
        .expect("a settings file has a folder");
    assert_eq!(files.dir(), Path::new("/home/p/.config/staalfront/saves"));
    assert_eq!(
        files.quick_path(),
        Path::new("/home/p/.config/staalfront/saves/quick.sfsg")
    );
    assert_eq!(
        files.auto_path(2),
        Path::new("/home/p/.config/staalfront/saves/auto3.sfsg")
    );
    assert_eq!(files.slots(), 3);
    // A bare file name has no folder to put the saves beside.
    assert_eq!(SaveFiles::beside(Path::new("settings.ron"), look()), None);
}

#[test]
fn the_slot_to_overwrite_is_an_empty_one_then_the_oldest() {
    let t = |s: u64| Some(base() + Duration::from_secs(s));
    assert_eq!(oldest_slot(&[t(5), t(3), t(9)]), 1);
    assert_eq!(oldest_slot(&[t(5), t(8), t(9)]), 0);
    assert_eq!(oldest_slot(&[t(5), t(8), t(1)]), 2);
    // A slot with no file comes before any old one.
    assert_eq!(oldest_slot(&[t(5), None, t(1)]), 1);
    assert_eq!(oldest_slot(&[None, None, None]), 0);
    // Equal times: the lowest index.
    assert_eq!(oldest_slot(&[t(4), t(4), t(4)]), 0);
}

/// Autosaves rotate: the first three fill the three slots, and from then on each overwrites the oldest, so the
/// order of the slots is 1, 2, 3, 1, 2, 3, ...
#[test]
fn autosaves_rotate_and_overwrite_the_oldest() {
    let dir = Dir::new("rotate");
    let files = SaveFiles::in_dir(dir.0.join("saves"), look());
    std::fs::create_dir_all(files.dir()).unwrap();
    let mut order = Vec::new();
    for round in 0..7u64 {
        let path = files.path_of(Kind::Auto);
        order.push(path.file_name().unwrap().to_string_lossy().into_owned());
        // Each save is newer than the one before it.
        write_at(&path, 100 + round);
    }
    assert_eq!(
        order,
        [
            "auto1.sfsg",
            "auto2.sfsg",
            "auto3.sfsg",
            "auto1.sfsg",
            "auto2.sfsg",
            "auto3.sfsg",
            "auto1.sfsg"
        ]
    );
}

/// The oldest slot is overwritten whatever its number: slot 2 is the oldest here.
#[test]
fn the_oldest_autosave_is_the_one_that_goes_whatever_its_number() {
    let dir = Dir::new("oldest");
    let files = SaveFiles::in_dir(dir.0.join("saves"), look());
    std::fs::create_dir_all(files.dir()).unwrap();
    write_at(&files.auto_path(0), 30);
    write_at(&files.auto_path(1), 20);
    write_at(&files.auto_path(2), 10);
    assert_eq!(files.next_auto(), 2);
    assert_eq!(files.path_of(Kind::Auto), files.auto_path(2));
    assert_eq!(files.path_of(Kind::Quick), files.quick_path());
}

#[test]
fn a_quick_load_takes_the_newest_file_of_the_quick_save_and_the_autosaves() {
    let dir = Dir::new("latest");
    let files = SaveFiles::in_dir(dir.0.join("saves"), look());
    // No folder, no file: nothing to load.
    assert_eq!(files.latest(), None);
    std::fs::create_dir_all(files.dir()).unwrap();
    assert_eq!(files.latest(), None);
    write_at(&files.auto_path(1), 50);
    assert_eq!(files.latest(), Some(files.auto_path(1)));
    write_at(&files.quick_path(), 40);
    assert_eq!(
        files.latest(),
        Some(files.auto_path(1)),
        "the newer autosave"
    );
    write_at(&files.quick_path(), 60);
    assert_eq!(
        files.latest(),
        Some(files.quick_path()),
        "the newer quick save"
    );
    write_at(&files.auto_path(0), 70);
    write_at(&files.auto_path(2), 55);
    assert_eq!(files.latest(), Some(files.auto_path(0)));
}

/// A folder that has a save file's name is no save file.
#[test]
fn a_directory_is_not_a_save() {
    let dir = Dir::new("directory");
    let files = SaveFiles::in_dir(dir.0.join("saves"), look());
    std::fs::create_dir_all(files.quick_path()).unwrap();
    assert_eq!(files.latest(), None);
    // And it counts as an empty slot.
    std::fs::create_dir_all(files.auto_path(0)).unwrap();
    write_at(&files.auto_path(1), 1);
    write_at(&files.auto_path(2), 2);
    assert_eq!(files.next_auto(), 0);
}

#[test]
fn the_autosave_is_due_every_interval_of_game_time() {
    let mut a = Autosave::new(5, 0);
    assert_eq!(a.every(), Some(6_000));
    assert!(!a.due(0));
    assert!(!a.due(5_999), "not before the interval");
    assert!(a.due(6_000), "at the interval");
    assert!(!a.due(6_000), "once");
    assert!(!a.due(11_999));
    assert!(a.due(12_000));
    // A frame that comes late counts from where it is: the next is one interval after it.
    assert!(a.due(20_000));
    assert!(!a.due(25_999));
    assert!(a.due(26_000));
}

#[test]
fn an_autosave_counts_from_the_tick_it_starts_at() {
    // A loaded game at tick 1234.
    let mut a = Autosave::new(1, 1_234);
    assert!(!a.due(1_234));
    assert!(!a.due(2_433));
    assert!(a.due(2_434));
}

#[test]
fn zero_minutes_is_off_and_a_new_interval_counts_again() {
    let mut off = Autosave::new(0, 0);
    assert_eq!(off.every(), None);
    assert!(!off.due(0) && !off.due(1_000_000));
    // Switched on at tick 500: counts from there.
    off.set_minutes(1, 500);
    assert!(!off.due(1_699));
    assert!(off.due(1_700));
    // The same interval keeps the schedule; another one starts again.
    let mut a = Autosave::new(1, 0);
    a.set_minutes(1, 600);
    assert!(a.due(1_200), "the same interval kept its schedule");
    let mut b = Autosave::new(1, 0);
    b.set_minutes(2, 600);
    assert!(
        !b.due(1_200) && b.due(3_000),
        "a new interval starts at the tick of the change"
    );
    b.set_minutes(0, 3_001);
    assert!(!b.due(1_000_000), "off again");
    assert_eq!(
        Autosave::every_ticks(Some(0), 5),
        Autosave::new(0, 0),
        "0 ticks is off"
    );
}
