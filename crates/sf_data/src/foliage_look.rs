//! Foliage (WP11.11g): the cutout leaf cards and the wind, in `assets/config/foliage_look.ron`.
//! Presentation only; no checksum depends on it. The rules are in `docs/rules/foliage_look.md`.
//!
//! ```
//! use sf_data::foliage_look::FoliageLook;
//!
//! let look = FoliageLook::embedded();
//! assert!(look.cutout.cutoff_min < look.cutout.cutoff_max);
//! assert_eq!(look.zoom.share(0.0), 1.0);
//! ```

use serde::Deserialize;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_FOLIAGE_LOOK: &str = include_str!("../../../assets/config/foliage_look.ron");

/// The cutout material.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cutout {
    /// The range a glTF `alphaCutoff` may lie in, `0.01..=0.99`, `min <= max`.
    pub cutoff_min: f32,
    pub cutoff_max: f32,
    /// Anti-alias the leaf edge with alpha to coverage when the scene has more than one sample.
    pub alpha_to_coverage: bool,
}

/// The wind.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wind {
    pub enabled: bool,
    /// Degrees in the ground plane, `-360.0..=360.0`: 0 = along +x, 90 = along +z.
    pub direction_deg: f32,
    /// Metres a tip (weight 1) is pushed at the strongest, `0.0..=2.0`.
    pub strength_m: f32,
    /// Hertz, `0.01..=4.0`.
    pub sway_hz: f32,
    /// Metres per wave of the travelling sway, `1.0..=500.0`.
    pub wavelength_m: f32,
    /// Hertz of the gusts, `0.005..=2.0`.
    pub gust_hz: f32,
    /// Share of the push the gusts take, `0.0..=1.0`.
    pub gust_share: f32,
    /// Sideways flutter, share of the push, `0.0..=1.0`.
    pub flutter: f32,
    /// Share of the push a tip also sinks by, `0.0..=1.0`.
    pub droop: f32,
}

/// How the wind weakens with the camera's zoom (`0` close to `1` farthest).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZoomFade {
    /// Full wind up to this zoom, `0.0..=1.0`.
    pub full_until: f32,
    /// From this zoom on only `far_share` is left, `full_until < far_at <= 1.0`.
    pub far_at: f32,
    /// What is left of the wind at `far_at` and beyond, `0.0..=1.0`.
    pub far_share: f32,
}

impl ZoomFade {
    /// The share of the wind at `zoom`: 1 up to `full_until`, `far_share` from `far_at`, a smooth
    /// (smoothstep) ramp between.
    pub fn share(&self, zoom: f32) -> f32 {
        let t = ((zoom - self.full_until) / (self.far_at - self.full_until)).clamp(0.0, 1.0);
        let s = t * t * (3.0 - 2.0 * t);
        1.0 + (self.far_share - 1.0) * s
    }
}

/// What a wood may cost (WP11.20w-1): one field per cure.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cost {
    /// A fragment that alpha to coverage gives no sample is not lit. Never changes the picture.
    pub skip_uncovered: bool,
    /// The finest level of detail a leaf model casts its sun shadow from, `0..=3`; 0 = the level it is drawn at.
    pub shadow_level: u8,
    /// Lookups in the sun shadow map per lit leaf fragment: 1, 4 or 9.
    pub shadow_taps: u8,
    /// Leaf models are drawn nearest first.
    pub near_to_far: bool,
}

impl Cost {
    /// Every cure off: leaves as they were drawn before WP11.20w-1.
    pub const NONE: Cost = Cost {
        skip_uncovered: false,
        shadow_level: 0,
        shadow_taps: 9,
        near_to_far: false,
    };
}

/// The foliage look: the cutout rules, the wind, its zoom fade and what a wood may cost.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoliageLook {
    pub cutout: Cutout,
    pub wind: Wind,
    pub zoom: ZoomFade,
    pub cost: Cost,
}

impl FoliageLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<FoliageLook, String> {
        let look: FoliageLook = ron::from_str(text).map_err(|e| e.to_string())?;
        let range = |name: &str, v: f32, lo: f32, hi: f32| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be {lo} to {hi}, not {v}"))
            }
        };
        range("cutout.cutoff_min", look.cutout.cutoff_min, 0.01, 0.99)?;
        range("cutout.cutoff_max", look.cutout.cutoff_max, 0.01, 0.99)?;
        if look.cutout.cutoff_min > look.cutout.cutoff_max {
            return Err("cutout.cutoff_min must not be above cutout.cutoff_max".into());
        }
        let w = &look.wind;
        range("wind.direction_deg", w.direction_deg, -360.0, 360.0)?;
        range("wind.strength_m", w.strength_m, 0.0, 2.0)?;
        range("wind.sway_hz", w.sway_hz, 0.01, 4.0)?;
        range("wind.wavelength_m", w.wavelength_m, 1.0, 500.0)?;
        range("wind.gust_hz", w.gust_hz, 0.005, 2.0)?;
        range("wind.gust_share", w.gust_share, 0.0, 1.0)?;
        range("wind.flutter", w.flutter, 0.0, 1.0)?;
        range("wind.droop", w.droop, 0.0, 1.0)?;
        let z = &look.zoom;
        range("zoom.full_until", z.full_until, 0.0, 1.0)?;
        range("zoom.far_at", z.far_at, 0.0, 1.0)?;
        range("zoom.far_share", z.far_share, 0.0, 1.0)?;
        if z.full_until >= z.far_at {
            return Err("zoom.full_until must be below zoom.far_at".into());
        }
        if look.cost.shadow_level > 3 {
            return Err(format!(
                "cost.shadow_level must be 0 to 3, not {}",
                look.cost.shadow_level
            ));
        }
        if !matches!(look.cost.shadow_taps, 1 | 4 | 9) {
            return Err(format!(
                "cost.shadow_taps must be 1, 4 or 9, not {}",
                look.cost.shadow_taps
            ));
        }
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> FoliageLook {
        FoliageLook::parse(EMBEDDED_FOLIAGE_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/foliage_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_look_is_pinned() {
        let look = FoliageLook::embedded();
        assert_eq!(
            look.cutout,
            Cutout {
                cutoff_min: 0.05,
                cutoff_max: 0.95,
                alpha_to_coverage: true
            }
        );
        assert_eq!(
            look.wind,
            Wind {
                enabled: true,
                direction_deg: 25.0,
                strength_m: 0.14,
                sway_hz: 0.35,
                wavelength_m: 18.0,
                gust_hz: 0.06,
                gust_share: 0.5,
                flutter: 0.3,
                droop: 0.25
            }
        );
        assert_eq!(
            look.zoom,
            ZoomFade {
                full_until: 0.35,
                far_at: 0.9,
                far_share: 0.1
            }
        );
        assert_eq!(
            look.cost,
            Cost {
                skip_uncovered: true,
                shadow_level: 1,
                shadow_taps: 4,
                near_to_far: true
            }
        );
    }

    #[test]
    fn a_broken_look_is_refused() {
        // Line ends as LF whatever the checkout did, so the patterns below match on Windows too.
        let good = EMBEDDED_FOLIAGE_LOOK.replace("\r\n", "\n");
        let bad = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            FoliageLook::parse(&good.replacen(from, to, 1))
        };
        let err = |r: Result<FoliageLook, String>| r.unwrap_err();
        assert!(err(bad("cutoff_min: 0.05", "cutoff_min: 0.0")).contains("cutout.cutoff_min"));
        assert!(err(bad("cutoff_max: 0.95", "cutoff_max: 1.0")).contains("cutout.cutoff_max"));
        assert!(err(bad("cutoff_min: 0.05", "cutoff_min: 0.97")).contains("not be above"));
        assert!(err(bad("direction_deg: 25.0", "direction_deg: 400.0")).contains("direction_deg"));
        assert!(err(bad("strength_m: 0.14", "strength_m: 3.0")).contains("strength_m"));
        assert!(err(bad("strength_m: 0.14", "strength_m: -0.1")).contains("strength_m"));
        assert!(err(bad("sway_hz: 0.35", "sway_hz: 0.0")).contains("sway_hz"));
        assert!(err(bad("wavelength_m: 18.0", "wavelength_m: 0.5")).contains("wavelength_m"));
        assert!(err(bad("gust_hz: 0.06", "gust_hz: 5.0")).contains("gust_hz"));
        assert!(err(bad("gust_share: 0.5", "gust_share: 1.5")).contains("gust_share"));
        assert!(err(bad("flutter: 0.3", "flutter: 2.0")).contains("flutter"));
        assert!(err(bad("droop: 0.25", "droop: -1.0")).contains("droop"));
        assert!(err(bad("far_share: 0.1", "far_share: 1.5")).contains("far_share"));
        assert!(err(bad("full_until: 0.35", "full_until: 0.95")).contains("full_until"));
        assert!(bad("strength_m: 0.14", "strength_m: nan").is_err());
        assert!(bad("skip_uncovered: true", "skip_uncovered: 1").is_err());
        assert!(bad("near_to_far: true", "near_to_far: yes").is_err());
        assert!(err(bad("shadow_level: 1", "shadow_level: 4")).contains("shadow_level"));
        for taps in ["0", "2", "5", "16"] {
            let text = format!("shadow_taps: {taps}");
            assert!(
                err(bad("shadow_taps: 4", &text)).contains("shadow_taps"),
                "{taps}"
            );
        }
        assert!(
            bad(
                "enabled: true,\n        // Where",
                "enable: true,\n        // Where"
            )
            .is_err()
        );
    }

    #[test]
    fn the_zoom_fade_is_full_close_and_the_far_share_far() {
        let z = FoliageLook::embedded().zoom;
        assert_eq!(z.share(0.0), 1.0);
        assert_eq!(z.share(0.35), 1.0);
        assert!((z.share(0.9) - 0.1).abs() < 1e-6);
        assert!((z.share(1.0) - 0.1).abs() < 1e-6);
        // Smooth and falling: the middle of the ramp is the middle of the two ends.
        let mid = z.share(0.625);
        assert!((mid - 0.55).abs() < 1e-6, "{mid}");
        let mut last = 1.0;
        for i in 0..=100 {
            let s = z.share(i as f32 / 100.0);
            assert!(s <= last + 1e-6);
            last = s;
        }
    }
}
