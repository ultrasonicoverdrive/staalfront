//! A mission with triggers through the real runner (WP10.1c): started with `--match FILE`, saved, loaded
//! (`--load`) and watched (`--replay`, the path "Watch last game" takes), past the tick its trigger fires in.
//! The mission is `trigger_hold` (`Once Time(600) -> Win(0)`), a file under `assets`, as a save only follows a
//! match path inside the assets (`a_saved_match_path_outside_the_assets_is_not_followed`).

use sf_sim::{MatchResult, Tick};

use std::path::Path;
use std::time::Instant;

use sf_render::camera::DVec2;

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

/// WP12.8-4, a mission with teams through the real runner: the mission of the scenario `trigger_teams` on the
/// shipped definitions. The patrol comes at tick 40 (slots 7 to 10, the sentry in 11). A save at tick 100, with
/// the patrol on its way, loads and plays on with the same checksums to the same end: the patrol falls, the
/// reserve comes and falls, player 0 wins. A save after the win replays to `Proven`.
#[test]
fn a_mission_with_teams_plays_saves_loads_and_replays_through_the_runner() {
    use sf_sim::{EntityId, PlayerId, Verdict};
    const END: u64 = 2600;
    let dir = scratch("trigger_teams_runner");
    let (early, late) = (dir.join("early.sfsave"), dir.join("late.sfsave"));
    let mission = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/trigger_teams_defs/mission.ron")
        .canonicalize()
        .unwrap();
    let patrol = |r: &super::Runner| {
        (7..=10)
            .filter(|&i| r.snap.get(EntityId::new(i, 0)).is_some())
            .count()
    };

    let mut first = runner(&format!("--match {}", mission.display()));
    step_to(&mut first, 40);
    assert_eq!(patrol(&first), 0, "nobody before the step of tick 40");
    step_to(&mut first, 41);
    assert_eq!(patrol(&first), 4);
    step_to(&mut first, 100);
    assert_eq!(patrol(&first), 4);
    save_now(&mut first, &early).expect("a world with teams saves");
    step_to(&mut first, END);
    assert_eq!(patrol(&first), 0, "the patrol fell");
    let won = first.snap.match_result().expect("the reserve fell");
    assert_eq!(won.verdict, Verdict::Won(PlayerId(0)));
    save_now(&mut first, &late).expect("the late save is written");
    let straight = first.sim.stop().clone();

    let mut loaded = runner(&format!("--load {}", early.display()));
    assert_eq!(loaded.sim.latest().tick(), Tick(100));
    assert_eq!(patrol(&loaded), 4);
    step_to(&mut loaded, END);
    assert_eq!(loaded.snap.match_result(), Some(won));
    let back = loaded.sim.stop().clone();
    let wrong = differing(&back, &straight, 100, END);
    assert!(
        wrong.is_empty(),
        "{} ticks differ: {:?}",
        wrong.len(),
        wrong.first()
    );

    let mut watch = runner(&format!("--match --replay {}", late.display()));
    assert_eq!(watch.poll_replay(), None);
    step_to(&mut watch, END);
    assert_eq!(watch.poll_replay(), Some(ReplayVerdict::Proven));
    assert_eq!(watch.snap.match_result(), Some(won));
}

/// WP12.8-5, the shipped campaign mission F1-M01 through the real runner, nobody at the controls: a save in the middle of
/// the patrol's march (tick 6300) loads and plays on with the same checksums while the patrol holds the junction and
/// leaves for the base (after about 8600); a save at the end replays to `Proven`.
#[test]
fn the_patrol_of_the_first_mission_saves_loads_and_replays_through_the_runner() {
    use sf_sim::PlayerId;
    const EARLY: u64 = 6_300;
    const END: u64 = 9_200;
    let dir = scratch("f1_m01_runner");
    let (early, late) = (dir.join("early.sfsave"), dir.join("late.sfsave"));
    let mission = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/missions/f1_m01.ron")
        .canonicalize()
        .unwrap();
    let enemies = |r: &super::Runner| {
        let of = |v: &&sf_sim::EntityView| v.owner == PlayerId(1);
        r.snap.views().iter().filter(of).count()
    };

    let mut first = runner(&format!("--match {}", mission.display()));
    step_to(&mut first, 6_000);
    let camp = enemies(&first);
    step_to(&mut first, 6_001);
    let patrol = enemies(&first) - camp;
    assert!(patrol >= 5, "{patrol} came in the step of tick 6000");
    step_to(&mut first, EARLY);
    save_now(&mut first, &early).expect("the patrol on its way saves");
    step_to(&mut first, END);
    let _ = first.mission.frame(&first.sim, PlayerId(0), 0, 0);
    let last = first.mission.last_message(Tick(END), 2_000);
    assert!(
        last.is_some_and(|l| l.starts_with("MIRA: The patrol is leaving the junction.")),
        "{last:?}"
    );
    save_now(&mut first, &late).expect("the late save is written");
    let straight = first.sim.stop().clone();

    let mut loaded = runner(&format!("--load {}", early.display()));
    assert_eq!(loaded.sim.latest().tick(), Tick(EARLY));
    assert_eq!(enemies(&loaded), camp + patrol);
    step_to(&mut loaded, END);
    let back = loaded.sim.stop().clone();
    let wrong = differing(&back, &straight, EARLY, END);
    assert!(
        wrong.is_empty(),
        "{} ticks differ: {:?}",
        wrong.len(),
        wrong.first()
    );

    let mut watch = runner(&format!("--match --replay {}", late.display()));
    assert_eq!(watch.poll_replay(), None);
    step_to(&mut watch, END);
    assert_eq!(watch.poll_replay(), Some(ReplayVerdict::Proven));
}

/// WP10.3a through the real runner: the game fixture of `trigger_actions` (`mission_game.ron`: the rifleman
/// starts in the ford, no win). `demolish` destroys the plant (slot 3) at tick 1 and forces `report`
/// ("Charges set."), `confirmed` says "The plant is down." at tick 2, the opening at tick 10 says its line,
/// lifts the shroud of the far corner for player 0 and moves the local camera to the middle of the ford.
/// The runner's own path (`MissionView::frame`, which drains the sim thread's queue) shows it. A save at
/// tick 5 loads and plays on with the same checksums; a save at tick 20 replays to `Proven`.
#[test]
fn the_actions_of_wp10_3a_play_save_load_and_replay_through_the_runner() {
    use sf_sim::{EntityId, PlayerId, Visibility};
    let dir = scratch("trigger_actions_runner");
    let (early, late) = (dir.join("early.sfsave"), dir.join("late.sfsave"));
    let mission = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/trigger_actions_defs/mission_game.ron")
        .canonicalize()
        .unwrap();
    let local = crate::commands::LOCAL_PLAYER;
    assert_eq!(local, PlayerId(0));

    let mut first = runner(&format!("--match {}", mission.display()));
    let plant = EntityId::new(3, 0);
    assert!(
        first.snap.get(plant).is_some(),
        "the plant stands at the start"
    );
    step_to(&mut first, 3);
    assert!(first.snap.get(plant).is_none(), "destroyed at tick 1");
    let (camera, lines) = first.mission.frame(&first.sim, local, 0, 0);
    assert_eq!(camera, None);
    assert_eq!(lines, vec!["Charges set.", "The plant is down."]);
    step_to(&mut first, 5);
    assert_eq!(
        first.snap.visibility(sf_sim::Cell::new(90, 90)),
        Visibility::Shroud
    );
    save_now(&mut first, &early).expect("the early save is written");
    step_to(&mut first, 11);
    let (camera, lines) = first.mission.frame(&first.sim, local, 1, 0);
    assert_eq!(camera, Some((266.0, 154.0)), "the middle of the ford");
    assert_eq!(
        lines,
        vec!["Charges set.", "The plant is down.", "Take the ford."]
    );
    // The reveal of tick 10 reaches the picture with the vision pass of tick 11 (the version goes up there).
    step_to(&mut first, 12);
    assert_eq!(
        first.snap.visibility(sf_sim::Cell::new(90, 90)),
        Visibility::Fog,
        "the far corner is revealed"
    );
    step_to(&mut first, 20);
    save_now(&mut first, &late).expect("the late save is written");
    let straight = first.sim.stop().clone();

    // Load: the opening still comes at tick 10, with the same checksums.
    let mut loaded = runner(&format!("--load {}", early.display()));
    assert_eq!(loaded.sim.latest().tick(), Tick(5));
    step_to(&mut loaded, 11);
    let (camera, lines) = loaded.mission.frame(&loaded.sim, local, 0, 0);
    assert_eq!(camera, Some((266.0, 154.0)));
    assert_eq!(lines, vec!["Take the ford."], "the panel is not saved");
    step_to(&mut loaded, 20);
    let back = loaded.sim.stop().clone();
    let wrong = differing(&back, &straight, 5, 20);
    assert!(
        wrong.is_empty(),
        "{} ticks differ: {:?}",
        wrong.len(),
        wrong.first()
    );

    // Watch: the log of the late save plays from the start to the save's tick.
    let mut watch = runner(&format!("--match --replay {}", late.display()));
    step_to(&mut watch, 20);
    assert_eq!(watch.poll_replay(), Some(ReplayVerdict::Proven));
}

/// WP11.17i part two: a mission that moves the camera in the very frame the match opens has the last word;
/// the opening (the base in the play rectangle) does not come over it.
#[test]
fn a_mission_that_says_where_to_look_wins_over_the_opening() {
    let mission = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/trigger_actions_defs/mission_game.ron")
        .canonicalize()
        .unwrap();
    let mut r = runner(&format!("--match {}", mission.display()));
    let base = r.opening.expect("the mission has a base to open on");
    // The `CameraTo` of tick 10 waits in the queue when the first frame is made.
    step_to(&mut r, 11);
    r.frame_stats(Instant::now(), 1.0);
    assert!(r.opening.is_none(), "the opening is over");
    let ford = DVec2::new(266.0, 154.0);
    let mut expected = r.camera.clone();
    let deck = r.has_deck();
    r.hud
        .centre_camera(&mut expected, ford, r.viewport, 1.0, deck);
    let off = (r.camera.focus() - expected.focus()).length();
    assert!(off < 1e-6, "{off} m from the ford");
    assert!((r.camera.focus() - base).length() > 50.0);
}

/// A unit that died since the last frame is gone from this frame's panel, count and picture.
#[test]
fn a_dead_unit_leaves_the_panel_in_the_same_frame() {
    let mut r = runner("--match");
    let alive = r
        .snap
        .views()
        .iter()
        .find(|v| v.owner == crate::commands::LOCAL_PLAYER)
        .expect("the player has something")
        .id;
    r.selection.click(&r.snap, Some(alive), false);
    let before = r.frame_stats(Instant::now(), 1.0);
    assert_eq!(before.selected, 1);
    assert!(before.panel.is_some());
    // The next snapshot does not have it.
    r.snap = std::sync::Arc::new(crate::sim_snapshot::SimSnapshot::blank());
    let after = r.frame_stats(Instant::now(), 1.0);
    assert_eq!((after.selected, after.panel), (0, None));
}

/// An inspected enemy is given its own faction and its own colour by the runner, an own thing the player's.
#[test]
fn an_inspected_enemy_is_given_its_owners_faction_and_colour() {
    use crate::selection_panel::Panel;
    use sf_data::units::Faction;
    // The riflemen of both players stand in the same ford and see each other.
    let mission = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/trigger_actions_defs/mission_game.ron")
        .canonicalize()
        .unwrap();
    let mut r = runner(&format!("--match {}", mission.display()));
    step_to(&mut r, 2);
    let tint = |r: &super::Runner, owner: u8| {
        crate::sidebar_pictures::tint(r.instancer.style().srgb(owner), r.light.params())
    };
    assert_ne!(tint(&r, 0), tint(&r, 1), "the players differ");
    for (owner, faction) in [(0u8, Faction::Meridian), (1, Faction::Veyran)] {
        let snap = r.snap.clone();
        let mut views = snap.views().iter();
        let seen = views.find(|v| v.owner.0 == owner && snap.seen(v.id));
        let id = seen.expect("one in sight").id;
        r.selection.clear();
        r.selection.click(&snap, Some(id), false);
        let Some(Panel::One(one)) = r.frame_stats(Instant::now(), 1.0).panel else {
            panic!("one thing is the one form")
        };
        let livery = one.livery.expect("both players have a faction");
        assert_eq!((livery.faction, livery.tint), (faction, tint(&r, owner)));
        assert_eq!(one.other.is_some(), owner == 1);
    }
}
