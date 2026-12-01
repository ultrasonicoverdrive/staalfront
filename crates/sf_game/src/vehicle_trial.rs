//! The dev look entry of the vehicle pipeline spike (WP11.8-0, `docs/pipeline/vehicles.md`):
//! `sf_game --vehicle-trial` draws one vehicle role with the Blender-made model of
//! `assets/source/vehicles/` instead of its set model. Presentation only, like `--anim-trial`
//! ([`crate::anim_book::with_trial`]): the picture's copy of the definitions changes, the world is
//! built from the original, and no checksum depends on it.

use sf_data::units::{Model, UnitDefs};
use sf_data::vehicle_trial::VehicleTrial;

/// `defs` with the role of `assets/config/vehicle_trial.ron` drawn with the trial model for every
/// faction. A role the file names that does not exist leaves the definitions as they are.
pub fn with_trial(defs: &UnitDefs) -> UnitDefs {
    let trial = VehicleTrial::embedded();
    let mut out = defs.clone();
    if !out.replace_model(&trial.role, Model::Glb(trial.model.clone())) {
        eprintln!(
            "sf_game: --vehicle-trial: no role {}; nothing changes",
            trial.role
        );
    }
    out
}
