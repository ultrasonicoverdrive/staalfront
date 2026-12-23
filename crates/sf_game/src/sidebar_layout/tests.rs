use super::*;
use crate::hud_layout::{FrameMode, layout as hud};

fn screen(w: f32, h: f32) -> Rect {
    Rect::new(0.0, 0.0, w, h)
}

const BAND: f32 = 4.0;
const SIZES: [(f32, f32); 6] = [
    (1920.0, 1080.0),
    (1536.0, 864.0),
    (3440.0, 1440.0),
    (1280.0, 720.0),
    (800.0, 600.0),
    (2560.0, 1440.0),
];
const SCALES: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 2.0];

#[test]
fn the_deck_lies_bottom_right() {
    let l = layout(screen(1920.0, 1080.0), 1.0, BAND, true);
    assert_eq!(l.deck, Rect::new(1312.0, 888.0, 600.0, 184.0));
    let l = layout(screen(1280.0, 720.0), 1.0, BAND, true);
    assert_eq!(l.deck, Rect::new(740.0, 552.0, 532.0, 160.0));
    // Without a minimap the deck stands where it stood: the minimap is a block of its own.
    let l = layout(screen(1280.0, 720.0), 1.0, BAND, false);
    assert_eq!(l.deck, Rect::new(740.0, 552.0, 532.0, 160.0));
}

/// The numbers the e2e script clicks (`scripts/menus_e2e.py`): 1280 x 720, scale 1, compact.
#[test]
fn the_parts_stand_where_the_e2e_script_clicks() {
    let l = layout(screen(1280.0, 720.0), 1.0, BAND, true);
    assert_eq!(l.slot(0), Rect::new(823.0, 583.0, 52.0, 60.0));
    assert_eq!(l.slot(0).center(), (849.0, 613.0));
    assert_eq!(l.tabs[0], Rect::new(823.0, 557.0, 108.0, 22.0));
    assert_eq!(l.tabs[1].center(), (989.0, 568.0));
    assert_eq!(l.tools[0], Rect::new(745.0, 557.0, 70.0, 46.0));
    assert_eq!(l.tools[1], Rect::new(745.0, 609.0, 70.0, 46.0));
    assert_eq!(l.repeat, Rect::new(745.0, 661.0, 70.0, 46.0));
    assert_eq!(l.resources, Rect::new(1008.0, 8.0, 264.0, 32.0));
    assert_eq!((l.columns, l.rows_visible, l.visible_slots()), (8, 2, 16));
}

#[test]
fn the_parts_stand_in_the_deck_rail_left_tabs_over_the_grid() {
    for (w, h) in SIZES {
        for scale in SCALES {
            let l = layout(screen(w, h), scale, BAND, true);
            // Rail: three plates, one under the other, left of the tabs and the grid.
            assert!(l.tools[0].y < l.tools[1].y && l.tools[1].y < l.repeat.y);
            assert_eq!(l.tools[0].x, l.repeat.x);
            assert!(l.repeat.right() < l.tabs[0].x && l.repeat.right() < l.area.x);
            // Tabs over the grid, in Tab::ALL order, as wide as the grid at most.
            for i in 0..3 {
                assert!(l.tabs[i].right() <= l.tabs[i + 1].x);
            }
            assert!(l.tabs[3].right() <= l.area.right());
            assert!(l.tabs[0].bottom() < l.area.y);
            // Everything lies inside the deck.
            let parts = l.tabs.into_iter().chain(l.tools).chain([l.repeat, l.area]);
            for r in parts {
                assert!(
                    r.x >= l.deck.x && r.right() <= l.deck.right(),
                    "{w}x{h} {scale}: {r:?}"
                );
                assert!(r.y >= l.deck.y && r.bottom() <= l.deck.bottom());
            }
            // Money and power lie inside the resources plate, side by side.
            assert!(l.money.right() < l.power.x);
            for r in [l.money, l.power] {
                assert!(r.x >= l.resources.x && r.right() <= l.resources.right());
                assert!(r.y >= l.resources.y && r.bottom() <= l.resources.bottom());
            }
            // The last slot is inside the area.
            assert!(l.slot(15).bottom() <= l.area.bottom() + 0.5);
            assert!(l.slot(15).right() <= l.area.right() + 0.5);
        }
    }
}

#[test]
fn the_deck_and_the_plate_stay_out_of_the_edge_scroll_band() {
    let band = sf_engine::Bindings::builtin().edge_margin as f32;
    assert_eq!(band, 4.0, "the band of input.ron");
    for (w, h) in SIZES {
        for scale in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0] {
            let s = screen(w, h);
            let l = layout(s, scale, band, true);
            assert!(l.deck.right() <= s.right() - band, "{w}x{h} {scale}");
            assert!(l.deck.bottom() <= s.bottom() - band, "{w}x{h} {scale}");
            assert!(l.resources.right() <= s.right() - band);
            assert!(l.resources.y >= band);
            // A cursor in the band is not on the deck, and one on its last pixel is.
            assert_eq!(l.hit(s.right() - band, l.deck.y + 1.0, 0, 3), None);
            assert_eq!(l.hit(l.deck.x + 1.0, s.bottom() - band, 0, 3), None);
            assert!(
                l.hit(l.deck.right() - 1.0, l.deck.bottom() - 1.0, 0, 3)
                    .is_some()
            );
        }
    }
}

#[test]
fn the_deck_is_laid_out_in_physical_pixels_at_any_scale() {
    for scale in SCALES {
        let l = layout(screen(1920.0, 1080.0), scale, BAND, true);
        for r in [l.deck, l.resources, l.money, l.power, l.area]
            .into_iter()
            .chain(l.tabs)
            .chain(l.tools)
            .chain([l.repeat])
        {
            for v in [r.x, r.y, r.w, r.h] {
                assert_eq!(v, v.round(), "scale {scale}: {r:?} is not on whole pixels");
            }
        }
        // Eight tiles and their gaps are the grid.
        assert_eq!(l.tile.0 * 8.0 + l.gap * 7.0, l.area.w, "scale {scale}");
    }
}

/// A tiny window lays the deck out (shrunk) and does not panic; it is never taller than the window.
#[test]
fn a_tiny_window_gets_a_small_deck_and_does_not_panic() {
    let l = layout(screen(300.0, 200.0), 1.0, BAND, true);
    assert!(l.scale < 0.4 && l.deck.w > 0.0);
    assert!(l.deck.right() <= 300.0 && l.deck.bottom() <= 200.0);
    assert_eq!((l.columns, l.rows_visible), (8, 2));
}

/// The hit-test table: at five sizes and five scales the centre and the four corner pixels of every
/// tab, rail plate and visible tile give the expected `Hit`; one pixel outside the deck gives
/// `None`; the open middle and the edge band are never the deck's.
#[test]
fn the_hit_table_holds_at_every_size_and_scale() {
    for (w, h) in SIZES {
        for scale in SCALES {
            let s = screen(w, h);
            let hud_l = hud(
                s,
                scale,
                crate::hud_layout::shipped_look(),
                BAND,
                FrameMode::Centred,
                true,
            );
            let l = layout_in(&hud_l);
            let items = 40;
            let corners = |r: Rect| {
                [
                    r.center(),
                    (r.x, r.y),
                    (r.right() - 1.0, r.y),
                    (r.x, r.bottom() - 1.0),
                    (r.right() - 1.0, r.bottom() - 1.0),
                ]
            };
            for (i, tab) in Tab::ALL.into_iter().enumerate() {
                for (x, y) in corners(l.tabs[i]) {
                    assert_eq!(
                        l.hit(x, y, 0, items),
                        Some(Hit::Tab(tab)),
                        "{w}x{h} {scale}"
                    );
                }
            }
            for (mode, r) in ToolMode::ALL.into_iter().zip(l.tools) {
                for (x, y) in corners(r) {
                    assert_eq!(
                        l.hit(x, y, 0, items),
                        Some(Hit::Tool(mode)),
                        "{w}x{h} {scale}"
                    );
                }
            }
            for (x, y) in corners(l.repeat) {
                assert_eq!(l.hit(x, y, 0, items), Some(Hit::Repeat), "{w}x{h} {scale}");
            }
            for n in 0..l.visible_slots() {
                for (x, y) in corners(l.slot(n)) {
                    assert_eq!(
                        l.hit(x, y, 0, items),
                        Some(Hit::Item(n)),
                        "{w}x{h} {scale} {n}"
                    );
                    // Scrolled one row: the tile shows the item a row further on.
                    assert_eq!(l.hit(x, y, 1, items), Some(Hit::Item(n + 8)));
                }
            }
            // One pixel outside the deck on each side.
            let d = l.deck;
            let mid = d.center();
            assert_eq!(l.hit(d.x - 1.0, mid.1, 0, items), None);
            assert_eq!(l.hit(d.right(), mid.1, 0, items), None);
            assert_eq!(l.hit(mid.0, d.y - 1.0, 0, items), None);
            assert_eq!(l.hit(mid.0, d.bottom(), 0, items), None);
            // The open middle (between the slot and the deck, or the window's middle) and the
            // 4 px band on every window edge are never the deck's.
            assert_eq!(l.hit(d.x * 0.5, h - 40.0, 0, items), None);
            for (x, y) in [
                (1.0, 1.0),
                (w - 1.0, h - 1.0),
                (w - 2.0, d.y + 4.0),
                (d.x + 4.0, h - 2.0),
            ] {
                assert_eq!(l.hit(x, y, 0, items), None, "band at {x},{y}");
            }
            // The gap between two tiles, and a slot beyond the last item, are the deck.
            let gap_x = l.slot(0).right() + l.gap * 0.5;
            if l.gap >= 1.0 {
                assert_eq!(
                    l.hit(gap_x.floor(), l.slot(0).center().1, 0, items),
                    Some(Hit::Chrome)
                );
            }
            let (x, y) = l.slot(5).center();
            assert_eq!(l.hit(x, y, 0, 3), Some(Hit::Chrome));
        }
    }
}

#[test]
fn scrolling_moves_the_items_under_the_slots() {
    let l = layout(screen(1280.0, 720.0), 1.0, BAND, true);
    let (x, y) = l.slot(0).center();
    // 40 items in 5 rows of 8, 2 shown: after two rows the first slot is item 16.
    assert_eq!(l.hit(x, y, 0, 40), Some(Hit::Item(0)));
    assert_eq!(l.hit(x, y, 2, 40), Some(Hit::Item(16)));
    let (x, y) = l.slot(15).center();
    assert_eq!(l.hit(x, y, 2, 40), Some(Hit::Item(31)));
}

#[test]
fn the_wheel_scrolls_a_row_at_a_time_and_stays_inside_the_list() {
    // 40 items, 8 columns = 5 rows; 2 visible: the first row runs 0 to 3.
    assert_eq!(clamp_scroll(9, 40, 8, 2), 3);
    assert_eq!(clamp_scroll(1, 40, 8, 2), 1);
    // Everything fits: no scrolling.
    assert_eq!(clamp_scroll(3, 16, 8, 2), 0);
    assert_eq!(clamp_scroll(3, 0, 8, 2), 0);
    // Wheel down (negative) scrolls down, up scrolls up, one row whatever the size.
    assert_eq!(scrolled(0, -1.0, 40, 8, 2), 1);
    assert_eq!(scrolled(0, -3.5, 40, 8, 2), 1);
    assert_eq!(scrolled(3, -1.0, 40, 8, 2), 3);
    assert_eq!(scrolled(2, 1.0, 40, 8, 2), 1);
    assert_eq!(scrolled(0, 1.0, 40, 8, 2), 0);
    assert_eq!(scrolled(1, 0.0, 40, 8, 2), 1);
}

#[test]
fn the_rail_has_repair_sell_and_loop_in_that_order() {
    let l = layout(screen(1920.0, 1080.0), 1.0, BAND, true);
    let [repair, sell] = l.tools;
    assert_eq!((repair.w, repair.h), (72.0, 52.0));
    assert_eq!(sell.y - repair.y, 60.0);
    assert_eq!(l.repeat.y - sell.y, 60.0);
    let (x, y) = repair.center();
    assert_eq!(l.hit(x, y, 3, 20), Some(Hit::Tool(ToolMode::Repair)));
    let (x, y) = sell.center();
    assert_eq!(l.hit(x, y, 0, 0), Some(Hit::Tool(ToolMode::Sell)));
    let (x, y) = l.repeat.center();
    assert_eq!(l.hit(x, y, 0, 0), Some(Hit::Repeat));
}

#[test]
fn the_rail_follows_the_ui_scale() {
    // 0.75 and 1.0: full plates (52); 1.5 on 1080 is 720 logical high: compact plates (46).
    for (scale, want) in [(0.75, 39.0), (1.0, 52.0), (1.5, 69.0)] {
        let l = layout(screen(1920.0, 1080.0), scale, BAND, true);
        assert_eq!(l.tools[0].h, want, "scale {scale}");
    }
}

/// S4 of the first review: a tab with more than 16 items has a scroll mark right of the grid, inside
/// the deck; its thumb moves with the rows and reaches the track's end with the last one.
#[test]
fn a_tab_with_more_rows_than_fit_has_a_scroll_mark() {
    for (w, h) in SIZES {
        for scale in SCALES {
            let l = layout(screen(w, h), scale, BAND, true);
            let width = 4.0 * l.scale;
            assert_eq!(l.scroll_mark(0, 0, width), None);
            assert_eq!(l.scroll_mark(0, 16, width), None);
            // 17 to 24 items: three rows, two shown.
            let (track, top) = l.scroll_mark(0, 17, width).expect("a mark");
            assert!(track.x >= l.area.right() && track.right() <= l.deck.right());
            assert!(track.x >= l.slot(7).right(), "beside the tiles");
            assert_eq!((top.y, track.y), (l.area.y, l.area.y));
            assert!((top.h - track.h * 2.0 / 3.0).abs() <= 1.0);
            let (_, end) = l.scroll_mark(1, 17, width).unwrap();
            assert!((end.bottom() - track.bottom()).abs() <= 1.0 && end.y > top.y);
            // A scroll past the end is the end.
            assert_eq!(l.scroll_mark(9, 17, width).unwrap().1, end);
        }
    }
}
