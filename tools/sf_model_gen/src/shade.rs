//! Baked per-vertex shading, written as glTF `COLOR_0` (which the loader multiplies into the
//! material colour; the team material ignores it, `sf_render::glb`).
//!
//! The renderer lights with one directional light and an ambient term and has no shadows, so the
//! depth a model needs is baked in here, per corner of every (flat) triangle:
//!
//! - **ambient occlusion**: [`AO_RAYS`] rays over the hemisphere of the face; the share that hits
//!   other geometry within [`AO_REACH_MM`], times [`AO_GAIN`], darkens the corner by up to
//!   [`AO_STRENGTH`] (creases, the underside of an overhang, the gap between hull and tracks);
//! - **grime**: up to [`GRIME`] darker towards the ground, fading out at [`GRIME_HEIGHT_MM`];
//! - **dust** (WP11.6p): up to [`DUST`] of the way towards the fixed warm earth colour
//!   [`DUST_SRGB`] at the ground, fading out at [`GRIME_HEIGHT_MM`] like the grime (hulls, tracks,
//!   lower walls); a team triangle gets neither grime nor dust ([`bake_team`]);
//! - **downward faces** up to [`DOWN`] darker;
//! - **facet variation**: each flat triangle ± [`VARIATION`] from a fixed hash of its index, so
//!   large flat areas do not look like one sheet; a smooth (lathed) triangle gets none, because on a
//!   round body it would only show the facets again (WP11.6r);
//! - the triangle's own [`crate::kit::Tone`] (panel lines, recesses);
//! - **top-edge highlight**: a face that slopes upward (a bevel or chamfer on top, `n.y` between
//!   [`HIGHLIGHT_MIN_UP`] and [`HIGHLIGHT_MAX_UP`]) is [`HIGHLIGHT`] brighter (a few per cent: the
//!   realistic palette of WP11.6p is muted);
//! - **edge wear**: on a bevel (no axis-aligned normal, narrower than [`WEAR_WIDTH_MM`]) whose
//!   triangle is not part of a lathe ([`crate::kit::Tri::lathed`]) and whose
//!   corner sees open sky (no AO ray blocked), about two thirds of the triangles (fixed hash) are
//!   lifted [`WEAR`] towards a lighter grey: paint rubbed thin on an exposed edge, lighter and less
//!   saturated.
//!
//! **Normals** (WP11.6r, [`corner_normals`]): a flat triangle keeps its own normal at all three
//! corners; a triangle of a turned surface ([`crate::kit::Tri::lathed`]) gets at each corner the
//! mean of the normals of the lathed triangles of the level that share that corner and meet it at
//! no more than the crease angle [`CREASE_DEG`] (an edge sharper than that, such as a cap on a
//! drum, stays hard). The highlight and the downward term read the corner normal, so a smooth
//! dome brightens smoothly instead of facet by facet; the ambient-occlusion rays keep the face's
//! own hemisphere.
//!
//! The vertex colour is RGB: it is the wanted linear colour divided by the material factor the GLB
//! stores, [`factor`] (a grey: the palette colour's brightest channel over [`NOMINAL`]), so a plain
//! face is exactly the palette colour and a highlight or worn edge can go above it without leaving
//! glTF's 0..1 range.
//!
//! The result is rounded to 1/255, so tiny float differences cannot reach the file. Only basic
//! IEEE operations are used (no `sin`, `pow`), so every platform computes the same bytes.

use crate::glb::linear;
use crate::kit::Tri;

/// Rays per corner: the normal itself and two rings of eight around it.
pub const AO_RAYS: usize = 17;
/// How far a ray looks for an occluder, in millimetres.
pub const AO_REACH_MM: f32 = 1400.0;
/// The darkest an occluded corner gets (share of the colour taken away).
pub const AO_STRENGTH: f32 = 0.6;
/// The blocked share is multiplied by this before [`AO_STRENGTH`] (tuning round: twice as visible),
/// so half the rays blocked already gives the full darkening.
pub const AO_GAIN: f32 = 2.0;
/// The darkening towards the ground, fading to none at [`GRIME_HEIGHT_MM`] (WP11.6p: 0.40 before;
/// on the muted palette the dust below does the rest).
pub const GRIME: f32 = 0.20;
pub const GRIME_HEIGHT_MM: f32 = 1300.0;
/// The share of the way towards [`DUST_SRGB`] at the ground (WP11.6p), fading with the grime.
pub const DUST: f32 = 0.28;
/// The fixed warm earth colour of the dust (sRGB).
pub const DUST_SRGB: [u8; 3] = [118, 104, 82];
/// A plain face's shade as a share of the material factor: the head room for highlights.
pub const NOMINAL: f32 = 0.85;
/// The least material factor (WP11.6p review): a dark slot (rubber, dark metal, glass) gets this
/// head room in the vertex colour instead of `top / NOMINAL`, so the dust, which lifts it towards a
/// brighter earth colour, cannot overflow `COLOR_0`'s 0..1 (before: 5-25 % of a tank's metal and
/// rubber vertices clamped to flat grey). A plain face is still exactly the palette colour (the
/// vertex colour is divided by the factor). The cost: a floored slot has a larger factor than
/// `top / NOMINAL`, so one 8-bit step of the vertex colour is a coarser step in the rendered colour
/// (about 4.7x for the darkest slots), still under one sRGB level and so invisible.
pub const FACTOR_FLOOR: f32 = 0.15;
/// The extra brightness of an upward-sloping bevel or chamfer (the top-edge highlight; WP11.6p:
/// 0.16 before, now a few per cent).
pub const HIGHLIGHT: f32 = 0.05;
pub const HIGHLIGHT_MIN_UP: f32 = 0.2;
pub const HIGHLIGHT_MAX_UP: f32 = 0.97;
/// How far worn edge paint moves towards a light grey (lighter, a little desaturated; WP11.6p: 0.35 before).
pub const WEAR: f32 = 0.20;
/// The target of worn paint is a grey of the luminance times this plus [`WEAR_GREY_LIFT`] (WP11.6p:
/// 1.25 and 0.02 before: worn paint, not bright metal) ...
pub const WEAR_GREY_GAIN: f32 = 1.12;
pub const WEAR_GREY_LIFT: f32 = 0.01;
/// ... of which this share is the material's own colour lightened by the same gain instead of grey,
/// so a worn edge stays tinted by its paint (`bake` has no `paint_light`, only the material colour).
pub const WEAR_TINT: f32 = 0.5;
/// Only a face narrower than this (its height over its longest edge) is an edge that wears.
pub const WEAR_WIDTH_MM: f32 = 320.0;
/// A face pointing straight down loses this share.
pub const DOWN: f32 = 0.3;
/// Facet variation, either way (flat triangles only).
pub const VARIATION: f32 = 0.035;
/// The crease angle of the smooth normals, in degrees: lathed triangles that meet at more than
/// this keep a hard edge ([`corner_normals`]).
pub const CREASE_DEG: u32 = 40;
/// `cos(CREASE_DEG)`, as a fixed decimal (no `cos` at run time).
pub const CREASE_COS: f32 = 0.766_044;
/// Two corner normals closer than this (about 1.4°) belong to one facet ([`corner_normals`]).
const SAME_FACET_COS: f32 = 0.9997;

type V = [f32; 3];

fn v(p: [i32; 3]) -> V {
    [p[0] as f32, p[1] as f32, p[2] as f32]
}
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V, s: f32) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: V) -> V {
    let l = dot(a, a).sqrt();
    if l > 0.0 { mul(a, 1.0 / l) } else { a }
}

/// The unit normal of a triangle, from its integer corners.
pub fn unit_normal(t: &Tri) -> V {
    let n = t.normal();
    // i64 to f64 to f32: exact enough and the same everywhere.
    let f = [n[0] as f64, n[1] as f64, n[2] as f64];
    let l = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
    [(f[0] / l) as f32, (f[1] / l) as f32, (f[2] / l) as f32]
}

/// The normal at each corner of `tris` (one level in model space), three per triangle: flat for a
/// flat triangle, smoothed over the lathed triangles that share the corner within [`CREASE_DEG`]
/// for a lathed one. The sums run in triangle order, so the result is the same everywhere.
pub fn corner_normals(tris: &[Tri]) -> Vec<[V; 3]> {
    corner_normals_crease(tris, CREASE_COS)
}

/// [`corner_normals`] with another crease: lathed triangles whose normals are within `crease_cos` of each other are
/// smoothed together (the map props use a wide one so a clump of foliage lights as one rounded mass).
pub fn corner_normals_crease(tris: &[Tri], crease_cos: f32) -> Vec<[V; 3]> {
    let flat: Vec<V> = tris.iter().map(unit_normal).collect();
    let mut at: std::collections::BTreeMap<[i32; 3], Vec<usize>> = Default::default();
    for (i, t) in tris.iter().enumerate().filter(|(_, t)| t.lathed) {
        for p in t.v {
            at.entry(p).or_default().push(i);
        }
    }
    tris.iter()
        .enumerate()
        .map(|(i, t)| {
            if !t.lathed {
                return [flat[i]; 3];
            }
            t.v.map(|p| {
                // Each facet once: the two triangles of one quad lie in (almost) one plane, and
                // counting both would lean the normal towards the quad that is split at this
                // corner.
                let mut seen: Vec<V> = Vec::new();
                for &j in &at[&p] {
                    if dot(flat[i], flat[j]) >= crease_cos
                        && seen.iter().all(|s| dot(*s, flat[j]) < SAME_FACET_COS)
                    {
                        seen.push(flat[j]);
                    }
                }
                norm(seen.iter().fold([0.0; 3], |a, n| add(a, *n)))
            })
        })
        .collect()
}

/// Directions of the rays in the frame (tangent, bitangent, normal): `(t, b, n)` components.
/// Ring one at 30° from the normal, ring two at 65°; the values are fixed decimals.
const RAY_DIRS: [V; AO_RAYS] = {
    // cos/sin of 0, 45, ..., 315 degrees.
    const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const C: [f32; 8] = [1.0, H, 0.0, -H, -1.0, -H, 0.0, H];
    const S: [f32; 8] = [0.0, H, 1.0, H, 0.0, -H, -1.0, -H];
    let mut d = [[0.0, 0.0, 1.0]; AO_RAYS];
    let mut i = 0;
    while i < 8 {
        // 30 degrees: sin 0.5, cos 0.866; 65 degrees: sin 0.9063, cos 0.4226. Ring two is turned
        // by half a step so the rings interleave.
        d[1 + i] = [0.5 * C[i], 0.5 * S[i], 0.866];
        let j = (i + 1) % 8;
        d[9 + i] = [
            0.9063 * (C[i] + C[j]) * 0.5412,
            0.9063 * (S[i] + S[j]) * 0.5412,
            0.4226,
        ];
        i += 1;
    }
    d
};

struct Occluder {
    a: V,
    e1: V,
    e2: V,
    centre: V,
    radius: f32,
}

/// Whether the ray `o + t d` (`0 < t < reach`) hits the triangle (Möller–Trumbore).
fn hits(o: V, d: V, tri: &Occluder) -> bool {
    let to_centre = sub(tri.centre, o);
    let along = dot(to_centre, d);
    if along < -tri.radius || along > AO_REACH_MM + tri.radius {
        return false;
    }
    let off = sub(to_centre, mul(d, along));
    if dot(off, off) > tri.radius * tri.radius {
        return false;
    }
    let p = cross(d, tri.e2);
    let det = dot(tri.e1, p);
    if det.abs() < 1e-6 {
        return false;
    }
    let inv = 1.0 / det;
    let s = sub(o, tri.a);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = cross(s, tri.e1);
    let w = dot(d, q) * inv;
    if w < 0.0 || u + w > 1.0 {
        return false;
    }
    let t = dot(tri.e2, q) * inv;
    t > 1.0 && t < AO_REACH_MM
}

/// The material factor the GLB stores for a linear palette colour: a grey at the colour's
/// brightest channel over [`NOMINAL`], at least [`FACTOR_FLOOR`] and at most 1. The hue lives in the vertex colour, so edge wear
/// can lift a weak channel (desaturate) without leaving glTF's 0..1 range for `COLOR_0`.
pub fn factor(lin: [f32; 3]) -> [f32; 3] {
    let top = lin.iter().copied().fold(0.0_f32, f32::max);
    [(top / NOMINAL).clamp(FACTOR_FLOOR, 1.0); 3]
}

/// The vertex colour of every corner of `tris` (all the triangles of one level, in model space),
/// in the order of the triangles, three per triangle; `lin` is the linear colour of each material.
/// A plain open face gets [`NOMINAL`] times the factor: the palette colour.
pub fn bake(tris: &[Tri], lin: &[[f32; 3]]) -> Vec<[f32; 3]> {
    bake_team(tris, lin, None)
}

/// [`bake`] for a model whose material slot `team` is the player colour: the loader ignores the
/// vertex colour there, and such a triangle gets no grime and no dust (WP11.6p), so the bytes say
/// what the engine does.
pub fn bake_team(tris: &[Tri], lin: &[[f32; 3]], team: Option<u8>) -> Vec<[f32; 3]> {
    let occ: Vec<Occluder> = tris
        .iter()
        .map(|t| {
            let [a, b, c] = t.v.map(v);
            let centre = mul(add(add(a, b), c), 1.0 / 3.0);
            let radius = [a, b, c]
                .iter()
                .map(|p| {
                    let d = sub(*p, centre);
                    dot(d, d)
                })
                .fold(0.0_f32, f32::max)
                .sqrt();
            Occluder {
                a,
                e1: sub(b, a),
                e2: sub(c, a),
                centre,
                radius,
            }
        })
        .collect();
    let normals = corner_normals(tris);
    let mut out = Vec::with_capacity(tris.len() * 3);
    for (i, t) in tris.iter().enumerate() {
        let n = unit_normal(t);
        // A tangent frame from the normal (any perpendicular will do; it is fixed per face).
        let helper = if n[1].abs() < 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let tan = norm(cross(helper, n));
        let bit = cross(n, tan);
        let dirs: Vec<V> = RAY_DIRS
            .iter()
            .map(|r| norm(add(add(mul(tan, r[0]), mul(bit, r[1])), mul(n, r[2]))))
            .collect();
        let centre = occ[i].centre;
        // Only occluders that a ray from this face can reach within AO_REACH_MM (WP11.6c, speed):
        // a hit lies within the occluder's radius of its centre and the ray starts within this
        // face's radius (plus the 8 mm lift) of its centre, so the rest can never be hit. The
        // test is `any`, so leaving them out changes no result.
        let near: Vec<&Occluder> = occ
            .iter()
            .enumerate()
            .filter(|&(j, o)| {
                let reach = occ[i].radius + 8.0 + AO_REACH_MM + o.radius + 10.0;
                let d = sub(o.centre, centre);
                j != i && dot(d, d) <= reach * reach
            })
            .map(|(_, o)| o)
            .collect();
        let variation = if t.lathed {
            1.0
        } else {
            1.0 + VARIATION * (hash(i as u32) as f32 / 500.0 - 1.0)
        };
        let tone = f32::from(t.tone) / 1000.0;
        let highlight = |up: f32| {
            if up > HIGHLIGHT_MIN_UP && up < HIGHLIGHT_MAX_UP {
                1.0 + HIGHLIGHT
            } else {
                1.0
            }
        };
        // A bevel strip: no axis-aligned normal and narrow (a big slanted facet, such as a dome
        // segment, is not an edge and gets no wear), and not a segment of a turned surface.
        let [a, b, c] = t.v.map(v);
        let longest = [sub(b, a), sub(c, b), sub(a, c)]
            .iter()
            .map(|e| dot(*e, *e))
            .fold(0.0_f32, f32::max)
            .sqrt();
        let area2 = {
            let x = cross(sub(b, a), sub(c, a));
            dot(x, x).sqrt()
        };
        let narrow = longest > 0.0 && area2 / longest < WEAR_WIDTH_MM;
        let bevel = narrow && !t.lathed && n.iter().all(|c| c.abs() < HIGHLIGHT_MAX_UP);
        let worn = bevel && !hash(i as u32 ^ 0x55).is_multiple_of(3);
        let base = lin[usize::from(t.mat.0)];
        let fac = factor(base);
        let is_team = team == Some(t.mat.0);
        let dust = DUST_SRGB.map(linear);
        for (k, corner) in t.v.map(v).into_iter().enumerate() {
            let cn = normals[i][k];
            // Start a little inside the face and off it, so the ray does not hit its own edges.
            let o = add(add(corner, mul(sub(centre, corner), 0.12)), mul(n, 8.0));
            let blocked = dirs
                .iter()
                .filter(|&&d| near.iter().any(|tri| hits(o, d, tri)))
                .count();
            let share = (AO_GAIN * blocked as f32 / AO_RAYS as f32).min(1.0);
            let ao = 1.0 - AO_STRENGTH * share;
            let height = (corner[1] / GRIME_HEIGHT_MM).clamp(0.0, 1.0);
            let low = if is_team { 0.0 } else { 1.0 - height };
            let grime = 1.0 - GRIME * low;
            let down = 1.0 - DOWN * (-cn[1]).max(0.0);
            let s = ao * grime * down * variation * tone * highlight(cn[1]);
            let mut c = base.map(|b| b * s);
            if worn && blocked == 0 {
                // Lighter and less saturated: towards a grey of the luminance x 1.12 + 0.01, half tinted.
                let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                let grey = lum * WEAR_GREY_GAIN + WEAR_GREY_LIFT;
                c = [0, 1, 2].map(|k| {
                    let target = (1.0 - WEAR_TINT) * grey + WEAR_TINT * c[k] * WEAR_GREY_GAIN;
                    c[k] + WEAR * (target - c[k])
                });
            }
            if low > 0.0 {
                // Towards the dust colour, lit like the face (the occlusion and the downward term).
                let t = DUST * low;
                c = [0, 1, 2].map(|k| c[k] * (1.0 - t) + dust[k] * ao * down * t);
            }
            out.push([0, 1, 2].map(|k| {
                let q = if fac[k] > 0.0 { c[k] / fac[k] } else { 1.0 };
                (q.clamp(0.0, 1.0) * 255.0).round() / 255.0
            }));
        }
    }
    out
}

/// 0..=999 from a fixed integer hash.
fn hash(i: u32) -> u32 {
    let mut x = i.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    x % 1000
}
