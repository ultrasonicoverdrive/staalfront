use super::*;
use crate::color::Color;
use crate::skin::{material, material_srgb};

#[test]
fn the_shipped_theme_parses_passes_its_checks_and_holds_its_numbers() {
    let t = Theme::from_ron_str(EMBEDDED).unwrap_or_else(|e| panic!("{e}"));
    // Every number that tunes the look, as a literal (a changed value fails here).
    let s = &t.materials.steel;
    assert_eq!(
        (s.base, s.light, s.dark),
        (
            Color(62, 66, 52, 255),
            Color(78, 64, 48, 255),
            Color(22, 24, 20, 255)
        )
    );
    assert_eq!(
        (s.noise, s.seed, s.size_texels, s.border_texels, s.border_px),
        (5, 1701, 64, 12, 10)
    );
    assert_eq!(
        (s.seam_texels, s.clip_texels, s.wear_pct, s.stitch_texels),
        (2, 8, 22, 0)
    );
    assert!(!s.lip && !s.folds);
    assert_eq!((s.bevel_texels, s.bevel_levels), (2, 24));
    let c = &t.materials.canvas;
    assert_eq!(
        (c.base, c.light, c.dark),
        (
            Color(58, 60, 50, 255),
            Color(96, 98, 84, 255),
            Color(22, 24, 20, 255)
        )
    );
    assert_eq!(
        (c.noise, c.seed, c.size_texels, c.border_texels, c.border_px),
        (4, 2203, 64, 12, 12)
    );
    assert_eq!(
        (c.seam_texels, c.clip_texels, c.wear_pct, c.stitch_texels),
        (2, 0, 0, 6)
    );
    let p = &t.materials.paper;
    assert_eq!(
        (p.base, p.light, p.dark),
        (
            Color(196, 186, 160, 255),
            Color(214, 206, 184, 255),
            Color(120, 110, 90, 255)
        )
    );
    assert_eq!(
        (
            p.noise,
            p.seed,
            p.size_texels,
            p.border_texels,
            p.border_px,
            p.seam_texels
        ),
        (5, 3307, 64, 12, 12, 1)
    );
    assert!(p.folds && !p.lip);
    assert_eq!((p.bevel_texels, p.bevel_levels), (0, 0));
    let r = &t.materials.recess;
    assert_eq!(
        (r.base, r.light, r.dark),
        (
            Color(22, 24, 20, 255),
            Color(96, 98, 84, 255),
            Color(10, 11, 9, 255)
        )
    );
    assert_eq!(
        (
            r.noise,
            r.seed,
            r.size_texels,
            r.border_texels,
            r.border_px,
            r.seam_texels
        ),
        (2, 4409, 32, 6, 4, 1)
    );
    assert!(r.lip && !r.folds);
    assert_eq!((r.bevel_texels, r.bevel_levels), (0, 0));
    assert_eq!(
        (
            t.materials.canvas.bevel_texels,
            t.materials.canvas.bevel_levels
        ),
        (0, 0)
    );
    let x = &t.text;
    assert_eq!(x.label, Color(232, 228, 214, 255));
    assert_eq!(x.label_idle_pct, 92);
    assert_eq!(x.body, Color(232, 228, 214, 255));
    assert_eq!(x.heading, Color(222, 206, 160, 255));
    assert_eq!(x.hint, Color(196, 192, 176, 255));
    assert_eq!(x.ink, Color(40, 38, 34, 255));
    assert_eq!(x.disabled, Color(150, 148, 136, 255));
    assert_eq!(x.dim, Color(182, 180, 166, 255));
    assert_eq!(x.warning, Color(220, 170, 70, 255));
    assert_eq!(t.accents.ochre, Color(198, 150, 62, 255));
    assert_eq!(t.accents.crimson, Color(150, 52, 44, 255));
    assert_eq!(
        t.accents.get(Accent::default()),
        t.accents.ochre,
        "neutral is ochre"
    );
    let ty = &t.type_;
    assert!(ty.label_upper);
    assert_eq!(
        (
            ty.label_tracking_pct,
            ty.heading_tracking_pct,
            ty.label_pad_px,
            ty.min_text_px
        ),
        (6, 8, 8, 12)
    );
    assert_eq!(
        (ty.title_face, ty.heading_face, ty.compact_label_face),
        (
            crate::text::Face::Display,
            crate::text::Face::Display,
            crate::text::Face::Display
        )
    );
    let st = &t.states;
    assert_eq!(st.idle_shade, Color(236, 236, 236, 255));
    assert_eq!(st.hover_shade, Color(255, 255, 255, 255));
    assert_eq!(st.pressed_shade, Color(205, 205, 205, 255));
    assert_eq!(st.disabled_shade, Color(175, 175, 175, 170));
    assert_eq!(
        (
            st.bar_px,
            st.pressed_bar_px,
            st.bracket_px,
            st.bracket_len_px
        ),
        (4, 6, 2, 8)
    );
    assert_eq!(st.bracket, Color(232, 228, 214, 255));
    assert_eq!((st.hatch_px, st.hatch_gap_px, st.hatch_strokes), (2, 6, 3));
    assert_eq!(st.hatch, Color(150, 148, 136, 200));
    assert_eq!(st.underline_px, 3);
    assert_eq!((t.contrast.label_x100, t.contrast.body_x100), (700, 450));
}

#[test]
fn the_contrast_function_gives_the_known_wcag_ratios() {
    let white = luminance_srgb(Color(255, 255, 255, 255));
    let black = luminance_srgb(Color(0, 0, 0, 255));
    assert_eq!(contrast_x100(white, black), 2100, "21:1");
    assert_eq!(contrast_x100(black, white), 2100, "order does not matter");
    assert_eq!(contrast_x100(white, white), 100);
    // #777777 on white is the well-known 4.48:1, just under the 4.5 of body text.
    assert_eq!(
        contrast_x100(white, luminance_srgb(Color(119, 119, 119, 255))),
        448
    );
    // #595959 on white is 7.0:1.
    assert_eq!(
        contrast_x100(white, luminance_srgb(Color(89, 89, 89, 255))),
        700
    );
    // Linear texels: a white texel is luminance 1.
    assert!((luminance_linear([255, 255, 255]) - 1.0).abs() < 1e-6);
    assert_eq!(linear_to_srgb(srgb_to_linear(74)), 74);
}

#[test]
fn every_text_meets_its_contrast_on_its_material() {
    let t = Theme::embedded();
    let rules = t.contrast_rules();
    assert_eq!(rules.len(), 9);
    for rule in rules {
        let got = t.worst_contrast_x100(&rule);
        println!("{rule:?}: {}.{:02}:1", got / 100, got % 100);
        assert!(got >= u32::from(rule.min_x100), "{rule:?}: {got}");
    }
    // The labels on steel and titles on canvas: 7:1; the rule list names them.
    let label_on_steel = ContrastRule {
        text: TextRole::Label,
        material: MaterialKind::Steel,
        region: Region::Inner,
        min_x100: 700,
    };
    assert!(t.contrast_rules().contains(&label_on_steel));
}

/// Mutation of the contrast rule: a mid-grey label does not load.
#[test]
fn a_theme_with_a_mid_grey_label_is_refused() {
    let grey = EMBEDDED.replacen(
        "label: (232, 228, 214, 255)",
        "label: (128, 128, 128, 255)",
        1,
    );
    assert_ne!(grey, EMBEDDED);
    let err = Theme::from_ron_str(&grey).unwrap_err();
    assert!(err.contains("Label text on Steel"), "{err}");
    // A light steel plate under the shipped label fails as well.
    let light = EMBEDDED.replacen("base: (62, 66, 52, 255)", "base: (120, 124, 110, 255)", 1);
    assert!(
        Theme::from_ron_str(&light)
            .unwrap_err()
            .contains("on Steel")
    );
}

#[test]
fn bad_numbers_are_refused() {
    for (from, to, says) in [
        ("min_text_px: 12", "min_text_px: 8", "min_text_px"),
        ("pressed_bar_px: 6", "pressed_bar_px: 4", "pressed_bar_px"),
        ("hatch_strokes: 3", "hatch_strokes: 0", "hatch_strokes"),
        ("underline_px: 3", "underline_px: 0", "underline_px"),
        ("label_x100: 700", "label_x100: 600", "7:1"),
        ("clip_texels: 8", "clip_texels: 12", "inside the border"),
    ] {
        let text = EMBEDDED.replacen(from, to, 1);
        assert_ne!(text, EMBEDDED, "{from}");
        let err = Theme::from_ron_str(&text).unwrap_err();
        assert!(err.contains(says), "{from}: {err}");
    }
}

#[test]
fn a_material_is_the_same_bytes_for_the_same_seed_and_others_for_another() {
    let t = Theme::embedded();
    for kind in MaterialKind::ALL {
        let m = t.materials.get(kind);
        let a = material(m);
        assert_eq!(a.len(), (m.size_texels * m.size_texels * 4) as usize);
        assert_eq!(a, material(m), "{kind:?}: same seed, same bytes");
        let other = Material {
            seed: m.seed + 1,
            ..m.clone()
        };
        assert_ne!(a, material(&other), "{kind:?}: another seed, other bytes");
    }
}

/// Pins a hash of every material's sRGB bytes (integer arithmetic only, the same on every machine):
/// a changed recipe or number shows here.
#[test]
fn the_material_bytes_are_pinned() {
    let t = Theme::embedded();
    let fnv = |b: &[u8]| {
        b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| {
            (h ^ u64::from(x)).wrapping_mul(0x0100_0000_01b3)
        })
    };
    let got: Vec<u64> = MaterialKind::ALL
        .iter()
        .map(|&k| fnv(&material_srgb(t.materials.get(k))))
        .collect();
    println!("{got:#x?}");
    assert_eq!(got, MATERIAL_HASHES.to_vec());
}

const MATERIAL_HASHES: [u64; 4] = [
    0xce60_306d_c2a0_7263,
    0xda71_3cf1_fe60_10e1,
    0x0aa8_ec40_5364_9af3,
    0xcc5d_b333_8a83_0e9c,
];

#[test]
fn the_steel_plate_has_its_clipped_corner_seam_and_wear() {
    let t = Theme::embedded();
    let m = &t.materials.steel;
    let img = material(m);
    let s = m.size_texels;
    let at = |x: u32, y: u32| {
        let i = ((y * s + x) * 4) as usize;
        [img[i], img[i + 1], img[i + 2], img[i + 3]]
    };
    assert_eq!(at(s - 1, 0)[3], 0, "the top-right corner is clipped off");
    assert_eq!(at(0, 0)[3], 255, "the other corners are square");
    assert_eq!(at(0, s - 1)[3], 255);
    let lin = |c: u8| (srgb_to_linear(c) * 255.0).round() as u8;
    assert_eq!(&at(0, s / 2)[..3], &[lin(22), lin(24), lin(20)], "the seam");
    // Some wear in the edge band, none in the face.
    let light = [lin(78), lin(64), lin(48)];
    let worn = |x0: u32, x1: u32, y0: u32, y1: u32| {
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = at(x, y);
                // Wear is the light colour shifted by the mottling.
                (0..3).all(|i| (i32::from(p[i]) - i32::from(light[i])).abs() <= 3) && p[0] > p[1]
            })
            .count()
    };
    assert!(worn(2, s - 2, 2, 12) > 0, "wear along the top edge band");
    assert_eq!(worn(12, s - 12, 12, s - 12), 0, "no wear in the face");
}

#[test]
fn a_text_floor_below_12_px_is_refused() {
    let shipped = "min_text_px: 12,";
    assert!(EMBEDDED.contains(shipped));
    for (px, ok) in [
        (11, false),
        (10, false),
        (12, true),
        (24, true),
        (25, false),
    ] {
        let text = EMBEDDED.replace(shipped, &format!("min_text_px: {px},"));
        assert_eq!(Theme::from_ron_str(&text).is_ok(), ok, "{px}");
    }
}
