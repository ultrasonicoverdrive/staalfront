//! The contact shadow under every unit (WP11.7a), in `assets/config/shadow_look.ron`.
//! Presentation only; no checksum depends on it. The rules are in `docs/rules/shadow_look.md`.
//!
//! ```
//! use sf_data::shadow_look::ShadowLook;
//!
//! let look = ShadowLook::embedded();
//! assert!(look.enabled);
//! assert!(look.infantry.opacity > 0.0 && look.infantry.opacity <= 1.0);
//! ```

use serde::Deserialize;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_SHADOW_LOOK: &str = include_str!("../../../assets/config/shadow_look.ron");

/// An sRGB colour, bytes.
pub type Rgb = (u8, u8, u8);

/// The look of the shadow of one class of unit.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassShadow {
    /// Opacity in the middle, `0.0..=1.0`.
    pub opacity: f32,
    /// The share of the radius over which the shadow falls off to nothing: `0.05..=1.0`.
    pub softness: f32,
    /// The factor on the model's footprint, `0.25..=4.0`.
    pub size: f32,
}

/// The contact shadow: on or off, its colour, how high it floats, and the look per class.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShadowLook {
    /// Whether shadows are built and drawn at all.
    pub enabled: bool,
    /// The colour of the shadow (sRGB bytes).
    pub colour: Rgb,
    /// Metres the decal floats over the ground under it, `0.0..=0.5`.
    pub lift: f32,
    /// The least radius of the ellipse in metres, `0.0..=2.0`.
    pub min_radius: f32,
    pub infantry: ClassShadow,
    pub vehicle: ClassShadow,
    pub vessel: ClassShadow,
}

impl ShadowLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<ShadowLook, String> {
        let look: ShadowLook = ron::from_str(text).map_err(|e| e.to_string())?;
        let range = |name: &str, v: f32, lo: f32, hi: f32| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be {lo} to {hi}, not {v}"))
            }
        };
        range("lift", look.lift, 0.0, 0.5)?;
        range("min_radius", look.min_radius, 0.0, 2.0)?;
        for (name, c) in [
            ("infantry", look.infantry),
            ("vehicle", look.vehicle),
            ("vessel", look.vessel),
        ] {
            range(&format!("{name}.opacity"), c.opacity, 0.0, 1.0)?;
            range(&format!("{name}.softness"), c.softness, 0.05, 1.0)?;
            range(&format!("{name}.size"), c.size, 0.25, 4.0)?;
        }
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> ShadowLook {
        ShadowLook::parse(EMBEDDED_SHADOW_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/shadow_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_look_is_pinned() {
        let look = ShadowLook::embedded();
        assert!(look.enabled);
        assert_eq!(look.colour, (12, 12, 6));
        assert_eq!(look.lift, 0.04);
        assert_eq!(look.min_radius, 0.3);
        let c = |opacity, softness, size| ClassShadow {
            opacity,
            softness,
            size,
        };
        assert_eq!(look.infantry, c(0.55, 0.75, 1.5));
        assert_eq!(look.vehicle, c(0.60, 0.60, 1.2));
        assert_eq!(look.vessel, c(0.40, 0.70, 1.15));
    }

    #[test]
    fn a_broken_look_is_refused() {
        let good = EMBEDDED_SHADOW_LOOK;
        let bad = |from: &str, to: &str| ShadowLook::parse(&good.replacen(from, to, 1));
        let err = |r: Result<ShadowLook, String>| r.unwrap_err();
        assert!(err(bad("opacity: 0.55", "opacity: 1.5")).contains("infantry.opacity"));
        assert!(err(bad("softness: 0.60", "softness: 0.0")).contains("vehicle.softness"));
        assert!(err(bad("size: 1.15", "size: 9.0")).contains("vessel.size"));
        assert!(err(bad("lift: 0.04", "lift: 2.0")).contains("lift"));
        assert!(bad("min_radius: 0.3", "min_radius: -1.0").is_err());
        assert!(bad("enabled:", "enable:").is_err());
    }
}
