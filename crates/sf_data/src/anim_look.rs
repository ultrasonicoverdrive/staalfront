//! How skinned unit models are animated (WP11.7e-2), in `assets/config/anim_look.ron`.
//! Presentation only; no checksum depends on it. The rules are in `docs/conventions.md` section 12.
//!
//! ```
//! use sf_data::anim_look::AnimLook;
//!
//! let look = AnimLook::embedded();
//! assert!(look.walk_rate(1.9) > 0.99 && look.walk_rate(1.9) < 1.01);
//! ```

use std::collections::BTreeMap;

use serde::Deserialize;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_ANIM_LOOK: &str = include_str!("../../../assets/config/anim_look.ron");

/// The dev look entry: which role the trial rig stands in for.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    /// The role id of `unit_defs.ron`.
    pub role: String,
    /// The model file, relative to `assets/`.
    pub model: String,
}

/// The animation look.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimLook {
    /// Metres per second at which the `walk` clip plays at rate 1.0, `0.1..=20.0`, for a model that has no
    /// entry in `stride_speeds`.
    pub stride_speed: f32,
    /// The same per model (WP11.7f-0): the model file, relative to `assets/` as in `models.ron`, and the
    /// speed its `walk` clip is planted at, `0.1..=20.0` each.
    pub stride_speeds: BTreeMap<String, f32>,
    /// The slowest playback rate of a walking unit, `0.05..=1.0`.
    pub walk_rate_min: f32,
    /// The fastest playback rate of a walking unit, `1.0..=8.0`.
    pub walk_rate_max: f32,
    /// Ticks a unit keeps walking after its last move, `0..=40`.
    pub walk_hold_ticks: u32,
    /// Seconds after a shot in which a standing unit keeps its aim (the last frame of its `fire` clip), `0.0..=10.0`.
    pub fire_hold_seconds: f32,
    /// Seconds a corpse holds its last frame, `0.0..=60.0`.
    pub die_hold_seconds: f32,
    pub trial: Trial,
    /// How much lighter or darker the cloth and pack of a man are than painted, `-0.3..=0.3` each; a unit has one of
    /// them for life ([`AnimLook::tone_of`]).
    pub tones: [f32; 3],
}

impl AnimLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<AnimLook, String> {
        let look: AnimLook = ron::from_str(text).map_err(|e| e.to_string())?;
        let range = |name: &str, v: f32, lo: f32, hi: f32| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be {lo} to {hi}, not {v}"))
            }
        };
        range("stride_speed", look.stride_speed, 0.1, 20.0)?;
        for (model, v) in &look.stride_speeds {
            range(&format!("stride_speeds[{model}]"), *v, 0.1, 20.0)?;
        }
        range("walk_rate_min", look.walk_rate_min, 0.05, 1.0)?;
        range("walk_rate_max", look.walk_rate_max, 1.0, 8.0)?;
        range("fire_hold_seconds", look.fire_hold_seconds, 0.0, 10.0)?;
        range("die_hold_seconds", look.die_hold_seconds, 0.0, 60.0)?;
        for v in look.tones {
            range("tones", v, -0.3, 0.3)?;
        }
        if look.walk_hold_ticks > 40 {
            return Err(format!(
                "walk_hold_ticks must be 0 to 40, not {}",
                look.walk_hold_ticks
            ));
        }
        if look.trial.role.is_empty() || look.trial.model.is_empty() {
            return Err("trial.role and trial.model must not be empty".into());
        }
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> AnimLook {
        AnimLook::parse(EMBEDDED_ANIM_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/anim_look.ron: {e}"))
    }

    /// The playback rate of the `walk` clip of a unit moving at `speed` metres per second: the speed
    /// over the stride speed, clamped to the configured range.
    pub fn walk_rate(&self, speed: f32) -> f32 {
        self.walk_rate_at(self.stride_speed, speed)
    }

    /// The stride speed of a model file: its entry in `stride_speeds`, else `stride_speed`.
    pub fn stride_speed_of(&self, model: &str) -> f32 {
        self.stride_speeds
            .get(model)
            .copied()
            .unwrap_or(self.stride_speed)
    }

    /// The tone of the unit in this slot: a fixed hash, so neighbours in a squad differ and nobody changes.
    pub fn tone_of(&self, slot: u32) -> f32 {
        // The golden section in 32 bits: the men of one squad fall evenly over the tones.
        let at = u64::from(slot.wrapping_mul(0x9e37_79b1)) * self.tones.len() as u64;
        self.tones[(at >> 32) as usize]
    }

    /// [`AnimLook::walk_rate`] for a model whose walk is planted at `stride` metres per second.
    pub fn walk_rate_at(&self, stride: f32, speed: f32) -> f32 {
        (speed / stride).clamp(self.walk_rate_min, self.walk_rate_max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_look_is_pinned() {
        let look = AnimLook::embedded();
        assert_eq!(look.stride_speed, 1.9);
        assert_eq!(look.walk_rate_min, 0.5);
        assert_eq!(look.walk_rate_max, 2.0);
        assert_eq!(look.walk_hold_ticks, 3);
        assert_eq!(look.fire_hold_seconds, 1.2);
        assert_eq!(look.die_hold_seconds, 4.0);
        assert_eq!(look.trial.role, "rifleman");
        assert_eq!(look.trial.model, "dev_anim_v1/meridian_rifleman_anim.glb");
        // Per model: the trial rig keeps 1.9, the rifleman is planted at the speed of its generated walk
        // (0.756 m of foot travel over 0.45 of 0.6 s, `rifleman_clips::walk_stride_speed`; the unit moves at 2.8 m/s).
        assert_eq!(look.stride_speed_of("dev_anim_v1/trial_rig.glb"), 1.9);
        assert_eq!(
            look.stride_speed_of("dev_anim_v1/meridian_rifleman_anim.glb"),
            2.8
        );
        assert_eq!(look.stride_speed_of("some/other.glb"), 1.9);
        // The painted riflemen of set v6 (WP11.13c).
        assert_eq!(look.stride_speed_of("set_v6/meridian_rifleman.glb"), 2.8);
        assert_eq!(look.stride_speed_of("set_v6/veyran_rifleman.glb"), 2.8);
        // WP11.13b-1: three more roles; the scout runs.
        for side in ["meridian", "veyran"] {
            for (role, speed) in [("rocket_trooper", 2.8), ("engineer", 2.8), ("scout", 5.2)] {
                let file = format!("set_v6/{side}_{role}.glb");
                assert_eq!(look.stride_speed_of(&file), speed, "{file}");
            }
        }
        // WP11.13b-2: the roles of one side.
        for (file, speed) in [
            ("meridian_sniper", 2.8),
            ("veyran_medic", 2.8),
            ("veyran_combat_engineer", 2.8),
            ("veyran_demolition_team", 2.8),
            ("veyran_heavy_gun_team", 2.4),
            ("neutral_civilian", 2.4),
            ("neutral_technician", 2.4),
        ] {
            let file = format!("set_v6/{file}.glb");
            assert_eq!(look.stride_speed_of(&file), speed, "{file}");
        }
        assert_eq!(look.stride_speeds.len(), 17);
        assert_eq!(look.tones, [-0.12, 0.0, 0.08]);
    }

    /// Men made one after another do not all have one tone, every tone is used about as often, and a man keeps his.
    #[test]
    fn the_tones_are_spread_over_the_men() {
        let look = AnimLook::embedded();
        let mut count = [0; 3];
        for slot in 0..300 {
            let tone = look.tone_of(slot);
            assert_eq!(tone, look.tone_of(slot));
            count[look.tones.iter().position(|t| *t == tone).unwrap()] += 1;
        }
        assert!(count.iter().all(|n| (80..=120).contains(n)), "{count:?}");
        for first in 0..300 {
            let of = |n: u32| look.tone_of(first + n);
            assert!((1..6).any(|n| of(n) != of(0)), "six alike from {first}");
        }
    }

    #[test]
    fn the_walk_rate_follows_the_speed_inside_its_range() {
        let look = AnimLook::embedded();
        assert_eq!(look.walk_rate(1.9), 1.0);
        assert_eq!(look.walk_rate(2.85), 1.5);
        // A stuck unit and a very fast one stay inside the range.
        assert_eq!(look.walk_rate(0.0), 0.5);
        assert_eq!(look.walk_rate(100.0), 2.0);
        // A model planted at 2.8 m/s walks at rate 1.0 at that speed and at 0.68 at 1.9 m/s.
        assert_eq!(look.walk_rate_at(2.8, 2.8), 1.0);
        assert!((look.walk_rate_at(2.8, 1.9) - 0.6786).abs() < 1e-3);
    }

    #[test]
    fn a_broken_look_is_refused() {
        let good = EMBEDDED_ANIM_LOOK;
        let bad = |from: &str, to: &str| AnimLook::parse(&good.replacen(from, to, 1));
        assert!(bad("stride_speed: 1.9", "stride_speed: 0.0").is_err());
        assert!(bad("walk_rate_min: 0.5", "walk_rate_min: 2.0").is_err());
        assert!(bad("walk_rate_max: 2.0", "walk_rate_max: 0.5").is_err());
        assert!(bad("walk_hold_ticks: 3", "walk_hold_ticks: 99").is_err());
        assert!(bad("fire_hold_seconds: 1.2", "fire_hold_seconds: 11.0").is_err());
        assert!(bad("die_hold_seconds: 4.0", "die_hold_seconds: -1.0").is_err());
        assert!(bad("rifleman_anim.glb\": 2.8", "rifleman_anim.glb\": 0.0").is_err());
        assert!(bad("role: \"rifleman\"", "role: \"\"").is_err());
        assert!(bad("trial:", "trails:").is_err());
        assert!(bad("tones: (-0.12", "tones: (-0.5").is_err());
    }
}
