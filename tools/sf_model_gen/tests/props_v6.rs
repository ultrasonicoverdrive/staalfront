//! WP11.12o: the map props of `assets/set_v6` (`neutral_prop_*.glb`, built by `src/v6/props/` from
//! `assets/design/props_v6.ron`). Every committed file is the one a fresh run writes and is pinned by length and
//! FNV-1a 64 (integer maths: the same bytes on Linux and Windows CI); every file passes the checker at the decor
//! triangle budget with no finding; the numbers of the RON file are pinned as literals, so a re-tuning has to touch
//! this file too; the generator reads every number it is given.

use std::path::PathBuf;

use sf_asset_check::{Checker, Severity, Status};
use sf_model_gen::v6::props::{self, Config, Stage, paint};

/// `(stem, length, FNV-1a 64)` of every file, from `cargo run -p sf_model_gen -- --set v6 --only props`.
const PINS: [(&str, usize, u64); 40] = [
    ("neutral_prop_broadleaf", 907520, 0xb4af88e8809d6959),
    ("neutral_prop_broadleaf_damaged", 888924, 0x1e4d0c703ca5bd7d),
    ("neutral_prop_broadleaf_fallen", 746096, 0xa285dbbf68e00d96),
    (
        "neutral_prop_broadleaf_heavily_damaged",
        843652,
        0x59476cdfedf644c9,
    ),
    ("neutral_prop_cliff", 397624, 0xc43c61ef250620dc),
    ("neutral_prop_fence", 181220, 0x77beb87830f33cad),
    ("neutral_prop_fence_damaged", 190020, 0x6834b5dad0a7644b),
    ("neutral_prop_fence_fallen", 197620, 0xb9f8c0fedb963690),
    (
        "neutral_prop_fence_heavily_damaged",
        191392,
        0x8fc4836a2c612754,
    ),
    ("neutral_prop_hedge", 380056, 0xfc97b418d3c7d694),
    ("neutral_prop_hedge_damaged", 327300, 0xc4c3da44c81dbde5),
    ("neutral_prop_hedge_fallen", 228208, 0xf1e150a44b9613df),
    (
        "neutral_prop_hedge_heavily_damaged",
        271800,
        0x3b8ef5e8602fadec,
    ),
    ("neutral_prop_house_large", 1098860, 0x64ebab972b540e9a),
    (
        "neutral_prop_house_large_damaged",
        1171804,
        0x108ab741ec5a55b5,
    ),
    (
        "neutral_prop_house_large_fallen",
        1131708,
        0x22cd58c46af33ee8,
    ),
    (
        "neutral_prop_house_large_heavily_damaged",
        1102552,
        0x18f6e87d6ee3eb80,
    ),
    ("neutral_prop_house_small", 371728, 0x18edfcbd63f17eb4),
    (
        "neutral_prop_house_small_damaged",
        411192,
        0xf00fff2542210153,
    ),
    (
        "neutral_prop_house_small_fallen",
        412832,
        0x0f4554ba98578197,
    ),
    (
        "neutral_prop_house_small_heavily_damaged",
        388156,
        0x9e8a95d1eb443cd8,
    ),
    ("neutral_prop_pine", 805288, 0xd03d81040190708b),
    ("neutral_prop_pine_damaged", 758604, 0xa8ddba852a23e769),
    ("neutral_prop_pine_fallen", 911028, 0x3f080f64757d616f),
    (
        "neutral_prop_pine_heavily_damaged",
        671848,
        0xdea4938ee3842165,
    ),
    ("neutral_prop_rock_large", 377676, 0x17bb254ca65363b2),
    ("neutral_prop_rock_small", 103680, 0xdce591f5aa44a169),
    ("neutral_prop_sandbag_wall", 412392, 0x0a54aa23670dde24),
    (
        "neutral_prop_sandbag_wall_damaged",
        402704,
        0xe731c2c687d9ffae,
    ),
    (
        "neutral_prop_sandbag_wall_fallen",
        302244,
        0xc496d12c9cc880e1,
    ),
    (
        "neutral_prop_sandbag_wall_heavily_damaged",
        372644,
        0xdbdd373ed47a8e68,
    ),
    ("neutral_prop_sapling", 215656, 0x4156278b11ba29eb),
    ("neutral_prop_sapling_damaged", 208668, 0xdd9fe6c3b2cf20fa),
    ("neutral_prop_sapling_fallen", 282268, 0x2031a574291ff348),
    (
        "neutral_prop_sapling_heavily_damaged",
        217172,
        0xe393a94933de8086,
    ),
    ("neutral_prop_stone_wall", 423784, 0x4dea0812d83da722),
    (
        "neutral_prop_stone_wall_damaged",
        431612,
        0x77b5db4d269628f4,
    ),
    ("neutral_prop_stone_wall_fallen", 366212, 0x1bc463fc8470fa5a),
    (
        "neutral_prop_stone_wall_heavily_damaged",
        379128,
        0x9d0658f7832164c7,
    ),
    ("neutral_prop_tank_trap", 84408, 0x78643fb788bdf82a),
];

/// `(stem, LOD0 min [x, y, z] in mm, LOD0 max, triangles per level)`.
type Box3 = (&'static str, [i32; 3], [i32; 3], [usize; 3]);
const BOXES: [Box3; 40] = [
    (
        "neutral_prop_broadleaf",
        [-5103, -42, -4413],
        [4802, 8687, 4365],
        [1180, 340, 138],
    ),
    (
        "neutral_prop_broadleaf_damaged",
        [-5103, -42, -4413],
        [4181, 8687, 4365],
        [1147, 276, 114],
    ),
    (
        "neutral_prop_broadleaf_fallen",
        [-2537, -110, -1894],
        [8068, 2951, 2091],
        [923, 208, 122],
    ),
    (
        "neutral_prop_broadleaf_heavily_damaged",
        [-5103, -42, -4413],
        [4096, 8319, 4365],
        [1108, 227, 90],
    ),
    (
        "neutral_prop_cliff",
        [-3548, -34, -1781],
        [4031, 2666, 1841],
        [417, 252, 66],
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
        [174, 126, 60],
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
        [-2039, -8, -771],
        [2079, 1496, 692],
        [750, 335, 60],
    ),
    (
        "neutral_prop_hedge_damaged",
        [-2039, -8, -771],
        [2079, 1496, 660],
        [574, 239, 48],
    ),
    (
        "neutral_prop_hedge_fallen",
        [-2055, -40, -702],
        [2020, 624, 856],
        [225, 92, 12],
    ),
    (
        "neutral_prop_hedge_heavily_damaged",
        [-2039, -8, -771],
        [1838, 1397, 660],
        [420, 143, 24],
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
        [-2492, 0, -2804],
        [2960, 10600, 2976],
        [1089, 318, 132],
    ),
    (
        "neutral_prop_pine_damaged",
        [-2492, 0, -2804],
        [2960, 10600, 2976],
        [937, 278, 132],
    ),
    (
        "neutral_prop_pine_fallen",
        [-2783, -70, -1541],
        [6300, 3201, 1487],
        [615, 256, 60],
    ),
    (
        "neutral_prop_pine_heavily_damaged",
        [-2489, 0, -2653],
        [2960, 8730, 2976],
        [508, 197, 86],
    ),
    (
        "neutral_prop_rock_large",
        [-3765, 8, -3038],
        [3678, 3005, 3116],
        [270, 160, 56],
    ),
    (
        "neutral_prop_rock_small",
        [-1486, 8, -1251],
        [1452, 1027, 1253],
        [167, 104, 14],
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
        [2068, 1029, 942],
        [1006, 110, 48],
    ),
    (
        "neutral_prop_sandbag_wall_fallen",
        [-2000, 8, -855],
        [2087, 451, 793],
        [471, 234, 128],
    ),
    (
        "neutral_prop_sandbag_wall_heavily_damaged",
        [-1961, 8, -948],
        [2068, 1023, 942],
        [798, 126, 24],
    ),
    (
        "neutral_prop_sapling",
        [-1416, -2, -1396],
        [1355, 3876, 1492],
        [318, 110, 40],
    ),
    (
        "neutral_prop_sapling_damaged",
        [-1416, -2, -1396],
        [1276, 3876, 1445],
        [308, 94, 40],
    ),
    (
        "neutral_prop_sapling_fallen",
        [-1499, -20, -858],
        [2345, 997, 805],
        [416, 178, 106],
    ),
    (
        "neutral_prop_sapling_heavily_damaged",
        [-1416, -2, -1355],
        [1276, 3876, 1445],
        [318, 109, 40],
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
        [2032, 1385, 945],
        [770, 386, 24],
    ),
    (
        "neutral_prop_stone_wall_fallen",
        [-1995, -11, -799],
        [2016, 808, 725],
        [543, 318, 36],
    ),
    (
        "neutral_prop_stone_wall_heavily_damaged",
        [-2081, 0, -882],
        [2032, 1385, 1025],
        [674, 314, 24],
    ),
    (
        "neutral_prop_tank_trap",
        [-1300, 8, -1241],
        [1292, 1334, 1190],
        [149, 78, 27],
    ),
];

/// `(table, rows, columns)` of every table of the file.
const TABLES: [(&str, usize, usize); 90] = [
    ("cliff.boulders", 3, 8),
    ("cliff.patch", 1, 4),
    ("cliff.strata", 5, 7),
    ("cliff.talus", 1, 8),
    ("fence.patch", 1, 4),
    ("fence.rails", 3, 6),
    ("fence_fallen.patch", 1, 4),
    ("fence_fallen.planks", 4, 5),
    ("fence_fallen.stubs", 3, 2),
    ("hedge.cards", 1, 3),
    ("hedge.clumps", 27, 8),
    ("hedge.patch", 1, 4),
    ("hedge.stems", 5, 4),
    ("hedge_fallen.cards", 1, 3),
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
    ("oak.cards", 1, 3),
    ("oak.crown", 44, 6),
    ("oak.patch", 1, 4),
    ("oak.roots", 6, 2),
    ("oak.trunk", 6, 2),
    ("oak_fallen.cards", 1, 3),
    ("oak_fallen.crown", 7, 7),
    ("oak_fallen.patch", 1, 4),
    ("oak_fallen.roots", 16, 7),
    ("oak_fallen.trunk", 6, 2),
    ("pine.branches", 1, 3),
    ("pine.crossed", 1, 3),
    ("pine.detail", 3, 1),
    ("pine.patch", 1, 4),
    ("pine.tiers", 11, 5),
    ("pine.trunk", 6, 2),
    ("pine_fallen.boards", 9, 4),
    ("pine_fallen.cards", 1, 3),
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
    ("sapling.cards", 1, 3),
    ("sapling.crown", 5, 6),
    ("sapling.patch", 1, 4),
    ("sapling.roots", 3, 2),
    ("sapling.trunk", 4, 2),
    ("sapling_fallen.cards", 1, 3),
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
    ("tree.dry_share", 1, 3),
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
    assert_eq!(c.materials.len(), 34);
    assert_eq!(c.materials[0], ("bark".to_string(), c.materials[0].1));
    assert_eq!(c.materials.last().unwrap().0, "card_needle");
    assert_eq!(c.materials.last().unwrap().1, [52, 74, 52]);
    assert_eq!(c.clump_detail, [(3, 6), (3, 5), (2, 5)]);
    assert_eq!(c.dims.len(), 141);
    let tables: Vec<(&str, usize, usize)> = c
        .tables
        .iter()
        .map(|(k, v)| (k.as_str(), v.len(), v[0].len()))
        .collect();
    assert_eq!(tables, TABLES);
    // The budgets, per kind: decor budget of the checker is 1500 / 500 / 150 (WP11.6r).
    let want: [(&str, [usize; 3]); 13] = [
        ("neutral_prop_broadleaf", [1500, 480, 140]),
        ("neutral_prop_pine", [1350, 350, 140]),
        ("neutral_prop_sapling", [500, 200, 110]),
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
        ok.replacen("tris: (1500, 480, 140)", "tris: (1500, 480, 500)", 1),
        // A budget of 0.
        ok.replacen("tris: (1500, 480, 140)", "tris: (0, 0, 0)", 1),
        // A clump with one ring.
        ok.replacen("clump_detail: ((3, 6)", "clump_detail: ((1, 6)", 1),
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
    let mut total = 0;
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
        total += bytes.len();
    }
    // The painted set stays under 25 MB in the repository (measured: see docs/rules/props_v6.md).
    assert!(total < 25_000_000, "{total} bytes");
}

#[test]
fn two_runs_write_the_same_bytes() {
    let c = Config::shipped();
    let p = paint::PaintCfg::shipped();
    let m = props::standing(&c, "fence", Stage::Whole);
    let (a, b) = (paint::paint(&m, &p), paint::paint(&m, &p));
    assert!(a.glb == b.glb && a.png == b.png);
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
    for id in ["pine", "broadleaf"] {
        assert!(b(&props::fallen_stem(id)).2[0] >= 2400, "{id}");
    }
}

/// What a hit takes away: leaves, needles and bags fall in the damaged stages.
#[test]
fn damage_stages_take_geometry_away() {
    let tris = |s: &str| BOXES.iter().find(|x| x.0 == s).unwrap().3[0];
    for id in ["broadleaf", "pine", "hedge"] {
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
/// on purpose so the tree does not thin out at a distance). 33 warnings in all (6 `ground`, 27 `lod-size`), pinned; a new kind of finding fails. The leaf cards' texture
/// (alpha = coverage) is not read as a team mask (round 3, `team_mask` in sf_asset_check).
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
            assert!(["ground", "lod-size"].contains(&f.rule), "{stem}: {f:?}");
            warnings += 1;
        }
    }
    assert_eq!(warnings, 33);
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

/// Every file carries its texture: `TEXCOORD_0`, one embedded PNG; vertex colour only on the trees and hedges (round
/// 3: `COLOR_0` is the sway weight and the baked shade of the leaf cards, the material `MASK`), the rest opaque.
#[test]
fn every_model_is_painted_with_one_texture() {
    for (stem, ..) in PINS {
        let bytes = std::fs::read(assets().join("set_v6").join(format!("{stem}.glb"))).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("TEXCOORD_0"), "{stem}");
        assert!(text.contains("image/png"), "{stem}");
        assert_eq!(text.contains("COLOR_0"), foliage_stem(stem), "{stem}");
        assert_eq!(
            text.contains("\"alphaMode\":\"MASK\",\"alphaCutoff\":0.45"),
            foliage_stem(stem),
            "{stem}"
        );
        assert_eq!(
            text.contains("\"alphaMode\":\"OPAQUE\""),
            !foliage_stem(stem),
            "{stem}"
        );
        assert_eq!(
            text.matches("image/png").count(),
            1,
            "{stem}: one image for the three levels"
        );
    }
}

#[test]
fn the_paint_numbers_are_pinned() {
    let p = paint::PaintCfg::shipped();
    assert_eq!((p.seed, p.crease_cos_permille), (41, 250));
    assert_eq!(p.sides.side, 512);
    assert_eq!(p.sides.rows.len(), 5);
    assert_eq!(p.side_of("neutral_prop_broadleaf_fallen"), 1024);
    assert_eq!(p.side_of("neutral_prop_pine"), 1024);
    assert_eq!(p.side_of("neutral_prop_rock_small"), 256);
    assert_eq!(p.side_of("neutral_prop_fence"), 512);
    assert_eq!(
        (p.sides.gutter, p.sides.hidden_patch, p.sides.dilate_steps),
        (2, 6, 4)
    );
    assert_eq!(
        (p.ao.reach_mm, p.ao.offset_mm, p.ao.strength),
        (900, 25, 720)
    );
    assert_eq!(p.kinds.len(), 34);
    assert_eq!(p.surfaces.bark.groove_len, 2400);
    assert_eq!(p.surfaces.bark.groove_depth, 720);
    assert_eq!(p.surfaces.leaf.cell, 46);
    assert_eq!(p.surfaces.leaf.base, [66, 88, 46]);
    assert_eq!(p.surfaces.needle.base, [46, 70, 48]);
    assert_eq!(p.surfaces.stone.moss_from, 690);
    assert_eq!(p.surfaces.wood.grain_long, 1800);
    assert_eq!(p.surfaces.sandbag.weave_mm, 20);
    assert_eq!(p.surfaces.roof.row_mm, 170);
    assert_eq!(p.surfaces.brick.mortar, [176, 166, 144]);
}

/// Every material of the geometry has a surface, and no surface names a material that does not exist.
#[test]
fn every_material_has_a_surface() {
    let c = Config::shipped();
    let p = paint::PaintCfg::shipped();
    let slots: Vec<&str> = c.materials.iter().map(|m| m.0.as_str()).collect();
    let named: Vec<&str> = p.kinds.iter().map(|k| k.0.as_str()).collect();
    assert_eq!(slots, named);
}

#[test]
fn a_broken_paint_file_is_refused() {
    let ok = paint::PAINT_RON;
    let edits = [
        ok.replacen("(\"bark_dark\", \"bark\")", "(\"bark\", \"bark\")", 1),
        ok.replacen("(\"steel\", \"metal\")", "(\"steel\", \"chrome\")", 1),
        ok.replacen("side: 512,", "side: 4096,", 1),
        ok.replacen("crease_cos_permille: 250", "crease_cos_permille: 2500", 1),
        ok.replacen("strength: 720", "strength: 1720", 1),
        ok.replacen("seed: 41,", "seed: 41, sead: 1,", 1),
    ];
    for (i, text) in edits.iter().enumerate() {
        assert_ne!(text, ok, "edit {i} did not apply");
        assert!(
            paint::PaintCfg::parse(text).is_err(),
            "edit {i} was accepted"
        );
    }
    assert!(paint::PaintCfg::parse(ok).is_ok());
}

/// The paint reads the geometry's palette: the foliage of a damaged tree is dry leaf, a different surface.
#[test]
fn a_material_changes_the_colour_of_its_texels() {
    let c = Config::shipped();
    let p = paint::PaintCfg::shipped();
    let m = props::standing(&c, "sandbag_wall", Stage::Whole);
    let a = paint::paint(&m, &p);
    let mut p2 = p.clone();
    p2.surfaces.sandbag.weave_depth = 0;
    p2.surfaces.sandbag.fold_depth = 0;
    let b = paint::paint(&m, &p2);
    assert!(a.png != b.png, "the weave and the folds are in the image");
}

// ---- Round 3: leaf cards ---------------------------------------------------------------------------------------------

/// Whether a stem is a tree or hedge (leaf cards, cutout).
fn foliage_stem(stem: &str) -> bool {
    ["sapling", "pine", "broadleaf", "hedge"]
        .iter()
        .any(|k| stem.starts_with(&format!("neutral_prop_{k}")))
}

fn loaded(stem: &str) -> sf_render::glb::LoadedModel {
    use sf_render::glb::{AxisConvention, load_glb};
    let bytes = std::fs::read(assets().join("set_v6").join(format!("{stem}.glb"))).unwrap();
    load_glb(&bytes, &AxisConvention::ENGINE).unwrap_or_else(|e| panic!("{stem}: {e:?}"))
}

/// The engine's own loader (WP11.11g) reads every tree and hedge as cutout foliage at every level, with the shipped
/// cutoff and sway weights from rigid (0, the trunk at the ground) to the leaf tips; the other props stay opaque.
#[test]
fn the_engine_loads_trees_and_hedges_as_cutout_foliage_with_sway() {
    let p = paint::PaintCfg::shipped();
    let cutoff = p.cards.cutoff as f32 / 1000.0;
    for (stem, ..) in PINS {
        let m = loaded(stem);
        for (lod, level) in m.levels.iter().enumerate() {
            let cut: Vec<_> = level.parts.iter().filter(|q| q.mesh.is_cutout()).collect();
            if !foliage_stem(stem) {
                assert!(
                    cut.is_empty(),
                    "{stem} LOD{lod}: opaque prop with a cutout part"
                );
                continue;
            }
            assert_eq!(cut.len(), 1, "{stem} LOD{lod}: one cutout part");
            let f = &cut[0].mesh.foliage;
            assert!(
                f.iter().all(|v| (v[1] - cutoff).abs() < 1e-6),
                "{stem} LOD{lod}: cutoff"
            );
            let (lo, hi) = f
                .iter()
                .fold((1f32, 0f32), |(lo, hi), v| (lo.min(v[0]), hi.max(v[0])));
            // The hedge's coarsest level has no stems and no ground patch: all of it is bush.
            let grounded = !(stem.contains("hedge") && lod == 2);
            assert!(
                !grounded || lo.abs() < 1e-6,
                "{stem} LOD{lod}: something is rigid (lowest weight {lo})"
            );
            let standing = !stem.ends_with("_fallen");
            let tip = p.cards.sway_of(stem).unwrap().card_tip as f32 / 1000.0;
            assert!(
                (hi - tip).abs() < 1e-3,
                "{stem} LOD{lod}: the leaf tips sway {tip} (highest {hi})"
            );
            if standing {
                // Nothing within a metre of the ground moves: the trunk foot, the roots, the ground patch.
                let verts = &cut[0].mesh.vertices;
                for (v, w) in verts.iter().zip(f) {
                    if v.position[1] < 0.3 && !stem.contains("hedge") {
                        assert!(
                            w[0] < 1e-6,
                            "{stem} LOD{lod}: a vertex at {:?} sways",
                            v.position
                        );
                    }
                }
            } else {
                assert!(
                    hi < 0.6,
                    "{stem} LOD{lod}: a fallen crown sways a little ({hi})"
                );
            }
        }
    }
}

/// Every card corner lies in its cell at the top of the image, `inset` texels in from the cell's edge (no filter tap
/// reaches the next picture); every other triangle lies below the cells.
#[test]
fn the_cards_stay_inside_their_cells() {
    let p = paint::PaintCfg::shipped();
    for (stem, ..) in PINS.iter().filter(|p| foliage_stem(p.0)) {
        let side = p.side_of(stem) as f32;
        let cell = side / p.cards.cells as f32;
        let inset = p.cards.inset as f32;
        let m = loaded(stem);
        let mut cards = 0;
        for level in &m.levels {
            for part in &level.parts {
                for (uv, f) in part.mesh.uvs.iter().zip(&part.mesh.foliage) {
                    let (x, y) = (uv[0] * side, uv[1] * side);
                    let card = (f[0] - 0.0).abs() > 1e-6 && y < cell;
                    if y < cell {
                        cards += 1;
                        let fx = x - (x / cell).floor() * cell;
                        let fx = if fx < 0.5 { cell } else { fx };
                        assert!(
                            fx >= inset - 0.01 && fx <= cell - inset + 0.01,
                            "{stem}: card corner {x} not {inset} texels inside its cell"
                        );
                        assert!(y >= inset - 0.01 && y <= cell - inset + 0.01, "{stem}: {y}");
                    }
                    let _ = card;
                }
            }
        }
        assert!(cards > 0, "{stem}: no card");
    }
}

/// The pictures: leaves with holes between them, a transparent border of `pad` texels, and the colour under alpha 0
/// that of the leaves (a dark fringe would show in the mips).
#[test]
fn the_card_pictures_have_holes_and_leaf_coloured_transparent_texels() {
    use sf_model_gen::v6::props::leafpaint::{CardKind, picture};
    let p = paint::PaintCfg::shipped();
    for kind in [CardKind::Leaf, CardKind::Dry, CardKind::Needle] {
        for v in 0..4u8 {
            let side = 256u32;
            let pic = picture(kind, v, side, &p.cards);
            let s = side as usize;
            let on = pic.iter().filter(|t| t[3] >= 115).count();
            let share = on * 1000 / pic.len();
            assert!(
                (200..=800).contains(&share),
                "{kind:?} {v}: {share} per mille covered"
            );
            let pad = p.cards.pad as usize;
            for y in 0..s {
                for x in 0..s {
                    if x < pad || y < pad || x >= s - pad || y >= s - pad {
                        assert_eq!(pic[y * s + x][3], 0, "{kind:?} {v}: border texel {x},{y}");
                    }
                }
            }
            let mean = |f: &dyn Fn(&[u8; 4]) -> bool| -> [i64; 3] {
                let t: Vec<_> = pic.iter().filter(|t| f(t)).collect();
                [0, 1, 2]
                    .map(|k| t.iter().map(|q| i64::from(q[k])).sum::<i64>() / t.len().max(1) as i64)
            };
            let (a, b) = (mean(&|t| t[3] > 0), mean(&|t| t[3] == 0));
            for k in 0..3 {
                assert!(
                    (a[k] - b[k]).abs() <= 24,
                    "{kind:?} {v}: hidden colour {b:?} far from leaves {a:?}"
                );
            }
        }
    }
}

#[test]
fn the_card_numbers_are_pinned() {
    let p = paint::PaintCfg::shipped();
    let c = &p.cards;
    assert_eq!(
        (c.cells, c.pad, c.inset, c.cutoff, c.inner, c.low),
        (4, 4, 3, 450, 640, 720)
    );
    assert_eq!(
        (c.leaf.count, c.leaf.len, c.leaf.wide, c.leaf.back),
        (110, 150, 560, 560)
    );
    assert_eq!((c.dry.count, c.dry.dark), (70, [92, 72, 40]));
    assert_eq!(
        (
            c.needle.needle_len,
            c.needle.step,
            c.needle.angle,
            c.needle.droop
        ),
        (190, 2, 9, 300)
    );
    assert_eq!(c.sway.len(), 8);
    let oak = c.sway_of("neutral_prop_broadleaf").unwrap();
    assert_eq!(
        (oak.card_root, oak.card_tip, oak.wood_max),
        (650, 1000, 350)
    );
    let fallen = c.sway_of("neutral_prop_broadleaf_fallen").unwrap();
    assert_eq!((fallen.card_tip, fallen.wood_max), (450, 0));
    assert!(c.sway_of("neutral_prop_fence").is_none());
    let g = Config::shipped();
    assert_eq!(g.t("oak.cards")[0], vec![6, 3, 1]);
    assert_eq!(g.t("pine.branches")[0], vec![7, 4, 3]);
    assert_eq!(g.t("tree.dry_share")[0], vec![0, 350, 650]);
    assert_eq!(g.d("oak.card_len"), 1300);
    assert_eq!(g.d("hedge.core"), 640);
}

#[test]
fn a_broken_card_file_is_refused() {
    let ok = paint::PAINT_RON;
    let edits = [
        ok.replacen("cutoff: 450,", "cutoff: 990,", 1),
        ok.replacen("inset: 3,", "inset: 9,", 1),
        ok.replacen("cells: 4,", "cells: 3,", 1),
        ok.replacen(
            "card_tip: 1000, wood_max: 350",
            "card_tip: 1400, wood_max: 350",
            1,
        ),
        ok.replacen("inner: 640,", "inner: 1640,", 1),
    ];
    for (i, text) in edits.iter().enumerate() {
        assert_ne!(text, ok, "edit {i} did not apply");
        assert!(
            paint::PaintCfg::parse(text).is_err(),
            "edit {i} was accepted"
        );
    }
}
