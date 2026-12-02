//! The exhaust of moving vehicles (WP11.8b), through the same `FxPlayer::frame_with` the game calls.

use super::tests::{Fixed, damaged_views, fixed, frame};
use super::*;
use sf_math::{Fx, Vec2};
use sf_render::FlatGround;

const FRAMES: u32 = 20;

/// `items` as views of owner 0 with the first `moving` of them having covered `step_milli` thousandths of a cell
/// (0.001 cell = 4 mm) along x in the last tick.
fn views_moving(items: &[(&str, i32, i32, u32)], moving: usize, step_milli: i64) -> SimSnapshot {
    let (mut views, table) = damaged_views(items);
    for v in views.iter_mut().take(moving) {
        v.prev_pos = Vec2::new(v.pos.x - Fx::from_ratio(step_milli, 1000), v.pos.y);
    }
    SimSnapshot::of_views(views, table)
}

/// `FRAMES` frames of 0.1 s at `f`; the puffs made.
fn run(p: &mut FxPlayer, snap: &SimSnapshot, anchors: &dyn Anchors, f: &FxFrame) -> u64 {
    let ground = FlatGround::default();
    let f = FxFrame { dt: 0.1, ..*f };
    for _ in 0..FRAMES {
        p.frame_with(snap, &ground, anchors, &f);
    }
    p.counters().exhaust_puffs
}

fn player() -> FxPlayer {
    FxPlayer::embedded()
}

/// A tank 0.1 cell (0.4 m) a tick is 8 m/s: it gives off puffs at the anchor, asked for by the shipped prefix, and
/// stops as soon as it does not move.
#[test]
fn a_moving_vehicle_with_the_anchor_puffs_and_a_standing_one_does_not() {
    let f = frame(1.0, 200.0);
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let mut p = player();
    let moving = views_moving(&[("light_tank", 3, 3, 100)], 1, 100);
    let puffs = run(&mut p, &moving, &anchors, &f);
    // 6 a second for 2 seconds: 12 expected.
    assert!((6..=20).contains(&puffs), "{puffs} puffs while moving");
    assert_eq!(p.counters().exhaust_sources, 1);
    // The damage smoke of a hurt tank asks too (`fx_smoke`); the exhaust asks for the shipped prefix, slot 0, the first.
    let exhaust_asks = |a: &Fixed| {
        a.asked
            .borrow()
            .iter()
            .filter(|q| q.1.starts_with("fx_exhaust"))
            .cloned()
            .collect::<Vec<_>>()
    };
    let asked = exhaust_asks(&anchors);
    assert!(!asked.is_empty());
    assert!(asked.iter().all(|a| a.0 == 0 && a.2 == 0), "{asked:?}");
    // The same tank, now standing: nothing more, and not even a lookup.
    let asked = asked.len();
    let standing = views_moving(&[("light_tank", 3, 3, 100)], 0, 0);
    assert_eq!(run(&mut p, &standing, &anchors, &f), puffs);
    assert_eq!(p.counters().exhaust_sources, 0);
    assert_eq!(exhaust_asks(&anchors).len(), asked);
    // A creep under `min_speed_mps` (0.001 cell a tick = 0.08 m/s) counts as standing.
    let creeping = views_moving(&[("light_tank", 3, 3, 100)], 1, 1);
    assert_eq!(run(&mut p, &creeping, &anchors, &f), puffs);
}

/// A model without the anchor (set v5 today) makes nothing even while it drives; the lookup is made and
/// answers `None`.
#[test]
fn a_model_without_the_anchor_gives_off_nothing() {
    let f = frame(1.0, 200.0);
    let mut p = player();
    let moving = views_moving(&[("light_tank", 3, 3, 100)], 1, 100);
    assert_eq!(run(&mut p, &moving, &NoAnchors, &f), 0);
    assert_eq!(run(&mut p, &moving, &fixed(None), &f), 0);
    assert_eq!(p.counters().exhaust_sources, 0);
}

/// The puff starts `lift_m` over the anchor, in the disc of `radius_m`.
#[test]
fn puffs_start_a_little_above_the_anchor() {
    let mut effects = Effects::embedded();
    // A tiny frame time and a huge rate: several puffs, hardly moved by the update of the same frame.
    effects.exhaust.per_second = 60_000.0;
    let mut p = FxPlayer::new(effects, &UnitDefs::embedded()).unwrap();
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let moving = views_moving(&[("light_tank", 3, 3, 100)], 1, 100);
    for _ in 0..40 {
        p.frame_with(
            &moving,
            &FlatGround::default(),
            &anchors,
            &FxFrame {
                dt: 0.0001,
                ..frame(1.0, 200.0)
            },
        );
    }
    let at: Vec<_> = p.pool.positions().collect();
    assert!(at.len() >= 5, "{} puffs", at.len());
    for q in at {
        assert!(
            (q[0] - 12.0).abs() < 0.5 && (q[2] - 12.0).abs() < 0.5 && (q[1] - 1.1).abs() < 0.5,
            "{q:?}"
        );
    }
}

/// The zoom: nothing from afar, about half in the middle, whole up close.
#[test]
fn exhaust_follows_the_zoom_like_the_rest() {
    let moving = views_moving(&[("light_tank", 3, 3, 100)], 1, 100);
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let puffs = |weight: f32, reference_px: f32| {
        let mut effects = Effects::embedded();
        effects.exhaust.per_second = 30.0;
        let mut p = FxPlayer::new(effects, &UnitDefs::embedded()).unwrap();
        run(&mut p, &moving, &anchors, &frame(weight, reference_px))
    };
    let (close, middle, far) = (puffs(1.0, 200.0), puffs(1.0, 40.0), puffs(0.0, 4.0));
    assert_eq!(far, 0);
    assert!(close > 20, "{close}");
    let ratio = middle as f32 / close as f32;
    assert!((0.35..=0.65).contains(&ratio), "middle/close = {ratio}");
}

/// A vehicle off the screen is skipped without a lookup, and past `max_sources` the rest are counted, not drawn.
#[test]
fn off_screen_vehicles_are_skipped_and_the_sources_are_capped() {
    let f = frame(1.0, 200.0);
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let mut p = player();
    let far = views_moving(&[("light_tank", 200, 200, 100)], 1, 100);
    assert_eq!(run(&mut p, &far, &anchors, &f), 0);
    assert!(
        anchors.asked.borrow().is_empty(),
        "no lookup off the screen"
    );

    let mut effects = Effects::embedded();
    effects.exhaust.max_sources = 2;
    let mut p = FxPlayer::new(effects, &UnitDefs::embedded()).unwrap();
    let four = views_moving(
        &[
            ("light_tank", 3, 3, 100),
            ("light_tank", 3, 4, 100),
            ("light_tank", 4, 3, 100),
            ("light_tank", 4, 4, 100),
        ],
        4,
        100,
    );
    p.frame_with(
        &four,
        &FlatGround::default(),
        &anchors,
        &FxFrame { dt: 0.1, ..f },
    );
    let c = p.counters();
    assert_eq!((c.exhaust_sources, c.exhaust_sources_capped), (2, 2));
}
