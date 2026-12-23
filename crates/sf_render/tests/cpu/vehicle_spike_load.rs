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

fn all_meshes(m: &LoadedModel) -> Vec<std::sync::Arc<MeshData>> {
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

/// Texels that the UVs of some part of some level cover, as the sampler reads them (centre inside the
/// triangle), grown by one texel so a texel on a chart edge is not asked about.
fn covered_texels(m: &LoadedModel, side: usize) -> Vec<bool> {
    let mut cov = vec![false; side * side];
    let s = side as f64;
    for mesh in all_meshes(m) {
        for tri in mesh.indices.chunks_exact(3) {
            let p = [tri[0], tri[1], tri[2]].map(|i| {
                let uv = mesh.uvs[i as usize];
                (f64::from(uv[0]) * s, f64::from(uv[1]) * s)
            });
            let area =
                (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
            if area.abs() < 1e-9 {
                continue;
            }
            let lo = |f: fn(&(f64, f64)) -> f64| p.iter().map(f).fold(f64::MAX, f64::min);
            let hi = |f: fn(&(f64, f64)) -> f64| p.iter().map(f).fold(f64::MIN, f64::max);
            let (x0, x1) = (
                lo(|q| q.0).floor().max(0.0) as usize,
                (hi(|q| q.0).ceil() as usize).min(side - 1),
            );
            let (y0, y1) = (
                lo(|q| q.1).floor().max(0.0) as usize,
                (hi(|q| q.1).ceil() as usize).min(side - 1),
            );
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let (cx, cy) = (x as f64 + 0.5, y as f64 + 0.5);
                    let e = |a: (f64, f64), b: (f64, f64)| {
                        (b.0 - a.0) * (cy - a.1) - (b.1 - a.1) * (cx - a.0)
                    };
                    let w = [e(p[1], p[2]), e(p[2], p[0]), e(p[0], p[1])];
                    let sign = area.signum();
                    if w.iter().all(|v| v * sign >= -1e-3 * area.abs().sqrt()) {
                        cov[y * side + x] = true;
                    }
                }
            }
        }
    }
    let mut grown = cov.clone();
    for y in 0..side {
        for x in 0..side {
            if cov[y * side + x] {
                for dy in y.saturating_sub(1)..=(y + 1).min(side - 1) {
                    for dx in x.saturating_sub(1)..=(x + 1).min(side - 1) {
                        grown[dy * side + dx] = true;
                    }
                }
            }
        }
    }
    grown
}

#[test]
fn no_texel_outside_the_charts_is_team_mask_so_the_mips_do_not_leak_it() {
    let m = load();
    let t = m.levels[0].parts[0].mesh.texture.clone().unwrap();
    let side = t.width() as usize;
    let cov = covered_texels(&m, side);
    let rgba = t.rgba();
    let outside: Vec<usize> = (0..side * side).filter(|&i| !cov[i]).collect();
    assert!(
        outside.len() > side * side / 4,
        "the atlas has unused room: {}",
        outside.len()
    );
    let bad = outside.iter().filter(|&&i| rgba[i * 4 + 3] != 255).count();
    assert_eq!(bad, 0, "{bad} unused texels have alpha below 255");
    // And so the coarse levels the 30 px game view samples hold the mask only where the bands are: at
    // mips 3 to 5 (64 to 16 px) at most 2.5 % of the texels are more than half mask (measured 78 of 4096,
    // 2 of 1024 and 0 of 256). With transparent black in the unused room (over a quarter of the atlas)
    // that share would be far higher. Single texels where a band fills the footprint stay strongly
    // masked (worst 91 % at mip 3), as they should.
    let chain = t.mip_chain();
    for (n, level) in chain.iter().enumerate().take(6).skip(3) {
        let texels = level.rgba.len() / 4;
        let masked = level.rgba.chunks_exact(4).filter(|p| p[3] < 128).count();
        assert!(
            masked * 1000 <= texels * 25,
            "mip {n}: {masked} of {texels} texels are more than half mask"
        );
    }
}
