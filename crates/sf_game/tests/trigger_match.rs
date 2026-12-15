//! A match with mission triggers in the game (WP10.1c, `docs/rules/mission.md`, `triggers.md`, `save.md`).
//!
//! The game builds its world from the mission the match file is read as: its goals and, after the match
//! rules, its trigger rules (`matchplay::configure` -> `playfield::with_match`). Every test goes through the
//! production builders (`playfield::make_world`, `matchplay::configure`, `matchplay::schedule`, one step) and
//! the real `SimHandle` with manual pacing, as `save_sim_thread.rs` and `replay_exact.rs` do.
//!
//! Two missions: `trigger_hold` (shipped under `assets/scenarios`, `Once Time(600) -> Win(0)`) for the clock,
//! and `fixtures/trigger_count.ron`, whose variable changes in every tick, for the state a save must hold.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sf_data::map::Map;
use sf_data::units::UnitDefs;
use sf_game::sim_thread::{Feed, ReplayVerdict, SaveParts, SimConfig, SimExit, SimHandle};
use sf_game::{bench_scene, matchplay, playfield, record};
use sf_headless::run::{RunOptions, run_observed};
use sf_headless::savefile::{self, Header, Identity, LoggedCommand, SaveKind};
use sf_headless::scenario::Scenario;
use sf_math::{Fx, Vec2};
use sf_sim::{Command, EntityId, MatchResult, Order, PlayerId, Tick, Verdict, World};

const WAIT: Duration = Duration::from_secs(120);
const P0: PlayerId = PlayerId(0);

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// `trigger_hold`: a clock trigger, `Time(600) -> Win(0)`.
fn hold() -> PathBuf {
    assets().join("scenarios/trigger_hold_defs/mission.ron")
}

/// `trigger_count`: a counter that changes in every tick and wins at 400.
fn count() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trigger_count.ron")
}

/// The world of `file` before its starting objects and its first tick: what a load builds.
fn fresh(file: &Path) -> (World, (u32, u32)) {
    let assets = assets();
    let def = matchplay::load(file).unwrap();
    let map = Map::load(&matchplay::map_dir(&def, &assets)).unwrap();
    let cells = map.size_in_cells();
    let defs = UnitDefs::load(&assets.join("config"), &assets).unwrap();
    let world = playfield::make_world(bench_scene::world_config(cells), &map).unwrap();
    (matchplay::configure(world, &def, &defs).unwrap(), cells)
}

/// What `runner::match_scene` hands the sim thread: the fresh world with the starting objects and one tick run.
fn game(file: &Path) -> (World, (u32, u32)) {
    let assets = assets();
    let def = matchplay::load(file).unwrap();
    let defs = UnitDefs::load(&assets.join("config"), &assets).unwrap();
    let (mut world, cells) = fresh(file);
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    world.step();
    (world, cells)
}

fn config() -> SimConfig {
    SimConfig {
        saves: true,
        record_commands: true,
        ..SimConfig::manual()
    }
}

fn spawn(file: &Path) -> SimHandle {
    SimHandle::spawn(game(file).0, config()).unwrap()
}

/// Steps until the world has run `tick` ticks.
fn step_to(sim: &SimHandle, tick: u64) {
    let now = sim.latest().tick().0;
    assert!(now <= tick, "at {now}, asked for {tick}");
    if now < tick {
        sim.advance(u32::try_from(tick - now).unwrap());
        sim.wait_for_tick(Tick(tick), WAIT).expect("the ticks ran");
    }
}

fn identity(file: &Path, world: &World) -> Identity {
    let name = record::match_path_text(file, &assets());
    Identity::of(SaveKind::Match, &name, None, 0, world)
}

fn file_of(file: &Path, parts: &SaveParts) -> Vec<u8> {
    let (world, _) = fresh(file);
    savefile::write_bytes(
        &identity(file, &world),
        parts.rules_digest,
        parts.tick,
        parts.checksum,
        &parts.world,
        &parts.ais,
        &parts.log,
        &[],
    )
    .unwrap()
}

/// The ticks in `from..to` after which the checksums of `a` and `b` differ, or are missing.
fn differing(a: &SimExit, b: &SimExit, from: u64, to: u64) -> Vec<u64> {
    (from..to)
        .filter(|&t| {
            let (x, y) = (a.checksum_after(Tick(t)), b.checksum_after(Tick(t)));
            x.is_none() || x != y
        })
        .collect()
}

// --- The clock -----------------------------------------------------------------------------------------------

/// The game builds its world with the trigger rules of the mission: `trigger_hold` has no result after 600 ticks run,
/// and in the step of tick 600 (the 601st) the clock trigger makes player 0 the winner with player 1's construction centre standing. A world
/// without `with_triggers` (the game before WP10.1c) would play on without a result.
#[test]
fn the_game_wins_a_trigger_mission_by_its_clock_at_tick_600() {
    let mut sim = spawn(&hold());
    // `MatchResult::tick` is the tick the deciding step ran in: the step that brings the world to 601 ticks run.
    step_to(&sim, 600);
    assert_eq!(sim.latest().match_result(), None);
    step_to(&sim, 601);
    assert_eq!(
        sim.latest().match_result(),
        Some(MatchResult {
            tick: Tick(600),
            verdict: Verdict::Won(P0),
        })
    );
    assert!(!sim.stop().panicked);
}

/// The goals of the mission are the game's goals: `goal_roles` starts player 1 without a construction centre, so
/// under the default goals the match never begins and never has a result (`goal_roles.rs` in `sf_headless` pins
/// that); with the mission's goal (no power plant and no barracks stands) it ends when the six light tanks of
/// player 0, sent into the base, have destroyed them.
#[test]
fn the_game_plays_a_mission_with_its_own_goals_not_the_default_ones() {
    let file = assets().join("scenarios/goal_roles_defs/mission.ron");
    let (mut world, _) = game(&file);
    let target = Vec2::new(Fx::from_int(78) + Fx::HALF, Fx::from_int(18) + Fx::HALF);
    let tanks = (1..=6).map(|slot| EntityId::new(slot, 0)).collect();
    let attack = Command::Order {
        ids: tanks,
        order: Order::AttackMove(target),
        queued: false,
    };
    world.schedule(world.tick(), P0, attack).unwrap();
    for _ in 0..3000 {
        world.step();
        if world.match_result().is_some() {
            break;
        }
    }
    let result = world.match_result().expect("player 1's goal is met");
    assert_eq!(result.verdict, Verdict::Won(P0));
    assert_eq!(world.defeats().len(), 1);
    assert_eq!(world.defeats()[0].0, PlayerId(1));
}

// --- The state a save holds ----------------------------------------------------------------------------------

/// The uninterrupted game: `(the tick the match is decided in, the exit with every checksum)`.
fn straight(end: u64) -> (MatchResult, SimExit) {
    let mut sim = spawn(&count());
    step_to(&sim, end);
    let result = sim.latest().match_result().expect("decided by `end`");
    let exit = sim.stop().clone();
    assert!(!exit.panicked);
    (result, exit)
}

/// The result tick of `trigger_count` in the game: the counter reaches 400 and the win trigger, which comes first
/// in the file, sees it in the next tick. Pinned as a literal.
const COUNT_WON: u64 = 401;

/// A save in the middle of a trigger mission, loaded into a new thread that plays on, is decided in the same tick
/// as the game that was not interrupted, with the same checksum after every tick: the state of the triggers (the
/// variable, the fired counts) is in the save and comes back. A save that left the trigger section out would
/// restart the counter at 0 and decide the match 250 ticks late.
#[test]
fn a_save_in_a_trigger_mission_restores_its_trigger_state_and_ends_in_the_same_tick() {
    let file = count();
    let end = 450;
    let (result, straight) = straight(end);
    assert_eq!(
        result,
        MatchResult {
            tick: Tick(COUNT_WON),
            verdict: Verdict::Won(P0),
        }
    );
    // The save is taken before the result: after 250 ticks run the counter has counted 249 (measured; the first step of the game runs before the count starts).
    let at = 250;
    let mut sim = spawn(&file);
    step_to(&sim, at);
    assert_eq!(sim.latest().match_result(), None);
    let parts = sim.save(WAIT).unwrap();
    assert_eq!(parts.tick, Tick(at));
    sim.stop();

    let bytes = file_of(&file, &parts);
    let (world, _) = fresh(&file);
    let loaded = savefile::load(&bytes, &identity(&file, &world), world, Vec::new()).unwrap();
    assert_eq!(loaded.world.tick(), Tick(at));
    // The restored world has the counter where the save left it, not at its start value.
    assert_eq!(loaded.world.trigger_variables(), &[249]);
    assert_eq!(loaded.world.trigger_fired(0), Some(0));
    assert_eq!(loaded.world.trigger_fired(1), Some(249));

    let mut back =
        SimHandle::spawn_restored(loaded.world, config(), loaded.ais, loaded.log).unwrap();
    step_to(&back, end);
    assert_eq!(
        back.latest().match_result(),
        Some(result),
        "decided in the same tick as the game that was not interrupted"
    );
    let exit = back.stop().clone();
    assert_eq!(exit.checksums_start, Tick(at));
    let wrong = differing(&exit, &straight, at, end);
    assert!(
        wrong.is_empty(),
        "{} ticks differ, the first {:?}",
        wrong.len(),
        wrong.first()
    );
}

// --- The replay ----------------------------------------------------------------------------------------------

fn read(file: &Path, bytes: &[u8]) -> (Header, Vec<LoggedCommand>) {
    let (world, _) = fresh(file);
    savefile::read_log(bytes, &identity(file, &world), world.rules_digest()).unwrap()
}

/// A save of a trigger mission replays on a second thread, built the way the game builds one for `--replay` and
/// "Watch last game" (the same `matchplay::configure`), to the checksum of the save, and every tick of the
/// replay has the checksum of the game that was played: the replay rebuilt the same rules, triggers included.
#[test]
fn a_replay_of_a_trigger_mission_gives_the_same_checksum() {
    let file = count();
    // After the win (tick 401): the replay has to decide the match in the same tick as the game did.
    let at = 450;
    let mut sim = spawn(&file);
    step_to(&sim, at);
    let parts = sim.save(WAIT).unwrap();
    let result = sim.latest().match_result();
    assert_eq!(
        result.map(|r| r.tick),
        Some(Tick(COUNT_WON)),
        "the game is decided before the save"
    );
    step_to(&sim, at + 20);
    let played = sim.stop().clone();

    let bytes = file_of(&file, &parts);
    let (header, log) = read(&file, &bytes);
    assert_eq!(header.tick, Tick(at));
    let feed = Feed {
        log,
        end: header.tick,
        expect: Some(header.checksum),
    };
    let (world, _) = game(&file);
    let mut replay = SimHandle::spawn_with_ais(
        world,
        SimConfig {
            feed: Some(feed),
            ..config()
        },
        Vec::new(),
    )
    .unwrap();
    step_to(&replay, at);
    assert_eq!(replay.replay_verdict(), Some(ReplayVerdict::Proven));
    assert_eq!(
        replay.latest().match_result(),
        result,
        "the replay is decided as the game was"
    );
    let exit = replay.stop().clone();
    assert!(differing(&exit, &played, 0, at).is_empty());
    assert_eq!(parts.checksum, header.checksum);
}

// --- The record ----------------------------------------------------------------------------------------------

/// A recorded game of a trigger mission (`--record`) is a scenario with a `game` block that `sf_headless` runs:
/// the headless world has the trigger rules too, so every tick has the checksum of the game and the result is the
/// game's, at the same tick.
#[test]
fn a_recorded_trigger_mission_replays_headless_to_the_same_checksum_at_every_tick() {
    let file = count();
    let ticks = 450;
    let (result, exit) = straight(ticks);
    let def = matchplay::load(&file).unwrap();
    let cells = Map::load(&matchplay::map_dir(&def, &assets()))
        .unwrap()
        .size_in_cells();
    let (text, _) = record::render(&exit, cells, &assets(), &file).unwrap();
    let dir = std::env::temp_dir().join(format!("sf_game_trigger_record_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("play.ron");
    std::fs::write(&path, &text).unwrap();
    let scenario = Scenario::load(&path).expect("the record is a scenario sf_headless loads");
    let finished = run_observed(&scenario, &RunOptions { ticks, every: 1 }, |_, _| {}).unwrap();
    let outcome = &finished.outcome;
    assert_eq!(outcome.initial_checksum, exit.checksums[0]);
    let wrong: Vec<u64> = outcome
        .samples
        .iter()
        .filter(|s| s.checksum != exit.checksums[(s.ticks - 1) as usize])
        .map(|s| s.ticks)
        .collect();
    assert!(wrong.is_empty(), "ticks that differ: {wrong:?}");
    // The headless world decides the same match in the same tick.
    assert_eq!(finished.world.match_result(), Some(result));
    std::fs::remove_dir_all(&dir).ok();
}
