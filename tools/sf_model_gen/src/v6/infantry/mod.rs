//! Set v6, category `infantry` (WP11.13a, `docs/rules/infantry_v6.md`): the painted rifleman of both factions in one
//! ready stance, three levels of detail, with a `muzzle` anchor at the barrel tip. No skeleton and no clips yet; the
//! joints of the stance are named in the data so the skinning package can reuse them.
//!
//! Everything is a [`loft`]: a closed skin over rings along a part, so a limb is one bent tube with mitred joints and
//! not a string of sausages. All shapes and colours are in `assets/design/infantry_v6.ron` ([`config`]).

pub mod config;

use crate::kit::{Lod, Mat, Material, Mesh, Model, Node, ONE, P, PLAIN, cos64, sin64};
use crate::paint::charts::{FlatLevel, rasterise};
use crate::paint::noise::ramp;
use crate::paint::{self, out};
use crate::v6::props::geo::tri;
use crate::v6::props::paint::{AoScenes, Baked, bake};
pub use config::{Config, Figure};
use config::{NODES, Part};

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
    if l < 1e-9 {
        [0.0; 3]
    } else {
        a.map(|c| c / l)
    }
}

fn between(a: P, b: P) -> V {
    [0, 1, 2].map(|k| f64::from(b[k] - a[k]))
}

/// The skin of a part at a level: the kept rings, each square to the path (halfway between its two neighbours at a
/// bend), joined by quads, closed by fans.
pub fn loft(c: &Config, part: &Part, lod: Lod) -> Mesh {
    let mut m = Mesh::new();
    let level = usize::from(lod.0);
    let n = [part.sides.0, part.sides.1, part.sides.2][level];
    if n == 0 {
        return m;
    }
    let grow = if part.boxy >= 1000 {
        1000
    } else {
        [c.grow.0, c.grow.1, c.grow.2][level]
    };
    let kept: Vec<_> = part.rings.iter().filter(|r| r.lod >= lod.0).collect();
    let centre: Vec<P> = kept
        .iter()
        .map(|r| {
            let j = c.joints[&r.j];
            [0, 1, 2].map(|k| j[k] + r.d[k])
        })
        .collect();
    let last = kept.len() - 1;
    let along: Vec<V> = (0..=last)
        .map(|i| {
            let before = unit(between(centre[i.saturating_sub(1)], centre[i]));
            let after = unit(between(centre[i], centre[(i + 1).min(last)]));
            unit([0, 1, 2].map(|k| before[k] + after[k]))
        })
        .collect();
    let up = unit(part.up.map(f64::from));
    // Four corners stand at the diagonals, so a box is square to its `up`.
    let turn = if n == 4 { 8 } else { 0 };
    let rings: Vec<Vec<P>> = (0..=last)
        .map(|i| {
            let d = along[i];
            let u = unit([0, 1, 2].map(|k| up[k] - d[k] * dot(up, d)));
            let w = cross(d, u);
            (0..n)
                .map(|k| {
                    let a = (k * 64 / n) as i32 + turn;
                    let (cs, sn) = (
                        f64::from(cos64(a)) / f64::from(ONE),
                        f64::from(sin64(a)) / f64::from(ONE),
                    );
                    // From the circle to the square round it.
                    let square = 1.0 / cs.abs().max(sn.abs());
                    let f = 1.0 + (square - 1.0) * f64::from(part.boxy) / 1000.0;
                    let g = f * f64::from(grow) / 1000.0;
                    let (ra, rb) = (
                        f64::from(kept[i].r.0) * cs * g,
                        f64::from(kept[i].r.1) * sn * g,
                    );
                    [0, 1, 2].map(|q| centre[i][q] + (ra * u[q] + rb * w[q]).round() as i32)
                })
                .collect()
        })
        .collect();
    let mat = |i: usize| -> Mat {
        let at = c.materials.iter().position(|(n, _)| *n == kept[i].mat);
        Mat(at.expect("checked") as u8)
    };
    let mut add = |a: P, b: P, d: P, mat: Mat, out: V| {
        tri(&mut m, a, b, d, mat, PLAIN, out.map(|x| x.round() as i64));
    };
    for i in 0..last {
        for k in 0..n as usize {
            let k1 = (k + 1) % n as usize;
            let (a, b, d, e) = (
                rings[i][k],
                rings[i][k1],
                rings[i + 1][k1],
                rings[i + 1][k],
            );
            // Outside is away from the path, measured at the middle of the quad.
            let out: V = [0, 1, 2].map(|q| {
                f64::from(a[q] + b[q] + d[q] + e[q]) * 2.0
                    - f64::from(centre[i][q] + centre[i + 1][q]) * 4.0
            });
            add(a, b, d, mat(i), out);
            add(a, d, e, mat(i), out);
        }
    }
    let caps = if level == 0 {
        part.caps
    } else {
        part.far_caps
    };
    for (i, closed, sign) in [(0, caps.0, -1000.0), (last, caps.1, 1000.0)] {
        if closed {
            let r = &rings[i];
            for k in 1..r.len() - 1 {
                add(r[0], r[k], r[k + 1], mat(i), along[i].map(|x| x * sign));
            }
        }
    }
    if part.smooth { m.lathed() } else { m }
}

/// The unpainted model of a figure.
pub fn model(c: &Config, f: &Figure) -> Model {
    let materials = c
        .materials
        .iter()
        .map(|(n, _)| Material {
            name: n.clone(),
            srgb: f.palette[n],
        })
        .collect();
    Model::new(&f.stem, materials, |lod| {
        NODES
            .iter()
            .map(|node| {
                let mut m = Mesh::new();
                for p in c.parts.iter().filter(|p| p.node == *node) {
                    if p.only.as_ref().is_none_or(|k| *k == f.kit) {
                        m.add(loft(c, p, lod));
                    }
                }
                Node::part(node, [0, 0, 0], m)
            })
            .chain([Node::empty("muzzle", c.muzzle)])
            .collect()
    })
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

/// Paint a figure into a GLB. Unlike a prop, every level casts its ambient occlusion against its own geometry: a coarse
/// limb lies partly inside the fine one and would come out black.
pub fn paint(c: &Config, model: &Model) -> Vec<u8> {
    let cfg = c.paint_cfg();
    let mut pc = paint::Config::shipped();
    pc.side = c.paint.side;
    pc.gutter = cfg.sides.gutter;
    pc.hidden_patch = cfg.sides.hidden_patch;
    pc.dilate_steps = cfg.sides.dilate_steps;
    pc.hidden_colour = cfg.sides.hidden_colour;
    pc.hide_inner_node = String::new();
    pc.hide_inner_z_mm = 0;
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
    let shade =
        |_: usize, _: usize, p: P| low.ground + (1000 - low.ground) * ramp(p[1], 0, low.to_mm) / 1000;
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
    out::glb_bytes_crease(
        &model.stem,
        &levels,
        &atlas,
        &png,
        cfg.crease_cos_permille as f32 / 1000.0,
    )
}

/// The files of this category: `(file name, GLB bytes)`, sorted by name.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let c = Config::shipped();
    all(&c)
        .iter()
        .map(|m| (format!("{}.glb", m.stem), paint(&c, m)))
        .collect()
}
