//! The soft smoke in the effects player (WP11.11f), through the same `FxPlayer::frame_with` the game calls:
//! which particles become puffs, and that off gives the discs of before.

use super::tests::{damaged_views, fixed, frame};
use super::*;
use sf_math::{Fx, Vec2};
use sf_render::FlatGround;

const FULL: u32 = 400;

/// A moving light tank: its exhaust is smoke-class.
fn moving() -> SimSnapshot {
    let (mut views, table) = damaged_views(&[("light_tank", 3, 3, FULL)]);
    views[0].prev_pos = Vec2::new(views[0].pos.x - Fx::from_ratio(100, 1000), views[0].pos.y);
    SimSnapshot::of_views(views, table)
}

fn soft_player() -> FxPlayer {
    let look = SmokeLook::embedded();
    let frames = look.placeholder.grid * look.placeholder.grid;
    let mut p = FxPlayer::embedded();
    p.set_soft_smoke(Some((look, frames)));
    p
}

/// 20 frames of 0.1 s; returns the player.
fn run(mut p: FxPlayer) -> FxPlayer {
    let f = frame(1.0, 200.0);
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let mut snap = moving();
    for _ in 0..20 {
        snap.set_tick_for_test(snap.tick().0 + 1);
        p.frame_with(
            &snap,
            &FlatGround::default(),
            &anchors,
            &FxFrame { dt: 0.1, ..f },
        );
    }
    p
}

/// Instances that are smoke-class (they keep their blend alpha; a glow has 0).
fn flat_smoke(p: &FxPlayer) -> usize {
    p.instances.iter().filter(|i| i.color[3] > 0.0).count()
}

#[test]
fn flat_smoke_is_the_default_and_makes_no_puffs() {
    let p = run(FxPlayer::embedded());
    assert!(!p.soft_smoke());
    assert!(p.puffs().is_empty());
    assert_eq!(p.counters().puffs, 0);
    assert!(
        flat_smoke(&p) > 3,
        "the exhaust is flat discs: {}",
        flat_smoke(&p)
    );
}

#[test]
fn soft_smoke_takes_the_smoke_class_and_leaves_the_light() {
    let flat = run(FxPlayer::embedded());
    let soft = run(soft_player());
    assert!(soft.soft_smoke());
    // Every smoke disc of the flat run is a puff of the soft one (the pool is the same, the same events);
    // none is left among the discs.
    assert_eq!(flat_smoke(&soft), 0, "no flat smoke is left");
    assert!(!soft.puffs().is_empty());
    assert!(
        soft.puffs().len().abs_diff(flat_smoke(&flat)) <= 2,
        "{} puffs for {} discs",
        soft.puffs().len(),
        flat_smoke(&flat)
    );
    assert_eq!(soft.counters().puffs as usize, soft.puffs().len());
    // The lights are what they were: the same number of glowing instances in both runs.
    let glow = |p: &FxPlayer| p.instances.iter().filter(|i| i.color[3] == 0.0).count();
    assert_eq!(glow(&soft), glow(&flat));
}

#[test]
fn turning_it_off_gives_the_discs_again() {
    let mut p = run(soft_player());
    assert!(!p.puffs().is_empty());
    p.set_soft_smoke(None);
    assert!(
        p.puffs().is_empty(),
        "the puffs of the last frame are dropped"
    );
    let f = frame(1.0, 200.0);
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let mut snap = moving();
    snap.set_tick_for_test(snap.tick().0 + 100);
    p.frame_with(
        &snap,
        &FlatGround::default(),
        &anchors,
        &FxFrame { dt: 0.1, ..f },
    );
    assert!(p.puffs().is_empty());
    assert!(
        flat_smoke(&p) > 0,
        "the smoke already in the pool is drawn flat again"
    );
}

#[test]
fn the_benchmark_switch_fills_the_pool_once_with_puffs_at_full_alpha() {
    let mut p = soft_player();
    assert_eq!(p.bench_fill_smoke([12.0, 2.0, 12.0], 28.0, 1500), 1500);
    assert_eq!(p.bench_fill_smoke([12.0, 2.0, 12.0], 28.0, 1500), 0, "once");
    let f = frame(1.0, 200.0);
    let snap = moving();
    p.frame_with(
        &snap,
        &FlatGround::default(),
        &fixed(None),
        &FxFrame { dt: 0.0, ..f },
    );
    let look = SmokeLook::embedded();
    assert!(
        p.puffs().len() > 300,
        "{} of them are in view",
        p.puffs().len()
    );
    assert_eq!(p.pool_stats().alive, 1500);
    // Past the fade-in: the alpha is the effect's 0.5 x the curve at an hour's 500 s x density_gain.
    let curve = (500.0_f32 / 3600.0 * 8.0).min(1.0) * (1.0 - 500.0 / 3600.0);
    for puff in p.puffs() {
        assert!((puff.tint[3] - 0.5 * curve * look.density_gain).abs() < 1e-4);
    }
}
