//! `--replay FILE` through the real runner (WP13.2a, `docs/rules/save.md` "WP13.2"): a save file and a record
//! replay on the sim thread, tick-exact, and a file that is not this build's game is refused before a tick runs.
//! Every file is made in the test, by a runner that plays (`--save-at`, `--record`); nothing is pinned.

use std::path::Path;

use super::replay::{
    Replay, announcer_allowed, clock_text, jump_target, measured_text, replay_hud, watch_after,
};
use super::save_tests::{
    differing, finish_save_at, human_script, play_script, rehash, runner, scratch, step_to,
    try_runner,
};
use super::*;
use crate::sim_thread::{ReplayVerdict, SimSaveError};
use sf_headless::savefile;
use sf_sim::{Command, PlayerId, Tick};

/// A save file of `m1_ai` at tick `at` with the human's opening of the pinned `match` scenario, and the exit of the
/// game that wrote it (played on to `at + 30`).
fn saved_game(dir: &Path, at: u64) -> (std::path::PathBuf, crate::sim_thread::SimExit) {
    let file = dir.join("game.sfsave");
    let mut first = runner(&format!("--match m1_ai --save-at {at} {}", file.display()));
    play_script(&mut first, &human_script(), at + 30);
    assert!(file.exists(), "the save was written");
    (file, first.sim.stop().clone())
}

/// The file at `path` with `change` applied to its bytes and its hash made right again: a hand-made file.
fn remade(path: &Path, name: &str, change: impl FnOnce(&mut Vec<u8>)) -> std::path::PathBuf {
    let mut bytes = std::fs::read(path).unwrap();
    bytes.truncate(bytes.len() - 8);
    change(&mut bytes);
    let out = path.with_file_name(name);
    std::fs::write(&out, rehash(bytes)).unwrap();
    out
}

/// Where `needle` first lies in the header's first 400 bytes.
fn find(bytes: &[u8], needle: &[u8]) -> usize {
    bytes[..400]
        .windows(needle.len())
        .position(|w| w == needle)
        .expect("the value is in section I")
}

/// `sf_game --match --replay SAVE`: the match and the AI level are the file's, the game starts without AIs and
/// plays the save's log from the start; at the save's tick the sim thread has the verdict `Proven`, the runner says
/// it once, and the checksum after every tick is the one of the game that wrote the file.
#[test]
fn a_save_file_replays_through_the_game_to_its_checksum() {
    let dir = scratch("exact");
    let at = 450;
    let (file, played) = saved_game(&dir, at);

    let mut replay = runner(&format!("--match --replay {}", file.display()));
    assert_eq!(replay.options.scene, Scene::Match);
    let named = replay.options.match_file.clone().flatten().unwrap();
    assert!(named.ends_with("matches/m1_ai.ron"), "{named:?}");
    assert_eq!(replay.poll_replay(), None, "nothing to say before the end");
    step_to(&mut replay, at);
    assert_eq!(replay.poll_replay(), Some(ReplayVerdict::Proven));
    assert_eq!(replay.poll_replay(), None, "said once");
    let counters = replay.sim.counters();
    assert_eq!(counters.thinks, 0, "the AI of the match file does not run");
    assert_eq!(counters.refused_in_replay, 0);
    assert_eq!(
        save_now_error(&mut replay, &dir.join("again.sfsave")),
        SimSaveError::NotAMatch.to_string(),
        "a replay is not saved"
    );
    let exit = replay.sim.stop().clone();
    let wrong = differing(&exit, &played, 0, at);
    assert!(
        wrong.is_empty(),
        "{} ticks differ: {:?}",
        wrong.len(),
        wrong.first()
    );
    std::fs::remove_dir_all(&*dir).ok();
}

fn save_now_error(r: &mut Runner, path: &Path) -> String {
    super::save_tests::save_now(r, path).unwrap_err()
}

/// A save file that is not this build's game is not proven: the stored checksum changed (as another build's
/// rules would change the end of the game) gives `Diverged`, with both numbers, said on the console.
#[test]
fn a_file_the_build_plays_differently_is_said_to_diverge() {
    let dir = scratch("diverged");
    let at = 120;
    let (file, _) = saved_game(&dir, at);
    let header = savefile::read_header(&std::fs::read(&file).unwrap()).unwrap();
    let wrong = header.checksum ^ 1;
    let bad = remade(&file, "other_end.sfsave", |b| {
        let i = find(b, &header.checksum.to_le_bytes());
        b[i..i + 8].copy_from_slice(&wrong.to_le_bytes());
    });
    let mut replay = runner(&format!("--match --replay {}", bad.display()));
    step_to(&mut replay, at);
    assert_eq!(
        replay.poll_replay(),
        Some(ReplayVerdict::Diverged {
            expected: wrong,
            got: header.checksum
        })
    );
    std::fs::remove_dir_all(&*dir).ok();
}

/// A record (`--record`) goes through the same feed: `--match --replay play.ron` gives the checksum of the game
/// that was recorded after every tick (the old replay sent its commands a tick ahead of the snapshot and could not),
/// holds at the record's last tick, and the verdict is `Unverified`: a record has no checksum.
#[test]
fn a_record_replays_tick_exact_through_the_game() {
    let dir = scratch("replay_record");
    let record = dir.join("play.ron");
    let end = 520;
    let mut first = runner(&format!("--match m1_ai --record {}", record.display()));
    play_script(&mut first, &human_script(), end);
    let played = first.sim.stop().clone();
    first.write_record(&played, None);
    assert!(record.exists());
    let scenario = sf_headless::scenario::Scenario::load(&record).unwrap();
    assert_eq!(scenario.ticks, end);
    assert!(
        scenario.recorded.iter().any(|c| c.player == 0)
            && scenario.recorded.iter().any(|c| c.player == 1),
        "the record holds the human's commands and the AI's"
    );

    let mut replay = runner(&format!("--match m1_ai --replay {}", record.display()));
    step_to(&mut replay, end);
    assert_eq!(replay.poll_replay(), Some(ReplayVerdict::Unverified));
    assert_eq!(
        replay.sim.counters().thinks,
        0,
        "the record holds the AI's commands"
    );
    let exit = replay.sim.stop().clone();
    let wrong = differing(&exit, &played, 0, end);
    assert!(
        wrong.is_empty(),
        "{} ticks differ: {:?}",
        wrong.len(),
        wrong.first()
    );
    // It holds: the thread has run no tick past the record's last.
    assert_eq!(exit.ticks, end);
    std::fs::remove_dir_all(&*dir).ok();
}

/// A replay of other rules, another match or level, or a damaged or missing file is refused before the game is
/// built, with the reason; a record that is no scenario too.
#[test]
fn a_replay_of_other_rules_or_another_match_is_refused() {
    let dir = scratch("replay_refused");
    let (file, _) = saved_game(&dir, 40);
    let bytes = std::fs::read(&file).unwrap();
    let header = savefile::read_header(&bytes).unwrap();
    let line = |f: &Path| format!("--match --replay {}", f.display());
    let refused = |line: &str| {
        try_runner(line)
            .err()
            .unwrap_or_else(|| panic!("{line} started"))
    };

    // The file plays.
    assert!(try_runner(&line(&file)).is_ok());

    // Other rules or assets: the digest in section `I` is not the fresh world's.
    let digest = remade(&file, "digest.sfsave", |b| {
        let i = find(b, &header.rules_digest.to_le_bytes());
        b[i] ^= 1;
    });
    let e = refused(&line(&digest));
    assert!(
        e.contains("cannot replay") && e.contains("rules or assets"),
        "{e}"
    );
    // Another match.
    let e = refused(&format!("--match m1 --replay {}", file.display()));
    assert!(e.contains("other match"), "{e}");
    // Another AI level.
    let e = refused(&format!("--match --ai hard --replay {}", file.display()));
    assert!(e.contains("other AI level"), "{e}");
    // Damaged and cut.
    let mut damaged = bytes.clone();
    damaged[bytes.len() / 2] ^= 1;
    std::fs::write(dir.join("damaged.sfsave"), &damaged).unwrap();
    let e = refused(&line(&dir.join("damaged.sfsave")));
    assert!(e.contains("cannot replay") && e.contains("damaged"), "{e}");
    std::fs::write(dir.join("cut.sfsave"), &bytes[..bytes.len() / 2]).unwrap();
    let e = refused(&line(&dir.join("cut.sfsave")));
    assert!(e.contains("cannot replay"), "{e}");
    // The save of a scenario is no match.
    let scenario = remade(&file, "scenario.sfsave", |b| {
        assert_eq!(b[13], 1, "kind: a match");
        b[13] = 0;
    });
    let e = refused(&line(&scenario));
    assert!(
        e.contains("not of a match") || e.contains("save of a scenario"),
        "{e}"
    );
    // A file that is not there, and one that is neither a save nor a record.
    let e = refused(&line(&dir.join("missing.sfsave")));
    assert!(e.contains("cannot read"), "{e}");
    std::fs::write(dir.join("text.ron"), "not a record").unwrap();
    let e = refused(&line(&dir.join("text.ron")));
    assert!(e.contains("cannot replay"), "{e}");
    std::fs::remove_dir_all(&*dir).ok();
}

/// `--load FILE --match` with no name (WP13.2a changed this: `take_identity` is shared with `--replay`): the bare
/// flag names no match file, so the file's own is taken, as when `--match` is left out. Before, the bare flag
/// stayed `Some(None)`. `--match NAME` of the same match still loads, and one of another match is refused.
#[test]
fn a_bare_match_with_load_takes_the_match_of_the_file() {
    let dir = scratch("bare-match");
    let (file, _) = saved_game(&dir, 40);
    let parse = |line: String| {
        crate::args::Options::parse(
            crate::args::Preset::Game,
            line.split_whitespace().map(str::to_owned),
        )
    };
    let mut bare = parse(format!("--load {} --match", file.display()));
    assert_eq!(bare.match_file, Some(None), "the bare flag as parsed");
    save::prepare_load(&mut bare).unwrap();
    let taken = bare.match_file.clone().flatten().expect("the file's match");
    assert!(taken.ends_with("m1_ai.ron"), "{}", taken.display());
    let mut left_out = parse(format!("--load {}", file.display()));
    save::prepare_load(&mut left_out).unwrap();
    assert_eq!(left_out.match_file, bare.match_file);

    let mut r = try_runner(&format!("--load {} --match", file.display())).unwrap();
    assert_eq!(r.sim.latest().tick(), sf_sim::Tick(40));
    r.sim.stop();
    let mut r = try_runner(&format!("--load {} --match m1_ai", file.display())).unwrap();
    r.sim.stop();
    let e = try_runner(&format!("--load {} --match m1", file.display()))
        .err()
        .expect("another match is refused");
    assert!(e.contains("other match"), "{e}");
}

// --- The viewer's controls through the runner (WP13.2b) --------------------------------------------------------

use sf_engine::input::{ActionState, Bindings, InputState};
use sf_engine::winit::event::ElementState;
use sf_engine::winit::keyboard::KeyCode;

use crate::menu::Outcome;
use crate::menu_look::MenuLook;
use crate::sim_thread::Speed;

/// The input of a frame where `keys` went down, under the shipped bindings.
fn frame_of(keys: &[KeyCode]) -> (InputState, ActionState) {
    let mut input = InputState::new();
    input.set_window_size(800, 600);
    for &k in keys {
        input.key_event(k, ElementState::Pressed, false);
    }
    let mut actions = ActionState::default();
    actions.update(&input, &Bindings::builtin());
    (input, actions)
}

/// One frame of the viewer's keys.
fn press(r: &mut Runner, keys: &[KeyCode]) {
    let (input, actions) = frame_of(keys);
    r.handle_replay_keys(&Keys::new(&input, &actions));
}

/// The sim thread has handled every message sent before this call.
fn barrier(r: &Runner) {
    let _ = r.sim.save(std::time::Duration::from_secs(120));
}

fn wait_jump(r: &Runner, n: u64) {
    let until = Instant::now() + std::time::Duration::from_secs(120);
    while r.sim.jumps_done() < n {
        assert!(Instant::now() < until, "the jump did not end");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// The runner of a replay of `m1_ai` saved at tick `at`, and the scratch directory that holds the file.
fn replay_runner(name: &str, at: u64) -> (Runner, Scratch) {
    let dir = scratch(name);
    let (file, _) = saved_game(&dir, at);
    (runner(&format!("--match --replay {}", file.display())), dir)
}

use super::save_tests::Scratch;

/// Every key of the viewer does what it says on the sim thread and in the runner's picture of it: hold, step,
/// the speed up and down, a jump (clipped at the end here), the choice of fog (the runner's picture follows it
/// also while the replay is held on one tick) and play again from the start.
#[test]
fn the_replay_keys_drive_the_sim_thread() {
    let at = 200;
    let (mut r, _dir) = replay_runner("keys", at);
    step_to(&mut r, 10);
    assert_eq!(r.replay.as_ref().unwrap().speed, Speed::One);
    press(&mut r, &[KeyCode::Space]);
    assert!(r.replay.as_ref().unwrap().held);
    press(&mut r, &[KeyCode::Period]);
    barrier(&r);
    assert_eq!(r.sim.latest().tick(), Tick(11), "one tick for one press");
    // The step key holds a replay that goes on, and Space lets it go again.
    press(&mut r, &[KeyCode::Space]);
    assert!(!r.replay.as_ref().unwrap().held);
    press(&mut r, &[KeyCode::Equal]);
    assert_eq!(r.replay.as_ref().unwrap().speed, Speed::Two);
    press(&mut r, &[KeyCode::Minus]);
    press(&mut r, &[KeyCode::Minus]);
    assert_eq!(r.replay.as_ref().unwrap().speed, Speed::Half);
    press(&mut r, &[KeyCode::NumpadAdd]);
    assert_eq!(r.replay.as_ref().unwrap().speed, Speed::One);

    // A jump: asked for once, ended when the sim thread says so (clipped at the end of this short file).
    press(&mut r, &[KeyCode::PageDown]);
    assert!(r.replay.as_ref().unwrap().jumping.is_some());
    wait_jump(&r, 1);
    r.poll_jump();
    assert!(r.replay.as_ref().unwrap().jumping.is_none());
    step_to(&mut r, at);
    assert_eq!(r.sim.latest().tick(), Tick(at));

    // Tab: the next view. The runner's snapshot carries it although no tick ran (the replay is at its end).
    press(&mut r, &[KeyCode::Tab]);
    assert_eq!(r.replay.as_ref().unwrap().watching, Some(PlayerId(1)));
    barrier(&r);
    r.pull_snapshot(Instant::now());
    assert_eq!(r.snap.watching(), Some(PlayerId(1)));
    assert_eq!(r.replay.as_ref().unwrap().shown, Some(PlayerId(1)));
    press(&mut r, &[KeyCode::Tab]);
    barrier(&r);
    r.pull_snapshot(Instant::now());
    assert_eq!(r.snap.watching(), None, "the whole map");
    assert_eq!(r.replay.as_ref().unwrap().shown, None);

    // Home: the replay plays again from its start, with the viewer's choices back at their start too.
    press(&mut r, &[KeyCode::PageDown]);
    wait_jump(&r, 2);
    press(&mut r, &[KeyCode::Home]);
    let replay = r.replay.as_ref().unwrap();
    assert_eq!(
        (replay.speed, replay.held, replay.jumping),
        (Speed::One, false, None)
    );
    assert_eq!(replay.watching, Some(PlayerId(0)));
    assert!(
        r.sim.latest().tick() <= Tick(1),
        "{:?}",
        r.sim.latest().tick()
    );
    assert!(r.options.replay.is_some());
    step_to(&mut r, 50);
}

/// Closing the pause menu does not let go of a replay the viewer paused, and the viewer's Space does not let go of
/// the pause menu's hold: the two are separate.
#[test]
fn closing_the_pause_menu_does_not_resume_a_replay_the_viewer_paused() {
    let (mut r, _dir) = replay_runner("two_holds", 200);
    step_to(&mut r, 10);
    press(&mut r, &[KeyCode::Space]);
    r.apply_to_game(vec![Outcome::Paused]);
    r.apply_to_game(vec![Outcome::Resumed]);
    r.sim.advance(3);
    barrier(&r);
    assert_eq!(r.sim.latest().tick(), Tick(10), "the viewer's hold stays");
    // The other way round: the menu holds, the viewer lets go, nothing runs.
    r.apply_to_game(vec![Outcome::Paused]);
    press(&mut r, &[KeyCode::Space]);
    r.sim.advance(3);
    barrier(&r);
    assert_eq!(r.sim.latest().tick(), Tick(10), "the menu's hold stays");
    r.apply_to_game(vec![Outcome::Resumed]);
    r.sim.advance(3);
    barrier(&r);
    assert_eq!(r.sim.latest().tick(), Tick(13));
}

/// No order, no building and no production leaves a replay, and each does in a game that is played: the sidebar's
/// click, a mode, the build key and the order keys, through the functions the frame calls.
#[test]
fn no_order_build_or_production_leaves_a_replay() {
    use crate::sidebar::Action as Click;
    let humans = |r: &Runner| {
        r.sim
            .save(std::time::Duration::from_secs(120))
            .map(|p| p.log.iter().filter(|c| c.player == PlayerId(0)).count())
    };
    let play = |r: &mut Runner| {
        step_to(r, 40);
        let snap = r.snap.clone();
        let own = snap
            .views()
            .iter()
            .find(|v| v.owner == crate::commands::LOCAL_PLAYER)
            .map(|v| v.id)
            .expect("an own object at the start");
        r.selection.click(&snap, Some(own), false);
        r.hud
            .push_sidebar_action_for_test(Click::Send(Command::Stop { ids: vec![own] }));
        r.hud
            .push_sidebar_action_for_test(Click::ToggleMode(crate::repair_mode::ToolMode::Repair));
        let (input, actions) = frame_of(&[KeyCode::KeyC, KeyCode::KeyB]);
        let keys = Keys::new(&input, &actions);
        r.handle_play_before_selection(&keys, Instant::now());
        r.handle_play_after_selection(&keys, RightClick::Order);
    };
    // A game that is played: the click and the key send commands, the mode is on.
    let mut game = runner("--match m1_ai");
    let before = humans(&game).unwrap();
    play(&mut game);
    barrier(&game);
    assert!(game.tool.is_some(), "the mode of the sidebar is on");
    assert!(humans(&game).unwrap() > before, "the click sent a command");
    assert!(
        game.tab_follow.has_seen(game.selection.ids()),
        "the handlers after the selection ran"
    );
    // A replay: none of it happens.
    let (mut r, _dir) = replay_runner("blocked", 200);
    play(&mut r);
    barrier(&r);
    assert!(r.tool.is_none());
    assert!(!r.build.is_active());
    assert!(
        !r.tab_follow.has_seen(r.selection.ids()),
        "the handlers after the selection did not run"
    );
    assert_eq!(r.sim.counters().refused_in_replay, 0, "not even sent");
    assert_eq!(
        r.hud.take_sidebar_actions().len(),
        2,
        "the clicks wait, unread"
    );
}

/// The words and the numbers of the line on the screen, from the shipped `menu_look.ron`, for every state of a
/// replay: playing (asked and measured speed), held, jumping, ended, and each verdict.
#[test]
fn the_replay_line_shows_mode_speed_and_tick() {
    let look = &MenuLook::embedded().replay;
    let mut replay = Replay::new(Tick(36_000));
    replay.speed = Speed::Four;
    // 72 ticks seen in the last second at 20 ticks a second of 1x: 3.6x.
    let hud = replay_hud(look, &replay, 15_200, 72);
    assert_eq!(
        hud.line,
        "REPLAY 4x (3.6x) · 12:40 / 30:00 · view: player 0"
    );
    assert_eq!(hud.verdict, None);
    replay.speed = Speed::Max;
    replay.watching = None;
    assert_eq!(
        replay_hud(look, &replay, 15_200, 400).line,
        "REPLAY max (20.0x) · 12:40 / 30:00 · view: whole map"
    );
    replay.held = true;
    assert_eq!(
        replay_hud(look, &replay, 15_200, 0).line,
        "REPLAY paused · 12:40 / 30:00 · tick 15200 · view: whole map"
    );
    replay.jumping = Some(0);
    assert_eq!(
        replay_hud(look, &replay, 15_200, 0).line,
        "REPLAY jumping · 12:40 / 30:00 · view: whole map"
    );
    replay.verdict = Some(ReplayVerdict::Proven);
    let ended = replay_hud(look, &replay, 36_000, 0);
    assert_eq!(ended.line, "REPLAY ended · 30:00 / 30:00 · view: whole map");
    let verdict = ended.verdict.unwrap();
    assert_eq!(
        (verdict.text.as_str(), verdict.colour, verdict.px),
        ("Replay complete", (140, 220, 150, 255), 22)
    );
    replay.verdict = Some(ReplayVerdict::Diverged {
        expected: 1,
        got: 2,
    });
    let verdict = replay_hud(look, &replay, 36_000, 0).verdict.unwrap();
    assert_eq!(
        (verdict.text.as_str(), verdict.colour),
        (
            "Replay diverged at the end: this build plays the game differently",
            (255, 110, 100, 255)
        )
    );
    replay.verdict = Some(ReplayVerdict::Unverified);
    let verdict = replay_hud(look, &replay, 36_000, 0).verdict.unwrap();
    assert_eq!(
        (verdict.text.as_str(), verdict.colour),
        (
            "Replay complete: the file has no checksum, nothing was checked",
            (255, 200, 110, 255)
        )
    );

    // Through the runner: a replay has the line with the time it stands at, a game that is played has none.
    let (mut r, _dir) = replay_runner("hud", 200);
    step_to(&mut r, 40);
    let hud = r.replay_hud().expect("a replay has a line");
    assert!(
        hud.line
            .starts_with("REPLAY 1x (0.0x) · 0:02 / 0:10 · view: player "),
        "{}",
        hud.line
    );
    step_to(&mut r, 200);
    r.poll_replay();
    assert_eq!(
        r.replay_hud().unwrap().verdict.map(|v| v.text),
        Some("Replay complete".to_owned())
    );
    assert!(runner("--match m1_ai").replay_hud().is_none());
}

/// The small rules of the viewer, with their numbers as literals: the order of the views, the clock, the jump
/// target, the measured speed and the speeds that have an announcer.
#[test]
fn the_rules_of_the_viewer_are_pinned() {
    let p = PlayerId;
    let players = [p(1), p(0), p(2)];
    assert_eq!(watch_after(Some(p(0)), &players, p(0)), Some(p(1)));
    assert_eq!(watch_after(Some(p(1)), &players, p(0)), Some(p(2)));
    assert_eq!(watch_after(Some(p(2)), &players, p(0)), None);
    assert_eq!(watch_after(None, &players, p(0)), Some(p(0)));
    assert_eq!(watch_after(Some(p(7)), &players, p(0)), Some(p(0)));
    assert_eq!(
        watch_after(Some(p(0)), &[p(0)], p(0)),
        None,
        "alone: its view, then the map"
    );
    assert_eq!(clock_text(15_200), "12:40");
    assert_eq!(clock_text(36_000), "30:00");
    assert_eq!(clock_text(0), "0:00");
    assert_eq!(clock_text(19), "0:00");
    assert_eq!(clock_text(20), "0:01");
    assert_eq!(jump_target(Tick(100), 1), Tick(1_300));
    assert_eq!(jump_target(Tick(100), 5), Tick(6_100));
    assert_eq!(measured_text(72), "3.6x");
    assert_eq!(measured_text(20), "1.0x");
    assert_eq!(measured_text(0), "0.0x");
    let allowed: Vec<bool> = Speed::ALL
        .iter()
        .map(|&s| announcer_allowed(s, Speed::Two))
        .collect();
    assert_eq!(allowed, [true, true, true, false, false, false]);
}

/// `--shots-tick` past the end of a replay is refused at startup (it would wait for a tick the replay never
/// reaches); at the end itself it is allowed.
#[test]
fn a_shots_tick_past_the_end_of_a_replay_is_refused() {
    let dir = scratch("shots_tick");
    let (file, _) = saved_game(&dir, 120);
    let shots = dir.join("shots");
    let line = |tick: u64| {
        format!(
            "--match --replay {} --shots {} --shots-tick {tick}",
            file.display(),
            shots.display()
        )
    };
    let err = try_runner(&line(121)).err().expect("refused");
    assert!(
        err.contains("--shots-tick 121 is past the end of the replay (tick 120)"),
        "{err}"
    );
    assert!(try_runner(&line(120)).is_ok());
    assert!(try_runner(&line(5)).is_ok());
}

/// Above 2x, and while a jump runs, the announcer is left alone (the render asks `announcer_quiet`); at 2x and
/// below, and in a game that is played, it speaks as usual.
#[test]
fn the_announcer_is_quiet_above_two_times_and_in_a_jump() {
    let (mut r, _dir) = replay_runner("announcer", 120);
    assert!(!r.announcer_quiet());
    for (speed, quiet) in [
        (Speed::Half, false),
        (Speed::Two, false),
        (Speed::Four, true),
        (Speed::Eight, true),
        (Speed::Max, true),
    ] {
        r.replay.as_mut().unwrap().speed = speed;
        assert_eq!(r.announcer_quiet(), quiet, "{speed:?}");
    }
    r.replay.as_mut().unwrap().speed = Speed::One;
    r.replay.as_mut().unwrap().jumping = Some(0);
    assert!(r.announcer_quiet(), "while jumping");
    assert!(!runner("--match m1_ai").announcer_quiet());
}

/// The sounds and the announcer start afresh after a jump, and when the speed comes back from a quiet one; while
/// quiet nothing is reset (WP13.2b, `poll_jump`).
#[test]
fn a_jump_and_the_return_from_quiet_reset_the_sounds_and_the_announcer() {
    use crate::announce::Announcement;
    let (mut r, _dir) = replay_runner("poll_reset", 200);
    step_to(&mut r, 10);
    let dirty = |r: &mut Runner| {
        r.announcer.raise(Announcement::StructureReady, 0);
        r.fx_sound.set_load_for_test(5.0, 100);
    };
    // Quiet: the poll notes it and resets nothing.
    r.replay.as_mut().unwrap().speed = Speed::Four;
    r.poll_jump();
    assert!(r.replay.as_ref().unwrap().quiet);
    dirty(&mut r);
    r.poll_jump();
    assert_eq!(r.announcer.pending(), [Announcement::StructureReady]);
    assert_eq!(r.fx_sound.load_for_test(), (5.0, 100));
    // Back at 2x: the announcer is cleared (the sounds are not: no jump).
    r.replay.as_mut().unwrap().speed = Speed::Two;
    r.poll_jump();
    assert!(!r.replay.as_ref().unwrap().quiet);
    assert!(r.announcer.pending().is_empty(), "reset on leaving quiet");
    // A jump: when it ends, both start afresh.
    press(&mut r, &[KeyCode::PageDown]);
    wait_jump(&r, 1);
    dirty(&mut r);
    r.poll_jump();
    assert!(r.replay.as_ref().unwrap().jumping.is_none());
    assert!(
        r.announcer.pending().is_empty(),
        "announcer reset by the jump"
    );
    assert_eq!(r.fx_sound.load_for_test(), (0.0, 0), "sounds reset");
}

/// The render asks the announcer to run only in a game that is played, and not while it is quiet.
#[test]
fn the_announcer_runs_only_when_a_match_is_not_quiet() {
    assert!(announcer_runs(true, false));
    assert!(!announcer_runs(true, true));
    assert!(!announcer_runs(false, false));
    assert!(!announcer_runs(false, true));
}

/// In a replay the announcer speaks for the file's own player only: not while another player's view, or the
/// whole map, is shown.
#[test]
fn the_announcer_is_quiet_for_the_view_of_another_player() {
    let (mut r, _dir) = replay_runner("announcer_view", 120);
    for (watching, quiet) in [
        (Some(crate::commands::LOCAL_PLAYER), false),
        (Some(PlayerId(1)), true),
        (None, true),
    ] {
        r.replay.as_mut().unwrap().watching = watching;
        assert_eq!(r.announcer_quiet(), quiet, "{watching:?}");
    }
}

/// "Play again" keeps a replay a replay; a game started from the menus of a replay session is a game that is
/// played, with its input and its saves.
#[test]
fn a_restart_keeps_the_replay_and_a_new_match_is_a_normal_one() {
    let (mut r, _dir) = replay_runner("restart", 120);
    step_to(&mut r, 10);
    r.ticks_shown = 99;
    r.apply_to_game(vec![Outcome::Restart]);
    assert_eq!(r.ticks_shown, 0, "the count of ticks shown starts again");
    assert!(r.options.replay.is_some(), "restart: still a replay");
    assert!(r.replay.is_some());
    assert!(r.replay_hud().is_some());
    // A replay draws no build deck, so a camera move lands in the middle of the window; a match has one
    // and the target lands above it (WP11.17i). No frame was drawn: the layout is made when it is asked.
    let lands_at = |r: &mut Runner, y: f64| {
        let target = DVec2::new(190.0, 190.0);
        r.camera.set_viewport(1280, 720);
        r.viewport = (1280, 720);
        r.centre_camera(1.0, target);
        let got = r.camera.ground_point(DVec2::new(640.0, y)).unwrap();
        assert!((got - target).length() < 0.01, "{got:?} at {y}");
    };
    assert!(!r.has_deck() && r.sidebar_model().is_none());
    lands_at(&mut r, 360.0);
    r.apply_to_game(vec![Outcome::StartMatch]);
    assert!(r.has_deck() && r.sidebar_model().is_some());
    lands_at(&mut r, 274.0);
    assert!(r.options.replay.is_none(), "a new match is no replay");
    assert!(r.replay.is_none());
    assert!(r.replay_hud().is_none());
    assert!(
        r.sim.save(std::time::Duration::from_secs(120)).is_ok(),
        "a normal match can be saved"
    );
    r.hud
        .push_sidebar_action_for_test(crate::sidebar::Action::ToggleMode(
            crate::repair_mode::ToolMode::Repair,
        ));
    let (input, actions) = frame_of(&[]);
    r.handle_play_before_selection(&Keys::new(&input, &actions), Instant::now());
    assert!(r.tool.is_some(), "the input of a game works again");
}

/// A fog switch on a held tick shows no new deaths: the same snapshot's deaths are not fed twice.
#[test]
fn a_view_switch_on_a_held_tick_feeds_no_deaths_again() {
    assert_eq!(deaths_for_feed(true, &[1, 2]), &[] as &[i32]);
    assert_eq!(deaths_for_feed(false, &[1, 2]), &[1, 2]);
    let (mut r, _dir) = replay_runner("view_feed", 200);
    step_to(&mut r, 30);
    barrier(&r);
    r.pull_snapshot(Instant::now());
    let (fed, ticks) = (r.anims.deaths_fed(), r.ticks);
    press(&mut r, &[KeyCode::Space]);
    press(&mut r, &[KeyCode::Tab]);
    barrier(&r);
    r.pull_snapshot(Instant::now());
    assert_eq!(r.snap.watching(), Some(PlayerId(1)));
    assert_eq!(r.ticks, ticks, "no tick ran");
    assert_eq!(r.anims.deaths_fed(), fed, "no death was fed again");
}

/// The human's opening of the pinned scenario as far as a barracks: the power plant at tick 1, and the barracks
/// asked for every 100 ticks from tick 300 until it can be placed (it needs the plant first), played to `to`.
pub(super) fn play_to_a_barracks(r: &mut Runner, to: u64) {
    let script = human_script();
    let (plant, barracks) = (script[0].1.clone(), script[2].1.clone());
    r.sim.send_at(Tick(1), PlayerId(0), plant);
    let mut now = r.sim.latest().tick().0;
    while now < to {
        if now >= 300 && now.is_multiple_of(100) {
            r.sim.send_at(Tick(now + 1), PlayerId(0), barracks.clone());
        }
        step_to(r, now + 1);
        if let Some(done) = r.poll_save() {
            done.unwrap();
        }
        now += 1;
    }
    finish_save_at(r);
}

/// The production key is read inside the replay's gate too: with an own factory selected it queues a unit in a
/// game that is played and sends nothing in a replay (a command sent would be counted as refused by the thread).
#[test]
fn the_production_key_does_nothing_in_a_replay() {
    let at = 2_500;
    let produce = |r: &mut Runner| {
        r.pull_snapshot(Instant::now());
        let snap = r.snap.clone();
        let own: Vec<_> = snap
            .views()
            .iter()
            .filter(|v| v.owner == crate::commands::LOCAL_PLAYER)
            .map(|v| v.id)
            .collect();
        for id in own {
            r.selection.click(&snap, Some(id), false);
            if crate::production_view::selected_factory(&snap, &r.selection).is_some() {
                break;
            }
        }
        assert!(
            crate::production_view::selected_factory(&snap, &r.selection).is_some(),
            "an own factory stands"
        );
        let (input, actions) = frame_of(&[KeyCode::KeyU]);
        r.handle_play_before_selection(&Keys::new(&input, &actions), Instant::now());
        barrier(r);
    };
    let humans = |r: &Runner| {
        r.sim
            .save(std::time::Duration::from_secs(120))
            .map(|p| p.log.iter().filter(|c| c.player == PlayerId(0)).count())
            .unwrap()
    };
    let dir = scratch("produce");
    let file = dir.join("game.sfsave");
    let mut game = runner(&format!("--match m1_ai --save-at {at} {}", file.display()));
    play_to_a_barracks(&mut game, at + 30);
    let before = humans(&game);
    produce(&mut game);
    assert!(humans(&game) > before, "the key queued a unit");
    let mut r = runner(&format!("--match --replay {}", file.display()));
    step_to(&mut r, at);
    produce(&mut r);
    assert_eq!(r.sim.counters().refused_in_replay, 0, "not even sent");
}

/// WP11.17i part two: a click on a picture of the selection panel, left or right, is the panel's: no order, no
/// structure placed, no selection begun. The same right click on the open ground beside it is an order.
#[test]
fn a_click_on_a_tile_of_the_panel_passes_no_order_through() {
    use sf_engine::winit::event::MouseButton;
    let mission = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/trigger_actions_defs/mission_game.ron")
        .canonicalize()
        .unwrap();
    let mut r = runner(&format!("--match {}", mission.display()));
    let map = make_map(&r.options).expect("the map loads");
    r.hud.bake_minimap_for_test(&map);
    let snap = r.snap.clone();
    for v in snap.views() {
        if v.owner == crate::commands::LOCAL_PLAYER {
            r.selection.click(&snap, Some(v.id), true);
        }
    }
    let commands = |r: &Runner| {
        barrier(r);
        let saved = r.sim.save(std::time::Duration::from_secs(120)).unwrap();
        let ours = saved.log.iter().filter(|c| c.player == PlayerId(0));
        ours.count()
    };
    // A frame with the pointer at `at` and `button` pressed: the HUD's frame, then the handlers of the game.
    let click = |r: &mut Runner, at: (f32, f32), button: MouseButton| {
        let mut input = InputState::new();
        input.set_window_size(1280, 720);
        input.cursor_moved(f64::from(at.0), f64::from(at.1));
        input.mouse_button(button, ElementState::Pressed);
        let mut actions = ActionState::default();
        actions.update(&input, &Bindings::builtin());
        let stats = r.frame_stats(Instant::now(), 1.0);
        let Some(crate::selection_panel::Panel::Group(group)) = &stats.panel else {
            panic!("two kinds are a group: {:?}", stats.panel)
        };
        assert_eq!(group.entries.len(), 2);
        let i = usize::from(button == MouseButton::Right) * 2;
        let mut pointer = sf_ui::UiInput {
            cursor: Some(at),
            ..sf_ui::UiInput::default()
        };
        (pointer.pressed[i], pointer.down[i]) = (true, true);
        let snap = r.snap.clone();
        r.hud.frame_from(
            pointer,
            r.viewport,
            1.0,
            &mut r.camera,
            &snap,
            &r.ghosts,
            stats,
            None,
        );
        // The ground under the pointer, as if nothing stood in between: only the panel can stop the click.
        r.hover.point = Some(sf_math::Vec2::from_ints(60, 40));
        let keys = Keys::new(&input, &actions);
        r.handle_play_before_selection(&keys, Instant::now());
        r.handle_play_after_selection(&keys, RightClick::Order);
    };
    r.frame_stats(Instant::now(), 1.0);
    let none = commands(&r);
    click(&mut r, (640.0, 300.0), MouseButton::Right);
    let ordered = commands(&r);
    assert!(ordered > none, "a right click on the ground is an order");
    // The first picture of the group: 8 px inside the plate, on its lowest row.
    let slot = r.hud.layout().unwrap().selection_slot.unwrap();
    let tile = (slot.x + 20.0, slot.bottom() - 30.0);
    for button in [MouseButton::Left, MouseButton::Right] {
        click(&mut r, tile, button);
        assert!(
            r.hud.pointer_over_ui(),
            "{button:?}: the pointer is on the panel"
        );
        assert_eq!(commands(&r), ordered, "{button:?} went through the panel");
        assert_eq!(r.selection.len(), 2, "{button:?}");
        assert!(!select_press_starts_selection(
            r.hud.pointer_over_ui(),
            false,
            false
        ));
    }
    // With a structure chosen the left click on the panel places nothing.
    r.build.cycle();
    assert!(r.build.is_active());
    click(&mut r, tile, MouseButton::Left);
    assert_eq!(commands(&r), ordered, "a structure went through the panel");
    // The same click on the open ground does place it.
    click(&mut r, (640.0, 300.0), MouseButton::Left);
    assert_eq!(
        commands(&r),
        ordered + 1,
        "a left click on the ground places the structure"
    );
}

/// A tool, not a test: writes a save of `m1_ai` at tick 1200 whose stored end checksum is wrong, to the path in
/// `SF_DIVERGED_OUT`, for the screenshot of the diverged verdict (`docs/screenshots/wp13.2b/`).
#[test]
#[ignore = "writes a file for a screenshot"]
fn write_a_diverged_file_for_the_screenshot() {
    let out = std::env::var("SF_DIVERGED_OUT").expect("SF_DIVERGED_OUT");
    let dir = scratch("diverged_shot");
    let (file, _) = saved_game(&dir, 1_200);
    let header = savefile::read_header(&std::fs::read(&file).unwrap()).unwrap();
    let wrong = header.checksum ^ 1;
    let bad = remade(&file, "bad.sfsave", |b| {
        let i = find(b, &header.checksum.to_le_bytes());
        b[i..i + 8].copy_from_slice(&wrong.to_le_bytes());
    });
    std::fs::copy(bad, out).unwrap();
}

/// A game started from the menu of a replay session that has not started its sim yet is not taken for the replay as
/// it stands (the fast path of `begin` is for scenes without a replay).
#[test]
fn a_pristine_replay_session_still_builds_a_new_match_anew() {
    let (mut r, _dir) = replay_runner("pristine", 120);
    // The state where the fast path would apply: not started, the plain match. (`prepare_replay` names the file's
    // match, which already keeps a replay session off it; the guard is the second line.)
    r.pristine = true;
    r.options.match_file = Some(None);
    r.apply_to_game(vec![Outcome::StartMatch]);
    assert!(r.options.replay.is_none());
    assert!(
        r.replay.is_none(),
        "built anew, not the replay started as it stands"
    );
}

/// Tab forgets what the old view remembered (review of WP13.2b): no ghost of the previous view remains, and the fog the
/// terrain and the minimap had is uploaded again. The ghosts are planted where the new view does not see, so only the
/// forgetting can take them away.
#[test]
fn a_view_switch_forgets_the_ghosts_and_the_fog_of_the_old_view() {
    use crate::fog_view::{FogApplied, Ghost, GhostBook};
    let (mut r, _dir) = replay_runner("view_ghosts", 200);
    step_to(&mut r, 30);
    barrier(&r);
    r.pull_snapshot(Instant::now());
    press(&mut r, &[KeyCode::Space]);
    let template = r.snap.views()[0];
    let (w, h) = r.snap.map_size();
    let planted: Vec<Ghost> = (0..w)
        .step_by(4)
        .flat_map(|x| (0..h).step_by(4).map(move |y| (x, y)))
        .enumerate()
        .map(|(k, (x, y))| Ghost {
            id: sf_sim::EntityId::new(1_000_000 + k as u32, 7),
            kind: template.kind,
            owner: PlayerId(1),
            anchor: sf_sim::Cell::new(x, y),
            width: 1,
            height: 1,
            pos: template.pos,
            facing: template.facing,
            stage: sf_data::damage::Stage::Intact,
            shape: 0,
        })
        .collect();
    let cells: Vec<_> = planted.iter().map(|g| g.anchor).collect();
    r.ghosts = GhostBook::restored(planted);
    r.fog_applied = FogApplied {
        terrain: Some(7),
        minimap: Some(7),
    };
    press(&mut r, &[KeyCode::Tab]);
    barrier(&r);
    r.pull_snapshot(Instant::now());
    assert_eq!(r.snap.watching(), Some(PlayerId(1)));
    assert!(
        cells.iter().any(|&c| !r.snap.is_visible(c)),
        "some planted ghost lies out of the new view's sight"
    );
    assert!(
        r.ghosts.records().all(|g| g.id.index() < 1_000_000),
        "a ghost of the old view remains"
    );
    assert_eq!(r.fog_applied, FogApplied::default());
}

/// Home after a step and a jump plays the replay again from its start, and it ends `Proven` with the checksum of
/// every tick the game that wrote the file had (review of WP13.2b).
#[test]
fn a_restart_after_a_step_and_a_jump_replays_to_proven() {
    let at = 200;
    let dir = scratch("restart_proven");
    let (file, played) = saved_game(&dir, at);
    let mut r = runner(&format!("--match --replay {}", file.display()));
    step_to(&mut r, 10);
    press(&mut r, &[KeyCode::Space]);
    press(&mut r, &[KeyCode::Period]);
    barrier(&r);
    press(&mut r, &[KeyCode::Space]);
    press(&mut r, &[KeyCode::PageDown]);
    wait_jump(&r, 1);
    r.poll_jump();
    let _ = r.poll_replay();
    press(&mut r, &[KeyCode::Home]);
    step_to(&mut r, at);
    assert_eq!(r.poll_replay(), Some(ReplayVerdict::Proven));
    let exit = r.sim.stop().clone();
    let wrong = differing(&exit, &played, 0, at);
    assert!(
        wrong.is_empty(),
        "{} ticks differ: {:?}",
        wrong.len(),
        wrong.first()
    );
    std::fs::remove_dir_all(&*dir).ok();
}

/// WP11.17m-3: the radar's beam turns with the clock, and "Reduce motion" stops it.
#[test]
fn reduce_motion_stops_the_beam_of_the_map() {
    let mission = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/trigger_actions_defs/mission_game.ron")
        .canonicalize()
        .unwrap();
    let mut r = runner(&format!("--match {}", mission.display()));
    let mut with = |reduce_motion: bool| {
        let settings = crate::settings::Settings {
            reduce_motion,
            ..r.menu.settings().clone()
        };
        r.menu.set_settings(settings);
        r.frame_stats(Instant::now(), 1.0).motion_ms
    };
    assert!(with(false).is_some());
    assert_eq!(with(true), None);
}

/// WP11.19a: "Reduce motion" of the settings holds the moving water too; the switch is read every frame.
#[test]
fn reduce_motion_holds_the_water() {
    let mut r = runner("--sandbox");
    let mut with = |reduce_motion: bool| {
        let settings = crate::settings::Settings {
            reduce_motion,
            ..r.menu.settings().clone()
        };
        r.menu.set_settings(settings);
        r.water_time(0.7)
    };
    let moving = with(false);
    assert!(moving > 0.0, "{moving}");
    assert_eq!(with(true), 0.0);
    assert_eq!(with(false), moving);
}
