//! The campaign through the real runner (WP12.8-6, docs/rules/menus.md "The campaign"). Runners are built as in
//! `save_tests.rs` (no window, the sim stepped by hand); the frame's own calls (`poll_mission_end`, the mission's
//! notes) are made by hand. Most missions are test missions: short ones written here, and `trigger_hold` of the
//! repository where a save must follow its file under the assets. The shipped F1-M01 is started from the list as it
//! is, and won with test triggers in front of its own. (Its patrol, saved and replayed: `trigger_tests.rs`.)

use std::path::Path;

use sf_sim::Tick;

use super::campaign::EndStage;
use super::quick_save_tests::click;
use super::save_tests::{Scratch, runner, save_now, scratch, step_to};
use super::*;
use crate::campaign_list::MissionState;
use crate::campaign_progress::{ProgressStore, Trouble};
use crate::menu::{Fit, Item, Model, Outcome, Row, Screen};

/// Won by its clock in the step of tick 600 (docs/rules/triggers.md).
const HOLD: &str = "assets/scenarios/trigger_hold_defs/mission.ron";

/// A mission that destroys one object of the player and two of the opponent in its first ticks and ends at tick 100
/// with a message and `end` (`Win` or `Lose` of player 0). The message of tick 3 is not about the end.
fn short_mission(end: &str) -> String {
    format!(
        r#"(
    name: "short",
    map: "m1",
    seed: 7,
    players: [
        (id: 0, faction: Meridian, credits: 0, objects: [
            (role: "construction_center", cell: (12, 68)),
            (role: "power_plant", cell: (20, 68), name: Some("mine")),
        ]),
        (id: 1, faction: Veyran, credits: 0, objects: [
            (role: "construction_center", cell: (72, 14)),
            (role: "power_plant", cell: (67, 36), name: Some("theirs_1")),
            (role: "rifleman", cell: (65, 40), name: Some("theirs_2")),
        ]),
    ],
    triggers: [
        (name: "losses", lifetime: Once, events: [Time(ticks: 3)], actions: [
            Message(text: "The first shots."),
            Destroy(object: "mine"), Destroy(object: "theirs_1"), Destroy(object: "theirs_2"),
        ]),
        (name: "end", lifetime: Once, events: [Time(ticks: 100)], actions: [
            Message(text: "MIRA: That is the end of it."), {end}(player: 0),
        ]),
    ],
)"#
    )
}

/// Makes `files` the missions of the runner's campaign, the first ones in order; the rest is not built. The progress
/// is kept in `dir`.
fn set_missions(r: &mut Runner, files: &[&str], dir: &Path) {
    for (i, m) in r.campaign.campaign.missions.iter_mut().enumerate() {
        m.mission = files.get(i).map(|f| (*f).to_owned());
        // The briefing has a test of its own.
        m.scene = None;
    }
    r.campaign.progress = ProgressStore::new(Some(progress_file(dir)));
}

fn progress_file(dir: &Path) -> PathBuf {
    dir.join("campaign.ron")
}

fn progress_text(dir: &Path) -> Option<String> {
    std::fs::read_to_string(progress_file(dir)).ok()
}

/// Two short missions in `dir`, the first one won and the second one lost, as paths of a campaign.
fn short_missions(dir: &Scratch) -> [String; 2] {
    ["Win", "Lose"].map(|end| {
        let path = dir.join(format!("{end}.ron"));
        std::fs::write(&path, short_mission(end)).unwrap();
        path.to_string_lossy().replace('\\', "/")
    })
}

/// What a frame does at the sim's `tick`: the snapshot, the end of the mission, the notes.
fn frame_at(r: &mut Runner, tick: u64) {
    step_to(r, tick);
    r.poll_mission_end();
    let _ = r.mission.frame(&r.sim, commands::LOCAL_PLAYER, 0, 0);
}

fn model(r: &Runner) -> Model {
    let fit = Fit {
        rows: 14,
        columns: 2,
    };
    r.menu.model(fit).expect("a menu is open")
}

/// The plain texts of the model: notes, and the first control of a row with its label.
fn says(m: &Model) -> Vec<String> {
    m.rows
        .iter()
        .map(|row| match row {
            Row::Heading(t) | Row::Note(t) => t.clone(),
            Row::Setting { label, controls } => format!("{label}: {}", controls[0].text),
            Row::Spacer => String::new(),
        })
        .collect()
}

fn states(r: &Runner) -> Vec<MissionState> {
    r.menu.mission_rows().iter().map(|m| m.state).collect()
}

/// The whole way by clicks: the list, Start, the win with its result, Continue to the next mission, the loss, Try
/// again, and back to the list where the first mission is done. The progress is written once, at the win.
#[test]
fn a_campaign_by_clicks_from_the_list_to_the_next_mission_and_back() {
    use MissionState::{Done, Locked, NotBuilt, Open};
    let dir = scratch("campaign_clicks");
    let [won, lost] = short_missions(&dir);
    let mut r = runner("--menu start");
    r.menu.open_start();
    set_missions(&mut r, &[&won, &lost], &dir);

    assert_eq!(click(&mut r, Item::OpenCampaign), []);
    assert_eq!(r.menu.stack(), [Screen::Start, Screen::Campaign]);
    assert_eq!(states(&r)[..3], [Open, Locked, NotBuilt]);
    assert_eq!(model(&r).title, "Campaign: The Meridian Compact");
    // A mission that is locked can be read about, not started.
    click(&mut r, Item::PickMission(1));
    assert_eq!(click(&mut r, Item::StartMission), []);
    assert!(r.menu.is_open() && r.pristine);
    click(&mut r, Item::PickMission(0));
    assert_eq!(click(&mut r, Item::StartMission), []);
    assert!(!r.menu.is_open() && !r.pristine);
    assert_eq!(r.options.match_file, Some(Some(PathBuf::from(&won))));
    assert_eq!(r.options.ai_level, None);

    frame_at(&mut r, 99);
    assert_eq!(r.mission_end, EndStage::Playing);
    // The end is seen: the win is written, the banner of a skirmish does not show, the screen waits.
    frame_at(&mut r, 110);
    assert_eq!(r.snap.match_result().map(|m| m.tick), Some(Tick(100)));
    assert!(matches!(r.mission_end, EndStage::Ending { mission: 0, .. }));
    assert_eq!(r.banner_result(), None);
    let written = progress_text(&dir).expect("the win is written at once");
    assert!(written.contains("F1-M01"), "{written}");
    frame_at(&mut r, 139);
    assert!(!r.menu.is_open(), "the delay is 40 ticks");
    frame_at(&mut r, 140);
    assert_eq!(r.menu.stack(), [Screen::MissionResult]);
    assert_eq!(r.banner_result(), None);
    let shown = model(&r);
    assert_eq!(shown.title, "Mission accomplished");
    assert_eq!(
        says(&shown),
        [
            "Ashes at First Light",
            "MIRA: That is the end of it.",
            "Time: 0:05",
            "Own losses: 1",
            "Enemy losses: 2"
        ]
    );

    // Continue is the next mission, which the win has opened. It is lost: nothing is written.
    assert_eq!(click(&mut r, Item::NextMission), []);
    assert_eq!(r.options.match_file, Some(Some(PathBuf::from(&lost))));
    assert_eq!(r.mission_end, EndStage::Playing, "a new game, a new end");
    frame_at(&mut r, 105);
    frame_at(&mut r, 150);
    assert_eq!(model(&r).title, "Mission failed");
    assert_eq!(progress_text(&dir).as_ref(), Some(&written));
    // Try again is the same mission from its start.
    assert_eq!(click(&mut r, Item::Restart), []);
    assert_eq!(r.options.match_file, Some(Some(PathBuf::from(&lost))));
    assert_eq!(r.sim.latest().tick(), Tick(1), "a new game, one tick old");
    assert_eq!(r.mission_end, EndStage::Playing);
    frame_at(&mut r, 105);
    frame_at(&mut r, 150);
    // To the list: the start menu lies under it.
    assert_eq!(click(&mut r, Item::OpenCampaign), []);
    assert_eq!(r.menu.stack(), [Screen::Start, Screen::Campaign]);
    assert_eq!(states(&r)[..3], [Done, Open, NotBuilt]);
    assert_eq!(r.menu.chosen_mission(), Some(1), "the open one is chosen");
}

/// The shipped campaign as it is: its first mission is open in the list, and Start plays the real file on its own map, in
/// its own light, with its own messages.
#[test]
fn the_first_mission_of_the_shipped_campaign_starts_from_the_list() {
    use MissionState::{Locked, Open};
    let dir = scratch("campaign_m01");
    let mut r = runner("--menu start");
    r.menu.open_start();
    r.campaign.progress = ProgressStore::new(Some(progress_file(&dir)));
    click(&mut r, Item::OpenCampaign);
    assert_eq!(states(&r)[..2], [Open, Locked]);
    assert_eq!(r.menu.chosen_mission(), Some(0));
    assert_ne!(r.light.name(), "low_dusk", "the light before it");
    assert_eq!(click(&mut r, Item::StartMission), []);
    assert!(!r.menu.is_open());
    // The briefing plays first (WP12.8-7): the mission is not loaded, so none of its ticks run.
    assert!(r.briefing.playing.is_some());
    assert_ne!(
        r.save_identity.as_ref().map(|i| i.name.as_str()),
        Some("missions/f1_m01.ron")
    );
    assert!(r.pristine);
    // The sim is held: ticks that are asked for do not run.
    let before = r.sim.latest().tick();
    r.sim.advance(3);
    let ran = r
        .sim
        .wait_for_tick(Tick(before.0 + 3), Duration::from_millis(300));
    assert!(ran.is_none(), "a tick ran during the briefing");
    let skip = &mut r.briefing.playing.as_mut().unwrap().player;
    skip.skip_to_end();
    r.end_briefing();
    assert!(r.briefing.playing.is_none() && !r.pristine);
    assert_eq!(
        r.options.match_file,
        Some(Some(
            sf_engine::AssetRoot::resolve()
                .root()
                .join("missions/f1_m01.ron")
        ))
    );
    let name = r.save_identity.as_ref().map(|i| i.name.as_str());
    assert_eq!(name, Some("missions/f1_m01.ron"), "a save names it so");
    assert_eq!(r.light.name(), "low_dusk");
    frame_at(&mut r, 20);
    assert_eq!(
        r.mission.last_message(Tick(20), 40),
        Some("Objective: Establish a base: build a power plant and a barracks.")
    );
    assert_eq!(r.snap.match_result(), None);
    assert_eq!(r.mission_end, EndStage::Playing);
}

/// WP12.9-5: with the first mission done the second is open, and Start plays it in the game: three seats, one of them
/// the neutral one, and its own opening.
#[test]
fn the_second_mission_of_the_shipped_campaign_starts_from_the_list() {
    use MissionState::{Done, Open};
    let dir = scratch("campaign_m02");
    let mut r = runner("--menu start");
    r.menu.open_start();
    r.campaign.progress = ProgressStore::new(Some(progress_file(&dir)));
    r.campaign.progress.win("f1", "F1-M01");
    click(&mut r, Item::OpenCampaign);
    assert_eq!(states(&r)[..2], [Done, Open]);
    click(&mut r, Item::PickMission(1));
    assert_eq!(click(&mut r, Item::StartMission), []);
    assert!(!r.menu.is_open());
    assert!(
        r.briefing.playing.is_some(),
        "its briefing plays first (WP12.8-7)"
    );
    r.end_briefing();
    let name = r.save_identity.as_ref().map(|i| i.name.as_str());
    assert_eq!(name, Some("missions/f1_m02.ron"));
    frame_at(&mut r, 20);
    assert_eq!(
        r.mission.last_message(Tick(20), 40),
        Some("Objective: Keep the civilian technicians alive.")
    );
    assert_eq!(r.snap.match_result(), None);
    assert_eq!(r.mission_end, EndStage::Playing);
}

/// The first mission won: its file with triggers in front that give the base, take the patrol and the later group for
/// beaten and remove the camp (sixteen; one trigger takes sixteen actions), so the real mission's own triggers end
/// it. The result says the mission's own last words, and Continue opens the list.
#[test]
fn the_win_of_the_first_mission_is_kept_and_says_its_own_last_words() {
    let dir = scratch("campaign_m01_won");
    let real = sf_engine::AssetRoot::resolve()
        .root()
        .join("missions/f1_m01.ron");
    let text = std::fs::read_to_string(real).unwrap();
    let head = "    triggers: [\n";
    assert_eq!(text.matches(head).count(), 1);
    let camp: String = (2..=16)
        .map(|n| format!("Destroy(object: \"camp_{n}\"), "))
        .collect();
    let short = format!(
        "{head}(name: \"test_short\", lifetime: Once, events: [Time(ticks: 20)], actions: [\
         SetVariable(variable: \"has_power\", value: 1), \
         SetVariable(variable: \"has_barracks\", value: 1), \
         SetVariable(variable: \"patrol_down\", value: 1), \
         SetVariable(variable: \"raids_begun\", value: 1), \
         SetVariable(variable: \"raid_down\", value: 1), \
         Destroy(object: \"camp_1\")]),\n\
         (name: \"test_camp\", lifetime: Once, events: [Time(ticks: 20)], actions: [{camp}]),\n"
    );
    let path = dir.join("m01.ron");
    std::fs::write(&path, text.replace(head, &short)).unwrap();
    let path = path.to_string_lossy().replace('\\', "/");

    let mut r = runner("--menu start");
    r.menu.open_start();
    set_missions(&mut r, &[&path], &dir);
    click(&mut r, Item::OpenCampaign);
    assert_eq!(click(&mut r, Item::StartMission), []);
    frame_at(&mut r, 60);
    let end = r.snap.match_result().expect("the camp is gone").tick.0;
    assert!((20..60).contains(&end), "tick {end}");
    assert!(progress_text(&dir).expect("written").contains("F1-M01"));
    frame_at(&mut r, end + 40);
    let shown = model(&r);
    assert_eq!(shown.title, "Mission accomplished");
    let lines = says(&shown);
    assert_eq!(lines[0], "Ashes at First Light");
    assert!(lines[1].starts_with("MIRA: Junction clear."), "{lines:?}");
    assert_eq!(lines[3..], ["Own losses: 0", "Enemy losses: 16"]);
    click(&mut r, Item::NextMission);
    assert_eq!(r.menu.stack(), [Screen::Start, Screen::Campaign]);
    assert_eq!(
        states(&r)[..2],
        [MissionState::Done, MissionState::NotBuilt]
    );
}

/// Continue with no mission to play next opens the list; the result waits for a menu that is open at the end.
#[test]
fn continue_without_a_next_mission_opens_the_list_and_an_open_menu_is_waited_for() {
    let dir = scratch("campaign_last");
    let [won, _] = short_missions(&dir);
    let mut r = runner("--menu start");
    set_missions(&mut r, &[&won], &dir);
    r.apply_to_game(vec![Outcome::StartMission { mission: 0 }]);
    r.menu.close_over_load();
    frame_at(&mut r, 110);
    step_to(&mut r, 150);
    let out = r.menu.open_pause();
    r.apply_to_game(out);
    r.poll_mission_end();
    assert_eq!(r.menu.stack(), [Screen::Pause], "the pause menu stays");
    click(&mut r, Item::Resume);
    r.poll_mission_end();
    assert_eq!(r.menu.stack(), [Screen::MissionResult]);
    click(&mut r, Item::NextMission);
    assert_eq!(r.menu.stack(), [Screen::Start, Screen::Campaign]);
    assert_eq!(
        states(&r)[..2],
        [MissionState::Done, MissionState::NotBuilt]
    );
}

/// The progress is written for a mission that is won after a load, but not for a game that was loaded with its result,
/// not for a replay, and a second win changes nothing in the file.
#[test]
fn a_replay_and_a_game_loaded_as_won_write_no_progress() {
    let dir = scratch("campaign_saves");
    let (early, late) = (dir.join("early.sfsave"), dir.join("late.sfsave"));
    let mut r = runner("--menu start");
    set_missions(&mut r, &[HOLD], &dir);
    r.apply_to_game(vec![Outcome::StartMission { mission: 0 }]);
    r.menu.close_over_load();
    step_to(&mut r, 300);
    save_now(&mut r, &early).unwrap();
    step_to(&mut r, 620);
    save_now(&mut r, &late).unwrap();
    assert_eq!(progress_text(&dir), None, "no frame has seen the result");

    // Loaded with its result: the banner says it, nothing is written.
    let mut decided = runner(&format!("--load {}", late.display()));
    set_missions(&mut decided, &[HOLD], &dir);
    frame_at(&mut decided, 700);
    frame_at(&mut decided, 760);
    assert_eq!(decided.mission_end, EndStage::Other);
    assert!(decided.banner_result().is_some() && !decided.menu.is_open());
    assert_eq!(progress_text(&dir), None);

    // Watched from its start.
    let mut watch = runner(&format!("--match --replay {}", late.display()));
    set_missions(&mut watch, &[HOLD], &dir);
    step_to(&mut watch, 610);
    assert!(watch.snap.match_result().is_some());
    watch.poll_mission_end();
    assert_eq!(watch.mission_end, EndStage::Other);
    assert_eq!(progress_text(&dir), None);

    // Loaded before the end and won: that is a win.
    let mut loaded = runner(&format!("--load {}", early.display()));
    set_missions(&mut loaded, &[HOLD], &dir);
    frame_at(&mut loaded, 610);
    assert!(progress_text(&dir).expect("written").contains("F1-M01"));

    // Won again: the file keeps every byte, also one the game would not write.
    let own = "/* kept */ (format: 1, done: {\"f1\": [\"F1-M01\"]})";
    std::fs::write(progress_file(&dir), own).unwrap();
    let mut again = runner(&format!("--load {}", early.display()));
    set_missions(&mut again, &[HOLD], &dir);
    frame_at(&mut again, 610);
    assert!(matches!(again.mission_end, EndStage::Ending { .. }));
    assert_eq!(progress_text(&dir).as_deref(), Some(own));
}

/// A match that is not a mission of the campaign keeps its banner and writes nothing.
#[test]
fn another_match_keeps_its_banner_and_writes_no_progress() {
    let dir = scratch("campaign_other");
    let mission = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(HOLD)
        .canonicalize()
        .unwrap();
    let mut r = runner(&format!("--match {}", mission.display()));
    set_missions(&mut r, &[], &dir);
    frame_at(&mut r, 610);
    frame_at(&mut r, 700);
    assert_eq!(r.mission_end, EndStage::Other);
    assert_eq!(r.banner_result(), r.snap.match_result());
    assert!(!r.menu.is_open() && progress_text(&dir).is_none());
}

/// A mission that does not start after all (its file went bad since the list was read) brings the list back and says
/// so, without a path; a broken one cannot be started at all.
#[test]
fn a_mission_that_cannot_start_brings_the_list_back() {
    let dir = scratch("campaign_broken");
    let [won, _] = short_missions(&dir);
    let mut r = runner("--menu start");
    r.menu.open_start();
    set_missions(&mut r, &[&won], &dir);
    click(&mut r, Item::OpenCampaign);
    std::fs::write(&won, "not a mission").unwrap();
    click(&mut r, Item::StartMission);
    assert_eq!(r.menu.stack(), [Screen::Start, Screen::Campaign]);
    let shown = model(&r);
    let notice = shown.notice.as_ref().expect("a line");
    assert_eq!(
        (notice.text.as_str(), notice.warn),
        ("This mission cannot be played", true)
    );
    assert_eq!(states(&r)[0], MissionState::Broken);
    assert!(shown.footer[0].item == Item::StartMission && !shown.footer[0].enabled);
    assert_eq!(click(&mut r, Item::StartMission), []);
    assert!(r.menu.is_open());
}

/// The progress lies beside the settings file, and the list says when it cannot be read; a win that cannot be written
/// is said on the result.
#[test]
fn the_progress_lies_beside_the_settings_and_its_trouble_is_said() {
    let dir = scratch("campaign_trouble");
    let mut r = runner("--menu start");
    r.menu.open_start();
    r.set_settings(
        Settings::default(),
        Store::new(Some(dir.join("settings.ron"))),
    );
    assert_eq!(
        r.campaign.progress.path(),
        Some(progress_file(&dir).as_path())
    );
    std::fs::write(progress_file(&dir), "(format: 9, done: 1)").unwrap();
    click(&mut r, Item::OpenCampaign);
    let notice = model(&r).notice.expect("a line");
    assert!(notice.warn && notice.text.contains("newer"), "{notice:?}");
    assert_eq!(r.campaign.progress.trouble(), Some(Trouble::Newer));

    // A folder in the place of the file: it cannot be read, so it is not written over.
    std::fs::remove_file(progress_file(&dir)).unwrap();
    std::fs::create_dir(progress_file(&dir)).unwrap();
    let [won, _] = short_missions(&dir);
    set_missions(&mut r, &[&won], &dir);
    r.apply_to_game(vec![Outcome::StartMission { mission: 0 }]);
    r.menu.close_over_load();
    frame_at(&mut r, 110);
    frame_at(&mut r, 150);
    let notice = model(&r).notice.expect("a line");
    assert_eq!(
        notice.text,
        "Progress could not be saved; it counts until you quit"
    );
    assert!(progress_file(&dir).is_dir());
    // The place is free again: the list still says it, and the next win writes both.
    std::fs::remove_dir(progress_file(&dir)).unwrap();
    click(&mut r, Item::NextMission);
    assert_eq!(states(&r)[0], MissionState::Done, "it counts until then");
    assert_eq!(r.campaign.progress.trouble(), Some(Trouble::Unsaved));
    r.campaign.progress.win("f1", "F1-M02");
    let text = progress_text(&dir).expect("written");
    assert!(text.contains("F1-M01") && text.contains("F1-M02"), "{text}");
}

/// A draw (`Win` and `Lose` of the player in one tick, docs/rules/triggers.md) is a mission that was not won.
#[test]
fn a_draw_is_a_failed_mission_and_writes_no_progress() {
    let dir = scratch("campaign_draw");
    let path = dir.join("draw.ron");
    std::fs::write(&path, short_mission("Win(player: 0), Lose")).unwrap();
    let path = path.to_string_lossy().replace('\\', "/");
    let mut r = runner("--menu start");
    set_missions(&mut r, &[&path], &dir);
    r.apply_to_game(vec![Outcome::StartMission { mission: 0 }]);
    r.menu.close_over_load();
    frame_at(&mut r, 110);
    assert_eq!(
        r.snap.match_result().map(|m| m.verdict),
        Some(sf_sim::Verdict::Draw)
    );
    frame_at(&mut r, 150);
    assert_eq!(model(&r).title, "Mission failed");
    assert_eq!(progress_text(&dir), None);
}

/// A run without menus (a benchmark of a mission) writes no progress and opens no result.
#[test]
fn a_run_without_menus_writes_no_progress() {
    let dir = scratch("campaign_no_menus");
    let [won, _] = short_missions(&dir);
    let mut r = runner("--menu start");
    set_missions(&mut r, &[&won], &dir);
    r.apply_to_game(vec![Outcome::StartMission { mission: 0 }]);
    r.menu.close_over_load();
    r.menus = false;
    frame_at(&mut r, 110);
    frame_at(&mut r, 150);
    assert!(r.snap.match_result().is_some());
    assert_eq!(r.mission_end, EndStage::Other);
    assert!(!r.menu.is_open());
    assert_eq!(progress_text(&dir), None);
}

/// A scene that is not there is skipped with a warning: the mission starts at once.
#[test]
fn a_missing_briefing_scene_starts_the_mission_at_once() {
    let dir = scratch("campaign_no_scene");
    let [won, _] = short_missions(&dir);
    let mut r = runner("--menu start");
    r.menu.open_start();
    set_missions(&mut r, &[&won], &dir);
    r.campaign.campaign.missions[0].scene = Some("assets/scenes/briefing/none.ron".into());
    r.apply_to_game(vec![Outcome::StartMission { mission: 0 }]);
    assert!(r.briefing.playing.is_none() && !r.pristine);
    assert_eq!(r.options.match_file, Some(Some(PathBuf::from(&won))));
}

/// A scene of the shipped campaign on the first test mission, and the mission started.
fn start_with_briefing(r: &mut Runner, won: &str, dir: &Path) {
    set_missions(r, &[won], dir);
    r.campaign.campaign.missions[0].scene = Some("assets/scenes/briefing/f1_m01.ron".into());
    r.apply_to_game(vec![Outcome::StartMission { mission: 0 }]);
    assert!(r.briefing.playing.is_some());
}

/// A silent audio system with the music at 0.8.
fn silent_audio() -> sf_audio::AudioSystem {
    let mut audio = sf_audio::AudioSystem::silent(sf_engine::AssetRoot::resolve().root());
    audio.set_category_volume(sf_audio::Category::Music, 0.8);
    audio
}

fn music(r: &Runner) -> f32 {
    let audio = r.audio.as_ref().expect("audio");
    audio.category_volume(sf_audio::Category::Music)
}

#[test]
fn the_music_is_turned_down_for_the_briefing_and_given_back() {
    let dir = scratch("campaign_briefing_duck");
    let [won, _] = short_missions(&dir);
    let mut r = runner("--menu start");
    r.audio = Some(silent_audio());
    start_with_briefing(&mut r, &won, &dir);
    assert_eq!(music(&r), 0.2);
    r.end_briefing();
    assert_eq!(music(&r), 0.8);
}

/// The sound that is still being opened when the briefing begins comes in during it, and is turned down too.
#[test]
fn the_sound_that_comes_during_a_briefing_is_taken_and_ducked() {
    let dir = scratch("campaign_briefing_sound");
    let [won, _] = short_missions(&dir);
    let mut r = runner("--menu start");
    let saved = r.menu.settings().sound.clone();
    let job = boot::job("t", move || {
        let root = sf_engine::AssetRoot::resolve().root().to_path_buf();
        let mut audio = sf_audio::AudioSystem::silent(&root);
        let (fx, warning, base) =
            crate::fx_sound::start_audio_with(&root, None, &saved, &mut audio);
        audio.set_category_volume(sf_audio::Category::Music, 0.8);
        boot::Sound {
            audio,
            fx,
            warning,
            base,
            saved,
        }
    });
    let until = Instant::now() + Duration::from_secs(20);
    while !job.is_finished() {
        assert!(Instant::now() < until, "the sound did not come");
        std::thread::sleep(Duration::from_millis(5));
    }
    r.start.sound = Some(job);
    start_with_briefing(&mut r, &won, &dir);
    assert!(r.audio.is_none());
    let root = sf_engine::AssetRoot::resolve().root().to_path_buf();
    r.briefing_background(&root);
    assert_eq!(music(&r), 0.2);
    r.briefing_background(&root);
    assert_eq!(music(&r), 0.2, "turned down once");
}

#[test]
fn the_end_of_the_scene_starts_the_mission_by_itself() {
    let dir = scratch("campaign_briefing_end");
    let [won, _] = short_missions(&dir);
    let mut r = runner("--menu start");
    start_with_briefing(&mut r, &won, &dir);
    r.end_briefing_if_over();
    assert!(r.briefing.playing.is_some() && r.pristine);
    let briefing = r.briefing.playing.as_mut().unwrap();
    briefing.press(sf_cutscene::Key::Space);
    r.frames = 100;
    r.end_briefing_if_over();
    assert!(r.briefing.playing.is_none() && !r.pristine);
    assert_eq!(r.frames, 0, "the frame report starts afresh");
}

#[test]
fn the_briefing_flag_opens_it_and_leaves_no_start_menu_over_the_mission() {
    let mut r = runner("--briefing F1-M01");
    assert!(r.menu.is_open());
    r.open_asked_briefing();
    assert!(r.briefing.playing.is_some() && !r.menu.is_open());
    r.end_briefing();
    assert!(!r.menu.is_open() && !r.pristine);
    let name = r.save_identity.as_ref().map(|i| i.name.as_str());
    assert_eq!(name, Some("missions/f1_m01.ron"));
}

#[test]
fn try_again_does_not_play_the_briefing_again() {
    let dir = scratch("campaign_briefing_again");
    let [won, _] = short_missions(&dir);
    let mut r = runner("--menu start");
    start_with_briefing(&mut r, &won, &dir);
    r.end_briefing();
    r.apply_to_game(vec![Outcome::Restart]);
    assert!(r.briefing.playing.is_none() && !r.pristine);
    assert_eq!(r.options.match_file, Some(Some(PathBuf::from(&won))));
}

/// WP12.8-9: the level of the campaign screen reaches the mission; a save keeps it and loads into a session that is at
/// another level, and Normal carries no tag.
#[test]
fn the_chosen_difficulty_starts_the_mission_and_stays_with_its_save() {
    use sf_bridge::Difficulty::{Easy, Hard, Normal};
    let dir = scratch("campaign_difficulty");
    let mut r = runner("--menu start");
    r.menu.open_start();
    r.campaign.progress = ProgressStore::new(Some(progress_file(&dir)));
    click(&mut r, Item::OpenCampaign);
    assert_eq!(r.menu.difficulty(), Normal);
    for level in [Hard, Easy] {
        click(&mut r, Item::CycleDifficulty);
        assert_eq!(r.menu.difficulty(), level);
    }
    click(&mut r, Item::StartMission);
    r.end_briefing();
    let tag = |r: &Runner| r.save_identity.as_ref().and_then(|i| i.ai_level.clone());
    assert_eq!(tag(&r).as_deref(), Some("difficulty_easy"));
    step_to(&mut r, 20);
    let credits = |r: &Runner| r.snap.credits_of(crate::commands::LOCAL_PLAYER);
    assert_eq!(credits(&r), Some(3500));
    let file = dir.join("easy.sfsave");
    save_now(&mut r, &file).unwrap();
    // Another game at Normal, over which the save is loaded.
    let mission = sf_engine::AssetRoot::resolve()
        .root()
        .join("missions/f1_m01.ron");
    let mut other = runner(&format!("--match {}", mission.display()));
    assert_eq!(tag(&other), None);
    step_to(&mut other, 1);
    assert_eq!(credits(&other), Some(3000));
    other.load(&file).unwrap();
    assert_eq!(tag(&other).as_deref(), Some("difficulty_easy"));
    assert_eq!(credits(&other), Some(3500));
}

/// WP12.8-9: the panel shows the right texts at Easy and at Hard, in a new game and after a load. A level numbers
/// its messages differently from the file.
#[test]
fn the_messages_at_easy_and_hard_are_those_of_the_level() {
    use sf_bridge::Difficulty::{Easy, Hard};
    let shown = |r: &mut Runner| r.mission.frame(&r.sim, commands::LOCAL_PLAYER, 0, 0).1;
    let start = |name: &str, level: sf_bridge::Difficulty| {
        let mission = sf_engine::AssetRoot::resolve().root().join(name);
        let mut r = runner(&format!("--match {}", mission.display()));
        assert!(r.begin_with(Some(Scene::Match), level.tag(), Some(mission)));
        r
    };
    let dir = scratch("campaign_level_texts");
    // The level, and the tick its second patrol comes at.
    for (level, patrol) in [(Easy, 7_800), (Hard, 4_800)] {
        let mut r = start("missions/f1_m02.ron", level);
        step_to(&mut r, 2);
        assert_eq!(
            shown(&mut r),
            [
                "CAPTAIN ELIAN: A forged message can move an army as surely as a tank. The relay compound is lightly staffed, but the alarm will bring reinforcements.",
                "MIRA: Take the service path. Disable the transmitter and leave the civilian technicians alive.",
            ],
            "{level:?}"
        );
        let late = [
            "MIRA: Captain, a second patrol is coming down the eastern road. Not from the camp. They were already on their way before we arrived.",
            "CAPTAIN ELIAN: Let them come to us. Keep the infantry together at the base, and the harvester out of their line.",
        ];
        let mut r = start("missions/f1_m01.ron", level);
        step_to(&mut r, patrol - 10);
        shown(&mut r);
        let file = dir.join(format!("{level:?}.sfsave"));
        save_now(&mut r, &file).unwrap();
        step_to(&mut r, patrol + 2);
        // Five intro messages precede the two patrol lines; collect the frames as each 8 s window passes.
        let mut lines = r.mission.frame(&r.sim, commands::LOCAL_PLAYER, 8_001, 0).1;
        lines.extend(r.mission.frame(&r.sim, commands::LOCAL_PLAYER, 16_002, 0).1);
        lines.extend(r.mission.frame(&r.sim, commands::LOCAL_PLAYER, 24_003, 0).1);
        assert!(
            lines.ends_with(&late.map(String::from)),
            "{level:?}: {lines:?}"
        );
        r.load(&file).unwrap();
        step_to(&mut r, patrol + 2);
        let mut lines = r.mission.frame(&r.sim, commands::LOCAL_PLAYER, 8_001, 0).1;
        lines.extend(r.mission.frame(&r.sim, commands::LOCAL_PLAYER, 16_002, 0).1);
        lines.extend(r.mission.frame(&r.sim, commands::LOCAL_PLAYER, 24_003, 0).1);
        assert!(
            lines.ends_with(&late.map(String::from)),
            "{level:?}, loaded: {lines:?}"
        );
    }
}
