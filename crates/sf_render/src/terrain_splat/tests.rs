//! Unit tests for `terrain_splat` (WP11.11j1).

use super::*;
use std::path::PathBuf;

fn assets_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

#[test]
fn shipped_manifest_and_tiles_load_cleanly() {
    let set = SplatSet::load(&assets_root(), SPLAT_MANIFEST_PATH).expect("shipped splat set");
    assert_eq!(set.side, 512);
    assert!((set.tile_m - 4.0).abs() < 1e-6);
    assert_eq!(set.mip_count(), 10);
    for (i, &want) in LAYER_NAMES.iter().enumerate() {
        assert_eq!(set.layers[i].name, want);
        assert_eq!(set.layers[i].albedo.width(), 512);
        assert_eq!(set.layers[i].nr.width(), 512);
    }
    // 512^2 * 4 * (1 + 1/4 + ... + 1/512^2) = 1,398,100 B per layer.
    // 5 layers, the ore ground (WP11.11j4a), the road and the rock (WP11.18c3), the deck (WP11.18c4) * 2 arrays = 25,165,800 B.
    assert_eq!(set.gpu_bytes(), 25_165_800);
    let names: Vec<&str> = set.array_layers().map(|l| l.name.as_str()).collect();
    assert_eq!(names[..SPLAT_LAYERS], LAYER_NAMES);
    assert_eq!(
        names[SPLAT_LAYERS..],
        ["ore", "road", "rock", "deck"],
        "the grounds and the deck are the last layers"
    );
    assert_eq!(set.deck_layer(), Some(8));
    assert_eq!([0, 1, 2].map(|g| set.ground_layer(g)), [5, 6, 7].map(Some));
    // A set without one of them has no gap: the next ones move up.
    let without = SplatSet { ore: None, ..set };
    assert_eq!(without.gpu_bytes(), 22_369_600);
    assert_eq!(without.deck_layer(), Some(7));
    assert_eq!(
        [0, 1, 2].map(|g| without.ground_layer(g)),
        [None, Some(5), Some(6)]
    );
}

#[test]
fn manifest_rejects_bad_order_count_and_paths() {
    let shipped =
        std::fs::read_to_string(assets_root().join(SPLAT_MANIFEST_PATH)).expect("manifest");
    assert!(SplatManifest::from_ron(&shipped).is_ok());
    let swapped = shipped
        .replacen("grass_dry", "__TMP__", 1)
        .replacen("mud", "grass_dry", 1)
        .replacen("__TMP__", "mud", 1);
    assert!(SplatManifest::from_ron(&swapped).is_err());
    let bad_path = shipped.replacen("grass_green_albedo.png", "../grass_green_albedo.png", 1);
    assert!(SplatManifest::from_ron(&bad_path).is_err());
    let abs_path = shipped.replacen("grass_green_albedo.png", "/grass_green_albedo.png", 1);
    assert!(SplatManifest::from_ron(&abs_path).is_err());
    #[cfg(windows)]
    {
        let drive_rel = shipped.replacen("grass_green_albedo.png", "C:grass_green_albedo.png", 1);
        assert!(SplatManifest::from_ron(&drive_rel).is_err());
    }
    // The ore ground (WP11.11j4a): its own name, paths under the same rule, and it may be missing.
    let named = shipped.replacen("name: \"ore\"", "name: \"gold\"", 1);
    assert_ne!(named, shipped);
    assert!(SplatManifest::from_ron(&named).is_err());
    for file in ["ore_albedo.png", "ore_nr.png"] {
        let bad = shipped.replacen(file, &format!("../{file}"), 1);
        assert_ne!(bad, shipped);
        assert!(SplatManifest::from_ron(&bad).is_err(), "{file}");
    }
    let at = shipped.find("    ore: (").unwrap();
    let none = SplatManifest::from_ron(&format!("{})", &shipped[..at])).unwrap();
    assert!(none.ore.is_none());
    let bad_side = shipped.replacen("side: 512", "side: 300", 1);
    assert!(SplatManifest::from_ron(&bad_side).is_err());
    let zero_tile = shipped.replacen("tile_mm: 4000", "tile_mm: 0", 1);
    assert!(SplatManifest::from_ron(&zero_tile).is_err());
    // Drop the last layer entry so layers.len() != 5.
    let mut parsed: SplatManifest = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(&shipped)
        .unwrap();
    parsed.layers.pop();
    assert!(parsed.validate().is_err());
}

#[test]
fn nr_decode_and_encode_have_zero_bias_at_flat_and_extremes() {
    assert_eq!(decode_nr_component(128), 0.0);
    assert_eq!(decode_nr_component(1), -1.0);
    assert_eq!(decode_nr_component(255), 1.0);
    assert_eq!(decode_nr_normal(128, 128), [0.0, 0.0, 1.0]);
    assert_eq!(encode_nr_component(0.0), 128);
    assert_eq!(encode_nr_component(-1.0), 1);
    assert_eq!(encode_nr_component(1.0), 255);
}

#[test]
fn nr_mips_stay_linear_and_roughen_bumpy_normals() {
    // Checkerboard of strongly tilted X normals (+0.8 / -0.8) with low roughness 0.2.
    let mut bumpy = Vec::with_capacity(8 * 8 * 4);
    for y in 0..8 {
        for x in 0..8 {
            let r = if (x + y) % 2 == 0 {
                encode_nr_component(0.8)
            } else {
                encode_nr_component(-0.8)
            };
            bumpy.extend_from_slice(&[r, 128, 51, 0]);
        }
    }
    let tex = DetailTexture::from_rgba(8, 8, bumpy).unwrap();
    let chain = nr_mip_chain(&tex);
    assert_eq!(chain.len(), 4);
    assert_eq!(chain[0].rgba[2], 51);
    assert!(
        chain[1].rgba[2] > 120,
        "bumpy mip roughness must rise via Toksvig: {}",
        chain[1].rgba[2]
    );
    assert_eq!(chain[1].rgba[0], 128, "average normal stays straight up");
    assert_eq!(chain[1].rgba[1], 128, "average normal stays straight up");

    // Flat surface keeps roughness and exact 128 normal with zero bias across all mips.
    let flat = DetailTexture::from_rgba(8, 8, [128, 128, 120, 0].repeat(64)).unwrap();
    for level in nr_mip_chain(&flat) {
        for px in level.rgba.chunks_exact(4) {
            assert_eq!(px, [128, 128, 120, 0]);
        }
    }
}

#[test]
fn rectangular_linear_mips_preserve_sum_at_most_255() {
    // Worst-case rounding pattern that would overflow to 257 with round-half-up.
    let rgba = vec![
        10, 10, 10, 225, 10, 10, 10, 225, 11, 11, 11, 222, 11, 11, 11, 222,
    ];
    let mips = rgba8_linear_mips(4, 1, &rgba);
    assert_eq!(mips.len(), 3);
    assert_eq!((mips[0].width, mips[0].height), (4, 1));
    assert_eq!((mips[1].width, mips[1].height), (2, 1));
    assert_eq!((mips[2].width, mips[2].height), (1, 1));
    for level in &mips {
        for px in level.rgba.chunks_exact(4) {
            let sum: u32 = px.iter().map(|&c| u32::from(c)).sum();
            assert!(sum <= 255, "sum overflowed 255: {px:?} ({sum})");
        }
    }

    // Non-square 8x4 chain runs down to 1x1.
    let rect = [40u8, 50, 60, 70].repeat(32);
    let mips = rgba8_linear_mips(8, 4, &rect);
    assert_eq!(mips.len(), 4);
    assert_eq!((mips[3].width, mips[3].height), (1, 1));
    assert_eq!(mips[3].rgba, [40, 50, 60, 70]);

    // Odd dimensions (5x3) downsample via floor 2x2 blocks down to 1x1 without overflowing 255.
    let odd = [10u8, 20, 30, 195].repeat(5 * 3);
    let mips = rgba8_linear_mips(5, 3, &odd);
    assert_eq!(mips.len(), 3);
    assert_eq!((mips[0].width, mips[0].height), (5, 3));
    assert_eq!((mips[1].width, mips[1].height), (2, 1));
    assert_eq!((mips[2].width, mips[2].height), (1, 1));
    for level in &mips {
        for px in level.rgba.chunks_exact(4) {
            let sum: u32 = px.iter().map(|&c| u32::from(c)).sum();
            assert!(sum <= 255, "odd mip sum overflowed 255: {px:?} ({sum})");
        }
    }
}

#[test]
fn height_blend_is_continuous_and_favours_raised_features() {
    let eps = WEIGHT_EPS;
    let below = height_blend(
        [1.0 - (eps - 0.001), eps - 0.001, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0, 0.0],
        0.15,
    );
    let at = height_blend(
        [1.0 - eps, eps, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0, 0.0],
        0.15,
    );
    assert_eq!(below[1], 0.0);
    assert!(
        at[1].abs() < 1e-6,
        "height ramp must start at 0 at WEIGHT_EPS so there is no pop: {at:?}"
    );
    // At equal weight 0.5/0.5, the raised layer (height 1.0 vs 0.2) completely wins at sharpness 0.15.
    let eq = height_blend([0.5, 0.5, 0.0, 0.0, 0.0], [0.2, 1.0, 0.0, 0.0, 0.0], 0.15);
    assert_eq!(eq, [0.0, 1.0, 0.0, 0.0, 0.0]);
}
