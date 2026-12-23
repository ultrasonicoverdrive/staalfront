use super::*;

/// Every number of the shipped `hud.ron`, by literal (WP11.17i).
#[test]
fn the_shipped_look_is_pinned() {
    let l = HudLook::embedded();
    assert_eq!(l.fit_min_px, (780, 440));
    assert_eq!(l.compact_below_px, 900);
    assert_eq!((l.margin_px, l.gutter_px), (8, 8));
    assert_eq!(l.frame_ratio, (16, 9));
    assert_eq!((l.open_middle_min_px, l.slot_min_px), (300, 160));
    assert_eq!(l.coverage_permille, (140, 165));
    assert_eq!(
        (l.accent_edge_px, l.title_px, l.picture_settle_frames),
        (2, 14, 10)
    );
    assert_eq!(l.words.map, "Map");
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
    assert_eq!(
        (
            f.minimap.width_px,
            f.minimap.strip_px,
            f.minimap.map_px,
            f.minimap.toggle_px
        ),
        (248, 24, 232, (60, 20))
    );
    assert_eq!((f.slot.width_px, f.slot.height_px), (520, 160));
    let d = f.deck;
    assert_eq!(
        (d.pad_px, d.rail_plate_px, d.rail_gap_px, d.rail_to_grid_px),
        (6, (72, 52), 8, 8)
    );
    assert_eq!(
        (d.tab_height_px, d.tab_gap_px, d.tab_row_gap_px),
        (28, 4, 4)
    );
    assert_eq!(
        (d.tile_px, d.tile_gap_px, d.well_height_px, d.bar_height_px),
        ((60, 66), 4, 44, 5)
    );
    assert_eq!(d.bottom_extra_px, 4);
    assert_eq!((d.width_px(), d.height_px()), (600, 184));
    assert_eq!(d.rail_height_px(), 172);
    assert_eq!(
        (
            f.resources.width_px,
            f.resources.height_px,
            f.resources.pad_px,
            f.resources.power_width_px
        ),
        (288, 36, 8, 128)
    );
    assert_eq!((f.mission.width_px, f.mission.line_px), (260, 20));
    assert_eq!((f.notice.width_px, f.notice.line_px), (480, 26));

    let c = l.compact;
    assert_eq!(
        (
            c.minimap.width_px,
            c.minimap.strip_px,
            c.minimap.map_px,
            c.minimap.toggle_px
        ),
        (216, 24, 200, (60, 20))
    );
    assert_eq!((c.slot.width_px, c.slot.height_px), (440, 164));
    let d = c.deck;
    assert_eq!(
        (d.pad_px, d.rail_plate_px, d.rail_gap_px, d.rail_to_grid_px),
        (5, (70, 46), 6, 8)
    );
    assert_eq!(
        (d.tab_height_px, d.tab_gap_px, d.tab_row_gap_px),
        (22, 4, 4)
    );
    assert_eq!(
        (d.tile_px, d.tile_gap_px, d.well_height_px, d.bar_height_px),
        ((52, 58), 4, 38, 5)
    );
    assert_eq!(d.bottom_extra_px, 4);
    assert_eq!((d.width_px(), d.height_px()), (532, 160));
    assert_eq!(d.rail_height_px(), 150);
    assert_eq!(
        (
            c.resources.width_px,
            c.resources.height_px,
            c.resources.pad_px,
            c.resources.power_width_px
        ),
        (264, 32, 8, 116)
    );
    assert_eq!((c.mission.width_px, c.mission.line_px), (240, 18));
    assert_eq!((c.notice.width_px, c.notice.line_px), (480, 24));
}

/// The metric set switches at the logical height of `compact_below_px`, and only there.
#[test]
fn the_metrics_switch_below_900_logical_pixels() {
    let l = HudLook::embedded();
    assert_eq!(l.metrics(899.0).deck.tile_px, (52, 58));
    assert_eq!(l.metrics(900.0).deck.tile_px, (60, 66));
    assert_eq!(l.metrics(1440.0).deck.tile_px, (60, 66));
    assert_eq!(l.metrics(440.0).deck.tile_px, (52, 58));
}

fn broken(from: &str, to: &str) -> String {
    let text = EMBEDDED_HUD_LOOK;
    assert!(text.contains(from), "{from}");
    HudLook::parse(&text.replacen(from, to, 1)).unwrap_err()
}

#[test]
fn an_unknown_field_is_refused() {
    let text = EMBEDDED_HUD_LOOK.replacen("margin_px: 8,", "margin_px: 8, colour: 1,", 1);
    assert!(HudLook::parse(&text).is_err());
}

#[test]
fn a_look_that_cannot_hold_its_parts_is_refused() {
    assert!(broken("tile_px: (60, 66)", "tile_px: (0, 68)").contains("tile_px"));
    // A tile too low for its well, its bar and a line of text.
    assert!(broken("tile_px: (60, 66)", "tile_px: (60, 55)").contains("no room"));
    assert!(broken("fit_min_px: (780, 440)", "fit_min_px: (0, 440)").contains("fit_min_px"));
    assert!(
        broken(
            "coverage_permille: (140, 165)",
            "coverage_permille: (1400, 165)"
        )
        .contains("1000")
    );
    assert!(broken("accent_edge_px: 2", "accent_edge_px: 9").contains("accent_edge_px"));
    assert!(broken("power_width_px: 128", "power_width_px: 400").contains("power bar"));
    assert!(broken("toggle_px: (60, 20)", "toggle_px: (60, 40)").contains("toggle"));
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
