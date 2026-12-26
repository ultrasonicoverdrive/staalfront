//! The modelling kit: integer-millimetre solids, details, the node tree and the LOD knob.
//!
//! Every solid is built from convex faces whose outward side is given explicitly (a vector the
//! face normal must agree with), so winding is never a matter of luck: a face that comes out
//! with zero area is dropped (no degenerate triangles), and a face whose outward side cannot be
//! decided panics while generating, never in the game.
//!
//! Axes are the engine's (docs/conventions.md §12): metres in the file, millimetres here, `+Y` up,
//! the front along `+X`, the right side `+Z`, the ground at `Y = 0`.

/// A point in millimetres.
pub type P = [i32; 3];

/// Index into [`Model::materials`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Mat(pub u8);

/// Per-mille shade multiplier of a triangle: 1000 is plain, lower is darker (panel lines, the
/// inside of a hatch, bolt heads). It is folded into the baked vertex colour ([`crate::shade`]).
pub type Tone = u16;

/// The plain tone.
pub const PLAIN: Tone = 1000;
/// The tone of a panel line or seam (WP11.6p: 560 before, slightly darker on the muted palette).
pub const SEAM: Tone = 500;
/// The tone of a bolt head or a recessed hatch.
pub const RECESS: Tone = 720;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tri {
    /// Corners, counter-clockwise seen from outside (the glTF front face).
    pub v: [P; 3],
    pub mat: Mat,
    pub tone: Tone,
    /// Part of a turned (lathe) surface: its narrow segments are facets of a round body, not
    /// exposed bevels, so they get no edge wear ([`crate::shade`], refinement round 2).
    pub lathed: bool,
}

impl Tri {
    /// The (unnormalised) outward normal, `(b - a) x (c - a)`.
    pub fn normal(&self) -> [i64; 3] {
        cross(sub(self.v[1], self.v[0]), sub(self.v[2], self.v[0]))
    }
}

pub fn sub(a: P, b: P) -> [i64; 3] {
    [
        i64::from(a[0]) - i64::from(b[0]),
        i64::from(a[1]) - i64::from(b[1]),
        i64::from(a[2]) - i64::from(b[2]),
    ]
}

pub fn cross(a: [i64; 3], b: [i64; 3]) -> [i64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn dot(a: [i64; 3], b: [i64; 3]) -> i128 {
    a.iter()
        .zip(&b)
        .map(|(&p, &q)| i128::from(p) * i128::from(q))
        .sum()
}

/// A triangle soup in millimetres.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mesh {
    pub tris: Vec<Tri>,
}

impl Mesh {
    pub fn new() -> Self {
        Self::default()
    }

    /// A convex polygon as a fan, oriented so its normal agrees with `out`. Zero-area triangles
    /// are dropped.
    ///
    /// # Panics
    /// When a triangle with area is perpendicular to `out` (the recipe gave no usable outside).
    pub fn face(&mut self, pts: &[P], mat: Mat, out: [i64; 3]) {
        for i in 1..pts.len().saturating_sub(1) {
            let mut t = Tri {
                v: [pts[0], pts[i], pts[i + 1]],
                mat,
                tone: PLAIN,
                lathed: false,
            };
            let n = t.normal();
            if n == [0, 0, 0] {
                continue;
            }
            let d = dot(n, out);
            assert!(d != 0, "face {pts:?}: outward side {out:?} is ambiguous");
            if d < 0 {
                t.v.swap(1, 2);
            }
            self.tris.push(t);
        }
    }

    pub fn add(&mut self, other: Mesh) -> &mut Self {
        self.tris.extend(other.tris);
        self
    }

    pub fn with(mut self, other: Mesh) -> Self {
        self.tris.extend(other.tris);
        self
    }

    pub fn moved(mut self, d: P) -> Self {
        for t in &mut self.tris {
            for v in &mut t.v {
                *v = [v[0] + d[0], v[1] + d[1], v[2] + d[2]];
            }
        }
        self
    }

    /// Mirror in the `Z = 0` plane (the left side from the right), winding kept outward.
    pub fn mirrored_z(mut self) -> Self {
        for t in &mut self.tris {
            for v in &mut t.v {
                v[2] = -v[2];
            }
            t.v.swap(1, 2);
        }
        self
    }

    /// Turn by `quarters` × 90° about `+Y` (front `+X` towards `+Z` is negative here: a proper
    /// rotation `x' = z, z' = -x` per quarter).
    pub fn turned_y(mut self, quarters: u8) -> Self {
        for _ in 0..quarters % 4 {
            for t in &mut self.tris {
                for v in &mut t.v {
                    *v = [v[2], v[1], -v[0]];
                }
            }
        }
        self
    }

    /// Turn about an axis through the origin (0 = X, 1 = Y, 2 = Z) by the angle whose **half** has the tangent
    /// `p / q`: 1/50 is 2.3 degrees, 1/10 is 11.4, 1/2 is 53, 1/1 is 90. Cosine and sine are then exact fractions
    /// (`(q2 - p2) / (q2 + p2)` and `2pq / (q2 + p2)`), so the corners come out the same on every machine, each
    /// rounded once to a millimetre. A positive angle takes Y to Z, Z to X or X to Y. Triangles that rounding
    /// left without area are dropped.
    pub fn turned(self, axis: usize, p: i32, q: i32) -> Self {
        let (p, q) = (i64::from(p), i64::from(q));
        let (c, s, d) = (q * q - p * p, 2 * p * q, q * q + p * p);
        let round = |v: i64| ((2 * v + d).div_euclid(2 * d)) as i32;
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        let mut m = self.map(|v| {
            let (x, y) = (i64::from(v[a]), i64::from(v[b]));
            let mut out = v;
            out[a] = round(x * c - y * s);
            out[b] = round(x * s + y * c);
            out
        });
        m.tris.retain(|t| t.normal() != [0, 0, 0]);
        m
    }

    /// Take away everything inside the upright prism over the convex `outline` (in `XZ`) between `y0` and `y1`: a
    /// triangle that crosses its border is split there (corners rounded to a millimetre), one that stays clear of it is
    /// kept as it was. The hole is left open; its lining is the recipe's.
    pub fn cut(self, outline: &[[i32; 2]], y0: i32, y1: i32) -> Self {
        let n = outline.len();
        let area: i64 = (0..n)
            .map(|i| {
                let (a, b) = (outline[i], outline[(i + 1) % n]);
                i64::from(a[0]) * i64::from(b[1]) - i64::from(b[0]) * i64::from(a[1])
            })
            .sum();
        // The side of each border plane a point is on: above 0 is outside the prism.
        let side = |k: usize, v: P| -> i64 {
            if k == n {
                return i64::from(v[1] - y1);
            }
            if k == n + 1 {
                return i64::from(y0 - v[1]);
            }
            let (a, b) = (outline[k], outline[(k + 1) % n]);
            let cross = i64::from(b[0] - a[0]) * i64::from(v[2] - a[1])
                - i64::from(b[1] - a[1]) * i64::from(v[0] - a[0]);
            -cross * area.signum()
        };
        let mut out = Mesh::new();
        for t in self.tris {
            let mut rest: Vec<P> = t.v.to_vec();
            let mut kept: Vec<Vec<P>> = Vec::new();
            for k in 0..n + 2 {
                let (mut inner, mut outer) = (Vec::new(), Vec::new());
                // What lies in the border itself only touches the prism.
                if rest.iter().all(|&v| side(k, v) == 0) {
                    rest.clear();
                    break;
                }
                for i in 0..rest.len() {
                    let (a, b) = (rest[i], rest[(i + 1) % rest.len()]);
                    let (da, db) = (side(k, a), side(k, b));
                    if da >= 0 {
                        outer.push(a);
                    }
                    if da <= 0 {
                        inner.push(a);
                    }
                    if (da > 0 && db < 0) || (da < 0 && db > 0) {
                        let (num, den) = (i128::from(da.abs()), i128::from(da.abs() + db.abs()));
                        let m = [0, 1, 2].map(|j| {
                            let v = i128::from(b[j] - a[j]) * num;
                            a[j] + (2 * v + den).div_euclid(2 * den) as i32
                        });
                        outer.push(m);
                        inner.push(m);
                    }
                }
                if outer.len() >= 3 {
                    kept.push(outer);
                }
                rest = inner;
                if rest.len() < 3 {
                    break;
                }
            }
            let normal = t.normal();
            let flat = |p: &[P]| {
                (1..p.len().saturating_sub(1)).all(|i| {
                    let part = Tri {
                        v: [p[0], p[i], p[i + 1]],
                        ..t
                    };
                    dot(part.normal(), normal) <= 0
                })
            };
            if rest.len() < 3 || flat(&rest) {
                out.tris.push(t);
                continue;
            }
            for p in kept {
                for i in 1..p.len() - 1 {
                    let part = Tri {
                        v: [p[0], p[i], p[i + 1]],
                        ..t
                    };
                    if dot(part.normal(), normal) > 0 {
                        out.tris.push(part);
                    }
                }
            }
        }
        out
    }

    /// Set the tone of every triangle.
    pub fn toned(mut self, tone: Tone) -> Self {
        for t in &mut self.tris {
            t.tone = tone;
        }
        self
    }

    /// Mark every triangle as part of a turned surface (no edge wear, see [`Tri::lathed`]).
    pub fn lathed(mut self) -> Self {
        for t in &mut self.tris {
            t.lathed = true;
        }
        self
    }

    /// Change every triangle of material `from` to `to`.
    pub fn recoloured(mut self, from: Mat, to: Mat) -> Self {
        for t in self.tris.iter_mut().filter(|t| t.mat == from) {
            t.mat = to;
        }
        self
    }

    pub fn len(&self) -> usize {
        self.tris.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tris.is_empty()
    }

    pub(crate) fn map(mut self, f: impl Fn(P) -> P) -> Self {
        for t in &mut self.tris {
            for v in &mut t.v {
                *v = f(*v);
            }
        }
        self
    }
}

// ---- Fixed trigonometry -------------------------------------------------------------------

/// `sin(2π k / 64)` × 16384, k = 0..=16 (a quarter turn), rounded.
const SIN64: [i32; 17] = [
    0, 1606, 3196, 4756, 6270, 7723, 9102, 10394, 11585, 12665, 13623, 14449, 15137, 15679, 16069,
    16305, 16384,
];
/// The scale of [`SIN64`].
pub const ONE: i32 = 16384;

/// `sin(2π k / 64)` × [`ONE`] for any integer `k`.
pub fn sin64(k: i32) -> i32 {
    let k = k.rem_euclid(64);
    match k {
        0..=16 => SIN64[k as usize],
        17..=32 => SIN64[(32 - k) as usize],
        33..=48 => -SIN64[(k - 32) as usize],
        _ => -SIN64[(64 - k) as usize],
    }
}

/// `cos(2π k / 64)` × [`ONE`].
pub fn cos64(k: i32) -> i32 {
    sin64(k + 16)
}

/// `r × v / ONE`, rounded half away from zero.
pub fn scale(r: i32, v: i32) -> i32 {
    let p = i64::from(r) * i64::from(v);
    let q = (p.abs() + i64::from(ONE / 2)) / i64::from(ONE);
    (if p < 0 { -q } else { q }) as i32
}

/// The point at radius `r` and step `k` of a circle of `segs` steps, `(cos, sin)`.
///
/// # Panics
/// When `segs` does not divide 64.
pub fn on_circle(r: i32, k: i32, segs: u32) -> [i32; 2] {
    assert!(
        segs >= 3 && 64 % segs == 0,
        "{segs} segments: must divide 64"
    );
    let step = 64 / segs as i32;
    [scale(r, cos64(k * step)), scale(r, sin64(k * step))]
}

// ---- Outlines in a plane ------------------------------------------------------------------

/// A rectangle of half sizes `hx`, `hz` round the origin with its corners cut by `c` (8 points;
/// 4 when `c` is 0), counter-clockwise from `+X`.
pub fn chamfer_rect(hx: i32, hz: i32, c: i32) -> Vec<[i32; 2]> {
    if c <= 0 {
        return vec![[hx, -hz], [hx, hz], [-hx, hz], [-hx, -hz]];
    }
    vec![
        [hx, -hz + c],
        [hx, hz - c],
        [hx - c, hz],
        [-hx + c, hz],
        [-hx, hz - c],
        [-hx, -hz + c],
        [-hx + c, -hz],
        [hx - c, -hz],
    ]
}

/// A regular polygon of radius `r` with `segs` corners (half a step turned when `offset`).
pub fn ngon(r: i32, segs: u32, offset: bool) -> Vec<[i32; 2]> {
    let fine = segs * 2;
    (0..segs as i32)
        .map(|k| on_circle(r, 2 * k + i32::from(offset), fine))
        .collect()
}

/// Move a 2D outline.
pub fn shifted(pts: &[[i32; 2]], dx: i32, dz: i32) -> Vec<[i32; 2]> {
    pts.iter().map(|p| [p[0] + dx, p[1] + dz]).collect()
}

fn centroid2(pts: &[[i32; 2]]) -> [i64; 2] {
    let n = pts.len() as i64;
    let sx: i64 = pts.iter().map(|p| i64::from(p[0])).sum();
    let sz: i64 = pts.iter().map(|p| i64::from(p[1])).sum();
    [sx * 4 / n, sz * 4 / n]
}

// ---- Solids ------------------------------------------------------------------------------

/// A loft of horizontal convex rings (outline in `XZ`, height `Y`), all with the same number of
/// points: band `j` (ring `j` to `j + 1`) gets `bands[j]`, the top ring a cap of `top`, the
/// bottom ring a cap of `bottom`. Bottoms are left open by default: they face the ground.
pub fn loft(
    rings: &[(Vec<[i32; 2]>, i32)],
    bands: &[Mat],
    top: Option<Mat>,
    bottom: Option<Mat>,
) -> Mesh {
    assert!(rings.len() >= 2 && bands.len() + 1 == rings.len());
    let rings = &fix_ring_sizes(rings.to_vec());
    let n = rings[0].0.len();
    assert!(rings.iter().all(|r| r.0.len() == n), "rings differ in size");
    let mut m = Mesh::new();
    for (j, mat) in bands.iter().enumerate() {
        let (a, ya) = &rings[j];
        let (b, yb) = &rings[j + 1];
        let ca = centroid2(a);
        let cb = centroid2(b);
        // The axis point at mid height, times 4 like the centroids.
        let axis = [
            (ca[0] + cb[0]) / 2,
            i64::from(ya + yb) * 2,
            (ca[1] + cb[1]) / 2,
        ];
        for k in 0..n {
            let k1 = (k + 1) % n;
            let quad = [
                [a[k][0], *ya, a[k][1]],
                [a[k1][0], *ya, a[k1][1]],
                [b[k1][0], *yb, b[k1][1]],
                [b[k][0], *yb, b[k][1]],
            ];
            let c: [i64; 3] = [0, 1, 2].map(|i| quad.iter().map(|p| i64::from(p[i])).sum::<i64>());
            let out = [c[0] - axis[0], c[1] - axis[1], c[2] - axis[2]];
            m.face(&quad, *mat, out);
        }
    }
    let cap = |m: &mut Mesh, (ring, y): &(Vec<[i32; 2]>, i32), mat: Mat, up: i64| {
        let pts: Vec<P> = ring.iter().map(|p| [p[0], *y, p[1]]).collect();
        m.face(&pts, mat, [0, up, 0]);
    };
    if let Some(mat) = top {
        cap(&mut m, &rings[rings.len() - 1], mat, 1);
    }
    if let Some(mat) = bottom {
        cap(&mut m, &rings[0], mat, -1);
    }
    m
}

/// A box from `lo` to `hi` with its vertical and top edges bevelled by `b`, or by the kit rule
/// ([`auto_bevel`]) when that is more (0 and a detail-sized box: a plain box). Open at the bottom:
/// it stands on something.
pub fn bevel_box(lo: P, hi: P, b: i32, side: Mat, top: Mat) -> Mesh {
    let hx = (hi[0] - lo[0]) / 2;
    let hz = (hi[2] - lo[2]) / 2;
    let (cx, cz) = (lo[0] + hx, lo[2] + hz);
    let b = b
        .max(auto_bevel(lo, hi))
        .min(hx / 2)
        .min(hz / 2)
        .min((hi[1] - lo[1]) / 2)
        .max(0);
    let rings = vec![
        (chamfer_rect(hx, hz, b), lo[1]),
        (chamfer_rect(hx, hz, b), hi[1] - b),
        (chamfer_rect(hx - b, hz - b, b / 2), hi[1]),
    ];
    loft(&rings, &[side, side], Some(top), None).moved([cx, 0, cz])
}

/// A box, open at the bottom: plain (10 triangles) below [`BEVEL_MIN_SIDE_MM`], else bevelled
/// by the kit rule ([`auto_bevel`]).
pub fn cuboid(lo: P, hi: P, mat: Mat) -> Mesh {
    bevel_box(lo, hi, 0, mat, mat)
}

/// A closed box, for parts seen from below: plain (12 triangles) below [`BEVEL_MIN_SIDE_MM`] or
/// outside LOD0, else bevelled on all twelve edges by [`auto_bevel`] (the bottom edges too: they
/// are seen at 45°).
pub fn closed_box(lo: P, hi: P, mat: Mat) -> Mesh {
    let hx = (hi[0] - lo[0]) / 2;
    let hz = (hi[2] - lo[2]) / 2;
    let b = auto_bevel(lo, hi);
    let r = chamfer_rect(hx, hz, 0);
    let rings = if b > 0 {
        let inset = chamfer_rect(hx - b, hz - b, b / 2);
        let side = chamfer_rect(hx, hz, b);
        vec![
            (inset.clone(), lo[1]),
            (side.clone(), lo[1] + b),
            (side, hi[1] - b),
            (inset, hi[1]),
        ]
    } else {
        vec![(r.clone(), lo[1]), (r, hi[1])]
    };
    let bands = vec![mat; rings.len() - 1];
    loft(&rings, &bands, Some(mat), Some(mat)).moved([lo[0] + hx, 0, lo[2] + hz])
}

// ---- The bevel rule (WP11.6r) -------------------------------------------------------------------

/// A box whose smallest side is under this is a detail (a seam, a rail, a post, a bolt row) and
/// stays a plain box: its edges are too small to catch light at RTS distance.
pub const BEVEL_MIN_SIDE_MM: i32 = 240;
/// The automatic bevel, per mille of the box's smallest side ...
pub const BEVEL_PERMILLE: i32 = 80;
/// ... but at least this ...
pub const BEVEL_MIN_MM: i32 = 20;
/// ... and at most this.
pub const BEVEL_MAX_MM: i32 = 120;
/// The most [`Lod::bevel`] widens a recipe's bevel in LOD0.
pub const BEVEL_WIDEN_MAX_MM: i32 = 60;

std::thread_local! {
    /// The level [`Model::new`] is building on this thread (0 outside it).
    static BUILD_LOD: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// The level being built on this thread: set by [`Model::new`] around each level's recipe, LOD0
/// outside it.
pub fn building_lod() -> Lod {
    Lod(BUILD_LOD.with(std::cell::Cell::get))
}

/// Run `build` with `lod` as the level being built ([`building_lod`]), then go back to LOD0.
/// Every place that builds a level calls this: [`Model::new`] and the stages
/// (`stages::derive_as`), so the LOD0-only rules never reach a far level (WP11.6r review).
pub fn at_level<R>(lod: Lod, build: impl FnOnce() -> R) -> R {
    BUILD_LOD.with(|l| l.set(lod.0));
    let out = build();
    BUILD_LOD.with(|l| l.set(0));
    out
}

/// The kit's bevel for a box from `lo` to `hi`: [`BEVEL_PERMILLE`] of its smallest side, clamped
/// to [`BEVEL_MIN_MM`]..=[`BEVEL_MAX_MM`]; 0 for a detail (smallest side under
/// [`BEVEL_MIN_SIDE_MM`]) and outside LOD0 (the far levels keep their explicit bevels only, so
/// their share of LOD0 stays as it was).
pub fn auto_bevel(lo: P, hi: P) -> i32 {
    let side = (0..3).map(|i| (hi[i] - lo[i]).abs()).min().unwrap_or(0);
    if building_lod().0 != 0 || side < BEVEL_MIN_SIDE_MM {
        return 0;
    }
    (side * BEVEL_PERMILLE / 1000).clamp(BEVEL_MIN_MM, BEVEL_MAX_MM)
}

/// Rings of a bevel box all get the point count of the largest (a chamfer of 0 next to one of
/// more gives 4 and 8 points): a 4-point ring is padded by doubling its corners.
fn fix_ring_sizes(rings: Vec<(Vec<[i32; 2]>, i32)>) -> Vec<(Vec<[i32; 2]>, i32)> {
    let n = rings.iter().map(|r| r.0.len()).max().unwrap_or(0);
    rings
        .into_iter()
        .map(|(pts, y)| {
            if pts.len() == n || pts.len() != 4 || n != 8 {
                (pts, y)
            } else {
                // Same order as chamfer_rect: +X side first.
                let [a, b, c, d] = [pts[0], pts[1], pts[2], pts[3]];
                (vec![a, b, b, c, c, d, d, a], y)
            }
        })
        .collect()
}

/// A convex outline in the `XY` plane (side view) pushed out from `z0` to `z1`; both ends capped.
/// `sides[i]` is the material of the face along edge `i` (from point `i` to `i + 1`).
pub fn extrude_z(outline: &[[i32; 2]], z0: i32, z1: i32, sides: &[Mat], cap: Mat) -> Mesh {
    assert_eq!(outline.len(), sides.len());
    let n = outline.len();
    let c = centroid2(outline);
    let mut m = Mesh::new();
    for i in 0..n {
        let (p, q) = (outline[i], outline[(i + 1) % n]);
        let quad = [
            [p[0], p[1], z0],
            [q[0], q[1], z0],
            [q[0], q[1], z1],
            [p[0], p[1], z1],
        ];
        let mid = [i64::from(p[0] + q[0]) * 2, i64::from(p[1] + q[1]) * 2];
        m.face(&quad, sides[i], [mid[0] - c[0], mid[1] - c[1], 0]);
    }
    let end = |z: i32| -> Vec<P> { outline.iter().map(|p| [p[0], p[1], z]).collect() };
    m.face(&end(z0), cap, [0, 0, -1]);
    m.face(&end(z1), cap, [0, 0, 1]);
    m
}

/// One material for every side of [`extrude_z`].
pub fn extrude_z1(outline: &[[i32; 2]], z0: i32, z1: i32, mat: Mat) -> Mesh {
    extrude_z(outline, z0, z1, &vec![mat; outline.len()], mat)
}

/// A lathe about `+Y`: the profile `(radius, height)` from bottom to top, turned in `segs` steps
/// (a divisor of 64). Band `j` gets `bands[j]` (the last material repeats); a profile that ends
/// above the axis gets a flat cap of `cap` (or the last band). The bottom stays open unless
/// `base` is given.
pub fn lathe(
    profile: &[(i32, i32)],
    segs: u32,
    bands: &[Mat],
    cap: Option<Mat>,
    base: Option<Mat>,
) -> Mesh {
    assert!(!bands.is_empty() && profile.len() >= 2);
    let mut m = Mesh::new();
    let ring = |r: i32, h: i32| -> Vec<P> {
        (0..segs as i32)
            .map(|k| {
                let [x, z] = on_circle(r, k, segs);
                [x, h, z]
            })
            .collect()
    };
    for j in 0..profile.len() - 1 {
        let (r0, h0) = profile[j];
        let (r1, h1) = profile[j + 1];
        let mat = bands[j.min(bands.len() - 1)];
        let a = ring(r0, h0);
        let b = ring(r1, h1);
        let (dr, dy) = (i64::from(r1 - r0), i64::from(h1 - h0));
        let rmid = i64::from(r0 + r1);
        for k in 0..segs as usize {
            let k1 = (k + 1) % segs as usize;
            let quad = [a[k], a[k1], b[k1], b[k]];
            let cx: i64 = quad.iter().map(|p| i64::from(p[0])).sum();
            let cz: i64 = quad.iter().map(|p| i64::from(p[2])).sum();
            // Outward in the profile plane is (dy, -dr); cx, cz carry the radial direction
            // (|(cx, cz)| is about 2 rmid, as is the scale on the vertical part).
            m.face(&quad, mat, [dy * cx, -dr * rmid * 2, dy * cz]);
        }
    }
    let (rt, ht) = profile[profile.len() - 1];
    if rt > 0 {
        m.face(
            &ring(rt, ht),
            cap.unwrap_or(bands[bands.len() - 1]),
            [0, 1, 0],
        );
    }
    if let Some(mat) = base {
        let (rb, hb) = profile[0];
        if rb > 0 {
            m.face(&ring(rb, hb), mat, [0, -1, 0]);
        }
    }
    m.lathed()
}

/// [`lathe`] with its axis along `+X` (barrels, exhausts lying down): height becomes `+X`.
pub fn lathe_x(
    profile: &[(i32, i32)],
    segs: u32,
    bands: &[Mat],
    cap: Option<Mat>,
    base: Option<Mat>,
) -> Mesh {
    lathe(profile, segs, bands, cap, base).map(|[x, y, z]| [y, -x, z])
}

/// [`lathe`] with its axis along `+Z` (wheels): height becomes `+Z`.
pub fn lathe_z(
    profile: &[(i32, i32)],
    segs: u32,
    bands: &[Mat],
    cap: Option<Mat>,
    base: Option<Mat>,
) -> Mesh {
    lathe(profile, segs, bands, cap, base).map(|[x, y, z]| [x, -z, y])
}

// ---- Details -----------------------------------------------------------------------------

/// A raised plate from `lo` to `hi` with a small bevel (armour plates, roof panels).
/// The bevel is `b` (pass [`Lod::bevel`]), at most half the thickness.
pub fn plate(lo: P, hi: P, b: i32, mat: Mat) -> Mesh {
    let t = hi[1] - lo[1];
    bevel_box(lo, hi, b.min(t / 2), mat, mat)
}

/// A panel line: a thin dark strip of real geometry, standing `raise` mm proud, from `a` to `b`
/// along one horizontal axis, `width` mm wide, lying on the plane `Y = a[1]`.
pub fn seam_top(a: P, b: P, width: i32, raise: i32, mat: Mat) -> Mesh {
    let (lo, hi) = if a[0] == b[0] {
        (
            [a[0] - width / 2, a[1], a[2].min(b[2])],
            [a[0] + width / 2, a[1] + raise, a[2].max(b[2])],
        )
    } else {
        (
            [a[0].min(b[0]), a[1], a[2] - width / 2],
            [a[0].max(b[0]), a[1] + raise, a[2] + width / 2],
        )
    };
    cuboid(lo, hi, mat).toned(SEAM)
}

/// A vertical panel line on a side face at `Z = z` (outside towards `+Z` when `z > 0`), from
/// height `y0` to `y1` at `x`.
pub fn seam_side_z(x: i32, y0: i32, y1: i32, z: i32, width: i32, raise: i32, mat: Mat) -> Mesh {
    let (z0, z1) = if z >= 0 {
        (z, z + raise)
    } else {
        (z - raise, z)
    };
    closed_box([x - width / 2, y0, z0], [x + width / 2, y1, z1], mat).toned(SEAM)
}

/// A bolt head (a short cylinder) standing on the plane `Y = at[1]`.
pub fn bolt(at: P, r: i32, h: i32, segs: u32, mat: Mat) -> Mesh {
    lathe(&[(r, 0), (r, h)], segs, &[mat], None, None)
        .toned(RECESS)
        .moved(at)
}

/// A round hatch on the plane `Y = at[1]`: a raised rim and a darker lid set into it.
pub fn hatch(at: P, r: i32, segs: u32, mat: Mat) -> Mesh {
    let rim = lathe(&[(r, 0), (r, 50), (r - 40, 60)], segs, &[mat], None, None);
    let lid = lathe(&[(r - 40, 30), (r - 40, 40)], segs, &[mat], None, None).toned(RECESS);
    rim.with(lid).moved(at)
}

/// A flat band between two outlines with the same number of corners (`outer` round `inner`, both
/// round the origin), from `y0` up to `y1`: the top and the outer wall. The team band
/// round a turret roof or a building's roof edge (docs/art-style.md section 3).
///
/// # Panics
/// When the outlines differ in length.
pub fn frame(outer: &[[i32; 2]], inner: &[[i32; 2]], y0: i32, y1: i32, mat: Mat) -> Mesh {
    assert_eq!(outer.len(), inner.len(), "frame outlines");
    let mut m = Mesh::new();
    let n = outer.len();
    let c = centroid2(outer);
    for i in 0..n {
        let j = (i + 1) % n;
        let (o0, o1, i0, i1) = (outer[i], outer[j], inner[i], inner[j]);
        m.face(
            &[
                [o0[0], y1, o0[1]],
                [o1[0], y1, o1[1]],
                [i1[0], y1, i1[1]],
                [i0[0], y1, i0[1]],
            ],
            mat,
            [0, 1, 0],
        );
        // The outer wall only: the inner one is a lip of a few centimetres nobody sees.
        {
            let (a, b) = (o0, o1);
            let mid = [
                i64::from(a[0] + b[0]) - 2 * c[0],
                i64::from(a[1] + b[1]) - 2 * c[1],
            ];
            m.face(
                &[
                    [a[0], y0, a[1]],
                    [b[0], y0, b[1]],
                    [b[0], y1, b[1]],
                    [a[0], y1, a[1]],
                ],
                mat,
                [mid[0], 0, mid[1]],
            );
        }
    }
    m
}

/// A railing along a straight horizontal line from `a` to `b` (both on the walk level `Y = a[1]`):
/// `posts` square posts and a top and a middle rail, `h` high.
pub fn railing(a: P, b: P, h: i32, posts: i32, mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    let along_x = a[2] == b[2];
    let (lo, hi) = if along_x {
        (a[0].min(b[0]), a[0].max(b[0]))
    } else {
        (a[2].min(b[2]), a[2].max(b[2]))
    };
    let at = |t: i32, y0: i32, y1: i32, w: i32, len: i32| -> Mesh {
        if along_x {
            cuboid([t, y0, a[2] - w], [t + len, y1, a[2] + w], mat)
        } else {
            cuboid([a[0] - w, y0, t], [a[0] + w, y1, t + len], mat)
        }
    };
    for k in 0..posts {
        let t = lo + (hi - lo - 50) * k / (posts - 1).max(1);
        m.add(at(t, a[1], a[1] + h, 25, 50));
    }
    m.add(at(lo, a[1] + h - 50, a[1] + h, 30, hi - lo));
    m.add(at(lo, a[1] + h / 2 - 20, a[1] + h / 2 + 20, 20, hi - lo));
    m
}

// ---- Levels of detail ---------------------------------------------------------------------

/// Which level is being built: 0 is the full model, 1 and 2 are reduced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lod(pub u8);

impl Lod {
    pub const ALL: [Lod; 3] = [Lod(0), Lod(1), Lod(2)];

    /// Segments of a round part: at least [`ROUND_MIN_SEGS`] in LOD0 (WP11.6r: an 8-sided wheel
    /// or barrel showed its facets at 45°), then `full` halved per level, at least 4 (a power of
    /// two).
    pub fn segs(self, full: u32) -> u32 {
        assert!(full.is_power_of_two() && full <= 64);
        if self.0 == 0 {
            full.max(ROUND_MIN_SEGS)
        } else {
            (full >> self.0).max(4)
        }
    }

    /// A bevel width: in LOD0 `full` plus half of it, at most [`BEVEL_WIDEN_MAX_MM`] more
    /// (WP11.6r: the recipes' bevels were too narrow to catch light at RTS distance; a `full` under
    /// 10 is a switch, `v * lod.bevel(1)`, and stays as it is), half of `full` at LOD1, none at
    /// LOD2.
    pub fn bevel(self, full: i32) -> i32 {
        match self.0 {
            0 if full >= 10 => full + (full / 2).min(BEVEL_WIDEN_MAX_MM),
            0 => full,
            1 => full / 2,
            _ => 0,
        }
    }

    /// Whether details of level `upto` (0: only the full model) are built at this level.
    pub fn has(self, upto: u8) -> bool {
        self.0 <= upto
    }
}

/// The fewest segments a round part has in LOD0 ([`Lod::segs`]).
pub const ROUND_MIN_SEGS: u32 = 16;

// ---- Nodes and models --------------------------------------------------------------------

/// A node of the tree: a named part with its mesh (in its own frame), placed at `at` in its
/// parent's frame, or an empty anchor (`muzzle`, `fx_smoke_0`, ...).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub at: P,
    pub mesh: Mesh,
    pub children: Vec<Node>,
}

impl Node {
    pub fn part(name: &str, at: P, mesh: Mesh) -> Self {
        Self {
            name: name.to_owned(),
            at,
            mesh,
            children: Vec::new(),
        }
    }

    /// An empty node: an anchor or an empty joint.
    pub fn empty(name: &str, at: P) -> Self {
        Self::part(name, at, Mesh::new())
    }

    pub fn child(mut self, c: Node) -> Self {
        self.children.push(c);
        self
    }

    /// Triangles in this node and below.
    pub fn triangles(&self) -> usize {
        self.mesh.len() + self.children.iter().map(Node::triangles).sum::<usize>()
    }

    /// Find a node by name, depth first; with the name of its parent.
    pub fn find(&self, name: &str) -> Option<&Node> {
        if self.name == name {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(name))
    }

    /// Every triangle in model space (the translations summed), with its material and tone.
    pub fn world_tris(&self) -> Vec<Tri> {
        let mut out = Vec::new();
        self.collect(&[0, 0, 0], &mut out);
        out
    }

    fn collect(&self, origin: &P, out: &mut Vec<Tri>) {
        let o = [
            origin[0] + self.at[0],
            origin[1] + self.at[1],
            origin[2] + self.at[2],
        ];
        out.extend(self.mesh.clone().moved(o).tris);
        for c in &self.children {
            c.collect(&o, out);
        }
    }
}

/// A material: its name (`team` is the player colour) and its sRGB colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Material {
    pub name: String,
    pub srgb: [u8; 3],
}

/// The name the engine reads as the player colour.
pub const TEAM: &str = "team";

/// A whole model: file stem, materials and the three level roots (`<stem>_LOD0..2`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub stem: String,
    pub materials: Vec<Material>,
    pub lods: Vec<Node>,
}

impl Model {
    /// Build a model: `parts(lod)` gives the children of each level root.
    pub fn new(stem: &str, materials: Vec<Material>, parts: impl Fn(Lod) -> Vec<Node>) -> Self {
        let lods = Lod::ALL
            .iter()
            .map(|&lod| {
                let children = at_level(lod, || parts(lod));
                Node {
                    name: format!("{stem}_LOD{}", lod.0),
                    at: [0, 0, 0],
                    mesh: Mesh::new(),
                    children,
                }
            })
            .collect();
        Self {
            stem: stem.to_owned(),
            materials,
            lods,
        }
    }

    /// Triangles per level.
    pub fn triangles(&self) -> Vec<usize> {
        self.lods.iter().map(Node::triangles).collect()
    }

    /// The index of the team material, if there is one.
    pub fn team(&self) -> Option<Mat> {
        self.materials
            .iter()
            .position(|m| m.name == TEAM)
            .map(|i| Mat(i as u8))
    }
}
