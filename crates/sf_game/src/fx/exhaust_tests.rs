//! The exhaust of moving vehicles (WP11.8b), through the same `FxPlayer::frame_with` the game calls.

use super::tests::{Fixed, damaged_views, fixed, frame};
use super::*;
use sf_math::{Fx, Vec2};
use sf_render::FlatGround;

const FRAMES: u32 = 20;

/// The hit points of a light tank at full health: the damage smoke has nothing to say about it.
const FULL: u32 = 400;

/// `items` as views of owner 0 with the first `moving` of them having covered `step_milli` thousandths of a cell
/// (0.001 cell = 4 mm) along x in the last tick.
fn views_moving(items: &[(&str, i32, i32, u32)], moving: usize, step_milli: i64) -> SimSnapshot {
    let (mut views, table) = damaged_views(items);
    for v in views.iter_mut().take(moving) {
        v.prev_pos = Vec2::new(v.pos.x - Fx::from_ratio(step_milli, 1000), v.pos.y);
    }
    SimSnapshot::of_views(views, table)
}

/// One frame of `dt` seconds on the next tick of `snap` (a running sim: the snapshot's tick moves on).
fn step(p: &mut FxPlayer, snap: &mut SimSnapshot, anchors: &dyn Anchors, f: &FxFrame, dt: f32) {
    snap.set_tick_for_test(snap.tick().0 + 1);
    p.frame_with(snap, &FlatGround::default(), anchors, &FxFrame { dt, ..*f });
}

/// `FRAMES` frames of 0.1 s at `f` on a running sim; the puffs made in all.
fn run(p: &mut FxPlayer, snap: &mut SimSnapshot, anchors: &dyn Anchors, f: &FxFrame) -> u64 {
    for _ in 0..FRAMES {
        step(p, snap, anchors, f, 0.1);
    }
    p.counters().exhaust_puffs
}

fn player() -> FxPlayer {
    FxPlayer::embedded()
}

fn with(edit: impl Fn(&mut sf_data::effects::Exhaust)) -> FxPlayer {
    let mut effects = Effects::embedded();
    edit(&mut effects.exhaust);
    FxPlayer::new(effects, &UnitDefs::embedded()).unwrap()
}

/// A tank 0.1 cell (0.4 m) a tick is 8 m/s: it gives off puffs at the anchor, asked for by the shipped prefix, and
/// stops as soon as it does not move.
#[test]
fn a_moving_vehicle_with_the_anchor_puffs_and_a_standing_one_does_not() {
    let f = frame(1.0, 200.0);
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let mut p = player();
    let mut moving = views_moving(&[("light_tank", 3, 3, FULL)], 1, 100);
    let puffs = run(&mut p, &mut moving, &anchors, &f);
    // 6 a second for 2 seconds: 12 expected.
    assert!((6..=20).contains(&puffs), "{puffs} puffs while moving");
    assert_eq!(p.counters().exhaust_sources, 1);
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
    let mut standing = views_moving(&[("light_tank", 3, 3, FULL)], 0, 0);
    assert_eq!(run(&mut p, &mut standing, &anchors, &f), puffs);
    assert_eq!(p.counters().exhaust_sources, 0);
    assert_eq!(exhaust_asks(&anchors).len(), asked);
    // A creep under `min_speed_mps` (0.001 cell a tick = 0.08 m/s) counts as standing.
    let mut creeping = views_moving(&[("light_tank", 3, 3, FULL)], 1, 1);
    assert_eq!(run(&mut p, &mut creeping, &anchors, &f), puffs);
}

/// A model without the anchor (set v5 today) makes nothing even while it drives, and the anchor's place is not asked
/// for: the answer comes from `has_anchor`.
#[test]
fn a_model_without_the_anchor_gives_off_nothing() {
    let f = frame(1.0, 200.0);
    let mut p = player();
    let mut moving = views_moving(&[("light_tank", 3, 3, FULL)], 1, 100);
    assert_eq!(run(&mut p, &mut moving, &NoAnchors, &f), 0);
    let none = fixed(None);
    assert_eq!(run(&mut p, &mut moving, &none, &f), 0);
    assert!(none.asked.borrow().is_empty(), "no position was computed");
    assert_eq!(p.counters().exhaust_sources, 0);
}

/// The puff starts `lift_m` over the anchor, in the disc of `radius_m`.
#[test]
fn puffs_start_a_little_above_the_anchor() {
    // A tiny frame time and a huge rate: several puffs, hardly moved by the update of the same frame.
    let mut p = with(|x| x.per_second = 60_000.0);
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let mut moving = views_moving(&[("light_tank", 3, 3, FULL)], 1, 100);
    for _ in 0..40 {
        step(&mut p, &mut moving, &anchors, &frame(1.0, 200.0), 0.0001);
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

/// The zoom, exactly: 20 a second over frames of 0.1 s is 2 puffs a frame up close, 1 at the middle factor of
/// `effects.ron` (0.5), none from afar.
#[test]
fn exhaust_follows_the_zoom_like_the_rest() {
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let puffs = |weight: f32, reference_px: f32| {
        let mut p = with(|x| x.per_second = 20.0);
        let mut moving = views_moving(&[("light_tank", 3, 3, FULL)], 1, 100);
        run(&mut p, &mut moving, &anchors, &frame(weight, reference_px))
    };
    assert_eq!(Effects::embedded().limits.middle_factor, 0.5);
    assert_eq!(puffs(1.0, 200.0), 2 * u64::from(FRAMES));
    assert_eq!(puffs(1.0, 40.0), u64::from(FRAMES));
    assert_eq!(puffs(0.0, 4.0), 0);
}

/// A vehicle off the screen is skipped without a lookup.
#[test]
fn off_screen_vehicles_are_skipped_without_a_lookup() {
    let f = frame(1.0, 200.0);
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let mut p = player();
    let mut far = views_moving(&[("light_tank", 200, 200, FULL)], 1, 100);
    assert_eq!(run(&mut p, &mut far, &anchors, &f), 0);
    assert!(
        anchors.asked.borrow().is_empty(),
        "no lookup off the screen"
    );
}

/// Past `max_sources` the rest are counted and not looked up: four moving tanks, two sources, and the position is
/// asked for only twice.
#[test]
fn the_cap_is_checked_before_the_lookup() {
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let mut p = with(|x| x.max_sources = 2);
    let mut four = views_moving(
        &[
            ("light_tank", 3, 3, FULL),
            ("light_tank", 3, 4, FULL),
            ("light_tank", 4, 3, FULL),
            ("light_tank", 4, 4, FULL),
        ],
        4,
        100,
    );
    step(&mut p, &mut four, &anchors, &frame(1.0, 200.0), 0.1);
    let c = p.counters();
    assert_eq!((c.exhaust_sources, c.exhaust_sources_capped), (2, 2));
    assert_eq!(anchors.asked.borrow().len(), 2, "two lookups, not four");
}

/// A paused game keeps the last tick's step on its vehicles: they puff for `still_after_s` of frames and then stop,
/// and start again when the tick moves on.
#[test]
fn a_paused_game_makes_no_exhaust() {
    let anchors = fixed(Some([12.0, 1.0, 12.0]));
    let mut p = with(|x| x.per_second = 20.0);
    let f = frame(1.0, 200.0);
    let mut snap = views_moving(&[("light_tank", 3, 3, FULL)], 1, 100);
    // Running: 2 puffs a frame.
    for _ in 0..5 {
        step(&mut p, &mut snap, &anchors, &f, 0.1);
    }
    assert_eq!(p.counters().exhaust_puffs, 10);
    // Paused: the same tick, frames of 0.05 s. The first one that lets the still time pass 0.3 s is the end.
    for _ in 0..40 {
        p.frame_with(
            &snap,
            &FlatGround::default(),
            &anchors,
            &FxFrame { dt: 0.05, ..f },
        );
    }
    let paused = p.counters().exhaust_puffs;
    assert!(
        paused <= 10 + 7,
        "{paused} puffs: more than 0.3 s of paused frames made"
    );
    assert!(paused < 10 + 40, "it stopped");
    let before = p.counters().exhaust_puffs;
    for _ in 0..10 {
        p.frame_with(
            &snap,
            &FlatGround::default(),
            &anchors,
            &FxFrame { dt: 0.05, ..f },
        );
    }
    assert_eq!(p.counters().exhaust_puffs, before, "still stopped");
    // The sim runs again: puffs come back.
    step(&mut p, &mut snap, &anchors, &f, 0.1);
    assert_eq!(p.counters().exhaust_puffs, before + 2);
}

/// A vehicle the local player does not see (fog) makes no puff, one it sees does. A world with vision rules, a scout
/// of the local player and an enemy tank that has moved.
#[test]
fn a_fogged_moving_vehicle_makes_no_exhaust() {
    use sf_sim::{Command, PlayerId, World, WorldConfig};
    let defs = UnitDefs::embedded();
    let world_with = |scout: (i32, i32)| {
        let world = World::new(WorldConfig::new(1).with_map_size(64, 64))
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
        let mut world = crate::playfield::with_vision(world, &defs);
        let mid = |c: i32| Fx::from_int(c) + Fx::HALF;
        for (role, owner, (x, y)) in [("scout", 0, scout), ("light_tank", 1, (3, 3))] {
            world
                .schedule(
                    world.tick(),
                    PlayerId(0),
                    Command::SpawnUnit {
                        kind: sf_sim::Kind(defs.kind_of(role).unwrap()),
                        pos: Vec2::new(mid(x), mid(y)),
                        owner: PlayerId(owner),
                    },
                )
                .unwrap();
        }
        world.step();
        world.step();
        let mut snap = SimSnapshot::capture(&world);
        // The enemy tank (owner 1) has moved 0.1 cell in the last tick.
        for v in snap.views_mut_for_test() {
            if v.owner.0 == 1 {
                v.prev_pos = Vec2::new(v.pos.x - Fx::from_ratio(100, 1000), v.pos.y);
            }
        }
        snap
    };
    let anchors = fixed(Some([14.0, 1.0, 14.0]));
    let f = frame(1.0, 200.0);
    // The scout beside it sees it: it puffs.
    let mut p = player();
    let mut seen = world_with((3, 4));
    let tank = seen.views().iter().position(|v| v.owner.0 == 1).unwrap();
    assert!(seen.view_shown(tank), "the scout sees the tank");
    assert!(run(&mut p, &mut seen, &anchors, &f) > 0);
    // The scout across the map does not: no puff, no lookup.
    let mut p = player();
    let asked = anchors.asked.borrow().len();
    let mut hidden = world_with((50, 50));
    let tank = hidden.views().iter().position(|v| v.owner.0 == 1).unwrap();
    assert!(!hidden.view_shown(tank), "the tank is in the fog");
    assert_eq!(run(&mut p, &mut hidden, &anchors, &f), 0);
    assert_eq!(
        anchors.asked.borrow().len(),
        asked,
        "no lookup for the fogged tank"
    );
}

/// End to end, through the real `DrawnAnchors` and `Instancer`: a model with an `fx_exhaust` node on its hull gets
/// its puffs at that node as drawn (hull offset, lift), a moving model without one gets none, and a standing one
/// with it gets none.
#[test]
fn a_model_with_an_exhaust_node_puffs_at_the_drawn_node() {
    use sf_render::glb::writer::{self, Node, Scene};
    use sf_render::glb::{AxisConvention, DEFAULT_SWITCH_PX, load_glb, model_set};
    use sf_render::{Instancer, Motion, Style, UnitId};
    let quad = || {
        writer::box_faces([0.0; 3], [1.0; 3], [0; 6])
            .into_iter()
            .next()
            .unwrap()
    };
    let node = |name: &str, translation: [f32; 3], prim| Node {
        name: name.into(),
        translation,
        prim,
        ..Node::default()
    };
    let tank = |exhaust: bool| {
        let mut nodes = vec![
            node("tank_LOD0", [0.0; 3], None),
            node("hull_LOD0", [0.0; 3], Some(quad())),
        ];
        nodes[0].children = vec![1];
        if exhaust {
            nodes.push(node("fx_exhaust_LOD0", [-1.5, 0.8, 0.0], None));
            nodes[1].children = vec![2];
        }
        let scene = Scene {
            materials: vec![("steel".into(), writer::STEEL)],
            nodes,
            roots: vec![0],
            version: "2.0".into(),
            ..Scene::default()
        };
        load_glb(&writer::write(&scene), &AxisConvention::ENGINE).unwrap()
    };
    // Shape 0 has the node, shape 1 does not.
    let mut inst = Instancer::new(Style::embedded(), (64.0, 64.0));
    inst.set_models(model_set(&[tank(true), tank(false)], &DEFAULT_SWITCH_PX).unwrap());
    // Two tanks of the snapshot, slots 0 and 1, both moving 0.1 cell a tick; slot 0 draws shape 0.
    let mut snap = views_moving(
        &[("light_tank", 3, 3, FULL), ("light_tank", 3, 6, FULL)],
        2,
        100,
    );
    let motions: Vec<_> = snap
        .views()
        .iter()
        .enumerate()
        .map(|(i, v)| {
            Motion::from_fixed(i as u16, 0, v.prev_pos, v.pos, v.prev_facing, v.facing)
                .with_id(UnitId::from_parts(v.id.index(), v.id.generation()))
        })
        .collect();
    inst.update_tick(motions);
    let ground = FlatGround::default();
    let drawn = DrawnAnchors {
        instancer: &inst,
        ground: &ground,
        first_wreck_slot: 2,
    };
    assert!(drawn.has_anchor(0, "fx_exhaust") && !drawn.has_anchor(1, "fx_exhaust"));
    let f = frame(1.0, 200.0);
    let want = drawn
        .anchor(0, "fx_exhaust", 0, f.alpha)
        .expect("the node of shape 0");
    let mut p = with(|x| x.per_second = 20.0);
    let puffs = run(&mut p, &mut snap, &drawn, &f);
    // Slot 0 only, two a frame.
    assert_eq!(puffs, 2 * u64::from(FRAMES));
    assert_eq!(p.counters().exhaust_sources, 1);
    // The node is 1.5 m behind the unit's middle and 0.8 m up: the hull faces +x.
    let [x0, _, z0] = want;
    let unit = vec2_cells_to_metres(snap.views()[0].pos);
    assert!(
        (x0 - (unit[0] - 1.5)).abs() < 0.5
            && (z0 - unit[1]).abs() < 0.5
            && (want[1] - 0.8).abs() < 1e-3,
        "{want:?} from the unit at {unit:?}"
    );
    // The puffs are around that point (young ones, in the last frame), not at the other tank.
    let near = p
        .pool
        .positions()
        .filter(|q| (q[0] - x0).hypot(q[2] - z0) < 1.0)
        .count();
    assert!(
        near > 0 && near == p.pool.positions().count(),
        "{near} near of {}",
        p.pool.positions().count()
    );
}
