//! `--replay FILE` in the game (WP13.2a, `docs/rules/save.md` "WP13.2"): a save file or a record played from
//! the start of its match, tick-exact.
//!
//! The commands are not sent from here: the sim thread feeds the log itself at the tick each command arrived
//! at ([`crate::sim_thread::Feed`]), so the render thread only chooses the file, builds the match without
//! AIs and reports the verdict ([`Runner::poll_replay`]).
//!
//! * **A save file** (`SFSG` magic): the match and AI level are the file's ([`prepare_replay`], the same
//!   `take_identity` as `--load`), its identity and rules digest are checked before any tick runs
//!   (`savefile::read_log`), its end tick and checksum give the proof.
//! * **A record** (`--record`, a `.ron` scenario): its commands are converted to the log form, its tick count is
//!   the end and there is no checksum, so the verdict is `Unverified`.

use std::path::Path;

use sf_headless::savefile::{self, Identity, LoggedCommand};
use sf_sim::{PlayerId, Tick};

use super::{Runner, save};
use crate::args::Options;
use crate::sim_thread::{Feed, ReplayVerdict};

/// What a replay is made from.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Source {
    /// A save file: its log is exact and its end checksum proves the replay.
    Save,
    /// A `--record` file: exact in time, with nothing to prove it against.
    Record,
}

/// The replay the runner watches: the tick it holds at (the verdict itself is on the sim thread).
#[derive(Clone, Debug)]
pub(super) struct Replay {
    /// The tick it holds at.
    pub(super) end: Tick,
    /// The verdict was said on the console.
    reported: bool,
}

/// A replay ready for the sim thread.
pub(super) struct Loaded {
    pub(super) feed: Feed,
    pub(super) replay: Replay,
}

/// True when `bytes` start like a save file.
fn is_save_file(bytes: &[u8]) -> bool {
    bytes.starts_with(&savefile::MAGIC)
}

/// Before anything is built for `--replay FILE`: a save file gives the match and AI level that were not given on
/// the command line (as `--load` does); given ones stay and are checked against the file when it is read. A
/// record gives nothing (`--match` names its match). Refuses a file that cannot be read, is damaged, is of
/// another format or is not of a match; nothing has run by then.
pub fn prepare_replay(options: &mut Options) -> Result<(), String> {
    let Some(path) = options.replay.clone() else {
        return Ok(());
    };
    let bytes = save::read_file(&path)?;
    if !is_save_file(&bytes) {
        return Ok(());
    }
    let header = savefile::read_header(&bytes)
        .map_err(|e| format!("cannot replay {}: {e}", path.display()))?;
    save::take_identity(options, &path, header, "replay")
}

/// The replay of the file at `path` for the match `identity` names, whose fresh world has `rules_digest`. A save
/// file is checked as a load checks it (`savefile::read_log`); a record is read as a scenario.
pub(super) fn read(path: &Path, identity: &Identity, rules_digest: u64) -> Result<Loaded, String> {
    let bytes = save::read_file(path)?;
    let (log, end, expect, source) = if is_save_file(&bytes) {
        let (header, log) = savefile::read_log(&bytes, identity, rules_digest)
            .map_err(|e| format!("cannot replay {}: {e}", path.display()))?;
        (log, header.tick, Some(header.checksum), Source::Save)
    } else {
        let scenario = sf_headless::scenario::Scenario::load(path)
            .map_err(|e| format!("cannot replay {}: {e}", path.display()))?;
        (
            record_log(&scenario.recorded),
            Tick(scenario.ticks),
            None,
            Source::Record,
        )
    };
    println!(
        "replay: {} commands from {} ({} ticks, {})",
        log.len(),
        path.display(),
        end.0,
        match source {
            Source::Save => "a save file: the end is checked",
            Source::Record => "a record: nothing to check it against",
        }
    );
    let replay = Replay {
        end,
        reported: false,
    };
    Ok(Loaded {
        feed: Feed { log, end, expect },
        replay,
    })
}

/// The commands of a record in the form a save file holds them: when they arrived, when they run, who sent them.
pub(super) fn record_log(
    recorded: &[sf_headless::scenario::RecordedCommand],
) -> Vec<LoggedCommand> {
    recorded
        .iter()
        .map(|c| LoggedCommand {
            arrived: Tick(c.arrived),
            effective: Tick(c.tick),
            player: PlayerId(c.player),
            command: c.command.to_command(),
        })
        .collect()
}

/// What the console says about a verdict.
pub(super) fn verdict_line(verdict: ReplayVerdict, end: Tick) -> String {
    match verdict {
        ReplayVerdict::Proven => format!(
            "replay: complete at tick {}: the game ends as the file says (proven)",
            end.0
        ),
        ReplayVerdict::Diverged { expected, got } => format!(
            "replay: DIVERGED: the file says the checksum is {expected:016x}, this build has {got:016x}: \
             this build plays the game differently"
        ),
        ReplayVerdict::Unverified => format!(
            "replay: complete at tick {}: a record has no checksum, nothing was checked",
            end.0
        ),
    }
}

impl Runner {
    /// Once per frame: says the verdict on the console, and in the hitch log, the first time the sim thread has
    /// one. Returns it then.
    pub(super) fn poll_replay(&mut self) -> Option<ReplayVerdict> {
        let replay = self.replay.as_mut().filter(|r| !r.reported)?;
        let verdict = self.sim.replay_verdict()?;
        replay.reported = true;
        let line = verdict_line(verdict, replay.end);
        match verdict {
            ReplayVerdict::Diverged { .. } => eprintln!("sf_game: {line}"),
            _ => println!("{line}"),
        }
        self.hitch.note(|| line);
        Some(verdict)
    }
}
