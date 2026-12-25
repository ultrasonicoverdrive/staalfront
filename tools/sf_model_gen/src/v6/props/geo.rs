//! The shapes the v6 props are made of (WP11.12o): lumpy foliage and boulders, tapered branches, chipped stones,
//! sloped skins, ground patches, grass tufts. Integer millimetres and the kit's sine table, so the bytes are the
//! same on every platform; floats appear only in `+ - * /` and `sqrt` (a branch's frame, a normal's length).
//!
//! Every shape picks the material of each triangle from its slope and a hash (light on top, dark underneath, mixed
//! on the sides), so a crown or a rock is not one flat colour; the triangles are flat shaded, so a crown reads as
//! leaf clusters, not as one smooth balloon.

use crate::kit::{Mat, Mesh, ONE, P, PLAIN, Tone, Tri, cos64, dot, scale, sin64};

/// A hash of `seed` over the whole `u32` range.
pub fn h32(seed: u32) -> u32 {
    let mut x = seed.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297a_2d39);
    x ^ (x >> 15)
}

/// A hash of two numbers, 0 to 999.
pub fn hm(seed: u32, k: u32) -> i32 {
    (h32(seed.wrapping_mul(0x0101_0101) ^ k.wrapping_mul(0x9e37_79b1)) % 1000) as i32
}

/// A hash of two numbers in `-amp..=amp`.
pub fn jit(seed: u32, k: u32, amp: i32) -> i32 {
    (hm(seed, k) - 500) * 2 * amp / 1000
}

/// Three materials of one kind of surface: in the dark, in between, in the light.
pub type Trio = [Mat; 3];

/// One triangle with its outward side given: dropped when it has no area or no usable outside.
pub fn tri(m: &mut Mesh, a: P, b: P, c: P, mat: Mat, tone: Tone, out: [i64; 3]) {
    let mut t = Tri {
        v: [a, b, c],
        mat,
        tone,
        lathed: false,
    };
    let n = t.normal();
    if n == [0, 0, 0] {
        return;
    }
    let d = dot(n, out);
    if d == 0 {
        return;
    }
    if d < 0 {
        t.v.swap(1, 2);
    }
    m.tris.push(t);
}

/// Material and tone of a triangle of a lit surface: by the slope of its normal `n` (up is light, down is dark) with a
/// hashed shift, so neighbours differ. The tone runs 900 to 1040.
fn pick(n: [i64; 3], seed: u32, k: u32, mats: Trio, light_at: i32, dark_at: i32) -> (Mat, Tone) {
    let len = ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) as f64).sqrt();
    let ny = if len > 0.0 {
        (n[1] as f64 / len * 1000.0) as i32
    } else {
        0
    };
    let r = hm(seed, k.wrapping_add(7919));
    let score = ny + (r - 500) * 6 / 10;
    let mat = if score > light_at {
        mats[2]
    } else if score < dark_at {
        mats[0]
    } else {
        mats[1]
    };
    (mat, (900 + r * 14 / 100) as Tone)
}

/// Add a triangle of a lit surface: orient it, then give it a material and a tone by [`pick`].
#[allow(clippy::too_many_arguments)]
fn lit(m: &mut Mesh, a: P, b: P, c: P, out: [i64; 3], seed: u32, k: u32, mats: Trio, tone: i32) {
    let mut t = Tri {
        v: [a, b, c],
        mat: mats[1],
        tone: PLAIN,
        lathed: false,
    };
    let n = t.normal();
    if n == [0, 0, 0] || dot(n, out) == 0 {
        return;
    }
    if dot(n, out) < 0 {
        t.v.swap(1, 2);
    }
    let n = t.normal();
    let (mat, tn) = pick(n, seed, k, mats, 380, -80);
    t.mat = mat;
    t.tone = (i32::from(tn) * tone / 1000).clamp(1, 1400) as Tone;
    m.tris.push(t);
}

fn centroid(a: P, b: P, c: P) -> [i64; 3] {
    [0, 1, 2].map(|i| (i64::from(a[i]) + i64::from(b[i]) + i64::from(c[i])) / 3)
}

/// A lumpy ellipsoid: a clump of foliage, a boulder, a sandbag, a heap.
#[derive(Clone, Copy, Debug)]
pub struct Lump {
    /// The centre.
    pub c: P,
    /// The radii along x, y and z.
    pub r: [i32; 3],
    /// Chooses the lumps's irregularity.
    pub seed: u32,
    /// Latitude steps, pole to pole (at least 2).
    pub rings: u32,
    /// Steps round (at least 3).
    pub segs: u32,
    /// How far a corner may leave the ellipsoid, per mille of its radius.
    pub jitter: i32,
    /// The part of the lower half that is kept, per mille: 1000 a whole ellipsoid, 0 a dome with a flat floor.
    pub below: i32,
    pub mats: Trio,
    /// The tone of the whole lump, per mille.
    pub tone: i32,
}

impl Lump {
    fn corner(&self, i: u32, j: u32) -> P {
        let a = (i * 32 / self.rings) as i32;
        let (s, cth) = (sin64(a), cos64(a));
        // The poles are one point: no azimuth in their jitter.
        let pole = i == 0 || i == self.rings;
        let jj = if pole { 0 } else { j };
        let f = 1000 + jit(self.seed, i * 97 + jj, self.jitter);
        let phi = (j * 64 / self.segs) as i32;
        let [rx, ry, rz] = self.r.map(|r| r * f / 1000);
        let ry = if cth < 0 { ry * self.below / 1000 } else { ry };
        let x = scale(scale(rx, s), cos64(phi));
        let z = scale(scale(rz, s), sin64(phi));
        let y = scale(ry, cth);
        [self.c[0] + x, self.c[1] + y, self.c[2] + z]
    }
}

/// The mesh of a [`Lump`].
pub fn lump(l: &Lump) -> Mesh {
    let mut m = Mesh::new();
    let (rings, segs) = (l.rings.max(2), l.segs.max(3));
    let l = Lump { rings, segs, ..*l };
    let mut k = 0;
    for i in 0..rings {
        for j in 0..segs {
            let j1 = (j + 1) % segs;
            let (a, b, c, d) = (
                l.corner(i, j),
                l.corner(i + 1, j),
                l.corner(i + 1, j1),
                l.corner(i, j1),
            );
            for (p, q, r) in [(a, b, c), (a, c, d)] {
                let out = sub3_i(centroid(p, q, r), l.c);
                k += 1;
                lit(&mut m, p, q, r, out, l.seed, k, l.mats, l.tone);
            }
        }
    }
    // Soft normals: a clump lights as one rounded mass, not as facets (`shade::corner_normals` smooths lathed triangles).
    m.lathed()
}

fn sub3_i(a: [i64; 3], c: P) -> [i64; 3] {
    [
        a[0] - i64::from(c[0]),
        a[1] - i64::from(c[1]),
        a[2] - i64::from(c[2]),
    ]
}

/// A tapered tube from `a` (radius `r0`) to `b` (radius `r1`, a point when 0): a branch, a root, a splinter, a beam
/// of round wood. `sides` round; the end at `a` is open (it sits in something), the end at `b` is capped.
pub fn tube(a: P, b: P, r0: i32, r1: i32, sides: u32, mat: Mat, tone: Tone) -> Mesh {
    let d = [
        f64::from(b[0] - a[0]),
        f64::from(b[1] - a[1]),
        f64::from(b[2] - a[2]),
    ];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let mut m = Mesh::new();
    if len < 1.0 {
        return m;
    }
    let dn = [d[0] / len, d[1] / len, d[2] / len];
    let helper = if dn[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let cross = |p: [f64; 3], q: [f64; 3]| {
        [
            p[1] * q[2] - p[2] * q[1],
            p[2] * q[0] - p[0] * q[2],
            p[0] * q[1] - p[1] * q[0],
        ]
    };
    let norm = |v: [f64; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let u = norm(cross(dn, helper));
    let w = norm(cross(dn, u));
    let sides = sides.max(3);
    let ring = |centre: P, r: i32| -> Vec<P> {
        (0..sides)
            .map(|j| {
                let k = (j * 64 / sides) as i32;
                let (c, s) = (
                    f64::from(cos64(k)) / f64::from(ONE),
                    f64::from(sin64(k)) / f64::from(ONE),
                );
                let r = f64::from(r);
                [0, 1, 2].map(|i| centre[i] + (r * (c * u[i] + s * w[i])).round() as i32)
            })
            .collect()
    };
    let ra = ring(a, r0);
    let rb = ring(b, r1.max(0));
    let axis_at = |p: [i64; 3]| -> [i64; 3] {
        let t = ((p[0] - i64::from(a[0])) as f64 * d[0]
            + (p[1] - i64::from(a[1])) as f64 * d[1]
            + (p[2] - i64::from(a[2])) as f64 * d[2])
            / (len * len);
        let t = t.clamp(0.0, 1.0);
        [0, 1, 2].map(|i| i64::from(a[i]) + (t * d[i]).round() as i64)
    };
    for j in 0..sides as usize {
        let j1 = (j + 1) % sides as usize;
        for (p, q, r) in [(ra[j], ra[j1], rb[j1]), (ra[j], rb[j1], rb[j])] {
            let c = centroid(p, q, r);
            let o = axis_at(c);
            tri(
                &mut m,
                p,
                q,
                r,
                mat,
                tone,
                [c[0] - o[0], c[1] - o[1], c[2] - o[2]],
            );
        }
        if r1 > 0 {
            tri(
                &mut m,
                b,
                rb[j],
                rb[j1],
                mat,
                tone,
                [
                    (dn[0] * 1000.0) as i64 + 1,
                    (dn[1] * 1000.0) as i64,
                    (dn[2] * 1000.0) as i64,
                ],
            );
        }
    }
    m
}

/// A chipped block: a box whose corners are moved by up to `jitter` per mille of the half sizes, with a top a little
/// smaller than its foot (a chiselled stone, a log end). 12 triangles. `tone` per mille.
pub fn stone(c: P, half: [i32; 3], seed: u32, mat: Mat, tone: i32, jitter: i32) -> Mesh {
    let mut pts = [[0i32; 3]; 8];
    for (i, p) in pts.iter_mut().enumerate() {
        let sx = if i & 1 == 0 { -1 } else { 1 };
        let sy = if i & 2 == 0 { -1 } else { 1 };
        let sz = if i & 4 == 0 { -1 } else { 1 };
        let top = if sy > 0 { 900 } else { 1000 };
        let k = i as u32;
        *p = [
            c[0] + sx * half[0] * top / 1000 + jit(seed, k * 3, half[0] * jitter / 1000),
            c[1] + sy * half[1] + jit(seed, k * 3 + 1, half[1] * jitter / 2000),
            c[2] + sz * half[2] * top / 1000 + jit(seed, k * 3 + 2, half[2] * jitter / 1000),
        ];
    }
    // The six faces as corner indices.
    let faces: [([usize; 4], i32); 6] = [
        ([0, 1, 3, 2], 960),
        ([4, 6, 7, 5], 1000),
        ([0, 4, 5, 1], 900),
        ([2, 3, 7, 6], 1060),
        ([0, 2, 6, 4], 940),
        ([1, 5, 7, 3], 1000),
    ];
    let mut m = Mesh::new();
    for (f, t) in faces {
        let q = f.map(|i| pts[i]);
        let mid = [0, 1, 2].map(|i| (q.iter().map(|p| i64::from(p[i])).sum::<i64>()) / 4);
        let out = sub3_i(mid, c);
        let tone = (tone * t / 1000).clamp(1, 1400) as Tone;
        tri(&mut m, q[0], q[1], q[2], mat, tone, out);
        tri(&mut m, q[0], q[2], q[3], mat, tone, out);
    }
    m
}

/// A skin over rings of equal point count (outlines in x and z at a height each): a conifer's tier, a tapered mound.
/// The sides pick their materials by slope ([`Trio`]); the top is closed with a fan when `closed`.
pub fn skin(
    rings: &[(Vec<[i32; 2]>, i32)],
    axis: [i32; 2],
    seed: u32,
    mats: Trio,
    closed: bool,
) -> Mesh {
    let mut m = Mesh::new();
    let n = rings[0].0.len();
    let mut k = 0;
    for w in rings.windows(2) {
        let (a, ya) = &w[0];
        let (b, yb) = &w[1];
        for j in 0..n {
            let j1 = (j + 1) % n;
            let pa = |p: [i32; 2], y: i32| [p[0], y, p[1]];
            let q = [pa(a[j], *ya), pa(a[j1], *ya), pa(b[j1], *yb), pa(b[j], *yb)];
            for (p, r, s) in [(q[0], q[1], q[2]), (q[0], q[2], q[3])] {
                let c = centroid(p, r, s);
                k += 1;
                lit(
                    &mut m,
                    p,
                    r,
                    s,
                    [c[0] - i64::from(axis[0]), 0, c[2] - i64::from(axis[1])],
                    seed,
                    k,
                    mats,
                    1000,
                );
            }
        }
    }
    let (top, y) = &rings[rings.len() - 1];
    if closed {
        for j in 0..n {
            let j1 = (j + 1) % n;
            let c = [axis[0], *y, axis[1]];
            let (p, q) = ([top[j][0], *y, top[j][1]], [top[j1][0], *y, top[j1][1]]);
            lit(
                &mut m,
                c,
                p,
                q,
                [0, 1, 0],
                seed,
                5000 + j as u32,
                mats,
                1000,
            );
        }
    }
    m
}

/// A plain box of 12 triangles, whatever its size.
pub fn block(lo: P, hi: P, mat: Mat, tone: Tone) -> Mesh {
    let mut m = crate::v6::kit::plain_box(lo, hi, mat);
    for t in &mut m.tris {
        t.tone = tone;
    }
    m
}

/// An irregular patch of soil and grass round a prop's foot, `rx` by `rz` metres of half size (in mm), at most
/// 45 mm high: it grounds the model on the terrain. `segs` corners round (a divisor of 64 is not needed).
pub fn patch(rx: i32, rz: i32, seed: u32, segs: u32, soil: Mat, grass: Mat) -> Mesh {
    let mut m = Mesh::new();
    let ring = |f: i32, y: i32, salt: u32| -> Vec<P> {
        (0..segs)
            .map(|j| {
                let k = (j * 64 / segs) as i32;
                let r = f * (780 + hm(seed, salt + j) * 220 / 1000) / 1000;
                [
                    scale(rx * r / 1000, cos64(k)),
                    y,
                    scale(rz * r / 1000, sin64(k)),
                ]
            })
            .collect()
    };
    let (outer, inner) = (ring(1000, 8, 0), ring(580, 34, 100));
    let top = [0, 46, 0];
    for j in 0..segs as usize {
        let j1 = (j + 1) % segs as usize;
        let up = [0, 1, 0];
        tri(
            &mut m,
            outer[j],
            outer[j1],
            inner[j1],
            soil,
            880 + (hm(seed, j as u32) / 10) as Tone,
            up,
        );
        tri(&mut m, outer[j], inner[j1], inner[j], soil, 900, up);
        tri(
            &mut m,
            top,
            inner[j],
            inner[j1],
            grass,
            900 + (hm(seed, 50 + j as u32) / 6) as Tone,
            up,
        );
    }
    m
}

/// The [`patch`] of level 2: the same outline with fewer corners (`segs`), `grow` per mille as large, as two flat fans
/// of soil and grass one above the other.
pub fn far_patch(
    rx: i32,
    rz: i32,
    seed: u32,
    (segs, grow): (u32, i32),
    soil: Mat,
    grass: Mat,
) -> Mesh {
    let mut m = Mesh::new();
    for (f, y, salt, mat) in [(1000, 8, 0, soil), (580, 46, 100, grass)] {
        let ring: Vec<P> = (0..segs)
            .map(|j| {
                let k = (j * 64 / segs) as i32;
                let r = f * (780 + hm(seed, salt + j) * 220 / 1000) / 1000 * grow / 1000;
                [
                    scale(rx * r / 1000, cos64(k)),
                    y,
                    scale(rz * r / 1000, sin64(k)),
                ]
            })
            .collect();
        for j in 1..segs as usize - 1 {
            tri(&mut m, ring[0], ring[j], ring[j + 1], mat, 900, [0, 1, 0]);
        }
    }
    m
}

/// A tuft of grass: `blades` thin leaning spikes of three triangles each, up to `h` high, round `c`.
pub fn tuft(c: P, h: i32, blades: u32, seed: u32, mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    for b in 0..blades {
        let k = (b * 64 / blades.max(1)) as i32 + jit(seed, b, 6);
        let hh = h * (700 + hm(seed, b + 40) * 3 / 10) / 1000;
        let base = [c[0] + scale(40, cos64(k)), c[1], c[2] + scale(40, sin64(k))];
        let lean = [scale(hh / 3, cos64(k)), scale(hh / 3, sin64(k))];
        let tip = [base[0] + lean[0], c[1] + hh, base[2] + lean[1]];
        let w = 22;
        let corners = [
            [base[0] - w, c[1], base[2] - w],
            [base[0] + w, c[1], base[2] - w],
            [base[0], c[1], base[2] + w],
        ];
        for i in 0..3 {
            let (p, q) = (corners[i], corners[(i + 1) % 3]);
            let mid =
                [0, 1, 2].map(|a| (i64::from(p[a]) + i64::from(q[a]) + i64::from(tip[a])) / 3);
            let o = [mid[0] - i64::from(base[0]), 0, mid[2] - i64::from(base[2])];
            tri(
                &mut m,
                p,
                q,
                tip,
                mat,
                900 + (hm(seed, b * 3 + i as u32) / 8) as Tone,
                o,
            );
        }
    }
    m
}

/// `mesh` turned about the vertical axis through `c` by `k` sixty-fourths of a turn, then tipped about the z axis
/// through `c` by `tilt` sixty-fourths (a leaning stone, a fallen plank).
pub fn turned(mut mesh: Mesh, c: P, k: i32, tilt: i32) -> Mesh {
    let (s, co) = (sin64(k), cos64(k));
    let (st, ct) = (sin64(tilt), cos64(tilt));
    for t in &mut mesh.tris {
        for v in &mut t.v {
            let (x, y, z) = (v[0] - c[0], v[1] - c[1], v[2] - c[2]);
            let (x1, y1) = (scale(x, ct) - scale(y, st), scale(x, st) + scale(y, ct));
            let (x2, z2) = (scale(x1, co) + scale(z, s), scale(z, co) - scale(x1, s));
            *v = [c[0] + x2, c[1] + y1, c[2] + z2];
        }
    }
    mesh
}

/// `mesh` moved so that its lowest point is `ground` (a tilted stone resting on the ground).
pub fn grounded(mesh: Mesh, ground: i32) -> Mesh {
    let low = mesh
        .tris
        .iter()
        .flat_map(|t| t.v.iter().map(|v| v[1]))
        .min()
        .unwrap_or(0);
    mesh.moved([0, ground - low, 0])
}
