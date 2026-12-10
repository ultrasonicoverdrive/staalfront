//! The state rules of `anim_book` (WP11.7e-2) on the trial rig, driven through the same functions the
//! game calls (`AnimBook::feed`, `on_fire`, the instancer's `build_frame`), CPU only.

use super::*;
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::glam::{Mat4, Vec3};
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
fn a_shape_with_its_own_stride_speed_walks_at_its_own_rate() {
    let rate_of = |strides: &[(u8, f32)], step: f32| {
        let (mut b, mut inst) = (book(), instancer());
        b.set_strides(strides.iter().copied());
        b.feed(&mut inst, [unit(1, 10.0, step)], &[], clock(1));
        b.pose(id(1)).unwrap().rate
    };
    // 0.0648 m in a 50 ms tick is 1.296 m/s: the stride speed of the generated rifleman, rate 1; with no
    // entry for the shape the same step is a slow walk of the trial rig (1.296 / 1.9).
    let own = [(RIG, 1.296)];
    assert!((rate_of(&own, 0.0648) - 1.0).abs() < 1e-2);
    assert!(
        (rate_of(&[], 0.0648) - 0.682).abs() < 1e-2,
        "{}",
        rate_of(&[], 0.0648)
    );
    // Another shape's entry does not touch this one.
    assert!((rate_of(&[(RIG + 1, 1.296)], 0.095) - 1.0).abs() < 1e-2);
    assert_eq!(book().stride_of(RIG), 1.9);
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

/// A shot of unit `shooter`, which stands `x` metres along the row the tests use (z 20 m).
fn shot(shooter: u32, x: f32) -> FxEvent {
    FxEvent {
        kind: FxKind::Fire { slot: 0 },
        shooter,
        pos: [x, 20.0],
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
    b.on_fire(&[shot(1, 10.0)], t0);
    // The moving shooter shows the shot, not the walk, for the clip's 0.5 s.
    assert_eq!(state(&b, 1, t0), AnimState::Fire);
    assert_eq!(state(&b, 1, t0 + 0.49), AnimState::Fire);
    assert_eq!(state(&b, 1, t0 + 0.5), AnimState::Walk);
    // Somebody else's shot, and a shot with no shooter, change nothing.
    assert_eq!(state(&b, 2, t0), AnimState::Idle);
    b.on_fire(&[shot(NO_SHOOTER, 12.0), shot(99, 12.0)], t0);
    assert_eq!(state(&b, 2, t0), AnimState::Idle);
    // A death event that carries a slot is not a shot.
    let death = FxEvent {
        kind: FxKind::Death {
            wreck: false,
            structure: false,
        },
        shooter: 2,
        pos: [12.0, 20.0],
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
    let dying = UnitId::from_parts(b.dying_base, DYING_GENERATION);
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
    // It is continuous with the start of the next tick.
    assert!((b.clock_at(10, 1.0) - b.clock_at(11, 0.0)).abs() < 1e-12);
    // Before the first tick: zero, never negative.
    assert_eq!(b.clock_at(0, 0.0), 0.0);
}

/// The clock of a frame as the runner makes it: the sim's `interpolation_alpha` of the newest
/// snapshot at wall time `now`, then `AnimBook::clock_at`.
fn frame_clock(b: &AnimBook, tick: u64, due: std::time::Instant, now: std::time::Instant) -> f64 {
    use crate::sim_snapshot::Pace;
    use crate::sim_thread::interpolation_alpha;
    let pace = Pace {
        due,
        step: std::time::Duration::ZERO,
        lag: std::time::Duration::ZERO,
    };
    let alpha = interpolation_alpha(now, &pace, std::time::Duration::from_millis(50));
    b.clock_at(tick, alpha)
}

#[test]
fn a_paused_game_holds_the_clock_and_so_every_clip() {
    use std::time::{Duration, Instant};
    let b = book();
    let due = Instant::now();
    // While ticks run the clock moves with wall time (30 ms of delay, then 50 ms a tick)...
    let mid = frame_clock(&b, 10, due, due + Duration::from_millis(55));
    assert!((mid - (9.0 + 0.5) * TICK).abs() < 1e-9, "{mid}");
    // ...and a paused game stops publishing ticks, so alpha is capped at 1: the clock is the same at
    // any later time, a second or a minute on.
    let held = frame_clock(&b, 10, due, due + Duration::from_millis(500));
    assert!((held - 10.0 * TICK).abs() < 1e-9, "{held}");
    assert_eq!(
        held,
        frame_clock(&b, 10, due, due + Duration::from_secs(60))
    );
    // A unit's clip is the same pose at both times: the walker is still, the clip not running.
    let (mut b, mut inst) = (book(), instancer());
    b.feed(&mut inst, [unit(1, 10.0, 0.1)], &[], clock(10));
    let pose = b.pose(id(1)).unwrap();
    let t1 = frame_clock(&b, 10, due, due + Duration::from_millis(500));
    let t2 = frame_clock(&b, 10, due, due + Duration::from_secs(60));
    assert_eq!(pose.resolve(t1, 0.5), pose.resolve(t2, 0.5));
    // The first tick after `start_paused` steps the clock back by one period (tick 0 at alpha 1,
    // then tick 1 at alpha 0); a base clip is held at its start meanwhile, never run backwards.
    assert!(b.clock_at(1, 0.0) < b.clock_at(0, 1.0));
    let began = AnimPose::idle(b.clock_at(0, 1.0), 0.25);
    assert_eq!(
        began.resolve(b.clock_at(1, 0.0), 0.5),
        (AnimState::Idle, 0.25)
    );
}

#[test]
fn with_no_skinned_model_the_book_reads_nothing() {
    // The default game: a rigid model set. The book stays inactive, reads no tick, tracks no unit,
    // and the instancer is handed the motions as before.
    let (mut b, mut inst) = (book(), Instancer::new(Style::embedded(), (256.0, 256.0)));
    for tick in 1..=3 {
        b.feed_deaths(&mut inst, [unit(1, 10.0, 0.1)], &[], clock(tick));
    }
    assert!(!b.active());
    assert_eq!(
        (b.ticks_read(), b.tracked_count(), b.dying_count()),
        (0, 0, 0)
    );
    assert_eq!(inst.len(), 1);
    b.on_fire(&[shot(1, 10.0)], 5.0);
    assert_eq!(b.tracked_count(), 0);
    let anims = drawn(&mut inst, &b, 5.0);
    assert!(anims.is_empty());
    assert_eq!(inst.stats().animated, 0);
    // The instancer knows the set is rigid and skips the clip bookkeeping per instance and part.
    assert!(!inst.any_skinned());
}

#[test]
fn a_death_note_for_a_unit_that_is_still_there_is_ignored() {
    let (mut b, mut inst) = (book(), instancer());
    b.feed(&mut inst, [unit(1, 10.0, 0.0)], &[], clock(1));
    // A stale or lossy note: the snapshot still has the unit.
    b.feed(
        &mut inst,
        [unit(1, 10.0, 0.0)],
        &[note(1, false, false)],
        clock(2),
    );
    assert_eq!(b.dying_count(), 0);
    assert_eq!(inst.len(), 1);
}

#[test]
fn a_slot_taken_by_a_newer_unit_is_not_the_old_one() {
    let (mut b, mut inst) = (book(), instancer());
    let newer = UnitId::from_parts(1, 1);
    b.feed(&mut inst, [unit(1, 10.0, 0.1)], &[], clock(1));
    assert!(b.pose(id(1)).is_some());
    b.feed(
        &mut inst,
        [unit(1, 10.0, 0.0).with_id(newer)],
        &[],
        clock(2),
    );
    assert!(b.pose(id(1)).is_none(), "the old unit's pose is gone");
    let p = b.pose(newer).expect("the newer unit has its own pose");
    assert_eq!(p.base, AnimState::Idle, "and does not inherit the walk");
    // A death note names a generation too: a note for the old one does not kill the newer.
    b.feed(&mut inst, [], &[note(1, false, false)], clock(3));
    assert_eq!(b.dying_count(), 0);
}

#[test]
fn a_shot_of_a_unit_that_is_not_seen_or_not_there_starts_nothing() {
    let (mut b, mut inst) = (book(), instancer());
    b.feed(&mut inst, [unit(1, 10.0, 0.0)], &[], clock(1));
    // The unit is out of sight (fog) for a tick: it is not in the motions, so not in the book.
    b.feed(&mut inst, [], &[], clock(2));
    b.on_fire(&[shot(1, 10.0)], 5.0);
    b.feed(&mut inst, [unit(1, 10.0, 0.0)], &[], clock(3));
    assert_eq!(b.pose(id(1)).unwrap().fire_since, None);
    // A shot from another player's unit of that slot, or from far away, is not this unit's.
    let other_player = FxEvent {
        player: 1,
        ..shot(1, 10.0)
    };
    b.on_fire(&[other_player, shot(1, 30.0)], 6.0);
    assert_eq!(b.pose(id(1)).unwrap().fire_since, None);
    b.on_fire(&[shot(1, 10.0)], 6.0);
    assert_eq!(b.pose(id(1)).unwrap().fire_since, Some(6.0));
}

/// A picture at clock `at`: the zoom `blend`, with the camera on the row the tests use.
fn build(
    inst: &mut Instancer,
    b: &AnimBook,
    blend: Blend,
    at: f64,
) -> (sf_render::InstanceStats, Mat4) {
    let cfg = CameraConfig {
        map_size: sf_render::glam::DVec2::new(256.0, 256.0),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, 640, 360);
    cam.set_zoom(1.0);
    cam.set_focus(sf_render::glam::DVec2::new(16.0, 20.0));
    let vp = cam.view_proj();
    let frustum = sf_render::Frustum::from_view_proj(vp);
    let view = FrameView::models_only(&frustum, 1.0).with_anim_clock(b, at);
    let stats = inst.build_frame(&FrameView { blend, ..view }, |_, _| 0.0);
    (stats, vp)
}

/// Unit 1 died where unit 2 now stands, so the corpse and a live unit overlap on the screen.
fn corpse_under_a_live_unit() -> (AnimBook, Instancer) {
    let (mut b, mut inst) = (book(), instancer());
    b.feed(&mut inst, [unit(1, 10.0, 0.0)], &[], clock(1));
    b.feed(
        &mut inst,
        [unit(2, 10.0, 0.0)],
        &[note(1, false, false)],
        clock(2),
    );
    assert_eq!(b.dying_count(), 1);
    (b, inst)
}

fn screen_of(vp: Mat4, p: Vec3) -> [f32; 2] {
    let c = vp.project_point3(p);
    [(c.x + 1.0) * 0.5 * 640.0, (1.0 - c.y) * 0.5 * 360.0]
}

#[test]
fn a_dying_unit_is_never_picked_highlighted_or_given_an_icon() {
    use sf_render::{PickQuery, RectQuery, ScreenRect};
    let (b, mut inst) = corpse_under_a_live_unit();
    let (stats, vp) = build(&mut inst, &b, Blend::MODELS, 2.0);
    assert_eq!(stats.models, 2, "the corpse is drawn");
    let at = screen_of(vp, Vec3::new(10.0, 0.9, 20.0));
    let dying = UnitId::from_parts(b.dying_base, DYING_GENERATION);
    // The click goes to the live unit, whichever is nearer.
    let query = PickQuery::new(at, vp, [640.0, 360.0]);
    let pick = inst.pick(&query).expect("the live unit is hit");
    assert_eq!(pick.id, id(2));
    // A drag over both selects the live unit only.
    let rect = ScreenRect {
        x0: at[0] - 40.0,
        y0: at[1] - 60.0,
        x1: at[0] + 40.0,
        y1: at[1] + 60.0,
    };
    let mut hits = Vec::new();
    inst.pick_rect(
        &RectQuery {
            rect,
            view_proj: vp,
            viewport: [640.0, 360.0],
        },
        &mut hits,
    );
    assert_eq!(hits, vec![id(2)]);
    assert!(!hits.contains(&dying));
    // With the corpse alone (the live unit gone), nothing can be picked at all.
    let (mut b2, mut inst2) = (book(), instancer());
    b2.feed(&mut inst2, [unit(1, 10.0, 0.0)], &[], clock(1));
    b2.feed(&mut inst2, [], &[note(1, false, false)], clock(2));
    let (_, vp) = build(&mut inst2, &b2, Blend::MODELS, 2.0);
    assert!(
        inst2
            .pick(&PickQuery::new(at, vp, [640.0, 360.0]))
            .is_none()
    );
}

#[test]
fn at_the_icon_zoom_a_dying_unit_has_no_icon_and_keeps_its_shadow_in_the_model_band() {
    let (b, mut inst) = corpse_under_a_live_unit();
    // Icons only: the live unit has its team icon, the corpse none (and no model to show).
    let (stats, _) = build(&mut inst, &b, Blend::ICONS, 2.0);
    assert_eq!(stats.icons, 1, "one icon, the live unit's");
    // Models only (the near band): no icons at all.
    let (stats, _) = build(&mut inst, &b, Blend::MODELS, 2.0);
    assert_eq!(stats.icons, 0);
    // The contact shadow stays under the corpse: it is still a body on the ground, and the shadow
    // is part of what grounds it (one decal per drawn model, the corpse's included).
    assert_eq!(stats.shadows, 2);
}

#[test]
fn the_dying_ids_follow_the_highest_slot_so_no_table_grows() {
    let (mut b, mut inst) = (book(), instancer());
    b.feed(
        &mut inst,
        [unit(5, 10.0, 0.0), unit(9, 12.0, 0.0)],
        &[],
        clock(1),
    );
    b.feed(
        &mut inst,
        [unit(9, 12.0, 0.0)],
        &[note(5, false, false)],
        clock(2),
    );
    // One past the highest slot of the tick, not a far-off number.
    assert_eq!(b.dying_base, 10);
    assert!(b.pose(UnitId::from_parts(10, DYING_GENERATION)).is_some());
    assert!(b.pose(UnitId::from_parts(11, DYING_GENERATION)).is_none());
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
    assert!(inst.any_skinned());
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
