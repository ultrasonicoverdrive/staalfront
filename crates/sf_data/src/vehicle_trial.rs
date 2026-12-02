//! The dev look entry of the vehicle pipeline spike (WP11.8-0), in `assets/config/vehicle_trial.ron`.
//! Presentation only; no checksum depends on it. `sf_game --vehicle-trial` draws the role with the model.
//!
//! ```
//! use sf_data::vehicle_trial::VehicleTrial;
//!
//! let trial = VehicleTrial::embedded();
//! assert_eq!(trial.role, "heavy_tank");
//! ```

use serde::Deserialize;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_VEHICLE_TRIAL: &str = include_str!("../../../assets/config/vehicle_trial.ron");

/// Which role the trial model stands in for.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleTrial {
    /// The role id of `unit_defs.ron`.
    pub role: String,
    /// The model file, relative to `assets/`, in a pack of `models.ron`.
    pub model: String,
}

impl VehicleTrial {
    /// Reads and checks the file. The error says what is wrong.
    pub fn parse(text: &str) -> Result<VehicleTrial, String> {
        let trial: VehicleTrial = ron::from_str(text).map_err(|e| e.to_string())?;
        if trial.role.is_empty() {
            return Err("role must not be empty".into());
        }
        if !trial.model.ends_with(".glb")
            || trial.model.contains("..")
            || trial.model.starts_with('/')
            // A Windows path (`C:\x.glb`, `C:/x.glb`) is absolute too.
            || trial.model.contains(['\\', ':'])
        {
            return Err(format!(
                "model must be a .glb path inside assets/, not {:?}",
                trial.model
            ));
        }
        Ok(trial)
    }

    /// The shipped entry. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> VehicleTrial {
        VehicleTrial::parse(EMBEDDED_VEHICLE_TRIAL)
            .unwrap_or_else(|e| panic!("assets/config/vehicle_trial.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_entry_is_pinned() {
        let t = VehicleTrial::embedded();
        assert_eq!(t.role, "heavy_tank");
        assert_eq!(t.model, "source/vehicles/meridian_heavy_tank.glb");
    }

    #[test]
    fn a_broken_entry_is_refused() {
        let good = EMBEDDED_VEHICLE_TRIAL;
        let bad = |from: &str, to: &str| VehicleTrial::parse(&good.replacen(from, to, 1));
        assert!(bad("role: \"heavy_tank\"", "role: \"\"").is_err());
        assert!(bad("meridian_heavy_tank.glb", "meridian_heavy_tank.png").is_err());
        assert!(bad("source/vehicles", "../vehicles").is_err());
        assert!(bad("role:", "roll:").is_err());
        // Absolute paths, Unix and Windows.
        let model = |path: &str| bad("source/vehicles/meridian_heavy_tank.glb", path);
        assert!(model("/x.glb").is_err());
        assert!(model("C:\\\\x.glb").is_err());
        assert!(model("C:/x.glb").is_err());
        assert!(model("vehicles/x.glb").is_ok());
    }
}
