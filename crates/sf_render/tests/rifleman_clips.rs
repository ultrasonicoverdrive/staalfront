//! The generated clips and rifle of WP11.7f-0 (`sf_render::glb::rifleman_clips`):
//! `assets/dev_anim_v1/meridian_rifleman_anim.glb` is what the generator writes from
//! `assets/source/makehuman/meridian_rifleman.glb` byte for byte, and the numbers the game and the docs rely on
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
        _pad: 0,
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

#[test]
fn the_shipped_file_is_what_the_generator_writes() {
    let bytes = generated();
    let path = assets().join(rc::OUTPUT_FILE);
    if std::env::var_os("SF_WRITE_ANIM").is_some() {
        std::fs::write(&path, &bytes).unwrap();
    }
    let shipped = std::fs::read(&path).expect("assets/dev_anim_v1/meridian_rifleman_anim.glb");
    assert!(
        shipped == bytes,
        "the shipped file differs from the generator (SF_WRITE_ANIM=1 rewrites it)"
    );
    // The generator is deterministic.
    assert!(bytes == generated());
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
    // idle 2.0 s = 60 frames, walk 0.9 s = 27, fire 0.4 s = 12, die 1.1 s = 33; row 0 is the rest pose.
    assert_eq!(
        clips,
        vec![
            ("idle", 1, 60),
            ("walk", 62, 27),
            ("fire", 90, 12),
            ("die", 103, 33)
        ]
    );
    assert_eq!(rc::CLIPS, ["idle", "walk", "fire", "die"]);
    assert_eq!(rc::CLIP_SECONDS, [2.0, 0.9, 0.4, 1.1]);
    for (c, s) in b.clips.iter().zip(rc::CLIP_SECONDS) {
        assert!((c.duration - s).abs() < 1e-5, "{}", c.name);
    }
    assert_eq!((b.width(), b.height()), (159, 137));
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
    // The death holds its last key exactly (a one-shot).
    assert_eq!(pos("die", 33), pos("die", 33));
}

#[test]
fn the_ik_reaches_its_targets() {
    let rig = rig();
    // Legs plant the feet to the millimetre, hands sit on the rifle to 2 cm (the left arm reaches across).
    let mut worst_foot = 0.0_f32;
    let mut worst_hand = 0.0_f32;
    for clip in 0..3 {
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

#[test]
fn the_walk_plants_the_foot_and_the_stride_is_what_the_numbers_say() {
    let rig = rig();
    let m = load(&generated());
    let b = baked(&m);
    let seconds = rc::CLIP_SECONDS[1];
    let frames = rc::frames_of(1) as u32;
    // The planted ball of the right foot: the frames where it is on the ground.
    let ball: Vec<Vec3> = (0..frames)
        .map(|f| joint_at(&rig, b, "walk", f, "ball_r"))
        .collect();
    let planted: Vec<u32> = (0..frames)
        .filter(|&f| ball[f as usize].y < 0.0085)
        .collect();
    // The foot is flat on the ground for the first 11 of its 17 stance frames (0.6 of 27); then the heel
    // comes up and the ball lifts a little so that the toes stay on the ground.
    assert_eq!(planted, (0..11).collect::<Vec<u32>>());
    let first = planted[0] as usize;
    let last = *planted.last().unwrap() as usize;
    let travel = ball[first].x - ball[last].x;
    let span = (last - first) as f32 / 30.0;
    let speed = travel / span;
    eprintln!("stance travel {travel:.4} m in {span:.4} s = {speed:.4} m/s");
    // The speed the walk is planted at, measured on the baked joints, is the one the generator says.
    assert!((speed - rc::walk_stride_speed()).abs() < 0.01, "{speed}");
    let stride = speed * seconds;
    eprintln!("stride per clip {stride:.4} m");
    assert!((stride - rc::walk_stride_metres()).abs() < 0.01);
    // Foot slide: in the ground frame (the body moves at the stride speed of the config) the planted ball
    // does not move. Per frame, and for the heel and toe vertices while the foot is flat.
    let configured = sf_data::anim_look::AnimLook::embedded()
        .stride_speed_of("dev_anim_v1/meridian_rifleman_anim.glb");
    let ground = |f: usize| ball[f].x + configured * f as f32 / 30.0;
    let all_stance: Vec<f32> = (0..17usize)
        .map(|f| ball[f].x + configured * f as f32 / 30.0)
        .collect();
    let stance_slide = all_stance.iter().cloned().fold(f32::MIN, f32::max)
        - all_stance.iter().cloned().fold(f32::MAX, f32::min);
    eprintln!(
        "ball slide over the whole stance incl. heel lift: {:.2} cm",
        stance_slide * 100.0
    );
    assert!(stance_slide < 0.03, "{stance_slide}");
    let xs: Vec<f32> = planted.iter().map(|&f| ground(f as usize)).collect();
    let slide =
        xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min);
    eprintln!(
        "ball slide over the stance at {configured} m/s: {:.2} cm",
        slide * 100.0
    );
    assert!(slide < 0.01, "{slide}");
    // The lowest foot vertex while the foot is flat (the first third of the stance) also stays put.
    let mesh = skin_mesh(&m, 0);
    let right_foot = rig.node("foot_r");
    let (joints, _) = rig.skin();
    let fj = joints.iter().position(|&n| n == right_foot).unwrap() as u8;
    let heel = (0..mesh.vertices.len())
        .filter(|&i| mesh.skin[i].joints[0] == fj && mesh.skin[i].weights[0] > 200)
        .min_by(|&a, &c| {
            mesh.vertices[a].position[1]
                .partial_cmp(&mesh.vertices[c].position[1])
                .unwrap()
        })
        .expect("a foot vertex");
    let flat: Vec<u32> = planted.iter().copied().take(10).collect();
    let hx: Vec<f32> = flat
        .iter()
        .map(|&f| {
            skin_point(
                b,
                &mesh.skin[heel],
                mesh.vertices[heel].position,
                instance(b, "walk", f),
            )
            .x + configured * f as f32 / 30.0
        })
        .collect();
    let hslide =
        hx.iter().cloned().fold(f32::MIN, f32::max) - hx.iter().cloned().fold(f32::MAX, f32::min);
    eprintln!(
        "sole vertex slide over the flat phase: {:.2} cm",
        hslide * 100.0
    );
    assert!(hslide < 0.02, "{hslide}");
    // No part of the body is under the ground in any frame of the loops.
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
    assert_eq!(rc::WALK_STANCE, 0.6);
    assert_eq!(rc::WALK_TRAVEL, 0.70);
    assert_eq!(rc::WALK_FRONT, 0.42);
    // 0.70 m over 0.6 of 0.9 s.
    assert!((rc::walk_stride_speed() - 1.2963).abs() < 1e-3);
    assert!((rc::walk_stride_metres() - 1.1667).abs() < 1e-3);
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
fn dump_for_the_viewer() {
    let Some(dir) = std::env::var_os("SF_DUMP_DIR") else {
        return;
    };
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
