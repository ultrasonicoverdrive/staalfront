//! The trial rig and the clip convention of WP11.7e-2: `skinned_writer::trial_figure` is what
//! `assets/dev_anim_v1/trial_rig.glb` holds byte for byte, the engine loader reads its four clips by
//! the names of the convention, and the numbers the game's config relies on (the planted stride, the
//! lying pose of the death) are measured on the baked matrices.
//!
//! `SF_WRITE_TRIAL=1 cargo test -p sf_render --test unit_clips` rewrites the file from the generator.

use std::path::PathBuf;

use glam::Vec3;
use sf_render::glb::skinned_writer;
use sf_render::glb::{AxisConvention, LoadedModel, load_glb};
use sf_render::mesh::MeshData;
use sf_render::skin::{AnimInstance, BakedAnimation, skin_point};
use sf_render::{AnimState, ClipTable};

fn trial_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/dev_anim_v1/trial_rig.glb")
}

fn model() -> LoadedModel {
    load_glb(
        &skinned_writer::write(&skinned_writer::trial_figure()),
        &AxisConvention::ENGINE,
    )
    .expect("the trial rig loads")
}

fn mesh(m: &LoadedModel) -> &MeshData {
    &m.levels[0]
        .parts
        .iter()
        .find(|p| p.name == "skin")
        .expect("a skin part")
        .mesh
}

fn baked(m: &LoadedModel) -> &BakedAnimation {
    mesh(m).animation.as_deref().expect("baked clips")
}

fn at(b: &BakedAnimation, state: AnimState, frame: f32) -> AnimInstance {
    let c = &b.clips[b.clip(state.clip_name()).expect("the clip")];
    AnimInstance {
        start: c.start,
        frames: c.frames,
        pos: frame,
        tone: 0.0,
    }
}

#[test]
fn the_shipped_file_is_what_the_generator_writes() {
    let bytes = skinned_writer::write(&skinned_writer::trial_figure());
    if std::env::var_os("SF_WRITE_TRIAL").is_some() {
        std::fs::write(trial_path(), &bytes).unwrap();
    }
    let shipped = std::fs::read(trial_path()).expect("assets/dev_anim_v1/trial_rig.glb");
    assert!(
        shipped == bytes,
        "the shipped trial rig differs from the generator (SF_WRITE_TRIAL=1 rewrites it)"
    );
}

#[test]
fn the_four_clips_have_the_names_lengths_and_rows_of_the_convention() {
    let m = model();
    let b = baked(&m);
    assert_eq!(b.joints, 7);
    let clips: Vec<(&str, u32, u32)> = b
        .clips
        .iter()
        .map(|c| (c.name.as_str(), c.start, c.frames))
        .collect();
    // idle 2.0 s = 60 frames, walk 1.0 s = 30, fire 0.5 s = 15, die 1.2 s = 36; row 0 is the rest pose.
    assert_eq!(
        clips,
        vec![
            ("idle", 1, 60),
            ("walk", 62, 30),
            ("fire", 93, 15),
            ("die", 109, 36)
        ]
    );
    assert_eq!((b.width(), b.height()), (21, 146));
    let table = ClipTable::of(b);
    for (state, seconds) in [
        (AnimState::Idle, 2.0),
        (AnimState::Walk, 1.0),
        (AnimState::Fire, 0.5),
        (AnimState::Die, 1.2),
    ] {
        assert!(table.has(state), "{state:?}");
        assert!((table.seconds(state) - seconds).abs() < 1e-5, "{state:?}");
    }
    // The model stays inside the engine's limits and an infantry budget.

    assert!(
        mesh(&m).indices.len() / 3 <= 100,
        "{}",
        mesh(&m).indices.len() / 3
    );
}

/// The lowest vertex of the front of the right leg (joint 5) in the bind pose.
fn right_foot(m: &LoadedModel) -> usize {
    let mesh = mesh(m);
    (0..mesh.vertices.len())
        .filter(|&i| mesh.skin[i].joints[0] == 5 && mesh.vertices[i].position[1] == 0.0)
        .max_by(|&a, &b| {
            mesh.vertices[a].position[0]
                .partial_cmp(&mesh.vertices[b].position[0])
                .unwrap()
        })
        .expect("a foot vertex")
}

#[test]
fn the_walk_clip_plants_the_foot_at_the_stride_speed_of_the_config() {
    let m = model();
    let b = baked(&m);
    let mesh = mesh(&m);
    let foot = right_foot(&m);
    let p = mesh.vertices[foot].position;
    let x_at = |frame: f32| skin_point(b, &mesh.skin[foot], p, at(b, AnimState::Walk, frame));
    // Half a cycle later the foot has gone from 30 degrees forward to 30 degrees back: one step.
    let step = x_at(0.0).x - x_at(15.0).x;
    let expected = 2.0 * 0.95 * 30.0_f32.to_radians().sin();
    assert!((step - expected).abs() < 1e-3, "{step} vs {expected}");
    // One step per half second is the config's stride speed.
    let stride =
        sf_data::anim_look::AnimLook::embedded().stride_speed_of("dev_anim_v1/trial_rig.glb");
    assert!(
        (step / 0.5 - stride).abs() < 1e-2,
        "{} vs {stride}",
        step / 0.5
    );
    // The planted foot (the lowest point in each of the two extremes) touches the ground.
    for frame in [0.0, 15.0] {
        let lowest = (0..mesh.vertices.len())
            .map(|i| {
                skin_point(
                    b,
                    &mesh.skin[i],
                    mesh.vertices[i].position,
                    at(b, AnimState::Walk, frame),
                )
                .y
            })
            .fold(f32::MAX, f32::min);
        assert!(lowest.abs() < 1e-2, "frame {frame}: lowest {lowest}");
    }
}

#[test]
fn the_loops_close_and_the_one_shots_end_where_they_should() {
    let m = model();
    let b = baked(&m);
    let mesh = mesh(&m);
    let head = (0..mesh.vertices.len())
        .max_by(|&a, &c| {
            mesh.vertices[a].position[1]
                .partial_cmp(&mesh.vertices[c].position[1])
                .unwrap()
        })
        .unwrap();
    let pos = |state: AnimState, frame: f32| {
        skin_point(
            b,
            &mesh.skin[head],
            mesh.vertices[head].position,
            at(b, state, frame),
        )
    };
    let c = |state: AnimState| b.clips[b.clip(state.clip_name()).unwrap()].frames as f32;
    let close = |a: Vec3, c: Vec3| (a - c).abs().max_element() < 1e-4;
    // A loop's last key is its first.
    for state in [AnimState::Idle, AnimState::Walk] {
        assert!(close(pos(state, 0.0), pos(state, c(state))), "{state:?}");
    }
    // The shot ends in the bind pose: the head is where the rest pose has it.
    let rest = Vec3::from(mesh.vertices[head].position);
    assert!(close(pos(AnimState::Fire, c(AnimState::Fire)), rest));
    // The death ends lying on its back: the head towards -X, near the ground.
    let end = pos(AnimState::Die, c(AnimState::Die));
    assert!(end.x < -0.7 && end.y < 0.5, "{end:?}");
}

fn only(names: &[&str]) -> LoadedModel {
    let mut spec = skinned_writer::trial_figure();
    spec.clips.retain(|c| names.contains(&c.name.as_str()));
    load_glb(&skinned_writer::write(&spec), &AxisConvention::ENGINE).expect("loads")
}

#[test]
fn a_missing_clip_falls_back_to_idle_and_a_model_without_idle_to_the_bind_pose() {
    // idle + walk only: fire and die play the idle clip, looping.
    let m = only(&["idle", "walk"]);
    let b = baked(&m);
    let t = ClipTable::of(b);
    assert!(t.has(AnimState::Walk) && !t.has(AnimState::Fire) && !t.has(AnimState::Die));
    assert_eq!(t.seconds(AnimState::Fire), 0.0);
    let idle = b.clip("idle").unwrap();
    assert_eq!(t.clip_for(AnimState::Fire), Some((idle, true)));
    assert_eq!(t.clip_for(AnimState::Die), Some((idle, true)));
    let walk = b.clip("walk").unwrap();
    assert_eq!(t.clip_for(AnimState::Walk), Some((walk, true)));
    let held = t.pose(b, AnimState::Die, 99.0);
    assert_eq!(held.start, b.clips[idle].start, "the idle clip, looping");
    assert!(held.pos < b.clips[idle].frames as f32);
    // walk + fire + die but no idle: the missing state is the bind pose (row 0).
    let m = only(&["walk", "fire", "die"]);
    let b = baked(&m);
    let t = ClipTable::of(b);
    assert_eq!(t.clip_for(AnimState::Idle), None);
    assert_eq!(t.pose(b, AnimState::Idle, 1.0), AnimInstance::REST);
    // The clips it has still play, one-shots hold.
    let die = t.pose(b, AnimState::Die, 50.0);
    assert_eq!((die.frames, die.pos), (36, 36.0));
    // Clip names are exact: "Idle" and "walk_loop" are not the idle and walk clips.
    let mut spec = skinned_writer::trial_figure();
    spec.clips[0].name = "Idle".into();
    spec.clips[1].name = "walk_loop".into();
    let m = load_glb(&skinned_writer::write(&spec), &AxisConvention::ENGINE).unwrap();
    let t = ClipTable::of(baked(&m));
    assert!(!t.has(AnimState::Idle) && !t.has(AnimState::Walk));
}

/// Every key of `stride_speeds` in `anim_look.ron` (and `trial.model`) is the path, relative to `assets/`, of a
/// model of a pack of `models.ron`: a typo would silently fall back to the default stride speed.
#[test]
fn every_stride_key_names_a_model_of_models_ron() {
    use sf_render::glb::{MODELS_CONFIG, PackFile};
    let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let config = std::fs::read_to_string(assets.join(MODELS_CONFIG)).unwrap();
    let file: PackFile = ron::from_str(&config).unwrap();
    let known: std::collections::BTreeSet<String> = file
        .packs
        .values()
        .flat_map(|p| {
            p.models
                .iter()
                .map(move |m| format!("{}/{}", p.dir, m.file))
        })
        .collect();
    let look = sf_data::anim_look::AnimLook::embedded();
    assert!(!look.stride_speeds.is_empty());
    for key in look.stride_speeds.keys() {
        assert!(known.contains(key), "stride_speeds names no model: {key}");
    }
    assert!(known.contains(&look.trial.model), "{}", look.trial.model);
    // And the file is there.
    for key in look.stride_speeds.keys() {
        assert!(assets.join(key).is_file(), "{key}");
    }
}
