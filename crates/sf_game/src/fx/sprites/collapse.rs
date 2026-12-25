//! The dust of a structure that comes down (WP11.14l-3, the block `collapse` of `wrecks.ron`): pieces of the atlas that
//! start along its four sides and on its floor, each on the ground it stands on, and roll outward and up.
//!
//! Worked out anew every frame from the age of the rubble, with no memory. It has a budget of its own: over it every
//! piece is drawn smaller by as much, so that nothing jumps.

use crate::collapse::{CollapseLooks, DustFrom, DustRow};

use super::*;

/// The most pieces of all clouds together. When they want more, every cloud leaves out the same share of its pieces, down
/// to `THINNED_TO` of the room: the choice is even in each row of a cloud, but not exact.
const MOST: usize = SPRITE_CAPACITY / 4;
const THINNED_TO: f32 = 0.95;
/// A cloud takes its room from the standing fires over so many seconds, and gives it back over as many.
const EASE_S: f32 = 0.5;

/// A wisp of the atlas is a flat streak in the middle of its cell. As a puff it is drawn this much narrower, so that it is
/// about as high as wide, turned any way, and only the part of the height that has anything in it.
const PUFF: &str = "wisp";
const PUFF_WIDE: f32 = 0.62;
const PUFF_PART: f32 = 0.6;
/// Over so many metres before a surface a puff fades out.
const PUFF_FADE_M: f32 = 1.4;
/// The foot of the cloud shows this share of its light, and from this height on it is as light as its row says, metres.
const FOOT_LIGHT: f32 = 0.5;
const LIGHT_FROM_M: f32 = 7.0;
/// From this share of its life on a puff grows thinner, to nothing at its end.
const THINS_FROM: f32 = 0.35;

/// A structure that comes down this frame.
pub(in crate::fx) struct Falling<'a> {
    pub seed: u64,
    /// The middle of its footprint, metres, and half its sides.
    pub at: [f32; 2],
    pub half: [f32; 2],
    /// Seconds since its death.
    pub age: f32,
    /// What its ground makes of the colour of earth.
    pub tint: [f32; 3],
    pub height: &'a dyn Fn(f32, f32) -> f32,
}

pub(super) struct Clouds {
    looks: CollapseLooks,
    /// The entry of each row and its linear colour.
    rows: Vec<(u8, [f32; 3])>,
    long_s: f32,
    /// With the height of the ground under it.
    live: Vec<(Live, f32)>,
    /// With how far from the eye it is.
    drawn: Vec<(f32, SpriteInstance)>,
    out: Vec<SpriteInstance>,
    px: f32,
    /// The pieces all clouds of the frame would have.
    wanted: u32,
    /// How far the clouds of the frame have come in, together: 1 and more is wholly.
    come_in: f32,
    /// The pixels the standing fires give up for them.
    taken_px: f32,
}

/// From 0 to 1 at the start of a life and back at its end, over [`EASE_S`] or half of a short life.
fn ease(age: f32, life: f32) -> f32 {
    let t = (age.min(life - age) / EASE_S.min(0.5 * life)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How many pieces the row `d` has round a footprint with these half sides.
fn pieces(d: &DustRow, [hx, hz]: [f32; 2]) -> u32 {
    let n = match d.from {
        DustFrom::Sides => 4.0 * (hx + hz) / d.every_m,
        DustFrom::Floor | DustFrom::Middle => 4.0 * hx * hz / (d.every_m * d.every_m),
    };
    (n.round() as u32).max(1)
}

impl Clouds {
    pub(super) fn new(looks: &CollapseLooks, entries: &[SpriteEntry]) -> Result<Clouds, String> {
        let row = |d: &DustRow| {
            let i = entries.iter().position(|e| e.name == d.entry);
            let missing = || format!("wrecks.ron: collapse: the atlas has no \"{}\"", d.entry);
            // The clods of the atlas are darker than its earth.
            let light = if d.entry == "chunk" { CLOD_LIGHT } else { 1.0 };
            let colour = linear(d.colour).map(|c| c * light);
            Ok::<_, String>((i.ok_or_else(missing)? as u8, colour))
        };
        Ok(Clouds {
            rows: looks.dust.iter().map(row).collect::<Result<_, _>>()?,
            long_s: looks.dust_seconds(),
            looks: looks.clone(),
            live: Vec::with_capacity(MOST),
            drawn: Vec::with_capacity(MOST),
            out: Vec::with_capacity(MOST),
            px: 0.0,
            wanted: 0,
            come_in: 0.0,
            taken_px: 0.0,
        })
    }

    #[cfg(test)]
    pub(super) fn room(&self) -> usize {
        self.live.capacity() + self.drawn.capacity() + self.out.capacity()
    }

    pub(super) fn begin(&mut self) {
        self.live.clear();
        (self.wanted, self.come_in) = (0, 0.0);
    }

    /// Counts a cloud of the frame, before the first [`Clouds::add`].
    pub(super) fn want(&mut self, half: [f32; 2]) {
        self.wanted += self.looks.dust.iter().map(|d| pieces(d, half)).sum::<u32>();
    }

    /// Where each living piece belongs and started.
    #[cfg(test)]
    pub(super) fn places(&self) -> Vec<([f32; 2], Vec3)> {
        let of = |(l, _): &(Live, f32)| (l.source.0, l.start);
        self.live.iter().map(of).collect()
    }

    /// Whether a structure that died `age` seconds ago still has dust in the air.
    pub(super) fn lasts(&self, age: f32) -> bool {
        age < self.long_s
    }

    pub(super) fn add(&mut self, f: &Falling<'_>, entries: &[SpriteEntry]) {
        let [hx, hz] = f.half;
        self.come_in += ease(f.age, self.long_s);
        // By the whole number of pieces, not by what is in the air, so that a piece stays in or out all its life.
        let share = match self.wanted as usize {
            0..=MOST => 1.0,
            n => THINNED_TO * MOST as f32 / n as f32,
        };
        for (k, (d, (entry, colour))) in self.looks.dust.iter().zip(&self.rows).enumerate() {
            let e = &entries[usize::from(*entry)];
            let n = pieces(d, f.half);
            let first = Dice::of(f.seed, 40 + k, 0).next();
            for i in 0..n {
                // Steps of the root of two leave them out evenly along the row, and not with the golden ratio below.
                if share < 1.0 && (i as f32 * 0.414_213_56 + first).fract() >= share {
                    continue;
                }
                let mut dice = Dice::of(f.seed, 20 + k, i);
                let wait = (d.delay_ms as f32 + dice.next() * d.jitter_ms as f32) * 0.001;
                let (age, life) = (f.age - wait, d.time_ms as f32 * 0.001);
                if !(0.0..life).contains(&age) || self.live.len() == MOST {
                    continue;
                }
                let ([x, z], way) = match d.from {
                    // Evenly round, so that there is no gap; out from its side, a little to left or right.
                    DustFrom::Sides => {
                        let (at, out) =
                            on_the_edge((i as f32 + 0.6 * dice.next()) / n as f32, [hx, hz]);
                        let aside = 0.9 * (dice.next() - 0.5);
                        (at, [out[0] - out[1] * aside, out[1] + out[0] * aside])
                    }
                    // Steps of the golden ratio leave neither heaps nor holes.
                    DustFrom::Floor | DustFrom::Middle => {
                        let part = if d.from == DustFrom::Floor { 1.0 } else { 0.4 };
                        let x = (i as f32 * 0.618_034 + 0.3 * dice.next()).fract();
                        let z = (i as f32 + dice.next()) / n as f32;
                        let turn = dice.next() * std::f32::consts::TAU;
                        let at = [(2.0 * x - 1.0) * hx * part, (2.0 * z - 1.0) * hz * part];
                        (at, [turn.cos(), turn.sin()])
                    }
                };
                let (x, z) = (f.at[0] + x, f.at[1] + z);
                let ground = (f.height)(x, z);
                let puff = e.name == PUFF;
                // Large and small ones, or it looks like a row of the same.
                let size = d.size
                    * if puff {
                        0.6 + dice.next()
                    } else {
                        0.8 + 0.4 * dice.next()
                    };
                let low = if puff { 0.15 } else { 0.8 * (1.0 - e.pivot[1]) };
                let foot = low * e.world_m[1] * size;
                let speed = d.out_mps * (0.55 + 0.45 * dice.next());
                let rise = d.rise_mps * (0.4 + 0.6 * dice.next());
                // Not all as light: a cloud of one colour is a flat patch.
                let light = 0.72 + 0.4 * dice.next();
                let live = Live {
                    entry: *entry,
                    start: Vec3::new(x, ground + foot, z),
                    vel: Vec3::new(way[0] * speed, rise, way[1] * speed),
                    gravity: d.gravity_mps2,
                    drag: d.drag_per_s,
                    drift: d.drift,
                    floor: if d.gravity_mps2 > 0.0 {
                        ground + 0.05
                    } else {
                        f32::MIN
                    },
                    length_m: 0.0,
                    axis: Vec3::X,
                    age,
                    life,
                    scale: size,
                    pull_m: 0.0,
                    source: (f.at, 0),
                    tint: [0, 1, 2].map(|c| f.tint[c] * colour[c] * light),
                    opacity: d.opacity,
                    own: dice.next(),
                    grow: d.grow,
                    dead: false,
                };
                self.live.push((live, ground));
            }
        }
    }

    /// Writes the pieces, the farthest first, within the budget.
    pub(super) fn emit(&mut self, entries: &[SpriteEntry], eye: Option<Vec3>, v: &SpriteView) {
        self.drawn.clear();
        self.out.clear();
        self.px = 0.0;
        self.taken_px = 0.0;
        for (l, ground) in &self.live {
            let limits = [1.0, self.looks.dust_max_px];
            let e = &entries[usize::from(l.entry)];
            let puff = e.name == PUFF;
            let t = ((l.age / l.life - THINS_FROM) / (1.0 - THINS_FROM)).clamp(0.0, 1.0);
            let thick = if puff {
                1.0 - t * t * (3.0 - 2.0 * t)
            } else {
                1.0
            };
            if let Some((mut sprite, mut px)) = l.drawn(e, limits, (1.0, thick), eye, v.wind, v) {
                if puff {
                    let turn = l.own * std::f32::consts::TAU * 2.0;
                    let mirrored = l.own < 0.5;
                    sprite = sprite
                        .puff(v.view_proj, turn, mirrored, PUFF_WIDE, PUFF_PART)
                        .fade_m(PUFF_FADE_M);
                    px *= PUFF_WIDE * PUFF_PART;
                    let high = ((sprite.pos_scale[1] - ground) / LIGHT_FROM_M).clamp(0.0, 1.0);
                    for c in &mut sprite.colour[..3] {
                        *c *= FOOT_LIGHT + (1.0 - FOOT_LIGHT) * high;
                    }
                }
                let far = (v.view_proj * Vec3::from_slice(&sprite.pos_scale[..3]).extend(1.0)).w;
                self.drawn.push((far, sprite));
                self.px += px;
                self.taken_px += px * ease(l.age, l.life);
            }
        }
        self.drawn.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        let budget = self.looks.dust_fill_screens * v.viewport[0] * v.viewport[1];
        let area = (budget / self.px.max(1.0)).min(1.0);
        self.px *= area;
        self.taken_px = self.taken_px.min(budget * self.come_in.min(1.0));
        self.out.extend(self.drawn.iter().map(|(_, sprite)| {
            let mut s = *sprite;
            s.pos_scale[3] *= area.sqrt();
            s
        }));
    }

    /// The sprites of the frame and the pixels they cover.
    pub(super) fn sprites(&self) -> (&[SpriteInstance], f32) {
        (&self.out, self.px)
    }

    /// The pixels the standing fires give up for the dust: it comes and goes with the ages of the pieces and the clouds, so
    /// the fires do not change size from one frame to the next when a structure falls.
    pub(super) fn taken_px(&self) -> f32 {
        self.taken_px
    }
}

/// The place the share `at` of the way round a rectangle of these half sides, and the way out from there.
fn on_the_edge(at: f32, [hx, hz]: [f32; 2]) -> ([f32; 2], [f32; 2]) {
    let mut along = at.fract() * 4.0 * (hx + hz);
    for (half, wide, out) in [
        (hx, hz, [0.0, -1.0]),
        (hz, hx, [1.0, 0.0]),
        (hx, hz, [0.0, 1.0]),
        (hz, hx, [-1.0, 0.0]),
    ] {
        if along <= 2.0 * half {
            let t = along - half;
            // The side runs across the way out.
            return (
                [out[0] * wide - out[1] * t, out[1] * wide + out[0] * t],
                out,
            );
        }
        along -= 2.0 * half;
    }
    ([-hx, -hz], [-1.0, 0.0])
}
