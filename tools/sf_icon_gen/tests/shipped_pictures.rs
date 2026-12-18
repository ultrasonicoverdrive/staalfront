//! The committed build pictures (WP11.17h) read as their roles at tile size: measured on the files
//! under `assets/ui/pictures/`, as the sidebar shows them (on the tile's back, `sidebar.ron`). No GPU:
//! the pictures were made by `sf_icon_gen --pictures`; whether they are fresh is the asset check's
//! (`sf_data::pictures::stale_pictures`).
//!
//! Floors and caps (measured on the shipped set when they were set, the lowest and highest in the
//! comments): the model's box fills 70 to 92 % of the picture on its limiting side; it is centred left
//! to right within a pixel, and top to bottom within 2 pixels (a whole model, which leaves room for
//! its shadow under it) or stands on the lower edge (an infantry figure, cut at the thigh); at least
//! `MIN_COVER` of the picture is opaque; the brightest tenth of the model stands out from the tile's
//! back by a contrast of at least `MIN_CONTRAST`; the mean saturation is at most `MAX_SATURATION`;
//! every faction model shows a team area; no two pictures are the same.

use std::path::PathBuf;

use sf_data::pictures::{Manifest, PICTURE_DIR, Recipe};
use sf_data::units::{Category, UnitDefs};
use sf_icon_gen::pictures::{Picture, alpha_box, mean_saturation};

/// Opaque pixels (alpha at least 128), percent of the tile picture.
const MIN_COVER: u32 = 20;
/// WCAG-style contrast of the 90th percentile luminance of the model against the tile's back, in
/// hundredths.
const MIN_CONTRAST: u32 = 300;
/// Mean saturation of the opaque pixels, thousandths.
const MAX_SATURATION: u32 = 320;
/// Team-area pixels (mask alpha at least 128), at least this many in each tile picture.
const MIN_TEAM_PX: u32 = 12;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn pictures(size: (u16, u16)) -> Vec<(String, Category, Picture)> {
    let defs = UnitDefs::embedded();
    Manifest::embedded()
        .pictures
        .iter()
        .map(|e| {
            let path = assets().join(PICTURE_DIR).join(e.file_of(size));
            let img = sf_render::image::read_png(&path)
                .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
            assert_eq!(
                (img.width, img.height),
                (u32::from(size.0), 2 * u32::from(size.1)),
                "{}",
                path.display()
            );
            let p = Picture::from_stacked(img.width, img.height, &img.pixels).unwrap();
            let cat = defs
                .units()
                .iter()
                .find(|d| d.id == e.role)
                .unwrap()
                .category;
            (e.file.clone(), cat, p)
        })
        .collect()
}

fn lin(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(p: &[u8]) -> f64 {
    0.2126 * lin(p[0]) + 0.7152 * lin(p[1]) + 0.0722 * lin(p[2])
}

/// Contrast (hundredths) of the brightest tenth of the opaque pixels against `back`.
fn contrast(p: &Picture, back: [u8; 3]) -> u32 {
    let mut l: Vec<f64> = p
        .color
        .chunks_exact(4)
        .filter(|px| px[3] >= 128)
        .map(luminance)
        .collect();
    l.sort_by(f64::total_cmp);
    let top = l[l.len() * 9 / 10];
    ((top + 0.05) / (luminance(&back) + 0.05) * 100.0) as u32
}

fn count(rgba: &[u8]) -> u32 {
    rgba.chunks_exact(4).filter(|px| px[3] >= 128).count() as u32
}

#[test]
fn every_picture_reads_at_tile_size() {
    let size = Recipe::embedded().tile_size();
    let (w, h) = (u32::from(size.0), u32::from(size.1));
    let back = sf_data::sidebar_look::SidebarLook::embedded()
        .colors
        .tile_back;
    let back = [back.0, back.1, back.2];
    let mut report = Vec::new();
    let mut fails = Vec::new();
    for (name, cat, p) in pictures(size) {
        let (x0, y0, x1, y1) = alpha_box(w, h, &p.color).expect("a model");
        let fill = ((x1 - x0) * 100 / w).max((y1 - y0) * 100 / h);
        let dx = (x0 + x1) as i32 - w as i32;
        let dy = (y0 + y1) as i32 - h as i32;
        let cover = count(&p.color) * 100 / (w * h);
        let c = contrast(&p, back);
        let s = mean_saturation(&p.color);
        let team = count(&p.mask);
        report.push(format!(
            "{name}: fill {fill} %, centre off {dx}/2 {dy}/2 px, cover {cover} %, contrast {c}, saturation {s}, team {team} px"
        ));
        let mut bad = |why: String| fails.push(format!("{name}: {why}"));
        if !(70..=92).contains(&fill) {
            bad(format!("fill {fill} % not in 70..=92"));
        }
        if dx.abs() > 2 {
            bad(format!("off centre left to right by {dx}/2 px"));
        }
        if cat == Category::Infantry {
            if y1 != h {
                bad(format!(
                    "an infantry figure ends at row {y1}, not on the lower edge"
                ));
            }
        } else if dy.abs() > 4 {
            bad(format!("off centre top to bottom by {dy}/2 px"));
        }
        if cover < MIN_COVER {
            bad(format!("cover {cover} % under {MIN_COVER}"));
        }
        if c < MIN_CONTRAST {
            bad(format!("contrast {c} under {MIN_CONTRAST}"));
        }
        if s > MAX_SATURATION {
            bad(format!("saturation {s} over {MAX_SATURATION}"));
        }
        if team < MIN_TEAM_PX {
            bad(format!("team area {team} px under {MIN_TEAM_PX}"));
        }
        // The team area lies on the model.
        for (m, c) in p.mask.chunks_exact(4).zip(p.color.chunks_exact(4)) {
            if m[3] > 0 && c[3] == 0 {
                bad("team area outside the model".into());
                break;
            }
        }
    }
    println!("{}", report.join("\n"));
    assert!(fails.is_empty(), "{fails:#?}");
}

/// Every size of the recipe is there for every picture, and no two pictures are the same (each
/// role's own model, never a copy of another's).
#[test]
fn every_size_is_there_and_no_two_pictures_are_the_same() {
    for &size in &Recipe::embedded().sizes {
        let all = pictures(size);
        assert_eq!(all.len(), Manifest::embedded().pictures.len());
        for (i, (a, _, pa)) in all.iter().enumerate() {
            for (b, _, pb) in &all[i + 1..] {
                assert_ne!(
                    pa.color, pb.color,
                    "{a} and {b} at {size:?} are the same picture"
                );
            }
        }
    }
}
