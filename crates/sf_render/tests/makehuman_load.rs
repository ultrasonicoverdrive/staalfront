//! The MakeHuman soldier (WP11.7d-0, `assets/source/makehuman/meridian_rifleman.glb`, made by
//! `tools/makehuman/build_soldier.py`) through the engine loader: it is not refused, every level
//! is one skinned, textured part, the texture carries a team mask, and the skeleton is the 53
//! joints of the MPFB2 `game_engine` rig.

use std::path::PathBuf;

use sf_render::glb::{self, AxisConvention};

#[test]
fn the_makehuman_soldier_loads_on_the_skinned_path() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/source/makehuman/meridian_rifleman.glb");
    let m = glb::load_glb_file(&path, &AxisConvention::ENGINE)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(m.levels.len(), 3);
    for (n, level) in m.levels.iter().enumerate() {
        let skinned: Vec<_> = level
            .parts
            .iter()
            .filter(|p| !p.mesh.skin.is_empty())
            .collect();
        assert_eq!(skinned.len(), 1, "LOD{n}: one skinned part");
        let mesh = &skinned[0].mesh;
        assert_eq!(mesh.skin.len(), mesh.vertices.len(), "LOD{n}");
        let texture = mesh.texture.as_deref().expect("textured");
        assert!(texture.has_mask(), "LOD{n}: the shirt is the team mask");
        let anim = mesh.animation.as_deref().expect("baked skeleton");
        assert_eq!(anim.joints, 53, "LOD{n}");
    }
}
