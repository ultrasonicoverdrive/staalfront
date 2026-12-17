//! The dev look entry of the running gear (WP11.11o), in `assets/config/gear_trial.ron`. Presentation only;
//! no checksum depends on it. `sf_game --gear-trial` draws the roles it names with the test models of
//! `assets/testpack_gear/` (a tracked tank and a wheeled truck that carry gear data,
//! `sf_render::gear::probe`) instead of their set models, until the set's own models carry gear data.
//!
//! ```
//! use sf_data::gear_trial::GearTrial;
//!
//! let trial = GearTrial::embedded();
//! assert!(trial.models["heavy_tank"].ends_with("gear_tank.glb"));
//! ```

use serde::Deserialize;
use std::collections::BTreeMap;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_GEAR_TRIAL: &str = include_str!("../../../assets/config/gear_trial.ron");

/// Which role is drawn with which test model.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GearTrial {
    /// Role id of `unit_defs.ron` -> model file, relative to `assets/`, in a pack of `models.ron`.
    pub models: BTreeMap<String, String>,
}

impl GearTrial {
    /// Reads and checks the file. The error says what is wrong.
    pub fn parse(text: &str) -> Result<GearTrial, String> {
        let trial: GearTrial = ron::from_str(text).map_err(|e| e.to_string())?;
        if trial.models.is_empty() {
            return Err("models must name at least one role".into());
        }
        for (role, model) in &trial.models {
            if role.is_empty() {
                return Err("a role must not be empty".into());
            }
            if !model.ends_with(".glb")
                || model.contains("..")
                || model.starts_with('/')
                || model.contains(['\\', ':'])
            {
                return Err(format!(
                    "the model of {role} must be a .glb path inside assets/, not {model:?}"
                ));
            }
        }
        Ok(trial)
    }

    /// The shipped entry. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> GearTrial {
        GearTrial::parse(EMBEDDED_GEAR_TRIAL)
            .unwrap_or_else(|e| panic!("assets/config/gear_trial.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_entry_is_pinned() {
        let t = GearTrial::embedded();
        let tank = "testpack_gear/gear_tank.glb";
        let truck = "testpack_gear/gear_truck.glb";
        let want = [
            ("harvester", tank),
            ("heavy_tank", tank),
            ("light_tank", tank),
            ("light_transport", truck),
            ("repair_truck", truck),
            ("siege_artillery", tank),
            ("supply_truck", truck),
            ("transport_truck", truck),
        ];
        assert_eq!(t.models.len(), want.len());
        for (role, model) in want {
            assert_eq!(t.models[role], model, "{role}");
        }
    }

    #[test]
    fn a_broken_entry_is_refused() {
        let good = EMBEDDED_GEAR_TRIAL;
        let bad = |from: &str, to: &str| GearTrial::parse(&good.replacen(from, to, 1));
        assert!(bad("gear_tank.glb", "gear_tank.png").is_err());
        assert!(bad("testpack_gear/gear_tank.glb", "../x/gear_tank.glb").is_err());
        assert!(bad("testpack_gear/gear_tank.glb", "C:/gear_tank.glb").is_err());
        assert!(bad("\"harvester\"", "\"\"").is_err());
        assert!(GearTrial::parse("(models: {})").is_err());
        assert!(GearTrial::parse("(models: {\"a\": \"b.glb\"}, x: 1)").is_err());
    }
}
