//! The pose of a wreck (WP11.12n-4): its turret, guns and anchors are drawn where the pose says, on the ground under
//! them; a wreck never aims, recoils or turns its gear; the tile that is culled holds the turret beside the hull; and
//! what lives is drawn as before. CPU only.

use super::*;
use crate::glb::{self, AxisConvention, LoadedModel};
use glam::Quat;
use sf_math::render_bridge::metres_to_cells;

fn file(path: &str) -> LoadedModel {
    let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    glb::load_glb_file(&assets.join(path), &AxisConvention::ENGINE).unwrap()
}

/// Shape 0: the burnt-out heavy tank; shape 1: the living one; shape 2: the probe with gear data.
fn instancer() -> Instancer {
    let models = [
        file("set_v6/meridian_wreck_heavy_tank.glb"),
        file("set_v6/meridian_heavy_tank.glb"),
        glb::load_glb(&crate::gear::probe::tank().glb(), &AxisConvention::ENGINE).unwrap(),
    ];
    let mut inst = Instancer::new(Style::embedded(), (256.0, 256.0));
    inst.set_models(glb::model_set(&models, &glb::DEFAULT_SWITCH_PX).unwrap());
    inst.set_height_range(0.0, 0.0);
    inst
}

fn unit(shape: u16, slot: u32, at: (f32, f32)) -> Motion {
    let p = Vec2::new(metres_to_cells(at.0), metres_to_cells(at.1));
    Motion::from_fixed(shape, 0, p, p, Facing::new(40), Facing::new(40))
        .with_id(UnitId::from_parts(slot, 0))
}

fn beside() -> WreckPose {
    WreckPose {
        shift: Vec3::new(0.4, -1.2, 3.1),
        turn: Quat::from_axis_angle(Vec3::X, 0.6) * Quat::from_rotation_y(-0.3),
        barrel_pitch: -0.1,
        grounded: true,
    }
}

/// Every box the frustum is asked about is in it: the view straight down on all of the map.
fn whole_map() -> Frustum {
    let up = Vec3::NEG_Z;
    let view = glam::camera::rh::view::look_at_mat4(
        Vec3::new(128.0, 500.0, 128.0),
        Vec3::new(128.0, 0.0, 128.0),
        up,
    );
    let proj =
        glam::camera::rh::proj::directx::orthographic(-140.0, 140.0, -140.0, 140.0, 1.0, 900.0);
    Frustum::from_view_proj(proj * view)
}

/// The drawn matrices of the parts of `shape` at the finest level, first instance of each.
fn drawn(inst: &Instancer, shape: u16) -> Vec<Mat4> {
    let parts = inst.models().model(shape).parts(0);
    let one = |p: &RigPart| Mat4::from_cols_array_2d(&inst.mesh_instances(p.mesh)[0].model);
    parts.iter().map(one).collect()
}

/// Caught: the shift or the turn dropped, in the other order or taken in the world; the guns not following; the anchor
/// at the ring; the ground under the hull instead of under the turret; the hull moved along.
#[test]
fn the_turret_the_guns_and_the_anchors_of_a_wreck_are_where_its_pose_says() {
    let mut inst = instancer();
    let ground = |x: f32, z: f32| 0.05 * x - 0.08 * z;
    let pose = beside();
    inst.update_tick([unit(0, 5, (60.0, 80.0)).with_wreck(pose)]);
    for grow in [1.0, 1.5] {
        let map = whole_map();
        let view = FrameView::models_only(&map, 0.0).with_model_scale(grow);
        inst.build_frame(&view, ground);
        let got = drawn(&inst, 0);
        let (s, c) = (40.0 * TAU / 256.0).sin_cos();
        let world = |p: Vec3, y: f32| {
            let p = p * grow;
            Vec3::new(60.0 + c * p.x - s * p.z, y + p.y, 80.0 + s * p.x + c * p.z)
        };
        let ring = Vec3::new(-0.3, 1.55, 0.0);
        let under_hull = ground(60.0, 80.0);
        let origin = world(ring + pose.shift, 0.0);
        let under_turret = ground(origin.x, origin.z);
        assert!((under_turret - under_hull).abs() > 0.1, "the ground slopes");
        let on_turret = |p: Vec3| world(ring + pose.shift + pose.turn * p, under_turret);
        let pivot = Vec3::new(1.7, 0.45, 0.0);
        let on_guns = |p: Vec3| on_turret(pivot + Quat::from_rotation_z(pose.barrel_pitch) * p);
        for p in [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z] {
            let near = |a: Vec3, b: Vec3, what: &str| {
                assert!((a - b).length() < 2e-3, "{what} at x{grow}: {a} not {b}");
            };
            near(got[0].transform_point3(p), world(p, under_hull), "hull");
            near(got[1].transform_point3(p), on_turret(p), "turret");
            near(got[2].transform_point3(p), on_guns(p), "guns");
        }
        let fire = inst.anchor_world(5, "fx_fire_turret", 0, 0.0, ground);
        let fire = Vec3::from(fire.expect("the turret burns"));
        let want = on_turret(Vec3::new(-0.25, 1.16, 0.26));
        assert!((fire - want).length() < 2e-3, "fire at {fire} not {want}");
        let engine = inst.anchor_world(5, "fx_fire_engine", 0, 0.0, ground);
        let engine = Vec3::from(engine.expect("the engine burns"));
        let want = world(Vec3::new(-2.42, 1.4, 0.0), under_hull);
        assert!((engine - want).length() < 2e-3, "{engine} not {want}");
    }
}

/// The muzzles too, on a model that has them. Caught: `anchor_world` posing a wreck as a living unit.
#[test]
fn the_muzzle_of_a_wreck_follows_its_turret() {
    let mut inst = instancer();
    let muzzle = |inst: &mut Instancer, pose| {
        inst.update_tick([unit(1, 5, (60.0, 80.0)).with_wreck(pose)]);
        inst.anchor_world(5, "muzzle", 0, 0.0, |_, _| 0.0).unwrap()
    };
    let rest = Vec3::from(muzzle(&mut inst, WreckPose::REST));
    let moved = Vec3::from(muzzle(&mut inst, beside()));
    assert!((moved - rest).length() > 2.0, "{moved} from {rest}");
    let on_the_guns = |inst: &mut Instancer| {
        inst.build(&whole_map(), 0.0, |_, _| 0.0);
        drawn(inst, 1)[2]
    };
    let at = on_the_guns(&mut inst).inverse().transform_point3(moved);
    muzzle(&mut inst, WreckPose::REST);
    let was = on_the_guns(&mut inst).inverse().transform_point3(rest);
    assert!((at - was).length() < 1e-3, "{at} on the guns, was {was}");
}

/// Caught: a wreck that takes the aim, the recoil or the phases its slot had.
#[test]
fn a_wreck_never_aims_recoils_or_turns_its_gear() {
    let mut inst = instancer();
    inst.update_tick([unit(2, 5, (60.0, 80.0)).with_wreck(WreckPose::REST)]);
    inst.build(&whole_map(), 0.0, |_, _| 0.0);
    let rest = drawn(&inst, 2);
    inst.set_aim(Some([200.0, 10.0]));
    inst.set_recoils([(5, 0.4)]);
    inst.set_gear_phases([GearPhase {
        slot: 5,
        generation: 0,
        prev: [0.3; 3],
        cur: [0.3; 3],
    }]);
    inst.build(&whole_map(), 0.0, |_, _| 0.0);
    assert_eq!(drawn(&inst, 2), rest);
    // The same slot alive does all three.
    inst.update_tick([unit(2, 5, (60.0, 80.0))]);
    inst.build(&whole_map(), 0.0, |_, _| 0.0);
    let alive = drawn(&inst, 2);
    assert_ne!(alive[1], rest[1], "aims");
    assert_ne!(alive[2], rest[2], "recoils");
    assert_ne!(alive[0], rest[0], "turns its gear");
}

/// Caught: a wreck path that runs for the living, or a pose at rest that is not the model as authored.
#[test]
fn a_living_unit_is_drawn_to_the_bit_as_without_wrecks() {
    let mut inst = instancer();
    let tank = unit(1, 1, (60.0, 80.0))
        .with_turret(Facing::new(64), Facing::new(96))
        .with_barrel_pitch(0.2);
    let bits = |all: Vec<Mat4>| -> Vec<[u32; 16]> {
        let of = |m: Mat4| m.to_cols_array().map(f32::to_bits);
        all.into_iter().map(of).collect()
    };
    let ground = |x: f32, z: f32| 0.05 * x + 0.02 * z;
    inst.update_tick([tank]);
    inst.build(&whole_map(), 0.4, ground);
    let alone = bits(drawn(&inst, 1));
    // The formula it was drawn by before there were wreck poses.
    let ([x, z], steps) = tank.at(0.4);
    let hull = Mat4::from_cols_array_2d(&model_matrix(x, ground(x, z), z, steps, [1.0; 3]));
    let parts = inst.models().model(1).parts(0);
    let yaw = tank.turret_yaw(0.4).unwrap();
    let turret = hull * parts[0].rest * parts[1].rest * Mat4::from_rotation_y(-yaw);
    let slide = Mat4::from_translation(Vec3::new(-0.0, 0.0, 0.0));
    let guns = turret * parts[2].rest * (Mat4::from_rotation_z(0.2) * slide);
    assert_eq!(alone, bits(vec![hull * parts[0].rest, turret, guns]));
    let wreck = unit(0, 9, (66.0, 80.0)).with_wreck(beside());
    inst.update_tick([tank, wreck]);
    inst.build(&whole_map(), 0.4, ground);
    assert_eq!(bits(drawn(&inst, 1)), alone);
}

/// The box a tile is culled by holds every vertex of a turret that lies far beside its hull, at the true size and
/// drawn larger, and is not a millimetre wider without one. Caught: the shift left out of the box or of its growth;
/// a box that grows for everybody.
#[test]
fn the_culled_box_holds_the_turret_beside_the_hull() {
    let far = WreckPose {
        shift: Vec3::new(0.0, -1.2, 9.0),
        ..beside()
    };
    let at = (60.0, 80.0);
    let boxes = |inst: &Instancer| -> Vec<Aabb> {
        let full = |t: &usize| inst.tile_start[*t] != inst.tile_start[*t + 1];
        let all = 0..inst.tile_boxes.len();
        all.filter(full).map(|t| inst.tile_boxes[t]).collect()
    };
    let mut inst = instancer();
    inst.update_tick([unit(0, 5, at)]);
    let plain = boxes(&inst);
    inst.update_tick([unit(0, 5, at).with_wreck(WreckPose::REST)]);
    assert_eq!(boxes(&inst), plain, "a turret on its ring needs no more");
    inst.update_tick([unit(0, 5, at).with_wreck(far)]);
    let wide = boxes(&inst);
    let model = file("set_v6/meridian_wreck_heavy_tank.glb");
    let mut outside_plain = 0;
    for grow in [1.0, 2.0] {
        let map = whole_map();
        let view = FrameView::models_only(&map, 0.0).with_model_scale(grow);
        inst.build_frame(&view, |_, _| 0.0);
        let world = drawn(&inst, 0);
        // As `build_lists` grows the box; `a_wreck_is_drawn_while_only_its_turret_is_in_view` goes through it.
        let more = (grow - 1.0) * (inst.footprint.max(inst.tallest) + inst.wreck_reach);
        for (part, m) in model.levels[0].parts.iter().zip(&world) {
            for v in &part.mesh.vertices {
                let p = m.transform_point3(Vec3::from(v.position));
                let within = |b: &Aabb, more: f32| {
                    (b.min.x - more..=b.max.x + more).contains(&p.x)
                        && (b.min.z - more..=b.max.z + more).contains(&p.z)
                };
                assert!(within(&wide[0], more), "{p} at x{grow} outside");
                outside_plain += usize::from(grow == 1.0 && !within(&plain[0], 0.0));
            }
        }
    }
    assert!(outside_plain > 100, "the old box would not have done");
}

/// A narrow view on the turret alone still draws the wreck, at the true size and at twice that. Caught: the growth of
/// the box in `build_lists` without the shift.
#[test]
fn a_wreck_is_drawn_while_only_its_turret_is_in_view() {
    let mut inst = instancer();
    let pose = WreckPose {
        shift: Vec3::new(0.0, -1.2, 40.0),
        ..beside()
    };
    let wreck = unit(0, 5, (100.0, 100.0)).with_wreck(pose);
    inst.update_tick([wreck]);
    for grow in [1.0, 2.0] {
        let map = whole_map();
        let view = FrameView::models_only(&map, 0.0).with_model_scale(grow);
        inst.build_frame(&view, |_, _| 0.0);
        let at = drawn(&inst, 0)[1].transform_point3(Vec3::ZERO);
        let up = Vec3::NEG_Z;
        let look = glam::camera::rh::view::look_at_mat4(at + Vec3::Y * 50.0, at, up);
        let lens = glam::camera::rh::proj::directx::orthographic(-1.0, 1.0, -1.0, 1.0, 1.0, 90.0);
        let narrow = Frustum::from_view_proj(lens * look);
        let view = FrameView::models_only(&narrow, 0.0).with_model_scale(grow);
        assert_eq!(inst.build_frame(&view, |_, _| 0.0).visible, 1, "x{grow}");
    }
}
