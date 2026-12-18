//! Distance haze (WP11.11k), in `assets/config/haze_look.ron`. Presentation only; no checksum depends on
//! it. The rules are in `docs/rules/haze_look.md`. The colours of the haze belong to the light and are in
//! `light_look.ron` ([`crate::light_look::HazeColours`]).
//!
//! ```
//! use sf_data::haze_look::HazeLook;
//!
//! let look = HazeLook::embedded();
//! assert!(look.far.max > look.near.max);
//! ```

use serde::Deserialize;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_HAZE_LOOK: &str = include_str!("../../../assets/config/haze_look.ron");

/// One layer of haze: `max * (1 - exp(-(d - start) / reach))` from `start` on (distances in focus units).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    /// Focus distances, `0.5..=4.0`.
    pub start: f32,
    /// Focus distances, `1.0..=16.0`.
    pub reach: f32,
    /// What the layer takes at most, `0.0..=0.8`.
    pub max: f32,
}

/// The height term.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Height {
    /// Metres, `1.0..=500.0`.
    pub falloff_m: f32,
    /// `0.0..=1.0`.
    pub share: f32,
}

/// The sun side of the haze.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SunGlow {
    /// `0.0..=1.0`.
    pub amount: f32,
    /// `1.0..=32.0`.
    pub power: f32,
}

/// The look of the distance haze.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HazeLook {
    pub enabled: bool,
    pub near: Layer,
    pub far: Layer,
    pub height: Height,
    pub sun_glow: SunGlow,
    /// `0.0..=1.0`: the share of the haze colour a pixel with nothing drawn takes.
    pub sky_amount: f32,
}

fn range(name: &str, v: f32, lo: f32, hi: f32) -> Result<(), String> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be {lo} to {hi}, not {v}"))
    }
}

impl Layer {
    fn check(&self, name: &str) -> Result<(), String> {
        range(&format!("{name}.start"), self.start, 0.5, 4.0)?;
        range(&format!("{name}.reach"), self.reach, 1.0, 16.0)?;
        range(&format!("{name}.max"), self.max, 0.0, 0.8)
    }
}

impl HazeLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<HazeLook, String> {
        let look: HazeLook = ron::from_str(text).map_err(|e| e.to_string())?;
        look.near.check("near")?;
        look.far.check("far")?;
        range("height.falloff_m", look.height.falloff_m, 1.0, 500.0)?;
        range("height.share", look.height.share, 0.0, 1.0)?;
        range("sun_glow.amount", look.sun_glow.amount, 0.0, 1.0)?;
        range("sun_glow.power", look.sun_glow.power, 1.0, 32.0)?;
        range("sky_amount", look.sky_amount, 0.0, 1.0)?;
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> HazeLook {
        HazeLook::parse(EMBEDDED_HAZE_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/haze_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests;
