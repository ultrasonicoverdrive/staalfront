//! The Rust-painted proof tank (WP11.12a), `assets/source/vehicles_rust/meridian_heavy_tank_painted.glb`
//! made by `cargo run -p sf_model_gen -- --painted`, judged by the checker: PASS with no finding at all
//! (the `team-mask` and `team-mask-top` rules included), the set v5 triangle counts, one material,
//! one 512 px texture, and the file pinned by length and FNV-1a 64 (integer maths, so the same on
//! every CI system).

use std::path::PathBuf;

use sf_asset_check::{Checker, Status};

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/source/vehicles_rust/meridian_heavy_tank_painted.glb")
}

#[test]
fn the_painted_tank_passes_the_checker_with_no_finding() {
    let report = Checker::embedded().check_path(&path());
    assert_eq!(report.status(), Status::Pass, "{:#?}", report.findings);
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
}

#[test]
fn the_painted_tank_has_the_measured_counts() {
    let f = Checker::embedded().check_path(&path()).facts;
    // The set v5 geometry, untouched.
    assert_eq!(f.triangles, vec![1936, 476, 132]);
    assert_eq!(f.materials, 1);
    assert_eq!(f.textures, 1);
    assert_eq!(f.texture_side, 512);
    // No `team` material: the player colour is the mask in the texture (bands that face up).
    let share = f.mask_share.expect("the texture carries a team mask");
    println!("mask share {share}");
    assert!((0.17..=0.18).contains(&share), "{share}"); // measured 17.7 % (round 1: 5.2 %)
    let top: Vec<f64> = f
        .mask_top_share
        .iter()
        .map(|s| s.expect("top share"))
        .collect();
    println!("top shares {top:?}");
    assert_eq!(top.len(), 3);
    for (n, s) in top.iter().enumerate() {
        assert!((0.36..=0.40).contains(s), "LOD{n}: {s}"); // measured 37.2 / 38.0 / 38.6 % (round 1: 22.3 / 23.8 / 23.6 %; the checker allows 40)
    }
    let (lo, hi) = f.bounds.expect("bounds");
    assert!(lo.y.abs() < 0.05, "{lo}");
    assert!(hi.x - lo.x > hi.z - lo.z, "longer along X than Z");
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// When the painter or `model_paint.ron` changes, this fails until the file, the pin here, the pin
/// in `tools/sf_model_gen/tests/paint.rs` and `docs/pipeline/rust_painter.md` are updated together.
#[test]
fn the_committed_file_is_the_one_the_docs_name() {
    let bytes = std::fs::read(path()).unwrap();
    assert_eq!(bytes.len(), 489_696);
    assert_eq!(fnv1a(&bytes), 0xd147_3db3_8fd4_2a27);
}
