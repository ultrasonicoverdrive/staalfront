//! The dev look entry of WP11.8-0 (`--vehicle-trial`): with it the heavy tank is drawn with the textured
//! Blender-made model of `assets/source/vehicles/`, without it no role of the shipped look is textured,
//! and the definitions the simulation is built from are the same either way. CPU only.

use std::path::PathBuf;

use sf_data::units::{Faction, UnitDefs};
use sf_data::vehicle_trial::VehicleTrial;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_game::vehicle_trial::with_trial;
use sf_render::glb::LoadedModel;
use sf_render::{IconAtlas, Style};

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn roster(defs: &UnitDefs) -> Roster {
    let atlas = IconAtlas::load(&assets().join("icons"));
    let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
    let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
    let roster = Roster::build(defs, &base, &atlas, &assets(), &models_ron, true).expect("builds");
    assert!(roster.warnings.is_empty(), "{:?}", roster.warnings);
    roster
}

fn textured(m: &LoadedModel) -> bool {
    m.levels
        .iter()
        .flat_map(|l| &l.parts)
        .any(|p| p.mesh.texture.is_some())
}

#[test]
fn without_the_flag_no_role_model_is_textured() {
    let r = roster(&UnitDefs::embedded());
    let pack = r.pack().expect("the roles use glTF models");
    assert!(pack.models.iter().all(|m| !textured(m)));
}

#[test]
fn with_the_flag_the_heavy_tank_of_both_factions_is_the_one_textured_model_and_no_other_role_changes()
 {
    let defs = UnitDefs::embedded();
    let plain = roster(&defs);
    let trial = roster(&with_trial(&defs));
    let (plain, trial) = (plain.pack().unwrap(), trial.pack().unwrap());
    let textured_models: Vec<&LoadedModel> = trial.models.iter().filter(|m| textured(m)).collect();
    assert_eq!(textured_models.len(), 1);
    assert_eq!(textured_models[0].name, "meridian_heavy_tank");
    assert_eq!(textured_models[0].levels.len(), 3);
    // The role's three models (Meridian's and Veyran's set model and the generic one of `model`) became
    // the one trial model; every other model loads as before.
    let mut left: Vec<&str> = plain.models.iter().map(|m| m.name.as_str()).collect();
    for m in trial.models.iter().filter(|m| !textured(m)) {
        let at = left
            .iter()
            .position(|n| *n == m.name)
            .unwrap_or_else(|| panic!("{} is new", m.name));
        left.swap_remove(at);
    }
    assert_eq!(left.len(), 3, "{left:?}");
    assert!(
        left.contains(&"meridian_heavy_tank") && left.contains(&"veyran_heavy_tank"),
        "{left:?}"
    );
}

#[test]
fn the_flag_names_the_role_and_file_of_the_shipped_entry() {
    let defs = UnitDefs::embedded();
    let entry = VehicleTrial::embedded();
    let trial = with_trial(&defs);
    let unit = trial.unit(&entry.role).expect("the role exists");
    assert_eq!(
        format!("{:?}", unit.model),
        format!("Glb({:?})", entry.model)
    );
    assert!(unit.models.is_empty());
    // The original is untouched by making the copy, and no shipped role names the file.
    for def in defs.units() {
        assert!(
            !format!("{:?}", def.model).contains("source/vehicles"),
            "{}",
            def.id
        );
        for faction in [Faction::Meridian, Faction::Veyran] {
            assert!(
                !format!("{:?}", def.models.get(&faction)).contains("source/vehicles"),
                "{} {faction:?}",
                def.id
            );
        }
    }
}

#[test]
fn the_flag_changes_only_the_look_not_what_the_simulation_is_built_from() {
    let defs = UnitDefs::embedded();
    let trial = with_trial(&defs);
    assert_eq!(
        format!("{:?}", defs.sim_units()),
        format!("{:?}", trial.sim_units())
    );
    assert_eq!(
        format!("{:?}", defs.sim_weapons()),
        format!("{:?}", trial.sim_weapons())
    );
    let ids = |d: &UnitDefs| -> Vec<(String, u16)> {
        d.units().iter().map(|u| (u.id.clone(), u.kind)).collect()
    };
    assert_eq!(ids(&defs), ids(&trial));
}
