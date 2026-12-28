//! The world of `sf_game --match`, made without the game (WP1.16a).
//!
//! A recorded game (`sf_game --match --record FILE`) is a scenario with a `game` block. Its world is
//! not described by the scenario's rule fields; it is made the way the game makes it: the unit
//! definitions from `<assets>/config` (the compiled-in copy when they cannot be read, as in the game),
//! the match file and the map under `<assets>`, and every other rule from the settings compiled into
//! this build (`sf_data::*::embedded()`), in the order of `sf_game::matchplay::configure`, and last the
//! props of the map (`matchplay::with_props`) when the match names a props file. Then the
//! starting objects are scheduled and one tick is run, as `match_scene` does before the sim thread
//! starts. The result is the world the game's sim thread begins with: the test
//! `tests/record_replay.rs` of `sf_game` plays one in both and compares the checksum at every tick.
//!
//! This repeats the wiring of `sf_game::playfield` and `matchplay`, because `sf_headless` may not
//! depend on the game. The test above is what keeps the two in step.

use std::path::Path;

use super::then;

use sf_data::map::Map;
use sf_data::mission::MissionDef;
use sf_data::movement::MovementCosts;
use sf_data::props::{PropDefs, PropsFile};
use sf_data::terrain::TerrainTypes;
use sf_data::units::UnitDefs;
use sf_math::Fx;
use sf_sim::{PlayerId, Terrain, Tick, World, WorldConfig};

use super::ScenarioError;

/// The `game` block of a scenario: where the assets are and which match was played.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameSpec {
    /// The asset directory the game ran with (`assets/`): an absolute path, or one relative to the
    /// scenario file.
    pub assets: String,
    /// The match file under `assets` (`matches/m1.ron`), or an absolute path.
    pub match_path: String,
    /// The world's walking speed as a raw fixed-point number (`WorldConfig::speed`; it is part of the
    /// checksum). The game's own is `sf_game::bench_scene::DEMO_SPEED`.
    pub speed_raw: i64,
    /// The AI level the game was played at (`sf_game --ai LEVEL`, WP9.4b-2): the profile name every computer seat
    /// of the match played with. The record holds the AIs' commands, so the level changes no command, but a level
    /// can carry an income bonus (`assets/config/ai_bonus.ron`), which is part of the world. `None`: the profiles
    /// the match file names (a file without the key reads as `None`, so every older record is unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_level: Option<String>,
    /// The props of the match (trees, hedges, rocks, houses) as one number, `sf_sim::props::PropRules::digest`: they are
    /// part of the world and lie in a file of the map, so a record says which ones it was played with (WP11.14g).
    /// `render_recording` fills it in. [`load_game`] refuses a record whose number is not that of the props it reads.
    /// `None`: a match without props, which is what every record of before the maps had any says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub props: Option<u64>,
}

impl GameSpec {
    /// This spec with the number of the match's props, read from its files. A number that is there stays. One that
    /// cannot be read (no such file, or `assets` relative to a scenario file that is not written yet) is left out.
    pub(crate) fn with_props_of_match(&self) -> GameSpec {
        let assets = Path::new(&self.assets);
        let mut spec = self.clone();
        if spec.props.is_none() && assets.is_absolute() {
            spec.props = load_match_file(assets, &resolve(assets, &self.match_path))
                .ok()
                .and_then(|(loaded, _)| loaded.props_digest());
        }
        spec
    }
}

/// What [`load_game`] reads for [`build_game_world`].
#[derive(Clone, Debug)]
pub struct LoadedGame {
    pub(crate) def: MissionDef,
    pub(crate) defs: UnitDefs,
    pub(crate) terrain: Terrain,
    pub(crate) commands: Vec<(PlayerId, sf_sim::Command)>,
    /// The props of the map, when the match names a props file.
    pub(crate) props: Option<sf_sim::props::PropRules>,
}

impl PartialEq for LoadedGame {
    fn eq(&self, other: &Self) -> bool {
        self.def == other.def && self.commands == other.commands
    }
}

impl Eq for LoadedGame {}

fn resolve(base: &Path, p: &str) -> std::path::PathBuf {
    let p = Path::new(p);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

/// The unit definitions of `assets`: the same fallback as the game (`sf_game::runner::load_defs`), and the
/// same warning: a replay on the compiled-in definitions is a replay of different numbers, so it must not
/// pass unnoticed.
pub(crate) fn load_defs(assets: &Path) -> UnitDefs {
    UnitDefs::load(&assets.join("config"), assets).unwrap_or_else(|e| {
        eprintln!(
            "sf_headless: {}: {e}; using the unit definitions compiled in",
            assets.join("config").display()
        );
        UnitDefs::embedded()
    })
}

/// Reads the match file at `match_path`, the unit definitions of `assets` and the map the match names, for a
/// match that is played without a scenario file around it (`sf_headless tournament`, WP9.5a). Returns the
/// match and the size of its map in cells. The error is the whole message.
pub(crate) fn load_match_file(
    assets: &Path,
    match_path: &Path,
) -> Result<(LoadedGame, (u32, u32)), String> {
    let at = |e: String| format!("{}: {e}", match_path.display());
    let text = std::fs::read_to_string(match_path)
        .map_err(|e| format!("cannot read {}: {e}", match_path.display()))?;
    let def = MissionDef::from_ron(&text).map_err(|e| at(e.to_string()))?;
    load_parts(assets, def, None).map_err(at)
}

impl LoadedGame {
    /// The props of the match as one number, `None` when it has none.
    fn props_digest(&self) -> Option<u64> {
        self.props.as_ref().map(sf_sim::props::PropRules::digest)
    }

    /// The same match with the players given other factions (`factions[i]` for the i-th player of the file)
    /// and the starting commands made again for them: the seat swap of the tournament. The objects stay
    /// where the file puts them (a faction sits on a start site), so the roles must exist for the new
    /// faction; the match is checked again against the definitions. With `swap_sites`
    /// the two players start on each other's site (their `objects` lists are swapped).
    pub(crate) fn with_factions(
        &self,
        factions: &[sf_data::units::Faction],
        swap_sites: bool,
        cells: (u32, u32),
    ) -> Result<LoadedGame, String> {
        let mut def = self.def.clone();
        if factions.len() != def.players.len() {
            return Err(format!(
                "{} factions for {} players",
                factions.len(),
                def.players.len()
            ));
        }
        for (player, faction) in def.players.iter_mut().zip(factions) {
            player.faction = *faction;
        }
        // A tournament plays every seat from both start sites: swap what the two players start with.
        if swap_sites && def.players.len() == 2 {
            let first = std::mem::take(&mut def.players[0].objects);
            def.players[0].objects = std::mem::replace(&mut def.players[1].objects, first);
        }
        def.check(&self.defs, cells).map_err(|e| e.to_string())?;
        let commands = sf_bridge::match_commands(&def, &self.defs)?;
        Ok(LoadedGame {
            def,
            defs: self.defs.clone(),
            terrain: self.terrain.clone(),
            commands,
            props: self.props.clone(),
        })
    }
}

/// Reads the match file, the unit definitions and the map of `game`, relative to `scenario_file`.
pub fn load_game(
    game: &GameSpec,
    scenario_file: &Path,
    cells: (u32, u32),
) -> Result<LoadedGame, ScenarioError> {
    let invalid = |problem: String| ScenarioError::Invalid {
        path: Some(scenario_file.to_path_buf()),
        problems: vec![format!("game: {problem}")],
    };
    let base = scenario_file.parent().unwrap_or(Path::new(""));
    let assets = resolve(base, &game.assets);
    let match_path = resolve(&assets, &game.match_path);
    let text = std::fs::read_to_string(&match_path)
        .map_err(|e| invalid(format!("{}: {e}", match_path.display())))?;
    let mut def = MissionDef::from_ron(&text).map_err(|e| invalid(e.to_string()))?;
    // WP9.4b-2: a game played at an AI level (`game.ai_level`) has that profile on every computer seat, as
    // `sf_game::matchplay::with_level` puts it, so the world gets the level's income bonus.
    // WP12.8-9: or the difficulty of a campaign mission.
    let difficulty = game
        .ai_level
        .as_deref()
        .and_then(sf_bridge::Difficulty::from_tag);
    if let Some(difficulty) = difficulty {
        def = sf_bridge::with_difficulty(&def, difficulty);
    } else if let Some(level) = &game.ai_level {
        for p in &mut def.players {
            if let sf_data::mission::Controller::Ai { profile } = &mut p.controller {
                profile.clone_from(level);
            }
        }
    }
    let (loaded, _) = load_parts(&assets, def, Some(cells)).map_err(invalid)?;
    if game.props != loaded.props_digest() {
        return Err(invalid(format!(
            "the props of {} (trees, hedges, rocks, houses) are not the ones this record was played with{}: \
             it would play another game",
            match_path.display(),
            if game.props.is_none() {
                " (it was made without any)"
            } else {
                ""
            }
        )));
    }
    Ok(loaded)
}

/// The one loader behind [`load_game`] and [`load_match_file`]: the unit definitions of `assets`, the map of
/// `def`, its terrain and the starting commands. With `expected` (a scenario's map size) the match is checked
/// against that size before the map is read and the map must have it; without, the map's own size is the
/// size and the match is checked against it. Returns the loaded game and the size of the map in cells.
fn load_parts(
    assets: &Path,
    def: MissionDef,
    expected: Option<(u32, u32)>,
) -> Result<(LoadedGame, (u32, u32)), String> {
    let defs = load_defs(assets);
    if let Some(cells) = expected {
        def.check(&defs, cells).map_err(|e| e.to_string())?;
    }
    let map_dir = assets.join("maps").join(&def.map);
    let map = Map::load(&map_dir).map_err(|e| format!("{}: {e}", map_dir.display()))?;
    let layer = map
        .terrain()
        .ok_or_else(|| "the map has no terrain layer".to_string())?;
    let cells = (layer.width(), layer.height());
    match expected {
        Some(want) if want != cells => {
            return Err(format!(
                "the map is {}x{} cells but the scenario's map is {}x{}",
                cells.0, cells.1, want.0, want.1
            ));
        }
        Some(_) => {}
        None => def.check(&defs, cells).map_err(|e| e.to_string())?,
    }
    let terrain_defs =
        sf_bridge::terrain_defs(&TerrainTypes::embedded(), &MovementCosts::embedded());
    let terrain = Terrain::from_layer(cells.0, cells.1, layer.ids(), &terrain_defs)
        .map_err(|e| e.to_string())?;
    let commands = sf_bridge::match_commands(&def, &defs)?;
    let props = load_props(&map_dir, &def, &defs, cells)?;
    let loaded = LoadedGame {
        def,
        defs,
        terrain,
        commands,
        props,
    };
    Ok((loaded, cells))
}

/// The props of the match (`sf_game::matchplay::with_props`): the file `def.props` in the map's directory, with the
/// kinds of the shipped `prop_defs.ron`; `None` when the match names no file. The error names the file.
fn load_props(
    map_dir: &Path,
    def: &MissionDef,
    defs: &UnitDefs,
    cells: (u32, u32),
) -> Result<Option<sf_sim::props::PropRules>, String> {
    let Some(name) = &def.props else {
        return Ok(None);
    };
    let path = map_dir.join(name);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read props file {}: {e}", path.display()))?;
    let at = |e: String| format!("{}: {e}", path.display());
    let file = PropsFile::from_ron(&text).map_err(|e| at(e.to_string()))?;
    sf_bridge::prop_rules(&PropDefs::embedded(), &file, defs, cells)
        .map(Some)
        .map_err(at)
}

/// The game's world after its first tick, as the sim thread receives it.
pub fn build_game_world(
    seed: u64,
    cells: (u32, u32),
    game: &GameSpec,
    loaded: &LoadedGame,
) -> Result<World, ScenarioError> {
    build_world_at_speed(seed, cells, Fx::from_raw(game.speed_raw), loaded)
}

/// The world of [`build_game_world`] before its starting objects are scheduled and its first tick is run: tick 0,
/// no entity, no command. What a save of the game is restored onto (WP13.1e-1).
pub fn build_fresh_game_world(
    seed: u64,
    cells: (u32, u32),
    game: &GameSpec,
    loaded: &LoadedGame,
) -> Result<World, ScenarioError> {
    configure(seed, cells, Fx::from_raw(game.speed_raw), loaded)
}

/// [`build_game_world`] with the walking speed given directly: the world of a match played without a scenario
/// file (`sf_headless tournament`).
pub(crate) fn build_world_at_speed(
    seed: u64,
    cells: (u32, u32),
    speed: Fx,
    loaded: &LoadedGame,
) -> Result<World, ScenarioError> {
    let mut world = configure(seed, cells, speed, loaded)?;
    // `matchplay::schedule`, then the tick `match_scene` runs before the thread starts.
    for (player, command) in &loaded.commands {
        world
            .schedule(Tick(0), *player, command.clone())
            .map_err(|e| ScenarioError::Sim(e.to_string()))?;
    }
    world.step();
    // WP10.1c: what `drive` and the game check after the first step (a named object the start commands did
    // not make is refused), because this world is stepped here and not by `drive`.
    sf_bridge::refuse_unbound_objects(&world, &sf_bridge::mission_object_names(&loaded.def))
        .map_err(ScenarioError::Sim)?;
    Ok(world)
}

/// The world of a match with every rule of the game (`playfield` and `matchplay::configure`), at tick 0, nothing
/// scheduled.
fn configure(
    seed: u64,
    cells: (u32, u32),
    speed: Fx,
    loaded: &LoadedGame,
) -> Result<World, ScenarioError> {
    let world = configure_tables(seed, cells, speed, loaded)?;
    let world = with_match_rules(world, loaded)?;
    // `matchplay::with_props`, after everything else as in the game (`runner::match_fresh`).
    let world = match &loaded.props {
        Some(props) => then(world, |w| w.with_props(props.clone()))?,
        None => world,
    };
    Ok(*world)
}

/// [`configure`] up to, not including, the match rules.
#[inline(never)]
fn configure_tables(
    seed: u64,
    cells: (u32, u32),
    speed: Fx,
    loaded: &LoadedGame,
) -> Result<Box<World>, ScenarioError> {
    let sim = |e: String| ScenarioError::Sim(e);
    let defs = &loaded.defs;
    let def = &loaded.def;
    let config = WorldConfig {
        speed,
        ..WorldConfig::new(seed).with_map_size(cells.0, cells.1)
    };
    // `playfield::make_world`. The world stays in a box while its rules go on (`super::then`, WP10.1b-fix):
    // with the steps chained by value this frame needed about 930 KiB of stack in a debug build.
    let world = Box::new(
        World::with_terrain(config, loaded.terrain.clone()).map_err(|e| sim(e.to_string()))?,
    );
    let world = then(world, |w| {
        w.with_ore(sf_bridge::ore_rules(&sf_data::ore::OreSettings::embedded()))
    })?;
    // `matchplay::configure`, in its order.
    let table = sf_bridge::unit_table(defs).map_err(sim)?;
    let world = then(world, |w| w.with_units(table))?;
    let buildings = sf_bridge::building_table(defs).map_err(sim)?;
    let world = then(world, |w| w.with_buildings(buildings))?;
    let world = then(world, |w| {
        w.with_player_factions(&sf_bridge::match_factions(def))
    })?;
    let world = then(world, |w| {
        w.with_harvest(
            sf_bridge::harvest_rules(&sf_data::harvest::HarvestSettings::embedded()),
            &sf_bridge::harvester_kinds(defs),
        )
    })?;
    let world = then(world, |w| {
        w.with_storage(&sf_bridge::storage_capacities(defs))
    })?;
    let world = then(world, |w| {
        w.with_money(
            sf_bridge::money_rules(&sf_data::money::MoneySettings::embedded()),
            &sf_bridge::match_credits(def),
        )
    })?;
    // WP9.4b-2: the income bonus of the computer seats' levels, right after the money rules
    // (`matchplay::configure`). The list is empty for every level but unfair: then this changes nothing.
    let bonus = sf_bridge::income_bonus(def, sf_data::ai_bonus::AiBonus::embedded());
    let world = then(world, |w| w.with_income_bonus(&bonus))?;
    let production = sf_bridge::production_table(defs).map_err(sim)?;
    let world = then(world, |w| {
        w.with_production(
            sf_bridge::production_rules(&sf_data::production::ProductionSettings::embedded()),
            production,
        )
    })?;
    let world = then(world, |w| {
        w.with_power(sf_bridge::power_rules(
            &sf_data::power::PowerSettings::embedded(),
        ))
    })?;
    let world = then(world, |w| {
        w.with_repair(sf_bridge::repair_rules(
            &sf_data::repair::RepairSettings::embedded(),
        ))
    })?;
    let world = then(world, |w| {
        w.with_vision(sf_bridge::vision_rules(
            &sf_data::vision::VisionSettings::embedded(),
            defs,
        ))
    })?;
    // `playfield::with_movement`.
    let costs = MovementCosts::from_defs(defs, &TerrainTypes::embedded())
        .unwrap_or_else(|_| MovementCosts::embedded());
    let settings = sf_data::sim_settings::SimSettings::embedded();
    let movement = sf_bridge::movement_table(&costs).map_err(sim)?;
    let world = then(world, |w| w.with_movement(movement))?;
    let world = then(world, |w| {
        w.with_path_budget(sf_bridge::path_budget(&settings))
    })?;
    let world = then(world, |w| {
        w.with_flowfield_threshold(sf_bridge::flowfield_threshold(&settings))
    })?;
    let world = then(world, |w| {
        w.with_collision(sf_bridge::collision_config(&settings))
    })?;
    let world = then(world, |w| {
        w.with_replan(sf_bridge::replan_config(&settings))
    })?;
    let world = then(world, |w| {
        w.with_formation(sf_bridge::formation_config(&settings))
    })?;
    // `playfield::with_combat`.
    let weapons = sf_bridge::weapon_table(defs).map_err(sim)?;
    let world = then(world, |w| w.with_weapons(weapons))?;
    let world = then(world, |w| {
        w.with_targeting(sf_bridge::targeting_config(&settings))
    })?;
    then(world, |w| {
        w.with_destruction(sf_bridge::destruction_config(&settings))
    })
}

/// `playfield::with_match`: the match rules of the mission (its goals) and, after them, its trigger rules
/// (WP10.1c). A function of its own, called after [`configure`] has returned, so that the debug frame of
/// `configure` (one slot per world it moves) does not grow: the test thread has 2 MB of stack and a world is large.
#[inline(never)]
fn with_match_rules(world: Box<World>, loaded: &LoadedGame) -> Result<Box<World>, ScenarioError> {
    let sim = |e: String| ScenarioError::Sim(e);
    let (def, defs) = (&loaded.def, &loaded.defs);
    let rules = sf_bridge::mission_rules(def, defs).map_err(sim)?;
    let world = then(world, |w| w.with_neutrals(&sf_bridge::neutral_players(def)))?;
    let world = then(world, |w| w.with_ally_alert(&sf_bridge::ally_alerts(def)))?;
    let mut world = then(world, |w| w.with_match(rules))?;
    if let Some(cover) = sf_bridge::mission_cover(def, defs).map_err(sim)? {
        world = then(world, |w| w.with_cover(cover))?;
    }
    match sf_bridge::mission_triggers(def, defs).map_err(sim)? {
        Some(triggers) => then(world, |w| w.with_triggers(triggers)),
        None => Ok(world),
    }
}
