//! Moving water (WP11.19a, `docs/rules/water_look.md`): the numbers of the look (`terrain_look.ron` `water`), the wave
//! tile, how far the water has moved this frame ([`WaterFrame`]) and the CPU copy of its colour for the tests that
//! measure what reads against it. The GPU side is [`crate::water_gpu`], the map of the shore and the current
//! [`crate::water_map`].
//!
//! Presentation only: nothing here reaches `sf_sim`, and the clock is the caller's (the game passes its game clock).

use glam::{Vec2, Vec3};
use serde::Deserialize;

use crate::scene::Lighting;
use crate::terrain_look::LookError;
use crate::wear::hash_cell;

#[cfg(test)]
mod tests;

/// One layer of waves: the metres one repeat of the wave tile covers and the slope of the waves (root mean square).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Waves {
    pub tile_m: f32,
    pub slope: f32,
}

/// The current: how fast it carries the ripples, and the seconds after which a stretch of ripples is laid anew (two
/// such stretches, half a period apart, blend into each other).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flow {
    pub speed: f32,
    pub period_s: f32,
}

/// The large waves go one way everywhere, on a pond too: metres a second and degrees from +X towards +Z.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drift {
    pub speed: f32,
    pub direction_deg: f32,
}

/// The sky in the water, as a share of the sky light: `base` everywhere, `gain` times how low the mirrored ray points,
/// squared; `grey` is how much of its colour it loses (0 = the ambient colour, 1 = grey).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sky {
    pub base: f32,
    pub gain: f32,
    pub grey: f32,
}

/// The edge of the water: half its softness, the share of its light that the water keeps there and the metres over which it gets
/// the rest back, and the wet line on the bank beside it: its width and how dark it is.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub soft_m: f32,
    pub light: f32,
    pub light_m: f32,
    pub wet_m: f32,
    pub wet: f32,
}

/// The sun on the ripples: how rough one facet is, its strength, the most light it may add, and the metres under a pixel
/// at which it is gone (ripples smaller than a pixel would flicker).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glint {
    pub roughness: f32,
    pub strength: f32,
    pub max: f32,
    pub gone_px_m: f32,
}

/// The lines of foam that run onto the shore: colour (linear) and how much of it, how far apart, how fast, how wide,
/// how far from the shore they begin and the share of their length that there is.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fronts {
    pub color: [f32; 3],
    pub amount: f32,
    pub spacing_m: f32,
    pub speed: f32,
    pub width_m: f32,
    pub reach_m: f32,
    pub share: f32,
}

/// How the water lies in the land ([`crate::water_bed`]), metres: how far under it, over what width the bank falls to it, and how
/// much further the bed goes down over what width under water. `drop_m` 0: all of it lies at the height of the land.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bed {
    pub drop_m: f32,
    pub bank_m: f32,
    pub deep_m: f32,
    pub shelf_m: f32,
}

/// The line of the shore ([`crate::water_map::ShoreLine`]) and the mud beside it, metres: over how many the steps of the cells are rounded off,
/// how long and how far it wanders, how far from the border of the cells it may come at most, how far the fine tear of the edge takes it
/// further, and how wide the mud of the bank is and how far its far side is torn. `lit_level`: how much of the mud's light is
/// that of level ground, so that the side that falls away from a low sun is not black.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub round_m: u8,
    pub wave_m: f32,
    pub wander_m: f32,
    pub most_m: f32,
    pub tear_m: f32,
    pub mud_m: f32,
    pub mud_torn_m: f32,
    pub lit_level: f32,
}

/// The foam round what floats in the water ([`crate::water_map::WaterMap::stand_in`]): how much, and how wide in metres.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hull {
    pub foam: f32,
    pub width_m: f32,
}

/// The `water` block of `terrain_look.ron`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaterLook {
    /// Whether the game draws moving water by default.
    pub enabled: bool,
    /// The terrain type that is water, and the types it runs on under (a bridge): their edge is no shore.
    pub terrain: String,
    pub joins: Vec<String>,
    /// Colours of deep water and of water over a bed that shines through (sRGB), and the distance from the shore at
    /// which it is deep.
    pub deep: [u8; 3],
    pub shallow: [u8; 3],
    pub deep_m: f32,
    /// How much of the bed the water hides at its edge, and the distance from which it hides all of it.
    pub edge_cover: f32,
    pub cover_m: f32,
    pub edge: Edge,
    pub line: Line,
    pub bed: Bed,
    pub hull: Hull,
    /// The height of the sun (the sine of its angle) from which the waves take its light with all of their slope.
    pub full_sun: f32,
    /// Slow patches of lighter and darker water: how much and how large.
    pub murk: f32,
    pub murk_m: f32,
    pub ripple: Waves,
    pub swell: Waves,
    pub flow: Flow,
    pub drift: Drift,
    pub sky: Sky,
    pub glint: Glint,
    pub fronts: Fronts,
}

impl WaterLook {
    /// How far from the shore the water hides all of its bed, metres, for a pixel of no size.
    pub(crate) fn hides_from_m(&self) -> f32 {
        match self.edge_cover {
            1.0.. => self.edge.soft_m,
            _ => self.cover_m.max(self.edge.soft_m),
        }
    }

    /// How far from the shore no point of the bed is seen, for a pixel of no size: beyond where the torn edge hides all, and so much further
    /// as the eye looks in under it.
    pub(crate) fn leaves_bed_out(&self) -> BedCut {
        let hides = self.hides_from_m() + self.line.tear_m;
        match self.bed.drop_m {
            0.0 => BedCut {
                from_m: hides + LEVEL_ASIDE_M,
                aside_m: 0.0,
            },
            _ => BedCut {
                from_m: hides + CUT_SPARE_M,
                aside_m: self.bed.deep_m * LINE_RISE,
            },
        }
    }

    /// From how far out by the line of the shore the water is opaque, whatever the tear of its edge does, for every pixel ([`SOFT_PX_M`]).
    pub(crate) fn opaque_from_m(&self) -> f32 {
        self.hides_from_m() + self.line.tear_m + 0.5 * SOFT_PX_M + OPAQUE_SPARE_M
    }

    /// The same water at the height of the land: no bed, no bank and no kit on the bridges ([`crate::water_bed`]).
    pub fn level(mut self) -> WaterLook {
        self.bed.drop_m = 0.0;
        self
    }

    /// Refuses numbers that cannot be drawn, by name.
    pub fn validate(&self) -> Result<(), LookError> {
        let within = |name: &str, v: f32, lo: f32, hi: f32| {
            if (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(LookError(format!("water.{name} must be {lo}..={hi}")))
            }
        };
        within("deep_m", self.deep_m, 0.5, crate::water_map::FAR_M)?;
        within("edge_cover", self.edge_cover, 0.0, 1.0)?;
        within("cover_m", self.cover_m, 0.1, crate::water_map::FAR_M)?;
        within("edge.soft_m", self.edge.soft_m, 0.0, 1.0)?;
        within("edge.light", self.edge.light, 0.0, 1.0)?;
        within("edge.light_m", self.edge.light_m, 0.1, 12.0)?;
        within("edge.wet_m", self.edge.wet_m, 0.0, 0.5)?;
        within("edge.wet", self.edge.wet, 0.0, 1.0)?;
        within("hull.foam", self.hull.foam, 0.0, 1.0)?;
        within("hull.width_m", self.hull.width_m, 0.05, 2.0)?;
        within("line.round_m", f32::from(self.line.round_m), 0.0, 4.0)?;
        within("line.wave_m", self.line.wave_m, 4.0, 60.0)?;
        within("line.wander_m", self.line.wander_m, 0.0, 3.0)?;
        within("line.tear_m", self.line.tear_m, 0.0, 0.5)?;
        // Nothing that stands on a cell may seem to stand in the other kind.
        within("line.most_m", self.line.most_m, 0.0, 1.0 - self.line.tear_m)?;
        within("line.mud_m", self.line.mud_m, 0.2, 3.0)?;
        within("line.mud_torn_m", self.line.mud_torn_m, 0.0, 1.5)?;
        within("line.lit_level", self.line.lit_level, 0.0, 1.0)?;
        within("bed.drop_m", self.bed.drop_m, 0.0, 1.0)?;
        within("bed.bank_m", self.bed.bank_m, 0.5, 4.0)?;
        within("bed.deep_m", self.bed.deep_m, 0.05, 2.0)?;
        within("bed.shelf_m", self.bed.shelf_m, 0.2, 3.0)?;
        // Low water with a bed of its own: where the mesh of the bed is free the water has to hide it, torn edge and all, ...
        let hides = self.hides_from_m() + self.line.tear_m;
        if self.bed.drop_m > 0.0 && hides > crate::terrain::HIDDEN_FROM_M {
            return Err(LookError(format!(
                "water.edge_cover and edge.soft_m with line.tear_m hide the bed from {hides} m out: low water (bed.drop_m) must do so within {} m",
                crate::terrain::HIDDEN_FROM_M
            )));
        }
        // ... and the mud must end within the land the texture of the line knows.
        let mud = self.line.mud_m + self.line.mud_torn_m + self.line.tear_m;
        if self.bed.drop_m > 0.0 && mud > crate::water_map::LAND_M {
            return Err(LookError(format!(
                "water.line.mud_m with line.mud_torn_m and line.tear_m reaches {mud} m onto the land: at most {} m",
                crate::water_map::LAND_M
            )));
        }
        within("full_sun", self.full_sun, 0.05, 1.0)?;
        within("murk", self.murk, 0.0, 0.8)?;
        within("murk_m", self.murk_m, 8.0, 400.0)?;
        for (name, w) in [("ripple", self.ripple), ("swell", self.swell)] {
            within(&format!("{name}.tile_m"), w.tile_m, 2.0, 100.0)?;
            within(&format!("{name}.slope"), w.slope, 0.0, 0.5)?;
        }
        within("flow.speed", self.flow.speed, 0.0, 5.0)?;
        within("flow.period_s", self.flow.period_s, 1.0, 30.0)?;
        within("drift.speed", self.drift.speed, 0.0, 5.0)?;
        within("drift.direction_deg", self.drift.direction_deg, 0.0, 360.0)?;
        within("sky.base", self.sky.base, 0.0, 1.0)?;
        within("sky.gain", self.sky.gain, 0.0, 2.0)?;
        within("sky.grey", self.sky.grey, 0.0, 1.0)?;
        within("glint.roughness", self.glint.roughness, 0.1, 1.0)?;
        within("glint.strength", self.glint.strength, 0.0, 10.0)?;
        within("glint.max", self.glint.max, 0.0, GLINT_LIMIT)?;
        within("glint.gone_px_m", self.glint.gone_px_m, 0.02, 2.0)?;
        let f = &self.fronts;
        for c in f.color {
            within("fronts.color", c, 0.0, 1.0)?;
        }
        within("fronts.amount", f.amount, 0.0, 1.0)?;
        within("fronts.spacing_m", f.spacing_m, 0.5, 12.0)?;
        within("fronts.speed", f.speed, 0.0, 3.0)?;
        within("fronts.width_m", f.width_m, 0.02, f.spacing_m / 2.0)?;
        within("fronts.reach_m", f.reach_m, 0.2, crate::water_map::FAR_M)?;
        within("fronts.share", f.share, 0.0, 1.0)
    }
}

/// From how far out over the water its bed is left out: `from_m` metres, and `aside_m` more for every metre the look goes aside while it goes a
/// metre down. `terrain.wgsl` works it out for every pixel (`bed_cut`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BedCut {
    pub from_m: f32,
    pub aside_m: f32,
}

/// The flattest look at the ground there is in the game, metres aside for a metre down: in the upper corners of a window of 32:9, near the
/// ground. Where no pixel has an eye of its own (a picture without perspective) the bed is left out as for this one.
pub(crate) const ASIDE_PER_M: f32 = 4.4;
/// How far past its edge water at the height of its land hides the bed for certain, metres: it lies on it, so no view looks in under it.
const LEVEL_ASIDE_M: f32 = 1.0;
/// The most the line of the shore rises over a metre: it wanders on top of the distance, so what lies a metre further aside can be more than a
/// metre further out. Along each axis the distance rises by at most 1 a metre and the shipped wander by 0.36, together about 1.95 in the worst
/// direction (the root of 2 times both). Measured away from a deck: at most 1.54. The 2.06 on `m7` lies at a deck, where the wander is eased out as well
/// and where the bed is not left out at all.
const LINE_RISE: f32 = 2.1;
/// The largest pixel, metres, whose size softens the edge of the water (`water.wgsl` has the same number): so its open part is opaque from every height.
pub(crate) const SOFT_PX_M: f32 = 1.0;
/// Metres to spare, for the steps of the texture of the line.
const OPAQUE_SPARE_M: f32 = 0.1;
/// Metres to spare: the texture of the line has steps of 0.06 m.
const CUT_SPARE_M: f32 = 0.15;

/// The most light a glint may add: with the water under it that stays below every threshold at which the light of the
/// scene blooms (1.6 is the lowest measured, `docs/rules/bloom_look.md`).
pub const GLINT_LIMIT: f32 = 1.2;

/// The reflectance of water seen straight on (index 1.33).
pub const WATER_F0: f32 = 0.02;

/// How far the water has moved in one frame, as `water.wgsl` reads it. Distances are wrapped where the picture repeats,
/// so an hour of play loses no precision.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WaterFrame {
    /// Metres along the current of the two stretches of ripples (from minus half a period to half a period), the share
    /// of the second, and how far the foam lines have run in, in spacings (0..1).
    pub flow: [f32; 4],
    /// The offsets of the wave tile of the two stretches, in repeats.
    pub jump: [f32; 4],
    /// Metres the large waves have drifted along x and z, wrapped at their tile; and the same wrapped at the tile of the ripples,
    /// which go with them on a pond.
    pub drift: [f32; 4],
}

impl WaterFrame {
    /// The water of `look` at `time_s` seconds.
    pub fn new(look: &WaterLook, time_s: f64) -> Self {
        let period = f64::from(look.flow.period_s);
        // The place in the period, 0..1, and which period it is.
        let part = |shift: f64| {
            let t = time_s / period + shift;
            (t.rem_euclid(1.0) as f32, t.floor())
        };
        let ((a, turn_a), (b, turn_b)) = (part(0.0), part(0.5));
        let metres = |phase: f32| (phase - 0.5) * look.flow.speed * look.flow.period_s;
        let jump = |turn: f64, salt: i32| {
            // One of 4096 places: the turn of a long game stays an integer that a hash can take.
            let k = turn.rem_euclid(4096.0) as i32;
            [hash_cell(k, salt), hash_cell(k, salt + 1)]
        };
        let ([ax, az], [bx, bz]) = (jump(turn_a, 11), jump(turn_b, 71));
        let wrapped = |v: f64, at: f32| v.rem_euclid(f64::from(at)) as f32;
        let way = Vec2::from_angle(look.drift.direction_deg.to_radians());
        let gone = time_s * f64::from(look.drift.speed);
        let drifted = |k: f32, tile: f32| wrapped(gone * f64::from(k), tile);
        let (large, small) = (look.swell.tile_m, look.ripple.tile_m);
        let run = time_s * f64::from(look.fronts.speed) / f64::from(look.fronts.spacing_m);
        Self {
            // A stretch is not seen (share 0) at the moment it is laid anew.
            flow: [
                metres(a),
                metres(b),
                (2.0 * a - 1.0).abs(),
                run.rem_euclid(1.0) as f32,
            ],
            jump: [ax, az, bx, bz],
            drift: [
                drifted(way.x, large),
                drifted(way.y, large),
                drifted(way.x, small),
                drifted(way.y, small),
            ],
        }
    }
}

/// Texels a side of the wave tile.
pub const TILE_SIDE: usize = 256;
/// The slope a full byte of the wave tile stands for, in root mean squares of the slope.
pub const SLOPE_SPAN: f32 = 3.0;

/// The wave tile, `TILE_SIDE` squared, RGBA8, repeating on every side: the slope along x and z (128 + 127 x slope /
/// [`SLOPE_SPAN`]; the root mean square of the slope is 1), the height, and slow light and dark for the murk. A sum of
/// waves that each fit the tile a whole number of times, sharpened at the crests.
pub fn wave_tile() -> Vec<u8> {
    let n = TILE_SIDE as i32;
    let sine: Vec<f32> = (0..n)
        .map(|i| (i as f32 / n as f32 * std::f32::consts::TAU).sin())
        .collect();
    let at = |i: i32| sine[i.rem_euclid(n) as usize];
    struct Wave {
        k: [i32; 2],
        phase: i32,
        amp: f32,
    }
    // `count` waves with `from`..`to` crests over the tile, spread evenly over all directions.
    let waves = |count: i32, from: f32, to: f32, salt: i32| -> Vec<Wave> {
        (0..count)
            .map(|i| {
                let r = |s: i32| hash_cell(i, salt + s);
                let angle = (i as f32 + r(0)) / count as f32 * std::f32::consts::TAU;
                let long = from + (to - from) * r(1);
                let k = [
                    (angle.cos() * long).round() as i32,
                    (angle.sin() * long).round() as i32,
                ];
                let k = if k == [0, 0] { [1, 0] } else { k };
                Wave {
                    k,
                    phase: (r(2) * n as f32) as i32,
                    amp: 1.0 / (k[0] as f32).hypot(k[1] as f32),
                }
            })
            .collect()
    };
    let (ripples, murk) = (waves(22, 3.0, 13.0, 500), waves(9, 1.0, 3.5, 900));
    let texels = TILE_SIDE * TILE_SIDE;
    let (mut slope, mut height, mut slow) = (
        vec![[0.0f32; 2]; texels],
        vec![0.0; texels],
        vec![0.0; texels],
    );
    for y in 0..n {
        for x in 0..n {
            let i = (y * n + x) as usize;
            for w in &ripples {
                let turn = w.k[0] * x + w.k[1] * y + w.phase;
                // exp(sin - 1): narrow crests, wide troughs.
                let crest = w.amp * (at(turn) - 1.0).exp();
                let steep = crest * at(turn + n / 4);
                height[i] += crest;
                slope[i][0] += steep * w.k[0] as f32;
                slope[i][1] += steep * w.k[1] as f32;
            }
            slow[i] = murk
                .iter()
                .map(|w| w.amp * at(w.k[0] * x + w.k[1] * y + w.phase))
                .sum();
        }
    }
    let square: f32 = slope.iter().map(|s| s[0] * s[0] + s[1] * s[1]).sum();
    let unit = (square / texels as f32).sqrt();
    let spread = |v: &[f32]| {
        v.iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &a| (lo.min(a), hi.max(a)))
    };
    let (low, high) = spread(&height);
    let (dark, light) = spread(&slow);
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let tilt = |s: f32| (128.0 + 127.0 * (s / unit / SLOPE_SPAN).clamp(-1.0, 1.0)).round() as u8;
    (0..texels)
        .flat_map(|i| {
            [
                tilt(slope[i][0]),
                tilt(slope[i][1]),
                byte((height[i] - low) / (high - low)),
                byte((slow[i] - dark) / (light - dark)),
            ]
        })
        .collect()
}

/// `sun_specular` of `terrain.wgsl` for a surface that reflects `f0` of every colour.
fn sun_specular(n: Vec3, v: Vec3, l: Vec3, a2: f32, f0: f32) -> f32 {
    let nl = n.dot(l);
    if nl <= 0.0 {
        return 0.0;
    }
    let nv = n.dot(v).max(1e-4);
    let h = (l + v).normalize();
    let (nh, vh) = (n.dot(h).clamp(0.0, 1.0), v.dot(h).clamp(0.0, 1.0));
    let alpha = a2.sqrt();
    let dd = nh * nh * (a2 - 1.0) + 1.0;
    let ndf = a2 / (std::f32::consts::PI * dd * dd);
    let vis = 0.5 / (2.0 * nl * nv * (1.0 - alpha) + (nl + nv) * alpha);
    (f0 + (1.0 - f0) * (1.0 - vh).powi(5)) * ndf * vis * nl
}

/// The colour (linear) that open water shows, for every texel of the wave tile on a grid of `step` texels: the CPU copy
/// of what `water.wgsl` does far from any shore, close by, in the open sun. `to_eye` is the unit vector to the camera,
/// `from_shore` the metres to the nearest shore. The small and the large waves are taken from two unrelated places of
/// the tile, as they lie in the picture.
pub fn open_water(
    look: &WaterLook,
    light: &Lighting,
    to_eye: Vec3,
    from_shore: f32,
    step: usize,
) -> Vec<Vec3> {
    let tile = wave_tile();
    let texel = |x: usize, y: usize| {
        let i = ((y % TILE_SIDE) * TILE_SIDE + x % TILE_SIDE) * 4;
        &tile[i..i + 4]
    };
    let tilt =
        |t: &[u8]| Vec2::new(f32::from(t[0]) - 128.0, f32::from(t[1]) - 128.0) / 127.0 * SLOPE_SPAN;
    let linear = |c: [u8; 3]| Vec3::from_array(c.map(crate::grade::srgb8_to_linear));
    let (deep, shallow) = (linear(look.deep), linear(look.shallow));
    let depth = (from_shore / look.deep_m).clamp(0.0, 1.0);
    let depth = depth * depth * (3.0 - 2.0 * depth);
    let sun = (-light.direction).normalize_or_zero();
    let a2 = look.glint.roughness.powi(4);
    let of_slope = (sun.y / look.full_sun).clamp(0.0, 1.0).powi(2);
    let grey = Vec3::splat(light.ambient.dot(Vec3::new(0.3, 0.59, 0.11)));
    let haze = light.ambient.lerp(grey, look.sky.grey);
    let mut out = Vec::new();
    for y in (0..TILE_SIDE).step_by(step) {
        for x in (0..TILE_SIDE).step_by(step) {
            let small = texel(x, y);
            let large = texel(x * 3 + 57, y * 5 + 131);
            let slow = f32::from(texel(x * 7 + 19, y * 3 + 83)[3]) / 255.0;
            let s = tilt(small) * look.ripple.slope + tilt(large) * look.swell.slope;
            let n = Vec3::new(-s.x, 1.0, -s.y).normalize();
            let murk = 1.0 + look.murk * (2.0 * slow - 1.0);
            let facing = sun.y.max(0.0) * (1.0 - of_slope) + n.dot(sun).max(0.0) * of_slope;
            let lit = light.ambient_for(n.y) + light.color * facing;
            let body = shallow.lerp(deep, depth) * murk * lit;
            let mirrored = 2.0 * n.dot(to_eye) * n - to_eye;
            let low = 1.0 - mirrored.y.clamp(0.0, 1.0);
            let sky = haze * (look.sky.base + look.sky.gain * low * low);
            let glint = (sun_specular(n, to_eye, sun, a2, WATER_F0) * look.glint.strength)
                .min(look.glint.max);
            out.push(body + sky + light.color * (glint / light.color.max_element().max(1.0)));
        }
    }
    out
}
