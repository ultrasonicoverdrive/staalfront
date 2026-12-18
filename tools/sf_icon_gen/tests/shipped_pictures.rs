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
use sf_icon_gen::pictures::{Picture, alpha_box, glyph_at, glyph_pixels, mean_saturation};

/// Opaque pixels (alpha at least 128), percent of the tile picture.
const MIN_COVER: u32 = 20;
/// WCAG-style contrast of the 90th percentile luminance of the model against the tile's back, in
/// hundredths. 300 with the point-sampled filter; the area filter of the WP11.17h fix round averages
/// the dark seams in, and the lowest (harvester_meridian) came to 290.
const MIN_CONTRAST: u32 = 280;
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

/// The picture's colour without the glyph of an infantry picture (its square made transparent), so
/// the model's own box is measured.
fn without_glyph(p: &Picture, cat: Category) -> Vec<u8> {
    let mut c = p.color.clone();
    let r = Recipe::embedded();
    if cat != Category::Infantry || r.glyph_pct == 0 {
        return c;
    }
    let side = p.height * u32::from(r.glyph_pct) / 100;
    let (gx, gy) = glyph_at(p.height, side);
    for y in gy..gy + side {
        for x in gx..gx + side {
            c[((y * p.width + x) * 4 + 3) as usize] = 0;
        }
    }
    c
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
        let model = without_glyph(&p, cat);
        let (x0, y0, x1, y1) = alpha_box(w, h, &model).expect("a model");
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
        // The glyph of an infantry picture covers part of the figure's lower left, and its square is
        // left out of the box measured: up to 3 px more off centre there (5/2 px measured).
        let glyph = cat == Category::Infantry && Recipe::embedded().glyph_pct > 0;
        let dx_max = if glyph { 6 } else { 2 };
        if dx.abs() > dx_max {
            bad(format!("off centre left to right by {dx}/2 px"));
        }
        let cropped = Recipe::embedded().crop_pct(name.rsplit_once('_').unwrap().0, cat) < 100;
        if cropped {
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

/// Each infantry picture carries its role's strategic icon in its bottom-left corner (WP11.17h fix
/// round: rifleman, scout and engineer models look alike at tile size): at every size, where the
/// glyph (the icon filtered down by area) is opaque the file has exactly its pixels and no team area.
/// The icons of the infantry roles differ from each other at tile size, so the glyphs tell them apart.
#[test]
fn an_infantry_picture_carries_its_role_glyph() {
    let recipe = Recipe::embedded();
    let defs = UnitDefs::embedded();
    assert!(recipe.glyph_pct > 0);
    let mut tile_glyphs: Vec<(String, Vec<u8>)> = Vec::new();
    for &size in &recipe.sizes {
        let h = u32::from(size.1);
        for (name, cat, p) in pictures(size) {
            let e = Manifest::embedded()
                .pictures
                .into_iter()
                .find(|e| e.file == name)
                .unwrap();
            let w = sf_data::pictures::wanted(&defs)
                .into_iter()
                .find(|w| w.file == name)
                .unwrap();
            let Some(glyph) = recipe.glyph(&w) else {
                assert_ne!(cat, Category::Infantry, "{name}: infantry without a glyph");
                continue;
            };
            let icon = sf_render::image::read_png(&assets().join(&glyph)).unwrap();
            let (side, g) = glyph_pixels(&icon.pixels, icon.width, h, recipe.glyph_pct);
            let (gx, gy) = glyph_at(h, side);
            let mut opaque = 0;
            for y in 0..side {
                for x in 0..side {
                    let s = ((y * side + x) * 4) as usize;
                    if g[s + 3] != 255 {
                        continue;
                    }
                    opaque += 1;
                    let at = (((gy + y) * p.width + gx + x) * 4) as usize;
                    assert_eq!(
                        &p.color[at..at + 4],
                        &g[s..s + 4],
                        "{name} {size:?} at {x},{y}"
                    );
                    assert_eq!(
                        p.mask[at + 3],
                        0,
                        "{name} {size:?}: team area over the glyph"
                    );
                }
            }
            assert!(
                opaque > side * side / 4,
                "{name} {size:?}: {opaque} opaque glyph px"
            );
            if size == recipe.tile_size() {
                tile_glyphs.push((e.role.clone(), g));
            }
        }
    }
    tile_glyphs.sort();
    tile_glyphs.dedup();
    assert!(tile_glyphs.len() >= 8, "{}", tile_glyphs.len());
    for (i, (a, ga)) in tile_glyphs.iter().enumerate() {
        for (b, gb) in &tile_glyphs[i + 1..] {
            if a != b {
                assert_ne!(ga, gb, "{a} and {b} have the same glyph");
            }
        }
    }
}
