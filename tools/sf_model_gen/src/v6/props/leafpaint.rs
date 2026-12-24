//! The pictures on the leaf cards (WP11.12o round 3): a cut-out leaf cluster (the oak, the sapling, the hedge; green or
//! dry) or a needle spray (the pine), painted into square cells at the top of a foliage prop's atlas, and the numbers of
//! the cards in the GLB (the cutoff, the sway weight and the baked shade of `COLOR_0`). Every number is in the `cards`
//! part of `assets/design/props_paint_v6.ron` ([`Cards`]). Integer arithmetic, so the bytes are the same everywhere.
//!
//! The twig of every picture starts at the left edge (`u` = 0, the root of the card, see `cards.rs`) and grows to the
//! right. Texels outside the leaves have alpha 0 and the leaves' mean colour, spread out from the leaves, so filtering and
//! mips never pull a dark fringe in (`docs/rules/foliage_look.md`, "Atlas").

use serde::Deserialize;

use crate::kit::{cos64, scale, sin64};

use super::cards::VARIANTS;
use super::geo::hm;

type Rgb = [u8; 3];

/// A leaf cluster: `count` leaves in an ellipse round the end of a twig.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cluster {
    pub dark: Rgb,
    pub light: Rgb,
    pub twig: Rgb,
    pub count: u32,
    /// Leaf length and width, per mille of the cell side and of the length.
    pub len: i32,
    pub wide: i32,
    /// Lobes along a leaf and how deep they cut (per mille of the half width).
    pub lobes: i32,
    pub lobe_depth: i32,
    /// The ellipse the leaves sit in, per mille of the free cell side: along the twig and across.
    pub spread_u: i32,
    pub spread_v: i32,
    /// Where the middle of the ellipse lies along the twig, per mille of the free cell side, and how far the leaves are
    /// pushed from the ellipse towards its box (0: the ellipse, 1000: the box).
    pub centre: i32,
    pub square: i32,
    /// How deep bays cut into the outline, per mille of the radius, so that the picture is no round disc (0: none).
    pub ragged: i32,
    /// How dark the first (rearmost) leaf is, per mille (the last is 1000).
    pub back: i32,
    /// Side twigs off the main twig.
    pub twigs: u32,
}

/// A needle spray: a drooping twig with side twigs, needles on both sides.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spray {
    pub dark: Rgb,
    pub light: Rgb,
    pub twig: Rgb,
    /// How far the twig droops at its tip, per mille of the cell side.
    pub droop: i32,
    pub twigs: u32,
    /// The side twigs: where the first starts and over what length of the twig they are spread, how long the first is
    /// and how much shorter the last (per mille of the free cell side), and how they point (tenths of their length
    /// along the twig and across it).
    pub twig_from: i32,
    pub twig_run: i32,
    pub twig_len: i32,
    pub twig_taper: i32,
    pub twig_along: i32,
    pub twig_across: i32,
    /// Needle length (per mille of the cell side), the step between needles along a twig (texels), the angle off the
    /// twig (sixty-fourths of a turn).
    pub needle_len: i32,
    pub step: i32,
    pub angle: i32,
    /// How dark the needles under the twig are, per mille.
    pub under: i32,
}

/// The sway of one kind of model (`COLOR_0` alpha, per mille): a card from `card_root` at its root to `card_tip` at its
/// tip; any other triangle (trunk, boughs, cores) `wood_max` times a ramp from `r_from` to `r_to` mm away from the
/// tree's axis times a ramp from `y_from` to `y_to` mm up (so the trunk is 0).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sway {
    pub stem: String,
    pub card_root: i32,
    pub card_tip: i32,
    pub wood_max: i32,
    pub r_from: i32,
    pub r_to: i32,
    pub y_from: i32,
    pub y_to: i32,
}

/// How the cards of one kind of model take the light (WP11.20w-1), at every level, so that the levels look alike.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FullLook {
    pub stem: String,
    /// The shade of a card at level 0, 1 and 2, per mille (`COLOR_0`, at most 1 in all).
    pub shade: [i32; 3],
    /// The shade of a card corner at the centre of the crown and at the bottom of the crown (per mille; the outside top
    /// is 1000).
    pub inner: i32,
    pub low: i32,
    /// The shade of the second half of the full pictures, the undersides of the clumps, per mille.
    pub under: i32,
    /// The share of dry leaves in the picture, per mille of the share of dry cards at level 0.
    pub dry: i32,
    /// The normal of a corner of a card is that of the crown, not of the card: upright, and per mille of it...
    /// `out`: away from the middle of the crown, per axis (1000 where the crown is widest);
    pub out: [i32; 3],
    /// `clump`: away from the middle of the card;
    pub clump: i32,
    /// `flat`: along the card's own normal, on the side that looks out of the crown.
    pub flat: i32,
}

/// The pictures of level 1 and 2 and their looks.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FullCards {
    pub leaf: Cluster,
    pub needle: Spray,
    /// The first row whose stem matches (a trailing `*` matches the start) counts.
    pub looks: Vec<FullLook>,
}

fn stem_matches(pattern: &str, stem: &str) -> bool {
    pattern
        .strip_suffix('*')
        .map_or(pattern == stem, |p| stem.starts_with(p))
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cards {
    /// Cells across the top of the image; each is `side / cells` square.
    pub cells: u32,
    /// Texels round a picture kept free (transparent) and the inset of a card's corners in its cell.
    pub pad: u32,
    pub inset: u32,
    /// The material's `alphaCutoff`, per mille.
    pub cutoff: i32,
    pub leaf: Cluster,
    pub dry: Cluster,
    pub needle: Spray,
    pub full: FullCards,
    /// The first row whose stem matches (a trailing `*` matches the start) counts.
    pub sway: Vec<Sway>,
}

impl Cards {
    /// Check the numbers.
    ///
    /// # Errors
    /// Text naming what is wrong.
    pub fn check(&self) -> Result<(), String> {
        if !matches!(self.cells, 2 | 4 | 8) {
            return Err("cards.cells must be 2, 4 or 8".into());
        }
        if self.inset == 0 || self.inset > self.pad {
            return Err("cards.inset must be 1 to pad".into());
        }
        if !(50..=950).contains(&self.cutoff) {
            return Err(
                "cards.cutoff must be 50 to 950 (foliage_look.ron allows 0.05 to 0.95)".into(),
            );
        }
        for c in [&self.leaf, &self.dry, &self.full.leaf] {
            if c.count == 0 || c.len <= 0 || c.wide <= 0 || !(0..=1000).contains(&c.back) {
                return Err(
                    "cards: a cluster needs leaves, a length, a width and back 0 to 1000".into(),
                );
            }
        }
        for c in [&self.leaf, &self.dry, &self.full.leaf] {
            if !(0..=1000).contains(&c.centre)
                || !(0..=1000).contains(&c.square)
                || !(0..=900).contains(&c.ragged)
            {
                return Err(
                    "cards: the centre and square of a cluster must be 0 to 1000, ragged 0 to 900"
                        .into(),
                );
            }
        }
        for n in [&self.needle, &self.full.needle] {
            if n.step <= 0 || n.needle_len <= 0 {
                return Err("cards.needle: step and needle_len above 0".into());
            }
        }
        for l in &self.full.looks {
            let ok = l.shade.iter().all(|s| (1..=2000).contains(s))
                && (0..=1000).contains(&l.low)
                && (0..=1000).contains(&l.inner)
                && (0..=1000).contains(&l.under)
                && (0..=2000).contains(&l.dry)
                && [l.clump, l.flat]
                    .iter()
                    .chain(&l.out)
                    .all(|b| (0..=5000).contains(b));
            if !ok {
                return Err(format!(
                    "cards.full.looks `{}`: shade 1 to 2000, inner, low and under 0 to 1000, dry 0 to 2000, out, clump and flat 0 to 5000",
                    l.stem
                ));
            }
        }
        for s in &self.sway {
            for v in [s.card_root, s.card_tip, s.wood_max] {
                if !(0..=1000).contains(&v) {
                    return Err(format!(
                        "cards.sway `{}`: weights must be 0 to 1000",
                        s.stem
                    ));
                }
            }
        }
        Ok(())
    }

    /// The sway row of a stem.
    pub fn sway_of(&self, stem: &str) -> Option<&Sway> {
        self.sway.iter().find(|s| stem_matches(&s.stem, stem))
    }

    /// The look of the cards of a stem.
    pub fn full_look_of(&self, stem: &str) -> Option<&FullLook> {
        self.full.looks.iter().find(|l| stem_matches(&l.stem, stem))
    }
}

/// Which picture a card kind shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind {
    Leaf,
    Dry,
    Needle,
}

/// A square RGBA picture.
struct Canvas {
    side: i32,
    px: Vec<[i32; 4]>,
}

impl Canvas {
    fn new(side: i32) -> Self {
        Self {
            side,
            px: vec![[0; 4]; (side * side) as usize],
        }
    }

    fn put(&mut self, x: i32, y: i32, c: [i32; 3], a: i32) {
        if x < 0 || y < 0 || x >= self.side || y >= self.side {
            return;
        }
        let p = &mut self.px[(y * self.side + x) as usize];
        if a >= p[3] || a == 255 {
            *p = [c[0], c[1], c[2], a.max(p[3])];
        }
    }

    /// A line `w` texels thick (as a row of discs), the colour going from `c0` to `c1`; in sixteenths of a texel.
    fn line(&mut self, p0: [i32; 2], p1: [i32; 2], w16: i32, c0: [i32; 3], c1: [i32; 3]) {
        let d = [p1[0] - p0[0], p1[1] - p0[1]];
        let len = isqrt(i64::from(d[0]).pow(2) + i64::from(d[1]).pow(2)) / 16;
        let n = len.max(1);
        let r = (w16 / 2).max(8);
        for k in 0..=n {
            let x = p0[0] + d[0] * k / n;
            let y = p0[1] + d[1] * k / n;
            let c = mix(c0, c1, k * 1000 / n);
            let (x0, x1) = ((x - r) >> 4, (x + r) >> 4);
            let (y0, y1) = ((y - r) >> 4, (y + r) >> 4);
            for py in y0..=y1 {
                for px in x0..=x1 {
                    let dx = px * 16 + 8 - x;
                    let dy = py * 16 + 8 - y;
                    if dx * dx + dy * dy <= r * r + 32 {
                        self.put(px, py, c, 255);
                    }
                }
            }
        }
    }
}

fn mix(a: [i32; 3], b: [i32; 3], t: i32) -> [i32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t.clamp(0, 1000) / 1000)
}

fn mul(a: [i32; 3], f: i32) -> [i32; 3] {
    a.map(|c| c * f / 1000)
}

fn rgb(c: Rgb) -> [i32; 3] {
    c.map(i32::from)
}

fn isqrt(v: i64) -> i32 {
    crate::paint::charts::isqrt(i128::from(v.max(0))) as i32
}

/// How many random radii the outline of a [`Cluster::ragged`] picture runs through.
const BAYS: i32 = 9;

/// A leaf cluster in a cell of `side` texels; of a thousand leaves, `dry.0` have the colours of the cluster `dry.1`.
fn cluster(cv: &mut Canvas, k: &Cluster, dry: (i32, &Cluster), pad: i32, seed: u32) {
    let s = cv.side;
    let free = s - 2 * pad;
    // In sixteenths of a texel.
    let base = [pad * 16, s * 8];
    let centre = [(pad + free * k.centre / 1000) * 16, s * 8];
    let (rx, ry) = (free * k.spread_u / 2, free * k.spread_v / 2); // sixteenths: free*spread/1000*16/2*... see below
    let (rx, ry) = (rx * 16 / 1000, ry * 16 / 1000);
    let tw = (s * 16 / 90).max(16);
    let twig = rgb(k.twig);
    // The main twig and side twigs.
    let tip = [centre[0] + rx * 6 / 10, centre[1]];
    cv.line(base, tip, tw, mul(twig, 800), twig);
    let mut ends = Vec::new();
    for t in 0..k.twigs {
        let along = 250 + hm(seed + 1, t) * 600 / 1000;
        let from = [base[0] + (tip[0] - base[0]) * along / 1000, base[1]];
        let side = if t % 2 == 0 { 1 } else { -1 };
        let to = [
            from[0] + rx * (300 + hm(seed + 2, t) * 400 / 1000) / 1000,
            from[1] + side * ry * (500 + hm(seed + 3, t) * 400 / 1000) / 1000,
        ];
        cv.line(from, to, tw * 3 / 4, mul(twig, 850), twig);
        ends.push(to);
    }
    ends.push(tip);
    // The leaves, rearmost first.
    let n = k.count as i32;
    for i in 0..k.count {
        let a = hm(seed + 10, i) * 64 / 1000;
        let rr = isqrt(i64::from(hm(seed + 11, i)) * 1000);
        // Pushed out towards the box of the ellipse by the larger of the two shares of the direction.
        let larger = cos64(a).abs().max(sin64(a).abs());
        let push = 1000 + (16384 * 1000 / larger - 1000) * k.square / 1000;
        // Bays in the outline: its radius goes from one of `BAYS` random values round the picture to the next.
        let push = if k.ragged > 0 {
            let (bay, part) = (a * BAYS / 64, a * BAYS % 64);
            let cut = |b: i32| hm(seed + 20, (b % BAYS) as u32) * k.ragged / 1000;
            push * (1000 - cut(bay) + (cut(bay) - cut(bay + 1)) * part / 64) / 1000
        } else {
            push
        };
        let p = [
            centre[0] + scale(rx, cos64(a)) * rr / 1000 * push / 1000,
            centre[1] + scale(ry, sin64(a)) * rr / 1000 * push / 1000,
        ];
        // Each leaf hangs from the nearest twig end, pointing away from it.
        let from = *ends
            .iter()
            .min_by_key(|e| (i64::from(e[0] - p[0])).pow(2) + (i64::from(e[1] - p[1])).pow(2))
            .expect("a twig");
        let mut dir = [p[0] - from[0] + 16, p[1] - from[1]];
        let dl = isqrt(i64::from(dir[0]).pow(2) + i64::from(dir[1]).pow(2)).max(1);
        dir = [dir[0] * 1024 / dl, dir[1] * 1024 / dl];
        let turn = (hm(seed + 12, i) - 500) * 8 / 1000;
        let (c, sn) = (cos64(turn), sin64(turn));
        let dir = [
            scale(dir[0], c) - scale(dir[1], sn),
            scale(dir[0], sn) + scale(dir[1], c),
        ];
        let len = s * 16 * k.len / 1000 * (800 + hm(seed + 13, i) * 400 / 1000) / 1000;
        let hw = len * k.wide / 2000;
        // The leaf starts a little before the point, so it covers the point.
        let start = [p[0] - dir[0] * len / 3072, p[1] - dir[1] * len / 3072];
        let depth = k.back + (1000 - k.back) * i as i32 / n.max(1);
        let of = if hm(seed + 15, i) < dry.0 { dry.1 } else { k };
        let tone = mix(rgb(of.dark), rgb(of.light), hm(seed + 14, i));
        let x0 = (start[0].min(start[0] + dir[0] * len / 1024) - hw) >> 4;
        let x1 = (start[0].max(start[0] + dir[0] * len / 1024) + hw) >> 4;
        let y0 = (start[1].min(start[1] + dir[1] * len / 1024) - hw) >> 4;
        let y1 = (start[1].max(start[1] + dir[1] * len / 1024) + hw) >> 4;
        for py in y0 - 1..=y1 + 1 {
            for px in x0 - 1..=x1 + 1 {
                let (dx, dy) = (px * 16 + 8 - start[0], py * 16 + 8 - start[1]);
                let along = (dx * dir[0] + dy * dir[1]) / 1024;
                let across = (dy * dir[0] - dx * dir[1]) / 1024;
                if along < 0 || along > len {
                    continue;
                }
                let shape = (4 * i64::from(along) * i64::from(len - along) * 1000
                    / (i64::from(len).pow(2)).max(1)) as i32;
                let lobe = sin64(along * k.lobes * 32 / len.max(1)).abs();
                let lobe = 1000 - k.lobe_depth * lobe / 16384;
                let half = hw * shape / 1000 * lobe / 1000;
                let off = across.abs();
                if off > half {
                    continue;
                }
                let mut col = mul(tone, depth);
                if across < 0 {
                    col = mul(col, 1080);
                }
                if off * 10 < hw && along < len * 9 / 10 {
                    col = mul(col, 820);
                }
                let a = if off * 16 > (half - 16) * 16 {
                    150
                } else {
                    255
                };
                cv.put(px, py, col, a);
            }
        }
    }
}

/// A needle spray in a cell of `side` texels.
fn needles(cv: &mut Canvas, k: &Spray, pad: i32, seed: u32) {
    let s = cv.side;
    let free = s - 2 * pad;
    let droop = free * k.droop / 1000;
    let at = |x: i32| -> [i32; 2] {
        // The twig: from the left middle to the right, sagging as a parabola.
        let t = x - pad;
        let y = s / 2 - droop / 3 + droop * t * t / (free * free).max(1);
        [x * 16, y * 16]
    };
    let (dark, light, twig) = (rgb(k.dark), rgb(k.light), rgb(k.twig));
    let tw = (s * 16 / 100).max(16);
    let step = k.step.max(1);
    let nl = s * 16 * k.needle_len / 1000;
    // Twigs: the main one and side twigs off it, as polylines.
    let mut twigs: Vec<Vec<[i32; 2]>> =
        vec![(pad..=s - pad).step_by(step as usize).map(at).collect()];
    for t in 0..k.twigs {
        let x = pad
            + free * (k.twig_from + k.twig_run * t as i32 / k.twigs.max(1) as i32) / 1000
            + hm(seed, t) * free / 12000;
        let from = at(x);
        let side = if t % 2 == 0 { 1 } else { -1 };
        let len = free * (k.twig_len - k.twig_taper * t as i32 / k.twigs.max(1) as i32) / 1000;
        let to = [
            from[0] + len * 16 * k.twig_along / 10,
            from[1] + side * len * 16 * k.twig_across / 10 + len * 16 / 6,
        ];
        let pts = (0..=8)
            .map(|q| {
                [
                    from[0] + (to[0] - from[0]) * q / 8,
                    from[1] + (to[1] - from[1]) * q / 8,
                ]
            })
            .collect();
        twigs.push(pts);
    }
    for (ti, pts) in twigs.iter().enumerate() {
        let w = if ti == 0 { tw } else { tw * 2 / 3 };
        for q in 1..pts.len() {
            cv.line(pts[q - 1], pts[q], w, mul(twig, 900), twig);
        }
    }
    // Needles, from the base of each twig out, on both sides, shorter towards the tips.
    let mut i = 0u32;
    for (ti, pts) in twigs.iter().enumerate() {
        let total = pts.len().max(2) - 1;
        for q in 0..pts.len() - 1 {
            let (p0, p1) = (pts[q], pts[q + 1]);
            let d = [p1[0] - p0[0], p1[1] - p0[1]];
            let dl = isqrt(i64::from(d[0]).pow(2) + i64::from(d[1]).pow(2)).max(1);
            let dir = [d[0] * 1024 / dl, d[1] * 1024 / dl];
            let sub = (dl / 16 / step).max(1);
            for m in 0..sub {
                let base = [p0[0] + d[0] * m / sub, p0[1] + d[1] * m / sub];
                let prog = (q as i32 * 1000 + m * 1000 / sub) / total as i32;
                let len =
                    nl * (1000 - prog * 45 / 100) / 1000 * if ti == 0 { 1000 } else { 800 } / 1000;
                for side in [-1, 1] {
                    i += 1;
                    let a = side * (k.angle + (hm(seed + 5, i) - 500) * 4 / 1000);
                    let (c, sn) = (cos64(a), sin64(a));
                    let nd = [
                        scale(dir[0], c) - scale(dir[1], sn),
                        scale(dir[0], sn) + scale(dir[1], c),
                    ];
                    let l = len * (750 + hm(seed + 6, i) * 500 / 1000) / 1000;
                    let tip = [base[0] + nd[0] * l / 1024, base[1] + nd[1] * l / 1024];
                    let mut tone = mix(dark, light, hm(seed + 7, i) * 6 / 10 + 200);
                    if tip[1] > base[1] + 16 {
                        tone = mul(tone, k.under);
                    }
                    cv.line(base, tip, 22, mul(tone, 760), mix(tone, light, 350));
                }
            }
        }
    }
}

/// The picture of `kind`, variant `variant`, in a cell of `side` texels: RGBA rows, alpha 0 off the leaves, the colour
/// there spread from the leaves.
pub fn picture(kind: CardKind, variant: u8, side: u32, c: &Cards) -> Vec<[u8; 4]> {
    let mut cv = Canvas::new(side as i32);
    let seed = 9000 + u32::from(variant) * 131;
    let pad = c.pad as i32;
    match kind {
        CardKind::Leaf => cluster(&mut cv, &c.leaf, (0, &c.dry), pad, seed),
        CardKind::Dry => cluster(&mut cv, &c.dry, (0, &c.dry), pad, seed + 7),
        CardKind::Needle => needles(&mut cv, &c.needle, pad, seed + 13),
    }
    finish(cv, pad)
}

/// The full picture `variant` (0 to 7) of level 1 and 2, as [`picture`]: leaves, `dry` of a thousand of them dry, or
/// needles.
pub fn full_picture(kind: CardKind, variant: u8, side: u32, c: &Cards, dry: i32) -> Vec<[u8; 4]> {
    let mut cv = Canvas::new(side as i32);
    let seed = 9000 + u32::from(VARIANTS + variant) * 131;
    let pad = c.pad as i32;
    match kind {
        CardKind::Leaf | CardKind::Dry => {
            cluster(&mut cv, &c.full.leaf, (dry, &c.dry), pad, seed);
        }
        CardKind::Needle => needles(&mut cv, &c.full.needle, pad, seed + 13),
    }
    finish(cv, pad)
}

/// The canvas as texels: a free border, and under alpha 0 the leaves' own colour.
fn finish(mut cv: Canvas, pad: i32) -> Vec<[u8; 4]> {
    let s = cv.side;
    // Keep the border free: a card's edge must sample no leaf (texels outside the island are another picture).
    for y in 0..s {
        for x in 0..s {
            if x < pad || y < pad || x >= s - pad || y >= s - pad {
                cv.px[(y * s + x) as usize][3] = 0;
            }
        }
    }
    // The colour under alpha 0: the mean leaf colour, then the leaves' own colour spread outwards.
    let on: Vec<usize> = (0..cv.px.len()).filter(|&i| cv.px[i][3] > 0).collect();
    let n = on.len().max(1) as i32;
    let mean = [0, 1, 2].map(|k| on.iter().map(|&i| cv.px[i][k]).sum::<i32>() / n);
    let mut reached: Vec<bool> = cv.px.iter().map(|p| p[3] > 0).collect();
    for p in cv.px.iter_mut().filter(|p| p[3] == 0) {
        p[0..3].copy_from_slice(&mean);
    }
    for _ in 0..pad.max(2) {
        let mut next = cv.px.clone();
        let mut next_r = reached.clone();
        for y in 0..s {
            for x in 0..s {
                let i = (y * s + x) as usize;
                if reached[i] {
                    continue;
                }
                let (mut acc, mut k) = ([0; 3], 0);
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= s || ny >= s {
                        continue;
                    }
                    let j = (ny * s + nx) as usize;
                    if reached[j] {
                        for (a, c) in acc.iter_mut().zip(cv.px[j]) {
                            *a += c;
                        }
                        k += 1;
                    }
                }
                if k > 0 {
                    for q in 0..3 {
                        next[i][q] = acc[q] / k;
                    }
                    next_r[i] = true;
                }
            }
        }
        cv.px = next;
        reached = next_r;
    }
    cv.px
        .iter()
        .map(|p| {
            [
                p[0].clamp(0, 255) as u8,
                p[1].clamp(0, 255) as u8,
                p[2].clamp(0, 255) as u8,
                p[3].clamp(0, 255) as u8,
            ]
        })
        .collect()
}
