//! The surface shading of painted models (WP11.11h), in `assets/config/surface_look.ron`: normal
//! strength, sun and sky specular, the roughness floor. Presentation only; no checksum depends on
//! it. The rules are in `docs/rules/surface_look.md`.
//!
//! ```
//! use sf_data::surface_look::SurfaceLook;
//!
//! let look = SurfaceLook::embedded();
//! assert!(look.enabled);
//! assert!(look.min_roughness >= 0.05);
//! ```

use serde::Deserialize;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_SURFACE_LOOK: &str = include_str!("../../../assets/config/surface_look.ron");

/// The shading of a mesh that has a detail image (normal, roughness, metal).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceLook {
    /// Off: no detail image is bound or read, every mesh takes the Lambert line of before WP11.11h.
    pub enabled: bool,
    /// The factor on the normal's x and y from the image, `0.0..=2.0`.
    pub normal_strength: f32,
    /// The factor on the sun's specular highlight, `0.0..=2.0`.
    pub specular: f32,
    /// The share of the sky and ground light that reflects, `0.0..=1.0`.
    pub ambient_specular: f32,
    /// The roughness floor: no highlight is sharper than this, `0.05..=1.0`.
    pub min_roughness: f32,
    /// The share of the normal's screen-space variance added to the roughness, `0.0..=1.0`.
    pub specular_aa: f32,
}

impl SurfaceLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<SurfaceLook, String> {
        let look: SurfaceLook = ron::from_str(text).map_err(|e| e.to_string())?;
        let range = |name: &str, v: f32, lo: f32, hi: f32| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be {lo} to {hi}, not {v}"))
            }
        };
        range("normal_strength", look.normal_strength, 0.0, 2.0)?;
        range("specular", look.specular, 0.0, 2.0)?;
        range("ambient_specular", look.ambient_specular, 0.0, 1.0)?;
        range("min_roughness", look.min_roughness, 0.05, 1.0)?;
        range("specular_aa", look.specular_aa, 0.0, 1.0)?;
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> SurfaceLook {
        SurfaceLook::parse(EMBEDDED_SURFACE_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/surface_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_look_is_pinned() {
        let look = SurfaceLook::embedded();
        assert!(look.enabled);
        assert_eq!(look.normal_strength, 1.0);
        assert_eq!(look.specular, 1.0);
        assert_eq!(look.ambient_specular, 0.5);
        assert_eq!(look.min_roughness, 0.25);
        assert_eq!(look.specular_aa, 0.5);
    }

    #[test]
    fn a_broken_look_is_refused() {
        let good = EMBEDDED_SURFACE_LOOK;
        let bad = |from: &str, to: &str| {
            assert!(good.contains(from), "{from} is not in the shipped file");
            SurfaceLook::parse(&good.replacen(from, to, 1))
        };
        assert!(bad("normal_strength: 1.0", "normal_strength: 2.5").is_err());
        assert!(bad("specular: 1.0", "specular: -0.1").is_err());
        assert!(bad("ambient_specular: 0.5", "ambient_specular: 1.5").is_err());
        assert!(bad("min_roughness: 0.25", "min_roughness: 0.0").is_err());
        assert!(bad("specular_aa: 0.5", "specular_aa: 2.0").is_err());
        assert!(bad("enabled:", "enable:").is_err());
        assert!(bad("min_roughness: 0.25", "min_roughness: NaN").is_err());
    }
}
