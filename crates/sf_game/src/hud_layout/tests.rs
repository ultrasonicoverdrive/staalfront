use super::*;
use sf_render::camera::CameraConfig;

const BAND: f32 = 4.0;

fn at(w: u32, h: u32, scale: f32) -> HudLayout {
    layout(
        Rect::new(0.0, 0.0, w as f32, h as f32),
        scale,
        shipped_look(),
        BAND,
        FrameMode::Centred,
        true,
    )
}

fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x, y, w, h)
}

const SIZES: [(u32, u32); 7] = [
    (1920, 1080),
    (1536, 864),
    (3440, 1440),
    (1280, 720),
    (800, 600),
    (2560, 1440),
    (5120, 1440),
];
const SCALES: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 2.0];

/// The rectangles at the sizes the plan pins, by literal: the layout's single source of truth for
/// the e2e script and the screenshots (`docs/rules/hud.md`).
#[test]
fn the_blocks_stand_where_the_table_says() {
    // 1920 x 1080, full metrics: three blocks of 220 on one baseline.
    let l = at(1920, 1080, 1.0);
    assert!(!l.compact);
    assert_eq!(l.frame, r(0.0, 0.0, 1920.0, 1080.0));
    assert_eq!(l.minimap.unwrap().block, r(12.0, 848.0, 220.0, 220.0));
    assert_eq!(l.minimap.unwrap().map, r(18.0, 854.0, 208.0, 208.0));
    assert_eq!(l.minimap.unwrap().toggle, r(22.0, 858.0, 26.0, 26.0));
    assert_eq!(l.selection_slot, Some(r(240.0, 848.0, 542.0, 220.0)));
    assert_eq!(l.deck, r(1252.0, 848.0, 656.0, 220.0));
    assert_eq!(l.top, r(0.0, 0.0, 1920.0, 84.0));
    assert_eq!(l.resources, r(1460.0, 9.0, 440.0, 26.0));
    assert_eq!(l.mission, r(20.0, 10.0, 480.0, 24.0));
    assert_eq!(l.notice, r(720.0, 9.0, 480.0, 26.0));
    assert_eq!(l.play, r(0.0, 0.0, 1920.0, 848.0));
    // 1536 x 864, compact.
    let l = at(1536, 864, 1.0);
    assert!(l.compact);
    assert_eq!(l.minimap.unwrap().block, r(8.0, 692.0, 164.0, 164.0));
    assert_eq!(l.selection_slot, Some(r(180.0, 692.0, 400.0, 164.0)));
    assert_eq!(l.deck, r(1030.0, 692.0, 498.0, 164.0));
    assert_eq!(l.resources, r(1160.0, 5.0, 360.0, 24.0));
    assert_eq!(l.mission, r(16.0, 7.0, 300.0, 20.0));
    // 3440 x 1440: the frame is the centred 16:9 rectangle, full metrics; the fade spans the window.
    let l = at(3440, 1440, 1.0);
    assert_eq!(l.frame, r(440.0, 0.0, 2560.0, 1440.0));
    assert_eq!(l.minimap.unwrap().block, r(452.0, 1208.0, 220.0, 220.0));
    assert_eq!(l.selection_slot, Some(r(680.0, 1208.0, 542.0, 220.0)));
    assert_eq!(l.deck, r(2332.0, 1208.0, 656.0, 220.0));
    assert_eq!(l.resources, r(2540.0, 9.0, 440.0, 26.0));
    assert_eq!(l.top, r(0.0, 0.0, 3440.0, 84.0));
    // 1280 x 720 (the e2e size): compact, the slot narrowed to leave 300 open.
    let l = at(1280, 720, 1.0);
    assert_eq!(l.deck, r(774.0, 548.0, 498.0, 164.0));
    assert_eq!(l.selection_slot, Some(r(180.0, 548.0, 294.0, 164.0)));
    assert_eq!(l.deck.x - l.selection_slot.unwrap().right(), 300.0);
    assert_eq!(l.notice, r(400.0, 5.0, 480.0, 24.0));
}

/// The three blocks have one height and one baseline at every size and scale.
#[test]
fn the_blocks_share_one_height_and_one_baseline() {
    for scale in SCALES {
        for (w, h) in SIZES {
            let l = at(w, h, scale);
            let map = l.minimap.unwrap().block;
            assert_eq!((map.y, map.h, map.w), (l.deck.y, l.deck.h, l.deck.h));
            let slot = l.selection_slot.unwrap();
            if slot.x > map.x {
                assert_eq!((slot.y, slot.h), (map.y, map.h), "{w}x{h} at {scale}");
            }
        }
    }
}

/// Where the middle of the top row is too narrow for the notices they begin under the row.
#[test]
fn the_notices_go_under_a_row_that_is_too_narrow() {
    let l = at(800, 600, 1.0);
    assert_eq!(l.notice, r(324.0, 34.0, 460.0, 24.0));
    assert!(l.notice.y >= l.resources.bottom());
    // A narrow window with full metrics: the mission text ends before the credits.
    let l = at(1080, 1920, 1.0);
    assert!(!l.compact);
    assert!(l.mission.right() <= l.resources.x - 8.0 && l.mission.w > 400.0);
}

/// The deck's size is the sum of its parts at every scale, rounded part by part.
#[test]
fn the_deck_is_the_sum_of_its_parts_at_every_scale() {
    for scale in SCALES {
        for (w, h) in SIZES {
            let l = at(w, h, scale);
            assert_eq!(l.deck.w, l.deck_parts.width(), "{w}x{h} at {scale}");
            assert_eq!(l.deck.h, l.deck_parts.height(), "{w}x{h} at {scale}");
        }
    }
}

fn blocks(l: &HudLayout) -> Vec<(&'static str, Rect)> {
    let mut v = vec![
        ("deck", l.deck),
        ("resources", l.resources),
        ("mission", l.mission),
        ("notice", l.notice),
    ];
    if let Some(m) = l.minimap {
        v.push(("minimap", m.block));
    }
    if let Some(s) = l.selection_slot {
        v.push(("slot", s));
    }
    v
}

fn overlap(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

#[test]
fn no_two_blocks_overlap_and_all_lie_in_the_frame() {
    for scale in SCALES {
        for (w, h) in SIZES {
            let l = at(w, h, scale);
            let all = blocks(&l);
            for (i, (na, a)) in all.iter().enumerate() {
                assert!(
                    a.x >= l.frame.x
                        && a.y >= l.frame.y
                        && a.right() <= l.frame.right()
                        && a.bottom() <= l.frame.bottom(),
                    "{na} leaves the frame at {w}x{h} scale {scale}: {a:?} in {:?}",
                    l.frame
                );
                for (nb, b) in &all[i + 1..] {
                    assert!(
                        !overlap(*a, *b),
                        "{na} and {nb} overlap at {w}x{h} scale {scale}: {a:?} {b:?}"
                    );
                }
            }
            if let Some(m) = l.minimap {
                for part in [m.toggle, m.map] {
                    assert!(
                        part.x >= m.block.x
                            && part.y >= m.block.y
                            && part.right() <= m.block.right()
                            && part.bottom() <= m.block.bottom(),
                        "{part:?} leaves {:?}",
                        m.block
                    );
                }
                // The toggle lies over the map, in its corner.
                assert!(m.map.contains(m.toggle.x, m.toggle.y));
                assert!(m.toggle.right() <= m.map.right() && m.toggle.w < m.map.w * 0.5);
            }
        }
    }
}

/// A block never comes within the edge band of any window edge: the camera scrolls at all four.
#[test]
fn no_block_reaches_the_edge_band_on_any_side() {
    for scale in SCALES {
        for (w, h) in SIZES {
            for mode in [FrameMode::Centred, FrameMode::Edges] {
                let window = Rect::new(0.0, 0.0, w as f32, h as f32);
                let l = layout(window, scale, shipped_look(), BAND, mode, true);
                for (name, b) in blocks(&l) {
                    assert!(b.x >= BAND, "{name} on the left edge at {w}x{h} {scale}");
                    assert!(b.y >= BAND, "{name} on the top edge at {w}x{h} {scale}");
                    assert!(
                        b.right() <= window.w - BAND,
                        "{name} on the right edge at {w}x{h} {scale}"
                    );
                    assert!(
                        b.bottom() <= window.h - BAND,
                        "{name} on the bottom edge at {w}x{h} {scale}"
                    );
                }
            }
        }
    }
    // A scale so low that 8 logical pixels are under the band: the band wins.
    let l = at(1920, 1080, 0.4);
    assert!(l.deck.right() <= 1920.0 - BAND && l.minimap.unwrap().block.x >= BAND);
}

/// The standing blocks cover at most the budget of `hud.ron` at the two pinned sizes (scale 1).
#[test]
fn coverage_stays_under_the_budget() {
    let look = shipped_look();
    let cover = |l: &HudLayout| -> f32 {
        l.standing_blocks().iter().map(|b| b.w * b.h).sum::<f32>() / (l.window.w * l.window.h)
    };
    let big = cover(&at(1920, 1080, 1.0));
    let small = cover(&at(1536, 864, 1.0));
    // Measured with the shipped numbers: map, slot and deck, 311,960 of 2,073,600 px, and 174,168 of
    // 1,327,104 px.
    assert!(
        (0.1500..0.1510).contains(&big),
        "1920 x 1080 covers {:.2} %",
        big * 100.0
    );
    assert!(
        (0.1308..0.1317).contains(&small),
        "1536 x 864 covers {:.2} %",
        small * 100.0
    );
    assert!(big <= f32::from(look.coverage_permille.0) / 1000.0);
    assert!(small <= f32::from(look.coverage_permille.1) / 1000.0);
}

#[test]
fn the_open_middle_is_at_least_300() {
    for scale in SCALES {
        for (w, h) in SIZES {
            let l = at(w, h, scale);
            let s = l.selection_slot.unwrap();
            if s.x > l.minimap.unwrap().block.x {
                assert!(
                    l.deck.x - s.right() >= (300.0 * l.scale).round(),
                    "{w}x{h} scale {scale}: open middle {}",
                    l.deck.x - s.right()
                );
                assert!(s.w >= (260.0 * l.scale).round());
            }
        }
    }
    // 800 x 600 and 1280 x 720 at UI scale 2 (laid out at 720 / 440): no room beside the map block,
    // so the slot stands over it, 280 wide.
    let l = at(800, 600, 1.0);
    assert_eq!(l.selection_slot, Some(r(8.0, 256.0, 280.0, 164.0)));
    let l = at(1280, 720, 2.0);
    let (s, m) = (l.selection_slot.unwrap(), l.minimap.unwrap().block);
    assert_eq!((s.x, s.w, s.bottom()), (m.x, 458.0, m.y - 13.0));
    assert!(s.h >= 150.0 * l.scale, "{s:?}");
    // Without a minimap there is no slot.
    let l = layout(
        Rect::new(0.0, 0.0, 1920.0, 1080.0),
        1.0,
        shipped_look(),
        BAND,
        FrameMode::Centred,
        false,
    );
    assert!(l.minimap.is_none() && l.selection_slot.is_none());
}

#[test]
fn compact_metrics_switch_on_below_900() {
    // The frame's height in logical pixels decides, not the window's.
    assert!(!at(1920, 1080, 1.0).compact);
    assert!(at(1920, 1080, 1.25).compact, "864 logical");
    assert!(!at(1920, 1080, 1.1).compact, "981 logical is full");
    assert!(at(1280, 720, 1.0).compact);
    assert!(at(1536, 864, 1.0).compact);
    assert!(!at(2560, 1440, 1.0).compact);
    assert!(at(2560, 1440, 1.75).compact, "822 logical");
    // A wide window: the frame's height is the window's.
    assert!(at(3440, 1440, 1.0).metrics.deck.tile_px == (112, 79));
}

#[test]
fn a_wide_window_keeps_the_hud_in_16_9_unless_edges_are_asked() {
    let window = Rect::new(0.0, 0.0, 3440.0, 1440.0);
    let centred = layout(window, 1.0, shipped_look(), BAND, FrameMode::Centred, true);
    let edges = layout(window, 1.0, shipped_look(), BAND, FrameMode::Edges, true);
    assert_eq!(centred.frame, r(440.0, 0.0, 2560.0, 1440.0));
    assert_eq!(edges.frame, window);
    assert_eq!(edges.minimap.unwrap().block.x, 12.0);
    assert_eq!(edges.deck.right(), 3440.0 - 12.0);
    assert_eq!(edges.resources.right(), 3440.0 - 20.0);
    // A 16:9 and a narrower window are their own frame in both modes.
    for (w, h) in [(1920.0, 1080.0), (1280.0, 1024.0)] {
        let window = Rect::new(0.0, 0.0, w, h);
        let c = layout(window, 1.0, shipped_look(), BAND, FrameMode::Centred, true);
        assert_eq!(c.frame, window);
    }
    // The play rectangle and the edge scroll stay the window's.
    assert_eq!(centred.play.w, 3440.0);
}

/// A window too small for the HUD at the chosen scale makes the HUD stop growing.
#[test]
fn a_window_too_small_shrinks_the_hud_instead_of_overlapping() {
    // 800 x 600 at scale 2 is 400 x 300 logical: the HUD is laid out at 800 / 780.
    let l = at(800, 600, 2.0);
    assert!((l.scale - 800.0 / 780.0).abs() < 1.0e-6, "{}", l.scale);
    // 1536 x 864 at scale 2: the height is the limit, 864 / 440.
    let l = at(1536, 864, 2.0);
    assert!((l.scale - 864.0 / 440.0).abs() < 1.0e-6, "{}", l.scale);
    // A window big enough keeps the scale.
    assert_eq!(at(1920, 1080, 1.5).scale, 1.5);
    assert_eq!(at(1280, 720, 1.0).scale, 1.0);
}

/// A target at the middle of the play rectangle really lands there, not at the window's middle.
#[test]
fn focus_for_puts_the_target_at_the_play_centre() {
    let cfg = CameraConfig::default();
    let (w, h) = (1920u32, 1080u32);
    let mut cam = Camera::new(cfg, w, h);
    let l = at(w, h, 1.0);
    let target = DVec2::new(100.0, 100.0);
    cam.set_focus(focus_for(&cam, target, l.play, l.window));
    let centre = |r: Rect| DVec2::new(f64::from(r.x + r.w * 0.5), f64::from(r.y + r.h * 0.5));
    let landed = cam.ground_point(centre(l.play)).unwrap();
    assert!(
        (landed - target).length() < 1.0e-6,
        "landed {landed:?}, wanted {target:?}"
    );
    // The window's own centre is now above the target (further from the viewer than it).
    let mid = cam.ground_point(centre(l.window)).unwrap();
    assert!((mid - target).length() > 1.0, "{mid:?}");
    // A play rectangle that is the whole window changes nothing.
    let whole = focus_for(&cam, target, l.window, l.window);
    assert!((whole - target).length() < 1.0e-9);
}
