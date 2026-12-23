use super::*;

/// Every number of the shipped `hud.ron`, by literal (WP11.17i).
#[test]
fn the_shipped_look_is_pinned() {
    let l = HudLook::embedded();
    assert_eq!(l.fit_min_px, (780, 440));
    assert_eq!(l.compact_below_px, 900);
    assert_eq!((l.height_base_px, l.gutter_px), (1080, 8));
    assert_eq!(l.frame_ratio, (16, 9));
    assert_eq!((l.open_middle_min_px, l.slot_min_px), (300, 260));
    assert_eq!(l.coverage_permille, (155, 140));
    assert_eq!(
        (
            l.words.dots.as_str(),
            l.words.selected.as_str(),
            l.words.inspecting.as_str()
        ),
        ("Dots", "selected", "inspecting")
    );
    let w = &l.words;
    assert_eq!(
        [
            w.first_of.as_str(),
            w.enemy.as_str(),
            w.neutral.as_str(),
            w.idle.as_str(),
            w.moving.as_str(),
            w.attacking.as_str(),
            w.holding.as_str(),
            w.guarding.as_str(),
            w.cargo.as_str()
        ],
        [
            "first of {n} selected",
            "enemy",
            "neutral",
            "idle",
            "moving",
            "attacking",
            "holding",
            "guarding",
            "cargo {held} / {capacity}"
        ]
    );
    assert_eq!(
        w.factory.all().map(String::as_str),
        [
            "idle",
            "building",
            "waiting for credits",
            "waiting: credits",
            "exit blocked, holding the queue",
            "waiting: exit blocked",
            "needs a {name} first",
            "needs {name}",
            "stopped",
            "not working",
            "rally point set"
        ]
    );
    assert_eq!(
        w.structure.all().map(String::as_str),
        [
            "under construction {percent}%",
            "under construction {percent}%, waiting for credits",
            "being repaired",
            "repair waits for credits",
            "being sold",
            "low power"
        ]
    );

    let f = l.full;
    assert_eq!((f.margin_px, f.height_px), (12, 220));
    assert_eq!(
        f.minimap,
        MinimapBlock {
            map_px: 208,
            toggle_px: (26, 26),
            toggle_at_px: 4,
            toggle_text_px: 12,
        }
    );
    assert_eq!((f.slot.width_px, f.slot.over_map_px), (542, 400));
    assert_eq!(
        f.panel,
        Panel {
            pad_px: 10,
            portrait_px: (170, 200),
            portrait_min_px: 96,
            portrait_gap_px: 14,
            unit_px: (340, 400),
            name_at_px: 10,
            name_px: 24,
            bar_at_px: 41,
            bar_px: 10,
            segment_hp: 100,
            segments_max: 20,
            row_at_px: 57,
            row_px: 20,
            text_px: 16,
            queue_gap_px: 6,
            front_px: (96, 76),
            next_px: (56, 49),
            next_gap_px: 4,
            card_px: (96, 152),
            card_at_px: 56,
            card_gap_px: 6,
        }
    );
    assert_eq!(
        f.deck,
        Deck {
            pad_px: 10,
            rail_plate_px: (44, 62),
            rail_gap_px: 7,
            rail_to_grid_px: 8,
            tab_height_px: 30,
            tab_row_gap_px: 7,
            tile_px: (112, 79),
            tile_gap_px: (6, 5),
            foot_px: 42,
            bar_height_px: 3,
            text_inset_px: 6,
            tile_names: true,
            tab_px: 15,
            rail_px: 14,
            name_px: 13,
            price_px: 15,
            count_px: 16,
            percent_px: 23,
            percent_at_px: 20,
            why_px: 13,
        }
    );
    assert_eq!((f.deck.width_px(), f.deck.height_px()), (656, 220));
    assert_eq!(f.deck.rail_height_px(), 200);
    assert_eq!(
        f.top,
        Top {
            row_px: 44,
            fade_px: 84,
            side_px: 20,
            resources_px: 440,
            credits_px: 24,
            text_px: 18,
            label_px: 15,
            gap_px: 18,
            power_px: (130, 10),
            power_label_px: 39,
            power_figures_px: 106,
            power_segments: 10,
        }
    );
    let of = |c: Cluster| (c.width_px, c.line_px, c.text_px);
    assert_eq!(
        (of(f.mission), of(f.notice)),
        ((480, 24, 18), (480, 26, 18))
    );

    let c = l.compact;
    assert_eq!((c.margin_px, c.height_px), (8, 164));
    assert_eq!(
        c.minimap,
        MinimapBlock {
            map_px: 154,
            toggle_px: (24, 24),
            toggle_at_px: 3,
            toggle_text_px: 12,
        }
    );
    assert_eq!((c.slot.width_px, c.slot.over_map_px), (400, 280));
    assert_eq!(
        c.panel,
        Panel {
            pad_px: 7,
            portrait_px: (120, 150),
            portrait_min_px: 72,
            portrait_gap_px: 10,
            unit_px: (280, 340),
            name_at_px: 6,
            name_px: 19,
            bar_at_px: 31,
            bar_px: 8,
            segment_hp: 100,
            segments_max: 20,
            row_at_px: 43,
            row_px: 17,
            text_px: 14,
            queue_gap_px: 3,
            front_px: (72, 57),
            next_px: (44, 38),
            next_gap_px: 4,
            card_px: (72, 108),
            card_at_px: 44,
            card_gap_px: 4,
        }
    );
    assert_eq!(
        c.deck,
        Deck {
            pad_px: 7,
            rail_plate_px: (38, 46),
            rail_gap_px: 6,
            rail_to_grid_px: 10,
            tab_height_px: 24,
            tab_row_gap_px: 6,
            tile_px: (84, 58),
            tile_gap_px: (4, 4),
            foot_px: 30,
            bar_height_px: 3,
            text_inset_px: 5,
            tile_names: false,
            tab_px: 14,
            rail_px: 13,
            name_px: 13,
            price_px: 14,
            count_px: 14,
            percent_px: 18,
            percent_at_px: 17,
            why_px: 12,
        }
    );
    assert_eq!((c.deck.width_px(), c.deck.height_px()), (498, 164));
    assert_eq!(c.deck.rail_height_px(), 150);
    assert_eq!(
        c.top,
        Top {
            row_px: 34,
            fade_px: 64,
            side_px: 16,
            resources_px: 360,
            credits_px: 20,
            text_px: 16,
            label_px: 13,
            gap_px: 12,
            power_px: (94, 8),
            power_label_px: 34,
            power_figures_px: 94,
            power_segments: 10,
        }
    );
    let of = |c: Cluster| (c.width_px, c.line_px, c.text_px);
    assert_eq!(
        (of(c.mission), of(c.notice)),
        ((300, 20, 16), (480, 24, 16))
    );
}

/// The metric set switches at the logical height of `compact_below_px`, and only there.
#[test]
fn the_metrics_switch_below_900_logical_pixels() {
    let l = HudLook::embedded();
    assert_eq!(l.metrics(899.0).deck.tile_px, (84, 58));
    assert_eq!(l.metrics(900.0).deck.tile_px, (112, 79));
    assert_eq!(l.metrics(1440.0).deck.tile_px, (112, 79));
    assert_eq!(l.metrics(440.0).deck.tile_px, (84, 58));
}

fn broken(from: &str, to: &str) -> String {
    let text = EMBEDDED_HUD_LOOK;
    assert!(text.contains(from), "{from}");
    HudLook::parse(&text.replacen(from, to, 1)).unwrap_err()
}

#[test]
fn an_unknown_field_is_refused() {
    let text = EMBEDDED_HUD_LOOK.replacen("margin_px: 12,", "margin_px: 12, colour: 1,", 1);
    assert_ne!(text, EMBEDDED_HUD_LOOK);
    assert!(HudLook::parse(&text).is_err());
}

#[test]
fn a_look_that_cannot_hold_its_parts_is_refused() {
    assert!(broken("tile_px: (112, 79)", "tile_px: (0, 79)").contains("tile_px"));
    assert!(broken("fit_min_px: (780, 440)", "fit_min_px: (0, 440)").contains("fit_min_px"));
    let (from, to) = (
        "coverage_permille: (155, 140)",
        "coverage_permille: (1400, 140)",
    );
    assert!(broken(from, to).contains("1000"));
    assert!(broken("height_base_px: 1080", "height_base_px: 0").contains("height_base_px"));
    // The parts of the deck fill the block's height to the pixel: every block has one height.
    let error = broken("tile_px: (112, 79)", "tile_px: (112, 78)");
    assert!(error.contains("218 px high, the block is 220"), "{error}");
    assert!(broken("rail_gap_px: 7", "rail_gap_px: 8").contains("rail is taller"));
    assert!(broken("foot_px: 42", "foot_px: 17").contains("no room for a bar"));
    assert!(broken("power_px: (130, 10)", "power_px: (410, 10)").contains("power bar"));
    assert!(broken("toggle_px: (26, 26)", "toggle_px: (202, 26)").contains("toggle"));
    assert!(broken("map_px: 208", "map_px: 221").contains("larger than the block"));
    assert!(broken("portrait_px: (170, 200)", "portrait_px: (170, 201)").contains("portrait"));
    assert!(broken("unit_px: (340, 400)", "unit_px: (340, 543)").contains("unit_px"));
    assert!(broken("card_at_px: 56", "card_at_px: 69").contains("card_px"));
    assert!(broken("front_px: (96, 76)", "front_px: (96, 102)").contains("a queue and its rows"));
    assert!(broken("fade_px: 84", "fade_px: 43").contains("fade ends"));
}

/// No text of the HUD is under 12 px at scale 1.
#[test]
fn a_text_under_12_px_is_refused() {
    for (from, field) in [
        ("why_px: 13", "why_px"),
        ("name_px: 13", "name_px"),
        ("label_px: 15", "label_px"),
        ("tab_px: 15", "tab_px"),
    ] {
        let error = broken(from, &format!("{field}: 11"));
        assert!(error.contains(field) && error.contains("12 px"), "{error}");
    }
}

/// The scale by itself: the window's height over 1080, never under 1; a larger scale factor of the
/// window stands and is not multiplied by it.
#[test]
fn the_scale_by_itself_follows_the_window_height() {
    let l = HudLook::embedded();
    for (height, dpi, want) in [
        (720, 1.0, 1.0),
        (1080, 1.0, 1.0),
        (1440, 1.0, 4.0 / 3.0),
        (2160, 1.0, 2.0),
        (2160, 1.5, 2.0),
        (2160, 2.5, 2.5),
        (1080, 1.5, 1.5),
        (720, 1.25, 1.25),
    ] {
        let got = l.scale_of_height(height, dpi);
        assert!((got - want).abs() < 1e-9, "{height} at {dpi}: {got}");
    }
}

/// A word that is filled in while the game runs must hold its place: without it the number or the name
/// would go without a word.
#[test]
fn a_word_without_the_place_for_its_number_or_name_is_refused() {
    for (from, to, says) in [
        (
            "first of {n} selected",
            "first selected",
            "first_of must hold {n}",
        ),
        (
            "cargo {held} / {capacity}",
            "cargo {capacity}",
            "cargo must hold {held}",
        ),
        (
            "cargo {held} / {capacity}",
            "cargo {held}",
            "cargo must hold {capacity}",
        ),
        (
            "needs a {name} first",
            "needs something",
            "factory.needs must hold {name}",
        ),
        (
            "needs {name}",
            "needs more",
            "factory.needs_short must hold {name}",
        ),
        (
            "\"under construction {percent}%\"",
            "\"under construction\"",
            "structure.constructing must hold {percent}",
        ),
        (
            "\"under construction {percent}%, waiting for credits\"",
            "\"waiting for credits\"",
            "structure.constructing_waits must hold {percent}",
        ),
    ] {
        let error = broken(from, to);
        assert!(error.ends_with(says), "{from}: {error}");
    }
}
