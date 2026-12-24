//! Weight mask of the grass family (WP11.11j0), in `assets/config/terrain_weights.ron`.
//!
//! Turns a loaded [`Map`] into an RGBA8 weight mask at 1 texel per metre:
//! `[R, G, B, A]` = `grass_dry`, `earth_cracked`, `mud`, `stone_pebbles`, and
//! `grass_green` is what is left (`255 - (R + G + B + A)`).
//!
//! The only floating-point step is converting `map.height_scale()` into
//! integer millimetres (`scale_mm`) at the top of [`generate`]. Everything
//! after that uses integer and hash maths only, so the bytes are identical
//! across platforms and profiles.

use std::collections::BTreeSet;

use serde::Deserialize;
use sf_math::Rng;
use sf_math::hash::Fnv1a64;

use crate::map::Map;
use crate::terrain::TerrainTypes;

/// The shipped rules file, compiled in like the other look configs.
pub const EMBEDDED_TERRAIN_WEIGHTS: &str =
    include_str!("../../../assets/config/terrain_weights.ron");

const MAX_BANDS: usize = 8;
const MAX_PATCHES: usize = 8;
const MAX_NEAR_NAMES: usize = 6;
const MAX_SLOPE_PERMILLE: u32 = 4000;
const MIN_REACH_DM: u32 = 5;
const MAX_REACH_DM: u32 = 160;
const MIN_PERIOD_M: u32 = 4;
const MAX_PERIOD_M: u32 = 256;
const MAX_NOISE_PERMILLE: u32 = 1000;
const MAX_WARP_M: u32 = 32;
const MAX_FIELD_SHIFT_PERMILLE: u32 = 500;
/// The two noises that bend the lookup of a patch take the salt of the patch with these octave numbers, which
/// the patch noise itself (0 to 2) never uses.
const WARP_OCTAVE_X: u32 = 8;
const WARP_OCTAVE_Z: u32 = 12;
/// Positions in the noise are fixed point: this many steps a metre.
const STEPS_PER_M: i64 = 256;

/// The five sublayers of the grass family, in `splat_manifest.ron` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
pub enum Layer {
    GrassGreen,
    GrassDry,
    EarthCracked,
    Mud,
    StonePebbles,
}

impl Layer {
    /// The manifest name of this sublayer.
    pub const fn name(self) -> &'static str {
        match self {
            Layer::GrassGreen => "grass_green",
            Layer::GrassDry => "grass_dry",
            Layer::EarthCracked => "earth_cracked",
            Layer::Mud => "mud",
            Layer::StonePebbles => "stone_pebbles",
        }
    }
}

/// Slope-to-stone weight rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlopeRule {
    pub from_permille: u32,
    pub to_permille: u32,
    pub max: u8,
}

/// Distance band from one or more gameplay terrain types.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BandRule {
    pub near: Vec<String>,
    pub layer: Layer,
    pub reach_dm: u32,
    pub max: u8,
}

/// Value-noise patch rule: two or three octaves, looked up at a bent place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatchRule {
    pub layer: Layer,
    pub period_m: u32,
    pub from_permille: u32,
    pub to_permille: u32,
    pub max: u8,
    pub salt: u32,
    /// How far, in metres, the place of the lookup is bent by two noises of its own: 0 = not, which leaves round
    /// blobs; more tears the outline.
    #[serde(default)]
    pub warp_m: u32,
    /// Octaves of the noise, each half the period of the one before: 2 or 3.
    #[serde(default = "two_octaves")]
    pub octaves: u32,
    /// How far the lattice of the noise is turned against the axes of the map, degrees: 0 = not, and the borders
    /// then like to run straight along x and z.
    #[serde(default)]
    pub turn_deg: u32,
}

impl PatchRule {
    /// What makes the noise of the patch; two rules with the same numbers here have the same noise.
    fn noise(&self) -> (u32, u32, u32, u32, u32) {
        (
            self.salt,
            self.period_m,
            self.warp_m,
            self.octaves,
            self.turn_deg,
        )
    }
}

fn two_octaves() -> u32 {
    2
}

/// Calm and broken country: one slow noise that lifts or lowers every patch noise together, so that patches
/// crowd in some places and leave others whole. `shift_permille: 0` = none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldRule {
    pub period_m: u32,
    pub shift_permille: u32,
    pub salt: u32,
}

/// Parsed and validated terrain weight rules.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainWeights {
    pub seed: u32,
    pub slope: SlopeRule,
    pub bands: Vec<BandRule>,
    pub patches: Vec<PatchRule>,
    /// Left out = no calm and broken country.
    #[serde(default)]
    pub fields: FieldRule,
}

impl TerrainWeights {
    /// Parses and range-checks a rules RON document.
    pub fn parse(text: &str) -> Result<TerrainWeights, String> {
        let rules: TerrainWeights = ron::from_str(text).map_err(|e| e.to_string())?;
        rules.validate()?;
        Ok(rules)
    }

    /// Returns the embedded shipped rules.
    pub fn embedded() -> TerrainWeights {
        TerrainWeights::parse(EMBEDDED_TERRAIN_WEIGHTS)
            .expect("embedded terrain_weights.ron must be valid")
    }

    /// Checks that every `near` name in `bands` exists in `types`.
    pub fn check_against(&self, types: &TerrainTypes) -> Result<(), String> {
        for (i, band) in self.bands.iter().enumerate() {
            for name in &band.near {
                if types.id_of(name).is_none() {
                    return Err(format!(
                        "bands[{i}].near names unknown terrain type '{name}'"
                    ));
                }
            }
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), String> {
        if self.slope.from_permille > MAX_SLOPE_PERMILLE
            || self.slope.to_permille > MAX_SLOPE_PERMILLE
        {
            return Err(format!(
                "slope permille must be in 0..={MAX_SLOPE_PERMILLE}, got {}..{}",
                self.slope.from_permille, self.slope.to_permille
            ));
        }
        if self.slope.from_permille >= self.slope.to_permille {
            return Err(format!(
                "slope from_permille ({}) must be less than to_permille ({})",
                self.slope.from_permille, self.slope.to_permille
            ));
        }

        if self.bands.len() > MAX_BANDS {
            return Err(format!(
                "bands must have at most {MAX_BANDS} entries, got {}",
                self.bands.len()
            ));
        }
        for (i, band) in self.bands.iter().enumerate() {
            if band.near.is_empty() || band.near.len() > MAX_NEAR_NAMES {
                return Err(format!(
                    "bands[{i}].near must have 1 to {MAX_NEAR_NAMES} names, got {}",
                    band.near.len()
                ));
            }
            let mut seen_names = BTreeSet::new();
            for name in &band.near {
                if !seen_names.insert(name.as_str()) {
                    return Err(format!("bands[{i}].near repeats terrain name '{name}'"));
                }
            }
            if matches!(band.layer, Layer::GrassGreen | Layer::StonePebbles) {
                return Err(format!(
                    "bands[{i}].layer cannot be {:?} (bands only target dry, earth, or mud)",
                    band.layer
                ));
            }
            if !(MIN_REACH_DM..=MAX_REACH_DM).contains(&band.reach_dm) {
                return Err(format!(
                    "bands[{i}].reach_dm must be in {MIN_REACH_DM}..={MAX_REACH_DM}, got {}",
                    band.reach_dm
                ));
            }
        }

        if self.patches.len() > MAX_PATCHES {
            return Err(format!(
                "patches must have at most {MAX_PATCHES} entries, got {}",
                self.patches.len()
            ));
        }
        let mut seen_salts = BTreeSet::new();
        for (i, patch) in self.patches.iter().enumerate() {
            if patch.layer == Layer::GrassGreen {
                return Err(format!(
                    "patches[{i}].layer cannot be GrassGreen (green is the remainder)"
                ));
            }
            if !(MIN_PERIOD_M..=MAX_PERIOD_M).contains(&patch.period_m) {
                return Err(format!(
                    "patches[{i}].period_m must be in {MIN_PERIOD_M}..={MAX_PERIOD_M}, got {}",
                    patch.period_m
                ));
            }
            if patch.from_permille > MAX_NOISE_PERMILLE || patch.to_permille > MAX_NOISE_PERMILLE {
                return Err(format!(
                    "patches[{i}] permille must be in 0..={MAX_NOISE_PERMILLE}, got {}..{}",
                    patch.from_permille, patch.to_permille
                ));
            }
            if patch.from_permille >= patch.to_permille {
                return Err(format!(
                    "patches[{i}] from_permille ({}) must be less than to_permille ({})",
                    patch.from_permille, patch.to_permille
                ));
            }
            // Two layers may share a salt: the same noise with other bounds, so that one rings the other.
            if !seen_salts.insert((patch.salt, patch.layer)) {
                return Err(format!(
                    "patches[{i}].salt ({}) is duplicated on its layer",
                    patch.salt
                ));
            }
            // A ring needs the very same noise.
            if let Some(q) = self.patches[..i].iter().find(|q| q.salt == patch.salt)
                && q.noise() != patch.noise()
            {
                return Err(format!(
                    "patches[{i}] shares salt {} with a patch of another period_m, warp_m, octaves or turn_deg",
                    patch.salt
                ));
            }
            if patch.turn_deg >= 90 {
                return Err(format!(
                    "patches[{i}].turn_deg must be under 90, got {}",
                    patch.turn_deg
                ));
            }
            if patch.warp_m > MAX_WARP_M {
                return Err(format!(
                    "patches[{i}].warp_m must be at most {MAX_WARP_M}, got {}",
                    patch.warp_m
                ));
            }
            if !(2..=3).contains(&patch.octaves) {
                return Err(format!(
                    "patches[{i}].octaves must be 2 or 3, got {}",
                    patch.octaves
                ));
            }
        }
        if self.fields.shift_permille > MAX_FIELD_SHIFT_PERMILLE {
            return Err(format!(
                "fields.shift_permille must be at most {MAX_FIELD_SHIFT_PERMILLE}, got {}",
                self.fields.shift_permille
            ));
        }
        if self.fields.shift_permille > 0 {
            if !(MIN_PERIOD_M..=MAX_PERIOD_M).contains(&self.fields.period_m) {
                return Err(format!(
                    "fields.period_m must be in {MIN_PERIOD_M}..={MAX_PERIOD_M}, got {}",
                    self.fields.period_m
                ));
            }
            if self.patches.iter().any(|p| p.salt == self.fields.salt) {
                return Err(format!(
                    "fields.salt ({}) is that of a patch",
                    self.fields.salt
                ));
            }
        }

        Ok(())
    }
}

/// Generated RGBA8 weight mask at 1 texel per metre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeightMask {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl WeightMask {
    /// Constructs a mask from raw RGBA bytes for unit tests or tooling.
    pub fn from_raw(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        assert_eq!(
            rgba.len(),
            (width as usize) * (height as usize) * 4,
            "rgba length must match width * height * 4"
        );
        Self {
            width,
            height,
            rgba,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn bytes(&self) -> &[u8] {
        &self.rgba
    }

    /// Returns `[dry, earth, mud, stone]` at texel `(x, z)`.
    pub fn texel(&self, x: u32, z: u32) -> [u8; 4] {
        let i = ((z as usize) * (self.width as usize) + (x as usize)) * 4;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }

    /// Returns the remainder weight for `grass_green` at texel `(x, z)`.
    pub fn green(&self, x: u32, z: u32) -> u8 {
        let [r, g, b, a] = self.texel(x, z);
        255u8.saturating_sub(r.saturating_add(g).saturating_add(b).saturating_add(a))
    }

    /// Returns the layer with the largest weight at texel `(x, z)`.
    /// Ties go to the earlier layer in [`Layer`].
    pub fn leading(&self, x: u32, z: u32) -> Layer {
        let [dry, earth, mud, stone] = self.texel(x, z);
        let green = 255u8.saturating_sub(
            dry.saturating_add(earth)
                .saturating_add(mud)
                .saturating_add(stone),
        );
        let weights = [
            (Layer::GrassGreen, green),
            (Layer::GrassDry, dry),
            (Layer::EarthCracked, earth),
            (Layer::Mud, mud),
            (Layer::StonePebbles, stone),
        ];
        let mut best = weights[0];
        for &candidate in &weights[1..] {
            if candidate.1 > best.1 {
                best = candidate;
            }
        }
        best.0
    }

    /// Returns permille share of the whole mask per layer, in [`Layer`] order
    /// (`green`, `dry`, `earth`, `mud`, `stone`).
    pub fn shares(&self) -> [u32; 5] {
        let count = (self.width as u64) * (self.height as u64);
        if count == 0 {
            return [0; 5];
        }
        let mut sums = [0u64; 5];
        for px in self.rgba.chunks_exact(4) {
            let dry = u64::from(px[0]);
            let earth = u64::from(px[1]);
            let mud = u64::from(px[2]);
            let stone = u64::from(px[3]);
            let green = 255u64.saturating_sub(dry + earth + mud + stone);
            sums[0] += green;
            sums[1] += dry;
            sums[2] += earth;
            sums[3] += mud;
            sums[4] += stone;
        }
        let denom = count * 255;
        [
            (sums[0] * 1000 / denom) as u32,
            (sums[1] * 1000 / denom) as u32,
            (sums[2] * 1000 / denom) as u32,
            (sums[3] * 1000 / denom) as u32,
            (sums[4] * 1000 / denom) as u32,
        ]
    }

    /// FNV-1a hash of the mask dimensions followed by its RGBA bytes.
    pub fn fnv(&self) -> u64 {
        let mut h = Fnv1a64::new();
        h.write_u32(self.width);
        h.write_u32(self.height);
        h.write_bytes(&self.rgba);
        h.finish()
    }
}

struct CompiledBand {
    layer: Layer,
    reach_cm: u64,
    max: u8,
    ids: Vec<u8>,
}

struct Lattice {
    period: i64,
    /// Points kept before the origin, for a lookup that is bent past the edge of the map.
    margin: i64,
    cols: usize,
    values: Vec<u16>,
}

impl Lattice {
    fn build(
        seed: u32,
        salt: u32,
        octave: u32,
        (width, height): (u32, u32),
        period: u32,
        reach_m: u32,
    ) -> Self {
        let period = period.max(1);
        let margin = reach_m.div_ceil(period);
        let cols = (width + reach_m) / period + 2 + margin;
        let rows = (height + reach_m) / period + 2 + margin;
        let mut values = Vec::with_capacity((cols as usize) * (rows as usize));
        for iz in 0..rows {
            for ix in 0..cols {
                // A point before the origin has a number that wraps: it only has to be its own.
                let (px, pz) = (ix.wrapping_sub(margin), iz.wrapping_sub(margin));
                values.push((hash(seed, salt, octave, px, pz) >> 16) as u16);
            }
        }
        Self {
            period: i64::from(period),
            margin: i64::from(margin),
            cols: cols as usize,
            values,
        }
    }

    /// The noise, 0 to 65535, at a place in steps of 1 / [`STEPS_PER_M`] m.
    fn sample(&self, x: i64, z: i64) -> u32 {
        let cell = self.period * STEPS_PER_M;
        let ix = (x.div_euclid(cell) + self.margin) as usize;
        let iz = (z.div_euclid(cell) + self.margin) as usize;
        let fx = smoothstep((x.rem_euclid(cell) / self.period) as u32);
        let fz = smoothstep((z.rem_euclid(cell) / self.period) as u32);
        let cols = self.cols;
        let v00 = u32::from(self.values[iz * cols + ix]);
        let v10 = u32::from(self.values[iz * cols + ix + 1]);
        let v01 = u32::from(self.values[(iz + 1) * cols + ix]);
        let v11 = u32::from(self.values[(iz + 1) * cols + ix + 1]);
        let top = (v00 * (256 - fx) + v10 * fx) / 256;
        let bot = (v01 * (256 - fx) + v11 * fx) / 256;
        (top * (256 - fz) + bot * fz) / 256
    }
}

/// Octaves of value noise, each half the period and half the weight of the one before.
struct Octaves(Vec<Lattice>);

impl Octaves {
    fn build(
        seed: u32,
        salt: u32,
        first: u32,
        size: (u32, u32),
        period: u32,
        count: u32,
        reach_m: u32,
    ) -> Self {
        Self(
            (0..count)
                .map(|o| {
                    let p = (period >> o).max(1);
                    Lattice::build(seed, salt, first + o, size, p, reach_m)
                })
                .collect(),
        )
    }

    /// The weighted sum and the largest it can be.
    fn sum(&self, x: i64, z: i64) -> (u64, u64) {
        let (mut sum, mut most) = (0, 0);
        for o in &self.0 {
            sum = sum * 2 + u64::from(o.sample(x, z));
            most = most * 2 + 65535;
        }
        (sum, most)
    }

    /// The noise as a push of at most `reach_m` metres either way, in steps.
    fn push(&self, x: i64, z: i64, reach_m: u32) -> i64 {
        let (sum, most) = self.sum(x, z);
        let reach = i64::from(reach_m) * STEPS_PER_M;
        (sum as i64 * 2 - most as i64) * reach / most as i64
    }
}

/// The most threads the rows of a mask are shared out over.
const MAX_WORKERS: usize = 8;

/// The lattice of a noise turned against the axes of the map, about a corner so that no place is negative.
#[derive(Clone, Copy)]
struct Turn {
    /// Cosine and sine, Q12.
    cos: i64,
    sin: i64,
    /// Height of the map in steps: what keeps the turned x at 0 or more.
    height: i64,
}

impl Turn {
    fn new(deg: u32, (_, height): (u32, u32)) -> Self {
        // Bhaskara's sine, exact at 0 and 90 degrees: 4 d (180 - d) / (40500 - d (180 - d)).
        let sine = |d: i64| {
            let p = d * (180 - d);
            4096 * 4 * p / (40500 - p)
        };
        let d = i64::from(deg);
        Self {
            cos: sine(90 - d),
            sin: sine(d),
            height: i64::from(height) * STEPS_PER_M,
        }
    }

    fn at(self, x: i64, z: i64) -> (i64, i64) {
        (
            (x * self.cos + (self.height - z) * self.sin) >> 12,
            (x * self.sin + z * self.cos) >> 12,
        )
    }

    /// The size, in metres, of what the turned map covers.
    fn size(self, (width, height): (u32, u32)) -> (u32, u32) {
        if self.sin == 0 {
            return (width, height);
        }
        let (w, h) = (i64::from(width), i64::from(height));
        let up = |v: i64| (v >> 12) as u32 + 1;
        (
            up(w * self.cos + h * self.sin),
            up(w * self.sin + h * self.cos),
        )
    }
}

struct CompiledPatch {
    layer: Layer,
    turn: Turn,
    from: u64,
    to: u64,
    max: u8,
    noise: Octaves,
    warp_m: u32,
    /// The noises that bend the lookup in x and in z; none without a warp.
    warp: Option<(Octaves, Octaves)>,
    /// The noise is that of the rule before this one (a ring round it): it is not worked out again.
    same_noise: bool,
}

impl CompiledPatch {
    fn new(seed: u32, size: (u32, u32), p: &PatchRule) -> Self {
        let turn = Turn::new(p.turn_deg, size);
        let size = turn.size(size);
        let bend = |first| Octaves::build(seed, p.salt, first, size, p.period_m / 2, 3, 0);
        Self {
            layer: p.layer,
            turn,
            from: u64::from(p.from_permille),
            to: u64::from(p.to_permille),
            max: p.max,
            noise: Octaves::build(seed, p.salt, 0, size, p.period_m, p.octaves, p.warp_m),
            warp_m: p.warp_m,
            warp: (p.warp_m > 0).then(|| (bend(WARP_OCTAVE_X), bend(WARP_OCTAVE_Z))),
            same_noise: false,
        }
    }

    /// The noise of the patch at texel `(x, z)`, in permille.
    fn permille(&self, x: u32, z: u32) -> u64 {
        let (x, z) = self
            .turn
            .at(i64::from(x) * STEPS_PER_M, i64::from(z) * STEPS_PER_M);
        let (px, pz) = match &self.warp {
            Some((wx, wz)) => (wx.push(x, z, self.warp_m), wz.push(x, z, self.warp_m)),
            None => (0, 0),
        };
        let (sum, most) = self.noise.sum(x + px, z + pz);
        sum * 1000 / most
    }
}

fn hash(seed: u32, salt: u32, octave: u32, ix: u32, iz: u32) -> u32 {
    let mut key = Fnv1a64::new();
    key.write_u32(seed);
    key.write_u32(salt);
    key.write_u32(octave);
    key.write_u32(ix);
    key.write_u32(iz);
    Rng::new(key.finish()).next_u32()
}

fn smoothstep(t: u32) -> u32 {
    // t in 0..=256 -> t*t*(768 - 2*t) / (256*256)
    let t = u64::from(t.min(256));
    (t * t * (768 - 2 * t) / (256 * 256)) as u32
}

fn ramp(value: u64, from: u64, to: u64, max: u8) -> u8 {
    if value <= from {
        0
    } else if value >= to {
        max
    } else {
        (u64::from(max) * (value - from) / (to - from)) as u8
    }
}

/// Generates the RGBA8 grass-family weight mask for `map`.
pub fn generate(map: &Map, types: &TerrainTypes, rules: &TerrainWeights) -> WeightMask {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    generate_with_workers(map, types, rules, cores.min(MAX_WORKERS))
}

/// [`generate`] on this many threads; the mask is the same for any number.
#[doc(hidden)]
pub fn generate_with_workers(
    map: &Map,
    types: &TerrainTypes,
    rules: &TerrainWeights,
    workers: usize,
) -> WeightMask {
    let scale_mm = (map.height_scale() * 1000.0).round() as u32;
    let width = map.width();
    let height = map.height();
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];

    let layer = map.terrain();
    let compiled_bands: Vec<CompiledBand> = if layer.is_some() {
        rules
            .bands
            .iter()
            .map(|b| CompiledBand {
                layer: b.layer,
                reach_cm: u64::from(b.reach_dm) * 10,
                max: b.max,
                ids: b.near.iter().filter_map(|n| types.id_of(n)).collect(),
            })
            .collect()
    } else {
        Vec::new()
    };

    let max_reach_dm = if compiled_bands.is_empty() {
        0
    } else {
        rules.bands.iter().map(|b| b.reach_dm).max().unwrap_or(0)
    };
    let search_radius_cells = max_reach_dm.div_ceil(40);
    let mut band_active = [false; 256];
    for band in &compiled_bands {
        for &id in &band.ids {
            band_active[usize::from(id)] = true;
        }
    }

    let compiled_patches: Vec<CompiledPatch> = rules
        .patches
        .iter()
        .enumerate()
        .map(|(i, p)| CompiledPatch {
            same_noise: i > 0 && rules.patches[i - 1].noise() == p.noise(),
            ..CompiledPatch::new(rules.seed, (width, height), p)
        })
        .collect();
    let fields = rules.fields;
    let field_noise = (fields.shift_permille > 0).then(|| {
        Octaves::build(
            rules.seed,
            fields.salt,
            0,
            (width, height),
            fields.period_m,
            2,
            0,
        )
    });

    let slope_from = u64::from(rules.slope.from_permille);
    let slope_to = u64::from(rules.slope.to_permille);
    let slope_max = rules.slope.max;
    let scale_mm_u64 = u64::from(scale_mm);

    let row = |z: u32, out: &mut [u8]| {
        let cell_z = z / 4;
        let cz_hm = 2 * z + 1;

        for x in 0..width {
            let mut raw_dry = 0u8;
            let mut raw_earth = 0u8;
            let mut raw_mud = 0u8;
            let mut raw_stone = 0u8;

            // Slope -> stone
            if slope_max > 0 && scale_mm_u64 > 0 {
                let xi = i64::from(x);
                let zi = i64::from(z);
                let h00 = i64::from(map.raw_height(xi, zi));
                let h10 = i64::from(map.raw_height(xi + 1, zi));
                let h01 = i64::from(map.raw_height(xi, zi + 1));
                let h11 = i64::from(map.raw_height(xi + 1, zi + 1));
                let gx = ((h10 - h00) + (h11 - h01)).unsigned_abs() / 2;
                let gz = ((h01 - h00) + (h11 - h10)).unsigned_abs() / 2;
                let slope = (gx * gx + gz * gz).isqrt() * scale_mm_u64 / 65535;
                raw_stone = raw_stone.max(ramp(slope, slope_from, slope_to, slope_max));
            }

            // Bands -> distance window over 4 m gameplay cells
            if let Some(terrain) = layer
                && !compiled_bands.is_empty()
            {
                let cell_x = x / 4;
                let cx_hm = 2 * x + 1;
                let min_cx = cell_x.saturating_sub(search_radius_cells);
                let min_cz = cell_z.saturating_sub(search_radius_cells);
                let max_cx = (cell_x + search_radius_cells).min(terrain.width().saturating_sub(1));
                let max_cz = (cell_z + search_radius_cells).min(terrain.height().saturating_sub(1));

                for cz in min_cz..=max_cz {
                    let c_z0 = 8 * cz;
                    let c_z1 = c_z0 + 8;
                    let dz = if cz_hm < c_z0 {
                        u64::from(c_z0 - cz_hm)
                    } else if cz_hm > c_z1 {
                        u64::from(cz_hm - c_z1)
                    } else {
                        0
                    };
                    let dz2 = dz * dz;

                    for cx in min_cx..=max_cx {
                        let Some(id) = terrain.get(cx, cz) else {
                            continue;
                        };
                        if !band_active[usize::from(id)] {
                            continue;
                        }
                        let c_x0 = 8 * cx;
                        let c_x1 = c_x0 + 8;
                        let dx = if cx_hm < c_x0 {
                            u64::from(c_x0 - cx_hm)
                        } else if cx_hm > c_x1 {
                            u64::from(cx_hm - c_x1)
                        } else {
                            0
                        };
                        let d_cm = ((dx * dx + dz2) * 2500).isqrt();

                        for band in &compiled_bands {
                            if d_cm < band.reach_cm && band.ids.contains(&id) {
                                let w = (u64::from(band.max) * (band.reach_cm - d_cm)
                                    / band.reach_cm) as u8;
                                match band.layer {
                                    Layer::GrassDry => raw_dry = raw_dry.max(w),
                                    Layer::EarthCracked => raw_earth = raw_earth.max(w),
                                    Layer::Mud => raw_mud = raw_mud.max(w),
                                    Layer::GrassGreen | Layer::StonePebbles => {}
                                }
                            }
                        }
                    }
                }
            }

            // Patches -> value noise, lifted in broken country and lowered in calm country
            let shift = field_noise.as_ref().map_or(0, |f| {
                let (sum, most) = f.sum(i64::from(x) * STEPS_PER_M, i64::from(z) * STEPS_PER_M);
                (sum as i64 * 2 - most as i64) * i64::from(fields.shift_permille) / most as i64
            });
            let mut noise = 0;
            for patch in &compiled_patches {
                if !patch.same_noise {
                    noise = patch.permille(x, z);
                }
                let n = noise.saturating_add_signed(shift);
                let w = ramp(n, patch.from, patch.to, patch.max);
                match patch.layer {
                    Layer::GrassDry => raw_dry = raw_dry.max(w),
                    Layer::EarthCracked => raw_earth = raw_earth.max(w),
                    Layer::Mud => raw_mud = raw_mud.max(w),
                    Layer::StonePebbles => raw_stone = raw_stone.max(w),
                    Layer::GrassGreen => {}
                }
            }

            // Sum rule: fixed priority stone -> mud -> earth -> dry; green is the remainder.
            let mut left: u8 = 255;
            let stone = raw_stone.min(left);
            left -= stone;
            let mud = raw_mud.min(left);
            left -= mud;
            let earth = raw_earth.min(left);
            left -= earth;
            let dry = raw_dry.min(left);

            let i = (x as usize) * 4;
            out[i..i + 4].copy_from_slice(&[dry, earth, mud, stone]);
        }
    };

    // The rows do not depend on each other, so they are shared out over the cores; the bits are the same for any number.
    let row_bytes = (width as usize) * 4;
    let rows_each = (height as usize).div_ceil(workers.max(1)).max(1);
    if row_bytes > 0 {
        std::thread::scope(|scope| {
            for (part, rows) in rgba.chunks_mut(row_bytes * rows_each).enumerate() {
                let row = &row;
                scope.spawn(move || {
                    for (i, out) in rows.chunks_exact_mut(row_bytes).enumerate() {
                        row((part * rows_each + i) as u32, out);
                    }
                });
            }
        });
    }

    WeightMask {
        width,
        height,
        rgba,
    }
}

#[cfg(test)]
mod tests;
