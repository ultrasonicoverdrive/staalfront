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
    // 1920 x 1080, full metrics: three blocks of 220 on one baseline, the mounts on top of two of them.
    let l = at(1920, 1080, 1.0);
    assert!(!l.compact);
    assert_eq!(l.frame, r(0.0, 0.0, 1920.0, 1080.0));
    let m = l.minimap.unwrap();
    assert_eq!(m.block, r(12.0, 848.0, 264.0, 220.0));
    assert_eq!(m.map, r(21.0, 857.0, 202.0, 202.0));
    assert_eq!(m.gauge, r(230.0, 857.0, 37.0, 202.0));
    assert_eq!(m.toggle, r(25.0, 861.0, 26.0, 26.0));
    assert_eq!(m.groups, r(20.0, 816.0, 244.0, 32.0));
    assert_eq!(m.cells[0], r(28.0, 821.0, 24.0, 27.0));
    assert_eq!(m.cells[8], r(232.0, 821.0, 24.0, 27.0));
    assert_eq!(l.selection_slot, Some(r(284.0, 848.0, 520.0, 220.0)));
    assert_eq!(l.deck, r(1252.0, 848.0, 656.0, 220.0));
    assert_eq!(l.credits, r(1682.0, 808.0, 212.0, 40.0));
    assert_eq!(l.centre, r(817.0, 0.0, 286.0, 40.0));
    assert_eq!(l.mission, r(12.0, 12.0, 480.0, 30.0));
    assert_eq!(l.notice, r(720.0, 48.0, 480.0, 30.0));
    assert_eq!(l.play, r(0.0, 0.0, 1920.0, 848.0));
    // 1536 x 864, compact.
    let l = at(1536, 864, 1.0);
    assert!(l.compact);
    let m = l.minimap.unwrap();
    assert_eq!(m.block, r(8.0, 692.0, 194.0, 164.0));
    assert_eq!(m.gauge, r(169.0, 699.0, 26.0, 150.0));
    assert_eq!(m.groups, r(14.0, 668.0, 180.0, 24.0));
    assert_eq!(l.selection_slot, Some(r(210.0, 692.0, 350.0, 164.0)));
    assert_eq!(l.deck, r(1030.0, 692.0, 498.0, 164.0));
    assert_eq!(l.credits, r(1354.0, 663.0, 160.0, 29.0));
    assert_eq!(l.centre, r(660.0, 0.0, 216.0, 32.0));
    assert_eq!(l.mission, r(8.0, 8.0, 300.0, 26.0));
    // 3440 x 1440: the frame is the centred 16:9 rectangle, full metrics.
    let l = at(3440, 1440, 1.0);
    assert_eq!(l.frame, r(440.0, 0.0, 2560.0, 1440.0));
    assert_eq!(l.minimap.unwrap().block, r(452.0, 1208.0, 264.0, 220.0));
    assert_eq!(l.selection_slot, Some(r(724.0, 1208.0, 520.0, 220.0)));
    assert_eq!(l.deck, r(2332.0, 1208.0, 656.0, 220.0));
    assert_eq!(l.credits, r(2762.0, 1168.0, 212.0, 40.0));
    assert_eq!(l.centre, r(1577.0, 0.0, 286.0, 40.0));
    // 1280 x 720 (the e2e size): compact, the slot narrowed to leave 300 open.
    let l = at(1280, 720, 1.0);
    assert_eq!(l.deck, r(774.0, 548.0, 498.0, 164.0));
    assert_eq!(l.selection_slot, Some(r(210.0, 548.0, 264.0, 164.0)));
    assert_eq!(l.deck.x - l.selection_slot.unwrap().right(), 300.0);
    assert_eq!(l.credits, r(1098.0, 519.0, 160.0, 29.0));
    assert_eq!(l.notice, r(400.0, 38.0, 480.0, 26.0));
}

/// The three blocks have one height and one baseline at every size and scale.
#[test]
fn the_blocks_share_one_height_and_one_baseline() {
    for scale in SCALES {
        for (w, h) in SIZES {
            let l = at(w, h, scale);
            let map = l.minimap.unwrap().block;
            assert_eq!((map.y, map.h), (l.deck.y, l.deck.h));
            // The mounts stand on their blocks, not over their ends.
            let groups = l.minimap.unwrap().groups;
            assert_eq!((groups.bottom(), l.credits.bottom()), (map.y, l.deck.y));
            assert!(groups.x > map.x && groups.right() < map.right());
            assert!(l.credits.x > l.deck.x && l.credits.right() < l.deck.right());
            let slot = l.selection_slot.unwrap();
            if slot.x > map.x {
                assert_eq!((slot.y, slot.h), (map.y, map.h), "{w}x{h} at {scale}");
            }
        }
    }
}

/// On a narrow window the texts at the left end before the plate in the middle, and the notices under it
/// stand clear of the texts.
#[test]
fn the_texts_of_the_top_stay_clear_of_the_plate_in_the_middle() {
    let l = at(800, 600, 1.0);
    assert_eq!(l.mission, r(8.0, 8.0, 276.0, 26.0));
    assert_eq!(l.centre, r(292.0, 0.0, 216.0, 32.0));
    assert_eq!(l.notice, r(292.0, 38.0, 480.0, 26.0));
    // A narrow window with full metrics.
    let l = at(1080, 1920, 1.0);
    assert!(!l.compact);
    assert_eq!(l.mission.right(), l.centre.x - 8.0);
    assert!(l.mission.w > 350.0);
}

/// The nine cells of the groups stand side by side inside their mount, a gap between each two, and the
/// gauge stands beside the map, both inside the block; at every size and scale.
#[test]
fn the_cells_and_the_gauge_stand_in_their_block() {
    for scale in SCALES {
        for (w, h) in SIZES {
            let l = at(w, h, scale);
            let m = l.minimap.unwrap();
            let what = format!("{w}x{h} at {scale}");
            assert_eq!(m.cells.len(), 9);
            for c in m.cells.windows(2) {
                assert!(c[1].x - c[0].right() >= 1.0, "{what}: {c:?}");
            }
            let (first, last) = (m.cells[0], m.cells[8]);
            assert!(
                first.x > m.groups.x && last.right() < m.groups.right(),
                "{what}"
            );
            let narrow = m.cells.iter().map(|c| c.w).fold(f32::MAX, f32::min);
            let wide = m.cells.iter().map(|c| c.w).fold(0.0, f32::max);
            assert!(wide - narrow <= 1.0, "{what}: {narrow} to {wide}");
            assert!(first.y > m.groups.y && first.bottom() == m.groups.bottom());
            assert_eq!((m.gauge.y, m.gauge.h), (m.map.y, m.map.h), "{what}");
            assert!(m.gauge.x > m.map.right() && m.gauge.right() < m.block.right());
        }
    }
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
        ("credits", l.credits),
        ("mission", l.mission),
        ("notice", l.notice),
    ];
    if let Some(m) = l.minimap {
        v.push(("minimap", m.block));
        v.push(("groups", m.groups));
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
            let mut all = blocks(&l);
            all.push(("centre", l.centre));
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
                // The plate at the top hangs from the window's edge: it leaves the pointer the band.
                let hit = l.centre_hit(BAND);
                assert!(hit.bottom() == l.centre.bottom() && hit.w == l.centre.w);
                for (name, b) in blocks(&l).into_iter().chain([("centre", hit)]) {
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

/// The blocks, their mounts, the plate in the middle and one row of mission text as wide as a row may be
/// cover at most the budget of `hud.ron` at the two pinned sizes (scale 1). What a drawn frame covers is
/// measured in `hud::tests`.
#[test]
fn coverage_stays_under_the_budget() {
    let look = shipped_look();
    let cover = |l: &HudLayout| -> f32 {
        let all = l.standing_blocks().into_iter().chain([l.mission]);
        all.map(|b| b.w * b.h).sum::<f32>() / (l.window.w * l.window.h)
    };
    let big = cover(&at(1920, 1080, 1.0));
    let small = cover(&at(1536, 864, 1.0));
    // 358,928 of 2,073,600 px, and 194,560 of 1,327,104 px.
    assert!((big - 0.1731).abs() < 0.0002, "1920 x 1080: {big}");
    assert!((small - 0.1466).abs() < 0.0002, "1536 x 864: {small}");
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
    assert_eq!(l.selection_slot, Some(r(8.0, 232.0, 280.0, 164.0)));
    let l = at(1280, 720, 2.0);
    let (s, m) = (l.selection_slot.unwrap(), l.minimap.unwrap());
    // Over the control groups on the map block.
    assert_eq!(
        (s.x, s.w, s.bottom()),
        (m.block.x, 458.0, m.groups.y - 13.0)
    );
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
    assert!(at(3440, 1440, 1.0).metrics.deck.tile_px == (110, 81));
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
    assert_eq!(edges.credits.right(), 3440.0 - 12.0 - 14.0);
    assert_eq!((edges.mission.x, edges.centre.center().0), (12.0, 1720.0));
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
