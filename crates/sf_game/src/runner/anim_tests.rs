//! The animation state at the level of the runner (WP11.7e-2): the default game does it for the riflemen of
//! set v6 and for nothing else (WP11.13c), the trial look for its own model, a new scene (a restart) starts with a book of its own, and a loaded game starts
//! with no unit dying. Built as `sf_game LINE` builds the runner, stepped by hand.

use super::save_tests::{runner, save_now, step_to};
use super::*;

/// A unit of the picture that the book tracks (a skinned unit), as a motion.
fn tracked_motion(r: &Runner) -> Option<sf_render::Motion> {
    use sf_render::AnimSource;
    scene_motions(&r.looks, &r.snap, &r.ghosts).find(|m| r.anims.pose(m.id).is_some())
}

/// The default game animates the riflemen of both factions (WP11.13c) and spends nothing on any other unit.
#[test]
fn the_default_game_tracks_the_skinned_roles_and_no_other() {
    use sf_data::units::Faction;
    use sf_render::AnimSource;
    let mut r = runner("--sandbox");
    step_to(&mut r, 3);
    step_to(&mut r, 6);
    assert!(r.anims.active());
    let motions: Vec<_> = scene_motions(&r.looks, &r.snap, &r.ghosts).collect();
    assert_eq!(
        r.instancer.len(),
        motions.len() + r.bridges.motions().len() + r.dress.motions().len()
    );
    // Every unit drawn with a skinned model has a pose, and only those.
    let skinned = |shape: u16| r.instancer.skin_clips_of_shape(shape).is_some();
    let (mut with, mut without) = (0, 0);
    for m in &motions {
        assert_eq!(r.anims.pose(m.id).is_some(), skinned(m.shape), "{:?}", m.id);
        if skinned(m.shape) {
            with += 1;
        } else {
            without += 1;
        }
    }
    assert!(with > 0 && without > 0, "{with} skinned, {without} rigid");
    assert_eq!(r.anims.tracked_count(), with);
    // And of the roles only the soldiers are skinned: all of them (WP11.13b-2). Four have a look per faction and a
    // primitive beside it, a role of one side has one file whoever owns it.
    let painted = ["rifleman", "rocket_trooper", "engineer", "scout"];
    let one_side = [
        "sniper",
        "medic",
        "combat_engineer",
        "demolition_team",
        "heavy_gun_team",
        "civilian",
        "technician",
        // WP12.9-1: drawn with the Meridian engineer's file, whoever owns it.
        "demolition_engineer",
    ];
    let roster = r.looks.roster().unwrap();
    for def in sf_data::units::UnitDefs::embedded().units() {
        for faction in [None, Some(Faction::Meridian), Some(Faction::Veyran)] {
            let shape = roster.shape_for(sf_sim::Kind(def.kind), faction).unwrap();
            assert_eq!(
                skinned(shape),
                (painted.contains(&def.id.as_str()) && faction.is_some())
                    || one_side.contains(&def.id.as_str()),
                "{} {faction:?}",
                def.id
            );
        }
    }
}

#[test]
fn the_trial_look_makes_the_book_track_its_units() {
    let mut r = runner("--sandbox --anim-trial");
    step_to(&mut r, 3);
    assert!(r.anims.active());
    assert!(r.anims.ticks_read() >= 1);
    assert!(
        r.anims.tracked_count() > 0,
        "the sandbox's riflemen are tracked"
    );
    assert!(tracked_motion(&r).is_some());
}

/// The shapes of the trial role (the rifleman) for the generic look and both factions in the runner's roster.
fn rifleman_shapes(r: &Runner) -> Vec<u16> {
    use sf_data::units::Faction;
    let kind = sf_sim::Kind(
        sf_data::units::UnitDefs::embedded()
            .unit("rifleman")
            .expect("the role exists")
            .kind,
    );
    let roster = r.looks.roster().unwrap();
    [None, Some(Faction::Meridian), Some(Faction::Veyran)]
        .into_iter()
        .map(|f| roster.shape_for(kind, f).expect("a shape"))
        .collect()
}

/// The runner's own book plants the walk of the rifleman at the stride speed of its file (2.8 m/s): the trial model
/// with `--anim-trial`, the models of the two factions without it (WP11.13c). The generic look is a primitive and
/// keeps the default (1.9).
#[test]
fn the_runner_sets_the_stride_speed_of_the_file_it_draws() {
    let look = sf_data::anim_look::AnimLook::embedded();
    let own = look.stride_speed_of(&look.trial.model);
    assert_eq!(own, 2.8);
    let r = runner("--sandbox --anim-trial");
    for shape in rifleman_shapes(&r) {
        assert_eq!(r.anims.stride_of(shape), own, "shape {shape}");
    }
    let r = runner("--sandbox");
    let [generic, meridian, veyran] = rifleman_shapes(&r)[..] else {
        panic!("three looks")
    };
    assert_eq!(r.anims.stride_of(generic), look.stride_speed);
    assert_eq!(r.anims.stride_of(meridian), 2.8);
    assert_eq!(r.anims.stride_of(veyran), 2.8);
}

#[test]
fn a_new_scene_starts_with_a_book_of_its_own() {
    let line = "--sandbox --anim-trial";
    let mut r = runner(line);
    step_to(&mut r, 3);
    // A unit dies on screen in the old scene...
    let m = tracked_motion(&r).expect("a tracked unit");
    let note = crate::anim_book::DeathNote {
        index: m.id.index(),
        generation: m.id.generation(),
        wreck: false,
        structure: false,
    };
    let rest: Vec<_> = scene_motions(&r.looks, &r.snap, &r.ghosts)
        .filter(|x| x.id != m.id)
        .collect();
    let clock = r.anims.clock_at(r.snap.tick().0 + 1, 0.0);
    r.anims.feed(&mut r.instancer, rest, &[note], clock);
    assert_eq!(r.anims.dying_count(), 1);
    assert!(r.anims.tracked_count() > 0);
    // ...and a restart replaces the scene: the old book, its poses and its dying unit are gone.
    let fresh = runner(line);
    let options = r.options.clone();
    r.replace_scene(fresh, options);
    assert_eq!(r.anims.dying_count(), 0);
    assert_eq!(r.anims.tracked_count(), 0);
}

#[test]
fn a_loaded_game_starts_with_no_unit_dying() {
    // Shows the scenario end to end: a unit lies dying, the game is saved and loaded, and the loaded
    // game has no corpse. It is not a guard: a load always builds a new runner and a new book, so no
    // realistic change to the code makes it fail. The save holds the world, not the picture (no pose
    // and no corpse is saved), so a loaded game starts with every unit idle and nothing lying dying.
    let dir = std::env::temp_dir().join(format!("sf_game_anim_load_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("anim.sfsave");
    let mut r = runner("--match --anim-trial");
    step_to(&mut r, 20);
    // A unit lies dying in the picture when the game is saved. The match has no infantry this early,
    // so a unit drawn with the trial rig is added to its picture for two ticks, the second with its
    // death.
    let rig = (0..r.instancer.style().shape_count() as u16)
        .find(|&s| r.instancer.skin_clips_of_shape(s).is_some())
        .expect("the trial look has a skinned shape");
    let mut all: Vec<_> = scene_motions(&r.looks, &r.snap, &r.ghosts).collect();
    let free = all.iter().map(|x| x.id.index()).max().unwrap_or(0) + 1;
    let at = sf_math::Vec2::new(
        sf_math::render_bridge::metres_to_cells(20.0),
        sf_math::render_bridge::metres_to_cells(20.0),
    );
    let face = sf_math::Facing::new(0);
    let m = sf_render::Motion::from_fixed(rig, 0, at, at, face, face)
        .with_id(sf_render::UnitId::from_parts(free, 0));
    all.push(m);
    let tick = r.snap.tick().0;
    let clock = r.anims.clock_at(tick + 1, 0.0);
    r.anims.feed(&mut r.instancer, all.clone(), &[], clock);
    assert!(
        sf_render::AnimSource::pose(&r.anims, m.id).is_some(),
        "the book tracks the rig unit"
    );
    let note = crate::anim_book::DeathNote {
        index: m.id.index(),
        generation: m.id.generation(),
        wreck: false,
        structure: false,
    };
    let rest: Vec<_> = all.into_iter().filter(|x| x.id != m.id).collect();
    let clock = r.anims.clock_at(tick + 2, 0.0);
    r.anims.feed(&mut r.instancer, rest, &[note], clock);
    assert_eq!(r.anims.dying_count(), 1);
    save_now(&mut r, &file).expect("the match saves");
    // ...and the loaded game has no corpse.
    let mut loaded = runner(&format!("--load {} --anim-trial", file.display()));
    step_to(&mut loaded, 22);
    assert!(loaded.anims.active());
    assert_eq!(loaded.anims.dying_count(), 0);
    assert!(loaded.anims.ticks_read() <= 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The textured models of the runner's roster (WP11.8-0): a model counts if any of its parts carries a
/// texture.
fn textured_models(r: &Runner) -> Vec<String> {
    let pack = r.looks.roster().unwrap().pack().expect("roles use models");
    pack.models
        .iter()
        .filter(|m| {
            m.levels
                .iter()
                .flat_map(|l| &l.parts)
                .any(|p| p.mesh.texture.is_some())
        })
        .map(|m| m.name.clone())
        .collect()
}

/// The heavy tank's shapes for Meridian and Veyran in the runner's roster.
fn trial_role_shapes(r: &Runner) -> (u16, u16) {
    use sf_data::units::Faction;
    let role = sf_data::vehicle_trial::VehicleTrial::embedded().role;
    let def = sf_data::units::UnitDefs::embedded();
    let kind = sf_sim::Kind(def.unit(&role).expect("the role exists").kind);
    let roster = r.looks.roster().unwrap();
    let shape = |f| {
        let look = roster.look_for(kind, Some(f)).expect("a look");
        assert!(look.model, "{role} {f:?} is drawn as a model");
        look.shape
    };
    (shape(Faction::Meridian), shape(Faction::Veyran))
}

/// The 16 vehicle and vessel models of art set v6 (WP11.12b), the rifleman of both factions (WP11.13a) and the Meridian construction center, vehicle factory
/// barracks, refinery, power plant, radar and ore silo with their two damage stages each (WP11.12l-2 to l-5), and the
/// foundation and scaffolding of all but the center (built on the field; the deployed center has no build stages in the list), sorted: every one
/// carries a texture.
const PAINTED_UNITS_AND_STRUCTURES: [&str; 168] = [
    "meridian_amphibious_transport",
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
    "meridian_advanced_defences",
    "meridian_advanced_defences_damaged",
    "meridian_advanced_defences_foundation",
    "meridian_advanced_defences_heavily_damaged",
    "meridian_advanced_defences_ruin",
    "meridian_advanced_defences_scaffolding",
    "meridian_defence_tower",
    "meridian_defence_tower_damaged",
    "meridian_defence_tower_foundation",
    "meridian_defence_tower_heavily_damaged",
    "meridian_defence_tower_ruin",
    "meridian_defence_tower_scaffolding",
    "meridian_engineer",
    "meridian_harvester",
    "meridian_heavy_tank",
    "meridian_light_tank",
    "meridian_light_transport",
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
    "meridian_vehicle_factory",
    "meridian_vehicle_factory_damaged",
    "meridian_vehicle_factory_foundation",
    "meridian_vehicle_factory_heavily_damaged",
    "meridian_vehicle_factory_ruin",
    "meridian_vehicle_factory_scaffolding",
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
    "veyran_advanced_defences",
    "veyran_advanced_defences_damaged",
    "veyran_advanced_defences_foundation",
    "veyran_advanced_defences_heavily_damaged",
    "veyran_advanced_defences_ruin",
    "veyran_advanced_defences_scaffolding",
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
];

/// The 40 prop models of art set v6 (WP11.12o: the 13 props and the damage stages of the ten that fall), sorted:
/// every one carries a texture too, so the textured models of a scene are the vehicles above and these.
const PAINTED_PROPS: [&str; 43] = [
    "neutral_prop_broadleaf",
    "neutral_prop_broadleaf_burnt",
    "neutral_prop_broadleaf_damaged",
    "neutral_prop_broadleaf_fallen",
    "neutral_prop_broadleaf_heavily_damaged",
    "neutral_prop_cliff",
    "neutral_prop_fence",
    "neutral_prop_fence_damaged",
    "neutral_prop_fence_fallen",
    "neutral_prop_fence_heavily_damaged",
    "neutral_prop_hedge",
    "neutral_prop_hedge_damaged",
    "neutral_prop_hedge_fallen",
    "neutral_prop_hedge_heavily_damaged",
    "neutral_prop_house_large",
    "neutral_prop_house_large_damaged",
    "neutral_prop_house_large_fallen",
    "neutral_prop_house_large_heavily_damaged",
    "neutral_prop_house_small",
    "neutral_prop_house_small_damaged",
    "neutral_prop_house_small_fallen",
    "neutral_prop_house_small_heavily_damaged",
    "neutral_prop_pine",
    "neutral_prop_pine_burnt",
    "neutral_prop_pine_damaged",
    "neutral_prop_pine_fallen",
    "neutral_prop_pine_heavily_damaged",
    "neutral_prop_rock_large",
    "neutral_prop_rock_small",
    "neutral_prop_sandbag_wall",
    "neutral_prop_sandbag_wall_damaged",
    "neutral_prop_sandbag_wall_fallen",
    "neutral_prop_sandbag_wall_heavily_damaged",
    "neutral_prop_sapling",
    "neutral_prop_sapling_burnt",
    "neutral_prop_sapling_damaged",
    "neutral_prop_sapling_fallen",
    "neutral_prop_sapling_heavily_damaged",
    "neutral_prop_stone_wall",
    "neutral_prop_stone_wall_damaged",
    "neutral_prop_stone_wall_fallen",
    "neutral_prop_stone_wall_heavily_damaged",
    "neutral_prop_tank_trap",
];

#[test]
fn the_default_game_draws_exactly_the_painted_models_textured() {
    let r = runner("--sandbox");
    let mut textured = textured_models(&r);
    textured.sort();
    let (props, others): (Vec<_>, Vec<_>) = textured
        .into_iter()
        .partition(|n| n.starts_with("neutral_prop_"));
    assert_eq!(others, PAINTED_UNITS_AND_STRUCTURES);
    assert_eq!(props, PAINTED_PROPS);
    // Each faction keeps its own heavy tank model.
    let (meridian, veyran) = trial_role_shapes(&r);
    assert_ne!(meridian, veyran);
}

#[test]
fn the_vehicle_trial_draws_the_heavy_tank_with_the_textured_model() {
    let r = runner("--sandbox --vehicle-trial");
    // The trial model replaces both factions' heavy tank (the file of `vehicle_trial.ron`, which is also
    // named `meridian_heavy_tank`): the painted Veyran heavy tank is gone, the others stay.
    let mut textured = textured_models(&r);
    textured.sort();
    let (props, others): (Vec<_>, Vec<_>) = textured
        .into_iter()
        .partition(|n| n.starts_with("neutral_prop_"));
    let want: Vec<&str> = PAINTED_UNITS_AND_STRUCTURES
        .into_iter()
        .filter(|n| *n != "veyran_heavy_tank")
        .collect();
    assert_eq!(others, want);
    assert_eq!(props, PAINTED_PROPS);
    // Both factions draw the role with that one model.
    let (meridian, veyran) = trial_role_shapes(&r);
    assert_eq!(meridian, veyran);
}
