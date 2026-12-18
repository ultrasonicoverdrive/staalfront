//! Tests of `sf_terrain_gen` (WP11.12r): the config is pinned as literals, every output is pinned
//! by length and FNV-1a, and the tiles are judged by the rules the engine package (j1) relies on:
//! no seam, the plan's mean colour and contrast per layer, the minimap rule for the grass-family
//! mix, sane normals that agree with the height, roughness and height ranges.

use std::sync::OnceLock;

use serde::Deserialize;
use sf_fx_gen::image::Image;
use sf_fx_gen::noise::isqrt;
use sf_terrain_gen::config::{CONFIG_RON, Config, Kind};
use sf_terrain_gen::manifest::{Manifest, means};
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
        ("earth_cracked", Kind::Cracked, 1301, [108, 92, 62], 18, 3),
        ("mud", Kind::Mud, 1401, [60, 50, 37], 8, 2),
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
        ([48, 38, 28], [150, 126, 92], [128, 100, 70], 25),
        ([40, 32, 24], [92, 78, 58], [70, 62, 42], 20),
        ([78, 74, 66], [172, 166, 154], [128, 116, 98], 20),
    ];
    for (l, w) in c.layers.iter().zip(colours) {
        assert_eq!((l.low, l.high, l.patch, l.patch_pct), w, "{}", l.name);
    }
    // (patch, feature, feature2, line, density, grain, height, relief, roughness)
    type Shape = ([u32; 6], (u8, u8), u32, (u8, u8));
    let shape: [Shape; 5] = [
        ([600, 48, 34, 12, 72, 6], (70, 230), 30, (217, 242)),
        ([700, 60, 42, 14, 50, 6], (80, 240), 25, (230, 255)),
        ([1200, 420, 150, 16, 0, 5], (20, 200), 12, (204, 230)),
        ([1500, 1000, 60, 300, 30, 3], (50, 210), 15, (89, 153)),
        ([800, 52, 450, 10, 30, 6], (45, 245), 40, (153, 204)),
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
}

// ---------------------------------------------------------------- pins

fn pins() -> Vec<(String, usize, u64)> {
    let (c, t) = shipped();
    let mut out: Vec<(String, usize, u64)> = files_of(c, t)
        .into_iter()
        .map(|(name, bytes)| (name, bytes.len(), fnv1a(&bytes)))
        .collect();
    for x in t {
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
/// crate's encoder (Cargo.lock pins it); the `.rgba` rows are the raw pixels.
const PINS: [(&str, usize, u64); 21] = [
    ("grass_green_albedo.png", 747680, 0x1789889abc89a6cc),
    ("grass_green_nr.png", 704543, 0x0aaf1ec0c6d9f908),
    ("grass_dry_albedo.png", 722074, 0xf7ff5a670d93f355),
    ("grass_dry_nr.png", 628977, 0xfe20d9a8777d9112),
    ("earth_cracked_albedo.png", 692816, 0x313d452be0d80d89),
    ("earth_cracked_nr.png", 592802, 0xf5147b64048198d3),
    ("mud_albedo.png", 515100, 0xb51d86da1378b4e8),
    ("mud_nr.png", 338184, 0x1988743631633e9f),
    ("stone_pebbles_albedo.png", 733985, 0x4fa536ef2a30d2ad),
    ("stone_pebbles_nr.png", 756518, 0xe4d3bb8d7efc676b),
    ("splat_manifest.ron", 1117, 0x9eee1fab848c4298),
    ("grass_green_albedo.rgba", 1048576, 0x7be2890feac236a9),
    ("grass_green_nr.rgba", 1048576, 0x27581d739e1da480),
    ("grass_dry_albedo.rgba", 1048576, 0x10743489417a7769),
    ("grass_dry_nr.rgba", 1048576, 0x765a7b97aaa75556),
    ("earth_cracked_albedo.rgba", 1048576, 0xf4dfa80f3787579b),
    ("earth_cracked_nr.rgba", 1048576, 0xaba02d578efbb202),
    ("mud_albedo.rgba", 1048576, 0x184550ca3ecea934),
    ("mud_nr.rgba", 1048576, 0x6810df398cd20991),
    ("stone_pebbles_albedo.rgba", 1048576, 0xade53df04bc9c62a),
    ("stone_pebbles_nr.rgba", 1048576, 0x97f33d2bbe1348e1),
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
    let a = files_of(&c, &render(&c));
    let (_, t) = shipped();
    let b = files_of(&c, t);
    assert_eq!(a, b);
}

#[test]
fn committed_files_match_the_generator() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/terrain/splat");
    let (c, t) = shipped();
    for (name, bytes) in files_of(c, t) {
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

/// The minimap rule the engine package j1 will rely on: the default grass-family mix of the five
/// layers (shares from the config, means measured on the files) has a mean within 12 RGB of the
/// grass type colour of `terrain_look.ron` and at least 50 RGB from every other type's minimap
/// colour, the ore fill levels included.
#[test]
fn the_grass_mix_reads_as_the_grass_type_on_the_minimap() {
    let (c, t) = shipped();
    let text = include_str!("../../../assets/config/terrain_look.ron");
    let looks: LookFile = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(text)
        .expect("terrain_look.ron");
    let mut mix = [0i64; 3];
    for (l, x) in c.layers.iter().zip(t) {
        let (m, _) = means(&x.albedo);
        for k in 0..3 {
            mix[k] += i64::from(m[k]) * i64::from(l.mix_pct);
        }
    }
    let mix = mix.map(|v| (v + 50) / 100);
    let grass = looks.looks.iter().find(|l| l.terrain == "grass").unwrap();
    assert_eq!(grass.color, (81, 84, 27));
    let d = dist(mix, grass.minimap.unwrap_or(grass.color));
    println!("mix {mix:?}: {d}/10 from the grass type");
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
        println!("  {name} {col:?}: {d}/10");
        assert!(d >= 500, "mix {mix:?} only {d}/10 from {name} {col:?}");
    }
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
        ("earth_cracked", 204, 230),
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
    let text = sf_terrain_gen::manifest::to_ron(c, t);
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
    assert_eq!(m.layers.iter().map(|l| l.mix_pct).sum::<u32>(), 100);
}

#[test]
fn gpu_byte_cost_is_modest() {
    let (_, t) = shipped();
    let mut total = 0u64;
    for x in t {
        for img in [&x.albedo, &x.nr] {
            // RGBA8 with a full mip chain is a third more than the base level.
            total += u64::from(img.w) * u64::from(img.h) * 4 * 4 / 3;
        }
    }
    println!("GPU bytes with mips: {total}");
    // 10 x 1 MiB x 4/3 = 13.3 MiB.
    assert!(total <= 14 * 1024 * 1024, "{total}");
}
