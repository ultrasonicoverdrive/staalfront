//! The running-gear phases in the instances (WP11.11o): the instancer writes a unit's phases into the bottom
//! row of the instances of the meshes that carry gear data, interpolated with `alpha` and divided by the size
//! the model is drawn at, and into no other instance. CPU only.

use super::*;
use crate::gear::probe;
use crate::glb::{self, AxisConvention, LoadedPack};
use crate::icons::IconId;
use sf_math::render_bridge::metres_to_cells;

const W: f32 = 1280.0;
const H: f32 = 720.0;

/// The probe tank (shape 0, gear on its hull) and the probe truck (shape 1).
fn pack() -> LoadedPack {
    let models: Vec<_> = [probe::tank(), probe::truck()]
        .iter()
        .map(|m| glb::load_glb(&m.glb(), &AxisConvention::ENGINE).unwrap())
        .collect();
    let set = glb::model_set(&models, &glb::DEFAULT_SWITCH_PX).unwrap();
    LoadedPack {
        icons: vec![IconId(0); models.len()],
        models,
        set,
    }
}

fn unit(shape: u16, id: u32, at: (f32, f32)) -> Motion {
    let p = Vec2::new(metres_to_cells(at.0), metres_to_cells(at.1));
    Motion::from_fixed(shape, 0, p, p, Facing::new(0), Facing::new(0))
        .with_id(UnitId::from_parts(id, 0))
}

fn instancer(motions: &[Motion]) -> Instancer {
    let pack = pack();
    let style = pack.style(&Style::embedded()).unwrap();
    let mut inst = Instancer::new(Style::embedded(), (256.0, 256.0));
    inst.set_style_and_models(style, pack.set);
    inst.set_height_range(0.0, 30.0);
    inst.update_tick(motions.iter().copied());
    inst
}

fn build(inst: &mut Instancer, alpha: f32, model_scale: f32) {
    let cfg = CameraConfig {
        map_size: DVec2::new(256.0, 256.0),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, W as u32, H as u32);
    cam.set_zoom(0.9);
    cam.set_focus(DVec2::new(20.0, 20.0));
    let vp = cam.view_proj();
    let frustum = Frustum::from_view_proj(vp);
    let eye = EyeView::from_view_proj(vp, H);
    let view =
        FrameView::new(&frustum, alpha, eye, Blend::MODELS, 1.0).with_model_scale(model_scale);
    inst.build_frame(&view, |_, _| 0.0);
}

use crate::camera::{Camera, CameraConfig, DVec2};

/// The bottom row of every instance of every mesh of the model set: (w of column 0, 1, 2, 3).
fn bottom_rows(inst: &Instancer, has_gear: bool) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    for mesh in 0..inst.models().mesh_count() {
        let id = MeshId(mesh as u16);
        if inst.models().mesh_has_gear(id) != has_gear {
            continue;
        }
        for i in inst.mesh_instances(id) {
            out.push([i.model[0][3], i.model[1][3], i.model[2][3], i.model[3][3]]);
        }
    }
    out
}

fn phases(slot: u32, prev: [f32; 3], cur: [f32; 3]) -> GearPhase {
    GearPhase {
        slot,
        generation: 0,
        prev,
        cur,
    }
}

#[test]
fn the_probe_tank_hull_is_the_gear_mesh_and_the_turret_is_not() {
    let inst = instancer(&[unit(0, 1, (20.0, 20.0))]);
    let set = inst.models();
    let gear: Vec<usize> = (0..set.mesh_count())
        .filter(|&m| set.mesh_has_gear(MeshId(m as u16)))
        .collect();
    // One hull per model (the tank's and the truck's), at one level each.
    assert_eq!(gear.len(), 2, "{gear:?}");
    assert!(inst.shape_has_gear(0) && inst.shape_has_gear(1));
}

/// The phases of a unit reach the instances of its gear mesh, interpolated between the ticks, and only those.
#[test]
fn the_phases_reach_the_gear_mesh_interpolated_and_no_other_instance() {
    let mut inst = instancer(&[unit(0, 7, (20.0, 20.0)), unit(1, 9, (24.0, 20.0))]);
    inst.set_gear_phases([
        phases(7, [1.0, 2.0, 0.0], [3.0, 4.0, 1.0]),
        phases(9, [0.0; 3], [0.5, 0.5, 0.0]),
    ]);
    // The drawn size along the facing is the model's own (scale 1): no division.
    build(&mut inst, 0.5, 1.0);
    let rows = bottom_rows(&inst, true);
    assert_eq!(rows.len(), 2, "one gear instance per unit");
    // Unit 7 (the tank): halfway between the ticks. Unit 9 (the truck): a quarter... halfway too.
    assert!(rows.contains(&[2.0, 3.0, 0.5, 1.0]), "{rows:?}");
    assert!(rows.contains(&[0.25, 0.25, 0.0, 1.0]), "{rows:?}");
    // A non-gear instance (the turret and barrel of the tank) has the bottom row (0, 0, 0, 1).
    let others = bottom_rows(&inst, false);
    assert!(!others.is_empty(), "the tank has a turret and a barrel");
    assert!(
        others.iter().all(|r| *r == [0.0, 0.0, 0.0, 1.0]),
        "{others:?}"
    );
    // alpha 0 and 1 are the two ticks exactly.
    build(&mut inst, 0.0, 1.0);
    assert!(bottom_rows(&inst, true).contains(&[1.0, 2.0, 0.0, 1.0]));
    build(&mut inst, 1.0, 1.0);
    assert!(bottom_rows(&inst, true).contains(&[3.0, 4.0, 1.0, 1.0]));
}

/// A unit with no phases, and every unit while the list is empty, has the bottom row (0, 0, 0, 1).
#[test]
fn a_unit_without_phases_has_phase_0() {
    let mut inst = instancer(&[unit(0, 7, (20.0, 20.0))]);
    build(&mut inst, 1.0, 1.0);
    assert!(
        bottom_rows(&inst, true)
            .iter()
            .all(|r| *r == [0.0, 0.0, 0.0, 1.0])
    );
    inst.set_gear_phases([phases(8, [1.0; 3], [1.0; 3])]);
    build(&mut inst, 1.0, 1.0);
    assert!(
        bottom_rows(&inst, true)
            .iter()
            .all(|r| *r == [0.0, 0.0, 0.0, 1.0]),
        "slot 8 is not the unit"
    );
    inst.set_gear_phases([phases(7, [1.0; 3], [1.0; 3])]);
    build(&mut inst, 1.0, 1.0);
    assert_eq!(bottom_rows(&inst, true), [[1.0, 1.0, 1.0, 1.0]]);
    inst.set_gear_phases([]);
    build(&mut inst, 1.0, 1.0);
    assert!(
        bottom_rows(&inst, true)
            .iter()
            .all(|r| *r == [0.0, 0.0, 0.0, 1.0])
    );
}

/// A model drawn twice as large turns its wheels half as fast: each tick's step is divided by the
/// scale it is drawn at, and the phase it has driven so far is kept.
#[test]
fn a_model_drawn_larger_runs_its_gear_slower() {
    let mut inst = instancer(&[unit(0, 7, (20.0, 20.0))]);
    // Seen first: its phases as they are. Then 4 m in a tick drawn at scale 2: 2 m of the model.
    inst.set_gear_phases([phases(7, [0.0; 3], [0.0; 3])]);
    build(&mut inst, 1.0, 2.0);
    inst.set_gear_phases([phases(7, [0.0; 3], [4.0; 3])]);
    build(&mut inst, 0.5, 2.0);
    assert_eq!(bottom_rows(&inst, true), [[1.0, 1.0, 1.0, 1.0]]);
    build(&mut inst, 1.0, 2.0);
    assert_eq!(bottom_rows(&inst, true), [[2.0, 2.0, 2.0, 1.0]]);
    // The next 4 m drawn at scale 1: 4 m more, from the 2 m reached.
    inst.set_gear_phases([phases(7, [4.0; 3], [8.0; 3])]);
    build(&mut inst, 0.0, 1.0);
    assert_eq!(bottom_rows(&inst, true), [[2.0, 2.0, 2.0, 1.0]]);
    build(&mut inst, 1.0, 1.0);
    assert_eq!(bottom_rows(&inst, true), [[6.0, 6.0, 6.0, 1.0]]);
}

/// Zooming never turns the wheels of a parked vehicle (sweep fix of WP11.11o): its phases stand still
/// over the ticks, and the drawn scale running over the camera's whole range leaves them as they are.
#[test]
fn zooming_does_not_turn_the_gear_of_a_parked_vehicle() {
    let mut inst = instancer(&[unit(0, 7, (20.0, 20.0))]);
    // It drove 4 m at scale 1, then parks.
    inst.set_gear_phases([phases(7, [0.0; 3], [4.0; 3])]);
    build(&mut inst, 1.0, 1.0);
    inst.set_gear_phases([phases(7, [4.0; 3], [4.0; 3])]);
    let parked = [[4.0, 4.0, 4.0, 1.0]];
    for scale in [1.0, 0.45, 0.8, 1.6, 2.5, 1.0] {
        for alpha in [0.0, 0.5, 1.0] {
            build(&mut inst, alpha, scale);
            assert_eq!(
                bottom_rows(&inst, true),
                parked,
                "scale {scale}, alpha {alpha}"
            );
        }
        // A new tick in which it still stands.
        inst.set_gear_phases([phases(7, [4.0; 3], [4.0; 3])]);
    }
}

/// A level coarser than `gear_max_lod` stands still.
#[test]
fn a_level_beyond_max_lod_gets_no_phases() {
    let mut inst = instancer(&[unit(0, 7, (20.0, 20.0))]);
    inst.set_gear_phases([phases(7, [4.0; 3], [4.0; 3])]);
    // The chain of each probe model has a single level (0): max_lod 0 still animates it, and the check is
    // made on the level number; with a limit below the level there is nothing to animate.
    inst.set_gear_max_lod(0);
    build(&mut inst, 1.0, 1.0);
    assert_eq!(bottom_rows(&inst, true), [[4.0, 4.0, 4.0, 1.0]]);
    // The lookup itself, at levels 1 and 2 with a limit of 0 and 1.
    let mesh = (0..inst.models().mesh_count())
        .map(|m| MeshId(m as u16))
        .find(|&m| inst.models().mesh_has_gear(m))
        .unwrap();
    let id = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for (limit, level, moves) in [(1, 1, true), (1, 2, false), (0, 1, false), (2, 2, true)] {
        inst.set_gear_max_lod(limit);
        let m = inst.with_gear(id, mesh, level, 7, 1.0, 1.0);
        assert_eq!(m[0][3] == 4.0, moves, "limit {limit}, level {level}");
    }
}

#[test]
fn a_step_of_a_motion_is_the_distance_along_the_facing_and_the_turn() {
    let metres = |x: f32, z: f32| Vec2::new(metres_to_cells(x), metres_to_cells(z));
    let step = |from: (f32, f32), to: (f32, f32), f0: u8, f1: u8| {
        Motion::from_fixed(
            0,
            0,
            metres(from.0, from.1),
            metres(to.0, to.1),
            Facing::new(f0),
            Facing::new(f1),
        )
        .gear_step()
    };
    // Facing +X (0), two metres along it: forward.
    let (d, t) = step((10.0, 10.0), (12.0, 10.0), 0, 0);
    assert!((d - 2.0).abs() < 1e-3 && t == 0.0, "{d} {t}");
    // The same move facing -X (128): backwards.
    let (d, _) = step((10.0, 10.0), (12.0, 10.0), 128, 128);
    assert!((d + 2.0).abs() < 1e-3, "{d}");
    // Facing +Z (64) and moving along +Z: forward; sideways is nothing.
    let (d, _) = step((10.0, 10.0), (10.0, 11.0), 64, 64);
    assert!((d - 1.0).abs() < 1e-3, "{d}");
    let (d, _) = step((10.0, 10.0), (11.0, 10.0), 64, 64);
    assert!(d.abs() < 1e-3, "{d}");
    // A turn on the spot of 16 steps (a 16th of a turn) towards +Z: positive, to the right.
    let (d, t) = step((10.0, 10.0), (10.0, 10.0), 0, 16);
    assert_eq!(d, 0.0);
    assert!((t - std::f32::consts::TAU / 16.0).abs() < 1e-5, "{t}");
    // The other way, across the wrap 255 -> 1: two steps back... of a turn the short way round.
    let (_, t) = step((10.0, 10.0), (10.0, 10.0), 1, 255);
    assert!(
        (t + 2.0 * std::f32::consts::TAU / 256.0).abs() < 1e-5,
        "{t}"
    );
}

/// A new unit in a reused slot (another generation) starts at its own phases, not at the drawn
/// phases of the dead unit that held the slot before (join J2, sweep D2).
#[test]
fn a_reused_slot_does_not_inherit_the_dead_units_gear_phase() {
    let mut inst = instancer(&[unit(0, 7, (20.0, 20.0))]);
    inst.set_gear_phases([phases(7, [0.0; 3], [0.25; 3])]);
    inst.set_gear_phases([phases(7, [0.25; 3], [0.5; 3])]);
    // The same unit goes on from where it was drawn.
    build(&mut inst, 0.0, 1.0);
    assert_eq!(bottom_rows(&inst, true), vec![[0.25, 0.25, 0.25, 1.0]]);
    // A new unit takes slot 7 with phases of its own.
    let fresh = GearPhase {
        generation: 1,
        ..phases(7, [0.0; 3], [0.0; 3])
    };
    inst.set_gear_phases([fresh]);
    build(&mut inst, 0.0, 1.0);
    assert_eq!(bottom_rows(&inst, true), vec![[0.0, 0.0, 0.0, 1.0]]);
}

/// The join of the fall pose (WP11.14j) and the running gear (WP11.11o) (join J2): a standing unit (the default
/// `FallPose`) is drawn with the matrix of the engine lane, `model_matrix`, and the gear only fills the bottom
/// row of that matrix: with the phases taken out it is the matrix of the same unit without gear.
#[test]
fn a_standing_unit_with_gear_has_the_matrix_of_the_engine_lane() {
    for (x, y, z, steps) in [(20.0, 1.5, 20.0, 0.0), (3.0, 0.0, 7.5, 77.0)] {
        let size = [4.0, 2.0, 3.0];
        assert_eq!(
            posed_matrix(x, y, z, steps, size, FallPose::default()),
            model_matrix(x, y, z, steps, size)
        );
    }
    let gear_instance = |inst: &Instancer| {
        let mesh = (0..inst.models().mesh_count())
            .map(|m| MeshId(m as u16))
            .find(|&m| inst.models().mesh_has_gear(m) && !inst.mesh_instances(m).is_empty())
            .expect("a gear mesh with an instance");
        inst.mesh_instances(mesh)[0].model
    };
    let mut inst = instancer(&[unit(0, 7, (20.0, 20.0))]);
    inst.set_gear_phases([]);
    build(&mut inst, 0.5, 1.0);
    let plain = gear_instance(&inst);
    inst.set_gear_phases([phases(7, [0.25; 3], [0.5; 3])]);
    build(&mut inst, 0.5, 1.0);
    let mut geared = gear_instance(&inst);
    assert_ne!(geared, plain, "the phases reach the instance");
    for col in geared.iter_mut().take(3) {
        col[3] = 0.0;
    }
    assert_eq!(geared, plain);
}
