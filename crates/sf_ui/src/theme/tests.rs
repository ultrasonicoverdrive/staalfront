use super::*;
use crate::color::Color;

#[test]
fn the_shipped_theme_parses_passes_its_checks_and_holds_its_numbers() {
    let t = Theme::from_ron_str(EMBEDDED).unwrap_or_else(|e| panic!("{e}"));
    // Every number that tunes the look, as a literal (a changed value fails here).
    // Of the plates: the paint from top to foot, the outer line, the bevel from top to foot.
    let grey = |r, g, b| Color(r, g, b, 255);
    let none = Color::TRANSPARENT;
    for (kind, paint, line, rim) in [
        (
            PlateKind::Panel,
            [grey(43, 48, 53), grey(25, 28, 30)],
            grey(9, 11, 13),
            [grey(131, 138, 144), grey(60, 65, 69)],
        ),
        (
            PlateKind::Row,
            [grey(46, 51, 56), grey(40, 45, 49)],
            grey(18, 21, 24),
            [none, none],
        ),
        (
            PlateKind::Button,
            [grey(60, 66, 71), grey(45, 50, 54)],
            grey(9, 11, 13),
            [grey(98, 105, 111), grey(66, 72, 77)],
        ),
        (
            PlateKind::Hover,
            [grey(68, 74, 79), grey(56, 62, 67)],
            grey(9, 11, 13),
            [grey(136, 144, 151), grey(92, 99, 105)],
        ),
        (
            PlateKind::Pressed,
            [grey(34, 38, 42), grey(42, 47, 51)],
            grey(9, 11, 13),
            [none, none],
        ),
        (
            PlateKind::Off,
            [grey(30, 34, 37), grey(30, 34, 37)],
            grey(52, 57, 61),
            [none, none],
        ),
        (
            PlateKind::Chosen,
            [grey(84, 65, 38), grey(54, 44, 30)],
            grey(222, 172, 92),
            [none, none],
        ),
        (
            PlateKind::Primary,
            [grey(206, 213, 218), grey(166, 175, 182)],
            grey(9, 11, 13),
            [grey(244, 248, 250), grey(190, 198, 204)],
        ),
        (
            PlateKind::PrimaryHover,
            [grey(230, 235, 239), grey(194, 203, 210)],
            grey(9, 11, 13),
            [grey(255, 255, 255), grey(214, 221, 226)],
        ),
        (
            PlateKind::PrimaryPressed,
            [grey(150, 159, 166), grey(170, 179, 186)],
            grey(9, 11, 13),
            [none, none],
        ),
    ] {
        let l = t.plates.get(kind);
        assert_eq!([l.paint[0].1, l.paint[3].1], paint, "{kind:?}");
        assert_eq!((l.line_px, l.line), (1, line), "{kind:?}");
        assert_eq!([l.rim.top, l.rim.foot], rim, "{kind:?}");
        assert_eq!((l.cut_px, l.side_px), (0, 0), "{kind:?}: no side line");
    }
    assert_eq!(PlateKind::ALL.len(), 10);
    let p = &t.plates.panel;
    assert_eq!((p.radius_px, p.rim.width_px, p.inset_px), (6, 3, 5));
    assert_eq!((p.shadow_blur_px, p.grain_pct), (13, 100));
    assert_eq!(
        (t.plates.button.radius_px, t.plates.button.grain_pct),
        (3, 60)
    );
    assert_eq!(t.row_out_px, (6, 2));
    let x = &t.text;
    assert_eq!(x.label, Color(228, 233, 236, 255));
    assert_eq!(x.label_idle_pct, 92);
    assert_eq!(x.body, Color(214, 220, 224, 255));
    assert_eq!(x.heading, Color(178, 190, 200, 255));
    assert_eq!(x.hint, Color(176, 184, 190, 255));
    assert_eq!(x.ink, Color(20, 24, 27, 255));
    assert_eq!(x.disabled, Color(128, 135, 140, 255));
    assert_eq!(x.chosen, Color(246, 206, 132, 255));
    assert_eq!(x.warning, Color(236, 180, 84, 255));
    assert_eq!(t.accents.ochre, Color(222, 172, 92, 255));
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
    assert_eq!(ty.heading_text_pct, 125);
    assert_eq!(
        (ty.title_face, ty.heading_face, ty.compact_label_face),
        (
            crate::text::Face::Display,
            crate::text::Face::Display,
            crate::text::Face::Display
        )
    );
    let st = &t.states;
    assert_eq!(st.bar, Color(186, 197, 206, 255));
    assert_eq!(
        (
            st.bar_px,
            st.pressed_bar_px,
            st.bracket_px,
            st.bracket_len_px
        ),
        (4, 6, 2, 8)
    );
    assert_eq!(st.bracket, Color(246, 206, 132, 255));
    assert_eq!((st.hatch_px, st.hatch_gap_px, st.hatch_strokes), (2, 6, 3));
    assert_eq!(st.hatch, Color(124, 132, 138, 200));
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
    assert_eq!(linear_to_srgb(srgb_to_linear(74)), 74);
}

#[test]
fn every_text_meets_its_contrast_on_its_plate() {
    let t = Theme::embedded();
    let rules = t.contrast_rules();
    assert_eq!(rules.len(), 14);
    for rule in &rules {
        let got = t.worst_contrast_x100(rule);
        println!("{rule:?}: {}.{:02}:1", got / 100, got % 100);
        assert!(got >= u32::from(rule.min_x100), "{rule:?}: {got}");
    }
    // Every plate but the disabled one carries a text that is checked.
    for &kind in PlateKind::ALL {
        let checked = rules.iter().any(|r| r.plate == kind);
        assert_eq!(checked, kind != PlateKind::Off, "{kind:?}");
    }
    let label = ContrastRule {
        text: TextRole::Label,
        plate: PlateKind::Button,
        min_x100: 700,
    };
    assert!(rules.contains(&label));
    // The label at 92 % over the lightest paint of a button, worked out by hand.
    assert!((760..=790).contains(&t.worst_contrast_x100(&label)));
}

/// Mutation of the contrast rule: a mid-grey label does not load, and neither does a light plate under the
/// shipped label or a dark one under the ink of the primary button.
#[test]
fn a_theme_that_is_hard_to_read_is_refused() {
    for (from, to, says) in [
        (
            "label: (228, 233, 236, 255)",
            "label: (128, 128, 128, 255)",
            "Label text on Button",
        ),
        ("(60, 66, 71, 255)", "(120, 126, 132, 255)", "on Button"),
        (
            "(1000, (166, 175, 182, 255))",
            "(1000, (96, 105, 112, 255))",
            "Ink text on Primary",
        ),
    ] {
        let text = EMBEDDED.replace(from, to);
        assert_ne!(text, EMBEDDED, "{from}");
        let err = Theme::from_ron_str(&text).unwrap_err();
        assert!(err.contains(says), "{from}: {err}");
    }
}

/// Gold marks what is chosen and nothing else: every other plate is a cool grey.
#[test]
fn only_the_chosen_plate_is_warm() {
    let t = Theme::embedded();
    for &kind in PlateKind::ALL {
        let look = t.plates.get(kind);
        let warm = |c: Color| c.3 > 0 && c.0 > c.2;
        let mut colours = vec![look.line, look.rim.top, look.rim.foot];
        colours.extend(look.paint.iter().map(|p| p.1));
        let any = colours.into_iter().any(warm);
        assert_eq!(any, kind == PlateKind::Chosen, "{kind:?}");
    }
}

/// The primary button stands out from a plain one: 4.5:1 at least between the two plates.
#[test]
fn the_primary_button_stands_out_from_a_plain_one() {
    let t = Theme::embedded();
    let least = |k: PlateKind| t.plates.get(k).paint.map(|p| luminance_srgb(p.1));
    let dark = least(PlateKind::Button).into_iter().fold(0.0, f32::max);
    let light = least(PlateKind::Primary).into_iter().fold(1.0, f32::min);
    assert!(contrast_x100(light, dark) >= 450, "{light} on {dark}");
}

#[test]
fn bad_numbers_are_refused() {
    for (from, to, says) in [
        ("min_text_px: 12", "min_text_px: 8", "min_text_px"),
        ("pressed_bar_px: 6", "pressed_bar_px: 4", "pressed_bar_px"),
        ("hatch_strokes: 3", "hatch_strokes: 0", "hatch_strokes"),
        ("underline_px: 3", "underline_px: 0", "underline_px"),
        ("label_x100: 700", "label_x100: 600", "7:1"),
        (
            "grain_pct: 60",
            "grain_pct: 60, light_px: 4, light: (255, 255, 255, 40)",
            "no light",
        ),
        ("(30, 34, 37, 255)", "(30, 34, 37, 90)", "opaque"),
        ("radius_px: 6", "radius_px: 6, side_px: 9", "side_px"),
    ] {
        let text = EMBEDDED.replacen(from, to, 1);
        assert_ne!(text, EMBEDDED, "{from}");
        let err = Theme::from_ron_str(&text).unwrap_err();
        assert!(err.contains(says), "{from}: {err}");
    }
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
