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
const SOURCE_PIN: (u32, &str) = (9, "9dde50bbe3e3bd9d");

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

/// A pixel of `model` as the generator's camera of `recipe` sees it, without a GPU: what is nearest there.
#[derive(Clone, Copy)]
struct Seen {
    depth: f32,
    normal: Vec3,
    /// The first joint of the triangle's first vertex; `None` for a rigid model.
    joint: Option<u8>,
}

/// Every pixel of the drawing of `model`, and which of them a vertex group `of` (by its joint) covers, also where
/// something stands before it.
fn look(model: &LoadedModel, recipe: &Recipe, of: &[u8]) -> (Vec<Option<Seen>>, Vec<bool>) {
    let (w, h) = recipe.largest();
    let (w, h) = (u32::from(w), u32::from(h));
    let view = camera(model, recipe, w as f32 / h as f32).expect("a model with vertices");
    let mut seen: Vec<Option<Seen>> = vec![None; (w * h) as usize];
    let mut group = vec![false; seen.len()];
    for (i, m) in rest_parts(model) {
        let mesh = &model.levels[0].parts[i].mesh;
        let at: Vec<Vec3> = mesh
            .vertices
            .iter()
            .map(|v| (view * m).project_point3(Vec3::from_array(v.position)))
            .map(|p| {
                Vec3::new(
                    (p.x + 1.0) * 0.5 * w as f32,
                    (1.0 - p.y) * 0.5 * h as f32,
                    p.z,
                )
            })
            .collect();
        for t in mesh.indices.chunks_exact(3) {
            let k = [t[0], t[1], t[2]].map(|k| k as usize);
            let [a, b, c] = k.map(|k| at[k]);
            let side = |p: Vec3, q: Vec3, x: f32, y: f32| {
                (q.x - p.x) * (y - p.y) - (q.y - p.y) * (x - p.x)
            };
            let all = side(a, b, c.x, c.y);
            if all == 0.0 {
                continue;
            }
            let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
            let span = |lo: f32, hi: f32, most: u32| {
                (lo.max(0.0) as u32)..(hi.max(0.0).ceil() as u32).min(most)
            };
            let joint = mesh.skin.get(k[0]).map(|s| s.joints[0]);
            for y in span(lo.y, hi.y, h) {
                for x in span(lo.x, hi.x, w) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let share = [side(b, c, px, py), side(c, a, px, py), side(a, b, px, py)]
                        .map(|s| s / all);
                    if share.iter().any(|s| *s < 0.0) {
                        continue;
                    }
                    let here = (y * w + x) as usize;
                    group[here] |= joint.is_some_and(|j| of.contains(&j));
                    let depth = a.z * share[0] + b.z * share[1] + c.z * share[2];
                    if seen[here].is_none_or(|s| depth < s.depth) {
                        let n = k.map(|k| Vec3::from_array(mesh.vertices[k].normal));
                        let n = n[0] * share[0] + n[1] * share[1] + n[2] * share[2];
                        seen[here] = Some(Seen {
                            depth,
                            normal: m.transform_vector3(n).normalize_or_zero(),
                            joint,
                        });
                    }
                }
            }
        }
    }
    (seen, group)
}

/// A drawing of the pixels `body`, those of `team` team area.
fn painted(recipe: &Recipe, body: &[bool], team: &[bool]) -> Drawn {
    let (w, h) = recipe.largest();
    let n = body.len();
    let shot = |paint: &dyn Fn(usize) -> [u8; 4]| (0..n).flat_map(paint).collect::<Vec<u8>>();
    let model_or = |k: usize, model: u8, back: u8| match body[k] {
        true => [model, model, model, 255],
        false => [back, back, back, 255],
    };
    Drawn {
        width: u32::from(w),
        height: u32::from(h),
        on_black: shot(&|k| model_or(k, 120, 0)),
        on_white: shot(&|k| model_or(k, 120, 255)),
        team_white: shot(&|k| model_or(k, if team[k] { 220 } else { 120 }, 0)),
        team_black: shot(&|k| model_or(k, if team[k] { 20 } else { 120 }, 0)),
        back: vec![0; n * 4],
        back_white: vec![0; n * 4],
    }
}

/// Every model of the definitions whose category is `wanted`, one of each side that has the role, turned as for its
/// portrait.
struct Shipped {
    role: String,
    file: String,
    category: sf_data::units::Category,
    model: LoadedModel,
    heads: Vec<u8>,
}

fn models_of(wanted: &dyn Fn(sf_data::units::Category) -> bool) -> Vec<Shipped> {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut out = Vec::new();
    // The ones that have a picture.
    for w in sf_data::pictures::wanted(&sf_data::units::UnitDefs::embedded()) {
        if !wanted(w.category) {
            continue;
        }
        let axes = sf_render::glb::AxisConvention::ENGINE;
        let path = assets.join(&w.model);
        out.push(Shipped {
            model: turned(
                sf_render::glb::load_glb_file(&path, &axes).unwrap(),
                Recipe::embedded().portrait.turn_of(&w.file),
            ),
            role: w.role,
            file: w.file,
            category: w.category,
            heads: head_joints(&std::fs::read(&path).unwrap()),
        });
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

/// The portrait of `s` with the pixels `marked` of the drawing as team area.
fn portrait_of(s: &Shipped, seen: &[Option<Seen>], marked: &[bool]) -> (Picture, Placed) {
    let (recipe, r) = (Recipe::embedded(), upright());
    let body: Vec<bool> = seen.iter().map(Option::is_some).collect();
    let (w, h) = r.largest();
    let top = r.crop_pct(&s.role, s.category);
    let cut = recipe.portrait_cut(&s.role, s.category);
    let drawn = painted(&r, &body, marked);
    finish_placed(&drawn, &r, (w.into(), h.into()), top, cut).unwrap()
}

/// The pixels of a portrait that show what was marked, at half cover or more.
fn shown(p: &Picture) -> Vec<u8> {
    let of = |m: &[u8]| [m[0], m[1], m[2], if m[3] >= 128 { 255 } else { 0 }];
    p.mask.chunks_exact(4).flat_map(of).collect()
}

/// The joints of the heads are found by their names in the shipped files: one of a soldier, two of a crew, none of a
/// vehicle; and something of the figure hangs on each.
#[test]
fn the_heads_are_found_by_name() {
    use sf_data::units::Category;
    let crews = Recipe::embedded().whole;
    for s in models_of(&|_| true) {
        let want = match s.category {
            Category::Infantry => 1 + usize::from(crews.contains(&s.role)),
            _ => 0,
        };
        assert_eq!(s.heads.len(), want, "{}: {:?}", s.file, s.heads);
        let skin = |j: u8| {
            let mut parts = s.model.levels[0].parts.iter();
            parts.any(|p| p.mesh.skin.iter().any(|v| v.joints[0] == j))
        };
        assert!(s.heads.iter().all(|&j| skin(j)), "{}", s.file);
    }
    assert!(head_joints(b"glTF").is_empty());
}

/// WP11.17m-6: every head of every soldier role with a picture, both of a crew too, stands whole in the portrait,
/// clear of its edges, and is about a quarter of the picture high; a crew's a little less. The head is what hangs
/// on the joint of that name, its helmet with it. The narrowest frame of a group shows it whole too.
#[test]
fn a_portrait_has_the_whole_head_of_every_soldier_role() {
    use sf_data::units::Category;
    /// Percent of the picture's height. Measured: 25 to 27 and 19 to 20.
    const HEAD: std::ops::RangeInclusive<u32> = 22..=30;
    const HEAD_OF_A_CREW: std::ops::RangeInclusive<u32> = 16..=22;
    let (recipe, r) = (Recipe::embedded(), upright());
    let (w, h) = r.largest();
    let (w, h) = (u32::from(w), u32::from(h));
    let look_of_hud = sf_data::hud_look::HudLook::embedded();
    let mut roles = std::collections::BTreeSet::new();
    for s in models_of(&|c| c == Category::Infantry) {
        for &head in &s.heads {
            let what = format!("{}, joint {head}", s.file);
            let (seen, covered) = look(&s.model, &r, &[head]);
            let (p, placed) = portrait_of(&s, &seen, &covered);
            let (x0, y0, x1, y1) = alpha_box(w, h, &shown(&p)).unwrap_or_else(|| panic!("{what}"));
            println!("{what}: {x0}..{x1} x {y0}..{y1}");
            assert!(x0 >= 2 && x1 + 2 <= w, "{what}: {x0}..{x1} of {w}");
            assert!(y0 >= 2 && y1 + 2 <= h, "{what}: {y0}..{y1} of {h}");
            let high = ((y1 - y0) * 100 + h / 2) / h;
            let band = match recipe.whole.contains(&s.role) {
                true => HEAD_OF_A_CREW,
                false => HEAD,
            };
            assert!(band.contains(&high), "{what}: {high} % high, not {band:?}");
            // The frame of a group, as narrow as it may be, round the focus.
            let focus = focus_of(&s.model, &r, &s.heads, &placed).unwrap();
            for sizes in [&look_of_hud.full.panel, &look_of_hud.compact.panel] {
                let (narrow, high) = (sizes.portrait_min_px, sizes.portrait_px.1);
                let part = h as f32 * f32::from(narrow) / f32::from(high);
                let from =
                    (f32::from(focus) / 100.0 * w as f32 - part * 0.5).clamp(0.0, w as f32 - part);
                assert!(
                    x0 as f32 >= from && x1 as f32 <= from + part,
                    "{what}: {x0}..{x1} not in {from}..{} of a group",
                    from + part
                );
            }
        }
        roles.insert(s.role);
    }
    // Nine roles have a picture; civilian and technician (Neutral) have none.
    assert_eq!(roles.len(), 9, "{roles:?}");
}

/// The mean light (linear luminance) of the pixels of `p` that `marked` shows, and how many they are.
fn mean_light(p: &Picture, marked: &[u8]) -> (f32, usize) {
    let lit = p.color.chunks_exact(4).zip(marked.chunks_exact(4));
    let lit = lit
        .filter(|(_, m)| m[3] > 0)
        .map(|(c, _)| 0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2]));
    let all: Vec<f32> = lit.collect();
    (all.iter().sum::<f32>() / all.len().max(1) as f32, all.len())
}

/// A face has a light side and a dark one, in the committed portraits: in the lower half of every soldier's head, what
/// is turned to the key light is at least `FACE_LIGHT_TO_DARK` times as light as what is turned away from it.
#[test]
fn a_soldiers_face_has_a_light_side_and_a_dark_one() {
    use sf_data::units::Category;
    /// In linear light. A reckoning of the same light on the processor gave 5.1 to 10.6.
    const FACE_LIGHT_TO_DARK: f32 = 3.0;
    let (recipe, r) = (Recipe::embedded(), upright());
    let (x, y, z) = r.sun_direction_pct;
    let sun = -Vec3::new(f32::from(x), f32::from(y), f32::from(z)).normalize();
    let w = u32::from(r.largest().0);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut fails = Vec::new();
    for s in models_of(&|c| c == Category::Infantry) {
        let round = smoothed(&s.model, r.smooth_deg);
        let file = sf_data::pictures::picture_file(&s.file, recipe.portrait.size);
        let png = sf_render::image::read_png(&assets.join("ui/pictures").join(file)).unwrap();
        let made = Picture::from_stacked(png.width, png.height, &png.pixels).unwrap();
        for &head in &s.heads {
            let (seen, _) = look(&round, &r, &[head]);
            let of_head = |k: usize| seen[k].is_some_and(|s| s.joint == Some(head));
            let rows: Vec<u32> = (0..seen.len())
                .filter(|&k| of_head(k))
                .map(|k| k as u32 / w)
                .collect();
            let half = (rows.first().unwrap() + rows.last().unwrap()) / 2;
            let side = |turned: &dyn Fn(f32) -> bool| {
                let face = |k: usize| of_head(k) && k as u32 / w >= half;
                let on = |k: usize| face(k) && seen[k].is_some_and(|s| turned(s.normal.dot(sun)));
                let marked: Vec<bool> = (0..seen.len()).map(on).collect();
                mean_light(&made, &shown(&portrait_of(&s, &seen, &marked).0))
            };
            let (light, dark) = (side(&|d| d > 0.35), side(&|d| d < 0.05));
            let what = format!("{}, joint {head}: light {light:?}, dark {dark:?}", s.file);
            println!("{what}");
            assert!(light.1 >= 60 && dark.1 >= 60, "{what}: a side is not seen");
            if light.0 < dark.0 * FACE_LIGHT_TO_DARK {
                fails.push(what);
            }
        }
    }
    assert!(fails.is_empty(), "{fails:#?}");
}

/// Anything but a soldier fills its frame. Its front stands whole at the left and it loses at most its rear; the first
/// column stands inside the picture and it never leaves it at the top or the foot. The longer of the two sides of a
/// structure that the camera sees is as wide as four fifths of the picture or more, or the structure is as high as
/// the picture lets it; a low one stands low, with the sky over it.
#[test]
fn a_portrait_of_a_vehicle_or_a_structure_fills_its_frame() {
    use sf_data::units::Category;
    /// Percent of the picture: the longer side of a structure (measured 83 to 95), the height of what is as high as the
    /// picture lets it, and the box of a vehicle or a vessel in the picture's area (measured: 47 the lowest).
    const LONG_SIDE: f32 = 80.0;
    const HIGH: u32 = 85;
    const VEHICLE: u32 = 40;
    let (recipe, r) = (Recipe::embedded(), upright());
    let (w, h) = r.largest();
    let (w, h) = (u32::from(w), u32::from(h));
    let yaw = f32::from(r.yaw_deg).to_radians();
    let mut seen = [0; 3];
    for s in models_of(&|c| c != Category::Infantry) {
        let (pixels, none) = look(&s.model, &r, &[]);
        let (p, placed) = portrait_of(&s, &pixels, &none);
        let (x0, y0, x1, y1) = alpha_box(w, h, &p.color).unwrap();
        let file = &s.file;
        println!("{file}: {x0}..{x1} x {y0}..{y1}");
        assert!(x0 >= 2, "{file}: the front at {x0}");
        assert!(y0 >= 1 && y1 <= h, "{file}: {y0}..{y1}");
        let high = (y1 - y0) * 100 / h;
        assert!(x1 + 2 >= w * 9 / 10, "{file}: ends at {x1}");
        // Low, or as high as it may be: never in the middle with empty ground before it.
        let foot = y1 * 100 / h;
        assert!(
            foot + 3 >= recipe.portrait.foot_pct.into() || high >= HIGH,
            "{file}: foot at {foot}"
        );
        if s.category == Category::Structure {
            let (lo, hi) = bounds(&s.model).unwrap();
            let long = ((hi.x - lo.x) * yaw.sin().abs()).max((hi.z - lo.z) * yaw.cos());
            // From metres to pixels of the picture: over the drawing.
            let view = camera(&s.model, &r, w as f32 / h as f32).unwrap();
            let metre = view
                .transform_vector3(Vec3::new(-yaw.sin(), 0.0, yaw.cos()))
                .x
                .abs();
            let drawn = long * metre * 0.5 * w as f32;
            let wide = drawn * placed.to.2 as f32 / (placed.from.2 - placed.from.0) as f32;
            let wide = wide * 100.0 / w as f32;
            println!("  longer side {wide:.0} %, {high} % high");
            assert!(
                wide >= LONG_SIDE || high >= HIGH,
                "{file}: {wide} % wide, {high} % high"
            );
            seen[0] += 1;
        } else {
            let area = (x1 - x0) * (y1 - y0) * 100 / (w * h);
            println!("  {area} % of the frame");
            assert!(area >= VEHICLE, "{file}: {area} % of the frame");
            seen[1] += 1;
        }
        seen[2] += usize::from(x1 == w);
    }
    let [structures, others, cut] = seen;
    assert!(structures >= 20 && others >= 12, "{seen:?}");
    assert!(cut * 2 > structures + others, "{seen:?}");
}

/// A model that is turned shows the camera of the portraits what one that far round it towards +Z would see: a quarter
/// turn brings what lay at +Z to +X. All of its parts turn.
#[test]
fn a_turned_model_shows_its_other_side() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let path = path.join("set_v6/meridian_radar.glb");
    let model =
        sf_render::glb::load_glb_file(&path, &sf_render::glb::AxisConvention::ENGINE).unwrap();
    // The highest corner is that of the mast, off the middle on both axes.
    let top = |m: &LoadedModel| {
        let at = |(i, w): (usize, Mat4)| {
            let mesh = m.levels[0].parts[i].mesh.clone();
            let own = mesh.vertices.iter().map(|v| Vec3::from_array(v.position));
            own.map(|p| w.transform_point3(p)).collect::<Vec<_>>()
        };
        let all = rest_parts(m).into_iter().flat_map(at);
        all.max_by(|a, b| a.y.total_cmp(&b.y)).unwrap()
    };
    let was = top(&model);
    assert!(was.x.abs() > 1.0 && was.z.abs() > 1.0, "{was}");
    let now = top(&turned(model, 90));
    assert!(
        now.distance(Vec3::new(was.z, was.y, -was.x)) < 1e-3,
        "{was} {now}"
    );
}

/// The engine's shadow map lies over the whole of every model as [`draw`] shows it, so that no part of one is without
/// its shadow; the cards have none.
#[test]
fn every_model_lies_in_its_shadow_map() {
    let r = upright();
    assert_eq!(self_shadow(&Recipe::embedded()), None);
    let map = self_shadow(&r).expect("the portraits have one").map;
    let (w, h) = r.largest();
    for s in models_of(&|_| true) {
        let (lo, hi) = bounds(&s.model).unwrap();
        let long = (hi - lo).length();
        let view = camera(&s.model, &r, f32::from(w) / f32::from(h)).unwrap()
            * Mat4::from_scale(Vec3::splat(long));
        for (x, y, z) in [r.sun_direction_pct, r.back_light.direction_pct] {
            let way = Vec3::new(f32::from(x), f32::from(y), f32::from(z));
            let frame = sf_render::sun_shadow::fit(view, way, (0.0, 0.0), &map);
            for (i, m) in rest_parts(&s.model) {
                for v in &s.model.levels[0].parts[i].mesh.vertices {
                    let p = m.transform_point3(Vec3::from_array(v.position)) / long;
                    let (tx, ty, depth) = frame.texel_of(p, map.size);
                    let side = 0.0..=map.size as f32;
                    assert!(
                        side.contains(&tx) && side.contains(&ty) && (0.0..=1.0).contains(&depth),
                        "{}: {tx}, {ty}, {depth}",
                        s.file
                    );
                }
            }
        }
    }
}

/// Normals are the mean of faces that meet flat and stay where they meet at an edge: a ridge of 40 degrees is round at
/// 60 and an edge at 20; a corner of 90 stays an edge at both. A place without a face keeps its normal.
#[test]
fn a_flat_ridge_is_round_and_a_corner_stays() {
    use sf_render::mesh::Vertex;
    let ridge = |degrees: f32, limit: f32| {
        let turn = degrees.to_radians();
        // Two strips that meet in the z axis: one lies flat, one falls off to +x.
        let (flat, slope) = (Vec3::Y, Vec3::new(turn.sin(), turn.cos(), 0.0));
        let far = Vec3::new(turn.cos(), -turn.sin(), 0.0);
        let faces = [
            ([Vec3::ZERO, Vec3::NEG_X, Vec3::NEG_X + Vec3::Z], flat),
            ([Vec3::ZERO, Vec3::NEG_X + Vec3::Z, Vec3::Z], flat),
            ([Vec3::ZERO, Vec3::Z, far + Vec3::Z], slope),
            ([Vec3::ZERO, far + Vec3::Z, far], slope),
        ];
        let corners = faces.iter().flat_map(|(at, n)| at.map(|p| (p, *n)));
        let vertices: Vec<Vertex> = corners
            .map(|(p, n)| Vertex::team(p.to_array(), n.to_array()))
            .collect();
        let mesh = MeshData {
            indices: (0..vertices.len() as u32).collect(),
            vertices,
            ..MeshData::default()
        };
        let normals = round_normals(&mesh, limit.to_radians().cos());
        // At the ridge, seen from both strips, and at the far side of the flat one.
        (
            Vec3::from_array(normals[0]),
            Vec3::from_array(normals[6]),
            Vec3::from_array(normals[1]),
        )
    };
    let near = |a: Vec3, b: Vec3| a.distance(b) < 1e-3;
    let slope = |d: f32| Vec3::new(d.to_radians().sin(), d.to_radians().cos(), 0.0);
    let (a, b, far) = ridge(40.0, 60.0);
    assert!(near(a, slope(20.0)) && near(b, slope(20.0)), "{a} {b}");
    assert!(near(far, Vec3::Y), "{far}");
    for (degrees, limit) in [(40.0, 20.0), (90.0, 60.0), (90.0, 20.0)] {
        let (a, b, _) = ridge(degrees, limit);
        assert!(
            near(a, Vec3::Y) && near(b, slope(degrees)),
            "{degrees}: {a} {b}"
        );
    }
}

/// A smoothed soldier has other normals in level 0 on many corners, and no other place, face or level.
#[test]
fn a_smoothed_soldier_differs_in_his_normals_alone() {
    let mut men = models_of(&|c| c == sf_data::units::Category::Infantry);
    let model = men.remove(0).model;
    let round = smoothed(&model, 60);
    let (mut all, mut moved) = (0, 0);
    for (a, b) in model.levels[0].parts.iter().zip(&round.levels[0].parts) {
        assert_eq!(a.mesh.indices, b.mesh.indices);
        for (v, w) in a.mesh.vertices.iter().zip(&b.mesh.vertices) {
            assert_eq!(v.position, w.position);
            all += 1;
            moved += usize::from(v.normal != w.normal);
        }
    }
    println!("{moved} of {all} normals");
    assert!(moved * 4 > all, "{moved} of {all}");
    for (a, b) in model.levels.iter().zip(&round.levels).skip(1) {
        for (a, b) in a.parts.iter().zip(&b.parts) {
            let same = |a: &MeshData, b: &MeshData| {
                let both = a.vertices.iter().zip(&b.vertices);
                both.into_iter().all(|(v, w)| v.normal == w.normal)
            };
            assert!(same(&a.mesh, &b.mesh));
        }
    }
}

/// The grain moves a pixel by at most its levels, all three channels alike, and the cards have none.
#[test]
fn the_grain_has_no_colour_and_the_cards_have_none() {
    use sf_data::units::Faction::Meridian;
    let mut r = Recipe::embedded();
    assert_eq!(r.grade.grain, 0);
    let mut lay = |grain: u8| {
        r.grade.grain = grain;
        let mut p = finish(&drawn(), &r, 240, 176, 100).unwrap();
        stage(&mut p, &r, Meridian, ("power_plant", "a"));
        p.color
    };
    let (none, some) = (lay(0), lay(2));
    let mut moved = 0;
    for (a, b) in none.chunks_exact(4).zip(some.chunks_exact(4)) {
        let d: Vec<i32> = (0..3).map(|c| i32::from(b[c]) - i32::from(a[c])).collect();
        assert!(d.iter().all(|v| v.abs() <= 3), "{d:?}");
        // Alike but for the rounding of each channel, where none is at its end.
        if a[..3].iter().all(|v| (8..=247).contains(v)) {
            assert!(
                (d[0] - d[1]).abs() <= 1 && (d[1] - d[2]).abs() <= 1,
                "{d:?}"
            );
        }
        moved += usize::from(d.iter().any(|v| *v != 0));
    }
    assert!(moved * 2 > none.len() / 4, "{moved}");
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
