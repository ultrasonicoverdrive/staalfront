//! Leaf cards of the v6 trees and hedges (WP11.12o round 3): flat quads that the painter fills with a cut-out picture of
//! a leaf cluster or a needle spray (`paint.rs`, the cells at the top of the atlas), drawn by the cutout pipeline of
//! WP11.11g (`docs/rules/foliage_look.md`).
//!
//! A card is two triangles of a card material (`card_leaf`, `card_dry`, `card_needle`). The painter needs to know
//! which corner is which, so the card's triangles carry it in their tone: `CARD_TONE + variant * 2 + half` (a painted
//! model never uses the tone for shading). Corner order: `a` root side, `b` tip side, `c` tip other side, `d` root other
//! side; half 0 is `(a, b, c)`, half 1 is `(a, c, d)`. The texture's `u` runs from the root (0) to the tip (1), so the
//! sway weight grows along `u` and the twig of the picture starts at its left edge.

use crate::kit::{Mat, Mesh, P, Tone, Tri, cos64, scale, sin64};

use super::geo::hm;

/// The tone of the first card triangle; see the module text.
pub const CARD_TONE: Tone = 5000;
/// How many pictures (variants) a card kind has in the atlas.
pub const VARIANTS: u8 = 4;

/// Whether a triangle is half of a leaf card, and then `(variant, half)`.
pub fn card_of(tone: Tone) -> Option<(u8, u8)> {
    let k = tone.checked_sub(CARD_TONE)?;
    (k < u16::from(VARIANTS) * 2).then_some(((k / 2) as u8, (k % 2) as u8))
}

/// The texture coordinates `(u, v)` of the three corners of half `half` (0..1, before the cell is placed).
pub fn corner_uv(half: u8) -> [[i32; 2]; 3] {
    if half == 0 {
        [[0, 1], [1, 1], [1, 0]]
    } else {
        [[0, 1], [1, 0], [0, 0]]
    }
}

fn add(a: P, b: [i64; 3]) -> P {
    [0, 1, 2].map(|k| a[k] + b[k] as i32)
}

fn neg(v: [i64; 3]) -> [i64; 3] {
    v.map(|c| -c)
}

/// `v` scaled to length `len`.
pub fn unit(v: [i64; 3], len: i64) -> [i64; 3] {
    let l2: i128 = v.iter().map(|&c| i128::from(c) * i128::from(c)).sum();
    let l = crate::paint::charts::isqrt(l2) as i64;
    if l == 0 {
        return [0, len, 0];
    }
    v.map(|c| c * len / l)
}

fn cross(a: [i64; 3], b: [i64; 3]) -> [i64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// One card from `root` to `tip`, `side` the half width (a vector across the card).
pub fn quad(m: &mut Mesh, mat: Mat, root: P, tip: P, side: [i64; 3], variant: u8) {
    let along = [0, 1, 2].map(|k| i64::from(tip[k]) - i64::from(root[k]));
    if cross(along, side) == [0, 0, 0] {
        return;
    }
    let a = add(root, neg(side));
    let b = add(tip, neg(side));
    let c = add(tip, side);
    let d = add(root, side);
    let tone = CARD_TONE + u16::from(variant % VARIANTS) * 2;
    m.tris.push(Tri {
        v: [a, b, c],
        mat,
        tone,
        lathed: false,
    });
    m.tris.push(Tri {
        v: [a, c, d],
        mat,
        tone: tone + 1,
        lathed: false,
    });
}

/// A spray of crossed cards round one branch: the branch runs through `centre` along `out` (any length), `n` cards are
/// turned about it by equal steps (plus a jitter of `seed`), each `half_len` long on either side of the centre and
/// `half_wide` wide. `stretch` (per mille per axis) squeezes the cards into an ellipsoid. `mat_of(k)` is the material
/// of card `k`.
#[allow(clippy::too_many_arguments)]
pub fn spray(
    m: &mut Mesh,
    centre: P,
    out: [i64; 3],
    n: u32,
    half_len: i32,
    half_wide: i32,
    stretch: [i32; 3],
    seed: u32,
    mat_of: &dyn Fn(u32) -> Mat,
) {
    const U: i64 = 16384;
    let a = unit(out, U);
    let mut p1 = cross(a, [0, U, 0]);
    if p1.iter().all(|c| c.abs() < U / 16) {
        p1 = [U, 0, 0];
    }
    let p1 = unit(p1, U);
    let p2 = unit(cross(a, p1), U);
    let squeeze =
        |v: [i64; 3]| -> [i64; 3] { [0, 1, 2].map(|k| v[k] * i64::from(stretch[k]) / 1000) };
    let len = squeeze(a.map(|c| c * i64::from(half_len) / U));
    let root = add(centre, neg(len));
    let tip = add(centre, len);
    for k in 0..n {
        let turn = (k * 32 / n.max(1)) as i32 + (hm(seed, k) - 500) * 6 / 1000;
        let (cs, sn) = (cos64(turn), sin64(turn));
        let dir = [0, 1, 2]
            .map(|i| i64::from(scale(p1[i] as i32, cs)) + i64::from(scale(p2[i] as i32, sn)));
        let side = squeeze(dir.map(|c| c * i64::from(half_wide) / U));
        // Each card a little off the centre so the cards of a spray do not all cross in one line.
        let shift =
            [0, 1, 2].map(|i| i64::from((hm(seed + 7, k * 3 + i as u32) - 500) * half_wide / 4000));
        let variant = (hm(seed + 3, k) % i32::from(VARIANTS)) as u8;
        quad(
            m,
            mat_of(k),
            add(root, shift),
            add(tip, shift),
            side,
            variant,
        );
    }
}

/// The direction a branch grows from the axis of its tree to a clump at offset `off` (from the tree's axis), raised
/// by `rise` sixty-fourths of a turn; straight up turned to a direction of `seed` when the clump sits on the axis.
pub fn outward(off: [i32; 3], rise: i32, seed: u32) -> [i64; 3] {
    let mut h = [i64::from(off[0]), 0, i64::from(off[2])];
    if h[0].abs() + h[2].abs() < 200 {
        let k = hm(seed, 99) * 64 / 1000;
        h = [i64::from(cos64(k)), 0, i64::from(sin64(k))];
    }
    let h = unit(h, 16384);
    let (c, s) = (i64::from(cos64(rise)), i64::from(sin64(rise)));
    [h[0] * c / 16384, s, h[2] * c / 16384]
}
