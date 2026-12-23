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
use sf_data::terrain_weights::{TerrainWeights, WeightMask, generate};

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
#[test]
fn the_generated_64_cell_mask_is_pinned() {
    let map = generate_cells(64, 64, 1);
    check_mask(
        "gen64_seed1",
        &map,
        0x36e1430c0aac1b7b,
        [733, 102, 64, 68, 31],
    );
}

#[test]
fn another_seed_mask_is_pinned_too() {
    let map = generate_cells(64, 64, 7);
    check_mask(
        "gen64_seed7",
        &map,
        0xe9d3675925c5ab68,
        [731, 102, 67, 66, 31],
    );
}

#[test]
fn the_test64_mask_is_pinned() {
    let map = Map::load(&map_path("test64")).expect("load test64");
    check_mask("test64", &map, 0x12f5d85e7b169ea0, [423, 65, 242, 152, 116]);
}

#[test]
fn the_m1_mask_is_pinned() {
    let map = Map::load(&map_path("m1")).expect("load m1");
    check_mask("m1", &map, 0x21e9b14a84aebbb4, [781, 126, 54, 37, 0]);
}

#[test]
fn the_m2_mask_is_pinned() {
    let map = Map::load(&map_path("m2")).expect("load m2");
    check_mask("m2", &map, 0x9a4642520fa4856c, [738, 123, 55, 82, 0]);
}

#[test]
fn the_shipped_maps_keep_green_in_the_lead() {
    let types = TerrainTypes::embedded();
    let rules = TerrainWeights::embedded();
    for name in ["m1", "m2"] {
        let map = Map::load(&map_path(name)).expect("load map");
        let shares = generate(&map, &types, &rules).shares();
        println!("{name} shares: {shares:?}");
        assert!(shares[0] >= 600, "{name}: green share {} < 600", shares[0]);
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
