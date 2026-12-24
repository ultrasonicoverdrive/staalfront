//! Skinned meshes and baked clips (WP11.7e-1) on a hand-built skinned GLB: the two-joint bar of
//! `glb::skinned_writer::bar`, loaded by the engine's loader and drawn by its renderer offscreen.
//!
//! - the loader reads the skin and the clips; the baked texture has the expected size;
//! - the baked poses match the pose worked out by hand (the bend is a rotation about the joint at
//!   `y = 1`), at a frame, between two frames and across the loop at the clip end; STEP holds;
//! - the GPU draws where the CPU copy of the shader math (`skin::skin_point`) says, for the rest
//!   pose, a frame, a blend and the loop, and two instances of one draw call in two poses;
//! - a scene of rigid models never uses the skinned pipeline;
//! - the refusals: CUBICSPLINE, too many joints, morph targets, a skin without inverse bind
//!   matrices, more than four influences, each with its message.

use glam::{Mat4, Quat, Vec3};
use sf_render::glb::skinned_writer::{self, ChannelSpec, ClipSpec, JointNode, SkinnedSpec};
use sf_render::glb::{self, AxisConvention, LoadedModel, load_glb};
use sf_render::mesh::MeshData;
use sf_render::model::{BUILTIN_MESHES, MeshId};
use sf_render::scene::Instance;
use sf_render::skin::{AnimInstance, Animator, BAKE_FPS, BakedAnimation, skin_point};
use sf_render::{GpuOptions, Renderer};

const COLOR: [f32; 3] = [0.9, 0.6, 0.1];
const W: u32 = 128;
const H: u32 = 128;

fn load(spec: &SkinnedSpec) -> Result<LoadedModel, glb::GlbError> {
    load_glb(&skinned_writer::write(spec), &AxisConvention::ENGINE)
}

fn bar() -> LoadedModel {
    load(&skinned_writer::bar(COLOR)).expect("the bar loads")
}

fn skin_mesh(model: &LoadedModel) -> &MeshData {
    let part = model.levels[0]
        .parts
        .iter()
        .find(|p| p.name == "skin")
        .expect("a skin part");
    &part.mesh
}

fn baked(model: &LoadedModel) -> &BakedAnimation {
    skin_mesh(model).animation.as_deref().expect("baked clips")
}

fn at(clip: &sf_render::skin::BakedClip, pos: f32) -> AnimInstance {
    AnimInstance {
        start: clip.start,
        frames: clip.frames,
        pos,
        tone: 0.0,
    }
}

/// The bar's upper box turned by `deg` about `+Z` around the joint at `(0, 1, 0)`.
fn bent(p: Vec3, deg: f32) -> Vec3 {
    let pivot = Vec3::new(0.0, 1.0, 0.0);
    pivot + Quat::from_rotation_z(deg.to_radians()) * (p - pivot)
}

fn close(a: Vec3, b: Vec3) -> bool {
    (a - b).abs().max_element() < 1e-4
}

/// Vertex 0 of the upper box: the top face's first corner `(-0.1, 2, -0.1)`.
const TIP: usize = 24;

#[test]
fn the_loader_reads_the_skin_and_the_clips() {
    let model = bar();
    let mesh = skin_mesh(&model);
    assert_eq!(mesh.vertices.len(), 48);
    assert_eq!(mesh.skin.len(), 48);
    assert!(mesh.is_skinned());
    let b = baked(&model);
    assert_eq!(b.joints, 2);
    let clips: Vec<(&str, u32, u32)> = b
        .clips
        .iter()
        .map(|c| (c.name.as_str(), c.start, c.frames))
        .collect();
    // bend 1 s = 30 frames, jump 2/30 s = 2, lift 0.5 s = 15; row 0 is the rest pose.
    assert_eq!(
        clips,
        vec![("bend", 1, 30), ("jump", 32, 2), ("lift", 35, 15)]
    );
    assert_eq!(BAKE_FPS, 30);
    assert_eq!((b.width(), b.height()), (6, 51));
    assert_eq!(b.gpu_bytes(), 6 * 51 * 16);
    // Every vertex of the lower box is on joint 0, of the upper one on joint 1, weight 255.
    for (i, s) in mesh.skin.iter().enumerate() {
        assert_eq!(s.joints[0], u8::from(i >= 24), "vertex {i}");
        assert_eq!(s.weights, [255, 0, 0, 0], "vertex {i}");
    }
}

#[test]
fn the_rest_pose_is_the_bind_pose() {
    let model = bar();
    let b = baked(&model);
    // The inverse bind matrices undo the joints' rest transforms: identity in row 0.
    for j in 0..2 {
        assert!(
            b.joint_matrix(0, j).abs_diff_eq(Mat4::IDENTITY, 1e-6),
            "joint {j}: {:?}",
            b.joint_matrix(0, j)
        );
    }
    let mesh = skin_mesh(&model);
    let p = mesh.vertices[TIP].position;
    assert!(close(
        skin_point(b, &mesh.skin[TIP], p, AnimInstance::REST),
        Vec3::from(p)
    ));
}

#[test]
fn the_bend_matches_the_pose_worked_out_by_hand() {
    let model = bar();
    let b = baked(&model);
    let bend = &b.clips[b.clip("bend").unwrap()];
    let mesh = skin_mesh(&model);
    let (s, p) = (&mesh.skin[TIP], mesh.vertices[TIP].position);
    let tip = Vec3::from(p);
    let pose = |pos| skin_point(b, s, p, at(bend, pos));
    // Frame 10 = 10/30 s = 30 degrees (90 degrees over 1 s, LINEAR).
    assert!(close(pose(10.0), bent(tip, 30.0)), "{:?}", pose(10.0));
    assert!(close(pose(0.0), tip));
    // Half way between frames 10 and 11: the mean of their poses.
    let mid = (bent(tip, 30.0) + bent(tip, 33.0)) * 0.5;
    assert!(close(pose(10.5), mid), "{:?} vs {mid:?}", pose(10.5));
    // Frame 29 (87 degrees) blends into the end row, the last key (90 degrees), which a
    // one-shot clip holds.
    let end = (bent(tip, 87.0) + bent(tip, 90.0)) * 0.5;
    assert!(close(pose(29.5), end), "{:?} vs {end:?}", pose(29.5));
    assert!(close(pose(30.0), bent(tip, 90.0)), "{:?}", pose(30.0));
    // The lower box does not move.
    assert!(close(
        skin_point(b, &mesh.skin[0], mesh.vertices[0].position, at(bend, 17.0)),
        Vec3::from(mesh.vertices[0].position)
    ));
}

#[test]
fn step_holds_its_key() {
    let model = bar();
    let b = baked(&model);
    let lift = &b.clips[b.clip("lift").unwrap()];
    let mesh = skin_mesh(&model);
    let y = |frame: f32| skin_point(b, &mesh.skin[0], [0.0; 3], at(lift, frame)).y;
    // Keys at 0 s (y 0) and 0.25 s (y 0.5): frame 7 is 0.233 s, frame 8 0.267 s.
    assert!(y(7.0).abs() < 1e-6, "{}", y(7.0));
    assert!((y(8.0) - 0.5).abs() < 1e-6, "{}", y(8.0));
}

#[test]
fn the_animator_maps_seconds_to_frames() {
    let model = bar();
    let b = baked(&model);
    let bend = b.clip("bend").unwrap();
    let a = Animator::pose(b, bend, 1.0 + 10.0 / 30.0, true);
    assert_eq!((a.start, a.frames), (1, 30));
    assert!((a.pos - 10.0).abs() < 1e-3, "{}", a.pos);
    let held = Animator::pose(b, bend, 5.0, false);
    assert_eq!(held.pos, 30.0, "a one-shot clip ends on its last key");
    assert_eq!(Animator::pose(b, 99, 1.0, true), AnimInstance::REST);
    // Exactly one clip length wraps to frame 0, never to `frames`.
    assert!(Animator::pose(b, bend, 1.0, true).pos < 30.0);
}

#[test]
fn weights_are_scaled_to_a_whole_vertex() {
    let mut spec = skinned_writer::bar(COLOR);
    for w in &mut spec.weights[..24] {
        *w = [2.0, 0.0, 0.0, 0.0];
    }
    spec.weights[1] = [0.3, 0.3, 0.3, 0.3];
    spec.joints_attr[1] = [0, 1, 0, 1];
    let model = load(&spec).unwrap();
    let mesh = skin_mesh(&model);
    assert_eq!(mesh.skin[0].weights, [255, 0, 0, 0]);
    let sum: u32 = mesh.skin[1].weights.iter().map(|&w| u32::from(w)).sum();
    assert_eq!(sum, 255, "{:?}", mesh.skin[1].weights);
    // A vertex with weight 2 on joint 0 is drawn where weight 1 puts it.
    let b = baked(&model);
    let bend = &b.clips[0];
    let p = mesh.vertices[0].position;
    assert!(close(
        skin_point(b, &mesh.skin[0], p, at(bend, 12.0)),
        Vec3::from(p)
    ));
}

#[test]
fn the_bounds_hold_every_baked_pose() {
    let model = bar();
    let bounds = assert_bounds_hold(&model);
    // The rest pose alone is x -0.1..0.1; the bend (90 degrees at its end) reaches past
    // x = -1.0 and the jump to x = 1.1.
    assert!(
        bounds.min.x <= -1.0 && bounds.max.x >= 1.1 - 1e-4,
        "{bounds:?}"
    );
    // The box a unit is picked, marked and measured by is that of the rest pose alone (WP11.13c), whatever the clips
    // reach.
    let (lo, hi) = skin_mesh(&model)
        .vertices
        .iter()
        .map(|v| Vec3::from(v.position))
        .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)));
    assert!((bounds.rest_min - lo).length() < 1e-5 && (bounds.rest_max - hi).length() < 1e-5);
    assert!(
        bounds.rest_diameter() < 0.8 * bounds.diameter(),
        "{bounds:?}"
    );
}

/// Every vertex of the skin part at every half frame of every clip lies in `bounds_of`.
fn assert_bounds_hold(model: &LoadedModel) -> sf_render::model::ModelBounds {
    let bounds = glb::bounds_of(model);
    let b = baked(model);
    let mesh = skin_mesh(model);
    for clip in &b.clips {
        for f in 0..=clip.frames * 2 {
            let pos = f as f32 * 0.5;
            for (v, s) in mesh.vertices.iter().zip(&mesh.skin) {
                let q = skin_point(b, s, v.position, at(clip, pos));
                assert!(
                    q.cmpge(bounds.min - 1e-4).all() && q.cmple(bounds.max + 1e-4).all(),
                    "{} at {pos}: {q:?} outside {:?}..{:?}",
                    clip.name,
                    bounds.min,
                    bounds.max
                );
                assert!(q.length() <= bounds.reach + 1e-4);
            }
        }
    }
    bounds
}

#[test]
fn a_scaled_model_scales_its_clips() {
    let model = bar();
    let big = model.scaled(2.0);
    let (b, b2) = (baked(&model), baked(&big));
    let (m, m2) = (skin_mesh(&model), skin_mesh(&big));
    let bend = at(&b.clips[0], 20.0);
    let p = skin_point(b, &m.skin[TIP], m.vertices[TIP].position, bend);
    let p2 = skin_point(b2, &m2.skin[TIP], m2.vertices[TIP].position, bend);
    assert!(close(p2, p * 2.0), "{p2:?} vs {p:?}");
}

#[test]
fn the_loader_refuses_what_it_cannot_skin_with_a_message() {
    let message = |s: &SkinnedSpec| load(s).unwrap_err().to_string();

    let mut cubic = skinned_writer::bar(COLOR);
    cubic.clips[0].channels[0].interpolation = "CUBICSPLINE".into();
    // Three values a key (in-tangent, value, out-tangent), as glTF writes it.
    cubic.clips[0].channels[0].values = [0.0, 0.0, 0.0, 1.0].repeat(6);
    let m = message(&cubic);
    assert!(m.contains("CUBICSPLINE"), "{m}");

    let mut many = skinned_writer::bar(COLOR);
    many.joints = (0..65)
        .map(|i| JointNode {
            name: format!("j{i}"),
            parent: (i > 0).then(|| i - 1),
            ..JointNode::default()
        })
        .collect();
    many.inverse_bind = Some(vec![skinned_writer::translation([0.0; 3]); 65]);
    many.clips.clear();
    let m = message(&many);
    assert!(m.contains("65 joints (at most 64)"), "{m}");

    let mut morph = skinned_writer::bar(COLOR);
    morph.morph_target = true;
    let m = message(&morph);
    assert!(m.contains("morph targets"), "{m}");

    let mut morph_clip = skinned_writer::bar(COLOR);
    morph_clip.clips.push(ClipSpec {
        name: "blink".into(),
        channels: vec![ChannelSpec {
            joint: 0,
            path: "weights".into(),
            interpolation: "LINEAR".into(),
            times: vec![0.0, 1.0],
            values: vec![0.0, 1.0],
        }],
    });
    let m = message(&morph_clip);
    assert!(m.contains("morph target weights"), "{m}");

    let mut no_ibm = skinned_writer::bar(COLOR);
    no_ibm.inverse_bind = None;
    let m = message(&no_ibm);
    assert!(m.contains("a skin without inverse bind matrices"), "{m}");

    let mut eight = skinned_writer::bar(COLOR);
    eight.second_influences = true;
    let m = message(&eight);
    assert!(m.contains("more than four joint influences"), "{m}");

    let mut far = skinned_writer::bar(COLOR);
    far.joints_attr[0] = [7, 0, 0, 0];
    let m = message(&far);
    assert!(m.contains("names joint 7 of a skin with 2 joints"), "{m}");

    let mut zero = skinned_writer::bar(COLOR);
    zero.weights[0] = [0.0; 4];
    let m = message(&zero);
    assert!(m.contains("weights are all zero"), "{m}");
}

// --- On the GPU -------------------------------------------------------------------------------

fn renderer() -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(W, H, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_background([0, 0, 0]);
    r
}

/// Seen from `+Z`, x -2..3 and y -1.5..3.5 on the 128 x 128 image (25.6 px a metre).
fn view_proj() -> Mat4 {
    let view = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::orthographic(-2.0, 3.0, -1.5, 3.5, 0.1, 20.0);
    proj * view
}

fn pixel_of(p: Vec3) -> (u32, u32) {
    let c = view_proj().project_point3(p);
    (
        ((c.x + 1.0) * 0.5 * W as f32) as u32,
        ((1.0 - c.y) * 0.5 * H as f32) as u32,
    )
}

fn drawn(img: &sf_render::image::Rgba8, p: Vec3) -> bool {
    let (x, y) = pixel_of(p);
    img.pixel(x, y)[..3].iter().any(|&c| c > 20)
}

/// The centre of the upper box (vertices 24..48) for `anim`, moved by `offset`, by the CPU copy.
fn upper_centre(model: &LoadedModel, anim: AnimInstance, offset: Vec3) -> Vec3 {
    let (b, mesh) = (baked(model), skin_mesh(model));
    let sum: Vec3 = (24..48)
        .map(|i| skin_point(b, &mesh.skin[i], mesh.vertices[i].position, anim))
        .sum();
    sum / 24.0 + offset
}

fn instance(offset: Vec3) -> Instance {
    Instance {
        model: Mat4::from_translation(offset).to_cols_array_2d(),
        color: [1.0; 4],
    }
}

/// Upload the bar, draw `instances` with `anims`, read back.
fn draw(
    r: &mut Renderer,
    model: &LoadedModel,
    instances: &[Instance],
    anims: Option<&[AnimInstance]>,
) -> sf_render::image::Rgba8 {
    let set = glb::model_set(std::slice::from_ref(model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    r.set_view_proj(view_proj());
    let id = MeshId(BUILTIN_MESHES as u16);
    r.set_mesh_instances(id, instances);
    if let Some(a) = anims {
        r.set_mesh_animation(id, a);
    }
    r.render_to_image().unwrap()
}

#[test]
fn the_gpu_draws_the_pose_the_cpu_works_out() {
    let mut r = renderer();
    let model = bar();
    let b = baked(&model).clone();
    let jump = b.clips[b.clip("jump").unwrap()].clone();
    let bend = b.clips[b.clip("bend").unwrap()].clone();
    let one = [instance(Vec3::ZERO)];

    // No animation given: the rest pose, upright at x = 0.
    let img = draw(&mut r, &model, &one, None);
    assert!(drawn(&img, Vec3::new(0.0, 1.5, 0.0)));
    assert!(!drawn(&img, Vec3::new(1.0, 1.5, 0.0)));

    // jump frame 1: the whole bar at x = 1.
    let img = draw(&mut r, &model, &one, Some(&[at(&jump, 1.0)]));
    let c = upper_centre(&model, at(&jump, 1.0), Vec3::ZERO);
    assert!(close(c, Vec3::new(1.0, 1.5, 0.0)), "{c:?}");
    assert!(drawn(&img, c));
    assert!(!drawn(&img, Vec3::new(0.0, 1.5, 0.0)));
    assert!(!drawn(&img, Vec3::new(0.5, 1.5, 0.0)));

    // Half way between frame 0 (x 0) and frame 1 (x 1): x = 0.5, neither end.
    let img = draw(&mut r, &model, &one, Some(&[at(&jump, 0.5)]));
    let c = upper_centre(&model, at(&jump, 0.5), Vec3::ZERO);
    assert!(close(c, Vec3::new(0.5, 1.5, 0.0)), "{c:?}");
    assert!(drawn(&img, c));
    assert!(!drawn(&img, Vec3::new(0.0, 1.5, 0.0)));
    assert!(!drawn(&img, Vec3::new(1.0, 1.5, 0.0)));

    // The loop: half way from the last frame (x 1) back to frame 0 (x 0) is x = 0.5 again.
    let img = draw(&mut r, &model, &one, Some(&[at(&jump, 1.5)]));
    let c = upper_centre(&model, at(&jump, 1.5), Vec3::ZERO);
    assert!(close(c, Vec3::new(0.5, 1.5, 0.0)), "{c:?}");
    assert!(drawn(&img, c));
    assert!(!drawn(&img, Vec3::new(1.0, 1.5, 0.0)));

    // bend, last frame (29 = 87 degrees): the upper box lies nearly along -X.
    let img = draw(&mut r, &model, &one, Some(&[at(&bend, 29.0)]));
    let c = upper_centre(&model, at(&bend, 29.0), Vec3::ZERO);
    assert!(close(c, bent(Vec3::new(0.0, 1.5, 0.0), 87.0)), "{c:?}");
    assert!(drawn(&img, c));
    assert!(!drawn(&img, Vec3::new(0.0, 1.7, 0.0)));
    assert_eq!(r.draw_stats().skinned_draw_calls, 1);
}

#[test]
fn two_instances_in_one_draw_take_two_poses() {
    let mut r = renderer();
    let model = bar();
    let b = baked(&model).clone();
    let bend = b.clips[b.clip("bend").unwrap()].clone();
    let (left, right) = (Vec3::new(-0.5, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0));
    let instances = [instance(left), instance(right)];
    let anims = [at(&bend, 0.0), at(&bend, 29.0)];
    let img = draw(&mut r, &model, &instances, Some(&anims));
    let stats = r.draw_stats();
    assert_eq!((stats.skinned_draw_calls, stats.skinned_instances), (1, 2));
    // The left one upright, the right one bent over.
    let up = upper_centre(&model, anims[0], left);
    let over = upper_centre(&model, anims[1], right);
    assert!(drawn(&img, up), "{up:?}");
    assert!(drawn(&img, over), "{over:?}");
    assert!(!drawn(&img, right + Vec3::new(0.0, 1.7, 0.0)));
    assert!(!drawn(
        &img,
        left + bent(Vec3::new(0.0, 1.7, 0.0), 87.0) + Vec3::new(-0.1, 0.0, 0.0)
    ));
}

/// WP11.13b-1: the tone of a man lights the vertices marked `TONED` and no other, on each instance by itself.
#[test]
fn a_tone_lights_the_marked_vertices_and_no_other() {
    use sf_render::skin::TONED;
    let mut r = renderer();
    let mut model = bar();
    let part = model.levels[0]
        .parts
        .iter_mut()
        .find(|p| p.name == "skin")
        .unwrap();
    for v in &mut std::sync::Arc::make_mut(&mut part.mesh).skin[24..48] {
        assert_eq!(v.weights[3], 0);
        v.joints[3] = TONED;
    }
    let (left, right) = (Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0));
    let anims = [
        AnimInstance::REST,
        AnimInstance {
            tone: -0.5,
            ..AnimInstance::REST
        },
    ];
    let instances = [instance(left), instance(right)];
    let img = draw(&mut r, &model, &instances, Some(&anims));
    let at = |p: Vec3| {
        let (x, y) = pixel_of(p);
        img.pixel(x, y)
    };
    let (upper, lower) = (Vec3::new(0.0, 1.5, 0.0), Vec3::new(0.0, 0.4, 0.0));
    println!(
        "marked {:?} and {:?}, not marked {:?} and {:?}",
        at(left + upper),
        at(right + upper),
        at(left + lower),
        at(right + lower)
    );
    assert!(at(left + lower)[0] > 60);
    assert_eq!(at(left + lower), at(right + lower), "not marked");
    // Half the linear light is about 0.73 of the sRGB value.
    let ratio = f32::from(at(right + upper)[0]) / f32::from(at(left + upper)[0]);
    assert!((0.66..0.80).contains(&ratio), "{ratio}");
}

#[test]
fn rigid_models_never_use_the_skinned_pipeline() {
    let mut r = renderer();
    let rigid = load_glb(
        &glb::writer::write(&glb::writer::orientation(&AxisConvention::ENGINE)),
        &AxisConvention::ENGINE,
    )
    .unwrap();
    let set = glb::model_set(std::slice::from_ref(&rigid), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    r.set_view_proj(view_proj());
    for id in 0..set.mesh_count() {
        r.set_mesh_instances(MeshId(id as u16), &[instance(Vec3::ZERO)]);
    }
    r.render_to_image().unwrap();
    let stats = r.draw_stats();
    assert!(stats.dynamic_draw_calls > 0);
    assert_eq!((stats.skinned_draw_calls, stats.skinned_instances), (0, 0));
    assert_eq!(r.animation_stats().textures, 0);

    // The bar: one baked texture of 6 x 51 texels of 16 bytes.
    draw(&mut r, &bar(), &[instance(Vec3::ZERO)], None);
    let a = r.animation_stats();
    assert_eq!((a.textures, a.bytes), (1, 4896));
}

/// What a skinned draw costs (a measurement, not a test that can fail): 500 bars in one draw call,
/// once rigid (the same mesh with its skin taken off) and once skinned with every instance at
/// another time of `bend`, alternating, five rounds; the mean of `render_to_image` over 50 frames
/// and, where the adapter has timestamp queries, the GPU time of the frame.
/// `cargo test --release -p sf_render --test skinning what_a_skinned_draw_costs -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, run by hand in release"]
fn what_a_skinned_draw_costs() {
    use std::time::Instant;
    let model = bar();
    let skinned = glb::model_set(std::slice::from_ref(&model), &glb::DEFAULT_SWITCH_PX).unwrap();
    let mut rigid = skinned.extra_meshes().to_vec();
    for m in &mut rigid {
        let m = std::sync::Arc::make_mut(m);
        m.skin.clear();
        m.animation = None;
    }
    let b = baked(&model).clone();
    let instances: Vec<Instance> = (0..500)
        .map(|i| {
            instance(Vec3::new(
                -1.9 + (i % 25) as f32 * 0.2,
                (i / 25) as f32 * 0.1,
                0.0,
            ))
        })
        .collect();
    let anims: Vec<AnimInstance> = (0..500)
        .map(|i| Animator::pose(&b, 0, f64::from(i) * 0.013, true))
        .collect();
    let mut r = renderer();
    let timed = r.enable_gpu_timing();
    r.set_view_proj(view_proj());
    let id = MeshId(BUILTIN_MESHES as u16);
    for round in 0..5 {
        let mut line = format!("round {round}:");
        for (label, meshes) in [("rigid", &rigid[..]), ("skinned", skinned.extra_meshes())] {
            r.set_model_meshes(meshes);
            r.set_mesh_instances(id, &instances);
            r.set_mesh_animation(id, &anims);
            r.render_to_image().unwrap();
            r.take_gpu_frame_times();
            let began = Instant::now();
            for _ in 0..50 {
                r.render_to_image().unwrap();
            }
            let ms = began.elapsed().as_secs_f64() * 1e3 / 50.0;
            let gpu: Vec<f64> = r.take_gpu_frame_times().iter().map(|t| t.1).collect();
            let gpu = if gpu.is_empty() {
                "n/a".to_string()
            } else {
                format!("{:.3} ms", gpu.iter().sum::<f64>() / gpu.len() as f64)
            };
            let s = r.draw_stats();
            line += &format!(
                " {label}: frame {ms:.3} ms, gpu {gpu} ({} draws, {} skinned);",
                s.dynamic_draw_calls, s.skinned_instances
            );
        }
        println!("{line}");
    }
    println!(
        "timestamps: {timed}; baked texture {} B",
        r.animation_stats().bytes
    );
}

#[test]
fn every_level_shares_the_one_skeleton_and_its_baked_clips() {
    let mut spec = skinned_writer::bar(COLOR);
    spec.lods = 3;
    let model = load(&spec).unwrap();
    assert_eq!(model.levels.len(), 3);
    let first = skin_mesh(&model).animation.clone().unwrap();
    for level in &model.levels {
        // The joints hang under LOD0 only and are pruned as parts: one `skin` part a level.
        let names: Vec<&str> = level.parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["skin"]);
        let a = level.parts[0].mesh.animation.as_ref().unwrap();
        assert!(std::sync::Arc::ptr_eq(a, &first));
    }
    // So the renderer uploads one baked texture for the three meshes.
    let set = glb::model_set(std::slice::from_ref(&model), &glb::DEFAULT_SWITCH_PX).unwrap();
    let mut r = renderer();
    r.set_model_meshes(set.extra_meshes());
    assert_eq!(r.animation_stats().textures, 1);
}

// --- Fix round 1: rules the first tests did not pin -------------------------------------------

/// The bar with its upper box on both joints, half and half (unorm8: 128 and 127 of 255).
fn shared_bar() -> SkinnedSpec {
    let mut spec = skinned_writer::bar(COLOR);
    for k in 24..48 {
        spec.joints_attr[k] = [0, 1, 0, 0];
        spec.weights[k] = [0.5, 0.5, 0.0, 0.0];
    }
    spec
}

#[test]
fn two_joints_blend_a_vertex_by_their_weights() {
    let model = load(&shared_bar()).unwrap();
    let (b, mesh) = (baked(&model), skin_mesh(&model));
    assert_eq!(mesh.skin[TIP].weights, [128, 127, 0, 0]);
    let bend = &b.clips[b.clip("bend").unwrap()];
    let tip = Vec3::from(mesh.vertices[TIP].position);
    let p = skin_point(b, &mesh.skin[TIP], tip.to_array(), at(bend, 30.0));
    let expect = (tip * 128.0 + bent(tip, 90.0) * 127.0) / 255.0;
    assert!(close(p, expect), "{p:?} vs {expect:?}");

    // On the GPU: the upper box leans half way, so it covers neither the upright place nor the
    // fully bent one.
    let mut r = renderer();
    let one = [instance(Vec3::ZERO)];
    let img = draw(&mut r, &model, &one, Some(&[at(bend, 30.0)]));
    let c = upper_centre(&model, at(bend, 30.0), Vec3::ZERO);
    assert!(drawn(&img, c), "{c:?}");
    assert!(!drawn(&img, Vec3::new(0.0, 1.8, 0.0)));
    assert!(!drawn(&img, bent(Vec3::new(0.0, 1.8, 0.0), 90.0)));
}

#[test]
fn skinned_normals_turn_with_the_joint() {
    // A clip that turns the whole bar a quarter turn about +Y: the face that looks at the camera
    // (+Z) is then the old -X face. Lit right, it shades like the +Z face at rest.
    let mut spec = skinned_writer::bar(COLOR);
    let h = std::f32::consts::FRAC_PI_4;
    spec.clips.push(ClipSpec {
        name: "turn".into(),
        channels: vec![ChannelSpec {
            joint: 0,
            path: "rotation".into(),
            interpolation: "STEP".into(),
            times: vec![0.0],
            values: vec![0.0, h.sin(), 0.0, h.cos()],
        }],
    });
    let model = load(&spec).unwrap();
    let b = baked(&model).clone();
    let turn = b.clips[b.clip("turn").unwrap()].clone();
    let mut r = renderer();
    let one = [instance(Vec3::ZERO)];
    let p = Vec3::new(0.0, 0.5, 0.1);
    let rest = draw(&mut r, &model, &one, None);
    let turned = draw(&mut r, &model, &one, Some(&[at(&turn, 0.0)]));
    let (x, y) = pixel_of(p);
    let (a, c) = (rest.pixel(x, y), turned.pixel(x, y));
    assert!(a[..3].iter().any(|&v| v > 20), "{a:?}");
    assert!(
        (0..3).all(|i| a[i].abs_diff(c[i]) <= 2),
        "rest {a:?}, turned {c:?}"
    );
}

#[test]
fn the_skinned_mesh_node_transform_is_ignored_and_the_root_is_not() {
    let mut spec = skinned_writer::bar(COLOR);
    spec.body_translation = [5.0, 0.0, 0.0];
    spec.root_translation = [0.0, 0.5, 0.0];
    let model = load(&spec).unwrap();
    let (b, mesh) = (baked(&model), skin_mesh(&model));
    // The vertices are as written (glTF ignores the skinned node's transform) ...
    assert_eq!(mesh.vertices[TIP].position, [-0.1, 2.0, -0.1]);
    // ... and the joints, below the translated root, carry them up by 0.5.
    let p = skin_point(
        b,
        &mesh.skin[TIP],
        mesh.vertices[TIP].position,
        AnimInstance::REST,
    );
    assert!(close(p, Vec3::new(-0.1, 2.5, -0.1)), "{p:?}");
}

#[test]
fn joint_indices_follow_the_skin_list_not_the_node_order() {
    // The skin lists `tip` first: index 0 is now the tip, 1 the root.
    let mut spec = skinned_writer::bar(COLOR);
    spec.skin_order = Some(vec![1, 0]);
    spec.inverse_bind = Some(vec![
        skinned_writer::translation([0.0, -1.0, 0.0]),
        skinned_writer::translation([0.0; 3]),
    ]);
    for (k, j) in spec.joints_attr.iter_mut().enumerate() {
        *j = [u16::from(k < 24), 0, 0, 0];
    }
    let model = load(&spec).unwrap();
    let (b, mesh) = (baked(&model), skin_mesh(&model));
    let bend = &b.clips[b.clip("bend").unwrap()];
    let tip = Vec3::from(mesh.vertices[TIP].position);
    let p = skin_point(b, &mesh.skin[TIP], tip.to_array(), at(bend, 10.0));
    assert!(close(p, bent(tip, 30.0)), "{p:?}");
    let low = mesh.vertices[0].position;
    assert!(close(
        skin_point(b, &mesh.skin[0], low, at(bend, 10.0)),
        Vec3::from(low)
    ));
}

#[test]
fn an_axis_convention_turns_the_baked_poses_with_the_vertices() {
    // Source axes with front +Z (the glTF default) and 1 unit = 2 m: loaded, the bend about the
    // source +Z axis is a bend about the engine axis that source +Z became, at twice the size.
    let axes = AxisConvention {
        metres_per_unit: 2.0,
        ..AxisConvention::GLTF
    };
    let m = load_glb(&skinned_writer::write(&skinned_writer::bar(COLOR)), &axes).unwrap();
    let s = axes.matrix().unwrap();
    let (b, mesh) = (baked(&m), skin_mesh(&m));
    let bend = &b.clips[b.clip("bend").unwrap()];
    let src_tip = Vec3::new(-0.1, 2.0, -0.1);
    let tip = Vec3::from(mesh.vertices[TIP].position);
    assert!(close(tip, s.transform_point3(src_tip)));
    let p = skin_point(b, &mesh.skin[TIP], tip.to_array(), at(bend, 10.0));
    let expect = s.transform_point3(bent(src_tip, 30.0));
    assert!(close(p, expect), "{p:?} vs {expect:?}");
}

#[test]
fn the_bounds_hold_a_scaled_joint_below_a_turned_one() {
    // Uniform scale 2 on the tip while it bends: the upper box grows to twice its length.
    let mut spec = skinned_writer::bar(COLOR);
    spec.clips[0].channels.push(ChannelSpec {
        joint: 1,
        path: "scale".into(),
        interpolation: "LINEAR".into(),
        times: vec![0.0, 1.0],
        values: vec![1.0, 1.0, 1.0, 2.0, 2.0, 2.0],
    });
    let model = load(&spec).unwrap();
    let bounds = assert_bounds_hold(&model);
    assert!(bounds.min.x <= -2.0, "{bounds:?}");
}

#[test]
fn the_loader_refuses_what_its_normals_and_bounds_cannot_carry() {
    let message = |s: &SkinnedSpec| load(s).unwrap_err().to_string();
    // A bone whose rest transform scales one axis: its joint matrix is refused by the bake.
    let mut squashed = skinned_writer::bar(COLOR);
    squashed.joints[1].scale = Some([1.0, 2.0, 1.0]);
    let m = message(&squashed);
    assert!(m.contains("joint 1 (a non-uniform scale"), "{m}");
    // The same scale undone by its inverse bind matrix keeps the joint matrix clean, and the
    // bone node is still refused as a part transform (the loader's rule for every node frame).
    let mut undone = squashed.clone();
    let ibm = glam::Mat4::from_scale_rotation_translation(
        Vec3::new(1.0, 2.0, 1.0),
        Quat::IDENTITY,
        Vec3::new(0.0, 1.0, 0.0),
    )
    .inverse()
    .to_cols_array();
    undone.inverse_bind.as_mut().unwrap()[1] = ibm;
    undone.clips.clear();
    let m = message(&undone);
    assert!(m.contains("part tip: a non-uniform scale"), "{m}");
    // A clip that scales one axis, or mirrors.
    for (values, why) in [
        ([1.0, 2.0, 1.0], "a non-uniform scale"),
        ([-1.0, 1.0, 1.0], "a mirrored or degenerate matrix"),
    ] {
        let mut spec = skinned_writer::bar(COLOR);
        spec.clips[0].channels.push(ChannelSpec {
            joint: 1,
            path: "scale".into(),
            interpolation: "STEP".into(),
            times: vec![0.0],
            values: values.to_vec(),
        });
        let m = message(&spec);
        assert!(m.contains(&format!("joint 1 ({why}")), "{m}");
    }
    let mut two = skinned_writer::bar(COLOR);
    two.second_skin = true;
    let m = message(&two);
    assert!(m.contains("more than one skin"), "{m}");
    let mut on_root = skinned_writer::bar(COLOR);
    on_root.skin_on_root = true;
    let m = message(&on_root);
    assert!(m.contains("a skinned mesh as the level root"), "{m}");
}

#[test]
fn a_team_masked_texel_on_a_skinned_mesh_takes_the_player_colour() {
    // The bar with a 1x1 white texture whose alpha is 0: every texel is team colour (WP11.7c).
    let set = glb::model_set(std::slice::from_ref(&bar()), &glb::DEFAULT_SWITCH_PX).unwrap();
    let mut meshes = set.extra_meshes().to_vec();
    let white_masked =
        sf_render::texture::BaseTexture::from_rgba(1, 1, vec![255, 255, 255, 0]).unwrap();
    for m in &mut meshes {
        let m = std::sync::Arc::make_mut(m);
        m.uvs = vec![[0.5, 0.5]; m.vertices.len()];
        m.texture = Some(std::sync::Arc::new(white_masked.clone()));
    }
    assert!(meshes[0].is_skinned());
    let mut r = renderer();
    r.set_model_meshes(&meshes);
    r.set_view_proj(view_proj());
    let id = MeshId(BUILTIN_MESHES as u16);
    let blue = Instance {
        model: Mat4::IDENTITY.to_cols_array_2d(),
        color: [0.05, 0.1, 0.9, 1.0],
    };
    r.set_mesh_instances(id, &[blue]);
    let img = r.render_to_image().unwrap();
    assert_eq!(r.draw_stats().skinned_draw_calls, 1);
    let (x, y) = pixel_of(Vec3::new(0.0, 0.5, 0.1));
    let [red, green, b, _] = img.pixel(x, y);
    assert!(
        b > 60 && b > 2 * red && b > 2 * green,
        "{:?}",
        img.pixel(x, y)
    );
}

/// The skinned path (`vs_skinned`) mutes the team colour like `vs_main` (WP11.11b `mute_team`) and hands
/// the fragment stage a normal the hemisphere light reads: a face looking sideways gets half sky, half
/// ground. Sweep fix of WP11.11b.
#[test]
fn the_skinned_path_mutes_the_team_colour_and_gets_the_hemisphere() {
    use sf_render::scene::Lighting;
    let set = glb::model_set(std::slice::from_ref(&bar()), &glb::DEFAULT_SWITCH_PX).unwrap();
    let mut meshes = set.extra_meshes().to_vec();
    let white_masked =
        sf_render::texture::BaseTexture::from_rgba(1, 1, vec![255, 255, 255, 0]).unwrap();
    for m in &mut meshes {
        let m = std::sync::Arc::make_mut(m);
        m.uvs = vec![[0.5, 0.5]; m.vertices.len()];
        m.texture = Some(std::sync::Arc::new(white_masked.clone()));
    }
    // The front face (normal +Z, towards the camera) of the lower box.
    let (x, y) = pixel_of(Vec3::new(0.0, 0.5, 0.1));
    let shot = |colour: [f32; 4], light: Lighting| {
        let mut r = renderer();
        r.set_model_meshes(&meshes);
        r.set_view_proj(view_proj());
        r.set_lighting(light);
        let id = MeshId(BUILTIN_MESHES as u16);
        r.set_mesh_instances(
            id,
            &[Instance {
                model: Mat4::IDENTITY.to_cols_array_2d(),
                color: colour,
            }],
        );
        let img = r.render_to_image().unwrap();
        assert_eq!(r.draw_stats().skinned_draw_calls, 1);
        img.pixel(x, y)
    };
    // Saturation 0: the blue team colour turns grey.
    let grey = shot(
        [0.05, 0.1, 0.9, 1.0],
        Lighting {
            team_saturation: 0.0,
            ..Lighting::default()
        },
    );
    println!("muted: {grey:?}");
    // Grey up to the tint of the default light (its sky is a little blue): no longer the blue of the
    // team colour (b > 2 r unmuted, see the test above).
    assert!(
        grey[2] <= grey[0] + 10 && grey[1] <= grey[0] + 10,
        "{grey:?}"
    );
    // No sun: sky S above, ground G below; the sideways face is lit half by each.
    let ambient = |sky: f32, ground: f32| Lighting {
        color: Vec3::ZERO,
        ambient: Vec3::splat(sky),
        ambient_ground: Vec3::splat(ground),
        ..Lighting::default()
    };
    let white = [1.0; 4];
    let level = |p: [u8; 4]| f32::from(p[0]);
    let (sky, ground) = (
        level(shot(white, ambient(0.6, 0.6))),
        level(shot(white, ambient(0.1, 0.1))),
    );
    let mixed = level(shot(white, ambient(0.6, 0.1)));
    let half = level(shot(white, ambient(0.35, 0.35)));
    println!("sky {sky}, ground {ground}, mixed {mixed}, half {half}");
    assert!(sky > ground + 40.0);
    assert!(
        (mixed - half).abs() <= 3.0,
        "the sideways face gets half of each"
    );
}
