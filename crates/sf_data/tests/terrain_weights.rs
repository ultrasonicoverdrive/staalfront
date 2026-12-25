//! Byte pins for the grass-family weight mask (WP11.11j0).
//!
//! `sf_data::terrain_weights::generate` uses integer and hash maths only after
//! converting `height_scale` to millimetres, so these hashes and shares are
//! identical across platforms and profiles.

use std::path::{Path, PathBuf};
use std::time::Instant;

use sf_data::map::Map;
use sf_data::map::generate::generate_cells;
use sf_data::terrain::TerrainTypes;
use sf_data::terrain_weights::{Layer, TerrainWeights, WeightMask, generate};

fn map_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/maps")
        .join(name)
}

fn check_mask(label: &str, map: &Map, expected_fnv: u64, expected_shares: [u32; 5]) -> WeightMask {
    let types = TerrainTypes::embedded();
    let rules = TerrainWeights::embedded();
    let mask = generate(map, &types, &rules);
    let fnv = mask.fnv();
    let shares = mask.shares();
    println!("{label}: fnv {fnv:#018x}, shares {shares:?}");
    assert_eq!(fnv, expected_fnv, "{label}: mask hash changed");
    assert_eq!(shares, expected_shares, "{label}: mask shares changed");
    mask
}

// The masks were re-pinned in WP11.11j4a: the ore band of `terrain_weights.ron` went from 180 to 255, so that the ground
// under and beside an ore field is wholly cracked earth. Every map here has ore; its earth share rose, the rest is the same rule.
// Re-pinned in WP11.18c1 (broken ground): bent patches in three octaves, rings and fields. `rules_without_the_new_keys_give_the_old_masks`
// holds the masks of before.
// Re-pinned in WP11.18c3: the lattices of the patch noises are turned (`turn_deg`), so no border runs along the map axes.
// `rules_without_a_turn_give_the_masks_of_before` holds the masks of WP11.18c1.
// The three hashes of `m2` were re-pinned in WP15.1f: one ore field of each base moved two cells; the rules are the same.
#[test]
fn the_generated_64_cell_mask_is_pinned() {
    let map = generate_cells(64, 64, 1);
    check_mask(
        "gen64_seed1",
        &map,
        0xd7b5892c67a5fda0,
        [522, 243, 130, 72, 31],
    );
}

#[test]
fn another_seed_mask_is_pinned_too() {
    let map = generate_cells(64, 64, 7);
    check_mask(
        "gen64_seed7",
        &map,
        0x61d81903a8840b04,
        [518, 246, 133, 70, 31],
    );
}

#[test]
fn the_test64_mask_is_pinned() {
    let map = Map::load(&map_path("test64")).expect("load test64");
    check_mask(
        "test64",
        &map,
        0xa1be2d72908d7077,
        [300, 120, 286, 176, 116],
    );
}

#[test]
fn the_m1_mask_is_pinned() {
    let map = Map::load(&map_path("m1")).expect("load m1");
    check_mask("m1", &map, 0xe1f682ed4f2bfb27, [603, 240, 110, 44, 0]);
}

#[test]
fn the_m2_mask_is_pinned() {
    let map = Map::load(&map_path("m2")).expect("load m2");
    check_mask("m2", &map, 0xbc6f6c987f9c21d1, [573, 223, 113, 89, 0]);
}

/// The rules as they were before WP11.18c1, without one of its keys.
const EVEN_GROUND: &str = r#"(
  seed: 20261220,
  slope: (from_permille: 450, to_permille: 700, max: 255),
  bands: [
      (near: ["road"],  layer: EarthCracked, reach_dm: 30, max: 200),
      (near: ["road"],  layer: GrassDry,     reach_dm: 80, max: 150),
      (near: ["water"], layer: Mud,          reach_dm: 60, max: 230),
      (near: ["ore"],   layer: EarthCracked, reach_dm: 50, max: 255),
  ],
  patches: [
      (layer: GrassDry,     period_m: 28, from_permille: 620, to_permille: 740, max: 210, salt: 1),
      (layer: EarthCracked, period_m: 17, from_permille: 720, to_permille: 800, max: 170, salt: 2),
      (layer: Mud,          period_m: 23, from_permille: 780, to_permille: 860, max: 120, salt: 3),
  ],
)"#;

/// WP11.18c1: rules without the new keys (no warp, two octaves, no fields) give the masks of before bit for bit, so
/// only the numbers of `terrain_weights.ron` moved the five pins above.
#[test]
fn rules_without_the_new_keys_give_the_old_masks() {
    let types = TerrainTypes::embedded();
    let rules = TerrainWeights::parse(EVEN_GROUND).expect("the old rules still load");
    let load = |name: &str| Map::load(&map_path(name)).expect("load map");
    for (label, map, fnv) in [
        (
            "gen64_seed1",
            generate_cells(64, 64, 1),
            0x36e1430c0aac1b7b_u64,
        ),
        ("gen64_seed7", generate_cells(64, 64, 7), 0xe9d3675925c5ab68),
        ("test64", load("test64"), 0x12f5d85e7b169ea0),
        ("m1", load("m1"), 0x21e9b14a84aebbb4),
        ("m2", load("m2"), 0xbedbe2d76f267324),
    ] {
        assert_eq!(generate(&map, &types, &rules).fnv(), fnv, "{label}");
    }
}

/// WP11.18c3: `turn_deg` 0 gives the masks of before bit for bit, on the shipped rules with everything else in them, so
/// only the angles moved the five pins above.
#[test]
fn rules_without_a_turn_give_the_masks_of_before() {
    let types = TerrainTypes::embedded();
    let mut rules = TerrainWeights::embedded();
    rules.patches.iter_mut().for_each(|p| p.turn_deg = 0);
    let load = |name: &str| Map::load(&map_path(name)).expect("load map");
    for (label, map, fnv) in [
        (
            "gen64_seed1",
            generate_cells(64, 64, 1),
            0xa9edfaa2164f2844_u64,
        ),
        ("gen64_seed7", generate_cells(64, 64, 7), 0x782bd921a75d5a97),
        ("test64", load("test64"), 0x45c7f832205b8951),
        ("m1", load("m1"), 0x551ca5ee127e702f),
        ("m2", load("m2"), 0x7d0825d4ee905990),
    ] {
        assert_eq!(generate(&map, &types, &rules).fnv(), fnv, "{label}");
    }
}

/// The mud away from the band along the water: `(all of it, the largest patch)` in square metres, and on how many places
/// a vehicle of 6 x 6 m stands wholly on mud (places of 6 m apart that do not overlap).
fn mud_patches(map: &Map, mask: &WeightMask) -> (u32, u32, u32) {
    let water = TerrainTypes::embedded().id_of("water").unwrap();
    let terrain = map.terrain().unwrap();
    let (w, h) = (mask.width(), mask.height());
    // The band reaches 6 m, so two cells away from water there is none.
    let dry = |x: u32, z: u32| {
        let (cx, cz) = (x / 4, z / 4);
        (cz.saturating_sub(2)..=cz + 2)
            .all(|b| (cx.saturating_sub(2)..=cx + 2).all(|a| terrain.get(a, b) != Some(water)))
    };
    let on: Vec<bool> = (0..w * h)
        .map(|i| (i % w, i / w))
        .map(|(x, z)| mask.leading(x, z) == Layer::Mud && dry(x, z))
        .collect();
    let mut seen = vec![false; on.len()];
    let mut largest = 0;
    for start in 0..on.len() {
        let (mut stack, mut area) = (vec![start], 0);
        while let Some(i) = stack.pop() {
            if !on[i] || std::mem::replace(&mut seen[i], true) {
                continue;
            }
            area += 1;
            let (x, z) = (i as u32 % w, i as u32 / w);
            let mut go = |ok: bool, j: usize| {
                if ok {
                    stack.push(j);
                }
            };
            go(x > 0, i.wrapping_sub(1));
            go(x + 1 < w, i + 1);
            go(z > 0, i.wrapping_sub(w as usize));
            go(z + 1 < h, i + w as usize);
        }
        largest = largest.max(area);
    }
    let mut taken = vec![false; on.len()];
    let mut places = 0;
    for z in 0..h - 5 {
        for x in 0..w - 5 {
            let spot = || (0..36).map(move |k| ((z + k / 6) * w + x + k % 6) as usize);
            if spot().all(|i| on[i] && !taken[i]) {
                spot().for_each(|i| taken[i] = true);
                places += 1;
            }
        }
    }
    (on.iter().filter(|&&m| m).count() as u32, largest, places)
}

/// Mud is dark, and a dark vehicle reads worst on it, so there may not be a field of it: the largest patch away from the
/// water is at most 270 m2 (265 on `m1` and 225 on `m2`; 193 on both before the noises were turned), 6 and 10 vehicles find a
/// place on it, and all of it together is under 1 percent of the map.
#[test]
fn no_patch_of_mud_is_large() {
    let (types, rules) = (TerrainTypes::embedded(), TerrainWeights::embedded());
    for name in ["m1", "m2"] {
        let map = Map::load(&map_path(name)).expect("load map");
        let mask = generate(&map, &types, &rules);
        let (all, largest, places) = mud_patches(&map, &mask);
        println!(
            "{name}: {all} m2 of mud away from water, the largest patch {largest} m2, {places} places for a vehicle"
        );
        assert!(largest <= 270, "{name}: a patch of {largest} m2");
        assert!(places <= 10, "{name}: {places} places");
        assert!(all * 100 <= map.width() * map.height(), "{name}: {all} m2");
    }
}

#[test]
fn the_shipped_maps_keep_green_in_the_lead() {
    let types = TerrainTypes::embedded();
    let rules = TerrainWeights::embedded();
    for name in ["m1", "m2"] {
        let map = Map::load(&map_path(name)).expect("load map");
        let shares = generate(&map, &types, &rules).shares();
        println!("{name} shares: {shares:?}");
        // 600 until WP11.18c1 broke the ground: m2 has 574, more than all the rest together.
        assert!(shares[0] >= 550, "{name}: green share {} < 550", shares[0]);
        assert!(
            (60..=250).contains(&shares[1]),
            "{name}: dry share {} outside 60..=250",
            shares[1]
        );
        assert_eq!(shares[4], 0, "{name}: flat map must have stone share 0");
    }
}

#[test]
#[ignore]
fn time_the_largest_map() {
    let map = generate_cells(256, 256, 1);
    let types = TerrainTypes::embedded();
    let rules = TerrainWeights::embedded();
    let t0 = Instant::now();
    let mask = generate(&map, &types, &rules);
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "256x256 cells (1024 m): {ms:.2} ms, fnv {:#018x}, shares {:?}",
        mask.fnv(),
        mask.shares()
    );
}

fn write_false_colour_png(path: &Path, mask: &WeightMask) {
    let w = mask.width();
    let h = mask.height();
    // Palette: green, dry (yellow), earth (brown), mud (dark), stone (grey).
    let colours: [[u8; 3]; 5] = [
        [68, 128, 42],
        [204, 188, 72],
        [142, 92, 52],
        [58, 42, 30],
        [168, 168, 164],
    ];
    let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
    for z in 0..h {
        for x in 0..w {
            let [dry, earth, mud, stone] = mask.texel(x, z);
            let green = mask.green(x, z);
            let ws = [
                u32::from(green),
                u32::from(dry),
                u32::from(earth),
                u32::from(mud),
                u32::from(stone),
            ];
            let mut r = 0u32;
            let mut g = 0u32;
            let mut b = 0u32;
            for i in 0..5 {
                r += ws[i] * u32::from(colours[i][0]);
                g += ws[i] * u32::from(colours[i][1]);
                b += ws[i] * u32::from(colours[i][2]);
            }
            rgb.push((r / 255) as u8);
            rgb.push((g / 255) as u8);
            rgb.push((b / 255) as u8);
        }
    }
    let file = std::fs::File::create(path).expect("create png");
    let mut encoder = png::Encoder::new(file, w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    writer.write_image_data(&rgb).expect("png data");
}

#[test]
#[ignore]
fn write_the_weight_pictures() {
    let out_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/screenshots/wp11.11j0");
    std::fs::create_dir_all(&out_dir).expect("create screenshot dir");

    let types = TerrainTypes::embedded();
    let rules = TerrainWeights::embedded();

    let m2 = Map::load(&map_path("m2")).expect("load m2");
    let mask_m2 = generate(&m2, &types, &rules);
    write_false_colour_png(&out_dir.join("m2_weights.png"), &mask_m2);

    let g64 = generate_cells(64, 64, 1);
    let mask_g64 = generate(&g64, &types, &rules);
    write_false_colour_png(&out_dir.join("gen64_weights.png"), &mask_g64);
}
