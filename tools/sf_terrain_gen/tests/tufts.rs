//! Tests of the tuft atlas (WP11.12r r2): pinned outputs, the committed files, the manifest against
//! the atlas, and the plan's checks (11.12r plan check 6): coverage per cell, nothing near a cell
//! edge, roots on the ground line and a clear top, no black bleed, the tint targets, the GPU cost,
//! and how much coverage plain box mips keep.

use std::sync::OnceLock;

use sf_fx_gen::image::Image;
use sf_terrain_gen::config::{CONFIG_RON, Config, TuftKind};
use sf_terrain_gen::manifest::means;
use sf_terrain_gen::tile::Tile;
use sf_terrain_gen::tufts::{self, Atlas, TuftManifest};
use sf_terrain_gen::{all_files, render, render_tufts};

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn shipped() -> &'static (Config, Vec<Tile>, Atlas) {
    static CELL: OnceLock<(Config, Vec<Tile>, Atlas)> = OnceLock::new();
    CELL.get_or_init(|| {
        let c = Config::shipped();
        let t = render(&c);
        let a = render_tufts(&c, &t);
        (c, t, a)
    })
}

#[test]
fn shipped_tuft_config_is_pinned() {
    let c = Config::shipped();
    let t = &c.tufts;
    assert_eq!(
        (t.size, t.cell, t.border, t.lift_pct),
        ((1024, 512), 256, 4, 15)
    );
    // (name, kind, seed, world, count, size, width, spread, lean, dry)
    type Want = (
        &'static str,
        TuftKind,
        u32,
        (u32, u32),
        u32,
        (u32, u32),
        (u32, u32),
        [u32; 3],
    );
    let want: [Want; 8] = [
        (
            "green_a",
            TuftKind::Grass,
            2101,
            (500, 400),
            90,
            (150, 340),
            (3, 6),
            [55, 30, 0],
        ),
        (
            "green_b",
            TuftKind::Grass,
            2102,
            (600, 450),
            110,
            (180, 400),
            (2, 5),
            [70, 35, 0],
        ),
        (
            "green_c",
            TuftKind::Grass,
            2103,
            (450, 300),
            80,
            (100, 260),
            (3, 6),
            [60, 25, 0],
        ),
        (
            "dry_a",
            TuftKind::Dry,
            2201,
            (550, 450),
            80,
            (200, 400),
            (2, 5),
            [60, 40, 100],
        ),
        (
            "dry_b",
            TuftKind::Dry,
            2202,
            (700, 500),
            100,
            (220, 440),
            (2, 4),
            [75, 45, 100],
        ),
        (
            "mixed",
            TuftKind::Grass,
            2301,
            (600, 400),
            100,
            (150, 350),
            (2, 5),
            [70, 35, 35],
        ),
        (
            "stones_a",
            TuftKind::Stones,
            2401,
            (300, 120),
            5,
            (50, 120),
            (40, 70),
            [55, 0, 0],
        ),
        (
            "stones_b",
            TuftKind::Stones,
            2402,
            (250, 100),
            4,
            (40, 100),
            (40, 75),
            [50, 0, 0],
        ),
    ];
    assert_eq!(t.cells.len(), want.len());
    for (c, w) in t.cells.iter().zip(want) {
        let got = (
            c.name.as_str(),
            c.kind,
            c.seed,
            c.world_mm,
            c.count,
            c.size_mm,
            c.width,
            [c.spread_pct, c.lean_pct, c.dry_pct],
        );
        assert_eq!(got, w);
    }
}

#[test]
fn tuft_config_checks_reject_bad_values() {
    let text = CONFIG_RON.replace("\r\n", "\n");
    let bad = |from: &str, to: &str| -> String {
        assert!(text.contains(from), "{from}");
        Config::parse(&text.replacen(from, to, 1)).expect_err(to)
    };
    assert!(bad("cell: 256, border: 4", "cell: 256, border: 0").contains("border"));
    assert!(
        bad(
            "size: (1024, 512), cell: 256",
            "size: (1000, 512), cell: 256"
        )
        .contains("whole cells")
    );
    assert!(bad("(name: \"green_b\"", "(name: \"green_a\"").contains("twice"));
    // A blade as tall as the card would touch the top row.
    assert!(bad("size_mm: (150, 340)", "size_mm: (150, 400)").contains("size_mm"));
    assert!(
        bad(
            "world_mm: (500, 400), count: 90",
            "world_mm: (500, 400), count: 0"
        )
        .contains("out of range")
    );
}

// ---------------------------------------------------------------- pins

fn tuft_files() -> Vec<(String, Vec<u8>)> {
    let (c, t, a) = shipped();
    all_files(
        c,
        t,
        &sf_terrain_gen::ore::build_all(c),
        &sf_terrain_gen::deck::build(c),
        a,
    )
        .into_iter()
        .filter(|(n, _)| n.starts_with("tufts/"))
        .collect()
}

/// (output, byte length, FNV-1a 64); the `.rgba` row is the raw pixels.
const PINS: [(&str, usize, u64); 3] = [
    ("tufts/tufts.png", 265692, 0x107157aa018fc356),
    ("tufts/tufts_manifest.ron", 1471, 0xe33b98a4b450c740),
    ("tufts/tufts.rgba", 2097152, 0x66cf26228bc00e57),
];

#[test]
fn tuft_outputs_are_pinned_by_length_and_fnv() {
    let (_, _, a) = shipped();
    let mut got: Vec<(String, usize, u64)> = tuft_files()
        .into_iter()
        .map(|(n, b)| (n, b.len(), fnv1a(&b)))
        .collect();
    got.push((
        "tufts/tufts.rgba".to_owned(),
        a.image.rgba.len(),
        fnv1a(&a.image.rgba),
    ));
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
fn tuft_output_is_deterministic() {
    let (c, t, a) = shipped();
    let again = render_tufts(c, t);
    assert_eq!(a.image, again.image);
    assert_eq!(tufts::to_ron(c, a), tufts::to_ron(c, &again));
}

#[test]
fn committed_tuft_files_match_the_generator() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/terrain");
    for (name, bytes) in tuft_files() {
        let mut on_disk = std::fs::read(dir.join(&name)).unwrap_or_default();
        if name.ends_with(".ron") {
            on_disk.retain(|&b| b != b'\r');
        }
        assert!(
            on_disk == bytes,
            "{name} is out of date: run cargo run -p sf_terrain_gen"
        );
    }
}

// ---------------------------------------------------------------- manifest

/// Texels of a rect with alpha >= 128.
fn covered(img: &Image, r: (u32, u32, u32, u32)) -> u32 {
    let mut n = 0;
    for y in r.1..r.1 + r.3 {
        for x in r.0..r.0 + r.2 {
            if img.get(x, y)[3] >= 128 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn tuft_manifest_matches_the_atlas() {
    let (c, _, a) = shipped();
    let m: TuftManifest = ron::from_str(&tufts::to_ron(c, a)).unwrap();
    assert_eq!((m.file.as_str(), m.size), ("tufts.png", (1024, 512)));
    assert_eq!(m.cells.len(), 8);
    let cell = c.tufts.cell;
    for (i, e) in m.cells.iter().enumerate() {
        let r = e.rect;
        // Inside the atlas and inside its own cell, the border clear around it.
        assert!(r.0 + r.2 <= m.size.0 && r.1 + r.3 <= m.size.1, "{}", e.name);
        assert_eq!((r.0 % cell, r.1 % cell), (4, 4), "{}", e.name);
        assert_eq!((r.2, r.3), (cell - 8, cell - 8), "{}", e.name);
        // Apart from every other rect.
        for f in &m.cells[i + 1..] {
            let s = f.rect;
            let apart =
                r.0 + r.2 <= s.0 || s.0 + s.2 <= r.0 || r.1 + r.3 <= s.1 || s.1 + s.3 <= r.1;
            assert!(apart, "{} and {} overlap", e.name, f.name);
        }
        assert_eq!(e.root_v, r.1 + r.3 - 1, "{}", e.name);
        let cov = covered(&a.image, r) * 100 / (r.2 * r.3);
        assert_eq!(e.coverage_pct, cov, "{}", e.name);
        let sway = if e.kind == TuftKind::Stones { 0 } else { 100 };
        assert_eq!(e.sway_top_pct, sway, "{}", e.name);
        assert_eq!(e.world_mm, c.tufts.cells[i].world_mm);
    }
    // j2's variants 1..8: 3 green, 2 dry, 1 mixed, 2 stone clusters.
    let kinds: Vec<TuftKind> = m.cells.iter().map(|e| e.kind).collect();
    use TuftKind::{Dry, Grass, Stones};
    assert_eq!(
        kinds,
        [Grass, Grass, Grass, Dry, Dry, Grass, Stones, Stones]
    );
}

// ---------------------------------------------------------------- the plan's checks

#[test]
fn coverage_per_cell_is_in_the_plan_range() {
    let (_, _, a) = shipped();
    for p in &a.cells {
        let (lo, hi) = if p.kind == TuftKind::Stones {
            (10, 30)
        } else {
            (20, 45)
        };
        println!("{}: coverage {} %", p.name, p.coverage_pct);
        assert!(
            (lo..=hi).contains(&p.coverage_pct),
            "{}: coverage {} % not in {lo}..={hi}",
            p.name,
            p.coverage_pct
        );
    }
}

#[test]
fn nothing_within_the_border_of_a_cell_edge() {
    let (c, _, a) = shipped();
    let (cell, b) = (c.tufts.cell, c.tufts.border);
    for y in 0..a.image.h {
        for x in 0..a.image.w {
            let (u, v) = (x % cell, y % cell);
            let near = u < b || v < b || u >= cell - b || v >= cell - b;
            if near {
                assert_eq!(a.image.get(x, y)[3], 0, "alpha at ({x}, {y})");
            }
        }
    }
}

#[test]
fn roots_stand_on_the_ground_line_and_the_top_row_is_clear() {
    let (_, _, a) = shipped();
    for p in &a.cells {
        let r = p.rect;
        let row = |y: u32| {
            (r.0..r.0 + r.2)
                .filter(|&x| a.image.get(x, y)[3] > 0)
                .count()
        };
        println!(
            "{}: root row {} texels, top row {}",
            p.name,
            row(p.root_v),
            row(r.1)
        );
        assert!(row(p.root_v) >= 8, "{}: root row empty", p.name);
        assert_eq!(row(r.1), 0, "{}: top row not clear", p.name);
    }
}

/// The transparent texels carry the cell's mean colour, never black: next to an opaque texel the
/// colour differs by at most 200 in the sum of R, G and B (the decal atlas allows 140; a light dry
/// blade tip in the mixed cell is 158 from the cell mean). A black fill fails the first check.
#[test]
fn transparent_texels_next_to_opaque_ones_are_not_black() {
    let (_, _, a) = shipped();
    let img = &a.image;
    let mut checked = 0;
    for y in 1..img.h - 1 {
        for x in 1..img.w - 1 {
            let p = img.get(x, y);
            if p[3] != 0 {
                continue;
            }
            assert!(p[0].max(p[1]).max(p[2]) >= 24, "black at ({x}, {y}): {p:?}");
            for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let n = img.get((x as i32 + dx) as u32, (y as i32 + dy) as u32);
                if n[3] >= 128 {
                    let d: i32 = (0..3)
                        .map(|c| (i32::from(p[c]) - i32::from(n[c])).abs())
                        .sum();
                    assert!(
                        d <= 200,
                        "bleed at ({x}, {y}) differs by {d}: {p:?} vs {n:?}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 1000, "only {checked} edge texels");
}

/// The alpha-weighted mean colour of a rect.
fn opaque_mean(img: &Image, r: (u32, u32, u32, u32)) -> [i64; 3] {
    let (mut s, mut w) = ([0i64; 3], 0i64);
    for y in r.1..r.1 + r.3 {
        for x in r.0..r.0 + r.2 {
            let p = img.get(x, y);
            for k in 0..3 {
                s[k] += i64::from(p[k]) * i64::from(p[3]);
            }
            w += i64::from(p[3]);
        }
    }
    s.map(|v| v / w.max(1))
}

/// Green and dry tufts sit within 10 RGB (per channel) of their tile's mean colour lifted by
/// `lift_pct` (tips catch the light); worked out here from the tiles, not from the generator.
#[test]
fn tuft_colours_follow_the_ground_tiles() {
    let (c, t, a) = shipped();
    let lifted = |name: &str| -> [i64; 3] {
        let m = means(&t.iter().find(|x| x.name == name).unwrap().albedo).0;
        m.map(|v| i64::from(v) * (100 + i64::from(c.tufts.lift_pct)) / 100)
    };
    for (p, cfg) in a.cells.iter().zip(&c.tufts.cells) {
        let target = match (p.kind, cfg.dry_pct) {
            (TuftKind::Grass, 0) => lifted("grass_green"),
            (TuftKind::Dry, _) => lifted("grass_dry"),
            _ => continue,
        };
        let m = opaque_mean(&a.image, p.rect);
        println!("{}: mean {m:?}, target {target:?}", p.name);
        for k in 0..3 {
            assert!(
                (m[k] - target[k]).abs() <= 10,
                "{}: {m:?} vs {target:?}",
                p.name
            );
        }
    }
}

#[test]
fn tuft_gpu_cost_is_small() {
    let (_, _, a) = shipped();
    // RGBA8 with a full mip chain.
    let bytes = u64::from(a.image.w) * u64::from(a.image.h) * 4 * 4 / 3;
    println!("tuft atlas GPU bytes with mips: {bytes}");
    assert!(bytes * 10 <= 27 * 1024 * 1024, "{bytes}");
}

/// Plain box mips thin the blades out: coverage at alpha >= 128 per level, printed; the floor at
/// the 32 texel level (level 3) is pinned, and the README tells j2 to rescale alpha per level so
/// the cards keep `coverage_pct`.
#[test]
fn coverage_through_plain_mips() {
    let (_, _, a) = shipped();
    let mut lowest = 100;
    for p in &a.cells {
        let r = p.rect;
        let mut cell = Image::new(256, 256, [0; 4]);
        for y in 0..256 {
            for x in 0..256 {
                cell.set(x, y, a.image.get(r.0 - 4 + x, r.1 - 4 + y));
            }
        }
        let mut line = Vec::new();
        for level in 0..=3u32 {
            let img = cell.downscale(1 << level);
            let n = img.rgba.chunks_exact(4).filter(|t| t[3] >= 128).count() as u32;
            line.push(n * 100 / (img.w * img.h));
        }
        println!("{}: coverage per level {line:?} %", p.name);
        if p.kind != TuftKind::Stones {
            lowest = lowest.min(line[3]);
        }
    }
    println!("lowest grass coverage at the 32 texel level: {lowest} %");
    assert!(lowest >= LEVEL3_FLOOR, "{lowest} %");
}

/// The lowest grass-cell coverage at the 32 texel level, as measured (fix round 1).
const LEVEL3_FLOOR: u32 = 18;
