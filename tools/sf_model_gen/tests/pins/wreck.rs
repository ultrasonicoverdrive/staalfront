//! WP11.12n-2 and WP11.12n-5: the files of the burnt-out heavy and light tanks. Each is what a fresh run writes, pinned by length and FNV-1a
//! 64, passes the checker with no finding and loads through the engine with the parts a pose needs and no team mask.

use std::path::PathBuf;
use std::sync::OnceLock;

use sf_asset_check::{Checker, Status};
use sf_model_gen::Vehicle;
use sf_model_gen::v6::wreck::{self, STEMS};
use sf_render::glb::{self, AxisConvention};

/// `(stem, length, FNV-1a 64)`, from `cargo run -p sf_model_gen -- --set v6 --only wrecks`.
const PINS: [(&str, usize, u64); 14] = [
    ("meridian_wreck_heavy_tank", 827224, 0xa1ae_1ae6_c172_5649),
    ("veyran_wreck_heavy_tank", 795312, 0xfc4a_b5c6_70f9_0585),
    ("meridian_wreck_light_tank", 735164, 0x4983_8dd4_18b3_e670),
    ("veyran_wreck_light_tank", 719228, 0x1c07_bf45_81f2_4d07),
    (
        "meridian_wreck_siege_artillery",
        811724,
        0x1276_07f8_236a_0045,
    ),
    (
        "veyran_wreck_siege_artillery",
        801324,
        0xbac9_b0df_5a54_bf76,
    ),
    ("meridian_wreck_harvester", 750988, 0xff1d_4e2d_2028_b3a1),
    ("veyran_wreck_harvester", 729284, 0x7a11_8c8f_3fd7_3dbd),
    (
        "meridian_wreck_light_transport",
        589308,
        0x3e74_bd5f_17f6_c124,
    ),
    (
        "meridian_wreck_amphibious_transport",
        664408,
        0x7c4d_057c_c722_c554,
    ),
    ("meridian_wreck_repair_truck", 665412, 0xc77c_ede3_87a9_c730),
    ("veyran_wreck_repair_truck", 652528, 0x87e9_3ad2_4a92_4793),
    (
        "veyran_wreck_transport_truck",
        714720,
        0x61a9_c401_37e4_7b9c,
    ),
    ("neutral_wreck_supply_truck", 609468, 0xa2b3_f642_5eea_d475),
];

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn committed(stem: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/set_v6")
        .join(format!("{stem}.glb"));
    std::fs::read(path).unwrap_or_else(|e| panic!("{stem}: {e}"))
}

fn fresh() -> &'static [Vehicle] {
    static V: OnceLock<Vec<Vehicle>> = OnceLock::new();
    V.get_or_init(wreck::vehicles)
}

#[test]
fn the_committed_files_are_what_a_fresh_run_writes_and_are_pinned() {
    assert_eq!(fresh().len(), PINS.len());
    for (v, (stem, len, hash)) in fresh().iter().zip(PINS) {
        assert_eq!(v.model.stem, stem);
        let bytes = committed(stem);
        println!("(\"{stem}\", {}, {:#018x}),", bytes.len(), fnv1a(&bytes));
        assert!(
            bytes == v.painted.glb,
            "{stem}: out of date: cargo run -p sf_model_gen -- --set v6 --only wrecks"
        );
        assert_eq!((bytes.len(), fnv1a(&bytes)), (len, hash), "{stem}");
    }
}

#[test]
fn two_runs_give_the_same_bytes() {
    let files = wreck::files();
    assert_eq!(files.len(), STEMS.len());
    for (v, again) in fresh().iter().zip(files) {
        assert_eq!(again.0, format!("{}.glb", v.model.stem));
        assert!(again.1 == v.painted.glb, "{}", v.model.stem);
    }
}

#[test]
fn every_file_passes_the_checker_with_no_finding() {
    let checker = Checker::embedded();
    for (stem, v) in STEMS.iter().zip(fresh()) {
        let r = checker.check_bytes(&format!("{stem}.glb"), &committed(stem));
        assert_eq!(r.status(), Status::Pass, "{stem}: {:#?}", r.findings);
        assert!(r.findings.is_empty(), "{stem}: {:#?}", r.findings);
        let f = r.facts;
        assert_eq!(f.budget, Some([4000, 1200, 300]), "{stem}");
        let built: Vec<u32> = v.model.triangles().iter().map(|&t| t as u32).collect();
        assert_eq!(f.triangles, built, "{stem}");
        assert_eq!((f.materials, f.textures, f.texture_side), (1, 1, 512));
        assert_eq!(f.mask_share, None, "{stem}: a wreck has no player colour");
    }
}

#[test]
fn the_engine_loads_the_parts_a_pose_needs() {
    for stem in STEMS {
        let m = glb::load_glb(&committed(stem), &AxisConvention::ENGINE).unwrap();
        assert_eq!(m.levels.len(), 3, "{stem}");
        for (n, l) in m.levels.iter().enumerate() {
            let parts: Vec<(&str, Option<usize>)> = l
                .parts
                .iter()
                .map(|p| (p.name.as_str(), p.parent))
                .collect();
            // The harvester has no turret.
            let turret = !stem.ends_with("harvester")
                && !sf_model_gen::v6::wreck::wheeled::STEMS.contains(&stem);
            let want: &[(&str, Option<usize>)] = if turret {
                &[("hull", None), ("turret", Some(0)), ("barrel", Some(1))]
            } else {
                &[("hull", None)]
            };
            assert_eq!(parts, want, "{stem} LOD{n}");
            let mut anchors: Vec<(&str, Option<usize>)> = l
                .anchors
                .iter()
                .map(|a| (a.name.as_str(), a.parent))
                .collect();
            anchors.sort_unstable();
            assert_eq!(
                anchors,
                [
                    ("fx_fire_engine", Some(0)),
                    ("fx_fire_turret", Some(usize::from(turret))),
                    ("fx_smoke_0", Some(0)),
                ],
                "{stem} LOD{n}"
            );
            for p in &l.parts {
                let t = p.mesh.texture.as_ref().expect("textured");
                assert!(!t.has_mask() && !t.has_alpha(), "{stem} LOD{n} {}", p.name);
            }
        }
    }
}
