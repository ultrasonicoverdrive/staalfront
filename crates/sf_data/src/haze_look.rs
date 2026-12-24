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

/// One edge of the clear island round a unit (WP11.11k-2): an ellipse of `radii` times the contact shadow's half
/// extents plus `plus_m` metres on each axis.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IslandEdge {
    /// Times the contact shadow's half extents, `1.0..=6.0`.
    pub radii: f32,
    /// Metres added on each axis, `0.0..=8.0`.
    pub plus_m: f32,
}

/// How the haze leaves units clear (WP11.11k-2, `docs/rules/haze_look.md`): the units write "clear" into the haze
/// mask, and one ground quad per unit (the clear island) clears the ground round it, flat out to `clear_flat` and
/// fading to nothing at `clear_outer`.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Units {
    /// The share of the haze a unit's own pixels take, `0.0..=1.0` (0: none).
    pub share: f32,
    /// Where the island is fully clear.
    pub clear_flat: IslandEdge,
    /// Where it has faded to nothing; larger than `clear_flat` on both numbers, on one of them strictly.
    pub clear_outer: IslandEdge,
    /// How clear the island is inside `clear_flat`, `0.0..=1.0` (1: no haze there at all).
    pub clear_strength: f32,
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
    /// What the units leave clear (WP11.11k-2).
    pub units: Units,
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
        let u = &look.units;
        range("units.share", u.share, 0.0, 1.0)?;
        range("units.clear_strength", u.clear_strength, 0.0, 1.0)?;
        for (name, e) in [("clear_flat", u.clear_flat), ("clear_outer", u.clear_outer)] {
            range(&format!("units.{name}.radii"), e.radii, 1.0, 6.0)?;
            range(&format!("units.{name}.plus_m"), e.plus_m, 0.0, 8.0)?;
        }
        if u.clear_outer.radii < u.clear_flat.radii
            || u.clear_outer.plus_m < u.clear_flat.plus_m
            || u.clear_outer == u.clear_flat
        {
            return Err(
                "units.clear_outer must be larger than units.clear_flat (both numbers at least as large, one larger)"
                    .into(),
            );
        }
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> HazeLook {
        HazeLook::parse(EMBEDDED_HAZE_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/haze_look.ron: {e}"))
    }

    /// For tests only (WP11.18b): a fixed look with haze at every camera of the game, the numbers that were
    /// shipped from WP11.11k-2 to WP11.18b. The tests of the mechanism (the formula, the mask, the islands, the
    /// passes) use it, so that they keep a haze to measure whatever `haze_look.ron` ships.
    #[doc(hidden)]
    pub fn test_look() -> HazeLook {
        HazeLook {
            enabled: true,
            near: Layer {
                start: 1.0,
                reach: 1.0,
                max: 0.35,
            },
            far: Layer {
                start: 2.15,
                reach: 4.0,
                max: 0.5,
            },
            height: Height {
                falloff_m: 60.0,
                share: 0.6,
            },
            sun_glow: SunGlow {
                amount: 0.5,
                power: 4.0,
            },
            sky_amount: 0.0,
            units: Units {
                share: 0.0,
                clear_flat: IslandEdge {
                    radii: 1.25,
                    plus_m: 1.0,
                },
                clear_outer: IslandEdge {
                    radii: 2.5,
                    plus_m: 2.0,
                },
                clear_strength: 1.0,
            },
        }
    }
}

#[cfg(test)]
mod tests;
