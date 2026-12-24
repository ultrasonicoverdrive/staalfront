//! The command record (WP1.16a, `sf_game --match --record FILE`).
//!
//! The sim thread keeps every command it was handed with the tick it actually ran at and the tick the
//! world had reached when it got it ([`crate::sim_thread::SimConfig::record_commands`]); at the end of
//! the play this module writes them as an `sf_headless` scenario, so that
//! `sf_headless FILE` runs the same match without a window, for a profiler. The file
//! format, with the `game` block and the exact values, is defined in `sf_headless::scenario`
//! (`exact.rs`); `docs/rules/hitch_log.md` ("The command record") describes it.
//!
//! The replay is exact: the test `tests/record_replay.rs` plays a match through the sim thread, writes
//! the record with [`render`], loads it with `sf_headless` and gets the same checksum at every tick.

use std::path::{Path, PathBuf};

use sf_headless::scenario::{GameSpec, RecordedCommand, render_recording};

use crate::sim_thread::{Feed, SimExit};

/// The match file as the record names it: relative to the assets when it lies under them, else as given.
///
/// The two paths are compared as written first, then with both made canonical: a match file given as
/// `\\?\C:\...` (what `canonicalize` gives on Windows) or through a `..` still lies under an assets root
/// written the plain way, and is named relative to it, so that `--load` follows it (WP10.1c fix).
pub fn match_path_text(match_file: &Path, assets: &Path) -> String {
    let plain = |rest: &Path| {
        rest.components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
    };
    let rest = match_file
        .strip_prefix(assets)
        .ok()
        .filter(|rest| plain(rest))
        .map(Path::to_path_buf)
        .or_else(|| {
            let (file, root) = (match_file.canonicalize().ok()?, assets.canonicalize().ok()?);
            file.strip_prefix(root).ok().map(Path::to_path_buf)
        });
    let text = match rest {
        Some(rest) => rest.to_string_lossy().into_owned(),
        None => match_file.to_string_lossy().into_owned(),
    };
    text.replace('\\', "/")
}

/// The scenario text of a finished play: what `exit` (the stopped sim thread) ran, in the world of
/// `cells` with the match file `match_file` under `assets`.
pub fn render(
    exit: &SimExit,
    cells: (u32, u32),
    assets: &Path,
    match_file: &Path,
) -> Result<(String, usize), String> {
    render_at_level(exit, cells, assets, match_file, None)
}

/// [`render`] for a game played at the AI level `ai_level` (`--ai LEVEL`, WP9.4b-2): the record names the level, so
/// the replay's world has the level's income bonus too. `None` is [`render`].
pub fn render_at_level(
    exit: &SimExit,
    cells: (u32, u32),
    assets: &Path,
    match_file: &Path,
    ai_level: Option<&str>,
) -> Result<(String, usize), String> {
    let config = crate::bench_scene::world_config(cells);
    let abs = std::path::absolute(assets).unwrap_or_else(|_| assets.to_path_buf());
    let game = GameSpec {
        assets: abs.to_string_lossy().replace('\\', "/"),
        match_path: match_path_text(match_file, assets),
        speed_raw: config.speed.raw(),
        ai_level: ai_level.map(str::to_owned),
        props: None,
    };
    // A command handed over after the last tick ran changes no checksum of the record.
    let commands: Vec<RecordedCommand> = exit
        .commands
        .iter()
        .filter(|c| c.arrived.0 < exit.ticks)
        .map(|c| RecordedCommand::new(c.arrived, c.effective, c.player, &c.command))
        .collect();
    let text = render_recording(
        "recorded_match",
        config.seed,
        cells,
        &game,
        exit.ticks,
        &commands,
    )
    .map_err(|e| e.to_string())?;
    Ok((text, commands.len()))
}

/// For tests: the record of `ticks` ticks of the shipped match `m1_ai` in which nobody gave a command.
#[cfg(test)]
pub(crate) fn without_commands(ticks: u64) -> String {
    let game = GameSpec {
        assets: sf_engine::AssetRoot::resolve().root().display().to_string(),
        match_path: "matches/m1_ai.ron".into(),
        speed_raw: 98304,
        ai_level: None,
        props: None,
    };
    render_recording("recorded_match", 1, (96, 96), &game, ticks, &[]).unwrap()
}

/// Writes the record to `path`; the number of commands in it.
pub fn write(
    path: &Path,
    exit: &SimExit,
    cells: (u32, u32),
    assets: &Path,
    match_file: &Path,
) -> Result<usize, String> {
    write_at_level(path, exit, cells, assets, match_file, None)
}

/// [`write`] for a game played at the AI level `ai_level` (see [`render_at_level`]).
pub fn write_at_level(
    path: &Path,
    exit: &SimExit,
    cells: (u32, u32),
    assets: &Path,
    match_file: &Path,
    ai_level: Option<&str>,
) -> Result<usize, String> {
    let (text, n) = render_at_level(exit, cells, assets, match_file, ai_level)?;
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(n)
}

/// The commands of a game record (`--record`) that come after a save of that game (WP13.1e-2,
/// `docs/rules/save.md` "Resuming a game record"): the record's first commands must be the save's log (section
/// `L`), one for one, and what follows them is still to be fed. A game record is resumed by this **count**, never
/// by the save tick (`Arrivals::skip_to`): in the game a command can arrive at the save tick after the save was
/// taken, and it is then in the record but not in the save.
///
/// `record_ticks` is the record's length (`Scenario::ticks`). [`render`] leaves out every command that arrived
/// when the play had run `record_ticks` ticks or more (it changes no checksum of the record), so of the log only
/// the commands that arrived before `record_ticks` are looked for; when the record ends at or before the save
/// tick there is nothing left to feed and the answer is empty. Refused when the record does not begin with that
/// part of the log, or holds commands beyond it although it ends before the last logged arrival.
pub fn commands_after_save<'a>(
    recorded: &'a [RecordedCommand],
    record_ticks: u64,
    saved: &[sf_headless::savefile::LoggedCommand],
) -> Result<&'a [RecordedCommand], String> {
    // The log is ascending by arrival (`savefile::load` checks it).
    let in_record = saved
        .iter()
        .take_while(|s| s.arrived.0 < record_ticks)
        .count();
    if recorded.len() < in_record {
        return Err(format!(
            "the record holds {} commands, the save {in_record} that arrived within the record",
            recorded.len()
        ));
    }
    for (i, (r, s)) in recorded.iter().zip(&saved[..in_record]).enumerate() {
        if *r != RecordedCommand::new(s.arrived, s.effective, s.player, &s.command) {
            return Err(format!(
                "command {i} of the record is not command {i} of the save"
            ));
        }
    }
    let rest = &recorded[in_record..];
    if in_record < saved.len() && !rest.is_empty() {
        return Err("the record ends before the save but holds commands after it".to_owned());
    }
    Ok(rest)
}

/// Where the record of a game that a restart ended goes: `FILE` with `.restartN` before the extension.
pub fn restart_path(path: &Path, n: u32) -> PathBuf {
    let stem = path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let name = match path.extension() {
        Some(ext) => format!("{stem}.restart{n}.{}", ext.to_string_lossy()),
        None => format!("{stem}.restart{n}"),
    };
    path.with_file_name(name)
}

/// The log a sim thread feeds into a match to replay `scenario` (a record, WP13.2a): each recorded command when it
/// arrived (`arrived`), for the tick it ran at (`tick`), from its sender, in the order recorded; the replay holds
/// at the record's tick count. A record has no checksum, so nothing is compared (`expect: None`).
pub fn feed(scenario: &sf_headless::scenario::Scenario) -> Feed {
    Feed {
        log: scenario
            .recorded
            .iter()
            .map(|c| sf_headless::savefile::LoggedCommand {
                arrived: sf_sim::Tick(c.arrived),
                effective: sf_sim::Tick(c.tick),
                player: sf_sim::PlayerId(c.player),
                command: c.command.to_command(),
            })
            .collect(),
        end: sf_sim::Tick(scenario.ticks),
        expect: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_match_file_is_named_under_the_assets_or_as_given() {
        let assets = Path::new("/game/assets");
        assert_eq!(
            match_path_text(Path::new("/game/assets/matches/m1.ron"), assets),
            "matches/m1.ron"
        );
        assert_eq!(
            match_path_text(Path::new("/elsewhere/m2.ron"), assets),
            "/elsewhere/m2.ron"
        );
    }

    #[test]
    fn a_match_file_written_another_way_is_still_named_under_the_assets() {
        let dir = std::env::temp_dir().join(format!("sf_game_match_path_{}", std::process::id()));
        let assets = dir.join("assets");
        std::fs::create_dir_all(assets.join("matches")).unwrap();
        std::fs::write(assets.join("matches/m1.ron"), "").unwrap();
        // Through a `..` (and on Windows as `\\?\C:\...`): not a prefix as written, the same file.
        let roundabout = dir.join("assets/matches/../matches/m1.ron");
        let canonical = assets.join("matches/m1.ron").canonicalize().unwrap();
        assert_eq!(match_path_text(&roundabout, &assets), "matches/m1.ron");
        assert_eq!(match_path_text(&canonical, &assets), "matches/m1.ron");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_restart_gets_its_own_file() {
        assert_eq!(
            restart_path(Path::new("out/play.ron"), 2),
            Path::new("out/play.restart2.ron")
        );
        assert_eq!(
            restart_path(Path::new("play"), 1),
            Path::new("play.restart1")
        );
    }
}
