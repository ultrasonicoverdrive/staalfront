//! The engine reads the detail image of the painter's test asset (WP11.11h engine with the painter of
//! #240, join J2): `assets/source/vehicles_rust/meridian_heavy_tank_v6_detail.glb` loads with a
//! `MeshData::detail` on its textured parts, and the same tank without the image loads with none.

use sf_render::glb::{self, AxisConvention};
use std::path::PathBuf;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn detailed_parts(rel: &str) -> (usize, usize) {
    let model = glb::load_glb_file(&assets().join(rel), &AxisConvention::ENGINE)
        .unwrap_or_else(|e| panic!("{rel}: {e}"));
    let level0 = &model.levels[0];
    let textured = level0
        .parts
        .iter()
        .filter(|p| p.mesh.texture.is_some())
        .count();
    let detailed = level0
        .parts
        .iter()
        .filter(|p| p.mesh.detail.is_some())
        .count();
    (textured, detailed)
}

#[test]
fn the_painters_detail_test_asset_loads_with_its_detail_image() {
    let (textured, detailed) =
        detailed_parts("source/vehicles_rust/meridian_heavy_tank_v6_detail.glb");
    assert!(textured > 0, "the test asset is textured");
    assert_eq!(
        detailed, textured,
        "every textured part carries the detail image"
    );
    let (textured, detailed) = detailed_parts("set_v6/meridian_heavy_tank.glb");
    assert!(textured > 0);
    assert_eq!(detailed, 0, "the shipped tank has no detail image");
}
