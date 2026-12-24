//! The build pictures' GPU part (WP11.17h) on the engine's own renderer: one shipped model drawn the
//! way `sf_icon_gen --pictures` draws it, on the software adapter (CI's), and checked for what the
//! post step relies on. The pixels are not compared with the committed file byte for byte: adapters
//! do not draw the same bytes (WARP against the laptop's GPU: 3.4 to 3.9 % of the pixels differ, by up
//! to 109 in a channel; `docs/pipeline/hud_pictures.md`). The model's place in the picture is
//! compared, within a pixel: it is the same model from the same camera on any adapter; and so is the
//! mean colour of its opaque pixels, within `MEAN_TOL` per channel (a lighting or material change
//! that keeps the outline moves it).

use std::path::PathBuf;

use sf_data::pictures::{Manifest, PICTURE_DIR, Recipe};
use sf_data::units::{Category, UnitDefs};
use sf_icon_gen::pictures::{Picture, alpha_box, generate, glyph_at};
use sf_render::GpuOptions;

/// The largest difference of the mean of one channel between a picture drawn
/// here and the committed one, in sRGB levels. Measured (fix round of WP11.17h, at every size of
/// `light_tank_meridian` and `rocket_trooper_veyran`): WARP against the committed WARP files 0, the
/// laptop's GPU (a GTX 1650) against them 0 as well, and CI's lavapipe 0 too (the per-pixel
/// differences between adapters average out). An exposure 10 % lower (180 to 162) moves the
/// means by 2, which this catches (WP11.17m-1: the picture's own ground is in the mean and does not move).
const MEAN_TOL: u32 = 1;

/// Mean of each colour channel over the pixels with alpha at least 128, in sRGB levels.
fn mean_rgb(rgba: &[u8]) -> [u32; 3] {
    let (mut sum, mut n) = ([0u64; 3], 0u64);
    for p in rgba.chunks_exact(4).filter(|p| p[3] >= 128) {
        for c in 0..3 {
            sum[c] += u64::from(p[c]);
        }
        n += 1;
    }
    sum.map(|v| (v + n / 2).checked_div(n).unwrap_or(0) as u32)
}

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn committed(stem: &str, size: (u16, u16)) -> Picture {
    let e = Manifest::embedded()
        .pictures
        .into_iter()
        .find(|e| e.file == stem)
        .unwrap();
    let img =
        sf_render::image::read_png(&assets().join(PICTURE_DIR).join(e.file_of(size))).unwrap();
    Picture::from_stacked(img.width, img.height, &img.pixels).unwrap()
}

/// A tank, an infantry figure and a vessel on the sea: the model fills its share of the picture, in the middle (a figure stands
/// on the lower edge), the picture has no see-through pixel, and the team area is in the committed file at
/// the same place within a pixel (so the committed file is this role's).
#[test]
fn a_model_is_drawn_on_its_ground_where_the_committed_picture_has_it() {
    let recipe = Recipe::embedded();
    let adapter = if std::env::var("SF_TEST_GPU").as_deref() == Ok("hardware") {
        GpuOptions::test_hardware()
    } else {
        GpuOptions::software()
    };
    let mut worst = 0;
    for stem in [
        "light_tank_meridian",
        "rocket_trooper_veyran",
        "gunboat_veyran",
    ] {
        let made = generate(&assets(), &adapter, Some(stem))
            .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE or a broken model: {e}"));
        assert_eq!(made.len(), 1, "{stem}");
        // The portrait of the same model, after the cards: opaque, with its team area, its own size, no badge.
        let (name, _, portrait) = made[0].files.last().unwrap();
        let (pw, ph) = recipe.portrait.size;
        assert_eq!(*name, made[0].entry.file_of(recipe.portrait.size));
        assert_eq!((portrait.width, portrait.height), (pw.into(), ph.into()));
        assert!(portrait.color.chunks_exact(4).all(|px| px[3] == 255));
        assert!(alpha_box(portrait.width, portrait.height, &portrait.mask).is_some());
        for (i, &size) in recipe.sizes.iter().enumerate() {
            let p = &made[0].files[i].2;
            let (w, h) = (u32::from(size.0), u32::from(size.1));
            assert!(p.color.chunks_exact(4).all(|px| px[3] == 255));
            // The box of the model before it was laid on its ground.
            let (x0, y0, x1, y1) = made[0].boxes[i];
            let fill = ((x1 - x0) * 100 / w).max((y1 - y0) * 100 / h);
            assert!((70..=94).contains(&fill), "{stem} {size:?}: fill {fill} %");
            let infantry = UnitDefs::embedded()
                .units()
                .iter()
                .any(|d| stem.starts_with(&d.id) && d.category == Category::Infantry);
            // A soldier stands in the middle, clear of the sign of his role, or just beside that sign.
            let side = h * u32::from(recipe.glyph_pct) / 100;
            let sign = glyph_at(h, side, recipe.glyph_up_pct).0 + side;
            let middle = (x0 + x1).abs_diff(w) <= 2 + w / 60;
            let placed = if infantry {
                x0.abs_diff(sign + 1) <= 1 || middle && x0 > sign
            } else {
                middle
            };
            assert!(
                placed,
                "{stem} {size:?}: {x0}..{x1} is not in the middle, the sign ends at {sign}"
            );
            if infantry {
                assert_eq!(y1, h, "{stem} {size:?}: does not stand on the lower edge");
            } else {
                // Over the middle, clear of the dark foot of a tile.
                let up = (h as i32 - (y0 + y1) as i32) * 50 / h as i32;
                let want = i32::from(recipe.raise_pct);
                assert!((up - want).abs() <= 2, "{stem} {size:?}: {up} % up");
            }
            let drawn = alpha_box(w, h, &p.mask).expect("a team area");
            let shipped = alpha_box(w, h, &committed(stem, size).mask).unwrap();
            let off = [
                drawn.0.abs_diff(shipped.0),
                drawn.1.abs_diff(shipped.1),
                drawn.2.abs_diff(shipped.2),
                drawn.3.abs_diff(shipped.3),
            ];
            let tol = 1 + w / 60;
            assert!(
                off.iter().all(|&d| d <= tol),
                "{stem} {size:?}: drawn team area {drawn:?}, committed {shipped:?}"
            );
            let (a, b) = (mean_rgb(&p.color), mean_rgb(&committed(stem, size).color));
            let d = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
            println!("{stem} {size:?}: mean rgb drawn {a:?}, committed {b:?}, off {d}");
            worst = worst.max(d);
            assert!(
                d <= MEAN_TOL,
                "{stem} {size:?}: mean colour {a:?}, committed {b:?} (off {d} > {MEAN_TOL})"
            );
        }
    }
    println!("largest mean colour difference: {worst}");
}
