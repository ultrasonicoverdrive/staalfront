//! WP11.20d-1 and 11.20d-2: the seven files of the rock outcrop kit in `assets/set_v6` (`neutral_outcrop_*.glb`, built by
//! `src/v6/outcrop/` from `assets/design/outcrop_v6.ron`): every committed file is what a fresh run writes and is pinned by
//! length and FNV-1a 64, the engine pack lists them, the checker finds nothing, and the painted stone sits in the rock tile
//! that stays under it. The geometry rules are in `tests/fast/outcrop_kit.rs`.
//!
//! The recipes use `f64` with `+ - * /` and `sqrt` only and round to whole numbers; the noise is integer maths. CI runs
//! these pins on Linux for a PR and on Windows too for a push to main.

use std::path::PathBuf;

use sf_asset_check::Checker;
use sf_data::light_look::LightLook;
use sf_model_gen::v6::outcrop::{self, STEMS, paint};
use sf_render::glam::Vec3;
use sf_render::scene::Lighting;

/// `(stem, length, FNV-1a 64)` of every file, from `cargo run -p sf_model_gen -- --set v6 --only outcrop`.
const PINS: [(&str, usize, u64); 7] = [
    ("neutral_outcrop_cap", 1256860, 0x8e18_c342_f6b4_1cbe),
    ("neutral_outcrop_cap_b", 1131572, 0xd831_9d9b_5c48_10ed),
    ("neutral_outcrop_corner", 339176, 0xd222_3556_2a0a_1800),
    ("neutral_outcrop_knoll", 1292696, 0xc622_f0cf_4568_431d),
    ("neutral_outcrop_ledge_a", 1028568, 0xf021_7321_ed66_50ea),
    ("neutral_outcrop_ledge_b", 1148412, 0xba59_0f67_9000_6b50),
    ("neutral_outcrop_scree", 269292, 0x92ab_7455_00eb_1c51),
];

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

#[test]
fn the_committed_files_are_what_a_fresh_run_writes() {
    let fresh = outcrop::files();
    let real: Vec<(&str, usize, u64)> = fresh
        .iter()
        .map(|(n, b)| (n.strip_suffix(".glb").unwrap(), b.len(), fnv1a(b)))
        .collect();
    assert_eq!(real, PINS, "{real:#x?}");
    for (name, bytes) in &fresh {
        let committed = std::fs::read(assets().join("set_v6").join(name)).unwrap();
        assert!(&committed == bytes, "{name}: differs from a fresh run");
    }
    let on_disk = std::fs::read_dir(assets().join("set_v6")).unwrap();
    let ours = |e: &std::fs::DirEntry| {
        e.file_name()
            .to_string_lossy()
            .starts_with("neutral_outcrop_")
    };
    assert_eq!(
        on_disk.filter(|e| ours(e.as_ref().unwrap())).count(),
        STEMS.len()
    );
}

#[test]
fn the_pack_lists_the_files_and_the_checker_finds_nothing() {
    let text = std::fs::read_to_string(assets().join("config/models.ron")).unwrap();
    let file: sf_render::glb::PackFile = ron::from_str(&text).unwrap();
    let models = &file.packs.get("set_v6").unwrap().models;
    let listed: Vec<&str> = models
        .iter()
        .map(|m| m.file.as_str())
        .filter(|f| f.starts_with("neutral_outcrop_"))
        .collect();
    assert_eq!(listed, STEMS.map(|s| format!("{s}.glb")));
    let checker = Checker::embedded();
    for s in STEMS {
        let r = checker.check_path(&assets().join(format!("set_v6/{s}.glb")));
        assert!(r.findings.is_empty(), "{s}: {:#?}", r.findings);
    }
}

fn linear(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// CIE Lab (D65) of a linear colour.
fn lab(c: [f64; 3]) -> [f64; 3] {
    let x = (0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2]) / 0.95047;
    let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let z = (0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2]) / 1.08883;
    let f = |t: f64| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    [
        116.0 * f(y) - 16.0,
        500.0 * (f(x) - f(y)),
        200.0 * (f(y) - f(z)),
    ]
}

/// How much of a face with normal `n` (per mille) the camera sees at a pitch of 45 degrees with the piece turned by
/// `quarter` quarter turns, and the normal so turned.
fn seen(n: [i32; 3], quarter: usize) -> (f64, Vec3) {
    let n = n.map(|v| v as f32 / 1000.0);
    let (x, z) = [(n[0], n[2]), (-n[2], n[0]), (-n[0], -n[2]), (n[2], -n[0])][quarter];
    let v = Vec3::new(x, n[1], z);
    (
        f64::from(v.dot(Vec3::new(0.0, 1.0, 1.0).normalize()).max(0.0)),
        v,
    )
}

/// The mean colour of the rock tile and of each piece as the camera sees it from four sides: at most 6 apart (Lab).
#[test]
fn the_stone_has_the_colour_of_the_rock_tile() {
    let png = std::fs::read(assets().join("terrain/splat/rock_albedo.png")).unwrap();
    let tile = sf_render::texture::BaseTexture::decode(&png, None).unwrap();
    let mut mean = [0.0; 3];
    for px in tile.rgba().chunks(4) {
        for k in 0..3 {
            mean[k] += linear(px[k]) / (tile.rgba().len() / 4) as f64;
        }
    }
    let want = lab(mean);
    let c = outcrop::config();
    let mut far = Vec::new();
    for m in &outcrop::all(&c) {
        let (mut sum, mut all) = ([0.0; 3], 0.0);
        for s in paint::samples(m, &c) {
            let w = s.area * (0..4).map(|q| seen(s.n, q).0).sum::<f64>();
            all += w;
            for (sum, c) in sum.iter_mut().zip(s.rgb) {
                *sum += linear(c) * w;
            }
        }
        let got = lab(sum.map(|v| v / all));
        let de = (0..3)
            .map(|k| (got[k] - want[k]).powi(2))
            .sum::<f64>()
            .sqrt();
        println!("{}: dE {de:.1}, {got:.1?} against {want:.1?}", m.stem);
        far.push((m.stem.clone(), de));
    }
    assert!(far.iter().all(|f| f.1 <= 6.0), "{far:.1?}");
}

/// In the three lights of 2026 the sides the camera sees are clearly darker than the tops, however the piece is turned
/// (no cast shadow counted: that only makes them darker). The low sun of the dusk shines straight on the sides that look
/// its way: there the four turns together are held to it, and no side is as light as the tops.
#[test]
fn sides_are_darker_than_tops_in_every_light() {
    let c = outcrop::config();
    let looks = LightLook::embedded();
    let mut bad = Vec::new();
    for m in outcrop::all(&c)
        .iter()
        .filter(|m| !m.stem.ends_with("scree"))
    {
        let samples = paint::samples(m, &c);
        for name in ["clear_day", "low_dusk", "grey_day"] {
            let light = Lighting::from_params(&looks.preset(name).unwrap().light);
            let mut ratios = Vec::new();
            for quarter in 0..4 {
                let mut sums = [(0.0, 0.0); 2];
                for s in &samples {
                    let which = match s.n[1] {
                        900.. => 0,
                        ..500 => 1,
                        _ => continue,
                    };
                    let (w, n) = seen(s.n, quarter);
                    let lit = light.lit(n);
                    let luma = [0.2126, 0.7152, 0.0722];
                    let y: f64 = (0..3)
                        .map(|k| luma[k] * linear(s.rgb[k]) * f64::from(lit[k]))
                        .sum();
                    sums[which].0 += y * w * s.area;
                    sums[which].1 += w * s.area;
                }
                let [top, side] = sums.map(|s| s.0 / s.1);
                println!(
                    "{} {name} {quarter}: side {:.2} of the top",
                    m.stem,
                    side / top
                );
                ratios.push(side / top);
            }
            let most = ratios.iter().copied().fold(0.0, f64::max);
            let mean = ratios.iter().sum::<f64>() / 4.0;
            let ok = if name == "low_dusk" {
                mean <= 0.72 && most <= 0.95
            } else {
                most <= 0.70
            };
            if !ok {
                bad.push(format!("{} {name}: {ratios:.2?}", m.stem));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
