//! The painter of the bridge kit (WP11.19b): weathered boards, worn iron, tarred rope, packed mud, stone. The props'
//! painter knows a triangle by its material only; a bridge is made of boards, so here every texel also knows its own
//! board: the grain runs along the longer side of the face it lies on, the edge of the face is a dark seam (or rust, on
//! iron), the tone of the face is the tone of that board. The charts, the packing and the ambient occlusion are the
//! props' painter's ([`props::bake`] over a white model); the colour is multiplied in afterwards.
//!
//! The numbers one turns to change the look are the `paint.*` entries of `assets/design/bridge_v6.ron`. The cells and
//! depths of the small noise in [`colour`] stand there; the byte pins of the files hold both.

use std::collections::BTreeMap;

use crate::kit::{Material, Model, P};
use crate::paint::charts::{FlatLevel, normal, rasterise, unit_pm};
use crate::paint::noise::{eased, fbm, hash3, ramp};
use crate::paint::{self, out};

use super::super::props::Config;
use super::super::props::paint::{self as props, mix, mul};

type C3 = [i32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Wood,
    /// Wood half sunk in the mud: more dirt.
    Sunk,
    /// The sawn end of a beam: rings.
    End,
    Iron,
    Rope,
    Mud,
    Stone,
}

fn kind_of(material: &str) -> Kind {
    match material {
        "wood_end" => Kind::End,
        "sleeper" => Kind::Sunk,
        "iron" | "bolt" => Kind::Iron,
        "rope" => Kind::Rope,
        "soil" => Kind::Mud,
        "stone" | "stone_dark" => Kind::Stone,
        n if n.starts_with("wood") || n.starts_with("float") || n == "post" => Kind::Wood,
        n => panic!("bridge_v6.ron: no surface for the material `{n}`"),
    }
}

/// The numbers of the paint, read once.
pub struct Nums {
    side: u32,
    side_small: u32,
    ao: i32,
    /// `[along, across, depth]` of the fine grain, the clouds in a board, and the cracks.
    grain: C3,
    cloud: C3,
    crack: C3,
    crack_width: i32,
    crack_from: i32,
    seam_mm: i32,
    seam_depth: i32,
    dirt_cell: i32,
    dirt_from: i32,
    dirt_depth: i32,
    dirt_depth_sunk: i32,
    wet_y0: i32,
    wet_y1: i32,
    wet_depth: i32,
    ring_mm: i32,
    ring_depth: i32,
    rust_mm: i32,
    rust_edge: i32,
    rust_patch: i32,
    lay_mm: i32,
    lay_depth: i32,
    mud_cell: i32,
    mud_depth: i32,
    mud_fine: i32,
    dirt: C3,
    wet: C3,
    rust: C3,
    mud_dry: C3,
}

impl Nums {
    pub fn new(c: &Config) -> Self {
        let row = |k: &str| -> C3 {
            let r = &c.t(k)[0];
            [r[0], r[1], r[2]]
        };
        Self {
            side: c.d("paint.side") as u32,
            side_small: c.d("paint.side_small") as u32,
            ao: c.d("paint.ao"),
            grain: row("paint.grain"),
            cloud: row("paint.cloud"),
            crack: row("paint.crack"),
            crack_width: c.d("paint.crack_width"),
            crack_from: c.d("paint.crack_from"),
            seam_mm: c.d("paint.seam_mm"),
            seam_depth: c.d("paint.seam_depth"),
            dirt_cell: c.d("paint.dirt_cell"),
            dirt_from: c.d("paint.dirt_from"),
            dirt_depth: c.d("paint.dirt_depth"),
            dirt_depth_sunk: c.d("paint.dirt_depth_sunk"),
            wet_y0: c.d("paint.wet_y0"),
            wet_y1: c.d("paint.wet_y1"),
            wet_depth: c.d("paint.wet_depth"),
            ring_mm: c.d("paint.ring_mm"),
            ring_depth: c.d("paint.ring_depth"),
            rust_mm: c.d("paint.rust_mm"),
            rust_edge: c.d("paint.rust_edge"),
            rust_patch: c.d("paint.rust_patch"),
            lay_mm: c.d("paint.lay_mm"),
            lay_depth: c.d("paint.lay_depth"),
            mud_cell: c.d("paint.mud_cell"),
            mud_depth: c.d("paint.mud_depth"),
            mud_fine: c.d("paint.mud_fine"),
            dirt: row("paint.dirt"),
            wet: row("paint.wet"),
            rust: row("paint.rust"),
            mud_dry: row("paint.mud_dry"),
        }
    }
}

/// The face a triangle belongs to (it and the triangles that lie flat against it with the same material and tone).
struct Face {
    kind: Kind,
    base: C3,
    tone: i32,
    n: C3,
    /// Unit vectors along the board and across it, in the face.
    along: [f64; 3],
    across: [f64; 3],
    centre: P,
    /// The outline: the edges no other triangle of the face shares.
    edges: Vec<[P; 2]>,
    /// Shifts the noise, so two boards never show the same grain.
    shift: C3,
}

fn sub(a: P, b: P) -> [f64; 3] {
    [0, 1, 2].map(|k| f64::from(a[k] - b[k]))
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn faces(level: &FlatLevel, materials: &[Material]) -> Vec<Face> {
    let key = |a: P, b: P| if a <= b { (a, b) } else { (b, a) };
    let mut at: BTreeMap<(P, P), Vec<usize>> = BTreeMap::new();
    for (i, t) in level.tris.iter().enumerate() {
        for k in 0..3 {
            at.entry(key(t.v[k], t.v[(k + 1) % 3])).or_default().push(i);
        }
    }
    let normals: Vec<C3> = level.tris.iter().map(|t| unit_pm(normal(&t.v))).collect();
    let same = |i: usize, j: usize| {
        let (a, b) = (&level.tris[i], &level.tris[j]);
        let cos = (0..3).map(|k| normals[i][k] * normals[j][k]).sum::<i32>();
        a.mat == b.mat && a.tone == b.tone && cos > 960_000
    };
    level
        .tris
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let mut members = vec![i];
            for k in 0..3 {
                for &j in &at[&key(t.v[k], t.v[(k + 1) % 3])] {
                    if j != i && same(i, j) {
                        members.push(j);
                    }
                }
            }
            let mut edges = Vec::new();
            for &m in &members {
                let v = &level.tris[m].v;
                for k in 0..3 {
                    let (a, b) = (v[k], v[(k + 1) % 3]);
                    if !at[&key(a, b)].iter().any(|&j| j != m && same(m, j)) {
                        edges.push([a, b]);
                    }
                }
            }
            // The longest edge is the diagonal of the board, the second longest its side.
            let mut e: Vec<[f64; 3]> = (0..3).map(|k| sub(t.v[(k + 1) % 3], t.v[k])).collect();
            e.sort_by(|a, b| dot(*b, *b).total_cmp(&dot(*a, *a)));
            let len = dot(e[1], e[1]).sqrt().max(1.0);
            let mut along = e[1].map(|c| c / len);
            if along
                .iter()
                .find(|c| c.abs() > 1e-6)
                .is_some_and(|c| *c < 0.0)
            {
                along = along.map(|c| -c);
            }
            let n = normals[i].map(|c| f64::from(c) / 1000.0);
            let across = [
                n[1] * along[2] - n[2] * along[1],
                n[2] * along[0] - n[0] * along[2],
                n[0] * along[1] - n[1] * along[0],
            ];
            let pts: Vec<P> = members.iter().flat_map(|&m| level.tris[m].v).collect();
            let centre =
                [0, 1, 2].map(|k| pts.iter().map(|p| p[k]).sum::<i32>() / pts.len() as i32);
            let m = &materials[usize::from(t.mat.0)];
            let h = hash3(i32::from(t.tone), i32::from(t.mat.0), 0, 19);
            Face {
                kind: kind_of(&m.name),
                base: m.srgb.map(i32::from),
                tone: i32::from(t.tone),
                n: normals[i],
                along,
                across,
                centre,
                edges,
                shift: [h & 0xfff, (h >> 12) & 0xfff, h >> 24].map(|v| v as i32),
            }
        })
        .collect()
}

fn edge_mm(p: P, edges: &[[P; 2]]) -> i32 {
    edges
        .iter()
        .map(|[a, b]| {
            let (d, w) = (sub(*b, *a), sub(p, *a));
            let t = (dot(w, d) / dot(d, d).max(1.0)).clamp(0.0, 1.0);
            let r = [0, 1, 2].map(|k| w[k] - t * d[k]);
            dot(r, r).sqrt() as i32
        })
        .min()
        .unwrap_or(10_000)
}

/// `1000 +- depth` for a noise value.
fn sway(noise: i32, depth: i32) -> i32 {
    1000 + (noise - 512) * depth / 512
}

fn colour(s: &Nums, f: &Face, p: P) -> C3 {
    let pf = p.map(f64::from);
    let q = [
        dot(pf, f.along) as i32 + f.shift[0],
        dot(pf, f.across) as i32 + f.shift[1],
        f.shift[2] * 37,
    ];
    let cube = |c: i32| [c, c, c];
    let cells = |c: C3| [c[0], c[1], 4000];
    let edge = edge_mm(p, &f.edges);
    let wobble = fbm(p, cube(70), 2, 61) - 512;
    let base = mul(f.base, f.tone);
    // Damp from the water up: dark and a little green, its upper limit uneven.
    let damp = |c: C3| -> C3 {
        let w = 1000 - eased(p[1] + wobble / 8, s.wet_y0, s.wet_y1);
        mix(c, s.wet, w * s.wet_depth / 1000)
    };
    // Mud the boots and wheels brought, on what looks up.
    let dirt = |c: C3, depth: i32| -> C3 {
        let up = ramp(f.n[1], 300, 800);
        let d = eased(
            fbm(p, cube(s.dirt_cell), 3, 62),
            s.dirt_from,
            s.dirt_from + 260,
        );
        mix(c, s.dirt, up * d / 1000 * depth / 1000)
    };
    match f.kind {
        Kind::Wood | Kind::Sunk => {
            let mut c = mul(base, sway(fbm(q, cells(s.grain), 2, 51), s.grain[2]));
            c = mul(c, sway(fbm(q, cells(s.cloud), 2, 52), s.cloud[2]));
            // Few, short, hair-thin cracks along the grain.
            let k = fbm(q, cells(s.crack), 1, 53);
            let line = 1000 - ramp((k - 512).abs(), 0, s.crack_width);
            let here = eased(
                fbm(q, [500, 90, 4000], 2, 54),
                s.crack_from,
                s.crack_from + 120,
            );
            c = mul(c, 1000 - line * here / 1000 * s.crack[2] / 1000);
            let seam = 1000 - ramp(edge + wobble / 100, 1, s.seam_mm);
            c = mul(c, 1000 - seam * s.seam_depth / 1000);
            let depth = if f.kind == Kind::Sunk {
                s.dirt_depth_sunk
            } else {
                s.dirt_depth
            };
            damp(dirt(c, depth))
        }
        Kind::End => {
            let r = sub(p, f.centre);
            let r = dot(r, r).sqrt() as i32 + wobble / 40;
            let ring = (r.rem_euclid(s.ring_mm) * 2 - s.ring_mm).abs() * 1000 / s.ring_mm;
            let seam = 1000 - ramp(edge, 0, s.seam_mm * 2);
            let c = mul(base, 1000 - ring * s.ring_depth / 1000);
            damp(mul(c, 1000 - seam * s.seam_depth / 1000))
        }
        Kind::Iron => {
            let c = mul(base, sway(fbm(p, cube(60), 3, 55), 240));
            let rim = 1000 - ramp(edge + wobble / 25, 0, s.rust_mm);
            let patch = eased(fbm(p, cube(110), 3, 56), 540, 760);
            let c = mix(c, s.rust, rim * s.rust_edge / 1000);
            damp(mix(c, s.rust, patch * s.rust_patch / 1000))
        }
        Kind::Rope => {
            // The lay of the strands: a slanting stripe.
            let d = (q[0] + 2 * q[1]).rem_euclid(s.lay_mm);
            let stripe = (d * 2 - s.lay_mm).abs() * 1000 / s.lay_mm;
            damp(mul(base, 1000 - stripe * s.lay_depth / 1000))
        }
        Kind::Mud => {
            let a = fbm(p, cube(s.mud_cell), 3, 57);
            let c = mix(base, s.mud_dry, eased(a, 480, 760) * s.mud_depth / 1000);
            mul(c, sway(fbm(p, cube(36), 2, 58), s.mud_fine))
        }
        Kind::Stone => {
            let c = mul(base, sway(fbm(p, cube(160), 3, 59), 260));
            // The foot of a stone is as muddy as what it lies in.
            let foot = 1000 - ramp(p[1] + wobble / 12, 10, 90);
            mix(c, s.dirt, foot * 800 / 1000)
        }
    }
}

/// Paint `model` into a GLB with one base-colour image shared by its levels.
pub fn glb(model: &Model, c: &Config) -> Vec<u8> {
    let s = Nums::new(c);
    let mut cfg = props::PaintCfg::shipped();
    // A white model without a surface of its own: what comes back is the ambient occlusion.
    cfg.kinds = model
        .materials
        .iter()
        .map(|m| (m.name.clone(), "plain".to_owned()))
        .collect();
    cfg.surfaces.plain.depth = 0;
    cfg.ao.strength = s.ao;
    let steps = std::mem::take(&mut cfg.sides.dilate_steps);
    let white: Vec<Material> = model
        .materials
        .iter()
        .map(|m| Material {
            name: m.name.clone(),
            srgb: [255; 3],
        })
        .collect();
    let small = ["corner", "cheek", "side_end"]
        .iter()
        .any(|s| model.stem.contains(s));
    let px = if small { s.side_small } else { s.side };
    let mut pc = paint::Config::shipped();
    pc.side = px;
    pc.gutter = cfg.sides.gutter;
    pc.hidden_patch = cfg.sides.hidden_patch;
    pc.dilate_steps = 0;
    pc.hidden_colour = cfg.sides.hidden_colour;
    pc.hide_inner_node = String::new();
    pc.hide_inner_z_mm = 0;
    let levels: Vec<FlatLevel> = model.lods.iter().map(FlatLevel::new).collect();
    let props::Baked {
        atlas,
        mut rgba,
        levels,
    } = props::bake(&white, levels, &cfg, &pc, 0, None, None);
    let look: Vec<Vec<Face>> = levels.iter().map(|l| faces(l, &model.materials)).collect();
    let texels = rasterise(&levels, &atlas);
    let side = px as usize;
    let mut rows: Vec<_> = rgba.chunks_mut(side * 4).zip(texels.chunks(side)).collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let share = rows.len().div_ceil(threads).max(1);
    std::thread::scope(|sc| {
        for part in rows.chunks_mut(share) {
            let (s, look) = (&s, &look);
            sc.spawn(move || {
                for (px, row) in part {
                    for (x, t) in row.iter().enumerate() {
                        let Some(t) = t else { continue };
                        let c = colour(s, &look[usize::from(t.lod)][t.tri as usize], t.pos);
                        for k in 0..3 {
                            let open = i32::from(px[x * 4 + k]);
                            px[x * 4 + k] = (c[k] * open / 255).clamp(0, 255) as u8;
                        }
                    }
                }
            });
        }
    });
    let covered: Vec<bool> = texels.iter().map(Option::is_some).collect();
    dilate(
        &mut rgba,
        covered,
        side,
        steps,
        cfg.sides.hidden_patch as usize,
    );
    let png = out::png_bytes(px, &rgba);
    out::glb_bytes_crease(
        &model.stem,
        &levels,
        &atlas,
        &png,
        cfg.crease_cos_permille as f32 / 1000.0,
    )
}

/// Spread the painted texels `steps` outward and fill the rest with their mean, so no filter reads an unpainted one.
/// The hidden patch in the last corner stays.
fn dilate(rgba: &mut [u8], mut done: Vec<bool>, side: usize, steps: u32, patch: usize) {
    let n = done.iter().filter(|d| **d).count().max(1);
    let mean: [u8; 3] = [0, 1, 2].map(|k| {
        let sum: usize = (0..done.len())
            .filter(|&i| done[i])
            .map(|i| usize::from(rgba[i * 4 + k]))
            .sum();
        (sum / n) as u8
    });
    for _ in 0..steps {
        let (from, was) = (rgba.to_vec(), done.clone());
        for i in (0..was.len()).filter(|&i| !was[i]) {
            let (x, y) = (i % side, i / side);
            let near: Vec<usize> = (y.saturating_sub(1)..=(y + 1).min(side - 1))
                .flat_map(|b| {
                    (x.saturating_sub(1)..=(x + 1).min(side - 1)).map(move |a| b * side + a)
                })
                .filter(|&j| was[j])
                .collect();
            if near.is_empty() {
                continue;
            }
            for k in 0..3 {
                let sum: usize = near.iter().map(|&j| usize::from(from[j * 4 + k])).sum();
                rgba[i * 4 + k] = (sum / near.len()) as u8;
            }
            done[i] = true;
        }
    }
    for i in (0..done.len()).filter(|&i| !done[i]) {
        if i % side < side - patch || i / side < side - patch {
            rgba[i * 4..i * 4 + 3].copy_from_slice(&mean);
        }
    }
}
