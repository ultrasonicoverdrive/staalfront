//! WP11.19b: the eight files of the bridge kit in `assets/set_v6` (`neutral_bridge_*.glb`, built by `src/v6/bridge/` from
//! `assets/design/bridge_v6.ron`): every committed file is what a fresh run writes, the engine pack lists them, the checker
//! finds nothing but known warnings, every file has its licence line, and the folder holds exactly these eight.
//! The geometry rules are in `tests/fast/bridge_kit.rs`. Every file is also pinned by length and FNV-1a 64 (`PINS`;
//! integer maths, the same bytes on Linux and Windows CI), so a changed look cannot pass as "equal to a fresh run".

use std::path::PathBuf;

use sf_asset_check::{Checker, Severity, Status};
use sf_model_gen::v6::bridge::{self, STEMS};

/// `(stem, length, FNV-1a 64)` of every file, from `cargo run -p sf_model_gen -- --set v6 --only bridge`.
const PINS: [(&str, usize, u64); 8] = [
    ("neutral_bridge_float_end", 375228, 0xa0281b5630209d0d),
    ("neutral_bridge_ramp_cheek", 204128, 0x10478dbac302624d),
    ("neutral_bridge_side", 395164, 0x48ec237173750e53),
    (
        "neutral_bridge_side_corner_inner",
        58964,
        0x83b63d9f6234c55f,
    ),
    (
        "neutral_bridge_side_corner_outer",
        101688,
        0x3cf9911cf79df2a7,
    ),
    ("neutral_bridge_side_gap", 414924, 0x5f180ff39aba77b9),
    ("neutral_bridge_side_patched", 419404, 0x8f630d0d68e35ec0),
    ("neutral_bridge_side_slack", 391552, 0xf7d1253796472b5e),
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
fn the_committed_files_are_what_a_fresh_run_writes() {
    let fresh = bridge::files();
    assert_eq!(fresh.len(), STEMS.len());
    for ((name, bytes), stem) in fresh.iter().zip(STEMS) {
        assert_eq!(name, &format!("{stem}.glb"));
        let committed = std::fs::read(assets().join("set_v6").join(name))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            &committed == bytes,
            "{name}: the committed file differs from a fresh run"
        );
    }
    let mut sorted: Vec<&str> = STEMS.to_vec();
    sorted.sort_unstable();
    assert_eq!(sorted, PINS.iter().map(|p| p.0).collect::<Vec<_>>());
    for (name, bytes) in &fresh {
        let (_, len, hash) = PINS
            .iter()
            .find(|p| format!("{}.glb", p.0) == *name)
            .unwrap();
        assert_eq!(bytes.len(), *len, "{name}: length");
        assert_eq!(fnv1a(bytes), *hash, "{name}: hash");
    }
    let on_disk = std::fs::read_dir(assets().join("set_v6"))
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("neutral_bridge_")
        })
        .count();
    assert_eq!(on_disk, 8);
}

#[test]
fn the_pack_lists_the_files_and_each_has_a_licence_line() {
    let file: sf_render::glb::PackFile = ron::from_str(&read("config/models.ron")).unwrap();
    let spec = file.packs.get("set_v6").unwrap();
    let listed: Vec<&str> = spec
        .models
        .iter()
        .map(|m| m.file.as_str())
        .filter(|f| f.starts_with("neutral_bridge_"))
        .collect();
    let want: Vec<String> = STEMS.iter().map(|s| format!("{s}.glb")).collect();
    assert_eq!(listed, want.iter().map(String::as_str).collect::<Vec<_>>());
    let licences = read("LICENSES.md");
    for s in STEMS {
        assert!(
            licences.contains(&format!("`set_v6/{s}.glb`")),
            "{s}: no licence line"
        );
    }
    assert!(licences.contains("`design/bridge_v6.ron`"));
}

/// The checker finds nothing that fails; the warnings it gives are of two kinds only: `origin` (the float's origin is
/// at the deck edge, not under its middle, on purpose) and `lod-size` (a coarser level is a little fatter).
#[test]
fn every_file_passes_the_checker_with_only_known_warnings() {
    let checker = Checker::embedded();
    for stem in STEMS {
        let path = assets().join("set_v6").join(format!("{stem}.glb"));
        let r = checker.check_path(&path);
        assert_ne!(r.status(), Status::Fail, "{stem}: {:#?}", r.findings);
        for f in &r.findings {
            assert_eq!(f.severity, Severity::Warn, "{stem}: {f:?}");
            assert!(["origin", "lod-size"].contains(&f.rule), "{stem}: {f:?}");
        }
    }
}
