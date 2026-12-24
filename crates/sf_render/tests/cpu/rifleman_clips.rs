//! The generated clips and rifle of WP11.7f-0 (`sf_render::glb::rifleman_clips`):
//! `assets/dev_anim_v1/meridian_rifleman_anim.glb` is what the generator writes from
//! `assets/source/makehuman/meridian_rifleman.glb` (compared by value, floats within 1e-5), and the numbers the game and the docs rely on
//! (clip lengths, the stride the walk is planted at, the foot slide, the rifle's triangles and weights, the
//! keyed joints) are measured on the file through the engine's own loader and baker.
//!
//! `SF_WRITE_ANIM=1 cargo test -p sf_render --test rifleman_clips` rewrites the file from the generator.
//! `SF_DUMP_DIR=<dir>` writes the skinned vertices of every frame there (for the viewer script of the WP).

use std::path::PathBuf;

use glam::Vec3;
use sf_render::glb::rifleman_clips as rc;
use sf_render::glb::{AxisConvention, LoadedModel, load_glb};
use sf_render::skin::{AnimInstance, BakedAnimation, skin_point};

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn source_bytes() -> Vec<u8> {
    std::fs::read(assets().join(rc::SOURCE_FILE)).expect("the source file")
}

fn generated() -> Vec<u8> {
    rc::generate(&source_bytes()).expect("generates")
}

fn rig() -> rc::Rig {
    rc::Rig::read(&source_bytes()).expect("reads")
}

fn load(bytes: &[u8]) -> LoadedModel {
    load_glb(bytes, &AxisConvention::ENGINE).expect("loads")
}

fn baked(m: &LoadedModel) -> &BakedAnimation {
    skin_mesh(m, 0).animation.as_deref().expect("baked clips")
}

fn skin_mesh(m: &LoadedModel, level: usize) -> &sf_render::mesh::MeshData {
    &m.levels[level]
        .parts
        .iter()
        .find(|p| p.name == "skin")
        .expect("a skin part")
        .mesh
}

fn instance(b: &BakedAnimation, clip: &str, frame: u32) -> AnimInstance {
    let c = &b.clips[b.clip(clip).expect("the clip")];
    AnimInstance {
        start: c.start,
        frames: c.frames,
        pos: frame as f32,
        tone: 0.0,
    }
}

/// World position of a node's joint at a frame, from the baked matrices (the engine's path).
fn joint_at(rig: &rc::Rig, b: &BakedAnimation, clip: &str, frame: u32, name: &str) -> Vec3 {
    let node = rig.node(name);
    let (joints, _) = rig.skin();
    let j = joints.iter().position(|&n| n == node).expect("a joint");
    let c = &b.clips[b.clip(clip).unwrap()];
    b.joint_matrix(c.start + frame, j as u32)
        .transform_point3(rig.bind_position(node))
}

/// Whether two generated files are the same file up to the last bits of the floats they hold. The generator
/// uses `sin`, `cos`, `powf`, `slerp` and `from_rotation_arc` of f32, which a platform's maths library may round
/// differently in the last place, so the compare is on values, not bytes: the JSON (with the `min`/`max` of the
/// accessors, which follow the floats, cleared) equal, every byte outside the float accessors equal (indices,
/// the texture, the skin's integers), and every float of the float accessors within `1e-5`. Returns why not.
fn same_file(a: &[u8], b: &[u8]) -> Result<(), String> {
    let (ga, gb) = (
        gltf::Gltf::from_slice(a).map_err(|e| e.to_string())?,
        gltf::Gltf::from_slice(b).map_err(|e| e.to_string())?,
    );
    let (mut ja, mut jb) = (
        ga.document.clone().into_json(),
        gb.document.clone().into_json(),
    );
    for acc in ja.accessors.iter_mut().chain(jb.accessors.iter_mut()) {
        acc.min = None;
        acc.max = None;
    }
    if gltf::json::serialize::to_string(&ja).unwrap()
        != gltf::json::serialize::to_string(&jb).unwrap()
    {
        return Err("the JSON differs".into());
    }
    let (ba, bb) = (ga.blob.as_deref().unwrap(), gb.blob.as_deref().unwrap());
    if ba.len() != bb.len() {
        return Err(format!("blob {} against {} bytes", ba.len(), bb.len()));
    }
    let mut float_bytes = vec![false; ba.len()];
    for acc in ga.document.accessors() {
        if acc.data_type() != gltf::accessor::DataType::F32 {
            continue;
        }
        let view = acc.view().ok_or("an accessor without a view")?;
        let start = view.offset() + acc.offset();
        let len = acc.count() * acc.size();
        for (i, (x, y)) in ba[start..start + len]
            .chunks_exact(4)
            .zip(bb[start..start + len].chunks_exact(4))
            .enumerate()
        {
            let (x, y) = (
                f32::from_le_bytes(x.try_into().unwrap()),
                f32::from_le_bytes(y.try_into().unwrap()),
            );
            if (x - y).abs() > 1e-5 {
                return Err(format!(
                    "accessor {} float {i}: {x} against {y}",
                    acc.index()
                ));
            }
        }
        float_bytes[start..start + len].fill(true);
    }
    for (i, covered) in float_bytes.iter().enumerate() {
        if !covered && ba[i] != bb[i] {
            return Err(format!("byte {i} outside the float accessors differs"));
        }
    }
    Ok(())
}

#[test]
fn the_shipped_file_is_what_the_generator_writes() {
    let bytes = generated();
    let path = assets().join(rc::OUTPUT_FILE);
    if std::env::var_os("SF_WRITE_ANIM").is_some() {
        std::fs::write(&path, &bytes).unwrap();
    }
    let shipped = std::fs::read(&path).expect("assets/dev_anim_v1/meridian_rifleman_anim.glb");
    // Equal up to the last bits of the floats (see `same_file`): the compare does not depend on which maths
    // library rounds `sin` and `cos` (Windows CI), and a change of any pose, name, index or pixel fails it.
    if let Err(why) = same_file(&shipped, &bytes) {
        panic!("the shipped file differs from the generator ({why}; SF_WRITE_ANIM=1 rewrites it)");
    }
    // The generator is deterministic: a second run gives the same bytes. (The shipped file is only compared by
    // value above, so this does not claim it is equal byte for byte.)
    assert!(bytes == generated());
}

/// The compare is not blind: a float moved by more than the tolerance, a changed integer and a changed name
/// each make it fail, a change in the last bit does not.
#[test]
fn the_tolerant_compare_sees_what_it_should() {
    let good = generated();
    assert!(same_file(&good, &good).is_ok());
    let gltf = gltf::Gltf::from_slice(&good).unwrap();
    // The blob starts after the 12-byte header, the JSON chunk and the 8-byte BIN chunk header.
    let json_len = u32::from_le_bytes(good[12..16].try_into().unwrap()) as usize;
    let blob0 = 12 + 8 + json_len + 8;
    let blob = gltf.blob.as_deref().unwrap();
    assert_eq!(&good[blob0..blob0 + blob.len()], blob);
    // A float accessor of the animation: the output of the first rotation channel.
    let anim = gltf.document.animations().next().unwrap();
    let out = anim.samplers().next().unwrap().output();
    let at = blob0 + out.view().unwrap().offset() + out.offset();
    let bump = |delta: f32| {
        let mut t = good.clone();
        let v = f32::from_le_bytes(t[at..at + 4].try_into().unwrap()) + delta;
        t[at..at + 4].copy_from_slice(&v.to_le_bytes());
        t
    };
    assert!(
        same_file(&good, &bump(2e-6)).is_ok(),
        "a tiny change is the same file"
    );
    assert!(
        same_file(&good, &bump(1e-3)).is_err(),
        "a real change is not"
    );
    // A byte inside the texture image.
    let mut t = good.clone();
    let image = gltf.document.images().next().unwrap();
    let gltf::image::Source::View { view, .. } = image.source() else {
        panic!("an embedded image");
    };
    t[blob0 + view.offset() + view.length() / 2] ^= 1;
    assert!(same_file(&good, &t).is_err());
    // A name in the JSON.
    let mut t = good.clone();
    let name = good.windows(6).position(|w| w == b"\"idle\"").unwrap();
    t[name + 1] = b'I';
    assert!(same_file(&good, &t).is_err());
}

#[test]
fn the_source_is_the_file_of_wp11_7d_0_and_is_not_changed() {
    // 305,044 bytes: docs/pipeline/makehuman.md.
    assert_eq!(source_bytes().len(), 305_044);
}

#[test]
fn the_bind_pose_the_generator_computes_is_the_one_of_the_file() {
    // FK of the node tree and the inverse bind matrices say the same: the generator poses what the skin binds.
    let rig = rig();
    let (joints, ibm) = rig.skin();
    assert_eq!(joints.len(), 53);
    for (k, &node) in joints.iter().enumerate() {
        let bind = ibm[k].inverse().transform_point3(Vec3::ZERO);
        let d = (bind - rig.bind_position(node)).length();
        assert!(d < 2e-3, "{}: {d}", rig.node_names()[node]);
    }
}

#[test]
fn the_clips_have_the_names_lengths_and_frames_of_the_convention() {
    let m = load(&generated());
    let b = baked(&m);
    assert_eq!(b.joints, 53);
    let clips: Vec<(&str, u32, u32)> = b
        .clips
        .iter()
        .map(|c| (c.name.as_str(), c.start, c.frames))
        .collect();
    // idle 2.0 s = 60 frames, walk 0.6 s = 18, fire 0.4 s = 12, die 1.1 s = 33; row 0 is the rest pose.
    assert_eq!(
        clips,
        vec![
            ("idle", 1, 60),
            ("walk", 62, 18),
            ("fire", 81, 12),
            ("die", 94, 33)
        ]
    );
    assert_eq!(rc::CLIPS, ["idle", "walk", "fire", "die"]);
    assert_eq!(rc::CLIP_SECONDS, [2.0, 0.6, 0.4, 1.1]);
    for (c, s) in b.clips.iter().zip(rc::CLIP_SECONDS) {
        assert!((c.duration - s).abs() < 1e-5, "{}", c.name);
    }
    assert_eq!((b.width(), b.height()), (159, 128));
}

#[test]
fn only_the_sixteen_keyed_joints_have_channels_and_only_root_moves() {
    let bytes = generated();
    let gltf = gltf::Gltf::from_slice(&bytes).unwrap();
    assert_eq!(
        rc::KEYED,
        [
            "Root",
            "pelvis",
            "spine_02",
            "head",
            "upperarm_l",
            "lowerarm_l",
            "hand_l",
            "upperarm_r",
            "lowerarm_r",
            "hand_r",
            "thigh_l",
            "calf_l",
            "foot_l",
            "thigh_r",
            "calf_r",
            "foot_r"
        ]
    );
    for anim in gltf.document.animations() {
        let mut rotated = Vec::new();
        let mut moved = Vec::new();
        for ch in anim.channels() {
            let name = ch.target().node().name().unwrap().to_string();
            match ch.target().property() {
                gltf::animation::Property::Rotation => rotated.push(name),
                gltf::animation::Property::Translation => moved.push(name),
                other => panic!("{other:?}"),
            }
        }
        rotated.sort();
        let mut want: Vec<String> = rc::KEYED.iter().map(|s| s.to_string()).collect();
        want.sort();
        assert_eq!(rotated, want, "{:?}", anim.name());
        assert_eq!(moved, vec!["Root".to_string()], "{:?}", anim.name());
    }
}

#[test]
fn the_loops_close_exactly_and_the_one_shots_end_where_they_should() {
    let bytes = generated();
    let gltf = gltf::Gltf::from_slice(&bytes).unwrap();
    let blob = gltf.blob.as_deref().unwrap();
    for anim in gltf.document.animations() {
        let name = anim.name().unwrap().to_string();
        let looping = name == "idle" || name == "walk";
        for ch in anim.channels() {
            let rd = ch.reader(|_| Some(blob));
            let n = rd.read_inputs().unwrap().count();
            match rd.read_outputs().unwrap() {
                gltf::animation::util::ReadOutputs::Rotations(r) => {
                    let v: Vec<[f32; 4]> = r.into_f32().collect();
                    assert_eq!(v.len(), n);
                    if looping {
                        assert_eq!(v[0], v[n - 1], "{name}: a loop's last key is its first");
                    }
                }
                gltf::animation::util::ReadOutputs::Translations(t) => {
                    let v: Vec<[f32; 3]> = t.collect();
                    if looping {
                        assert_eq!(v[0], v[n - 1], "{name}: root translation");
                    }
                }
                _ => panic!("rotation and translation only"),
            }
        }
    }
    // The one-shots: the shot ends shouldered (not the ready pose it began at), the death lies on its back.
    let m = load(&bytes);
    let b = baked(&m);
    let mesh = skin_mesh(&m, 0);
    let head = (0..mesh.vertices.len())
        .max_by(|&a, &c| {
            mesh.vertices[a].position[1]
                .partial_cmp(&mesh.vertices[c].position[1])
                .unwrap()
        })
        .unwrap();
    let pos = |clip: &str, frame: u32| {
        skin_point(
            b,
            &mesh.skin[head],
            mesh.vertices[head].position,
            instance(b, clip, frame),
        )
    };
    let end = pos("die", 33);
    // The head is towards -X, near the ground: lying on the back.
    assert!(end.x < -1.2 && end.y < 0.5, "{end:?}");
    // The first frame of the death is the first frame of the idle (it starts from the ready pose).
    assert!((pos("die", 0) - pos("idle", 0)).length() < 0.01);
    // The death comes to rest: the head moves under 4 cm between the last two frames (measured 3.0 cm, the mid-death rate is about 10 cm) (a one-shot that holds).
    let rest = (pos("die", 33) - pos("die", 32)).length();
    assert!(rest < 0.04, "{rest}");
    // The shot ends shouldered: the right hand is 15 cm or more higher than at the ready pose it began at.
    let rig = rig();
    let hand = |f: u32| joint_at(&rig, b, "fire", f, "hand_r");
    let lift = hand(12).y - hand(0).y;
    assert!(lift > 0.15, "{lift}");
}

#[test]
fn the_ik_reaches_its_targets() {
    let rig = rig();
    // Legs plant the feet to the millimetre, hands sit on the rifle to 2 cm (the left arm reaches across).
    let mut worst_foot = 0.0_f32;
    let mut worst_hand = 0.0_f32;
    for clip in 0..4 {
        let mut clip_hand = 0.0_f32;
        for frame in 0..=rc::frames_of(clip) {
            for (name, miss) in rc::pose_at(&rig, clip, frame).misses() {
                if name.starts_with("foot") {
                    worst_foot = worst_foot.max(*miss);
                } else {
                    worst_hand = worst_hand.max(*miss);
                    clip_hand = clip_hand.max(*miss);
                }
            }
        }
        eprintln!("{}: worst hand miss {clip_hand:.4} m", rc::CLIPS[clip]);
    }
    eprintln!("worst foot miss {worst_foot:.4} m, worst hand miss {worst_hand:.4} m");
    assert!(worst_foot < 1e-3, "{worst_foot}");
    assert!(worst_hand < 0.02, "{worst_hand}");
}

/// The speed of the rifleman of `unit_defs.ron` on open ground, metres per second: what the simulation moves
/// it by each tick (`speed_per_tick`, cells) in metres, at 20 ticks a second (`TICKS_PER_SECOND` of `sf_sim`,
/// which this crate does not depend on). The clip must be planted at this (a walk rate of 1.0 on grass).
fn unit_speed() -> f32 {
    let defs = sf_data::units::UnitDefs::embedded();
    let kind = defs.unit("rifleman").unwrap().kind;
    let sim = defs.sim_units().iter().find(|u| u.kind == kind).unwrap();
    sf_math::render_bridge::cells_to_metres(sim.speed_per_tick) * 20.0
}

#[test]
fn the_walk_plants_both_feet_at_the_speed_of_the_unit() {
    let rig = rig();
    let m = load(&generated());
    let b = baked(&m);
    let frames = rc::frames_of(1) as u32;
    assert_eq!(frames, 18);
    let configured = sf_data::anim_look::AnimLook::embedded()
        .stride_speed_of("dev_anim_v1/meridian_rifleman_anim.glb");
    // The clip is planted at the speed the unit really moves at, so the walk rate is 1.0 and nothing is clamped.
    assert!((unit_speed() - 2.8).abs() < 1e-3, "{}", unit_speed());
    assert!((configured - unit_speed()).abs() < 0.005, "{configured}");
    let look = sf_data::anim_look::AnimLook::embedded();
    assert!((look.walk_rate_at(configured, unit_speed()) - 1.0).abs() < 0.002);
    // On a road (x 1.1) and on ore (x 0.8) the rate stays inside the range (not clamped).
    for mult in [0.8_f32, 1.1] {
        let rate = look.walk_rate_at(configured, unit_speed() * mult);
        assert!(
            rate > look.walk_rate_min && rate < look.walk_rate_max,
            "{rate}"
        );
        assert!((rate - mult).abs() < 0.003, "{rate}");
    }
    let mesh = skin_mesh(&m, 0);
    let (joints, _) = rig.skin();
    let mut worst_ball = 0.0_f32;
    let mut worst_flat = 0.0_f32;
    let mut worst_sole = 0.0_f32;
    let mut worst_between = 0.0_f32;
    for (side, ball_name, foot_name, shift) in [
        ("right", "ball_r", "foot_r", 0u32),
        ("left", "ball_l", "foot_l", frames / 2),
    ] {
        let ball: Vec<Vec3> = (0..frames)
            .map(|f| joint_at(&rig, b, "walk", f, ball_name))
            .collect();
        // Stance frames of this foot: the cycle index k = (f + shift) % frames is below stance x frames.
        let stance_len = (rc::WALK_STANCE * frames as f32).floor() as u32 + 1;
        let stance: Vec<(u32, u32)> = (0..frames)
            .map(|f| (f, (f + shift) % frames))
            .filter(|&(_, k)| k < stance_len)
            .collect();
        assert_eq!(stance.len() as u32, stance_len, "{side}");
        // The ground frame: the body moves at the configured speed, the planted ball must not.
        let ground = |&(f, k): &(u32, u32)| ball[f as usize].x + configured * k as f32 / 30.0;
        let span = |v: Vec<f32>| {
            v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min)
        };
        let whole = span(stance.iter().map(ground).collect());
        let flat: Vec<(u32, u32)> = stance
            .iter()
            .copied()
            .filter(|&(f, _)| ball[f as usize].y < 0.0085)
            .collect();
        let flat_slide = span(flat.iter().map(ground).collect());
        eprintln!(
            "{side}: stance {} frames, flat {} frames, ball slide flat {:.4} mm, whole stance {:.4} mm",
            stance.len(),
            flat.len(),
            flat_slide * 1000.0,
            whole * 1000.0
        );
        // Flat for the first 0.65 of the stance, then the heel comes up.
        assert_eq!(flat.len(), 6, "{side}");
        assert!(flat.iter().all(|&(_, k)| k < 6), "{side}");
        worst_ball = worst_ball.max(whole);
        worst_flat = worst_flat.max(flat_slide);
        // The measured speed of the planted ball on the baked joints is the one the generator says.
        let (first, last) = (flat[0], *flat.last().unwrap());
        let speed = (ball[first.0 as usize].x - ball[last.0 as usize].x)
            / ((last.1 - first.1) as f32 / 30.0);
        assert!(
            (speed - rc::walk_stride_speed()).abs() < 0.01,
            "{side} {speed}"
        );
        // The lowest vertex of the foot (the sole) over the flat phase.
        let foot = rig.node(foot_name);
        let fj = joints.iter().position(|&n| n == foot).unwrap() as u8;
        let heel = (0..mesh.vertices.len())
            .filter(|&i| mesh.skin[i].joints[0] == fj && mesh.skin[i].weights[0] > 200)
            .min_by(|&x, &y| {
                mesh.vertices[x].position[1]
                    .partial_cmp(&mesh.vertices[y].position[1])
                    .unwrap()
            })
            .expect("a foot vertex");
        let sole = span(
            flat.iter()
                .map(|&(f, k)| {
                    skin_point(
                        b,
                        &mesh.skin[heel],
                        mesh.vertices[heel].position,
                        instance(b, "walk", f),
                    )
                    .x + configured * k as f32 / 30.0
                })
                .collect(),
        );
        eprintln!(
            "{side}: sole vertex slide over the flat phase {:.4} mm",
            sole * 1000.0
        );
        worst_sole = worst_sole.max(sole);
        // The engine plays between the baked rows (a tick of 50 ms is 1.5 frames): the same vertex at every
        // quarter frame of the flat phase, rows interpolated as the shader does.
        let c = &b.clips[b.clip("walk").unwrap()];
        let first_k = flat[0].1 as f32;
        let last_k = flat.last().unwrap().1 as f32;
        let start_frame = flat[0].0 as f32; // frame of the first flat sample
        let mut between = Vec::new();
        let mut q = 0.0_f32;
        while first_k + q <= last_k + 1e-4 {
            let inst = AnimInstance {
                start: c.start,
                frames: c.frames,
                pos: (start_frame + q).rem_euclid(frames as f32),
                tone: 0.0,
            };
            let x = skin_point(b, &mesh.skin[heel], mesh.vertices[heel].position, inst).x
                + configured * (first_k + q) / 30.0;
            between.push(x);
            q += 0.25;
        }
        let mid = span(between);
        eprintln!(
            "{side}: sole vertex slide at quarter frames {:.4} mm",
            mid * 1000.0
        );
        worst_between = worst_between.max(mid);
    }
    // Measured 0.0005 mm on both feet (f32 noise), so 10 micrometres is just above it.
    assert!(worst_flat < 1e-5, "flat {worst_flat}");
    assert!(worst_sole < 1e-5, "sole {worst_sole}");
    assert!(worst_ball < 1e-5, "whole stance {worst_ball}");
    assert!(worst_between < 1e-5, "between rows {worst_between}");
    // No part of the body is under the ground in any frame of the loops, and the flight has both feet up.
    for clip in ["idle", "walk"] {
        let n = b.clips[b.clip(clip).unwrap()].frames;
        for f in 0..=n {
            let low = (0..mesh.vertices.len())
                .map(|i| {
                    skin_point(
                        b,
                        &mesh.skin[i],
                        mesh.vertices[i].position,
                        instance(b, clip, f),
                    )
                    .y
                })
                .fold(f32::MAX, f32::min);
            assert!(low > -0.02 && low < 0.03, "{clip} {f}: {low}");
        }
    }
}

#[test]
fn the_stride_numbers_are_pinned() {
    assert_eq!(rc::WALK_STANCE, 0.45);
    assert_eq!(rc::WALK_TRAVEL, 0.756);
    assert_eq!(rc::WALK_FRONT, 0.46);
    // 0.756 m over 0.45 of 0.6 s = 2.8 m/s, a stride of 1.68 m per clip.
    assert!((rc::walk_stride_speed() - 2.8).abs() < 1e-4);
    assert!((rc::walk_stride_metres() - 1.68).abs() < 1e-3);
    // The config says the same, within the rounding of the file.
    let look = sf_data::anim_look::AnimLook::embedded();
    let v = look.stride_speed_of("dev_anim_v1/meridian_rifleman_anim.glb");
    assert!((v - rc::walk_stride_speed()).abs() < 0.005, "{v}");
}

#[test]
fn the_death_stays_off_the_ground_and_ends_flat() {
    let m = load(&generated());
    let b = baked(&m);
    let mesh = skin_mesh(&m, 0);
    let n = b.clips[b.clip("die").unwrap()].frames;
    let mut tops = Vec::new();
    for f in 0..=n {
        let ys: Vec<f32> = (0..mesh.vertices.len())
            .map(|i| {
                skin_point(
                    b,
                    &mesh.skin[i],
                    mesh.vertices[i].position,
                    instance(b, "die", f),
                )
                .y
            })
            .collect();
        let (lo, hi) = ys
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), &y| (l.min(y), h.max(y)));
        assert!(lo > -0.02, "frame {f}: {lo}");
        tops.push(hi);
    }
    eprintln!(
        "height of the body: first {:.2} last {:.2}",
        tops[0], tops[n as usize]
    );
    assert!(tops[0] > 1.6);
    assert!(tops[n as usize] < 0.5, "{}", tops[n as usize]);
}

#[test]
fn the_rifle_is_rigid_on_the_right_hand_and_inside_the_budget() {
    let bytes = generated();
    let src = gltf::Gltf::from_slice(&source_bytes()).unwrap();
    let out = gltf::Gltf::from_slice(&bytes).unwrap();
    let rig = rig();
    let (joints, _) = rig.skin();
    let hand = joints
        .iter()
        .position(|&n| n == rig.node("hand_r"))
        .unwrap() as u16;
    let read = |g: &gltf::Gltf, mesh: usize| {
        let blob = g.blob.as_deref().unwrap();
        let prim = g
            .document
            .meshes()
            .nth(mesh)
            .unwrap()
            .primitives()
            .next()
            .unwrap();
        let rd = prim.reader(|_| Some(blob));
        let joints: Vec<[u16; 4]> = rd.read_joints(0).unwrap().into_u16().collect();
        let weights: Vec<[f32; 4]> = rd.read_weights(0).unwrap().into_f32().collect();
        let uvs: Vec<[f32; 2]> = rd.read_tex_coords(0).unwrap().into_f32().collect();
        let tris = rd.read_indices().unwrap().into_u32().count() / 3;
        (joints, weights, uvs, tris)
    };
    // Budget of the infantry class (1,500 / 250 / 60) and the rifle's own limits (40 / 6 / 0).
    let mut totals = Vec::new();
    for (level, (extra, own_limit, budget)) in
        [(39usize, 40usize, 1500usize), (6, 6, 250), (0, 0, 60)]
            .into_iter()
            .enumerate()
    {
        let (a_j, _, _, a_t) = read(&src, level);
        let (b_j, b_w, b_uv, b_t) = read(&out, level);
        assert_eq!(b_t - a_t, extra, "LOD{level} rifle triangles");
        assert!(extra <= own_limit);
        assert!(b_t <= budget, "LOD{level}: {b_t} of {budget}");
        // The vertices of the body are the source's; the rifle's come after, all weight 1 on hand_r.
        let rifle_start = a_j.len();

        for i in rifle_start..b_j.len() {
            assert_eq!(b_j[i], [hand, 0, 0, 0], "LOD{level} vertex {i}");
            assert_eq!(b_w[i], [1.0, 0.0, 0.0, 0.0], "LOD{level} vertex {i}");
            // Its colour is the dark metal patch: pixels 0..PATCH of the texture.
            let px = b_uv[i][0] * 512.0;
            let py = b_uv[i][1] * 512.0;
            assert!(px < rc::PATCH as f32 && py < rc::PATCH as f32, "{px} {py}");
        }
        totals.push(b_t);
    }
    assert_eq!(totals, vec![1499, 250, 57]);
    assert_eq!(rc::RIFLE_TRIANGLES, [39, 6, 0]);
    // One material, one texture.
    assert_eq!(out.document.materials().count(), 1);
    assert_eq!(out.document.textures().count(), 1);
    // The metal patch is painted and opaque (not a team-mask texel), the rest of the texture is the source's.
    let img = |g: &gltf::Gltf| {
        let blob = g.blob.as_deref().unwrap();
        let im = g.document.images().next().unwrap();
        match im.source() {
            gltf::image::Source::View { view, .. } => {
                sf_render::image::decode_png(&blob[view.offset()..view.offset() + view.length()])
                    .unwrap()
            }
            _ => panic!(),
        }
    };
    let (a, b) = (img(&src), img(&out));
    assert_eq!(rc::METAL, [48, 50, 53, 255]);
    let mut changed = 0;
    for y in 0..a.height {
        for x in 0..a.width {
            if a.pixel(x, y) != b.pixel(x, y) {
                changed += 1;
                assert!(x < rc::PATCH && y < rc::PATCH);
                assert_eq!(b.pixel(x, y), rc::METAL);
            }
        }
    }
    assert!(changed > 0);
    // The loader accepts it as a skinned, textured, team-masked model like the source.
    let m = load(&bytes);
    assert_eq!(m.levels.len(), 3);
    assert!(skin_mesh(&m, 0).texture.as_deref().unwrap().has_mask());
}

#[test]
#[ignore = "dev tool, checks nothing: SF_DUMP_DIR=<dir> cargo test -p sf_render --test rifleman_clips dump_for_the_viewer -- --ignored"]
fn dump_for_the_viewer() {
    let dir = std::env::var_os("SF_DUMP_DIR").expect("set SF_DUMP_DIR to the output folder");
    let m = load(&generated());
    let mesh = skin_mesh(&m, 0);
    let b = baked(&m);
    let mut out = String::from("{");
    for name in rc::CLIPS {
        let clip = &b.clips[b.clip(name).unwrap()];
        out.push_str(&format!("\"{name}\":["));
        for f in 0..=clip.frames {
            out.push('[');
            for i in 0..mesh.vertices.len() {
                let p = skin_point(
                    b,
                    &mesh.skin[i],
                    mesh.vertices[i].position,
                    instance(b, name, f),
                );
                out.push_str(&format!("{:.3},{:.3},{:.3},", p.x, p.y, p.z));
            }
            out.pop();
            out.push_str("],");
        }
        out.pop();
        out.push_str("],");
    }
    out.pop();
    out.push('}');
    std::fs::write(PathBuf::from(&dir).join("dump.json"), out).unwrap();
    let tri: Vec<String> = mesh.indices.iter().map(|i| i.to_string()).collect();
    std::fs::write(
        PathBuf::from(&dir).join("tri.json"),
        format!("[{}]", tri.join(",")),
    )
    .unwrap();
}
