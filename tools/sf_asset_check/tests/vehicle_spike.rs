//! The tank of the vehicle pipeline spike (WP11.8-0), `assets/source/vehicles/meridian_heavy_tank.glb`,
//! judged by the checker: PASS with no finding at all (no `team-mask` warning), 4000/1200/300 triangles
//! at most, one material, one 512 px texture, the team mask inside its band, the vehicle nodes.

use std::path::PathBuf;

use sf_asset_check::{Checker, Status};

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/source/vehicles/meridian_heavy_tank.glb")
}

#[test]
fn the_spike_tank_passes_the_checker_with_no_finding() {
    let report = Checker::embedded().check_path(&path());
    assert_eq!(report.status(), Status::Pass, "{:#?}", report.findings);
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
}

#[test]
fn the_spike_tank_has_the_measured_counts() {
    let f = Checker::embedded().check_path(&path()).facts;
    assert_eq!(f.triangles, vec![3080, 880, 240]);
    assert_eq!(f.budget, Some([4000, 1200, 300]));
    assert_eq!(f.materials, 1);
    assert_eq!(f.textures, 1);
    assert_eq!(f.texture_side, 512);
    // No `team` material: the player colour is the mask in the texture, inside its 3 to 25 % band.
    let share = f.mask_share.expect("the texture carries a team mask");
    assert!((0.03..=0.25).contains(&share), "{share}");
    let (lo, hi) = f.bounds.expect("bounds");
    // Front +X, ground at Y = 0, inside the 6 m footprint of size 1.5 cells (unit_defs.ron kind 20).
    assert!(lo.y.abs() < 0.05, "{lo}");
    assert!(hi.x - lo.x <= 6.1, "{}", hi.x - lo.x);
    assert!(hi.x - lo.x > hi.z - lo.z, "longer along X than Z");
}
