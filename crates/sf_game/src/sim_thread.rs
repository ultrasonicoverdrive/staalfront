//! The simulation on its own thread (WP1.15).
//!
//! `World::step` costs 13 ms on average and 22 ms at worst with 2,000 units
//! that collide (the review of WP4.4). Stepped inside the frame, that is a
//! hitch in every third frame at 60 Hz. So the world lives on a thread of its
//! own, and the main thread (window, input, camera, rendering, UI) never
//! touches it: it sends commands in and reads snapshots out.
//!
//! ```text
//!  main thread                                   sim thread ("sf-sim")
//!  -----------                                   ---------------------
//!  input -> SimHandle::send --- mpsc channel --> World::schedule(tick, ..)
//!                              Command{tick,..}  World::step()   20 Hz, own clock
//!  render <- SimHandle::latest <-- one slot ---- SimSnapshot (publish after each pass)
//!            (Arc clone, nanoseconds)
//! ```
//!
//! # Commands
//!
//! A command is stamped with the tick it runs at when it is sent, as the
//! command queue always wanted: [`SimHandle::send`] takes the tick of the
//! newest published snapshot plus [`INPUT_DELAY_TICKS`]. The snapshot's tick
//! is the next one to run, and that one may be running right now, so the
//! delay is one tick: the command runs in the tick after it, at most 50 ms
//! later than the single-threaded game, which stamped the tick about to run.
//! (An input delay of a tick or two is what lockstep wants anyway.) The sim
//! thread hands the command to `World::schedule` with that tick, so the
//! lockstep semantics are the world's, unchanged: the commands of a tick run
//! in `(player, sequence)` order whatever the threads did. One exception, and
//! it is not silent: a command that arrives for a tick the sim has already run
//! (the main thread read an old snapshot while the sim caught up) is
//! scheduled for the next tick instead, counted
//! ([`SimCounters::late_commands`], shown in the F1 panel), printed to stderr
//! and **always logged** with the tick that was asked for and the tick it ran
//! at ([`SimHandle::moved_commands`], the last [`MOVED_LOG_CAP`] of them; the
//! game keeps this log, one entry only for a command that was moved, so it is
//! cheap and bounded). The full command log ([`SimConfig::record_commands`],
//! every command with the tick it ran at, so that a run can be replayed) is
//! on in every match since WP13.1e-2 ([`SimConfig::saves`]: a save needs it; it
//! grows with the session, measured in `docs/rules/save.md`), with `--record`,
//! and in the tests; off in the sandbox, the crowd and a `--replay`.
//!
//! # Replaying a log (WP13.2a)
//!
//! With [`SimConfig::feed`] the thread plays a command log by itself: at the top of every tick, before
//! anything else, each logged command whose `arrived` tick the world has reached is scheduled for its
//! `effective` tick, in log order, as `sf_headless::run::replay_log` does. That is the moment and the order in
//! which the commands were handed to the world the first time, so the checksum after every tick is the one of
//! the game that wrote the log. No AI runs (their commands are in the log) and no [`SimHandle::send`] is
//! taken. At the feed's `end` the thread holds, compares `World::checksum` (after the feed of that tick)
//! with the one the file stored and says so in [`SimHandle::replay_verdict`].
//!
//! # Saving (WP13.1e-2)
//!
//! [`SimHandle::save`] is a message like a command: the thread answers it
//! between two ticks (the world after tick N, before the thinks of N + 1, the
//! save point of `docs/rules/save.md`) with [`SaveParts`]: the world's and the
//! AIs' save bytes and the log. [`SimHandle::spawn_restored`] starts a thread
//! on a loaded game with the loaded log in front of its own.
//!
//! # Time, and what happens when the sim is slow
//!
//! The sim thread keeps its own clock: tick `n` is *due* at `start + n *
//! period` (50 ms), and the thread sleeps on the command channel until then,
//! so a command wakes it but never makes it step early. It publishes a
//! snapshot after each pass.
//!
//! If a tick overruns (the sim is behind its clock), the thread catches up,
//! but never more than [`MAX_CATCH_UP_TICKS`] extra ticks in one pass, and
//! after such a burst it waits out the rest of the 50 ms interval before the
//! next one: the sim never takes more than `1 + MAX_CATCH_UP_TICKS` ticks per
//! wall interval, so a long stall (a laptop that slept, a breakpoint) cannot
//! become a second of back-to-back ticks. If it is still more than
//! [`MAX_LAG_TICKS`] behind, it gives up catching up and restarts its clock
//! from now: game time runs slower than the wall clock, no tick is ever
//! skipped (that would break lockstep), and [`SimCounters::clock_resets`]
//! counts it. Meanwhile rendering is untouched: it draws the newest snapshot
//! every frame, and the F1 panel says "sim behind".
//!
//! # Snapshots and drawing
//!
//! The newest [`SimSnapshot`] sits in one slot behind a mutex that is held
//! for the time of a pointer swap, by either side, and never while a snapshot
//! is built or read. The sim thread builds the next one in a buffer it takes
//! back from the ones the main thread has let go of (`Arc` strong count 1),
//! so in steady state nothing is allocated. Each snapshot carries both the
//! previous and the current state of every entity, so the renderer
//! interpolates inside the newest one; a frame that comes between two
//! publishes draws the same snapshot with a larger alpha ([`interpolation_alpha`]).
//!
//! # Effects events
//!
//! The world's report of shots, impacts and deaths covers one tick, and a pass of several ticks publishes
//! one snapshot, so a snapshot cannot carry them (follow-up 31). Right after every `World::step` the thread
//! calls [`crate::fx_events::record`] and appends the result to a queue in [`Shared`]
//! ([`SimHandle::drain_fx`] empties it, once per frame); it holds at most
//! [`crate::fx_events::FX_QUEUE_CAP`] events and counts what it drops ([`SimCounters::fx_dropped`]).
//!
//! # Computer opponents (WP9.1d)
//!
//! A match can have computer opponents ([`SimHandle::spawn_with_ais`], one `sf_ai::Ai` per AI player, in
//! ascending player id). The thread is their host, as `sf_headless::run` is for a scenario: in every tick,
//! **immediately before `World::step`**, each AI that is due (`Ai::due(world.tick())`) thinks on the world
//! as it is, and the commands it returns are scheduled for the tick about to run under its own player id
//! through the thread's own `schedule` ([`Sim::schedule`]), the same path as a human's command: they reach
//! the world's queue, the command log (`record_commands`, `--record`) and the checksum like any other, so
//! a record of the match replays in `sf_headless` without the AI. The think time is part of the tick
//! (`step_once` starts its clock before the thinks) and is also counted on its own
//! ([`SimCounters::thinks`], [`SimCounters::think_micros`], [`SimCounters::think_max_micros`]); the hitch
//! log shows it per slow tick (`docs/rules/hitch_log.md`).
//!
//! # Determinism
//!
//! Nothing here touches the rules: the thread only calls `World::schedule`
//! and `World::step`, with commands in the order they were sent. The same
//! commands for the same ticks give the same checksums as a single-threaded
//! run, which `tests/sim_thread.rs` checks tick by tick against
//! `sf_headless`. [`Pacing::Manual`] is how: the world steps only when told
//! to, so a test controls exactly which commands are in before which tick.
//!
//! # Shutdown
//!
//! Dropping the handle (or [`SimHandle::stop`]) tells the thread to stop and
//! joins it; the longest wait is the tick that is running. A thread that
//! panicked is joined too, reported by [`SimExit::panicked`], and the main
//! loop notices it through [`SimHandle::is_running`].

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sf_headless::savefile;
use sf_sim::save::SaveError;
use sf_sim::{
    Command, PlacementRejection, PlayerId, ProductionRejection, TICK_MILLIS, Tick, World,
};

use crate::fx_events::{self, FxEvent, FxQueue};
use crate::prop_events::{self, PropQueue, PropUpdate};
use crate::sim_snapshot::{GhostQuery, Pace, SimSnapshot, Statics};

/// One sim tick of wall time (20 Hz).
pub const TICK_PERIOD: Duration = Duration::from_millis(TICK_MILLIS as u64);

/// A command is stamped for the newest published snapshot's tick plus this:
/// the snapshot's tick may be running already, so the command goes one
/// later. See the module documentation.
pub const INPUT_DELAY_TICKS: u64 = 1;

/// The most ticks beyond the due one that one pass takes when the sim is
/// behind; also the most per wall interval.
pub const MAX_CATCH_UP_TICKS: u32 = 3;

/// Behind its clock by more than this many ticks, the sim restarts its clock
/// (the game slows down) instead of trying to catch up.
pub const MAX_LAG_TICKS: u32 = 20;

/// How long after a tick was due its result starts to be shown. A tick that
/// is published within this time of its due time is drawn without a stutter:
/// the previous snapshot is still interpolating towards the state the new one
/// starts from. It is the budget of a tick on the sim thread (the sleep
/// jitter of the operating system included); the price is that the picture is
/// this much behind the sim. A tick that is published later stalls the
/// picture for the difference (counted in [`SimCounters::late_publishes`]).
pub const INTERP_DELAY: Duration = Duration::from_millis(30);

/// The delay of [`INTERP_DELAY`] for a clock whose tick lasts `period`: never more than 3/5 of the period (WP13.2b).
/// With the fixed 30 ms and a 25 ms period (2x) the next snapshot would replace the current one before it started to
/// show, and the picture would step without interpolation.
pub fn interp_delay(period: Duration) -> Duration {
    INTERP_DELAY.min(period * 3 / 5)
}

/// The time at Max speed (and in a jump) that one pass spends on ticks before it publishes a snapshot (WP13.2b): the
/// picture still moves at about 60 Hz. An engine constant: it follows the display's rate, not a rule of the game.
pub const MAX_PASS_BUDGET: Duration = Duration::from_millis(12);

/// How fast a replay runs (WP13.2b, [`SimHandle::set_speed`]): the clock of the sim thread, as a multiple of the normal
/// one. `Max` has no clock: it runs ticks for [`MAX_PASS_BUDGET`] at a time, as fast as the machine allows.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
pub enum Speed {
    Half,
    One,
    Two,
    Four,
    Eight,
    Max,
}

impl Speed {
    /// Every speed, slowest first.
    pub const ALL: [Speed; 6] = [
        Speed::Half,
        Speed::One,
        Speed::Two,
        Speed::Four,
        Speed::Eight,
        Speed::Max,
    ];

    /// The length of a tick on the clock at this speed, when `base` is the length at 1x (50 ms in the game). `Max`
    /// gives [`MAX_PASS_BUDGET`], the time one pass lasts: that is what the picture interpolates over.
    pub fn period(self, base: Duration) -> Duration {
        match self {
            Speed::Half => base * 2,
            Speed::One => base,
            Speed::Two => base / 2,
            Speed::Four => base / 4,
            Speed::Eight => base / 8,
            Speed::Max => MAX_PASS_BUDGET,
        }
    }

    /// The place of this speed in [`Speed::ALL`].
    pub fn index(self) -> usize {
        Speed::ALL.iter().position(|s| *s == self).unwrap_or(1)
    }

    /// The next faster speed; `Max` stays.
    pub fn faster(self) -> Speed {
        Speed::ALL[(self.index() + 1).min(Speed::ALL.len() - 1)]
    }

    /// The next slower speed; `Half` stays.
    pub fn slower(self) -> Speed {
        Speed::ALL[self.index().saturating_sub(1)]
    }
}

/// Every this many ticks the checksum is kept for the benchmark's list.
const CHECKPOINT_EVERY: u64 = 100;

/// The most per-tick times kept (about 2.7 hours of game time).
const TICK_TIMES_CAP: usize = 200_000;

/// A tick that takes longer than this is kept with its number ([`SimHandle::slow_ticks`], the hitch log).
pub const SLOW_TICK_MICROS: u32 = 20_000;

/// The thinks of a tick count as slow when together they took longer than this (the profile's budget: "a think may take 1 ms",
/// `assets/ai/normal.ron`); every such tick is kept with its tick number, to the same cap as the slow ticks.
pub const SLOW_THINK_MICROS: u32 = 1_000;

/// The most slow ticks kept.
pub const SLOW_TICKS_CAP: usize = 2_000;

/// The most moved commands kept ([`SimHandle::moved_commands`]).
pub const MOVED_LOG_CAP: usize = 1000;

/// Old snapshots the sim thread keeps for reuse.
const RETIRED_KEPT: usize = 3;

/// What drives the sim thread's ticks.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pacing {
    /// Its own 20 Hz clock: the game.
    Realtime,
    /// Only [`SimHandle::advance`] steps the world, one snapshot per tick:
    /// the tests, which decide which commands are in before which tick.
    Manual,
}

/// How the sim thread runs.
#[derive(Clone, Debug)]
pub struct SimConfig {
    /// The length of a tick on the clock (50 ms in the game; tests shorten it).
    pub period: Duration,
    /// Own clock or stepped by hand.
    pub pacing: Pacing,
    /// Realtime only: hold the clock until [`SimHandle::start`], so the sim
    /// does not run while the window and the renderer are being made.
    pub start_paused: bool,
    /// See [`MAX_CATCH_UP_TICKS`].
    pub max_catch_up: u32,
    /// See [`MAX_LAG_TICKS`].
    pub max_lag_ticks: u32,
    /// Sleep this long inside every tick, after the step: a stand-in for a
    /// heavy tick (`--sim-delay-ms`, and the tests of a slow sim).
    pub extra_tick_time: Duration,
    /// Sleep this long once, in the step of this tick number: one hitch, for
    /// the tests of catching up.
    pub hitch: Option<(u64, Duration)>,
    /// Panic in the step of this tick number: the test hook for a sim thread
    /// that dies.
    pub panic_at: Option<u64>,
    /// Sleep this long once, inside the think of the computer opponents of this tick number (the tick
    /// that is about to run, as for `hitch`): the test hook for a slow think (WP9.1d). Ignored in a tick
    /// where no AI is due.
    pub think_hitch: Option<(u64, Duration)>,
    /// Keep every command with the tick it really ran at ([`SimExit::commands`]).
    pub record_commands: bool,
    /// Realtime only, a test hook (WP13.1e-3): `(n, k)` makes the first pass that would run the step of tick `n`
    /// run from its start through tick `n` and `k - 1` more ticks in one pass, whatever the clock owes, so that a
    /// test knows a pass of several ticks crosses that tick.
    pub forced_pass: Option<(u64, u32)>,
    /// The thread holds a match that can be saved (WP13.1e-2, [`SimHandle::save`]): it keeps the full command log
    /// as `record_commands` does, because a save needs it. Off, a save is refused with
    /// [`SimSaveError::NotAMatch`]. The runner sets it for a match that no `--replay` feeds
    /// (`runner::scene_sim_config`).
    pub saves: bool,
    /// A command log to play (WP13.2a): the thread feeds it into the world itself and holds at its `end`. A thread
    /// with a feed runs no AI, drops every [`SimHandle::send`] (counted in
    /// [`SimCounters::refused_in_replay`]) and refuses a save.
    pub feed: Option<Feed>,
    /// The viewer's controls (WP13.2b): [`SimHandle::set_speed`], [`SimHandle::set_viewer_hold`],
    /// [`SimHandle::step_held`], [`SimHandle::run_to`] and [`SimHandle::watch`] work only when this is on, which
    /// the runner sets for a replay. A normal match ignores those messages, so a stray one cannot speed it up.
    pub speed_control: bool,
    /// The snapshots carry the whole map from the start (`--reveal`, WP11.20w-1), as after
    /// [`SimHandle::watch`] with `None`. Only what the picture shows; the world is the same.
    pub reveal: bool,
}

impl SimConfig {
    /// The game: own clock, 50 ms ticks.
    pub fn realtime() -> SimConfig {
        SimConfig {
            period: TICK_PERIOD,
            pacing: Pacing::Realtime,
            start_paused: false,
            max_catch_up: MAX_CATCH_UP_TICKS,
            max_lag_ticks: MAX_LAG_TICKS,
            extra_tick_time: Duration::ZERO,
            hitch: None,
            panic_at: None,
            think_hitch: None,
            record_commands: false,
            forced_pass: None,
            saves: false,
            feed: None,
            speed_control: false,
            reveal: false,
        }
    }

    /// The full command log is kept: for `--record` and for a match that can be saved.
    pub fn keeps_log(&self) -> bool {
        self.record_commands || self.saves
    }

    /// Stepped by hand with [`SimHandle::advance`].
    pub fn manual() -> SimConfig {
        SimConfig {
            pacing: Pacing::Manual,
            ..SimConfig::realtime()
        }
    }
}

impl Default for SimConfig {
    fn default() -> SimConfig {
        SimConfig::realtime()
    }
}

/// A command log that the sim thread feeds into its world (WP13.2a, [`SimConfig::feed`]).
#[derive(Clone, Debug)]
pub struct Feed {
    /// The commands in the order they were handed to the world the first time (section `L` of a save file).
    pub log: Vec<savefile::LoggedCommand>,
    /// The tick the replay holds at: the ticks the world has run when the game that wrote the log was saved.
    pub end: Tick,
    /// `World::checksum` at that point, when the file has one; `None` (a record) gives
    /// [`ReplayVerdict::Unverified`].
    pub expect: Option<u64>,
}

/// What a replay found out about itself ([`SimHandle::replay_verdict`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ReplayVerdict {
    /// The world at the end of the log has the checksum the file stored: this build plays the game as the one
    /// that wrote it.
    Proven,
    /// It has not (`expected` is what the file stored, `got` what the world has), or a logged command was
    /// refused by the world before that (`got` is then the checksum at that moment, and `expected` is 0 when
    /// the file stores none).
    Diverged { expected: u64, got: u64 },
    /// The file stores no checksum (a `--record` file): nothing is compared.
    Unverified,
}

/// A command as the sim thread ran it, for replaying a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggedCommand {
    /// The tick the sender stamped.
    pub requested: Tick,
    /// The tick it was scheduled for: `requested`, or the next tick when that
    /// had already run.
    pub effective: Tick,
    /// Ticks the world had run when the command was handed to it. The world's
    /// checksum includes the commands that are waiting for their tick, so a
    /// replay that matches checksum for checksum puts each command in at this
    /// moment, not before.
    pub arrived: Tick,
    /// Who sent it.
    pub player: PlayerId,
    /// What it asks.
    pub command: Command,
}

impl LoggedCommand {
    /// The command as a save file holds it (section `L`): the sender's `requested` tick is diagnostic and dropped.
    pub fn to_saved(&self) -> savefile::LoggedCommand {
        savefile::LoggedCommand {
            arrived: self.arrived,
            effective: self.effective,
            player: self.player,
            command: self.command.clone(),
        }
    }

    /// A command of a loaded save's log: the file does not hold `requested`, so it is `effective`.
    pub fn from_saved(saved: savefile::LoggedCommand) -> LoggedCommand {
        LoggedCommand {
            requested: saved.effective,
            effective: saved.effective,
            arrived: saved.arrived,
            player: saved.player,
            command: saved.command,
        }
    }
}

/// What the sim thread hands over for a save (WP13.1e-2, [`SimHandle::save`]): the world and the AIs saved at
/// the save point, and the command log since tick 0. The main thread adds the identity and builds the file with
/// `sf_headless::savefile::write_bytes`.
#[derive(Clone, Debug)]
pub struct SaveParts {
    /// The ticks the world had run at the save.
    pub tick: Tick,
    /// `World::checksum` at the save.
    pub checksum: u64,
    /// `World::rules_digest` (section `I` holds it; the main thread has no world to ask).
    pub rules_digest: u64,
    /// The bytes of `World::save`.
    pub world: Vec<u8>,
    /// The bytes of `Ai::save` of each computer opponent, ascending by player.
    pub ais: Vec<(PlayerId, Vec<u8>)>,
    /// Every command handed to the world since tick 0 (of a restored thread: the loaded log first), in order.
    pub log: Vec<savefile::LoggedCommand>,
    /// How long the world and AI saves took on the sim thread (the conversion of the log included): the
    /// pause the save puts between two ticks.
    pub took: Duration,
}

/// Two parts are equal when they are the same save: `took` (wall time) is left out.
impl PartialEq for SaveParts {
    fn eq(&self, other: &SaveParts) -> bool {
        let SaveParts {
            tick,
            checksum,
            rules_digest,
            world,
            ais,
            log,
            took: _,
        } = self;
        *tick == other.tick
            && *checksum == other.checksum
            && *rules_digest == other.rules_digest
            && *world == other.world
            && *ais == other.ais
            && *log == other.log
    }
}

impl Eq for SaveParts {}

/// Why a save gave no [`SaveParts`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SimSaveError {
    /// The thread holds no match ([`SimConfig::saves`] is off: the sandbox, the crowd, a `--replay`).
    NotAMatch,
    /// `World::save` refused.
    World(SaveError),
    /// `Ai::save` of this player refused.
    Ai(PlayerId, SaveError),
    /// The thread has ended (stopped or panicked) before it answered.
    Stopped,
    /// No answer within the time given.
    Timeout,
    /// A save at a tick ([`SimHandle::request_save_at`]) that the world had already passed when it was asked:
    /// the tick asked for and the ticks the world had run.
    Passed { asked: Tick, now: Tick },
}

impl fmt::Display for SimSaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SimSaveError::NotAMatch => write!(f, "only a match can be saved"),
            SimSaveError::World(e) => write!(f, "the world cannot be saved: {e}"),
            SimSaveError::Ai(player, e) => {
                write!(f, "the AI of player {} cannot be saved: {e}", player.0)
            }
            SimSaveError::Stopped => write!(f, "the simulation has stopped"),
            SimSaveError::Timeout => write!(f, "the simulation did not answer in time"),
            SimSaveError::Passed { asked, now } => write!(
                f,
                "a save at tick {} was asked for, but the game is at tick {} already",
                asked.0, now.0
            ),
        }
    }
}

impl std::error::Error for SimSaveError {}

/// A save that was asked for ([`SimHandle::request_save`]) and is answered between two ticks.
pub struct SaveRequest {
    rx: Receiver<Result<SaveParts, SimSaveError>>,
}

impl SaveRequest {
    /// Waits at most `timeout` for the answer. A thread that has ended gives [`SimSaveError::Stopped`], never a
    /// hang.
    pub fn wait(self, timeout: Duration) -> Result<SaveParts, SimSaveError> {
        match self.rx.recv_timeout(timeout) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => Err(SimSaveError::Timeout),
            Err(RecvTimeoutError::Disconnected) => Err(SimSaveError::Stopped),
        }
    }

    /// The answer if it has come, without waiting (the runner asks once per frame, WP13.1e-3). A thread that has
    /// ended without answering gives `Some(Err(Stopped))`.
    pub fn try_take(&self) -> Option<Result<SaveParts, SimSaveError>> {
        match self.rx.try_recv() {
            Ok(answer) => Some(answer),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(SimSaveError::Stopped)),
        }
    }
}

/// What the sim thread leaves behind when it ends.
#[derive(Clone, Debug, Default)]
pub struct SimExit {
    /// Ticks the world had run.
    pub ticks: u64,
    /// The checksum after every tick since [`SimExit::checksums_start`], from the world's history: entry `k` is
    /// the checksum right after tick `checksums_start + k` ran.
    pub checksums: Vec<u64>,
    /// The tick of the first entry of `checksums` (`World::checksum_history_start`): 0, except for a thread made
    /// with [`SimHandle::spawn_restored`], whose history begins at the save tick. Read the history through
    /// [`SimExit::checksum_after`].
    pub checksums_start: Tick,
    /// The commands in the order they ran, when
    /// [`SimConfig::record_commands`] asked for them.
    pub commands: Vec<LoggedCommand>,
    /// The thread ended by panicking; the rest is empty.
    pub panicked: bool,
    /// What the thread panicked with (the panic's message), when it did.
    pub panic_message: Option<String>,
}

impl SimExit {
    /// The checksum right after tick `tick` ran, if the history holds it (not before
    /// [`SimExit::checksums_start`]).
    pub fn checksum_after(&self, tick: Tick) -> Option<u64> {
        let k = tick.0.checked_sub(self.checksums_start.0)?;
        self.checksums.get(usize::try_from(k).ok()?).copied()
    }
}

/// Counters of the sim thread, readable at any time.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct SimCounters {
    /// Ticks the thread has stepped.
    pub ticks: u64,
    /// Passes that ended behind the clock.
    pub behind_passes: u64,
    /// Times the clock was restarted because the lag passed
    /// [`MAX_LAG_TICKS`].
    pub clock_resets: u64,
    /// Commands that arrived for a tick that had already run.
    pub late_commands: u64,
    /// Snapshots published later than [`INTERP_DELAY`] after their tick was
    /// due: the picture stalled for them.
    pub late_publishes: u64,
    /// Total time spent in ticks, in microseconds.
    pub step_micros: u64,
    /// The most ticks one pass has stepped: never more than
    /// `1 + max_catch_up`.
    pub max_pass_ticks: u64,
    /// Effects events recorded (WP5.6a), the dropped ones included.
    pub fx_recorded: u64,
    /// Effects events dropped because the queue was full ([`crate::fx_events::FX_QUEUE_CAP`]).
    pub fx_dropped: u64,
    /// Effects events that could not be given a position.
    pub fx_unresolved: u64,
    /// Thinks of computer opponents run (WP9.1d), one per AI per tick it was due.
    pub thinks: u64,
    /// Total time spent in thinks, in microseconds; part of `step_micros`.
    pub think_micros: u64,
    /// The longest single think, in microseconds.
    pub think_max_micros: u64,
    /// Commands sent to a thread that plays a [`Feed`] and dropped (WP13.2a).
    pub refused_in_replay: u64,
}

enum Msg {
    Command {
        tick: Tick,
        player: PlayerId,
        command: Command,
    },
    /// Manual pacing: step this many ticks, in order with the commands.
    Advance(u32),
    /// Realtime with `start_paused`: begin the clock.
    Start,
    /// Hold (`true`) or release (`false`) the sim: while held no tick runs (WP11.5a, the pause menu).
    Pause(bool),
    /// The placement question to answer in every snapshot from now on (WP6.2), or none.
    Ghost(Option<GhostQuery>),
    /// Save the world and the AIs now, between two ticks (WP13.1e-2, [`SimHandle::request_save`]).
    Save(Sender<Result<SaveParts, SimSaveError>>),
    /// Save the world and the AIs at the save point of this tick: right after the step that makes the world have
    /// run that many ticks, before anything else (WP13.1e-3, [`SimHandle::request_save_at`]).
    SaveAt(Tick, Sender<Result<SaveParts, SimSaveError>>),
    /// The replay's speed (WP13.2b, [`SimConfig::speed_control`]).
    Speed(Speed),
    /// The viewer's hold of a replay (WP13.2b): separate from the pause menu's [`Msg::Pause`], so closing the menu
    /// does not resume a replay the viewer paused.
    Hold(bool),
    /// Step this many ticks while the viewer holds the replay, and stay held (WP13.2b).
    StepHeld(u32),
    /// Run at Max speed to this tick without recording effects, then stay where the hold and the speed were
    /// (WP13.2b). Never past the feed's end.
    RunTo(Tick),
    /// Whose fog the snapshots carry: a player, or `None` for the whole map (WP13.2b).
    Watch(Option<PlayerId>),
    Shutdown,
}

/// The builds the simulation refused that the handle keeps (the last ones).
pub const REJECTED_LOG_CAP: usize = 64;

/// What the two threads share.
struct Shared {
    latest: Mutex<Arc<SimSnapshot>>,
    published: Condvar,
    /// How long every tick took, in microseconds, in order.
    tick_micros: Mutex<Vec<u32>>,
    /// `(ticks run, checksum)` every [`CHECKPOINT_EVERY`] ticks.
    checkpoints: Mutex<Vec<(u64, u64)>>,
    ticks: AtomicU64,
    step_micros: AtomicU64,
    behind_passes: AtomicU64,
    clock_resets: AtomicU64,
    late_commands: AtomicU64,
    late_publishes: AtomicU64,
    max_pass_ticks: AtomicU64,
    fx_recorded: AtomicU64,
    fx_dropped: AtomicU64,
    fx_unresolved: AtomicU64,
    thinks: AtomicU64,
    think_micros: AtomicU64,
    think_max_micros: AtomicU64,
    refused_in_replay: AtomicU64,
    /// Jumps ([`Msg::RunTo`]) that have ended, the clipped and the empty ones too (WP13.2b).
    jumps_done: AtomicU64,
    /// What the replay of a [`Feed`] found out, once it has (WP13.2a).
    verdict: Mutex<Option<ReplayVerdict>>,
    /// `(tick number, microseconds)` of every tick whose thinks together took over [`SLOW_THINK_MICROS`], the
    /// first [`SLOW_TICKS_CAP`]; the third number of [`SimHandle::slow_ticks`] reads it.
    slow_thinks: Mutex<Vec<(u64, u32)>>,
    /// Commands that were moved to a later tick, the last [`MOVED_LOG_CAP`].
    moved: Mutex<Vec<LoggedCommand>>,
    /// `(tick number, microseconds)` of every tick over [`SLOW_TICK_MICROS`], the first [`SLOW_TICKS_CAP`].
    slow: Mutex<Vec<(u64, u32)>>,
    /// Every `BuildStructure` the world refused (WP6.2): how many in all, and the last
    /// [`REJECTED_LOG_CAP`] of them.
    rejected: Mutex<(u64, Vec<PlacementRejection>)>,
    queue_rejected: Mutex<(u64, Vec<ProductionRejection>)>,
    /// The effects events of every tick, until the main thread takes them (WP5.6a).
    fx: Mutex<FxQueue>,
    /// The map props (WP11.14i): the whole table once and then what changed, until the main thread takes it.
    /// One entry per prop at most, so it never drops one.
    props: Mutex<PropQueue>,
    /// The trigger notes of every tick (WP10.3a: messages, camera moves), until the main thread takes
    /// them; at most [`NOTES_CAP`], the oldest dropped first.
    notes: Mutex<std::collections::VecDeque<sf_sim::triggers::TriggerNote>>,
}

/// The most trigger notes the queue holds (WP10.3a). A mission says a few; a long jump with a persistent
/// message trigger could say one per tick, and then the newest are the ones worth showing.
pub const NOTES_CAP: usize = 256;

/// A lock that a panic elsewhere does not poison for good: the data behind
/// every lock here is valid at all times.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The main thread's end: send commands, read snapshots, stop.
pub struct SimHandle {
    tx: Sender<Msg>,
    shared: Arc<Shared>,
    join: Option<JoinHandle<SimExit>>,
    exit: Option<SimExit>,
    period: Duration,
}

impl SimHandle {
    /// Moves `world` onto a new thread. A first snapshot is taken here, so
    /// [`SimHandle::latest`] always has something to return.
    pub fn spawn(world: World, config: SimConfig) -> std::io::Result<SimHandle> {
        SimHandle::spawn_with_ais(world, config, Vec::new())
    }

    /// Like [`SimHandle::spawn`], with the computer opponents the thread thinks for (WP9.1d, see the module
    /// documentation). They are kept in ascending player id whatever the order given.
    pub fn spawn_with_ais(
        world: World,
        config: SimConfig,
        ais: Vec<sf_ai::Ai>,
    ) -> std::io::Result<SimHandle> {
        SimHandle::spawn_inner(world, config, ais, Vec::new())
    }

    /// Like [`SimHandle::spawn_with_ais`] for a game loaded from a save file (WP13.1e-2): `world` and `ais` are
    /// the restored ones (`sf_headless::savefile::load`) and `log` the loaded command log, which the thread's log
    /// starts with, so that the log of the thread (the next save, `--record`) is the full log since tick 0
    /// (`requested` of a loaded command is its `effective` tick). Every cache of the thread and every snapshot
    /// buffer starts blank, as for a new game: the first snapshot is filled from the loaded world. The
    /// checksum history of [`SimExit`] begins at the save tick ([`SimExit::checksums_start`]).
    pub fn spawn_restored(
        world: World,
        config: SimConfig,
        ais: Vec<sf_ai::Ai>,
        log: Vec<savefile::LoggedCommand>,
    ) -> std::io::Result<SimHandle> {
        let log = log.into_iter().map(LoggedCommand::from_saved).collect();
        SimHandle::spawn_inner(world, config, ais, log)
    }

    fn spawn_inner(
        world: World,
        config: SimConfig,
        mut ais: Vec<sf_ai::Ai>,
        log: Vec<LoggedCommand>,
    ) -> std::io::Result<SimHandle> {
        // A replay runs no AI: their commands are in the log it feeds.
        if config.feed.is_some() {
            ais.clear();
        }
        ais.sort_by_key(sf_ai::Ai::player);
        let mut statics = Statics::new(&world);
        if config.reveal {
            statics.set_local(None);
        }
        let mut first = SimSnapshot::blank();
        first.fill(&world, &statics, Pace::now());
        let shared = Arc::new(Shared {
            latest: Mutex::new(Arc::new(first)),
            published: Condvar::new(),
            tick_micros: Mutex::new(Vec::new()),
            checkpoints: Mutex::new(Vec::new()),
            ticks: AtomicU64::new(0),
            step_micros: AtomicU64::new(0),
            behind_passes: AtomicU64::new(0),
            clock_resets: AtomicU64::new(0),
            late_commands: AtomicU64::new(0),
            late_publishes: AtomicU64::new(0),
            max_pass_ticks: AtomicU64::new(0),
            fx_recorded: AtomicU64::new(0),
            fx_dropped: AtomicU64::new(0),
            fx_unresolved: AtomicU64::new(0),
            thinks: AtomicU64::new(0),
            think_micros: AtomicU64::new(0),
            think_max_micros: AtomicU64::new(0),
            refused_in_replay: AtomicU64::new(0),
            jumps_done: AtomicU64::new(0),
            verdict: Mutex::new(None),
            slow_thinks: Mutex::new(Vec::new()),
            moved: Mutex::new(Vec::new()),
            slow: Mutex::new(Vec::new()),
            rejected: Mutex::new((0, Vec::new())),
            queue_rejected: Mutex::new((0, Vec::new())),
            fx: Mutex::new(FxQueue::new()),
            props: Mutex::new(PropQueue::with_table(prop_events::table_of(&world))),
            notes: Mutex::new(std::collections::VecDeque::new()),
        });
        let (tx, rx) = mpsc::channel();
        let period = config.period;
        let sim = Sim {
            period,
            speed: Speed::One,
            viewer_hold: false,
            interrupt: false,
            jump: None,
            fx_quiet: false,
            world,
            started: !config.start_paused,
            paused: false,
            config,
            rx,
            shared: Arc::clone(&shared),
            statics,
            retired: Vec::new(),
            ghost: None,
            log,
            last_step: Duration::ZERO,
            fx_scratch: Vec::with_capacity(256),
            ais,
            wanted: Vec::new(),
            save_at: None,
            feed_next: 0,
            feed_done: false,
        };
        let join = thread::Builder::new()
            .name("sf-sim".into())
            .spawn(move || sim.run())?;
        Ok(SimHandle {
            tx,
            shared,
            join: Some(join),
            exit: None,
            period,
        })
    }

    /// The newest snapshot. Cheap (a lock for a pointer copy) and never
    /// waits for the sim: safe to call every frame, and as often as needed.
    pub fn latest(&self) -> Arc<SimSnapshot> {
        Arc::clone(&lock(&self.shared.latest))
    }

    /// Sends `command` from `player` for the tick after the newest snapshot's
    /// ([`INPUT_DELAY_TICKS`]) and returns that tick.
    pub fn send(&self, player: PlayerId, command: Command) -> Tick {
        let tick = self.latest().tick().saturating_add(INPUT_DELAY_TICKS);
        self.send_at(tick, player, command);
        tick
    }

    /// Sends `command` from `player` for `tick`. Commands reach the world in
    /// the order they were sent.
    pub fn send_at(&self, tick: Tick, player: PlayerId, command: Command) {
        // A dead sim thread has nobody to tell: the main loop notices it with
        // `is_running`.
        let _ = self.tx.send(Msg::Command {
            tick,
            player,
            command,
        });
    }

    /// Asks the simulation, in every snapshot from the next one on, whether `query.player` may
    /// build `query.kind` on `query.cell` (WP6.2); `None` stops asking. The answer is
    /// `World::preview_placement`, read with [`SimSnapshot::ghost`]. Send it when the question
    /// changes, not every frame.
    pub fn set_ghost(&self, query: Option<GhostQuery>) {
        let _ = self.tx.send(Msg::Ghost(query));
    }

    /// The builds the world refused (WP6.2), as `(how many in all, the last ones)`: each with
    /// the tick, the player, the kind, the cell and the reason. A `BuildStructure` that is
    /// refused is reported here and nowhere else; the game says it on the console.
    pub fn rejected_builds(&self) -> (u64, Vec<PlacementRejection>) {
        lock(&self.shared.rejected).clone()
    }

    /// The production commands the world refused (WP11.2e), as `(how many in all, the last ones)`,
    /// like [`SimHandle::rejected_builds`].
    pub fn rejected_production(&self) -> (u64, Vec<ProductionRejection>) {
        lock(&self.shared.queue_rejected).clone()
    }

    /// Moves every effects event recorded since the last call to the end of `out`, in tick order (WP5.6a).
    /// Each event is delivered once; none is lost to a catch-up pass or a snapshot nobody read, apart from
    /// the ones a full queue dropped ([`SimCounters::fx_dropped`]). Call it once per frame, with a vector
    /// that is reused.
    pub fn drain_fx(&self, out: &mut Vec<FxEvent>) {
        lock(&self.shared.fx).drain_into(out);
    }

    /// The map props that changed since the last call, and the whole table first when there is a new one (WP11.14i,
    /// see [`crate::prop_events`]). Empty for a world without props.
    pub fn drain_props(&self) -> PropUpdate {
        lock(&self.shared.props).drain()
    }

    /// Moves every trigger note (WP10.3a: `Message`, `CameraTo`) recorded since the last call to the end of
    /// `out`, in tick order. Each note is delivered once; none is lost to a catch-up pass or a snapshot nobody
    /// read, apart from the oldest when more than [`NOTES_CAP`] wait.
    pub fn drain_notes(&self, out: &mut Vec<sf_sim::triggers::TriggerNote>) {
        out.extend(lock(&self.shared.notes).drain(..));
    }

    /// Asks for a save (WP13.1e-2, `docs/rules/save.md` "The save point in the game"). The thread answers between
    /// two ticks, in order with the messages sent before: after the step of tick N and before the thinks of
    /// N + 1, held or not, and whatever paces it. Commands sent before this call are in the save (its world's
    /// queue and its log); commands sent after it are in neither. The answer is read with [`SaveRequest::wait`],
    /// so the caller may go on (send commands, draw) meanwhile.
    pub fn request_save(&self) -> SaveRequest {
        let (reply, rx) = mpsc::channel();
        // A dead thread drops the message, and with it `reply`: the wait then says `Stopped`.
        let _ = self.tx.send(Msg::Save(reply));
        SaveRequest { rx }
    }

    /// Asks for a save at the save point of `tick` (WP13.1e-3, `sf_game --save-at TICK FILE`): the thread saves
    /// right after the step that makes the world have run `tick` ticks, before it handles any message or thinks
    /// for the next tick, however it is paced: with its own clock too, where a pass can run several ticks, the
    /// save is of exactly that tick. A world that stands at `tick` when the message is handled is saved at once;
    /// one that is past it answers [`SimSaveError::Passed`]. One such save waits at a time: a second request
    /// replaces the first, whose wait then says [`SimSaveError::Stopped`].
    pub fn request_save_at(&self, tick: Tick) -> SaveRequest {
        let (reply, rx) = mpsc::channel();
        let _ = self.tx.send(Msg::SaveAt(tick, reply));
        SaveRequest { rx }
    }

    /// [`SimHandle::request_save`] and [`SaveRequest::wait`] in one: the parts of a save, or why there are none
    /// (a thread that has ended or does not answer within `timeout` is an error, never a hang).
    pub fn save(&self, timeout: Duration) -> Result<SaveParts, SimSaveError> {
        if self.join.is_none() {
            return Err(SimSaveError::Stopped);
        }
        self.request_save().wait(timeout)
    }

    /// What the replay of the thread's [`Feed`] found out: `None` while it plays (and always for a thread
    /// without a feed), then [`ReplayVerdict::Proven`], [`ReplayVerdict::Diverged`] (also early, when the world
    /// refuses a logged command) or [`ReplayVerdict::Unverified`].
    pub fn replay_verdict(&self) -> Option<ReplayVerdict> {
        *lock(&self.shared.verdict)
    }

    /// The speed of a replay (WP13.2b, [`SimConfig::speed_control`]): the clock's period changes at once and no tick is
    /// owed for the time before (the clock starts again from that moment), so no tick is skipped or repeated. `Max`
    /// runs ticks for [`MAX_PASS_BUDGET`] at a time. A thread without `speed_control` ignores it.
    pub fn set_speed(&self, speed: Speed) {
        let _ = self.tx.send(Msg::Speed(speed));
    }

    /// The viewer holds a replay (`true`) or lets it go on (`false`) (WP13.2b). Not the pause menu's hold
    /// ([`SimHandle::set_paused`]): the two are separate, the thread runs only when neither holds it.
    pub fn set_viewer_hold(&self, held: bool) {
        let _ = self.tx.send(Msg::Hold(held));
    }

    /// Steps exactly `ticks` ticks while the viewer holds the replay, publishing after each, and stays held (WP13.2b).
    /// Ignored when the viewer does not hold it, while the pause menu does, and at the end of the replay.
    pub fn step_held(&self, ticks: u32) {
        let _ = self.tx.send(Msg::StepHeld(ticks));
    }

    /// Runs the replay forward to `tick` at Max speed (WP13.2b): no effects are recorded for the ticks it skips,
    /// the picture is published once per [`MAX_PASS_BUDGET`], and the viewer's hold does not stop it (the pause menu's
    /// does). Never past the end of the feed; a tick that has passed already is an empty jump. Watch
    /// [`SimHandle::jumps_done`] for its end.
    pub fn run_to(&self, tick: Tick) {
        let _ = self.tx.send(Msg::RunTo(tick));
    }

    /// Whose fog the next snapshots carry: a player, or `None` for the whole map (WP13.2b).
    pub fn watch(&self, player: Option<PlayerId>) {
        let _ = self.tx.send(Msg::Watch(player));
    }

    /// How many jumps ([`SimHandle::run_to`]) have ended: one more than before once the one asked for is over.
    pub fn jumps_done(&self) -> u64 {
        self.shared.jumps_done.load(Ordering::Acquire)
    }

    /// Starts the clock of a thread made with [`SimConfig::start_paused`].
    pub fn start(&self) {
        let _ = self.tx.send(Msg::Start);
    }

    /// Holds the sim (`true`) or lets it go on (`false`), the pause menu's switch (WP11.5a). While held
    /// the thread steps no tick at all, with its own clock or for [`SimHandle::advance`]; commands
    /// that are sent still reach the world's queue for their tick. The message is in order with the
    /// commands, so ticks that were already running finish first. On release the clock starts again
    /// from that moment: the time that passed is not owed as ticks (that would be a burst of
    /// catch-up), and no tick is skipped or repeated, so the run is the one without the pause with a
    /// gap in wall time. Pausing is not a command and the world never hears of it.
    pub fn set_paused(&self, paused: bool) {
        let _ = self.tx.send(Msg::Pause(paused));
    }

    /// [`Pacing::Manual`]: runs `ticks` ticks, after the commands sent so
    /// far, and publishes a snapshot after each. Ignored by a realtime sim.
    pub fn advance(&self, ticks: u32) {
        let _ = self.tx.send(Msg::Advance(ticks));
    }

    /// Waits until a snapshot of at least `tick` ticks run is published and
    /// returns the newest one; `None` after `timeout`.
    pub fn wait_for_tick(&self, tick: Tick, timeout: Duration) -> Option<Arc<SimSnapshot>> {
        let guard = lock(&self.shared.latest);
        let (guard, _) = self
            .shared
            .published
            .wait_timeout_while(guard, timeout, |snap| snap.tick() < tick)
            .unwrap_or_else(PoisonError::into_inner);
        (guard.tick() >= tick).then(|| Arc::clone(&guard))
    }

    /// The length of a tick on this sim's clock.
    pub fn period(&self) -> Duration {
        self.period
    }

    /// The thread's counters now.
    pub fn counters(&self) -> SimCounters {
        let s = &self.shared;
        SimCounters {
            ticks: s.ticks.load(Ordering::Relaxed),
            behind_passes: s.behind_passes.load(Ordering::Relaxed),
            clock_resets: s.clock_resets.load(Ordering::Relaxed),
            late_commands: s.late_commands.load(Ordering::Relaxed),
            late_publishes: s.late_publishes.load(Ordering::Relaxed),
            step_micros: s.step_micros.load(Ordering::Relaxed),
            max_pass_ticks: s.max_pass_ticks.load(Ordering::Relaxed),
            fx_recorded: s.fx_recorded.load(Ordering::Relaxed),
            fx_dropped: s.fx_dropped.load(Ordering::Relaxed),
            fx_unresolved: s.fx_unresolved.load(Ordering::Relaxed),
            thinks: s.thinks.load(Ordering::Relaxed),
            think_micros: s.think_micros.load(Ordering::Relaxed),
            think_max_micros: s.think_max_micros.load(Ordering::Relaxed),
            refused_in_replay: s.refused_in_replay.load(Ordering::Relaxed),
        }
    }

    /// How long each tick took since the thread began, in milliseconds, from
    /// the `from`-th tick on.
    pub fn tick_ms_since(&self, from: usize) -> Vec<f64> {
        lock(&self.shared.tick_micros)
            .iter()
            .skip(from)
            .map(|&us| f64::from(us) / 1e3)
            .collect()
    }

    /// The commands that were moved to a later tick because theirs had run
    /// (the last [`MOVED_LOG_CAP`]), each with the tick that was asked for
    /// and the tick it ran at. Always kept, whatever
    /// [`SimConfig::record_commands`] says.
    pub fn moved_commands(&self) -> Vec<LoggedCommand> {
        lock(&self.shared.moved).clone()
    }

    /// The ticks that took longer than [`SLOW_TICK_MICROS`] and whose number is in `from..=to`, as
    /// `(tick number, milliseconds, of which thinking)`; the tick number is the one that ran (the first
    /// is 0). The third number (WP9.1d) is the time the computer opponents thought in that tick, which is
    /// part of the first; 0 when none thought, or when the thinks were not slow enough to be kept
    /// ([`SLOW_THINK_MICROS`]). The hitch log asks for the range of a slow frame;
    /// [`SimHandle::all_slow_ticks`] for the whole play.
    pub fn slow_ticks(&self, from: u64, to: u64) -> Vec<(u64, f64, f64)> {
        let thinks = lock(&self.shared.slow_thinks);
        lock(&self.shared.slow)
            .iter()
            .filter(|&&(tick, _)| (from..=to).contains(&tick))
            .map(|&(tick, us)| {
                let think = thinks
                    .iter()
                    .find(|&&(t, _)| t == tick)
                    .map_or(0, |&(_, us)| us);
                (tick, f64::from(us) / 1e3, f64::from(think) / 1e3)
            })
            .collect()
    }

    /// Every tick over [`SLOW_TICK_MICROS`] so far (the first [`SLOW_TICKS_CAP`]).
    pub fn all_slow_ticks(&self) -> Vec<(u64, f64, f64)> {
        self.slow_ticks(0, u64::MAX)
    }

    /// `(ticks run, checksum)` after every 100th tick.
    pub fn checkpoints(&self) -> Vec<(u64, u64)> {
        lock(&self.shared.checkpoints).clone()
    }

    /// False once the thread has ended: stopped, or panicked.
    pub fn is_running(&self) -> bool {
        self.join.as_ref().is_some_and(|j| !j.is_finished())
    }

    /// Tells the thread to stop, waits for it (at most the tick that is
    /// running) and returns what it left. Does nothing the second time.
    pub fn stop(&mut self) -> &SimExit {
        if let Some(join) = self.join.take() {
            // Ignored when the thread is already gone.
            let _ = self.tx.send(Msg::Shutdown);
            self.exit = Some(join.join().unwrap_or_else(|payload| {
                // Keep what it panicked with and say so: the default panic
                // hook printed it on the sim thread, this puts it where the
                // game's own messages are.
                let message = panic_text(payload.as_ref());
                eprintln!("sf_game: the simulation thread panicked: {message}");
                SimExit {
                    panicked: true,
                    panic_message: Some(message),
                    ..SimExit::default()
                }
            }));
        }
        self.exit.get_or_insert_with(SimExit::default)
    }
}

/// The text of a panic payload (`panic!("..")` gives a `&str` or a `String`).
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(not a text)".to_owned())
}

impl Drop for SimHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// How far between the snapshot's last two states the picture is at `now`,
/// `0.0` to `1.0`.
///
/// The snapshot's last tick was due at `pace.due`; its result is shown from
/// [`interp_delay`] later (at most [`INTERP_DELAY`]) for one `pace.period`, the length of a tick on the clock it was
/// made under (WP13.2b: the speed can change, so the period is the snapshot's, not the handle's). Before that the
/// picture is still finishing the tick before (the previous snapshot at alpha 1), so a new snapshot that was
/// published in time starts at 0 exactly where the old one ended. Past the end it holds at 1 (the sim is behind: no
/// extrapolation).
pub fn interpolation_alpha(now: Instant, pace: &Pace) -> f32 {
    let shown = now
        .saturating_duration_since(pace.due)
        .saturating_sub(interp_delay(pace.period));
    (shown.as_secs_f64() / pace.period.as_secs_f64().max(1e-9)).min(1.0) as f32
}

enum Flow {
    Go,
    Stop,
}

/// The sim thread's state.
struct Sim {
    world: World,
    config: SimConfig,
    /// The clock runs (false only while held by `start_paused`).
    started: bool,
    /// Held by [`SimHandle::set_paused`]: no tick runs.
    paused: bool,
    rx: Receiver<Msg>,
    shared: Arc<Shared>,
    statics: Statics,
    /// Snapshots that were published and replaced, waiting for the main
    /// thread to let go so that their buffers can be used again.
    retired: Vec<Arc<SimSnapshot>>,
    /// The placement question to answer in every snapshot (WP6.2).
    ghost: Option<GhostQuery>,
    log: Vec<LoggedCommand>,
    last_step: Duration,
    /// Where [`fx_events::record`] puts a tick's events before they join the queue (reused).
    fx_scratch: Vec<FxEvent>,
    /// The computer opponents (WP9.1d), ascending by player.
    ais: Vec<sf_ai::Ai>,
    /// Where an AI's commands are collected in a think (reused).
    wanted: Vec<Command>,
    /// The save asked for at a tick that has not run yet ([`SimHandle::request_save_at`]).
    save_at: Option<(Tick, Sender<Result<SaveParts, SimSaveError>>)>,
    /// How many commands of the [`Feed`] are scheduled.
    feed_next: usize,
    /// The feed has reached its end and the verdict is given.
    feed_done: bool,
    /// The length of a tick on the clock now: `config.period` at 1x, the replay's speed otherwise (WP13.2b).
    period: Duration,
    speed: Speed,
    /// The viewer holds the replay ([`Msg::Hold`]); the pause menu's hold is `paused`.
    viewer_hold: bool,
    /// A message changed what the clock does (the speed, a hold, a jump): the wait for the next tick ends and the
    /// clock starts again from that moment.
    interrupt: bool,
    /// A jump that has not ended ([`Msg::RunTo`]).
    jump: Option<Tick>,
    /// The ticks being run record no effects (a jump).
    fx_quiet: bool,
}

impl Sim {
    fn run(mut self) -> SimExit {
        self.settle_feed();
        match self.config.pacing {
            Pacing::Realtime => self.run_realtime(),
            Pacing::Manual => self.run_manual(),
        }
        SimExit {
            ticks: self.world.tick().0,
            checksums: self.world.checksum_history().to_vec(),
            checksums_start: self.world.checksum_history_start(),
            commands: std::mem::take(&mut self.log),
            panicked: false,
            panic_message: None,
        }
    }

    fn run_manual(&mut self) {
        loop {
            if self.jump_ready() {
                // A jump runs in chunks, so that a message (a stop) is heard between them.
                self.jump_chunk();
                while let Ok(msg) = self.rx.try_recv() {
                    if matches!(self.handle(msg), Flow::Stop) {
                        return;
                    }
                }
                continue;
            }
            match self.rx.recv() {
                Ok(msg) => {
                    if matches!(self.handle(msg), Flow::Stop) {
                        return;
                    }
                }
                Err(_) => return,
            }
        }
    }

    fn run_realtime(&mut self) {
        while !self.started {
            match self.rx.recv() {
                Ok(msg) => {
                    if matches!(self.handle(msg), Flow::Stop) {
                        return;
                    }
                }
                Err(_) => return,
            }
        }
        let mut due = Instant::now();
        loop {
            if self.jump_ready() {
                self.jump_chunk();
                due = Instant::now();
                while let Ok(msg) = self.rx.try_recv() {
                    if matches!(self.handle(msg), Flow::Stop) {
                        return;
                    }
                }
                continue;
            }
            if !self.wait_until(due) {
                return;
            }
            if std::mem::take(&mut self.interrupt) {
                // The speed, a hold or a jump changed: the clock starts again from this moment (no burst, no owed ticks).
                due = Instant::now();
            }
            if self.jump_ready() {
                continue;
            }
            if self.held() {
                // Held (the pause menu, or the end of a replay): no tick runs until it is released, and the clock then starts
                // again from that moment, so the time spent held is not owed as ticks.
                if !self.wait_while_paused() {
                    return;
                }
                due = Instant::now();
                continue;
            }
            if self.speed == Speed::Max && self.config.speed_control {
                if !self.max_pass() {
                    return;
                }
                due = Instant::now();
                continue;
            }
            let period = self.period;
            let pass_start = Instant::now();
            let behind = pass_start.saturating_duration_since(due);
            let owed = 1 + (behind.as_nanos() / period.as_nanos().max(1)) as u64;
            let mut steps = owed.min(1 + u64::from(self.config.max_catch_up));
            if let Some((n, k)) = self.config.forced_pass {
                let start = self.world.tick().0;
                if start <= n && n < start + steps.max(u64::from(k)) {
                    steps = n - start + u64::from(k);
                    self.config.forced_pass = None;
                }
            }
            let mut last_due = due;
            let mut ran = 0u64;
            for k in 0..steps {
                // Commands that came while the last tick ran go in before
                // this one.
                while let Ok(msg) = self.rx.try_recv() {
                    if matches!(self.handle(msg), Flow::Stop) {
                        return;
                    }
                }
                // A hold that came with them stops the pass here, before the tick it would start.
                if self.held() {
                    break;
                }
                last_due = due + period * k as u32;
                self.step_once();
                ran += 1;
            }
            if ran == 0 {
                continue;
            }
            let steps = ran;
            due += period * steps as u32;
            self.shared
                .max_pass_ticks
                .fetch_max(steps, Ordering::Relaxed);
            let now = Instant::now();
            let lag = now.saturating_duration_since(due);
            if !lag.is_zero() {
                self.shared.behind_passes.fetch_add(1, Ordering::Relaxed);
            }
            if lag > period * self.config.max_lag_ticks {
                // Too far behind to catch up: the game runs slower than the
                // clock from here. No tick is skipped.
                due = now;
                self.shared.clock_resets.fetch_add(1, Ordering::Relaxed);
            }
            self.publish(last_due, lag);
            // A burst of catch-up ticks is followed by the rest of its
            // interval: never more than `1 + max_catch_up` ticks per
            // `period` of wall time.
            if steps > 1 && !self.wait_until(pass_start + period) {
                return;
            }
        }
    }

    /// Handles messages (commands still go to the world's queue) until the hold is released; false
    /// when the thread should end.
    fn wait_while_paused(&mut self) -> bool {
        while self.held() && !self.jump_ready() {
            match self.rx.recv() {
                Ok(msg) => {
                    if matches!(self.handle(msg), Flow::Stop) {
                        return false;
                    }
                }
                Err(_) => return false,
            }
        }
        true
    }

    /// Handles messages until `deadline`; false when the thread should end.
    fn wait_until(&mut self, deadline: Instant) -> bool {
        loop {
            // A change that came while a pass ran (it was handled between two ticks) is not waited out: the clock
            // starts again at once (WP13.2b: a speed key pressed in that moment took the old period to act).
            if self.interrupt {
                return true;
            }
            let now = Instant::now();
            if now >= deadline {
                return true;
            }
            match self.rx.recv_timeout(deadline - now) {
                Ok(msg) => {
                    if matches!(self.handle(msg), Flow::Stop) {
                        return false;
                    }
                    if self.interrupt {
                        return true;
                    }
                }
                Err(RecvTimeoutError::Timeout) => return true,
                Err(RecvTimeoutError::Disconnected) => return false,
            }
        }
    }

    fn handle(&mut self, msg: Msg) -> Flow {
        match msg {
            Msg::Command {
                tick,
                player,
                command,
            } => {
                if self.config.feed.is_some() {
                    // A replay takes no command: the log is the game.
                    self.shared
                        .refused_in_replay
                        .fetch_add(1, Ordering::Relaxed);
                } else {
                    self.schedule(tick, player, command);
                }
            }
            Msg::Advance(n) => {
                // Held: no tick, not even one that was asked for by hand.
                if self.config.pacing == Pacing::Manual {
                    for _ in 0..n {
                        if self.held() {
                            break;
                        }
                        self.step_once();
                        self.publish(Instant::now(), Duration::ZERO);
                    }
                }
            }
            Msg::Start => self.started = true,
            Msg::Pause(paused) => self.paused = paused,
            Msg::Ghost(query) => {
                self.ghost = query;
                // Stepped by hand there is no clock to carry the answer to the next snapshot.
                if self.config.pacing == Pacing::Manual {
                    self.publish(Instant::now(), Duration::ZERO);
                }
            }
            Msg::Save(reply) => {
                // Asked for nothing more than an answer: a caller that stopped waiting is no error here.
                let _ = reply.send(self.save_parts());
            }
            Msg::SaveAt(tick, reply) => {
                let now = self.world.tick();
                if now == tick {
                    let _ = reply.send(self.save_parts());
                } else if now > tick {
                    let _ = reply.send(Err(SimSaveError::Passed { asked: tick, now }));
                } else {
                    self.save_at = Some((tick, reply));
                }
            }
            Msg::Speed(speed) => {
                if self.config.speed_control {
                    self.speed = speed;
                    self.period = speed.period(self.config.period);
                    self.interrupt = true;
                }
            }
            Msg::Hold(held) => {
                if self.config.speed_control {
                    self.viewer_hold = held;
                    self.interrupt = true;
                }
            }
            Msg::StepHeld(n) => {
                // Only a held replay is stepped by hand, and not under the pause menu or past its end. `viewer_hold`
                // can only be set with `speed_control` (`Msg::Hold`), so a match that is played never gets here.
                if self.viewer_hold {
                    for _ in 0..n {
                        if self.paused || self.at_feed_end() {
                            break;
                        }
                        self.step_once();
                        self.publish(Instant::now(), Duration::ZERO);
                    }
                }
            }
            Msg::RunTo(tick) => {
                if self.config.speed_control {
                    let tick = self.jump.map_or(tick, |old| old.max(tick));
                    if tick <= self.world.tick() {
                        // Nothing to run: an empty jump, ended at once.
                        self.shared.jumps_done.fetch_add(1, Ordering::Release);
                    } else {
                        if self.jump.is_none() {
                            // What was recorded before the jump is as stale as what the jump skips.
                            lock(&self.shared.fx).clear();
                        }
                        self.jump = Some(tick);
                        self.interrupt = true;
                    }
                }
            }
            Msg::Watch(player) => {
                if self.config.speed_control {
                    self.statics.set_local(player);
                    // Nothing runs to carry the change to the next snapshot while the thread is held or stepped by hand.
                    if self.held() || self.config.pacing == Pacing::Manual {
                        self.publish(Instant::now(), Duration::ZERO);
                    }
                }
            }
            Msg::Shutdown => return Flow::Stop,
        }
        Flow::Go
    }

    /// A jump waits to be run and nothing stops it: the pause menu holds it, the viewer's hold does not.
    fn jump_ready(&self) -> bool {
        self.jump.is_some() && !self.paused
    }

    /// Runs the jump for one [`MAX_PASS_BUDGET`] (WP13.2b), without recording effects, and publishes once. The jump
    /// ends at its tick or the end of the feed, whichever comes first.
    fn jump_chunk(&mut self) {
        let Some(target) = self.jump else {
            return;
        };
        let stop_at = match &self.config.feed {
            Some(feed) => target.min(feed.end),
            None => target,
        };
        let began = Instant::now();
        let mut ran = false;
        self.fx_quiet = true;
        while self.world.tick() < stop_at {
            self.step_once();
            ran = true;
            if began.elapsed() >= MAX_PASS_BUDGET {
                break;
            }
        }
        self.fx_quiet = false;
        if ran {
            // The steps of a jump file no prop events: the picture takes the table as it stands.
            if self.world.prop_count() > 0 {
                lock(&self.shared.props).resync(prop_events::table_of(&self.world));
            }
            self.publish(Instant::now(), Duration::ZERO);
        }
        if self.world.tick() >= stop_at {
            self.jump = None;
            self.shared.jumps_done.fetch_add(1, Ordering::Release);
        }
    }

    /// One pass at Max speed (WP13.2b): ticks for [`MAX_PASS_BUDGET`], messages heard between them, one snapshot.
    /// False when the thread should end.
    fn max_pass(&mut self) -> bool {
        let began = Instant::now();
        let mut ran = false;
        loop {
            while let Ok(msg) = self.rx.try_recv() {
                if matches!(self.handle(msg), Flow::Stop) {
                    return false;
                }
            }
            if self.held() || self.jump_ready() || self.speed != Speed::Max {
                break;
            }
            self.step_once();
            ran = true;
            if began.elapsed() >= MAX_PASS_BUDGET {
                break;
            }
        }
        if ran {
            self.publish(Instant::now(), Duration::ZERO);
        }
        true
    }

    /// The save of the game as it stands (WP13.1e-2). Called only from [`Sim::handle`], so only between two
    /// steps: the world after tick N, the AIs before their thinks of N + 1 (the save point of `save.md`).
    fn save_parts(&self) -> Result<SaveParts, SimSaveError> {
        if !self.config.saves || self.config.feed.is_some() {
            return Err(SimSaveError::NotAMatch);
        }
        let began = Instant::now();
        let world = self.world.save().map_err(SimSaveError::World)?;
        let mut ais = Vec::with_capacity(self.ais.len());
        for ai in &self.ais {
            let bytes = ai.save().map_err(|e| SimSaveError::Ai(ai.player(), e))?;
            ais.push((ai.player(), bytes));
        }
        let log = self.log.iter().map(LoggedCommand::to_saved).collect();
        Ok(SaveParts {
            tick: self.world.tick(),
            checksum: self.world.checksum(),
            rules_digest: self.world.rules_digest(),
            world,
            ais,
            log,
            took: began.elapsed(),
        })
    }

    /// No tick runs: the pause menu holds the sim, the viewer holds the replay, or a replay has reached the end of
    /// its log.
    fn held(&self) -> bool {
        self.paused || self.viewer_hold || self.at_feed_end()
    }

    fn at_feed_end(&self) -> bool {
        self.config
            .feed
            .as_ref()
            .is_some_and(|f| self.world.tick() >= f.end)
    }

    /// The feed (WP13.2a): schedules every logged command that has arrived by the tick the world stands at, in log
    /// order, for the tick it ran at. A command the world refuses ends the replay's proof at once.
    fn feed_due(&mut self) {
        while let Some(feed) = &self.config.feed
            && let Some(c) = feed.log.get(self.feed_next)
            && c.arrived <= self.world.tick()
        {
            let (effective, player, command) = (c.effective, c.player, c.command.clone());
            self.feed_next += 1;
            if !self.schedule_as(effective, player, command, true) {
                self.say_verdict(false);
            }
        }
    }

    /// At the end of the log: the arrivals of the end tick are in (the save point of the file that wrote
    /// it), and the world's checksum is compared with the stored one. Done once.
    fn settle_feed(&mut self) {
        if self.feed_done || !self.at_feed_end() {
            return;
        }
        self.feed_done = true;
        self.feed_due();
        self.say_verdict(true);
    }

    /// Puts the verdict in [`Shared`]: a refusal (`at_end` false) is a divergence; at the end the checksum is compared.
    /// The first divergence stays.
    fn say_verdict(&mut self, at_end: bool) {
        let Some(expect) = self.config.feed.as_ref().map(|f| f.expect) else {
            return;
        };
        let got = self.world.checksum();
        let mut verdict = lock(&self.shared.verdict);
        if matches!(*verdict, Some(ReplayVerdict::Diverged { .. })) {
            return;
        }
        *verdict = match (expect, at_end) {
            (_, false) => Some(ReplayVerdict::Diverged {
                expected: expect.unwrap_or(0),
                got,
            }),
            (Some(expected), true) if expected == got => Some(ReplayVerdict::Proven),
            (Some(expected), true) => Some(ReplayVerdict::Diverged { expected, got }),
            (None, true) => Some(ReplayVerdict::Unverified),
        };
    }

    /// Hands a command to the world, for the tick asked or, when that has run, the next.
    fn schedule(&mut self, tick: Tick, player: PlayerId, command: Command) {
        self.schedule_as(tick, player, command, false);
    }

    /// Hands a command to the world; false when the world refuses it. `exact`: for the tick asked, never a later
    /// one (a replay does not move a command: one for a tick that has run is refused).
    fn schedule_as(&mut self, tick: Tick, player: PlayerId, command: Command, exact: bool) -> bool {
        let now = self.world.tick();
        let effective = if exact { tick } else { tick.max(now) };
        let moved = effective != tick;
        if moved {
            self.shared.late_commands.fetch_add(1, Ordering::Relaxed);
        }
        let keep = self.config.keeps_log();
        let logged = (keep || moved).then(|| command.clone());
        match self.world.schedule(effective, player, command) {
            Ok(()) => {
                if let Some(command) = logged {
                    let entry = LoggedCommand {
                        requested: tick,
                        effective,
                        arrived: now,
                        player,
                        command,
                    };
                    if moved {
                        eprintln!(
                            "sf_game: sim: a command for tick {tick} came after it had run; \
                             it runs in tick {effective}"
                        );
                        let mut kept = lock(&self.shared.moved);
                        if kept.len() >= MOVED_LOG_CAP {
                            kept.remove(0);
                        }
                        kept.push(entry.clone());
                    }
                    if keep {
                        self.log.push(entry);
                    }
                }
                true
            }
            Err(e) => {
                eprintln!("sf_game: sim: command refused: {e}");
                false
            }
        }
    }

    /// The thinks of this tick (WP9.1d): every AI that is due thinks on the world as it is, before the step,
    /// and its commands are scheduled for the tick about to run through [`Sim::schedule`]. Returns the time
    /// the thinks took, in microseconds.
    fn think_ais(&mut self) -> u32 {
        let mut spent = 0u32;
        let mut ais = std::mem::take(&mut self.ais);
        for ai in &mut ais {
            let tick = self.world.tick();
            if !ai.due(tick) {
                continue;
            }
            let began = Instant::now();
            self.wanted.clear();
            ai.think(&self.world, &mut self.wanted);
            if let Some((at, extra)) = self.config.think_hitch
                && at == self.world.tick().0
            {
                thread::sleep(extra);
            }
            let micros = u32::try_from(began.elapsed().as_micros()).unwrap_or(u32::MAX);
            spent = spent.saturating_add(micros);
            let shared = &self.shared;
            shared.thinks.fetch_add(1, Ordering::Relaxed);
            shared
                .think_micros
                .fetch_add(u64::from(micros), Ordering::Relaxed);
            shared
                .think_max_micros
                .fetch_max(u64::from(micros), Ordering::Relaxed);
            let mut commands = std::mem::take(&mut self.wanted);
            for command in commands.drain(..) {
                self.schedule(tick, ai.player(), command);
            }
            self.wanted = commands;
        }
        self.ais = ais;
        if spent > SLOW_THINK_MICROS {
            let mut slow = lock(&self.shared.slow_thinks);
            if slow.len() < SLOW_TICKS_CAP {
                slow.push((self.world.tick().0, spent));
            }
        }
        spent
    }

    /// One `World::step`, timed; the thinks of the computer opponents come first and are part of the time.
    fn step_once(&mut self) {
        let began = Instant::now();
        let number = self.world.tick().0;
        self.feed_due();
        // The feed goes in before the thinks, as in `sf_headless::run::replay_log`; that order cannot show in a
        // replay because no AI runs in one. This guard keeps it so: a feed and an AI list never meet.
        assert!(
            self.config.feed.is_none() || self.ais.is_empty(),
            "a replay runs no AI"
        );
        self.think_ais();
        let report = self.world.step();
        if !self.fx_quiet {
            self.record_fx();
            if self.world.prop_count() > 0 {
                prop_events::record(&self.world, &mut lock(&self.shared.props));
            }
        }
        let notes = self.world.trigger_notes();
        if !notes.is_empty() {
            push_notes(&mut lock(&self.shared.notes), notes);
        }
        if report.placements_rejected > 0 {
            let mut kept = lock(&self.shared.rejected);
            kept.0 += u64::from(report.placements_rejected);
            kept.1.extend_from_slice(self.world.placement_rejections());
            let excess = kept.1.len().saturating_sub(REJECTED_LOG_CAP);
            kept.1.drain(..excess);
        }
        if report.production_rejected > 0 {
            let mut kept = lock(&self.shared.queue_rejected);
            kept.0 += u64::from(report.production_rejected);
            kept.1.extend_from_slice(self.world.production_rejections());
            let excess = kept.1.len().saturating_sub(REJECTED_LOG_CAP);
            kept.1.drain(..excess);
        }
        if self.config.panic_at == Some(number) {
            panic!("sim thread test hook: panic in tick {number}");
        }
        if !self.config.extra_tick_time.is_zero() {
            thread::sleep(self.config.extra_tick_time);
        }
        if let Some((at, extra)) = self.config.hitch
            && at == number
        {
            thread::sleep(extra);
        }
        let spent = began.elapsed();
        self.last_step = spent;
        let micros = u32::try_from(spent.as_micros()).unwrap_or(u32::MAX);
        let shared = &self.shared;
        shared.ticks.fetch_add(1, Ordering::Relaxed);
        shared
            .step_micros
            .fetch_add(u64::from(micros), Ordering::Relaxed);
        {
            let mut times = lock(&shared.tick_micros);
            if times.len() < TICK_TIMES_CAP {
                times.push(micros);
            }
        }
        if micros > SLOW_TICK_MICROS {
            let mut slow = lock(&shared.slow);
            if slow.len() < SLOW_TICKS_CAP {
                slow.push((number, micros));
            }
        }
        let ran = self.world.tick().0;
        if ran.is_multiple_of(CHECKPOINT_EVERY) {
            lock(&shared.checkpoints).push((ran, report.checksum));
        }
        // The save point of this tick (`--save-at`): after its step, before any message or think of the next.
        if self
            .save_at
            .as_ref()
            .is_some_and(|(at, _)| *at == self.world.tick())
            && let Some((_, reply)) = self.save_at.take()
        {
            let _ = reply.send(self.save_parts());
        }
        // The end of a replay's log: the feed of the last tick, the proof (WP13.2a).
        self.settle_feed();
    }

    /// The effects events of the tick that has just run, into the queue (WP5.6a). Read-only on the world.
    fn record_fx(&mut self) {
        self.fx_scratch.clear();
        let unresolved = fx_events::record(&self.world, &mut self.fx_scratch);
        if self.fx_scratch.is_empty() && unresolved == 0 {
            return;
        }
        let mut queue = lock(&self.shared.fx);
        let (dropped_before, recorded_before) = (queue.dropped(), queue.recorded());
        for event in self.fx_scratch.drain(..) {
            queue.push(event);
        }
        queue.add_unresolved(unresolved);
        let shared = &self.shared;
        shared
            .fx_recorded
            .fetch_add(queue.recorded() - recorded_before, Ordering::Relaxed);
        shared
            .fx_dropped
            .fetch_add(queue.dropped() - dropped_before, Ordering::Relaxed);
        shared
            .fx_unresolved
            .fetch_add(unresolved, Ordering::Relaxed);
    }

    /// Builds the snapshot of the world as it is and makes it the newest.
    fn publish(&mut self, due: Instant, lag: Duration) {
        let mut next = self.take_buffer();
        let pace = Pace {
            due,
            step: self.last_step,
            lag,
            period: self.period,
        };
        Arc::get_mut(&mut next)
            .expect("a buffer taken from the pool is held by nobody else")
            .fill(&self.world, &self.statics, pace);
        if let Some(query) = self.ghost {
            Arc::get_mut(&mut next)
                .expect("a buffer taken from the pool is held by nobody else")
                .answer(&self.world, query);
        }
        // Counted when the snapshot is ready, which is when the main thread
        // can first see it.
        if self.config.pacing == Pacing::Realtime && due.elapsed() > interp_delay(self.period) {
            self.shared.late_publishes.fetch_add(1, Ordering::Relaxed);
        }
        let old = std::mem::replace(&mut *lock(&self.shared.latest), next);
        self.shared.published.notify_all();
        self.retired.push(old);
        while self.retired.len() > RETIRED_KEPT {
            self.retired.remove(0);
        }
    }

    /// A buffer for the next snapshot: a retired one the main thread has let
    /// go of, or a new one. A retired snapshot can no longer be reached from
    /// the slot, so its count can only fall.
    fn take_buffer(&mut self) -> Arc<SimSnapshot> {
        match self.retired.iter().position(|a| Arc::strong_count(a) == 1) {
            Some(i) => self.retired.remove(i),
            None => Arc::new(SimSnapshot::blank()),
        }
    }
}

/// Appends the notes of a step to the queue of notes the main thread has not taken yet, keeping at
/// most [`NOTES_CAP`]: the oldest go first (WP10.3a).
fn push_notes(
    queue: &mut std::collections::VecDeque<sf_sim::triggers::TriggerNote>,
    notes: &[sf_sim::triggers::TriggerNote],
) {
    queue.extend(notes.iter().copied());
    let excess = queue.len().saturating_sub(NOTES_CAP);
    queue.drain(..excess);
}

#[cfg(test)]
mod tests {
    /// The note queue holds at most 256 notes and drops the oldest (WP10.3a): the cap is a literal
    /// here, so changing it fails this test.
    #[test]
    fn the_note_queue_keeps_the_newest_256() {
        use sf_sim::ids::Tick;
        use sf_sim::triggers::TriggerNote;
        assert_eq!(super::NOTES_CAP, 256);
        let mut q = std::collections::VecDeque::new();
        let notes: Vec<TriggerNote> = (0..300u16)
            .map(|text| TriggerNote::Message {
                tick: Tick(u64::from(text)),
                text,
            })
            .collect();
        super::push_notes(&mut q, &notes[..200]);
        assert_eq!(q.len(), 200);
        super::push_notes(&mut q, &notes[200..]);
        assert_eq!(q.len(), 256);
        assert_eq!(q.front(), Some(&notes[44]));
        assert_eq!(q.back(), Some(&notes[299]));
    }

    use super::*;

    fn pace(due: Instant) -> Pace {
        Pace::at(due, TICK_PERIOD)
    }

    #[test]
    fn the_picture_waits_out_the_delay_then_runs_a_tick_and_holds() {
        let due = Instant::now();
        let at = |after: Duration| interpolation_alpha(due + after, &pace(due));
        assert_eq!(at(Duration::ZERO), 0.0);
        assert_eq!(at(INTERP_DELAY), 0.0);
        assert!((at(INTERP_DELAY + TICK_PERIOD / 2) - 0.5).abs() < 1e-6);
        assert_eq!(at(INTERP_DELAY + TICK_PERIOD), 1.0);
        // The sim is behind: the picture stays on the last state, it does not
        // run on past it.
        assert_eq!(at(Duration::from_secs(5)), 1.0);
        // A due time in the future (clock skew in a test) is the start.
        assert_eq!(interpolation_alpha(due, &pace(due + TICK_PERIOD)), 0.0);
    }

    /// The old snapshot ends where the new one starts, so a tick that is
    /// published in time cannot be seen as a jump.
    #[test]
    fn consecutive_snapshots_join_up() {
        let due = Instant::now();
        let next_due = due + TICK_PERIOD;
        let when = due + INTERP_DELAY + TICK_PERIOD;
        assert_eq!(interpolation_alpha(when, &pace(due)), 1.0);
        assert_eq!(interpolation_alpha(when, &pace(next_due)), 0.0);
    }

    /// The length of a tick at each speed (WP13.2b), from the 50 ms of 1x: 100, 50, 25, 12.5 and 6.25 ms; Max has no
    /// clock and is the time of a pass.
    #[test]
    fn the_period_of_each_speed() {
        let base = Duration::from_millis(50);
        assert_eq!(Speed::Half.period(base), Duration::from_micros(100_000));
        assert_eq!(Speed::One.period(base), Duration::from_micros(50_000));
        assert_eq!(Speed::Two.period(base), Duration::from_micros(25_000));
        assert_eq!(Speed::Four.period(base), Duration::from_micros(12_500));
        assert_eq!(Speed::Eight.period(base), Duration::from_micros(6_250));
        assert_eq!(Speed::Max.period(base), Duration::from_millis(12));
        // The order is the order of the keys and of the labels.
        assert_eq!(
            Speed::ALL,
            [
                Speed::Half,
                Speed::One,
                Speed::Two,
                Speed::Four,
                Speed::Eight,
                Speed::Max
            ]
        );
        assert!(Speed::Two < Speed::Four);
        let indices: Vec<usize> = Speed::ALL.iter().map(|s| s.index()).collect();
        assert_eq!(indices, [0, 1, 2, 3, 4, 5]);
        // Slower and faster step through the list and stop at its ends.
        assert_eq!(Speed::One.faster(), Speed::Two);
        assert_eq!(Speed::Eight.faster(), Speed::Max);
        assert_eq!(Speed::Max.faster(), Speed::Max);
        assert_eq!(Speed::One.slower(), Speed::Half);
        assert_eq!(Speed::Half.slower(), Speed::Half);
    }

    /// At every speed the picture starts a tick at 0, shows it for one period beginning after the delay, and the
    /// delay is never more than 3/5 of the period: with the fixed 30 ms a 25 ms tick (2x) would be replaced by the
    /// next one before it started to show.
    #[test]
    fn the_picture_interpolates_at_every_speed() {
        let base = Duration::from_millis(50);
        let due = Instant::now();
        for speed in Speed::ALL {
            let period = speed.period(base);
            let delay = interp_delay(period);
            assert!(
                delay <= period * 3 / 5,
                "{speed:?}: {delay:?} of {period:?}"
            );
            assert!(delay <= INTERP_DELAY, "{speed:?}");
            let pace = Pace::at(due, period);
            let at = |after: Duration| interpolation_alpha(due + after, &pace);
            assert_eq!(at(Duration::ZERO), 0.0, "{speed:?}");
            assert_eq!(at(delay), 0.0, "{speed:?}");
            assert!((at(delay + period / 2) - 0.5).abs() < 1e-6, "{speed:?}");
            assert_eq!(at(delay + period), 1.0, "{speed:?}");
            // The sim is behind: it holds at 1, whatever the period.
            assert_eq!(at(Duration::from_secs(5)), 1.0, "{speed:?}");
        }
        // The delays themselves: 1x and slower keep the 30 ms, 2x and faster are 3/5 of their period.
        assert_eq!(interp_delay(Duration::from_millis(100)), INTERP_DELAY);
        assert_eq!(interp_delay(Duration::from_millis(50)), INTERP_DELAY);
        assert_eq!(
            interp_delay(Duration::from_millis(25)),
            Duration::from_millis(15)
        );
        assert_eq!(
            interp_delay(Duration::from_micros(12_500)),
            Duration::from_micros(7_500)
        );
    }

    /// WP11.2e: a production command the world refuses reaches the game through the thread.
    #[test]
    fn a_refused_queue_command_is_kept_for_the_game() {
        use sf_sim::{EntityId, ProductionError};
        let def = sf_data::mission::MissionDef::embedded();
        let defs = sf_data::units::UnitDefs::embedded();
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let map = sf_data::map::Map::load(&crate::matchplay::map_dir(&def, &assets)).unwrap();
        let cells = map.size_in_cells();
        let world = crate::playfield::make_world(
            sf_sim::WorldConfig::new(def.seed).with_map_size(cells.0, cells.1),
            &map,
        )
        .unwrap();
        let world = crate::matchplay::configure(world, &def, &defs).unwrap();
        let mut sim = SimHandle::spawn(world, SimConfig::manual()).unwrap();
        sim.send(
            PlayerId(0),
            Command::CancelUnit {
                factory: EntityId::new(900, 0),
                index: 0,
            },
        );
        sim.advance(3);
        sim.wait_for_tick(Tick(3), Duration::from_secs(10)).unwrap();
        let (total, last) = sim.rejected_production();
        assert_eq!(total, 1);
        assert_eq!(last.len(), 1);
        assert_eq!(last[0].player, PlayerId(0));
        assert_eq!(last[0].reason, ProductionError::NoSuchFactory);
        sim.stop();
    }

    #[test]
    fn a_command_is_stamped_one_tick_after_the_newest_snapshot() {
        let world = World::new(sf_sim::WorldConfig::new(1).with_map_size(8, 8)).unwrap();
        let mut sim = SimHandle::spawn(world, SimConfig::manual()).unwrap();
        assert_eq!(
            sim.send(PlayerId(0), Command::Stop { ids: Vec::new() }),
            Tick(1)
        );
        sim.advance(3);
        sim.wait_for_tick(Tick(3), Duration::from_secs(10)).unwrap();
        assert_eq!(
            sim.send(PlayerId(0), Command::Stop { ids: Vec::new() }),
            Tick(3 + INPUT_DELAY_TICKS)
        );
        sim.stop();
    }

    /// WP10.2c: the thread saves a world with trigger rules (the gate of WP10.2a is gone), and a thread
    /// spawned from the restored world goes on with the checksum of the one that was not saved. A world
    /// with triggers is built here by hand; the game builds one from a mission file since WP10.1c, and
    /// `tests/trigger_match.rs` saves and loads that one.
    #[test]
    fn a_world_with_triggers_saves_and_plays_on_in_the_thread() {
        use sf_sim::triggers::{Action, Event, Lifetime, Trigger, TriggerRules};
        let fresh = || {
            let rules = TriggerRules::new(
                vec![],
                vec![],
                vec![0],
                vec![Trigger {
                    lifetime: Lifetime::Persistent,
                    events: vec![Event::Time(3)],
                    conditions: vec![],
                    actions: vec![Action::AddVariable {
                        variable: 0,
                        amount: 1,
                    }],
                }],
            )
            .unwrap();
            World::new(sf_sim::WorldConfig::new(1).with_map_size(8, 8))
                .unwrap()
                .with_triggers(rules)
                .unwrap()
        };
        let timeout = Duration::from_secs(10);
        let config = || SimConfig {
            saves: true,
            ..SimConfig::manual()
        };
        let mut sim = SimHandle::spawn(fresh(), config()).unwrap();
        sim.advance(10);
        sim.wait_for_tick(Tick(10), timeout).unwrap();
        let parts = sim.save(timeout).expect("a world with triggers saves");
        assert_eq!(parts.tick, Tick(10));
        let restored = World::restore(fresh(), &parts.world).unwrap();
        assert_eq!(restored.trigger_variables(), &[3]);
        assert_eq!(restored.checksum(), parts.checksum);
        assert_eq!(restored.rules_digest(), parts.rules_digest);
        let mut back =
            SimHandle::spawn_restored(restored, config(), Vec::new(), parts.log).unwrap();
        sim.advance(20);
        back.advance(20);
        sim.wait_for_tick(Tick(30), timeout).unwrap();
        back.wait_for_tick(Tick(30), timeout).unwrap();
        let (a, b) = (sim.stop().clone(), back.stop().clone());
        for t in 10..30 {
            assert_eq!(
                b.checksum_after(Tick(t)),
                a.checksum_after(Tick(t)),
                "tick {t}"
            );
            assert!(a.checksum_after(Tick(t)).is_some(), "tick {t}");
        }
    }
}
