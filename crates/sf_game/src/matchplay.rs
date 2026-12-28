//! The match (WP7.6, `sf_game --match`): milestone M1 as a game mode. The match file
//! (`assets/matches/m1.ron`, read as a [`sf_data::mission::MissionDef`], WP10.1c) names the map, the players, their credits and the
//! objects they start with; this module reads it, hands the rules of the match to the world and
//! schedules the starting objects through the command queue (nothing writes the world directly).
//!
//! The player has the sandbox's controls: build with B and the mouse, produce with the WP6.5 keys,
//! order units, attack. The opponent is **static** unless the match file gives it a computer
//! controller (WP9.1d, [`ais`]): a static one does not build, produce or attack; its units stand where they
//! are and fire back on their own (WP5.4), and its harvester mines on its own (WP7.2). What is decided
//! when is `docs/rules/match.md`.

use std::path::{Path, PathBuf};

use sf_data::mission::{Controller, MissionDef};
use sf_data::units::UnitDefs;
use sf_sim::{PlayerId, World};

use crate::ai_level::AiLevels;
use crate::{playfield, sandbox};

/// The match file `--match` starts without a name, relative to the assets directory.
pub const DEFAULT_MATCH: &str = "matches/m1.ron";

/// The match file to read: the one named on the command line, or the default under `assets`. A bare name
/// (one component, no extension: `m1_ai`) is the file of that name under `assets/matches` (WP9.1d); anything
/// else is a path as given.
pub fn file_path(named: Option<&Path>, assets: &Path) -> PathBuf {
    match named {
        None => assets.join(DEFAULT_MATCH),
        Some(path) if path.components().count() == 1 && path.extension().is_none() => {
            assets.join("matches").join(path).with_extension("ron")
        }
        Some(path) => path.to_path_buf(),
    }
}

/// Reads and checks the shape of the match file at `path`.
pub fn load(path: &Path) -> Result<MissionDef, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read match file {}: {e}", path.display()))?;
    MissionDef::from_ron(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The directory of the match's map under `assets`.
pub fn map_dir(def: &MissionDef, assets: &Path) -> PathBuf {
    assets.join("maps").join(&def.map)
}

/// Where the local player's view starts: the first object of the local player, in metres on the
/// ground, for the camera. `None` if the local player has no object (the file is checked against that
/// by [`check`]).
pub fn focus_metres(def: &MissionDef, local: PlayerId) -> Option<(f64, f64)> {
    let first = def
        .players
        .iter()
        .find(|p| p.id == local.0)?
        .objects
        .first()?;
    // A cell is 4 m (B12); the view looks at the middle of the cell.
    let metres = |c: u32| (f64::from(c) + 0.5) * f64::from(sf_math::render_bridge::METRES_PER_CELL);
    Some((metres(first.cell.0), metres(first.cell.1)))
}

/// Checks the match against what the game can play: the local player takes part, every seat has the
/// faction the sandbox's seat has (the models of a unit follow its owner), and the file fits the
/// definitions and the map (`cells`).
pub fn check(
    def: &MissionDef,
    defs: &UnitDefs,
    cells: (u32, u32),
    local: PlayerId,
) -> Result<(), String> {
    if !def.players.iter().any(|p| p.id == local.0) {
        return Err(format!(
            "the match has no player {}: the local player must take part",
            local.0
        ));
    }
    if let Some(p) = def
        .players
        .iter()
        .find(|p| p.id == local.0 && p.controller != Controller::Standard)
    {
        return Err(format!(
            "player {} is the local player and takes its orders from the keyboard: it cannot have the controller {:?}",
            p.id, p.controller
        ));
    }
    if def.players.iter().any(|p| p.id == local.0 && p.neutral) {
        return Err(format!(
            "player {} is the local player: it cannot be neutral",
            local.0
        ));
    }
    for p in &def.players {
        if sandbox::faction_of_owner(p.id) != Some(p.faction) {
            return Err(format!(
                "player {}: the game draws the models of seat {} as {:?}, the file says {:?}",
                p.id,
                p.id,
                sandbox::faction_of_owner(p.id),
                p.faction
            ));
        }
    }
    // The cursor, the map and the panel know a neutral by its seat: only the seat of the neutral
    // faction can be neutral.
    if let Some(p) = def
        .players
        .iter()
        .find(|p| p.neutral && p.faction != sf_data::units::Faction::Neutral)
    {
        return Err(format!(
            "player {} is neutral: the game shows only the seat of the faction Neutral as neutral",
            p.id
        ));
    }
    def.check(defs, cells).map_err(|e| e.to_string())?;
    // The roster is what the sidebar of this player offers, so it must be able to have it.
    let faction = def.players.iter().find(|p| p.id == local.0);
    let faction = faction.map(|p| p.faction);
    for role in &def.roster {
        let open = |f| defs.unit(role).is_some_and(|d| d.factions.contains(&f));
        if !faction.is_some_and(open) {
            return Err(format!(
                "roster: player {} is not of a side that has the role \"{role}\"",
                local.0
            ));
        }
    }
    Ok(())
}

/// `world` (made on the map of the match) with every rule a match is played by: the unit table, the
/// building rules, the economy (harvest, storage and money with the credits of the file), production,
/// movement, combat and, last, the match rules. The world has not started; [`schedule`] puts the
/// starting objects in.
pub fn configure(world: World, def: &MissionDef, defs: &UnitDefs) -> Result<World, String> {
    let table = sf_bridge::unit_table(defs).map_err(|e| format!("unit table: {e}"))?;
    let world = world
        .with_units(table)
        .map_err(|e| format!("unit table refused: {e}"))?;
    let world = playfield::with_buildings(world, defs);
    let world = playfield::with_harvest(world, defs);
    let world = playfield::with_storage(world, defs);
    let world = playfield::with_money_for(world, &sf_bridge::match_credits(def));
    // WP9.4b-2: the income bonus of the computer seats' levels (`def` has the level's profile on them already, see
    // `with_level`). Empty, so a no-op, for every level but unfair.
    let world = playfield::with_income_bonus_for(
        world,
        &sf_bridge::income_bonus(def, sf_data::ai_bonus::AiBonus::embedded()),
    );
    let world = playfield::with_production(world, defs);
    // WP6.4: the structures make and use power; a shortage slows building and production.
    let world = playfield::with_power(world);
    // WP6.6: a player can repair and sell its structures.
    let world = playfield::with_repair(world);
    // WP8.1: each player's sight is worked out (nothing reads it yet; the debug view shows it).
    let world = playfield::with_vision(world, defs);
    let world = playfield::with_movement(world, defs);
    let world = playfield::with_combat(world, defs);
    playfield::with_match(world, def, defs)
}

/// `world` with the map props the mission names (WP11.14i): the props file `def.props` in the map's directory under
/// `assets`, with the kinds of the shipped `prop_defs.ron`. A mission without a props file gives the world back as
/// it was, so every match that names none plays as before. Call it after [`configure`], before the world starts.
///
/// # Errors
///
/// A props file that cannot be read or does not fit the kinds or the map, or the simulation's refusal of the
/// props (a prop off the map, two on one cell); the text names the file.
pub fn with_props(
    world: World,
    def: &MissionDef,
    defs: &UnitDefs,
    assets: &Path,
) -> Result<World, String> {
    let Some((path, rules)) = prop_rules(def, defs, assets, world.map_size())? else {
        return Ok(world);
    };
    world
        .with_props(rules)
        .map_err(|e| format!("{}: props refused: {e}", path.display()))
}

/// The props file `def` names and its rules for a map of `cells`; `None` for a mission without one. Everything of
/// [`with_props`] that needs no world, for the map list too (WP15.1b-2).
///
/// # Errors
///
/// As [`with_props`], but for the simulation's own refusal.
pub fn prop_rules(
    def: &MissionDef,
    defs: &UnitDefs,
    assets: &Path,
    cells: (u32, u32),
) -> Result<Option<(PathBuf, sf_sim::props::PropRules)>, String> {
    let Some(name) = &def.props else {
        return Ok(None);
    };
    let path = map_dir(def, assets).join(name);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read props file {}: {e}", path.display()))?;
    let file = sf_data::props::PropsFile::from_ron(&text)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let rules = sf_bridge::prop_rules(&sf_data::props::PropDefs::embedded(), &file, defs, cells)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some((path, rules)))
}

/// What the map's props file says of the picture alone: the simulation is not told of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dressing {
    pub ploughed: Vec<sf_data::props::Ploughed>,
    pub ditches: Vec<sf_data::props::Patch>,
    pub scrub: Vec<sf_data::props::Patch>,
    pub ruins: Vec<sf_data::props::Patch>,
}

/// The ploughed plots of the match's props file (WP11.14g), for the picture; none without a file. A file that is wrong has
/// already stopped the match in [`with_props`].
pub fn dressing(def: &MissionDef, assets: &Path) -> Dressing {
    let Some(name) = &def.props else {
        return Dressing::default();
    };
    std::fs::read_to_string(map_dir(def, assets).join(name))
        .ok()
        .and_then(|text| sf_data::props::PropsFile::from_ron(&text).ok())
        .map_or_else(Dressing::default, |file| Dressing {
            ploughed: file.ploughed,
            ditches: file.ditches,
            scrub: file.scrub,
            ruins: file.ruins,
        })
}

/// The computer opponents of the match (WP9.1d), ascending by player id: one `sf_ai::Ai` for every player
/// whose controller is `Ai`, made by the loader `sf_headless` uses for the AIs of a scenario too
/// (`sf_ai::match_ais`, WP9.5a, which uses `sf_ai::make_ai`: the profile text is checked, resolved for the player's faction against the unit
/// definitions, and every AI is told the start sites of the match). The profile is read from `<assets>/ai/<profile>.ron`; a profile that is not there, or does not fit, is an
/// error that names the player and the profile. The random seed of an AI is the match's `seed`.
pub fn ais(def: &MissionDef, defs: &UnitDefs, assets: &Path) -> Result<Vec<sf_ai::Ai>, String> {
    ais_reading(def, defs, &|profile| read_profile(assets, profile))
}

/// The text of the profile `assets/ai/<profile>.ron`.
fn read_profile(assets: &Path, profile: &str) -> Result<String, String> {
    let file = assets.join("ai").join(format!("{profile}.ron"));
    std::fs::read_to_string(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))
}

/// [`ais`] with the profile text read by `read` (the tests ask which profiles were wanted).
fn ais_reading(
    def: &MissionDef,
    defs: &UnitDefs,
    read: &dyn Fn(&str) -> Result<String, String>,
) -> Result<Vec<sf_ai::Ai>, String> {
    sf_ai::match_ais(def, defs, def.seed, read)
}

/// `def` with every computer seat playing the shipped level `level` (WP9.4c, `--ai <level>` and the start
/// menu's level) instead of the profile the match file names; the seats that are not computers are as they
/// were. `level` must be one of [`AiLevels`], else the message names the shipped ones and nothing starts.
/// Only the profile name changes: the match file, its seed and its objects are the same, so the world is the
/// one the file makes and the level's own numbers are the whole difference.
pub fn with_level(def: &MissionDef, level: &str) -> Result<MissionDef, String> {
    // WP12.8-9: a campaign mission's level travels where the AI level of a match does.
    if let Some(difficulty) = sf_bridge::Difficulty::from_tag(level) {
        return Ok(sf_bridge::with_difficulty(def, difficulty));
    }
    let levels = AiLevels::embedded();
    let Some(level) = levels.find(level) else {
        return Err(format!(
            "unknown AI level \"{level}\": the shipped levels are {}",
            levels.list_text()
        ));
    };
    let mut def = def.clone();
    for p in &mut def.players {
        if let Controller::Ai { profile } = &mut p.controller {
            *profile = level.to_owned();
        }
    }
    Ok(def)
}

/// [`ais`] for a match played at `level` (`None`: the profiles the match file names).
pub fn ais_at_level(
    def: &MissionDef,
    level: Option<&str>,
    defs: &UnitDefs,
    assets: &Path,
) -> Result<Vec<sf_ai::Ai>, String> {
    match level {
        None => ais(def, defs, assets),
        Some(level) => ais(&with_level(def, level)?, defs, assets),
    }
}

/// What [`schedule`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// Commands scheduled: one per starting object.
    pub objects: u32,
}

/// Schedules the starting objects of the match for the tick about to run.
pub fn schedule(world: &mut World, def: &MissionDef, defs: &UnitDefs) -> Result<Start, String> {
    let commands = sf_bridge::match_commands(def, defs)?;
    let objects = commands.len() as u32;
    for (player, command) in commands {
        world
            .schedule(world.tick(), player, command)
            .map_err(|e| format!("cannot schedule a starting object: {e}"))?;
    }
    Ok(Start { objects })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_data::map::Map;
    use sf_sim::{Verdict, WorldConfig};

    pub(super) fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    fn m1() -> (MissionDef, UnitDefs, Map) {
        let def = load(&file_path(None, &assets())).unwrap();
        let map = Map::load(&map_dir(&def, &assets())).unwrap();
        (def, UnitDefs::embedded(), map)
    }

    fn world(def: &MissionDef, defs: &UnitDefs, map: &Map) -> World {
        let cells = map.size_in_cells();
        let world = playfield::make_world(
            WorldConfig::new(def.seed).with_map_size(cells.0, cells.1),
            map,
        )
        .unwrap();
        configure(world, def, defs).unwrap()
    }

    /// The first map with a third, neutral player: a technician beside a rifleman of player 0, and a
    /// trigger that counts its death.
    const WITH_CIVILIAN: &str = r#"(name: "civ", map: "m1", seed: 3, players: [
        (id: 0, faction: Meridian, credits: 0, objects: [
            (role: "construction_center", cell: (12, 68)),
            (role: "rifleman", cell: (20, 66), name: Some("guard"))]),
        (id: 1, faction: Veyran, credits: 0, objects: [(role: "construction_center", cell: (72, 14))]),
        (id: 2, faction: Neutral, neutral: true, credits: 0, objects: [
            (role: "technician", cell: (22, 66), name: Some("tech"))])],
        variables: [(name: "civilians_killed", start: 0)],
        triggers: [(name: "civilian", lifetime: Once, events: [Destroyed(object: "tech")],
            actions: [AddVariable(variable: "civilians_killed", amount: 1)])])"#;

    /// WP12.9-7: the game's own world hides a scout that stands in the cover of the mission, and only with the
    /// cover of the file.
    #[test]
    fn the_games_world_hides_a_scout_in_the_cover_of_the_mission() {
        use crate::selection::Selection;
        use crate::selection_panel::{self, Panel};
        use crate::sim_snapshot::SimSnapshot;
        let path = assets().join("missions/f1_m02.ron");
        let mut def = load(&path).unwrap();
        let map = Map::load(&map_dir(&def, &assets())).unwrap();
        let defs = UnitDefs::embedded();
        // The first scout of the player starts in the west scrub patch.
        let scout = def.players[0].objects.iter_mut();
        let mut scout = scout.filter(|o| o.role == "scout");
        scout.next().unwrap().cell = (15, 28);
        let named = sf_bridge::mission_object_names(&def);
        let at = named.iter().position(|n| n == "scout_1").unwrap();
        for (cover, hides) in [(def.cover.clone(), true), (Vec::new(), false)] {
            def.cover = cover;
            let mut world = world(&def, &defs, &map);
            schedule(&mut world, &def, &defs).unwrap();
            world.step();
            world.step();
            let scout = world.trigger_object(at).unwrap();
            assert_eq!(world.is_hidden(scout), hides);
            // And the panel of the selected scout says so.
            let snap = SimSnapshot::capture(&world);
            let mut selection = Selection::new(PlayerId(0));
            selection.click(&snap, Some(scout), false);
            let words = &crate::hud_layout::shipped_look().words;
            let panel =
                selection_panel::build(&snap, &selection, words, &|_| String::new(), &|_| None);
            let Some(Panel::One(one)) = panel else {
                panic!("one unit");
            };
            let word = if hides { "hidden" } else { "idle" };
            assert_eq!(one.state.as_deref(), Some(word));
        }
    }

    #[test]
    fn a_civilian_is_left_alone_until_told_to_shoot_and_its_death_is_counted() {
        let mut def = MissionDef::from_ron(WITH_CIVILIAN).unwrap();
        def.players[1].alert_allies = 4;
        let (_, defs, map) = m1();
        check(&def, &defs, map.size_in_cells(), PlayerId(0)).unwrap();
        let mut world = world(&def, &defs, &map);
        assert_eq!(world.neutral_players(), &[PlayerId(2)]);
        assert_eq!(world.ally_alerts(), &[(PlayerId(1), 4)]);
        assert_eq!(world.match_players(), &[PlayerId(0), PlayerId(1)]);
        schedule(&mut world, &def, &defs).unwrap();
        for _ in 0..100 {
            world.step();
        }
        let (guard, tech) = (
            world.trigger_object(0).unwrap(),
            world.trigger_object(1).unwrap(),
        );
        assert_eq!(
            world.hp_of(tech),
            Some(25),
            "the guard shot a civilian by itself"
        );
        assert_eq!(world.trigger_variables(), [0]);
        let attack = sf_sim::Command::Order {
            ids: vec![guard],
            order: sf_sim::Order::Attack(tech),
            queued: false,
        };
        world.schedule(world.tick(), PlayerId(0), attack).unwrap();
        for _ in 0..200 {
            world.step();
        }
        assert!(world.get(tech).is_none(), "an attack order kills it");
        assert_eq!(world.trigger_variables(), [1]);
        assert_eq!(world.match_result(), None, "a civilian decides nothing");
    }

    #[test]
    fn only_the_neutral_seat_can_be_neutral_in_the_game() {
        // Player 1 (Veyran) is made neutral, with a third player so two others are left.
        let text = WITH_CIVILIAN
            .replace(
                "id: 1, faction: Veyran,",
                "id: 1, faction: Veyran, neutral: true,",
            )
            .replace("faction: Neutral, neutral: true,", "faction: Veyran,")
            .replace("\"technician\"", "\"rifleman\"");
        let def = MissionDef::from_ron(&text).unwrap();
        let (_, defs, map) = m1();
        let cells = map.size_in_cells();
        // Seat 2 is refused for its faction first, so take it out of the way.
        let mut def = def;
        def.players.retain(|p| p.id != 2);
        let e = check(&def, &defs, cells, PlayerId(0)).unwrap_err();
        assert!(e.contains("faction Neutral as neutral"), "{e}");
    }

    #[test]
    fn the_local_player_cannot_be_neutral() {
        let text = WITH_CIVILIAN.replace(
            "id: 0, faction: Meridian,",
            "id: 0, faction: Meridian, neutral: true,",
        );
        let text = text.replace(
            "id: 2, faction: Neutral, neutral: true,",
            "id: 2, faction: Neutral,",
        );
        // Two players that are not neutral are still needed, so player 2 stands in as one.
        let text = text.replace("id: 2, faction: Neutral,", "id: 2, faction: Veyran,");
        let text = text.replace("\"technician\"", "\"rifleman\"");
        let def = MissionDef::from_ron(&text).unwrap();
        let (_, defs, map) = m1();
        let e = check(&def, &defs, map.size_in_cells(), PlayerId(0)).unwrap_err();
        assert!(e.contains("cannot be neutral"), "{e}");
    }

    #[test]
    fn the_default_is_the_first_match_under_assets() {
        let path = file_path(None, Path::new("assets"));
        assert_eq!(path, Path::new("assets").join("matches/m1.ron"));
        assert_eq!(DEFAULT_MATCH, "matches/m1.ron");
        let named = file_path(Some(Path::new("x/y.ron")), Path::new("assets"));
        assert_eq!(named, Path::new("x/y.ron"));
        // The file on disk is the one compiled in.
        assert_eq!(
            load(&file_path(None, &assets())).unwrap(),
            MissionDef::embedded()
        );
    }

    #[test]
    fn a_bare_name_is_a_match_under_assets_matches_and_anything_else_a_path() {
        let assets = Path::new("assets");
        let at = |name: &str| file_path(Some(Path::new(name)), assets);
        assert_eq!(at("m1_ai"), Path::new("assets/matches/m1_ai.ron"));
        assert_eq!(at("m1.ron"), Path::new("m1.ron"));
        assert_eq!(at("x/m1_ai"), Path::new("x/m1_ai"));
        // The shipped file the bare name finds loads and has the AI.
        let def = load(&file_path(
            Some(Path::new("m1_ai")),
            &super::tests::assets(),
        ))
        .unwrap();
        assert_eq!(def, MissionDef::embedded_ai());
    }

    #[test]
    fn the_local_player_cannot_be_an_ai() {
        let (def, defs, map) = m1();
        let mut ai = MissionDef::embedded_ai();
        check(&ai, &defs, map.size_in_cells(), PlayerId(0)).unwrap();
        ai.players[0].controller = Controller::Ai {
            profile: "normal".to_string(),
        };
        let e = check(&ai, &defs, map.size_in_cells(), PlayerId(0)).unwrap_err();
        assert!(e.contains("player 0") && e.contains("local player"), "{e}");
        // The default match is untouched by the rule.
        check(&def, &defs, map.size_in_cells(), PlayerId(0)).unwrap();
    }

    #[test]
    fn the_ais_come_from_the_controllers_and_a_missing_profile_is_named() {
        let (def, defs, _) = m1();
        // Standard players only: no AI.
        assert!(ais(&def, &defs, &assets()).unwrap().is_empty());
        let ai = MissionDef::embedded_ai();
        let made = ais(&ai, &defs, &assets()).unwrap();
        assert_eq!(made.len(), 1);
        assert_eq!(made[0].player(), PlayerId(1));
        // A profile that is not under assets/ai: the error names the player and the profile.
        let mut other = ai.clone();
        other.players[1].controller = Controller::Ai {
            profile: "nonesuch".to_string(),
        };
        let e = ais(&other, &defs, &assets()).unwrap_err();
        assert!(e.contains("player 1") && e.contains("nonesuch"), "{e}");
    }

    /// WP9.5a: `m1_duel` has the computer on both seats and is for `sf_headless tournament` only: the game
    /// refuses it, because the local player takes its orders from the keyboard.
    #[test]
    fn the_game_refuses_the_duel_match_and_the_ais_make_both_seats() {
        let duel = load(&file_path(Some(Path::new("m1_duel")), &assets())).unwrap();
        let defs = UnitDefs::embedded();
        let map = Map::load(&map_dir(&duel, &assets())).unwrap();
        let e = check(&duel, &defs, map.size_in_cells(), PlayerId(0)).unwrap_err();
        assert!(e.contains("player 0") && e.contains("local player"), "{e}");
        let made = ais(&duel, &defs, &assets()).unwrap();
        assert_eq!(
            made.iter().map(|a| a.player().0).collect::<Vec<_>>(),
            [0, 1]
        );
    }

    /// WP9.4c: a chosen level puts its shipped profile on every computer seat, for each of the three levels
    /// (the profile files are asked for by name, and the AIs made from them differ); the seats that are not
    /// computers and everything else in the file stay; without a level the match file's profile stays.
    #[test]
    fn a_chosen_level_is_the_profile_of_every_computer_seat() {
        let defs = UnitDefs::embedded();
        let profile_of = |def: &MissionDef| -> Vec<(u8, Option<String>)> {
            def.players
                .iter()
                .map(|p| match &p.controller {
                    Controller::Ai { profile } => (p.id, Some(profile.clone())),
                    Controller::Standard => (p.id, None),
                })
                .collect()
        };
        let ai = MissionDef::embedded_ai();
        // Without a level the file's own profile stays.
        assert_eq!(profile_of(&ai), [(0, None), (1, Some("normal".to_owned()))]);
        let asked = std::cell::RefCell::new(Vec::new());
        let reading = |def: &MissionDef| {
            asked.borrow_mut().clear();
            ais_reading(def, &defs, &|name| {
                asked.borrow_mut().push(name.to_owned());
                read_profile(&assets(), name)
            })
            .unwrap()
        };
        reading(&ai);
        assert_eq!(*asked.borrow(), ["normal"]);
        let mut digests = Vec::new();
        for level in &AiLevels::embedded().levels {
            let at = with_level(&ai, level).unwrap();
            assert_eq!(
                profile_of(&at),
                [(0, None), (1, Some(level.clone()))],
                "{level}"
            );
            // Only the profile name differs from the file.
            let mut back = at.clone();
            if let Controller::Ai { profile } = &mut back.players[1].controller {
                "normal".clone_into(profile);
            }
            assert_eq!(back, ai, "{level}");
            // The loader reads that level's file for the seat, and the AI made is the level's.
            let made = reading(&at);
            assert_eq!(
                asked.borrow().as_slice(),
                std::slice::from_ref(level),
                "{level}"
            );
            assert_eq!(made.len(), 1);
            digests.push(made[0].digest());
            // `ais_at_level` is the same path.
            let direct = ais_at_level(&ai, Some(level), &defs, &assets()).unwrap();
            assert_eq!(direct[0].digest(), made[0].digest(), "{level}");
        }
        // Easy, normal, hard and unfair are four different AIs (unfair is hard's numbers under its own name).
        assert_eq!(digests.len(), 4);
        let mut distinct = digests.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), 4, "{digests:?}");
        // `normal` as a level is the file's own profile.
        let plain = ais_at_level(&ai, None, &defs, &assets()).unwrap();
        assert_eq!(plain[0].digest(), digests[1]);
        // Both seats of the duel take the level.
        let duel = load(&file_path(Some(Path::new("m1_duel")), &assets())).unwrap();
        let hard = with_level(&duel, "hard").unwrap();
        assert_eq!(
            profile_of(&hard),
            [(0, Some("hard".to_owned())), (1, Some("hard".to_owned()))]
        );
        // A match with no computer seat is unchanged.
        let m1 = MissionDef::embedded();
        assert_eq!(with_level(&m1, "hard").unwrap(), m1);
        // An unknown level is refused and names the shipped ones.
        let e = with_level(&ai, "brutal").unwrap_err();
        assert!(
            e.contains("brutal") && e.contains("easy, normal, hard, unfair"),
            "{e}"
        );
        assert!(ais_at_level(&ai, Some("brutal"), &defs, &assets()).is_err());
    }

    /// WP9.5a: the tournament plays at the walking speed of the game; its constant is the game's own.
    #[test]
    fn the_tournament_speed_is_the_games_walking_speed() {
        assert_eq!(
            sf_headless::tournament::GAME_SPEED_RAW,
            crate::bench_scene::DEMO_SPEED.raw()
        );
    }

    #[test]
    fn the_match_seed_reaches_the_ai_and_a_profile_without_the_faction_is_refused() {
        let (_, defs, _) = m1();
        let digest = |seed: u64| {
            let mut def = MissionDef::embedded_ai();
            def.seed = seed;
            ais(&def, &defs, &assets()).unwrap()[0].digest()
        };
        // The random stream is part of the AI's digest: the seed of the file is the AI's seed.
        assert_eq!(digest(7), digest(7));
        assert_ne!(digest(7), digest(8));
        // Two AI players listed in descending order come out ascending.
        let mut two = MissionDef::embedded_ai();
        two.players[0].controller = Controller::Ai {
            profile: "normal".to_string(),
        };
        two.players.reverse();
        let made = ais(&two, &defs, &assets()).unwrap();
        assert_eq!(
            made.iter().map(|a| a.player().0).collect::<Vec<_>>(),
            [0, 1]
        );
        // A profile file with a section for Meridian only, for the Veyran player: refused, naming both.
        // A Windows checkout has CRLF line ends; the cut below looks for LF.
        let normal = std::fs::read_to_string(assets().join("ai/normal.ron"))
            .unwrap()
            .replace("\r\n", "\n");
        let cut = normal
            .find("        (\n            faction: Veyran")
            .unwrap();
        let end = normal.rfind("    ],\n)").unwrap();
        let only_meridian = format!("{}{}", &normal[..cut], &normal[end..]);
        let dir = std::env::temp_dir().join(format!("sf_matchplay_faction_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("ai")).unwrap();
        std::fs::write(dir.join("ai/only_meridian.ron"), only_meridian).unwrap();
        let mut def = MissionDef::embedded_ai();
        def.players[1].controller = Controller::Ai {
            profile: "only_meridian".to_string(),
        };
        let e = ais(&def, &defs, &dir).unwrap_err();
        std::fs::remove_dir_all(&dir).ok();
        assert!(
            e.contains("player 1")
                && e.contains("only_meridian")
                && e.contains("no section for Veyran"),
            "{e}"
        );
    }

    #[test]
    fn the_camera_opens_on_the_first_object_of_the_local_player() {
        let (def, ..) = m1();
        // The construction centre on cell (12, 68): the middle of the cell, 4 m to a cell.
        assert_eq!(focus_metres(&def, PlayerId(0)), Some((50.0, 274.0)));
        // The opponent's first object, the power plant on (76, 20).
        assert_eq!(focus_metres(&def, PlayerId(1)), Some((306.0, 82.0)));
        assert_eq!(focus_metres(&def, PlayerId(7)), None);
    }

    #[test]
    fn the_shipped_match_is_playable_and_the_world_takes_every_starting_object() {
        let (def, defs, map) = m1();
        check(&def, &defs, map.size_in_cells(), PlayerId(0)).unwrap();
        let mut w = world(&def, &defs, &map);
        assert_eq!(w.match_players(), &[PlayerId(0), PlayerId(1)]);
        let start = schedule(&mut w, &def, &defs).unwrap();
        assert_eq!(start.objects, 12);
        let report = w.step();
        assert_eq!(report.commands_ignored, 0);
        assert_eq!(report.commands_executed, 12);
        // The credits of the file, not of money.ron (1000 each).
        assert_eq!(w.credits(PlayerId(0)), 4000);
        assert_eq!(w.credits(PlayerId(1)), 0);
        // The match has begun and nobody has lost.
        assert!(w.match_begun());
        assert_eq!(w.match_result(), None);
    }

    #[test]
    fn the_match_is_won_in_the_world_the_game_makes() {
        // WP7.7: removing everything of the opponent but its construction centre (slot 11) decides
        // nothing; removing the centre does, in the tick it went.
        let (def, defs, map) = m1();
        let mut w = world(&def, &defs, &map);
        schedule(&mut w, &def, &defs).unwrap();
        w.step();
        let tick = w.tick();
        for slot in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] {
            let id = sf_sim::EntityId::new(slot, 0);
            w.schedule(tick, PlayerId(0), sf_sim::Command::Despawn { id })
                .unwrap();
        }
        w.step();
        assert_eq!(w.match_result(), None, "the centre still stands");
        let tick = w.tick();
        let centre = sf_sim::EntityId::new(11, 0);
        w.schedule(tick, PlayerId(0), sf_sim::Command::Despawn { id: centre })
            .unwrap();
        // Before: nothing in the snapshot the HUD reads; after: the result of the world.
        assert_eq!(
            crate::sim_snapshot::SimSnapshot::capture(&w).match_result(),
            None
        );
        w.step();
        let result = w.match_result().expect("decided");
        assert_eq!(result.tick, tick);
        assert_eq!(result.verdict, Verdict::Won(PlayerId(0)));
        assert_eq!(
            crate::sim_snapshot::SimSnapshot::capture(&w).match_result(),
            Some(result)
        );
    }

    #[test]
    fn a_structure_still_going_up_does_not_keep_its_owner_in_the_match() {
        // The human builds a power plant next to its construction centre; while it goes up the centre
        // is lost: the plant under construction is not something that stands, so the human is
        // defeated, and the opponent wins in that tick.
        let (def, defs, map) = m1();
        let mut w = world(&def, &defs, &map);
        schedule(&mut w, &def, &defs).unwrap();
        w.step();
        let tick = w.tick();
        let plant = sf_sim::Kind(defs.kind_of("power_plant").unwrap());
        w.schedule(
            tick,
            PlayerId(0),
            sf_sim::Command::BuildStructure {
                kind: plant,
                cell: sf_sim::Cell::new(8, 62),
            },
        )
        .unwrap();
        w.step();
        assert_eq!(w.under_construction(), 1, "the plant goes up");
        assert_eq!(w.match_result(), None, "the centre stands");
        let tick = w.tick();
        let centre = sf_sim::EntityId::new(0, 0);
        w.schedule(tick, PlayerId(0), sf_sim::Command::Despawn { id: centre })
            .unwrap();
        w.step();
        assert_eq!(w.under_construction(), 1, "the plant is still going up");
        assert_eq!(w.defeat_tick(PlayerId(0)), Some(tick));
        assert_eq!(
            w.match_result().map(|r| r.verdict),
            Some(Verdict::Won(PlayerId(1)))
        );
    }

    #[test]
    fn a_match_the_game_cannot_play_is_refused_with_the_reason() {
        let (def, defs, map) = m1();
        let cells = map.size_in_cells();
        // The local player must take part.
        let mut other = def.clone();
        other.players[0].id = 4;
        assert!(
            check(&other, &defs, cells, PlayerId(0))
                .unwrap_err()
                .contains("no player 0")
        );
        // The models follow the seat: seat 1 is drawn as Veyran.
        let mut swapped = def.clone();
        swapped.players[1].faction = sf_data::units::Faction::Meridian;
        let e = check(&swapped, &defs, cells, PlayerId(0)).unwrap_err();
        assert!(e.contains("player 1") && e.contains("Meridian"), "{e}");
        // A file that does not fit the map is the data's error.
        assert!(check(&def, &defs, (40, 40), PlayerId(0)).is_err());
        // A file that is not there.
        assert!(
            load(Path::new("no/such/match.ron"))
                .unwrap_err()
                .contains("cannot read")
        );
    }
}
