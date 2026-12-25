use super::*;

fn real_assets() -> PathBuf {
    sf_engine::AssetRoot::resolve().root().to_path_buf()
}

/// A scratch directory of its own, removed when the test ends.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// An assets folder of its own with the matches `m1_ai`, `m2_ai`, `m1`, `m1_duel` and the maps `m1` and `m2` of the
/// real one, and no listing yet.
fn scratch(name: &str) -> Scratch {
    let root = std::env::temp_dir().join(format!("sf_map_list_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let real = real_assets();
    std::fs::create_dir_all(root.join("matches")).unwrap();
    for file in ["m1_ai", "m2_ai", "m1", "m1_duel"] {
        let from = real.join("matches").join(format!("{file}.ron"));
        std::fs::copy(from, root.join("matches").join(format!("{file}.ron"))).unwrap();
    }
    for map in ["m1", "m2"] {
        copy_dir(&real.join("maps").join(map), &root.join("maps").join(map));
    }
    Scratch(root)
}

fn list(root: &Scratch, file: &str, text: &str) {
    let dir = root.0.join(DIR);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file), text).unwrap();
}

fn entry(match_file: &str, name: &str, order: i32) -> String {
    format!("(match_file: \"{match_file}\", name: \"{name}\", order: {order})")
}

/// The shipped list, pinned: seven maps today, in this order, with these names, sizes and seats. A new map is a
/// listing file and one row more here.
#[test]
fn the_shipped_list_is_m1_to_m7_with_their_sizes_and_seats() {
    let rows = read_list(&real_assets());
    let seen: Vec<_> = rows
        .iter()
        .map(|r| {
            let info = r.info().expect("a shipped map can be played");
            (
                r.id.as_str(),
                r.name.as_str(),
                r.match_file.as_str(),
                info.cells,
                info.players,
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("m1", "Lakeside Ridges", "m1_ai", (96, 96), 2),
            ("m2", "Two Bridges", "m2_ai", (112, 112), 2),
            ("m3", "Ring Road Fields", "m3_ai", (96, 96), 2),
            ("m4", "Three Passes", "m4_ai", (96, 96), 2),
            ("m5", "River Island", "m5_ai", (112, 112), 2),
            ("m6", "Longridge Flats", "m6_ai", (224, 224), 2),
            ("m7", "Twin Eyot Reach", "m7_ai", (224, 224), 2),
        ]
    );
}

/// Every listed map starts for the local player: the match file reads, the map loads, player 0 takes part as the
/// human at the keyboard and a computer plays another seat. (`read_list` refuses the row otherwise; this reads the
/// match again on its own.)
#[test]
fn every_listed_map_is_playable_by_the_local_player() {
    let assets = real_assets();
    for row in read_list(&assets) {
        assert!(row.is_ready(), "{row:?}");
        let path = matchplay::file_path(Some(Path::new(&row.match_file)), &assets);
        let def = matchplay::load(&path).unwrap();
        let map = Map::load(&matchplay::map_dir(&def, &assets)).unwrap();
        matchplay::check(
            &def,
            &UnitDefs::embedded(),
            map.size_in_cells(),
            crate::commands::LOCAL_PLAYER,
        )
        .unwrap_or_else(|e| panic!("{}: {e}", row.id));
        let human = def.players.iter().find(|p| p.id == 0).unwrap();
        assert_eq!(human.controller, Controller::Standard, "{}", row.id);
        assert!(
            def.players
                .iter()
                .any(|p| matches!(p.controller, Controller::Ai { .. })),
            "{}",
            row.id
        );
    }
}

/// No test, duel, demo or bench match is listed, whatever the other files of `assets/matches` are called: the list
/// is exactly the match files that have a listing.
#[test]
fn no_unlisted_match_shows() {
    let assets = real_assets();
    let listed: Vec<String> = read_list(&assets)
        .into_iter()
        .map(|r| r.match_file)
        .collect();
    let mut on_disk: Vec<String> = std::fs::read_dir(assets.join("matches"))
        .unwrap()
        .filter_map(|e| {
            e.ok()?
                .path()
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        })
        .collect();
    on_disk.sort();
    assert!(
        on_disk.len() > listed.len(),
        "there are matches that are not maps"
    );
    for file in &on_disk {
        let shown = listed.contains(file);
        // A name that looks like a map is not enough, and a name that looks like a test is not enough to hide:
        // only the listing decides.
        assert_eq!(
            shown,
            matches!(
                file.as_str(),
                "m1_ai" | "m2_ai" | "m3_ai" | "m4_ai" | "m5_ai" | "m6_ai" | "m7_ai"
            ),
            "{file}"
        );
    }
    for never in [
        "m1",
        "m1_duel",
        "m2_duel",
        "m3_duel",
        "m4_duel",
        "m5_duel",
        "m6_duel",
        "m7_duel",
        "m1_props",
        "props_demo",
        "test_m1_ai_bare",
    ] {
        assert!(!listed.iter().any(|l| l == never), "{never}");
    }
}

/// A match file next to the listed ones with no listing stays out; the same file once listed shows.
#[test]
fn a_match_appears_by_adding_its_listing_and_not_before() {
    let root = scratch("appear");
    list(&root, "a.ron", &entry("m1_ai", "Alpha", 1));
    assert_eq!(read_list(&root.0).len(), 1);
    // The duel and the plain match are in the matches folder and not listed.
    let ids: Vec<_> = read_list(&root.0)
        .into_iter()
        .map(|r| r.match_file)
        .collect();
    assert_eq!(ids, ["m1_ai"]);
    list(&root, "b.ron", &entry("m2_ai", "Beta", 2));
    let ids: Vec<_> = read_list(&root.0)
        .into_iter()
        .map(|r| r.match_file)
        .collect();
    assert_eq!(ids, ["m1_ai", "m2_ai"]);
}

/// Sorted by the number, then by the listing file's name; not by the match's name or the folder's own order.
#[test]
fn the_list_is_sorted_by_order_then_file_name() {
    let root = scratch("order");
    list(&root, "z.ron", &entry("m1_ai", "Zulu", 5));
    list(&root, "b.ron", &entry("m2_ai", "Bravo", 5));
    list(&root, "c.ron", &entry("m1_ai", "Charlie", 1));
    let names: Vec<_> = read_list(&root.0).into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["Charlie", "Bravo", "Zulu"]);
}

/// A listing or a match that cannot be used is a row that cannot be started, with its reason; the others are fine and
/// nothing panics.
#[test]
fn a_broken_listing_or_match_is_a_row_that_cannot_start() {
    let root = scratch("broken");
    list(&root, "01_ok.ron", &entry("m1_ai", "Fine", 1));
    list(&root, "02_garbage.ron", "this is not ron (");
    list(&root, "03_missing_match.ron", &entry("nowhere", "Lost", 3));
    list(&root, "04_no_computer.ron", &entry("m1", "Alone", 4));
    list(&root, "05_duel.ron", &entry("m1_duel", "Two computers", 5));
    list(
        &root,
        "06_path.ron",
        &entry("../matches/m1_ai", "Sneaky", 6),
    );
    list(
        &root,
        "07_unknown_field.ron",
        "(match_file: \"m1_ai\", name: \"X\", order: 1, extra: 1)",
    );
    list(&root, "08_empty_name.ron", &entry("m1_ai", "  ", 8));
    // Not a listing at all: ignored.
    list(&root, "notes.txt", "hello");
    // The map of a match that is gone.
    std::fs::remove_dir_all(root.0.join("maps/m2")).unwrap();
    list(&root, "09_no_map.ron", &entry("m2_ai", "No ground", 9));
    let rows = read_list(&root.0);
    let by_id = |id: &str| {
        rows.iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    assert!(by_id("01_ok").is_ready());
    for id in [
        "02_garbage",
        "03_missing_match",
        "04_no_computer",
        "06_path",
        "07_unknown_field",
        "08_empty_name",
        "09_no_map",
    ] {
        assert!(!by_id(id).is_ready(), "{id}");
    }
    match &by_id("04_no_computer").state {
        MapState::Broken(why) => assert!(why.contains("computer"), "{why}"),
        MapState::Ready(_) => unreachable!(),
    }
    // A duel (two computers) still has a human seat? No: the local player must take part as the human.
    assert!(!by_id("05_duel").is_ready());
    assert_eq!(rows.len(), 9, "the text file is not a row");
    // A row that failed to parse is named by its file.
    assert_eq!(by_id("02_garbage").name, "02_garbage");
}

/// No listing folder, or an empty one, is an empty list.
#[test]
fn no_folder_and_an_empty_folder_are_an_empty_list() {
    let root = scratch("empty");
    assert!(read_list(&root.0).is_empty());
    std::fs::create_dir_all(root.0.join(DIR)).unwrap();
    assert!(read_list(&root.0).is_empty());
}

#[test]
fn a_listing_must_name_a_bare_match_and_say_a_name() {
    assert!(MapListing::from_ron("(match_file: \"m1_ai\", name: \"A\", order: 3)").is_ok());
    for bad in [
        "(match_file: \"\", name: \"A\", order: 3)",
        "(match_file: \"a/b\", name: \"A\", order: 3)",
        "(match_file: \"a.ron\", name: \"A\", order: 3)",
        "(match_file: \"m1_ai\", name: \"\", order: 3)",
        "(match_file: \"m1_ai\", name: \"A\")",
    ] {
        assert!(MapListing::from_ron(bad).is_err(), "{bad}");
    }
}

/// The picture of each shipped map is made of its own ground, as the radar has it, with a start place for each seat
/// where that player's first object stands: the human of `m1` south-west, of `m2` north-west. No two maps look alike.
#[test]
fn the_picture_of_a_shipped_map_is_its_ground_with_its_start_places() {
    let assets = real_assets();
    let rows = read_list(&assets);
    for (i, row) in rows.iter().enumerate() {
        let info = row.info().unwrap();
        let p = &info.preview;
        assert_eq!(p.ground.cells(), info.cells, "{}", row.id);
        let map = Map::load(&assets.join("maps").join(&row.id)).unwrap();
        let radar = sf_ui::Minimap::new(&map, crate::radar_look::shipped());
        assert!(p.ground.same_ground(&radar), "{}", row.id);
        let file = matchplay::file_path(Some(Path::new(&row.match_file)), &assets);
        let def = matchplay::load(&file).unwrap();
        assert_eq!(p.starts, start_cells(&def), "{}", row.id);
        assert_eq!(p.starts.len(), info.players, "{}", row.id);
        for other in &rows[..i] {
            assert_ne!(info.preview, other.info().unwrap().preview, "{}", row.id);
        }
    }
    let human = |i: usize| rows[i].info().unwrap().preview.starts[0];
    let half = |i: usize| rows[i].info().unwrap().cells.0 / 2;
    assert!(human(0).0 == 0 && human(0).1 < half(0) && human(0).2 > half(0));
    assert!(human(1).0 == 0 && human(1).1 < half(1) && human(1).2 < half(1));
}

/// The list is a function of the files: read twice it is the same.
#[test]
fn the_list_is_read_the_same_every_time() {
    let assets = real_assets();
    assert_eq!(read_list(&assets), read_list(&assets));
}

/// A match that names a props file is offered only when that file reads and fits the map, as the game wants it at the
/// start: a missing file, one that is no RON and one with a prop off the map each make the row one that cannot start.
#[test]
fn a_match_with_a_broken_props_file_cannot_start() {
    let root = scratch("props");
    let props = root.0.join("maps/m1/props_test.ron");
    let file = root.0.join("matches/m1_ai.ron");
    let text = std::fs::read_to_string(&file).unwrap();
    // The shipped match may name props of its own: they give way to those of the test.
    let own = |line: &&str| !line.trim_start().starts_with("props:");
    let text = text.lines().filter(own).collect::<Vec<_>>().join(
        "
",
    );
    let named = text.replacen(
        "name: \"m1_ai\",",
        "name: \"m1_ai\",\n    props: Some(\"props_test.ron\"),",
        1,
    );
    assert_ne!(named, text);
    std::fs::write(&file, named).unwrap();
    list(&root, "a.ron", &entry("m1_ai", "Alpha", 1));
    let state = || read_list(&root.0).remove(0).state;
    let refused = |what: &str| match state() {
        MapState::Broken(why) => assert!(why.contains("props_test.ron"), "{what}: {why}"),
        MapState::Ready(_) => panic!("{what}: offered as playable"),
    };
    let good = std::fs::read_to_string(root.0.join("maps/m1/props_example.ron")).unwrap();
    std::fs::write(&props, &good).unwrap();
    assert!(matches!(state(), MapState::Ready(_)), "{:?}", state());
    std::fs::write(&props, "not ron (").unwrap();
    refused("no RON");
    let at = good.find("cell: (").expect("a prop with a cell") + "cell: (".len();
    let off = format!("{}9{}", &good[..at], &good[at..]);
    std::fs::write(&props, off).unwrap();
    refused("a prop off the map");
    std::fs::remove_file(&props).unwrap();
    refused("no file");
}
