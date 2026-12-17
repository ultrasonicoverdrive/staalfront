//! WP11.12g: the design sheets of `assets/design/sheets/` and the likeness measure. Every shipped sheet
//! parses, names a model of the set, and the model the generator builds keeps its ratios within the
//! sheet's tolerance; the shipped numbers are pinned as literals; and a model changed on purpose (a hull
//! 10 % too wide, a barrel too short) or a sheet with other numbers is caught. The v6 command-line
//! categories are pinned too.

use std::path::PathBuf;

use sf_model_gen::kit::{Model, Node};
use sf_model_gen::v6::Category;
use sf_model_gen::v6::sheet::{Sheet, compare, measure};

fn sheets_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/design/sheets")
}

fn shipped() -> Vec<Sheet> {
    let mut v: Vec<Sheet> = std::fs::read_dir(sheets_dir())
        .expect("assets/design/sheets")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "ron"))
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            Sheet::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        })
        .collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

/// The sheet of a stem.
fn sheet(id: &str) -> Sheet {
    shipped().into_iter().find(|s| s.id == id).expect(id)
}

/// The model of a stem. The two heavy tanks, the light tanks, the siege artillery and the harvesters are the kit's (set v6, WP11.12h) and built directly (the whole
/// set bakes ambient occlusion for every model, which unoptimised takes minutes); another stem falls back to
/// the whole set.
fn model(stem: &str) -> Model {
    if let Some((kind, style)) = sf_model_gen::v6::tracked::parts_of(stem) {
        return sf_model_gen::v6::tracked::model(kind, style);
    }
    match stem {
        "meridian_heavy_tank" => {
            sf_model_gen::v6::heavy_tank::model(sf_model_gen::units::Style::Round)
        }
        "veyran_heavy_tank" => {
            sf_model_gen::v6::heavy_tank::model(sf_model_gen::units::Style::Angular)
        }
        _ => sf_model_gen::set::all()
            .into_iter()
            .find(|m| m.stem == stem)
            .unwrap_or_else(|| panic!("{stem} is not a model of set v5")),
    }
}

fn scaled_z(node: &mut Node, num: i32, den: i32) {
    for t in &mut node.mesh.tris {
        for v in &mut t.v {
            v[2] = v[2] * num / den;
        }
    }
    for c in &mut node.children {
        scaled_z(c, num, den);
    }
}

/// The hull and everything on it made `num / den` as wide (the barrel subtree is left alone, as it is
/// not part of the body box).
fn widened(mut m: Model, num: i32, den: i32) -> Model {
    scaled_z(&mut m.lods[0], num, den);
    m
}

#[test]
fn every_shipped_sheet_is_kept_by_its_model() {
    let sheets = shipped();
    assert_eq!(
        sheets.len(),
        8,
        "the two heavy tanks and the six of WP11.12j2"
    );
    for s in &sheets {
        let found = compare(s, &measure(&model(&s.id)));
        assert!(found.is_empty(), "{}: {found:?}", s.id);
    }
}

#[test]
fn the_shipped_sheets_hold_these_numbers() {
    let sheets = shipped();
    let ids: Vec<&str> = sheets.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "meridian_harvester",
            "meridian_heavy_tank",
            "meridian_light_tank",
            "meridian_siege_artillery",
            "veyran_harvester",
            "veyran_heavy_tank",
            "veyran_light_tank",
            "veyran_siege_artillery",
        ]
    );
    for (s, h, concept) in [
        (
            &sheet("meridian_heavy_tank"),
            49,
            "factions/meridian/heavy_tank.png",
        ),
        (
            &sheet("veyran_heavy_tank"),
            48,
            "factions/veyran/heavy_tank.png",
        ),
    ] {
        assert_eq!(s.concept, concept);
        assert_eq!(s.tolerance_permille, 50);
        assert_eq!(s.lwh, (100, 60, h));
        assert_eq!(s.turret_x_permille, Some(-45));
        assert_eq!(s.barrel_permille, Some(440));
        assert_eq!(s.road_wheels, Some(6));
        assert_eq!(s.wheel_x_permille, Some((-300, 295)));
        assert_eq!(s.roof_pitch_deg, None);
    }
}

/// What the measure reads off the two tanks, in millimetres and permille: the numbers the sheets were
/// written from. A recipe change moves them and fails here before it fails the sheet.
#[test]
fn the_measure_reads_these_numbers_off_the_heavy_tanks() {
    let m = measure(&model("meridian_heavy_tank"));
    assert_eq!(m.size_mm, [6646, 3262, 3980]);
    assert_eq!(m.turret_x_permille, Some(-44));
    assert_eq!(m.barrel_permille, Some(441));
    assert_eq!(m.road_wheels, 6);
    assert_eq!(m.wheel_x_permille, Some((-300, 295)));
    let v = measure(&model("veyran_heavy_tank"));
    assert_eq!(v.size_mm, [6646, 3162, 3980]);
    assert_eq!(v.barrel_permille, Some(441));
    assert_eq!(v.road_wheels, 6);
}

#[test]
fn a_hull_too_wide_is_found_and_a_close_one_is_not() {
    let sheet = &sheet("meridian_heavy_tank");
    // 4 % wider: width/length moves 4 %, inside the 5 % tolerance.
    let close = compare(sheet, &measure(&widened(model(&sheet.id), 104, 100)));
    assert!(close.is_empty(), "{close:?}");
    // 10 % wider: found, and by its name.
    let wide = compare(sheet, &measure(&widened(model(&sheet.id), 110, 100)));
    assert_eq!(wide.len(), 1, "{wide:?}");
    assert!(wide[0].starts_with("width / length"), "{wide:?}");
    // 10 % narrower likewise.
    let narrow = compare(sheet, &measure(&widened(model(&sheet.id), 90, 100)));
    assert!(
        narrow.iter().any(|f| f.starts_with("width / length")),
        "{narrow:?}"
    );
}

#[test]
fn a_sheet_with_other_numbers_is_found_item_by_item() {
    let base = sheet("meridian_heavy_tank");
    let m = measure(&model(&base.id));
    let bad = |edit: &dyn Fn(&mut Sheet)| {
        let mut s = base.clone();
        edit(&mut s);
        compare(&s, &m)
    };
    assert!(bad(&|s| s.road_wheels = Some(5))[0].starts_with("road wheels"));
    assert!(bad(&|s| s.lwh = (100, 58, 60))[0].starts_with("height / length"));
    assert!(bad(&|s| s.turret_x_permille = Some(60))[0].starts_with("turret position"));
    assert!(bad(&|s| s.barrel_permille = Some(500))[0].starts_with("barrel length"));
    assert!(bad(&|s| s.wheel_x_permille = Some((-300, 400)))[0].starts_with("last wheel"));
    assert!(bad(&|s| s.roof_pitch_deg = Some(20))[0].starts_with("roof pitch"));
    // The unchanged sheet is clean, so the six above were each caused by their edit.
    assert!(compare(&base, &m).is_empty());
}

#[test]
fn a_sheet_with_an_unknown_field_is_refused() {
    let text = "(id: \"x\", concept: \"x\", tolerance_permille: 50, lwh: (1, 1, 1), \
        turret_x_permille: None, barrel_permille: None, road_wheels: None, wheel_x_permille: None, \
        roof_pitch_deg: None, wheels: 4)";
    assert!(Sheet::parse(text).is_err());
}

#[test]
fn the_v6_categories_are_these_names_and_the_stubs_are_empty() {
    let names: Vec<&str> = Category::ALL.iter().map(|c| c.name()).collect();
    assert_eq!(names, ["vehicles", "structures", "infantry", "props"]);
    for c in Category::ALL {
        assert_eq!(Category::parse(c.name()), Ok(c));
    }
    let err = Category::parse("tanks").unwrap_err();
    assert!(
        err.contains("vehicles, structures, infantry, props"),
        "{err}"
    );
    assert!(Category::Structures.files().is_empty());
    assert!(Category::Infantry.files().is_empty());
    // WP11.12o: the props have their files (tests/props_v6.rs pins them).
    assert_eq!(Category::Props.files().len(), 40);
}

/// The six sheets of WP11.12j2, read off the concept images by eye: their numbers as literals, and what the
/// measure reads off the models (the numbers the sheets were checked against).
#[test]
fn the_sheets_of_the_light_tanks_artillery_and_harvesters_hold_these_numbers() {
    // (id, concept, lwh, turret, barrel, road wheels, first and last wheel)
    type Row = (
        &'static str,
        &'static str,
        (i64, i64, i64),
        Option<i64>,
        Option<i64>,
        u32,
        (i64, i64),
    );
    let rows: [Row; 6] = [
        (
            "meridian_light_tank",
            "factions/meridian/light_tank.png",
            (100, 56, 46),
            Some(-30),
            Some(440),
            5,
            (-290, 285),
        ),
        (
            "veyran_light_tank",
            "factions/veyran/light_tank.png",
            (100, 57, 45),
            Some(-30),
            Some(430),
            5,
            (-290, 285),
        ),
        (
            "meridian_siege_artillery",
            "factions/meridian/siege_artillery.png",
            (100, 49, 43),
            Some(-120),
            Some(650),
            6,
            (-245, 245),
        ),
        (
            "veyran_siege_artillery",
            "factions/veyran/siege_artillery.png",
            (100, 48, 42),
            Some(-120),
            Some(650),
            6,
            (-245, 245),
        ),
        (
            "meridian_harvester",
            "factions/meridian/harvester.png",
            (100, 46, 46),
            None,
            None,
            3,
            (-310, -141),
        ),
        (
            "veyran_harvester",
            "factions/veyran/harvester.png",
            (100, 46, 46),
            None,
            None,
            4,
            (-245, 105),
        ),
    ];
    for (id, concept, lwh, turret, barrel, wheels, wx) in rows {
        let s = sheet(id);
        assert_eq!(s.concept, concept, "{id}");
        assert_eq!(s.tolerance_permille, 50, "{id}");
        assert_eq!(s.lwh, lwh, "{id}");
        assert_eq!(s.turret_x_permille, turret, "{id}");
        assert_eq!(s.barrel_permille, barrel, "{id}");
        assert_eq!(s.road_wheels, Some(wheels), "{id}");
        assert_eq!(s.wheel_x_permille, Some(wx), "{id}");
        assert_eq!(s.roof_pitch_deg, None, "{id}");
    }
}

#[test]
fn the_measure_reads_these_numbers_off_the_other_tracked_vehicles() {
    // (id, size in mm, turret, barrel, road wheels, first and last wheel)
    type Measure = (
        &'static str,
        [i64; 3],
        Option<i64>,
        Option<i64>,
        u32,
        Option<(i64, i64)>,
    );
    let want: [Measure; 6] = [
        (
            "meridian_light_tank",
            [5400, 2542, 3040],
            Some(-17),
            Some(437),
            5,
            Some((-276, 280)),
        ),
        (
            "veyran_light_tank",
            [5400, 2542, 3040],
            Some(-17),
            Some(437),
            5,
            Some((-276, 280)),
        ),
        (
            "meridian_siege_artillery",
            [6650, 2950, 3200],
            Some(-162),
            Some(674),
            6,
            Some((-259, 237)),
        ),
        (
            "veyran_siege_artillery",
            [6800, 2950, 3200],
            Some(-147),
            Some(659),
            6,
            Some((-243, 243)),
        ),
        (
            "meridian_harvester",
            [7100, 3275, 3400],
            Some(-70),
            None,
            3,
            Some((-310, -141)),
        ),
        (
            "veyran_harvester",
            [7000, 3250, 3214],
            Some(-64),
            None,
            4,
            Some((-243, 113)),
        ),
    ];
    for (id, size, turret, barrel, wheels, wx) in want {
        let m = measure(&model(id));
        assert_eq!(m.size_mm, size, "{id}");
        assert_eq!(m.turret_x_permille, turret, "{id}");
        assert_eq!(m.barrel_permille, barrel, "{id}");
        assert_eq!(m.road_wheels, wheels, "{id}");
        assert_eq!(m.wheel_x_permille, wx, "{id}");
    }
}
