//! WP11.12o: the map props of `assets/set_v6` (`neutral_prop_*.glb`, built by `src/v6/props/` from
//! `assets/design/props_v6.ron`). Every committed file is the one a fresh run writes and is pinned by length and
//! FNV-1a 64 (integer maths: the same bytes on Linux and Windows CI); every file passes the checker at the decor
//! triangle budget with no finding; the numbers of the RON file are pinned as literals, so a re-tuning has to touch
//! this file too; the generator reads every number it is given.

use std::path::PathBuf;

use sf_asset_check::{Checker, Severity, Status};
use sf_model_gen::v6::props::{self, Config, Stage};

/// `(stem, length, FNV-1a 64)` of every file, from `cargo run -p sf_model_gen -- --set v6 --only props`.
const PINS: [(&str, usize, u64); 40] = [
    ("neutral_prop_broadleaf", 237964, 0x5587cb8429a1b7dd),
    ("neutral_prop_broadleaf_damaged", 196824, 0x74140e8f50e6f238),
    ("neutral_prop_broadleaf_fallen", 156212, 0x55f7fbb8a7771317),
    (
        "neutral_prop_broadleaf_heavily_damaged",
        164756,
        0xc6278b14644d831b,
    ),
    ("neutral_prop_cliff", 99624, 0xca34339fb7ac4c50),
    ("neutral_prop_fence", 45200, 0x11923284b1814dd0),
    ("neutral_prop_fence_damaged", 52068, 0x3634cc95eaab8719),
    ("neutral_prop_fence_fallen", 47736, 0xdb315a0b3e2ab9b9),
    (
        "neutral_prop_fence_heavily_damaged",
        47216,
        0x96d124da47c78785,
    ),
    ("neutral_prop_hedge", 197716, 0x69c898fd62c68c25),
    ("neutral_prop_hedge_damaged", 153944, 0x8caa90b96370ae72),
    ("neutral_prop_hedge_fallen", 72092, 0x00d8fc0979670e9d),
    (
        "neutral_prop_hedge_heavily_damaged",
        115616,
        0xade5d92a7647af82,
    ),
    ("neutral_prop_house_large", 197372, 0x69923d18dce439cf),
    (
        "neutral_prop_house_large_damaged",
        237888,
        0x0746e28b71582bdf,
    ),
    (
        "neutral_prop_house_large_fallen",
        200936,
        0xef16f68da268eb35,
    ),
    (
        "neutral_prop_house_large_heavily_damaged",
        224228,
        0x4ebe5fdd677e83a5,
    ),
    ("neutral_prop_house_small", 124856, 0xf289defbf7f05267),
    (
        "neutral_prop_house_small_damaged",
        154444,
        0x2737a9f88de5d7e9,
    ),
    (
        "neutral_prop_house_small_fallen",
        144828,
        0xc7787bdd8991f657,
    ),
    (
        "neutral_prop_house_small_heavily_damaged",
        138060,
        0x67954e9e44c10196,
    ),
    ("neutral_prop_pine", 214952, 0x39445603b8d81cbc),
    ("neutral_prop_pine_damaged", 188520, 0x65cf07c14289a917),
    ("neutral_prop_pine_fallen", 119908, 0x22a872800ae60772),
    (
        "neutral_prop_pine_heavily_damaged",
        114872,
        0xe942095cc5c5c147,
    ),
    ("neutral_prop_rock_large", 78068, 0x3100c03e2eb829d0),
    ("neutral_prop_rock_small", 48280, 0x2a52ab60929d96aa),
    ("neutral_prop_sandbag_wall", 149336, 0x1574477c249fa3ea),
    (
        "neutral_prop_sandbag_wall_damaged",
        144276,
        0x2beb984d1b5337e6,
    ),
    (
        "neutral_prop_sandbag_wall_fallen",
        103988,
        0x35506eb5697467af,
    ),
    (
        "neutral_prop_sandbag_wall_heavily_damaged",
        126056,
        0x455ba226f05089e7,
    ),
    ("neutral_prop_sapling", 84628, 0x744c4144905fe9d7),
    ("neutral_prop_sapling_damaged", 74368, 0xd18d4442a207fd1f),
    ("neutral_prop_sapling_fallen", 92872, 0x7737aa83b93c2b99),
    (
        "neutral_prop_sapling_heavily_damaged",
        75484,
        0x7135bf60bc85296e,
    ),
    ("neutral_prop_stone_wall", 142664, 0xd17782dfa4bf40f4),
    (
        "neutral_prop_stone_wall_damaged",
        148932,
        0xbbde128528bc900b,
    ),
    ("neutral_prop_stone_wall_fallen", 111248, 0x127ccdee8be751d4),
    (
        "neutral_prop_stone_wall_heavily_damaged",
        137936,
        0x78de234c3836fa83,
    ),
    ("neutral_prop_tank_trap", 36452, 0x170577e387c58ff0),
];

/// `(stem, LOD0 min [x, y, z] in mm, LOD0 max, triangles per level)`.
type Box3 = (&'static str, [i32; 3], [i32; 3], [usize; 3]);
const BOXES: [Box3; 40] = [
    (
        "neutral_prop_broadleaf",
        [-3795, -42, -3599],
        [3632, 8102, 3642],
        [1456, 414, 102],
    ),
    (
        "neutral_prop_broadleaf_damaged",
        [-3795, -42, -3599],
        [3620, 8102, 3642],
        [1225, 294, 92],
    ),
    (
        "neutral_prop_broadleaf_fallen",
        [-2537, -114, -2171],
        [7634, 3305, 2443],
        [971, 198, 80],
    ),
    (
        "neutral_prop_broadleaf_heavily_damaged",
        [-3795, -42, -3599],
        [3620, 8102, 3642],
        [1042, 213, 62],
    ),
    (
        "neutral_prop_cliff",
        [-3595, -34, -1781],
        [4236, 2666, 1841],
        [477, 252, 66],
    ),
    (
        "neutral_prop_fence",
        [-2006, -28, -469],
        [2010, 1330, 480],
        [162, 114, 48],
    ),
    (
        "neutral_prop_fence_damaged",
        [-2006, -28, -469],
        [2010, 1330, 480],
        [186, 138, 60],
    ),
    (
        "neutral_prop_fence_fallen",
        [-2019, -14, -783],
        [2004, 441, 868],
        [161, 126, 84],
    ),
    (
        "neutral_prop_fence_heavily_damaged",
        [-2006, -40, -469],
        [2003, 1330, 1251],
        [162, 126, 60],
    ),
    (
        "neutral_prop_hedge",
        [-2086, -8, -771],
        [2078, 1415, 660],
        [1164, 423, 50],
    ),
    (
        "neutral_prop_hedge_damaged",
        [-2086, -8, -771],
        [2078, 1415, 660],
        [876, 327, 50],
    ),
    (
        "neutral_prop_hedge_fallen",
        [-1906, -40, -702],
        [2039, 442, 856],
        [405, 132, 10],
    ),
    (
        "neutral_prop_hedge_heavily_damaged",
        [-2086, -8, -771],
        [2078, 1382, 660],
        [636, 231, 50],
    ),
    (
        "neutral_prop_house_large",
        [-6112, 0, -3730],
        [6100, 7160, 4048],
        [1036, 418, 120],
    ),
    (
        "neutral_prop_house_large_damaged",
        [-6112, 0, -3730],
        [6100, 7160, 4048],
        [1384, 418, 120],
    ),
    (
        "neutral_prop_house_large_fallen",
        [-5766, -94, -3200],
        [5600, 1546, 3349],
        [1260, 348, 48],
    ),
    (
        "neutral_prop_house_large_heavily_damaged",
        [-6112, 0, -3730],
        [6100, 7160, 4048],
        [1276, 406, 120],
    ),
    (
        "neutral_prop_house_small",
        [-4202, 0, -3311],
        [4026, 4960, 3863],
        [580, 250, 108],
    ),
    (
        "neutral_prop_house_small_damaged",
        [-4202, 0, -3311],
        [4026, 4960, 3863],
        [832, 250, 108],
    ),
    (
        "neutral_prop_house_small_fallen",
        [-3720, -94, -2800],
        [3437, 1283, 2996],
        [888, 228, 48],
    ),
    (
        "neutral_prop_house_small_heavily_damaged",
        [-4202, 0, -3311],
        [4026, 4960, 3863],
        [748, 226, 96],
    ),
    (
        "neutral_prop_pine",
        [-2393, 0, -2398],
        [2250, 10600, 2297],
        [1309, 318, 138],
    ),
    (
        "neutral_prop_pine_damaged",
        [-2393, 0, -2398],
        [2250, 10600, 2297],
        [1117, 278, 138],
    ),
    (
        "neutral_prop_pine_fallen",
        [-2783, -70, -1444],
        [6300, 3700, 1406],
        [703, 178, 56],
    ),
    (
        "neutral_prop_pine_heavily_damaged",
        [-2393, 0, -2398],
        [2250, 8730, 2297],
        [588, 197, 90],
    ),
    (
        "neutral_prop_rock_large",
        [-3875, 8, -3077],
        [3678, 3005, 3259],
        [390, 160, 56],
    ),
    (
        "neutral_prop_rock_small",
        [-1486, 8, -1251],
        [1452, 1027, 1253],
        [227, 104, 14],
    ),
    (
        "neutral_prop_sandbag_wall",
        [-1961, 8, -758],
        [2068, 1029, 828],
        [1110, 90, 48],
    ),
    (
        "neutral_prop_sandbag_wall_damaged",
        [-1961, 8, -758],
        [2068, 1029, 1011],
        [1030, 114, 48],
    ),
    (
        "neutral_prop_sandbag_wall_fallen",
        [-2000, 8, -855],
        [2087, 451, 793],
        [471, 234, 128],
    ),
    (
        "neutral_prop_sandbag_wall_heavily_damaged",
        [-1961, 8, -1075],
        [2068, 1023, 1011],
        [870, 138, 24],
    ),
    (
        "neutral_prop_sapling",
        [-1059, -2, -1071],
        [1122, 3535, 1132],
        [458, 134, 36],
    ),
    (
        "neutral_prop_sapling_damaged",
        [-1059, -2, -1071],
        [886, 3535, 838],
        [392, 110, 36],
    ),
    (
        "neutral_prop_sapling_fallen",
        [-1499, -20, -858],
        [2429, 838, 805],
        [472, 158, 64],
    ),
    (
        "neutral_prop_sapling_heavily_damaged",
        [-1059, -2, -1035],
        [886, 3535, 838],
        [374, 125, 36],
    ),
    (
        "neutral_prop_stone_wall",
        [-2081, 4, -715],
        [2032, 1385, 716],
        [746, 390, 24],
    ),
    (
        "neutral_prop_stone_wall_damaged",
        [-2081, 4, -715],
        [2032, 1385, 960],
        [794, 390, 24],
    ),
    (
        "neutral_prop_stone_wall_fallen",
        [-1995, -11, -799],
        [2016, 808, 725],
        [543, 318, 36],
    ),
    (
        "neutral_prop_stone_wall_heavily_damaged",
        [-2081, 0, -980],
        [2032, 1385, 1069],
        [770, 330, 24],
    ),
    (
        "neutral_prop_tank_trap",
        [-1300, 8, -1241],
        [1292, 1334, 1190],
        [149, 78, 27],
    ),
];

/// `(table, rows, columns)` of every table of the file.
const TABLES: [(&str, usize, usize); 79] = [
    ("cliff.boulders", 3, 8),
    ("cliff.patch", 1, 4),
    ("cliff.strata", 5, 7),
    ("cliff.talus", 1, 8),
    ("fence.patch", 1, 4),
    ("fence.rails", 3, 6),
    ("fence_fallen.patch", 1, 4),
    ("fence_fallen.planks", 4, 5),
    ("fence_fallen.stubs", 3, 2),
    ("hedge.clumps", 21, 8),
    ("hedge.patch", 1, 4),
    ("hedge.stems", 5, 4),
    ("hedge_fallen.clumps", 6, 7),
    ("hedge_fallen.patch", 1, 4),
    ("hedge_fallen.stems", 3, 5),
    ("house_large.beams", 5, 6),
    ("house_large.chimneys", 2, 5),
    ("house_large.heaps", 3, 8),
    ("house_large.openings", 19, 6),
    ("house_large.patch", 1, 4),
    ("house_large.rafters", 7, 2),
    ("house_large.roof_gaps", 15, 4),
    ("house_large.stubs", 4, 5),
    ("house_large.tiles", 16, 5),
    ("house_small.beams", 4, 6),
    ("house_small.chimneys", 1, 5),
    ("house_small.heaps", 2, 8),
    ("house_small.openings", 7, 6),
    ("house_small.patch", 1, 4),
    ("house_small.rafters", 5, 2),
    ("house_small.roof_gaps", 13, 4),
    ("house_small.stubs", 4, 5),
    ("house_small.tiles", 14, 5),
    ("oak.crown", 23, 6),
    ("oak.patch", 1, 4),
    ("oak.roots", 6, 2),
    ("oak.trunk", 6, 2),
    ("oak_fallen.crown", 7, 7),
    ("oak_fallen.patch", 1, 4),
    ("oak_fallen.roots", 16, 7),
    ("oak_fallen.trunk", 6, 2),
    ("pine.detail", 3, 2),
    ("pine.patch", 1, 4),
    ("pine.tiers", 11, 5),
    ("pine.trunk", 6, 2),
    ("pine_fallen.crown", 7, 7),
    ("pine_fallen.patch", 1, 4),
    ("pine_fallen.shards", 5, 7),
    ("pine_fallen.splinters", 8, 4),
    ("pine_fallen.stump", 3, 2),
    ("pine_fallen.trunk", 4, 2),
    ("rock_large.boulders", 6, 8),
    ("rock_large.patch", 1, 4),
    ("rock_small.boulders", 3, 8),
    ("rock_small.patch", 1, 4),
    ("sandbag.courses", 4, 3),
    ("sandbag.drop", 8, 3),
    ("sandbag.patch", 1, 4),
    ("sandbag.spill", 3, 6),
    ("sandbag_fallen.bags", 12, 7),
    ("sandbag_fallen.patch", 1, 4),
    ("sapling.crown", 5, 6),
    ("sapling.patch", 1, 4),
    ("sapling.roots", 3, 2),
    ("sapling.trunk", 4, 2),
    ("sapling_fallen.crown", 3, 7),
    ("sapling_fallen.patch", 1, 4),
    ("sapling_fallen.roots", 2, 7),
    ("sapling_fallen.trunk", 4, 2),
    ("stone_wall.courses", 6, 3),
    ("stone_wall.holes", 11, 3),
    ("stone_wall.patch", 1, 4),
    ("stone_wall.rubble", 4, 6),
    ("stone_wall_fallen.heap", 1, 8),
    ("stone_wall_fallen.patch", 1, 4),
    ("stone_wall_fallen.stubs", 2, 4),
    ("tank_trap.beams", 3, 6),
    ("tank_trap.patch", 1, 4),
    ("tree.splinters", 5, 4),
];

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(assets().join(rel))
        .unwrap()
        .replace("\r\n", "\n")
}

#[test]
fn the_numbers_of_the_ron_file_are_pinned() {
    let c = Config::shipped();
    assert_eq!(c.materials.len(), 30);
    assert_eq!(c.materials[0], ("bark".to_string(), c.materials[0].1));
    assert_eq!(c.materials.last().unwrap().0, "glass");
    assert_eq!(c.materials.last().unwrap().1, [52, 58, 64]);
    assert_eq!(c.clump_detail, [(4, 8), (3, 6), (2, 5)]);
    assert_eq!(c.dims.len(), 96);
    let tables: Vec<(&str, usize, usize)> = c
        .tables
        .iter()
        .map(|(k, v)| (k.as_str(), v.len(), v[0].len()))
        .collect();
    assert_eq!(tables, TABLES);
    // The budgets, per kind: decor budget of the checker is 1500 / 500 / 150 (WP11.6r).
    let want: [(&str, [usize; 3]); 13] = [
        ("neutral_prop_broadleaf", [1500, 450, 110]),
        ("neutral_prop_pine", [1350, 350, 140]),
        ("neutral_prop_sapling", [500, 160, 64]),
        ("neutral_prop_hedge", [1200, 450, 60]),
        ("neutral_prop_fence", [200, 150, 90]),
        ("neutral_prop_sandbag_wall", [1150, 250, 130]),
        ("neutral_prop_stone_wall", [800, 400, 40]),
        ("neutral_prop_house_small", [900, 300, 110]),
        ("neutral_prop_house_large", [1450, 450, 120]),
        ("neutral_prop_rock_small", [250, 110, 20]),
        ("neutral_prop_rock_large", [400, 170, 60]),
        ("neutral_prop_cliff", [500, 260, 80]),
        ("neutral_prop_tank_trap", [150, 80, 30]),
    ];
    for (stem, tris) in want {
        assert_eq!(c.budget(stem), Some(tris), "{stem}");
        assert_eq!(
            c.budget(&format!("{stem}_fallen")),
            Some(tris),
            "{stem}_fallen"
        );
    }
    assert_eq!(c.budget("neutral_prop_unknown"), None);
    // A few values the shape of the models rests on.
    assert_eq!(c.d("pine.top_y"), 10_600);
    assert_eq!(c.d("fence.post_w"), 200);
    assert_eq!(c.d("tree.grow1"), 1180);
    assert_eq!(c.d("tree.grow2"), 1550);
    assert_eq!(c.t("oak.trunk")[0], [720, 0]);
}

#[test]
fn a_broken_ron_file_is_refused() {
    let ok = sf_model_gen::v6::props::config::PROPS_RON;
    let edits = [
        // A material twice.
        ok.replacen("(\"bark_dark\"", "(\"bark\"", 1),
        // Budgets that rise from level to level.
        ok.replacen("tris: (1500, 450, 110)", "tris: (1500, 450, 500)", 1),
        // A budget of 0.
        ok.replacen("tris: (1500, 450, 110)", "tris: (0, 0, 0)", 1),
        // A clump with one ring.
        ok.replacen("clump_detail: ((4, 8)", "clump_detail: ((1, 8)", 1),
        // A table with rows of different length.
        ok.replacen("\"oak.trunk\": [[720, 0],", "\"oak.trunk\": [[720],", 1),
        // An empty table.
        ok.replacen("\"oak.trunk\": [[720, 0], [540, 300], [430, 1000], [390, 2200], [340, 3300], [290, 3900]]", "\"oak.trunk\": []", 1),
        // A field that does not exist.
        ok.replacen("budgets:", "budgetz: [],\n    budgets:", 1),
    ];
    for (i, text) in edits.iter().enumerate() {
        assert_ne!(text, ok, "edit {i} did not apply");
        assert!(Config::parse(text).is_err(), "edit {i} was accepted");
    }
    assert!(Config::parse(ok).is_ok());
}

#[test]
fn every_number_of_the_ron_file_is_read_by_the_generator() {
    let c = Config::shipped();
    let n = props::all(&c).len();
    assert_eq!(n, 40);
    let unused = c.unused();
    assert!(unused.is_empty(), "never read: {unused:?}");
}

#[test]
fn the_models_are_the_forty_files_of_the_kinds() {
    let c = Config::shipped();
    let stems: Vec<String> = props::all(&c).iter().map(|m| m.stem.clone()).collect();
    let pinned: Vec<&str> = PINS.iter().map(|p| p.0).collect();
    assert_eq!(stems, pinned);
    assert_eq!(props::KINDS.len(), 13);
    let destructible: Vec<&str> = props::KINDS
        .iter()
        .copied()
        .filter(|k| props::destructible(k))
        .collect();
    assert_eq!(
        destructible,
        [
            "sapling",
            "pine",
            "broadleaf",
            "hedge",
            "fence",
            "sandbag_wall",
            "stone_wall",
            "house_small",
            "house_large"
        ]
    );
    assert_eq!(
        props::stem("pine", Stage::Damaged),
        "neutral_prop_pine_damaged"
    );
    assert_eq!(
        props::stem("pine", Stage::Heavy),
        "neutral_prop_pine_heavily_damaged"
    );
    assert_eq!(props::fallen_stem("pine"), "neutral_prop_pine_fallen");
    // The folder holds these and the vehicles (tests/vehicles.rs) and nothing else.
    let on_disk: Vec<String> = std::fs::read_dir(assets().join("set_v6"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("neutral_prop_"))
        .collect();
    assert_eq!(on_disk.len(), 40);
}

#[test]
fn the_committed_files_are_what_a_fresh_run_writes_and_are_pinned() {
    let fresh = props::files();
    assert_eq!(fresh.len(), PINS.len());
    for ((name, bytes), (stem, len, hash)) in fresh.iter().zip(PINS) {
        assert_eq!(name, &format!("{stem}.glb"));
        let committed = std::fs::read(assets().join("set_v6").join(name))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            &committed == bytes,
            "{name}: the committed file differs from a fresh run"
        );
        assert_eq!(bytes.len(), len, "{name}: length");
        assert_eq!(fnv1a(bytes), hash, "{name}: hash");
    }
}

#[test]
fn two_runs_write_the_same_bytes() {
    assert!(props::files() == props::files());
}

#[test]
fn triangles_and_boxes_are_pinned_and_inside_the_budget() {
    let c = Config::shipped();
    let models = props::all(&c);
    assert_eq!(models.len(), BOXES.len());
    for (m, (stem, lo, hi, tris)) in models.iter().zip(BOXES) {
        assert_eq!(m.stem, stem);
        assert_eq!(m.lods.len(), 3, "{stem}");
        let (mut mn, mut mx) = ([i32::MAX; 3], [i32::MIN; 3]);
        for t in m.lods[0].world_tris() {
            for v in t.v {
                for i in 0..3 {
                    mn[i] = mn[i].min(v[i]);
                    mx[i] = mx[i].max(v[i]);
                }
            }
        }
        assert_eq!((mn, mx), (lo, hi), "{stem}: box of LOD0");
        let counted: Vec<usize> = m.triangles();
        assert_eq!(counted, tris, "{stem}: triangles");
        let budget = c.budget(stem).unwrap();
        for l in 0..3 {
            assert!(
                counted[l] <= budget[l],
                "{stem} LOD{l}: {} over {}",
                counted[l],
                budget[l]
            );
        }
        assert!(
            counted[0] > counted[1] && counted[1] > counted[2],
            "{stem}: {counted:?} must fall per level"
        );
    }
}

/// The facts the game relies on: rows of walls, hedges, fences and sandbags meet at the cell edge (x = +-2000,
/// WP11.12o), a tree stands on its foot at the origin, a fallen thing lies lower than the thing it was.
#[test]
fn the_shape_facts_the_game_relies_on_hold() {
    let b = |s: &str| {
        BOXES
            .iter()
            .find(|x| x.0 == s)
            .unwrap_or_else(|| panic!("{s}"))
    };
    for s in [
        "neutral_prop_stone_wall",
        "neutral_prop_fence",
        "neutral_prop_hedge",
        "neutral_prop_sandbag_wall",
    ] {
        let (lo, hi) = (b(s).1[0], b(s).2[0]);
        assert!(
            (-2100..=-1950).contains(&lo) && (1950..=2100).contains(&hi),
            "{s}: x {lo}..{hi}"
        );
    }
    assert_eq!(b("neutral_prop_pine").2[1], 10_600);
    for id in props::KINDS.iter().filter(|k| props::destructible(k)) {
        let up = b(&props::stem(id, Stage::Whole));
        let down = b(&props::fallen_stem(id));
        assert!(down.2[1] < up.2[1], "{id}: fallen is lower than standing");
        assert!(down.1[1] >= -120, "{id}: fallen lies on the ground");
    }
    // A fallen tree lies along +x from its foot at the origin; the tree it was stood on the origin.
    for id in ["pine", "broadleaf", "sapling"] {
        assert!(b(&props::fallen_stem(id)).2[0] >= 2400, "{id}");
    }
}

/// What a hit takes away: leaves, needles and bags fall in the damaged stages.
#[test]
fn damage_stages_take_geometry_away() {
    let tris = |s: &str| BOXES.iter().find(|x| x.0 == s).unwrap().3[0];
    for id in ["broadleaf", "pine", "hedge", "sapling"] {
        let (a, d, h) = (
            tris(&props::stem(id, Stage::Whole)),
            tris(&props::stem(id, Stage::Damaged)),
            tris(&props::stem(id, Stage::Heavy)),
        );
        assert!(a > d && d > h, "{id}: {a} {d} {h}");
    }
    let (a, h) = (
        tris("neutral_prop_sandbag_wall"),
        tris("neutral_prop_sandbag_wall_heavily_damaged"),
    );
    assert!(a > h);
}

/// No failure and no warning but the two known ones: a thin or small model rests a little off the ground in a coarse
/// level (`ground`), and the foliage of a coarse level is fatter than that of level 0 (`lod-size`, the clumps are grown
/// on purpose so the tree does not thin out at a distance). 34 warnings in all, pinned; a new kind of finding fails.
#[test]
fn every_file_passes_the_checker_with_only_the_known_warnings() {
    let checker = Checker::embedded();
    let mut warnings = 0;
    for (stem, ..) in PINS {
        let path = assets().join("set_v6").join(format!("{stem}.glb"));
        let r = checker.check_path(&path);
        assert_ne!(r.status(), Status::Fail, "{stem}: {:#?}", r.findings);
        for f in &r.findings {
            assert_eq!(f.severity, Severity::Warn, "{stem}: {f:?}");
            assert!(
                ["ground", "lod-size"].contains(&f.rule),
                "{stem}: {f:?}"
            );
            warnings += 1;
        }
    }
    assert_eq!(warnings, 34);
}

#[test]
fn the_pack_lists_the_props_and_the_looks_name_them() {
    let models = read("config/models.ron");
    let looks = read("config/prop_looks.ron");
    let file: sf_render::glb::PackFile = ron::from_str(&models).unwrap();
    let spec = file.packs.get("set_v6").unwrap();
    let listed: Vec<&str> = spec
        .models
        .iter()
        .map(|m| m.file.as_str())
        .filter(|f| f.starts_with("neutral_prop_"))
        .collect();
    let want: Vec<String> = PINS.iter().map(|p| format!("{}.glb", p.0)).collect();
    assert_eq!(listed, want.iter().map(String::as_str).collect::<Vec<_>>());
    // prop_looks.ron names the standing and fallen file of every kind (the damaged ones by suffix).
    for id in props::KINDS {
        assert!(
            looks.contains(&format!("set_v6/{}.glb", props::stem(id, Stage::Whole))),
            "{id}"
        );
        assert_eq!(
            looks.contains(&format!("set_v6/{}.glb", props::fallen_stem(id))),
            props::destructible(id),
            "{id}"
        );
    }
}
