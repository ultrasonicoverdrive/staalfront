//! The relief craters (WP11.20c): shell holes as a height field, drawn by the engine in the colour of the
//! ground they lie in and lit by the sun of the scene. A picture holds no colour and no light:
//!
//! * R, G: the normal of the height field (x = texel column, y = texel row, `128 + 127 * n`);
//! * B: the height, `level` = the ground, in the range `-low ..= high` of half the picture's side;
//! * A: how much of the ground is covered by the crater and by what it threw out.
//!
//! Floats are used, but only `+ - * /`, `floor`, comparisons and the square root, which IEEE 754 rounds the same way on
//! every platform; the noise is the integer noise of the other pictures. So the bytes are the same everywhere.

use crate::config::{CraterCfg, CraterClass, CratersCfg};
use crate::image::Image;
use crate::noise::{Wrap, fbm3, hash};

/// One crater placed in the atlas, in texels without its padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedCrater {
    pub name: String,
    pub class: CraterClass,
    pub x: u32,
    pub y: u32,
    pub side: u32,
}

/// The finished atlas of craters.
#[derive(Clone, Debug)]
pub struct CraterAtlas {
    pub image: Image,
    pub entries: Vec<PlacedCrater>,
}

type P = [f64; 2];

fn len(p: P) -> f64 {
    (p[0] * p[0] + p[1] * p[1]).sqrt()
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn step(lo: f64, hi: f64, v: f64) -> f64 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Noise of `octaves` at `p`, `freq` lattice points a unit, 0 to 1.
fn noise(seed: u32, p: P, freq: f64, octaves: u32) -> f64 {
    let q = |v: f64| (v * freq * 256.0).floor() as i32;
    f64::from(fbm3(seed, q(p[0]), q(p[1]), 0, octaves, Wrap::default())) / 4096.0
}

/// A row of random numbers from 0 to under 1.
struct Dice {
    seed: u32,
    at: i32,
}

impl Dice {
    fn next(&mut self) -> f64 {
        self.at += 1;
        f64::from(hash(self.seed, self.at, 7, 311) >> 8) / 16_777_216.0
    }

    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }

    /// A direction, every one as likely, without trigonometry.
    fn way(&mut self) -> P {
        loop {
            let p = [self.between(-1.0, 1.0), self.between(-1.0, 1.0)];
            let l = len(p);
            if (0.1..=1.0).contains(&l) {
                return [p[0] / l, p[1] / l];
            }
        }
    }
}

/// A spray of earth thrown out one way.
struct Streak {
    way: P,
    reach: f64,
    half: f64,
    seed: u32,
}

/// A lump of earth: a small polygon with a flat, tilted top.
struct Clod {
    at: P,
    size: f64,
    sides: [(P, f64); 6],
    tilt: P,
}

/// The shape of one crater. Lengths are in radii of its rim, so the rim lies round 1.
struct Shape<'a> {
    c: &'a CraterCfg,
    spread: f64,
    deepest: P,
    streaks: Vec<Streak>,
    clods: Vec<Clod>,
}

impl<'a> Shape<'a> {
    fn new(cfg: &CratersCfg, c: &'a CraterCfg) -> Self {
        let spread = f64::from(cfg.spread_pct) / 100.0;
        let mut d = Dice {
            seed: c.seed,
            at: 0,
        };
        let deepest = [d.between(-0.2, 0.2), d.between(-0.2, 0.2)];
        let streaks = (0..c.streaks)
            .map(|k| Streak {
                way: d.way(),
                reach: d.between(1.35, spread * 0.96),
                half: d.between(0.05, 0.19),
                seed: c.seed.wrapping_mul(31).wrapping_add(k),
            })
            .collect::<Vec<_>>();
        let clods = (0..c.clods)
            .map(|k| {
                // Most lie on and just outside the rim; every third follows a spray.
                let (a, b) = (d.next(), d.next());
                let far = if k % 7 == 1 {
                    // Some rolled back into the bowl.
                    0.75 * a
                } else {
                    0.92 + (spread * 0.92 - 0.92) * a * a
                };
                let mut way = d.way();
                if k % 3 == 0 && !streaks.is_empty() {
                    let s = &streaks[(k / 3) as usize % streaks.len()].way;
                    let side = d.between(-0.16, 0.16);
                    way = [s[0] - s[1] * side, s[1] + s[0] * side];
                }
                let size = (0.028 + 0.085 * b * b * b) * (1.25 - 0.45 * far / spread);
                let mut sides = [([0.0; 2], 0.0); 6];
                for s in &mut sides {
                    *s = (d.way(), d.between(0.7, 1.15));
                }
                Clod {
                    at: [way[0] * far, way[1] * far],
                    size,
                    sides,
                    tilt: [d.between(-0.5, 0.5), d.between(-0.5, 0.5)],
                }
            })
            .collect();
        Self {
            c,
            spread,
            deepest,
            streaks,
            clods,
        }
    }

    /// Height (in rim radii, 0 = the ground) and cover (0 to 1) at `p`; `px` is the width of a texel.
    fn at(&self, p: P, px: f64) -> (f64, f64) {
        let c = self.c;
        let seed = c.seed;
        let pct = |v: u32| f64::from(v) / 100.0;
        let far = len(p);
        let way = if far > 1e-6 {
            [p[0] / far, p[1] / far]
        } else {
            [1.0, 0.0]
        };
        // The outline: lobes round it, and small bites.
        let lobes = 2.0 * noise(seed ^ 0x11, way, 1.3, 2) - 1.0;
        let bites = 2.0 * noise(seed ^ 0x12, p, 3.6, 3) - 1.0;
        let edge = 1.0 + pct(c.ragged_pct) * (lobes + 0.45 * bites);
        let r = far / edge;
        let rough = noise(seed ^ 0x13, p, 5.0, 4) - 0.5;
        // The bowl, with gullies down its wall and loose earth on its floor.
        let depth = pct(c.depth_pct);
        // The deepest place lies off the middle, and slides of earth break the wall.
        let sunk = len([p[0] - self.deepest[0], p[1] - self.deepest[1]]) / edge;
        let bowl = (0.55 * sunk + 0.45 * r).max(r * r);
        let wall = step(0.3, 0.7, r) * (1.0 - step(0.85, 1.1, r));
        let bent = [
            way[0] + 0.55 * p[0] + 0.5 * rough,
            way[1] + 0.55 * p[1] - 0.5 * rough,
        ];
        let slide = noise(seed ^ 0x14, bent, 2.7, 3) - 0.5;
        let mut h = -depth * (1.0 - step(0.16, 1.02, bowl));
        h += depth * wall * (0.42 * slide + 0.22 * rough);
        h += 0.26 * depth * (noise(seed ^ 0x17, p, 4.2, 4) - 0.5) * (1.0 - step(0.35, 0.95, r));
        // The rim of thrown earth: higher on one side than on the other, in heaps.
        let heap = 0.25 + 1.5 * noise(seed ^ 0x15, way, 1.9, 2);
        let fall = (1.0 - (r - 1.04).max(0.0) / 0.62).max(0.0);
        let rim = pct(c.rim_pct) * step(0.76, 1.05, r) * fall * fall * heap;
        h += rim * (1.0 + 1.5 * rough);
        // What covers the ground past the rim: a torn blanket, wider where the rim is high.
        let reach = 0.14 + 0.52 * heap;
        let torn = noise(seed ^ 0x16, p, 6.5, 4) - 0.5;
        let mut cover = step(0.0, 0.22, 1.0 - (r - 1.0) / reach + 2.1 * torn - 0.18);
        if r < 1.03 {
            cover = 1.0;
        }
        for s in &self.streaks {
            let along = dot(p, s.way);
            if along < 0.8 || along > s.reach {
                continue;
            }
            let u = (along - 0.8) / (s.reach - 0.8);
            let off = (p[0] * s.way[1] - p[1] * s.way[0]).abs() / (s.half * (0.75 + 0.9 * u));
            if off < 1.0 {
                let crumbs = noise(s.seed, p, 11.0, 3) - 0.5;
                let there = step(0.0, 0.3, (1.0 - off) * (1.15 - u) + 2.4 * crumbs - 0.22);
                cover = cover.max(there);
                h += 0.022 * there * (1.0 - u);
            }
        }
        // Crumbs, thick on the rim and thinning out; more of them where the sprays went.
        if r > 0.9 {
            let thin = 0.56 + 0.30 * (r - 1.0) / (self.spread - 1.0) - 0.10 * (heap - 1.0);
            let crumb = noise(seed ^ 0x18, p, 15.0, 2);
            let there = step(thin, thin + 0.07, crumb);
            cover = cover.max(there);
            h += 0.030 * there;
        }
        let mut lump = 0.0f64;
        for k in &self.clods {
            let d = [p[0] - k.at[0], p[1] - k.at[1]];
            if d[0].abs() > k.size * 1.7 || d[1].abs() > k.size * 1.7 {
                continue;
            }
            let m = k.sides.iter().fold(len(d) / (1.5 * k.size), |m, (n, o)| {
                m.max(dot(d, *n) / (k.size * o))
            });
            let inside = (0.5 + (1.0 - m) * k.size / px).clamp(0.0, 1.0);
            if inside > 0.0 {
                let top = ((1.0 - m) * 2.2).clamp(0.0, 1.0) * (1.0 + dot(k.tilt, d) / k.size);
                lump = lump.max(k.size * 0.8 * top);
                cover = cover.max(inside);
            }
        }
        h += lump;
        // Nothing reaches the edge of the picture.
        let gone = 1.0 - step(self.spread * 0.93, self.spread * 0.985, far);
        (h * gone, cover * gone)
    }
}

/// `-1 ..= 1` as `1 ..= 255`, 0 as 128.
fn signed(v: f64) -> u8 {
    (128.0 + 127.0 * v + 0.5).floor().clamp(1.0, 255.0) as u8
}

/// The height byte of the level ground.
pub fn level(cfg: &CratersCfg) -> f64 {
    f64::from(cfg.low_pct) / f64::from(cfg.low_pct + cfg.high_pct)
}

/// Draw one crater, `side` texels square.
pub fn render_crater(cfg: &CratersCfg, c: &CraterCfg, side: u32) -> Image {
    let shape = Shape::new(cfg, c);
    let n = side as usize;
    // A texel in rim radii; the picture is 2 * spread of them wide.
    let px = 2.0 * shape.spread / f64::from(side);
    let mut field = Vec::with_capacity(n * n);
    for y in 0..side {
        for x in 0..side {
            let p = [x, y].map(|v| (f64::from(v) + 0.5) * px - shape.spread);
            field.push(shape.at(p, px));
        }
    }
    let height = |x: i32, y: i32| {
        let q = |v: i32| v.clamp(0, side as i32 - 1) as usize;
        field[q(y) * n + q(x)].0
    };
    let (low, high) = (
        f64::from(cfg.low_pct) / 100.0,
        f64::from(cfg.high_pct) / 100.0,
    );
    let mut img = Image::new(side, side, [0; 4]);
    for y in 0..side as i32 {
        for x in 0..side as i32 {
            let g = |ax: i32, ay: i32| {
                let row = |s: i32| height(x + ax + s * ay, y + ay + s * ax);
                let back = |s: i32| height(x - ax + s * ay, y - ay + s * ax);
                (row(-1) + 2.0 * row(0) + row(1) - back(-1) - 2.0 * back(0) - back(1)) / (8.0 * px)
            };
            let (gx, gy) = (g(1, 0), g(0, 1));
            let l = (gx * gx + gy * gy + 1.0).sqrt();
            let (h, cover) = field[y as usize * n + x as usize];
            let share = (h / shape.spread + low) / (low + high);
            let byte = |v: f64| (v * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8;
            img.set(
                x as u32,
                y as u32,
                [signed(-gx / l), signed(-gy / l), byte(share), byte(cover)],
            );
        }
    }
    img
}

/// All craters in rows of `columns`; the padding and what is empty is level, uncovered ground.
pub fn build(cfg: &CratersCfg) -> CraterAtlas {
    let rows = (cfg.entries.len() as u32).div_ceil(cfg.columns);
    let cell = cfg.cell_px;
    let flat = [128, 128, (level(cfg) * 255.0 + 0.5).floor() as u8, 0];
    let mut image = Image::new(cell * cfg.columns, cell * rows, flat);
    let side = cell - 2 * cfg.padding;
    let mut entries = Vec::new();
    for (i, c) in cfg.entries.iter().enumerate() {
        let i = i as u32;
        let (x, y) = (
            i % cfg.columns * cell + cfg.padding,
            i / cfg.columns * cell + cfg.padding,
        );
        image.blit(&render_crater(cfg, c, side), x, y);
        entries.push(PlacedCrater {
            name: c.name.clone(),
            class: c.class,
            x,
            y,
            side,
        });
    }
    CraterAtlas { image, entries }
}
