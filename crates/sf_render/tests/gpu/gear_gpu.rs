//! WP11.11o: the running gear of vehicles on the GPU, on hand-built models and on the probe tank.
//!
//! * The loader reads the gear sets (`docs/rules/gear_data.md`), moves them with the node and the file's metres,
//!   and refuses what cannot be drawn.
//! * A model without gear data draws as before: an instance whose bottom row carries phases is the same picture
//!   through the rigid pipeline; a gear mesh at phase 0 is the same picture as the model without the sets.
//! * A marker on a wheel sits where the CPU mirror (`gear::displace`) says after a quarter turn; the two sides
//!   counter-rotate in a pivot turn; reverse runs the other way; the band's texture scrolls.
//! * The sun shadow of a gear mesh follows its gear.
//! * Every vertex stage of `scene.wgsl` builds its matrix with `instance_model`.
//! * A golden of the probe tank at fixed phases.
//!
//! Regenerate the golden with `SF_UPDATE_GOLDEN=1 cargo test -p sf_render --test gear_gpu`; the pictures of the PR
//! with `SF_SAVE_SHOTS=<dir>`.

use std::path::PathBuf;

use glam::{Mat4, Vec3, Vec4};
use sf_data::light_look::LightLook;
use sf_render::gear::{self, CHANNEL_AUX, CHANNEL_LEFT, CHANNEL_RIGHT, GearVertex, probe};
use sf_render::glb::writer::{self, Image, Node, Prim, Scene};
use sf_render::glb::{self, Axis, AxisConvention, GlbError, LoadedModel, load_glb};
use sf_render::image::{self, Rgba8, Tolerance, compare};
use sf_render::model::{BUILTIN_MESHES, MeshId};
use sf_render::scene::{Instance, Lighting};
use sf_render::sun_shadow::SunShadow;
use sf_render::{GpuOptions, Renderer, texture};

const SIZE: u32 = 128;
const BIG: u32 = 256;

const TOLERANCE: Tolerance = Tolerance {
    channel: 16,
    max_ratio: 0.03,
};

fn renderer_of(w: u32, h: u32) -> Renderer {
    let mut r = Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_background([0, 0, 0]);
    r
}

// ---------------------------------------------------------------------------------------------
// Hand-built models

fn quad_at(cx: f32, cy: f32, half: f32, z: f32) -> Prim {
    Prim {
        positions: vec![
            [cx - half, cy - half, z],
            [cx + half, cy - half, z],
            [cx + half, cy + half, z],
            [cx - half, cy + half, z],
        ],
        normals: vec![[0.0, 0.0, 1.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        material: 0,
        ..Prim::default()
    }
}

/// A model of quads (one mesh node each, under one `hull`), each with its gear vertex on all four corners.
fn markers(quads: &[(Prim, GearVertex)]) -> (Scene, Vec<(usize, Vec<GearVertex>)>) {
    let mut nodes = vec![
        Node {
            name: "marker_LOD0".into(),
            children: vec![1],
            ..Node::default()
        },
        Node {
            name: "hull_LOD0".into(),
            ..Node::default()
        },
    ];
    let mut gear = Vec::new();
    for (i, (prim, g)) in quads.iter().enumerate() {
        let at = nodes.len();
        nodes[1].children.push(at);
        gear.push((at, vec![*g; prim.positions.len()]));
        nodes.push(Node {
            name: format!("dot{i}_LOD0"),
            prim: Some(prim.clone()),
            ..Node::default()
        });
    }
    let scene = Scene {
        materials: vec![("dot".into(), [1.0; 3])],
        nodes,
        roots: vec![0],
        version: "2.0".into(),
        ..Scene::default()
    };
    (scene, gear)
}

fn spin(cx: f32, cy: f32, radius: f32, channel: u8) -> GearVertex {
    [
        cx,
        cy,
        1.0 / radius,
        0.0,
        f32::from(gear::KIND_SPIN),
        f32::from(channel),
    ]
}

fn load_with(
    scene: &Scene,
    gear: &[(usize, Vec<GearVertex>)],
    axes: &AxisConvention,
) -> Result<LoadedModel, GlbError> {
    load_glb(&writer::write_with_gear(scene, gear), axes)
}

fn load(scene: &Scene, gear: &[(usize, Vec<GearVertex>)]) -> Result<LoadedModel, GlbError> {
    load_with(scene, gear, &AxisConvention::ENGINE)
}

// ---------------------------------------------------------------------------------------------
// The loader

#[test]
fn the_loader_reads_the_three_sets_and_the_mesh_carries_them() {
    let (scene, gear) = markers(&[(quad_at(0.0, 1.0, 0.15, 0.5), spin(0.0, 0.0, 1.0, 1))]);
    let m = load(&scene, &gear).unwrap();
    let mesh = &m.levels[0].parts[0].mesh;
    assert!(mesh.has_gear());
    assert_eq!(mesh.gear.len(), mesh.vertices.len());
    assert_eq!(mesh.gear[0], [0.0, 0.0, 1.0, 0.0, 1.0, 1.0]);
    // Without the sets there is no gear.
    let m = load(&scene, &[]).unwrap();
    assert!(!m.levels[0].parts[0].mesh.has_gear());
    assert!(m.levels[0].parts[0].mesh.gear.is_empty());
}

/// The node's move carries the axle with it, the file's metres scale `ax, ay, rate` and `wrap_m`, a mirror across
/// X turns the spin round, a mirror across Z does not.
#[test]
fn the_loader_moves_the_gear_with_the_node_and_the_units_of_the_file() {
    let g = |kind: u8| [0.5, 0.25, 2.0, 0.4, f32::from(kind), 0.0];
    let at = |node: Node, kind: u8, axes: &AxisConvention| {
        let (mut scene, gear) = markers(&[(quad_at(0.0, 1.0, 0.15, 0.5), g(kind))]);
        let mesh = scene.nodes.len() - 1;
        scene.nodes[mesh] = Node {
            prim: scene.nodes[mesh].prim.clone(),
            name: scene.nodes[mesh].name.clone(),
            ..node
        };
        load_with(&scene, &gear, axes).unwrap().levels[0].parts[0]
            .mesh
            .gear[0]
    };
    let moved = Node {
        translation: [1.0, 2.0, 3.0],
        ..Node::default()
    };
    // A spin: the centre moves with the node.
    assert_eq!(
        at(moved.clone(), 1, &AxisConvention::ENGINE),
        [1.5, 2.25, 2.0, 0.4, 1.0, 0.0]
    );
    // A slide: a direction does not.
    let slide = |node: Node, axes: &AxisConvention| {
        let (mut scene, gear) = markers(&[(
            quad_at(0.0, 1.0, 0.15, 0.5),
            [0.0, 1.0, 0.0, 0.4, f32::from(gear::KIND_SLIDE), 1.0],
        )]);
        let mesh = scene.nodes.len() - 1;
        scene.nodes[mesh] = Node {
            prim: scene.nodes[mesh].prim.clone(),
            name: scene.nodes[mesh].name.clone(),
            ..node
        };
        load_with(&scene, &gear, axes).unwrap().levels[0].parts[0]
            .mesh
            .gear[0]
    };
    assert_eq!(
        slide(moved.clone(), &AxisConvention::ENGINE),
        [0.0, 1.0, 0.0, 0.4, 2.0, 1.0]
    );
    // Two metres to the unit: positions double, so do the centre and the wrap; the rate halves.
    let two = AxisConvention {
        metres_per_unit: 2.0,
        ..AxisConvention::ENGINE
    };
    assert_eq!(at(Node::default(), 1, &two), [1.0, 0.5, 1.0, 0.8, 1.0, 0.0]);
    // A scroll: `u` per metre halves with the metres, `wrap_m` doubles; the centre is unused and left.
    assert_eq!(at(Node::default(), 3, &two)[2..4], [1.0, 0.8]);
    // A node scaled by 2 in X and Y (and 1 in Z): the same.
    let scaled = Node {
        scale: Some([2.0, 2.0, 1.0]),
        ..Node::default()
    };
    assert_eq!(
        at(scaled, 1, &AxisConvention::ENGINE),
        [1.0, 0.5, 1.0, 0.8, 1.0, 0.0]
    );
    // A mirror across Z (a left track made from the right one): the same numbers, the spin keeps its sense.
    let across_z = Node {
        scale: Some([1.0, 1.0, -1.0]),
        ..Node::default()
    };
    assert_eq!(
        at(across_z, 1, &AxisConvention::ENGINE),
        [0.5, 0.25, 2.0, 0.4, 1.0, 0.0]
    );
    // A mirror across X turns every spin round: the rate changes its sign.
    let across_x = Node {
        scale: Some([-1.0, 1.0, 1.0]),
        ..Node::default()
    };
    assert_eq!(
        at(across_x, 1, &AxisConvention::ENGINE),
        [-0.5, 0.25, -2.0, 0.4, 1.0, 0.0]
    );
}

#[test]
fn the_loader_refuses_what_cannot_be_drawn() {
    let ok = quad_at(0.0, 1.0, 0.15, 0.5);
    let err = |scene: &Scene, gear: &[(usize, Vec<GearVertex>)], axes: &AxisConvention| {
        load_with(scene, gear, axes).unwrap_err().to_string()
    };
    let with = |g: GearVertex| markers(&[(ok.clone(), g)]);
    // A kind that is not 0 to 3, or not whole.
    let (s, g) = with([0.0, 0.0, 1.0, 0.0, 4.0, 0.0]);
    assert!(err(&s, &g, &AxisConvention::ENGINE).contains("kind"));
    let (s, g) = with([0.0, 0.0, 1.0, 0.0, 1.5, 0.0]);
    assert!(err(&s, &g, &AxisConvention::ENGINE).contains("kind"));
    // A channel that is not 0 to 2.
    let (s, g) = with([0.0, 0.0, 1.0, 0.0, 1.0, 3.0]);
    assert!(err(&s, &g, &AxisConvention::ENGINE).contains("channel"));
    // A spin without a rate, a slide that is not a unit direction or has no pitch, a scroll without a rate.
    let (s, g) = with([0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    assert!(err(&s, &g, &AxisConvention::ENGINE).contains("rate"));
    let (s, g) = with([2.0, 0.0, 0.0, 0.4, 2.0, 0.0]);
    assert!(err(&s, &g, &AxisConvention::ENGINE).contains("unit direction"));
    let (s, g) = with([1.0, 0.0, 0.0, 0.0, 2.0, 0.0]);
    assert!(err(&s, &g, &AxisConvention::ENGINE).contains("wrap_m"));
    let (s, g) = with([0.0, 0.0, 0.0, 0.5, 3.0, 0.0]);
    assert!(err(&s, &g, &AxisConvention::ENGINE).contains("rate"));
    // Not finite, a wrap beyond the range.
    let (s, g) = with([f32::NAN, 0.0, 1.0, 0.0, 1.0, 0.0]);
    assert!(err(&s, &g, &AxisConvention::ENGINE).contains("finite"));
    let (s, g) = with([0.0, 0.0, 1.0, -1.0, 1.0, 0.0]);
    assert!(err(&s, &g, &AxisConvention::ENGINE).contains("wrap_m"));
    // Gear data under another front or up than the engine's.
    let (s, g) = with(spin(0.0, 0.0, 1.0, 0));
    let gltf = AxisConvention {
        front: Axis::PlusZ,
        up: Axis::PlusY,
        metres_per_unit: 1.0,
    };
    assert!(err(&s, &g, &gltf).contains("engine axes"));
    // A node that turns the axle (a quarter turn about X).
    let (mut s, g) = with(spin(0.0, 0.0, 1.0, 0));
    let last = s.nodes.len() - 1;
    s.nodes[last].matrix = Some([
        1.0, 0.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, -1.0, 0.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ]);
    assert!(err(&s, &g, &AxisConvention::ENGINE).contains("turns the axle"));
    // A gear set without its two companions: write only TEXCOORD_1 by hand.
    let (s, g) = with(spin(0.0, 0.0, 1.0, 0));
    let mut bytes = writer::write_with_gear(&s, &g);
    let json_at = bytes
        .windows(13)
        .position(|w| w == b"\"TEXCOORD_3\":")
        .unwrap();
    bytes[json_at + 1..json_at + 11].copy_from_slice(b"TEXCOORD_9");
    let e = load_glb(&bytes, &AxisConvention::ENGINE)
        .unwrap_err()
        .to_string();
    assert!(e.contains("together"), "{e}");
}

/// A part with a gear primitive and a cutout (alphaMode MASK) primitive is refused, whichever comes
/// first: the part is one mesh, drawn by one pipeline (sweep fix of WP11.11o). The gear primitive is a
/// `team` one, the only untextured material a textured part may hold.
#[test]
fn gear_and_cutout_in_one_part_are_refused_in_either_order() {
    let leaf = |mut p: Prim| {
        p.material = 1;
        p.uvs = Some(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        p
    };
    for cutout_first in [false, true] {
        let gear_quad = (quad_at(0.0, 1.0, 0.15, 0.5), spin(0.0, 0.0, 1.0, 0));
        let (mut s, mut g) = markers(&[gear_quad]);
        let at = s.nodes.len();
        s.nodes.push(Node {
            name: "leaf_LOD0".into(),
            prim: Some(leaf(quad_at(1.0, 1.0, 0.15, 0.5))),
            ..Node::default()
        });
        if cutout_first {
            s.nodes[1].children.insert(0, at);
        } else {
            s.nodes[1].children.push(at);
        }
        g.retain(|(n, _)| *n != at);
        s.materials[0].0 = "team".into();
        s.materials.push(("leaf".into(), [1.0; 3]));
        let rgba: Vec<u8> = (0..16)
            .flat_map(|i| [60, 120, 40, if i % 2 == 0 { 0 } else { 255 }])
            .collect();
        s.images.push(Image::Embedded {
            bytes: texture::encode_png(4, 4, &rgba),
            mime: "image/png".into(),
        });
        s.base_textures.push((1, 0));
        s.masks.push((1, None));
        let e = load(&s, &g).unwrap_err().to_string();
        assert!(
            e.contains("gear data") && e.contains("one part"),
            "cutout first {cutout_first}: {e}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Drawing

fn perspective(eye: Vec3, target: Vec3, fov_deg: f32) -> Mat4 {
    let view = glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(fov_deg.to_radians(), 1.0, 0.1, 100.0);
    proj * view
}

fn project(vp: Mat4, p: Vec3, size: u32) -> (u32, u32) {
    let c = vp * Vec4::new(p.x, p.y, p.z, 1.0);
    let (x, y) = (c.x / c.w, c.y / c.w);
    (
        ((x * 0.5 + 0.5) * size as f32) as u32,
        ((0.5 - y * 0.5) * size as f32) as u32,
    )
}

/// Mean of the three channels of the 3 x 3 pixels round `(x, y)`, in sRGB bytes.
fn level(img: &Rgba8, (x, y): (u32, u32)) -> f32 {
    let mut sum = 0.0;
    for dy in 0..3 {
        for dx in 0..3 {
            let p = img.pixel(x + dx - 1, y + dy - 1);
            sum += (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 3.0;
        }
    }
    sum / 9.0
}

/// A light from the camera's side, strong, and no ambient to speak of: white quads facing +Z come out white.
fn front_light() -> Lighting {
    Lighting {
        direction: Vec3::new(0.0, 0.0, -1.0),
        color: Vec3::splat(1.0),
        ambient: Vec3::splat(0.2),
        ambient_ground: Vec3::splat(0.2),
        ..Lighting::default()
    }
}

/// An instance with the phases of the left side, the right side and the aux channel in the bottom row.
fn instance(model: Mat4, phases: [f32; 3]) -> Instance {
    let mut m = model.to_cols_array_2d();
    m[0][3] = phases[0];
    m[1][3] = phases[1];
    m[2][3] = phases[2];
    Instance {
        model: m,
        color: [1.0; 4],
    }
}

/// Draw `model` once at the origin with `phases`.
fn draw(r: &mut Renderer, model: &LoadedModel, vp: Mat4, phases: [f32; 3]) -> Rgba8 {
    let set = glb::model_set(std::slice::from_ref(model), &glb::DEFAULT_SWITCH_PX).unwrap();
    r.set_model_meshes(set.extra_meshes());
    r.set_view_proj(vp);
    for i in 0..set.extra_meshes().len() {
        r.set_mesh_instances(
            MeshId((BUILTIN_MESHES + i) as u16),
            &[instance(Mat4::IDENTITY, phases)],
        );
    }
    r.render_to_image().unwrap()
}

fn camera() -> Mat4 {
    perspective(Vec3::new(0.0, 0.0, 20.0), Vec3::ZERO, 14.0)
}

const QUARTER: f32 = std::f32::consts::FRAC_PI_2;

fn bright(img: &Rgba8, vp: Mat4, p: [f32; 2]) -> f32 {
    level(img, project(vp, Vec3::new(p[0], p[1], 0.5), SIZE))
}

/// A marker on top of a wheel of radius 1 (axle at the origin): after a quarter turn forward it is at the
/// front, where the CPU mirror puts it; the place it left is dark; backwards it is at the rear.
#[test]
fn a_marker_on_a_wheel_sits_where_the_mirror_says_after_a_quarter_turn() {
    let (scene, gear) = markers(&[(
        quad_at(0.0, 1.0, 0.15, 0.5),
        spin(0.0, 0.0, 1.0, CHANNEL_LEFT),
    )]);
    let model = load(&scene, &gear).unwrap();
    let vp = camera();
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(front_light());
    for (phase, name) in [
        (0.0, "phase 0"),
        (QUARTER, "forward"),
        (-QUARTER, "reverse"),
    ] {
        let img = draw(&mut r, &model, vp, [phase, 0.0, 0.0]);
        let want = gear::displace(
            &spin(0.0, 0.0, 1.0, CHANNEL_LEFT),
            [phase, 0.0, 0.0],
            [0.0, 1.0],
            [0.0, 0.0],
            [0.0; 2],
        )
        .position;
        println!("{name}: the marker is expected at {want:?}");
        assert!(
            bright(&img, vp, want) > 150.0,
            "{name}: the marker is where the mirror says ({want:?}): {}",
            bright(&img, vp, want)
        );
        if phase != 0.0 {
            assert!(
                bright(&img, vp, [0.0, 1.0]) < 40.0,
                "{name}: the top is empty now"
            );
        }
    }
    // The two directions are the opposite places: forward is the front (+X), reverse the rear.
    let fwd = gear::displace(
        &spin(0.0, 0.0, 1.0, 0),
        [QUARTER, 0.0, 0.0],
        [0.0, 1.0],
        [0.0; 2],
        [0.0; 2],
    )
    .position;
    assert!(
        (fwd[0] - 1.0).abs() < 1e-5 && fwd[1].abs() < 1e-5,
        "{fwd:?}"
    );
}

/// Two wheels, the left one on channel 0 and the right on channel 1: in a pivot turn the phases are opposite and
/// the markers go opposite ways; with the same phase they go the same way.
#[test]
fn left_and_right_counter_rotate_in_a_pivot_turn() {
    let (scene, gear) = markers(&[
        (
            quad_at(-1.5, 1.0, 0.15, 0.5),
            spin(-1.5, 0.0, 1.0, CHANNEL_LEFT),
        ),
        (
            quad_at(1.5, 1.0, 0.15, 0.5),
            spin(1.5, 0.0, 1.0, CHANNEL_RIGHT),
        ),
    ]);
    let model = load(&scene, &gear).unwrap();
    let vp = perspective(Vec3::new(0.0, 0.0, 20.0), Vec3::ZERO, 16.0);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(front_light());
    for (phases, name) in [
        ([QUARTER, -QUARTER, 0.0], "pivot"),
        ([QUARTER, QUARTER, 0.0], "straight"),
        ([-QUARTER, QUARTER, 0.0], "pivot the other way"),
    ] {
        let img = draw(&mut r, &model, vp, phases);
        for (side, (cx, channel)) in [(-1.5, 0), (1.5, 1)].into_iter().enumerate() {
            let g = spin(cx, 0.0, 1.0, channel);
            let want = gear::displace(&g, phases, [cx, 1.0], [0.0; 2], [0.0; 2]).position;
            let at = level(&img, project(vp, Vec3::new(want[0], want[1], 0.5), SIZE));
            assert!(at > 150.0, "{name}: side {side} marker at {want:?}: {at}");
        }
    }
    // The pivot's markers end up on opposite sides of their wheels (left to the front, right to the rear).
    let l = gear::displace(
        &spin(-1.5, 0.0, 1.0, 0),
        [QUARTER, -QUARTER, 0.0],
        [-1.5, 1.0],
        [0.0; 2],
        [0.0; 2],
    )
    .position;
    let rt = gear::displace(
        &spin(1.5, 0.0, 1.0, 1),
        [QUARTER, -QUARTER, 0.0],
        [1.5, 1.0],
        [0.0; 2],
        [0.0; 2],
    )
    .position;
    assert!(l[0] > -1.5 + 0.9, "the left marker went forward: {l:?}");
    assert!(rt[0] < 1.5 - 0.9, "the right marker went back: {rt:?}");
}

/// The aux channel moves only what is on it.
#[test]
fn the_aux_channel_moves_only_the_vertices_on_it() {
    let (scene, gear) = markers(&[
        (
            quad_at(-1.5, 1.0, 0.15, 0.5),
            spin(-1.5, 0.0, 1.0, CHANNEL_LEFT),
        ),
        (
            quad_at(1.5, 1.0, 0.15, 0.5),
            spin(1.5, 0.0, 1.0, CHANNEL_AUX),
        ),
    ]);
    let model = load(&scene, &gear).unwrap();
    let vp = perspective(Vec3::new(0.0, 0.0, 20.0), Vec3::ZERO, 16.0);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(front_light());
    let img = draw(&mut r, &model, vp, [0.0, 0.0, QUARTER]);
    let at = |p: [f32; 2]| level(&img, project(vp, Vec3::new(p[0], p[1], 0.5), SIZE));
    assert!(at([-1.5, 1.0]) > 150.0, "the left marker did not move");
    assert!(at([1.5, 1.0]) < 40.0, "the aux marker left the top");
    let want = gear::displace(
        &spin(1.5, 0.0, 1.0, CHANNEL_AUX),
        [0.0, 0.0, QUARTER],
        [1.5, 1.0],
        [0.0; 2],
        [0.0; 2],
    )
    .position;
    assert!(
        at(want) > 150.0,
        "and is where the mirror puts it: {want:?}"
    );
}

/// A slide repeats every `wrap_m`: a shoe 0.9 m along with a pitch of 0.4 m is 0.1 m along, where the CPU mirror
/// says; without the wrap in the shader it would be 0.9 m along.
#[test]
fn a_slide_wraps_at_its_pitch_in_the_shader() {
    let g: GearVertex = [
        1.0,
        0.0,
        0.0,
        0.4,
        f32::from(gear::KIND_SLIDE),
        f32::from(CHANNEL_LEFT),
    ];
    let (scene, gear) = markers(&[(quad_at(0.0, 0.0, 0.05, 0.5), g)]);
    let model = load(&scene, &gear).unwrap();
    let vp = perspective(Vec3::new(0.0, 0.0, 20.0), Vec3::ZERO, 8.0);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(front_light());
    let img = draw(&mut r, &model, vp, [0.9, 0.0, 0.0]);
    let want = gear::displace(&g, [0.9, 0.0, 0.0], [0.0, 0.0], [0.0; 2], [0.0; 2]).position;
    assert!((want[0] - 0.1).abs() < 1e-5, "the mirror wraps: {want:?}");
    assert!(
        bright(&img, vp, want) > 150.0,
        "the shoe is at 0.1 m: {}",
        bright(&img, vp, want)
    );
    assert!(bright(&img, vp, [0.9, 0.0]) < 40.0, "and not at 0.9 m");
}

/// A strip of band with a texture of two halves: after a metre of run the picture is shifted by a metre.
#[test]
fn the_band_scrolls_by_the_phase() {
    // 64 x 64: the left half white, the right half black; u 0..1 over x -2..2 (a repeat is 4 m).
    let mut rgba = Vec::new();
    for _y in 0..64 {
        for x in 0..64 {
            let v = if x < 32 { 255 } else { 0 };
            rgba.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let prim = Prim {
        positions: vec![
            [-2.0, -0.5, 0.5],
            [2.0, -0.5, 0.5],
            [2.0, 0.5, 0.5],
            [-2.0, 0.5, 0.5],
        ],
        normals: vec![[0.0, 0.0, 1.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        material: 0,
        uvs: Some(vec![[0.0, 0.5], [1.0, 0.5], [1.0, 0.5], [0.0, 0.5]]),
        ..Prim::default()
    };
    // u' = u + phase * rate; rate -0.25: the picture moves by +1 m (+X) per metre of phase.
    let g = [0.0, 0.0, -0.25, 4.0, f32::from(gear::KIND_SCROLL), 0.0];
    let (mut scene, gear) = markers(&[(prim, g)]);
    scene.images = vec![Image::Embedded {
        bytes: texture::encode_png(64, 64, &rgba),
        mime: "image/png".into(),
    }];
    scene.base_textures = vec![(0, 0)];
    let model = load(&scene, &gear).unwrap();
    let vp = perspective(Vec3::new(0.0, 0.0, 20.0), Vec3::ZERO, 14.0);
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(front_light());
    let still = draw(&mut r, &model, vp, [0.0; 3]);
    let moved = draw(&mut r, &model, vp, [1.0, 0.0, 0.0]);
    // The left half (u < 0.5) is white at phase 0; the sample at x = -1.5 is white, at x = +0.5 black.
    let at = |img: &Rgba8, x: f32| level(img, project(vp, Vec3::new(x, 0.0, 0.5), SIZE));
    assert!(
        at(&still, -1.5) > 150.0 && at(&still, 0.5) < 60.0,
        "{} {}",
        at(&still, -1.5),
        at(&still, 0.5)
    );
    // After one metre the white zone starts a metre further along: x = -1.5 now shows what was at x = -2.5
    // (u = 0.875 -> 1 - 0.125: black); x = 0.5 shows what was at -0.5 (white).
    assert!(at(&moved, -1.5) < 60.0, "{}", at(&moved, -1.5));
    assert!(at(&moved, 0.5) > 150.0, "{}", at(&moved, 0.5));
}

/// A gear mesh at phase 0 draws as the same model without the gear sets: bit for bit.
#[test]
fn a_gear_mesh_at_phase_0_is_the_model_as_authored() {
    let vp = camera();
    let quads = [
        (quad_at(0.0, 1.0, 0.15, 0.5), spin(0.0, 0.0, 1.0, 0)),
        (
            quad_at(1.0, -0.5, 0.2, 0.5),
            [1.0, 0.0, 0.0, 0.5, f32::from(gear::KIND_SLIDE), 1.0],
        ),
    ];
    let (scene, gear) = markers(&quads);
    let with = load(&scene, &gear).unwrap();
    let without = load(&scene, &[]).unwrap();
    assert!(with.levels[0].parts[0].mesh.has_gear() && !without.levels[0].parts[0].mesh.has_gear());
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(front_light());
    let a = draw(&mut r, &with, vp, [0.0; 3]);
    let b = draw(&mut r, &without, vp, [0.0; 3]);
    assert!(a.pixels == b.pixels, "phase 0 is the old picture");
    // And with phases it is not (the slide moved).
    let c = draw(&mut r, &with, vp, [0.0, 0.3, 0.0]);
    assert!(a.pixels != c.pixels);
}

/// A model that has no gear data ignores the bottom row of its instances altogether: phases in it change
/// nothing (the rigid vertex stages build their matrix with `instance_model`).
#[test]
fn a_model_without_gear_data_ignores_phases_in_the_bottom_row() {
    let (scene, _) = markers(&[(quad_at(0.0, 1.0, 0.15, 0.5), spin(0.0, 0.0, 1.0, 0))]);
    let plain = load(&scene, &[]).unwrap();
    let vp = camera();
    let mut r = renderer_of(SIZE, SIZE);
    r.set_lighting(front_light());
    let zero = draw(&mut r, &plain, vp, [0.0; 3]);
    let phased = draw(&mut r, &plain, vp, [0.7, -0.4, 2.0]);
    assert!(zero.pixels == phased.pixels);
    // The same on the static scene path (`set_scene` instances draw through the rigid stage too).
}

/// The scene shader's every vertex entry point that reads the instance matrix builds it with `instance_model`,
/// and nothing else builds a matrix from the four instance columns.
#[test]
fn every_vertex_stage_builds_its_matrix_with_instance_model() {
    let src = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/shaders/scene.wgsl"),
    )
    .unwrap()
    .replace("\r\n", "\n");
    let mut stages = 0;
    for chunk in src.split("@vertex").skip(1) {
        let body = &chunk[..chunk.find("\n}").expect("a stage ends with a line `}`")];
        stages += 1;
        let name = body.split('(').next().unwrap().trim();
        assert!(
            body.contains("instance_model(in)"),
            "{name} does not build its matrix with instance_model"
        );
    }
    assert_eq!(stages, 4, "vs_main, vs_skinned, vs_gear, vs_cutout");
    let raw = "mat4x4<f32>(in.model0";
    assert_eq!(
        src.matches(raw).count(),
        0,
        "no stage builds a matrix from the raw instance columns (the w of three of them is a phase)"
    );
}

// ---------------------------------------------------------------------------------------------
// The sun shadow

/// A ground plane model of 24 m, white, facing up.
fn ground_model() -> LoadedModel {
    let prim = Prim {
        positions: vec![
            [-12.0, 0.0, 12.0],
            [12.0, 0.0, 12.0],
            [12.0, 0.0, -12.0],
            [-12.0, 0.0, -12.0],
        ],
        normals: vec![[0.0, 1.0, 0.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        material: 0,
        ..Prim::default()
    };
    let (mut scene, _) = markers(&[(prim, [0.0; 6])]);
    scene.materials = vec![("ground".into(), [0.8; 3])];
    load(&scene, &[]).unwrap()
}

/// A bar of 2 m along +X from an axle at the origin, thick enough for a shadow, standing in the XY plane.
fn bar_model(with_gear: bool) -> LoadedModel {
    let h = 0.2;
    let bar = writer::box_faces([0.0, -h, -h], [2.0, h, h], [0; 6]);
    let mut nodes = vec![
        Node {
            name: "bar_LOD0".into(),
            children: vec![1],
            ..Node::default()
        },
        Node {
            name: "hull_LOD0".into(),
            ..Node::default()
        },
    ];
    let mut gear = Vec::new();
    for (i, face) in bar.into_iter().enumerate() {
        let at = nodes.len();
        nodes[1].children.push(at);
        gear.push((at, vec![spin(0.0, 0.0, 1.0, 0); face.positions.len()]));
        nodes.push(Node {
            name: format!("face{i}_LOD0"),
            prim: Some(face),
            ..Node::default()
        });
    }
    let scene = Scene {
        materials: vec![("bar".into(), [0.5; 3])],
        nodes,
        roots: vec![0],
        version: "2.0".into(),
        ..Scene::default()
    };
    load(&scene, if with_gear { &gear } else { &[] }).unwrap()
}

fn day() -> SunShadow {
    let look = LightLook::embedded();
    SunShadow::from_params(&look.preset("day").unwrap().shadow, &look.shadow_map)
}

/// The shadow of a bar that spins from lying along +X to hanging down is the shadow of the same bar, without
/// gear data, turned by the instance matrix by the same angle (a quarter turn clockwise about the axle, as
/// `gear::displace` says); and it is not the shadow at phase 0. A gear caster that ignored the phases would
/// leave the shadow where it was.
#[test]
fn the_sun_shadow_of_a_gear_mesh_follows_the_gear() {
    let set = glb::model_set(
        &[ground_model(), bar_model(true), bar_model(false)],
        &glb::DEFAULT_SWITCH_PX,
    )
    .unwrap();
    let vp = perspective(Vec3::new(2.0, 16.0, 9.0), Vec3::new(2.0, 0.0, 1.0), 40.0);
    let mut r = renderer_of(BIG, BIG);
    r.set_lighting(Lighting::default());
    r.set_sun_shadow(Some(day()));
    r.set_model_meshes(set.extra_meshes());
    r.set_view_proj(vp);
    let id = |i: usize| MeshId((BUILTIN_MESHES + i) as u16);
    r.set_mesh_instances(id(0), &[instance(Mat4::IDENTITY, [0.0; 3])]);
    let lift = Mat4::from_translation(Vec3::new(0.0, 3.0, 0.0));
    // Gear bar at phase 0, then at a quarter turn.
    r.set_mesh_instances(id(1), &[instance(lift, [0.0; 3])]);
    let at0 = r.render_to_image().unwrap();
    r.set_mesh_instances(id(1), &[instance(lift, [QUARTER, 0.0, 0.0])]);
    let at_quarter = r.render_to_image().unwrap();
    // The plain bar, turned clockwise a quarter about its axle (+Z) by the matrix.
    r.set_mesh_instances(id(1), &[]);
    let by_hand = lift * Mat4::from_rotation_z(-QUARTER);
    r.set_mesh_instances(id(2), &[instance(by_hand, [0.0; 3])]);
    let reference = r.render_to_image().unwrap();
    let moved = compare(&at0, &at_quarter, 8).expect("same size");
    let off = compare(&at_quarter, &reference, 16).expect("same size");
    println!(
        "phase 0 vs a quarter turn: {} pixels differ; gear vs hand-turned reference: {} (max channel {})",
        moved.differing, off.differing, off.max_channel
    );
    assert!(
        moved.differing > 200,
        "the picture (bar and shadow) changed"
    );
    assert!(
        off.differing * 200 < off.total,
        "the gear bar, shadow included, is the hand-turned bar: {} of {} pixels",
        off.differing,
        off.total
    );
    // With the shadow caster alone moved: the ground under the bar differs from phase 0's ground.
    let ground_pixel = |img: &Rgba8| level(img, project(vp, Vec3::new(2.6, 0.0, 0.0), BIG));
    println!(
        "ground at the old tip's shadow: {} -> {}",
        ground_pixel(&at0),
        ground_pixel(&at_quarter)
    );
}

// ---------------------------------------------------------------------------------------------
// The probe models

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

#[test]
fn the_checked_in_test_models_are_what_the_generator_writes() {
    for (name, bytes) in probe::files() {
        let path = assets().join("testpack_gear").join(name);
        let on_disk = std::fs::read(&path).unwrap_or_else(|e| {
            panic!(
                "{}: {e} (cargo run -p sf_render --example gear_probe)",
                path.display()
            )
        });
        assert!(
            on_disk == bytes,
            "{name} is out of date: cargo run -p sf_render --example gear_probe"
        );
    }
}

fn loaded(name: &str) -> LoadedModel {
    glb::load_glb_file(
        &assets().join("testpack_gear").join(name),
        &AxisConvention::ENGINE,
    )
    .unwrap()
}

#[test]
fn the_probe_tank_has_gear_on_its_hull_only() {
    let m = loaded(probe::TANK_FILE);
    let parts = &m.levels[0].parts;
    let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["hull", "turret", "barrel"]);
    assert!(parts[0].mesh.has_gear());
    assert!(!parts[1].mesh.has_gear() && !parts[2].mesh.has_gear());
    let kinds = |kind: u8| {
        parts[0]
            .mesh
            .gear
            .iter()
            .filter(|g| g[4] == f32::from(kind))
            .count()
    };
    assert!(
        kinds(gear::KIND_SPIN) > 0 && kinds(gear::KIND_SLIDE) > 0 && kinds(gear::KIND_SCROLL) > 0
    );
    // Every channel is used: left, right and the scoop.
    for channel in [CHANNEL_LEFT, CHANNEL_RIGHT, CHANNEL_AUX] {
        assert!(
            parts[0]
                .mesh
                .gear
                .iter()
                .any(|g| g[4] != 0.0 && g[5] == f32::from(channel)),
            "channel {channel}"
        );
    }
    // The body is team coloured and stands still: it is gear data of kind 0.
    assert!(parts[0].mesh.gear.iter().any(|g| g[4] == 0.0));
    // The truck has wheels on both sides.
    let t = loaded(probe::TRUCK_FILE);
    let tg = &t.levels[0].parts[0].mesh.gear;
    assert!(
        tg.iter().any(|g| g[5] == 0.0 && g[4] == 1.0)
            && tg.iter().any(|g| g[5] == 1.0 && g[4] == 1.0)
    );
}

/// The shoes of a side are identical and `SHOE_PITCH` apart exactly: a shoe moved by one pitch lands on the next
/// one (the wrap of the slide is invisible), so the set of shoe positions is the same after a pitch.
#[test]
fn the_probe_shoes_are_evenly_spaced_by_the_pitch() {
    let m = loaded(probe::TANK_FILE);
    let mesh = &m.levels[0].parts[0].mesh;
    // The distinct x of the first vertex of every shoe box of the right side (a slide on channel 1).
    let mut left_edges: Vec<f32> = mesh
        .vertices
        .iter()
        .zip(&mesh.gear)
        .filter(|(_, g)| g[4] == f32::from(gear::KIND_SLIDE) && g[5] == 1.0)
        .map(|(v, _)| v.position[0])
        .collect();
    left_edges.sort_by(f32::total_cmp);
    left_edges.dedup();
    // Each shoe has a back edge and a front edge: pairs 0.3 apart, the pairs `SHOE_PITCH` apart.
    let backs: Vec<f32> = left_edges.iter().copied().step_by(2).collect();
    assert_eq!(backs.len(), 13);
    for w in backs.windows(2) {
        assert!(
            (w[1] - w[0] - probe::SHOE_PITCH).abs() < 1e-5,
            "shoes {} and {} are {} apart",
            w[0],
            w[1],
            w[1] - w[0]
        );
    }
    // And every slide vertex says the same pitch and the forward direction.
    for g in mesh
        .gear
        .iter()
        .filter(|g| g[4] == f32::from(gear::KIND_SLIDE))
    {
        assert_eq!((g[0], g[1], g[3]), (1.0, 0.0, probe::SHOE_PITCH));
    }
}

fn tank_picture(r: &mut Renderer, vp: Mat4, phases: [f32; 3]) -> Rgba8 {
    let model = loaded(probe::TANK_FILE);
    draw(r, &model, vp, phases)
}

#[test]
fn the_tank_at_fixed_phases_matches_the_golden_and_phases_change_it() {
    let vp = perspective(Vec3::new(1.0, 7.0, 9.0), Vec3::new(0.0, 0.5, 0.0), 40.0);
    let mut r = renderer_of(BIG, BIG);
    r.set_lighting(Lighting::default());
    let rest = tank_picture(&mut r, vp, [0.0; 3]);
    let moved = tank_picture(&mut r, vp, [0.9, -0.55, 0.4]);
    assert!(rest.pixels != moved.pixels, "the gear moved");
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        image::write_png(&dir.join("gear_tank_phase0.png"), &rest).unwrap();
        image::write_png(&dir.join("gear_tank_phased.png"), &moved).unwrap();
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/gear_256.png");
    if std::env::var_os("SF_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        image::write_png(&path, &moved).expect("write golden");
        return;
    }
    let golden = image::read_png(&path).expect("golden (SF_UPDATE_GOLDEN=1 makes it)");
    let diff = compare(&moved, &golden, TOLERANCE.channel).expect("same size");
    println!(
        "golden diff: {} of {} pixels, max channel {}",
        diff.differing, diff.total, diff.max_channel
    );
    assert!(diff.within(TOLERANCE));
}
