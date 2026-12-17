//! Screen-space ambient occlusion (WP11.11i), in `assets/config/ao_look.ron`. Presentation only; no
//! checksum depends on it. The rules are in `docs/rules/ao_look.md`.
//!
//! ```
//! use sf_data::ao_look::AoLook;
//!
//! let look = AoLook::embedded();
//! assert!(look.radius_m > 0.0 && look.fade_px.from > look.fade_px.to);
//! ```

use serde::Deserialize;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_AO_LOOK: &str = include_str!("../../../assets/config/ao_look.ron");

/// The radius' size on the screen over which the darkening fades out.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FadePx {
    /// Full darkening at or above this many pixels.
    pub from: f32,
    /// No darkening at or below this many pixels.
    pub to: f32,
}

/// The look of the ambient occlusion.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AoLook {
    pub enabled: bool,
    /// World metres, `0.1..=3.0`.
    pub radius_m: f32,
    /// `0.0..=2.0`.
    pub strength: f32,
    /// Metres, `0.0..=0.2`.
    pub bias_m: f32,
    /// One of 4, 8, 12, 16.
    pub samples: u32,
    /// Pixels, `8.0..=128.0`.
    pub max_radius_px: f32,
    /// Pixels, each `0.5..=16.0`, `from > to`.
    pub fade_px: FadePx,
    /// `0.0..=64.0`.
    pub blur_sharpness: f32,
    /// `0.5..=16.0`.
    pub upsample_footprints: f32,
    pub half_res: bool,
}

impl AoLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<AoLook, String> {
        let look: AoLook = ron::from_str(text).map_err(|e| e.to_string())?;
        let range = |name: &str, v: f32, lo: f32, hi: f32| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be {lo} to {hi}, not {v}"))
            }
        };
        range("radius_m", look.radius_m, 0.1, 3.0)?;
        range("strength", look.strength, 0.0, 2.0)?;
        range("bias_m", look.bias_m, 0.0, 0.2)?;
        if ![4, 8, 12, 16].contains(&look.samples) {
            return Err(format!(
                "samples must be 4, 8, 12 or 16, not {}",
                look.samples
            ));
        }
        range("max_radius_px", look.max_radius_px, 8.0, 128.0)?;
        range("fade_px.from", look.fade_px.from, 0.5, 16.0)?;
        range("fade_px.to", look.fade_px.to, 0.5, 16.0)?;
        if look.fade_px.from <= look.fade_px.to {
            return Err(format!(
                "fade_px.from ({}) must be bigger than fade_px.to ({})",
                look.fade_px.from, look.fade_px.to
            ));
        }
        range("blur_sharpness", look.blur_sharpness, 0.0, 64.0)?;
        range("upsample_footprints", look.upsample_footprints, 0.5, 16.0)?;
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> AoLook {
        AoLook::parse(EMBEDDED_AO_LOOK).unwrap_or_else(|e| panic!("assets/config/ao_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_look_is_pinned() {
        let look = AoLook::embedded();
        assert!(look.enabled);
        assert_eq!(look.radius_m, 0.7);
        assert_eq!(look.strength, 1.0);
        assert_eq!(look.bias_m, 0.03);
        assert_eq!(look.samples, 8);
        assert_eq!(look.max_radius_px, 48.0);
        assert_eq!(look.fade_px, FadePx { from: 4.0, to: 1.5 });
        assert_eq!(look.blur_sharpness, 12.0);
        assert_eq!(look.upsample_footprints, 3.0);
        assert!(look.half_res);
    }

    #[test]
    fn a_broken_look_is_refused() {
        let good = EMBEDDED_AO_LOOK;
        let bad = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            AoLook::parse(&good.replacen(from, to, 1)).unwrap_err()
        };
        assert!(bad("radius_m: 0.7", "radius_m: 0.05").contains("radius_m"));
        assert!(bad("radius_m: 0.7", "radius_m: 3.5").contains("radius_m"));
        assert!(bad("strength: 1.0", "strength: 2.5").contains("strength"));
        assert!(bad("strength: 1.0", "strength: -0.1").contains("strength"));
        assert!(bad("bias_m: 0.03", "bias_m: 0.5").contains("bias_m"));
        assert!(bad("samples: 8", "samples: 7").contains("samples"));
        assert!(bad("samples: 8", "samples: 32").contains("samples"));
        assert!(bad("max_radius_px: 48.0", "max_radius_px: 4.0").contains("max_radius_px"));
        assert!(bad("max_radius_px: 48.0", "max_radius_px: 200.0").contains("max_radius_px"));
        assert!(bad("from: 4.0", "from: 20.0").contains("fade_px.from"));
        assert!(bad("to: 1.5", "to: 0.1").contains("fade_px.to"));
        assert!(bad("from: 4.0", "from: 1.0").contains("bigger"));
        assert!(bad("blur_sharpness: 12.0", "blur_sharpness: 80.0").contains("blur_sharpness"));
        assert!(bad("upsample_footprints: 3.0", "upsample_footprints: 0.1").contains("upsample"));
        // A field that is not there is not a typo that passes.
        assert!(
            AoLook::parse(&good.replacen("half_res: true", "half_res: true, extra: 1", 1)).is_err()
        );
    }

    #[test]
    fn every_number_of_the_shipped_look_is_inside_its_range_at_both_ends() {
        let good = EMBEDDED_AO_LOOK;
        for (from, to) in [
            ("radius_m: 0.7", "radius_m: 0.1"),
            ("radius_m: 0.7", "radius_m: 3.0"),
            ("strength: 1.0", "strength: 0.0"),
            ("strength: 1.0", "strength: 2.0"),
            ("bias_m: 0.03", "bias_m: 0.0"),
            ("bias_m: 0.03", "bias_m: 0.2"),
            ("samples: 8", "samples: 4"),
            ("samples: 8", "samples: 16"),
            ("max_radius_px: 48.0", "max_radius_px: 8.0"),
            ("max_radius_px: 48.0", "max_radius_px: 128.0"),
            ("blur_sharpness: 12.0", "blur_sharpness: 0.0"),
            ("blur_sharpness: 12.0", "blur_sharpness: 64.0"),
        ] {
            AoLook::parse(&good.replacen(from, to, 1)).unwrap_or_else(|e| panic!("{to}: {e}"));
        }
    }
}
