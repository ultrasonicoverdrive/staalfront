//! The post step on a drawing made by hand: no GPU.

use super::*;

const W: u32 = 80;
const H: u32 = 60;

/// A drawing of an L: the box `x 20..60, y 10..40` without its top right quarter (`x 40..60,
/// y 10..25`), colour (100, 150, 200), whose left half is team area, on black and on white; outside
/// it the background shows.
fn drawn() -> Drawn {
    let mut d = Drawn {
        width: W,
        height: H,
        on_black: vec![0; (W * H * 4) as usize],
        on_white: vec![255; (W * H * 4) as usize],
        team_white: vec![0; (W * H * 4) as usize],
        team_black: vec![0; (W * H * 4) as usize],
        back: vec![0; (W * H * 4) as usize],
        back_white: vec![0; (W * H * 4) as usize],
    };
    for y in 10..40 {
        for x in 20..60 {
            if x >= 40 && y < 25 {
                continue;
            }
            let at = ((y * W + x) * 4) as usize;
            let team = x < 40;
            d.on_black[at..at + 4].copy_from_slice(&[100, 150, 200, 255]);
            d.on_white[at..at + 4].copy_from_slice(&[100, 150, 200, 255]);
            d.team_white[at..at + 4].copy_from_slice(if team {
                &[220, 220, 220, 255]
            } else {
                &[100, 150, 200, 255]
            });
            d.team_black[at..at + 4].copy_from_slice(if team {
                &[30, 30, 30, 255]
            } else {
                &[100, 150, 200, 255]
            });
        }
    }
    d
}

fn alpha(p: &[u8], w: u32, x: u32, y: u32) -> u8 {
    p[((y * w + x) * 4 + 3) as usize]
}

/// The background, which differs between the black and the white drawing, comes out transparent;
/// the model, which is the same in both, opaque.
#[test]
fn the_background_is_transparent_and_the_model_opaque() {
    let r = Recipe::embedded();
    let p = finish(&drawn(), &r, 60, 44, 100).unwrap();
    for (x, y) in [(0, 0), (59, 0), (0, 43), (59, 43)] {
        assert_eq!(alpha(&p.color, 60, x, y), 0, "corner {x},{y}");
    }
    assert_eq!(alpha(&p.color, 60, 20, 30), 255, "the lower left of the L");
    // Where the background were the same on black and white, it would count as model: the whole
    // drawing is opaque then, so the test above sees the rule.
    let mut d = drawn();
    d.on_white.clone_from(&d.on_black);
    let all = finish(&d, &r, 60, 44, 100).unwrap();
    let (_, y0, x1, _) = alpha_box(60, 44, &all.color).unwrap();
    assert_eq!(alpha(&all.color, 60, x1 - 3, y0 + 3), 255);
    // In the L the same place, the cut-out corner, is transparent.
    let (_, py0, px1, _) = alpha_box(60, 44, &p.color).unwrap();
    assert_eq!(alpha(&p.color, 60, px1 - 3, py0 + 3), 0);
}

/// The model's alpha box is centred in the picture and fills `fill_pct` of the limiting side (with
/// room under it for the shadow, which reaches below the model).
#[test]
fn the_model_is_centred_and_fills_the_picture() {
    let r = Recipe::embedded();
    let p = finish(&drawn(), &r, 60, 44, 100).unwrap();
    let (x0, _, x1, _) = alpha_box(60, 44, &p.color).unwrap();
    // The box is 4:3, the picture 60:44 wider: the width is the limit... after the shadow room the
    // height is (44 * 92 % - 2) = 38, so the box is 50 x 38, 52 wide with its rim, centred.
    assert_eq!(
        (x0 + x1) as i32 - 60,
        0,
        "centred left to right: {x0}..{x1}"
    );
    let w = x1 - x0;
    assert!((50..=53).contains(&w), "width {w}");
}

/// The team mask: opaque where the white-team and black-team drawings differ (the left half of the
/// box), transparent elsewhere; its colour is the white-team drawing.
#[test]
fn the_mask_marks_the_team_area() {
    let r = Recipe::embedded();
    let p = finish(&drawn(), &r, 60, 44, 100).unwrap();
    let (x0, y0, x1, y1) = alpha_box(60, 44, &p.mask).unwrap();
    let (c0, _, c1, _) = alpha_box(60, 44, &p.color).unwrap();
    // The left half of the model (the colour box has the rim round it).
    assert!(
        x0 <= c0 + 2 && x1 <= (c0 + c1) / 2 + 2,
        "{x0}..{x1} in {c0}..{c1}"
    );
    assert!(y1 > y0);
    let mid = (((y0 + y1) / 2 * 60 + (x0 + x1) / 2) * 4) as usize;
    assert_eq!(&p.mask[mid..mid + 4], &[220, 220, 220, 255]);
    // No mask where the two team drawings are equal.
    let mut d = drawn();
    d.team_black.clone_from(&d.team_white);
    assert!(alpha_box(60, 44, &finish(&d, &r, 60, 44, 100).unwrap().mask).is_none());
}

/// An infantry picture keeps the top of the figure and stands on the picture's lower edge.
#[test]
fn a_cropped_picture_stands_on_the_lower_edge() {
    let r = Recipe::embedded();
    let p = finish(&drawn(), &r, 60, 44, 50).unwrap();
    let (_, _, _, y1) = alpha_box(60, 44, &p.color).unwrap();
    assert_eq!(y1, 44);
    let whole = finish(&drawn(), &r, 60, 44, 100).unwrap();
    let (_, _, _, w1) = alpha_box(60, 44, &whole.color).unwrap();
    assert!(w1 < 44, "the whole model leaves room for its shadow: {w1}");
}

/// The saturation step keeps `pct` of a pixel's saturation and leaves grey alone.
#[test]
fn the_saturation_step_keeps_its_share() {
    let mut px = vec![200, 100, 50, 255, 90, 90, 90, 255];
    let before = mean_saturation(&px);
    desaturate(&mut px, 88);
    assert_eq!(&px[4..8], &[90, 90, 90, 255], "grey stays grey");
    let after = mean_saturation(&px);
    assert!(after < before, "{after} < {before}");
    let mut none = vec![200, 100, 50, 255];
    desaturate(&mut none, 0);
    assert_eq!(none[0], none[1]);
    assert_eq!(none[1], none[2]);
}

/// The picture and its mask go into one file, the mask under the picture, and come back out.
#[test]
fn a_picture_and_its_mask_stack_into_one_file() {
    let p = finish(&drawn(), &Recipe::embedded(), 60, 44, 100).unwrap();
    let s = p.stacked();
    assert_eq!(s.len(), 60 * 88 * 4);
    assert_eq!(Picture::from_stacked(60, 88, &s).unwrap(), p);
    assert!(Picture::from_stacked(60, 87, &s).is_none());
}

/// The manifest the generator writes is the one the game reads.
#[test]
fn the_written_manifest_reads_back() {
    let m = sf_data::pictures::Manifest::embedded();
    let text = manifest_text(&m.pictures);
    assert_eq!(sf_data::pictures::Manifest::parse(&text).unwrap(), m);
    assert_eq!(
        text,
        sf_data::pictures::EMBEDDED_MANIFEST.replace("\r\n", "\n")
    );
}

/// The filter is an area average: a one-pixel checkerboard of black and white filtered down eight
/// times is mid grey in every pixel. Point samples (the first filter: 4 x 4 per output pixel, at the
/// odd source pixels of an eight-pixel span) read only one colour and made it black or white.
#[test]
fn a_fine_pattern_filters_to_its_mean() {
    let (sw, sh) = (480u32, 352u32);
    let img: Vec<[u8; 4]> = (0..sw * sh)
        .map(|i| {
            let v = if (i % sw + i / sw) % 2 == 0 { 255 } else { 0 };
            [v, v, v, 255]
        })
        .collect();
    let out = resample(&img, sw, (0, 0, sw, sh), 60, 44, (0, 0, 60, 44));
    for p in out.chunks_exact(4) {
        assert!((127..=128).contains(&p[0]), "{p:?}");
        assert_eq!(p[0], p[1]);
        assert_eq!(p[3], 255);
    }
    // A span that is not a whole number of source pixels: each output pixel still weighs exactly
    // its share. 7 source pixels (one white, six black) into 2: the white one is 2/7 of the first
    // half... of 3.5 pixels, so the first output is 255 / 3.5 = 72.9.
    let row: Vec<[u8; 4]> = (0..7)
        .map(|i| if i == 0 { [255; 4] } else { [0, 0, 0, 255] })
        .collect();
    let two = resample(&row, 7, (0, 0, 7, 1), 2, 1, (0, 0, 2, 1));
    assert_eq!(&two[..4], &[73, 73, 73, 255]);
    assert_eq!(&two[4..], &[0, 0, 0, 255]);
}

/// The generator's code is pinned to the recipe's version: a change of `src/pictures.rs` fails this
/// test until it is looked at. If the change alters what is drawn, bump `version` in `recipe.ron`
/// (every picture goes stale) and run `cargo run -p sf_icon_gen -- --pictures`; either way pin the new
/// `(version, hash)` here. The hash is FNV-1a of the file with `\n` line ends.
const SOURCE_PIN: (u32, &str) = (7, "f747bebc4e93c69c");

#[test]
fn the_generator_source_matches_the_recipe_version() {
    // WP11.17i: the box filter moved to `sf_data::pictures::filter` (the game uses it for the exact
    // well size); it is part of what the generator draws, so the pin covers both files.
    let src = format!(
        "{}{}",
        include_str!("../pictures.rs"),
        include_str!("../../../../crates/sf_data/src/pictures/filter.rs")
    )
    .replace("\r\n", "\n");
    let h = sf_data::pictures::hash_text(sf_data::pictures::file_hash(src.as_bytes()));
    assert_eq!(
        (Recipe::embedded().version, h.as_str()),
        SOURCE_PIN,
        "src/pictures.rs or the filter changed: bump the recipe's version if what it draws changed, regenerate, re-pin"
    );
}

/// The mask is soft at its edge, so that a stripe one pixel wide keeps a line under it when the picture is made
/// smaller, and it never leaves the model.
#[test]
fn the_team_mask_is_soft_and_stays_on_the_model() {
    let (w, h) = (9usize, 9usize);
    let stripe = |x: usize| if x == 4 { [200, 180, 160, 255] } else { [0; 4] };
    let mask: Vec<u8> = (0..w * h).flat_map(|i| stripe(i % w)).collect();
    // The model ends right of column 4.
    let cover = |x: usize| [90, 90, 90, if x <= 4 { 255 } else { 0 }];
    let model: Vec<u8> = (0..w * h).flat_map(|i| cover(i % w)).collect();
    let soft = soft_mask(&mask, &model, w);
    let row: Vec<&[u8]> = soft[4 * w * 4..5 * w * 4].chunks_exact(4).collect();
    let shares: Vec<u8> = row.iter().map(|p| p[3]).collect();
    assert_eq!(shares, [0, 0, 0, 64, 128, 0, 0, 0, 0]);
    // The light is that of the stripe, not mixed with the nothing beside it.
    assert_eq!(&row[3][..3], &[200, 180, 160]);
}

/// The waterline runs straight from wheel to wheel, `draft` pixels up, and only what reaches it touches it.
#[test]
fn a_hull_lies_on_one_waterline() {
    // Two wheels down to row 30, the body between them ends at row 12.
    let low: Vec<Option<usize>> = (0..40)
        .map(|x| match x {
            5..=9 | 28..=32 => Some(30),
            10..=27 => Some(12),
            _ => None,
        })
        .collect();
    let line = waterline(&low, 8);
    for (x, at) in line.iter().enumerate() {
        match x {
            5..=9 | 28..=32 => assert_eq!(*at, Some((23, 4096)), "column {x}"),
            10..=27 => assert_eq!(*at, Some((23, 0)), "column {x}: over the water"),
            _ => assert_eq!(*at, None, "column {x}: no hull"),
        }
    }
}

/// A cut-out laid in its scene, as `(picture, before)`.
fn staged(role: &str, faction: sf_data::units::Faction, file: &str) -> (Picture, Picture) {
    let r = Recipe::embedded();
    let before = finish(&drawn(), &r, 240, 176, 100).unwrap();
    let mut p = before.clone();
    stage(&mut p, &r, faction, (role, file));
    (p, before)
}

fn mean(p: &Picture, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> [i64; 3] {
    let mut sum = [0i64; 3];
    for y in y0..y1 {
        for x in x0..x1 {
            let at = ((y * p.width + x) * 4) as usize;
            for (s, v) in sum.iter_mut().zip(&p.color[at..]) {
                *s += i64::from(*v);
            }
        }
    }
    sum.map(|v| v / i64::from((x1 - x0) * (y1 - y0)))
}

/// A scene has no see-through pixel, each side has its own air, each card its own hills, and the model throws
/// its shadow away from the sun.
#[test]
fn a_card_is_a_scene_of_its_side() {
    use sf_data::units::Faction::{Meridian, Veyran};
    let (a, before) = staged("power_plant", Meridian, "a");
    assert!(a.color.chunks_exact(4).all(|p| p[3] == 255));
    let (b, _) = staged("power_plant", Meridian, "b");
    let (v, _) = staged("power_plant", Veyran, "a");
    assert_ne!(a.color, b.color, "every card has its own hills");
    // At the left of the horizon the low sun: warm for Meridian, colder for Veyran.
    let sky = (0, 50, 20, 60);
    let (m, c) = (mean(&a, sky), mean(&v, sky));
    assert!(m[0] - m[2] > c[0] - c[2] + 10, "{m:?} against {c:?}");
    // Right of the model's foot the ground is darker than left of it.
    let (x0, _, x1, y1) = alpha_box(240, 176, &before.color).unwrap();
    let left = mean(&a, (x0 - 10, y1 - 14, x0 - 2, y1 - 4))[1];
    let right = mean(&a, (x1 + 2, y1 - 14, x1 + 10, y1 - 4))[1];
    assert!(right * 10 < left * 8, "{right} right of it, {left} left");
}

/// The cards of one side do not share one backdrop: each of the three horizons and of the three suns is on at least
/// five of them, and the sun stands over its horizon.
#[test]
fn the_cards_of_a_side_have_different_horizons_and_suns() {
    use sf_data::units::Faction::{Meridian, Veyran};
    let scene = &Recipe::embedded().scene;
    let cards = sf_data::pictures::Manifest::embedded().pictures;
    for side in [Meridian, Veyran] {
        let views: Vec<_> = cards
            .iter()
            .filter(|e| e.faction == side)
            .map(|e| view_of(scene, seed_of(&e.file, scene)))
            .collect();
        for h in scene.horizons_pct {
            let n = views.iter().filter(|v| v.0 == h).count();
            assert!(n >= 5, "{side:?}: horizon {h} on {n} cards");
        }
        for (x, _) in scene.suns_pct {
            let n = views.iter().filter(|v| v.1.0 == x).count();
            assert!(n >= 5, "{side:?}: sun at {x} on {n} cards");
        }
        assert!(views.iter().all(|(h, sun)| sun.1 < *h));
    }
}

/// A vessel lies in the sea: water where the ground was, its lowest part under water, foam against it and no
/// shadow beside it.
#[test]
fn a_vessel_lies_in_the_water() {
    use sf_data::units::Faction::Veyran;
    let (sea, before) = staged("gunboat", Veyran, "a");
    let (land, _) = staged("power_plant", Veyran, "a");
    let (x0, _, x1, y1) = alpha_box(240, 176, &before.color).unwrap();
    let foot = (4, 150, 40, 170);
    let (w, g) = (mean(&sea, foot), mean(&land, foot));
    let blue = |c: [i64; 3]| c[2] - c[0];
    assert!(blue(w) > blue(g) + 10, "sea {w:?}, ground {g:?}");
    // A row at the waterline is much lighter than the same without foam, and the rows under it less and less: the
    // foam fades into the water.
    let draft = Recipe::embedded().scene.draft_of("gunboat").unwrap() as u32;
    let mid = (x0 + x1) / 2;
    let mut calm = Recipe::embedded();
    calm.scene.hull.foam_pct = 0;
    let mut bare = before.clone();
    stage(&mut bare, &calm, Veyran, ("gunboat", "a"));
    let gain: Vec<i64> = (y1 - draft - 8..y1 + 2)
        .map(|y| (mid - 30, y, mid + 30, y + 1))
        .map(|row| mean(&sea, row)[1] - mean(&bare, row)[1])
        .collect();
    println!("the foam row by row: {gain:?}");
    let top = (0..gain.len()).max_by_key(|&i| gain[i]).unwrap();
    assert!(gain[top] > 30, "{gain:?}");
    assert!(gain[top..].windows(2).all(|p| p[1] <= p[0] + 2), "{gain:?}");
    let beside = mean(&sea, (x1 + 2, y1 - 14, x1 + 10, y1 - 4))[1];
    let left = mean(&sea, (x0 - 10, y1 - 14, x0 - 2, y1 - 4))[1];
    assert!(
        beside * 10 > left * 7,
        "no shadow on the sea: {beside}, {left}"
    );
}

/// The glyph is baked over the picture in its bottom-left corner and clears the team area under it.
#[test]
fn the_glyph_lies_in_the_bottom_left_corner_over_the_team_area() {
    let mut p = finish(&drawn(), &Recipe::embedded(), 60, 44, 100).unwrap();
    for px in p.mask.chunks_exact_mut(4) {
        px.copy_from_slice(&[255, 255, 255, 255]);
    }
    let icon: Vec<u8> = (0..64 * 64).flat_map(|_| [255u8, 255, 255, 255]).collect();
    let mut r = Recipe::embedded();
    (r.glyph_pct, r.glyph_up_pct) = (32, 0);
    bake_glyph(&mut p, &icon, 64, &r);
    let (side, _) = glyph_pixels(&icon, 64, 44, 32, &r.badge);
    assert_eq!(side, 14);
    assert_eq!(glyph_at(44, side, 0), (1, 29));
    let at = |x: u32, y: u32| ((y * 60 + x) * 4) as usize;
    assert_eq!(glyph_at(44, side, 30), (1, 17), "over the name");
    assert_eq!(&p.color[at(1, 29)..at(1, 29) + 4], &[20, 23, 18, 255]);
    assert_eq!(&p.color[at(14, 42)..at(14, 42) + 4], &[20, 23, 18, 255]);
    assert_eq!(p.mask[at(14, 42) + 3], 0);
    assert_eq!(p.mask[at(15, 42) + 3], 255, "right of the glyph");
    assert_eq!(p.mask[at(1, 28) + 3], 255, "above the glyph");
}

/// The outline of `model` as the generator's camera of `recipe` sees it, without a GPU: every triangle of
/// level 0 filled. The pixels of the part `head` are team area, also where something stands before them.
fn silhouette(
    model: &LoadedModel,
    recipe: &Recipe,
    head: Option<usize>,
    crown_pct: Option<u32>,
) -> Drawn {
    let (w, h) = recipe.largest();
    let (w, h) = (u32::from(w), u32::from(h));
    let view = camera(model, recipe, w as f32 / h as f32).expect("a model with vertices");
    let n = (w * h) as usize;
    let (mut body, mut team) = (vec![false; n], vec![false; n]);
    for (i, m) in rest_parts(model) {
        let mesh = &model.levels[0].parts[i].mesh;
        let at: Vec<[f32; 2]> = mesh
            .vertices
            .iter()
            .map(|v| (view * m).project_point3(Vec3::from_array(v.position)))
            .map(|p| [(p.x + 1.0) * 0.5 * w as f32, (1.0 - p.y) * 0.5 * h as f32])
            .collect();
        for t in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|k| at[k as usize]);
            let side = |p: [f32; 2], q: [f32; 2], x: f32, y: f32| {
                (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])
            };
            let span = |k: usize, most: u32| {
                let (lo, hi) = (a[k].min(b[k]).min(c[k]), a[k].max(b[k]).max(c[k]));
                (lo.max(0.0) as u32)..(hi.max(0.0).ceil() as u32).min(most)
            };
            for y in span(1, h) {
                for x in span(0, w) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let s = [side(a, b, px, py), side(b, c, px, py), side(c, a, px, py)];
                    if s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0) {
                        let k = (y * w + x) as usize;
                        body[k] = true;
                        team[k] |= head == Some(i);
                    }
                }
            }
        }
    }
    // A skinned figure has no part of a head: its top `crown_pct` of the rows stand for it.
    if let Some(pct) = crown_pct {
        let rows: Vec<u32> = (0..h)
            .filter(|&y| (0..w).any(|x| body[(y * w + x) as usize]))
            .collect();
        if let (Some(&top), Some(&foot)) = (rows.first(), rows.last()) {
            let crown = top + (foot - top + 1) * pct / 100;
            for y in top..crown {
                for x in 0..w {
                    let k = (y * w + x) as usize;
                    team[k] = body[k];
                }
            }
        }
    }
    let shot = |paint: &dyn Fn(usize) -> [u8; 4]| (0..n).flat_map(paint).collect::<Vec<u8>>();
    let model_or = |k: usize, model: u8, back: u8| match body[k] {
        true => [model, model, model, 255],
        false => [back, back, back, 255],
    };
    Drawn {
        width: w,
        height: h,
        on_black: shot(&|k| model_or(k, 120, 0)),
        on_white: shot(&|k| model_or(k, 120, 255)),
        team_white: shot(&|k| model_or(k, if team[k] { 220 } else { 120 }, 0)),
        team_black: shot(&|k| model_or(k, if team[k] { 20 } else { 120 }, 0)),
        back: vec![0; n * 4],
        back_white: vec![0; n * 4],
    }
}

/// Every model of `category` in the definitions, with its role.
fn models_of(
    wanted: &dyn Fn(sf_data::units::Category) -> bool,
) -> Vec<(String, String, LoadedModel)> {
    use sf_data::units::{Model, UnitDefs};
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut out = Vec::new();
    for d in UnitDefs::embedded().units() {
        for &f in d.factions.iter().filter(|_| wanted(d.category)) {
            let Model::Glb(file) = d.model_for(Some(f)) else {
                continue;
            };
            let axes = sf_render::glb::AxisConvention::ENGINE;
            let model = sf_render::glb::load_glb_file(&assets.join(file), &axes).unwrap();
            out.push((d.id.clone(), file.clone(), model));
        }
    }
    out
}

/// The portrait's recipe drawn at its own size, not larger: the framing is the same.
fn upright() -> Recipe {
    Recipe {
        supersample: 1,
        ..Recipe::embedded().for_portrait()
    }
}

/// WP11.17m-6: every head of every soldier role of the definitions, a crew's and a pair's too, stands whole in the
/// portrait, clear of its edges, and is large enough to be a face.
#[test]
fn a_portrait_has_the_whole_head_of_every_soldier_role() {
    use sf_data::units::Category;
    let (recipe, r) = (Recipe::embedded(), upright());
    let size = r.largest();
    let (w, h) = (u32::from(size.0), u32::from(size.1));
    let mut roles = std::collections::BTreeSet::new();
    for (role, file, model) in models_of(&|c| c == Category::Infantry) {
        let parts = &model.levels[0].parts;
        // A skinned figure is one part (`skin`) with no head of its own: the top rows of the figure (the rule's
        // crown) stand for it.
        let named: Vec<usize> = (0..parts.len())
            .filter(|&i| parts[i].name.starts_with("head"))
            .collect();
        let crown = named
            .is_empty()
            .then_some(u32::from(recipe.portrait.crown_pct));
        let heads: Vec<Option<usize>> = if named.is_empty() {
            vec![None]
        } else {
            named.into_iter().map(Some).collect()
        };
        for head in heads {
            let what = format!(
                "{file}, {}",
                head.map_or("crown", |i| parts[i].name.as_str())
            );
            let drawn = silhouette(&model, &r, head, crown);
            let top = r.crop_pct(&role, Category::Infantry);
            let cut = recipe.portrait_cut(&role, Category::Infantry);
            let p = finish_cut(&drawn, &r, (w, h), top, cut).unwrap();
            // The head is what the mask paints: its own rgb, where the picture is.
            let team: Vec<u8> = p
                .mask
                .chunks_exact(4)
                .flat_map(|m| {
                    [
                        m[0],
                        m[1],
                        m[2],
                        if m[0].max(m[1]).max(m[2]) > 100 {
                            255
                        } else {
                            0
                        },
                    ]
                })
                .collect();
            let (x0, y0, x1, y1) = alpha_box(w, h, &team).unwrap_or_else(|| panic!("{what}"));
            println!("{what}: {x0}..{x1} x {y0}..{y1}");
            assert!(x0 >= 2 && x1 + 2 <= w, "{what}: {x0}..{x1} of {w}");
            assert!(y0 >= 2 && y1 + 2 <= h, "{what}: {y0}..{y1} of {h}");
            assert!((y1 - y0) * 100 >= h * 12, "{what}: {} high", y1 - y0);
        }
        roles.insert(role);
    }
    assert_eq!(roles.len(), 11, "{roles:?}");
}

/// Anything but a soldier has its front whole at the left and loses at most its rear: the first column of the model
/// stands inside the picture, the model never leaves it at the top or the foot, and it is larger than it would be
/// with nothing cut.
#[test]
fn a_portrait_of_a_vehicle_or_a_structure_shows_its_front() {
    use sf_data::units::Category;
    let (recipe, r) = (Recipe::embedded(), upright());
    let (w, h) = r.largest();
    let (w, h) = (u32::from(w), u32::from(h));
    let (mut seen, mut cut_off) = (0, 0);
    for (role, file, model) in models_of(&|c| !matches!(c, Category::Infantry | Category::Object)) {
        let drawn = silhouette(&model, &r, None, None);
        let at = |cut| {
            let p = finish_cut(&drawn, &r, (w, h), 100, cut).unwrap();
            alpha_box(w, h, &p.color).unwrap()
        };
        let whole = at(Cut::Nothing);
        let (x0, y0, x1, y1) = at(recipe.portrait_cut(&role, Category::Vehicle));
        assert!(x0 >= 2, "{file}: the front at {x0}");
        assert!(y0 >= 1 && y1 <= h, "{file}: {y0}..{y1}");
        assert!(y1 - y0 >= whole.3 - whole.1, "{file}: smaller");
        assert!(x1 + 2 >= whole.2, "{file}: ends at {x1}");
        cut_off += usize::from(x1 == w);
        seen += 1;
    }
    assert!(seen > 30 && cut_off > seen / 2, "{cut_off} of {seen}");
}

/// The cut on a drawing made by hand, a box of 40 x 30 with a head of 6 at its left: with nothing cut it is as wide
/// as the picture's room; at the rear it runs to the right edge; a head stays whole however much may go.
#[test]
fn what_is_cut_leaves_the_front_or_the_head() {
    let r = upright();
    let mut d = drawn();
    for y in 10..40 {
        for x in 20..60 {
            let at = ((y * W + x) * 4) as usize;
            let (body, head) = (y >= 16, y < 16 && (22..28).contains(&x));
            let k = |on: u8, off: u8| if body || head { [on; 4] } else { [off; 4] };
            d.on_black[at..at + 4].copy_from_slice(&k(120, 0));
            d.on_white[at..at + 4].copy_from_slice(&k(120, 255));
            d.team_white[at..at + 4].copy_from_slice(&k(if head { 220 } else { 120 }, 0));
            d.team_black[at..at + 4].copy_from_slice(&k(if head { 20 } else { 120 }, 0));
        }
    }
    let at = |cut| {
        let p = finish_cut(&d, &r, (90, 120), 100, cut).unwrap();
        let body = alpha_box(90, 120, &p.color).unwrap();
        (body, alpha_box(90, 120, &p.mask).unwrap())
    };
    let (whole, _) = at(Cut::Nothing);
    assert!(whole.0 >= 1 && whole.2 <= 89, "{whole:?}");
    let (rear, _) = at(Cut::Rear { wider_pct: 30 });
    assert!(rear.0 >= 1 && rear.2 == 90, "{rear:?}");
    let taller = |b: (u32, u32, u32, u32)| b.3 - b.1;
    assert!(taller(rear) * 10 > taller(whole) * 12, "{rear:?} {whole:?}");
    // The head is near the left side, so all that goes goes at the right.
    let (side, head) = at(Cut::BesideTheCrown {
        wider_pct: 100,
        crown_pct: 15,
    });
    assert!(side.2 == 90, "{side:?}");
    assert!(head.0 >= 2 && head.2 <= 88, "{head:?}");
}

/// A soldier shown to the thigh moves aside until the sign of his role covers nothing of him, and no further; one the
/// sign does not reach stays in the middle.
#[test]
fn a_soldier_stands_clear_of_the_sign_of_his_role() {
    let left_of = |r: &Recipe| {
        let p = finish(&drawn(), r, 100, 44, 50).unwrap();
        let (x0, ..) = alpha_box(100, 44, &p.color).unwrap();
        (p, x0)
    };
    let mut r = Recipe::embedded();
    r.glyph_pct = 0;
    let (_, middle) = left_of(&r);
    // As high as the picture: it reaches past where he stands.
    (r.glyph_pct, r.glyph_up_pct) = (70, 0);
    let (side, (gx, gy)) = (30, glyph_at(44, 30, 0));
    assert!(middle < gx + side, "the sign does not reach him: {middle}");
    let (p, aside) = left_of(&r);
    for y in gy..gy + side {
        for x in 0..gx + side {
            assert!(p.color[((y * 100 + x) * 4 + 3) as usize] < 128, "{x}, {y}");
        }
    }
    assert!((gx + side..=gx + side + 2).contains(&aside), "{aside}");
}
