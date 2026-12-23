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
    /// The tone curve in front of everything else (WP11.18a); `None` cuts light over 1 off.
    #[serde(default)]
    pub tone: Option<ToneParams>,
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

/// The tone curve of a grade (WP11.18a, `sf_render::grade::tone_map`): what happens to linear light
/// over the knee before the grade, which only takes `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToneParams {
    /// Stops added before the curve, `-2.0..=2.0`.
    pub pre_exposure: f32,
    /// Light whose brightest channel is at most this is left alone, `0.0..=0.95`.
    pub knee: f32,
    /// How fast light far over the knee pales to white, `0.0..=1.0`.
    pub desat: f32,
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
    /// The preset the game starts with (a name in `presets`). Change this one word to change the
    /// look of the game; the F1 panel cycles through the presets while it runs.
    pub active: String,
    /// How many times a second the grain changes (the film frame it is held for), `1..=240`.
    pub grain_hz: u32,
    pub presets: Vec<GradePreset>,
}

impl GradeParams {
    /// The identity look, the same numbers as the `neutral` preset of the shipped file (a test
    /// compares them). The renderer starts with it, so a test that sets no look sees no grade.
    pub const NEUTRAL: GradeParams = GradeParams {
        tone: None,
        exposure: 0.0,
        temperature: 0.0,
        tint: 0.0,
        slope: 1.0,
        toe: 0.0,
        shoulder: 0.0,
        white_point: 1.0,
        saturation: 1.0,
        green_centre: 115.0,
        green_width: 100.0,
        green_hue_shift: 0.0,
        green_saturation: 1.0,
        bleach: 0.0,
        shadow_tint: [0.0; 3],
        highlight_tint: [0.0; 3],
        split_balance: 0.0,
        vignette: 0.0,
        vignette_start: 0.5,
        grain: 0.0,
    };

    /// True when this look leaves every colour alone: the grade function is the identity, there is
    /// no vignette and no grain. The renderer then copies the scene as it is. Fields that only act
    /// together with another (`toe` with a `slope` away from 1, the band's centre and width with a
    /// shift or a saturation change, `vignette_start` with a vignette) do not count by themselves.
    pub fn is_neutral(&self) -> bool {
        self.tone.is_none()
            && self.exposure == 0.0
            && self.temperature == 0.0
            && self.tint == 0.0
            && self.slope == 1.0
            && self.shoulder == 0.0
            && self.white_point == 1.0
            && self.saturation == 1.0
            && self.green_hue_shift == 0.0
            && self.green_saturation == 1.0
            && self.bleach == 0.0
            && self.shadow_tint == [0.0; 3]
            && self.highlight_tint == [0.0; 3]
            && self.vignette == 0.0
            && self.grain == 0.0
    }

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
        if let Some(t) = &self.tone {
            checks.push(("tone.pre_exposure".into(), t.pre_exposure, -2.0, 2.0));
            checks.push(("tone.knee".into(), t.knee, 0.0, 0.95));
            checks.push(("tone.desat".into(), t.desat, 0.0, 1.0));
        }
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
        if look.preset(&look.active).is_none() {
            return Err(format!(
                "active preset \"{}\" is not one of the presets",
                look.active
            ));
        }
        if !(1..=240).contains(&look.grain_hz) {
            return Err(format!("grain_hz must be 1 to 240, not {}", look.grain_hz));
        }
        Ok(look)
    }

    /// The shipped presets. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> GradeLook {
        GradeLook::parse(EMBEDDED_GRADE_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/grade_look.ron: {e}"))
    }

    /// The preset the game starts with ([`GradeLook::active`]).
    pub fn active_look(&self) -> &GradeParams {
        self.preset(&self.active)
            .expect("checked when the file was parsed")
    }

    /// The name of the preset after `name` in file order, wrapping round; the first one for a
    /// name that is not there. What the F1 panel's cycle control asks.
    pub fn next_name(&self, name: &str) -> &str {
        let at = self.presets.iter().position(|p| p.name == name);
        let next = at.map_or(0, |i| (i + 1) % self.presets.len());
        &self.presets[next].name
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
        assert_eq!(
            names,
            [
                "neutral",
                "bleach",
                "overcast",
                "dusk",
                "clear_day",
                "low_dusk",
                "grey_day"
            ]
        );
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

    // Literals of the shipped file, so a changed number is a deliberate act (WP11.11b: the numbers of
    // the three looks after the re-tune for readability, `docs/rules/light_look.md`; the greens band is
    // softer than in WP11.11a so that the LUT stays within 2/255; the film numbers are those of WP11.11a).
    #[test]
    fn the_shipped_presets_are_pinned() {
        let look = GradeLook::embedded();
        // [exposure, temperature, tint, slope, toe, shoulder, white_point, saturation]
        let curve = |p: &GradeParams| {
            [
                p.exposure,
                p.temperature,
                p.tint,
                p.slope,
                p.toe,
                p.shoulder,
                p.white_point,
                p.saturation,
            ]
        };
        // [centre, width, hue shift, saturation] of the greens band
        let band = |p: &GradeParams| {
            [
                p.green_centre,
                p.green_width,
                p.green_hue_shift,
                p.green_saturation,
            ]
        };
        // [bleach, split_balance, vignette, vignette_start, grain]
        let film = |p: &GradeParams| {
            [
                p.bleach,
                p.split_balance,
                p.vignette,
                p.vignette_start,
                p.grain,
            ]
        };
        let b = look.preset("bleach").unwrap();
        assert_eq!(curve(b), [0.0, 0.12, 0.0, 1.1, 0.7, 0.3, 1.18, 0.9]);
        assert_eq!(band(b), [115.0, 100.0, -5.0, 0.75]);
        assert_eq!(film(b), [0.2, 0.0, 0.15, 0.5, 0.025]);
        assert_eq!((b.shadow_tint, b.highlight_tint), ([0.0; 3], [0.0; 3]));
        let o = look.preset("overcast").unwrap();
        assert_eq!(curve(o), [0.1, -0.15, 0.05, 1.1, 0.8, 0.4, 1.18, 0.9]);
        assert_eq!(band(o), [115.0, 100.0, -5.0, 0.75]);
        assert_eq!(film(o), [0.2, 0.0, 0.12, 0.5, 0.02]);
        assert_eq!((o.shadow_tint, o.highlight_tint), ([0.0; 3], [0.0; 3]));
        let d = look.preset("dusk").unwrap();
        assert_eq!(curve(d), [0.15, 0.2, 0.0, 1.15, 0.7, 0.3, 1.3, 0.9]);
        assert_eq!(band(d), [115.0, 100.0, -5.0, 0.75]);
        assert_eq!(film(d), [0.2, 0.0, 0.18, 0.45, 0.025]);
        assert_eq!(d.shadow_tint, [-0.02, 0.0, 0.03]);
        assert_eq!(d.highlight_tint, [0.03, 0.012, -0.025]);
        for old in ["neutral", "bleach", "overcast", "dusk"] {
            assert_eq!(look.preset(old).unwrap().tone, None, "{old}");
        }
        // The looks of WP11.18a, all with the same tone curve.
        let c = look.preset("clear_day").unwrap();
        assert_eq!(curve(c), [-0.3, -0.02, 0.0, 1.12, 1.0, 0.3, 1.23, 1.12]);
        assert_eq!(band(c), [95.0, 100.0, -6.0, 0.61]);
        assert_eq!(film(c), [0.0, 0.0, 0.14, 0.5, 0.02]);
        assert_eq!(c.shadow_tint, [-0.008, 0.0, 0.012]);
        assert_eq!(c.highlight_tint, [0.010, 0.005, -0.008]);
        let l = look.preset("low_dusk").unwrap();
        assert_eq!(curve(l), [0.0, 0.04, 0.0, 1.08, 0.9, 0.3, 1.15, 1.0]);
        assert_eq!(band(l), [115.0, 100.0, -6.0, 0.80]);
        assert_eq!(film(l), [0.08, 0.0, 0.20, 0.45, 0.025]);
        assert_eq!(l.shadow_tint, [-0.025, 0.0, 0.045]);
        assert_eq!(l.highlight_tint, [0.045, 0.018, -0.035]);
        let g = look.preset("grey_day").unwrap();
        assert_eq!(curve(g), [0.0, -0.14, 0.03, 1.08, 0.6, 0.3, 1.16, 0.98]);
        assert_eq!(band(g), [115.0, 100.0, -5.0, 0.85]);
        assert_eq!(film(g), [0.06, 0.0, 0.12, 0.5, 0.02]);
        assert_eq!((g.shadow_tint, g.highlight_tint), ([0.0; 3], [0.0; 3]));
        let tone = ToneParams {
            pre_exposure: 0.0,
            knee: 0.76,
            desat: 0.15,
        };
        for new in [c, l, g] {
            assert_eq!(new.tone, Some(tone));
        }
    }

    #[test]
    fn the_tone_block_is_range_checked_and_a_look_with_one_is_not_neutral() {
        let good = EMBEDDED_GRADE_LOOK;
        for (from, to, words) in [
            (
                "pre_exposure: 0.0",
                "pre_exposure: 2.5",
                "tone.pre_exposure must be -2 to 2",
            ),
            ("knee: 0.76", "knee: 1.0", "tone.knee must be 0 to 0.95"),
            ("desat: 0.15", "desat: 1.5", "tone.desat must be 0 to 1"),
        ] {
            let e = GradeLook::parse(&good.replacen(from, to, 1)).unwrap_err();
            assert!(e.contains("clear_day") && e.contains(words), "{e}");
        }
        let tone = GradeLook::embedded().preset("clear_day").unwrap().tone;
        let n = GradeParams::NEUTRAL;
        assert!(!GradeParams { tone, ..n }.is_neutral());
    }

    #[test]
    fn a_broken_look_is_refused_with_a_clear_message() {
        let good = EMBEDDED_GRADE_LOOK;
        let bad = good.replacen("saturation: 0.9,", "saturation: 3.0,", 1);
        let e = GradeLook::parse(&bad).unwrap_err();
        assert!(
            e.contains("preset \"bleach\"") && e.contains("saturation must be 0 to 2"),
            "{e}"
        );
        let e = GradeLook::parse(&good.replacen("bleach: 0.2,", "bleach: -0.1,", 1)).unwrap_err();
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
        let nan = good.replacen("bleach: 0.2,", "bleach: 0.0 / 0.0,", 1);
        assert!(GradeLook::parse(&nan).is_err());
    }

    #[test]
    fn the_const_neutral_is_the_neutral_preset_of_the_file() {
        assert_eq!(
            GradeParams::NEUTRAL,
            *GradeLook::embedded().preset("neutral").unwrap()
        );
        assert!(GradeParams::NEUTRAL.is_neutral());
    }

    #[test]
    fn only_the_neutral_preset_is_neutral_and_every_acting_number_breaks_it() {
        let look = GradeLook::embedded();
        for p in &look.presets {
            assert_eq!(p.look.is_neutral(), p.name == "neutral", "{}", p.name);
        }
        let n = GradeParams::NEUTRAL;
        let changed: Vec<(&str, GradeParams)> = vec![
            ("exposure", GradeParams { exposure: 0.1, ..n }),
            (
                "temperature",
                GradeParams {
                    temperature: 0.1,
                    ..n
                },
            ),
            ("tint", GradeParams { tint: 0.1, ..n }),
            ("slope", GradeParams { slope: 1.1, ..n }),
            ("shoulder", GradeParams { shoulder: 0.1, ..n }),
            (
                "white_point",
                GradeParams {
                    white_point: 1.1,
                    ..n
                },
            ),
            (
                "saturation",
                GradeParams {
                    saturation: 0.9,
                    ..n
                },
            ),
            (
                "green_hue_shift",
                GradeParams {
                    green_hue_shift: 1.0,
                    ..n
                },
            ),
            (
                "green_saturation",
                GradeParams {
                    green_saturation: 0.9,
                    ..n
                },
            ),
            ("bleach", GradeParams { bleach: 0.1, ..n }),
            (
                "shadow_tint",
                GradeParams {
                    shadow_tint: [0.0, 0.01, 0.0],
                    ..n
                },
            ),
            (
                "highlight_tint",
                GradeParams {
                    highlight_tint: [0.0, 0.0, 0.01],
                    ..n
                },
            ),
            ("vignette", GradeParams { vignette: 0.1, ..n }),
            ("grain", GradeParams { grain: 0.01, ..n }),
        ];
        for (name, p) in changed {
            assert!(!p.is_neutral(), "{name} must break neutral");
        }
        // These act only with another number.
        assert!(
            GradeParams {
                toe: 0.5,
                green_width: 20.0,
                vignette_start: 0.9,
                ..n
            }
            .is_neutral()
        );
    }

    #[test]
    fn the_shipped_game_starts_with_clear_day_and_a_24_hz_grain() {
        let look = GradeLook::embedded();
        assert_eq!(look.active, "clear_day");
        assert_eq!(look.grain_hz, 24);
        assert_eq!(look.active_look(), look.preset("clear_day").unwrap());
    }

    #[test]
    fn the_active_preset_must_exist_and_the_grain_rate_must_be_sane() {
        let good = EMBEDDED_GRADE_LOOK;
        let e = GradeLook::parse(&good.replacen("active: \"clear_day\"", "active: \"dawn\"", 1))
            .unwrap_err();
        assert!(e.contains("active") && e.contains("dawn"), "{e}");
        let e = GradeLook::parse(&good.replacen("grain_hz: 24", "grain_hz: 0", 1)).unwrap_err();
        assert!(e.contains("grain_hz"), "{e}");
        assert!(GradeLook::parse(&good.replacen("grain_hz: 24", "grain_hz: 241", 1)).is_err());
    }

    #[test]
    fn the_cycle_goes_through_the_presets_in_file_order_and_wraps() {
        let look = GradeLook::embedded();
        assert_eq!(look.next_name("neutral"), "bleach");
        assert_eq!(look.next_name("bleach"), "overcast");
        assert_eq!(look.next_name("overcast"), "dusk");
        assert_eq!(look.next_name("dusk"), "clear_day");
        assert_eq!(look.next_name("clear_day"), "low_dusk");
        assert_eq!(look.next_name("low_dusk"), "grey_day");
        assert_eq!(look.next_name("grey_day"), "neutral");
        assert_eq!(look.next_name("nonsense"), "neutral");
    }
}
