//! The sprite atlas of the fight (WP11.12s): muzzle flashes, fireballs, flames, thrown earth, torn smoke, dust,
//! stones, sparks and embers.
//!
//! A texel is **premultiplied, linear light, stored through the sRGB curve**: `rgb = encode(light)`, `a` = how much of
//! what is behind it is hidden. The engine reads it as an sRGB texture and blends `One, OneMinusSrcAlpha`, so one draw
//! call holds both kinds: a flame has much light and little alpha (it adds), soot has alpha and little light (it covers).
//!
//! No sun is baked in: smoke, dust and earth are only darker where more of the cloud lies over them, as under any sky.
//!
//! Floats are used as in `craters`: only `+ - * /`, `floor`, comparisons and the square root, which are rounded the
//! same way on every platform. The sRGB curve is made of those too ([`Curve`]).

use crate::config::{SpriteCfg, SpriteKind, SpritesCfg};
use crate::image::Image;
use crate::noise::{Wrap, fbm3, hash};

type V2 = [f64; 2];
type V3 = [f64; 3];

/// One texel before it is stored: premultiplied linear light, and cover.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Texel {
    c: V3,
    a: f64,
}

impl Texel {
    /// This one with `over` in front of it.
    fn under(self, over: Texel) -> Texel {
        let k = 1.0 - over.a;
        Texel {
            c: [
                over.c[0] + self.c[0] * k,
                over.c[1] + self.c[1] * k,
                over.c[2] + self.c[2] * k,
            ],
            a: over.a + self.a * k,
        }
    }

    fn faded(self, k: f64) -> Texel {
        Texel {
            c: self.c.map(|v| v * k),
            a: self.a * k,
        }
    }
}

// ---------------------------------------------------------------- numbers

fn clamp01(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

fn step(lo: f64, hi: f64, v: f64) -> f64 {
    let t = clamp01((v - lo) / (hi - lo));
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f64, b: f64, w: f64) -> f64 {
    a + (b - a) * w
}

fn mix3(a: V3, b: V3, w: f64) -> V3 {
    [mix(a[0], b[0], w), mix(a[1], b[1], w), mix(a[2], b[2], w)]
}

/// How much `depth` of haze hides: 0 at 0, toward 1. Stands in for `1 - exp(-depth)`, whose last bit differs between
/// platforms.
fn cover(depth: f64) -> f64 {
    let d = depth.max(0.0);
    1.0 - 1.0 / (1.0 + d + 0.5 * d * d)
}

/// Noise of `octaves` at `p`, `freq` lattice points a unit, stretched to use 0 to 1.
fn noise(seed: u32, p: V3, freq: f64, octaves: u32) -> f64 {
    let q = |v: f64| (v * freq * 256.0).floor() as i32;
    let n = f64::from(fbm3(
        seed,
        q(p[0]),
        q(p[1]),
        q(p[2]),
        octaves,
        Wrap::default(),
    ));
    clamp01((n / 4096.0 - 0.5) * 1.7 + 0.5)
}

/// A row of random numbers.
struct Dice {
    seed: u32,
    at: i32,
}

impl Dice {
    fn new(seed: u32) -> Self {
        Self { seed, at: 0 }
    }

    fn next(&mut self) -> f64 {
        self.at += 1;
        f64::from(hash(self.seed, self.at, 11, 1112) >> 8) / 16_777_216.0
    }

    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }

    /// A direction in space, every one as likely.
    fn way(&mut self) -> V3 {
        loop {
            let p = [
                self.between(-1.0, 1.0),
                self.between(-1.0, 1.0),
                self.between(-1.0, 1.0),
            ];
            let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            if (0.1..=1.0).contains(&l) {
                return p.map(|v| v / l);
            }
        }
    }
}

/// The sRGB curve, made without `powf`.
pub struct Curve {
    /// The light of every byte, 0 to 1.
    light: [f64; 256],
}

impl Default for Curve {
    fn default() -> Self {
        let mut light = [0.0; 256];
        for (i, l) in light.iter_mut().enumerate() {
            let v = i as f64 / 255.0;
            *l = if v <= 0.04045 {
                v / 12.92
            } else {
                let x = (v + 0.055) / 1.055;
                // x^2.4 = x^2 * (x^2)^(1/5), the fifth root by Newton from above.
                let s = x * x;
                let mut r = 1.0f64;
                for _ in 0..40 {
                    r = (4.0 * r + s / (r * r * r * r)) / 5.0;
                }
                s * r
            };
        }
        Self { light }
    }
}

impl Curve {
    pub fn decode(&self, byte: u8) -> f64 {
        self.light[usize::from(byte)]
    }

    /// The byte whose light is nearest.
    pub fn encode(&self, light: f64) -> u8 {
        let hi = self.light.partition_point(|l| *l < light).min(255);
        if hi == 0 {
            return 0;
        }
        if light - self.light[hi - 1] < self.light[hi] - light {
            (hi - 1) as u8
        } else {
            hi as u8
        }
    }
}

/// The light of burning gas: 0 is out, 0.3 dull red, 0.6 orange, 1 yellow, 1.5 and up white-hot.
fn fire(heat: f64) -> V3 {
    const RAMP: [(f64, V3); 6] = [
        (0.0, [0.0, 0.0, 0.0]),
        (0.3, [0.10, 0.010, 0.001]),
        (0.6, [0.62, 0.115, 0.010]),
        (0.85, [0.95, 0.32, 0.035]),
        (1.15, [1.0, 0.62, 0.17]),
        (1.5, [1.0, 0.87, 0.56]),
    ];
    let h = heat.clamp(0.0, 1.5);
    for w in RAMP.windows(2) {
        if h <= w[1].0 {
            return mix3(w[0].1, w[1].1, (h - w[0].0) / (w[1].0 - w[0].0));
        }
    }
    RAMP[5].1
}

// ---------------------------------------------------------------- clouds

/// A lump of a cloud: where it starts, where it is carried to, and its half axes.
struct Lobe {
    from: V3,
    to: V3,
    size: V3,
}

/// A cloud in the cube -1 to 1 (x right, y up, z to the viewer), at one moment.
struct Cloud<'a> {
    seed: u32,
    lobes: &'a [Lobe],
    /// How far the lobes have been carried (0 to 1) and grown.
    carried: f64,
    grown: f64,
    /// Time of the noise.
    churn: f64,
    freq: f64,
    /// How much longer than high its tatters are.
    long: f64,
    /// How deep the noise bites into the lobes, and how much is gone already.
    bite: f64,
    gone: f64,
    /// Holes right through the cloud, 0 = none.
    holes: f64,
}

impl Cloud<'_> {
    /// How dense it is at `p`: 0 or under is clear air.
    fn at(&self, p: V3, octaves: u32) -> f64 {
        let mut e = -9.0f64;
        for l in self.lobes {
            let mut d = 0.0;
            for (k, at) in p.iter().enumerate() {
                let v = (at - mix(l.from[k], l.to[k], self.carried)) / (l.size[k] * self.grown);
                d += v * v;
            }
            e = e.max(1.0 - d.sqrt());
        }
        if e < -0.6 * self.bite {
            return -1.0;
        }
        let q = [p[0] / self.long, p[1], p[2] + self.churn];
        let w = [
            noise(self.seed + 1, q, self.freq * 0.7, 2) - 0.5,
            noise(self.seed + 2, q, self.freq * 0.7, 2) - 0.5,
        ];
        let q = [q[0] + 0.42 * w[0], p[1] + 0.42 * w[1], q[2]];
        let mut f = e + (noise(self.seed + 3, q, self.freq, octaves) - 0.5) * self.bite - self.gone;
        if self.holes > 0.0 {
            let h = noise(
                self.seed + 4,
                [q[0], q[1], self.churn * 0.5],
                self.freq * 0.8,
                3,
            );
            f -= self.holes * step(0.42, 0.72, h);
        }
        f
    }
}

/// Slices through a cloud, front to back.
const SLICES: u32 = 18;

/// What is seen of a cloud along one line. `matter` gives the colour and the heat of the stuff at a place.
fn look_through(
    cloud: &Cloud<'_>,
    x: f64,
    y: f64,
    thick: f64,
    matter: impl Fn(V3, f64) -> (V3, f64),
) -> Texel {
    let mut out = Texel::default();
    let dz = 2.0 / f64::from(SLICES);
    for k in 0..SLICES {
        let p = [x, y, 1.0 - (f64::from(k) + 0.5) * dz];
        let d = cloud.at(p, 4);
        if d <= 0.0 {
            continue;
        }
        let d = d.min(0.6);
        // The sky lights it from above: what lies over it takes light away.
        let over = cloud.at([p[0], p[1] + 0.13, p[2]], 2).max(0.0)
            + cloud.at([p[0], p[1] + 0.32, p[2]], 2).max(0.0);
        let sky = 1.0 - 0.72 * cover(over * 2.6);
        let (stuff, heat) = matter(p, d);
        let hot = step(0.25, 0.8, heat);
        let a = cover(d * thick * dz) * (1.0 - 0.82 * hot);
        let glow = fire(heat).map(|v| v * cover(d * thick * dz * 1.4));
        let here = Texel {
            c: [
                stuff[0] * sky * a + glow[0],
                stuff[1] * sky * a + glow[1],
                stuff[2] * sky * a + glow[2],
            ],
            a,
        };
        // What was met before is in front.
        out = here.under(out);
        if out.a > 0.985 {
            break;
        }
    }
    out
}

/// The lobes of torn smoke: longer than high, strewn along the wind (+x), the thin ones carried farther.
fn drifting(seed: u32, count: u32) -> Vec<Lobe> {
    let mut d = Dice::new(seed);
    (0..count)
        .map(|k| {
            let along = (f64::from(k) + 0.5) / f64::from(count) * 2.0 - 1.0;
            let from = [
                along * 0.42 - 0.1 + d.between(-0.08, 0.08),
                d.between(-0.22, 0.22) + along * 0.12,
                d.between(-0.25, 0.25),
            ];
            let thin = d.next();
            Lobe {
                from,
                to: [
                    from[0] + 0.1 + 0.22 * thin,
                    from[1] + 0.16 * thin + 0.04,
                    from[2],
                ],
                size: [
                    d.between(0.30, 0.46),
                    d.between(0.17, 0.30),
                    d.between(0.25, 0.4),
                ],
            }
        })
        .collect()
}

/// Torn smoke.
fn wisp(e: &SpriteCfg, n: &Plate<'_>, frame: u32) -> Vec<Texel> {
    let t = f64::from(frame) / f64::from(e.frames - 1);
    let lobes = drifting(e.seed, 5);
    let cloud = Cloud {
        seed: e.seed,
        lobes: &lobes,
        carried: t,
        grown: 0.86 + 0.34 * t,
        churn: t * 0.45,
        freq: 3.3,
        long: 2.1,
        bite: 1.45,
        gone: 0.04 + 0.20 * t * t,
        holes: 0.42 + 0.33 * t,
    };
    let stuff = e.colour.map(|v| n.curve.decode(v));
    n.paint(1, |x, y| {
        // Sheared by the wind: the top runs ahead.
        look_through(&cloud, x - 0.35 * y, y, e.thick(), |_, _| (stuff, 0.0)).faded(1.0 - 0.35 * t)
    })
}

/// Dust that rolls over the ground: small billows side by side, low and wide, torn at their edges.
fn dust(e: &SpriteCfg, n: &Plate<'_>, frame: u32) -> Vec<Texel> {
    const BILLOWS: u32 = 13;
    let t = f64::from(frame) / f64::from(e.frames - 1);
    let mut d = Dice::new(e.seed);
    let lobes: Vec<Lobe> = (0..BILLOWS)
        .map(|k| {
            let along = (f64::from(k) + d.next()) / f64::from(BILLOWS) * 2.0 - 1.0;
            let high = d.next() * (1.0 - 0.6 * along * along);
            let size = d.between(0.13, 0.25) * (1.0 - 0.25 * along.abs());
            let from = [along * 0.44, 0.16 * high - 0.16, d.between(-0.3, 0.3)];
            Lobe {
                from,
                to: [along * 0.66, from[1] + 0.05 + 0.24 * high, from[2]],
                size: [size * 1.25, size, size * 1.2],
            }
        })
        .collect();
    let cloud = Cloud {
        seed: e.seed,
        lobes: &lobes,
        carried: t,
        grown: 0.95 + 0.35 * t,
        churn: t * 0.5,
        freq: 4.8,
        long: 1.35,
        bite: 1.25,
        gone: 0.02 + 0.16 * t * t,
        holes: 0.30 + 0.38 * t,
    };
    let stuff = e.colour.map(|v| n.curve.decode(v));
    n.paint(1, |x, y| {
        // Grains of soil in it, more of them seen as it thins.
        let grain = noise(e.seed + 8, [x, y - 0.1 * t, t * 0.3], 26.0, 2);
        look_through(&cloud, x - 0.12 * y, y, e.thick(), |_, _| {
            (stuff.map(|v| v * (0.80 + 0.5 * grain)), 0.0)
        })
        .faded(
            (1.0 - 0.35 * t) * mix(1.0, step(0.15, 0.6, grain), 0.30 + 0.25 * t)
                // It lies on the ground.
                * step(-0.36, -0.20, y - 0.05 * t + 0.10 * (grain - 0.5)),
        )
    })
}

/// A burst of petrol and explosive: white for a moment, then soot takes over.
fn fireball(e: &SpriteCfg, n: &Plate<'_>, frame: u32) -> Vec<Texel> {
    let t = f64::from(frame) / f64::from(e.frames - 1);
    let mut d = Dice::new(e.seed);
    let lobes: Vec<Lobe> = (0..10)
        .map(|k| {
            let w = d.way();
            let far = d.between(0.22, 0.62);
            let s = d.between(0.17, 0.30) * if k < 3 { 1.25 } else { 1.0 };
            Lobe {
                from: [w[0] * 0.05, w[1] * 0.05 - 0.25, w[2] * 0.05],
                to: [
                    w[0] * far,
                    w[1] * far * 0.8 + 0.12 * far - 0.04,
                    w[2] * far * 0.7,
                ],
                size: [s, s * d.between(0.8, 1.3), s],
            }
        })
        .collect();
    let left = 1.0 - t;
    let ease = 1.0 - left * left * left;
    let cloud = Cloud {
        seed: e.seed,
        lobes: &lobes,
        carried: 0.12 + 0.88 * ease,
        grown: 0.46 + 0.78 * ease,
        churn: t * 0.8,
        freq: 2.9,
        long: 1.0,
        bite: 1.05,
        gone: 0.34 * t * t * t,
        holes: 0.42 * step(0.3, 1.0, t),
    };
    let soot = e.colour.map(|v| n.curve.decode(v));
    let burn = 1.80 - 8.6 * t + 10.0 * t * t - 4.0 * t * t * t;
    let mut rays = rays_of(e.seed + 40, 26, 1.5, 0.062);
    // The first moments are a torn burst with a few thin streaks, not a star; `burst` = how uneven it is.
    // It lasts as long as the rays are seen (`flash`; at frame 4 they are under a hundredth of the light).
    let burst = [1.0, 0.8, 0.45, 0.2]
        .get(frame as usize)
        .copied()
        .unwrap_or(0.0);
    if burst > 0.0 {
        let mut d = Dice::new(e.seed + 43);
        rays.retain_mut(|r| {
            r.long = (r.long * d.between(0.6, 2.3)).min(0.95);
            r.wide *= d.between(0.22, 0.50);
            d.next() < 0.36
        });
    }
    let flash = step(0.30, 0.04, t);
    n.paint(1, |x, y| {
        // It has gone farther one way than another.
        let (dx, dy) = (x, y + 0.2);
        let far = (dx * dx + dy * dy).sqrt().max(1e-6);
        let way = [dx / far, dy / far, 0.5 * far];
        let push =
            noise(e.seed + 44, way, 1.7, 2) - 0.5 + 0.55 * (noise(e.seed + 45, way, 5.5, 3) - 0.5);
        let k = 1.0 - 0.95 * burst * push * step(0.0, 0.2, far);
        let at = if burst > 0.0 {
            [dx * k, dy * k - 0.2]
        } else {
            [x, y]
        };
        let fumes = look_through(&cloud, at[0], at[1], e.thick(), |p, dense| {
            let q = [p[0], p[1] - 0.4 * t, p[2] + t];
            let uneven = noise(e.seed + 9, q, 3.4, 3);
            (soot, burn + (uneven - 0.5) * 1.9 + 0.7 * dense - 0.25)
        });
        // The rays shoot out and are gone.
        let near = 0.62 + 2.4 * t;
        let ray = petals(&rays, [x / near, (y + 0.2) / near], e.seed + 41) * flash;
        fumes
            .under(Texel {
                c: fire(ray * 1.5).map(|v| v * step(0.0, 0.4, ray)),
                a: 0.0,
            })
            .faded(1.0 - 0.62 * step(0.62, 1.0, t))
    })
}

// ---------------------------------------------------------------- flames and flashes

/// A tongue of a flash: its way, how long and how wide.
struct Petal {
    way: V2,
    long: f64,
    wide: f64,
}

/// Short uneven rays all round.
fn rays_of(seed: u32, count: u32, size: f64, wide: f64) -> Vec<Petal> {
    let mut d = Dice::new(seed);
    (0..count)
        .map(|_| {
            let w = d.way();
            let l = (w[0] * w[0] + w[1] * w[1]).sqrt().max(0.05);
            Petal {
                way: [w[0] / l, w[1] / l],
                long: (0.18 + 0.55 * d.next() * d.next()) * size,
                wide: d.between(0.5, 1.0) * wide,
            }
        })
        .collect()
}

/// The heat of tongues that start in the origin: 0 outside, over 1 inside near the start.
fn petals(all: &[Petal], p: V2, seed: u32) -> f64 {
    let ragged = [
        noise(seed, [p[0], p[1], 0.3], 5.0, 3) - 0.5,
        noise(seed + 1, [p[0], p[1], 0.7], 5.0, 3) - 0.5,
    ];
    let mut heat = 0.0f64;
    for t in all {
        let s = (p[0] * t.way[0] + p[1] * t.way[1]) / t.long;
        // The farther out, the more it is torn.
        let s = s + ragged[0] * 0.45 * clamp01(s);
        if !(0.0..1.0).contains(&s) {
            continue;
        }
        let side = p[1] * t.way[0] - p[0] * t.way[1] + ragged[1] * 0.17 * s * t.long.min(0.8);
        let half = t.wide * (s.sqrt() * (1.0 - s) * (1.0 - 0.45 * s) * 2.9 + 0.10 * (1.0 - s));
        let v = side / half.max(1e-6);
        let inner = 1.0 - v * v;
        if inner > 0.0 {
            heat = heat.max(inner.sqrt() * (1.25 - 0.95 * s));
        }
    }
    heat
}

/// A flash seen from the side, pointing along +x from the left edge.
fn muzzle(e: &SpriteCfg, n: &Plate<'_>, variant: u32) -> Vec<Texel> {
    let mut d = Dice::new(e.seed + variant * 97);
    let seed = e.seed + variant * 97 + 50;
    let long = f64::from(n.w) / f64::from(n.h) * 2.0;
    // The longest spike, how wide a spike is, how many, and how steep they stand (side over forward).
    let (reach, wide, spikes, steep) = match e.kind {
        SpriteKind::MuzzleRifle => (0.86, 0.075, 7, 0.75),
        SpriteKind::MuzzleMachineGun => (0.80, 0.085, 10, 1.7),
        _ => (0.84, 0.17, 12, 1.05),
    };
    let all: Vec<Petal> = (0..spikes)
        .map(|k| {
            // Fanned out evenly but not neatly; the first one is the shot itself.
            let fan = if k == 0 {
                d.between(-0.05, 0.05)
            } else {
                (f64::from(k) - 0.5 + d.between(-0.45, 0.45)) / f64::from(spikes - 1) * 2.0 - 1.0
            };
            let slope = fan * steep;
            let l = (1.0 + slope * slope).sqrt();
            let long = long
                * if k == 0 {
                    reach * d.between(0.9, 1.0)
                } else {
                    reach * d.between(0.30, 0.78) * (1.0 - 0.55 * fan.abs())
                };
            Petal {
                way: [1.0 / l, slope / l],
                // It stays inside the picture.
                long: long.min(0.86 * l / slope.abs().max(1e-3)),
                wide: wide * if k == 0 { 1.5 } else { d.between(0.6, 1.1) },
            }
        })
        .collect();
    let cannon = e.kind == SpriteKind::MuzzleCannon;
    let soot = e.colour.map(|v| n.curve.decode(v));
    n.paint(3, |x, y| {
        let p = [(x + 1.0) * long / 2.0 - 0.08, y];
        let mut heat = petals(&all, p, seed);
        // The gas is not even inside.
        heat *= 0.66 + 0.68 * noise(seed + 2, [p[0], p[1], 0.0], 4.2, 3);
        let core = {
            let c = [(p[0] - 1.1 * wide) / (3.4 * wide), p[1] / (1.05 * wide)];
            1.0 - (c[0] * c[0] + c[1] * c[1]).sqrt()
        };
        heat = heat.max(clamp01(core * 1.8) * 1.6);
        let lit = step(0.02, 0.45, heat);
        let out = Texel {
            c: fire(heat * 1.25 + 0.12).map(|v| v * lit),
            a: 0.18 * lit,
        };
        if !cannon {
            return out;
        }
        // Dark gas round the fire.
        let s = p[0] / (long * 0.8);
        let v = p[1] / (0.20 + 0.50 * s);
        let m = noise(seed + 3, [p[0], p[1], 0.5], 3.0, 4);
        let g = step(0.52, 0.95, m + 0.30 - 0.55 * v * v)
            * step(0.0, 0.12, s)
            * step(1.12, 0.55, s)
            * 0.5;
        Texel {
            c: soot.map(|v| v * g),
            a: g,
        }
        .under(out)
    })
}

/// Lattice cells the flame climbs in one round of the book.
const FLAME_ROUND: i32 = 4;

/// Tongues of fire over a burning thing; the last frame runs on into the first.
fn flame(e: &SpriteCfg, n: &Plate<'_>, frame: u32) -> Vec<Texel> {
    let t = f64::from(frame) / f64::from(e.frames);
    let soot = e.colour.map(|v| n.curve.decode(v));
    // Noise that climbs and comes round after one book; `f` = lattice points a unit.
    let climbing = |seed: u32, x: f64, y: f64, f: V2, octaves: u32| {
        let q = |v: f64| (v * 256.0).floor() as i32;
        let v = fbm3(
            seed,
            q(x * f[0] + 40.0),
            q(f64::from(FLAME_ROUND) * (2.0 + t) - y * f[1]),
            0,
            octaves,
            Wrap {
                x: 0,
                y: FLAME_ROUND,
            },
        );
        clamp01((f64::from(v) / 4096.0 - 0.5) * 1.8 + 0.5)
    };
    // Tongues that rise and drop back in turn.
    let tongues: Vec<V2> = (0..4u32)
        .map(|k| {
            let at = -0.48 + 0.32 * f64::from(k);
            let up = climbing(e.seed + 10 + k, 0.0, 0.0, [1.0, 1.0], 1);
            [at, 0.40 + 0.54 * up * (1.0 - at.abs() * 0.7)]
        })
        .collect();
    n.paint(2, |x, y| {
        // 0 at the foot, 1 at the top.
        let h = (y + 0.93) / 1.86;
        if h <= 0.0 {
            return Texel::default();
        }
        let sway = climbing(e.seed + 1, x * 0.3, h, [1.0, 1.7], 2) - 0.5;
        let curl = climbing(e.seed + 2, x, h, [2.6, 3.2], 2) - 0.5;
        let px = x + sway * 0.75 * h + curl * 0.42 * h.sqrt();
        let mut body = -1.0f64;
        for [at, height] in &tongues {
            let s = h / height;
            let half = 0.27 * (1.0 - s * 0.85).max(0.02);
            let v = (px - at * (1.0 - 0.45 * h)) / half;
            body = body.max(1.0 - 0.55 * v * v - 0.75 * s);
        }
        let grain = climbing(e.seed + 5, px, h, [4.6, 3.4], 4);
        // Dark threads between the tongues.
        let thread = 1.0 - (2.0 * climbing(e.seed + 6, px, h, [3.6, 1.9], 3) - 1.0).abs();
        let heat = body + (grain - 0.5) * 1.55 * (0.45 + 0.55 * h) - 0.30 * step(0.75, 1.0, thread);
        let foot = step(0.0, 0.16, h - 0.10 * grain - 0.16 * x * x);
        let lit = step(0.02, 0.34, heat) * foot;
        let smoke = step(-0.42, 0.05, heat) * (1.0 - lit) * step(0.25, 0.7, h) * step(1.0, 0.8, h);
        let f = fire(0.36 + heat * 0.98);
        Texel {
            c: [0, 1, 2].map(|k| f[k] * lit + soot[k] * 0.30 * smoke),
            a: 0.14 * lit + 0.30 * smoke,
        }
    })
}

/// A thin streak along +x, its head to the right.
fn spark(e: &SpriteCfg, n: &Plate<'_>, variant: u32) -> Vec<Texel> {
    let seed = e.seed + variant * 31;
    let mut d = Dice::new(seed);
    let bend = d.between(-0.2, 0.2);
    let wide = d.between(0.14, 0.22);
    let tail = d.between(1.5, 1.8);
    n.paint(3, |x, y| {
        let s = (x + tail - 0.92) / tail;
        if !(0.0..1.0).contains(&s) {
            return Texel::default();
        }
        let y = y + bend * s * (1.0 - s) + 0.12 * (noise(seed, [x, 0.0, 0.0], 3.0, 2) - 0.5);
        // A round head and a thin tail.
        let end = clamp01((s - 0.72) / 0.28);
        let half = wide * s * (1.0 - end * end).sqrt();
        let v = (y / half.max(1e-4)).abs();
        let broken =
            0.55 + 0.45 * step(0.25, 0.5, noise(seed + 1, [x, 0.0, 0.0], 7.0, 2) + 0.4 * s);
        let heat = clamp01(1.0 - v) * broken * (0.4 + 1.3 * s);
        // The light runs out towards the tail.
        let lit = step(0.0, 0.3, heat) * (0.06 + 0.94 * s * s);
        Texel {
            c: fire(0.35 + heat).map(|c| c * lit),
            a: 0.05 * lit,
        }
    })
}

/// Hot crumbs with a little glow round them.
fn ember(e: &SpriteCfg, n: &Plate<'_>, variant: u32) -> Vec<Texel> {
    let seed = e.seed + variant * 31;
    let mut d = Dice::new(seed);
    // Place, size, and how much longer than wide.
    let crumbs: Vec<[f64; 4]> = (0..2 + variant % 3)
        .map(|k| {
            let (far, size) = if k == 0 {
                (0.12, (0.16, 0.22))
            } else {
                (0.5, (0.07, 0.13))
            };
            [
                d.between(-far, far),
                d.between(-far, far),
                d.between(size.0, size.1),
                d.between(0.5, 1.6),
            ]
        })
        .collect();
    n.paint(3, |x, y| {
        let r = 1.0 + 1.3 * (noise(seed, [x, y, 0.0], 7.0, 2) - 0.5);
        let (mut heat, mut glow) = (0.0f64, 0.0f64);
        for c in &crumbs {
            let (dx, dy) = ((x - c[0]) * c[3].max(1.0), (y - c[1]) / c[3].min(1.0));
            let l = (dx * dx + dy * dy).sqrt() / (c[2] * r);
            heat = heat.max(1.0 - l);
            glow = glow.max(clamp01(1.0 - l / 3.2) * c[2] * 4.0);
        }
        let lit = step(0.0, 0.35, heat);
        let f = fire(0.75 + heat);
        let halo = [0.16, 0.035, 0.004];
        Texel {
            c: [0, 1, 2].map(|k| f[k] * lit + halo[k] * glow * glow),
            a: 0.10 * lit,
        }
    })
}

/// The soft round dot of the particles of before, so that an effect without a picture looks as it did.
fn dot(n: &Plate<'_>) -> Vec<Texel> {
    // It ends at the side by itself.
    n.paint_to(0.0, 1, |x, y| {
        let t = clamp01(1.0 - (x * x + y * y).sqrt());
        let s = t * t * (3.0 - 2.0 * t);
        Texel { c: [s; 3], a: s }
    })
}

// ---------------------------------------------------------------- earth

/// A lump cut by flat faces.
struct Lump {
    faces: Vec<(V3, f64)>,
}

impl Lump {
    fn new(d: &mut Dice) -> Self {
        let squash = [d.between(0.8, 1.25), d.between(0.6, 0.95), 0.9];
        let faces = (0..15)
            .map(|_| {
                let w = d.way();
                let n = [w[0] / squash[0], w[1] / squash[1], w[2] / squash[2]];
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                (n.map(|v| v / l), d.between(0.47, 0.70) / l)
            })
            .collect();
        Self { faces }
    }

    /// The way the surface looks at (x, y), or nothing beside the lump.
    fn at(&self, x: f64, y: f64) -> Option<V3> {
        let (mut top, mut back, mut n) = (0.95f64, -0.95f64, [0.0, 0.0, 1.0]);
        for (w, far) in &self.faces {
            let rest = far - w[0] * x - w[1] * y;
            if w[2].abs() < 1e-3 {
                if rest < 0.0 {
                    return None;
                }
            } else if w[2] > 0.0 {
                let z = rest / w[2];
                if z < top {
                    top = z;
                    n = *w;
                }
            } else {
                back = back.max(rest / w[2]);
            }
        }
        (top > back && x * x + y * y < 0.84).then_some(n)
    }
}

/// A stone or a torn piece.
fn chunk(e: &SpriteCfg, n: &Plate<'_>, variant: u32) -> Vec<Texel> {
    let mut d = Dice::new(e.seed + variant * 61);
    let lump = Lump::new(&mut d);
    let colour = e.colour.map(|v| n.curve.decode(v));
    let seed = e.seed + variant * 61 + 5;
    n.paint(3, |x, y| {
        let r = [
            0.10 * (noise(seed, [x, y, 0.0], 5.0, 3) - 0.5),
            0.10 * (noise(seed + 1, [x, y, 0.0], 5.0, 3) - 0.5),
        ];
        let Some(w) = lump.at(x + r[0], y + r[1]) else {
            return Texel::default();
        };
        let grain = noise(seed + 2, [x, y, 0.0], 9.0, 3);
        let light = (0.62 + 0.62 * w[1] + 0.25 * w[2]).max(0.22) * (0.70 + 0.6 * grain);
        Texel {
            c: colour.map(|v| v * light),
            a: 1.0,
        }
    })
}

/// A thing thrown out of the ground: it starts at the foot and falls back.
struct Thrown {
    /// How far to the side and up the blow would carry it if it did not fall, picture halves.
    reach: V2,
    start: f64,
    size: f64,
    shade: f64,
    /// A stone with corners, not a grain of soil.
    stone: bool,
}

/// How far it falls in a whole book, picture halves.
const FALL: f64 = 2.35;

impl Thrown {
    fn at(&self, t: f64) -> V2 {
        // The air stops it soon: most of the way is made in the first third.
        let k = (1.0 - t) * (1.0 - t);
        let way = 1.0 - k * k;
        [
            self.start + self.reach[0] * way,
            self.reach[1] * way - FALL * t * t,
        ]
    }
}

/// One spray of the fountain.
struct Jet {
    lean: f64,
    high: f64,
    wide: f64,
    start: f64,
}

/// The sprays of a fountain.
struct Fountain {
    jets: Vec<Jet>,
}

impl Fountain {
    fn new(d: &mut Dice, count: u32) -> Self {
        let jets = (0..count)
            .map(|k| {
                let lean = (f64::from(k) + d.next()) / f64::from(count) * 2.0 - 1.0;
                Jet {
                    lean: lean * 0.90,
                    high: (1.0 - 0.50 * lean * lean) * d.between(0.28, 1.0),
                    wide: d.between(0.015, 0.09),
                    start: lean * 0.05,
                }
            })
            .collect();
        Self { jets }
    }

    /// Reach and start of a grain in one of the sprays, `slow` = the least of its height.
    fn throw(&self, d: &mut Dice, slow: f64) -> (V2, f64) {
        let j = &self.jets[(d.next() * self.jets.len() as f64) as usize];
        let u = slow + (1.0 - slow) * d.next();
        let off = (d.next() + d.next() - 1.0) * j.wide;
        // Of one blow: what is twice as fast is twice as far, so a spray stays a straight spear until it falls.
        ([(j.lean + off) * u, 2.4 * j.high * u], j.start)
    }
}

/// A coarse map of how much dust hangs where: x from -1 to 1, y from 0 up to 2.
struct Haze {
    cells: Vec<f64>,
}

impl Haze {
    const SIDE: usize = 80;

    fn new() -> Self {
        Self {
            cells: vec![0.0; Self::SIDE * Self::SIDE],
        }
    }

    fn puff(&mut self, p: V2, r: f64, weight: f64) {
        let side = Self::SIDE as f64;
        let cell = |v: f64| v * side / 2.0;
        let (cx, cy, cr) = (cell(p[0] + 1.0), cell(p[1]), cell(r));
        let lo = |v: f64| (v - cr).floor().max(0.0) as usize;
        let hi = |v: f64| ((v + cr).floor().max(0.0) as usize + 1).min(Self::SIDE);
        for gy in lo(cy)..hi(cy) {
            for gx in lo(cx)..hi(cx) {
                let (dx, dy) = ((gx as f64 + 0.5 - cx) / cr, (gy as f64 + 0.5 - cy) / cr);
                let k = 1.0 - dx * dx - dy * dy;
                if k > 0.0 {
                    self.cells[gy * Self::SIDE + gx] += weight * k * k;
                }
            }
        }
    }

    fn at(&self, x: f64, y: f64) -> f64 {
        let side = Self::SIDE as f64;
        let (gx, gy) = ((x + 1.0) * side / 2.0 - 0.5, y * side / 2.0 - 0.5);
        let (ix, iy) = (gx.floor(), gy.floor());
        let get = |ix: f64, iy: f64| {
            if ix < 0.0 || iy < 0.0 || ix >= side || iy >= side {
                0.0
            } else {
                self.cells[iy as usize * Self::SIDE + ix as usize]
            }
        };
        mix(
            mix(get(ix, iy), get(ix + 1.0, iy), gx - ix),
            mix(get(ix, iy + 1.0), get(ix + 1.0, iy + 1.0), gx - ix),
            gy - iy,
        )
    }
}

/// Height of the ground in the picture of the earth, over its lower side.
const FOOT: f64 = 0.07;

/// A shell in the ground: sprays of soil and stones go up, spread, and fall; dust hangs where they were.
fn earth(e: &SpriteCfg, n: &Plate<'_>, frame: u32) -> Vec<Texel> {
    let life = (f64::from(frame) + 0.75) / f64::from(e.frames);
    // It bursts out faster than it falls.
    let t = life * (0.80 + 0.20 * life);
    let mut d = Dice::new(e.seed);
    let fountain = Fountain::new(&mut d, 19);
    let mut haze = Haze::new();
    for _ in 0..900 {
        let (reach, start) = fountain.throw(&mut d, 0.02);
        let far = clamp01(reach[1] / 2.1);
        // It goes up with the soil, then hangs in the air and sinks slowly.
        let stop = d.between(0.12, 0.42);
        let s = t.min(stop);
        let grain = Thrown {
            reach,
            start,
            size: 0.0,
            shade: 0.0,
            stone: false,
        };
        let mut p = grain.at(s);
        let hang = (t - s).max(0.0);
        p[0] += reach[0] * 0.12 * hang + 0.10 * hang;
        p[1] = (p[1] * (1.0 - 0.62 * hang)).max(0.0);
        let r = 0.028 + 0.035 * d.next() + 0.15 * hang;
        haze.puff(
            p,
            r,
            // Thick at the foot, thin at the end of a spray.
            0.0036 / (r * r) * (1.0 - 0.72 * step(0.0, 0.85, hang)) * (1.0 - 0.85 * far),
        );
    }
    let soil = e.colour.map(|v| n.curve.decode(v));
    let pale = mix3(soil, [0.50, 0.41, 0.29], 0.68);
    let dark = soil.map(|v| v * 0.62);
    // From the fifth frame on the dust is torn: ragged at its sides, full of holes and grains, thin outside.
    let torn = step(0.3125, 0.46, life);
    let paler = mix3(pale, [0.60, 0.50, 0.36], 0.50 * torn);
    let flash = step(0.27, 0.05, life);
    let mut rays = rays_of(e.seed + 70, 20, 1.05, 0.055);
    for p in &mut rays {
        p.way[1] = p.way[1].abs();
        p.long *= 0.75;
    }
    let mut out = n.paint(1, |x, y| {
        let y = y + 1.0 - FOOT;
        let q = [x - 0.10 * t, y - 1.1 * t, t * 0.7];
        let w = [
            noise(e.seed + 1, q, 4.0, 3) - 0.5,
            noise(e.seed + 2, q, 4.0, 3) - 0.5,
        ];
        let k = 0.35 + 1.0 * step(0.1, 0.7, life);
        let mut p = [x + 0.17 * k * w[0], y + 0.21 * k * w[1]];
        let (mut hole, mut crumb) = (0.5, 0.5);
        if torn > 0.0 {
            let v = [x, y - 0.5 * t, q[2]];
            p[0] += 0.20 * torn * (noise(e.seed + 6, v, 10.0, 4) - 0.5);
            p[1] += 0.20 * torn * (noise(e.seed + 7, v, 10.0, 4) - 0.5);
            hole = noise(e.seed + 8, [p[0], p[1] - 0.5 * t, q[2]], 5.0, 5);
            crumb = noise(e.seed + 9, [x, y - 0.9 * t, q[2]], 30.0, 2);
        }
        if p[1] < -0.07 {
            return Texel::default();
        }
        // Torn along the way it flies at first, later any way.
        let ray = [
            1.5 * p[0] / (y.max(0.0) + 0.28),
            0.45 * (p[0] * p[0] + p[1] * p[1]).sqrt() - 0.7 * t,
            q[2],
        ];
        let grain = mix(
            noise(e.seed + 4, ray, 5.0, 4),
            noise(e.seed + 3, [p[0] * 1.3, p[1] - 0.8 * t, q[2]], 7.0, 5),
            0.35 + 0.65 * step(0.25, 0.8, life),
        );
        let thin = 0.10 + 0.25 * life + 0.55 * life * life;
        let depth = haze.at(p[0], p[1]);
        // Fine soil in the air, not a skin.
        let fine = noise(e.seed + 5, [x, y - 0.9 * t, q[2]], 19.0, 3);
        let g = (depth * (0.35 + 1.3 * fine) * (0.12 + 2.0 * step(0.25, 0.85, grain))
            - thin * (1.0 - 0.45 * torn) * (1.25 - grain))
            .max(0.0);
        // The ground it stands on is seen from above: its near side is a torn bow, not a line.
        let bow = 0.13 * x * x - 0.06 + 0.16 * w[0];
        let bow = bow + torn * (0.05 + 0.34 * (hole - 0.5));
        let soft = 0.05 + 0.12 * life + 0.10 * torn;
        let mut a = cover(g * e.thick() * (1.0 - 0.45 * life)) * step(bow, bow + soft, y);
        if torn > 0.0 {
            // Where little hangs the holes are wide, in the thick of it they are small.
            let much = step(0.05, 1.5, depth);
            let open = step(
                0.36,
                0.62,
                0.62 * hole + 0.38 * crumb + 0.30 * much - 0.08 * life,
            );
            a *= mix(
                1.0,
                open * (0.58 + 0.42 * much) * (0.60 + 0.80 * crumb).min(1.0),
                torn,
            );
        }
        let over = cover(haze.at(p[0], p[1] + 0.12) * 1.6 + haze.at(p[0], p[1] + 0.3));
        let up = step(0.0, 0.9, y);
        let light = (1.0 - 0.62 * over * (1.0 - 0.4 * up)) * (0.62 + 0.75 * grain);
        let mut here = Texel {
            c: mix3(
                dark,
                paler,
                up * 0.8 + 0.2 * life + 0.15 * torn * (1.0 - up),
            )
            .map(|v| v * light * a),
            a,
        };
        if flash > 0.0 {
            // A small hot heart at the foot, seen through the soil.
            let ray = petals(&rays, [x, y - 0.03], e.seed + 71);
            let b = [x / 0.16, (y - 0.10) / 0.15];
            let ball = 1.0 - (b[0] * b[0] + b[1] * b[1]).sqrt();
            let heat = (ray * 1.1).max(ball * 1.5 + (grain - 0.5) * 1.3) * flash;
            let lit = step(0.05, 0.5, heat) * (1.0 - 0.45 * a);
            here = here.under(Texel {
                c: fire(heat * 1.2 + 0.1).map(|v| v * lit),
                a: 0.0,
            });
        }
        here.faded(1.0 - (0.7 - 0.45 * torn) * step(0.7, 1.0, life))
    });
    // The soil and the stones themselves, in front of the dust.
    for k in 0..4200 {
        let stone = k % 28 == 0;
        let (reach, start) = fountain.throw(&mut d, if stone { 0.25 } else { 0.05 });
        let g = Thrown {
            reach: if stone {
                [reach[0] * 1.12, reach[1] * 1.03]
            } else {
                reach
            },
            start: start + d.between(-0.025, 0.025),
            size: if stone {
                d.between(0.010, 0.024)
            } else {
                0.0018 + 0.0052 * d.next() * d.next()
            },
            shade: if stone {
                d.between(0.45, 1.0)
            } else {
                d.between(0.45, 2.1)
            },
            stone,
        };
        let p = g.at(t);
        // Seen from above they come down nearer and farther, not on one line.
        let near = f64::from(hash(e.seed + 10, k, 0, 0) >> 8) / 16_777_216.0;
        if p[1] >= 0.10 * p[0] * p[0] - 0.02 + 0.13 * torn * near * near {
            n.streak(&mut out, &g, t, soil);
        }
    }
    out
}

// ---------------------------------------------------------------- plates and atlas

/// The room of one frame, inside its gutter.
struct Plate<'a> {
    w: u32,
    h: u32,
    curve: &'a Curve,
}

impl Plate<'_> {
    /// Paint a frame. The painter gets x and y from -1 to 1, y up; `fine` x `fine` samples a texel. The last texels
    /// at the side fade out, so that nothing is ever cut off.
    fn paint(&self, fine: u32, f: impl Fn(f64, f64) -> Texel) -> Vec<Texel> {
        self.paint_to(7.0, fine, f)
    }

    /// As `paint`, with `edge` texels of fading at the side.
    fn paint_to(&self, edge: f64, fine: u32, f: impl Fn(f64, f64) -> Texel) -> Vec<Texel> {
        let mut out = Vec::with_capacity((self.w * self.h) as usize);
        let k = f64::from(fine);
        for ty in 0..self.h {
            for tx in 0..self.w {
                let mut sum = Texel::default();
                for s in 0..fine * fine {
                    let sx = f64::from(tx) + (f64::from(s % fine) + 0.5) / k;
                    let sy = f64::from(ty) + (f64::from(s / fine) + 0.5) / k;
                    let t = f(
                        sx * 2.0 / f64::from(self.w) - 1.0,
                        1.0 - sy * 2.0 / f64::from(self.h),
                    );
                    for c in 0..3 {
                        sum.c[c] += t.c[c];
                    }
                    sum.a += t.a;
                }
                let side = tx.min(self.w - 1 - tx).min(ty).min(self.h - 1 - ty);
                let fade = if edge > 0.0 {
                    step(0.0, edge, f64::from(side))
                } else {
                    1.0
                };
                out.push(sum.faded(fade / (k * k)));
            }
        }
        out
    }

    /// A clod in flight at `t`, drawn from where it was a moment ago to where it is.
    fn streak(&self, out: &mut [Texel], g: &Thrown, t: f64, soil: V3) {
        let half = f64::from(self.w) / 2.0;
        let px = |p: V2| {
            [
                (p[0] + 1.0) * half,
                f64::from(self.h) - (p[1] + FOOT) * half,
            ]
        };
        // A stone is sharp, soil is a line.
        let ago = if g.stone { 0.004 } else { 0.018 };
        let (a, b) = (px(g.at(t)), px(g.at((t - ago).max(0.0))));
        let r = (g.size * half).max(0.45);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let long = dx * dx + dy * dy;
        let x0 = (a[0].min(b[0]) - r - 1.0).max(8.0) as u32;
        let y0 = (a[1].min(b[1]) - r - 1.0).max(8.0) as u32;
        let x1 = ((a[0].max(b[0]) + r + 2.0).max(0.0) as u32).min(self.w - 8);
        let y1 = ((a[1].max(b[1]) + r + 2.0).max(0.0) as u32).min(self.h - 8);
        for y in y0..y1 {
            for x in x0..x1 {
                let p = [f64::from(x) + 0.5 - a[0], f64::from(y) + 0.5 - a[1]];
                let s = if long > 0.0 {
                    clamp01((p[0] * dx + p[1] * dy) / long)
                } else {
                    0.0
                };
                let q = [p[0] - s * dx, p[1] - s * dy];
                let far = if g.stone {
                    // It has corners.
                    let c = [
                        q[0] + g.shade * 0.4 * q[1],
                        q[1] - (g.shade - 0.8) * 0.8 * q[0],
                    ];
                    (c[0].abs() + c[1].abs() * 0.75).max(c[1].abs() * 1.15)
                } else {
                    (q[0] * q[0] + q[1] * q[1]).sqrt()
                };
                let k = clamp01(r * (1.0 - 0.6 * s) + 0.5 - far) * (1.0 - 0.6 * s);
                if k > 0.0 {
                    let top = if g.stone {
                        1.0 - 0.45 * clamp01(q[1] / r)
                    } else {
                        0.8
                    };
                    let i = (y * self.w + x) as usize;
                    out[i] = out[i].under(Texel {
                        c: soil.map(|v| v * g.shade * top * 0.62 * k),
                        a: k,
                    });
                }
            }
        }
    }
}

/// The texels of a frame inside its gutter: x, y, width, height.
pub fn frame_rect(s: &SpritesCfg, e: &SpriteCfg, frame: u32) -> (u32, u32, u32, u32) {
    let g = s.gutter;
    (
        (e.cell.0 + frame % e.columns * e.span.0) * s.cell_px + g,
        (e.cell.1 + frame / e.columns * e.span.1) * s.cell_px + g,
        e.span.0 * s.cell_px - 2 * g,
        e.span.1 * s.cell_px - 2 * g,
    )
}

fn frame(s: &SpritesCfg, e: &SpriteCfg, i: u32, curve: &Curve) -> Vec<Texel> {
    let (_, _, w, h) = frame_rect(s, e, i);
    let n = Plate { w, h, curve };
    match e.kind {
        SpriteKind::Dot => dot(&n),
        SpriteKind::Fireball => fireball(e, &n, i),
        SpriteKind::Flame => flame(e, &n, i),
        SpriteKind::Earth => earth(e, &n, i),
        SpriteKind::Wisp => wisp(e, &n, i),
        SpriteKind::Dust => dust(e, &n, i),
        SpriteKind::Chunk => chunk(e, &n, i),
        SpriteKind::Spark => spark(e, &n, i),
        SpriteKind::Ember => ember(e, &n, i),
        SpriteKind::MuzzleRifle | SpriteKind::MuzzleMachineGun | SpriteKind::MuzzleCannon => {
            muzzle(e, &n, i)
        }
    }
}

/// The whole atlas. Every entry has a thread of its own; they share nothing, so the order does not matter.
///
/// # Panics
/// When a painter panics.
pub fn render(s: &SpritesCfg) -> Image {
    let curve = Curve::default();
    let mut img = Image::new(s.size.0, s.size.1, [0; 4]);
    let done: Vec<Vec<Vec<Texel>>> = std::thread::scope(|scope| {
        let jobs: Vec<_> = s
            .entries
            .iter()
            .map(|e| {
                let curve = &curve;
                scope.spawn(move || (0..e.frames).map(|i| frame(s, e, i, curve)).collect())
            })
            .collect();
        jobs.into_iter()
            .map(|j| j.join().expect("a painter"))
            .collect()
    });
    for (e, frames) in s.entries.iter().zip(done) {
        for (i, texels) in frames.iter().enumerate() {
            let (x, y, w, _) = frame_rect(s, e, i as u32);
            for (k, t) in texels.iter().enumerate() {
                let k = k as u32;
                let a = (clamp01(t.a) * 255.0 + 0.5).floor() as u8;
                let c = t.c.map(|v| curve.encode(clamp01(v)));
                img.set(x + k % w, y + k / w, [c[0], c[1], c[2], a]);
            }
        }
    }
    img
}
