//! Set v6, category `outcrop` (WP11.20d-1): the models of a rock mass that rises out of the grass, built by our own
//! generator (`docs/rules/ground_dress.md`). `ledge_a` and `ledge_b` are long steps of layered stone (the outer, lower one
//! and the inner, higher one), `corner` a rounded nose for the ends and outer corners, `cap` the broad flat middle, `knoll`
//! the high spot on it and `scree` the low stones round the foot. Every piece stands on the ground by itself (y = 0), closed on all sides, with
//! broken ends: pieces join by standing in one another, not edge to edge.
//!
//! How pieces join, for whoever places them (`assets/config/outcrop_kit.ron` has the distances; `Placer` in
//! `crates/sf_render/tests/gpu/outcrop_kit_pictures.rs` follows a part of it, `docs/rules/ground_dress.md` says which):
//! - turn in steps of a sixteenth, the outer side toward the nearest border, a step or two off the line of the border;
//! - along a border `ledge_a` and `ledge_b` by turns, origins 4 to 5.5 m apart, so each stands 1 to 3 m in the next and no
//!   joint shows; a `corner` at every outer corner and where a run ends;
//! - every piece but the scree keeps inside the rock (`south_mm`) and clear of its north border ([`clear_north`]);
//! - the middle first: as many a `cap` as it takes to leave no bare tile, each over the edge of the next, turned any way; a
//!   gap between pieces shows as a pit, so ledges and corners fill what a cap leaves;
//! - a `knoll` on the caps where the rock is at least 6 m wide to every side, 11 m or more from the next and in no row; at
//!   2 x 2 cells two ledges or corners in one another are the whole rock;
//! - never the same piece at the same turn within 8 m;
//! - `scree` along the foot, its large stones (-z) against the rock, over the border and onto the grass.
//!
//! Frame (millimetres): +y is up, y = 0 the ground, +z the outward side of a ledge, a corner and the scree, x along it.
//!
//! How a rock is made: one to three *tiers*, each a closed mass with a gently uneven cap, stand in one another. The side of
//! a tier goes round in stretches of a few corners, each with a shelf and a line of its own, that break off against the
//! next; its rim is chipped and bitten. Loose *blocks* of very different sizes, tilted or fallen, lie against the outer
//! side. Sizes, places and colours are in `assets/design/outcrop_v6.ron`. Whole numbers, and `f64` with `+ - * /` and
//! `sqrt` only, so the bytes are the same on every platform.

use serde::Deserialize;

use crate::kit::{Lod, Mat, Material, Mesh, Model, Node, P, Tone, Tri};

use super::props::geo::{hm, jit, tri};
use super::props::{Config, compact};

pub mod paint;

/// The shipped numbers.
pub const OUTCROP_RON: &str = include_str!("../../../../../assets/design/outcrop_v6.ron");

/// The stems of every model, sorted.
pub const STEMS: [&str; 7] = [
    "neutral_outcrop_cap",
    "neutral_outcrop_cap_b",
    "neutral_outcrop_corner",
    "neutral_outcrop_knoll",
    "neutral_outcrop_ledge_a",
    "neutral_outcrop_ledge_b",
    "neutral_outcrop_scree",
];

/// The shipped numbers, parsed.
///
/// # Panics
/// When the file does not parse (a test pins it).
pub fn config() -> Config {
    Config::parse(OUTCROP_RON).unwrap_or_else(|e| panic!("assets/design/outcrop_v6.ron: {e}"))
}

type V2 = [f64; 2];

fn unit(v: V2) -> V2 {
    let l = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if l > 0.0 {
        [v[0] / l, v[1] / l]
    } else {
        [0.0; 2]
    }
}

fn quad(m: &mut Mesh, q: [P; 4], mat: Mat, tone: Tone, out: V2, up: i64) {
    let o = [(out[0] * 1000.0) as i64, up, (out[1] * 1000.0) as i64];
    tri(m, q[0], q[1], q[2], mat, tone, o);
    tri(m, q[0], q[2], q[3], mat, tone, o);
}

/// The point at `turn` (1024 to a round) of a square with well rounded corners, half side 1, walked from +x to +z.
fn round_square(turn: i32) -> V2 {
    let step = |f: fn(i32) -> i32| {
        let (a, b) = (f(turn.div_euclid(16)), f(turn.div_euclid(16) + 1));
        let part = f64::from(turn.rem_euclid(16)) / 16.0;
        (f64::from(a) + f64::from(b - a) * part) / f64::from(crate::kit::ONE)
    };
    let (x, z) = (step(crate::kit::cos64), step(crate::kit::sin64));
    let far = (x * x * x * x + z * z * z * z).sqrt().sqrt();
    [x / far, z / far]
}

/// A tier: one closed mass with a gently uneven cap, table `<name>.tiers`: `[x, z, half x, half z, foot, top, slope x,
/// slope z, corners, widest shelf, last level]`.
struct Tier<'a> {
    c: &'a Config,
    row: &'a [i32],
    seed: u32,
}

/// How the side goes at one corner of the rim: it runs on over a few corners and then breaks off.
struct Side {
    /// The height of the shelf, share per mille of the side, and its width (mm).
    shelf: i32,
    wide: i32,
    /// How far this stretch stands out of the line (mm).
    out: i32,
}

impl Tier<'_> {
    /// A small tier is broken less deep, or it would be a star.
    fn share(&self) -> i32 {
        (self.row[3] * 1000 / 2400).clamp(450, 1000)
    }

    /// The side of stretch `k`.
    fn side(&self, k: u32) -> Side {
        let (c, wide) = (self.c, self.row[9]);
        let h = hm(self.seed, 300 + k);
        Side {
            shelf: 420 + jit(self.seed, 320 + k, 230),
            // Most stretches are nearly sheer, some have a broad shelf.
            wide: wide * h / 1000 * h / 1000,
            out: jit(self.seed, 340 + k, c.d("tier.out")) * self.share() / 1000,
        }
    }

    /// The columns of points round the tier, each from the foot to the edge of the cap. A column lies on one ray from
    /// the middle and the rays follow each other, so nothing can fold over.
    fn columns(&self, lod: Lod) -> Vec<Vec<P>> {
        let (c, r, seed) = (self.c, self.row, self.seed);
        let n = match lod.0 {
            0 => r[8],
            1 => (r[8] / 2).max(5),
            _ => (r[8] / 3).max(4),
        };
        // `(ray, corner, stretch)`.
        let mut rays = Vec::new();
        let (mut stretch, mut left) = (0, 2);
        for k in 0..n {
            let ray = (k * 1024 + jit(seed, k as u32, 1024 / 5)) / n;
            rays.push((ray, k as u32, stretch));
            left -= 1;
            if lod.0 == 0 && left == 0 && k < n - 1 {
                // The stretch ends in a break: the next begins at the same corner.
                stretch += 1;
                left = 1 + (hm(seed, 360 + stretch) * 4 / 1000).min(3);
                rays.push((ray + c.d("tier.break"), k as u32, stretch));
            }
        }
        rays.into_iter()
            .map(|(ray, k, stretch)| self.column(ray, k, stretch, lod))
            .collect()
    }

    fn column(&self, ray: i32, k: u32, stretch: u32, lod: Lod) -> Vec<P> {
        let (c, r, seed) = (self.c, self.row, self.seed);
        let on = round_square(ray);
        let at = |out: i32, y: i32| -> P {
            let part = |k: usize| f64::from(r[k]) + on[k] * f64::from((r[k + 2] + out).max(60));
            let (x, z) = (part(0), part(1));
            let lean =
                (x - f64::from(r[0])) * f64::from(r[6]) + (z - f64::from(r[1])) * f64::from(r[7]);
            let share = f64::from(y - r[4]) / f64::from(r[5] - r[4]);
            let y = f64::from(y) + lean / 1000.0 * share.clamp(0.0, 1.0);
            [x.round() as i32, y.round() as i32, z.round() as i32]
        };
        let top = r[5];
        if lod.0 > 0 {
            return vec![at(c.d("tier.far_out"), r[4]), at(-c.d("tier.far_in"), top)];
        }
        let s = self.side(stretch);
        // Here and there a bite is out of the rim.
        let bite = if hm(seed, 380 + k) < c.d("tier.bite_share") {
            c.d("tier.bite") * self.share() / 1000 * (400 + hm(seed, 400 + k) * 6 / 10) / 1000
        } else {
            0
        };
        let line = s.out + jit(seed, 420 + k, c.d("tier.wild")) - bite;
        let high = top - r[4];
        let chip = c.d("tier.chip") * (150 + hm(seed, 440 + k)) / 1000;
        let rim = top - chip.min(high / 2) - bite / 4;
        let cap = line - c.d("tier.worn") * (350 + hm(seed, 460 + k)) / 1000;
        let cap = at(cap, top + jit(seed, 480 + k, c.d("tier.uneven")));
        if r[9] == 0 {
            return vec![at(line + 60, r[4]), at(line, rim), cap];
        }
        let y = r[4] + (rim - r[4]) * s.shelf / 1000 + jit(seed, 500 + k, 45);
        vec![
            at(line + s.wide + 70 + jit(seed, 520 + k, 50), r[4]),
            at(line + s.wide + 20, y - 25),
            at(line + 25, y + 15),
            at(line, rim),
            cap,
        ]
    }

    fn build(&self, lod: Lod) -> Mesh {
        let (c, r) = (self.c, self.row);
        let rock = c.mat("rock");
        let cols = self.columns(lod);
        let mut m = Mesh::new();
        for (k, p) in cols.iter().enumerate() {
            let q = &cols[(k + 1) % cols.len()];
            let mid = [0, 2].map(|i| f64::from(p[0][i] + q[0][i]) / 2.0);
            let out = unit([mid[0] - f64::from(r[0]), mid[1] - f64::from(r[1])]);
            for i in 0..p.len() - 1 {
                let h = k as u32 * 8 + i as u32;
                let tone = (1000 + jit(self.seed, h, c.d("side.tone"))) as Tone;
                // The cut goes the one way or the other, so the faces do not all break alike.
                let q4 = [p[i], q[i], q[i + 1], p[i + 1]];
                let q4 = if h % 3 == 1 {
                    [q4[1], q4[2], q4[3], q4[0]]
                } else {
                    q4
                };
                quad(&mut m, q4, rock, tone, out, 300);
            }
            let (a, b) = (p[p.len() - 1], q[q.len() - 1]);
            let mid = [r[0], r[5] + c.d("tier.uneven"), r[1]];
            tri(&mut m, mid, a, b, rock, 1000, [0, 1, 0]);
        }
        m
    }
}

/// The tiers of a piece.
fn tiers(c: &Config, name: &str, lod: Lod) -> Mesh {
    let seed = c.d(&format!("{name}.seed")) as u32;
    let mut m = Mesh::new();
    for (i, row) in c.t(&format!("{name}.tiers")).iter().enumerate() {
        if row[10] >= i32::from(lod.0) {
            let seed = seed + 1000 * i as u32;
            m.add(Tier { c, row, seed }.build(lod));
        }
    }
    m
}

/// A block broken from the rim, table `<name>.blocks`: `[x, z, half x, half z, foot, top, corners, slope x, slope z, last
/// level]`. An uneven polygon with a tilted top, its upper corners knocked off to different depths.
fn block(c: &Config, r: &[i32], seed: u32, lod: Lod) -> Mesh {
    let rock = c.mat("rock");
    let n = [r[6], r[6].min(5), 4][usize::from(lod.0)];
    let high = r[5] - r[4];
    let corner = |k: i32, share: i32, y: i32| -> P {
        let turn = (k * 1024 + jit(seed, k as u32, 1024 * 3 / 10)) / n;
        let on = round_square(turn + jit(seed, 77, 512));
        let share = share * (1000 + jit(seed, k as u32 + 20, 190)) / 1000;
        let [x, z] = [0, 1].map(|i| (on[i] * f64::from(r[i + 2] * share) / 1000.0) as i32);
        let part = (y - r[4]) * 1000 / high;
        // The top hangs over the way it slopes.
        let y = y - (x * r[7] + z * r[8]) / 1000 * part / 1000;
        let over = [r[7], r[8]].map(|s| s * high / 1000 * part / 1000 / 2);
        [r[0] + x + over[0], y, r[1] + z + over[1]]
    };
    let ring = |i: usize| -> Vec<P> {
        let one = |k: i32| {
            let h = hm(seed, k as u32 + 60);
            match (i, lod.0) {
                (0, _) => corner(k, 1000, r[4]),
                (1, 0) => corner(k, 1010 - h / 12, r[5] - high * (120 + h * 4 / 10) / 1000),
                _ => corner(k, 880 - h / 4, r[5]),
            }
        };
        (0..n).map(one).collect()
    };
    let rings: Vec<Vec<P>> = if lod.0 == 0 {
        vec![ring(0), ring(1), ring(2)]
    } else {
        vec![ring(0), ring(2)]
    };
    let mut m = Mesh::new();
    let tone = |k: u32| (1000 + jit(seed, 30 + k, c.d("side.tone"))) as Tone;
    for (i, w) in rings.windows(2).enumerate() {
        for k in 0..n as usize {
            let k1 = (k + 1) % n as usize;
            let q = [w[0][k], w[0][k1], w[1][k1], w[1][k]];
            let out = [0, 2].map(|a| f64::from(q[0][a] + q[1][a] - 2 * r[a / 2]));
            quad(&mut m, q, rock, tone((i * 8 + k) as u32), unit(out), 200);
        }
    }
    let top = &rings[rings.len() - 1];
    for i in 1..top.len() - 1 {
        tri(
            &mut m,
            top[0],
            top[i],
            top[i + 1],
            rock,
            tone(90),
            [0, 1, 0],
        );
    }
    m
}

fn blocks(c: &Config, name: &str, lod: Lod) -> Mesh {
    let seed = c.d(&format!("{name}.seed")) as u32;
    let mut m = Mesh::new();
    for (i, r) in c.t(&format!("{name}.blocks")).iter().enumerate() {
        if r[9] >= i32::from(lod.0) {
            m.add(block(c, r, seed + 77 * i as u32 + 9, lod));
        }
    }
    m
}

/// A low stone of the scree: an uneven flat-topped polygon of `n` corners, `half` wide, from `y0` to
/// `y1`, with a chipped rim when `rim`.
#[allow(clippy::too_many_arguments)]
fn slab_stone(
    mid: [i32; 2],
    half: [i32; 2],
    y: [i32; 2],
    n: u32,
    rim: bool,
    seed: u32,
    mat: Mat,
    tone: i32,
) -> Mesh {
    let corner = |k: u32, share: i32, y: i32, tilt: i32| -> P {
        let turn = (k * 64 / n) as i32 + jit(seed, k, 64 / n as i32 / 3) + jit(seed, 77, 8);
        let r = share + jit(seed, k + 20, 200);
        let x = crate::kit::cos64(turn) as i64 * i64::from(half[0]) * i64::from(r) / 1000;
        let z = crate::kit::sin64(turn) as i64 * i64::from(half[1]) * i64::from(r) / 1000;
        let one = i64::from(crate::kit::ONE);
        let (x, z) = ((x / one) as i32, (z / one) as i32);
        let slope = (x * jit(seed, 50, tilt) + z * jit(seed, 51, tilt)) / 1000;
        [mid[0] + x, y + slope, mid[1] + z]
    };
    let h = y[1] - y[0];
    let mut rings = vec![(1000, y[0], 0)];
    if rim {
        rings.push((960, y[1] - h * 35 / 100, 130));
        rings.push((760, y[1], 160));
    } else {
        rings.push((820, y[1], 160));
    }
    let mut m = Mesh::new();
    let ring = |r: usize| -> Vec<P> {
        (0..n)
            .map(|k| corner(k, rings[r].0, rings[r].1, rings[r].2))
            .collect()
    };
    for r in 0..rings.len() - 1 {
        let (a, b) = (ring(r), ring(r + 1));
        for k in 0..n as usize {
            let k1 = (k + 1) % n as usize;
            let out = [
                f64::from(a[k][0] + a[k1][0] - 2 * mid[0]),
                f64::from(a[k][2] + a[k1][2] - 2 * mid[1]),
            ];
            let t = (tone + jit(seed, 30 + k as u32, 70)).clamp(1, 1400) as Tone;
            quad(&mut m, [a[k], a[k1], b[k1], b[k]], mat, t, unit(out), 200);
        }
    }
    let top = ring(rings.len() - 1);
    for i in 1..top.len() - 1 {
        tri(
            &mut m,
            top[0],
            top[i],
            top[i + 1],
            mat,
            tone as Tone,
            [0, 1, 0],
        );
    }
    m
}

/// The stones of the scree, table `<name>.stones`: `[x, z, half x, half z, y0, y1, corners, rim, last level]`.
fn stones(c: &Config, name: &str, lod: Lod) -> Mesh {
    let seed = c.d(&format!("{name}.seed")) as u32;
    let mut m = Mesh::new();
    for (i, r) in c.t(&format!("{name}.stones")).iter().enumerate() {
        if r[8] < i32::from(lod.0) {
            continue;
        }
        let (n, rim) = match lod.0 {
            0 => (r[6], r[7] > 0),
            1 => (r[6].min(5), false),
            _ => (4, false),
        };
        m.add(slab_stone(
            [r[0], r[1]],
            [r[2], r[3]],
            [r[4], r[5]],
            n as u32,
            rim,
            seed + i as u32 * 7 + 3,
            c.mat("rock"),
            1000 + jit(seed, i as u32 + 40, 110),
        ));
    }
    m
}

/// What the placing has to know of a piece, measured on its finest level.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    /// The model file in `assets/set_v6`.
    pub file: String,
    /// The highest point.
    pub height_mm: i32,
    /// How far it reaches south of its origin for each of the sixteen turns; to the east 4 further on, north 8, west 12.
    pub south_mm: [i32; 16],
    /// [`clear_north`] for each of the sixteen turns.
    pub clear_north_mm: [i32; 16],
    /// The corners of the piece ([`hull`]): what it covers and what it hides from any eye follows from these.
    pub hull_mm: Vec<[i32; 3]>,
}

/// `assets/config/outcrop_kit.ron`: the pieces as the placing reads them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReachFile {
    pub pieces: Vec<Reach>,
}

/// Measure a model for [`ReachFile`].
pub fn reach(m: &Model) -> Reach {
    let tris = m.lods[0].world_tris();
    let points = || tris.iter().flat_map(|t| t.v);
    Reach {
        file: format!("set_v6/{}.glb", m.stem),
        height_mm: points().map(|v| v[1]).max().unwrap_or(0),
        south_mm: std::array::from_fn(|k| points().map(|v| south(v, k as u32)).max().unwrap_or(0)),
        clear_north_mm: std::array::from_fn(|k| clear_north(&tris, k as u32)),
        hull_mm: hull(&points().collect::<Vec<_>>()),
    }
}

/// The points that lie farthest out in some direction, sorted: thirty-two ways round, each from level to so steep that a view ray
/// of 22 degrees above the ground is in it. The shadow a piece throws along any such ray is as wide as that of these points, to
/// a few centimetres (a test measures it).
pub fn hull(points: &[P]) -> Vec<P> {
    // Shares of the height in the direction, per mille.
    const LEANS: [i64; 5] = [0, 500, 1100, 1800, 2400];
    let one = i64::from(crate::kit::ONE);
    let mut out: Vec<P> = (0..32)
        .flat_map(|k| LEANS.map(|lean| (k, lean)))
        .filter_map(|(k, lean)| {
            let (s, c) = (crate::kit::sin64(k * 2), crate::kit::cos64(k * 2));
            let far = |v: &P| {
                (i64::from(v[0]) * i64::from(s) + i64::from(v[2]) * i64::from(c)) * 1000
                    + i64::from(v[1]) * lean * one
            };
            points.iter().copied().max_by_key(|v| (far(v), *v))
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// How far a piece needs to stand from the north border of the rock when it is turned by `turn` sixteenths (the engine's
/// facing, 16 of 256 steps each): the most any point is higher than it is south of the piece's origin. A piece that
/// stands this far (mm) south of the border hides nothing beyond it along a view ray that falls at 45 degrees or steeper.
///
/// That is not the whole screen: with the field of view of 45 degrees the ray at the top edge falls at 22.5 degrees at
/// zoom 0 and at 30 at zoom 0.30, and only from zoom 0.60 on at 45. There a piece at exactly this distance hides ground
/// up to 3.0 m (`knoll`), 2.4 m (`ledge_b`) or 1.9 m (`cap`) past the border at zoom 0, about half that at 0.30. Whoever
/// places the kit chooses a flatter ray or accepts it (`docs/rules/ground_dress.md`).
pub fn clear_north(tris: &[Tri], turn: u32) -> i32 {
    let over = tris.iter().flat_map(|t| t.v).map(|v| v[1] - south(v, turn));
    over.max().unwrap_or(0)
}

/// How far south of the origin a point lies when the piece is turned by `turn` sixteenths.
fn south(v: P, turn: u32) -> i32 {
    let (s, c) = (
        i64::from(crate::kit::sin64(turn as i32 * 4)),
        i64::from(crate::kit::cos64(turn as i32 * 4)),
    );
    ((i64::from(v[0]) * s + i64::from(v[2]) * c) / i64::from(crate::kit::ONE)) as i32
}

/// A piece at a level.
pub fn build(c: &Config, stem: &str, lod: Lod) -> Mesh {
    let name = stem
        .strip_prefix("neutral_outcrop_")
        .expect("a stem of the kit");
    let mut m = Mesh::new();
    if name != "scree" {
        m.add(tiers(c, name, lod));
        m.add(blocks(c, name, lod));
    } else {
        m.add(stones(c, name, lod));
    }
    let top = m.tris.iter().flat_map(|t| t.v.map(|v| v[1])).max();
    let limit = c.d(&format!("{name}.max_height"));
    assert!(top <= Some(limit), "{stem} reaches {top:?}, over {limit}");
    m
}

fn materials(c: &Config) -> Vec<Material> {
    let slot = |(n, srgb): &(String, [u8; 3])| Material {
        name: n.clone(),
        srgb: *srgb,
    };
    c.materials.iter().map(slot).collect()
}

/// A loose boulder of the maps (WP11.20d-2): the prop `name` (`rock_small`, `rock_large`), of the same tiers and blocks and in
/// the same paint as the kit, under the file `stem` of the props.
pub fn boulder(c: &Config, stem: &str, name: &str) -> Model {
    let mut m = Model::new(stem, materials(c), |lod| {
        let mut mesh = tiers(c, name, lod);
        mesh.add(blocks(c, name, lod));
        vec![Node::part("body", [0, 0, 0], mesh)]
    });
    compact(&mut m);
    m
}

/// Every model of the category, sorted by stem (the order of [`STEMS`]).
pub fn all(c: &Config) -> Vec<Model> {
    let _ = paint::Nums::new(c);
    STEMS
        .iter()
        .map(|stem| {
            let mut m = Model::new(stem, materials(c), |lod| {
                vec![Node::part("body", [0, 0, 0], build(c, stem, lod))]
            });
            compact(&mut m);
            m
        })
        .collect()
}

/// The files of this category: `(file name, GLB bytes)`, every model painted.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let c = config();
    all(&c)
        .iter()
        .map(|m| (format!("{}.glb", m.stem), paint::glb(m, &c)))
        .collect()
}
