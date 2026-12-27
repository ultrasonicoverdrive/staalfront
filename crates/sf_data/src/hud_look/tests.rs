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
    assert_eq!(l.coverage_permille, (175, 175));
    assert_eq!((l.alert_ms, l.power_tight_permille), (5000, 900));
    assert_eq!(
        (
            l.words.marks_hide.as_str(),
            l.words.marks_show.as_str(),
            l.words.selected.as_str(),
            l.words.inspecting.as_str()
        ),
        (
            "Hide units and structures",
            "Show units and structures",
            "selected",
            "inspecting"
        )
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
        w.alerts.all().map(String::as_str),
        [
            "Base under attack",
            "Harvester under attack",
            "Structure lost",
            "Low power",
            "Not enough credits",
            "Ore storage full"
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
    let c = w.commands.all().map(|(_, word, _)| {
        let CommandWord {
            name,
            key,
            hint,
            off,
        } = word;
        [name, key, hint, off].map(String::as_str)
    });
    let weapon = "Nothing selected has a weapon";
    let spot = "Nothing selected can fire at a spot";
    assert_eq!(
        c,
        [
            [
                "Attack",
                "Hold {key} and right click",
                "Attack: click an enemy or the ground (Esc to leave)",
                weapon
            ],
            ["Stop", "Key: {key}", "", ""],
            ["Hold", "Key: {key}", "", ""],
            [
                "Guard",
                "Right click on one of yours",
                "Guard: click one of yours (Esc to leave)",
                ""
            ],
            ["Scatter", "Key: {key}", "", ""],
            [
                "Fire at",
                "Hold {key} and right click",
                "Fire at: click a spot, prop or enemy (Esc to leave)",
                spot
            ],
            [
                "Rally",
                "Key: {key}, with the pointer on the ground",
                "Rally: click where new units go (Esc to leave)",
                "The factory is not working"
            ],
            ["Add", "Key: {key}", "", "Nothing to add now"],
            ["Next kind", "Key: {key}", "", "There is no other kind"],
            ["Cancel", "Key: {key}", "", "The queue is empty"],
        ]
    );
    assert_eq!(w.commands.no_key, "none set");

    let f = l.full;
    assert_eq!((f.margin_px, f.height_px), (12, 220));
    assert_eq!(
        f.minimap,
        MinimapBlock {
            pad_px: 9,
            map_px: 202,
            toggle_px: (26, 26),
            toggle_at_px: 4,
            toggle_sign_px: 18,
            gauge_gap_px: 7,
            gauge_px: 37,
            bolt_px: 18,
            segments: 20,
            side_px: 7,
            text_px: 14,
        }
    );
    assert_eq!(
        f.groups,
        Groups {
            size_px: (244, 32),
            side_px: 8,
            pad_px: (8, 5),
            gap_px: 2,
            text_px: 12,
            sign_px: 12,
            mark_px: 5,
        }
    );
    assert_eq!(
        f.credits,
        Credits {
            size_px: (212, 40),
            side_px: 14,
            pad_px: (7, 5),
            figure_px: 26,
            places: 6,
            sign_px: 19,
            inset_px: 9,
        }
    );
    assert_eq!(
        f.centre,
        Centre {
            size_px: (286, 40),
            text_px: 19,
            sign_px: 17,
            gap_px: 7,
            sep_px: 14,
        }
    );
    assert_eq!(
        f.slot,
        Slot {
            width_px: 520,
            over_map_px: 400,
        }
    );
    assert_eq!(
        f.panel,
        Panel {
            pad_px: 9,
            side_px: 5,
            portrait_px: (150, 202),
            portrait_min_px: 96,
            portrait_gap_px: 11,
            unit_px: (340, 400),
            name_at_px: 12,
            name_px: 24,
            name_min_px: 19,
            bar_at_px: 43,
            bar_px: 10,
            segment_hp: 100,
            segments_max: 20,
            row_at_px: 59,
            row_px: 20,
            text_px: 16,
            queue_gap_px: 6,
            front_px: (96, 72),
            next_px: (56, 49),
            next_gap_px: 4,
            card_px: (96, 150),
            card_min_px: 62,
            card_at_px: 56,
            card_gap_px: 5,
            pip_px: 8,
            pips_max: 8,
            commands: Commands {
                unit_px: (64, 48),
                group_px: (48, 72),
                factory_px: (80, 48),
                min_width_px: 44,
                gap_px: 5,
                beside_px: 9,
                sign_px: 22,
                sign_gap_px: 2,
                label_px: 13,
                key_px: 12,
                inset_px: 4,
            },
        }
    );
    assert_eq!(
        f.deck,
        Deck {
            pad_px: 9,
            rail_plate_px: (44, 62),
            rail_gap_px: 6,
            rail_to_grid_px: 8,
            tab_height_px: 29,
            tab_gap_px: 4,
            tab_row_gap_px: 6,
            tile_px: (110, 81),
            tile_gap_px: (6, 5),
            strip_px: 18,
            scroll_lane_px: 12,
            bar_height_px: 3,
            text_inset_px: 6,
            tab_px: 15,
            rail_px: 14,
            tab_sign_px: 17,
            rail_sign_px: 24,
            sign_gap_px: 4,
            name_px: 13,
            price_px: 15,
            count_px: 14,
            percent_px: 18,
            why_px: 13,
        }
    );
    assert_eq!((f.deck.width_px(), f.deck.height_px()), (656, 220));
    assert_eq!(
        f.mission,
        Cluster {
            width_px: 480,
            line_px: 30,
            text_px: 17,
            gap_px: 6,
            pad_px: 11,
        }
    );
    assert_eq!(
        f.notice,
        Cluster {
            width_px: 480,
            line_px: 30,
            text_px: 17,
            gap_px: 8,
            pad_px: 11,
        }
    );

    let c = l.compact;
    assert_eq!((c.margin_px, c.height_px), (8, 164));
    assert_eq!(
        c.minimap,
        MinimapBlock {
            pad_px: 7,
            map_px: 150,
            toggle_px: (24, 24),
            toggle_at_px: 3,
            toggle_sign_px: 16,
            gauge_gap_px: 4,
            gauge_px: 26,
            bolt_px: 14,
            segments: 14,
            side_px: 5,
            text_px: 12,
        }
    );
    assert_eq!(
        c.groups,
        Groups {
            size_px: (180, 24),
            side_px: 6,
            pad_px: (8, 5),
            gap_px: 2,
            text_px: 12,
            sign_px: 0,
            mark_px: 5,
        }
    );
    assert_eq!(
        c.credits,
        Credits {
            size_px: (160, 29),
            side_px: 14,
            pad_px: (7, 5),
            figure_px: 18,
            places: 6,
            sign_px: 14,
            inset_px: 9,
        }
    );
    assert_eq!(
        c.centre,
        Centre {
            size_px: (216, 32),
            text_px: 15,
            sign_px: 13,
            gap_px: 7,
            sep_px: 10,
        }
    );
    assert_eq!(
        c.slot,
        Slot {
            width_px: 350,
            over_map_px: 280,
        }
    );
    assert_eq!(
        c.panel,
        Panel {
            pad_px: 7,
            side_px: 4,
            portrait_px: (110, 150),
            portrait_min_px: 72,
            portrait_gap_px: 9,
            unit_px: (280, 340),
            name_at_px: 7,
            name_px: 19,
            name_min_px: 15,
            bar_at_px: 31,
            bar_px: 8,
            segment_hp: 100,
            segments_max: 20,
            row_at_px: 43,
            row_px: 17,
            text_px: 14,
            queue_gap_px: 3,
            front_px: (62, 48),
            next_px: (38, 34),
            next_gap_px: 4,
            card_px: (72, 110),
            card_min_px: 48,
            card_at_px: 44,
            card_gap_px: 4,
            pip_px: 6,
            pips_max: 8,
            commands: Commands {
                unit_px: (54, 38),
                group_px: (46, 53),
                factory_px: (54, 38),
                min_width_px: 40,
                gap_px: 4,
                beside_px: 6,
                sign_px: 18,
                sign_gap_px: 1,
                label_px: 12,
                key_px: 12,
                inset_px: 3,
            },
        }
    );
    assert_eq!(
        c.deck,
        Deck {
            pad_px: 7,
            rail_plate_px: (38, 46),
            rail_gap_px: 5,
            rail_to_grid_px: 8,
            tab_height_px: 22,
            tab_gap_px: 4,
            tab_row_gap_px: 4,
            tile_px: (83, 60),
            tile_gap_px: (4, 4),
            strip_px: 16,
            scroll_lane_px: 7,
            bar_height_px: 3,
            text_inset_px: 5,
            tab_px: 13,
            rail_px: 12,
            tab_sign_px: 14,
            rail_sign_px: 19,
            sign_gap_px: 3,
            name_px: 12,
            price_px: 13,
            count_px: 13,
            percent_px: 15,
            why_px: 12,
        }
    );
    assert_eq!((c.deck.width_px(), c.deck.height_px()), (498, 164));
    assert_eq!(
        c.mission,
        Cluster {
            width_px: 300,
            line_px: 26,
            text_px: 14,
            gap_px: 4,
            pad_px: 9,
        }
    );
    assert_eq!(
        c.notice,
        Cluster {
            width_px: 480,
            line_px: 26,
            text_px: 14,
            gap_px: 6,
            pad_px: 9,
        }
    );
}

/// The metric set switches at the logical height of `compact_below_px`, and only there.
#[test]
fn the_metrics_switch_below_900_logical_pixels() {
    let l = HudLook::embedded();
    assert_eq!(l.metrics(899.0).deck.tile_px, (83, 60));
    assert_eq!(l.metrics(900.0).deck.tile_px, (110, 81));
    assert_eq!(l.metrics(1440.0).deck.tile_px, (110, 81));
    assert_eq!(l.metrics(440.0).deck.tile_px, (83, 60));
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
    assert!(broken("tile_px: (110, 81)", "tile_px: (0, 81)").contains("tile_px"));
    assert!(broken("fit_min_px: (780, 440)", "fit_min_px: (0, 440)").contains("fit_min_px"));
    let (from, to) = (
        "coverage_permille: (175, 175)",
        "coverage_permille: (1400, 175)",
    );
    assert!(broken(from, to).contains("1000"));
    assert!(broken("height_base_px: 1080", "height_base_px: 0").contains("height_base_px"));
    // The parts of the deck fill the block's height to the pixel: every block has one height.
    let error = broken("tile_px: (110, 81)", "tile_px: (110, 80)");
    assert!(error.contains("218 px high, the block is 220"), "{error}");
    assert!(broken("rail_gap_px: 6", "rail_gap_px: 9").contains("rail is taller"));
    // The strip carries the name; over it stand the bar, the percent and the price.
    assert!(broken("strip_px: 18", "strip_px: 12").contains("no room for its price"));
    assert!(broken("percent_px: 18", "percent_px: 46").contains("no room for its price"));
    // The mounts hold their cells and figures, and the groups stand on the map block.
    assert!(broken("size_px: (244, 32)", "size_px: (139, 32)").contains("nine cells"));
    assert!(broken("size_px: (244, 32)", "size_px: (265, 32)").contains("nine cells"));
    assert!(broken("places: 6", "places: 8").contains("figures do not fit"));
    assert!(broken("size_px: (212, 40)", "size_px: (212, 25)").contains("figures do not fit"));
    assert!(broken("size_px: (286, 40)", "size_px: (0, 40)").contains("centre.size_px.0"));
    let tight = broken("power_tight_permille: 900", "power_tight_permille: 1001");
    assert!(tight.contains("power_tight_permille"));
    assert!(broken("alert_ms: 5000", "alert_ms: 0").contains("alert_ms"));
    let empty = broken("\"Low power\"", "\"\"");
    assert!(empty.contains("words must not be empty"), "{empty}");
    assert!(broken("toggle_px: (26, 26)", "toggle_px: (196, 26)").contains("toggle"));
    assert!(broken("map_px: 202", "map_px: 203").contains("larger than the block"));
    assert!(broken("portrait_px: (150, 202)", "portrait_px: (150, 203)").contains("portrait"));
    assert!(broken("unit_px: (340, 400)", "unit_px: (340, 521)").contains("unit_px"));
    assert!(broken("card_at_px: 56", "card_at_px: 71").contains("card_px"));
    assert!(broken("front_px: (96, 72)", "front_px: (96, 101)").contains("a queue and its rows"));
}

/// The command buttons fit under a queue, under two rows of words and beside the cards; their words say the
/// key, what a click must be and why one is off, each where it applies.
#[test]
fn command_buttons_that_do_not_fit_or_say_too_little_are_refused() {
    for (from, to) in [
        ("factory_px: (80, 48)", "factory_px: (80, 49)"),
        ("unit_px: (64, 48)", "unit_px: (64, 57)"),
        ("group_px: (48, 72)", "group_px: (48, 73)"),
    ] {
        assert!(broken(from, to).contains("buttons do not fit"), "{to}");
    }
    assert!(broken("min_width_px: 44", "min_width_px: 49").contains("narrowest"));
    assert!(broken("card_min_px: 62", "card_min_px: 97").contains("narrowest"));
    assert!(broken("card_min_px: 62", "card_min_px: 39").contains("more pips"));
    assert!(broken("sign_px: 22", "sign_px: 37").contains("wider than a button"));
    assert!(broken("rail_sign_px: 24", "rail_sign_px: 45").contains("does not fit its button"));
    assert!(broken("label_px: 13, key", "label_px: 11, key").contains("12 px"));
    let stop = "stop: (name: \"Stop\", key: \"Key: {key}\")";
    assert!(broken(stop, "stop: (name: \"Stop\", key: \"Key\")").contains("stop.key"));
    let off = "off: \"The queue is empty\"";
    assert!(broken(off, "off: \"\"").contains("commands.cancel"));
    let add = "off: \"Nothing to add now\"";
    assert!(broken(add, &format!("{add}, hint: \"x\"")).contains("commands.add"));
    assert!(broken("no_key: \"none set\"", "no_key: \"\"").contains("no_key"));
}

/// No text of the HUD is under 12 px at scale 1.
#[test]
fn a_text_under_12_px_is_refused() {
    for (from, field) in [
        ("why_px: 13", "why_px"),
        ("name_px: 13", "name_px"),
        ("percent_px: 18", "percent_px"),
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
