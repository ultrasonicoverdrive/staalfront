//! The stack guard (WP10.1b-fix): the paths that ran over the stack of a debug build on Windows after WP10.2e
//! (#202), run here on a thread with a 1 MiB stack, the size of the Windows main thread. A Windows test thread
//! has 2 MiB, Linux has 8 MiB for its main thread, so without this test only the Windows CI (which runs on `main`,
//! not on a PR) saw the overflow. The Linux frames are a little smaller than the MSVC ones, so 1 MiB here keeps a
//! margin under the 2 MiB of a Windows test thread.
//!
//! The cause was `Scenario::build` and `scenario::game::configure`: each chained a few dozen `World::with_*` steps
//! that move the world (about 8 KiB) by value, and a debug frame keeps a slot for every move, about 950 KiB each.
//! They now go through `scenario::then`, which keeps the world in a box.
//!
//! Since WP0.9 the dev and test profile is opt-level 1, where LLVM merges those stack slots: with `then` made
//! `#[inline(always)]` (a scratch change) this test passes at opt-level 1 but overflows at opt-level 0
//! (`CARGO_PROFILE_DEV_OPT_LEVEL=0`). So the guard only has teeth in an opt-level 0 build; run it that way
//! after touching `scenario::then` or the world builders.

mod common;

use common::{TempDir, scenario_path};
use sf_headless::run::{RunOptions, SavePoint, replay_log, resume, run_full, run_saving};
use sf_headless::savefile::{self, Identity};
use sf_headless::scenario::{GameSpec, Scenario, render_recording};
use sf_sim::Tick;

/// The stack of the Windows main thread.
const SMALL_STACK: usize = 1024 * 1024;

/// Runs `f` on a thread with [`SMALL_STACK`]. An overflow aborts the whole test process, which fails the test
/// as plainly as a panic does.
fn on_small_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name("small_stack".into())
        .stack_size(SMALL_STACK)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

/// Builds, saves at `at`, loads, replays and resumes `scenario`, and checks that each ends where the plain run
/// ends.
fn save_load_replay(scenario: &Scenario, at: u64) {
    let options = RunOptions::for_scenario(scenario);
    let plain = run_full(scenario, &options).unwrap();

    let fresh = scenario.build_fresh_world().unwrap();
    let identity = Identity::of_scenario(scenario, &fresh);
    let mut bytes = None;
    run_saving(
        scenario,
        &RunOptions {
            ticks: at + 1,
            every: 1000,
        },
        |p: SavePoint<'_>| {
            if p.world.tick().0 == at {
                bytes = Some(savefile::write(&identity, p.world, p.ais, p.log).unwrap());
            }
        },
        |_, _| {},
    )
    .unwrap();
    let bytes = bytes.unwrap();

    let fresh = scenario.build_fresh_world().unwrap();
    let identity = Identity::of_scenario(scenario, &fresh);
    let loaded = savefile::load(&bytes, &identity, fresh, scenario.ais.clone()).unwrap();
    let replayed = replay_log(scenario, &loaded.log, Tick(at)).unwrap();
    assert_eq!(replayed.checksum(), loaded.header.checksum);
    let resumed = resume(scenario, &options, loaded, |_| {}, |_, _| {}).unwrap();
    assert_eq!(resumed.outcome.final_checksum, plain.outcome.final_checksum);
}

/// A mission with triggers (WP10.2e): the world with its trigger rules, a save, its load and its replay.
#[test]
fn a_trigger_mission_saves_loads_and_replays_on_a_small_stack() {
    on_small_stack(|| {
        let scenario = Scenario::load(&scenario_path("trigger_hold.ron")).unwrap();
        assert!(matches!(scenario.match_triggers, Some(Ok(Some(_)))));
        save_load_replay(&scenario, 40);
    });
}

/// A recorded game (`game`, the path of `scenario::game::configure`): the world, a save, its load and its replay,
/// as `save_game::a_recorded_game_round_trips_through_its_saves` does on a 2 MiB thread.
#[test]
fn a_recorded_game_saves_loads_and_replays_on_a_small_stack() {
    on_small_stack(|| {
        let dir = TempDir::new("small_stack_game");
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets")
            .canonicalize()
            .unwrap();
        let game = GameSpec {
            assets: assets.to_string_lossy().into_owned(),
            match_path: "matches/m1_duel.ron".into(),
            speed_raw: 98_304,
            ai_level: None,
            props: None,
        };
        let text = render_recording("small_stack", 0x5EED_13E1, (96, 96), &game, 60, &[]).unwrap();
        let path = dir.join("recorded.ron");
        std::fs::write(&path, text).unwrap();
        let scenario = Scenario::load(&path).unwrap();
        save_load_replay(&scenario, 30);
    });
}

/// The command line in this process (`cli::run_cli`, what the `sf_headless` binary's `main` calls): a short run of
/// a plain scenario, the path the binary overflowed on with its 1 MiB Windows main thread.
#[test]
fn the_command_line_runs_on_a_small_stack() {
    on_small_stack(|| {
        let path = scenario_path("command_mix.ron")
            .to_string_lossy()
            .into_owned();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = sf_headless::cli::run_cli(
            vec![path, "--ticks".into(), "50".into()],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    });
}
