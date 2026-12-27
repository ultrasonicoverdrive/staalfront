//! The dev look entry of WP11.8-0 (`--vehicle-trial`): with it the heavy tank is drawn with the textured
//! Blender-made model of `assets/source/vehicles/`, without it the textured models of the shipped look
//! are the 16 painted vehicles of art set v6 (WP11.12b), the two painted riflemen (WP11.13a), the painted structures
//! and the painted props of `prop_looks.ron`
//! (WP11.12o), and the definitions the simulation is built from are the same either way. CPU only.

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
fn without_the_flag_the_textured_models_are_the_painted_units_structures_and_props_of_set_v6() {
    let r = roster(&UnitDefs::embedded());
    let pack = r.pack().expect("the roles use glTF models");
    let mut names: Vec<&str> = pack
        .models
        .iter()
        .filter(|m| textured(m))
        .map(|m| m.name.as_str())
        .collect();
    names.sort_unstable();
    // The props (WP11.12o) are told apart by their prefix, as in the lib test
    // `runner::anim_tests::the_default_game_draws_exactly_the_painted_models_textured`; their names are
    // checked against the model files of `prop_looks.ron` instead of a third copy of the list.
    // The construction center's states (WP11.12l-2) are structures, not vehicles: split off as in anim_tests.
    let (centre, names): (Vec<&str>, Vec<&str>) = names.iter().partition(|n| {
        [
            "meridian_construction_center",
            "meridian_vehicle_factory",
            "meridian_barracks",
            "meridian_refinery",
            "meridian_power_plant",
            "meridian_radar",
            "meridian_ore_silo",
            "meridian_advanced_defences",
            "meridian_defence_tower",
            "meridian_decoy_emplacement",
        ]
        .iter()
        .any(|p| n.starts_with(p))
    });
    // The vehicle factory and the barracks (WP11.12l-3) are built on the field, so the pack also holds their
    // foundation and scaffolding; the construction center is deployed and has no build stages.
    assert_eq!(
        centre,
        [
            "meridian_advanced_defences",
            "meridian_advanced_defences_damaged",
            "meridian_advanced_defences_foundation",
            "meridian_advanced_defences_heavily_damaged",
            "meridian_advanced_defences_ruin",
            "meridian_advanced_defences_scaffolding",
            "meridian_barracks",
            "meridian_barracks_damaged",
            "meridian_barracks_foundation",
            "meridian_barracks_heavily_damaged",
            "meridian_barracks_ruin",
            "meridian_barracks_scaffolding",
            "meridian_construction_center",
            "meridian_construction_center_damaged",
            "meridian_construction_center_heavily_damaged",
            "meridian_construction_center_ruin",
            "meridian_decoy_emplacement",
            "meridian_decoy_emplacement_damaged",
            "meridian_decoy_emplacement_foundation",
            "meridian_decoy_emplacement_heavily_damaged",
            "meridian_decoy_emplacement_ruin",
            "meridian_decoy_emplacement_scaffolding",
            "meridian_defence_tower",
            "meridian_defence_tower_damaged",
            "meridian_defence_tower_foundation",
            "meridian_defence_tower_heavily_damaged",
            "meridian_defence_tower_ruin",
            "meridian_defence_tower_scaffolding",
            "meridian_ore_silo",
            "meridian_ore_silo_damaged",
            "meridian_ore_silo_foundation",
            "meridian_ore_silo_heavily_damaged",
            "meridian_ore_silo_ruin",
            "meridian_ore_silo_scaffolding",
            "meridian_power_plant",
            "meridian_power_plant_damaged",
            "meridian_power_plant_foundation",
            "meridian_power_plant_heavily_damaged",
            "meridian_power_plant_ruin",
            "meridian_power_plant_scaffolding",
            "meridian_radar",
            "meridian_radar_damaged",
            "meridian_radar_foundation",
            "meridian_radar_heavily_damaged",
            "meridian_radar_ruin",
            "meridian_radar_scaffolding",
            "meridian_refinery",
            "meridian_refinery_damaged",
            "meridian_refinery_foundation",
            "meridian_refinery_heavily_damaged",
            "meridian_refinery_ruin",
            "meridian_refinery_scaffolding",
            "meridian_vehicle_factory",
            "meridian_vehicle_factory_damaged",
            "meridian_vehicle_factory_foundation",
            "meridian_vehicle_factory_heavily_damaged",
            "meridian_vehicle_factory_ruin",
            "meridian_vehicle_factory_scaffolding",
        ]
    );
    let (props, units): (Vec<&str>, Vec<&str>) =
        names.iter().partition(|n| n.starts_with("neutral_prop_"));
    let stems: Vec<String> = sf_game::prop_looks::PropLooks::shipped()
        .looks
        .iter()
        .flat_map(|l| {
            std::iter::once(&l.standing)
                .chain(l.fallen.as_ref())
                .chain(l.burnt.as_ref())
        })
        .filter_map(|look| look.model.as_deref())
        .map(|m| {
            let file = m.rsplit('/').next().unwrap();
            file.trim_end_matches(".glb").to_string()
        })
        .collect();
    for p in &props {
        let stem = p
            .strip_suffix("_heavily_damaged")
            .or_else(|| p.strip_suffix("_damaged"))
            .unwrap_or(p);
        assert!(
            stems.iter().any(|s| s == stem),
            "{p} is no model of prop_looks.ron"
        );
    }
    assert_eq!(props.len(), 43, "{props:?}");
    // The 16 vehicles and vessels (WP11.12b) and the rifleman of both factions (WP11.13a), and
    // their rocket trooper, engineer and scout (WP11.13b-1), and the roles of one side (WP11.13b-2).
    // The burnt-out heavy tank of both factions (WP11.12n-3) and the light one (WP11.12n-5).
    // The rubble of destroyed buildings up to 2 x 3 (WP11.14l-1) and the large heaps (WP11.14l-2).
    assert_eq!(
        units,
        [
            "meridian_amphibious_transport",
            "meridian_engineer",
            "meridian_harvester",
            "meridian_heavy_tank",
            "meridian_light_tank",
            "meridian_light_transport",
            "meridian_repair_truck",
            "meridian_rifleman",
            "meridian_rocket_trooper",
            "meridian_scout",
            "meridian_shipyard",
            "meridian_shipyard_damaged",
            "meridian_shipyard_foundation",
            "meridian_shipyard_heavily_damaged",
            "meridian_shipyard_ruin",
            "meridian_shipyard_scaffolding",
            "meridian_siege_artillery",
            "meridian_sniper",
            "meridian_wreck_amphibious_transport",
            "meridian_wreck_harvester",
            "meridian_wreck_heavy_tank",
            "meridian_wreck_light_tank",
            "meridian_wreck_light_transport",
            "meridian_wreck_repair_truck",
            "meridian_wreck_siege_artillery",
            "neutral_civilian",
            "neutral_ferry",
            "neutral_rubble_1x1",
            "neutral_rubble_2x2",
            // Twice: it is also the nearest for a second footprint, a look of its own.
            "neutral_rubble_2x3",
            "neutral_rubble_2x3",
            "neutral_rubble_3x4",
            "neutral_rubble_4x4",
            "neutral_rubble_4x5",
            "neutral_supply_truck",
            "neutral_technician",
            "neutral_wreck_supply_truck",
            "veyran_advanced_defences",
            "veyran_advanced_defences_damaged",
            "veyran_advanced_defences_foundation",
            "veyran_advanced_defences_heavily_damaged",
            "veyran_advanced_defences_ruin",
            "veyran_advanced_defences_scaffolding",
            "veyran_barracks",
            "veyran_barracks_damaged",
            "veyran_barracks_foundation",
            "veyran_barracks_heavily_damaged",
            "veyran_barracks_ruin",
            "veyran_barracks_scaffolding",
            "veyran_combat_engineer",
            "veyran_construction_center",
            "veyran_construction_center_damaged",
            "veyran_construction_center_heavily_damaged",
            "veyran_construction_center_ruin",
            "veyran_defence_tower",
            "veyran_defence_tower_damaged",
            "veyran_defence_tower_foundation",
            "veyran_defence_tower_heavily_damaged",
            "veyran_defence_tower_ruin",
            "veyran_defence_tower_scaffolding",
            "veyran_demolition_team",
            "veyran_engineer",
            "veyran_fortified_bunker",
            "veyran_fortified_bunker_damaged",
            "veyran_fortified_bunker_foundation",
            "veyran_fortified_bunker_heavily_damaged",
            "veyran_fortified_bunker_ruin",
            "veyran_fortified_bunker_scaffolding",
            "veyran_gunboat",
            "veyran_harvester",
            "veyran_heavy_gun_team",
            "veyran_heavy_tank",
            "veyran_light_tank",
            "veyran_medic",
            "veyran_ore_silo",
            "veyran_ore_silo_damaged",
            "veyran_ore_silo_foundation",
            "veyran_ore_silo_heavily_damaged",
            "veyran_ore_silo_ruin",
            "veyran_ore_silo_scaffolding",
            "veyran_power_plant",
            "veyran_power_plant_damaged",
            "veyran_power_plant_foundation",
            "veyran_power_plant_heavily_damaged",
            "veyran_power_plant_ruin",
            "veyran_power_plant_scaffolding",
            "veyran_radar",
            "veyran_radar_damaged",
            "veyran_radar_foundation",
            "veyran_radar_heavily_damaged",
            "veyran_radar_ruin",
            "veyran_radar_scaffolding",
            "veyran_refinery",
            "veyran_refinery_damaged",
            "veyran_refinery_foundation",
            "veyran_refinery_heavily_damaged",
            "veyran_refinery_ruin",
            "veyran_refinery_scaffolding",
            "veyran_repair_truck",
            "veyran_rifleman",
            "veyran_rocket_trooper",
            "veyran_scout",
            "veyran_shipyard",
            "veyran_shipyard_damaged",
            "veyran_shipyard_foundation",
            "veyran_shipyard_heavily_damaged",
            "veyran_shipyard_ruin",
            "veyran_shipyard_scaffolding",
            "veyran_siege_artillery",
            "veyran_transport_truck",
            "veyran_vehicle_factory",
            "veyran_vehicle_factory_damaged",
            "veyran_vehicle_factory_foundation",
            "veyran_vehicle_factory_heavily_damaged",
            "veyran_vehicle_factory_ruin",
            "veyran_vehicle_factory_scaffolding",
            "veyran_wreck_harvester",
            "veyran_wreck_heavy_tank",
            "veyran_wreck_light_tank",
            "veyran_wreck_repair_truck",
            "veyran_wreck_siege_artillery",
            "veyran_wreck_transport_truck",
        ]
    );
}

#[test]
fn with_the_flag_the_heavy_tank_of_both_factions_is_the_one_new_model_and_no_other_role_changes() {
    let defs = UnitDefs::embedded();
    let plain = roster(&defs);
    let trial = roster(&with_trial(&defs));
    let (plain, trial) = (plain.pack().unwrap(), trial.pack().unwrap());
    // The role's three models (Meridian's and Veyran's set model and the generic one of `model`) became
    // the one trial model (named like the Meridian one: its file is `meridian_heavy_tank.glb` too, so
    // the models are told apart by content); every other model loads as before.
    let new: Vec<&LoadedModel> = trial
        .models
        .iter()
        .filter(|m| !plain.models.contains(m))
        .collect();
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].name, "meridian_heavy_tank");
    assert!(textured(new[0]));
    assert_eq!(new[0].levels.len(), 3);
    let gone: Vec<&str> = plain
        .models
        .iter()
        .filter(|m| !trial.models.contains(m))
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(gone.len(), 3, "{gone:?}");
    assert!(
        gone.contains(&"meridian_heavy_tank") && gone.contains(&"veyran_heavy_tank"),
        "{gone:?}"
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
