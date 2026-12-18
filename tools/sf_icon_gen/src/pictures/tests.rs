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
    // height is (44 * 86 % - 2) = 35, so the box is 46 x 35 with its rim, centred.
    assert_eq!(
        (x0 + x1) as i32 - 60,
        0,
        "centred left to right: {x0}..{x1}"
    );
    let w = x1 - x0;
    assert!((44..=50).contains(&w), "width {w}");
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
