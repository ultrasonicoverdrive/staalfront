//! The geometry of the state harness (WP11.12l-0): a clip that closes what it cuts, the top-down team share of a v6
//! palette, the team panels, the roof level. Integer geometry; the share raster uses integer barycentrics.

use crate::kit::{Mat, Mesh, P, Tri, dot, sub};
use crate::paint::charts::isqrt;

/// A plane `n . p <= d` keeps what is below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plane {
    pub n: [i64; 3],
    pub d: i64,
}

impl Plane {
    /// The horizontal plane `y = h`.
    pub fn level(h: i32) -> Self {
        Plane {
            n: [0, 1000, 0],
            d: i64::from(h) * 1000,
        }
    }

    /// A slanted plane through `(0, h, 0)` rising `rx` mm per metre along X and `rz` along Z.
    pub fn slant(h: i32, rx: i64, rz: i64) -> Self {
        Plane {
            n: [-rx, 1000, -rz],
            d: i64::from(h) * 1000,
        }
    }

    /// The upright plane keeping `x <= at` (`sign` 1) or `x >= at` (`sign` -1); `axis` 0 is x, 2 is z.
    pub fn upright(axis: usize, at: i32, sign: i64) -> Self {
        let mut n = [0; 3];
        n[axis] = 1000 * sign;
        Plane {
            n,
            d: i64::from(at) * 1000 * sign,
        }
    }

    fn side(&self, p: P) -> i64 {
        self.n[0] * i64::from(p[0]) + self.n[1] * i64::from(p[1]) + self.n[2] * i64::from(p[2])
            - self.d
    }

    /// The height of the plane above `(x, z)`.
    pub fn height_at(&self, x: i32, z: i32) -> i32 {
        ((self.d - self.n[0] * i64::from(x) - self.n[2] * i64::from(z)) / self.n[1]) as i32
    }

    /// Whether `p` is on or below the plane.
    pub fn below(&self, p: P) -> bool {
        self.side(p) <= 0
    }
}

/// The centroid of a triangle.
pub fn centroid(t: &Tri) -> P {
    [0, 1, 2].map(|k| (t.v[0][k] + t.v[1][k] + t.v[2][k]) / 3)
}

/// The middle of the hull of `tris` on the ground (y = 0); the origin when empty.
pub fn hull_centre(tris: &[Tri]) -> P {
    let (lo, hi) = bounds(tris);
    [(lo[0] + hi[0]) / 2, 0, (lo[2] + hi[2]) / 2]
}

/// The bounds of `tris` (`lo`, `hi`); zeros when empty.
pub fn bounds(tris: &[Tri]) -> (P, P) {
    if tris.is_empty() {
        return ([0; 3], [0; 3]);
    }
    let mut lo = [i32::MAX; 3];
    let mut hi = [i32::MIN; 3];
    for t in tris {
        for p in &t.v {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    (lo, hi)
}

/// What [`clip_capped`] made: the kept mesh and how many caps it laid.
pub struct Clipped {
    pub mesh: Mesh,
    pub caps: usize,
}

/// Cut `mesh` with `plane`: what lies below stays, triangles across it are clipped (the cut polygon fanned out again,
/// keeping winding, material and tone). Every cut face that looks away from the nearest of `centres` (the middle of
/// each volume of the building: the outside of a wall) gets a
/// **cap**: a strip `cap` mm wide lying in the plane, towards the inside, in the face's material with tone at most
/// `cap_tone`, so a broken wall shows a top instead of an open paper-thin edge (11.12l plan: "clip uncapped"). With
/// `cap` 0 nothing is capped (and the plane may stand upright: [`Plane::upright`]).
pub fn clip_capped(mesh: &Mesh, plane: Plane, centres: &[P], cap: i32, cap_tone: u16) -> Clipped {
    let mut out = Mesh::new();
    let mut caps = 0;
    for t in &mesh.tris {
        let s = t.v.map(|p| plane.side(p));
        if s.iter().all(|&x| x <= 0) {
            out.tris.push(*t);
            continue;
        }
        if s.iter().all(|&x| x > 0) {
            continue;
        }
        let mut poly: Vec<P> = Vec::new();
        let mut cut: Vec<P> = Vec::new();
        for i in 0..3 {
            let j = (i + 1) % 3;
            let (a, b) = (t.v[i], t.v[j]);
            if s[i] <= 0 {
                poly.push(a);
            }
            if (s[i] <= 0) != (s[j] <= 0) {
                let den = i128::from(s[i] - s[j]);
                let num = i128::from(s[i]);
                let at = |k: usize| -> i32 {
                    (i128::from(a[k]) + (i128::from(b[k]) - i128::from(a[k])) * num / den) as i32
                };
                let p = [at(0), at(1), at(2)];
                poly.push(p);
                cut.push(p);
            }
        }
        let n0 = t.normal();
        for k in 1..poly.len().saturating_sub(1) {
            let mut piece = *t;
            piece.v = [poly[0], poly[k], poly[k + 1]];
            let n = piece.normal();
            if dot(n, n) >= 1_000_000 && dot(n, n0) > 0 {
                out.tris.push(piece);
            }
        }
        if cap > 0
            && cut.len() == 2
            && let Some(c) = cap_strip(t, cut[0], cut[1], plane, centres, cap, cap_tone)
        {
            out.add(c);
            caps += 1;
        }
    }
    Clipped { mesh: out, caps }
}

/// The cap of one cut face (see [`clip_capped`]).
fn cap_strip(
    t: &Tri,
    a: P,
    b: P,
    plane: Plane,
    centres: &[P],
    cap: i32,
    tone: u16,
) -> Option<Mesh> {
    let n = t.normal();
    let h = [n[0], n[2]];
    let hl = isqrt(i128::from(h[0]) * i128::from(h[0]) + i128::from(h[1]) * i128::from(h[1]));
    let full = isqrt(dot(n, n));
    // A face within about 30 degrees of flat (a roof slope, a floor) is no wall: it gets no cap.
    if hl == 0 || hl * 2 < full {
        return None;
    }
    let seg = sub(b, a);
    if seg[0] * seg[0] + seg[2] * seg[2] < 400 {
        return None;
    }
    let mid = [(a[0] + b[0]) / 2, 0, (a[2] + b[2]) / 2];
    // The nearest volume's middle (a wing or a hut has its own); a face on the line through it ties: of the two faces
    // of a wall the one looking towards +x (then +z) is the outside, so a pair never gets two caps.
    let centre = centres
        .iter()
        .min_by_key(|c| {
            let (dx, dz) = (i64::from(mid[0] - c[0]), i64::from(mid[2] - c[2]));
            dx * dx + dz * dz
        })
        .copied()
        .unwrap_or([0, 0, 0]);
    let away = i128::from(h[0]) * i128::from(mid[0] - centre[0])
        + i128::from(h[1]) * i128::from(mid[2] - centre[2]);
    if away < 0 || (away == 0 && (h[0] < 0 || (h[0] == 0 && h[1] < 0))) {
        return None;
    }
    let o = [
        (-i128::from(h[0]) * i128::from(cap) / hl) as i32,
        (-i128::from(h[1]) * i128::from(cap) / hl) as i32,
    ];
    let shift = |p: P| {
        let (x, z) = (p[0] + o[0], p[2] + o[1]);
        [x, plane.height_at(x, z), z]
    };
    let (c, d) = (shift(b), shift(a));
    let mut m = Mesh::new();
    for v in [[a, b, c], [a, c, d]] {
        let mut tri = Tri {
            v,
            mat: t.mat,
            tone: t.tone.min(tone),
            lathed: false,
        };
        let nn = tri.normal();
        if nn[1] < 0 {
            tri.v.swap(1, 2);
        }
        if dot(tri.normal(), tri.normal()) >= 1_000_000 {
            m.tris.push(tri);
        }
    }
    Some(m)
}

/// The share (thousandths) of the top-down view whose highest triangle is `team`, on a raster of `res` pixels along
/// the longer side (the rule of `sf_asset_check`'s raster: the highest triangle per pixel wins).
pub fn team_share(tris: &[Tri], team: Mat, res: i64) -> i32 {
    let (lo, hi) = bounds(tris);
    let longest = i64::from((hi[0] - lo[0]).max(hi[2] - lo[2]));
    if tris.is_empty() || longest <= 0 {
        return 0;
    }
    let w = res * i64::from(hi[0] - lo[0]) / longest + 1;
    let d = res * i64::from(hi[2] - lo[2]) / longest + 1;
    let mut top = vec![i64::MIN; (w * d) as usize];
    let mut is_team = vec![false; (w * d) as usize];
    // Pixel centres in millimetres x 2 * res (exact integers).
    let px = |i: i64, l: i32| i64::from(l) * 2 * res + (2 * i + 1) * longest;
    for t in tris {
        let p = t.v.map(|v| {
            [
                i64::from(v[0]) * 2 * res,
                i64::from(v[2]) * 2 * res,
                i64::from(v[1]),
            ]
        });
        let area =
            (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
        if area == 0 {
            continue;
        }
        let (x0, x1) = (
            t.v.iter().map(|v| v[0]).min().unwrap_or(0),
            t.v.iter().map(|v| v[0]).max().unwrap_or(0),
        );
        let (z0, z1) = (
            t.v.iter().map(|v| v[2]).min().unwrap_or(0),
            t.v.iter().map(|v| v[2]).max().unwrap_or(0),
        );
        let i0 = (res * i64::from(x0 - lo[0]) / longest - 1).max(0);
        let i1 = (res * i64::from(x1 - lo[0]) / longest + 1).min(w - 1);
        let k0 = (res * i64::from(z0 - lo[2]) / longest - 1).max(0);
        let k1 = (res * i64::from(z1 - lo[2]) / longest + 1).min(d - 1);
        for k in k0..=k1 {
            for i in i0..=i1 {
                let (x, z) = (px(i, lo[0]), px(k, lo[2]));
                let e = |a: [i64; 3], b: [i64; 3]| -> i128 {
                    i128::from(b[0] - x) * i128::from(a[1] - z)
                        - i128::from(b[1] - z) * i128::from(a[0] - x)
                };
                let w0 = e(p[2], p[1]);
                let w1 = e(p[0], p[2]);
                let w2 = e(p[1], p[0]);
                let a = i128::from(area);
                let inside = if a > 0 {
                    w0 >= 0 && w1 >= 0 && w2 >= 0
                } else {
                    w0 <= 0 && w1 <= 0 && w2 <= 0
                };
                if !inside {
                    continue;
                }
                let y = ((w0 * i128::from(p[0][2])
                    + w1 * i128::from(p[1][2])
                    + w2 * i128::from(p[2][2]))
                    / a) as i64;
                let at = (k * w + i) as usize;
                if y > top[at] {
                    top[at] = y;
                    is_team[at] = t.mat == team;
                }
            }
        }
    }
    let covered = top.iter().filter(|y| **y > i64::MIN).count() as i64;
    let teamed = top
        .iter()
        .zip(&is_team)
        .filter(|(y, t)| **y > i64::MIN && **t)
        .count() as i64;
    if covered == 0 {
        0
    } else {
        (teamed * 1000 / covered) as i32
    }
}

/// The connected panels of `team` triangles (sharing a corner), each as its bounds.
pub fn team_panels(tris: &[Tri], team: Mat) -> Vec<(P, P)> {
    let ts: Vec<&Tri> = tris.iter().filter(|t| t.mat == team).collect();
    let mut parent: Vec<usize> = (0..ts.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut by_corner: std::collections::BTreeMap<P, usize> = std::collections::BTreeMap::new();
    for (i, t) in ts.iter().enumerate() {
        for v in t.v {
            if let Some(&j) = by_corner.get(&v) {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                parent[a] = b;
            } else {
                by_corner.insert(v, i);
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<Tri>> = std::collections::BTreeMap::new();
    for (i, t) in ts.iter().enumerate() {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().push(**t);
    }
    groups.values().map(|g| bounds(g)).collect()
}

/// The narrower of a panel's two longest sides.
pub fn panel_width((lo, hi): (P, P)) -> i32 {
    let mut s = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    s.sort_unstable();
    s[1]
}

/// Whether the triangle faces up (more than 45 degrees).
pub fn faces_up(t: &Tri) -> bool {
    let n = t.normal();
    n[1] > 0 && n[1] * n[1] > n[0] * n[0] + n[2] * n[2]
}

/// The roof level: the height under which half of the top-down area of the upward faces above `floor + 100` lies (a
/// mast or a crane sets the bounds, not the roof).
pub fn roof_level(tris: &[Tri], floor: i32) -> i32 {
    let mut faces: Vec<(i32, i64)> = tris
        .iter()
        .filter(|t| t.v.iter().all(|p| p[1] > floor + 100))
        .filter_map(|t| {
            let n = t.normal();
            (n[1] > 0).then(|| (centroid(t)[1], n[1]))
        })
        .collect();
    if faces.is_empty() {
        return bounds(tris).1[1];
    }
    faces.sort_unstable();
    let total: i64 = faces.iter().map(|f| f.1).sum();
    let mut acc = 0;
    for (y, a) in &faces {
        acc += a;
        if acc * 2 >= total {
            return *y;
        }
    }
    faces[faces.len() - 1].0
}

/// Where soot darkens a state, per texel ([`super::paint::paint_set`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// Round a scar: `tone` (per mille) at the centre, fading to none at `r`.
    Ball { c: P, r: i32, tone: u16 },
    /// Under a break, within `area` (x0, z0, x1, z1): `tone` at the plane, fading to none `depth` below it.
    Band {
        plane: Plane,
        depth: i32,
        tone: u16,
        area: (i32, i32, i32, i32),
    },
}

impl Spot {
    /// The darkening at `p`, per mille (1000 none).
    pub fn shade(&self, p: P) -> i32 {
        match *self {
            Spot::Ball { c, r, tone } => {
                let d = isqrt((0..3).map(|k| i128::from(p[k] - c[k]).pow(2)).sum()) as i32;
                if d >= r {
                    1000
                } else {
                    i32::from(tone) + (1000 - i32::from(tone)) * d / r.max(1)
                }
            }
            Spot::Band {
                plane,
                depth,
                tone,
                area,
            } => {
                if !inside(area, p) {
                    return 1000;
                }
                let below = plane.height_at(p[0], p[2]) - p[1];
                if below >= depth {
                    1000
                } else {
                    i32::from(tone) + (1000 - i32::from(tone)) * below.max(0) / depth.max(1)
                }
            }
        }
    }

    /// Whether any point of `t` (its bounds, for a ball) can be darkened.
    pub fn touches(&self, t: &Tri) -> bool {
        match *self {
            Spot::Ball { c, r, .. } => {
                let (lo, hi) = bounds(std::slice::from_ref(t));
                let d2: i64 = (0..3)
                    .map(|k| i64::from((c[k].clamp(lo[k], hi[k]) - c[k]).abs()).pow(2))
                    .sum();
                d2 < i64::from(r) * i64::from(r)
            }
            Spot::Band {
                plane, depth, area, ..
            } => {
                t.v.iter()
                    .any(|&p| inside(area, p) && p[1] > plane.height_at(p[0], p[2]) - depth)
            }
        }
    }
}

fn inside((x0, z0, x1, z1): (i32, i32, i32, i32), p: P) -> bool {
    p[0] >= x0 && p[0] <= x1 && p[2] >= z0 && p[2] <= z1
}

/// The darkening of `p` by the strongest of `spots`, per mille.
pub fn shade_of(spots: &[Spot], p: P) -> i32 {
    spots.iter().map(|s| s.shade(p)).min().unwrap_or(1000)
}
