//! Tests of the sprite atlas (WP11.12s): the rules the engine relies on. The bytes are pinned in `fx.rs`.

use sf_fx_gen::config::{CONFIG_RON, Config, SpriteCfg, SpriteKind, SpritesCfg, Turn};
use sf_fx_gen::image::Image;
use sf_fx_gen::manifest::{Alpha, Manifest};
use sf_fx_gen::sprites::{Curve, frame_rect, render};
use std::sync::OnceLock;

fn shipped() -> &'static (SpritesCfg, Image, Curve) {
    static CELL: OnceLock<(SpritesCfg, Image, Curve)> = OnceLock::new();
    CELL.get_or_init(|| {
        let c = Config::shipped().sprites;
        let img = render(&c);
        (c, img, Curve::default())
    })
}

fn entry(name: &str) -> &'static SpriteCfg {
    let e = shipped().0.entries.iter().find(|e| e.name == name);
    e.unwrap_or_else(|| panic!("no {name}"))
}

/// The picture of a frame, inside its gutter.
fn frame(e: &SpriteCfg, i: u32) -> Image {
    let (s, img, _) = shipped();
    let (x, y, w, h) = frame_rect(s, e, i);
    let mut out = Image::new(w, h, [0; 4]);
    for ty in 0..h {
        for tx in 0..w {
            out.set(tx, ty, img.get(x + tx, y + ty));
        }
    }
    out
}

fn texels(img: &Image) -> impl Iterator<Item = (u32, u32, [u8; 4])> + '_ {
    (0..img.h).flat_map(move |y| (0..img.w).map(move |x| (x, y, img.get(x, y))))
}

/// The light of a texel, 0 to 1.
fn light(t: [u8; 4]) -> f64 {
    let c = &shipped().2;
    0.2126 * c.decode(t[0]) + 0.7152 * c.decode(t[1]) + 0.0722 * c.decode(t[2])
}

/// How much is seen of a texel: what it hides or what it lights.
fn seen(t: [u8; 4]) -> f64 {
    (f64::from(t[3]) / 255.0).max(shipped().2.decode(t[0].max(t[1]).max(t[2])))
}

fn mean(img: &Image, f: impl Fn([u8; 4]) -> f64) -> f64 {
    texels(img).map(|(_, _, t)| f(t)).sum::<f64>() / f64::from(img.w * img.h)
}

/// The sRGB bytes (0 to 255) the solid part has without its alpha, averaged in light.
fn matter(imgs: &[Image]) -> [f64; 3] {
    let c = &shipped().2;
    let (mut sum, mut a) = ([0.0; 3], 0.0);
    for img in imgs {
        for (_, _, t) in texels(img) {
            for k in 0..3 {
                sum[k] += c.decode(t[k]);
            }
            a += f64::from(t[3]) / 255.0;
        }
    }
    sum.map(|v| f64::from(c.encode(v / a)))
}

fn frames(e: &SpriteCfg) -> Vec<Image> {
    (0..e.frames).map(|i| frame(e, i)).collect()
}

#[test]
fn the_shipped_layout_is_pinned() {
    let s = &shipped().0;
    assert_eq!(
        (s.file.as_str(), s.size, s.cell_px, s.gutter),
        ("fx_atlas.png", (2048, 1024), 128, 4)
    );
    type Row = (
        &'static str,
        (u32, u32),
        (u32, u32),
        u32,
        u32,
        (u32, u32),
        Turn,
        bool,
    );
    // Name, first cell, cells of a frame, frames, milliseconds, size, turn, lit.
    let want: [Row; 12] = [
        (
            "earth",
            (0, 0),
            (2, 2),
            12,
            100,
            (6500, 6500),
            Turn::Upright,
            true,
        ),
        (
            "flame",
            (8, 2),
            (1, 1),
            16,
            60,
            (1500, 2500),
            Turn::Upright,
            false,
        ),
        (
            "fireball",
            (0, 4),
            (1, 1),
            16,
            50,
            (3500, 3500),
            Turn::Free,
            false,
        ),
        (
            "wisp",
            (0, 5),
            (1, 1),
            8,
            200,
            (3000, 3000),
            Turn::Upright,
            true,
        ),
        (
            "dust",
            (8, 5),
            (1, 1),
            8,
            80,
            (3000, 3000),
            Turn::Upright,
            true,
        ),
        ("chunk", (0, 6), (1, 1), 8, 0, (400, 400), Turn::Free, true),
        (
            "spark",
            (8, 6),
            (1, 1),
            4,
            0,
            (600, 100),
            Turn::Along,
            false,
        ),
        (
            "ember",
            (12, 6),
            (1, 1),
            4,
            0,
            (150, 150),
            Turn::Free,
            false,
        ),
        (
            "muzzle_rifle",
            (0, 7),
            (1, 1),
            4,
            0,
            (900, 900),
            Turn::Along,
            false,
        ),
        (
            "muzzle_machine_gun",
            (4, 7),
            (1, 1),
            4,
            0,
            (1100, 1100),
            Turn::Along,
            false,
        ),
        (
            "muzzle_cannon",
            (8, 7),
            (2, 1),
            3,
            0,
            (3600, 1800),
            Turn::Along,
            false,
        ),
        (
            "dot",
            (14, 7),
            (1, 1),
            1,
            0,
            (1000, 1000),
            Turn::Free,
            false,
        ),
    ];
    let got: Vec<Row> = s
        .entries
        .iter()
        .map(|e| {
            let name: &'static str = &e.name;
            (
                name, e.cell, e.span, e.frames, e.frame_ms, e.world_mm, e.turn, e.lit,
            )
        })
        .collect();
    assert_eq!(got, want);
    let loops: Vec<_> = s
        .entries
        .iter()
        .filter(|e| e.loops)
        .map(|e| e.kind)
        .collect();
    assert_eq!(loops, [SpriteKind::Flame]);
}

#[test]
fn a_broken_atlas_is_refused() {
    let bad = |from: &str, to: &str, why: &str| {
        assert!(CONFIG_RON.contains(from), "{from}");
        let e = Config::parse(&CONFIG_RON.replacen(from, to, 1)).expect_err(why);
        assert!(e.contains(why), "{e}");
    };
    bad("size: (2048, 1024)", "size: (4096, 1024)", "out of range");
    bad("gutter: 4", "gutter: 0", "out of range");
    bad("gutter: 4", "gutter: 3", "out of range");
    for thick in ["300", "1300", "1100", "900"] {
        let had = format!(", thick_pct: {thick})");
        bad(&had, ")", "a cloud needs thick_pct");
    }
    bad("cell: (8, 5)", "cell: (7, 5)", "a cell is taken");
    bad("cell: (14, 7)", "cell: (16, 7)", "outside the atlas");
    bad("name: \"ember\"", "name: \"spark\"", "twice");
    bad(
        "frame_ms: 60, loops: true",
        "frame_ms: 0, loops: true",
        "do not agree",
    );
    bad(
        "frame_ms: 0,\n             world_mm: (400, 400)",
        "frame_ms: 10,\n             world_mm: (400, 400)",
        "do not agree",
    );
}

#[test]
fn the_curve_is_the_srgb_curve() {
    let c = Curve::default();
    for b in 0..=255u8 {
        let v = f64::from(b) / 255.0;
        let want = if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        };
        assert!((c.decode(b) - want).abs() < 1e-12, "{b}");
        assert_eq!(c.encode(want), b);
    }
    assert_eq!((c.encode(-1.0), c.encode(2.0)), (0, 255));
}

/// Matter never gives more light than it hides; fire does, so that it adds.
#[test]
fn colours_are_premultiplied() {
    let (s, _, curve) = shipped();
    for e in &s.entries {
        let all = frames(e);
        if e.lit || e.kind == SpriteKind::Dot {
            for (i, img) in all.iter().enumerate() {
                // A shell has a hot heart in its first frames.
                if e.kind == SpriteKind::Earth && i < 3 {
                    continue;
                }
                for (x, y, t) in texels(img) {
                    let most = curve.decode(t[0].max(t[1]).max(t[2]));
                    // One step of the alpha and one of the colour.
                    let room = f64::from(t[3]) / 255.0 + 0.006;
                    assert!(most <= room, "{} {i} at {x},{y}: {t:?}", e.name);
                }
            }
        } else if e.kind != SpriteKind::Fireball {
            let a = all
                .iter()
                .map(|i| mean(i, |t| f64::from(t[3]) / 255.0))
                .sum::<f64>()
                / all.len() as f64;
            assert!(a < 0.25, "{}: mean alpha {a}", e.name);
            let adds = all
                .iter()
                .flat_map(|i| texels(i).map(|(_, _, t)| t).collect::<Vec<_>>())
                .any(|t| curve.decode(t[0]) > f64::from(t[3]) / 255.0 + 0.3);
            assert!(adds, "{} does not add light", e.name);
        }
    }
}

#[test]
fn gutters_and_spare_cells_are_empty_and_no_frame_is_cut_off() {
    let (s, img, _) = shipped();
    let mut inside = vec![false; (img.w * img.h) as usize];
    for e in &s.entries {
        for i in 0..e.frames {
            let (x, y, w, h) = frame_rect(s, e, i);
            assert!(x + w + s.gutter <= img.w && y + h + s.gutter <= img.h);
            // As the manifest tells the engine: whole cells of 128 with 4 clear texels on every side.
            let cell = (
                e.cell.0 + i % e.columns * e.span.0,
                e.cell.1 + i / e.columns * e.span.1,
            );
            assert_eq!(
                (x, y, w, h),
                (
                    cell.0 * 128 + 4,
                    cell.1 * 128 + 4,
                    e.span.0 * 128 - 8,
                    e.span.1 * 128 - 8
                ),
                "{} {i}",
                e.name
            );
            for ty in y..y + h {
                for tx in x..x + w {
                    let at = &mut inside[(ty * img.w + tx) as usize];
                    assert!(!*at, "{} {i} lies over another", e.name);
                    *at = true;
                }
            }
            for (tx, ty, t) in texels(&frame(e, i)) {
                if tx == 0 || ty == 0 || tx == w - 1 || ty == h - 1 {
                    assert!(seen(t) < 0.01, "{} {i}: {t:?} at its side", e.name);
                }
            }
        }
    }
    for (x, y, t) in texels(img) {
        if !inside[(y * img.w + x) as usize] {
            assert_eq!(t, [0; 4], "outside every frame at {x},{y}");
        }
    }
}

#[test]
fn the_manifest_says_what_the_atlas_holds() {
    let c = Config::shipped();
    let r = sf_fx_gen::render(&c);
    let m: Manifest = ron::from_str(&sf_fx_gen::manifest::to_ron(&c, &r)).unwrap();
    let a = &m.sprite_atlas;
    assert_eq!(a.alpha, Alpha::Premultiplied);
    assert_eq!((a.size, a.cell_px, a.gutter), ((2048, 1024), 128, 4));
    assert_eq!((r.sprites.w, r.sprites.h), a.size);
    assert_eq!(a.entries.len(), c.sprites.entries.len());
    for (m, e) in a.entries.iter().zip(&c.sprites.entries) {
        assert_eq!(
            (&m.name, m.kind, m.cell, m.span),
            (&e.name, e.kind, e.cell, e.span)
        );
        assert_eq!(
            (m.columns, m.frames, m.frame_ms, m.loops),
            (e.columns, e.frames, e.frame_ms, e.loops)
        );
        assert_eq!(
            (m.world_mm, m.pivot_pct, m.turn, m.lit),
            (e.world_mm, e.pivot_pct, e.turn, e.lit)
        );
    }
}

/// Mean difference of what is seen between two frames.
fn change(a: &Image, b: &Image) -> f64 {
    texels(a)
        .map(|(x, y, t)| {
            let u = b.get(x, y);
            (0..4).map(|k| f64::from(t[k].abs_diff(u[k]))).sum::<f64>() / 4.0
        })
        .sum::<f64>()
        / f64::from(a.w * a.h)
}

#[test]
fn books_run_smoothly_and_the_flame_comes_round() {
    for (name, most) in [
        ("earth", 13.0),
        ("flame", 26.0),
        ("fireball", 16.0),
        ("wisp", 12.0),
        ("dust", 9.0),
    ] {
        let all = frames(entry(name));
        let steps: Vec<f64> = all.windows(2).map(|w| change(&w[0], &w[1])).collect();
        println!("{name}: {steps:.1?}");
        for (i, s) in steps.iter().enumerate() {
            assert!((0.1..most).contains(s), "{name} {i}: {s}");
        }
        if name == "flame" {
            let round = change(&all[all.len() - 1], &all[0]);
            let worst = steps.iter().copied().fold(0.0, f64::max);
            assert!(round <= worst, "the flame jumps: {round} over {worst}");
            // It does move: half a book away is another flame.
            assert!(change(&all[0], &all[8]) > steps[0]);
        }
    }
}

#[test]
fn every_entry_fills_its_frame_as_it_should() {
    // The share of a frame that is seen, percent: the least and the most over the frames.
    for (name, lo, hi) in [
        ("earth", 4.0, 45.0),
        ("flame", 20.0, 55.0),
        ("fireball", 5.0, 50.0),
        ("wisp", 12.0, 50.0),
        ("dust", 8.0, 45.0),
        ("chunk", 25.0, 50.0),
        ("spark", 3.0, 15.0),
        ("ember", 1.5, 15.0),
        ("muzzle_rifle", 5.0, 20.0),
        ("muzzle_machine_gun", 8.0, 30.0),
        ("muzzle_cannon", 15.0, 45.0),
    ] {
        let part: Vec<f64> = frames(entry(name))
            .iter()
            .map(|i| 100.0 * mean(i, |t| if seen(t) > 0.05 { 1.0 } else { 0.0 }))
            .collect();
        println!("{name}: {part:.1?}");
        for p in part {
            assert!((lo..=hi).contains(&p), "{name}: {p} %");
        }
    }
}

/// The dot is the disc of `effect.wgsl`: `t * t * (3 - 2 t)`, `t = 1 - distance / radius`.
#[test]
fn the_dot_is_the_particle_of_before() {
    let img = frame(entry("dot"), 0);
    let r = f64::from(img.w) / 2.0;
    let curve = &shipped().2;
    for (x, y, t) in texels(&img) {
        let d = (f64::from(x) + 0.5 - r).hypot(f64::from(y) + 0.5 - r) / r;
        let k = (1.0 - d).max(0.0);
        let want = k * k * (3.0 - 2.0 * k);
        assert!((f64::from(t[3]) / 255.0 - want).abs() < 0.003);
        assert!((curve.decode(t[0]) - want).abs() < 0.006);
        assert!(t[0] == t[1] && t[1] == t[2]);
    }
}

/// How far a silhouette is from a disc: its outline squared over its area, 1 for a disc.
fn raggedness(img: &Image) -> f64 {
    raggedness_over(img, 0.12)
}

/// The same for everything of which more than `least` is seen.
fn raggedness_over(img: &Image, least: f64) -> f64 {
    let on = |x: i64, y: i64| {
        x >= 0
            && y >= 0
            && x < i64::from(img.w)
            && y < i64::from(img.h)
            && seen(img.get(x as u32, y as u32)) > least
    };
    let (mut area, mut edge) = (0.0, 0.0);
    for y in 0..i64::from(img.h) {
        for x in 0..i64::from(img.w) {
            if on(x, y) {
                area += 1.0;
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if !on(x + dx, y + dy) {
                        edge += 1.0;
                    }
                }
            }
        }
    }
    // The outline of a disc counted in texel sides is 8 radii, so its square over the area is 64 / pi.
    if area == 0.0 {
        0.0
    } else {
        edge * edge / area / (64.0 / std::f64::consts::PI)
    }
}

/// The point of the package: nothing reads as a round blob, not even a quarter of the size. Stones and embers are lumps
/// of a few pixels: they only may not be discs.
#[test]
fn nothing_but_the_dot_is_round() {
    let dot = raggedness(&frame(entry("dot"), 0));
    assert!((0.95..1.05).contains(&dot), "dot {dot}");
    for (name, full, small) in [
        ("earth", 2.0, 1.25),
        ("flame", 2.0, 1.4),
        ("fireball", 1.25, 1.05),
        ("wisp", 1.7, 1.15),
        ("dust", 1.4, 1.1),
        ("spark", 2.0, 1.5),
        ("muzzle_rifle", 2.0, 1.5),
        ("muzzle_machine_gun", 2.0, 1.5),
        ("muzzle_cannon", 2.0, 1.4),
        ("chunk", 1.1, 1.0),
        ("ember", 2.0, 1.4),
    ] {
        let all = frames(entry(name));
        let big: Vec<f64> = all.iter().map(raggedness).collect();
        let far: Vec<f64> = all.iter().map(|i| raggedness(&i.downscale(4))).collect();
        println!("{name}: {big:.2?} far {far:.2?}");
        for (i, (b, f)) in big.iter().zip(&far).enumerate() {
            assert!(*b >= full && *f >= small, "{name} {i}: {b} and {f}");
        }
    }
}

/// The dust between the clods has holes and torn edges, the ground dust too, and the burst is not a star of spikes.
#[test]
fn dust_is_torn_and_the_burst_is_no_star() {
    let rag = |name: &str| -> Vec<f64> { frames(entry(name)).iter().map(raggedness).collect() };
    let (earth, dust, burst) = (rag("earth"), rag("dust"), rag("fireball"));
    println!("{earth:.1?}\n{dust:.1?}\n{burst:.1?}");
    // A smooth haze gives 30 to 50 here, a plain lens under 2.2, a star of spikes 9 and more.
    assert!(earth[4..10].iter().all(|r| *r > 55.0), "earth {earth:?}");
    assert!(dust.iter().all(|r| *r > 2.6), "dust {dust:?}");
    // The rays are seen in the first four frames; the first three are torn as well.
    assert!(
        burst[..4].iter().all(|r| *r < 8.0) && burst[..3].iter().all(|r| *r > 3.0),
        "fireball {burst:?}"
    );
    // The rays of the fourth are dim: they show in a lower cut only. With all the rays it gives 5 there.
    let dim = raggedness_over(&frame(entry("fireball"), 3), 0.03);
    println!("the fourth frame of the burst, dim parts too: {dim:.2}");
    assert!(dim < 2.6, "the fourth frame is a star of spikes: {dim}");
}

/// The box of what is bright: left, right, top, bottom, in shares of the frame.
fn bright_box(img: &Image) -> [f64; 4] {
    let mut b = [1.0f64, 0.0, 1.0, 0.0];
    for (x, y, t) in texels(img) {
        if light(t) > 0.1 {
            let (x, y) = (
                f64::from(x) / f64::from(img.w),
                f64::from(y) / f64::from(img.h),
            );
            b = [b[0].min(x), b[1].max(x), b[2].min(y), b[3].max(y)];
        }
    }
    b
}

#[test]
fn a_muzzle_flash_points_along_the_barrel() {
    for (name, slim) in [
        ("muzzle_rifle", 1.6),
        ("muzzle_machine_gun", 1.0),
        ("muzzle_cannon", 1.3),
    ] {
        let e = entry(name);
        let pivot = f64::from(e.pivot_pct.0) / 100.0;
        for (i, img) in frames(e).iter().enumerate() {
            let [l, r, t, b] = bright_box(img);
            assert!(
                l <= pivot + 0.02,
                "{name} {i} starts at {l}, off the muzzle"
            );
            assert!(r > 0.55, "{name} {i} ends at {r}");
            let shape = (r - l) * f64::from(img.w) / ((b - t) * f64::from(img.h));
            assert!(shape > slim, "{name} {i}: {shape} times as long as high");
            // White at the muzzle, orange at the end.
            let half = |right: bool| {
                let (mut red, mut blue) = (0.0, 0.0);
                for (x, _, t) in texels(img) {
                    if (f64::from(x) > 0.45 * f64::from(img.w)) == right {
                        red += shipped().2.decode(t[0]);
                        blue += shipped().2.decode(t[2]);
                    }
                }
                blue / red
            };
            assert!(
                half(false) > 1.3 * half(true),
                "{name} {i} is hot at its end"
            );
        }
    }
}

/// The highest row of the thrown earth, share of the frame above its foot.
#[test]
fn the_earth_rises_spreads_and_falls() {
    let e = entry("earth");
    let foot = f64::from(e.pivot_pct.1) / 100.0;
    let all = frames(e);
    let boxes: Vec<(f64, f64)> = all
        .iter()
        .map(|img| {
            let (mut top, mut l, mut r) = (1.0f64, 1.0f64, 0.0f64);
            for (x, y, t) in texels(img) {
                if t[3] > 60 {
                    let x = f64::from(x) / f64::from(img.w);
                    top = top.min(f64::from(y) / f64::from(img.h));
                    l = l.min(x);
                    r = r.max(x);
                }
            }
            (foot - top, r - l)
        })
        .collect();
    println!("{boxes:.2?}");
    let peak = (0..12)
        .max_by(|a, b| boxes[*a].0.total_cmp(&boxes[*b].0))
        .unwrap();
    assert!((3..=6).contains(&peak), "highest in frame {peak}");
    assert!(boxes[peak].0 > 0.6 && boxes[0].0 < 0.4);
    assert!(boxes[11].0 < 0.6 * boxes[peak].0, "it does not fall");
    assert!(boxes[6].1 > 1.6 * boxes[0].1, "it does not spread");
    // Thick and dark at the foot, thin and pale at the top.
    let img = &all[4];
    let band = |lo: f64, hi: f64| {
        let (mut a, mut l) = (0.0, 0.0);
        for (_, y, t) in texels(img) {
            if (lo..hi).contains(&(f64::from(y) / f64::from(img.h))) {
                a += f64::from(t[3]) / 255.0;
                l += light(t);
            }
        }
        (a, l / a)
    };
    let (low, high) = (band(0.70, 0.95), band(0.30, 0.55));
    assert!(
        low.0 > 1.5 * high.0 && low.1 < 0.9 * high.1,
        "{low:?} {high:?}"
    );
    // The hot heart is gone after the first frames.
    // Hot is what gives more light than it hides: pale dust may be bright, but never that.
    let hot = |i: usize| {
        texels(&all[i])
            .filter(|(_, _, t)| shipped().2.decode(t[0]) > f64::from(t[3]) / 255.0 + 0.05)
            .count()
    };
    assert!(hot(0) > 60, "{}", hot(0));
    for i in 4..12 {
        assert_eq!(hot(i), 0, "fire in frame {i}");
    }
}

#[test]
fn a_fireball_is_white_for_a_moment_and_then_soot() {
    let all = frames(entry("fireball"));
    let glow: Vec<f64> = all.iter().map(|i| mean(i, light)).collect();
    let hides: Vec<f64> = all
        .iter()
        .map(|i| mean(i, |t| f64::from(t[3]) / 255.0))
        .collect();
    println!("{glow:.3?}\n{hides:.3?}");
    let white = |img: &Image| texels(img).filter(|(_, _, t)| t[2] > 180).count();
    assert!(
        white(&all[0]) > 200 && white(&all[5]) == 0,
        "{} {}",
        white(&all[0]),
        white(&all[5])
    );
    for w in glow[2..].windows(2) {
        assert!(w[1] < w[0], "it flares up again: {glow:?}");
    }
    assert!(hides[7] > 2.0 * hides[1], "no soot: {hides:?}");
    assert!(hides[15] < 0.4 * hides[8], "the soot stays: {hides:?}");
}

#[test]
fn matter_has_its_colour() {
    let luma = |c: [f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let chunk = matter(&frames(entry("chunk")));
    let dust = matter(&frames(entry("dust")));
    let earth = matter(&frames(entry("earth"))[4..]);
    println!("chunk {chunk:?} dust {dust:?} earth {earth:?}");
    assert!((40.0..=70.0).contains(&luma(chunk)), "chunk {chunk:?}");
    for (got, want) in dust.iter().zip([110.0, 98.0, 78.0]) {
        assert!((got - want).abs() <= 8.0, "dust {dust:?}");
    }
    assert!(
        earth[0] > earth[1] && earth[1] > earth[2] && luma(earth) < 110.0,
        "{earth:?}"
    );
    // Smoke has no colour of its own: the engine gives it one.
    let wisp = matter(&frames(entry("wisp")));
    assert!(
        (wisp[0] - wisp[2]).abs() < 12.0 && wisp[1] > 120.0,
        "wisp {wisp:?}"
    );
}

#[test]
fn the_atlas_is_modest_and_made_the_same_twice() {
    let (s, img, _) = shipped();
    let bytes = u64::from(img.w) * u64::from(img.h) * 4 * 4 / 3;
    assert!(bytes <= 11 * 1024 * 1024, "{bytes} bytes with mips");
    assert!(*img == render(s));
}
