//! Set v6, category `infantry` (WP11.13a, `docs/rules/infantry_v6.md`): every painted soldier (WP11.13b-1
//! and b-2: a role is data), three levels of detail, with a `muzzle` anchor where his weapon ends, on a skeleton ([`rig`])
//! with the clips `idle`, `walk`, `fire` and `die` ([`clips`], WP11.13c). A file may hold two men and a gun ([`crew`]).
//!
//! Everything is a [`loft`]: a closed skin over rings along a part, so a limb is one bent tube with mitred joints and
//! not a string of sausages. All shapes and colours are in `assets/design/infantry_v6.ron` ([`config`]).

pub mod clips;
pub mod config;
mod marks;
pub mod rig;

use std::collections::BTreeMap;

use crate::kit::{Lod, Mat, Material, Mesh, Model, Node, ONE, P, PLAIN, cos64, sin64};
use crate::paint::charts::{FlatLevel, rasterise};
use crate::paint::noise::ramp;
use crate::paint::out::Influence;
use crate::paint::{self, out};
use crate::v6::props::geo::tri;
use crate::v6::props::paint::{AoScenes, Baked, bake};
use clips::Clips;
pub use config::Part;
pub use config::{Config, Figure};
use config::{NODES, NODES_2};

type V = [f64; 3];

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The unit vector, or zero for a zero vector.
fn unit(a: V) -> V {
    let l = dot(a, a).sqrt();
    if l < 1e-9 { [0.0; 3] } else { a.map(|c| c / l) }
}

fn between(a: P, b: P) -> V {
    [0, 1, 2].map(|k| f64::from(b[k] - a[k]))
}

/// The path of a part at a level: the kept rings, their centres and the direction of the path at each (halfway between
/// its two neighbours at a bend).
pub(crate) struct Path<'a> {
    kept: Vec<&'a config::Ring>,
    centre: Vec<P>,
    /// The unit direction into and out of each ring (the same at an end).
    legs: Vec<(V, V)>,
    along: Vec<V>,
    /// The unit direction the first half size of each ring is measured along: `up` made square to the path there.
    first: Vec<V>,
}

/// The least part of `up` that must be square to the path: a guard against a division by nearly nothing, not tuning
/// (with less, the ring has no direction to measure its first half size along).
const UP_SQUARE: f64 = 0.01;

/// The most the frame of a ring (its [`Path::first`]) may turn from one kept ring to the next, as a cosine (45
/// degrees), once the turn of the path itself is taken off. With more, `up` passes through the direction of the path
/// between the two rings and the skin crosses itself: the pack straps of the first files turned 160 degrees on the
/// shoulder. The largest turn in the shipped file is 22 degrees. A guard like [`UP_SQUARE`].
const FRAME_TURN_COS: f64 = 0.707;

/// The farthest a ring's centre may be from the origin, in mm, per axis (the limit of a joint, `config`).
pub(crate) const REACH_MM: i32 = 2000;

/// `v` carried along the bend from the direction `a` to the direction `b` (unit vectors, not opposite): the least
/// rotation that takes `a` to `b`.
fn carried(v: V, a: V, b: V) -> V {
    let w = cross(a, b);
    let wv = cross(w, v);
    let wwv = cross(w, wv);
    let k = 1.0 / (1.0 + dot(a, b));
    [0, 1, 2].map(|q| v[q] + wv[q] + wwv[q] * k)
}

/// The least cosine of half a bend: a path that turns back sharper than this (151 degrees) is refused, since a mitre
/// there would be four times as long as the tube is wide. A guard like [`UP_SQUARE`].
const HALF_BEND_COS: f64 = 0.25;

/// The path of `part` at `level`.
///
/// # Errors
/// Two kept rings on one centre, a path that folds back on itself, or `up` along the path: naming the field.
pub(crate) fn path<'a>(c: &Config, part: &'a Part, level: u8) -> Result<Path<'a>, String> {
    let kept: Vec<(usize, &config::Ring)> = part
        .rings
        .iter()
        .enumerate()
        .filter(|(_, r)| r.lod >= level)
        .collect();
    let mut centre: Vec<P> = Vec::new();
    for (at, r) in &kept {
        let j = c.joints[&r.j];
        // The offset alone first: a huge one must not overflow the sum.
        let far = |v: i32| !(-REACH_MM..=REACH_MM).contains(&v);
        if r.d.iter().any(|v| far(*v)) || (0..3).any(|k| far(j[k] + r.d[k])) {
            return Err(format!(
                "rings[{at}].d: {:?} puts the ring over 2 m from the origin",
                r.d
            ));
        }
        centre.push([0, 1, 2].map(|k| j[k] + r.d[k]));
    }
    let last = kept.len() - 1;
    for i in 1..=last {
        if centre[i] == centre[i - 1] {
            return Err(format!(
                "rings[{}].d: on the centre of rings[{}] at level {level}",
                kept[i].0,
                kept[i - 1].0
            ));
        }
    }
    let up = unit(part.up.map(f64::from));
    let mut legs = Vec::new();
    let mut along: Vec<V> = Vec::new();
    let mut first: Vec<V> = Vec::new();
    for i in 0..=last {
        let before = unit(between(centre[i.saturating_sub(1)], centre[i]));
        let after = unit(between(centre[i], centre[(i + 1).min(last)]));
        let (before, after) = if i == 0 {
            (after, after)
        } else if i == last {
            (before, before)
        } else {
            (before, after)
        };
        // An end ring is square to its one segment.
        let sum: V = if i == 0 || i == last {
            after
        } else {
            [0, 1, 2].map(|k| before[k] + after[k])
        };
        if (i != 0 && i != last) && dot(sum, sum).sqrt() < 2.0 * HALF_BEND_COS {
            return Err(format!(
                "rings[{}].d: the path folds back at level {level}",
                kept[i].0
            ));
        }
        let d = unit(sum);
        let up = kept[i].1.up.unwrap_or(up);
        let square: V = [0, 1, 2].map(|k| up[k] - d[k] * dot(up, d));
        if dot(square, square).sqrt() < UP_SQUARE {
            return Err(format!(
                "up: {:?} lies along the path at rings[{}], level {level}",
                part.up, kept[i].0
            ));
        }
        let u = unit(square);
        if i > 0 {
            let turn = dot(carried(first[i - 1], along[i - 1], d), u);
            if turn < FRAME_TURN_COS {
                return Err(format!(
                    "up: the ring frame turns {:.0} degrees between rings[{}] and rings[{}] at level {level}, at most 45",
                    turn.clamp(-1.0, 1.0).acos().to_degrees(),
                    kept[i - 1].0,
                    kept[i].0
                ));
            }
        }
        legs.push((before, after));
        along.push(d);
        first.push(u);
    }
    Ok(Path {
        kept: kept.into_iter().map(|(_, r)| r).collect(),
        centre,
        legs,
        along,
        first,
    })
}

/// The corners of the kept rings of a part at a level, ring by ring.
///
/// A ring of four corners is the rectangle of its two half sizes, the flats at that distance from the centre whatever
/// `boxy` says and without `grow`: its corners stand on the diagonals, so as a circle of four it would be drawn at 0.71
/// of the size the data claims. At a bend such a ring is also stretched along the bend, so the tube keeps its width
/// measured square to both of its segments (a mitre without it is thinner by the cosine of half the bend). Rings of
/// more corners are not stretched.
fn corners(c: &Config, part: &Part, path: &Path<'_>, n: u32, level: usize) -> Vec<Vec<P>> {
    let grow = if part.boxy >= 1000 || n == 4 {
        1000
    } else {
        [c.grow.0, c.grow.1, c.grow.2][level]
    };
    let boxy = if n == 4 { 1000 } else { part.boxy };
    // Four corners stand at the diagonals, so a box is square to its `up`.
    let turn = if n == 4 { 8 } else { 0 };
    let odd = |k: u32| level == 0 && k % 2 == 1;
    (0..path.kept.len())
        .map(|i| {
            let d = path.along[i];
            let u = path.first[i];
            let w = cross(d, u);
            // The mitre: along `bend` (in the ring's plane) the ring is longer by 1 / cos of half the bend.
            let (before, after) = path.legs[i];
            let bend = unit([0, 1, 2].map(|k| after[k] - before[k]));
            let stretch = if n == 4 {
                1.0 / dot(before, d).max(HALF_BEND_COS) - 1.0
            } else {
                0.0
            };
            (0..n)
                .map(|k| {
                    let a = (k * 64 / n) as i32 + turn;
                    let (cs, sn) = (
                        f64::from(cos64(a)) / f64::from(ONE),
                        f64::from(sin64(a)) / f64::from(ONE),
                    );
                    // From the circle to the square round it.
                    let square = 1.0 / cs.abs().max(sn.abs());
                    let f = 1.0 + (square - 1.0) * f64::from(boxy) / 1000.0;
                    let g = f * f64::from(grow) / 1000.0;
                    let g = if odd(k) {
                        g * f64::from(1000 - part.pleats) / 1000.0
                    } else {
                        g
                    };
                    let hem = if odd(k) && i == 0 {
                        f64::from(part.ragged_mm)
                    } else {
                        0.0
                    };
                    let (ra, rb) = (
                        f64::from(path.kept[i].r.0) * cs * g,
                        f64::from(path.kept[i].r.1) * sn * g,
                    );
                    let o: V = [0, 1, 2].map(|q| ra * u[q] + rb * w[q]);
                    let m = stretch * dot(o, bend);
                    [0, 1, 2].map(|q| {
                        path.centre[i][q] + (o[q] + m * bend[q] + hem * d[q]).round() as i32
                    })
                })
                .collect()
        })
        .collect()
}

/// The corners of the kept rings of a part at a level as [`loft`] joins them, ring by ring; empty when the level
/// leaves the part out.
pub fn ring_corners(c: &Config, part: &Part, lod: Lod) -> Vec<Vec<P>> {
    let level = usize::from(lod.0);
    let n = [part.sides.0, part.sides.1, part.sides.2][level];
    if n == 0 {
        return Vec::new();
    }
    let path = path(c, part, lod.0).expect("checked when the file loads");
    corners(c, part, &path, n, level)
}

/// The skin of a part at a level: the kept rings, each square to the path (halfway between its two neighbours at a
/// bend), joined by quads, closed by fans. A fan has the material of the end ring of the part in the file.
pub fn loft(c: &Config, part: &Part, lod: Lod) -> Mesh {
    let mut m = Mesh::new();
    let level = usize::from(lod.0);
    let n = [part.sides.0, part.sides.1, part.sides.2][level];
    if n == 0 {
        return m;
    }
    let path = path(c, part, lod.0).expect("checked when the file loads");
    let rings = corners(c, part, &path, n, level);
    let Path {
        kept,
        centre,
        along,
        ..
    } = path;
    let last = kept.len() - 1;
    let named = |name: &str| -> Mat {
        let at = c.materials.iter().position(|(n, _)| n == name);
        Mat(at.expect("checked") as u8)
    };
    let mat = |i: usize| named(&kept[i].mat);
    // An end cap has the material of the end ring of the part in the file, whichever level is drawn: where a level
    // drops the end ring, the cap of the first ring it keeps is still the end of the part (the shoulder of an arm is
    // cloth, also where the first ring kept is the team patch).
    let ends = [
        named(&part.rings[0].mat),
        named(&part.rings[part.rings.len() - 1].mat),
    ];
    let mut add = |a: P, b: P, d: P, mat: Mat, out: V| {
        tri(&mut m, a, b, d, mat, PLAIN, out.map(|x| x.round() as i64));
    };
    for i in 0..last {
        for k in 0..n as usize {
            let k1 = (k + 1) % n as usize;
            let (a, b, d, e) = (rings[i][k], rings[i][k1], rings[i + 1][k1], rings[i + 1][k]);
            // Outside is away from the path, measured at the middle of the quad.
            let out: V = [0, 1, 2].map(|q| {
                f64::from(a[q] + b[q] + d[q] + e[q]) * 2.0
                    - f64::from(centre[i][q] + centre[i + 1][q]) * 4.0
            });
            // The two triangles of a quad are wound as one: a quad that is not flat (a mitre stretched at a sharp
            // bend) may have one triangle that by itself looks the other way, and would be turned inside out.
            let (n1, n2) = (
                cross(between(a, b), between(a, d)),
                cross(between(a, d), between(a, e)),
            );
            let side = if dot([0, 1, 2].map(|q| n1[q] + n2[q]), out) < 0.0 {
                -1.0
            } else {
                1.0
            };
            add(a, b, d, mat(i), n1.map(|x| x * side));
            add(a, d, e, mat(i), n2.map(|x| x * side));
        }
    }
    let caps = match level {
        0 => part.caps,
        1 => (
            part.far_caps.0 || part.mid_caps.0,
            part.far_caps.1 || part.mid_caps.1,
        ),
        _ => part.far_caps,
    };
    for (i, closed, sign, end) in [
        (0, caps.0, -1000.0, ends[0]),
        (last, caps.1, 1000.0, ends[1]),
    ] {
        if closed {
            let r = &rings[i];
            for k in 1..r.len() - 1 {
                add(r[0], r[k], r[k + 1], end, along[i].map(|x| x * sign));
            }
        }
    }
    if part.smooth { m.lathed() } else { m }
}

/// The unpainted model of a figure: the nodes of its man, those of the second one, and one `muzzle`.
///
/// # Panics
/// For a figure whose role is none (refused when the file loads).
pub fn model(c: &Config, f: &Figure) -> Model {
    let men = c.crew(f).unwrap_or_else(|e| panic!("{e}"));
    let materials = c
        .materials
        .iter()
        .map(|(n, _)| Material {
            name: n.clone(),
            srgb: f.palette[n],
        })
        .collect();
    Model::new(&f.stem, materials, |lod| {
        men.iter()
            .zip([NODES, NODES_2])
            .flat_map(|(c, own)| {
                NODES.iter().zip(own).map(move |(node, own)| {
                    let mut m = Mesh::new();
                    for p in c.parts.iter().filter(|p| p.node == *node) {
                        m.add(loft(c, p, lod));
                    }
                    Node::part(own, [0, 0, 0], m)
                })
            })
            .chain(muzzle(&men).map(|at| Node::empty("muzzle", at)))
            .collect()
    })
}

/// Where the shot of a file leaves: of the first of its men who has a weapon.
fn muzzle(men: &[Config]) -> Option<P> {
    men.iter().find_map(Config::muzzle_at)
}

/// Every figure, sorted by stem.
pub fn all(c: &Config) -> Vec<Model> {
    let mut out: Vec<Model> = c.figures.iter().map(|f| model(c, f)).collect();
    out.sort_by(|a, b| a.stem.cmp(&b.stem));
    out
}

/// Carry the team mask (alpha) of the painted texels `steps` texels out into the empty ones. At the start zoom a figure
/// is read from a small mip of its image: with an opaque gutter the patches of a few texels would lose their colour.
pub fn spread_mask(rgba: &mut [u8], covered: &[bool], side: usize, steps: u32) {
    let mut reached = covered.to_vec();
    for _ in 0..steps {
        let before = reached.clone();
        for i in 0..reached.len() {
            if before[i] {
                continue;
            }
            let (x, y) = (i % side, i / side);
            let from = [
                (x > 0).then(|| i - 1),
                (x + 1 < side).then(|| i + 1),
                (y > 0).then(|| i.wrapping_sub(side)),
                (y + 1 < side).then(|| i + side),
            ];
            if let Some(j) = from.into_iter().flatten().find(|&j| before[j]) {
                rgba[i * 4 + 3] = rgba[j * 4 + 3];
                reached[i] = true;
            }
        }
    }
}

/// Per node of a level, the bones of the three corners of each triangle.
type HungNodes = BTreeMap<String, Vec<[Influence; 3]>>;

/// The bones of every corner of a figure: per level and node, per triangle of the node's mesh in the order [`model`]
/// lofts them. `men` are the resolved files of its men; the bones of the second come after those of the first.
///
/// # Errors
/// A corner no ring of its part has, naming the part.
fn influences(men: &[Config]) -> Result<Vec<HungNodes>, String> {
    Lod::ALL
        .iter()
        .map(|&lod| {
            let mut nodes = HungNodes::new();
            let mut first = 0u8;
            for (c, names) in men.iter().zip([NODES, NODES_2]) {
                for p in &c.parts {
                    let named = |e: String| format!("parts.{} at level {}: {e}", p.name, lod.0);
                    let of = rig::corners(c, p, lod).map_err(named)?;
                    let mut hung = rig::hang(&of, &loft(c, p, lod)).map_err(named)?;
                    for (joints, w) in hung.iter_mut().flatten() {
                        // A joint that pulls at nothing stays 0.
                        for (j, _) in joints.iter_mut().zip(*w).filter(|(_, w)| *w > 0.0) {
                            *j += first;
                        }
                    }
                    let at = NODES.iter().position(|n| *n == p.node);
                    let node = names[at.expect("checked when the file loads")];
                    nodes.entry(node.to_owned()).or_default().extend(hung);
                }
                first += rig::names(c).len() as u8;
            }
            Ok(nodes)
        })
        .collect()
}

/// Paint a figure into a GLB on its skeleton, with its clips. Unlike a prop, every level casts its ambient occlusion
/// against its own geometry: a coarse limb lies partly inside the fine one and would come out black.
pub fn paint(c: &Config, clips: &Clips, f: &Figure) -> Vec<u8> {
    write(c, f, Some(clips))
}

/// The same figure without a skeleton: the painted stance alone, which the rest pose of [`paint`] is compared with.
pub fn paint_static(c: &Config, f: &Figure) -> Vec<u8> {
    write(c, f, None)
}

fn write(c: &Config, f: &Figure, clips: Option<&Clips>) -> Vec<u8> {
    let model = model(c, f);
    let men = c.crew(f).expect("checked when the file loads");
    let mut cfg = c.paint_cfg();
    if let Some(under) = f.under {
        cfg.sides.hidden_colour = under;
    }
    let mut pc = paint::Config::shipped();
    pc.side = c.paint.side;
    pc.gutter = cfg.sides.gutter;
    pc.hidden_patch = cfg.sides.hidden_patch;
    pc.dilate_steps = cfg.sides.dilate_steps;
    pc.hidden_colour = cfg.sides.hidden_colour;
    pc.hide_inner_node = String::new();
    pc.hide_inner_z_mm = 0;
    let named = |n: &str| {
        let at = c.materials.iter().position(|(m, _)| m == n);
        at.expect("checked when the file loads") as u8
    };
    let texel = &c.paint.texel;
    pc.split = Some(paint::config::Split {
        texel: texel.body,
        of: texel.of.iter().map(|(m, n)| (named(m), *n)).collect(),
    });
    let toned: Vec<u8> = c.paint.toned.iter().map(|m| named(m)).collect();
    let levels: Vec<FlatLevel> = model.lods.iter().map(FlatLevel::new).collect();
    let ao = AoScenes {
        scenes: levels
            .iter()
            .map(|l| l.tris.iter().map(|t| t.v).collect())
            .collect(),
        group: levels
            .iter()
            .enumerate()
            .map(|(i, l)| vec![i; l.tris.len()])
            .collect(),
    };
    let low = c.paint.low;
    let of: Vec<Vec<(String, u8)>> = levels
        .iter()
        .map(|l| {
            let tris = l.tris.iter();
            tris.map(|t| (l.nodes[t.node].name.clone(), t.mat.0))
                .collect()
        })
        .collect();
    let drawn: Vec<marks::Marks<'_>> = men
        .iter()
        .map(|own| marks::Marks::new(own, cfg.seed))
        .collect();
    let shade = |lod: usize, tri: usize, p: P| {
        let low = low.ground + (1000 - low.ground) * ramp(p[1], 0, low.to_mm) / 1000;
        let (node, mat) = &of[lod][tri];
        // The second man's marks are where he stands.
        let (man, node) = match node.strip_suffix("_2") {
            Some(node) => (1, node),
            None => (0, node.as_str()),
        };
        low * drawn[man].gain(node, *mat, p) / 1000
    };
    let Baked {
        atlas,
        mut rgba,
        levels,
    } = bake(
        &model.materials,
        levels,
        &cfg,
        &pc,
        0,
        Some(&shade),
        Some(ao),
    );
    let covered: Vec<bool> = rasterise(&levels, &atlas)
        .iter()
        .map(Option::is_some)
        .collect();
    spread_mask(&mut rgba, &covered, pc.side as usize, c.paint.mask_steps);
    let png = out::png_bytes(pc.side, &rgba);
    let crease = cfg.crease_cos_permille as f32 / 1000.0;
    let Some(clips) = clips else {
        return out::glb_bytes_crease(&model.stem, &levels, &atlas, &png, crease);
    };
    let hung = influences(&men).unwrap_or_else(|e| panic!("{}: {e}", f.stem));
    let crew = crew(c, clips, f).unwrap_or_else(|e| panic!("{}: {e}", f.stem));
    let mut joints: Vec<out::SkinJoint> = Vec::new();
    for ((own, man), prefix) in men.iter().zip(&crew).zip(["j", "j2"]) {
        let first = joints.len();
        // The writer wants one root: the second man's hangs on the first one's.
        let root = (first > 0).then_some(0);
        // `j_`: the mesh nodes have a `head` too.
        joints.extend(
            rig::names(own)
                .iter()
                .enumerate()
                .map(|(i, name)| out::SkinJoint {
                    name: format!("{prefix}_{name}"),
                    parent: man.skeleton.parent[i].map(|p| first + p).or(root),
                    at: man.skeleton.at[i],
                }),
        );
    }
    let skin = out::Skin {
        joints,
        influence: &|lod, _, t| {
            let mut on = hung[lod][&levels[lod].nodes[t.node].name][t.local];
            if toned.contains(&t.mat.0) {
                for (joints, _) in &mut on {
                    joints[3] = out::TONED;
                }
            }
            on
        },
        clips: clips::baked(&crew, muzzle(&men).is_some())
            .unwrap_or_else(|e| panic!("{}: {e}", f.stem)),
    };
    out::glb_bytes_skinned(&model.stem, &levels, &atlas, &png, crease, &skin)
}

/// The men of a figure with what moves them.
///
/// # Errors
/// A role or a hold that is none.
pub fn crew(c: &Config, clips: &Clips, f: &Figure) -> Result<Vec<clips::Man>, String> {
    let mate = f.mate.iter().map(|m| {
        let (idle, walk, fire, die) = m.late;
        (&m.role, [idle, walk, fire, die])
    });
    c.crew(f)?
        .iter()
        .zip(std::iter::once((&f.role, [0; 4])).chain(mate))
        .map(|(own, (role, late))| {
            Ok(clips::Man {
                skeleton: rig::skeleton(own),
                tip: own.tip(),
                moves: clips.of(&c.roles[role].hold)?,
                late,
            })
        })
        .collect()
}

/// The files of this category: `(file name, GLB bytes)`, sorted by name.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let (c, clips) = (Config::shipped(), Clips::shipped());
    let mut out: Vec<(String, Vec<u8>)> = c
        .figures
        .iter()
        .map(|f| (format!("{}.glb", f.stem), paint(&c, &clips, f)))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}
