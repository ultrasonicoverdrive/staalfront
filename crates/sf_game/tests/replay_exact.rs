//! The exact replay of a save file on the game's sim thread (WP13.2a, `docs/rules/save.md` "WP13.2").
//!
//! Every test makes its own save file: a game is played on a sim thread with manual pacing (a computer opponent
//! and a scripted human on `m1_ai`), saved with `SimHandle::save`, made into a file with `savefile::write_bytes`,
//! read with `savefile::read_log` and replayed on a second thread with [`SimConfig::feed`]. No file and no
//! checksum of a match is pinned (a change of the save format must not break a test here).

use std::path::{Path, PathBuf};
use std::time::Duration;

use sf_data::map::Map;
use sf_data::units::UnitDefs;
use sf_game::sim_thread::{
    Feed, ReplayVerdict, SaveParts, SimConfig, SimExit, SimHandle, SimSaveError,
};
use sf_game::{bench_scene, matchplay, playfield, record};
use sf_headless::savefile::{self, Header, Identity, LoggedCommand, SaveKind};
use sf_sim::{Cell, Command, Kind, PlayerId, Tick, World};

const WAIT: Duration = Duration::from_secs(120);
const ME: PlayerId = PlayerId(0);

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn match_file(name: &str) -> PathBuf {
    matchplay::file_path(Some(Path::new(name)), &assets())
}

/// The world of `file` before its starting objects and its first tick, and its fresh AIs: what a load builds.
fn fresh(file: &Path) -> (World, Vec<sf_ai::Ai>) {
    let assets = assets();
    let def = matchplay::load(file).unwrap();
    let map = Map::load(&matchplay::map_dir(&def, &assets)).unwrap();
    let cells = map.size_in_cells();
    let defs = UnitDefs::load(&assets.join("config"), &assets).unwrap();
    let world = playfield::make_world(bench_scene::world_config(cells), &map).unwrap();
    let world = matchplay::configure(world, &def, &defs).unwrap();
    let world = matchplay::with_props(world, &def, &defs, &assets).unwrap();
    let ais = matchplay::ais(&def, &defs, &assets).unwrap();
    (world, ais)
}

/// What `runner::match_scene` hands the sim thread: the fresh world with the starting objects and one tick run.
fn game(file: &Path) -> (World, Vec<sf_ai::Ai>) {
    let assets = assets();
    let def = matchplay::load(file).unwrap();
    let defs = UnitDefs::load(&assets.join("config"), &assets).unwrap();
    let (mut world, ais) = fresh(file);
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    world.step();
    (world, ais)
}

fn identity(file: &Path, world: &World) -> Identity {
    let name = record::match_path_text(file, &assets());
    Identity::of(SaveKind::Match, &name, None, 0, world)
}

fn config() -> SimConfig {
    SimConfig {
        saves: true,
        ..SimConfig::manual()
    }
}

/// The game being played: a thread with the AI of the match file, stepped by hand.
fn play_thread(file: &Path) -> SimHandle {
    let (world, ais) = game(file);
    SimHandle::spawn_with_ais(world, config(), ais).unwrap()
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

/// The save file of `parts` for the match `file`.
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

/// What the game reads of a save file for a replay.
fn read(
    file: &Path,
    bytes: &[u8],
) -> Result<(Header, Vec<LoggedCommand>), savefile::SaveFileError> {
    let (world, _) = fresh(file);
    savefile::read_log(bytes, &identity(file, &world), world.rules_digest())
}

/// The feed of a save file: its log, up to its tick, with its checksum.
fn feed_of(header: &Header, log: Vec<LoggedCommand>) -> Feed {
    Feed {
        log,
        end: header.tick,
        expect: Some(header.checksum),
    }
}

/// A replay thread on the match `file`: the AIs of the match are handed over (a replay must not run them).
fn replay_thread(file: &Path, feed: Feed, base: SimConfig) -> SimHandle {
    let (world, ais) = game(file);
    SimHandle::spawn_with_ais(
        world,
        SimConfig {
            feed: Some(feed),
            ..base
        },
        ais,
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

/// The human's opening on `m1_ai`: `(tick it is sent at, tick it runs at, command)`. Each runs three ticks after it
/// arrives, so that for three ticks it waits in the world's queue (pending commands are in the checksum): a replay
/// that hands it over a tick early or late, or for another tick, has other checksums.
fn script(file: &Path) -> Vec<(u64, u64, Command)> {
    let (world, _) = game(file);
    let defs = UnitDefs::load(&assets().join("config"), &assets()).unwrap();
    let kind = |role: &str| Kind(defs.kind_of(role).unwrap());
    let site = |role: &str, from_x: u32| {
        let k = kind(role);
        (from_x..40u32)
            .flat_map(|x| (54..86u32).map(move |y| Cell::new(x, y)))
            .find(|&c| world.preview_placement(k, c, ME).verdict.is_ok())
            .expect("a site")
    };
    let power = site("power_plant", 0);
    let second = site("power_plant", power.x + 4);
    vec![
        (
            5,
            8,
            Command::BuildStructure {
                kind: kind("power_plant"),
                cell: power,
            },
        ),
        (
            90,
            93,
            Command::BuildStructure {
                kind: kind("power_plant"),
                cell: second,
            },
        ),
        (140, 143, Command::Stop { ids: Vec::new() }),
        (301, 304, Command::Stop { ids: Vec::new() }),
    ]
}

/// Plays `file` on `sim` to `to`, sending each command of `script` when the world stands at its tick.
fn play(sim: &SimHandle, script: &[(u64, u64, Command)], to: u64) {
    for (at, runs, command) in script {
        if *at >= sim.latest().tick().0 && *at <= to {
            step_to(sim, *at);
            sim.send_at(Tick(*runs), ME, command.clone());
        }
    }
    step_to(sim, to);
}

/// The game of the tests: `m1_ai` played to `at` with the scripted human, saved there. Returns the save, the file
/// and the exit of the thread that played on to `at + 40` (its history covers the saved ticks).
fn saved_game(at: u64) -> (SaveParts, Vec<u8>, SimExit, PathBuf) {
    let file = match_file("m1_ai");
    let sim = play_thread(&file);
    let script = script(&file);
    play(&sim, &script, at);
    let parts = sim.save(WAIT).unwrap();
    let mut sim = sim;
    step_to(&sim, at + 40);
    let exit = sim.stop().clone();
    assert!(!exit.panicked);
    let bytes = file_of(&file, &parts);
    (parts, bytes, exit, file)
}

// --- The proof ---------------------------------------------------------------------------------------------

/// A save of `m1_ai` (a computer opponent and a scripted human, 5 human commands and the AI's own in the log)
/// replays on a second thread with the checksum of the game after every tick up to the save, and the verdict is
/// `Proven`. The AIs are handed to the replay thread and do not run.
#[test]
fn a_save_replays_on_the_sim_thread_to_its_checksum() {
    let at = 400;
    let (parts, bytes, played, file) = saved_game(at);
    let (header, log) = read(&file, &bytes).unwrap();
    assert_eq!(header.tick, Tick(at));
    let humans = log.iter().filter(|c| c.player == ME).count();
    let ais = log.iter().filter(|c| c.player != ME).count();
    assert!(humans >= 3 && ais >= 1, "{humans} human, {ais} AI commands");
    // Some command arrived before the tick it runs at: the queue holds it for a while.
    assert!(log.iter().any(|c| c.arrived < c.effective));

    let mut sim = replay_thread(&file, feed_of(&header, log), SimConfig::manual());
    assert_eq!(sim.replay_verdict(), None, "nothing is said before the end");
    step_to(&sim, at);
    assert_eq!(sim.replay_verdict(), Some(ReplayVerdict::Proven));
    assert_eq!(sim.counters().thinks, 0, "no AI thinks in a replay");
    // Held at its end: five more ticks asked for by hand run none (the save answers after them, in order).
    sim.advance(5);
    let _ = sim.save(WAIT);
    assert_eq!(sim.latest().tick(), Tick(at));
    assert_eq!(sim.replay_verdict(), Some(ReplayVerdict::Proven));
    let exit = sim.stop().clone();
    assert!(!exit.panicked);
    assert_eq!(exit.checksums_start, Tick(0));
    let wrong = differing(&exit, &played, 0, at);
    assert!(
        wrong.is_empty(),
        "{} of {at} ticks differ, the first {:?}",
        wrong.len(),
        wrong.first()
    );
    assert_eq!(exit.ticks, at);
    // The verdict is the save's own checksum, not one of the history: `World::checksum` at the save point.
    assert_eq!(parts.checksum, header.checksum);
}

/// A command that arrives at the save tick (sent after its step, before the save) is in the save's checksum and
/// log, but not in the checksum the step reported. The verdict is made after the feed of that tick, so it is
/// `Proven`; a verdict made from the step's own checksum would never be.
#[test]
fn the_verdict_compares_at_the_save_point_not_the_last_step() {
    let at = 300;
    let file = match_file("m1_ai");
    let mut sim = play_thread(&file);
    step_to(&sim, at);
    // Arrives at tick `at`, runs at `at + 2`: waiting in the queue at the save point.
    sim.send_at(Tick(at + 2), ME, Command::Stop { ids: Vec::new() });
    let parts = sim.save(WAIT).unwrap();
    assert_eq!(parts.tick, Tick(at));
    let last = parts.log.last().unwrap();
    assert_eq!((last.arrived, last.player), (Tick(at), ME));
    let played = sim.stop().clone();
    assert_ne!(
        played.checksum_after(Tick(at - 1)),
        Some(parts.checksum),
        "the save's checksum has the waiting command, the step's has not"
    );

    let bytes = file_of(&file, &parts);
    let (header, log) = read(&file, &bytes).unwrap();
    let mut replay = replay_thread(&file, feed_of(&header, log), SimConfig::manual());
    step_to(&replay, at);
    assert_eq!(replay.replay_verdict(), Some(ReplayVerdict::Proven));
    let exit = replay.stop().clone();
    assert_eq!(
        exit.checksum_after(Tick(at - 1)),
        played.checksum_after(Tick(at - 1)),
        "the last step's own checksum is the same in both"
    );
}

/// A replay runs no AI and takes no command: the AIs handed to it never think, a `send` changes no checksum and is
/// counted, and a save of a replay is refused as a save outside a match is.
#[test]
fn a_replay_runs_no_ai_and_takes_no_command() {
    let end = 200;
    let file = match_file("m1_ai");
    let (header, log) = {
        let (_, bytes, _, _) = saved_game(end);
        read(&file, &bytes).unwrap()
    };
    let quiet = {
        let mut sim = replay_thread(&file, feed_of(&header, log.clone()), config());
        step_to(&sim, end);
        sim.stop().clone()
    };

    let mut sim = replay_thread(&file, feed_of(&header, log), config());
    for n in 1..=3u64 {
        step_to(&sim, 20 * n);
        // A command from the keyboard in a replay: dropped.
        sim.send(
            ME,
            Command::Stop {
                ids: vec![sf_sim::EntityId::new(1, 0)],
            },
        );
        sim.send_at(
            Tick(20 * n + 5),
            PlayerId(1),
            Command::Stop { ids: Vec::new() },
        );
    }
    step_to(&sim, end);
    assert_eq!(
        sim.save(WAIT).unwrap_err(),
        SimSaveError::NotAMatch,
        "a replay is not saved, though the thread was made for a match"
    );
    let counters = sim.counters();
    assert_eq!(counters.thinks, 0);
    let exit = sim.stop().clone();
    assert_eq!(counters.refused_in_replay, 6);
    assert!(differing(&exit, &quiet, 0, end).is_empty());
    assert_eq!(counters.late_commands, 0);
}

/// A log that is not the game's is not proven: a command left out, a command changed, a command for a tick that
/// has run (refused by the world, said at once).
#[test]
fn a_changed_log_is_diverged_not_proven() {
    let at = 300;
    let (_, bytes, _, file) = saved_game(at);
    let (header, log) = read(&file, &bytes).unwrap();
    let verdict = |log: Vec<LoggedCommand>, to: u64| {
        let mut sim = replay_thread(&file, feed_of(&header, log), SimConfig::manual());
        step_to(&sim, to);
        let v = sim.replay_verdict();
        sim.stop();
        v
    };
    assert_eq!(verdict(log.clone(), at), Some(ReplayVerdict::Proven));

    let diverged = |v: Option<ReplayVerdict>| match v {
        Some(ReplayVerdict::Diverged { expected, got }) => {
            assert_eq!(expected, header.checksum);
            assert_ne!(got, expected);
        }
        other => panic!("expected a divergence, got {other:?}"),
    };
    // One of the human's commands left out.
    let human = log.iter().position(|c| c.player == ME).unwrap();
    let mut dropped = log.clone();
    dropped.remove(human);
    diverged(verdict(dropped, at));
    // A build run 290 ticks later than it did: it has hardly begun at the end, so the world is another one.
    let build = log
        .iter()
        .position(|c| c.player == ME && matches!(c.command, Command::BuildStructure { .. }))
        .unwrap();
    let mut later = log.clone();
    later[build].effective = Tick(at - 1);
    diverged(verdict(later, at));
    // A command for another cell.
    let mut elsewhere = log.clone();
    if let Command::BuildStructure { cell, .. } = &mut elsewhere[build].command {
        *cell = Cell::new(cell.x + 1, cell.y);
    }
    diverged(verdict(elsewhere, at));

    // A command the world refuses (for a tick that has run) ends the proof at once, long before the end.
    let mut past = log;
    let arrived = Tick(50);
    past.insert(
        0,
        LoggedCommand {
            arrived,
            effective: Tick(10),
            player: ME,
            command: Command::Stop { ids: Vec::new() },
        },
    );
    past.sort_by_key(|c| c.arrived);
    let sim = replay_thread(&file, feed_of(&header, past), SimConfig::manual());
    step_to(&sim, 60);
    match sim.replay_verdict() {
        Some(ReplayVerdict::Diverged { .. }) => {}
        other => panic!("a refused command is a divergence, got {other:?}"),
    }
    step_to(&sim, at);
    assert!(
        matches!(sim.replay_verdict(), Some(ReplayVerdict::Diverged { .. })),
        "and it stays one at the end"
    );
}

/// The log of a game that was saved, loaded, played on and saved again is the full log since tick 0: its replay
/// from tick 0 is proven.
#[test]
fn the_log_of_a_loaded_and_continued_game_replays_from_tick_zero() {
    let file = match_file("m1_ai");
    let (first_at, second_at) = (250, 520);
    let sim = play_thread(&file);
    let script = script(&file);
    play(&sim, &script, first_at);
    let first = sim.save(WAIT).unwrap();
    drop(sim);

    // Loaded as `sf_game --load` loads it, played on with the rest of the script, saved again.
    let (world, ais) = fresh(&file);
    let loaded = savefile::load(
        &file_of(&file, &first),
        &identity(&file, &world),
        world,
        ais,
    )
    .unwrap();
    let back = SimHandle::spawn_restored(loaded.world, config(), loaded.ais, loaded.log).unwrap();
    play(&back, &script, second_at);
    let second = back.save(WAIT).unwrap();
    assert!(
        second.log.len() > first.log.len(),
        "the loaded game logged on"
    );
    let bytes = file_of(&file, &second);
    let (header, log) = read(&file, &bytes).unwrap();
    assert_eq!(log.len(), second.log.len());
    assert_eq!(&log[..first.log.len()], &first.log[..]);

    let mut replay = replay_thread(&file, feed_of(&header, log), SimConfig::manual());
    step_to(&replay, second_at);
    assert_eq!(replay.replay_verdict(), Some(ReplayVerdict::Proven));
    replay.stop();
}

/// A replay with its own clock holds at its end: the thread runs no tick after `end`, whatever is sent to it,
/// and goes on saying the same verdict.
#[test]
fn a_replay_holds_at_its_end() {
    let file = match_file("m1_ai");
    let (_, bytes, _, _) = saved_game(120);
    let (header, log) = read(&file, &bytes).unwrap();
    let clock = SimConfig {
        period: Duration::from_millis(1),
        start_paused: true,
        ..SimConfig::realtime()
    };
    let mut sim = replay_thread(&file, feed_of(&header, log), clock);
    sim.start();
    sim.wait_for_tick(header.tick, WAIT).expect("the end");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(sim.latest().tick(), header.tick, "no tick after the end");
    assert_eq!(sim.replay_verdict(), Some(ReplayVerdict::Proven));
    // Neither a release of the hold nor a command moves it.
    sim.set_paused(false);
    sim.send(ME, Command::Stop { ids: Vec::new() });
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(sim.latest().tick(), header.tick);
    assert_eq!(sim.counters().ticks, header.tick.0 - 1);
    assert_eq!(sim.counters().refused_in_replay, 1);
    sim.stop();
}

/// A replay that ends where it starts (a save at tick 1) is judged at once, before any tick.
#[test]
fn a_replay_of_a_save_at_the_first_tick_is_judged_at_the_start() {
    let file = match_file("m1_ai");
    let sim = play_thread(&file);
    let parts = sim.save(WAIT).unwrap();
    assert_eq!(parts.tick, Tick(1));
    let (header, log) = read(&file, &file_of(&file, &parts)).unwrap();
    let mut replay = replay_thread(&file, feed_of(&header, log), SimConfig::manual());
    replay.advance(5);
    let snap = replay.wait_for_tick(Tick(1), WAIT).unwrap();
    assert_eq!(snap.tick(), Tick(1));
    // The thread answers a message in order, so the verdict is there once the save answers.
    let _ = replay.save(WAIT);
    assert_eq!(replay.replay_verdict(), Some(ReplayVerdict::Proven));
    assert_eq!(replay.stop().ticks, 1, "not a tick was run");
}

/// The first divergence stays: a command the world refuses at tick 50 says `Diverged` at once, and the log is
/// otherwise the game's own (an empty `Stop` changes nothing), so the world at the save point matches the stored
/// checksum. Without the guard in `say_verdict` the end would overwrite the early word with `Proven`.
#[test]
fn the_first_divergence_stays_when_the_end_matches() {
    let at = 300;
    let (_, bytes, _, file) = saved_game(at);
    let (header, mut log) = read(&file, &bytes).unwrap();
    let late = |log: Vec<LoggedCommand>, to: u64| {
        let mut sim = replay_thread(&file, feed_of(&header, log), SimConfig::manual());
        step_to(&sim, to);
        let v = sim.replay_verdict();
        sim.stop();
        v
    };
    // Control: the refused command alone does not change the end, so the unchanged rest is proven.
    assert_eq!(late(log.clone(), at), Some(ReplayVerdict::Proven));
    log.push(LoggedCommand {
        arrived: Tick(50),
        effective: Tick(10),
        player: ME,
        command: Command::Stop { ids: Vec::new() },
    });
    log.sort_by_key(|c| c.arrived);
    let sim = replay_thread(&file, feed_of(&header, log), SimConfig::manual());
    step_to(&sim, 60);
    let early = sim.replay_verdict();
    match early {
        Some(ReplayVerdict::Diverged { expected, got }) => {
            assert_eq!(expected, header.checksum);
            assert_ne!(got, expected, "the early word carries the world of tick 50");
        }
        other => panic!("a refused command is a divergence, got {other:?}"),
    }
    step_to(&sim, at);
    assert_eq!(
        sim.replay_verdict(),
        early,
        "the end does not replace the first divergence"
    );
}

// --- The viewer's controls (WP13.2b) -------------------------------------------------------------------------

use sf_game::sim_thread::{Pacing, Speed};
use sf_sim::Visibility;
use std::time::Instant;

/// A realtime replay thread with the viewer's controls, a short base tick, held until [`SimHandle::start`].
fn viewer_config(base: Duration) -> SimConfig {
    SimConfig {
        period: base,
        pacing: Pacing::Realtime,
        start_paused: true,
        speed_control: true,
        ..SimConfig::realtime()
    }
}

/// A manual replay thread with the viewer's controls.
fn viewer_manual() -> SimConfig {
    SimConfig {
        speed_control: true,
        ..SimConfig::manual()
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < WAIT, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Waits until the replay has said its verdict (it holds at its end after that).
fn wait_verdict(sim: &SimHandle) -> ReplayVerdict {
    wait_until("the verdict", || sim.replay_verdict().is_some());
    sim.replay_verdict().unwrap()
}

/// The thread has handled every message sent before this call (a save is answered in order, and refused for a replay).
fn barrier(sim: &SimHandle) {
    let _ = sim.save(WAIT);
}

/// Every speed plays the game of normal speed: the replay of a save at each of the six speeds, and one that
/// changes the speed all the time, has after every tick the checksum of the game that wrote the file. A tick
/// that a faster pass skipped or ran twice would show here.
#[test]
fn every_speed_has_the_checksums_of_normal_speed() {
    let at = 400;
    let (_, bytes, played, file) = saved_game(at);
    let (header, log) = read(&file, &bytes).unwrap();
    for speed in Speed::ALL {
        let mut sim = replay_thread(
            &file,
            feed_of(&header, log.clone()),
            viewer_config(Duration::from_millis(2)),
        );
        sim.set_speed(speed);
        sim.start();
        assert_eq!(wait_verdict(&sim), ReplayVerdict::Proven, "{speed:?}");
        let exit = sim.stop().clone();
        assert!(!exit.panicked);
        let wrong = differing(&exit, &played, 0, at);
        assert!(
            wrong.is_empty(),
            "{speed:?}: ticks {:?} differ",
            wrong.first()
        );
        assert_eq!(exit.ticks, at, "{speed:?}");
    }
    // The speed changed all through the run, from the main thread and at random moments.
    let mut sim = replay_thread(
        &file,
        feed_of(&header, log),
        viewer_config(Duration::from_millis(2)),
    );
    sim.start();
    let mut n = 0usize;
    while sim.replay_verdict().is_none() {
        sim.set_speed(Speed::ALL[n % 6]);
        n += 1;
        std::thread::sleep(Duration::from_micros(700));
        assert!(n < 100_000, "the replay never ended");
    }
    assert_eq!(sim.replay_verdict(), Some(ReplayVerdict::Proven));
    let exit = sim.stop().clone();
    assert!(n > 6, "the speed changed {n} times");
    assert!(differing(&exit, &played, 0, at).is_empty());
}

/// A speed change owes nothing: after 1/2x (a tick every 8 s here) a change to 8x (every 500 ms) makes the next
/// tick come at once and then every 500 ms; the clock is not behind (no catch-up burst, no reset) and no tick waits
/// for the old tick's time. The margins are wide: the old tick is 16 times further away than the limit, and a burst
/// would be many times the ticks that fit.
#[test]
fn a_speed_change_owes_no_ticks() {
    let file = match_file("m1_ai");
    let feed = Feed {
        log: Vec::new(),
        end: Tick(100_000),
        expect: None,
    };
    let mut sim = replay_thread(&file, feed, viewer_config(Duration::from_millis(4_000)));
    sim.set_speed(Speed::Half);
    sim.start();
    wait_until("the first tick", || sim.latest().tick() >= Tick(1));
    let before = sim.latest().tick().0;
    let asked = Instant::now();
    sim.set_speed(Speed::Eight);
    // Without the change the next tick is 8 s away: within 6 s at least three have run.
    wait_until("ticks at 8x", || sim.latest().tick().0 >= before + 3);
    assert!(
        asked.elapsed() < Duration::from_secs(6),
        "took {:?}",
        asked.elapsed()
    );
    // Two seconds at 8x: about 4 ticks, and never a burst (a bound of three times that, plus the pass).
    let from = sim.latest().tick().0;
    let began = Instant::now();
    std::thread::sleep(Duration::from_secs(2));
    let ran = sim.latest().tick().0 - from;
    let allowed = 3 * (began.elapsed().as_millis() as u64 / 500 + 1);
    assert!(
        (1..=allowed).contains(&ran),
        "{ran} ticks in {:?} at 8x",
        began.elapsed()
    );
    let counters = sim.counters();
    assert_eq!(counters.clock_resets, 0);
    assert!(counters.max_pass_ticks <= 1 + u64::from(sf_game::sim_thread::MAX_CATCH_UP_TICKS));
    sim.stop();
}

/// A held replay steps exactly the ticks asked for and stays held: three, then one, and a thread that is not held
/// by the viewer, held by the pause menu or at its end steps none.
#[test]
fn a_held_replay_steps_exactly_the_ticks_asked() {
    let at = 120;
    let (_, bytes, _, file) = saved_game(at);
    let (header, log) = read(&file, &bytes).unwrap();
    let mut sim = replay_thread(&file, feed_of(&header, log), viewer_manual());
    step_to(&sim, 10);
    // Not held by the viewer: ignored.
    sim.step_held(3);
    barrier(&sim);
    assert_eq!(sim.latest().tick(), Tick(10));
    sim.set_viewer_hold(true);
    sim.step_held(3);
    barrier(&sim);
    assert_eq!(sim.latest().tick(), Tick(13));
    sim.step_held(1);
    barrier(&sim);
    assert_eq!(sim.latest().tick(), Tick(14));
    // The pause menu holds too: nothing is stepped.
    sim.set_paused(true);
    sim.step_held(5);
    barrier(&sim);
    assert_eq!(sim.latest().tick(), Tick(14));
    sim.set_paused(false);
    // Still held by the viewer: the end of the log stops a long step at the end.
    sim.step_held(10_000);
    barrier(&sim);
    assert_eq!(sim.latest().tick(), Tick(at));
    assert_eq!(sim.replay_verdict(), Some(ReplayVerdict::Proven));
    let exit = sim.stop().clone();
    assert_eq!(exit.ticks, at);
    // Realtime: held stays held, the step runs exactly n and nothing after it.
    let (header, log) = read(&file, &bytes).unwrap();
    let mut sim = replay_thread(
        &file,
        feed_of(&header, log),
        viewer_config(Duration::from_millis(2)),
    );
    sim.set_viewer_hold(true);
    sim.start();
    wait_until("the first picture", || sim.latest().tick() >= Tick(1));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(sim.latest().tick(), Tick(1), "held: no tick ran");
    sim.step_held(5);
    wait_until("the step", || sim.latest().tick() >= Tick(6));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        sim.latest().tick(),
        Tick(6),
        "five ticks, and it stays held"
    );
    sim.set_viewer_hold(false);
    wait_until("the run", || sim.latest().tick() > Tick(6));
    sim.stop();
}

/// The effects of a fight on a manual replay thread: the `destruction` scenario, no log.
fn fight_thread() -> SimHandle {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/destruction.ron");
    let world = sf_headless::scenario::Scenario::load(&path)
        .unwrap()
        .build_world()
        .unwrap();
    let feed = Feed {
        log: Vec::new(),
        end: Tick(300),
        expect: None,
    };
    SimHandle::spawn(
        world,
        SimConfig {
            feed: Some(feed),
            ..viewer_manual()
        },
    )
    .unwrap()
}

/// A jump lands on its tick with the checksums of the game that did not jump, records no effect for the ticks it
/// skips (and drops what was queued before it), is clipped at the end of the log and an empty one ends at once.
#[test]
fn a_jump_lands_on_the_tick_with_the_same_checksum_and_no_stale_effects() {
    let at = 400;
    let (_, bytes, played, file) = saved_game(at);
    let (header, log) = read(&file, &bytes).unwrap();
    let mut sim = replay_thread(&file, feed_of(&header, log), viewer_manual());
    step_to(&sim, 20);
    sim.run_to(Tick(250));
    wait_until("the jump", || sim.jumps_done() >= 1);
    assert_eq!(sim.latest().tick(), Tick(250));
    // A jump to a tick that has run is empty and ends at once.
    sim.run_to(Tick(100));
    wait_until("the empty jump", || sim.jumps_done() >= 2);
    assert_eq!(sim.latest().tick(), Tick(250));
    // Past the end: clipped at the end of the log, where the verdict is made.
    sim.run_to(Tick(10_000));
    wait_until("the clipped jump", || sim.jumps_done() >= 3);
    assert_eq!(sim.latest().tick(), Tick(at));
    assert_eq!(sim.replay_verdict(), Some(ReplayVerdict::Proven));
    let exit = sim.stop().clone();
    assert!(differing(&exit, &played, 0, at).is_empty());

    // The effects: a fight produces some by tick 150 when stepped, and none when jumped over; the fifty ticks after
    // the jump record theirs as the stepped run does.
    let mut stepped = fight_thread();
    step_to(&stepped, 150);
    let at_150 = stepped.counters().fx_recorded;
    assert!(at_150 > 0, "the fight has effects by tick 150");
    step_to(&stepped, 200);
    let in_later = stepped.counters().fx_recorded - at_150;
    assert!(in_later > 0, "and in the next fifty ticks");

    let mut jumped = fight_thread();
    jumped.run_to(Tick(150));
    wait_until("the jump over the fight", || jumped.jumps_done() >= 1);
    assert_eq!(
        jumped.counters().fx_recorded,
        0,
        "no effect for skipped ticks"
    );
    let mut out = Vec::new();
    jumped.drain_fx(&mut out);
    assert!(out.is_empty());
    step_to(&jumped, 200);
    assert_eq!(jumped.counters().fx_recorded, in_later);
    // Effects queued before a jump are dropped by it.
    let mut stale = fight_thread();
    step_to(&stale, 100);
    assert!(stale.counters().fx_recorded > 0);
    stale.run_to(Tick(150));
    wait_until("the second jump", || stale.jumps_done() >= 1);
    let mut out = Vec::new();
    stale.drain_fx(&mut out);
    assert!(out.is_empty(), "{} stale events", out.len());
    let (a, b) = (stepped.stop().clone(), jumped.stop().clone());
    stale.stop();
    assert!(differing(&a, &b, 0, 200).is_empty());
}

/// A normal match (no viewer's controls) ignores every message of the viewer: the speed, the hold, a jump, a step
/// and the choice of fog change nothing.
#[test]
fn a_normal_match_ignores_speed_messages() {
    let file = match_file("m1_ai");
    let (world, ais) = game(&file);
    let mut sim = SimHandle::spawn_with_ais(
        world,
        SimConfig {
            period: Duration::from_millis(100),
            pacing: Pacing::Realtime,
            saves: true,
            ..SimConfig::realtime()
        },
        ais,
    )
    .unwrap();
    let watching = sim.latest().watching();
    sim.set_speed(Speed::Max);
    sim.set_viewer_hold(true);
    sim.step_held(50);
    sim.run_to(Tick(100_000));
    sim.watch(None);
    wait_until("some ticks", || sim.latest().tick().0 >= 4);
    std::thread::sleep(Duration::from_millis(300));
    let snap = sim.latest();
    // At 100 ms a tick: not held (it ran), not at Max (thousands a second) and not jumped, however busy the machine.
    assert!(snap.tick().0 < 400, "{}", snap.tick().0);
    assert_eq!(snap.pace().period, Duration::from_millis(100));
    assert_eq!(snap.watching(), watching);
    assert_eq!(sim.jumps_done(), 0);
    sim.stop();
}

/// The fog follows the watched player: the bitsets in the snapshot are the world's for that player, a change of
/// player is seen at once while the thread is stepped by hand, and `None` shows the whole map.
#[test]
fn the_fog_follows_the_watched_player_and_none_shows_all() {
    let file = match_file("m1_ai");
    let feed = Feed {
        log: Vec::new(),
        end: Tick(100_000),
        expect: None,
    };
    let mut sim = replay_thread(&file, feed, viewer_manual());
    let (mut reference, _) = game(&file);
    step_to(&sim, 60);
    while reference.tick().0 < 60 {
        reference.step();
    }
    let words = |p: PlayerId| {
        let (v, e) = reference.fog_words(p).expect("m1_ai has vision rules");
        (v.to_vec(), e.to_vec())
    };
    let seen = |snap: &sf_game::sim_snapshot::SimSnapshot| {
        (snap.fog_words().0.to_vec(), snap.fog_words().1.to_vec())
    };
    let snap = sim.latest();
    assert_eq!(snap.watching(), Some(ME));
    assert_eq!(seen(&snap), words(ME));
    assert_ne!(
        words(ME),
        words(PlayerId(1)),
        "the two players see different things"
    );
    sim.watch(Some(PlayerId(1)));
    barrier(&sim);
    let snap = sim.latest();
    assert_eq!(snap.watching(), Some(PlayerId(1)));
    assert_eq!(snap.local_player(), PlayerId(1));
    assert_eq!(seen(&snap), words(PlayerId(1)));
    sim.watch(None);
    barrier(&sim);
    let snap = sim.latest();
    assert_eq!(snap.watching(), None);
    assert_eq!(snap.fog_version(), None);
    assert!(snap.fog_words().0.is_empty());
    assert_eq!(snap.visibility(Cell::new(1, 1)), Visibility::Visible);
    sim.watch(Some(ME));
    barrier(&sim);
    assert_eq!(seen(&sim.latest()), words(ME));
    sim.stop();
}

/// `--reveal` (WP11.20w-1): a match whose thread shows the whole map from its first snapshot on is the same match,
/// tick for tick; and without it the fog is there.
#[test]
fn a_revealed_match_shows_the_whole_map_and_is_the_same_match() {
    let file = match_file("m1_ai");
    let thread = |reveal: bool| {
        let config = SimConfig {
            reveal,
            ..SimConfig::manual()
        };
        SimHandle::spawn(game(&file).0, config).unwrap()
    };
    let (mut shown, mut fogged) = (thread(true), thread(false));
    assert_eq!(shown.latest().watching(), None, "the first snapshot too");
    assert_eq!(fogged.latest().watching(), Some(ME));
    let start = fogged.latest().tick().0;
    for t in start + 1..=start + 40 {
        shown.advance(1);
        fogged.advance(1);
        let a = shown.wait_for_tick(Tick(t), WAIT).unwrap();
        let b = fogged.wait_for_tick(Tick(t), WAIT).unwrap();
        assert_eq!(a.checksum(), b.checksum(), "tick {t}");
        assert_eq!((a.watching(), a.fog_version()), (None, None));
        assert!(b.fog_version().is_some());
        assert_eq!(a.visibility(Cell::new(1, 1)), Visibility::Visible);
        assert_eq!(a.shown_count(), a.len());
    }
    shown.stop();
    fogged.stop();
}

// --- Measurements (WP13.2b, run by hand in release, see docs/rules/save.md "WP13.2") -----------------------------

/// The ticks a replay runs in `window` at `speed` on the game's own clock (50 ms a tick at 1x), counted from the
/// first tick after the thread is started.
fn ticks_in(sim: &SimHandle, speed: Speed, window: Duration) -> u64 {
    sim.set_speed(speed);
    sim.start();
    wait_until("the first tick", || sim.latest().tick() >= Tick(3));
    let (from, began) = (sim.latest().tick().0, Instant::now());
    std::thread::sleep(window);
    let ran = sim.latest().tick().0 - from;
    let secs = began.elapsed().as_secs_f64();
    println!(
        "    {speed:?}: {ran} ticks in {secs:.2} s = {:.0} ticks/s",
        ran as f64 / secs
    );
    ran
}

/// `m1_ai` (a save with the scripted human, no AI thinks in a replay) and the crowd scene at 8x and at Max.
/// `cargo test --release -p sf_game --test replay_exact -- --ignored --nocapture measure_replay_speeds`.
#[test]
#[ignore = "a measurement, run by hand in release"]
fn measure_replay_speeds() {
    let window = Duration::from_secs(5);
    let at = 40_000;
    let (_, bytes, _, file) = saved_game(at);
    let (header, log) = read(&file, &bytes).unwrap();
    println!("m1_ai replay (save at tick {at}):");
    for speed in [Speed::One, Speed::Eight, Speed::Max] {
        let mut sim = replay_thread(&file, feed_of(&header, log.clone()), viewer_config(TICK));
        ticks_in(&sim, speed, window);
        sim.stop();
    }
    println!(
        "crowd scene ({} units, no feed commands):",
        sf_game::args::DEMO_UNITS
    );
    for speed in [Speed::One, Speed::Eight, Speed::Max] {
        let assets = assets();
        let map = Map::load(&assets.join("maps/m1")).unwrap();
        let cells = map.size_in_cells();
        let mut world = sf_game::bench_scene::empty_world(&map).unwrap();
        let population = sf_game::population::Population::new(None);
        sf_game::bench_scene::populate(
            &mut world,
            &population,
            sf_game::args::DEMO_UNITS,
            cells,
            None,
        );
        let feed = Feed {
            log: Vec::new(),
            end: Tick(10_000_000),
            expect: None,
        };
        let mut sim = SimHandle::spawn(
            world,
            SimConfig {
                feed: Some(feed),
                ..viewer_config(TICK)
            },
        )
        .unwrap();
        ticks_in(&sim, speed, window);
        sim.stop();
    }
}

const TICK: Duration = Duration::from_millis(50);
