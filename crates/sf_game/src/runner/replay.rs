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
//!
//! The viewer (WP13.2b): speeds, hold, step, jumps, restart and the choice of whose fog is shown are the keys
//! `Replay*` of `input.ron` ([`Runner::handle_replay_keys`]); the line in the notice strip and the verdict are
//! [`replay_hud`]; the sidebar is hidden and nothing is ordered, built or produced (`runner.rs`,
//! `handle_play_before_selection`). The state the viewer keeps is in [`Replay`]; the sim thread does the rest
//! (`sim_thread::Speed`, `SimHandle::set_viewer_hold`, `step_held`, `run_to`, `watch`).

use std::path::Path;

use sf_engine::Action;
use sf_headless::savefile::{self, Identity};
use sf_sim::{PlayerId, TICK_MILLIS, Tick};

use super::{Keys, Runner, save};
use crate::args::Options;
use crate::commands::LOCAL_PLAYER;
use crate::hud::{ReplayHud, VerdictHud};
use crate::menu_look::{MenuLook, ReplayLook, fill};
use crate::sim_thread::{Feed, ReplayVerdict, Speed};

/// Sim ticks in one second of game time (the 20 Hz of the clock).
const TICKS_PER_SECOND: u64 = 1000 / TICK_MILLIS as u64;

/// What a replay is made from.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Source {
    /// A save file: its log is exact and its end checksum proves the replay.
    Save,
    /// A `--record` file: exact in time, with nothing to prove it against.
    Record,
}

/// The replay the runner watches: the tick it holds at (the verdict itself is on the sim thread), and what the
/// viewer has chosen. The viewer starts at 1x, going on, with the fog of the local player.
#[derive(Clone, Debug)]
pub(super) struct Replay {
    /// The tick it holds at.
    pub(super) end: Tick,
    /// The verdict was said on the console.
    reported: bool,
    /// The verdict once the sim thread has one (the line on the screen keeps it).
    pub(super) verdict: Option<ReplayVerdict>,
    /// The players of the match, for the key that chooses whose fog is shown.
    pub(super) players: Vec<PlayerId>,
    /// The speed asked for.
    pub(super) speed: Speed,
    /// The viewer holds the replay (not the pause menu: that is the runner's own hold).
    pub(super) held: bool,
    /// Whose fog the viewer asked for; `None` is the whole map.
    pub(super) watching: Option<PlayerId>,
    /// Whose fog the picture shows now: that of the newest snapshot the runner took.
    pub(super) shown: Option<PlayerId>,
    /// While a jump runs: the number of jumps the sim thread had ended when it was asked for.
    pub(super) jumping: Option<u64>,
    /// The announcer was quiet in the last frame.
    pub(super) quiet: bool,
    /// The player started it from a menu (Watch last game, Watch from start), not the command line: a Load from the
    /// list then leaves it (WP13.2c); a command-line `--replay` still refuses a load.
    pub(super) from_menu: bool,
}

impl Replay {
    /// A replay that holds at `end`, shown from the start.
    pub(super) fn new(end: Tick) -> Replay {
        Replay {
            end,
            reported: false,
            verdict: None,
            players: Vec::new(),
            speed: Speed::One,
            held: false,
            watching: Some(LOCAL_PLAYER),
            shown: Some(LOCAL_PLAYER),
            jumping: None,
            quiet: false,
            from_menu: false,
        }
    }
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
/// record gives only its AI level (`--match` names its match; see `take_record_level`). Refuses a file that
/// cannot be read, is damaged, is of another format or is not of a match; nothing has run by then.
pub fn prepare_replay(options: &mut Options) -> Result<(), String> {
    let Some(path) = options.replay.clone() else {
        return Ok(());
    };
    let bytes = save::read_file(&path)?;
    if !is_save_file(&bytes) {
        return take_record_level(options, &path);
    }
    let header = savefile::read_header(&bytes)
        .map_err(|e| format!("cannot replay {}: {e}", path.display()))?;
    save::take_identity(options, &path, header, "replay")
}

/// A record made at an AI level (`game.ai_level`, WP9.4b-2) is replayed at that level, because the level can carry an
/// income bonus, which is part of the world: the record's level is taken when `--ai` was not given, and an explicit
/// `--ai` that names another level is refused. A record without a level, or one that cannot be read as a scenario
/// (the replay says why when it reads the file), gives nothing.
fn take_record_level(options: &mut Options, path: &Path) -> Result<(), String> {
    let Some(level) = sf_headless::scenario::Scenario::load(path)
        .ok()
        .and_then(|s| s.game.and_then(|g| g.ai_level))
    else {
        return Ok(());
    };
    match options.ai_level.as_deref() {
        None => options.ai_level = Some(level),
        Some(given) if given == level => {}
        Some(given) => {
            return Err(format!(
                "cannot replay {}: the record was played at the level {level}, not {given}; \
                 leave out --ai or give --ai {level}",
                path.display()
            ));
        }
    }
    Ok(())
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
        let feed = crate::record::feed(&scenario);
        (feed.log, feed.end, None, Source::Record)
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
    let replay = Replay::new(end);
    Ok(Loaded {
        feed: Feed { log, end, expect },
        replay,
    })
}

/// `--shots-tick N` (and `--menu`, which waits for it) past the end of the replay would wait for a tick that never
/// comes, because the replay holds at its end: refused at startup (WP13.2b, nit of the review of 13.2a).
pub(super) fn check_shots_tick(options: &Options, end: Tick) -> Result<(), String> {
    let waits = options.shots.is_some() || options.open_menu.is_some();
    if waits && options.shots_tick > end.0 {
        return Err(format!(
            "--shots-tick {} is past the end of the replay (tick {}): it holds there and would never reach it",
            options.shots_tick, end.0
        ));
    }
    Ok(())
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
        replay.verdict = Some(verdict);
        let line = verdict_line(verdict, replay.end);
        match verdict {
            ReplayVerdict::Diverged { .. } => eprintln!("sf_game: {line}"),
            _ => println!("{line}"),
        }
        self.hitch.note(|| line);
        Some(verdict)
    }
}

/// Above `limit` (`announcer_max_speed` of `menu_look.ron`, 2x as shipped) no announcer line is raised (WP13.2b): events
/// come eight times as dense and the lines would queue up or come late.
pub(super) fn announcer_allowed(speed: Speed, limit: Speed) -> bool {
    speed <= limit
}

/// The view after `current`: the local player, then each other player in turn, then the whole map (`None`), then the
/// local player again. A view that is not in the list (a player that is not in the match) goes to the local player.
pub(super) fn watch_after(
    current: Option<PlayerId>,
    players: &[PlayerId],
    local: PlayerId,
) -> Option<PlayerId> {
    let mut others: Vec<PlayerId> = players.iter().copied().filter(|p| *p != local).collect();
    others.sort_unstable();
    others.dedup();
    let mut order: Vec<Option<PlayerId>> = vec![Some(local)];
    order.extend(others.into_iter().map(Some));
    order.push(None);
    match order.iter().position(|w| *w == current) {
        Some(i) => order[(i + 1) % order.len()],
        None => Some(local),
    }
}

/// Game time as minutes and seconds, `12:40` for tick 15200.
pub(super) fn clock_text(tick: u64) -> String {
    let seconds = tick / TICKS_PER_SECOND;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The tick a jump of `minutes` minutes of game time from `now` goes to (the sim thread stops it at the end).
pub(super) fn jump_target(now: Tick, minutes: u32) -> Tick {
    Tick(
        now.0
            .saturating_add(u64::from(minutes) * 60 * TICKS_PER_SECOND),
    )
}

/// The speed a replay really runs at: ticks seen in a second over the ticks of 1x, as `3.6x`.
pub(super) fn measured_text(ticks_per_second: u32) -> String {
    format!(
        "{:.1}x",
        f64::from(ticks_per_second) / TICKS_PER_SECOND as f64
    )
}

/// The line and the verdict of a replay at `tick` (WP13.2b), from the words of `menu_look.ron`: asked speed and the
/// measured one (`ticks_shown` ticks seen in the last second), the time of the game and of the whole file, the tick
/// and whose view it is.
pub(super) fn replay_hud(
    look: &ReplayLook,
    replay: &Replay,
    tick: u64,
    ticks_shown: u32,
) -> ReplayHud {
    let view = match replay.watching {
        Some(p) => fill(&look.view_player, &[("n", &p.0.to_string())]),
        None => look.view_all.clone(),
    };
    let (at, total, tick_text) = (clock_text(tick), clock_text(replay.end.0), tick.to_string());
    let places = [
        ("at", at.as_str()),
        ("total", total.as_str()),
        ("tick", tick_text.as_str()),
        ("view", view.as_str()),
    ];
    let line = if replay.verdict.is_some() {
        fill(&look.line_ended, &places)
    } else if replay.jumping.is_some() {
        fill(&look.line_jumping, &places)
    } else if replay.held {
        fill(&look.line_held, &places)
    } else {
        let measured = measured_text(ticks_shown);
        let mut all = vec![
            ("speed", look.speed_labels[replay.speed.index()].as_str()),
            ("measured", measured.as_str()),
        ];
        all.extend_from_slice(&places);
        fill(&look.line, &all)
    };
    let verdict = replay.verdict.map(|v| {
        let (text, colour) = match v {
            ReplayVerdict::Proven => (&look.proven, look.verdict_proven),
            ReplayVerdict::Diverged { .. } => (&look.diverged, look.verdict_diverged),
            ReplayVerdict::Unverified => (&look.unverified, look.verdict_unverified),
        };
        VerdictHud {
            text: text.clone(),
            colour,
            px: look.verdict_px,
        }
    });
    ReplayHud { line, verdict }
}

impl Runner {
    /// The line and verdict of the replay on the screen; `None` in a game that is played.
    pub(super) fn replay_hud(&self) -> Option<ReplayHud> {
        let replay = self.replay.as_ref()?;
        Some(replay_hud(
            &MenuLook::embedded().replay,
            replay,
            self.snap.tick().0,
            self.ticks_shown,
        ))
    }

    /// The keys of the viewer (WP13.2b), read in a frame that no menu has: hold, slower, faster, step, the two jumps,
    /// play again and the choice of whose fog is shown. Nothing in a game that is played.
    pub(super) fn handle_replay_keys(&mut self, keys: &Keys) {
        let actions = keys.actions();
        let jump_minutes = MenuLook::embedded().replay.jump_minutes;
        let now = self.snap.tick();
        let Some(replay) = self.replay.as_mut() else {
            return;
        };
        if actions.pressed(Action::ReplayPause) {
            replay.held = !replay.held;
            self.sim.set_viewer_hold(replay.held);
        }
        if actions.pressed(Action::ReplaySlower) {
            replay.speed = replay.speed.slower();
            self.sim.set_speed(replay.speed);
        }
        if actions.pressed(Action::ReplayFaster) {
            replay.speed = replay.speed.faster();
            self.sim.set_speed(replay.speed);
        }
        if actions.pressed(Action::ReplayStep) {
            // A step holds the replay first, so one tick is one tick and the replay stays where it is.
            if !replay.held {
                replay.held = true;
                self.sim.set_viewer_hold(true);
            }
            self.sim.step_held(1);
        }
        for (action, minutes) in [
            (Action::ReplayJumpShort, jump_minutes.0),
            (Action::ReplayJumpLong, jump_minutes.1),
        ] {
            // One jump at a time: a key pressed while one runs does nothing.
            if actions.pressed(action) && replay.jumping.is_none() {
                replay.jumping = Some(self.sim.jumps_done());
                self.sim.run_to(jump_target(now, minutes));
            }
        }
        if actions.pressed(Action::ReplayWatch) {
            replay.watching = watch_after(replay.watching, &replay.players, LOCAL_PLAYER);
            self.sim.watch(replay.watching);
        }
        if actions.pressed(Action::ReplayRestart) {
            // The replay is built anew from the same file, through the path that built it the first time.
            self.begin(None, None);
        }
    }

    /// Whether the announcer is left alone (WP13.2b): above its speed limit, while a jump runs, and while the view is
    /// not the file's own player's. The announcer's lines and the credits it reads are those of the local player
    /// (`LOCAL_PLAYER`), so with another player's fog or the whole map on the screen it would speak for someone the
    /// picture does not show.
    pub(super) fn announcer_quiet(&self) -> bool {
        let limit = MenuLook::embedded().replay.announcer_max_speed;
        self.replay.as_ref().is_some_and(|r| {
            !announcer_allowed(r.speed, limit)
                || r.jumping.is_some()
                || r.watching != Some(LOCAL_PLAYER)
        })
    }

    /// Once per frame: the end of a jump and the announcer coming back (WP13.2b). After a jump the announcer and
    /// the fight sounds forget what was before it (the world is a minute on, or five, with no events between), and
    /// when the replay goes back to 2x or slower the announcer starts from the picture of that moment, so the minutes
    /// it was quiet do not come out as a burst of lines.
    pub(super) fn poll_jump(&mut self) {
        let done = self.sim.jumps_done();
        let quiet = self.announcer_quiet();
        let Some(replay) = self.replay.as_mut() else {
            return;
        };
        let mut reset = replay.quiet && !quiet;
        if replay.jumping.is_some_and(|before| done > before) {
            replay.jumping = None;
            reset = true;
            self.fx_sound.reset();
        }
        replay.quiet = quiet;
        if reset {
            self.reset_announcer();
        }
    }

    /// A snapshot of another player's fog (or none) than the picture shows: the terrain and the minimap take the new
    /// fog, and the structures remembered under the old one are forgotten (WP13.2b).
    pub(super) fn sync_watch(&mut self) {
        let watching = self.snap.watching();
        let Some(replay) = self.replay.as_mut() else {
            return;
        };
        if replay.shown != watching {
            replay.shown = watching;
            self.fog_applied.forget();
            self.ghosts.clear();
        }
    }
}
