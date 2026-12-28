//! The simulation world of a map: its terrain handed over (WP2.1).
//!
//! `sf_sim` does no I/O, so the terrain types of a map are read by `sf_data`
//! (the `terrain.png` of the map directory, checked against
//! `assets/config/terrain_types.ron`) and handed to the simulation here, when
//! the game starts a map. A map without a terrain layer gives a world of open
//! ground, exactly as before WP2.1; the demo's generated maps carry a layer.
//!
//! The presentation does not use the terrain types yet: materials per type are
//! WP2.2, the minimap WP2.3 and the grid overlay WP2.4.
//!
//! Which cells a unit may enter is the simulation's (WP4.1): the movement costs
//! of the unit definitions are handed over with the unit table
//! ([`with_movement`]), and the cursor asks the world, like the units do.

use sf_data::map::Map;
use sf_data::movement::MovementCosts;
use sf_data::sim_settings::SimSettings;
use sf_data::terrain::TerrainTypes;
use sf_data::units::UnitDefs;
use sf_sim::{PlayerId, Terrain, TerrainDef, World, WorldConfig};

/// The simulation's table of terrain types: ids and flags, no names. The
/// `ground` summary is derived from the shipped movement costs.
pub fn sim_definitions(types: &TerrainTypes) -> Vec<TerrainDef> {
    sf_bridge::terrain_defs(types, &MovementCosts::embedded())
}

/// `world` with the terrain costs of the movement classes of `defs`, checked
/// against the shipped terrain types (the types every map layer was checked
/// against), and the path service budget of the shipped `sim.ron`. Call it with
/// the unit table, before the world starts.
///
/// # Panics
///
/// If `defs` leave out a terrain type of the shipped table or the world has
/// started; the sandbox, its one caller, has neither.
pub fn with_movement(world: World, defs: &UnitDefs) -> World {
    let costs = MovementCosts::from_defs(defs, &TerrainTypes::embedded()).unwrap_or_else(|e| {
        eprintln!("sf_game: {e}; using the movement costs compiled in");
        MovementCosts::embedded()
    });
    let table = sf_bridge::movement_table(&costs).expect("the movement costs make a valid table");
    let settings = SimSettings::embedded();
    let budget = sf_bridge::path_budget(&settings);
    let threshold = sf_bridge::flowfield_threshold(&settings);
    let collision = sf_bridge::collision_config(&settings);
    let replan = sf_bridge::replan_config(&settings);
    let formation = sf_bridge::formation_config(&settings);
    world
        .with_movement(table)
        .expect("a world that has not started takes its movement table")
        .with_path_budget(budget)
        .expect("the shipped path budget is one a world takes")
        .with_flowfield_threshold(threshold)
        .expect("the shipped flowfield threshold is one a world takes")
        .with_collision(collision)
        .expect("the shipped collision settings are ones a world takes")
        .with_replan(replan)
        .expect("the shipped replan settings are ones a world takes")
        .with_formation(formation)
        .expect("the shipped formation settings are ones a world takes")
}

/// `world` with the weapons of `defs` (the weapon table, WP5.1 to WP5.3), the units choosing their own
/// targets and firing back (WP5.4, the numbers of the shipped `sim.ron`) and what is shot to zero being
/// destroyed (WP5.5, the same file): combat as the game plays it. Call it after the unit table
/// ([`with_movement`] is independent), before the world starts. If the weapon table is refused the
/// world comes back as it was, reported on stderr, and nobody fires; the sandbox then stands as it did
/// before phase 5.
pub fn with_combat(world: World, defs: &UnitDefs) -> World {
    if world.unit_table().is_empty() {
        return world;
    }
    let table = match sf_bridge::weapon_table(defs) {
        Ok(table) => table,
        Err(e) => {
            eprintln!("sf_game: weapon table: {e}; nobody fires");
            return world;
        }
    };
    let settings = SimSettings::embedded();
    world
        .with_weapons(table)
        .expect("a world that has its unit table and has not started takes the weapon table")
        .with_targeting(sf_bridge::targeting_config(&settings))
        .expect("the shipped targeting settings are ones a world takes")
        .with_destruction(sf_bridge::destruction_config(&settings))
        .expect("the shipped destruction settings are ones a world takes")
}

/// `world` with the building rules of `defs` (WP6.2): the building table (footprints, prices,
/// prerequisites, who may build what, the base radius) and the faction of each seat of the
/// sandbox, so that `BuildStructure` is checked. `PlaceStructure`, which the sandbox and mission
/// setup use, stays unchecked. Call it after the unit table, before the world starts.
///
/// # Panics
///
/// If the building table is refused or the world has started; the definitions' own checks rule
/// the first out for any definitions that loaded, and the sandbox has not started its world.
pub fn with_buildings(world: World, defs: &UnitDefs) -> World {
    with_buildings_at(world, defs, sf_sim::BuildSpeed::FULL)
}

/// [`with_buildings`] for the sandbox (follow-up of WP6.11): with `production` the world will get
/// [`with_production`], which scales the build times itself, so the table keeps the data's; without
/// it the table is scaled here by the same `build_speed` of `production.ron`, so the plain sandbox
/// builds as fast as the match does (decision Tijmen 08-11-2026: everything builds 1.5 times faster).
pub fn with_sandbox_buildings(world: World, defs: &UnitDefs, production: bool) -> World {
    let speed = if production {
        sf_sim::BuildSpeed::FULL
    } else {
        shipped_build_speed()
    };
    with_buildings_at(world, defs, speed)
}

/// The build speed of the shipped `production.ron`: the one number every build time of the game is
/// scaled by (the sim's tables through [`with_production`] or [`with_sandbox_buildings`], the
/// sidebar's catalogue).
pub fn shipped_build_speed() -> sf_sim::BuildSpeed {
    sf_bridge::build_speed(&sf_data::production::ProductionSettings::embedded())
}

/// [`with_buildings`] with the build times scaled by `speed`.
pub fn with_buildings_at(world: World, defs: &UnitDefs, speed: sf_sim::BuildSpeed) -> World {
    let table =
        sf_bridge::building_table_at(defs, speed).expect("the building rules make a valid table");
    let seats: Vec<(PlayerId, u8)> = [crate::sandbox::MERIDIAN, crate::sandbox::VEYRAN]
        .into_iter()
        .filter_map(|owner| {
            crate::sandbox::faction_of_owner(owner).map(|f| (PlayerId(owner), f.bit()))
        })
        .collect();
    world
        .with_buildings(table)
        .expect("a world that has not started takes its building table after the units")
        .with_player_factions(&seats)
        .expect("the seats are one faction each")
}

/// `world` with the harvest rules (WP7.2): the units with the `harvests` flag of `defs` search ore, mine it
/// and unload at the refineries (the structures with the `HarvesterDock` function), with the numbers of the
/// shipped `harvest.ron`. Call it after the unit table and the building table ([`with_buildings`]), before
/// the world starts. A world with ore is what they need; without it they find nothing.
///
/// # Panics
///
/// If the unit or building table is missing or the world has started; the sandbox, its one caller, has
/// neither problem.
pub fn with_harvest(world: World, defs: &UnitDefs) -> World {
    let rules = sf_bridge::harvest_rules(&sf_data::harvest::HarvestSettings::embedded());
    world
        .with_harvest(rules, &sf_bridge::harvester_kinds(defs))
        .expect("a world with its unit and building tables that has not started takes the harvest rules")
}

/// `world` with ore storage (WP7.3): each standing structure stores the `storage` of its building
/// block in `defs` (the shipped refinery: 2000), and a refinery takes off a harvester only what
/// still fits. Call it right after [`with_harvest`].
///
/// # Panics
///
/// If the world has no harvest rules or has started; the sandbox, its one caller, has neither
/// problem.
pub fn with_storage(world: World, defs: &UnitDefs) -> World {
    world
        .with_storage(&sf_bridge::storage_capacities(defs))
        .expect("a world with harvest rules that has not started takes the storage capacities")
}

/// `world` with money (WP7.4): the store is the money pool, a unit of ore is worth `credits_per_ore`
/// credits and each seat of the sandbox starts with `starting_credits` (`money.ron`), and the
/// structures players build are paid for while they go up. Call it right after [`with_storage`].
///
/// # Panics
///
/// If the world has no storage rules or has started; the sandbox, its one caller, has neither
/// problem.
pub fn with_money(world: World) -> World {
    let settings = sf_data::money::MoneySettings::embedded();
    let seats = [
        PlayerId(crate::sandbox::MERIDIAN),
        PlayerId(crate::sandbox::VEYRAN),
    ];
    world
        .with_money(
            sf_bridge::money_rules(&settings),
            &sf_bridge::starting_credits(&settings, &seats),
        )
        .expect("a world with storage rules that has not started takes the money rules")
}

/// `world` with money as [`with_money`] has it (the value of a unit of ore from `money.ron`), but with
/// the credits each player starts with given (WP7.6: the match file says what each player begins
/// with). Call it right after [`with_storage`].
///
/// # Panics
///
/// If the world has no storage rules or has started, or a player is listed twice.
pub fn with_money_for(world: World, credits: &[(PlayerId, u64)]) -> World {
    let settings = sf_data::money::MoneySettings::embedded();
    world
        .with_money(sf_bridge::money_rules(&settings), credits)
        .expect("a world with storage rules that has not started takes the money rules")
}

/// `world` with the income bonus of the computer players of a match (WP9.4b-2, `World::with_income_bonus`), the
/// list [`sf_bridge::income_bonus`] makes. Call it right after [`with_money_for`]. An empty list changes nothing.
///
/// # Panics
///
/// If the world has no money rules or has started, or a player is listed twice or has no faction.
pub fn with_income_bonus_for(world: World, bonus: &[(PlayerId, u32)]) -> World {
    world
        .with_income_bonus(bonus)
        .expect("a world with money rules that has not started takes the income bonus")
}

/// `world` with the match rules of the mission `def` (WP7.6, goals WP10.1b): the players that take part and
/// their goals, so that the world decides who is defeated and who wins (`sf_sim::outcome`), and, WP10.1c,
/// the trigger rules of the mission (zones, variables, named objects, teams and triggers,
/// `sf_bridge::mission_triggers`), given to the world right after its match rules. Call it last, after
/// [`with_combat`] (a match is decided by what is destroyed).
///
/// A mission that names something it does not have is refused with the bridge's message, which names the
/// trigger or team, the part and the name; the caller shows it as any other load error.
///
/// # Errors
///
/// If the world refuses the rules: no weapons or no destruction, or it has started; or the mission names
/// something it does not have.
pub fn with_match(
    world: World,
    def: &sf_data::mission::MissionDef,
    defs: &UnitDefs,
) -> Result<World, String> {
    let rules = sf_bridge::mission_rules(def, defs)?;
    let world = world
        .with_neutrals(&sf_bridge::neutral_players(def))
        .map_err(|e| format!("neutral players refused: {e}"))?
        .with_ally_alert(&sf_bridge::ally_alerts(def))
        .map_err(|e| format!("ally alerts refused: {e}"))?
        .with_match(rules)
        .map_err(|e| format!("match rules refused: {e}"))?;
    // Cover that hides (WP12.9-7), only for a mission that names some.
    let world = match sf_bridge::mission_cover(def, defs)? {
        Some(cover) => world
            .with_cover(cover)
            .map_err(|e| format!("cover rules refused: {e}"))?,
        None => world,
    };
    match sf_bridge::mission_triggers(def, defs)? {
        Some(triggers) => world
            .with_triggers(triggers)
            .map_err(|e| format!("trigger rules refused: {e}")),
        None => Ok(world),
    }
}

/// `world` with power (WP6.4): what the structures make and use is counted per player, a shortage
/// slows production and construction, and the defences get their hook (`power.ron`,
/// `docs/rules/power.md`). Call it after the unit and building tables and before the match rules
/// ([`with_match`]).
///
/// # Panics
///
/// If the world has no unit or building table or has started; the callers have neither problem.
pub fn with_power(world: World) -> World {
    let settings = sf_data::power::PowerSettings::embedded();
    world
        .with_power(sf_bridge::power_rules(&settings))
        .expect("a world with unit and building tables that has not started takes power")
}

/// `world` with repair and sale (WP6.6): a player can repair a damaged structure of its own, which
/// costs money over time, and sell a structure for a part of its price (`repair.ron`,
/// `docs/rules/repair_sell.md`). Call it after the unit and building tables.
///
/// # Panics
///
/// If the world has no unit or building table or has started; the callers have neither problem.
pub fn with_repair(world: World) -> World {
    let settings = sf_data::repair::RepairSettings::embedded();
    world
        .with_repair(sf_bridge::repair_rules(&settings))
        .expect("a world with unit and building tables that has not started takes repair")
}

/// `world` with vision (WP8.1): every player works out which cells it sees and has seen, from the
/// `sight` of the unit definitions and `vision.ron` (`docs/rules/vision.md`). Nothing in the world
/// behaves differently; the snapshot and the debug view read it. Call it after the unit table.
///
/// # Panics
///
/// If the world has no unit table or has started; the callers have neither problem.
pub fn with_vision(world: World, defs: &UnitDefs) -> World {
    let settings = sf_data::vision::VisionSettings::embedded();
    world
        .with_vision(sf_bridge::vision_rules(&settings, defs))
        .expect("a world with a unit table that has not started takes vision")
}

/// `world` with production (WP6.5): the factories build the units of `defs` from queues
/// (`production.ron`, `docs/rules/production.md`). Call it after [`with_money`], so that the
/// units are paid for; the unit and building tables must be in already.
///
/// # Panics
///
/// If the world has no unit or building table or has started; the sandbox, its one caller, has
/// neither problem.
pub fn with_production(world: World, defs: &UnitDefs) -> World {
    let settings = sf_data::production::ProductionSettings::embedded();
    let table = sf_bridge::production_table(defs).expect("the shipped definitions give a table");
    world
        .with_production(sf_bridge::production_rules(&settings), table)
        .expect("a world with unit and building tables that has not started takes production")
}

/// The terrain of `map` for the simulation: `None` for a map without a
/// terrain layer. The layer was checked against the shipped table when the map
/// was loaded (`Map::load`) or generated, so an error here means the map was
/// made with another table.
pub fn sim_terrain(map: &Map) -> Result<Option<Terrain>, String> {
    let Some(layer) = map.terrain() else {
        return Ok(None);
    };
    let defs = sim_definitions(&TerrainTypes::embedded());
    Terrain::from_layer(layer.width(), layer.height(), layer.ids(), &defs)
        .map(Some)
        .map_err(|e| e.to_string())
}

/// The world a map starts: on its terrain layer if it has one, on open ground
/// if it has none. A layer the simulation refuses is an error: the map was made
/// with another terrain table (or is corrupt), and a game that quietly started
/// on open ground would let units cross water and build on rock. The caller
/// reports it and stops (`sf_game` exits with status 1).
pub fn make_world(config: WorldConfig, map: &Map) -> Result<World, String> {
    match sim_terrain(map).map_err(|e| format!("terrain layer refused: {e}"))? {
        Some(terrain) => World::with_terrain(config, terrain)
            .map_err(|e| format!("terrain layer refused: {e}"))?
            // The ore of the map (WP7.1): every ore cell holds its start amount and grows back.
            .with_ore(sf_bridge::ore_rules(&sf_data::ore::OreSettings::embedded()))
            .map_err(|e| format!("ore rules refused: {e}")),
        None => World::new(config).map_err(|e| format!("map size refused: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_data::map::generate::generate_cells;
    use sf_data::terrain::TerrainLayer;
    use sf_sim::{Cell, TerrainId};

    fn config_for(map: &Map) -> WorldConfig {
        let cells = map.size_in_cells();
        WorldConfig::new(1).with_map_size(cells.0, cells.1)
    }

    #[test]
    fn a_generated_map_hands_its_terrain_to_the_sim() {
        let map = generate_cells(32, 24, 3);
        let world = make_world(config_for(&map), &map).unwrap();
        assert!(world.terrain().has_layer());
        assert_eq!(world.map_size(), (32, 24));
        let layer = map.terrain().unwrap();
        for y in 0..24 {
            for x in 0..32 {
                assert_eq!(
                    world.terrain_at(Cell::new(x, y)),
                    layer.get(x, y).map(TerrainId)
                );
            }
        }
        // The flags come from the table: water is not buildable, grass is.
        let types = TerrainTypes::embedded();
        let flags = |name: &str| {
            world
                .terrain()
                .flags_of(TerrainId(types.id_of(name).unwrap()))
                .unwrap()
        };
        assert!(flags("grass").buildable && !flags("water").buildable);
        assert!(!flags("water").ground && flags("bridge").ground);
        assert!(flags("ore").harvestable);
    }

    #[test]
    fn the_committed_test_map_starts_a_world_with_terrain() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64");
        let map = Map::load(&dir).unwrap();
        let world = make_world(config_for(&map), &map).unwrap();
        assert_eq!(world.map_size(), (16, 16));
        assert!(world.terrain().has_layer());
    }

    #[test]
    fn a_map_without_a_layer_starts_a_world_of_open_ground() {
        let bare = Map::from_parts(
            16,
            16,
            1.0,
            vec!["a".into()],
            vec![0; 17 * 17],
            vec![0; 256],
        )
        .unwrap();
        assert_eq!(sim_terrain(&bare), Ok(None));
        let world = make_world(config_for(&bare), &bare).unwrap();
        assert!(!world.terrain().has_layer());
        assert_eq!(world.map_size(), (4, 4));
        // Same as the world sf_game made before WP2.1.
        let plain = World::new(config_for(&bare)).unwrap();
        assert_eq!(world.checksum(), plain.checksum());
    }

    #[test]
    fn a_map_loaded_without_a_layer_file_still_loads() {
        // A map directory without terrain.png, as every map was before WP2.1.
        let dir = std::env::temp_dir().join(format!("sf_game_playfield_{}", std::process::id()));
        let bare = Map::from_parts(
            16,
            16,
            1.0,
            vec!["a".into()],
            vec![0; 17 * 17],
            vec![0; 256],
        )
        .unwrap();
        bare.save(&dir).unwrap();
        let loaded = Map::load(&dir);
        std::fs::remove_dir_all(&dir).ok();
        let map = loaded.unwrap();
        assert!(map.terrain().is_none());
        assert!(
            !make_world(config_for(&map), &map)
                .unwrap()
                .terrain()
                .has_layer()
        );
    }

    #[test]
    fn a_layer_the_sim_refuses_is_an_error_not_open_ground() {
        // A layer with an id the shipped table does not know can only come
        // from a map made with another table; the game does not start on it.
        let bare = Map::from_parts(8, 8, 1.0, vec!["a".into()], vec![0; 81], vec![0; 64]).unwrap();
        let layer = TerrainLayer::new(2, 2, vec![0, 1, 77, 0]).unwrap();
        let mut custom = TerrainTypes::embedded().iter().cloned().collect::<Vec<_>>();
        let mut extra = custom[0].clone();
        extra.id = 77;
        extra.name = "other".into();
        custom.push(extra);
        let map = bare
            .with_terrain(layer, &TerrainTypes::new(custom).unwrap())
            .unwrap();
        assert!(sim_terrain(&map).is_err());
        let err = make_world(config_for(&map), &map).unwrap_err();
        assert!(err.contains("terrain layer refused"), "{err}");
    }

    #[test]
    fn the_sandbox_world_gets_the_path_budget_and_flowfield_threshold_of_sim_ron() {
        let defs = sf_data::units::UnitDefs::embedded();
        let world = with_movement(World::new(WorldConfig::new(1)).unwrap(), &defs);
        let settings = SimSettings::embedded();
        assert_eq!(world.path_stats().budget, settings.path_node_budget);
        assert_eq!(world.flowfield_threshold(), settings.flowfield_threshold);
        assert_eq!(settings.flowfield_threshold, 8, "the shipped value");
        // And the collision settings (WP4.4).
        assert_eq!(
            world.collision_config(),
            sf_bridge::collision_config(&settings)
        );
        assert!(
            world.collision_config().enabled,
            "bodies collide in the game"
        );
        // And the replan settings (WP4.7).
        assert_eq!(world.replan_config(), sf_bridge::replan_config(&settings));
        // And the formation settings (WP4.6).
        assert_eq!(
            world.formation_config(),
            sf_bridge::formation_config(&settings)
        );
        assert!(
            world.formation_config().enabled,
            "group move orders form up in the game"
        );
    }
}
