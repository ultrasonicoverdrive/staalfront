use super::*;
use crate::map::generate::generate_cells;
use crate::terrain::TerrainLayer;

fn flat_map(width: u32, height: u32, height_scale: f32) -> Map {
    let heights = vec![0u16; ((width + 1) as usize) * ((height + 1) as usize)];
    let cells = vec![0u8; (width as usize) * (height as usize)];
    Map::from_parts(
        width,
        height,
        height_scale,
        vec!["grass".to_string()],
        heights,
        cells,
    )
    .expect("valid flat map")
}

fn rules_slope_only(from_permille: u32, to_permille: u32, max: u8) -> TerrainWeights {
    TerrainWeights {
        seed: 1,
        slope: SlopeRule {
            from_permille,
            to_permille,
            max,
        },
        bands: Vec::new(),
        patches: Vec::new(),
    }
}

fn ramp_map(width: u32, height: u32, height_scale: f32, slope_permille: u32, along_z: bool) -> Map {
    let mut heights = vec![0u16; ((width + 1) as usize) * ((height + 1) as usize)];
    let step_per_m = (f64::from(slope_permille) * 65535.0) / (1000.0 * f64::from(height_scale));
    for z in 0..=height {
        for x in 0..=width {
            let d = if along_z { z } else { x };
            let h = (f64::from(d) * step_per_m).round().clamp(0.0, 65535.0) as u16;
            heights[(z as usize) * ((width + 1) as usize) + (x as usize)] = h;
        }
    }
    let cells = vec![0u8; (width as usize) * (height as usize)];
    Map::from_parts(
        width,
        height,
        height_scale,
        vec!["grass".to_string()],
        heights,
        cells,
    )
    .expect("valid ramp map")
}

#[test]
fn the_shipped_rules_are_these_numbers() {
    let rules = TerrainWeights::embedded();
    assert_eq!(rules.seed, 20261220);
    assert_eq!(
        rules.slope,
        SlopeRule {
            from_permille: 450,
            to_permille: 700,
            max: 255,
        }
    );
    assert_eq!(rules.bands.len(), 4);
    assert_eq!(
        rules.bands[0],
        BandRule {
            near: vec!["road".to_string()],
            layer: Layer::EarthCracked,
            reach_dm: 30,
            max: 200,
        }
    );
    assert_eq!(
        rules.bands[1],
        BandRule {
            near: vec!["road".to_string()],
            layer: Layer::GrassDry,
            reach_dm: 80,
            max: 150,
        }
    );
    assert_eq!(
        rules.bands[2],
        BandRule {
            near: vec!["water".to_string()],
            layer: Layer::Mud,
            reach_dm: 60,
            max: 230,
        }
    );
    assert_eq!(
        rules.bands[3],
        BandRule {
            near: vec!["ore".to_string()],
            layer: Layer::EarthCracked,
            reach_dm: 50,
            // 180 until WP11.11j4a: the ground under the ore tile is wholly cracked earth.
            max: 255,
        }
    );
    assert_eq!(rules.patches.len(), 3);
    assert_eq!(
        rules.patches[0],
        PatchRule {
            layer: Layer::GrassDry,
            period_m: 28,
            from_permille: 620,
            to_permille: 740,
            max: 210,
            salt: 1,
        }
    );
    assert_eq!(
        rules.patches[1],
        PatchRule {
            layer: Layer::EarthCracked,
            period_m: 17,
            from_permille: 720,
            to_permille: 800,
            max: 170,
            salt: 2,
        }
    );
    assert_eq!(
        rules.patches[2],
        PatchRule {
            layer: Layer::Mud,
            period_m: 23,
            from_permille: 780,
            to_permille: 860,
            max: 120,
            salt: 3,
        }
    );
}

#[test]
fn the_loader_refuses_broken_rules() {
    let err = TerrainWeights::parse(
        "(seed: 1, slope: (from_permille: 500, to_permille: 500, max: 255), bands: [], patches: [])",
    )
    .unwrap_err();
    assert!(err.contains("from_permille"), "got: {err}");

    let err = TerrainWeights::parse(
        "(seed: 1, slope: (from_permille: 450, to_permille: 700, max: 255), bands: [(near: [\"road\"], layer: Mud, reach_dm: 4, max: 100)], patches: [])",
    )
    .unwrap_err();
    assert!(err.contains("reach_dm"), "got: {err}");

    let err = TerrainWeights::parse(
        "(seed: 1, slope: (from_permille: 450, to_permille: 700, max: 255), bands: [(near: [\"road\"], layer: Mud, reach_dm: 161, max: 100)], patches: [])",
    )
    .unwrap_err();
    assert!(err.contains("reach_dm"), "got: {err}");

    let err = TerrainWeights::parse(
        "(seed: 1, slope: (from_permille: 450, to_permille: 700, max: 255), bands: [], patches: [(layer: Mud, period_m: 3, from_permille: 500, to_permille: 600, max: 100, salt: 1)])",
    )
    .unwrap_err();
    assert!(err.contains("period_m"), "got: {err}");

    let err = TerrainWeights::parse(
        "(seed: 1, slope: (from_permille: 450, to_permille: 700, max: 255), bands: [(near: [\"road\"], layer: GrassGreen, reach_dm: 30, max: 100)], patches: [])",
    )
    .unwrap_err();
    assert!(err.contains("GrassGreen"), "got: {err}");

    let err = TerrainWeights::parse(
        "(seed: 1, slope: (from_permille: 450, to_permille: 700, max: 255), bands: [(near: [\"road\"], layer: StonePebbles, reach_dm: 30, max: 100)], patches: [])",
    )
    .unwrap_err();
    assert!(err.contains("StonePebbles"), "got: {err}");

    let err = TerrainWeights::parse(
        "(seed: 1, slope: (from_permille: 450, to_permille: 700, max: 255), bands: [], patches: [(layer: GrassGreen, period_m: 16, from_permille: 500, to_permille: 600, max: 100, salt: 1)])",
    )
    .unwrap_err();
    assert!(err.contains("GrassGreen"), "got: {err}");

    let err = TerrainWeights::parse(
        "(seed: 1, slope: (from_permille: 450, to_permille: 700, max: 255), bands: [], patches: [(layer: Mud, period_m: 16, from_permille: 500, to_permille: 600, max: 100, salt: 7), (layer: GrassDry, period_m: 16, from_permille: 500, to_permille: 600, max: 100, salt: 7)])",
    )
    .unwrap_err();
    assert!(err.contains("salt"), "got: {err}");

    let nine_bands = (0..9)
        .map(|_| "(near: [\"road\"], layer: Mud, reach_dm: 30, max: 100)")
        .collect::<Vec<_>>()
        .join(", ");
    let err = TerrainWeights::parse(&format!(
        "(seed: 1, slope: (from_permille: 450, to_permille: 700, max: 255), bands: [{nine_bands}], patches: [])"
    ))
    .unwrap_err();
    assert!(err.contains("bands"), "got: {err}");

    let err = TerrainWeights::parse(
        "(seed: 1, unknown: 42, slope: (from_permille: 450, to_permille: 700, max: 255), bands: [], patches: [])",
    )
    .unwrap_err();
    assert!(err.contains("unknown"), "got: {err}");
}

#[test]
fn the_band_names_are_terrain_types() {
    let types = TerrainTypes::embedded();
    TerrainWeights::embedded()
        .check_against(&types)
        .expect("shipped rules must match embedded terrain types");

    let bad = TerrainWeights::parse(
        "(seed: 1, slope: (from_permille: 450, to_permille: 700, max: 255), bands: [(near: [\"swamp\"], layer: Mud, reach_dm: 30, max: 100)], patches: [])",
    )
    .unwrap();
    let err = bad.check_against(&types).unwrap_err();
    assert!(err.contains("swamp"), "got: {err}");
}

#[test]
fn the_layer_names_are_the_splat_manifests() {
    let manifest = include_str!("../../../../assets/terrain/splat/splat_manifest.ron");
    let order = [
        Layer::GrassGreen,
        Layer::GrassDry,
        Layer::EarthCracked,
        Layer::Mud,
        Layer::StonePebbles,
    ];
    let mut last = 0usize;
    for layer in order {
        let needle = format!("name: \"{}\"", layer.name());
        let pos = manifest
            .find(&needle)
            .unwrap_or_else(|| panic!("missing {needle} in splat_manifest.ron"));
        assert!(pos >= last, "{needle} out of order in splat_manifest.ron");
        last = pos + needle.len();
    }
}

#[test]
fn the_mask_is_one_texel_per_metre() {
    let map = flat_map(12, 8, 10.0);
    let mask = generate(&map, &TerrainTypes::embedded(), &TerrainWeights::embedded());
    assert_eq!(mask.width(), 12);
    assert_eq!(mask.height(), 8);
    assert_eq!(mask.bytes().len(), 384);
}

#[test]
fn flat_ground_has_no_stone_and_steep_ground_is_all_stone() {
    let types = &TerrainTypes::embedded();
    let rules = rules_slope_only(450, 700, 255);

    let flat = flat_map(8, 8, 10.0);
    let mask_flat = generate(&flat, types, &rules);
    for z in 0..8 {
        for x in 0..8 {
            assert_eq!(mask_flat.texel(x, z)[3], 0);
        }
    }

    let steep = ramp_map(8, 8, 65.535, 800, false);
    let mask_steep = generate(&steep, types, &rules);
    assert_eq!(mask_steep.texel(4, 4)[3], 255);

    let mid = ramp_map(8, 8, 65.535, 575, false);
    let mask_mid = generate(&mid, types, &rules);
    assert_eq!(mask_mid.texel(4, 4)[3], 127);
}

#[test]
fn the_slope_reads_both_axes() {
    let types = &TerrainTypes::embedded();
    let rules = rules_slope_only(450, 700, 255);
    let rx = ramp_map(8, 8, 10.0, 600, false);
    let rz = ramp_map(8, 8, 10.0, 600, true);
    let mx = generate(&rx, types, &rules);
    let mz = generate(&rz, types, &rules);
    assert_eq!(mx.texel(4, 4)[3], mz.texel(4, 4)[3]);
    assert!(mx.texel(4, 4)[3] > 0);
}

#[test]
fn a_band_is_full_on_its_cell_and_falls_to_nothing_at_its_reach() {
    let types = &TerrainTypes::embedded();
    let road_id = types.id_of("road").unwrap();
    // 5 x 4 gameplay cells = 20 x 16 m (non-square to catch (z, x) indexing bugs).
    let mut ids = vec![0u8; 5 * 4];
    ids[5 + 2] = road_id; // cell (2, 1): x in [8, 12), z in [4, 8)
    let terrain = TerrainLayer::new(5, 4, ids).unwrap();
    let map = flat_map(20, 16, 0.0).with_terrain(terrain, types).unwrap();
    let rules = TerrainWeights {
        seed: 1,
        slope: SlopeRule {
            from_permille: 450,
            to_permille: 700,
            max: 0,
        },
        bands: vec![BandRule {
            near: vec!["road".to_string()],
            layer: Layer::EarthCracked,
            reach_dm: 30,
            max: 200,
        }],
        patches: Vec::new(),
    };
    let mask = generate(&map, types, &rules);
    // Inside road cell (2, 1): texel (9, 5)
    assert_eq!(mask.texel(9, 5)[1], 200);
    // 1.5 m east of cell edge x=12: texel (13, 5) has centre x=13.5
    assert_eq!(mask.texel(13, 5)[1], 100);
    // 3.5 m east of cell edge x=12: texel (15, 5) has centre x=15.5
    assert_eq!(mask.texel(15, 5)[1], 0);
}

#[test]
fn a_band_is_round_at_a_corner() {
    let types = &TerrainTypes::embedded();
    let road_id = types.id_of("road").unwrap();
    let mut ids = vec![0u8; 4 * 4];
    ids[4 + 1] = road_id; // cell (1, 1): x in [4, 8), z in [4, 8)
    let terrain = TerrainLayer::new(4, 4, ids).unwrap();
    let map = flat_map(16, 16, 0.0).with_terrain(terrain, types).unwrap();
    let rules = TerrainWeights {
        seed: 1,
        slope: SlopeRule {
            from_permille: 450,
            to_permille: 700,
            max: 0,
        },
        bands: vec![BandRule {
            near: vec!["road".to_string()],
            layer: Layer::EarthCracked,
            reach_dm: 50,
            max: 200,
        }],
        patches: Vec::new(),
    };
    let mask = generate(&map, types, &rules);
    // Texel (9, 6) is east of cell (1, 1); texel (9, 9) is east AND south of corner (8, 8).
    let east = mask.texel(9, 6)[1];
    let diag = mask.texel(9, 9)[1];
    assert!(
        diag < east,
        "diagonal {diag} must be smaller than east {east}"
    );
}

#[test]
fn a_map_without_a_terrain_layer_has_no_bands() {
    let types = &TerrainTypes::embedded();
    let map = flat_map(16, 16, 0.0);
    assert!(map.terrain().is_none());
    let mut rules = TerrainWeights::embedded();
    rules.patches.clear();
    let mask = generate(&map, types, &rules);
    assert!(mask.bytes().iter().all(|&b| b == 0));
}

#[test]
fn the_weights_never_pass_255_and_stone_goes_first() {
    let map = generate_cells(64, 64, 1);
    let types = &TerrainTypes::embedded();
    let rules = TerrainWeights::embedded();
    let mask = generate(&map, types, &rules);

    let mut saw_full_stone = false;
    for z in 0..mask.height() {
        for x in 0..mask.width() {
            let [r, g, b, a] = mask.texel(x, z);
            let sum = u16::from(r) + u16::from(g) + u16::from(b) + u16::from(a);
            assert!(sum <= 255, "sum {sum} > 255 at ({x}, {z})");
            if a == 255 {
                assert_eq!((r, g, b), (0, 0, 0), "stone must go first at ({x}, {z})");
                saw_full_stone = true;
            }
        }
    }
    assert!(
        saw_full_stone,
        "expected at least one steep stone texel on 64-cell map"
    );

    // Direct check with both steep slope (stone = 255) and a road cell (dry > 0):
    // stone must still take all 255 and leave dry/earth/mud at 0.
    let road_id = types.id_of("road").unwrap();
    let terrain = TerrainLayer::new(2, 2, vec![road_id; 4]).unwrap();
    let steep = ramp_map(8, 8, 65.535, 800, false)
        .with_terrain(terrain, types)
        .unwrap();
    let mask_steep = generate(&steep, types, &rules);
    assert_eq!(mask_steep.texel(4, 4), [0, 0, 0, 255]);
}

#[test]
fn patches_follow_the_seed() {
    let types = &TerrainTypes::embedded();
    let map = flat_map(32, 32, 0.0);
    let mut r1 = TerrainWeights::embedded();
    r1.seed = 1;
    let mut r2 = TerrainWeights::embedded();
    r2.seed = 2;
    let m1a = generate(&map, types, &r1);
    let m1b = generate(&map, types, &r1);
    let m2 = generate(&map, types, &r2);
    assert_eq!(m1a.bytes(), m1b.bytes());
    assert_ne!(m1a.bytes(), m2.bytes());
}

#[test]
fn a_patch_is_smooth() {
    let types = &TerrainTypes::embedded();
    let map = flat_map(64, 64, 0.0);
    let rules = TerrainWeights {
        seed: 20261220,
        slope: SlopeRule {
            from_permille: 450,
            to_permille: 700,
            max: 0,
        },
        bands: Vec::new(),
        patches: vec![PatchRule {
            layer: Layer::GrassDry,
            period_m: 28,
            from_permille: 620,
            to_permille: 740,
            max: 210,
            salt: 1,
        }],
    };
    let mask = generate(&map, types, &rules);
    for z in 0..mask.height() {
        for x in 0..mask.width() {
            let v = mask.texel(x, z)[0];
            if x + 1 < mask.width() {
                let diff = v.abs_diff(mask.texel(x + 1, z)[0]);
                assert!(diff <= 64, "x diff {diff} > 64 at ({x}, {z})");
            }
            if z + 1 < mask.height() {
                let diff = v.abs_diff(mask.texel(x, z + 1)[0]);
                assert!(diff <= 64, "z diff {diff} > 64 at ({x}, {z})");
            }
        }
    }
}

#[test]
fn the_leading_layer_is_the_largest_weight() {
    let rgba = vec![
        // (0, 0): all zero -> green
        0, 0, 0, 0, // (1, 0): dry 150 -> dry
        150, 0, 0, 0,
        // (2, 0): earth 100, mud 100 (tie, green is 55) -> earth (earlier in enum)
        0, 100, 100, 0, // (3, 0): stone 200 -> stone
        0, 0, 0, 200,
    ];
    let mask = WeightMask::from_raw(4, 1, rgba);
    assert_eq!(mask.leading(0, 0), Layer::GrassGreen);
    assert_eq!(mask.leading(1, 0), Layer::GrassDry);
    assert_eq!(mask.leading(2, 0), Layer::EarthCracked);
    assert_eq!(mask.leading(3, 0), Layer::StonePebbles);
}

#[test]
fn the_generator_uses_no_float_after_the_scale() {
    let src = include_str!("../terrain_weights.rs");
    assert!(
        !src.contains("f64"),
        "terrain_weights.rs must not mention f64"
    );
    let f32_lines: Vec<&str> = src.lines().filter(|l| l.contains("f32")).collect();
    assert_eq!(
        f32_lines.len(),
        0,
        "unexpected f32 usage in terrain_weights.rs: {f32_lines:?}"
    );
}
