//! WP11.13c: the skeleton, the weights and the clips of the riflemen of set v6 (`src/v6/infantry/{rig,clips}.rs`,
//! `assets/design/infantry_clips_v6.ron`, `docs/rules/infantry_v6.md`). What the engine plays is judged on what the engine
//! makes of the files: the written bytes go through its loader, which bakes the clips, and the tests move the vertices
//! with its own `skin_point`. The rest pose and the image are those of the figure without a skeleton. CPU only.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use sf_model_gen::kit::{Lod, P};
use sf_model_gen::v6::infantry::clips::{CLIPS_RON, Clips, FPS, LIMBS, NAMES};
use sf_model_gen::v6::infantry::config::{Config, Figure};
use sf_model_gen::v6::infantry::rig::{BONES, Skeleton, bone, corners, influence, skeleton};
use sf_model_gen::v6::infantry::{paint_static, ring_corners};
use sf_render::glam::Vec3;
use sf_render::glb::{AxisConvention, LoadedModel, load_glb};
use sf_render::mesh::MeshData;
use sf_render::skin::{AnimInstance, BAKE_FPS, BakedAnimation, MAX_BAKED_ROWS, skin_point};

use crate::infantry::MADE;

const IDLE: usize = 0;
const WALK: usize = 1;
const FIRE: usize = 2;
const DIE: usize = 3;

/// Both files as the engine loads them.
static LOADED: LazyLock<Vec<LoadedModel>> = LazyLock::new(|| {
    MADE.iter()
        .map(|(name, bytes)| load_glb(bytes, &AxisConvention::ENGINE).expect(name))
        .collect()
});

/// The skinned mesh of a level.
fn skin(m: &LoadedModel, lod: usize) -> &MeshData {
    let mut parts = m.levels[lod]
        .parts
        .iter()
        .filter(|p| !p.mesh.vertices.is_empty());
    let one = parts.next().expect("a mesh");
    assert!(parts.next().is_none(), "{} L{lod}: a second mesh", m.name);
    assert_eq!(one.mesh.skin.len(), one.mesh.vertices.len());
    &one.mesh
}

fn baked(m: &LoadedModel) -> &BakedAnimation {
    skin(m, 0).animation.as_deref().expect("clips")
}

/// The baked frame `i` of a clip.
fn row(b: &BakedAnimation, clip: usize, i: u32) -> AnimInstance {
    let c = &b.clips[clip];
    assert_eq!(c.name, NAMES[clip]);
    assert!(i <= c.frames);
    AnimInstance {
        start: c.start,
        frames: c.frames,
        pos: i as f32,
        _pad: 0,
    }
}

/// Where a point of the stance fixed to a bone is in a frame, metres.
fn carried(b: &BakedAnimation, clip: usize, i: u32, on: &str, p: P) -> Vec3 {
    let at = b.clips[clip].start + i;
    b.joint_matrix(at, bone(on) as u32)
        .transform_point3(Vec3::from(p.map(|v| v as f32 / 1000.0)))
}

fn posed(mesh: &MeshData, at: AnimInstance) -> Vec<Vec3> {
    let b = mesh.animation.as_deref().expect("clips");
    mesh.vertices
        .iter()
        .zip(&mesh.skin)
        .map(|(v, s)| skin_point(b, s, v.position, at))
        .collect()
}

fn shipped() -> (Config, Clips, Skeleton) {
    let c = Config::shipped();
    let s = skeleton(&c);
    (c, Clips::shipped(), s)
}

#[test]
fn the_skeleton_is_these_joints() {
    let (c, _, s) = shipped();
    let found: Vec<(&str, &str, &str)> = c
        .bones
        .iter()
        .map(|b| (b.name.as_str(), b.at.as_str(), b.on.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("root", "pelvis", ""),
            ("pelvis", "pelvis", "root"),
            ("chest", "waist", "pelvis"),
            ("head", "neck", "chest"),
            ("shoulder_l", "shoulder_l", "chest"),
            ("elbow_l", "elbow_l", "shoulder_l"),
            ("hand_l", "hand_l", "elbow_l"),
            ("shoulder_r", "shoulder_r", "chest"),
            ("elbow_r", "elbow_r", "shoulder_r"),
            ("hand_r", "hand_r", "elbow_r"),
            ("hip_l", "hip_l", "pelvis"),
            ("knee_l", "knee_l", "hip_l"),
            ("ankle_l", "ankle_l", "knee_l"),
            ("hip_r", "hip_r", "pelvis"),
            ("knee_r", "knee_r", "hip_r"),
            ("ankle_r", "ankle_r", "knee_r"),
            ("rifle", "grip", "root"),
        ]
    );
    assert_eq!(s.at[bone("root")][1], 0, "the root is on the ground");
    // In the file the bones are called `j_<bone>`: the mesh nodes have a `head` too.
    for (name, bytes) in MADE.iter() {
        let text = String::from_utf8_lossy(bytes);
        for b in BONES {
            let node = format!("\"name\":\"j_{b}\"");
            assert_eq!(text.matches(&node).count(), 1, "{name}: {b}");
        }
    }
}

#[test]
fn every_vertex_has_at_most_two_joints_and_weights_that_sum_to_one() {
    let (c, ..) = shipped();
    let mut shared = 0;
    for p in &c.parts {
        for lod in 0..3 {
            for (at, (joints, weights)) in corners(&c, p, Lod(lod)) {
                let sum: f32 = weights.iter().sum();
                assert!((sum - 1.0).abs() < 1e-6, "{} {at:?}: {sum}", p.name);
                assert!(weights.iter().all(|w| (0.0..=1.0).contains(w)));
                let used = weights.iter().filter(|w| **w > 0.0).count();
                assert!((1..=2).contains(&used), "{} {at:?}: {weights:?}", p.name);
                assert!(joints.iter().all(|j| usize::from(*j) < BONES.len()));
                shared += usize::from(used == 2);
            }
        }
    }
    assert!(shared > 0, "nothing bends");
    // The same in the files, at every level.
    for m in LOADED.iter() {
        for lod in 0..3 {
            for s in &skin(m, lod).skin {
                assert_eq!(s.weights.iter().map(|w| u32::from(*w)).sum::<u32>(), 255);
                assert!(s.weights.iter().filter(|w| **w > 0).count() <= 2);
            }
        }
    }
}

#[test]
fn a_ring_at_a_joint_is_shared_and_one_inside_a_bone_is_rigid() {
    let (c, _, s) = shipped();
    let part = |name: &str| c.parts.iter().find(|p| p.name == name).expect(name);
    let leg = part("leg_l");
    let (hip, knee) = (s.at[bone("hip_l")], s.at[bone("knee_l")]);
    let (h, k) = (bone("hip_l") as u8, bone("knee_l") as u8);
    assert_eq!(
        influence(&c, leg, knee),
        ([h, k, 0, 0], [0.5, 0.5, 0.0, 0.0])
    );
    let middle: P = [0, 1, 2].map(|q| (hip[q] + knee[q]) / 2);
    assert_eq!(
        influence(&c, leg, middle),
        ([h, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
    );
    // Half the blend down the shin: three quarters of the knee.
    let ankle = s.at[bone("ankle_l")];
    let shin = [0, 1, 2].map(|q| f64::from(ankle[q] - knee[q]));
    let len = shin.iter().map(|v| v * v).sum::<f64>().sqrt();
    let down: P =
        [0, 1, 2].map(|q| knee[q] + (shin[q] / len * f64::from(c.blend_mm) / 2.0).round() as i32);
    let (joints, w) = influence(&c, leg, down);
    assert_eq!(joints, [h, k, 0, 0]);
    assert!((w[1] - 0.75).abs() < 0.02, "{w:?}");
    // A part on one bone is rigid wherever a ring is.
    let helmet = part("nose");
    assert_eq!(influence(&c, helmet, knee).1, [1.0, 0.0, 0.0, 0.0]);
    // All corners of a ring hang on the same.
    for ring in ring_corners(&c, leg, Lod(0)) {
        let of = corners(&c, leg, Lod(0));
        assert!(ring.iter().all(|p| of[p] == of[&ring[0]]));
    }
}

/// The skeleton adds nothing to what stands there: the same vertices with the same place in the same image as the figure
/// written without one, and the rest row of the bake leaves them where they are.
#[test]
fn the_rest_pose_and_the_image_are_those_of_the_static_figure() {
    let c = Config::shipped();
    let mut figures: Vec<&Figure> = c.figures.iter().collect();
    figures.sort_by(|a, b| a.stem.cmp(&b.stem));
    for (m, f) in LOADED.iter().zip(figures) {
        let still = load_glb(&paint_static(&c, f), &AxisConvention::ENGINE).expect("loads");
        for lod in 0..3 {
            // Tenths of a millimetre, and 1/4096 of the image.
            let key = |p: Vec3, uv: [f32; 2]| {
                (
                    (p * 10_000.0).round().as_ivec3().to_array(),
                    uv.map(|v| (v * 4096.0).round() as i32),
                )
            };
            let mesh = skin(m, lod);
            let mut a: Vec<_> = posed(mesh, AnimInstance::REST)
                .into_iter()
                .zip(&mesh.uvs)
                .map(|(p, uv)| key(p, *uv))
                .collect();
            let mut b = Vec::new();
            for p in &still.levels[lod].parts {
                assert!(p.parent.is_none(), "the parts stand side by side");
                for (v, uv) in p.mesh.vertices.iter().zip(&p.mesh.uvs) {
                    b.push(key(p.rest.transform_point3(Vec3::from(v.position)), *uv));
                }
            }
            a.sort_unstable();
            b.sort_unstable();
            assert_eq!(a.len(), b.len(), "{} L{lod}", m.name);
            assert!(a == b, "{} L{lod}: a vertex moved", m.name);
            let image = still.levels[lod]
                .parts
                .iter()
                .find_map(|p| p.mesh.texture.clone())
                .expect("an image");
            assert!(mesh.texture.as_ref() == Some(&image), "{} L{lod}", m.name);
        }
    }
}

/// The jog fits the ground: the numbers of the clip, of the look file and of the unit are one speed, and the tip of a boot
/// that is on the ground stays on its spot there while the man goes on.
#[test]
fn the_walk_is_planted_at_the_units_speed() {
    let (_, clips, s) = shipped();
    let defs = sf_data::units::UnitDefs::embedded();
    let kind = defs.kind_of("rifleman").expect("the role");
    let units = defs.sim_units();
    let unit = units.iter().find(|u| u.kind == kind).expect("the unit");
    // Cells a tick in 16.16 fixed point; a cell is 4 m and a tick 50 ms.
    let speed = unit.speed_per_tick.raw() as f64 / 65_536.0 * 4.0 * 20.0;
    assert!((2.79..2.81).contains(&speed), "{speed}");
    assert!((clips.walk.speed() - speed).abs() < 0.01, "{speed}");
    let look = sf_data::anim_look::AnimLook::embedded();
    for (name, _) in MADE.iter() {
        let own = f64::from(look.stride_speed_of(&format!("set_v6/{name}")));
        assert!((clips.walk.speed() - own).abs() < 1e-3, "{name}: {own}");
    }
    let frames = clips.frames(WALK) as u32;
    for m in LOADED.iter() {
        let b = baked(m);
        for (ankle, lands) in [("ankle_r", 0), ("ankle_l", frames / 2)] {
            let at = s.at[bone(ankle)];
            let tip = [at[0] + clips.walk.toe_mm, 0, at[2]];
            let mut first: Option<Vec3> = None;
            let mut on_ground = 0;
            for i in 0..frames {
                if f64::from(i) / f64::from(frames) > f64::from(clips.walk.stance) / 1000.0 {
                    break;
                }
                let t = i as f32 / FPS as f32;
                let p = carried(b, WALK, (lands + i) % frames, ankle, tip)
                    + Vec3::X * clips.walk.speed() as f32 * t;
                let slide = p.distance(*first.get_or_insert(p));
                assert!(slide < 0.001, "{} {ankle} frame {i}: {slide}", m.name);
                assert!(p.y.abs() < 0.001, "{} {ankle} frame {i}: {p}", m.name);
                on_ground += 1;
            }
            assert_eq!(on_ground, 9, "frames on the ground");
            // And in the air it is lifted.
            let top = (0..frames)
                .map(|i| carried(b, WALK, i, ankle, at).y)
                .fold(0.0, f32::max);
            assert!(top > 0.25, "{} {ankle}: {top}", m.name);
        }
    }
}

#[test]
fn the_loops_close() {
    for m in LOADED.iter() {
        let b = baked(m);
        for clip in [IDLE, WALK] {
            let c = &b.clips[clip];
            for j in 0..b.joints {
                let (first, last) = (
                    b.joint_matrix(c.start, j),
                    b.joint_matrix(c.start + c.frames, j),
                );
                assert!(
                    first.abs_diff_eq(last, 1e-5),
                    "{} {}: {}",
                    m.name,
                    c.name,
                    BONES[j as usize]
                );
            }
        }
        // They move: the idle man too, by more than a pixel of the start zoom at the barrel.
        let tip = Config::shipped().muzzle_at();
        for clip in [IDLE, WALK] {
            let far = (0..=b.clips[clip].frames)
                .map(|i| {
                    carried(b, clip, i, "rifle", tip).distance(carried(b, clip, 0, "rifle", tip))
                })
                .fold(0.0, f32::max);
            assert!(far > 0.05, "{} {}: {far}", m.name, NAMES[clip]);
        }
    }
}

#[test]
fn no_leg_or_arm_is_stretched_in_any_frame() {
    let (c, clips, s) = shipped();
    for (clip, name) in NAMES.iter().enumerate() {
        for i in 0..=clips.frames(clip) {
            let p = clips.solve(&s, c.muzzle_at(), clip, i);
            for (limb, miss) in LIMBS.iter().zip(p.miss) {
                assert!(
                    miss < 0.1,
                    "{name} frame {i}: {} misses by {miss:.1} mm",
                    limb[2]
                );
            }
        }
    }
}

#[test]
fn nothing_goes_under_the_ground_and_the_dead_man_lies_on_it() {
    for m in LOADED.iter() {
        let mesh = skin(m, 0);
        let b = baked(m);
        let mut lowest = [f32::MAX; 4];
        for (clip, low) in lowest.iter_mut().enumerate() {
            for i in 0..=b.clips[clip].frames {
                for p in posed(mesh, row(b, clip, i)) {
                    *low = low.min(p.y);
                }
            }
        }
        println!("{}: lowest point per clip {lowest:?}", m.name);
        // Half a pixel of the start zoom, in the fall only; the man who stands does not sink.
        assert!(lowest[DIE] > -0.035, "{lowest:?}");
        for clip in [IDLE, WALK, FIRE] {
            assert!(lowest[clip] > -0.012, "{}: {lowest:?}", NAMES[clip]);
        }
        let end = posed(mesh, row(b, DIE, b.clips[DIE].frames));
        let top = end.iter().map(|p| p.y).fold(0.0, f32::max);
        let flat = end.iter().filter(|p| p.y < 0.3).count() * 100 / end.len();
        let touching = end.iter().filter(|p| p.y.abs() < 0.03).count();
        println!("{}: lies {top:.2} m high, {flat} % under 0.3 m", m.name);
        assert!(top < 0.6, "{top}");
        assert!(flat >= 75, "{flat} %");
        assert!(touching > 50, "{touching} vertices on the ground");
        // The rifle lies too.
        let rifle = carried(
            b,
            DIE,
            b.clips[DIE].frames,
            "rifle",
            Config::shipped().muzzle_at(),
        );
        assert!(rifle.y < 0.12, "{rifle}");
    }
}

/// The engine does not move an anchor with a bone, so the flash is drawn at the `muzzle` of the stance. It shows for
/// 0.08 s (`flash_bullet` of `effects.ron`): frames 0, 1 and 2. A pixel at the start zoom is about 50 mm.
#[test]
fn the_barrel_tip_is_at_the_muzzle_while_the_flash_shows() {
    let tip = Config::shipped().muzzle_at();
    let muzzle = Vec3::from(tip.map(|v| v as f32 / 1000.0));
    for m in LOADED.iter() {
        let b = baked(m);
        let off: Vec<f32> = (0..=b.clips[FIRE].frames)
            .map(|i| carried(b, FIRE, i, "rifle", tip).distance(muzzle))
            .collect();
        println!("{}: tip off the muzzle {off:.3?}", m.name);
        assert!(off[..3].iter().all(|d| *d < 0.05), "{off:?}");
        // It is a shot, and it ends on the stance.
        assert!(off.iter().any(|d| *d > 0.1), "no recoil: {off:?}");
        assert!(off[off.len() - 1] < 1e-3, "{off:?}");
    }
}

#[test]
fn the_hands_stay_on_the_rifle() {
    let (_, _, s) = shipped();
    for m in LOADED.iter() {
        let b = baked(m);
        for clip in [IDLE, WALK, FIRE] {
            for i in 0..=b.clips[clip].frames {
                for hand in ["hand_l", "hand_r"] {
                    let p = s.at[bone(hand)];
                    let off =
                        carried(b, clip, i, hand, p).distance(carried(b, clip, i, "rifle", p));
                    assert!(
                        off < 0.002,
                        "{} {} frame {i}: {hand} {off}",
                        m.name,
                        NAMES[clip]
                    );
                }
            }
        }
    }
}

#[test]
fn the_clips_fit_the_engine_and_checker_limits() {
    assert_eq!(FPS, BAKE_FPS as i32);
    assert_eq!(NAMES, sf_render::anim::CLIP_NAMES);
    for m in LOADED.iter() {
        let b = baked(m);
        assert_eq!(b.joints as usize, BONES.len());
        let clips: Vec<(&str, u32)> = b
            .clips
            .iter()
            .map(|c| (c.name.as_str(), c.frames))
            .collect();
        assert_eq!(
            clips,
            [("idle", 120), ("walk", 18), ("fire", 12), ("die", 36)]
        );
        // The rest pose and a row more than frames per clip.
        assert_eq!((b.width(), b.height()), (51, 191));
        assert!(b.height() as usize <= MAX_BAKED_ROWS && b.height() <= 1024);
        assert_eq!(b.gpu_bytes(), 155_856);
        // All levels play the same bake.
        for lod in 1..3 {
            assert!(skin(m, lod).animation.as_deref() == Some(b));
        }
    }
}

/// The level of detail goes by the diameter of the box that holds every pose of every clip. At the start zoom a metre is
/// 19.3 pixels and `lod_px` of the pack has 60 for level 0, so a box over 3.10 m would draw every soldier with the 1300
/// triangles of the close level.
#[test]
fn the_union_box_keeps_level_one_at_the_start_zoom() {
    for m in LOADED.iter() {
        let mesh = skin(m, 0);
        let at: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.position).collect();
        let (lo, hi) = baked(m).pose_bounds(&at, &mesh.skin).expect("a box");
        println!("{}: box {lo} to {hi}, {:.3} m", m.name, lo.distance(hi));
        assert!(lo.distance(hi) * 19.3 < 60.0, "{:.3} m", lo.distance(hi));
        // The click box and the contact shadow grow with it.
        assert!(lo.x > -1.1 && hi.x < 1.1 && lo.z > -0.8 && hi.z < 0.8);
        // And it holds what it should: every vertex of every frame.
        for clip in 0..NAMES.len() {
            for i in 0..=baked(m).clips[clip].frames {
                for p in posed(mesh, row(baked(m), clip, i)) {
                    assert!(p.cmpge(lo - 1e-3).all() && p.cmple(hi + 1e-3).all(), "{p}");
                }
            }
        }
    }
}

#[test]
fn a_bad_clip_file_is_refused_with_the_field_named() {
    let rows = [
        ("stance: 450", "stance: 0", "walk.stance: 0"),
        ("travel_mm: 756", "travel_mm: 0", "walk.travel_mm: 0"),
        (
            "swing_peak: 300",
            "swing_peak: 1000",
            "walk.swing_peak: 1000",
        ),
        ("heel_from: 550", "heel_from: 1000", "walk.heel_from: 1000"),
        ("lift_mm: 170", "lift_mm: 1700", "walk.lift_mm: 1700"),
        ("ms: 600", "ms: 610", "walk.ms: 610"),
        ("ms: 4000", "ms: 80000", "idle.ms: 80000"),
        (
            "rifle: (-60, -40, -20)",
            "rifle: (-6000, -40, -20)",
            "walk.rifle: [",
        ),
        ("ms: 1200", "ms: 1300", "].at: 1200 must be the end, 1300"),
        ("lift_mm: 170, ", "", "lift_mm"),
        ("lift_mm: 170", "lift: 1, lift_mm: 170", "lift"),
        (
            "at: 130",
            "at: 0",
            "die.keys[1].at: 0 does not come after 0",
        ),
        ("dropped: 1000", "dropped: 1001", "dropped: 1001"),
    ];
    let mut names = BTreeSet::new();
    for (from, to, says) in rows {
        assert!(CLIPS_RON.contains(from), "{from}");
        let e = Clips::parse(&CLIPS_RON.replacen(from, to, 1)).expect_err(from);
        assert!(e.contains(says), "{from}: {e}");
        names.insert(says);
    }
    assert_eq!(names.len(), rows.len(), "a row twice");
    // A loop that does not end where it starts, a clip that starts late, one of a single pose, a pose out of range.
    let idle = |keys: &str| {
        let a = CLIPS_RON.find("    idle: (").expect("idle");
        // The two lines of comment and the clip after it stay.
        let b = CLIPS_RON.find("    // A jog at the speed").expect("walk");
        Clips::parse(&format!(
            "{}    idle: (ms: 1000, keys: [{keys}]),\n{}",
            &CLIPS_RON[..a],
            &CLIPS_RON[b..]
        ))
    };
    assert!(idle("(at: 0, pose: ()), (at: 1000, pose: ())").is_ok());
    for (keys, says) in [
        (
            "(at: 0, pose: ()), (at: 1000, pose: (pelvis: (0, 1, 0)))",
            "idle.keys[1].pose: a loop ends on the pose it starts with",
        ),
        (
            "(at: 10, pose: ()), (at: 1000, pose: ())",
            "idle.keys[0].at: 10 must be 0",
        ),
        ("(at: 0, pose: ())", "idle.keys: 1"),
        (
            "(at: 0, pose: ()), (at: 500, pose: (pelvis: (0, 2001, 0))), (at: 1000, pose: ())",
            "idle.keys[1].pose.pelvis",
        ),
        (
            "(at: 0, pose: ()), (at: 500, pose: (head_turn: (0, 20001, 0))), (at: 1000, pose: ())",
            "idle.keys[1].pose.head_turn",
        ),
        (
            "(at: 0, pose: ()), (at: 500, pose: (hat: (0, 0, 0))), (at: 1000, pose: ())",
            "hat",
        ),
    ] {
        let e = idle(keys).expect_err(keys);
        assert!(e.contains(says), "{keys}: {e}");
    }
}
