//! Where the saved games are, which autosave slot is overwritten, which file a quick load takes and when an
//! autosave is due (WP13.3a). The names and numbers come from the shipped `menu_look.ron`; the tests state them
//! as literals.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::*;
use crate::menu_look::{FileKind, MenuLook};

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
    assert_eq!(l.last_file, "last_match.sfsg");
    assert_eq!(l.notice_ms, 3000);
    assert_eq!(l.autosave_minutes_max, 60);
    assert_eq!(MenuLook::embedded().defaults.autosave_minutes, 5);
    // The sim runs at 20 ticks a second: five minutes are 6000 ticks.
    assert_eq!(Autosave::ticks_of(5), Some(6_000));
    assert_eq!(Autosave::ticks_of(1), Some(1_200));
    assert_eq!(Autosave::ticks_of(0), None);
}

/// The last match's file is its own slot (WP13.2c): `path_of` and `path_avoiding` name it, whatever the autosave
/// slots are doing.
#[test]
fn the_last_match_has_its_own_path() {
    let dir = Dir::new("last_path");
    let files = SaveFiles::in_dir(dir.0.clone(), look());
    assert_eq!(files.last_path(), dir.0.join("last_match.sfsg"));
    assert_eq!(files.path_of(Kind::Last), files.last_path());
    let busy: Vec<PathBuf> = (0..files.slots()).map(|s| files.auto_path(s)).collect();
    assert_eq!(files.path_avoiding(Kind::Last, &busy), files.last_path());
    // `newest_of` with a real header is `quick_load_never_picks_the_last_match` (runner level).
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
    // The tick is never asked when the times differ.
    let never = |_: usize| -> u64 { panic!("the tick is only for equal times") };
    assert_eq!(oldest_slot(&[t(5), t(3), t(9)], &never), 1);
    assert_eq!(oldest_slot(&[t(5), t(8), t(9)], &never), 0);
    assert_eq!(oldest_slot(&[t(5), t(8), t(1)], &never), 2);
    // A slot with no file comes before any old one.
    assert_eq!(oldest_slot(&[t(5), None, t(1)], &never), 1);
    assert_eq!(oldest_slot(&[None, None, None], &never), 0);
    // Equal times and equal ticks: the lowest index.
    assert_eq!(oldest_slot(&[t(4), t(4), t(4)], &|_| 7), 0);
}

/// The header of a file is read only for the slots whose times tie for the oldest, and for no other.
#[test]
fn the_tick_is_read_only_for_the_slots_that_tie() {
    let t = |s: u64| Some(base() + Duration::from_secs(s));
    let calls = std::cell::Cell::new(0usize);
    let counting = |_: usize| -> u64 {
        calls.set(calls.get() + 1);
        7
    };
    oldest_slot(&[t(5), t(3), t(9)], &counting);
    assert_eq!(calls.get(), 0, "no tie: no read");
    oldest_slot(&[t(9), t(4), t(4)], &counting);
    assert_eq!(calls.get(), 2, "two tied: two reads, not three");
    calls.set(0);
    oldest_slot(&[t(4), t(4), t(4)], &counting);
    assert_eq!(calls.get(), 3);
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

/// A folder that has a save file's name is no save file.
#[test]
fn a_directory_is_not_a_save() {
    let dir = Dir::new("directory");
    let files = SaveFiles::in_dir(dir.0.join("saves"), look());
    std::fs::create_dir_all(files.quick_path()).unwrap();
    assert_eq!(files.newest_of("matches/m1_ai.ron", None), None);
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

// --- WP13.3b-1: the slot tie-break, the load list's pure parts ----------------------------------------------

/// Slots written in the same clock tick are told apart by the tick of their header: the lower tick is the older
/// save and goes first; the tick is not asked when the times differ.
#[test]
fn equal_times_are_told_apart_by_the_tick_lower_is_older() {
    let t = |s: u64| Some(base() + Duration::from_secs(s));
    // Slot 1 holds the lowest tick; the lowest index (0) and the highest tick (2) are the wrong answers.
    let ticks = [200u64, 100, 300];
    assert_eq!(oldest_slot(&[t(4), t(4), t(4)], &|i| ticks[i]), 1);
    // Only the tied ones are compared: slot 0 is newer than the other two.
    assert_eq!(oldest_slot(&[t(9), t(4), t(4)], &|i| ticks[i]), 1);
    let ticks = [100u64, 300, 200];
    assert_eq!(oldest_slot(&[t(4), t(4), t(4)], &|i| ticks[i]), 0);
    assert_eq!(oldest_slot(&[t(9), t(4), t(4)], &|i| ticks[i]), 2);
    // Equal ticks too: the lowest index.
    assert_eq!(oldest_slot(&[t(4), t(4), t(4)], &|_| 50), 0);
}

#[test]
fn game_time_is_minutes_and_seconds_at_twenty_ticks_a_second() {
    assert_eq!(game_time(0), "00:00");
    assert_eq!(game_time(19), "00:00");
    assert_eq!(game_time(20), "00:01");
    assert_eq!(game_time(1_199), "00:59");
    assert_eq!(game_time(1_200), "01:00");
    assert_eq!(game_time(2_500), "02:05");
    assert_eq!(game_time(72_000), "60:00");
    assert_eq!(game_time(120_000), "100:00");
}

#[test]
fn the_date_and_time_of_a_file_are_utc() {
    let at = |secs: u64| utc_date_time(SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
    let said = |d: &str, t: &str| (d.to_owned(), t.to_owned());
    assert_eq!(at(0), said("1970-01-01", "00:00"));
    assert_eq!(at(1_000_000), said("1970-01-12", "13:46"));
    assert_eq!(at(1_709_210_040), said("2024-02-29", "12:34"), "a leap day");
    assert_eq!(at(1_798_761_599), said("2026-12-31", "23:59"));
    assert_eq!(at(1_798_761_600), said("2027-01-01", "00:00"));
    assert_eq!(at(1_800_000_000), said("2027-01-15", "08:00"));
}

/// The buttons of a row by kind and status: Watch from start for every readable save, Load for every readable one
/// but the last match's (a replay only), Delete for all (WP13.2c).
#[test]
fn only_a_row_that_can_load_has_a_load_button() {
    for kind in [FileKind::Quick, FileKind::Auto, FileKind::Other] {
        assert_eq!(
            row_actions(kind, RowStatus::Ok),
            [RowAction::Load, RowAction::Watch, RowAction::Delete],
            "{kind:?}"
        );
    }
    assert_eq!(
        row_actions(FileKind::LastMatch, RowStatus::Ok),
        [RowAction::Watch, RowAction::Delete]
    );
    for kind in [
        FileKind::Quick,
        FileKind::Auto,
        FileKind::LastMatch,
        FileKind::Other,
    ] {
        for status in [
            RowStatus::Older,
            RowStatus::Newer,
            RowStatus::Damaged,
            RowStatus::MatchMissing,
        ] {
            assert_eq!(
                row_actions(kind, status),
                [RowAction::Delete],
                "{kind:?} {status:?}"
            );
        }
    }
}

fn row(file: &str, secs: Option<u64>, tick: Option<u64>) -> SaveRow {
    SaveRow {
        path: PathBuf::from(file),
        file: file.to_owned(),
        kind: FileKind::Other,
        label: file.to_owned(),
        modified: secs.map(|s| base() + Duration::from_secs(s)),
        info: tick.map(|tick| RowInfo {
            name: "matches/m1_ai.ron".to_owned(),
            ai_level: None,
            tick,
        }),
        status: RowStatus::Ok,
    }
}

fn order(rows: &mut [SaveRow]) -> Vec<&str> {
    sort_rows(rows, &look().auto_files);
    rows.iter().map(|r| r.file.as_str()).collect()
}

/// Newest first: the time, then the tick (higher first), then the name; a row with no readable header counts as
/// tick 0, a file with no time as the oldest.
#[test]
fn rows_are_sorted_newest_first_by_time_then_tick_then_name() {
    let mut rows = vec![
        row("a.sfsg", Some(10), Some(500)),
        row("b.sfsg", Some(30), Some(100)),
        row("c.sfsg", Some(20), Some(900)),
    ];
    assert_eq!(order(&mut rows), ["b.sfsg", "c.sfsg", "a.sfsg"], "by time");
    // Equal times: the higher tick first, and the name order is not what decides it.
    let mut rows = vec![
        row("a.sfsg", Some(10), Some(100)),
        row("b.sfsg", Some(10), Some(300)),
        row("c.sfsg", Some(10), Some(200)),
    ];
    assert_eq!(order(&mut rows), ["b.sfsg", "c.sfsg", "a.sfsg"], "by tick");
    // Equal times and ticks: by name; an unreadable header is tick 0, so it comes after a readable one.
    let mut rows = vec![
        row("z.sfsg", Some(10), Some(100)),
        row("y.sfsg", Some(10), Some(100)),
        row("x.sfsg", Some(10), None),
        row("w.sfsg", None, Some(900)),
    ];
    assert_eq!(
        order(&mut rows),
        ["y.sfsg", "z.sfsg", "x.sfsg", "w.sfsg"],
        "by name; no header after a header; no time last"
    );
}

#[test]
fn the_match_is_shown_by_its_file_stem() {
    let info = |name: &str| RowInfo {
        name: name.to_owned(),
        ai_level: None,
        tick: 0,
    };
    assert_eq!(info("matches/m1_ai.ron").match_stem(), "m1_ai");
    assert_eq!(info("m1.ron").match_stem(), "m1");
    assert_eq!(info("matches\\m2.ron").match_stem(), "m2");
    assert_eq!(info("matches/noext").match_stem(), "noext");
}

/// The shipped names of the known files, and an unknown file under its own name.
#[test]
fn the_known_files_have_their_names_and_an_unknown_one_its_own() {
    let l = MenuLook::embedded();
    let names = |f: &str| l.save_name(f);
    assert_eq!(
        names("quick.sfsg"),
        (FileKind::Quick, "Quick save".to_owned())
    );
    assert_eq!(
        names("auto1.sfsg"),
        (FileKind::Auto, "Autosave 1".to_owned())
    );
    assert_eq!(
        names("auto2.sfsg"),
        (FileKind::Auto, "Autosave 2".to_owned())
    );
    assert_eq!(
        names("auto3.sfsg"),
        (FileKind::Auto, "Autosave 3".to_owned())
    );
    assert_eq!(
        names("last_match.sfsg"),
        (FileKind::LastMatch, "Last match".to_owned())
    );
    assert_eq!(
        names("mine.sfsg"),
        (FileKind::Other, "mine.sfsg".to_owned())
    );
    assert_eq!(
        (
            l.saves.list.width_px,
            l.saves.list.label_px,
            l.saves.list.info_weight,
            l.saves.list.when_weight,
            l.saves.list.action_weight,
            l.saves.list.watch_weight,
            l.saves.list.delete_weight
        ),
        (900, 100, 5, 5, 4, 5, 2)
    );
    assert_eq!(EXTENSION, "sfsg");
}

/// Only `*.sfsg` files are rows; a folder that is not there has none.
#[test]
fn only_sfsg_files_are_rows_and_a_missing_folder_has_none() {
    let dir = Dir::new("rows_kinds");
    let l = MenuLook::embedded();
    assert!(read_rows(&dir.0.join("nothing"), l, &|_| true).is_empty());
    for name in ["notes.txt", ".quick.sfsg.123.tmp", "quick.sfsg.bak"] {
        std::fs::write(dir.0.join(name), b"x").unwrap();
    }
    std::fs::create_dir_all(dir.0.join("folder.sfsg")).unwrap();
    assert!(read_rows(&dir.0, l, &|_| true).is_empty());
    write_at(&dir.0.join("quick.sfsg"), 5);
    let rows = read_rows(&dir.0, l, &|_| true);
    assert_eq!(rows.len(), 1);
    // The bytes are no save file: damaged, with no header to show.
    assert_eq!(
        (rows[0].status, rows[0].info.clone(), rows[0].kind),
        (RowStatus::Damaged, None, FileKind::Quick)
    );
}

/// A full tie between autosaves is broken by the slot index, as F9 does, not by the file name: here the slots
/// are named so that the name order is the reverse of the slot order. The quick save stays first, any other
/// file last.
#[test]
fn a_full_tie_between_autosaves_follows_the_slot_order_not_the_names() {
    let slots = vec![
        "zulu.sfsg".to_owned(),
        "mike.sfsg".to_owned(),
        "alpha.sfsg".to_owned(),
    ];
    let mut rows: Vec<SaveRow> = [
        "alpha.sfsg",
        "other.sfsg",
        "mike.sfsg",
        "zulu.sfsg",
        "q.sfsg",
    ]
    .iter()
    .map(|f| {
        let mut r = row(f, Some(10), Some(100));
        r.kind = match *f {
            "q.sfsg" => FileKind::Quick,
            "other.sfsg" => FileKind::Other,
            _ => FileKind::Auto,
        };
        r
    })
    .collect();
    sort_rows(&mut rows, &slots);
    let names: Vec<&str> = rows.iter().map(|r| r.file.as_str()).collect();
    assert_eq!(
        names,
        [
            "q.sfsg",
            "zulu.sfsg",
            "mike.sfsg",
            "alpha.sfsg",
            "other.sfsg"
        ]
    );
}

/// An autosave in flight keeps its slot from the next one: the slot is taken as the newest, even when its file
/// does not exist yet; with every slot busy the choice is the plain one.
#[test]
fn an_autosave_avoids_the_slots_of_writes_in_flight() {
    let dir = Dir::new("avoiding");
    let files = SaveFiles::in_dir(dir.0.join("saves"), look());
    std::fs::create_dir_all(files.dir()).unwrap();
    assert_eq!(files.path_avoiding(Kind::Auto, &[]), files.auto_path(0));
    assert_eq!(
        files.path_avoiding(Kind::Auto, &[files.auto_path(0)]),
        files.auto_path(1)
    );
    assert_eq!(
        files.path_avoiding(Kind::Auto, &[files.auto_path(0), files.auto_path(1)]),
        files.auto_path(2)
    );
    // Written files: the oldest is slot 3 (index 2), but it is in flight: the next oldest goes.
    write_at(&files.auto_path(0), 30);
    write_at(&files.auto_path(1), 20);
    write_at(&files.auto_path(2), 10);
    assert_eq!(files.path_avoiding(Kind::Auto, &[]), files.auto_path(2));
    assert_eq!(
        files.path_avoiding(Kind::Auto, &[files.auto_path(2)]),
        files.auto_path(1)
    );
    // The quick save has one file whatever is in flight.
    assert_eq!(
        files.path_avoiding(Kind::Quick, &[files.quick_path()]),
        files.quick_path()
    );
}

/// With every slot busy there is nothing to avoid: the choice is the plain one, the slot written longest ago.
#[test]
fn an_autosave_with_every_slot_busy_takes_the_plain_choice() {
    let dir = Dir::new("all_busy");
    let files = SaveFiles::in_dir(dir.0.join("saves"), look());
    std::fs::create_dir_all(files.dir()).unwrap();
    write_at(&files.auto_path(0), 30);
    write_at(&files.auto_path(1), 20);
    write_at(&files.auto_path(2), 10);
    let all: Vec<PathBuf> = (0..3).map(|s| files.auto_path(s)).collect();
    assert_eq!(files.path_avoiding(Kind::Auto, &all), files.auto_path(2));
    assert_eq!(
        files.path_avoiding(Kind::Auto, &all),
        files.path_of(Kind::Auto)
    );
}

/// `read_rows` ranks autosaves by the slot order the look names, not by their names: with the slots named in
/// the reverse of the alphabet, a full tie lists them in slot order (a `read_rows` that passed no slot names to
/// `sort_rows` would list them alphabetically).
#[test]
fn read_rows_orders_a_full_tie_by_the_slot_order_of_the_look() {
    let dir = Dir::new("rows_slots");
    let mut l = MenuLook::embedded().clone();
    let old = l.saves.auto_files.clone();
    l.saves.auto_files = vec![
        "zulu.sfsg".to_owned(),
        "mike.sfsg".to_owned(),
        "alpha.sfsg".to_owned(),
    ];
    for n in &mut l.saves.names {
        if let Some(slot) = old.iter().position(|f| *f == n.file) {
            n.file = l.saves.auto_files[slot].clone();
        }
    }
    for f in &l.saves.auto_files {
        write_at(&dir.0.join(f), 10);
    }
    let rows = read_rows(&dir.0, &l, &|_| true);
    let names: Vec<&str> = rows.iter().map(|r| r.file.as_str()).collect();
    assert_eq!(names, ["zulu.sfsg", "mike.sfsg", "alpha.sfsg"]);
    assert!(rows.iter().all(|r| r.kind == FileKind::Auto));
}
