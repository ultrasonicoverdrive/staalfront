//! The textured tank of the vehicle pipeline spike (WP11.8-0, `assets/source/vehicles/meridian_heavy_tank.glb`,
//! made by `tools/vehicles/build_vehicle.py`) through the engine loader: three levels with the node tree
//! `hull` -> `turret` -> `barrel`, one shared 512 px base-colour texture with a team mask, the turret a yaw
//! joint and the barrel a pitch joint, and the anchors of the conventions in the order of the node walk (the turret subtree first, so the muzzles lead).
//! CPU only.

use std::path::PathBuf;
use std::sync::Arc;

use sf_render::glb::{self, AxisConvention, LoadedModel};
use sf_render::mesh::MeshData;
use sf_render::model::Joint;
use sf_render::texture;

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/source/vehicles/meridian_heavy_tank.glb")
}

fn load() -> LoadedModel {
    glb::load_glb_file(&path(), &AxisConvention::ENGINE)
        .unwrap_or_else(|e| panic!("{}: {e}", path().display()))
}

#[test]
fn the_spike_tank_has_three_levels_with_the_vehicle_node_tree() {
    let m = load();
    assert_eq!(m.name, "meridian_heavy_tank");
    assert_eq!(m.levels.len(), 3);
    for (n, level) in m.levels.iter().enumerate() {
        let names: Vec<&str> = level.parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["hull", "turret", "barrel"], "LOD{n}");
        assert_eq!(level.parts[0].parent, None, "LOD{n}");
        assert_eq!(level.parts[1].parent, Some(0), "LOD{n}");
        assert_eq!(level.parts[2].parent, Some(1), "LOD{n}");
        assert_eq!(level.parts[1].joint, Joint::Yaw, "LOD{n}: the turret yaws");
        assert_eq!(
            level.parts[2].joint,
            Joint::Pitch,
            "LOD{n}: the barrel pitches"
        );
    }
}

#[test]
fn every_part_of_every_level_shares_one_512_texture_with_a_team_mask() {
    let m = load();
    let first: Arc<_> = m.levels[0].parts[0]
        .mesh
        .texture
        .clone()
        .expect("the hull is textured");
    assert_eq!((first.width(), first.height()), (512, 512));
    assert!(first.has_mask(), "the stripes are the team mask");
    for (n, level) in m.levels.iter().enumerate() {
        for part in &level.parts {
            let t = part.mesh.texture.as_deref().unwrap_or_else(|| {
                panic!("LOD{n} {}: no texture", part.name);
            });
            assert_eq!(t, &*first, "LOD{n} {}: another image", part.name);
        }
    }
}

#[test]
fn the_anchors_are_where_the_conventions_put_them_in_the_order_of_the_file() {
    let m = load();
    for (n, level) in m.levels.iter().enumerate() {
        let names: Vec<&str> = level.anchors.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "muzzle_l",
                "muzzle_r",
                "fx_smoke_1",
                "fx_smoke_2",
                "fx_fire_1",
                "fx_fire_2"
            ],
            "LOD{n}"
        );
        // The muzzles hang under the barrel, the smoke and fire anchors under the hull.
        for a in &level.anchors {
            let want = if a.name.starts_with("muzzle") {
                Some(2)
            } else {
                Some(0)
            };
            assert_eq!(a.parent, want, "LOD{n} {}", a.name);
        }
    }
    // The twin barrels: the muzzles are 0.76 m apart, left (-Z) first, 1.86 m in front of the pivot.
    let muzzle = |name: &str| {
        m.levels[0]
            .anchors
            .iter()
            .find(|a| a.name == name)
            .unwrap()
            .local
            .w_axis
            .truncate()
    };
    let (l, r) = (muzzle("muzzle_l"), muzzle("muzzle_r"));
    assert!(
        (l.x - 1.86).abs() < 1e-5 && (r.x - 1.86).abs() < 1e-5,
        "{l} {r}"
    );
    assert!(
        (l.z + 0.38).abs() < 1e-5 && (r.z - 0.38).abs() < 1e-5,
        "{l} {r}"
    );
}

fn all_meshes(m: &LoadedModel) -> Vec<MeshData> {
    m.levels
        .iter()
        .flat_map(|l| l.parts.iter().map(|p| p.mesh.clone()))
        .collect()
}

/// The 512 px image with its full mip chain: (512^2 + 256^2 + ... + 1) texels of 4 bytes. WP11.8-0 measures
/// 1024 beside it: 5,592,404 bytes (`docs/pipeline/vehicles.md`).
const BYTES_512: u64 = 1_398_100;

#[test]
fn the_three_levels_count_the_one_texture_once_in_the_budget_arithmetic() {
    let m = load();
    assert_eq!(texture::texture_bytes(&all_meshes(&m)), BYTES_512);
}
