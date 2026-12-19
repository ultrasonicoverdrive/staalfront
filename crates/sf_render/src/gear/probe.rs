//! Test models with running gear (WP11.11o): a tracked tank and a wheeled truck, written with the glb
//! writer of this crate. They exist to prove the gear data and the gear pipeline, and for the pictures of
//! the PR; no game path uses them, no role of `unit_defs.ron` names them. The generator is opt-in:
//! `cargo run -p sf_render --example gear_probe` writes `assets/testpack_gear/*.glb`, and a test compares the
//! files with what this module makes (so a change here without the files fails).
//!
//! The shipped set v6 is not touched: its generator will write the same attributes in a later content
//! package (`docs/rules/gear_data.md`).
//!
//! The tank (engine axes: front `+X`, up `+Y`, right `+Z`; metres), one level `gear_tank_LOD0`:
//! * `hull`: a team-coloured body, per side (`z = -1.2` left, `+1.2` right) five road wheels (radius 0.35), a
//!   sprocket in front and an idler behind (spin, channel by side, `rate = 1 / radius`), a top run of 13
//!   track shoes `0.4 m` apart (slide `+X`, `wrap_m` 0.4) over a band whose texture scrolls (kind 3, one
//!   repeat of `u` every 0.8 m), and a scoop roller across the front (spin, aux channel).
//! * `turret` (yaw) and `barrel` (pitch and recoil): plain team-coloured boxes without gear data.
//!
//! The truck: a team body and three wheels a side (radius 0.5).

use crate::gear::{
    CHANNEL_AUX, CHANNEL_LEFT, CHANNEL_RIGHT, GearVertex, KIND_SCROLL, KIND_SLIDE, KIND_SPIN,
};
use crate::glb::writer::{self, Image, Node, Prim, Scene};

/// The file names under `assets/testpack_gear/`.
pub const TANK_FILE: &str = "gear_tank.glb";
pub const TRUCK_FILE: &str = "gear_truck.glb";

/// Metres between two track shoes on the top run.
pub const SHOE_PITCH: f32 = 0.4;
/// Metres of the top run the band's texture repeats over once (`u` goes 0 to 1 in that distance).
pub const BAND_PERIOD_M: f32 = 0.8;
/// Wheel segments round the rim.
const SEGMENTS: usize = 16;

/// A tank and a truck: the scene, and the gear data per node.
pub struct GearModel {
    pub scene: Scene,
    pub gear: Vec<(usize, Vec<GearVertex>)>,
}

impl GearModel {
    /// The `.glb` bytes.
    pub fn glb(&self) -> Vec<u8> {
        writer::write_with_gear(&self.scene, &self.gear)
    }
}

/// Materials of the probe models, by index.
const TEAM: usize = 0;
const LIGHT: usize = 1;
const DARK: usize = 2;
const BAND: usize = 3;
const SHOE: usize = 4;

/// One primitive being built per material.
#[derive(Default, Clone)]
struct Acc {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    gear: Vec<GearVertex>,
}

/// The texture of the probe models: the top half has vertical stripes (the band's `u` runs across them,
/// two light and two dark bars to a repeat), the bottom half is flat (everything else maps there).
fn texture_image() -> Image {
    let mut rgba = Vec::new();
    for y in 0..64 {
        for x in 0..64 {
            let v = if y < 32 {
                if (x / 16) % 2 == 0 { 235 } else { 70 }
            } else {
                200
            };
            rgba.extend_from_slice(&[v, v, v, 255]);
        }
    }
    Image::Embedded {
        bytes: crate::texture::encode_png(64, 64, &rgba),
        mime: "image/png".into(),
    }
}

/// UV of everything that is not the band: a flat texel of the bottom half.
const FLAT_UV: [f32; 2] = [0.5, 0.75];

struct Builder {
    accs: [Acc; 5],
}

impl Builder {
    fn new() -> Builder {
        Builder {
            accs: Default::default(),
        }
    }

    /// A triangle (counter-clockwise from outside) with one normal.
    fn tri(&mut self, mat: usize, p: [[f32; 3]; 3], n: [f32; 3], uv: [[f32; 2]; 3], g: GearVertex) {
        let acc = &mut self.accs[mat];
        let base = acc.positions.len() as u32;
        for k in 0..3 {
            acc.positions.push(p[k]);
            acc.normals.push(n);
            acc.uvs.push(uv[k]);
            acc.gear.push(g);
        }
        acc.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    /// A quad (counter-clockwise from outside).
    fn quad(
        &mut self,
        mat: usize,
        p: [[f32; 3]; 4],
        n: [f32; 3],
        uv: [[f32; 2]; 4],
        g: GearVertex,
    ) {
        self.tri(mat, [p[0], p[1], p[2]], n, [uv[0], uv[1], uv[2]], g);
        self.tri(mat, [p[0], p[2], p[3]], n, [uv[0], uv[2], uv[3]], g);
    }

    /// A box `lo..hi` of one material, flat UVs, the same gear on every vertex.
    fn cuboid(&mut self, mat: usize, lo: [f32; 3], hi: [f32; 3], g: GearVertex) {
        for face in writer::box_faces(lo, hi, [mat; 6]) {
            let n = face.normals[0];
            let p = [
                face.positions[0],
                face.positions[1],
                face.positions[2],
                face.positions[3],
            ];
            self.quad(mat, p, n, [FLAT_UV; 4], g);
        }
    }

    /// A wheel in the plane `z`..`z + width` facing outwards (`out` = +1 for the right side, -1 for the
    /// left): wedges in two materials on the outer face, a dark inner face and a dark tyre. All its vertices
    /// spin about `(cx, cy)` with `rate = 1 / radius` on `channel`.
    fn wheel(
        &mut self,
        (cx, cy): (f32, f32),
        radius: f32,
        z: f32,
        width: f32,
        out: f32,
        channel: u8,
    ) {
        let g = [
            cx,
            cy,
            1.0 / radius,
            0.0,
            f32::from(KIND_SPIN),
            f32::from(channel),
        ];
        let (z_out, z_in) = if out > 0.0 {
            (z + width, z)
        } else {
            (z, z + width)
        };
        let ring = |i: usize| {
            let a = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
            (cx + radius * a.cos(), cy + radius * a.sin(), a)
        };
        for i in 0..SEGMENTS {
            let (x0, y0, _) = ring(i);
            let (x1, y1, _) = ring(i + 1);
            // The outer face: alternate light and dark wedges, two wedges each (four spokes of light).
            let mat = if (i / 2) % 2 == 0 { LIGHT } else { DARK };
            let (c, a, b) = ([cx, cy, z_out], [x0, y0, z_out], [x1, y1, z_out]);
            if out > 0.0 {
                self.tri(mat, [c, a, b], [0.0, 0.0, 1.0], [FLAT_UV; 3], g);
            } else {
                self.tri(mat, [c, b, a], [0.0, 0.0, -1.0], [FLAT_UV; 3], g);
            }
            // The inner face.
            let (c, a, b) = ([cx, cy, z_in], [x0, y0, z_in], [x1, y1, z_in]);
            if out > 0.0 {
                self.tri(DARK, [c, b, a], [0.0, 0.0, -1.0], [FLAT_UV; 3], g);
            } else {
                self.tri(DARK, [c, a, b], [0.0, 0.0, 1.0], [FLAT_UV; 3], g);
            }
            // The tyre: a quad from the inner to the outer face, the normal outwards in the plane.
            let (_, _, a0) = ring(i);
            let (_, _, a1) = ring(i + 1);
            let n0 = [a0.cos(), a0.sin(), 0.0];
            let n1 = [a1.cos(), a1.sin(), 0.0];
            let (lo, hi) = (z.min(z + width), z.max(z + width));
            let q = [[x0, y0, lo], [x1, y1, lo], [x1, y1, hi], [x0, y0, hi]];
            // Smooth along the rim: the two corner normals differ, so two triangles with their own.
            let acc = &mut self.accs[DARK];
            let base = acc.positions.len() as u32;
            for (k, p) in q.iter().enumerate() {
                acc.positions.push(*p);
                acc.normals.push(if k == 0 || k == 3 { n0 } else { n1 });
                acc.uvs.push(FLAT_UV);
                acc.gear.push(g);
            }
            acc.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    /// The primitives as nodes under `parent` (index of a node already in `nodes`), with gear data.
    fn into_nodes(
        self,
        nodes: &mut Vec<Node>,
        parent: usize,
        gear: &mut Vec<(usize, Vec<GearVertex>)>,
        names: [&str; 5],
        suffix: &str,
        gear_wanted: bool,
    ) {
        for (mat, acc) in self.accs.into_iter().enumerate() {
            if acc.positions.is_empty() {
                continue;
            }
            let at = nodes.len();
            nodes.push(Node {
                name: format!("{}{suffix}", names[mat]),
                prim: Some(Prim {
                    positions: acc.positions,
                    normals: acc.normals,
                    indices: acc.indices,
                    material: mat,
                    uvs: Some(acc.uvs),
                    ..Prim::default()
                }),
                ..Node::default()
            });
            nodes[parent].children.push(at);
            if gear_wanted {
                gear.push((at, acc.gear));
            }
        }
    }
}

fn materials() -> Vec<(String, [f32; 3])> {
    vec![
        ("team".into(), [1.0; 3]),
        ("wheel_light".into(), [1.0, 0.85, 0.35]),
        ("wheel_dark".into(), [0.12, 0.12, 0.13]),
        ("band".into(), [0.8, 0.8, 0.8]),
        ("shoe".into(), [0.25, 0.25, 0.27]),
    ]
}

const NAMES: [&str; 5] = ["team", "light", "dark", "band", "shoe"];

/// The scene with the textured materials 1..=4 sharing the one image.
fn scene_of(nodes: Vec<Node>) -> Scene {
    Scene {
        materials: materials(),
        nodes,
        roots: vec![0],
        version: "2.0".into(),
        images: vec![texture_image()],
        base_textures: (LIGHT..=SHOE).map(|m| (m, 0)).collect(),
        ..Scene::default()
    }
}

/// The tracked tank.
pub fn tank() -> GearModel {
    let mut hull = Builder::new();
    // The body: between the tracks, team colour, no gear.
    hull.cuboid(TEAM, [-2.3, 0.45, -0.9], [2.3, 1.15, 0.9], [0.0; 6]);
    for (side, z, channel) in [
        (-1.0_f32, -1.2_f32, CHANNEL_LEFT),
        (1.0, 1.2, CHANNEL_RIGHT),
    ] {
        // The wheels. They sit on the outer side of the track (the band is between the wheels' faces).
        let (z0, w) = if side > 0.0 {
            (z + 0.05, 0.3)
        } else {
            (z - 0.05 - 0.3, 0.3)
        };
        for i in 0..5 {
            hull.wheel((-1.6 + 0.8 * i as f32, 0.42), 0.35, z0, w, side, channel);
        }
        hull.wheel((2.45, 0.5), 0.42, z0, w, side, channel);
        hull.wheel((-2.45, 0.45), 0.38, z0, w, side, channel);
        // The band: a top run, its texture scrolling the way the top run moves (forward = +X).
        let ur = 1.0 / BAND_PERIOD_M;
        let (zl, zh) = (z - 0.25, z + 0.25);
        let g = [
            0.0,
            0.0,
            -ur,
            BAND_PERIOD_M,
            f32::from(KIND_SCROLL),
            f32::from(channel),
        ];
        let y = 0.78;
        let u = |x: f32| x * ur;
        hull.quad(
            BAND,
            [[-2.6, y, zl], [-2.6, y, zh], [2.6, y, zh], [2.6, y, zl]],
            [0.0, 1.0, 0.0],
            [
                [u(-2.6), 0.25],
                [u(-2.6), 0.25],
                [u(2.6), 0.25],
                [u(2.6), 0.25],
            ],
            g,
        );
        // The bottom run (it moves back).
        let gb = [
            0.0,
            0.0,
            ur,
            BAND_PERIOD_M,
            f32::from(KIND_SCROLL),
            f32::from(channel),
        ];
        hull.quad(
            BAND,
            [
                [-2.6, 0.04, zh],
                [-2.6, 0.04, zl],
                [2.6, 0.04, zl],
                [2.6, 0.04, zh],
            ],
            [0.0, -1.0, 0.0],
            [
                [u(-2.6), 0.25],
                [u(-2.6), 0.25],
                [u(2.6), 0.25],
                [u(2.6), 0.25],
            ],
            gb,
        );
        // The shoes of the top run.
        let gs = [
            1.0,
            0.0,
            0.0,
            SHOE_PITCH,
            f32::from(KIND_SLIDE),
            f32::from(channel),
        ];
        for i in 0..13 {
            let x = -2.4 + SHOE_PITCH * i as f32;
            hull.cuboid(SHOE, [x, 0.78, zl], [x + 0.3, 0.86, zh], gs);
        }
    }
    // The scoop roller across the front, on the aux channel.
    let roll = [
        2.85,
        0.6,
        1.0 / 0.25,
        0.0,
        f32::from(KIND_SPIN),
        f32::from(CHANNEL_AUX),
    ];
    for i in 0..SEGMENTS {
        let a0 = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
        let a1 = std::f32::consts::TAU * (i + 1) as f32 / SEGMENTS as f32;
        let mat = if i % 4 < 2 { LIGHT } else { DARK };
        let (p0, p1) = (
            (2.85 + 0.25 * a0.cos(), 0.6 + 0.25 * a0.sin()),
            (2.85 + 0.25 * a1.cos(), 0.6 + 0.25 * a1.sin()),
        );
        let nm = ((a0 + a1) * 0.5).cos();
        let nn = ((a0 + a1) * 0.5).sin();
        hull.quad(
            mat,
            [
                [p0.0, p0.1, -1.0],
                [p1.0, p1.1, -1.0],
                [p1.0, p1.1, 1.0],
                [p0.0, p0.1, 1.0],
            ],
            [nm, nn, 0.0],
            [FLAT_UV; 4],
            roll,
        );
    }

    let mut nodes = vec![
        Node {
            name: "gear_tank_LOD0".into(),
            ..Node::default()
        },
        Node {
            name: "hull_LOD0".into(),
            ..Node::default()
        },
    ];
    nodes[0].children.push(1);
    let mut gear = Vec::new();
    hull.into_nodes(&mut nodes, 1, &mut gear, NAMES, "_hull_LOD0", true);
    // Turret and barrel: plain boxes (team colour), a child of the hull and of the turret.
    let boxed = |lo: [f32; 3], hi: [f32; 3]| {
        let mut b = Builder::new();
        b.cuboid(TEAM, lo, hi, [0.0; 6]);
        let acc = b.accs[TEAM].clone();
        Prim {
            positions: acc.positions,
            normals: acc.normals,
            indices: acc.indices,
            material: TEAM,
            uvs: Some(acc.uvs),
            ..Prim::default()
        }
    };
    let turret = nodes.len();
    nodes.push(Node {
        name: "turret_LOD0".into(),
        translation: [-0.2, 1.15, 0.0],
        prim: Some(boxed([-1.0, 0.0, -0.8], [0.9, 0.6, 0.8])),
        ..Node::default()
    });
    nodes[1].children.push(turret);
    let barrel = nodes.len();
    nodes.push(Node {
        name: "barrel_LOD0".into(),
        translation: [0.8, 0.3, 0.0],
        prim: Some(boxed([0.0, -0.1, -0.1], [2.6, 0.1, 0.1])),
        ..Node::default()
    });
    nodes[turret].children.push(barrel);
    GearModel {
        scene: scene_of(nodes),
        gear,
    }
}

/// The wheeled truck: a team body, three wheels a side (the gear of a `CHANNEL_LEFT` / `CHANNEL_RIGHT` wheel).
pub fn truck() -> GearModel {
    let mut b = Builder::new();
    b.cuboid(TEAM, [-1.8, 0.5, -0.8], [1.8, 1.5, 0.8], [0.0; 6]);
    for (side, z, channel) in [
        (-1.0_f32, -0.8_f32, CHANNEL_LEFT),
        (1.0, 0.8, CHANNEL_RIGHT),
    ] {
        let (z0, w) = if side > 0.0 { (z, 0.3) } else { (z - 0.3, 0.3) };
        for x in [-1.2, 0.0, 1.2] {
            b.wheel((x, 0.5), 0.5, z0, w, side, channel);
        }
    }
    let mut nodes = vec![
        Node {
            name: "gear_truck_LOD0".into(),
            ..Node::default()
        },
        Node {
            name: "hull_LOD0".into(),
            ..Node::default()
        },
    ];
    nodes[0].children.push(1);
    let mut gear = Vec::new();
    b.into_nodes(&mut nodes, 1, &mut gear, NAMES, "_hull_LOD0", true);
    GearModel {
        scene: scene_of(nodes),
        gear,
    }
}

/// Both models as `(file name, bytes)`.
pub fn files() -> Vec<(&'static str, Vec<u8>)> {
    vec![(TANK_FILE, tank().glb()), (TRUCK_FILE, truck().glb())]
}
