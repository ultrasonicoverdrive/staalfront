//! Tests of `sf_fx_gen` (WP11.12f): the config is pinned as literals, every output is pinned by
//! length and FNV-1a, and the pictures are judged by the rules the engine packages rely on.

use sf_fx_gen::config::{CONFIG_RON, Config, DecalKind, FlipKind};
use sf_fx_gen::image::Image;
use sf_fx_gen::manifest::Manifest;
use sf_fx_gen::noise::{Wrap, fbm3, hash, isqrt, value3};
use sf_fx_gen::{Rendered, flipbook, render};
use std::sync::OnceLock;

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn shipped() -> &'static (Config, Rendered) {
    static CELL: OnceLock<(Config, Rendered)> = OnceLock::new();
    CELL.get_or_init(|| {
        let c = Config::shipped();
        let r = render(&c);
        (c, r)
    })
}

// ---------------------------------------------------------------- config

#[test]
fn shipped_config_is_pinned() {
    let c = Config::shipped();
    let d = &c.decals;
    assert_eq!(d.file, "ground_decals.png");
    assert_eq!((d.atlas_size, d.padding), (1024, 4));
    assert_eq!(d.palette.apron_dry, [98, 88, 70]);
    assert_eq!(d.palette.apron_mud, [56, 48, 38]);
    assert_eq!(d.palette.scorch_core, [30, 28, 26]);
    assert_eq!(d.palette.scorch_edge, [62, 57, 51]);
    assert_eq!(d.palette.crater_floor, [46, 40, 33]);
    assert_eq!(d.palette.crater_slope, [88, 77, 62]);
    assert_eq!(d.palette.crater_rim, [134, 118, 96]);
    assert_eq!(d.palette.crater_ejecta, [92, 82, 66]);
    assert_eq!(d.palette.track_dark, [50, 43, 35]);
    assert_eq!(d.palette.track_ridge, [76, 67, 54]);
    assert_eq!(d.palette.atlas_bleed, [84, 74, 60]);
    // (name, kind, size, world mm, seed, radius, irregularity, softness, noise px, octaves, alpha)
    type Want = (
        &'static str,
        DecalKind,
        (u32, u32),
        (u32, u32),
        u32,
        [u32; 6],
    );
    let want: [Want; 12] = [
        (
            "apron_a",
            DecalKind::Apron,
            (256, 256),
            (12000, 12000),
            101,
            [80, 14, 34, 64, 4, 235],
        ),
        (
            "apron_b",
            DecalKind::Apron,
            (256, 256),
            (12000, 12000),
            102,
            [76, 18, 38, 56, 4, 225],
        ),
        (
            "apron_c",
            DecalKind::Apron,
            (256, 256),
            (12000, 12000),
            103,
            [82, 12, 30, 72, 4, 230],
        ),
        (
            "scorch_a",
            DecalKind::Scorch,
            (128, 128),
            (3600, 3600),
            201,
            [78, 18, 40, 32, 4, 240],
        ),
        (
            "scorch_b",
            DecalKind::Scorch,
            (128, 128),
            (3600, 3600),
            202,
            [72, 22, 38, 28, 4, 235],
        ),
        (
            "scorch_c",
            DecalKind::Scorch,
            (128, 128),
            (3600, 3600),
            203,
            [80, 16, 42, 36, 4, 240],
        ),
        (
            "crater_small_a",
            DecalKind::Crater,
            (128, 128),
            (2400, 2400),
            301,
            [82, 10, 20, 24, 3, 245],
        ),
        (
            "crater_small_b",
            DecalKind::Crater,
            (128, 128),
            (2400, 2400),
            302,
            [80, 12, 22, 24, 3, 245],
        ),
        (
            "crater_medium_a",
            DecalKind::Crater,
            (192, 192),
            (4000, 4000),
            303,
            [82, 11, 20, 32, 4, 245],
        ),
        (
            "crater_medium_b",
            DecalKind::Crater,
            (192, 192),
            (4000, 4000),
            304,
            [79, 14, 22, 32, 4, 245],
        ),
        (
            "crater_large",
            DecalKind::Crater,
            (256, 256),
            (6000, 6000),
            305,
            [81, 13, 20, 48, 4, 245],
        ),
        (
            "track_strip",
            DecalKind::Track,
            (64, 128),
            (3200, 6400),
            401,
            [50, 6, 14, 32, 3, 235],
        ),
    ];
    assert_eq!(d.entries.len(), want.len());
    for (e, w) in d.entries.iter().zip(&want) {
        assert_eq!(e.name, w.0);
        assert_eq!(e.kind, w.1);
        assert_eq!(e.size_px, w.2, "{}", e.name);
        assert_eq!(e.world_mm, w.3, "{}", e.name);
        assert_eq!(e.seed, w.4, "{}", e.name);
        let got = [
            e.radius_pct,
            e.irregularity_pct,
            e.softness_pct,
            e.noise_px,
            e.octaves,
            e.peak_alpha,
        ];
        assert_eq!(got, w.5, "{}", e.name);
    }
    let t = d.entries.last().unwrap();
    assert_eq!((t.band_pct, t.bars), (30, 16));

    // (name, kind, file, frame px, frames, frame ms, world mm, seed)
    let books = [
        (
            "smoke_puff",
            FlipKind::Smoke,
            "smoke_puff.png",
            128,
            64,
            100,
            4000,
            501,
        ),
        (
            "dust_puff",
            FlipKind::Dust,
            "dust_puff.png",
            96,
            64,
            80,
            5000,
            601,
        ),
        (
            "explosion_smoke",
            FlipKind::Burst,
            "explosion_smoke.png",
            128,
            64,
            50,
            6000,
            701,
        ),
    ];
    assert_eq!(c.flipbooks.len(), 3);
    for (f, b) in c.flipbooks.iter().zip(&books) {
        assert_eq!((f.name.as_str(), f.kind, f.file.as_str()), (b.0, b.1, b.2));
        assert_eq!((f.frame_px, f.grid, f.frames), (b.3, (8, 8), b.4));
        assert_eq!((f.frame_ms, f.world_mm, f.seed), (b.5, (b.6, b.6), b.7));
    }
    // (radius start, end, aspect, centre y start, end, irregularity, softness, core, lo, hi,
    //  flow, evolve, bump, alpha, fade in, fade out, max frame delta)
    let shape: [[i32; 17]; 3] = [
        [
            34, 68, 100, 30, -12, 30, 55, 30, 28, 72, 8, 9, 260, 235, 14, 38, 5,
        ],
        [
            24, 52, 150, 34, 16, 28, 70, 25, 30, 74, 5, 8, 200, 200, 10, 55, 3,
        ],
        [
            22, 68, 100, 18, -14, 34, 50, 38, 25, 70, 14, 16, 300, 245, 0, 50, 9,
        ],
    ];
    for (f, w) in c.flipbooks.iter().zip(&shape) {
        let got = [
            f.radius_start_pct as i32,
            f.radius_end_pct as i32,
            f.aspect_pct as i32,
            f.center_y_start_pct,
            f.center_y_end_pct,
            f.irregularity_pct as i32,
            f.softness_pct as i32,
            f.core_pct as i32,
            f.tex_lo_pct as i32,
            f.tex_hi_pct as i32,
            f.flow_pct as i32,
            f.evolve_pct as i32,
            f.bump_pct as i32,
            f.peak_alpha as i32,
            f.fade_in_pct as i32,
            f.fade_out_pct as i32,
            f.max_frame_delta as i32,
        ];
        assert_eq!(&got, w, "{}", f.name);
    }
    // WP11.12r: the decal normal atlas.
    let n = &c.decals.normals;
    assert_eq!(n.file, "ground_decals_nrm.png");
    assert_eq!((n.track_depth_mm, n.track_ridge_mm), (60, 25));
    assert_eq!((n.crater_depth_permille, n.crater_rim_permille), (70, 18));
    let p = &c.preview;
    assert_eq!((p.ground, p.sky), ([88, 90, 62], [150, 158, 166]));
    assert_eq!((p.light, p.ambient_pct), ((-3, 4, 5), 38));
    assert_eq!((p.frame_step, p.frame_view_px), (8, 128));
    assert_eq!(p.scene_size, (576, 512));
    assert_eq!(p.scene.len(), 7);
}

#[test]
fn config_checks_reject_bad_values() {
    // A Windows checkout may hold the file with CRLF line ends.
    let text = CONFIG_RON.replace("\r\n", "\n");
    let bad = |from: &str, to: &str| -> String {
        assert!(text.contains(from), "{from}");
        Config::parse(&text.replacen(from, to, 1)).expect_err(to)
    };
    assert!(bad("atlas_size: 1024", "atlas_size: 2048").contains("atlas_size"));
    assert!(
        bad(
            "radius_pct: 80, irregularity_pct: 14",
            "radius_pct: 90, irregularity_pct: 14"
        )
        .contains("border")
    );
    assert!(bad("size_px: (64, 128)", "size_px: (64, 100)").contains("tile"));
    assert!(bad("name: \"apron_b\"", "name: \"apron_a\"").contains("twice"));
    assert!(
        bad(
            "frame_px: 128, grid: (8, 8), frames: 64,\n         frame_ms: 100",
            "frame_px: 160, grid: (8, 8), frames: 64,\n         frame_ms: 100"
        )
        .contains("larger")
    );
    assert!(
        bad(
            "tex_lo_pct: 28, tex_hi_pct: 72",
            "tex_lo_pct: 80, tex_hi_pct: 72"
        )
        .contains("out of range")
    );
    assert!(bad("(\"apron_a\", 20", "(\"nothing\", 20").contains("scene"));
    // The cross bars must divide the strip into periods of at least 4 texels (WP11.12r).
    assert!(bad("bars: 16", "bars: 15").contains("bars must divide"));
    assert!(bad("bars: 16", "bars: 64").contains("bars must divide"));
    assert!(bad("track_ridge_mm: 25", "track_ridge_mm: 70").contains("normals"));
    assert!(bad("crater_depth_permille: 70", "crater_depth_permille: 0").contains("normals"));
    assert!(
        bad(
            "file: \"ground_decals_nrm.png\"",
            "file: \"ground_decals.png\""
        )
        .contains("normals")
    );
}

// ---------------------------------------------------------------- noise

#[test]
fn noise_is_pinned_and_deterministic() {
    assert_eq!(hash(1, 2, 3, 4), 3_599_050_822);
    assert_eq!(value3(9, 300, -700, 12, Wrap::default()), 947);
    assert_eq!(fbm3(9, 300, -700, 12, 4, Wrap::default()), 1592);
    // Literals of the integer functions (a change here changes every picture).
    assert_eq!(isqrt(0), 0);
    assert_eq!(isqrt(15), 3);
    assert_eq!(isqrt(16), 4);
    assert_eq!(
        isqrt(u64::from(u32::MAX) * u64::from(u32::MAX)),
        u64::from(u32::MAX)
    );
    let v = value3(9, 300, -700, 12, Wrap::default());
    assert!((0..4096).contains(&v));
    let f = fbm3(9, 300, -700, 12, 4, Wrap::default());
    assert!((0..4096).contains(&f));
    assert_eq!(f, fbm3(9, 300, -700, 12, 4, Wrap::default()));
}

#[test]
fn wrapped_noise_repeats_after_its_period() {
    let wrap = Wrap { x: 0, y: 4 };
    for y in (-500..500).step_by(37) {
        for x in (0..800).step_by(53) {
            // The period is 4 cells = 1024 Q8 units at the base octave, and 4 << k later on.
            assert_eq!(
                fbm3(3, x, y, 100, 4, wrap),
                fbm3(3, x, y + 1024, 100, 4, wrap),
                "x {x} y {y}"
            );
        }
    }
    // Without the wrap it does not repeat.
    assert_ne!(
        fbm3(3, 100, 100, 0, 4, Wrap::default()),
        fbm3(3, 100, 1124, 0, 4, Wrap::default())
    );
}

// ---------------------------------------------------------------- pins

fn pins() -> Vec<(String, usize, u64)> {
    let (c, r) = shipped();
    let mut out = Vec::new();
    for (name, bytes) in sf_fx_gen::files_of(c, r) {
        out.push((name, bytes.len(), fnv1a(&bytes)));
    }
    out.push((
        "atlas.rgba".to_owned(),
        r.atlas.image.rgba.len(),
        fnv1a(&r.atlas.image.rgba),
    ));
    out.push((
        "normals.rgba".to_owned(),
        r.normals.rgba.len(),
        fnv1a(&r.normals.rgba),
    ));
    out.push((
        "sprites.rgba".to_owned(),
        r.sprites.rgba.len(),
        fnv1a(&r.sprites.rgba),
    ));
    for (f, s) in c.flipbooks.iter().zip(&r.sheets) {
        out.push((format!("{}.rgba", f.name), s.rgba.len(), fnv1a(&s.rgba)));
    }
    out
}

/// (output, byte length, FNV-1a 64), pinned as literals. The `.png` rows depend on the `png`
/// crate's encoder (Cargo.lock pins it); the `.rgba` rows are the raw pixels.
const PINS: [(&str, usize, u64); 14] = [
    ("ground_decals.png", 630191, 0xef57b1b7b5e893cd),
    ("ground_decals_nrm.png", 211059, 0xcfaf215bf3654eb3),
    ("ground_craters.png", 710476, 0x0883822c1bb19deb),
    ("fx_atlas.png", 1057988, 0x40b2d712d9c1eabf),
    ("smoke_puff.png", 287012, 0x92011f98e35a041e),
    ("dust_puff.png", 121886, 0x78dfbf6b889231bd),
    ("explosion_smoke.png", 350385, 0x0b1958a62ac48c22),
    ("fx_manifest.ron", 6060, 0x5db726e82a5a6dd8),
    ("atlas.rgba", 4194304, 0x5d7a9c8128ee99c8),
    ("normals.rgba", 4194304, 0xb8bb269973673f18),
    ("sprites.rgba", 8388608, 0xb9c9c7ef306e19ce),
    ("smoke_puff.rgba", 4194304, 0xba1b5a293020afe1),
    ("dust_puff.rgba", 2359296, 0x883ccc1214368f74),
    ("explosion_smoke.rgba", 4194304, 0xac03a4b36e74839a),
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
    let a = sf_fx_gen::files_of(&c, &render(&c));
    let b = sf_fx_gen::files_of(&c, &render(&c));
    assert_eq!(a, b);
}

#[test]
fn committed_files_match_the_generator() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fx");
    for (name, bytes) in sf_fx_gen::files() {
        let mut on_disk = std::fs::read(dir.join(&name)).unwrap_or_default();
        // A Windows checkout may hold the manifest with CRLF line ends; the PNGs are binary.
        if name.ends_with(".ron") {
            on_disk.retain(|&b| b != b'\r');
        }
        assert!(
            on_disk == bytes,
            "{name} is out of date: run cargo run -p sf_fx_gen"
        );
    }
}

// ---------------------------------------------------------------- decals

fn entry_image(r: &Rendered, name: &str) -> Image {
    let e = r.atlas.entries.iter().find(|e| e.name == name).unwrap();
    let mut img = Image::new(e.w, e.h, [0; 4]);
    for y in 0..e.h {
        for x in 0..e.w {
            img.set(x, y, r.atlas.image.get(e.x + x, e.y + y));
        }
    }
    img
}

#[test]
fn every_decal_has_coverage_and_a_soft_edge() {
    let (c, r) = shipped();
    for e in &c.decals.entries {
        let img = entry_image(r, &e.name);
        let n = (img.w * img.h) as usize;
        let alphas: Vec<u8> = img.rgba.chunks(4).map(|p| p[3]).collect();
        let solid = alphas.iter().filter(|&&a| a >= 128).count();
        let soft = alphas.iter().filter(|&&a| (24..=232).contains(&a)).count();
        let (min_solid, min_soft) = match e.kind {
            DecalKind::Apron => (n / 10, n / 20),
            DecalKind::Scorch => (n / 10, n / 25),
            DecalKind::Crater => (n / 5, n / 25),
            DecalKind::Track => (n / 8, n / 25),
        };
        assert!(
            solid >= min_solid,
            "{}: only {solid}/{n} texels solid",
            e.name
        );
        assert!(soft >= min_soft, "{}: only {soft}/{n} texels soft", e.name);
        // Never fully covered: the decal is a patch, not a tile.
        assert!(solid < n * 9 / 10, "{}: {solid}/{n} solid", e.name);
        assert!(
            alphas.iter().all(|&a| u32::from(a) <= e.peak_alpha),
            "{}",
            e.name
        );
    }
}

#[test]
fn no_decal_touches_its_border() {
    let (c, r) = shipped();
    for e in &c.decals.entries {
        let img = entry_image(r, &e.name);
        for y in 0..img.h {
            for x in 0..img.w {
                let side = x == 0 || x == img.w - 1;
                let end = y == 0 || y == img.h - 1;
                // A tiling strip is cut at its ends on purpose; its sides must stay clear.
                let on_border = if e.kind == DecalKind::Track {
                    side
                } else {
                    side || end
                };
                if on_border {
                    assert!(
                        img.get(x, y)[3] <= 8,
                        "{} at ({x}, {y}) alpha {}",
                        e.name,
                        img.get(x, y)[3]
                    );
                }
            }
        }
    }
}

#[test]
fn transparent_texels_next_to_opaque_ones_are_not_black() {
    let (_, r) = shipped();
    let img = &r.atlas.image;
    let mut checked = 0;
    for y in 0..img.h {
        for x in 0..img.w {
            let p = img.get(x, y);
            if p[3] > 8 {
                continue;
            }
            // Every transparent texel of the atlas carries a colour, never black.
            assert!(
                p[0].max(p[1]).max(p[2]) >= 24,
                "black transparent texel at ({x}, {y}): {p:?}"
            );
            // Near a solid texel (within 3 texels) the colour is close to that texel's colour.
            let mut near = None;
            'search: for dy in -3i32..=3 {
                for dx in -3i32..=3 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= img.w as i32 || ny >= img.h as i32 {
                        continue;
                    }
                    let n = img.get(nx as u32, ny as u32);
                    if n[3] >= 128 {
                        near = Some(n);
                        break 'search;
                    }
                }
            }
            if let Some(n) = near {
                let d: i32 = (0..3)
                    .map(|c| (i32::from(p[c]) - i32::from(n[c])).abs())
                    .sum();
                assert!(
                    d <= 140,
                    "bleed at ({x}, {y}) differs by {d}: {p:?} vs {n:?}"
                );
                checked += 1;
            }
        }
    }
    assert!(
        checked > 300,
        "only {checked} transparent texels near a solid one"
    );
}

#[test]
fn manifest_rects_are_inside_and_apart() {
    let (c, r) = shipped();
    let text = sf_fx_gen::manifest::to_ron(c, r);
    let m: Manifest = ron::from_str(&text).expect("manifest parses");
    let a = &m.decal_atlas;
    assert_eq!(a.size, (r.atlas.image.w, r.atlas.image.h));
    assert!(a.size.0 <= 1024 && a.size.1 <= 1024);
    assert_eq!(a.entries.len(), c.decals.entries.len());
    let pad = a.padding;
    for ((e, cfg), placed) in a
        .entries
        .iter()
        .zip(&c.decals.entries)
        .zip(&r.atlas.entries)
    {
        assert_eq!(e.name, cfg.name);
        assert_eq!((e.rect.x, e.rect.y), (placed.x, placed.y), "{}", e.name);
        assert_eq!((e.rect.w, e.rect.h), cfg.size_px);
        assert_eq!(e.world_mm, cfg.world_mm);
        assert!(e.rect.x >= pad && e.rect.y >= pad, "{}", e.name);
        assert!(e.rect.x + e.rect.w + pad <= a.size.0, "{}", e.name);
        assert!(e.rect.y + e.rect.h + pad <= a.size.1, "{}", e.name);
        assert_eq!(e.tile_y, e.kind == DecalKind::Track);
    }
    for (i, p) in a.entries.iter().enumerate() {
        for q in &a.entries[i + 1..] {
            // Padded rectangles must not overlap, so a bilinear tap never reaches another entry.
            let apart = p.rect.x + p.rect.w + pad <= q.rect.x.saturating_sub(pad)
                || q.rect.x + q.rect.w + pad <= p.rect.x.saturating_sub(pad)
                || p.rect.y + p.rect.h + pad <= q.rect.y.saturating_sub(pad)
                || q.rect.y + q.rect.h + pad <= p.rect.y.saturating_sub(pad);
            assert!(apart, "{} and {} overlap", p.name, q.name);
        }
    }
    assert_eq!(m.flipbooks.len(), c.flipbooks.len());
    for (e, f) in m.flipbooks.iter().zip(&c.flipbooks) {
        assert_eq!(
            (e.name.as_str(), e.kind, e.file.as_str()),
            (f.name.as_str(), f.kind, f.file.as_str())
        );
        assert_eq!(e.size, (f.grid.0 * f.frame_px, f.grid.1 * f.frame_px));
        assert!(e.size.0 <= 1024 && e.size.1 <= 1024);
        assert_eq!(
            (e.frame_px, e.grid, e.frames, e.frame_ms),
            (f.frame_px, f.grid, f.frames, f.frame_ms)
        );
        assert_eq!(e.world_mm, f.world_mm);
    }
}

#[test]
fn manifest_literals_of_the_shipped_atlas() {
    // The first and last entries' rectangles, as the engine will read them.
    let (_, r) = shipped();
    let first = &r.atlas.entries[0];
    assert_eq!((first.x, first.y, first.w, first.h), (4, 4, 256, 256));
    assert_eq!(r.atlas.entries.len(), 12);
    assert_eq!(r.atlas.image.w, 1024);
}

#[test]
fn track_strip_tiles_along_its_length() {
    let (c, r) = shipped();
    let img = entry_image(r, "track_strip");
    let row_diff = |a: u32, b: u32| -> u32 {
        (0..img.w)
            .map(|x| {
                let (p, q) = (img.get(x, a), img.get(x, b));
                (0..4).map(|k| u32::from(p[k].abs_diff(q[k]))).sum::<u32>()
            })
            .sum()
    };
    let interior_max = (0..img.h - 1).map(|y| row_diff(y, y + 1)).max().unwrap();
    let seam = row_diff(img.h - 1, 0);
    let mean: u32 = (0..img.h - 1).map(|y| row_diff(y, y + 1)).sum::<u32>() / (img.h - 1);
    println!("seam {seam}, interior mean {mean}, max {interior_max}");
    // A seam that is not wrapped is a jump like two unrelated rows; a wrapped one is a normal step.
    assert!(
        seam * 2 <= mean * 3,
        "seam {seam} is rougher than a normal step (mean {mean}, roughest {interior_max})"
    );
    // The padding repeats the other end, so a filter tap across the seam sees the strip.
    let e = r
        .atlas
        .entries
        .iter()
        .find(|e| e.name == "track_strip")
        .unwrap();
    for x in 0..e.w {
        let above = r.atlas.image.get(e.x + x, e.y - 1);
        let last = r.atlas.image.get(e.x + x, e.y + e.h - 1);
        let below = r.atlas.image.get(e.x + x, e.y + e.h);
        let first = r.atlas.image.get(e.x + x, e.y);
        assert_eq!(above, last);
        assert_eq!(below, first);
    }
    assert!(c.decals.padding >= 1);
}

#[test]
fn colours_stay_muted() {
    let (_, r) = shipped();
    // The spread of every solid decal texel (brightest minus darkest channel) stays small: gritty, decolourised.
    for p in r.atlas.image.rgba.chunks(4).filter(|p| p[3] >= 128) {
        let (mx, mn) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
        assert!(mx - mn <= 48, "too saturated: {p:?}");
    }
}

// ---------------------------------------------------------------- flipbooks

fn frame_alpha(f: &sf_fx_gen::config::FlipbookCfg, sheet: &Image, i: u32) -> Vec<u8> {
    let (ox, oy) = flipbook::frame_origin(f, i);
    let mut out = Vec::new();
    for y in 0..f.frame_px {
        for x in 0..f.frame_px {
            out.push(sheet.get(ox + x, oy + y)[3]);
        }
    }
    out
}

#[test]
fn flipbook_frames_change_smoothly() {
    let (c, r) = shipped();
    for (f, sheet) in c.flipbooks.iter().zip(&r.sheets) {
        let mut biggest = 0;
        let mut total = 0;
        let mut prev = frame_alpha(f, sheet, 0);
        for i in 1..f.frames {
            let cur = frame_alpha(f, sheet, i);
            let sum: u32 = prev
                .iter()
                .zip(&cur)
                .map(|(a, b)| u32::from(a.abs_diff(*b)))
                .sum();
            // Mean absolute change in 1/1000 of a grey step, so the bound can be fractional.
            let mean = sum * 1000 / cur.len() as u32;
            biggest = biggest.max(mean);
            total += mean;
            assert!(
                mean <= f.max_frame_delta * 1000,
                "{} frame {i}: mean change {mean}/1000 above {}",
                f.name,
                f.max_frame_delta
            );
            prev = cur;
        }
        // The animation does move.
        assert!(
            total / (f.frames - 1) >= 200,
            "{}: frames barely change",
            f.name
        );
        println!("{} biggest mean change {biggest}/1000", f.name);
    }
}

#[test]
fn flipbook_frames_start_and_end_as_the_kind_needs() {
    let (c, r) = shipped();
    for (f, sheet) in c.flipbooks.iter().zip(&r.sheets) {
        let sum = |i| {
            frame_alpha(f, sheet, i)
                .iter()
                .map(|&a| u32::from(a))
                .sum::<u32>()
        };
        let peak = (0..f.frames).map(sum).max().unwrap();
        let (first, last) = (sum(0), sum(f.frames - 1));
        assert!(
            last * 20 <= peak,
            "{}: last frame still holds {last} of {peak}",
            f.name
        );
        match f.kind {
            // Smoke and dust fade in from nothing; a burst starts at once.
            FlipKind::Smoke | FlipKind::Dust => {
                assert!(
                    first * 10 <= peak,
                    "{}: first frame already {first} of {peak}",
                    f.name
                );
            }
            FlipKind::Burst => assert!(first * 20 >= peak, "{}: first frame empty", f.name),
        }
    }
}

#[test]
fn flipbook_frames_keep_off_their_borders_and_normals_are_sane() {
    let (c, r) = shipped();
    for (f, sheet) in c.flipbooks.iter().zip(&r.sheets) {
        assert_eq!(sheet.w, f.grid.0 * f.frame_px);
        assert!(sheet.w <= 1024 && sheet.h <= 1024);
        for i in 0..f.frames {
            let (ox, oy) = flipbook::frame_origin(f, i);
            for y in 0..f.frame_px {
                for x in 0..f.frame_px {
                    let p = sheet.get(ox + x, oy + y);
                    let edge = x == 0 || y == 0 || x == f.frame_px - 1 || y == f.frame_px - 1;
                    if edge {
                        assert!(
                            p[3] <= 8,
                            "{} frame {i} touches its border at ({x}, {y})",
                            f.name
                        );
                    }
                    if p[3] == 0 {
                        assert_eq!(
                            &p[..3],
                            &[128, 128, 255],
                            "{} frame {i}: empty texel not flat",
                            f.name
                        );
                    }
                    // Length of the decoded normal stays within 4% of 1, and it faces the viewer.
                    let n: Vec<i32> = p[..3].iter().map(|&v| i32::from(v) - 128).collect();
                    let len = isqrt((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) as u64) as i32;
                    assert!((121..=127).contains(&len), "{} normal length {len}", f.name);
                    assert!(n[2] > 0);
                }
            }
        }
    }
}

#[test]
fn flipbook_normals_lean_away_from_the_cloud_centre() {
    // Convention check for the engine: R is x to the right, G is y up. On the right rim of a
    // dense frame the normal leans right (R > 128); on the top rim it leans up (G > 128).
    let (c, r) = shipped();
    let f = &c.flipbooks[0];
    let sheet = &r.sheets[0];
    let i = 30;
    let (ox, oy) = flipbook::frame_origin(f, i);
    let (mut right, mut left, mut up, mut down) = (0i64, 0i64, 0i64, 0i64);
    let s = f.frame_px;
    for y in 0..s {
        for x in 0..s {
            let p = sheet.get(ox + x, oy + y);
            if p[3] == 0 {
                continue;
            }
            let (dx, dy) = (x as i64 - i64::from(s) / 2, y as i64 - i64::from(s) / 2);
            let (nx, ny) = (i64::from(p[0]) - 128, i64::from(p[1]) - 128);
            // Outward = away from the centre; screen up is -y in the image.
            if dx > 0 {
                right += nx;
            } else {
                left += nx;
            }
            if dy < 0 {
                up += ny;
            } else {
                down += ny;
            }
        }
    }
    assert!(right > 0 && left < 0, "x: right {right}, left {left}");
    assert!(up > 0 && down < 0, "y: up {up}, down {down}");
}

#[test]
fn flipbook_normals_are_not_flat_on_the_cloud() {
    // The bump must show: on a dense frame a good share of the covered texels tilt visibly.
    let (c, r) = shipped();
    for (f, sheet) in c.flipbooks.iter().zip(&r.sheets) {
        let i = f.frames / 2;
        let (ox, oy) = flipbook::frame_origin(f, i);
        let (mut covered, mut tilted) = (0, 0);
        for y in 0..f.frame_px {
            for x in 0..f.frame_px {
                let p = sheet.get(ox + x, oy + y);
                if p[3] >= 64 {
                    covered += 1;
                    let tilt = (i32::from(p[0]) - 128).abs() + (i32::from(p[1]) - 128).abs();
                    if tilt >= 12 {
                        tilted += 1;
                    }
                }
            }
        }
        println!("{}: {tilted}/{covered} tilted", f.name);
        assert!(covered > 500, "{}: only {covered} covered texels", f.name);
        assert!(
            tilted * 100 >= covered * 60,
            "{}: {tilted}/{covered} tilted",
            f.name
        );
    }
}

// ---------------------------------------------------------------- sizes

#[test]
fn gpu_byte_cost_is_modest() {
    let (c, r) = shipped();
    // RGBA8 with a full mip chain is a third more than the base level.
    let cost = |imgs: &[&Image]| -> u64 {
        imgs.iter()
            .map(|img| {
                assert!(img.w <= 1024 && img.h <= 1024);
                u64::from(img.w) * u64::from(img.h) * 4 * 4 / 3
            })
            .sum()
    };
    let decals = cost(&[&r.atlas.image]);
    let normals = cost(&[&r.normals]);
    let sheets: Vec<&Image> = r.sheets.iter().collect();
    let flipbooks = cost(&sheets);
    println!("GPU bytes with mips: decals {decals}, normals {normals}, flipbooks {flipbooks}");
    // Each term has its own bound, so a new image (11.12s) adds its own term instead of loosening
    // one total: the colour atlas 5.33 MiB, the decal normal atlas 5.33 MiB (WP11.12r), the three
    // flipbook sheets 13.67 MiB.
    const MIB: u64 = 1024 * 1024;
    assert!(decals <= 5 * MIB + MIB / 2, "decals {decals}");
    assert!(normals <= 5 * MIB + MIB / 2, "normals {normals}");
    assert!(flipbooks <= 14 * MIB, "flipbooks {flipbooks}");
    assert_eq!(c.flipbooks.len() + 1, 4);
}

// ---------------------------------------------------------------- decal normals (WP11.12r)

/// A texel's normal as (x, y, z) components in -1..1 times 127.
fn normal_of(t: [u8; 4]) -> (i32, i32, i32) {
    let (x, y) = (i32::from(t[0]) - 128, i32::from(t[1]) - 128);
    let zz = (127 * 127 - x * x - y * y).max(0);
    (x, y, isqrt(zz as u64) as i32)
}

#[test]
fn the_normal_atlas_has_the_layout_and_alpha_of_the_colour_atlas() {
    let (_, r) = shipped();
    assert_eq!(
        (r.normals.w, r.normals.h),
        (r.atlas.image.w, r.atlas.image.h)
    );
    for (i, (n, c)) in r
        .normals
        .rgba
        .chunks_exact(4)
        .zip(r.atlas.image.rgba.chunks_exact(4))
        .enumerate()
    {
        assert_eq!(n[3], c[3], "alpha of texel {i}");
        assert_eq!(n[2], 255, "blue of texel {i}");
    }
}

#[test]
fn the_normal_atlas_is_flat_outside_the_craters_and_the_track() {
    let (c, r) = shipped();
    let pad = c.decals.padding;
    let inside = |x: u32, y: u32| -> Option<&sf_fx_gen::decals::Placed> {
        r.atlas.entries.iter().find(|e| {
            let tall = if e.tile_y { pad } else { 0 };
            x >= e.x && x < e.x + e.w && y + tall >= e.y && y < e.y + e.h + tall
        })
    };
    let mut relief = std::collections::BTreeMap::new();
    for y in 0..r.normals.h {
        for x in 0..r.normals.w {
            let t = r.normals.get(x, y);
            let flat = t[0] == 128 && t[1] == 128;
            match inside(x, y) {
                Some(e) if matches!(e.kind, DecalKind::Crater | DecalKind::Track) => {
                    if !flat {
                        *relief.entry(e.name.clone()).or_insert(0u32) += 1;
                    }
                }
                _ => assert!(flat, "texel ({x}, {y}) is not flat: {t:?}"),
            }
        }
    }
    // Every crater and the track strip carry relief on a good part of their area.
    for e in &r.atlas.entries {
        if matches!(e.kind, DecalKind::Crater | DecalKind::Track) {
            let n = relief.get(&e.name).copied().unwrap_or(0);
            assert!(
                n * 5 >= e.w * e.h,
                "{}: only {n} texels with relief",
                e.name
            );
        }
    }
}

#[test]
fn the_track_normal_tiles_along_v_and_its_padding_wraps() {
    let (_, r) = shipped();
    let e = r
        .atlas
        .entries
        .iter()
        .find(|e| e.name == "track_strip")
        .unwrap();
    // Row 0 continues row h-1: the rows differ no more than neighbouring rows inside do.
    let row =
        |y: u32| -> Vec<[u8; 4]> { (0..e.w).map(|x| r.normals.get(e.x + x, e.y + y)).collect() };
    // The cross bars repeat every h / bars rows, so a row and the row one bar period further hold
    // nearly the same normals (only the wear noise differs). That must hold across the seam too:
    // the pairs that wrap from the end of the strip to its start differ no more than 1.25 times the
    // pairs inside (plus half a step per texel), in the sum of the R and G differences per row.
    let c = &shipped().0;
    let bars = c
        .decals
        .entries
        .iter()
        .find(|d| d.name == "track_strip")
        .unwrap()
        .bars;
    let period = e.h / bars;
    let pair = |y: u32| -> u32 {
        row(y)
            .iter()
            .zip(row((y + period) % e.h))
            .map(|(p, q)| u32::from(p[0].abs_diff(q[0])) + u32::from(p[1].abs_diff(q[1])))
            .sum()
    };
    let inside: Vec<u32> = (0..e.h - period).map(pair).collect();
    let across: Vec<u32> = (e.h - period..e.h).map(pair).collect();
    let mean_in = inside.iter().sum::<u32>() / inside.len() as u32;
    let mean_across = across.iter().sum::<u32>() / across.len() as u32;
    println!("one bar period apart: inside {mean_in}, across the seam {mean_across} {across:?}");
    assert!(
        mean_across <= mean_in * 5 / 4 + e.w / 2,
        "across the seam {mean_across} > inside {mean_in}"
    );
    // The padding above and below holds the wrapped rows, so a filter tap across the seam is right.
    for x in 0..e.w {
        assert_eq!(
            r.normals.get(e.x + x, e.y - 1),
            r.normals.get(e.x + x, e.y + e.h - 1)
        );
        assert_eq!(
            r.normals.get(e.x + x, e.y + e.h),
            r.normals.get(e.x + x, e.y)
        );
    }
}

/// The cross bars repeat exactly every `h / bars` rows, and the step from the last row back to
/// row 0 is no larger than the largest step inside the strip (WP11.12r fix, mutation M10c).
#[test]
fn the_track_bars_repeat_and_close_the_loop() {
    let (c, _) = shipped();
    let e = c
        .decals
        .entries
        .iter()
        .find(|d| d.name == "track_strip")
        .unwrap();
    let h = e.size_px.1;
    let period = h / e.bars;
    assert_eq!(period * e.bars, h);
    let ridge = |y: u32| sf_fx_gen::decals::track_ridge(e, y % h);
    for y in 0..h {
        assert_eq!(ridge(y), ridge(y + period), "row {y}");
    }
    let inside = (0..h - 1)
        .map(|y| (ridge(y + 1) - ridge(y)).abs())
        .max()
        .unwrap();
    let across = (ridge(0) - ridge(h - 1)).abs();
    println!("largest inside step {inside}, across the loop {across}");
    assert!(inside > 0, "the strip has no bars");
    assert!(across <= inside, "across {across} > inside {inside}");
}

/// The strip's normal is the Sobel of its relief wrapped along v: rows 0 and h-1 in the atlas equal
/// the wrapped result and differ from the clamped one (WP11.12r fix, mutation M10).
#[test]
fn the_track_normal_wraps_along_v() {
    let (c, r) = shipped();
    let d = c
        .decals
        .entries
        .iter()
        .find(|d| d.name == "track_strip")
        .unwrap();
    let e = r
        .atlas
        .entries
        .iter()
        .find(|e| e.name == "track_strip")
        .unwrap();
    let relief = sf_fx_gen::decals::relief_of(c, "track_strip").unwrap();
    let (w, h) = d.size_px;
    let t10 = i64::from(d.world_mm.0 * 10 / w).max(1);
    let mut differs = 0;
    for y in [0, h - 1] {
        for x in 0..w {
            let at = r.normals.get(e.x + x, e.y + y);
            let wrapped = sf_fx_gen::decals::normal_texel(&relief, w, h, x, y, t10, true);
            let clamped = sf_fx_gen::decals::normal_texel(&relief, w, h, x, y, t10, false);
            assert_eq!(&at[..3], &wrapped[..3], "texel ({x}, {y})");
            if wrapped[..2] != clamped[..2] {
                differs += 1;
            }
        }
    }
    println!("{differs} edge texels differ between wrapped and clamped");
    assert!(differs > 0, "the edge rows do not show the wrap");
}

#[test]
fn the_decal_normals_are_sane_and_bowls_lean_inward() {
    let (_, r) = shipped();
    for t in r.normals.rgba.chunks_exact(4) {
        let (_, _, z) = normal_of([t[0], t[1], t[2], t[3]]);
        // z >= 0.3 everywhere (a crater wall is never steeper than about 72 degrees here).
        assert!(z >= 38, "{t:?}");
    }
    // In a crater bowl the ground rises toward the rim, so the normal leans toward the centre:
    // left of the centre it points right (+x), right of it left; above (+y) it points down.
    let e = r
        .atlas
        .entries
        .iter()
        .find(|e| e.name == "crater_large")
        .unwrap();
    let (cx, cy) = (e.x + e.w / 2, e.y + e.h / 2);
    let q = e.w / 5;
    let left = normal_of(r.normals.get(cx - q, cy)).0;
    let right = normal_of(r.normals.get(cx + q, cy)).0;
    let up = normal_of(r.normals.get(cx, cy - q)).1;
    let down = normal_of(r.normals.get(cx, cy + q)).1;
    println!("left {left} right {right} up {up} down {down}");
    assert!(left > 8 && right < -8 && up > 8 && down < -8);
}

/// A reader that does not know `normal_file` (the decal atlas reader of sf_render has no
/// `deny_unknown_fields`) still reads the manifest: the field is additive.
#[test]
fn an_older_manifest_reader_still_parses_the_manifest() {
    #[derive(serde::Deserialize)]
    struct OldAtlas {
        size: (u32, u32),
        entries: Vec<ron::Value>,
    }
    #[derive(serde::Deserialize)]
    struct OldManifest {
        decal_atlas: OldAtlas,
    }
    let (c, r) = shipped();
    let text = sf_fx_gen::manifest::to_ron(c, r);
    let old: OldManifest = ron::from_str(&text).expect("old reader");
    assert_eq!(old.decal_atlas.size, (1024, 1024));
    assert_eq!(old.decal_atlas.entries.len(), 12);
    let new: Manifest = ron::from_str(&text).unwrap();
    assert_eq!(
        new.decal_atlas.normal_file.as_deref(),
        Some("ground_decals_nrm.png")
    );
}

// ---------------------------------------------------------------- craters with relief (WP11.20c)

#[test]
fn a_crater_has_a_bowl_a_rim_and_bare_ground_round_it() {
    let (c, r) = shipped();
    let k = &c.craters;
    let img = &r.craters.image;
    // The byte of the level ground.
    let zero = (255 * k.low_pct / (k.low_pct + k.high_pct)) as i32;
    let mut all = Vec::new();
    let n = k.cell_px - 2 * k.padding;
    for e in &r.craters.entries {
        let mid = n as f32 / 2.0;
        let (mut bowl, mut rim) = ((0i64, 0i64), (0i64, 0i64));
        for y in 0..n {
            for x in 0..n {
                let p = img.get(e.x + x, e.y + y);
                let d = (x as f32 + 0.5 - mid).hypot(y as f32 + 0.5 - mid) / mid;
                let at = d * k.spread_pct as f32 / 100.0;
                let h = i64::from(i32::from(p[2]) - zero);
                if at < 0.5 {
                    bowl = (bowl.0 + h, bowl.1 + 1);
                    assert!(p[3] > 250, "{}: a hole in the bowl", e.name);
                }
                if (0.95..1.1).contains(&at) {
                    rim = (rim.0 + h, rim.1 + 1);
                }
                if x == 0 || y == 0 || x == n - 1 || y == n - 1 {
                    assert!(p[3] <= 8, "{}: cut off at its side", e.name);
                }
            }
        }
        let (bowl, rim) = (bowl.0 / bowl.1, rim.0 / rim.1);
        assert!(bowl < -30 && rim > 10, "{}: bowl {bowl}, rim {rim}", e.name);
        let px: Vec<_> = (0..n)
            .flat_map(|y| (0..n).map(move |x| (x, y)))
            .map(|(x, y)| img.get(e.x + x, e.y + y))
            .collect();
        assert!(!all.contains(&px), "{} is a copy", e.name);
        all.push(px);
    }
    assert_eq!(all.len(), 8);
}
