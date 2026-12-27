//! The committed build pictures (WP11.17h, staged in WP11.17m-1) read as their roles: measured on the
//! files under `assets/ui/pictures/`. No GPU: the pictures were made by `sf_icon_gen --pictures`; whether
//! they are fresh is the asset check's (`sf_data::pictures::stale_pictures`), and how the model stands in
//! its picture is measured where it is drawn (`gpu_pictures.rs`): a finished picture lies on its own
//! ground and has no see-through pixel to measure a box by.
//!
//! Floors and caps, with the shipped set's lowest or highest when they were set: the lightest tenth of the
//! middle of the picture stands out from its own ground by `MIN_CONTRAST`; the mean saturation is at most
//! `MAX_SATURATION`; every faction model shows a team area; no two pictures are the same.

use std::path::PathBuf;

use sf_data::pictures::{Manifest, PICTURE_DIR, Recipe};
use sf_data::units::{Category, UnitDefs};
use sf_icon_gen::pictures::{Picture, glyph_at, glyph_pixels, mean_saturation};

/// WCAG-style contrast of the 90th percentile luminance of the middle of the picture against its ground in
/// the two upper corners, in hundredths. Measured lowest: 266 (repair_truck_meridian).
const MIN_CONTRAST: u32 = 240;
/// Mean saturation of the picture, thousandths. Measured highest: 360 (harvester_meridian). The warm sky and
/// earth of a scene are in it since WP11.17m-4 (260 before, on grey ground), so it is a cap on the whole card and says
/// little about the model: a finished picture has no outline to measure the model by.
const MAX_SATURATION: u32 = 380;
/// Team-area pixels (mask alpha at least 128), at least this many in each picture. Measured lowest: 275
/// (power_plant_meridian); the soft edge of the mask takes about a pixel round a small area (300 before).
const MIN_TEAM_PX: u32 = 250;

/// The FNV-1a hash of the hashes of the 47 cards (the first of `pngs`, in the order of `pictures.ron`). It moves when a
/// card does: a change to the portraits alone leaves it.
/// Re-pinned in WP11.19a (was 588d8fa2e7716356): the card of the gunboat alone, drawn again with its paler hull.
/// Re-pinned in WP11.14v3 (was 8710d32c67f9f687): the card of the Veyran refinery alone, its new model.
/// Re-pinned in WP11.14v2 (was ca44a9d890c06d2a): the card of the Veyran barracks alone, its new model.
/// Re-pinned in WP11.14v1 (was b439ab4bcbfea7d6): the card of the Veyran power plant alone, its new model.
/// Re-pinned in WP11.14l-4 (was 3643b9411d202231): the cards of six Meridian structures (barracks, ore silo, power plant,
/// radar, refinery, vehicle factory) alone; the finished models are the same, their shared image is packed anew.
/// Re-pinned in WP11.14v3 look round 2 (was 18edf0db88a78be4): the card of the Veyran refinery alone, its long
/// low halls.
/// Re-pinned in WP11.14v3 triangle fix (was 18311766dfa25786): the card of the Veyran refinery alone, its repacked image.
/// Re-pinned in WP11.14v4 (was 5983cf5bbb5eb0ce): the card of the Veyran vehicle factory alone, its new model.
/// Re-pinned in WP11.14v6 (was 267fde225d9cbc1d): the card of the Veyran radar alone, its new model.
/// Re-pinned in WP11.14v8 (was 82ae14e6a4f10e1c): the cards of the Veyran barracks and power plant alone (the only
/// two entries of the manifest that changed), their new windows and yard.
const CARDS_PIN: &str = "6e3fd5fbd4268faa";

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

/// Contrast (hundredths) of the lightest tenth of the middle of the picture against the ground in its two
/// upper corners.
fn contrast(p: &Picture) -> u32 {
    let (w, h) = (p.width, p.height);
    let sorted = |inside: &dyn Fn(u32, u32) -> bool| -> Vec<f64> {
        let px = p.color.chunks_exact(4).enumerate();
        let mut l: Vec<f64> = px
            .filter(|(i, _)| inside(*i as u32 % w, *i as u32 / w))
            .map(|(_, c)| luminance(c))
            .collect();
        l.sort_by(f64::total_cmp);
        l
    };
    let ground = sorted(&|x, y| y < h / 8 && (x < w / 10 || x >= w - w / 10));
    let model = sorted(&|x, y| (w / 6..w - w / 6).contains(&x) && (h / 8..h * 6 / 7).contains(&y));
    let (ground, top) = (ground[ground.len() / 2], model[model.len() * 9 / 10]);
    ((top + 0.05) / (ground + 0.05) * 100.0) as u32
}

fn count(rgba: &[u8]) -> u32 {
    rgba.chunks_exact(4).filter(|px| px[3] >= 128).count() as u32
}

#[test]
fn every_picture_reads_as_its_role() {
    let mut fails = Vec::new();
    for size in Recipe::embedded().all_sizes() {
        for (name, _, p) in pictures(size) {
            let (c, s) = (contrast(&p), mean_saturation(&p.color));
            let team = count(&p.mask);
            println!("{name}: contrast {c}, saturation {s}, team {team} px");
            let mut bad = |why: String| fails.push(format!("{name}: {why}"));
            if p.color.chunks_exact(4).any(|px| px[3] != 255) {
                bad("a see-through pixel".into());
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
        }
    }
    assert!(fails.is_empty(), "{fails:#?}");
}

/// The cards of the build menu are the ones that were accepted, to the pixel. That each file has the hash of its entry
/// is the asset check's.
#[test]
fn the_cards_are_the_accepted_ones() {
    use sf_data::pictures::{file_hash, hash_text};
    let made = Manifest::embedded();
    let all: String = made.pictures.iter().map(|e| e.pngs[0].as_str()).collect();
    assert_eq!(made.pictures.len(), 47);
    assert_eq!(hash_text(file_hash(all.as_bytes())), CARDS_PIN);
}

/// Every size of the recipe is there for every picture, and no two pictures are the same (each
/// role's own model, never a copy of another's).
#[test]
fn every_size_is_there_and_no_two_pictures_are_the_same() {
    for size in Recipe::embedded().all_sizes() {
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

/// Each infantry picture carries its role's strategic icon as a badge at its left, over a tile's name (WP11.17h fix
/// round: rifleman, scout and engineer models look alike at tile size): at every size, where the
/// glyph (the icon filtered down by area) is opaque the file has exactly its pixels and no team area.
/// The badges of the infantry roles differ from each other, so the glyphs tell them apart.
#[test]
fn an_infantry_picture_carries_its_role_glyph() {
    let recipe = Recipe::embedded();
    let defs = UnitDefs::embedded();
    assert!(recipe.glyph_pct > 0);
    let mut glyphs: Vec<(String, Vec<u8>)> = Vec::new();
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
            let (side, g) =
                glyph_pixels(&icon.pixels, icon.width, h, recipe.glyph_pct, &recipe.badge);
            let (gx, gy) = glyph_at(h, side, recipe.glyph_up_pct);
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
            glyphs.push((e.role.clone(), g));
        }
    }
    glyphs.sort();
    glyphs.dedup();
    assert!(glyphs.len() >= 8, "{}", glyphs.len());
    for (i, (a, ga)) in glyphs.iter().enumerate() {
        for (b, gb) in &glyphs[i + 1..] {
            if a != b {
                assert_ne!(ga, gb, "{a} and {b} have the same glyph");
            }
        }
    }
}
