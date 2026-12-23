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

/// The farthest a load may sink, metres (the renderer's reach bound adds it).
pub const MAX_LOAD_SINK_M: f32 = 2.0;

/// The load in the bin of a vehicle whose model has a `load` node (the ore of a harvester). The model
/// is drawn with a full bin; the heap sinks and narrows as the load gets smaller and is not drawn at all when there
/// is none. The numbers belong to the bin of the model: `sf_model_gen` tests that the heap stays inside its walls.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadLook {
    /// How far the heap has sunk just before the bin is empty, metres in the model's frame: `0..=2`.
    pub sink_m: f32,
    /// The share of its length (x) and width (z) the heap has lost by then, because the bin's walls taper: `0..=0.5`.
    pub narrow: (f32, f32),
}

/// Where a load is drawn: metres sunk, and the scale along the length and the width. The default is the full bin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoadPose {
    pub sink_m: f32,
    pub scale: (f32, f32),
}

impl Default for LoadPose {
    fn default() -> Self {
        Self {
            sink_m: 0.0,
            scale: (1.0, 1.0),
        }
    }
}

impl LoadLook {
    /// The pose of a load that fills the share `fill` of the bin (clamped to `0..=1`); `None` for an empty bin.
    pub fn pose(&self, fill: f32) -> Option<LoadPose> {
        if fill.is_nan() || fill <= 0.0 {
            return None;
        }
        let gone = 1.0 - fill.min(1.0);
        Some(LoadPose {
            sink_m: self.sink_m * gone,
            scale: (1.0 - self.narrow.0 * gone, 1.0 - self.narrow.1 * gone),
        })
    }
}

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

/// The track gauge of one unit, when it is not the default share of the model's width.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GaugeOverride {
    /// Metres between the two track centre lines (what a pivot turn counter-rotates about): 0.5 to 6.
    pub gauge_m: f32,
}

/// The running gear of vehicles (WP11.11o, `docs/rules/vehicle_look.md`): wheels, sprockets, idlers,
/// rollers and track shoes turn by the distance the vehicle drives, the track band scrolls, and a
/// harvester's scoop roller turns while it mines. Needs a model with gear data
/// (`docs/rules/gear_data.md`); a model without it is drawn as it always was.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GearLook {
    /// Off = every phase is 0 and the picture is the one before the package.
    pub enabled: bool,
    /// The coarsest level of detail that animates: 0, 1 or 2. A model at a coarser level stands still.
    pub max_lod: u8,
    /// How fast the gear runs compared with the ground (1 = no slip), `0.5..=2`.
    pub slip: f32,
    /// The track gauge of a unit not in `by_unit`, as a share of the model's width: `0.3..=1`.
    pub default_gauge_share: f32,
    /// Metres of the aux channel (the scoop roller) per second while a harvester mines: `0..=10`.
    pub scoop_m_s: f32,
    /// By unit id: the track gauge in metres.
    pub by_unit: BTreeMap<String, GaugeOverride>,
}

impl GearLook {
    /// The track gauge of unit `id` whose model is `width_m` wide, metres.
    pub fn gauge_m(&self, id: &str, width_m: f32) -> f32 {
        self.by_unit
            .get(id)
            .map_or(width_m * self.default_gauge_share, |g| g.gauge_m)
    }
}

/// The file as written.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleLook {
    /// By weapon id: degrees above level the barrel is drawn at; a weapon not here is level.
    pub pitch_deg: BTreeMap<String, f32>,
    /// What the barrel does after a shot.
    pub recoil: RecoilTable,
    /// What the running gear does.
    pub gear: GearLook,
    /// How the load of a harvester sinks in its bin.
    pub load: LoadLook,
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
        let g = &look.gear;
        if g.max_lod > 2 {
            return Err(format!("gear.max_lod must be 0 to 2, not {}", g.max_lod));
        }
        range("gear.slip", g.slip, 0.5, 2.0)?;
        range("gear.default_gauge_share", g.default_gauge_share, 0.3, 1.0)?;
        range("gear.scoop_m_s", g.scoop_m_s, 0.0, 10.0)?;
        for (unit, o) in &g.by_unit {
            range(&format!("gear.by_unit.{unit}.gauge_m"), o.gauge_m, 0.5, 6.0)?;
        }
        range("load.sink_m", look.load.sink_m, 0.0, MAX_LOAD_SINK_M)?;
        range("load.narrow.0", look.load.narrow.0, 0.0, 0.5)?;
        range("load.narrow.1", look.load.narrow.1, 0.0, 0.5)?;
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
        for unit in self.gear.by_unit.keys() {
            if defs.unit(unit).is_none() {
                return Err(format!(
                    "gear.by_unit names the unknown unit \"{unit}\" (not in unit_defs.ron)"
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
        // The running gear (WP11.11o).
        let g = &look.gear;
        assert!(g.enabled);
        assert_eq!(g.max_lod, 1);
        assert_eq!(g.slip, 1.0);
        assert_eq!(g.default_gauge_share, 0.8);
        assert_eq!(g.scoop_m_s, 3.0);
        assert_eq!(g.by_unit.len(), 0);
        // The harvester's load.
        assert_eq!(
            look.load,
            LoadLook {
                sink_m: 1.55,
                narrow: (0.094, 0.263)
            }
        );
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
        assert!(err(bad("max_lod: 1", "max_lod: 3")).contains("gear.max_lod"));
        assert!(err(bad("slip: 1.0", "slip: 0.1")).contains("gear.slip"));
        assert!(
            err(bad("default_gauge_share: 0.8", "default_gauge_share: 1.5"))
                .contains("gauge_share")
        );
        assert!(err(bad("scoop_m_s: 3.0", "scoop_m_s: -1.0")).contains("scoop_m_s"));
        assert!(
            err(bad(
                "by_unit: {}",
                "by_unit: {\"heavy_tank\": (gauge_m: 9.0)}"
            ))
            .contains("heavy_tank.gauge_m")
        );
        assert!(
            bad(
                "by_unit: {}",
                "by_unit: {\"heavy_tank\": (gauge_m: 2.0, x: 1)}"
            )
            .is_err()
        );
        assert!(err(bad("sink_m: 1.55", "sink_m: 3.5")).contains("load.sink_m"));
        assert!(err(bad("narrow: (0.094", "narrow: (0.6")).contains("load.narrow.0"));
        assert!(err(bad("0.263)", "-0.1)")).contains("load.narrow.1"));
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

    /// The load sinks in step with what is gone from the bin: at rest when full (and when over-full), half way at
    /// half a load, not drawn at all when empty.
    #[test]
    fn the_load_sinks_with_what_is_gone_and_an_empty_bin_has_none() {
        let l = VehicleLook::embedded().load;
        assert_eq!(l.pose(1.0), Some(LoadPose::default()));
        assert_eq!(l.pose(1.7), Some(LoadPose::default()));
        let half = l.pose(0.5).unwrap();
        assert!((half.sink_m - 0.775).abs() < 1e-6);
        assert!((half.scale.0 - 0.953).abs() < 1e-6 && (half.scale.1 - 0.8685).abs() < 1e-6);
        assert!(l.pose(0.25).unwrap().sink_m > half.sink_m);
        for none in [0.0, -1.0, f32::NAN] {
            assert_eq!(l.pose(none), None, "{none}");
        }
    }

    /// The gauge of a unit: its own number, or the share of the model's width; a unit that is not in
    /// the file is refused against the definitions.
    #[test]
    fn the_gauge_is_the_unit_s_own_or_a_share_of_the_width() {
        let mut look = VehicleLook::embedded();
        assert_eq!(look.gear.gauge_m("heavy_tank", 4.0), 3.2);
        look.gear
            .by_unit
            .insert("heavy_tank".into(), GaugeOverride { gauge_m: 2.5 });
        assert_eq!(look.gear.gauge_m("heavy_tank", 4.0), 2.5);
        assert_eq!(look.gear.gauge_m("light_tank", 4.0), 3.2);
        look.check_against(&UnitDefs::embedded()).unwrap();
        look.gear
            .by_unit
            .insert("hovercraft".into(), GaugeOverride { gauge_m: 2.5 });
        assert!(
            look.check_against(&UnitDefs::embedded())
                .unwrap_err()
                .contains("hovercraft")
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
