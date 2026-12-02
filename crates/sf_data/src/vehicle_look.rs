//! How a vehicle's gun looks and moves (WP11.8b), in `assets/config/vehicle_look.ron`: a fixed barrel pitch
//! per weapon and the recoil of the barrel after a shot. Presentation only; no checksum depends on it.
//! The rules are in `docs/rules/vehicle_look.md`.
//!
//! ```
//! use sf_data::vehicle_look::VehicleLook;
//!
//! let look = VehicleLook::embedded();
//! assert!(look.pitch_deg("howitzer") > 0.0);
//! assert_eq!(look.pitch_deg("cannon"), 0.0);
//! let r = look.recoil("cannon").unwrap();
//! assert_eq!(look.recoil_offset(r, 0.0), 0.0);
//! ```

use crate::units::UnitDefs;
use serde::Deserialize;
use std::collections::BTreeMap;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_VEHICLE_LOOK: &str = include_str!("../../../assets/config/vehicle_look.ron");

/// How the barrel moves between the rest and the farthest point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum RecoilCurve {
    /// A straight line back and a straight line forward.
    Linear,
    /// Eases out going back, and eases in and out coming forward.
    Smooth,
}

/// The longest recoil distance the loader accepts, metres (the renderer's reach bound adds it).
pub const MAX_RECOIL_M: f32 = 2.0;

/// The recoil of one weapon.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recoil {
    /// How far the barrel slides back, metres in the model's frame: above 0, at most 2.
    pub distance_m: f32,
    /// Seconds from the shot to the farthest point: `0.01..=1.0`.
    pub back_s: f32,
    /// Seconds from the farthest point to the rest: `0.05..=3.0`.
    pub return_s: f32,
}

impl Recoil {
    /// Seconds the whole movement lasts.
    pub fn duration_s(&self) -> f32 {
        self.back_s + self.return_s
    }
}

/// The recoil table: the curve and the weapons that recoil.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoilTable {
    /// The shape of the movement.
    pub curve: RecoilCurve,
    /// By weapon id; a weapon not here does not recoil.
    pub weapons: BTreeMap<String, Recoil>,
}

/// The file as written.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleLook {
    /// By weapon id: degrees above level the barrel is drawn at; a weapon not here is level.
    pub pitch_deg: BTreeMap<String, f32>,
    /// What the barrel does after a shot.
    pub recoil: RecoilTable,
}

impl VehicleLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<VehicleLook, String> {
        let look: VehicleLook = ron::from_str(text).map_err(|e| e.to_string())?;
        let range = |name: &str, v: f32, lo: f32, hi: f32| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be {lo} to {hi}, not {v}"))
            }
        };
        for (weapon, deg) in &look.pitch_deg {
            range(&format!("pitch_deg.{weapon}"), *deg, -10.0, 60.0)?;
        }
        for (weapon, r) in &look.recoil.weapons {
            let at = |field: &str| format!("recoil.weapons.{weapon}.{field}");
            range(&at("distance_m"), r.distance_m, 0.0, MAX_RECOIL_M)?;
            if r.distance_m == 0.0 {
                return Err(format!(
                    "{} is 0: leave the weapon out to have no recoil",
                    at("distance_m")
                ));
            }
            range(&at("back_s"), r.back_s, 0.01, 1.0)?;
            range(&at("return_s"), r.return_s, 0.05, 3.0)?;
        }
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> VehicleLook {
        VehicleLook::parse(EMBEDDED_VEHICLE_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/vehicle_look.ron: {e}"))
    }

    /// Every weapon named here must exist in `defs`.
    pub fn check_against(&self, defs: &UnitDefs) -> Result<(), String> {
        let names = self
            .pitch_deg
            .keys()
            .map(|w| ("pitch_deg", w))
            .chain(self.recoil.weapons.keys().map(|w| ("recoil.weapons", w)));
        for (table, weapon) in names {
            if defs.weapon(weapon).is_none() {
                return Err(format!(
                    "{table} names the unknown weapon \"{weapon}\" (not in weapon_defs.ron)"
                ));
            }
        }
        Ok(())
    }

    /// The barrel pitch of a weapon in degrees (0 for a weapon not listed).
    pub fn pitch_deg(&self, weapon: &str) -> f32 {
        self.pitch_deg.get(weapon).copied().unwrap_or(0.0)
    }

    /// The barrel pitch of a weapon in radians.
    pub fn pitch_rad(&self, weapon: &str) -> f32 {
        self.pitch_deg(weapon).to_radians()
    }

    /// The recoil of a weapon, `None` if it does not recoil.
    pub fn recoil(&self, weapon: &str) -> Option<Recoil> {
        self.recoil.weapons.get(weapon).copied()
    }

    /// How far the barrel is back `t` seconds after the shot, metres: 0 at the shot, `distance_m` after
    /// `back_s`, 0 again after `back_s + return_s` and for ever after (and before the shot).
    pub fn recoil_offset(&self, r: Recoil, t: f32) -> f32 {
        if !t.is_finite() || t <= 0.0 || t >= r.duration_s() {
            return 0.0;
        }
        if t <= r.back_s {
            let u = t / r.back_s;
            let eased = match self.recoil.curve {
                RecoilCurve::Linear => u,
                RecoilCurve::Smooth => 1.0 - (1.0 - u) * (1.0 - u),
            };
            return r.distance_m * eased;
        }
        let u = (t - r.back_s) / r.return_s;
        let eased = match self.recoil.curve {
            RecoilCurve::Linear => u,
            RecoilCurve::Smooth => u * u * (3.0 - 2.0 * u),
        };
        r.distance_m * (1.0 - eased)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_look_is_pinned() {
        let look = VehicleLook::embedded();
        assert_eq!(look.pitch_deg.len(), 1);
        assert_eq!(look.pitch_deg["howitzer"], 28.0);
        assert_eq!(look.recoil.curve, RecoilCurve::Smooth);
        let r = |distance_m, back_s, return_s| Recoil {
            distance_m,
            back_s,
            return_s,
        };
        let w = &look.recoil.weapons;
        assert_eq!(w.len(), 5);
        assert_eq!(w["cannon"], r(0.25, 0.05, 0.45));
        assert_eq!(w["twin_cannon"], r(0.22, 0.05, 0.20));
        assert_eq!(w["anti_tank_gun"], r(0.30, 0.05, 0.50));
        assert_eq!(w["naval_cannon"], r(0.30, 0.06, 0.55));
        assert_eq!(w["howitzer"], r(0.50, 0.07, 0.90));
        // Weapons not listed: level, no recoil.
        assert_eq!(look.pitch_deg("cannon"), 0.0);
        assert!(look.recoil("rifle").is_none());
        // The names are weapons of the shipped definitions.
        look.check_against(&UnitDefs::embedded()).unwrap();
    }

    #[test]
    fn a_broken_look_is_refused() {
        let good = EMBEDDED_VEHICLE_LOOK;
        let bad = |from: &str, to: &str| VehicleLook::parse(&good.replacen(from, to, 1));
        let err = |r: Result<VehicleLook, String>| r.unwrap_err();
        assert!(
            err(bad("\"howitzer\": 28.0", "\"howitzer\": 80.0")).contains("pitch_deg.howitzer")
        );
        assert!(err(bad("distance_m: 0.25", "distance_m: 5.0")).contains("cannon.distance_m"));
        assert!(err(bad("distance_m: 0.25", "distance_m: 0.0")).contains("leave the weapon out"));
        assert!(err(bad("distance_m: 0.25", "distance_m: -0.1")).contains("cannon.distance_m"));
        assert!(err(bad("back_s: 0.05", "back_s: 0.0")).contains("back_s"));
        assert!(err(bad("return_s: 0.45", "return_s: 9.0")).contains("cannon.return_s"));
        assert!(bad("curve: Smooth", "curve: Wavy").is_err());
        assert!(bad("pitch_deg:", "pitch:").is_err());
        assert!(bad("distance_m: 0.25", "distance_m: 0.25, extra: 1").is_err());
        // A weapon that does not exist is refused against the definitions.
        let look = bad("\"howitzer\": 28.0", "\"slingshot\": 28.0").unwrap();
        assert!(
            look.check_against(&UnitDefs::embedded())
                .unwrap_err()
                .contains("slingshot")
        );
    }

    /// The curve as a function of time: zero at the shot, the distance at `back_s`, zero at the end and
    /// outside; between, out and back without a dip. Both curves.
    #[test]
    fn the_recoil_curve_is_zero_at_both_ends_and_peaks_at_back_s() {
        let r = Recoil {
            distance_m: 0.5,
            back_s: 0.1,
            return_s: 0.4,
        };
        for curve in [RecoilCurve::Linear, RecoilCurve::Smooth] {
            let mut look = VehicleLook::embedded();
            look.recoil.curve = curve;
            let at = |t| look.recoil_offset(r, t);
            assert_eq!(at(-1.0), 0.0);
            assert_eq!(at(0.0), 0.0);
            assert!((at(0.1) - 0.5).abs() < 1e-6, "{curve:?} peak {}", at(0.1));
            assert_eq!(at(0.5), 0.0);
            assert_eq!(at(7.0), 0.0);
            assert_eq!(at(f32::NAN), 0.0);
            let mut last = 0.0;
            for i in 1..=10 {
                let v = at(0.01 * i as f32);
                assert!(
                    v > last - 1e-6,
                    "{curve:?} going back at {i}: {v} after {last}"
                );
                last = v;
            }
            for i in 10..50 {
                let v = at(0.01 * i as f32);
                assert!(
                    v <= last + 1e-6,
                    "{curve:?} returning at {i}: {v} after {last}"
                );
                assert!((0.0..=0.5 + 1e-6).contains(&v));
                last = v;
            }
        }
        // The two curves differ in the middle: Linear is exactly half at half the way.
        let mut look = VehicleLook::embedded();
        look.recoil.curve = RecoilCurve::Linear;
        assert!((look.recoil_offset(r, 0.05) - 0.25).abs() < 1e-6);
        assert!((look.recoil_offset(r, 0.3) - 0.25).abs() < 1e-6);
        look.recoil.curve = RecoilCurve::Smooth;
        assert!(
            (look.recoil_offset(r, 0.05) - 0.375).abs() < 1e-6,
            "ease out: 1 - 0.5^2 of 0.5"
        );
        assert!(
            (look.recoil_offset(r, 0.3) - 0.25).abs() < 1e-6,
            "smoothstep(0.5) = 0.5"
        );
    }
}
