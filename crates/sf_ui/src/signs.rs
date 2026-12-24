//! The small signs of the HUD (WP11.17m-2): a bolt, coins, a clock, a helmet and so on, the figures of a
//! lamp display and the ring under a selected unit. Each is an outline of our own in code, turned into
//! coverage at the size it is drawn at and kept in the atlas, so a sign is one sharp quad of the UI's one
//! draw call in any colour.

use std::collections::HashMap;

use crate::atlas::{Atlas, AtlasRect};
use crate::color::Color;
use crate::draw::Texture;
use crate::layout::Rect;
use crate::ui::Ui;

/// A sign. All but the figures stand in a square.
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
    /// burst on the ground.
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
    /// The bars of a lamp figure, bit 0 the top one, then clockwise, bit 6 the middle ([`bars_of`]).
    Lamp(u8),
    /// The light round those bars.
    Glow(u8),
}

/// The side of the square the outlines are drawn on.
const GRID: f32 = 24.0;
/// Samples a side of a pixel is tested at.
const SAMPLES: usize = 6;

/// A lamp figure against its height: the width, the thickness of a bar, the slant to the right, and the
/// distance from one figure to the next.
const LAMP_W: f32 = 0.52;
const LAMP_BAR: f32 = 0.155;
const LAMP_SLANT: f32 = 0.105;
const LAMP_STEP: f32 = 0.82;
/// The room of the glow on every side of a figure, against its height.
const GLOW_ROOM: f32 = 0.3;

/// The place of a figure `h` high, its bars whole: width and height.
fn lamp_box(h: f32) -> (f32, f32) {
    let w = LAMP_W + LAMP_BAR + LAMP_SLANT * (1.0 + LAMP_BAR);
    (w * h, (1.0 + LAMP_BAR) * h)
}

/// The bars that are lit in the figure `digit`; all of them for anything else.
pub const fn bars_of(digit: u32) -> u8 {
    match digit {
        0 => 0b011_1111,
        1 => 0b000_0110,
        2 => 0b101_1011,
        3 => 0b100_1111,
        4 => 0b110_0110,
        5 => 0b110_1101,
        6 => 0b111_1101,
        7 => 0b000_0111,
        8 => 0b111_1111,
        9 => 0b110_1111,
        _ => 0b111_1111,
    }
}

/// One outline and whether it adds to what was drawn before it or is cut out of it.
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

/// The upper half of an ellipse on its flat side.
fn dome(x: f32, foot: f32, rx: f32, ry: f32) -> Part {
    add(&arc([x, foot], [rx, ry], 0.5, 1.0))
}

/// A straight stroke from `a` to `b`, `half` wide on either side.
fn stroke(a: [f32; 2], b: [f32; 2], half: f32) -> Part {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let k = half / dx.hypot(dy);
    let (nx, ny) = (-dy * k, dx * k);
    add(&[
        [a[0] + nx, a[1] + ny],
        [b[0] + nx, b[1] + ny],
        [b[0] - nx, b[1] - ny],
        [a[0] - nx, a[1] - ny],
    ])
}

/// Half of the loop: a bent band with an arrow at its end, clockwise from `from` to `to` turns.
fn turn(from: f32, to: f32) -> [Part; 2] {
    let c = [12.0, 12.0];
    let mut band = arc(c, [9.1, 9.1], from, to);
    band.extend(arc(c, [6.0, 6.0], to, from));
    let (sin, cos) = (std::f32::consts::TAU * to).sin_cos();
    let at = |out: f32, on: f32| {
        let r = 7.5 + out;
        [c[0] + r * cos - on * sin, c[1] + r * sin + on * cos]
    };
    [
        add(&band),
        add(&[at(4.4, 0.0), at(0.0, 6.2), at(-4.4, 0.0)]),
    ]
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
        Sign::Clock => vec![
            disc(12.0, 12.0, 10.2),
            cut(disc(12.0, 12.0, 7.6)),
            bar(10.8, 6.6, 13.2, 13.2),
            add(&[
                [11.4, 11.2],
                [12.6, 10.8],
                [17.0, 13.6],
                [15.8, 15.6],
                [11.0, 13.0],
            ]),
        ],
        Sign::People => vec![
            disc(16.6, 7.8, 3.3),
            dome(17.2, 20.5, 5.8, 7.6),
            cut(disc(8.4, 7.2, 5.2)),
            cut(dome(8.4, 21.0, 8.4, 9.8)),
            disc(8.4, 7.2, 3.9),
            dome(8.4, 20.5, 7.0, 8.4),
        ],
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
        Sign::Soldier => vec![
            dome(12.0, 14.4, 8.8, 10.4),
            bar(1.4, 14.0, 22.6, 16.8),
            add(&arc([12.0, 18.4], [5.6, 4.4], 0.0, 0.5)),
        ],
        Sign::Vehicle => vec![
            add(&[
                [1.4, 14.6],
                [4.6, 11.6],
                [19.4, 11.6],
                [22.6, 14.6],
                [19.8, 20.0],
                [4.2, 20.0],
            ]),
            add(&[[6.4, 10.4], [8.2, 5.8], [14.6, 5.8], [16.4, 10.4]]),
            bar(14.0, 6.6, 23.4, 8.7),
        ],
        Sign::Vessel => vec![
            add(&[[1.2, 14.0], [22.8, 14.0], [18.6, 20.6], [5.0, 20.6]]),
            bar(7.4, 8.0, 15.0, 12.8),
            bar(10.4, 3.0, 12.6, 8.0),
        ],
        Sign::Structure => vec![
            add(&[
                [1.8, 21.0],
                [1.8, 10.6],
                [7.8, 14.4],
                [7.8, 10.6],
                [13.8, 14.4],
                [14.8, 3.6],
                [20.0, 3.6],
                [22.2, 21.0],
            ]),
            cut(bar(5.0, 16.4, 8.0, 18.8)),
            cut(bar(10.6, 16.4, 13.6, 18.8)),
        ],
        Sign::Marks => vec![
            bar(2.4, 3.4, 9.6, 10.6),
            add(&[[17.4, 2.4], [22.4, 11.0], [12.4, 11.0]]),
            disc(6.0, 17.6, 4.0),
            add(&[[17.4, 12.6], [22.4, 17.6], [17.4, 22.6], [12.4, 17.6]]),
        ],
        Sign::Spanner => vec![
            stroke([14.6, 9.4], [5.0, 19.0], 2.5),
            disc(5.0, 19.0, 3.2),
            disc(16.6, 7.4, 6.4),
            cut(stroke([15.4, 8.6], [24.0, 0.0], 2.5)),
            cut(disc(5.0, 19.0, 1.2)),
        ],
        Sign::Tag => vec![
            add(&[
                [2.0, 3.4],
                [3.4, 2.0],
                [11.8, 2.0],
                [22.4, 12.6],
                [12.6, 22.4],
                [2.0, 11.8],
            ]),
            cut(disc(7.0, 7.0, 2.2)),
        ],
        Sign::Loop => turn(0.57, 0.90)
            .into_iter()
            .chain(turn(0.07, 0.40))
            .collect(),
        Sign::Attack => vec![
            disc(12.0, 12.0, 8.6),
            cut(disc(12.0, 12.0, 6.0)),
            bar(10.7, 0.8, 13.3, 7.6),
            bar(10.7, 16.4, 13.3, 23.2),
            bar(0.8, 10.7, 7.6, 13.3),
            bar(16.4, 10.7, 23.2, 13.3),
            disc(12.0, 12.0, 1.8),
        ],
        Sign::Stop => vec![
            add(&[
                [7.6, 1.4],
                [16.4, 1.4],
                [22.6, 7.6],
                [22.6, 16.4],
                [16.4, 22.6],
                [7.6, 22.6],
                [1.4, 16.4],
                [1.4, 7.6],
            ]),
            cut(bar(5.6, 10.0, 18.4, 14.0)),
        ],
        Sign::Hold => {
            let mut parts = vec![bar(8.2, 8.2, 15.8, 15.8)];
            for (x, dx) in [(1.8, 1.0), (22.2, -1.0)] {
                for (y, dy) in [(1.8, 1.0), (22.2, -1.0)] {
                    parts.push(bar(x, y, x + 7.0 * dx, y + 2.9 * dy));
                    parts.push(bar(x, y, x + 2.9 * dx, y + 7.0 * dy));
                }
            }
            parts
        }
        Sign::Guard => vec![
            add(&shield(0.0)),
            cut(add(&shield(2.5))),
            // The left half is whole, as on a painted shield.
            add(&[
                [4.6, 4.2],
                [12.0, 2.4],
                [12.0, 21.8],
                [5.6, 16.0],
                [4.6, 11.6],
            ]),
        ],
        Sign::Scatter => vec![
            add(&[[12.0, 0.6], [16.8, 6.8], [7.2, 6.8]]),
            add(&[[23.4, 12.0], [17.2, 16.8], [17.2, 7.2]]),
            add(&[[12.0, 23.4], [7.2, 17.2], [16.8, 17.2]]),
            add(&[[0.6, 12.0], [6.8, 7.2], [6.8, 16.8]]),
            bar(10.8, 6.0, 13.2, 9.6),
            bar(10.8, 14.4, 13.2, 18.0),
            bar(6.0, 10.8, 9.6, 13.2),
            bar(14.4, 10.8, 18.0, 13.2),
        ],
        Sign::Fire => vec![
            // A burst over the ground, open in its middle.
            add(&[
                [1.0, 14.6],
                [6.0, 13.6],
                [3.4, 5.6],
                [9.4, 9.8],
                [12.0, 1.0],
                [14.6, 9.8],
                [20.6, 5.6],
                [18.0, 13.6],
                [23.0, 14.6],
                [19.0, 18.6],
                [5.0, 18.6],
            ]),
            cut(add(&[
                [8.6, 18.6],
                [9.8, 14.4],
                [12.0, 12.6],
                [14.2, 14.4],
                [15.4, 18.6],
            ])),
            bar(1.4, 20.2, 22.6, 22.8),
        ],
        Sign::Rally => vec![
            bar(4.4, 1.6, 7.0, 21.0),
            add(&[
                [8.0, 2.4],
                [22.4, 2.4],
                [18.4, 7.6],
                [22.4, 12.8],
                [8.0, 12.8],
            ]),
            bar(1.8, 20.2, 9.6, 22.6),
        ],
        Sign::Add => vec![bar(9.9, 2.4, 14.1, 21.6), bar(2.4, 9.9, 21.6, 14.1)],
        Sign::Next => vec![
            add(&[[3.0, 2.8], [15.8, 12.0], [3.0, 21.2]]),
            bar(17.4, 2.8, 21.2, 21.2),
        ],
        Sign::Cancel => vec![
            stroke([4.0, 4.0], [20.0, 20.0], 2.3),
            stroke([20.0, 4.0], [4.0, 20.0], 2.3),
        ],
        Sign::Lamp(bars) | Sign::Glow(bars) => lamp(bars),
    }
}

/// The bars `bars` of a lamp figure 1 high, in the box of [`lamp_box`].
fn lamp(bars: u8) -> Vec<Part> {
    let (w, q, g) = (LAMP_W, LAMP_BAR * 0.5, LAMP_BAR * 0.14);
    let ends = [
        ([0.0, 0.0], [w, 0.0]),
        ([w, 0.0], [w, 0.5]),
        ([w, 0.5], [w, 1.0]),
        ([0.0, 1.0], [w, 1.0]),
        ([0.0, 0.5], [0.0, 1.0]),
        ([0.0, 0.0], [0.0, 0.5]),
        ([0.0, 0.5], [w, 0.5]),
    ];
    let mut parts = Vec::new();
    for (i, ([x0, y0], [x1, y1])) in ends.into_iter().enumerate() {
        if bars & (1 << i) == 0 {
            continue;
        }
        let shape = if y0 == y1 {
            [
                [x0 + g, y0],
                [x0 + q + g, y0 - q],
                [x1 - q - g, y0 - q],
                [x1 - g, y0],
                [x1 - q - g, y0 + q],
                [x0 + q + g, y0 + q],
            ]
        } else {
            [
                [x0, y0 + g],
                [x0 + q, y0 + q + g],
                [x0 + q, y1 - q - g],
                [x0, y1 - g],
                [x0 - q, y1 - q - g],
                [x0 - q, y0 + q + g],
            ]
        };
        let slanted = shape.map(|[x, y]| [x + q + LAMP_SLANT * (1.0 + q - y), y + q]);
        parts.push(add(&slanted));
    }
    parts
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

/// How much of each pixel of `w` by `h` the parts cover; the pixels span `span` of the outlines' units
/// from `from`.
fn coverage(parts: &[Part], from: [f32; 2], span: [f32; 2], w: usize, h: usize) -> Vec<f32> {
    let n = SAMPLES as f32;
    let mut out = vec![0.0; w * h];
    for (i, texel) in out.iter_mut().enumerate() {
        let (px, py) = ((i % w) as f32, (i / w) as f32);
        let mut hit = 0;
        for s in 0..SAMPLES * SAMPLES {
            let sx = px + ((s % SAMPLES) as f32 + 0.5) / n;
            let sy = py + ((s / SAMPLES) as f32 + 0.5) / n;
            let p = [
                from[0] + sx * span[0] / w as f32,
                from[1] + sy * span[1] / h as f32,
            ];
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

/// `field` with each texel the mean of the texels within `r` in one direction, `step` apart.
fn smear(field: &[f32], w: usize, r: usize, down: bool) -> Vec<f32> {
    let h = field.len() / w;
    let at = |x: isize, y: isize| {
        let within = x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h;
        if within {
            field[y as usize * w + x as usize]
        } else {
            0.0
        }
    };
    let r = r as isize;
    (0..field.len())
        .map(|i| {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            let sum: f32 = (-r..=r)
                .map(|d| if down { at(x, y + d) } else { at(x + d, y) })
                .sum();
            sum / (2 * r + 1) as f32
        })
        .collect()
}

/// The coverage of `sign` in `w` by `h` pixels as white texels of the atlas.
fn raster(sign: Sign, w: usize, h: usize) -> Vec<u8> {
    let parts = parts_of(sign);
    let field = match sign {
        Sign::Lamp(_) => {
            let (bw, bh) = lamp_box(1.0);
            coverage(&parts, [0.0; 2], [bw, bh], w, h)
        }
        Sign::Glow(_) => {
            let (bw, bh) = lamp_box(1.0);
            let room = GLOW_ROOM;
            let span = [bw + 2.0 * room, bh + 2.0 * room];
            let mut f = coverage(&parts, [-room, -room], span, w, h);
            let r = (h as f32 / span[1] * GLOW_ROOM * 0.3).round().max(1.0) as usize;
            for _ in 0..3 {
                f = smear(&smear(&f, w, r, false), w, r, true);
            }
            f
        }
        _ => coverage(&parts, [0.0; 2], [GRID, GRID], w, h),
    };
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

    /// The width of `places` lamp figures `h` high.
    pub fn lamp_width(places: usize, h: f32) -> f32 {
        lamp_box(h).0 + (places.saturating_sub(1)) as f32 * (LAMP_STEP * h).round()
    }

    /// The height of the place of a lamp figure `h` high: its bars whole.
    pub fn lamp_height(h: f32) -> f32 {
        lamp_box(h).1
    }

    /// `value` in lamp figures `h` high that end at `right` with their top at `y`, at least `places` of
    /// them: the bars that are out are drawn in `off`, the lit ones in `on` with their light in `glow`.
    pub fn lamp_figures(
        &mut self,
        value: u64,
        places: usize,
        (right, y): (f32, f32),
        h: f32,
        [on, off, glow]: [Color; 3],
    ) {
        let text = value.to_string();
        let (w, tall) = lamp_box(h);
        let step = (LAMP_STEP * h).round();
        let room = (GLOW_ROOM * h).round();
        for n in 0..places.max(text.len()) {
            let at = Rect::new((right - w).round() - n as f32 * step, y, w, tall);
            self.sign(Sign::Lamp(bars_of(8)), at, off);
            let digit = text.bytes().rev().nth(n).map(|b| u32::from(b - b'0'));
            if let Some(bars) = digit.map(bars_of) {
                let round = Rect::new(at.x - room, y - room, w + 2.0 * room, tall + 2.0 * room);
                self.sign(Sign::Glow(bars), round, glow);
                self.sign(Sign::Lamp(bars), at, on);
            }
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

    const ALL: [Sign; 25] = [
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
    ];

    fn share(sign: Sign, w: usize, h: usize) -> f32 {
        let texels = raster(sign, w, h);
        let sum: u32 = texels.chunks_exact(4).map(|t| u32::from(t[3])).sum();
        sum as f32 / (255 * w * h) as f32
    }

    /// Every sign fills a good part of its square and leaves its outer corners open, also as small as the
    /// HUD draws them, and no two are the same picture.
    #[test]
    fn every_sign_is_a_shape_of_its_own() {
        for sign in ALL {
            for side in [11, 14, 24] {
                let part = share(sign, side, side);
                assert!((0.15..0.85).contains(&part), "{sign:?} at {side}: {part}");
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

    /// The ten figures differ, 8 has every bar and 1 only the two at the right.
    #[test]
    fn the_lamp_figures_light_their_own_bars() {
        let all: Vec<u8> = (0..10).map(bars_of).collect();
        let mut each = all.clone();
        each.sort_unstable();
        each.dedup();
        assert_eq!(each.len(), 10);
        assert_eq!((all[8], all[1]), (0b111_1111, 0b000_0110));
        let (w, h) = (17, 24);
        let one = raster(Sign::Lamp(all[1]), w, h);
        let left: u32 = (0..h)
            .flat_map(|y| (0..w / 3).map(move |x| (y * w + x) * 4 + 3))
            .map(|i| u32::from(one[i]))
            .sum();
        assert_eq!(left, 0, "nothing of a 1 stands at the left");
        assert!(share(Sign::Lamp(all[8]), w, h) > 2.5 * share(Sign::Lamp(all[1]), w, h));
    }
}
