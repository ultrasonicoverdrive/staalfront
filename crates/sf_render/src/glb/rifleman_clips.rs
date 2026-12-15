//! The clip generator of WP11.7f-0: our own `idle`, `walk`, `fire` and `die` clips and a rifle for the
//! MakeHuman rifleman, written into a new GLB. No Blender, no external clip, no motion capture: every key is
//! computed here from the joint names and the bind pose of the source file, so the output is
//! reproducible: a test regenerates it and compares by value (equal JSON with accessor min/max cleared, equal
//! non-float bytes, floats within 1e-5, since the platform maths library may round `sin`/`cos` differently).
//!
//! ```text
//! assets/source/makehuman/meridian_rifleman.glb  --generate-->  assets/dev_anim_v1/meridian_rifleman_anim.glb
//! ```
//!
//! # What is read, what is written
//!
//! Read from the source (`assets/source/makehuman/meridian_rifleman.glb`, which is never changed): the 64 nodes
//! with their names and bind transforms, the skin (53 joints of the MPFB2 `game_engine` rig, inverse bind
//! matrices), the three level meshes with their UVs, joints and weights, and the one texture. Written: the
//! same nodes, skin and meshes, **plus** a rifle in each of LOD0, LOD1 and LOD2, **plus** the four clips, **plus**
//! the texture with one patch of dark metal painted into an unused corner of it (the rifle's colour; the
//! one material and the one texture stay one).
//!
//! # How a pose is made
//!
//! The bind pose is an A-pose with bone axes that point every which way (Blender's bone rolls), so a local
//! angle of a joint means nothing by itself. A pose here is a set of **world-space rotations** `delta[j]`
//! applied on top of the bind rotation of joint `j` (so `delta = identity` is the bind pose), in the engine's
//! figure axes (`+X` forward, `+Y` up, `+Z` the right side). The local rotation that goes into a key is
//! `inverse(parent world) * delta * bind world` ([`Pose::local_rotation`]). Limbs are placed by two-bone IK
//! ([`two_bone`]): the legs so that the feet stand on the ground where the walk cycle wants them, the arms so
//! that the hands are on the rifle. Each frame is solved exactly at the bake rate of the engine (30 fps), so
//! the baked rows hold the solved pose and not an interpolation of it.
//!
//! **Keys.** 16 joints are keyed (rotation): `Root`, `pelvis`, `spine_02`, `head`, upper arm, forearm and hand
//! on both sides, thigh, calf and foot on both sides, and `Root` has one translation channel too (the height
//! of the body, which rotations alone cannot give: a walk with the knees flexed and a fall to the ground need
//! the body to move up and down). Every other joint (the other spine joints, the neck, the clavicles, the toes
//! and the 30 finger joints) has no channel and keeps its bind transform relative to its parent.
//!
//! The clip numbers below are asset-authoring constants: they make a file that is pinned by a value compare
//! (floats within 1e-5) in a test, they are not tuning values of the game. What the game tunes (the stride speed per model, which file
//! the trial draws) is in `assets/config/anim_look.ron`.

use std::collections::BTreeMap;

use glam::{Mat3, Mat4, Quat, Vec3};

/// The source file, relative to `assets/`.
pub const SOURCE_FILE: &str = "source/makehuman/meridian_rifleman.glb";
/// The generated file, relative to `assets/`.
pub const OUTPUT_FILE: &str = "dev_anim_v1/meridian_rifleman_anim.glb";

/// The joints with a rotation channel, by name.
pub const KEYED: [&str; 16] = [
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
    "foot_r",
];

/// The joint that gets the translation channel.
pub const MOVING: &str = "Root";

/// Lengths of the clips in seconds and their frames at the bake rate (30 fps), in the order of
/// [`CLIPS`]: `idle`, `walk`, `fire`, `die`.
pub const CLIP_SECONDS: [f32; 4] = [2.0, 0.6, 0.4, 1.1];
/// The clip names, as `sf_render::anim::CLIP_NAMES`.
pub const CLIPS: [&str; 4] = ["idle", "walk", "fire", "die"];

/// The frames of a clip: its length at 30 fps.
pub fn frames_of(clip: usize) -> usize {
    (CLIP_SECONDS[clip] * 30.0).round() as usize
}

/// How the `walk` cycle is built (metres, fractions of the cycle). It is a **jog**: the rifleman of `unit_defs.ron`
/// moves at 0.7 cells/s of 4 m = 2.8 m/s, which no walk reaches, and the engine clamps the walk rate. Two steps
/// in [`CLIP_SECONDS`]`[1]`; each foot is on the ground for [`WALK_STANCE`] of the cycle (less than half, so both
/// feet are in the air for a moment) and travels [`WALK_TRAVEL`] metres backwards along the body while it is, at
/// a constant speed: that speed is the speed the clip is planted at (2.8 m/s).
pub const WALK_STANCE: f32 = 0.45;
/// Distance the planted foot travels along the body during its stance, metres.
pub const WALK_TRAVEL: f32 = 0.756;
/// `+X` of the ball of the foot at the start of its stance (heel strike), metres from the hip.
pub const WALK_FRONT: f32 = 0.46;

/// The ground speed (metres per second) the walk clip is planted at: the travel of a planted foot over the
/// time it is planted.
pub fn walk_stride_speed() -> f32 {
    WALK_TRAVEL / (WALK_STANCE * CLIP_SECONDS[1])
}

/// Metres the figure travels in one run of the walk clip (two steps).
pub fn walk_stride_metres() -> f32 {
    walk_stride_speed() * CLIP_SECONDS[1]
}

// ---------------------------------------------------------------------------------------------------------
// The source file.

/// One triangle level of the source: attributes as the loader reads them.
#[derive(Clone, Debug)]
struct Level {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    joints: Vec<[u8; 4]>,
    weights: Vec<[f32; 4]>,
    indices: Vec<u16>,
}

/// A node of the source file.
#[derive(Clone, Debug)]
struct SourceNode {
    name: String,
    children: Vec<usize>,
    mesh: Option<usize>,
    skin: Option<usize>,
    t: Vec3,
    r: Quat,
    s: Vec3,
}

/// The rig of the source file and its bind pose in world space.
#[derive(Clone, Debug)]
pub struct Rig {
    nodes: Vec<SourceNode>,
    parent: Vec<Option<usize>>,
    /// Parents before children.
    order: Vec<usize>,
    /// Bind world rotation and position of every node.
    wr: Vec<Quat>,
    wp: Vec<Vec3>,
    /// The skin's joints (node indices) and their inverse bind matrices.
    skin_joints: Vec<usize>,
    ibm: Vec<Mat4>,
    scene_roots: Vec<usize>,
    levels: Vec<Level>,
    png: Vec<u8>,
}

impl Rig {
    /// Reads the source file. The error says what is not as the generator expects (it is written for this file).
    pub fn read(bytes: &[u8]) -> Result<Rig, String> {
        let gltf = gltf::Gltf::from_slice(bytes).map_err(|e| format!("source glb: {e}"))?;
        let blob = gltf.blob.as_deref().ok_or("source glb: no BIN chunk")?;
        let doc = &gltf.document;
        if doc.skins().count() != 1 || doc.meshes().count() != 3 || doc.materials().count() != 1 {
            return Err("source glb: expected one skin, three meshes and one material".into());
        }
        let mut nodes = Vec::new();
        let mut parent = vec![None; doc.nodes().count()];
        for n in doc.nodes() {
            let (t, r, s) = n.transform().decomposed();
            nodes.push(SourceNode {
                name: n.name().unwrap_or("").to_string(),
                children: n.children().map(|c| c.index()).collect(),
                mesh: n.mesh().map(|m| m.index()),
                skin: n.skin().map(|s| s.index()),
                t: Vec3::from(t),
                r: Quat::from_array(r),
                s: Vec3::from(s),
            });
        }
        for (i, n) in nodes.iter().enumerate() {
            for &c in &n.children {
                parent[c] = Some(i);
            }
        }
        let scene = doc.default_scene().ok_or("source glb: no default scene")?;
        let scene_roots: Vec<usize> = scene.nodes().map(|n| n.index()).collect();
        // Parents before children.
        let mut order = Vec::new();
        let mut stack: Vec<usize> = (0..nodes.len()).filter(|&i| parent[i].is_none()).collect();
        stack.reverse();
        while let Some(n) = stack.pop() {
            order.push(n);
            for &c in nodes[n].children.iter().rev() {
                stack.push(c);
            }
        }
        let mut wr = vec![Quat::IDENTITY; nodes.len()];
        let mut wp = vec![Vec3::ZERO; nodes.len()];
        for &n in &order {
            let (pr, pp) = parent[n].map_or((Quat::IDENTITY, Vec3::ZERO), |p| (wr[p], wp[p]));
            wr[n] = pr * nodes[n].r;
            wp[n] = pp + pr * nodes[n].t;
        }
        let skin = doc.skins().next().ok_or("no skin")?;
        let skin_joints: Vec<usize> = skin.joints().map(|j| j.index()).collect();
        let ibm: Vec<Mat4> = skin
            .reader(|_| Some(blob))
            .read_inverse_bind_matrices()
            .ok_or("source glb: no inverse bind matrices")?
            .map(|m| Mat4::from_cols_array_2d(&m))
            .collect();
        if ibm.len() != skin_joints.len() {
            return Err("source glb: inverse bind matrices and joints differ".into());
        }
        let mut levels = Vec::new();
        for mesh in doc.meshes() {
            let prim = mesh
                .primitives()
                .next()
                .filter(|_| mesh.primitives().count() == 1)
                .ok_or("source glb: a mesh with other than one primitive")?;
            let rd = prim.reader(|_| Some(blob));
            let positions: Vec<[f32; 3]> = rd.read_positions().ok_or("no positions")?.collect();
            let level = Level {
                normals: rd.read_normals().ok_or("no normals")?.collect(),
                uvs: rd.read_tex_coords(0).ok_or("no uvs")?.into_f32().collect(),
                joints: rd
                    .read_joints(0)
                    .ok_or("no joints")?
                    .into_u16()
                    .map(|j| j.map(|v| v as u8))
                    .collect(),
                weights: rd.read_weights(0).ok_or("no weights")?.into_f32().collect(),
                indices: rd
                    .read_indices()
                    .ok_or("no indices")?
                    .into_u32()
                    .map(|i| i as u16)
                    .collect(),
                positions,
            };
            levels.push(level);
        }
        let image = doc.images().next().ok_or("source glb: no image")?;
        let png = match image.source() {
            gltf::image::Source::View { view, .. } => {
                blob[view.offset()..view.offset() + view.length()].to_vec()
            }
            gltf::image::Source::Uri { .. } => return Err("source glb: an image by uri".into()),
        };
        Ok(Rig {
            nodes,
            parent,
            order,
            wr,
            wp,
            skin_joints,
            ibm,
            scene_roots,
            levels,
            png,
        })
    }

    /// The node with this name.
    pub fn node(&self, name: &str) -> usize {
        self.nodes
            .iter()
            .position(|n| n.name == name)
            .unwrap_or_else(|| panic!("the source has no node {name}"))
    }

    /// Bind world position of a node.
    pub fn bind_position(&self, node: usize) -> Vec3 {
        self.wp[node]
    }

    /// Bind world rotation of a node.
    pub fn bind_rotation(&self, node: usize) -> Quat {
        self.wr[node]
    }

    /// The parent of a node.
    pub fn parent_of(&self, node: usize) -> Option<usize> {
        self.parent[node]
    }

    /// The names of the nodes, in the order of the file.
    pub fn node_names(&self) -> Vec<&str> {
        self.nodes.iter().map(|n| n.name.as_str()).collect()
    }

    /// The skin's joints (node indices) and the inverse bind matrices.
    pub fn skin(&self) -> (&[usize], &[Mat4]) {
        (&self.skin_joints, &self.ibm)
    }

    /// Unit direction of the bone `from` towards `to` in the bind pose.
    fn bind_dir(&self, from: usize, to: usize) -> Vec3 {
        (self.wp[to] - self.wp[from]).normalize()
    }
}

// ---------------------------------------------------------------------------------------------------------
// Poses.

/// World positions and rotations of every node of a posed rig.
#[derive(Clone, Debug)]
pub struct Fk {
    pub wr: Vec<Quat>,
    pub wp: Vec<Vec3>,
}

/// A posed rig: the world rotations of the keyed joints (as a delta from the bind pose) and the body height.
#[derive(Clone, Debug)]
pub struct Pose<'a> {
    rig: &'a Rig,
    delta: BTreeMap<usize, Quat>,
    /// Offset of `Root` from its bind position.
    root: Vec3,
    /// By how much each IK-placed end joint (`foot_l`, `hand_r`, ...) missed its target, metres.
    misses: Vec<(String, f32)>,
}

fn rx(deg: f32) -> Quat {
    Quat::from_rotation_x(deg.to_radians())
}
fn ry(deg: f32) -> Quat {
    Quat::from_rotation_y(deg.to_radians())
}
fn rz(deg: f32) -> Quat {
    Quat::from_rotation_z(deg.to_radians())
}
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl<'a> Pose<'a> {
    /// The bind pose.
    pub fn bind(rig: &'a Rig) -> Pose<'a> {
        Pose {
            rig,
            delta: BTreeMap::new(),
            root: Vec3::ZERO,
            misses: Vec::new(),
        }
    }

    /// How far each IK-placed end joint is from where the pose wanted it (metres, by joint name).
    pub fn misses(&self) -> &[(String, f32)] {
        &self.misses
    }

    fn set(&mut self, name: &str, delta: Quat) {
        self.delta.insert(self.rig.node(name), delta);
    }

    /// World positions and rotations under this pose.
    pub fn fk(&self) -> Fk {
        let rig = self.rig;
        let n = rig.nodes.len();
        let mut wr = vec![Quat::IDENTITY; n];
        let mut wp = vec![Vec3::ZERO; n];
        for &i in &rig.order {
            let (pr, pp) = rig.parent[i].map_or((Quat::IDENTITY, Vec3::ZERO), |p| (wr[p], wp[p]));
            let mut t = rig.nodes[i].t;
            if rig.nodes[i].name == MOVING {
                t += self.root;
            }
            wp[i] = pp + pr * t;
            wr[i] = match self.delta.get(&i) {
                Some(d) => *d * rig.wr[i],
                None => pr * rig.nodes[i].r,
            };
        }
        Fk { wr, wp }
    }

    /// The local rotation of a keyed joint under this pose (what goes into a key).
    pub fn local_rotation(&self, fk: &Fk, node: usize) -> Quat {
        let p = self.rig.parent[node].map_or(Quat::IDENTITY, |p| fk.wr[p]);
        (p.inverse() * fk.wr[node]).normalize()
    }

    /// The local translation of the moving joint under this pose.
    fn local_translation(&self, node: usize) -> Vec3 {
        self.rig.nodes[node].t + self.root
    }

    /// Turns the bone `from -> to` to point along `dir` (the joint `from` takes the shortest rotation).
    fn aim(&mut self, from: &str, to: &str, dir: Vec3) {
        let (a, b) = (self.rig.node(from), self.rig.node(to));
        let q = Quat::from_rotation_arc(self.rig.bind_dir(a, b), dir.normalize());
        self.delta.insert(a, q);
    }
}

/// Two-bone IK. Bone 1 runs from `root` to the middle joint (length `l1`), bone 2 from there to the end (`l2`).
/// Returns the unit directions of the two bones, so that the end reaches `target` (or comes as near as the
/// bones allow, the third value being the distance left), with the middle joint bent towards `pole`.
pub fn two_bone(root: Vec3, l1: f32, l2: f32, target: Vec3, pole: Vec3) -> (Vec3, Vec3, f32) {
    let to = target - root;
    let reach = to.length().max(1e-6);
    let u = to / reach;
    let d = reach.clamp((l1 - l2).abs() + 1e-4, l1 + l2 - 1e-4);
    let cos_a = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).sqrt();
    let mut p = pole - u * pole.dot(u);
    if p.length() < 1e-5 {
        p = u.any_orthonormal_vector();
    }
    let p = p.normalize();
    let d1 = u * cos_a + p * sin_a;
    let mid = root + d1 * l1;
    let end_reach = root + u * d;
    let d2 = (end_reach - mid).normalize();
    let miss = (root + d1 * l1 + d2 * l2 - target).length();
    (d1, d2, miss)
}

/// The side of a limb: `+Z` is the figure's right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

impl Side {
    fn tag(self) -> &'static str {
        match self {
            Side::Left => "l",
            Side::Right => "r",
        }
    }
    fn z(self) -> f32 {
        match self {
            Side::Left => -1.0,
            Side::Right => 1.0,
        }
    }
}

impl<'a> Pose<'a> {
    /// Places one limb of three joints (`top`, `mid`, `end`) with the end joint at `target`, the middle joint
    /// towards `pole`. Returns the distance by which the end misses `target`.
    fn limb(&mut self, top: &str, mid: &str, end: &str, target: Vec3, pole: Vec3) -> f32 {
        let fk = self.fk();
        let rig = self.rig;
        let (a, b, c) = (rig.node(top), rig.node(mid), rig.node(end));
        let l1 = (rig.wp[b] - rig.wp[a]).length();
        let l2 = (rig.wp[c] - rig.wp[b]).length();
        let (d1, d2, miss) = two_bone(fk.wp[a], l1, l2, target, pole);
        self.delta
            .insert(a, Quat::from_rotation_arc(rig.bind_dir(a, b), d1));
        self.delta
            .insert(b, Quat::from_rotation_arc(rig.bind_dir(b, c), d2));
        self.misses.retain(|(n, _)| n != end);
        self.misses.push((end.to_string(), miss));
        miss
    }

    /// A leg: the ankle (`foot_*` joint) at `ankle`, the knee forward. Returns the miss.
    fn leg(&mut self, side: Side, ankle: Vec3) -> f32 {
        let t = side.tag();
        self.limb(
            &format!("thigh_{t}"),
            &format!("calf_{t}"),
            &format!("foot_{t}"),
            ankle,
            Vec3::new(1.0, 0.0, 0.12 * side.z()),
        )
    }

    /// An arm: the wrist (`hand_*` joint) at `wrist`, the elbow down and out. Returns the miss.
    fn arm(&mut self, side: Side, wrist: Vec3) -> f32 {
        let t = side.tag();
        self.limb(
            &format!("upperarm_{t}"),
            &format!("lowerarm_{t}"),
            &format!("hand_{t}"),
            wrist,
            Vec3::new(-0.2, -1.0, 0.8 * side.z()),
        )
    }
}

// ---------------------------------------------------------------------------------------------------------
// The rifle.

/// Where the right hand holds the rifle, in the bind pose: metres from the `hand_r` joint along the hand.
pub const GRIP_OFFSET: f32 = 0.07;
/// Where the left hand holds the rifle in rifle space: metres in front of the right hand's grip.
pub const FOREGRIP: f32 = 0.18;

/// A mesh of triangles in rifle space (the grip of the right hand at the origin, the barrel along `+X`, up is
/// `+Y`, the right `+Z`), flat normals, counter-clockwise from outside.
#[derive(Clone, Debug, Default)]
pub struct RifleMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u16>,
}

impl RifleMesh {
    fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    /// A planar face of three or four corners; wound so that its normal points away from `inside`.
    fn face(&mut self, corners: &[[f32; 3]], inside: Vec3) {
        let v: Vec<Vec3> = corners.iter().map(|c| Vec3::from(*c)).collect();
        let mut n = (v[1] - v[0]).cross(v[2] - v[0]).normalize();
        let centre = v.iter().copied().sum::<Vec3>() / v.len() as f32;
        let mut order: Vec<usize> = (0..v.len()).collect();
        if n.dot(centre - inside) < 0.0 {
            order.reverse();
            n = -n;
        }
        let base = self.positions.len() as u16;
        for &i in &order {
            self.positions.push(corners[i]);
            self.normals.push(n.to_array());
        }
        for k in 1..v.len() as u16 - 1 {
            self.indices
                .extend_from_slice(&[base, base + k, base + k + 1]);
        }
    }

    /// The box `lo..hi` with the faces in `faces` (`+x -x +y -y +z -z` as bits 0 to 5).
    fn cuboid(&mut self, lo: [f32; 3], hi: [f32; 3], faces: u8) {
        let ([x0, y0, z0], [x1, y1, z1]) = (lo, hi);
        let inside = Vec3::new(x0 + x1, y0 + y1, z0 + z1) * 0.5;
        let quads: [[[f32; 3]; 4]; 6] = [
            [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
            [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
            [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
            [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
        ];
        for (bit, q) in quads.iter().enumerate() {
            if faces & (1 << bit) != 0 {
                self.face(q, inside);
            }
        }
    }

    /// A prism along `+X` with a triangular section (`apex` up, two corners at the bottom), the back face left
    /// out, seven triangles.
    fn prism(&mut self, x0: f32, x1: f32, base_y: f32, apex_y: f32, half: f32) {
        let inside = Vec3::new(0.5 * (x0 + x1), (2.0 * base_y + apex_y) / 3.0, 0.0);
        let a = [0.0, apex_y, 0.0];
        let b = [0.0, base_y, -half];
        let c = [0.0, base_y, half];
        let at = |p: [f32; 3], x: f32| [x, p[1], p[2]];
        for (p, q) in [(a, b), (b, c), (c, a)] {
            self.face(&[at(p, x0), at(q, x0), at(q, x1), at(p, x1)], inside);
        }
        self.face(&[at(a, x1), at(b, x1), at(c, x1)], inside);
    }
}

/// The rifle of LOD0: the body with the hand guard, the stock, a prism for the barrel and the magazine, 39
/// triangles. The grip of the right hand is the origin; the barrel points along `+X`; the whole rifle is 0.92 m.
pub fn rifle_lod0() -> RifleMesh {
    let mut m = RifleMesh::default();
    // Receiver and hand guard: one box, 12 triangles.
    m.cuboid([-0.12, 0.0, -0.028], [0.45, 0.085, 0.028], 0b11_1111);
    // Stock, open at the front (the receiver covers it): 10.
    m.cuboid([-0.30, -0.045, -0.022], [-0.12, 0.085, 0.022], 0b11_1110);
    // Barrel: a prism, 7.
    m.prism(0.45, 0.62, 0.035, 0.065, 0.016);
    // Magazine, the top inside the receiver: 10.
    m.cuboid([0.04, -0.15, -0.02], [0.10, 0.0, 0.02], 0b11_1011);
    m
}

/// The rifle of LOD1: one thin box, only the faces the camera can see (top and the two sides), 6 triangles.
pub fn rifle_lod1() -> RifleMesh {
    let mut m = RifleMesh::default();
    m.cuboid([-0.30, 0.0, -0.025], [0.62, 0.075, 0.025], 0b11_0100);
    m
}

/// The rifle of LOD2 (WP11.7f-1): the top face of the LOD1 box, one quad, 2 triangles. It is there so that the
/// bounds of LOD2 are those of LOD0 (the rifle sets the length and the width of the figure's box; without it
/// `sf_asset_check` warned `lod-size`, 0.44 m); at the sizes where LOD2 is drawn (a figure under 12 px) it is a
/// dark sliver of a pixel along the arm.
pub fn rifle_lod2() -> RifleMesh {
    let mut m = RifleMesh::default();
    m.cuboid([-0.30, 0.0, -0.025], [0.62, 0.075, 0.025], 0b00_0100);
    m
}

/// The rotation that takes rifle space to the bind pose of the right hand: the barrel along the hand (towards
/// the knuckles), up as near the world `+Y` as the hand allows.
fn rifle_frame(rig: &Rig, side: Side) -> (Mat3, Vec3) {
    let t = side.tag();
    let hand = rig.node(&format!("hand_{t}"));
    let knuckle = rig.node(&format!("middle_01_{t}"));
    let x = rig.bind_dir(hand, knuckle);
    let y = (Vec3::Y - x * x.dot(Vec3::Y)).normalize();
    let z = x.cross(y);
    (Mat3::from_cols(x, y, z), x)
}

/// Where rifle space sits in the bind pose: its axes (columns, in world axes) and its origin (the grip of the
/// right hand).
fn rifle_placement(rig: &Rig) -> (Mat3, Vec3) {
    let (frame, x) = rifle_frame(rig, Side::Right);
    (frame, rig.wp[rig.node("hand_r")] + x * GRIP_OFFSET)
}

// ---------------------------------------------------------------------------------------------------------
// The poses of the four clips.

/// How the rifle is held: where the right hand's grip is (metres, relative to `spine_02` in the figure axes,
/// turned with the torso) and how the rifle is turned in the world.
#[derive(Clone, Copy, Debug)]
struct Hold {
    grip: Vec3,
    rifle: Quat,
}

const SPINE: &str = "spine_02";

impl<'a> Pose<'a> {
    /// Both hands on the rifle. Needs the torso (`spine_02`) and the pelvis set already. Returns the misses of
    /// the two wrists.
    fn hold_rifle(&mut self, hold: Hold) -> (f32, f32) {
        let rig = self.rig;
        let spine = rig.node(SPINE);
        let fk = self.fk();
        let torso = self.delta.get(&spine).copied().unwrap_or(Quat::IDENTITY);
        let grip = fk.wp[spine] + torso * hold.grip;
        let along = hold.rifle * Vec3::X;
        let wrist_r = grip - along * GRIP_OFFSET;
        let wrist_l = grip + along * (FOREGRIP - GRIP_OFFSET);
        let miss_r = self.arm(Side::Right, wrist_r);
        let miss_l = self.arm(Side::Left, wrist_l);
        for side in [Side::Right, Side::Left] {
            let (frame, _) = rifle_frame(rig, side);
            let d = hold.rifle * Quat::from_mat3(&frame).inverse();
            self.delta
                .insert(rig.node(&format!("hand_{}", side.tag())), d);
        }
        (miss_r, miss_l)
    }

    /// The head looks along `yaw` degrees about the vertical (0 = straight ahead), tipped by `pitch`.
    fn look(&mut self, yaw: f32, pitch: f32) {
        self.set("head", ry(yaw) * rz(pitch));
    }

    /// Both feet flat on the ground where they are in the bind pose, with the body `drop` metres lower.
    fn stand(&mut self, drop: f32) -> f32 {
        self.root = Vec3::new(0.0, -drop, 0.0);
        let rig = self.rig;
        let mut miss = 0.0_f32;
        for side in [Side::Left, Side::Right] {
            let foot = rig.node(&format!("foot_{}", side.tag()));
            miss = miss.max(self.leg(side, rig.wp[foot]));
            self.set(&format!("foot_{}", side.tag()), Quat::IDENTITY);
        }
        miss
    }
}

/// The ready pose held at the low ready: the rifle across the front of the chest, the muzzle down, the torso
/// turned a little to the right.
fn ready_hold(pitch: f32) -> Hold {
    Hold {
        grip: Vec3::new(0.14, -0.03, 0.15),
        rifle: ry(2.0) * rz(-pitch),
    }
}

/// `idle`: breathing at the low ready. `p` is the phase `0..1` of the 2 s loop.
fn pose_idle(rig: &Rig, p: f32) -> Pose<'_> {
    let breath = (std::f32::consts::TAU * p).sin();
    let mut pose = Pose::bind(rig);
    pose.set("pelvis", ry(-8.0));
    pose.set(SPINE, ry(-30.0) * rz(2.0 + 0.9 * breath));
    pose.look(
        -4.0 + 5.0 * (std::f32::consts::TAU * p).cos() * 0.5,
        2.0 * breath,
    );
    // The feet stand where they are in the bind pose, under the turned pelvis.
    pose.stand(0.015 - 0.003 * breath);
    pose.hold_rifle(ready_hold(22.0 + 1.5 * breath));
    pose
}

/// How far the ball of the foot is lifted while the heel is up, so that the toes stay on the ground (the toe tip is
/// about 7 cm in front of the ball joint).
fn toe_lift(pitch: f32) -> f32 {
    0.07 * (-pitch).max(0.0).to_radians().sin()
}

/// Frames of the walk cycle of one foot: where the ball of the foot and the pitch of the foot are at the
/// phase `u` (`0..1`, 0 = the foot has just come down in front).
fn foot_cycle(u: f32) -> (f32, f32, f32) {
    let t = CLIP_SECONDS[1];
    let v = walk_stride_speed();
    let back = WALK_FRONT - WALK_TRAVEL;
    let ball_y0 = 0.008;
    if u < WALK_STANCE {
        let s = u / WALK_STANCE;
        let x = WALK_FRONT - WALK_TRAVEL * s;
        // The heel comes up over the last third of the stance, the ball stays where it is.
        let pitch = -28.0 * smooth((s - 0.65) / 0.35);
        (x, ball_y0 + toe_lift(pitch), pitch)
    } else {
        let w = (u - WALK_STANCE) / (1.0 - WALK_STANCE);
        let tw = (1.0 - WALK_STANCE) * t;
        // Hermite from `back` to `WALK_FRONT`, leaving and arriving at the speed of the ground under it.
        let m = -v * tw;
        let (w2, w3) = (w * w, w * w * w);
        let h00 = 2.0 * w3 - 3.0 * w2 + 1.0;
        let h10 = w3 - 2.0 * w2 + w;
        let h01 = -2.0 * w3 + 3.0 * w2;
        let h11 = w3 - w2;
        let x = h00 * back + h10 * m + h01 * WALK_FRONT + h11 * m;
        let lift = 0.12 * (std::f32::consts::PI * w).sin().powf(1.4);
        let pitch = -28.0 * (1.0 - smooth(w / 0.7));
        (x, ball_y0 + lift + toe_lift(pitch), pitch)
    }
}

/// `walk`: two steps, the rifle held at the low ready. `p` is the phase `0..1` of the loop.
fn pose_walk(rig: &Rig, p: f32) -> Pose<'_> {
    let tau = std::f32::consts::TAU;
    let mut pose = Pose::bind(rig);
    // The knees take the landing: the body is lowest at mid-stance (p = 0.225 and 0.725) and highest in the
    // short flight between the steps.
    let drop = 0.092 + 0.022 * (2.0 * tau * (p - 0.225)).cos();
    pose.root = Vec3::new(0.0, -drop, 0.0);
    let yaw = 4.0 * (tau * p).sin();
    pose.set("pelvis", ry(-6.0 + yaw) * rx(1.5 * (2.0 * tau * p).sin()));
    pose.set(SPINE, ry(-16.0 - 0.8 * yaw) * rz(3.0));
    pose.look(-4.0, 0.0);
    // Feet: the right foot starts its stance at phase 0, the left half a cycle later.
    let ball_to_ankle = {
        let ball = rig.wp[rig.node("ball_r")];
        let ankle = rig.wp[rig.node("foot_r")];
        ankle - ball
    };
    for (side, offset) in [(Side::Right, 0.0), (Side::Left, 0.5)] {
        let u = (p + offset).fract();
        let (x, y, pitch) = foot_cycle(u);
        let ball = Vec3::new(x, y, 0.12 * side.z());
        let o = Vec3::new(ball_to_ankle.x, ball_to_ankle.y, 0.0);
        let ankle = ball + rz(pitch) * o;
        pose.leg(side, ankle);
        pose.set(&format!("foot_{}", side.tag()), rz(pitch));
    }
    pose.hold_rifle(Hold {
        grip: Vec3::new(0.14, -0.03, 0.15),
        rifle: ry(2.0 + 0.5 * yaw) * rz(-20.0),
    });
    pose
}

/// `fire`: the rifle shouldered, one recoil. `p` is `0..1` of the clip (it plays once).
fn pose_fire(rig: &Rig, p: f32) -> Pose<'_> {
    let t = p * CLIP_SECONDS[2];
    // Comes up to the shoulder in 0.07 s, kicks at 0.08 s, settles back by 0.28 s.
    let up = smooth(t / 0.07);
    let kick = if t < 0.08 {
        smooth(t / 0.08)
    } else {
        1.0 - smooth((t - 0.08) / 0.2)
    };
    let mut pose = Pose::bind(rig);
    pose.set("pelvis", ry(-10.0));
    pose.set(SPINE, ry(-34.0) * rz(lerp(0.0, 3.0, up) + 2.5 * kick));
    pose.look(-2.0, 0.0);
    pose.stand(0.025);
    let ready = ready_hold(22.0);
    let shoulder = Hold {
        grip: Vec3::new(0.27, 0.19, 0.19),
        rifle: ry(3.0) * rz(2.0 * kick),
    };
    let hold = Hold {
        grip: ready.grip.lerp(shoulder.grip, up) + Vec3::new(-0.045 * kick, 0.0, 0.0),
        rifle: ready.rifle.slerp(shoulder.rifle, up),
    };
    pose.hold_rifle(hold);
    pose
}

/// The world rotation a keyed joint has under a pose, as a delta from its bind rotation.
fn effective_delta(rig: &Rig, fk: &Fk, node: usize) -> Quat {
    fk.wr[node] * rig.wr[node].inverse()
}

/// The pose that is `t` of the way from `a` to `b`: every keyed joint turned by the slerp of the two world
/// rotations, the body height blended.
fn blend<'a>(a: &Pose<'a>, b: &Pose<'a>, t: f32) -> Pose<'a> {
    let (fa, fb) = (a.fk(), b.fk());
    let mut out = Pose::bind(a.rig);
    for name in KEYED {
        let n = a.rig.node(name);
        let q = effective_delta(a.rig, &fa, n).slerp(effective_delta(a.rig, &fb, n), t);
        out.delta.insert(n, q);
    }
    out.root = a.root.lerp(b.root, t);
    out
}

/// The lowest point of the skinned body and rifle under a pose (the vertices of LOD0).
fn lowest_point(rig: &Rig, fk: &Fk) -> f32 {
    let mats: Vec<Mat4> = rig
        .skin_joints
        .iter()
        .enumerate()
        .map(|(j, &n)| Mat4::from_rotation_translation(fk.wr[n], fk.wp[n]) * rig.ibm[j])
        .collect();
    let skin = |p: Vec3, joints: [u8; 4], weights: [f32; 4]| -> f32 {
        (0..4)
            .map(|k| weights[k] * mats[joints[k] as usize].transform_point3(p).y)
            .sum()
    };
    let level = &rig.levels[0];
    let mut lowest = f32::MAX;
    for i in 0..level.positions.len() {
        let y = skin(
            Vec3::from(level.positions[i]),
            level.joints[i],
            level.weights[i],
        );
        lowest = lowest.min(y);
    }
    let (frame, origin) = rifle_placement(rig);
    let hand = rig.node("hand_r");
    let joint = rig.skin_joints.iter().position(|&j| j == hand).unwrap_or(0) as u8;
    for p in &rifle_lod0().positions {
        let at = origin + frame * Vec3::from(*p);
        lowest = lowest.min(skin(at, [joint, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]));
    }
    lowest
}

/// The upright body of the `die` clip at the moment of the hit (`flung`), with the arms thrown out, the head
/// back and the knees buckling, and when it lies (`lying`), all in the body's own frame (before it falls over).
fn die_poses(rig: &Rig) -> (Pose<'_>, Pose<'_>) {
    // Directions are given for the right side; the left is mirrored in `z`.
    let arms = |pose: &mut Pose, upper: Vec3, lower: Vec3| {
        for side in [Side::Right, Side::Left] {
            let m = Vec3::new(1.0, 1.0, side.z());
            let t = side.tag();
            pose.aim(
                &format!("upperarm_{t}"),
                &format!("lowerarm_{t}"),
                upper * m,
            );
            pose.aim(&format!("lowerarm_{t}"), &format!("hand_{t}"), lower * m);
            let lowerarm = rig.node(&format!("lowerarm_{t}"));
            let q = pose.delta[&lowerarm];
            pose.delta.insert(rig.node(&format!("hand_{t}")), q);
        }
    };
    let mut flung = Pose::bind(rig);
    flung.root = Vec3::new(0.0, -0.20, 0.0);
    flung.set("pelvis", rz(8.0));
    flung.set(SPINE, rz(26.0));
    flung.set("head", rz(38.0));
    arms(
        &mut flung,
        Vec3::new(-0.35, 0.10, 0.93),
        Vec3::new(-0.50, 0.40, 0.77),
    );
    for (side, hip, knee) in [(Side::Right, 20.0, 55.0), (Side::Left, 38.0, 70.0)] {
        let t = side.tag();
        flung.set(&format!("thigh_{t}"), rz(hip));
        flung.set(&format!("calf_{t}"), rz(hip - knee));
        flung.set(&format!("foot_{t}"), rz(hip - knee + 20.0));
    }
    let mut lying = Pose::bind(rig);
    lying.set("pelvis", ry(6.0));
    lying.set(SPINE, rz(-4.0) * ry(8.0));
    lying.set("head", ry(38.0) * rz(8.0));
    arms(
        &mut lying,
        Vec3::new(0.05, -0.40, 0.91),
        Vec3::new(0.20, -0.55, 0.81),
    );
    for (side, hip, knee) in [(Side::Right, 6.0, 4.0), (Side::Left, 30.0, 52.0)] {
        let t = side.tag();
        lying.set(&format!("thigh_{t}"), rz(hip));
        lying.set(&format!("calf_{t}"), rz(hip - knee));
        lying.set(&format!("foot_{t}"), rz(hip - knee + 55.0));
    }
    (flung, lying)
}

/// `die`: a hit that throws the arms out and the head back, the knees buckle, and the body falls backwards
/// about the heels onto the ground, where it stays. `p` is `0..1` of the clip. The body is posed upright first
/// (the ready pose, the thrown pose, the lying pose, blended) and then turned about the heels as a whole.
fn pose_die(rig: &Rig, p: f32) -> Pose<'_> {
    let ready = pose_idle(rig, 0.0);
    let (flung, lying) = die_poses(rig);
    let hit = smooth(p / 0.20);
    let settle = smooth((p - 0.55) / 0.45);
    let upright = blend(&blend(&ready, &flung, hit), &lying, settle);
    // The fall: it starts when the knees go and accelerates, then the ground stops it with a small bounce.
    let s = ((p - 0.14) / 0.76).clamp(0.0, 1.0);
    let bounce = ((p - 0.90) / 0.10).clamp(0.0, 1.0);
    let theta = 90.0 * s * s - 3.0 * (std::f32::consts::PI * bounce).sin();
    let fall = rz(theta);
    let mut pose = Pose::bind(rig);
    let upright_fk = upright.fk();
    for name in KEYED {
        let n = rig.node(name);
        pose.delta
            .insert(n, fall * effective_delta(rig, &upright_fk, n));
    }
    pose.root = fall * upright.root + Vec3::new(-0.12 * s * s, 0.0, 0.0);
    // The ground holds the body up: never lower than the floor.
    let low = lowest_point(rig, &pose.fk());
    if low < 0.0 {
        pose.root.y -= low;
    }
    pose
}

fn pose_of<'a>(rig: &'a Rig, clip: usize, frame: usize) -> Pose<'a> {
    let n = frames_of(clip);
    match clip {
        0 => pose_idle(rig, (frame % n) as f32 / n as f32),
        1 => pose_walk(rig, (frame % n) as f32 / n as f32),
        2 => pose_fire(rig, frame as f32 / n as f32),
        3 => pose_die(rig, frame as f32 / n as f32),
        _ => unreachable!("four clips"),
    }
}

/// The pose of clip `clip` at `frame` (0 to `frames_of(clip)`; a looping clip's last frame is its first).
pub fn pose_at(rig: &Rig, clip: usize, frame: usize) -> Pose<'_> {
    pose_of(rig, clip, frame)
}

/// The world positions of every node under that pose (tests and tools).
pub fn solved(rig: &Rig, clip: usize, frame: usize) -> Fk {
    pose_of(rig, clip, frame).fk()
}

// ---------------------------------------------------------------------------------------------------------
// The file.

fn f(v: f32) -> String {
    format!("{v:?}")
}

fn join<T: ToString>(v: impl IntoIterator<Item = T>) -> String {
    v.into_iter()
        .map(|x| x.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

struct Bin {
    bin: Vec<u8>,
    views: Vec<String>,
    accessors: Vec<String>,
}

impl Bin {
    fn push(
        &mut self,
        bytes: &[u8],
        target: Option<u32>,
        component: u32,
        count: usize,
        kind: &str,
        extra: &str,
    ) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(bytes);
        let target = target.map_or(String::new(), |t| format!(",\"target\":{t}"));
        self.views.push(format!(
            "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}{target}}}",
            bytes.len()
        ));
        self.accessors.push(format!(
            "{{\"bufferView\":{},\"componentType\":{component},\"count\":{count},\"type\":\"{kind}\"{extra}}}",
            self.views.len() - 1
        ));
        self.accessors.len() - 1
    }

    fn floats(
        &mut self,
        v: &[f32],
        per: usize,
        kind: &str,
        extra: &str,
        target: Option<u32>,
    ) -> usize {
        let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
        self.push(&bytes, target, 5126, v.len() / per, kind, extra)
    }

    /// A buffer view that is no accessor (the image).
    fn view(&mut self, bytes: &[u8]) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(bytes);
        self.views.push(format!(
            "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}}}",
            bytes.len()
        ));
        self.views.len() - 1
    }
}

/// The corner of the texture that no triangle of any level uses, where the dark metal of the rifle is painted:
/// pixels `0..PATCH` in both directions.
pub const PATCH: u32 = 48;
/// The colour of the dark metal, RGBA.
pub const METAL: [u8; 4] = [48, 50, 53, 255];

/// The texture of the source with the patch painted. The error says the patch is not free.
fn painted_texture(rig: &Rig) -> Result<(Vec<u8>, u32), String> {
    let image = crate::image::decode_png(&rig.png).map_err(|e| format!("texture: {e}"))?;
    let (w, h) = (image.width, image.height);
    if w < 4 * PATCH || h < 4 * PATCH {
        return Err("texture too small for the patch".into());
    }
    // No triangle may touch the patch (a margin of a pixel for the filter).
    for (n, level) in rig.levels.iter().enumerate() {
        for tri in level.indices.chunks_exact(3) {
            let uv: Vec<[f32; 2]> = tri.iter().map(|&i| level.uvs[i as usize]).collect();
            let px = |c: usize, size: u32| uv.iter().map(move |p| p[c] * size as f32);
            let (x0, x1) = (
                px(0, w).fold(f32::MAX, f32::min),
                px(0, w).fold(f32::MIN, f32::max),
            );
            let (y0, y1) = (
                px(1, h).fold(f32::MAX, f32::min),
                px(1, h).fold(f32::MIN, f32::max),
            );
            if x0 < PATCH as f32 + 1.0 && y0 < PATCH as f32 + 1.0 && x1 >= 0.0 && y1 >= 0.0 {
                return Err(format!(
                    "LOD{n}: a triangle reaches the metal patch ({x0:.0}..{x1:.0}, {y0:.0}..{y1:.0})"
                ));
            }
        }
    }
    let mut pixels = image.pixels.clone();
    for y in 0..PATCH {
        for x in 0..PATCH {
            let at = ((y * w + x) * 4) as usize;
            pixels[at..at + 4].copy_from_slice(&METAL);
        }
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::High);
        let mut wr = enc.write_header().map_err(|e| e.to_string())?;
        wr.write_image_data(&pixels).map_err(|e| e.to_string())?;
        wr.finish().map_err(|e| e.to_string())?;
    }
    Ok((out, w))
}

/// Triangle limits of the rifle per level (WP11.7f-0): LOD0 39 of the 40 allowed, LOD1 6, LOD2 2 (a quad).
pub const RIFLE_TRIANGLES: [usize; 3] = [39, 6, 2];

/// Writes the new file from the bytes of the source.
pub fn generate(source: &[u8]) -> Result<Vec<u8>, String> {
    let rig = Rig::read(source)?;
    let mut b = Bin {
        bin: Vec::new(),
        views: Vec::new(),
        accessors: Vec::new(),
    };
    let hand_r = rig.node("hand_r");
    let hand_joint = rig
        .skin_joints
        .iter()
        .position(|&j| j == hand_r)
        .ok_or("hand_r is not a joint")? as u8;
    let (frame, origin) = rifle_placement(&rig);
    let rifles = [Some(rifle_lod0()), Some(rifle_lod1()), Some(rifle_lod2())];
    for (m, want) in rifles.iter().zip(RIFLE_TRIANGLES) {
        if m.as_ref().map_or(0, RifleMesh::triangles) != want {
            return Err("the rifle has another triangle count than RIFLE_TRIANGLES".into());
        }
    }
    let (png, tex_side) = painted_texture(&rig)?;
    let uv = [(0.5 * PATCH as f32) / tex_side as f32; 2];

    // Meshes.
    let mut primitives = Vec::new();
    for (level, rifle) in rig.levels.iter().zip(&rifles) {
        let mut l = level.clone();
        if let Some(r) = rifle {
            let base = l.positions.len() as u16;
            for (p, n) in r.positions.iter().zip(&r.normals) {
                l.positions
                    .push((origin + frame * Vec3::from(*p)).to_array());
                l.normals
                    .push((frame * Vec3::from(*n)).normalize().to_array());
                l.uvs.push(uv);
                l.joints.push([hand_joint, 0, 0, 0]);
                l.weights.push([1.0, 0.0, 0.0, 0.0]);
            }
            l.indices.extend(r.indices.iter().map(|i| i + base));
        }
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &l.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let flat = |v: &[[f32; 3]]| v.iter().flatten().copied().collect::<Vec<f32>>();
        let pos = b.floats(
            &flat(&l.positions),
            3,
            "VEC3",
            &format!(
                ",\"min\":[{}],\"max\":[{}]",
                join(lo.map(f)),
                join(hi.map(f))
            ),
            Some(34962),
        );
        let nor = b.floats(&flat(&l.normals), 3, "VEC3", "", Some(34962));
        let tex = b.floats(
            &l.uvs.iter().flatten().copied().collect::<Vec<f32>>(),
            2,
            "VEC2",
            "",
            Some(34962),
        );
        let jnt = b.push(
            &l.joints.iter().flatten().copied().collect::<Vec<u8>>(),
            Some(34962),
            5121,
            l.joints.len(),
            "VEC4",
            "",
        );
        let wgt = b.floats(
            &l.weights.iter().flatten().copied().collect::<Vec<f32>>(),
            4,
            "VEC4",
            "",
            Some(34962),
        );
        let idx = b.push(
            &l.indices
                .iter()
                .flat_map(|i| i.to_le_bytes())
                .collect::<Vec<u8>>(),
            Some(34963),
            5123,
            l.indices.len(),
            "SCALAR",
            "",
        );
        primitives.push(format!(
            "{{\"attributes\":{{\"POSITION\":{pos},\"NORMAL\":{nor},\"TEXCOORD_0\":{tex},\"JOINTS_0\":{jnt},\"WEIGHTS_0\":{wgt}}},\"indices\":{idx},\"material\":0}}"
        ));
    }
    let image_view = b.view(&png);
    let ibm_flat: Vec<f32> = rig.ibm.iter().flat_map(|m| m.to_cols_array()).collect();
    let ibm = b.floats(&ibm_flat, 16, "MAT4", "", None);

    // Clips.
    let keyed: Vec<usize> = KEYED.iter().map(|n| rig.node(n)).collect();
    let moving = rig.node(MOVING);
    let mut animations = Vec::new();
    for (clip, name) in CLIPS.iter().enumerate() {
        let n = frames_of(clip);
        let times: Vec<f32> = (0..=n).map(|i| i as f32 / 30.0).collect();
        let t_max = CLIP_SECONDS[clip];
        let mut times = times;
        *times.last_mut().unwrap() = t_max;
        let input = b.floats(
            &times,
            1,
            "SCALAR",
            &format!(",\"min\":[0.0],\"max\":[{}]", f(t_max)),
            None,
        );
        let poses: Vec<(Fk, Pose<'_>)> = (0..=n)
            .map(|i| {
                let p = pose_of(&rig, clip, i);
                (p.fk(), p)
            })
            .collect();
        let (mut channels, mut samplers) = (Vec::new(), Vec::new());
        for &node in &keyed {
            let mut values = Vec::with_capacity(4 * (n + 1));
            let mut last = Quat::IDENTITY;
            for (fk, pose) in &poses {
                let mut q = pose.local_rotation(fk, node);
                if q.dot(last) < 0.0 {
                    q = -q;
                }
                last = q;
                values.extend_from_slice(&q.to_array());
            }
            let output = b.floats(&values, 4, "VEC4", "", None);
            samplers.push(format!(
                "{{\"input\":{input},\"output\":{output},\"interpolation\":\"LINEAR\"}}"
            ));
            channels.push(format!(
                "{{\"sampler\":{},\"target\":{{\"node\":{node},\"path\":\"rotation\"}}}}",
                samplers.len() - 1
            ));
        }
        let values: Vec<f32> = poses
            .iter()
            .flat_map(|(_, p)| p.local_translation(moving).to_array())
            .collect();
        let output = b.floats(&values, 3, "VEC3", "", None);
        samplers.push(format!(
            "{{\"input\":{input},\"output\":{output},\"interpolation\":\"LINEAR\"}}"
        ));
        channels.push(format!(
            "{{\"sampler\":{},\"target\":{{\"node\":{moving},\"path\":\"translation\"}}}}",
            samplers.len() - 1
        ));
        animations.push(format!(
            "{{\"name\":\"{name}\",\"channels\":[{}],\"samplers\":[{}]}}",
            channels.join(","),
            samplers.join(",")
        ));
    }
    while !b.bin.len().is_multiple_of(4) {
        b.bin.push(0);
    }

    // Nodes.
    let mut nodes = Vec::new();
    for n in &rig.nodes {
        // The level roots are named after the file (sf_asset_check, lod-roots).
        let name = n
            .name
            .replace("meridian_rifleman_LOD", "meridian_rifleman_anim_LOD");
        let mut m = vec![format!("\"name\":\"{name}\"")];
        if !n.children.is_empty() {
            m.push(format!("\"children\":[{}]", join(n.children.iter())));
        }
        if let Some(mesh) = n.mesh {
            m.push(format!("\"mesh\":{mesh}"));
        }
        if let Some(skin) = n.skin {
            m.push(format!("\"skin\":{skin}"));
        }
        if n.t != Vec3::ZERO {
            m.push(format!("\"translation\":[{}]", join(n.t.to_array().map(f))));
        }
        if n.r != Quat::IDENTITY {
            m.push(format!("\"rotation\":[{}]", join(n.r.to_array().map(f))));
        }
        if n.s != Vec3::ONE {
            m.push(format!("\"scale\":[{}]", join(n.s.to_array().map(f))));
        }
        nodes.push(format!("{{{}}}", m.join(",")));
    }
    let meshes: Vec<String> = primitives
        .iter()
        .enumerate()
        .map(|(n, p)| format!("{{\"name\":\"body_LOD{n}\",\"primitives\":[{p}]}}"))
        .collect();
    let mut json = format!(
        "{{\"asset\":{{\"generator\":\"sf_render::glb::rifleman_clips (WP11.7f-0) from meridian_rifleman.glb\",\"version\":\"2.0\"}},\
         \"scene\":0,\"scenes\":[{{\"name\":\"Scene\",\"nodes\":[{}]}}],\"nodes\":[{}],\"meshes\":[{}],\
         \"materials\":[{{\"doubleSided\":true,\"name\":\"soldier\",\"pbrMetallicRoughness\":{{\"baseColorTexture\":{{\"index\":0}},\"metallicFactor\":0.0,\"roughnessFactor\":0.5}}}}],\
         \"textures\":[{{\"sampler\":0,\"source\":0}}],\
         \"images\":[{{\"bufferView\":{image_view},\"mimeType\":\"image/png\",\"name\":\"soldier_basecolor\"}}],\
         \"samplers\":[{{\"magFilter\":9729,\"minFilter\":9987}}],\
         \"skins\":[{{\"inverseBindMatrices\":{ibm},\"joints\":[{}],\"name\":\"SoldierRig\"}}],\
         \"animations\":[{}],\
         \"accessors\":[{}],\"bufferViews\":[{}],\"buffers\":[{{\"byteLength\":{}}}]}}",
        join(rig.scene_roots.iter()),
        nodes.join(","),
        meshes.join(","),
        join(rig.skin_joints.iter()),
        animations.join(","),
        b.accessors.join(","),
        b.views.join(","),
        b.bin.len()
    )
    .into_bytes();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let total = 12 + 8 + json.len() + 8 + b.bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(&(b.bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&b.bin);
    Ok(out)
}
