//! Tests of `sf_terrain_gen` (WP11.12r): the config is pinned as literals, every output is pinned
//! by length and FNV-1a, and the tiles are judged by the rules the engine package (j1) relies on:
//! no seam, the plan's mean colour and contrast per layer, the minimap rule for the grass-family
//! mix, sane normals that agree with the height, roughness and height ranges.

use std::sync::OnceLock;

use serde::Deserialize;
use sf_fx_gen::image::Image;
use sf_fx_gen::noise::isqrt;
use sf_terrain_gen::config::{CONFIG_RON, Config, Kind};
use sf_terrain_gen::field::Grid;
use sf_terrain_gen::layers::{pebble_cells, sample};
use sf_terrain_gen::light::{SRGB_TO_LINEAR, downscale_linear, far_mean, to_linear, to_srgb};
use sf_terrain_gen::manifest::{Manifest, means};
use sf_terrain_gen::ore::{self, OreTile};
use sf_terrain_gen::tile::{Tile, luma, sobel};
use sf_terrain_gen::{files_of, render};

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn shipped() -> &'static (Config, Vec<Tile>) {
    static CELL: OnceLock<(Config, Vec<Tile>)> = OnceLock::new();
    CELL.get_or_init(|| {
        let c = Config::shipped();
        let t = render(&c);
        (c, t)
    })
}

/// The ore, the road and the rock.
fn grounds() -> &'static [OreTile; 3] {
    static CELL: OnceLock<[OreTile; 3]> = OnceLock::new();
    CELL.get_or_init(|| ore::build_all(&shipped().0))
}

/// The planks of a bridge.
fn deck() -> &'static Tile {
    static CELL: OnceLock<Tile> = OnceLock::new();
    CELL.get_or_init(|| sf_terrain_gen::deck::build(&shipped().0))
}

fn ore_tile() -> &'static OreTile {
    &grounds()[0]
}

fn tile<'a>(tiles: &'a [Tile], name: &str) -> &'a Tile {
    tiles.iter().find(|t| t.name == name).unwrap()
}

// ---------------------------------------------------------------- config

#[test]
fn shipped_config_is_pinned() {
    let c = Config::shipped();
    assert_eq!((c.side, c.tile_mm), (512, 4000));
    // (name, kind, seed, mean, contrast, mix %)
    type Want = (&'static str, Kind, u32, [u8; 3], u32, u32);
    let want: [Want; 5] = [
        ("grass_green", Kind::Grass, 1101, [74, 90, 25], 13, 84),
        ("grass_dry", Kind::Grass, 1201, [103, 95, 47], 13, 10),
        ("earth_cracked", Kind::Soil, 1301, [113, 91, 61], 18, 3),
        ("mud", Kind::Mud, 1401, [60, 50, 37], 10, 2),
        ("stone_pebbles", Kind::Pebbles, 1501, [116, 112, 102], 22, 1),
    ];
    assert_eq!(c.layers.len(), want.len());
    for (l, w) in c.layers.iter().zip(want) {
        assert_eq!(
            (
                l.name.as_str(),
                l.kind,
                l.seed,
                l.mean,
                l.contrast,
                l.mix_pct
            ),
            w
        );
    }
    // (low, high, patch, patch %)
    type Colours = ([u8; 3], [u8; 3], [u8; 3], u32);
    let colours: [Colours; 5] = [
        ([52, 50, 26], [112, 132, 40], [118, 112, 48], 15),
        ([104, 90, 60], [156, 140, 78], [96, 94, 46], 15),
        ([48, 38, 28], [150, 126, 92], [128, 100, 70], 10),
        ([40, 32, 24], [92, 78, 58], [70, 62, 42], 10),
        ([70, 66, 60], [172, 166, 154], [128, 116, 98], 20),
    ];
    for (l, w) in c.layers.iter().zip(colours) {
        assert_eq!((l.low, l.high, l.patch, l.patch_pct), w, "{}", l.name);
    }
    // (patch, feature, feature2, line, density, grain, height, relief, roughness)
    type Shape = ([u32; 6], (u8, u8), u32, (u8, u8));
    let shape: [Shape; 5] = [
        ([600, 48, 34, 12, 72, 6], (70, 230), 30, (217, 242)),
        ([700, 60, 42, 14, 50, 6], (80, 240), 25, (230, 255)),
        ([500, 420, 150, 16, 0, 5], (36, 216), 12, (204, 230)),
        ([1500, 700, 160, 10, 100, 3], (50, 210), 20, (89, 153)),
        ([800, 110, 450, 10, 30, 3], (45, 245), 25, (153, 204)),
    ];
    for (l, w) in c.layers.iter().zip(shape) {
        let got = (
            [
                l.patch_mm,
                l.feature_mm,
                l.feature2_mm,
                l.line_mm,
                l.density_pct,
                l.grain,
            ],
            l.height,
            l.relief_mm,
            l.roughness,
        );
        assert_eq!(got, w, "{}", l.name);
    }
    let tints: Vec<&[[u8; 3]]> = c.layers.iter().map(|l| l.tints.as_slice()).collect();
    assert_eq!(
        tints,
        [
            &[][..],
            &[],
            &[],
            &[],
            &[[176, 166, 150], [150, 153, 156], [186, 166, 128]]
        ]
    );
    let p = &c.preview;
    assert_eq!(
        (p.light, p.ambient_pct, p.px_per_m),
        ((-80, -40, 42), 35, (64, 32))
    );
    assert_eq!(p.swatches.len(), 7);
    assert_eq!(p.swatches[0].rgb, [81, 84, 27]);
}

#[test]
fn config_checks_reject_bad_values() {
    // A Windows checkout may hold the file with CRLF line ends.
    let text = CONFIG_RON.replace("\r\n", "\n");
    let bad = |from: &str, to: &str| -> String {
        assert!(text.contains(from), "{from}");
        Config::parse(&text.replacen(from, to, 1)).expect_err(to)
    };
    assert!(bad("side: 512", "side: 500").contains("side"));
    assert!(bad("side: 512", "side: 2048").contains("side"));
    assert!(bad("tile_mm: 4000", "tile_mm: 500").contains("tile_mm"));
    assert!(bad("mix_pct: 84", "mix_pct: 80").contains("100"));
    assert!(bad("seed: 1201", "seed: 1101").contains("twice"));
    assert!(bad("feature_mm: 48", "feature_mm: 8").contains("feature_mm"));
    assert!(bad("line_mm: 12", "line_mm: 0").contains("line_mm"));
    assert!(bad("height: (70, 230)", "height: (230, 70)").contains("reversed"));
    assert!(bad("relief_mm: 30", "relief_mm: 0").contains("relief_mm"));
    assert!(bad("contrast: 13", "contrast: 0").contains("out of range"));
    assert!(bad("px_per_m: (64, 32)", "px_per_m: (60, 32)").contains("divide"));
    assert!(bad("name: \"mud\"", "name: \"Mud\"").contains("lower case"));
    // The ore ground (WP11.11j4a).
    assert!(bad("name: \"ore\"", "name: \"mud\"").contains("also a layer"));
    assert!(bad("name: \"ore\"", "name: \"Ore\"").contains("lower case"));
    assert!(
        bad(
            "stone_ramp: [(112, 54, 24), (173, 89, 28), (212, 124, 36), ",
            "stone_ramp: ["
        )
        .contains("two colours")
    );
    assert!(bad("strand_cells: (5, 11)", "strand_cells: (1, 11)").contains("strand_cells"));
    assert!(bad("strand_pct: 50", "strand_pct: 96").contains("strand_pct"));
    assert!(bad("gap_floor_pct: 15", "gap_floor_pct: 101").contains("percent"));
    assert!(bad("radius_mm: (22, 42)", "radius_mm: (10, 42)").contains("radius_mm"));
    assert!(bad("radius_mm: (340, 620)", "radius_mm: (340, 1334)").contains("radius_mm"));
    assert!(bad("height_pct: 62", "height_pct: 5").contains("out of range"));
    assert!(bad("tints: [(176, 166, 150), ", "tints: [").contains("tints"));
    // The grounds of WP11.18c3 and their keys.
    assert!(bad("name: \"rock\"", "name: \"road\"").contains("also a layer"));
    assert!(
        bad(
            "name: \"earth_cracked\", seed: 1311",
            "name: \"earth\", seed: 1311"
        )
        .contains("soil")
    );
    assert!(bad("sink_pct: 12", "sink_pct: 101").contains("percent"));
    assert!(bad("floor_mm: (14, 16)", "floor_mm: (101, 16)").contains("floor_mm"));
    assert!(bad("rank_pct: (62, 100)", "rank_pct: (62, 62)").contains("out of range"));
    assert!(bad("tilt_pct: 18", "tilt_pct: 61").contains("out of range"));
    assert!(
        bad(
            "grey_ramp: [(92, 88, 82), (128, 124, 116), (160, 156, 146)],",
            ""
        )
        .contains("grey_ramp")
    );
    assert!(bad("prints: (count: 22", "prints: (count: 201").contains("prints"));
    assert!(bad("length_mm: 620", "length_mm: 2001").contains("roots"));
    assert!(bad("contrast: 17)", "contrast: 61)").contains("grade"));
    // The deck (WP11.18c4): every number has a range, and the refusal names it.
    assert!(bad("name: \"deck\"", "name: \"rock\"").contains("also a layer"));
    for (from, to) in [
        ("planks: 14", "planks: 3"),
        ("planks: 14", "planks: 32"),
        ("width_var_pct: 70", "width_var_pct: 201"),
        ("edge_mm: 22", "edge_mm: 61"),
        ("gap_mm: 30", "gap_mm: 7"),
        ("joint_mm: 14", "joint_mm: 3"),
        ("jointed_pct: 45", "jointed_pct: 101"),
        ("step_pct: 26", "step_pct: 31"),
        ("relief_mm: 34", "relief_mm: 0"),
        ("tone_pct: 70", "tone_pct: 201"),
        ("grain_pct: 120", "grain_pct: 201"),
        ("grey_pct: 70", "grey_pct: 101"),
        ("damp_pct: 35", "damp_pct: 101"),
        ("stain_pct: 45", "stain_pct: 101"),
        ("nail_mm: 11", "nail_mm: 3"),
        ("gap_floor_pct: 8", "gap_floor_pct: 101"),
        (
            "ramp: [(70, 58, 50), (118, 106, 94), (160, 148, 134), (196, 188, 176)]",
            "ramp: [(70, 58, 50)]",
        ),
    ] {
        let e = bad(from, to);
        let key = to.split(':').next().unwrap();
        assert!(e.contains("deck") && e.contains(key), "{to}: {e}");
    }
}

// ---------------------------------------------------------------- pins

fn pins() -> Vec<(String, usize, u64)> {
    let (c, t) = shipped();
    let mut out: Vec<(String, usize, u64)> = files_of(c, t, grounds(), deck())
        .into_iter()
        .map(|(name, bytes)| (name, bytes.len(), fnv1a(&bytes)))
        .collect();
    for x in t
        .iter()
        .chain(grounds().iter().map(|g| &g.tile))
        .chain([deck()])
    {
        out.push((
            format!("{}_albedo.rgba", x.name),
            x.albedo.rgba.len(),
            fnv1a(&x.albedo.rgba),
        ));
        out.push((
            format!("{}_nr.rgba", x.name),
            x.nr.rgba.len(),
            fnv1a(&x.nr.rgba),
        ));
    }
    out
}

/// (output, byte length, FNV-1a 64), pinned as literals. The `.png` rows depend on the `png`
/// crate's encoder (Cargo.lock pins it); the `.rgba` rows are the raw pixels. WP11.11j4a: the four `ore` rows are new and
/// the manifest has the ore entry; no other row moved. WP11.18c3: `earth_cracked` is trodden soil now and road and rock
/// are new, so those rows and the manifest; the grass, the mud, the pebbles and the ore are what they were, byte for byte.
const PINS: [(&str, usize, u64); 37] = [
    ("grass_green_albedo.png", 747680, 0x1789889abc89a6cc),
    ("grass_green_nr.png", 704543, 0x0aaf1ec0c6d9f908),
    ("grass_dry_albedo.png", 722074, 0xf7ff5a670d93f355),
    ("grass_dry_nr.png", 628977, 0xfe20d9a8777d9112),
    ("earth_cracked_albedo.png", 555540, 0x5337e99745f2c6cd),
    ("earth_cracked_nr.png", 682954, 0xda157ea142a70469),
    ("mud_albedo.png", 564685, 0x927abbd0d415dec9),
    ("mud_nr.png", 287163, 0x01ea658882a9dcfd),
    ("stone_pebbles_albedo.png", 714388, 0xe67ab70ff2573797),
    ("stone_pebbles_nr.png", 639744, 0x5c6b6c57a9c69537),
    ("ore_albedo.png", 387406, 0xfd2d50e5c1d41292),
    ("ore_nr.png", 474356, 0xb83047e4bb8935c4),
    ("road_albedo.png", 458595, 0x71102ff67287ec68),
    ("road_nr.png", 578273, 0x447b2e69129ba26e),
    ("rock_albedo.png", 349126, 0xe6f9e4b5b22ffc5a),
    ("rock_nr.png", 544026, 0x850c509a66ea0d7b),
    ("deck_albedo.png", 192345, 0x885acdc7e99f3cff),
    ("deck_nr.png", 261966, 0x6c73ffb70eadea2e),
    ("splat_manifest.ron", 2529, 0x2efb8f9517e8dc15),
    ("grass_green_albedo.rgba", 1048576, 0x7be2890feac236a9),
    ("grass_green_nr.rgba", 1048576, 0x27581d739e1da480),
    ("grass_dry_albedo.rgba", 1048576, 0x10743489417a7769),
    ("grass_dry_nr.rgba", 1048576, 0x765a7b97aaa75556),
    ("earth_cracked_albedo.rgba", 1048576, 0xb2eaf19c069b6729),
    ("earth_cracked_nr.rgba", 1048576, 0xbb68aa72a7e1f7eb),
    ("mud_albedo.rgba", 1048576, 0xd6729ee8b7e8ab79),
    ("mud_nr.rgba", 1048576, 0xd3675e37d270ae96),
    ("stone_pebbles_albedo.rgba", 1048576, 0x00396d8c2b098d54),
    ("stone_pebbles_nr.rgba", 1048576, 0x237e10f81d8c1a87),
    ("ore_albedo.rgba", 1048576, 0x05ea589ac9d894eb),
    ("ore_nr.rgba", 1048576, 0xacd76b5079282718),
    ("road_albedo.rgba", 1048576, 0x5e7c5b8d50ca3d17),
    ("road_nr.rgba", 1048576, 0x6223f2caa99be845),
    ("rock_albedo.rgba", 1048576, 0xb82f4d5bb4f218b8),
    ("rock_nr.rgba", 1048576, 0xcf18da80eefdd796),
    ("deck_albedo.rgba", 1048576, 0x549684fd2f20d875),
    ("deck_nr.rgba", 1048576, 0x08b76c9de15336ca),
];

#[test]
fn outputs_are_pinned_by_length_and_fnv() {
    let got = pins();
    let mut table = String::new();
    for (n, l, h) in &got {
        table.push_str(&format!("    (\"{n}\", {l}, {h:#018x}),\n"));
    }
    assert_eq!(got.len(), PINS.len(), "\n{table}");
    for ((n, l, h), (pn, pl, ph)) in got.iter().zip(PINS) {
        assert_eq!((n.as_str(), *l, *h), (pn, pl, ph), "pins now:\n{table}");
    }
}

#[test]
fn output_is_deterministic() {
    let c = Config::shipped();
    let a = files_of(
        &c,
        &render(&c),
        &ore::build_all(&c),
        &sf_terrain_gen::deck::build(&c),
    );
    let (_, t) = shipped();
    let b = files_of(&c, t, grounds(), deck());
    assert_eq!(a, b);
}

#[test]
fn committed_files_match_the_generator() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/terrain/splat");
    let (c, t) = shipped();
    for (name, bytes) in files_of(c, t, grounds(), deck()) {
        let mut on_disk = std::fs::read(dir.join(&name)).unwrap_or_default();
        // A Windows checkout may hold the manifest with CRLF line ends; the PNGs are binary.
        if name.ends_with(".ron") {
            on_disk.retain(|&b| b != b'\r');
        }
        assert!(
            on_disk == bytes,
            "{name} is out of date: run cargo run -p sf_terrain_gen"
        );
    }
}

// ---------------------------------------------------------------- tiling

/// One channel's steps between neighbouring columns (`by_rows` false) or rows, mean over the line,
/// in 1/1000 steps: `out[k]` is the step from line k to line k + 1, the last one across the tile
/// edge back to line 0.
fn line_steps(img: &Image, ch: usize, by_rows: bool) -> Vec<u64> {
    let (w, h) = (img.w, img.h);
    let v = |x: u32, y: u32| i64::from(img.get(x, y)[ch]);
    let (lines, len) = if by_rows { (h, w) } else { (w, h) };
    (0..lines)
        .map(|k| {
            let next = (k + 1) % lines;
            let sum: u64 = (0..len)
                .map(|i| {
                    if by_rows {
                        (v(i, k) - v(i, next)).unsigned_abs()
                    } else {
                        (v(k, i) - v(next, i)).unsigned_abs()
                    }
                })
                .sum();
            sum * 1000 / u64::from(len)
        })
        .collect()
}

/// The plan's tileability rule: the step across the tile edge is at most 1.25 times the mean step
/// between neighbouring lines inside. A thin feature (a crack) that happens to run along the edge
/// makes one line rough by itself, so an edge no rougher than the roughest inside line also passes;
/// a seam (unwrapped noise) is rougher than both. Slack of 0.1 step for nearly flat channels.
fn tiles_cleanly(img: &Image, chans: usize) -> Result<(), String> {
    for ch in 0..chans {
        for by_rows in [false, true] {
            let steps = line_steps(img, ch, by_rows);
            let (edge, inside) = steps.split_last().unwrap();
            let mean = inside.iter().sum::<u64>() / inside.len() as u64;
            let roughest = *inside.iter().max().unwrap();
            if edge * 4 > mean * 5 + 400 && *edge > roughest {
                return Err(format!(
                    "channel {ch} {}: edge step {edge}, inside mean {mean}, roughest {roughest} (1/1000)",
                    if by_rows { "rows" } else { "columns" }
                ));
            }
        }
    }
    Ok(())
}

/// (edge / inside mean) per channel and axis in percent, for the PR's numbers.
fn seam_steps(img: &Image) -> Vec<(u64, u64)> {
    (0..4)
        .map(|ch| {
            let r = |by_rows| {
                let s = line_steps(img, ch, by_rows);
                let (edge, inside) = s.split_last().unwrap();
                let mean = (inside.iter().sum::<u64>() / inside.len() as u64).max(1);
                edge * 100 / mean
            };
            (r(false), r(true))
        })
        .collect()
}

#[test]
fn every_tile_repeats_without_a_seam() {
    let (_, t) = shipped();
    for x in t {
        for (what, img, chans) in [("albedo", &x.albedo, 4), ("nr", &x.nr, 3)] {
            println!("{} {what}: {:?}", x.name, seam_steps(img));
            if let Err(e) = tiles_cleanly(img, chans) {
                panic!("{} {what}: {e}", x.name);
            }
        }
    }
}

#[test]
fn wrapped_sobel_equals_unwrapped_sobel_in_the_interior() {
    let side = 16;
    let h: Vec<i32> = (0..side * side)
        .map(|i| ((i * 7919) % 101) as i32 * 10)
        .collect();
    for y in 1..side - 1 {
        for x in 1..side - 1 {
            assert_eq!(sobel(&h, side, x, y, true), sobel(&h, side, x, y, false));
        }
    }
    // On the border the wrapped one reads the other side.
    assert_ne!(sobel(&h, side, 0, 5, true), sobel(&h, side, 0, 5, false));
}

/// The same seeds at 1024 draw the same tiles at twice the detail: the switch is one number.
#[test]
fn the_side_is_one_number() {
    let text = CONFIG_RON
        .replace("\r\n", "\n")
        .replacen("side: 512", "side: 1024", 1);
    let c = Config::parse(&text).unwrap();
    let mud = c.layers.iter().find(|l| l.name == "mud").unwrap();
    let big = sf_terrain_gen::tile::build(&c, mud);
    assert_eq!((big.albedo.w, big.nr.w), (1024, 1024));
    let (m, _) = means(&big.albedo);
    for k in 0..3 {
        assert!(m[k].abs_diff(mud.mean[k]) <= 2, "{m:?}");
    }
    tiles_cleanly(&big.albedo, 4).unwrap();
    tiles_cleanly(&big.nr, 3).unwrap();
}

// ---------------------------------------------------------------- colour

fn luma_std(img: &Image) -> i64 {
    let n = (img.rgba.len() / 4) as i64;
    let l: Vec<i64> = img
        .rgba
        .chunks_exact(4)
        .map(|t| i64::from(luma([i32::from(t[0]), i32::from(t[1]), i32::from(t[2])])))
        .collect();
    let mean = l.iter().sum::<i64>() / n;
    let var = l.iter().map(|v| (v - mean) * (v - mean)).sum::<i64>() / n;
    isqrt(var as u64) as i64
}

/// One row of the 11.12r plan's table: layer, mean target, tolerance, contrast range (luma std).
type Row = (&'static str, [u8; 3], u8, (i64, i64));

/// The 11.12r plan's table.
const TABLE: [Row; 5] = [
    ("grass_green", [78, 86, 30], 6, (10, 16)),
    ("grass_dry", [108, 98, 52], 6, (10, 16)),
    ("earth_cracked", [112, 94, 66], 6, (14, 22)),
    ("mud", [62, 52, 40], 5, (6, 10)),
    ("stone_pebbles", [120, 116, 106], 6, (18, 26)),
];

#[test]
fn layer_means_and_contrast_hit_the_plan_table() {
    let (_, t) = shipped();
    for (name, mean, tol, (lo, hi)) in TABLE {
        let x = tile(t, name);
        let (m, _) = means(&x.albedo);
        let s = luma_std(&x.albedo);
        println!("{name}: mean {m:?}, luma std {s}");
        for k in 0..3 {
            assert!(
                m[k].abs_diff(mean[k]) <= tol,
                "{name}: mean {m:?} vs {mean:?}"
            );
        }
        assert!(
            (lo..=hi).contains(&s),
            "{name}: luma std {s} not in {lo}..={hi}"
        );
    }
}

#[test]
fn no_clipped_texels() {
    let (_, t) = shipped();
    for x in t {
        let n = x.albedo.rgba.len() / 4;
        let clipped = x
            .albedo
            .rgba
            .chunks_exact(4)
            .filter(|p| p[..3].iter().any(|&v| v == 0 || v == 255))
            .count();
        // Under 0.5 %.
        assert!(clipped * 200 < n, "{}: {clipped} of {n} clipped", x.name);
    }
}

/// What the test needs of `terrain_look.ron`: every look's terrain name and minimap colour (the
/// `minimap` override, else `color`), and the ore levels' minimap colours.
#[derive(Deserialize)]
struct LookFile {
    resource: Resource,
    looks: Vec<Look>,
}
#[derive(Deserialize)]
struct Resource {
    levels: Vec<Level>,
}
#[derive(Deserialize)]
struct Level {
    minimap: (u8, u8, u8),
}
#[derive(Deserialize)]
struct Look {
    terrain: String,
    color: (u8, u8, u8),
    #[serde(default)]
    minimap: Option<(u8, u8, u8)>,
}

fn dist(a: [i64; 3], b: (u8, u8, u8)) -> i64 {
    let d = [
        a[0] - i64::from(b.0),
        a[1] - i64::from(b.1),
        a[2] - i64::from(b.2),
    ];
    // In 1/10 RGB steps.
    isqrt(((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) * 100) as u64) as i64
}

/// The check mix (WP11.12r fix, decision 18-12-2026): the minimap draws the grass type in its own
/// fixed colour from `terrain_look.ron`, not from the splat tiles, so this is no engine rule; it
/// checks that one plausible grass-family mix (`mix_pct`, a check value; 11.11j1 sets the real
/// shares per map) still reads as grass. Measured as the engine sees it: the layers' far means
/// (linear-light means) blended in linear light. The mix is within 12 RGB of the grass type colour
/// and at least 50 from every other type's minimap colour; the binder is ore level 0.
#[test]
fn the_check_mix_reads_as_the_grass_type() {
    let (c, t) = shipped();
    let text = include_str!("../../../assets/config/terrain_look.ron");
    let looks: LookFile = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(text)
        .expect("terrain_look.ron");
    let (mut lin, mut arith) = ([0u64; 3], [0i64; 3]);
    for (l, x) in c.layers.iter().zip(t) {
        let f = far_mean(&x.albedo);
        let (m, _) = means(&x.albedo);
        for k in 0..3 {
            lin[k] += u64::from(to_linear(f[k])) * u64::from(l.mix_pct);
            arith[k] += i64::from(m[k]) * i64::from(l.mix_pct);
        }
    }
    let mix = lin.map(|v| i64::from(to_srgb(((v + 50) / 100) as u32)));
    let arith = arith.map(|v| (v + 50) / 100);
    let grass = looks.looks.iter().find(|l| l.terrain == "grass").unwrap();
    assert_eq!(grass.color, (81, 84, 27));
    let gc = grass.minimap.unwrap_or(grass.color);
    let d = dist(mix, gc);
    println!(
        "mix in linear light {mix:?}: {d}/10 from the grass type (arithmetic sRGB mix {arith:?}: {}/10)",
        dist(arith, gc)
    );
    assert!(d <= 120, "mix {mix:?} is {d}/10 from the grass type");
    let mut others: Vec<(String, (u8, u8, u8))> = looks
        .looks
        .iter()
        .filter(|l| l.terrain != "grass")
        .map(|l| (l.terrain.clone(), l.minimap.unwrap_or(l.color)))
        .collect();
    for (i, lv) in looks.resource.levels.iter().enumerate() {
        others.push((format!("ore level {i}"), lv.minimap));
    }
    assert!(others.len() >= 9);
    for (name, col) in others {
        let d = dist(mix, col);
        println!(
            "  {name} {col:?}: {d}/10 (arithmetic {}/10)",
            dist(arith, col)
        );
        assert!(d >= 500, "mix {mix:?} only {d}/10 from {name} {col:?}");
    }
}

/// The sRGB to linear table against values of the standard formula, and the way back.
#[test]
fn the_linear_light_table_is_right() {
    for (v, want) in [
        (0u8, 0u32),
        (1, 20),
        (64, 3360),
        (128, 14146),
        (188, 32957),
        (255, 65535),
    ] {
        assert_eq!(to_linear(v), want, "{v}");
    }
    for v in 0..=255u8 {
        assert_eq!(to_srgb(to_linear(v)), v);
    }
    assert!(SRGB_TO_LINEAR.windows(2).all(|w| w[0] < w[1]));
}

/// The far means of the five layers, pinned (they move with the tiles).
#[test]
fn far_means_are_pinned() {
    let (_, t) = shipped();
    let got: Vec<(&str, [u8; 3], [u8; 3])> = t
        .iter()
        .map(|x| (x.name.as_str(), means(&x.albedo).0, far_mean(&x.albedo)))
        .collect();
    println!("{got:?}");
    for (_, m, f) in &got {
        // Linear light is never darker than the arithmetic sRGB mean.
        for k in 0..3 {
            assert!(f[k] >= m[k] && f[k] - m[k] <= 8, "{got:?}");
        }
    }
    assert_eq!(got, FAR_MEANS);
}

// ---------------------------------------------------------------- normals and height

fn nxyz(p: [u8; 4]) -> (i64, i64, i64) {
    let (x, y) = (i64::from(p[0]) - 128, i64::from(p[1]) - 128);
    let zz = 127 * 127 - x * x - y * y;
    (x, y, if zz > 0 { isqrt(zz as u64) as i64 } else { 0 })
}

#[test]
fn normals_are_sane_and_unbiased() {
    let (_, t) = shipped();
    for x in t {
        let n = (x.nr.rgba.len() / 4) as i64;
        let (mut sx, mut sy) = (0i64, 0i64);
        for p in x.nr.rgba.chunks_exact(4) {
            let (nx, ny, nz) = nxyz([p[0], p[1], p[2], p[3]]);
            // |n| reconstructed z >= 0.2 (0.2 * 127 = 25.4).
            assert!(nz >= 26, "{}: normal {p:?} too steep", x.name);
            assert_eq!(p[3], 0, "{}: metal must be 0", x.name);
            sx += nx;
            sy += ny;
        }
        // Mean x and y within 3/255 of 128: no tilt.
        println!(
            "{}: mean x {} y {} (1/1000)",
            x.name,
            sx * 1000 / n,
            sy * 1000 / n
        );
        assert!(sx.abs() * 1000 / n <= 3000 && sy.abs() * 1000 / n <= 3000);
        // The relief shows: not flat everywhere.
        let bent =
            x.nr.rgba
                .chunks_exact(4)
                .filter(|p| p[0].abs_diff(128) + p[1].abs_diff(128) >= 6)
                .count() as i64;
        assert!(bent * 10 >= n, "{}: only {bent} bent normals", x.name);
    }
}

/// The normal is the slope of the same height that is in the albedo alpha: where the height rises
/// toward +x the normal leans to -x (R < 128), and likewise for y (G); on 95 % of the texels with a
/// clear slope.
#[test]
fn height_and_normal_agree() {
    let (_, t) = shipped();
    for x in t {
        let s = x.albedo.w;
        let h = |px: u32, py: u32| i64::from(x.albedo.get(px % s, py % s)[3]);
        let (mut agree, mut total) = (0u64, 0u64);
        for py in s..2 * s {
            for px in s..2 * s {
                // A 3 x 3 Sobel of the alpha, wrapped, written out here.
                let gx = h(px + 1, py - 1) + 2 * h(px + 1, py) + h(px + 1, py + 1)
                    - h(px - 1, py - 1)
                    - 2 * h(px - 1, py)
                    - h(px - 1, py + 1);
                let gy = h(px - 1, py + 1) + 2 * h(px, py + 1) + h(px + 1, py + 1)
                    - h(px - 1, py - 1)
                    - 2 * h(px, py - 1)
                    - h(px + 1, py - 1);
                let (px, py) = (px - s, py - s);
                let p = x.nr.get(px, py);
                let (nx, ny) = (i64::from(p[0]) - 128, i64::from(p[1]) - 128);
                for (g, n) in [(gx, nx), (gy, ny)] {
                    if g.abs() >= 8 && n.abs() >= 2 {
                        total += 1;
                        if g.signum() == -n.signum() {
                            agree += 1;
                        }
                    }
                }
            }
        }
        println!("{}: {agree} of {total} agree", x.name);
        assert!(total > 1000, "{}: too few sloped texels", x.name);
        assert!(agree * 100 >= total * 95, "{}: {agree} of {total}", x.name);
    }
}

#[test]
fn height_in_alpha_is_used() {
    let (_, t) = shipped();
    for x in t {
        let (_, hm) = means(&x.albedo);
        let mut lo = 255u8;
        let mut hi = 0u8;
        for p in x.albedo.rgba.chunks_exact(4) {
            lo = lo.min(p[3]);
            hi = hi.max(p[3]);
        }
        println!("{}: height mean {hm}, {lo}..{hi}", x.name);
        assert!((110..=150).contains(&hm), "{}: height mean {hm}", x.name);
        assert!(hi - lo >= 100, "{}: height spans only {lo}..{hi}", x.name);
    }
}

/// The raised features carry the high heights: grass clumps, crack plates and pebbles are lighter
/// than the low ground on average (the height blend shows the feature on top).
#[test]
fn raised_features_are_high() {
    let (_, t) = shipped();
    for name in ["grass_green", "grass_dry", "earth_cracked", "stone_pebbles"] {
        let x = tile(t, name);
        let (mut hi_l, mut n_hi, mut lo_l, mut n_lo) = (0i64, 0i64, 0i64, 0i64);
        for p in x.albedo.rgba.chunks_exact(4) {
            let l = i64::from(luma([i32::from(p[0]), i32::from(p[1]), i32::from(p[2])]));
            if p[3] >= 150 {
                hi_l += l;
                n_hi += 1;
            } else if p[3] < 90 {
                lo_l += l;
                n_lo += 1;
            }
        }
        assert!(n_hi > 0 && n_lo > 0, "{name}");
        println!("{name}: high {} low {}", hi_l / n_hi, lo_l / n_lo);
        assert!(hi_l / n_hi > lo_l / n_lo, "{name}");
    }
}

/// Roughness (blue of the normal map) inside the plan's range per layer, and the range is used.
#[test]
fn roughness_in_the_plan_range() {
    let (_, t) = shipped();
    // grass 0.85-0.95, dry 0.9-1.0, earth 0.8-0.9, mud 0.35-0.6 (wet), stone 0.6-0.8; in 1/255.
    let want = [
        ("grass_green", 216, 243),
        ("grass_dry", 229, 255),
        // Trodden soil since WP11.18c3: dry crumbs at 0.8 to 0.9, damp hollows and small stones far smoother.
        ("earth_cracked", 50, 240),
        ("mud", 89, 153),
        ("stone_pebbles", 153, 204),
    ];
    for (name, lo, hi) in want {
        let x = tile(t, name);
        let b: Vec<u8> = x.nr.rgba.chunks_exact(4).map(|p| p[2]).collect();
        let (mn, mx) = (*b.iter().min().unwrap(), *b.iter().max().unwrap());
        println!("{name}: roughness {mn}..{mx}");
        assert!(mn >= lo && mx <= hi, "{name}: {mn}..{mx} not in {lo}..{hi}");
        assert!(mx - mn >= (hi - lo) / 3, "{name}: roughness barely varies");
    }
}

// ---------------------------------------------------------------- manifest and cost

#[test]
fn manifest_names_the_files_and_their_means() {
    let (c, t) = shipped();
    let text = sf_terrain_gen::manifest::to_ron(c, t, grounds(), deck());
    let m: Manifest = ron::from_str(&text).unwrap();
    assert_eq!((m.side, m.tile_mm), (512, 4000));
    let names: Vec<&str> = m.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "grass_green",
            "grass_dry",
            "earth_cracked",
            "mud",
            "stone_pebbles"
        ]
    );
    for (e, x) in m.layers.iter().zip(t) {
        assert_eq!(e.albedo, format!("{}_albedo.png", x.name));
        assert_eq!(e.nr, format!("{}_nr.png", x.name));
        let (mean, h) = means(&x.albedo);
        assert_eq!((e.mean, e.height_mean), ((mean[0], mean[1], mean[2]), h));
        assert_eq!(
            (x.albedo.w, x.albedo.h, x.nr.w, x.nr.h),
            (512, 512, 512, 512)
        );
    }
    for (e, x) in m.layers.iter().zip(t) {
        let f = far_mean(&x.albedo);
        assert_eq!(e.far_mean, (f[0], f[1], f[2]));
    }
    assert_eq!(m.layers.iter().map(|l| l.check_mix_pct).sum::<u32>(), 100);
    let entries = [("ore", &m.ore), ("road", &m.road), ("rock", &m.rock)];
    for ((name, e), o) in entries.into_iter().zip(grounds()) {
        let (mean, h) = means(&o.tile.albedo);
        let f = far_mean(&o.tile.albedo);
        assert_eq!(o.tile.name, name);
        assert_eq!(
            (e.name.as_str(), &e.albedo, &e.nr),
            (
                name,
                &format!("{name}_albedo.png"),
                &format!("{name}_nr.png")
            )
        );
        assert_eq!((e.mean, e.height_mean), ((mean[0], mean[1], mean[2]), h));
        assert_eq!(e.far_mean, (f[0], f[1], f[2]));
        assert_eq!(
            (e.stone_mean, e.stone_pct),
            (o.stone_mean.into(), o.stone_pct)
        );
        assert_eq!(e.relief_mm, o.relief_mm);
    }
    let (mean, h) = means(&deck().albedo);
    let f = far_mean(&deck().albedo);
    let e = &m.deck;
    assert_eq!(
        (e.name.as_str(), e.albedo.as_str(), e.nr.as_str()),
        ("deck", "deck_albedo.png", "deck_nr.png")
    );
    assert_eq!((e.mean, e.height_mean), ((mean[0], mean[1], mean[2]), h));
    assert_eq!(e.far_mean, (f[0], f[1], f[2]));
}

#[test]
fn gpu_byte_cost_is_modest() {
    let (_, t) = shipped();
    let mut total = 0u64;
    for x in t
        .iter()
        .chain(grounds().iter().map(|g| &g.tile))
        .chain([deck()])
    {
        for img in [&x.albedo, &x.nr] {
            // RGBA8 with a full mip chain is a third more than the base level.
            total += u64::from(img.w) * u64::from(img.h) * 4 * 4 / 3;
        }
    }
    println!("GPU bytes with mips: {total}");
    // 18 x 1 MiB x 4/3 = 24 MiB (the ore ground of WP11.11j4a is the sixth pair, road and rock of WP11.18c3 two more, the
    // deck of WP11.18c4 the ninth).
    assert!(total <= 24 * 1024 * 1024, "{total}");
}

// ---------------------------------------------------------------- look at game scale (fix round)

/// Luma standard deviation of an image, in 1/10 steps.
fn luma_std10(img: &Image) -> i64 {
    let n = (img.rgba.len() / 4) as i64;
    let l: Vec<i64> = img
        .rgba
        .chunks_exact(4)
        .map(|t| 54 * i64::from(t[0]) + 183 * i64::from(t[1]) + 19 * i64::from(t[2]))
        .collect();
    let mean = l.iter().sum::<i64>() / n;
    let var = l.iter().map(|v| (v - mean) * (v - mean)).sum::<i64>() / n;
    // l is luma times 256: std * 10 = sqrt(var) * 10 / 256.
    isqrt(var as u64) as i64 * 10 / 256
}

/// The pattern must survive the first mips the start zoom samples: luma std of the linear-light
/// 128 and 64 texel levels (25-30 px/m at the start zoom reads about the 128 level). Stone: at least
/// 14 and 9; mud at least 7 at 128. The numbers of every layer are printed.
#[test]
fn detail_survives_the_start_zoom() {
    let (_, t) = shipped();
    for x in t {
        let l128 = luma_std10(&downscale_linear(&x.albedo, 4));
        let l64 = luma_std10(&downscale_linear(&x.albedo, 8));
        println!(
            "{}: luma std 512 {}, 128 {l128}, 64 {l64} (1/10)",
            x.name,
            luma_std10(&x.albedo)
        );
        let (min128, min64) = match x.name.as_str() {
            "stone_pebbles" => (140, 90),
            "mud" => (70, 0),
            _ => (0, 0),
        };
        assert!(l128 >= min128, "{}: 128 level luma std {l128}/10", x.name);
        assert!(l64 >= min64, "{}: 64 level luma std {l64}/10", x.name);
    }
}

/// Decoded normal: (x, y, z) in 1/127, z rebuilt.
fn tilt_of(p: &[u8]) -> (i64, i64) {
    let (nx, ny, nz) = nxyz([p[0], p[1], p[2], p[3]]);
    // Tilt = length of the xy part, in 1/1000.
    (isqrt((nx * nx + ny * ny) as u64) as i64 * 1000 / 127, nz)
}

/// No needles: the mean tilt (length of the normal's xy part) is at most 0.45 and the rebuilt z
/// at least 0.5 on every texel of every layer.
#[test]
fn normals_are_not_needles() {
    let (_, t) = shipped();
    for x in t {
        let n = (x.nr.rgba.len() / 4) as i64;
        let (mut sum, mut min_z) = (0i64, 127i64);
        for p in x.nr.rgba.chunks_exact(4) {
            let (tilt, z) = tilt_of(p);
            sum += tilt;
            min_z = min_z.min(z);
        }
        println!("{}: mean tilt {}/1000, min z {min_z}/127", x.name, sum / n);
        assert!(sum / n <= 450, "{}: mean tilt {}/1000", x.name, sum / n);
        assert!(min_z * 2 >= 127, "{}: z {min_z}/127", x.name);
    }
}

/// Mud has puddles and clods: >= 15 % of the texels in the lowest fifth of the roughness range
/// (water) and >= 40 % in the top two fifths; the water is >= 6 luma darker than the rest and flat
/// (mean tilt <= 0.03); the clods (the top fifth of the roughness range: drier) have a mean tilt of
/// at least 0.10.
#[test]
fn mud_has_puddles_and_clods() {
    let (c, t) = shipped();
    let l = c.layers.iter().find(|l| l.name == "mud").unwrap();
    let x = tile(t, "mud");
    let (r0, r1) = (i64::from(l.roughness.0), i64::from(l.roughness.1));
    let fifth = |b: u8| ((i64::from(b) - r0) * 5 / (r1 - r0 + 1)).clamp(0, 4);
    let (mut wet, mut dry, mut clod) = (0i64, 0i64, 0i64);
    let (mut wet_l, mut rest_l, mut wet_t, mut clod_t) = (0i64, 0i64, 0i64, 0i64);
    for (a, p) in x.albedo.rgba.chunks_exact(4).zip(x.nr.rgba.chunks_exact(4)) {
        let lu = 54 * i64::from(a[0]) + 183 * i64::from(a[1]) + 19 * i64::from(a[2]);
        let (tilt, _) = tilt_of(p);
        let f = fifth(p[2]);
        if f == 0 {
            wet += 1;
            wet_l += lu;
            wet_t += tilt;
        } else {
            rest_l += lu;
        }
        if f >= 3 {
            dry += 1;
        }
        if f == 4 {
            clod += 1;
            clod_t += tilt;
        }
    }
    let n = (x.nr.rgba.len() / 4) as i64;
    let rest = n - wet;
    assert!(wet > 0 && rest > 0 && clod > 0);
    let darker10 = (rest_l / rest - wet_l / wet) * 10 / 256;
    println!(
        "mud: wet {}%, top two fifths {}%, water {darker10}/10 luma darker, water tilt {}/1000, \
         clod tilt {}/1000 ({}% clod)",
        wet * 100 / n,
        dry * 100 / n,
        wet_t / wet,
        clod_t / clod,
        clod * 100 / n
    );
    assert!(wet * 100 >= 15 * n, "too little water");
    assert!(dry * 100 >= 40 * n, "too little dry ground");
    assert!(darker10 >= 60, "water only {darker10}/10 darker");
    assert!(wet_t / wet <= 30, "water not flat");
    assert!(clod_t / clod >= 100, "clods flat");
}

/// No blotch the size of the tile: the luma means of the 1 m blocks (16 per tile) have a standard
/// deviation of at most 1.2 for every layer (a large one shows as a plaid every 4 m at 32 px/m).
#[test]
fn no_tile_sized_blotch() {
    let (c, t) = shipped();
    let block = c.side * 1000 / c.tile_mm;
    for x in t {
        let nb = c.side / block;
        let mut means = Vec::new();
        for by in 0..nb {
            for bx in 0..nb {
                let mut sum = 0i64;
                for y in 0..block {
                    for xx in 0..block {
                        let p = x.albedo.get(bx * block + xx, by * block + y);
                        sum += 54 * i64::from(p[0]) + 183 * i64::from(p[1]) + 19 * i64::from(p[2]);
                    }
                }
                // Luma in 1/100.
                means.push(sum * 100 / 256 / i64::from(block * block));
            }
        }
        let m = means.iter().sum::<i64>() / means.len() as i64;
        let var = means.iter().map(|v| (v - m) * (v - m)).sum::<i64>() / means.len() as i64;
        let std100 = isqrt(var as u64) as i64;
        println!("{}: 1 m block luma std {std100}/100", x.name);
        assert!(std100 <= 120, "{}: 1 m blocks std {std100}/100", x.name);
    }
}

/// Every field repeats exactly once per tile, so a seam of any amplitude is caught (the statistical
/// test above only catches loud ones): each layer's whole pattern at (x + side, y) and (x, y + side)
/// equals the pattern at (x, y), and so do the raw fields at every size the layers use.
#[test]
fn every_field_repeats_exactly_once_per_tile() {
    let (c, _) = shipped();
    let g = Grid {
        side: c.side,
        tile_mm: c.tile_mm,
    };
    let s = c.side;
    let probes: Vec<(u32, u32)> = (0..300u32)
        .map(|i| ((i * 97 + 13) % s, (i * 61 + 7) % s))
        .chain([(0, 0), (s - 1, s - 1), (0, s - 1), (s - 1, 0)])
        .collect();
    for l in &c.layers {
        for &(x, y) in &probes {
            let here = sample(&g, l, x, y);
            assert_eq!(
                here,
                sample(&g, l, x + s, y),
                "{} at ({x}, {y}), +x",
                l.name
            );
            assert_eq!(
                here,
                sample(&g, l, x, y + s),
                "{} at ({x}, {y}), +y",
                l.name
            );
        }
        let mut sizes = vec![l.patch_mm, l.feature_mm, l.feature2_mm];
        for mm in [l.patch_mm, l.feature_mm, l.feature2_mm] {
            sizes.extend([
                mm / 2,
                mm / 3,
                mm / 4,
                mm / 5,
                mm / 6,
                mm * 2 / 3,
                mm * 3 / 4,
            ]);
        }
        sizes.extend(pebble_cells(l));
        for mm in sizes.into_iter().filter(|&mm| mm > 0) {
            for &(x, y) in probes.iter().step_by(10) {
                let f = g.fbm(l.seed, x, y, mm, 3);
                assert_eq!(f, g.fbm(l.seed, x + s, y, mm, 3), "fbm {mm} mm");
                assert_eq!(f, g.fbm(l.seed, x, y + s, mm, 3), "fbm {mm} mm");
                let v = g.voronoi(l.seed, x, y, mm, 90);
                assert_eq!(v, g.voronoi(l.seed, x + s, y, mm, 90), "voronoi {mm} mm");
                assert_eq!(v, g.voronoi(l.seed, x, y + s, mm, 90), "voronoi {mm} mm");
            }
        }
    }
}

/// (layer, arithmetic sRGB mean, far mean = linear-light mean as sRGB).
const FAR_MEANS: [(&str, [u8; 3], [u8; 3]); 5] = [
    ("grass_green", [74, 90, 25], [75, 91, 25]),
    ("grass_dry", [102, 95, 47], [104, 96, 47]),
    ("earth_cracked", [113, 91, 61], [116, 93, 63]),
    ("mud", [60, 50, 37], [61, 51, 38]),
    ("stone_pebbles", [116, 112, 102], [119, 115, 105]),
];

// ---------------------------------------------------------------- the ore ground (WP11.11j4a)

/// The ore tile as shipped: the literals of `terrain_gen.ron` a picture was judged on.
#[test]
fn the_shipped_ore_config_is_pinned() {
    let o = Config::shipped().ore;
    assert_eq!((o.name.as_str(), o.seed), ("ore", 1602));
    assert_eq!(
        o.stone_ramp,
        [[112, 54, 24], [173, 89, 28], [212, 124, 36], [231, 156, 58]]
    );
    assert_eq!(o.crust_ramp, [[72, 46, 34], [98, 64, 45], [122, 82, 56]]);
    assert_eq!((o.dust, o.dust_pct), ([128, 72, 42], 45));
    assert_eq!(
        (o.strand_cells, o.strand_bend_pct, o.strand_pct, o.ridge_mm),
        ((5, 11), 7, 50, 200)
    );
    let stones: Vec<(u32, (u32, u32), i32)> = o
        .stones
        .iter()
        .map(|s| (s.count, s.radius_mm, s.tone_pct))
        .collect();
    assert_eq!(
        stones,
        [
            (35, (340, 620), -6),
            (52, (170, 290), -6),
            (70, (70, 130), -18),
            (90, (22, 42), -22)
        ]
    );
}

/// The ore tile repeats without a seam, in colour, height, slope and rank. The rank is one number for a whole stone,
/// so its steps are few and high; it is judged by the same rule as the rest.
#[test]
fn the_ore_tile_repeats_without_a_seam() {
    let t = &ore_tile().tile;
    if let Err(e) = tiles_cleanly(&t.albedo, 4) {
        panic!("ore albedo: {e}");
    }
    if let Err(e) = tiles_cleanly(&t.nr, 4) {
        panic!("ore nr: {e}");
    }
}

/// The rank says when a stone goes: every value has the same share of the tile, so a field shows as much of its stone
/// as its fill says; what goes last stands higher than what goes first.
#[test]
fn the_rank_of_the_ore_is_its_share_of_the_tile() {
    let t = &ore_tile().tile;
    let n = t.nr.rgba.len() / 4;
    let ranks: Vec<u8> = t.nr.rgba.chunks_exact(4).map(|p| p[3]).collect();
    for r in (16..=240).step_by(16) {
        let under = ranks.iter().filter(|&&v| u32::from(v) < r).count();
        let (got, want) = (1000 * under / n, 1000 * r as usize / 255);
        assert!(
            got.abs_diff(want) <= 25,
            "rank {r}: {got} of 1000 under it, {want} wanted"
        );
    }
    // High ground keeps its stones longest: the last third stands higher than the first third to go.
    let mean_height = |keep: &dyn Fn(u8) -> bool| {
        let heights: Vec<u64> = ranks
            .iter()
            .zip(t.albedo.rgba.chunks_exact(4))
            .filter(|(r, _)| keep(**r))
            .map(|(_, p)| u64::from(p[3]))
            .collect();
        heights.iter().sum::<u64>() / heights.len() as u64
    };
    let (last, first) = (mean_height(&|r| r < 85), mean_height(&|r| r >= 170));
    println!("mean height of the last third to go {last}, of the first {first}");
    assert!(last > first + 40, "{last} against {first}");
}

/// The ground between the stones is dark: a deep texel (a gap, or the open brown earth between two heaps) is under
/// 5/9 as light as a high one, and the orange stones
/// are over half the tile.
#[test]
fn the_ore_is_dense_with_dark_gaps() {
    let o = ore_tile();
    assert!(
        (50..=65).contains(&o.stone_pct),
        "{} percent stone",
        o.stone_pct
    );
    let mean_luma = |keep: &dyn Fn(u8) -> bool| {
        let l: Vec<i64> = o
            .tile
            .albedo
            .rgba
            .chunks_exact(4)
            .filter(|p| keep(p[3]))
            .map(|p| i64::from(luma([p[0], p[1], p[2]].map(i32::from))))
            .collect();
        l.iter().sum::<i64>() / l.len() as i64
    };
    let (low, high) = (mean_luma(&|h| h < 40), mean_luma(&|h| h > 140));
    println!("mean luma low {low}, high {high}");
    assert!(9 * low < 5 * high, "low {low}, high {high}");
}

// ---------------------------------------------------------------- road, rock and soil (WP11.18c3)

/// The numbers of the three new grounds that a picture was judged on: mean and contrast, and the stones by size.
#[test]
fn the_shipped_road_rock_and_soil_are_pinned() {
    let c = Config::shipped();
    type Stones = Vec<(u32, (u32, u32), (u32, u32))>;
    let stones = |g: &sf_terrain_gen::config::GroundCfg| -> Stones {
        g.stones
            .iter()
            .map(|s| (s.count, s.radius_mm, s.rank_pct))
            .collect()
    };
    let grade =
        |g: &sf_terrain_gen::config::GroundCfg| g.grade.as_ref().map(|g| (g.mean, g.contrast));
    assert_eq!(
        (c.road.seed, grade(&c.road)),
        (1701, Some(([166, 134, 90], 13)))
    );
    assert_eq!(
        (c.rock.seed, grade(&c.rock)),
        (1803, Some(([144, 134, 117], 17)))
    );
    // The soil takes the mean and the contrast of its layer.
    assert_eq!((c.soil.seed, grade(&c.soil)), (1311, None));
    let all = (0, 100);
    assert_eq!(
        stones(&c.road),
        [
            (26, (55, 95), all),
            (260, (24, 52), all),
            (1900, (16, 26), all)
        ]
    );
    assert_eq!(
        stones(&c.rock),
        [
            (6, (680, 1050), (62, 100)),
            (22, (280, 560), (45, 90)),
            (130, (110, 260), (22, 60)),
            (620, (32, 100), (0, 36)),
        ]
    );
    assert_eq!(
        stones(&c.soil),
        [
            (60, (70, 120), all),
            (520, (34, 70), all),
            (2600, (17, 34), all),
            (3600, (16, 20), all),
        ]
    );
    assert_eq!((c.soil.prints.count, c.soil.roots.count), (22, 16));
}

#[test]
fn road_and_rock_repeat_without_a_seam() {
    for g in &grounds()[1..] {
        for (what, img) in [("albedo", &g.tile.albedo), ("nr", &g.tile.nr)] {
            println!("{} {what}: {:?}", g.tile.name, seam_steps(img));
            if let Err(e) = tiles_cleanly(img, 4) {
                panic!("{} {what}: {e}", g.tile.name);
            }
        }
    }
}

/// The mean of the texels of a ground that `keep` takes by (height, rank), and their share of the tile, percent.
fn part_of(g: &OreTile, keep: impl Fn(u8, u8) -> bool) -> ([i64; 3], i64) {
    let (mut sum, mut n) = ([0i64; 3], 0i64);
    for (a, r) in g
        .tile
        .albedo
        .rgba
        .chunks_exact(4)
        .zip(g.tile.nr.rgba.chunks_exact(4))
    {
        if keep(a[3], r[3]) {
            n += 1;
            (0..3).for_each(|k| sum[k] += i64::from(a[k]));
        }
    }
    let all = (g.tile.albedo.rgba.len() / 4) as i64;
    (sum.map(|v| v / n.max(1)), n * 100 / all)
}

/// Rock is warm stone with earth in its gaps, not a white field of chips: its mean is redder than blue by 25, no stone is
/// near white, the low ground between the stones is darker and browner than what stands out of it, and large slabs lie
/// among the rubble: they are the first to go at the foot of the rock, and stand higher than the rubble that stays.
#[test]
fn rock_is_warm_stone_of_every_size_with_earth_in_the_gaps() {
    let g = &grounds()[2];
    let (mean, _) = part_of(g, |_, _| true);
    let (gap, gap_pct) = part_of(g, |h, _| h < 50);
    let (stone, _) = part_of(g, |h, _| h > 120);
    let mut light: Vec<i32> = g
        .tile
        .albedo
        .rgba
        .chunks_exact(4)
        .map(|p| luma([p[0], p[1], p[2]].map(i32::from)))
        .collect();
    light.sort_unstable();
    let p99 = light[light.len() * 99 / 100];
    println!(
        "rock: mean {mean:?}, gaps {gap:?} ({gap_pct} percent), stones {stone:?}, lightest hundredth from luma {p99}"
    );
    assert!(mean[0] >= mean[2] + 25, "cold: {mean:?}");
    assert!(p99 <= 185, "near white: {p99}");
    assert!((8..=35).contains(&gap_pct), "{gap_pct} percent low ground");
    assert!(gap[1] + 15 <= stone[1], "gaps {gap:?}, stones {stone:?}");
    assert!(
        gap[0] * stone[2] > stone[0] * gap[2],
        "the gaps are no browner: {gap:?} against {stone:?}"
    );
    let height = |keep: &dyn Fn(u8) -> bool| {
        let h: Vec<u64> = g
            .tile
            .albedo
            .rgba
            .chunks_exact(4)
            .zip(g.tile.nr.rgba.chunks_exact(4))
            .filter(|(_, r)| keep(r[3]))
            .map(|(a, _)| u64::from(a[3]))
            .collect();
        h.iter().sum::<u64>() / h.len() as u64
    };
    let (slabs, rubble) = (height(&|r| r >= 170), height(&|r| r < 85));
    println!("rock: height of the first third to go {slabs}, of the last {rubble}");
    assert!(slabs > rubble + 20, "{slabs} against {rubble}");
}

/// The road is trodden earth: far calmer than rock, and its stones are pressed in and few.
#[test]
fn the_road_is_flat_beside_the_rock() {
    let tilt = |g: &OreTile| {
        let t = g.tile.nr.rgba.chunks_exact(4).map(|p| tilt_of(p).0);
        t.sum::<i64>() / i64::from(g.tile.nr.w * g.tile.nr.h)
    };
    let (road, rock) = (tilt(&grounds()[1]), tilt(&grounds()[2]));
    println!("mean tilt: road {road}/1000, rock {rock}/1000");
    assert!(road * 3 <= rock * 2, "{road} against {rock}");
}

// ---------------------------------------------------------------- the deck of a bridge (WP11.18c4)

#[test]
fn the_shipped_deck_is_pinned() {
    let d = Config::shipped().deck;
    assert_eq!((d.name.as_str(), d.seed, d.planks), ("deck", 1904, 14));
    assert_eq!(
        (d.width_var_pct, d.edge_mm, d.gap_mm, d.joint_mm),
        (70, 22, 30, 14)
    );
    assert_eq!((d.jointed_pct, d.step_pct, d.relief_mm), (45, 26, 34));
    assert_eq!(
        d.ramp,
        [
            [70, 58, 50],
            [118, 106, 94],
            [160, 148, 134],
            [196, 188, 176]
        ]
    );
    assert_eq!((d.tone_pct, d.grain_pct), (70, 120));
    assert_eq!((d.grey, d.grey_pct), ([142, 146, 148], 70));
    assert_eq!((d.damp_pct, d.stain_pct, d.gap_floor_pct), (35, 45, 8));
    assert_eq!((d.nail_mm, d.nail_color), (11, [44, 36, 32]));
    assert_eq!((d.grade.mean, d.grade.contrast), ([131, 123, 96], 14));
}

/// The deck is old timber, a warm grey-brown: no plank of it has the hue of the red or the vermilion player. (How far it stays from them and from the other grounds as drawn: `terrain_readability.rs`.) It repeats without a
/// seam, its normals are no needles, and the alpha of `nr` holds the middle of each plank.
#[test]
fn the_deck_is_weathered_timber() {
    let t = deck();
    let (mean, _) = means(&t.albedo);
    for (got, want) in mean.into_iter().zip([131u8, 123, 96]) {
        assert!(got.abs_diff(want) <= 1, "{mean:?}");
    }
    let (n, mut middles) = (t.nr.w, Vec::new());
    for y in 0..n {
        let sum = (0..n).fold([0u32; 3], |s, x| {
            let p = t.albedo.get(x, y);
            std::array::from_fn(|k| s[k] + u32::from(p[k]))
        });
        // Red is at most 1.6 times blue, as the road's is 1.8 and the red player's 5.3.
        assert!(sum[0] * 5 <= sum[2] * 8, "row {y}: {sum:?}");
        let a = t.nr.get(0, y)[3];
        assert!((0..n).all(|x| t.nr.get(x, y)[3] == a), "row {y}");
        if middles.last() != Some(&a) {
            middles.push(a);
        }
        // No plank is wider than an eighth of the tile.
        let at = (y * 255 / n) as u8;
        assert!(a.abs_diff(at) <= 16, "row {y}: middle {a}");
    }
    assert!(middles.is_sorted() && middles.len() == 14, "{middles:?}");
    for (what, img, chans) in [("albedo", &t.albedo, 4), ("nr", &t.nr, 3)] {
        println!("deck {what}: {:?}", seam_steps(img));
        if let Err(e) = tiles_cleanly(img, chans) {
            panic!("deck {what}: {e}");
        }
    }
    // No needles: mean tilt as in `normals_are_not_needles`; the plank edges may be steeper than the other tiles' texels.
    let n = (t.nr.rgba.len() / 4) as i64;
    let tilts = t.nr.rgba.chunks_exact(4).map(tilt_of);
    let (sum, min_z) = tilts.fold((0i64, 127i64), |(s, m), (tilt, z)| (s + tilt, m.min(z)));
    println!("deck nr: mean tilt {}/1000, min z {min_z}/127", sum / n);
    assert!(sum / n <= 450, "deck: mean tilt {}/1000", sum / n);
    assert!(min_z * 10 >= 127 * 2, "deck: z {min_z}/127");
}

/// Mean height of a row of texels.
fn row_height(img: &Image, y: u32) -> u32 {
    (0..img.w).map(|x| u32::from(img.get(x, y)[3])).sum::<u32>() / img.w
}

/// The engine moves every next tile along the planks by whole joists, begins it at another gap and turns its rows about. That cuts no board, because the tile
/// begins and ends in a gap, and the nails of all rows stay in line: moved by a joist, the places of the nails are nail places again.
#[test]
fn a_tile_of_planks_may_be_moved_by_a_joist() {
    let img = &deck().albedo;
    let mean = (0..img.h).map(|y| row_height(img, y)).sum::<u32>() / img.h;
    for y in [0, img.h - 1] {
        let h = row_height(img, y);
        assert!(h * 3 <= mean, "row {y} lies at {h}, the deck at {mean}");
    }
    // Rows of planks: 14 gaps, the one across the edge of the tile counted once.
    let low: Vec<bool> = (0..img.h).map(|y| row_height(img, y) * 2 <= mean).collect();
    let gaps = (0..img.h as usize)
        .filter(|&y| low[y] && !low[(y + 1) % low.len()])
        .count();
    assert_eq!(gaps, 14);
    // The tile begins at one of four of these gaps.
    let shader = include_str!("../../../assets/shaders/terrain.wgsl");
    let starts = shader
        .split_once("DECK_STARTS: vec4<f32> = vec4<f32>(")
        .and_then(|(_, rest)| rest.split_once(')'))
        .unwrap()
        .0;
    let starts: Vec<f32> = starts
        .split(',')
        .map(|v| v.trim().parse().unwrap())
        .collect();
    assert_eq!(starts.len(), 4);
    for s in starts {
        let y = (s * img.h as f32).round() as usize;
        assert!(
            low[y] && low[(y + low.len() - 1) % low.len()],
            "no gap at {s}"
        );
    }
    // The shader counts the same joists.
    let joists = format!("DECK_JOISTS: f32 = {}.0;", sf_terrain_gen::deck::JOISTS);
    assert!(shader.contains(&joists), "{joists}");
    // The dark, smooth heads of the nails stand at the joists, 500 mm and every 1000 mm on, and nowhere else.
    let nr = &deck().nr;
    let mut at_joist = [0u32; 2];
    for y in 0..nr.h {
        for x in 0..nr.w {
            if nr.get(x, y)[2] < 90 {
                let off = (x % 128).abs_diff(64);
                at_joist[usize::from(off > 9)] += 1;
            }
        }
    }
    assert!(
        at_joist[0] > 100 && at_joist[1] * 20 <= at_joist[0],
        "{at_joist:?}"
    );
}
