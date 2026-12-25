//! The small signs of the HUD (WP11.17m-2): a bolt, coins, a clock, a helmet and so on, and the ring
//! under a selected unit. Each is a drawing of our own in code, turned into coverage at the size it is drawn
//! at and kept in the atlas, so a sign is one sharp quad of the UI's one draw call in any colour.
//!
//! They are line drawings of one width ([`HALF`]) that fill their square about equally (WP11.17n). Only what
//! would blur into a grey spot as a line at 12 to 14 pixels is filled: the bolt, the coins, the star, the
//! warning and the helmet.

use std::collections::HashMap;

use crate::atlas::{Atlas, AtlasRect};
use crate::color::Color;
use crate::draw::Texture;
use crate::layout::Rect;
use crate::ui::Ui;

/// A sign. It stands in a square.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sign {
    Bolt,
    Coins,
    /// The coins struck out: not enough of them.
    NoCoins,
    Clock,
    People,
    Star,
    Warning,
    Soldier,
    Vehicle,
    Vessel,
    Structure,
    /// The marks of the map: a square, a triangle, a dot and a diamond.
    Marks,
    /// The rail of the deck (WP11.17m-5): repair, sell, and a factory that goes on by itself.
    Spanner,
    Tag,
    Loop,
    /// The orders of units: a sight, a stop board, four corners round a spot, a shield, arrows apart, and a
    /// burst with a point of aim.
    Attack,
    Stop,
    Hold,
    Guard,
    Scatter,
    Fire,
    /// The orders of a factory: the rally flag, one more, the next kind, and one less.
    Rally,
    Add,
    Next,
    Cancel,
    /// An objective that is open and one that is done ([`Sign::Cancel`] = failed), and a list that opens or
    /// folds (WP12.8-8).
    Open,
    Done,
    Unfold,
    Fold,
}

/// The side of the square the outlines are drawn on.
const GRID: f32 = 24.0;
/// Samples a side of a pixel is tested at.
const SAMPLES: usize = 6;

/// Half the width of a line, in units of that square: 2.1 of 24, so 1.3 pixels in a sign of 15.
const HALF: f32 = 1.05;

/// One outline and whether it adds to what was drawn before it or is cut out of it.
#[derive(Clone)]
struct Part {
    points: Vec<[f32; 2]>,
    cut: bool,
}

fn add(points: &[[f32; 2]]) -> Part {
    Part {
        points: points.to_vec(),
        cut: false,
    }
}

fn cut(part: Part) -> Part {
    Part { cut: true, ..part }
}

fn bar(x0: f32, y0: f32, x1: f32, y1: f32) -> Part {
    add(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

/// The part of an ellipse from `from` to `to` turns (0 = right, a quarter = down).
fn arc(c: [f32; 2], r: [f32; 2], from: f32, to: f32) -> Vec<[f32; 2]> {
    const STEPS: usize = 40;
    (0..=STEPS)
        .map(|i| {
            let a = std::f32::consts::TAU * (from + (to - from) * i as f32 / STEPS as f32);
            [c[0] + r[0] * a.cos(), c[1] + r[1] * a.sin()]
        })
        .collect()
}

fn disc(x: f32, y: f32, r: f32) -> Part {
    add(&arc([x, y], [r, r], 0.0, 1.0))
}

/// A straight stroke from `a` to `b`.
fn stroke(a: [f32; 2], b: [f32; 2]) -> Part {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let k = HALF / dx.hypot(dy);
    let (nx, ny) = (-dy * k, dx * k);
    add(&[
        [a[0] + nx, a[1] + ny],
        [b[0] + nx, b[1] + ny],
        [b[0] - nx, b[1] - ny],
        [a[0] - nx, a[1] - ny],
    ])
}

/// The round end of a line, as wide as the line.
fn joint([x, y]: [f32; 2]) -> Part {
    const CORNERS: usize = 12;
    let at = |i: usize| {
        let a = std::f32::consts::TAU * i as f32 / CORNERS as f32;
        [x + HALF * a.cos(), y + HALF * a.sin()]
    };
    add(&(0..CORNERS).map(at).collect::<Vec<_>>())
}

/// A line through `points` with round ends and corners.
fn line(points: &[[f32; 2]]) -> Vec<Part> {
    let strokes = points.windows(2).map(|w| stroke(w[0], w[1]));
    points.iter().map(|&p| joint(p)).chain(strokes).collect()
}

/// [`line`], from its last point back to the first.
fn closed(points: &[[f32; 2]]) -> Vec<Part> {
    let mut parts = line(points);
    parts.push(stroke(points[points.len() - 1], points[0]));
    parts
}

/// A line along a part of an ellipse, `from` to `to` turns, with round ends.
fn bow(c: [f32; 2], r: [f32; 2], from: f32, to: f32) -> Vec<Part> {
    let mut band = arc(c, [r[0] + HALF, r[1] + HALF], from, to);
    band.extend(arc(c, [r[0] - HALF, r[1] - HALF], to, from));
    let end = |t: f32| {
        let (sin, cos) = (std::f32::consts::TAU * t).sin_cos();
        joint([c[0] + r[0] * cos, c[1] + r[1] * sin])
    };
    vec![add(&band), end(from), end(to)]
}

fn ring(x: f32, y: f32, r: f32) -> Vec<Part> {
    bow([x, y], [r, r], 0.0, 1.0)
}

/// Half of the loop: a bent line with an arrow at its end, clockwise from `from` to `to` turns.
fn turn(from: f32, to: f32) -> Vec<Part> {
    let c = [12.0, 12.0];
    let mut parts = bow(c, [7.6, 7.6], from, to);
    let (sin, cos) = (std::f32::consts::TAU * to).sin_cos();
    let at = |out: f32, on: f32| {
        let r = 7.6 + out;
        [c[0] + r * cos - on * sin, c[1] + r * sin + on * cos]
    };
    parts.push(add(&[at(3.9, -0.4), at(0.0, 5.4), at(-3.9, -0.4)]));
    parts
}

/// A burst: long points along the diagonals and short ones between them, so it is no sight ([`Sign::Attack`]).
fn burst() -> Vec<[f32; 2]> {
    let point = |i: usize| {
        let r = match i % 4 {
            0 => 8.6,
            2 => 11.6,
            _ => 4.8,
        };
        let (sin, cos) = (std::f32::consts::TAU * i as f32 / 16.0).sin_cos();
        [12.0 + r * sin, 12.0 - r * cos]
    };
    (0..16).map(point).collect()
}

/// The outline of an open spanner from the lower left to the upper right.
fn spanner() -> Vec<[f32; 2]> {
    let head = [16.0, 8.0];
    let mut out = arc(head, [5.6, 5.6], 0.945, 1.315);
    out.extend(arc([5.2, 18.8], [2.2, 2.2], 0.125, 0.625));
    out.extend(arc(head, [5.6, 5.6], 0.435, 0.805));
    // The two inner corners of its mouth.
    let k = std::f32::consts::FRAC_1_SQRT_2;
    for side in [-2.0, 2.0] {
        out.push([head[0] + (0.4 + side) * k, head[1] + (side - 0.4) * k]);
    }
    out
}

/// The outline of a shield, `inset` inside the outermost.
fn shield(inset: f32) -> Vec<[f32; 2]> {
    let (l, r, top) = (3.4 + inset, 20.6 - inset, 3.6 + inset);
    let foot = 22.8 - inset * 1.3;
    vec![
        [l, top],
        [12.0, top - 2.2 + inset * 0.3],
        [r, top],
        [r, 11.4],
        [r - 1.4, 16.0 - inset * 0.4],
        [12.0, foot],
        [l + 1.4, 16.0 - inset * 0.4],
        [l, 11.4],
    ]
}

fn coins() -> Vec<Part> {
    let mut parts = vec![add(&arc([12.0, 6.2], [9.5, 3.8], 0.0, 1.0))];
    for top in [8.4, 12.8, 17.2] {
        let mut band = arc([12.0, top], [9.5, 3.8], 0.0, 0.5);
        band.extend(arc([12.0, top + 2.5], [9.5, 3.8], 0.5, 0.0));
        parts.push(add(&band));
    }
    parts
}

fn parts_of(sign: Sign) -> Vec<Part> {
    match sign {
        Sign::Bolt => vec![add(&[
            [14.5, 1.0],
            [4.0, 13.6],
            [10.6, 13.6],
            [8.4, 23.0],
            [20.0, 9.4],
            [13.2, 9.4],
        ])],
        Sign::Coins => coins(),
        Sign::NoCoins => {
            let mut parts = coins();
            parts.push(cut(add(&[
                [1.0, 4.0],
                [5.0, 0.0],
                [23.5, 20.0],
                [19.5, 24.0],
            ])));
            parts.push(add(&[[1.6, 2.6], [3.4, 0.9], [22.4, 21.4], [20.6, 23.1]]));
            parts
        }
        Sign::Clock => [
            ring(12.0, 12.0, 9.2),
            line(&[[12.0, 6.6], [12.0, 12.4], [16.2, 14.8]]),
        ]
        .concat(),
        Sign::People => [
            ring(8.6, 7.4, 3.5),
            bow([8.6, 20.6], [6.6, 6.6], 0.5, 1.0),
            bow([15.8, 7.6], [3.3, 3.3], 0.78, 1.22),
            bow([15.6, 20.6], [6.4, 6.4], 0.80, 1.0),
        ]
        .concat(),
        Sign::Star => vec![add(&(0..10)
            .map(|i| {
                let r = if i % 2 == 0 { 11.0 } else { 4.6 };
                let a = std::f32::consts::TAU * (i as f32 / 10.0 - 0.25);
                [12.0 + r * a.cos(), 12.6 + r * a.sin()]
            })
            .collect::<Vec<_>>())],
        Sign::Warning => vec![
            add(&[[12.0, 1.6], [23.2, 21.6], [0.8, 21.6]]),
            cut(add(&[[10.6, 8.4], [13.4, 8.4], [13.0, 15.4], [11.0, 15.4]])),
            cut(disc(12.0, 18.2, 1.5)),
        ],
        // From the side: the dome, the brim in front and the neck guard.
        Sign::Soldier => {
            let mut helmet = arc([11.6, 14.2], [8.6, 10.2], 0.5, 1.0);
            helmet.extend([
                [22.8, 16.0],
                [22.8, 17.8],
                [12.6, 17.8],
                [9.2, 21.0],
                [2.2, 21.0],
                [1.6, 19.2],
                [3.0, 17.0],
            ]);
            vec![add(&helmet)]
        }
        Sign::Vehicle => [
            closed(&[
                [2.2, 15.4],
                [5.0, 12.4],
                [19.0, 12.4],
                [21.8, 15.4],
                [19.2, 19.6],
                [4.8, 19.6],
            ]),
            line(&[[7.4, 12.4], [8.8, 7.4], [14.6, 7.4], [16.0, 12.4]]),
            line(&[[15.4, 8.8], [22.6, 8.8]]),
        ]
        .concat(),
        Sign::Vessel => [
            closed(&[[2.0, 14.4], [22.0, 14.4], [18.4, 20.4], [5.6, 20.4]]),
            line(&[[7.6, 14.4], [7.6, 9.4], [15.6, 9.4], [15.6, 14.4]]),
            line(&[[11.6, 9.4], [11.6, 3.4]]),
        ]
        .concat(),
        Sign::Structure => closed(&[
            [2.4, 20.6],
            [2.4, 11.2],
            [8.4, 14.6],
            [8.4, 11.2],
            [14.4, 14.6],
            [15.2, 3.8],
            [19.6, 3.8],
            [21.6, 20.6],
        ]),
        Sign::Marks => [
            closed(&[[3.0, 3.6], [9.0, 3.6], [9.0, 9.6], [3.0, 9.6]]),
            closed(&[[17.6, 3.2], [21.6, 9.8], [13.6, 9.8]]),
            ring(6.0, 17.8, 3.2),
            closed(&[[17.6, 13.4], [21.8, 17.6], [17.6, 21.8], [13.4, 17.6]]),
        ]
        .concat(),
        Sign::Spanner => closed(&spanner()),
        Sign::Tag => [
            closed(&[
                [2.8, 4.2],
                [4.2, 2.8],
                [11.6, 2.8],
                [21.4, 12.6],
                [12.6, 21.4],
                [2.8, 11.6],
            ]),
            ring(7.8, 7.8, 1.5),
        ]
        .concat(),
        Sign::Loop => [turn(0.57, 0.90), turn(0.07, 0.40)].concat(),
        Sign::Attack => [
            ring(12.0, 12.0, 7.0),
            line(&[[12.0, 1.6], [12.0, 7.6]]),
            line(&[[12.0, 16.4], [12.0, 22.4]]),
            line(&[[1.6, 12.0], [7.6, 12.0]]),
            line(&[[16.4, 12.0], [22.4, 12.0]]),
            vec![disc(12.0, 12.0, 1.5)],
        ]
        .concat(),
        Sign::Stop => {
            let mut parts = closed(&[
                [8.2, 2.8],
                [15.8, 2.8],
                [21.2, 8.2],
                [21.2, 15.8],
                [15.8, 21.2],
                [8.2, 21.2],
                [2.8, 15.8],
                [2.8, 8.2],
            ]);
            parts.push(bar(7.8, 7.8, 16.2, 16.2));
            parts
        }
        Sign::Hold => {
            let mut parts = ring(12.0, 12.0, 2.7);
            for (x, dx) in [(2.8, 5.2), (21.2, -5.2)] {
                for (y, dy) in [(2.8, 5.2), (21.2, -5.2)] {
                    parts.extend(line(&[[x, y + dy], [x, y], [x + dx, y]]));
                }
            }
            parts
        }
        Sign::Guard => [closed(&shield(0.8)), line(&[[12.0, 6.6], [12.0, 17.4]])].concat(),
        Sign::Scatter => {
            // One arrow, and the same a quarter, a half and three quarters round.
            let mut parts = Vec::new();
            for quarters in 0..4 {
                let at = |mut p: [f32; 2]| {
                    for _ in 0..quarters {
                        p = [GRID - p[1], p[0]];
                    }
                    p
                };
                parts.extend(line(&[at([12.0, 2.2]), at([12.0, 8.2])]));
                parts.extend(line(&[at([8.4, 5.6]), at([12.0, 2.0]), at([15.6, 5.6])]));
            }
            parts
        }
        Sign::Fire => {
            let mut parts = closed(&burst());
            parts.push(disc(12.0, 12.0, 1.6));
            parts
        }
        Sign::Rally => [
            line(&[[5.6, 2.6], [5.6, 21.4]]),
            line(&[
                [5.6, 3.4],
                [20.8, 3.4],
                [17.0, 8.2],
                [20.8, 13.0],
                [5.6, 13.0],
            ]),
            line(&[[2.4, 21.4], [8.8, 21.4]]),
        ]
        .concat(),
        Sign::Add => [
            line(&[[12.0, 3.0], [12.0, 21.0]]),
            line(&[[3.0, 12.0], [21.0, 12.0]]),
        ]
        .concat(),
        Sign::Next => [
            line(&[[5.2, 3.6], [14.6, 12.0], [5.2, 20.4]]),
            line(&[[19.4, 3.6], [19.4, 20.4]]),
        ]
        .concat(),
        Sign::Cancel => [
            line(&[[4.4, 4.4], [19.6, 19.6]]),
            line(&[[19.6, 4.4], [4.4, 19.6]]),
        ]
        .concat(),
        Sign::Open => closed(&[[4.4, 4.4], [19.6, 4.4], [19.6, 19.6], [4.4, 19.6]]),
        Sign::Done => {
            let tick = line(&[[7.0, 12.4], [10.8, 16.2], [17.2, 8.2]]);
            let mut parts = vec![bar(3.2, 3.2, 20.8, 20.8)];
            parts.extend(tick.into_iter().map(cut));
            parts
        }
        Sign::Unfold => vec![add(&[[2.6, 6.8], [21.4, 6.8], [12.0, 17.6]])],
        Sign::Fold => vec![add(&[[2.6, 17.2], [12.0, 6.4], [21.4, 17.2]])],
    }
}

/// Whether `p` is inside the outline.
fn inside(points: &[[f32; 2]], [x, y]: [f32; 2]) -> bool {
    let mut odd = false;
    let mut last = points[points.len() - 1];
    for &at in points {
        if (at[1] > y) != (last[1] > y)
            && x < (last[0] - at[0]) * (y - at[1]) / (last[1] - at[1]) + at[0]
        {
            odd = !odd;
        }
        last = at;
    }
    odd
}

/// How much of each pixel of `w` by `h` the parts cover; the pixels span the whole square.
fn coverage(parts: &[Part], w: usize, h: usize) -> Vec<f32> {
    let n = SAMPLES as f32;
    let mut out = vec![0.0; w * h];
    for (i, texel) in out.iter_mut().enumerate() {
        let (px, py) = ((i % w) as f32, (i / w) as f32);
        let mut hit = 0;
        for s in 0..SAMPLES * SAMPLES {
            let sx = px + ((s % SAMPLES) as f32 + 0.5) / n;
            let sy = py + ((s / SAMPLES) as f32 + 0.5) / n;
            let p = [sx * GRID / w as f32, sy * GRID / h as f32];
            let mut on = false;
            for part in parts {
                if inside(&part.points, p) {
                    on = !part.cut;
                }
            }
            hit += usize::from(on);
        }
        *texel = hit as f32 / (n * n);
    }
    out
}

/// The coverage of `sign` in `w` by `h` pixels as white texels of the atlas.
fn raster(sign: Sign, w: usize, h: usize) -> Vec<u8> {
    let field = coverage(&parts_of(sign), w, h);
    let texel = |c: &f32| {
        let a = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        [255, 255, 255, a]
    };
    field.iter().flat_map(texel).collect()
}

/// The signs in the atlas, by sign and size in pixels.
#[derive(Debug, Default)]
pub struct SignCache {
    slots: HashMap<(Sign, u16, u16), Option<AtlasRect>>,
    /// Signs that could not be packed (atlas full).
    pub(crate) dropped: u32,
}

impl SignCache {
    fn get(&mut self, atlas: &mut Atlas, sign: Sign, w: u16, h: u16) -> Option<AtlasRect> {
        *self.slots.entry((sign, w, h)).or_insert_with(|| {
            let texels = raster(sign, usize::from(w), usize::from(h));
            let at = atlas.add(u32::from(w), u32::from(h), &texels);
            self.dropped += u32::from(at.is_none());
            at
        })
    }
}

/// The quarters of the ring under a selected unit, small to large, in the atlas: the ring is always drawn
/// from one near its own size, so its line is as thick on a man as on a tank.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rings(pub [(f32, AtlasRect); 5]);

/// The radii the ring is kept at, texels.
const RING_RADII: [u32; 5] = [7, 14, 28, 56, 112];

/// What a ring is made of, in texels of its own size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingLook {
    /// The width of the light line and of the dark on either side of it.
    pub line: f32,
    pub shade: f32,
    /// The strength of that dark, and of the light that fills the ring from its line inwards.
    pub shade_alpha: f32,
    pub fill_alpha: f32,
}

/// The lower right quarter of a ring of radius `radius`, its centre in the first texel's corner: the line
/// white, the shade black, so a colour over it stains the line alone.
fn ring_quarter(radius: u32, look: &RingLook) -> (u32, Vec<u8>) {
    let side = radius + (look.line + look.shade).ceil() as u32 + 1;
    let r = radius as f32;
    let mut out = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let d = (x as f32 + 0.5).hypot(y as f32 + 0.5) - r;
            let line = (look.line * 0.5 + 0.5 - d.abs()).clamp(0.0, 1.0);
            let shade = (1.0 - (d.abs() - look.line * 0.5) / look.shade.max(0.01)).clamp(0.0, 1.0);
            let fill = if d < 0.0 {
                (1.0 + d / (r * 0.55)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (dark, light) = (shade * look.shade_alpha, fill * fill * look.fill_alpha);
            // The line over the fill over the shade.
            let under = light + dark * (1.0 - light);
            let a = line + under * (1.0 - line);
            let white = line + light * (1.0 - line);
            let level = if a > 0.0 { white / a } else { 1.0 };
            let v = (level * 255.0).round() as u8;
            out.extend_from_slice(&[v, v, v, (a * 255.0).round() as u8]);
        }
    }
    (side, out)
}

impl Ui {
    /// `sign` over the whole of `rect` in `color`. Does not block input.
    pub fn sign(&mut self, sign: Sign, rect: Rect, color: Color) {
        let size = |v: f32| v.round().clamp(1.0, 512.0) as u16;
        let (w, h) = (size(rect.w), size(rect.h));
        if let Some(at) = self.signs.get(&mut self.atlas, sign, w, h) {
            let uv = [at.x, at.y, at.x + at.w, at.y + at.h].map(|v| v as f32);
            let place = Rect::new(rect.x.round(), rect.y.round(), f32::from(w), f32::from(h));
            self.image(Texture::Atlas, place, uv, color);
        }
    }

    /// Makes the rings [`crate::Layer::ring`] draws. `false` when the atlas has no room.
    pub fn set_rings(&mut self, look: &RingLook) -> bool {
        let mut rings = [(0.0, AtlasRect::default()); 5];
        for (slot, radius) in rings.iter_mut().zip(RING_RADII) {
            let (side, texels) = ring_quarter(radius, look);
            match self.atlas.add(side, side, &texels) {
                Some(at) => *slot = (radius as f32, at),
                None => return false,
            }
        }
        self.rings = Some(Rings(rings));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Sign; 29] = [
        Sign::Bolt,
        Sign::Coins,
        Sign::NoCoins,
        Sign::Clock,
        Sign::People,
        Sign::Star,
        Sign::Warning,
        Sign::Soldier,
        Sign::Vehicle,
        Sign::Vessel,
        Sign::Structure,
        Sign::Marks,
        Sign::Spanner,
        Sign::Tag,
        Sign::Loop,
        Sign::Attack,
        Sign::Stop,
        Sign::Hold,
        Sign::Guard,
        Sign::Scatter,
        Sign::Fire,
        Sign::Rally,
        Sign::Add,
        Sign::Next,
        Sign::Cancel,
        Sign::Open,
        Sign::Done,
        Sign::Unfold,
        Sign::Fold,
    ];

    fn share(sign: Sign, w: usize, h: usize) -> f32 {
        let texels = raster(sign, w, h);
        let sum: u32 = texels.chunks_exact(4).map(|t| u32::from(t[3])).sum();
        sum as f32 / (255 * w * h) as f32
    }

    /// Every sign has enough ink to be seen and leaves a good part of its square open, also as small as the
    /// HUD draws them, and no two are the same picture.
    #[test]
    fn every_sign_is_a_shape_of_its_own() {
        for sign in ALL {
            for side in [11, 14, 24] {
                let part = share(sign, side, side);
                assert!((0.12..0.85).contains(&part), "{sign:?} at {side}: {part}");
            }
        }
        for (i, a) in ALL.into_iter().enumerate() {
            // By their cover alone, so without colour: of the ink of the two a fifth at least is not shared.
            for b in &ALL[i + 1..] {
                for side in [11, 14, 24] {
                    let (x, y) = (raster(a, side, side), raster(*b, side, side));
                    let cover = |t: &[u8]| t.iter().skip(3).step_by(4).copied().collect::<Vec<_>>();
                    let pairs = cover(&x).into_iter().zip(cover(&y));
                    let (apart, ink) = pairs.fold((0, 0), |(d, s), (p, q)| {
                        (
                            d + u32::from(p.abs_diff(q)),
                            s + u32::from(p) + u32::from(q),
                        )
                    });
                    let part = apart as f32 / ink as f32;
                    // The struck coins are the coins with a stroke through them, on purpose.
                    let struck = (a, *b) == (Sign::Coins, Sign::NoCoins);
                    let least = if struck { 0.12 } else { 0.2 };
                    assert!(part > least, "{a:?} and {b:?} at {side}: {part}");
                }
            }
        }
    }

    /// The line of a ring is as wide on the screen whatever the ring's size, and grows with the UI scale: the
    /// quarter it is drawn from is enlarged by about that scale and never by more than a third over it.
    #[test]
    fn the_line_of_a_ring_grows_with_the_ui_scale() {
        let look = RingLook {
            line: 1.4,
            shade: 2.2,
            shade_alpha: 0.42,
            fill_alpha: 0.09,
        };
        let enlarged = |radius: f32, scale: f32| {
            let mut ui = Ui::new(crate::UiConfig::default());
            assert!(ui.set_rings(&look));
            let axes = [[radius, 0.0], [0.0, radius], [-radius, 0.0], [0.0, -radius]];
            let mut layer = ui.world_layer();
            layer.ring([0.0, 0.0], axes, scale, Color::WHITE);
            assert_eq!(layer.quad_count(), 4);
            let v = &ui.underlay().vertices;
            (v[1].pos[0] - v[0].pos[0]) / (v[1].uv[0] - v[0].uv[0])
        };
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for radius in [16.0, 20.0, 34.0, 56.0, 90.0] {
                let got = enlarged(radius, scale) / scale;
                assert!((0.6..1.36).contains(&got), "{radius} at {scale}: {got}");
            }
        }
        // The same ring on a larger scale has a line twice as wide.
        assert!((enlarged(56.0, 2.0) / enlarged(56.0, 1.0) - 2.0).abs() < 0.05);
    }
}
