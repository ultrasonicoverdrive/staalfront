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

/// `defs` with the roles of `assets/config/gear_trial.ron` drawn with the test models that carry gear data
/// (WP11.11o, `--gear-trial`), for every faction. A role the file names that does not exist is left out,
/// with a note on stderr.
pub fn with_gear_trial(defs: &UnitDefs) -> UnitDefs {
    let trial = sf_data::gear_trial::GearTrial::embedded();
    let mut out = defs.clone();
    for (role, model) in &trial.models {
        if !out.replace_model(role, Model::Glb(model.clone())) {
            eprintln!("sf_game: --gear-trial: no role {role}; it is left out");
        }
    }
    out
}
