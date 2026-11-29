//! The state rules of `anim_book` (WP11.7e-2) on the trial rig, driven through the same functions the
//! game calls (`AnimBook::feed`, `on_fire`, the instancer's `build_frame`), CPU only.

use super::*;
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::glb::{self, LoadedPack};
use sf_render::{Blend, Camera, CameraConfig, FrameView, MeshId, Style};
use std::path::PathBuf;

const TICK: f64 = 0.05;
/// The shape of the trial rig in the style the tests make (the pack's only model).
const RIG: u8 = 0;

fn pack() -> LoadedPack {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let config = std::fs::read_to_string(assets.join(glb::MODELS_CONFIG)).unwrap();
    glb::load_pack(&config, "anim_trial", &assets).expect("the trial pack loads")
}

fn instancer() -> Instancer {
    let pack = pack();
    let style = pack.style(&Style::embedded()).unwrap();
    let mut inst = Instancer::new(Style::embedded(), (256.0, 256.0));
    inst.set_style_and_models(style, pack.set);
    inst.set_height_range(0.0, 30.0);
    inst
}

fn book() -> AnimBook {
    AnimBook::new(AnimLook::embedded(), TICK)
}

fn id(n: u32) -> UnitId {
    UnitId::from_parts(n, 0)
}

/// A unit that moved `step` metres along x over the tick (a unit that did not: `step == 0`).
fn unit(n: u32, x: f32, step: f32) -> Motion {
    let cells = |m: f32| Vec2::new(metres_to_cells(m), metres_to_cells(20.0));
    Motion::from_fixed(
        RIG,
        0,
        cells(x - step),
        cells(x),
        Facing::new(0),
        Facing::new(0),
    )
    .with_id(id(n))
}

fn clock(tick: u64) -> f64 {
    book().clock_at(tick, 0.0)
}

/// What the picture shows for unit `n` at `at` seconds on the clock (the rig's fire clip is 0.5 s).
fn state(b: &AnimBook, n: u32, at: f64) -> AnimState {
    b.pose(id(n))
        .expect("the unit has a pose")
        .resolve(at, 0.5)
        .0
}

#[test]
fn a_unit_that_moved_walks_and_one_that_stood_idles() {
    let (mut b, mut inst) = (book(), instancer());
    b.feed(
        &mut inst,
        [unit(1, 10.0, 0.1), unit(2, 12.0, 0.0)],
        &[],
        clock(1),
    );
    assert!(b.active());
    assert_eq!(state(&b, 1, clock(1)), AnimState::Walk);
    assert_eq!(state(&b, 2, clock(1)), AnimState::Idle);
}

#[test]
fn the_walk_rate_is_the_ground_speed_over_the_stride_clamped() {
    let rate_of = |step: f32| {
        let (mut b, mut inst) = (book(), instancer());
        b.feed(&mut inst, [unit(1, 10.0, step)], &[], clock(1));
        b.pose(id(1)).unwrap().rate
    };
    // 0.095 m in a 50 ms tick is 1.9 m/s: the stride speed, rate 1.
    assert!((rate_of(0.095) - 1.0).abs() < 1e-2, "{}", rate_of(0.095));
    assert!((rate_of(0.1425) - 1.5).abs() < 1e-2);
    // A crawl and a sprint stay inside 0.5..=2.0.
    assert_eq!(rate_of(0.001), 0.5);
    assert_eq!(rate_of(3.0), 2.0);
}

#[test]
fn a_unit_that_stops_keeps_walking_for_the_hold_then_idles() {
    let (mut b, mut inst) = (book(), instancer());
    let hold = u64::from(AnimLook::embedded().walk_hold_ticks);
    assert_eq!(hold, 3);
    b.feed(&mut inst, [unit(1, 10.0, 0.1)], &[], clock(1));
    for tick in 2..=(1 + hold) {
        b.feed(&mut inst, [unit(1, 10.0, 0.0)], &[], clock(tick));
        assert_eq!(state(&b, 1, clock(tick)), AnimState::Walk, "tick {tick}");
    }
    let tick = 2 + hold;
    b.feed(&mut inst, [unit(1, 10.0, 0.0)], &[], clock(tick));
    assert_eq!(state(&b, 1, clock(tick)), AnimState::Idle);
}

fn shot(shooter: u32) -> FxEvent {
    FxEvent {
        kind: FxKind::Fire { slot: 0 },
        shooter,
        ..FxEvent::default()
    }
}

#[test]
fn a_shot_plays_the_fire_clip_for_its_length_and_wins_over_walking() {
    let (mut b, mut inst) = (book(), instancer());
    b.feed(
        &mut inst,
        [unit(1, 10.0, 0.1), unit(2, 12.0, 0.0)],
        &[],
        clock(1),
    );
    let t0 = 5.0;
    b.on_fire(&[shot(1)], t0);
    // The moving shooter shows the shot, not the walk, for the clip's 0.5 s.
    assert_eq!(state(&b, 1, t0), AnimState::Fire);
    assert_eq!(state(&b, 1, t0 + 0.49), AnimState::Fire);
    assert_eq!(state(&b, 1, t0 + 0.5), AnimState::Walk);
    // Somebody else's shot, and a shot with no shooter, change nothing.
    assert_eq!(state(&b, 2, t0), AnimState::Idle);
    b.on_fire(&[shot(NO_SHOOTER), shot(99)], t0);
    assert_eq!(state(&b, 2, t0), AnimState::Idle);
    // A death event that carries a slot is not a shot.
    let death = FxEvent {
        kind: FxKind::Death {
            wreck: false,
            structure: false,
        },
        shooter: 2,
        ..FxEvent::default()
    };
    b.on_fire(&[death], t0);
    assert_eq!(state(&b, 2, t0), AnimState::Idle);
}

fn note(n: u32, wreck: bool, structure: bool) -> DeathNote {
    DeathNote {
        index: n,
        generation: 0,
        wreck,
        structure,
    }
}

/// The skinned instances of the last build, in mesh order.
fn drawn(inst: &mut Instancer, b: &AnimBook, at: f64) -> Vec<sf_render::skin::AnimInstance> {
    let cfg = CameraConfig {
        map_size: sf_render::glam::DVec2::new(256.0, 256.0),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, 640, 360);
    cam.set_zoom(1.0);
    cam.set_focus(sf_render::glam::DVec2::new(16.0, 20.0));
    let frustum = sf_render::Frustum::from_view_proj(cam.view_proj());
    let view = FrameView::models_only(&frustum, 1.0).with_anim_clock(b, at);
    inst.build_frame(
        &FrameView {
            blend: Blend::MODELS,
            ..view
        },
        |_, _| 0.0,
    );
    (0..inst.models().mesh_count())
        .flat_map(|i| inst.mesh_anims(MeshId(i as u16)).to_vec())
        .collect()
}

#[test]
fn a_destroyed_unit_dies_once_holds_and_then_goes() {
    let (mut b, mut inst) = (book(), instancer());
    b.feed(
        &mut inst,
        [unit(1, 10.0, 0.0), unit(2, 12.0, 0.0)],
        &[],
        clock(1),
    );
    // Tick 2: unit 1 is gone from the snapshot, its death is reported.
    let t = clock(2);
    b.feed(&mut inst, [unit(2, 12.0, 0.0)], &[note(1, false, false)], t);
    assert_eq!(b.dying_count(), 1);
    assert_eq!(inst.len(), 2, "the dying unit is still in the picture");
    let dying = UnitId::from_parts(DYING_SLOT_BASE, DYING_GENERATION);
    let pose = b.pose(dying).expect("the dying unit has a pose");
    // It plays the die clip from its start and keeps counting; the clip is 1.2 s.
    assert_eq!(pose.resolve(t, 0.5), (AnimState::Die, 0.0));
    let (s, secs) = pose.resolve(t + 1.0, 0.5);
    assert_eq!(s, AnimState::Die);
    assert!((secs - 1.0).abs() < 1e-9);
    // Half way through the clip (0.6 s of 1.2 s): row 18 of its 36 frames.
    let half = drawn(&mut inst, &b, t + 0.6);
    assert!(
        half.iter()
            .any(|a| a.start == 109 && (a.pos - 18.0).abs() < 0.01),
        "{half:?}"
    );
    // Long after the clip it holds the last row (frame 36 of 36), it does not loop.
    let held = drawn(&mut inst, &b, t + 3.0);
    assert!(
        held.iter()
            .any(|a| a.start == 109 && a.frames == 36 && a.pos == 36.0),
        "{held:?}"
    );
    // Past the hold it is taken out of the picture at the next tick, not before.
    let hold = f64::from(AnimLook::embedded().die_hold_seconds);
    b.feed(&mut inst, [unit(2, 12.0, 0.0)], &[], t + 1.2 + hold - 0.01);
    assert_eq!(b.dying_count(), 1);
    b.feed(&mut inst, [unit(2, 12.0, 0.0)], &[], t + 1.2 + hold + 0.01);
    assert_eq!(b.dying_count(), 0);
    assert_eq!(inst.len(), 1);
}

#[test]
fn a_wreck_a_structure_or_a_vanished_unit_does_not_play_the_death() {
    let (mut b, mut inst) = (book(), instancer());
    b.feed(
        &mut inst,
        [unit(1, 10.0, 0.0), unit(2, 12.0, 0.0), unit(3, 14.0, 0.0)],
        &[],
        clock(1),
    );
    // Unit 1 leaves a wreck (the wreck takes over), unit 2 is a structure's note, unit 3 is just
    // gone (fog, a transport): none of them lies dying.
    b.feed(
        &mut inst,
        [],
        &[note(1, true, false), note(2, false, true)],
        clock(2),
    );
    assert_eq!(b.dying_count(), 0);
    assert_eq!(inst.len(), 0);
}

#[test]
fn a_rigid_model_set_is_left_alone() {
    let (mut b, mut inst) = (book(), Instancer::new(Style::embedded(), (256.0, 256.0)));
    b.feed(
        &mut inst,
        [unit(1, 10.0, 0.1)],
        &[note(1, false, false)],
        clock(1),
    );
    assert!(!b.active());
    assert_eq!(inst.len(), 1);
    assert_eq!(b.dying_count(), 0);
}

#[test]
fn the_phase_is_a_fixed_hash_that_spreads_a_squad() {
    let phases: Vec<f32> = (0..64).map(|n| phase_fraction(id(n))).collect();
    assert!(phases.iter().all(|p| (0.0..1.0).contains(p)));
    let mut sorted = phases.clone();
    sorted.sort_by(f32::total_cmp);
    sorted.dedup();
    assert_eq!(sorted.len(), 64, "64 units, 64 different phases");
    // Fixed: the same id always gives the same phase, the generation changes it.
    assert_eq!(phase_fraction(id(7)), phase_fraction(id(7)));
    assert_ne!(
        phase_fraction(id(7)),
        phase_fraction(UnitId::from_parts(7, 1))
    );
    // Pinned values (the hash is part of what the screenshot shows).
    assert_eq!(phase_fraction(id(0)), 0.0);
    let k = |n| (phase_fraction(id(n)) * 16_777_216.0) as u32;
    assert_eq!((k(1), k(2), k(7)), (15_892_926, 16_763_360, 7_699_684));
    // A squad that starts walking together does not start in the same pose.
    let (mut b, mut inst) = (book(), instancer());
    b.feed(
        &mut inst,
        (1..=8).map(|n| unit(n, 10.0 + n as f32, 0.1)),
        &[],
        clock(1),
    );
    let offsets: Vec<u32> = (1..=8)
        .map(|n| (b.pose(id(n)).unwrap().base_offset * 1000.0) as u32)
        .collect();
    let mut distinct = offsets.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), 8, "{offsets:?}");
}

#[test]
fn the_clock_is_the_interpolation_clock_and_a_pause_holds_it() {
    let b = book();
    // Tick 10, half way: nine whole ticks and a half.
    assert!((b.clock_at(10, 0.5) - 9.5 * TICK).abs() < 1e-12);
    // No new tick while paused: alpha holds at 1, so the clock holds; and it is continuous with the
    // start of the next tick.
    assert_eq!(b.clock_at(10, 1.0), b.clock_at(10, 1.0));
    assert!((b.clock_at(10, 1.0) - b.clock_at(11, 0.0)).abs() < 1e-12);
    // A tick of 100 ms (half speed) doubles the clock a tick count gives.
    let slow = AnimBook::new(AnimLook::embedded(), 0.1);
    assert!((slow.clock_at(10, 0.5) - 9.5 * 0.1).abs() < 1e-12);
    // Before the first tick: zero, never negative.
    assert_eq!(b.clock_at(0, 0.0), 0.0);
}

#[test]
fn what_the_instancer_draws_follows_the_state() {
    let (mut b, mut inst) = (book(), instancer());
    b.feed(
        &mut inst,
        [unit(1, 10.0, 0.1), unit(2, 12.0, 0.0)],
        &[],
        clock(1),
    );
    let anims = drawn(&mut inst, &b, clock(1));
    assert_eq!(anims.len(), 2);
    assert_eq!(
        inst.stats().animated as usize,
        anims.len(),
        "the stats count the skinned instances"
    );
    // Walk starts at row 62, idle at row 1 (the clips of the trial rig, tests/unit_clips.rs).
    let mut starts: Vec<u32> = anims.iter().map(|a| a.start).collect();
    starts.sort_unstable();
    assert_eq!(starts, vec![1, 62]);
}
