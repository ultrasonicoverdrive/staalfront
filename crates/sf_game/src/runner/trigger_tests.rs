//! A mission with triggers through the real runner (WP10.1c): started with `--match FILE`, saved, loaded
//! (`--load`) and watched (`--replay`, the path "Watch last game" takes), past the tick its trigger fires in.
//! The mission is `trigger_hold` (`Once Time(600) -> Win(0)`), a file under `assets`, as a save only follows a
//! match path inside the assets (`a_saved_match_path_outside_the_assets_is_not_followed`).

use sf_sim::{MatchResult, Tick};

use std::path::Path;

use super::save_tests::{differing, runner, save_now, scratch, step_to};
use crate::sim_thread::ReplayVerdict;

const MISSION: &str = "scenarios/trigger_hold_defs/mission.ron";

/// A save at tick 300 loads into a runner that is decided in the same tick with the same checksums as the game
/// that was not interrupted; a save at tick 700 (after the win) replays through the runner to `Proven` with the
/// result in the replay's world: the replay rebuilt the trigger rules.
#[test]
fn a_trigger_mission_saves_loads_and_is_watched_through_the_runner() {
    let dir = scratch("trigger_runner");
    let (early, late) = (dir.join("early.sfsave"), dir.join("late.sfsave"));
    let mission = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets")
        .join(MISSION)
        .canonicalize()
        .unwrap();

    let mut first = runner(&format!("--match {}", mission.display()));
    step_to(&mut first, 300);
    assert!(first.snap.match_result().is_none());
    save_now(&mut first, &early).expect("the early save is written");
    step_to(&mut first, 700);
    let won: MatchResult = first.snap.match_result().expect("the clock won the match");
    assert_eq!(won.tick, Tick(600), "decided in the step of tick 600");
    save_now(&mut first, &late).expect("the late save is written");
    let straight = first.sim.stop().clone();

    // Load: the trigger state comes back, the win is in the same tick.
    let mut loaded = runner(&format!("--load {}", early.display()));
    assert_eq!(loaded.sim.latest().tick(), Tick(300));
    step_to(&mut loaded, 700);
    assert_eq!(loaded.snap.match_result(), Some(won));
    let back = loaded.sim.stop().clone();
    let wrong = differing(&back, &straight, 300, 700);
    assert!(
        wrong.is_empty(),
        "{} ticks differ: {:?}",
        wrong.len(),
        wrong.first()
    );

    // Watch: the log of the late save plays from the start, through tick 600, to the save's tick.
    let mut watch = runner(&format!("--match --replay {}", late.display()));
    assert_eq!(watch.poll_replay(), None);
    step_to(&mut watch, 700);
    assert_eq!(watch.poll_replay(), Some(ReplayVerdict::Proven));
    assert_eq!(watch.snap.match_result(), Some(won));
}
