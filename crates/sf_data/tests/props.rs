//! WP11.14a: the prop definitions and the props file. Every check refuses its bad case and names the field; the
//! shipped values are pinned against literals; the mission's `props` field defaults to none.

use std::path::{Path, PathBuf};

use sf_data::map::Map;
use sf_data::mission::MissionDef;
use sf_data::props::{Blocks, Durability, Leaves, MAX_PROPS, PropDefs, PropsFile};
use sf_data::units::{ClassTables, EMBEDDED_CLASSES};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn classes() -> ClassTables {
    ClassTables::from_ron("unit_classes.ron", EMBEDDED_CLASSES).unwrap()
}

/// A destructible record with every damage type, `extra` replacing the fields after `footprint`.
fn one(extra: &str) -> String {
    format!("(props: [(kind: 0, id: \"t\", footprint: (1, 1), {extra})])")
}

const GOOD: &str =
    "durability: Hp(10), blocks: All, leaves: Stump, damage_percent: [(\"bullet\", 10)]";

fn refused(text: &str, parts: &[&str]) {
    match PropDefs::parse(text) {
        Ok(_) => panic!("accepted:\n{text}"),
        Err(e) => {
            let e = e.to_string();
            for p in parts {
                assert!(e.contains(p), "error should contain {p:?}: {e}");
            }
        }
    }
}

#[test]
fn a_good_record_is_accepted() {
    PropDefs::parse(&one(GOOD)).unwrap();
}

#[test]
fn shipped_definitions_are_pinned() {
    use Blocks::{All, Vehicles};
    use Leaves::{Broken, Nothing, Rubble, Stump};
    let defs = PropDefs::embedded();
    // (kind, id, hp (0 = indestructible), footprint, blocks, crushable_by, leaves)
    #[allow(clippy::type_complexity)]
    let want: [(u16, &str, u32, (u8, u8), Blocks, &[&str], Leaves); 13] = [
        (0, "sapling", 40, (1, 1), All, &["tracked"], Stump),
        (1, "pine", 120, (1, 1), All, &[], Stump),
        (2, "broadleaf", 150, (1, 1), All, &[], Stump),
        (3, "hedge", 60, (1, 1), Vehicles, &["tracked"], Broken),
        (
            4,
            "fence",
            30,
            (1, 1),
            Vehicles,
            &["tracked", "wheeled"],
            Broken,
        ),
        (
            5,
            "sandbag_wall",
            100,
            (1, 1),
            Vehicles,
            &["tracked"],
            Broken,
        ),
        (6, "stone_wall", 400, (1, 1), All, &[], Rubble),
        (7, "house_small", 600, (2, 2), All, &[], Rubble),
        (8, "house_large", 1200, (3, 2), All, &[], Rubble),
        (9, "rock_small", 0, (1, 1), All, &[], Nothing),
        (10, "rock_large", 0, (2, 2), All, &[], Nothing),
        (11, "cliff", 0, (2, 1), All, &[], Nothing),
        (12, "tank_trap", 0, (1, 1), Vehicles, &[], Nothing),
    ];
    assert_eq!(defs.props.len(), want.len());
    for (p, w) in defs.props.iter().zip(want) {
        let hp = match p.durability {
            Durability::Hp(h) => h,
            Durability::Indestructible => 0,
        };
        assert_eq!(
            (p.kind, p.id.as_str(), hp, p.footprint, p.blocks),
            (w.0, w.1, w.2, w.3, w.4),
            "{}",
            w.1
        );
        assert_eq!(p.crushable_by, w.5, "{} crushable_by", w.1);
        assert_eq!(p.leaves, w.6, "{} leaves", w.1);
    }
    assert!(defs.retired.is_empty());
    // WP11.14b: only foot walks through a prop that blocks vehicles.
    assert_eq!(defs.infantry_classes, vec!["foot".to_string()]);
    // The multipliers of two records, and the rule that nothing indestructible lists any.
    let pine = defs.get("pine").unwrap();
    let got: Vec<(&str, u16)> = pine
        .damage_percent
        .iter()
        .map(|(n, p)| (n.as_str(), *p))
        .collect();
    assert_eq!(
        got,
        [
            ("bullet", 10),
            ("precision", 10),
            ("rocket", 80),
            ("cannon", 80),
            ("shell", 150),
            ("demolition", 300),
            ("charge", 0)
        ]
    );
    assert_eq!(defs.get("house_large").unwrap().percent("shell"), Some(150));
    // WP12.9-1: a transmitter charge does nothing to any destructible prop.
    for p in defs.props.iter().filter(|p| p.destructible()) {
        assert_eq!(p.percent("charge"), Some(0), "{}", p.id);
    }
    assert_eq!(defs.get("rock_large").unwrap().percent("shell"), None);
}

#[test]
fn the_decision_of_16_12_2026_holds_in_the_shipped_data() {
    // Destructible: trees, hedges, fences, walls, sandbags, civilian houses. Indestructible: rocks, cliffs,
    // tank traps. Tanks crush fences, hedges, small trees and sandbags; nothing else is crushable.
    let defs = PropDefs::embedded();
    for id in [
        "sapling",
        "pine",
        "broadleaf",
        "hedge",
        "fence",
        "stone_wall",
        "sandbag_wall",
        "house_small",
        "house_large",
    ] {
        assert!(defs.get(id).unwrap().destructible(), "{id}");
    }
    for id in ["rock_small", "rock_large", "cliff", "tank_trap"] {
        assert!(!defs.get(id).unwrap().destructible(), "{id}");
    }
    let crushable: Vec<&str> = defs
        .props
        .iter()
        .filter(|p| p.crushable_by.iter().any(|c| c == "tracked"))
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(crushable, ["sapling", "hedge", "fence", "sandbag_wall"]);
    // Standing trees block per cell: a tree blocks all, on one cell.
    for id in ["sapling", "pine", "broadleaf"] {
        let p = defs.get(id).unwrap();
        assert_eq!((p.blocks, p.footprint), (Blocks::All, (1, 1)), "{id}");
    }
}

#[test]
fn the_shipped_definitions_match_unit_classes() {
    PropDefs::embedded().check(&classes()).unwrap();
}

#[test]
fn the_armor_table_and_the_weapon_digest_inputs_are_untouched() {
    // The multipliers live in prop_defs.ron: unit_classes.ron has seven damage types and six armor types.
    let c = classes();
    let d: Vec<&str> = c.damage_types.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(
        d,
        [
            "bullet",
            "precision",
            "rocket",
            "cannon",
            "shell",
            "demolition",
            "charge"
        ]
    );
    assert_eq!(c.armor_types.len(), 6);
}

#[test]
fn a_kind_used_twice_is_refused() {
    let t = "(props: [(kind: 0, id: \"a\", footprint: (1, 1), durability: Indestructible, blocks: All, leaves: Nothing),\
              (kind: 0, id: \"b\", footprint: (1, 1), durability: Indestructible, blocks: All, leaves: Nothing)])";
    refused(t, &["kind 0", "twice"]);
}

#[test]
fn a_retired_kind_is_not_reused() {
    let t = "(props: [(kind: 3, id: \"a\", footprint: (1, 1), durability: Indestructible, blocks: All, leaves: Nothing)], retired: [3])";
    refused(t, &["kind 3"]);
}

#[test]
fn an_id_used_twice_is_refused() {
    let t = "(props: [(kind: 0, id: \"a\", footprint: (1, 1), durability: Indestructible, blocks: All, leaves: Nothing),\
              (kind: 1, id: \"a\", footprint: (1, 1), durability: Indestructible, blocks: All, leaves: Nothing)])";
    refused(t, &["\"a\"", "id", "twice"]);
}

#[test]
fn a_bad_id_is_refused() {
    let t = "(props: [(kind: 0, id: \"Pine Tree\", footprint: (1, 1), durability: Indestructible, blocks: All, leaves: Nothing)])";
    refused(t, &["id", "Pine Tree"]);
}

#[test]
fn footprint_sides_are_range_checked() {
    for (fp, side) in [
        ("(0, 1)", "width"),
        ("(1, 9)", "height"),
        ("(9, 1)", "width"),
    ] {
        let t = format!(
            "(props: [(kind: 0, id: \"a\", footprint: {fp}, durability: Indestructible, blocks: All, leaves: Nothing)])"
        );
        refused(&t, &["footprint", side]);
    }
}

#[test]
fn hp_is_range_checked() {
    refused(&one(&GOOD.replace("Hp(10)", "Hp(0)")), &["hp 0"]);
    refused(&one(&GOOD.replace("Hp(10)", "Hp(20001)")), &["hp 20001"]);
    PropDefs::parse(&one(&GOOD.replace("Hp(10)", "Hp(20000)"))).unwrap();
}

#[test]
fn a_destructible_prop_must_leave_something() {
    refused(
        &one(&GOOD.replace("Stump", "Nothing")),
        &["leave", "Nothing"],
    );
}

#[test]
fn an_indestructible_prop_leaves_nothing_and_has_no_multipliers_or_crushing() {
    let base = "durability: Indestructible, blocks: All";
    refused(
        &one(&format!("{base}, leaves: Rubble")),
        &["indestructible", "leaves"],
    );
    refused(
        &one(&format!(
            "{base}, leaves: Nothing, damage_percent: [(\"bullet\", 1)]"
        )),
        &["indestructible", "damage_percent"],
    );
    refused(
        &one(&format!(
            "{base}, leaves: Nothing, crushable_by: [\"tracked\"]"
        )),
        &["indestructible", "crushed"],
    );
}

#[test]
fn a_destructible_prop_needs_multipliers() {
    refused(
        &one("durability: Hp(10), blocks: All, leaves: Stump"),
        &["damage_percent"],
    );
}

#[test]
fn a_multiplier_is_range_checked_and_unique() {
    refused(
        &one(&GOOD.replace("(\"bullet\", 10)", "(\"bullet\", 1001)")),
        &["damage_percent", "bullet", "1001"],
    );
    PropDefs::parse(&one(&GOOD.replace("(\"bullet\", 10)", "(\"bullet\", 1000)"))).unwrap();
    refused(
        &one(&GOOD.replace("(\"bullet\", 10)", "(\"bullet\", 10), (\"bullet\", 20)")),
        &["damage_percent", "bullet", "twice"],
    );
}

#[test]
fn crushing_a_prop_that_blocks_nothing_is_refused() {
    refused(
        &one(&format!(
            "{}, crushable_by: [\"tracked\"]",
            GOOD.replace("blocks: All", "blocks: None")
        )),
        &["crushable_by", "blocks nothing"],
    );
}

#[test]
fn a_class_listed_twice_for_crushing_is_refused() {
    refused(
        &one(&format!("{GOOD}, crushable_by: [\"tracked\", \"tracked\"]")),
        &["crushable_by", "tracked", "twice"],
    );
}

#[test]
fn a_misspelt_field_is_refused() {
    refused(&one(&format!("{GOOD}, crushable: []")), &["crushable"]);
}

#[test]
fn check_refuses_an_unknown_class_or_damage_type_or_a_missing_one() {
    let c = classes();
    let full = "(\"bullet\", 1), (\"precision\", 1), (\"rocket\", 1), (\"cannon\", 1), (\"shell\", 1), (\"demolition\", 1), (\"charge\", 1)";
    let good = format!("durability: Hp(10), blocks: All, leaves: Stump, damage_percent: [{full}]");
    PropDefs::parse(&one(&good)).unwrap().check(&c).unwrap();
    let bad_class = one(&format!("{good}, crushable_by: [\"hovercraft\"]"));
    let e = PropDefs::parse(&bad_class)
        .unwrap()
        .check(&c)
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("crushable_by") && e.contains("hovercraft"),
        "{e}"
    );
    let bad_type = one(&good.replace("\"shell\"", "\"laser\""));
    let e = PropDefs::parse(&bad_type)
        .unwrap()
        .check(&c)
        .unwrap_err()
        .to_string();
    assert!(e.contains("damage_percent") && e.contains("laser"), "{e}");
    let missing = one(&good.replace(", (\"demolition\", 1)", ""));
    let e = PropDefs::parse(&missing)
        .unwrap()
        .check(&c)
        .unwrap_err()
        .to_string();
    assert!(e.contains("lacks") && e.contains("demolition"), "{e}");
}

// ---- the props file ----

fn placed(def: &str, cell: &str) -> String {
    format!("(props: [(def: \"{def}\", cell: {cell})])")
}

fn check_file(text: &str, cells: (u32, u32)) -> Result<(), String> {
    PropsFile::from_ron(text)
        .map_err(|e| e.to_string())?
        .check(&PropDefs::embedded(), cells)
        .map_err(|e| e.to_string())
}

#[test]
fn the_shipped_example_is_valid_on_the_map_it_is_next_to() {
    let map = Map::load(&repo().join("assets/maps/m1")).unwrap();
    let file = PropsFile::embedded_example();
    file.check(&PropDefs::embedded(), map.size_in_cells())
        .unwrap();
    assert_eq!(file.props.len(), 14);
    assert_eq!(file.props[1].facing, 64);
    assert_eq!(file.props[0].facing, 0);
    // The file on disk is the one compiled in.
    let disk = std::fs::read_to_string(repo().join("assets/maps/m1/props_example.ron")).unwrap();
    assert_eq!(PropsFile::from_ron(&disk).unwrap(), file);
}

#[test]
fn a_dressing_rectangle_that_is_empty_or_off_the_map_is_refused() {
    for name in ["ditches", "scrub", "ruins"] {
        let of =
            |cell: &str, size: &str| format!("(props: [], {name}: [(cell: {cell}, size: {size})])");
        check_file(&of("(6, 8)", "(4, 2)"), (10, 10)).unwrap();
        for (cell, size) in [
            ("(1, 1)", "(0, 2)"),
            ("(1, 1)", "(2, 0)"),
            ("(7, 8)", "(4, 2)"),
            ("(6, 9)", "(4, 2)"),
            ("(4294967295, 1)", "(2, 2)"),
        ] {
            let e = check_file(&of(cell, size), (10, 10)).unwrap_err();
            assert!(e.contains(&format!("{name}[0]")), "{e}");
        }
    }
}

#[test]
fn an_unknown_kind_is_refused() {
    let e = check_file(&placed("oak", "(1, 1)"), (10, 10)).unwrap_err();
    assert!(
        e.contains("props[0]") && e.contains("def") && e.contains("oak"),
        "{e}"
    );
}

#[test]
fn a_cell_outside_the_map_is_refused_for_the_whole_footprint() {
    check_file(&placed("pine", "(9, 9)"), (10, 10)).unwrap();
    for c in ["(10, 9)", "(9, 10)"] {
        let e = check_file(&placed("pine", c), (10, 10)).unwrap_err();
        assert!(e.contains("props[0]") && e.contains("cell"), "{e}");
    }
    // A 3x2 house at x = 8 on a map 10 wide reaches cell 10.
    check_file(&placed("house_large", "(7, 8)"), (10, 10)).unwrap();
    assert!(check_file(&placed("house_large", "(8, 8)"), (10, 10)).is_err());
    assert!(check_file(&placed("house_large", "(7, 9)"), (10, 10)).is_err());
    assert!(check_file(&placed("pine", "(4294967295, 0)"), (10, 10)).is_err());
}

#[test]
fn two_props_on_one_cell_are_refused() {
    let t = "(props: [(def: \"house_small\", cell: (2, 2)), (def: \"pine\", cell: (3, 3))])";
    let e = check_file(t, (10, 10)).unwrap_err();
    assert!(e.contains("props[1]") && e.contains("(3, 3)"), "{e}");
    check_file(
        "(props: [(def: \"house_small\", cell: (2, 2)), (def: \"pine\", cell: (4, 2))])",
        (10, 10),
    )
    .unwrap();
}

#[test]
fn too_many_props_are_refused() {
    let one_prop = "(def: \"pine\", cell: (0, 0)),";
    let at = format!("(props: [{}])", one_prop.repeat(MAX_PROPS));
    PropsFile::from_ron(&at).unwrap();
    let over = format!("(props: [{}])", one_prop.repeat(MAX_PROPS + 1));
    let e = PropsFile::from_ron(&over).unwrap_err().to_string();
    assert!(e.contains("props") && e.contains("20000"), "{e}");
}

/// The ploughed plots are left out or lie on the map; a plot does not mind the props on it.
#[test]
fn a_ploughed_plot_lies_on_the_map() {
    let with = |plot: &str| {
        let text = format!("(props: [(def: \"pine\", cell: (3, 3))], ploughed: [{plot}])");
        check_file(&text, (10, 12))
    };
    with("").unwrap();
    with("(cell: (0, 0), size: (10, 12), along_x: true)").unwrap();
    with("(cell: (9, 11), size: (1, 1), along_x: false)").unwrap();
    for bad in [
        "(cell: (0, 0), size: (11, 12), along_x: true)",
        "(cell: (0, 1), size: (10, 12), along_x: true)",
        "(cell: (4, 4), size: (0, 3), along_x: true)",
        "(cell: (4294967295, 0), size: (2, 2), along_x: true)",
        "(cell: (0, 0), size: (2, 2))",
    ] {
        let e = with(bad).unwrap_err();
        assert!(e.contains("ploughed") || e.contains("along_x"), "{e}");
    }
}

#[test]
fn an_unknown_field_in_a_props_file_is_refused() {
    assert!(PropsFile::from_ron("(props: [(def: \"pine\", cell: (0, 0), hp: 5)])").is_err());
}

// ---- the mission field ----

fn mission(extra: &str) -> String {
    format!(
        "(name: \"t\", map: \"m1\", seed: 1, players: [\
         (id: 0, faction: Meridian, credits: 10, objects: [(role: \"construction_center\", cell: (4, 4))]),\
         (id: 1, faction: Veyran, credits: 0, objects: [(role: \"construction_center\", cell: (60, 60))])]{extra})"
    )
}

#[test]
fn a_mission_has_no_props_file_by_default() {
    assert_eq!(MissionDef::from_ron(&mission("")).unwrap().props, None);
    // The shipped matches name theirs (WP11.14g).
    for shipped in [MissionDef::embedded(), MissionDef::embedded_ai()] {
        assert_eq!(shipped.props.as_deref(), Some("props.ron"));
    }
}

#[test]
fn a_mission_can_name_a_props_file() {
    let m = MissionDef::from_ron(&mission(", props: Some(\"props_example.ron\")")).unwrap();
    assert_eq!(m.props.as_deref(), Some("props_example.ron"));
}

#[test]
fn a_props_file_name_that_leaves_the_map_directory_is_refused() {
    for bad in [
        "../x.ron",
        "a/b.ron",
        "/x.ron",
        "C:x.ron",
        "x.png",
        "",
        "..\\\\x.ron",
    ] {
        let e = MissionDef::from_ron(&mission(&format!(", props: Some(\"{bad}\")")))
            .expect_err(bad)
            .to_string();
        assert!(e.contains("props"), "{bad}: {e}");
    }
}

#[test]
fn infantry_classes_are_checked_wp11_14b() {
    let base = "(props: [], infantry_classes: [{}])";
    let parsed = |inner: &str| PropDefs::parse(&base.replace("{}", inner));
    assert!(parsed("").unwrap().infantry_classes.is_empty());
    refused(
        &base.replace("{}", "\"foot\", \"foot\""),
        &["infantry_classes", "twice"],
    );
    refused(&base.replace("{}", "\"Foot\""), &["infantry_classes"]);
    let ok = parsed("\"foot\"").unwrap();
    assert!(ok.check(&classes()).is_ok());
    let e = parsed("\"legs\"").unwrap().check(&classes()).unwrap_err();
    assert!(
        e.to_string().contains("\"legs\" is not a movement class"),
        "{e}"
    );
}

// ---- WP11.14c: how a crushed prop slows and breaks ------------------------------------------------------

#[test]
fn the_shipped_crush_values_are_pinned() {
    // (id, crush_speed_permille, crush_damage); the other kinds have neither.
    let want = [
        ("sapling", Some(700), Some(20)),
        ("hedge", Some(800), Some(20)),
        ("fence", Some(900), Some(15)),
        ("sandbag_wall", Some(600), Some(25)),
    ];
    let defs = PropDefs::embedded();
    for p in &defs.props {
        let got = (p.crush_speed_permille, p.crush_damage);
        match want.iter().find(|w| w.0 == p.id) {
            Some(w) => assert_eq!(got, (w.1, w.2), "{}", p.id),
            None => assert_eq!(got, (None, None), "{}", p.id),
        }
    }
    // Every crushable kind is gone in a few ticks: hp / damage, rounded up.
    let ticks = |id: &str| {
        let p = defs.get(id).unwrap();
        let Durability::Hp(hp) = p.durability else {
            panic!("{id}")
        };
        hp.div_ceil(p.crush_damage_per_tick())
    };
    assert_eq!(
        [
            ticks("sapling"),
            ticks("hedge"),
            ticks("fence"),
            ticks("sandbag_wall")
        ],
        [2, 3, 2, 4]
    );
}

#[test]
fn left_out_a_crush_is_at_once_and_at_full_speed() {
    let defs = PropDefs::parse(&one(&format!("{GOOD}, crushable_by: [\"tracked\"]"))).unwrap();
    let p = &defs.props[0];
    assert_eq!((p.crush_speed(), p.crush_damage_per_tick()), (1000, 20_000));
}

#[test]
fn a_bad_crush_value_is_refused() {
    let crush = |extra: &str| one(&format!("{GOOD}, crushable_by: [\"tracked\"], {extra}"));
    PropDefs::parse(&crush(
        "crush_speed_permille: Some(1), crush_damage: Some(1)",
    ))
    .unwrap();
    PropDefs::parse(&crush(
        "crush_speed_permille: Some(1000), crush_damage: Some(20000)",
    ))
    .unwrap();
    refused(
        &crush("crush_speed_permille: Some(0)"),
        &["crush_speed_permille", "0", "1 to 1000"],
    );
    refused(
        &crush("crush_speed_permille: Some(1001)"),
        &["crush_speed_permille", "1001"],
    );
    refused(
        &crush("crush_damage: Some(0)"),
        &["crush_damage", "0", "1 to 20000"],
    );
    refused(
        &crush("crush_damage: Some(20001)"),
        &["crush_damage", "20001"],
    );
    // Without a class they mean nothing.
    refused(
        &one(&format!("{GOOD}, crush_damage: Some(5)")),
        &["crush_speed_permille and crush_damage", "crushable_by"],
    );
    refused(
        &one(&format!("{GOOD}, crush_speed_permille: Some(500)")),
        &["crushable_by"],
    );
}
