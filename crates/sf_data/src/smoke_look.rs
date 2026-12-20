//! Soft, lit smoke and dust (WP11.11f), in `assets/config/smoke_look.ron`. Presentation only; no checksum
//! depends on it. The rules are in `docs/rules/smoke_look.md`.
//!
//! ```
//! use sf_data::smoke_look::SmokeLook;
//!
//! let look = SmokeLook::embedded();
//! assert!(look.soft.fade_m > 0.0 && look.placeholder.grid >= 1);
//! ```

use serde::Deserialize;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_SMOKE_LOOK: &str = include_str!("../../../assets/config/smoke_look.ron");

/// Where the flipbook files are, under the assets folder.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlipbookFiles {
    pub png: String,
    pub manifest: String,
    /// The `name` of the entry in the manifest's `flipbooks`.
    pub flipbook: String,
}

/// The flipbook the engine draws when it has no file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placeholder {
    /// Frames across and down, `1..=8`.
    pub grid: u32,
    /// Side of one frame in pixels, `8..=256`.
    pub frame_px: u32,
    pub seed: u32,
}

/// How a puff meets what is behind it.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Soft {
    /// Metres over which the alpha falls to 0 in front of the surface behind, `0.05..=8.0`.
    pub fade_m: f32,
    /// How far the puff's front stands before its middle plane, as a share of its radius, `0.0..=1.0`.
    pub thickness: f32,
}

/// How the sun and the sky light a puff.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Light {
    /// Factor on the preset's sun colour, `0.0..=4.0`.
    pub sun: f32,
    /// Factor on the preset's sky and ground ambient, `0.0..=4.0`.
    pub ambient: f32,
    /// Sun reaching round the dark side, `0.0..=1.0`.
    pub wrap: f32,
    /// Sun light through the puff towards a camera that looks at the sun, `0.0..=2.0`.
    pub scatter: f32,
    /// Whether the sun shadow map darkens a puff.
    pub shadowed: bool,
}

/// The turning and the frames.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    /// Radians a second, `-3.0..=3.0`.
    pub spin_rad_s: f32,
    pub frame_blend: bool,
}

/// The soft smoke: on or off, the flipbook, and the rules.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmokeLook {
    pub enabled: bool,
    /// Sort soft smoke puffs back to front by view depth before upload.
    pub sort: bool,
    pub atlas: Option<FlipbookFiles>,
    pub placeholder: Placeholder,
    /// Puff diameter over the effect's `size_m`, `0.25..=8.0`.
    pub size_scale: f32,
    /// Factor on the flipbook's density, `0.1..=8.0`.
    pub density_gain: f32,
    /// The most a puff is across on the screen, physical pixels, `32.0..=4096.0`: a bigger one (a camera
    /// close to it) is drawn smaller, which bounds the fill cost of smoke that fills the screen.
    pub max_px: f32,
    pub soft: Soft,
    pub light: Light,
    pub motion: Motion,
}

impl SmokeLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<SmokeLook, String> {
        let look: SmokeLook = ron::from_str(text).map_err(|e| e.to_string())?;
        let range = |name: &str, v: f32, lo: f32, hi: f32| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be {lo} to {hi}, not {v}"))
            }
        };
        let count = |name: &str, v: u32, lo: u32, hi: u32| {
            if (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be {lo} to {hi}, not {v}"))
            }
        };
        count("placeholder.grid", look.placeholder.grid, 1, 8)?;
        count("placeholder.frame_px", look.placeholder.frame_px, 8, 256)?;
        range("size_scale", look.size_scale, 0.25, 8.0)?;
        range("density_gain", look.density_gain, 0.1, 8.0)?;
        range("max_px", look.max_px, 32.0, 4096.0)?;
        range("soft.fade_m", look.soft.fade_m, 0.05, 8.0)?;
        range("soft.thickness", look.soft.thickness, 0.0, 1.0)?;
        range("light.sun", look.light.sun, 0.0, 4.0)?;
        range("light.ambient", look.light.ambient, 0.0, 4.0)?;
        range("light.wrap", look.light.wrap, 0.0, 1.0)?;
        range("light.scatter", look.light.scatter, 0.0, 2.0)?;
        range("motion.spin_rad_s", look.motion.spin_rad_s, -3.0, 3.0)?;
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> SmokeLook {
        SmokeLook::parse(EMBEDDED_SMOKE_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/smoke_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_look_is_pinned() {
        let look = SmokeLook::embedded();
        assert!(look.enabled);
        assert!(look.sort);
        assert_eq!(
            look.atlas,
            Some(FlipbookFiles {
                png: "fx/smoke_puff.png".into(),
                manifest: "fx/fx_manifest.ron".into(),
                flipbook: "smoke_puff".into()
            })
        );
        assert_eq!(
            look.placeholder,
            Placeholder {
                grid: 4,
                frame_px: 64,
                seed: 7
            }
        );
        assert_eq!(look.size_scale, 1.6);
        assert_eq!(look.density_gain, 1.5);
        assert_eq!(look.max_px, 320.0);
        assert_eq!(
            look.soft,
            Soft {
                fade_m: 1.2,
                thickness: 0.6
            }
        );
        assert_eq!(
            look.light,
            Light {
                sun: 1.0,
                ambient: 1.0,
                wrap: 0.45,
                scatter: 0.35,
                shadowed: true
            }
        );
        assert_eq!(
            look.motion,
            Motion {
                spin_rad_s: 0.3,
                frame_blend: true
            }
        );
    }

    #[test]
    fn a_broken_look_is_refused() {
        let good = EMBEDDED_SMOKE_LOOK;
        let bad = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            SmokeLook::parse(&good.replacen(from, to, 1))
        };
        let err = |r: Result<SmokeLook, String>| r.unwrap_err();
        assert!(err(bad("grid: 4", "grid: 0")).contains("placeholder.grid"));
        assert!(err(bad("grid: 4", "grid: 9")).contains("placeholder.grid"));
        assert!(err(bad("frame_px: 64", "frame_px: 4")).contains("placeholder.frame_px"));
        assert!(err(bad("size_scale: 1.6", "size_scale: 0.0")).contains("size_scale"));
        assert!(err(bad("density_gain: 1.5", "density_gain: 20.0")).contains("density_gain"));
        assert!(err(bad("max_px: 320.0", "max_px: 8.0")).contains("max_px"));
        assert!(err(bad("max_px: 320.0", "max_px: 9000.0")).contains("max_px"));
        assert!(err(bad("fade_m: 1.2", "fade_m: 0.0")).contains("soft.fade_m"));
        assert!(err(bad("thickness: 0.6", "thickness: 1.5")).contains("soft.thickness"));
        assert!(err(bad("sun: 1.0", "sun: -1.0")).contains("light.sun"));
        assert!(err(bad("wrap: 0.45", "wrap: 2.0")).contains("light.wrap"));
        assert!(err(bad("scatter: 0.35", "scatter: 9.0")).contains("light.scatter"));
        assert!(err(bad("spin_rad_s: 0.3", "spin_rad_s: 30.0")).contains("motion.spin_rad_s"));
        assert!(bad("enabled:", "enable:").is_err());
        assert!(bad("size_scale: 1.6", "size_scale: nan").is_err());
    }

    #[test]
    fn no_atlas_is_allowed() {
        let text = EMBEDDED_SMOKE_LOOK.replacen(
            "Some((png: \"fx/smoke_puff.png\", manifest: \"fx/fx_manifest.ron\", flipbook: \"smoke_puff\"))",
            "None",
            1,
        );
        assert_eq!(SmokeLook::parse(&text).unwrap().atlas, None);
    }
}
