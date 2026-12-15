//! The colour grades of WP11.11a-0, in `assets/config/grade_look.ron`: named presets for the pure
//! grade function `sf_render::grade`. Presentation only; no checksum depends on it. How each number
//! acts, and in what order, is in `docs/rules/grade_look.md`.
//!
//! ```
//! use sf_data::grade_look::GradeLook;
//!
//! let look = GradeLook::embedded();
//! assert!(look.preset("neutral").is_some());
//! ```

use serde::Deserialize;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_GRADE_LOOK: &str = include_str!("../../../assets/config/grade_look.ron");

/// One grade. Every field has a value that leaves the picture alone (the `neutral` preset).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradeParams {
    /// Stops added before anything else, `-3.0..=3.0`.
    pub exposure: f32,
    /// White balance, blue to orange, `-1.0..=1.0` (positive is warmer).
    pub temperature: f32,
    /// White balance, magenta to green, `-1.0..=1.0` (positive is greener).
    pub tint: f32,
    /// Slope of the curve at mid-grey, `0.5..=2.0` (1 leaves it).
    pub slope: f32,
    /// How much of the shade darkening of `slope` is given back, `0.0..=1.0`.
    pub toe: f32,
    /// How early the highlights roll off, `0.0..=1.0` (0 is no roll-off).
    pub shoulder: f32,
    /// The curve level that becomes white, `0.5..=4.0`.
    pub white_point: f32,
    /// Global saturation, `0.0..=2.0`.
    pub saturation: f32,
    /// Hue (degrees) at the middle of the greens band, `0.0..360.0`.
    pub green_centre: f32,
    /// Full width of the greens band in degrees, `0.0..=180.0`.
    pub green_width: f32,
    /// Hue shift at the middle of the band, degrees, `-60.0..=60.0` (negative is toward ochre).
    pub green_hue_shift: f32,
    /// Saturation scale at the middle of the band, `0.0..=2.0`.
    pub green_saturation: f32,
    /// Bleach bypass strength, `0.0..=1.0`.
    pub bleach: f32,
    /// Offset added in the shadows (sRGB-encoded units, per channel), each `-0.2..=0.2`.
    pub shadow_tint: [f32; 3],
    /// Offset added in the highlights, each `-0.2..=0.2`.
    pub highlight_tint: [f32; 3],
    /// Moves the shadow/highlight pivot, `-1.0..=1.0`.
    pub split_balance: f32,
    /// Darkening at the picture corner, `0.0..=0.6`.
    pub vignette: f32,
    /// Distance from the middle (0 middle, 1 corner) where the vignette starts, `0.0..=0.95`.
    pub vignette_start: f32,
    /// Grain amplitude as a share of full range, `0.0..=0.1`.
    pub grain: f32,
}

/// A named grade.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradePreset {
    pub name: String,
    pub look: GradeParams,
}

/// The shipped presets, in file order.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradeLook {
    pub presets: Vec<GradePreset>,
}

impl GradeParams {
    /// Checks every number against its range. The error names the field.
    pub fn check(&self) -> Result<(), String> {
        let mut checks: Vec<(String, f32, f32, f32)> = vec![
            ("exposure".into(), self.exposure, -3.0, 3.0),
            ("temperature".into(), self.temperature, -1.0, 1.0),
            ("tint".into(), self.tint, -1.0, 1.0),
            ("slope".into(), self.slope, 0.5, 2.0),
            ("toe".into(), self.toe, 0.0, 1.0),
            ("shoulder".into(), self.shoulder, 0.0, 1.0),
            ("white_point".into(), self.white_point, 0.5, 4.0),
            ("saturation".into(), self.saturation, 0.0, 2.0),
            ("green_centre".into(), self.green_centre, 0.0, 360.0),
            ("green_width".into(), self.green_width, 0.0, 180.0),
            ("green_hue_shift".into(), self.green_hue_shift, -60.0, 60.0),
            ("green_saturation".into(), self.green_saturation, 0.0, 2.0),
            ("bleach".into(), self.bleach, 0.0, 1.0),
            ("split_balance".into(), self.split_balance, -1.0, 1.0),
            ("vignette".into(), self.vignette, 0.0, 0.6),
            ("vignette_start".into(), self.vignette_start, 0.0, 0.95),
            ("grain".into(), self.grain, 0.0, 0.1),
        ];
        for (i, v) in self.shadow_tint.iter().enumerate() {
            checks.push((format!("shadow_tint[{i}]"), *v, -0.2, 0.2));
        }
        for (i, v) in self.highlight_tint.iter().enumerate() {
            checks.push((format!("highlight_tint[{i}]"), *v, -0.2, 0.2));
        }
        for (name, v, lo, hi) in checks {
            if !(lo..=hi).contains(&v) {
                return Err(format!("{name} must be {lo} to {hi}, not {v}"));
            }
        }
        if self.green_centre >= 360.0 {
            return Err(format!(
                "green_centre must be 0 to under 360, not {}",
                self.green_centre
            ));
        }
        Ok(())
    }
}

impl GradeLook {
    /// Reads and checks the presets. The error says which preset and which number is wrong.
    pub fn parse(text: &str) -> Result<GradeLook, String> {
        let look: GradeLook = ron::from_str(text).map_err(|e| e.to_string())?;
        for (i, p) in look.presets.iter().enumerate() {
            if p.name.is_empty() {
                return Err(format!("preset {i} has an empty name"));
            }
            if look.presets[..i].iter().any(|q| q.name == p.name) {
                return Err(format!("preset name \"{}\" is used twice", p.name));
            }
            p.look
                .check()
                .map_err(|e| format!("preset \"{}\": {e}", p.name))?;
        }
        if look.preset("neutral").is_none() {
            return Err("there must be a preset named \"neutral\"".to_string());
        }
        Ok(look)
    }

    /// The shipped presets. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> GradeLook {
        GradeLook::parse(EMBEDDED_GRADE_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/grade_look.ron: {e}"))
    }

    /// The preset of that name.
    pub fn preset(&self, name: &str) -> Option<&GradeParams> {
        self.presets
            .iter()
            .find(|p| p.name == name)
            .map(|p| &p.look)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preset_names_and_their_order_are_pinned() {
        let look = GradeLook::embedded();
        let names: Vec<&str> = look.presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["neutral", "bleach", "overcast", "dusk"]);
    }

    #[test]
    fn neutral_is_the_identity_setting() {
        let n = *GradeLook::embedded().preset("neutral").unwrap();
        assert_eq!(n.exposure, 0.0);
        assert_eq!(n.temperature, 0.0);
        assert_eq!(n.tint, 0.0);
        assert_eq!(n.slope, 1.0);
        assert_eq!(n.toe, 0.0);
        assert_eq!(n.shoulder, 0.0);
        assert_eq!(n.white_point, 1.0);
        assert_eq!(n.saturation, 1.0);
        assert_eq!(n.green_hue_shift, 0.0);
        assert_eq!(n.green_saturation, 1.0);
        assert_eq!(n.bleach, 0.0);
        assert_eq!(n.shadow_tint, [0.0; 3]);
        assert_eq!(n.highlight_tint, [0.0; 3]);
        assert_eq!(n.split_balance, 0.0);
        assert_eq!(n.vignette, 0.0);
        assert_eq!(n.grain, 0.0);
    }

    // Literals of the shipped file, so a changed number is a deliberate act.
    #[test]
    fn the_shipped_presets_are_pinned() {
        let look = GradeLook::embedded();
        let b = look.preset("bleach").unwrap();
        assert_eq!(b.saturation, PIN_BLEACH.0);
        assert_eq!(b.green_saturation, PIN_BLEACH.1);
        assert_eq!(b.green_hue_shift, PIN_BLEACH.2);
        assert_eq!(b.bleach, PIN_BLEACH.3);
        assert_eq!(b.slope, PIN_BLEACH.4);
        assert_eq!(b.vignette, PIN_BLEACH.5);
        assert_eq!(b.grain, PIN_BLEACH.6);
        let o = look.preset("overcast").unwrap();
        assert_eq!(o.saturation, PIN_OVERCAST.0);
        assert_eq!(o.temperature, PIN_OVERCAST.1);
        assert_eq!(o.slope, PIN_OVERCAST.2);
        assert_eq!(o.bleach, PIN_OVERCAST.3);
        let d = look.preset("dusk").unwrap();
        assert_eq!(d.saturation, PIN_DUSK.0);
        assert_eq!(d.temperature, PIN_DUSK.1);
        assert_eq!(d.shadow_tint, PIN_DUSK.2);
        assert_eq!(d.highlight_tint, PIN_DUSK.3);
    }

    // (saturation, green_saturation, green_hue_shift, bleach, slope, vignette, grain)
    const PIN_BLEACH: (f32, f32, f32, f32, f32, f32, f32) =
        (0.75, 0.55, -10.0, 0.4, 1.2, 0.15, 0.025);
    // (saturation, temperature, slope, bleach)
    const PIN_OVERCAST: (f32, f32, f32, f32) = (0.65, -0.15, 1.1, 0.2);
    // (saturation, temperature, shadow_tint, highlight_tint)
    const PIN_DUSK: (f32, f32, [f32; 3], [f32; 3]) =
        (0.78, 0.35, [-0.02, 0.0, 0.03], [0.03, 0.012, -0.025]);

    #[test]
    fn a_broken_look_is_refused_with_a_clear_message() {
        let good = EMBEDDED_GRADE_LOOK;
        let bad = good.replacen("saturation: 0.75,", "saturation: 3.0,", 1);
        let e = GradeLook::parse(&bad).unwrap_err();
        assert!(
            e.contains("preset \"bleach\"") && e.contains("saturation must be 0 to 2"),
            "{e}"
        );
        let e = GradeLook::parse(&good.replacen("bleach: 0.4,", "bleach: -0.1,", 1)).unwrap_err();
        assert!(e.contains("bleach"), "{e}");
        let e = GradeLook::parse(&good.replacen("grain: 0.025,", "grain: 0.5,", 1)).unwrap_err();
        assert!(e.contains("grain"), "{e}");
        assert!(GradeLook::parse(&good.replacen("slope:", "slopes:", 1)).is_err());
        let e =
            GradeLook::parse(&good.replacen("name: \"dusk\"", "name: \"bleach\"", 1)).unwrap_err();
        assert!(e.contains("twice"), "{e}");
        let e = GradeLook::parse(&good.replacen("name: \"neutral\"", "name: \"plain\"", 1))
            .unwrap_err();
        assert!(e.contains("neutral"), "{e}");
        let nan = good.replacen("bleach: 0.4,", "bleach: 0.0 / 0.0,", 1);
        assert!(GradeLook::parse(&nan).is_err());
    }
}
