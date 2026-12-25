//! WP11.14l-1: the files of the rubble heaps. Each is what a fresh run writes, pinned by length and FNV-1a 64, passes the
//! checker, carries no team mask, loads through the engine with its fires, and is the one `wrecks.ron` names.

use std::path::PathBuf;
use std::sync::OnceLock;

use sf_asset_check::{Checker, Status};
use sf_model_gen::v6::structures::ruin::{self, STEMS};
use sf_render::glb::{self, AxisConvention};

/// `(file, length, FNV-1a 64)`, from `cargo run -p sf_model_gen -- --set v6 --only rubble`.
const PINS: [(&str, usize, u64); 12] = [
    ("neutral_rubble_1x1.glb", 299900, 0x0c72_c64a_0d45_c7e4),
    (
        "neutral_rubble_1x1_basecolor.png",
        695254,
        0x3836_4727_a6c0_0bd6,
    ),
    ("neutral_rubble_2x2.glb", 296320, 0x7a64_dd4e_e27a_a698),
    (
        "neutral_rubble_2x2_basecolor.png",
        802863,
        0x62e3_7eea_ea1c_515f,
    ),
    ("neutral_rubble_2x3.glb", 294560, 0x29d9_8247_1081_2e42),
    (
        "neutral_rubble_2x3_basecolor.png",
        832986,
        0x751b_95c3_fba5_0aed,
    ),
    ("neutral_rubble_3x4.glb", 288576, 0x5972_c91f_cf82_5cfd),
    (
        "neutral_rubble_3x4_basecolor.png",
        953699,
        0xbd8a_78a3_4de7_2ce6,
    ),
    ("neutral_rubble_4x4.glb", 301524, 0x23d7_35c4_22f6_241b),
    (
        "neutral_rubble_4x4_basecolor.png",
        1000025,
        0x52a3_4e00_65fb_6873,
    ),
    ("neutral_rubble_4x5.glb", 303884, 0x5628_5c9b_ca49_f953),
    (
        "neutral_rubble_4x5_basecolor.png",
        1012464,
        0xb728_0a34_a129_c4e7,
    ),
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

fn fresh() -> &'static Vec<(String, Vec<u8>)> {
    static V: OnceLock<Vec<(String, Vec<u8>)>> = OnceLock::new();
    V.get_or_init(ruin::files)
}

/// Catches: a number or a recipe changed without writing the files again, or the other way round.
#[test]
fn the_committed_files_are_what_a_fresh_run_writes_and_are_pinned() {
    assert_eq!(fresh().len(), PINS.len());
    let mut wrong = Vec::new();
    for ((name, bytes), (want, len, hash)) in fresh().iter().zip(PINS) {
        assert_eq!(name, want);
        println!("(\"{name}\", {}, {:#018x}),", bytes.len(), fnv1a(bytes));
        let on_disk = std::fs::read(assets().join("set_v6").join(name)).unwrap();
        if on_disk != *bytes || (bytes.len(), fnv1a(bytes)) != (len, hash) {
            wrong.push(name);
        }
    }
    assert!(
        wrong.is_empty(),
        "out of date: {wrong:?}: cargo run -p sf_model_gen -- --set v6 --only rubble"
    );
}

/// Catches: anything in the recipe or the paint that differs from run to run (a clock, the order of a hash map).
#[test]
fn two_runs_give_the_same_bytes() {
    assert!(ruin::files() == *fresh());
}

/// Catches: a budget overrun, a missing level or image, a team mask, an image of another size.
#[test]
fn every_file_passes_the_checker_with_no_finding() {
    for stem in STEMS {
        let path = assets().join(format!("set_v6/{stem}.glb"));
        let r = Checker::embedded().check_path(&path);
        assert_eq!(r.status(), Status::Pass, "{stem}: {:#?}", r.findings);
        assert!(r.findings.is_empty(), "{stem}: {:#?}", r.findings);
        let f = r.facts;
        assert_eq!(f.budget, Some([1500, 500, 150]), "{stem}: decor");
        assert_eq!((f.materials, f.textures, f.texture_side), (1, 1, 1024));
        assert_eq!(f.mask_share, None, "{stem}: rubble has no player colour");
    }
}

/// Catches: a texel with alpha under 255 (the engine would lay the player colour over it), and an anchor lost on the
/// way into the file.
#[test]
fn the_engine_loads_every_heap_with_its_fires_and_without_a_mask() {
    for (stem, fires) in STEMS.iter().zip([1, 2, 3, 3, 4, 5]) {
        let path = assets().join(format!("set_v6/{stem}.glb"));
        let m = glb::load_glb_file(&path, &AxisConvention::ENGINE).unwrap();
        assert_eq!(m.levels.len(), 3, "{stem}");
        for (n, l) in m.levels.iter().enumerate() {
            for kind in ["fx_fire", "fx_smoke"] {
                let of_kind = l.anchors.iter().filter(|a| a.name.starts_with(kind));
                assert_eq!(of_kind.count(), fires, "{stem} LOD{n} {kind}");
            }
            for p in &l.parts {
                let t = p.mesh.texture.as_ref().expect("textured");
                assert!(!t.has_mask() && !t.has_alpha(), "{stem} LOD{n}");
            }
        }
    }
}

/// Catches: a footprint of `wrecks.ron` pointed back at set v5, or a new heap nobody draws.
#[test]
fn wrecks_ron_names_every_heap_for_its_footprint() {
    let text = std::fs::read_to_string(assets().join("config/wrecks.ron")).unwrap();
    for (stem, at) in STEMS
        .iter()
        .zip(["(1, 1)", "(2, 2)", "(2, 3)", "(3, 4)", "(4, 4)", "(4, 5)"])
    {
        let row = format!("(footprint: {at}, model: \"set_v6/{stem}.glb\")");
        assert!(text.contains(&row), "{row}");
    }
}
