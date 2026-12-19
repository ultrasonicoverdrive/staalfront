//! Bloom (WP11.11l), in `assets/config/bloom_look.ron`. Presentation only; no checksum depends on it. The
//! rules are in `docs/rules/bloom_look.md`. How strong it is in a light (`strength`, `gain`) is per preset in
//! `light_look.ron` ([`crate::light_look::BloomLight`]).
//!
//! ```
//! use sf_data::bloom_look::BloomLook;
//!
//! let look = BloomLook::embedded();
//! assert!((2..=6).contains(&look.levels));
//! ```

use serde::Deserialize;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_BLOOM_LOOK: &str = include_str!("../../../assets/config/bloom_look.ron");

/// How much of each kind of light source goes into the bloom, each `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shares {
    /// The glow particles of `effects.ron` (flashes, sparks, fire dots).
    pub particles: f32,
    /// The tracer dots.
    pub tracers: f32,
    /// The flame and fireball sprites (WP11.11q).
    pub flames: f32,
    /// Emissive materials and lamps (WP11.11r).
    pub lamps: f32,
    /// Light cones (WP11.11r).
    pub cones: f32,
}

/// The look of the bloom.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BloomLook {
    pub enabled: bool,
    /// Levels of the blur chain with the emissive target as level 0, `2..=6`.
    pub levels: u32,
    /// `0.0..=1.0`: the share of each level taken from the wider levels below it.
    pub scatter: f32,
    /// `0.5..=64.0`: the luma at which the first downsample halves a group of taps (a Karis average).
    pub karis_knee: f32,
    /// Bloom pixels, `0.5..=4.0`: the least side of a glow quad.
    pub min_px: f32,
    pub shares: Shares,
}

fn range(name: &str, v: f32, lo: f32, hi: f32) -> Result<(), String> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be {lo} to {hi}, not {v}"))
    }
}

impl BloomLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<BloomLook, String> {
        let look: BloomLook = ron::from_str(text).map_err(|e| e.to_string())?;
        if !(2..=6).contains(&look.levels) {
            return Err(format!("levels must be 2 to 6, not {}", look.levels));
        }
        range("scatter", look.scatter, 0.0, 1.0)?;
        range("karis_knee", look.karis_knee, 0.5, 64.0)?;
        range("min_px", look.min_px, 0.5, 4.0)?;
        let s = &look.shares;
        for (name, v) in [
            ("particles", s.particles),
            ("tracers", s.tracers),
            ("flames", s.flames),
            ("lamps", s.lamps),
            ("cones", s.cones),
        ] {
            range(&format!("shares.{name}"), v, 0.0, 1.0)?;
        }
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> BloomLook {
        BloomLook::parse(EMBEDDED_BLOOM_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/bloom_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests;
