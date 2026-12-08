//! `--replay FILE` through the real runner (WP13.2a, `docs/rules/save.md` "WP13.2"): a save file and a record
//! replay on the sim thread, tick-exact, and a file that is not this build's game is refused before a tick runs.
//! Every file is made in the test, by a runner that plays (`--save-at`, `--record`); nothing is pinned.

use std::path::Path;

use super::save_tests::{
    differing, human_script, play_script, rehash, runner, scratch, step_to, try_runner,
};
use super::*;
use crate::sim_thread::{ReplayVerdict, SimSaveError};
use sf_headless::savefile;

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
    let dir = scratch("record");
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
    let dir = scratch("refused");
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
