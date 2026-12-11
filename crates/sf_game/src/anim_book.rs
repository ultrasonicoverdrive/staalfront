//! The animation state of the drawn units (WP11.7e-2): which clip a skinned unit plays, from what
//! the picture already reads of the simulation. The rules are in `docs/conventions.md` section 12
//! ("Unit animation"); the numbers in `assets/config/anim_look.ron`.
//!
//! Nothing here writes to the simulation or depends on it for anything but reading: a unit's
//! [`Motion`] (the previous and current tick, as the instancer gets it), the deaths of the snapshot
//! and the shots of the effects queue. No checksum depends on any of it.
//!
//! # The rules
//!
//! * **walk**: the unit moved in this tick or in one of the last `walk_hold_ticks` before it (so a
//!   unit that stops for a tick behind a neighbour does not flicker to idle). The clip plays at
//!   `ground speed / stride speed of the model` (`stride_speeds` of `anim_look.ron`, else `stride_speed`), clamped to `walk_rate_min..=walk_rate_max`. Otherwise **idle**.
//! * **fire**: for the length of the model's `fire` clip after a shot (the effects queue's `Fire`
//!   event of the unit, shown with its muzzle flash). A shot **wins over walking**: a unit that fires
//!   on the move shows the shot, because the shot is what the player reads at a distance; legs and
//!   arms are one clip, there are no layers yet.
//! * **die**: a unit destroyed without leaving a wreck (the sim's `Death` with `wreck: None` and
//!   not a structure: today the infantry) stays in the picture, plays its `die` clip once and holds
//!   the last frame for `die_hold_seconds`, then goes. A unit that leaves a wreck (vehicles) is
//!   replaced by its wreck at once, as before, and a unit whose model has no `die` clip goes at once
//!   (what every unit did before this WP).
//! * A missing clip falls back to `idle`, a model without `idle` to its bind pose (the engine's
//!   [`sf_render::ClipTable`]). A rigid model is never touched.
//! * **Phase**: a fixed integer hash of the entity id gives every unit its own start phase in the
//!   looping clips, so a squad does not step in lockstep.
//! * **Time**: the animation clock is `(tick - 1 + alpha) * tick period`, the interpolation clock of
//!   the picture, wall time while the sim keeps up: a paused game (no new tick, alpha capped at 1)
//!   holds every clip, there is no game-speed setting, and a test sets the clock itself.

use sf_data::anim_look::AnimLook;
use sf_data::units::{Model, UnitDefs};
use sf_render::{AnimPose, AnimSource, AnimState, Instancer, Motion, UnitId};

use crate::fx_events::{FxEvent, FxKind, NO_SHOOTER};

/// The generation the picture gives the id of a unit that lies dying (see `looks::WRECK_GENERATION`,
/// `fog_view::GHOST_GENERATION`).
const DYING_GENERATION: u32 = u32::MAX - 2;

/// A shot is matched to the unit in its slot only when that unit is of the shooter's player and
/// within this many metres of where the shot left (the event carries the slot but not the
/// generation, so this is what tells a unit from a newer one that took the slot). Engine constant:
/// a unit moves about 0.1 m a tick and an event is at most a few ticks old.
const FIRE_MATCH_METRES: f32 = 4.0;

/// `defs` with the role of the dev look entry (`trial` of `anim_look.ron`) drawn with the trial model.
/// A role the file names that does not exist leaves the definitions as they are.
pub fn with_trial(defs: &UnitDefs) -> UnitDefs {
    let look = AnimLook::embedded();
    let mut out = defs.clone();
    if !out.replace_model(&look.trial.role, Model::Glb(look.trial.model.clone())) {
        eprintln!(
            "sf_game: --anim-trial: no role {}; nothing changes",
            look.trial.role
        );
    }
    out
}

/// The stride speed of every shape the trial look draws with its model: the entry of `stride_speeds` of
/// `anim_look.ron` for `trial.model`, for the shape of the trial role of every faction (and the generic one).
/// Empty for a roster that has no such role.
pub fn trial_strides(roster: &crate::roster::Roster, look: &AnimLook) -> Vec<(u8, f32)> {
    let stride = look.stride_speed_of(&look.trial.model);
    let mut out: Vec<(u8, f32)> = roster
        .looks()
        .filter(|(_, l)| l.id == look.trial.role)
        .map(|(_, l)| (l.shape, stride))
        .collect();
    out.extend(
        roster
            .faction_looks()
            .filter(|(_, _, l)| l.id == look.trial.role)
            .map(|(_, _, l)| (l.shape, stride)),
    );
    out
}

/// The book of a run: the shipped look, and with `--anim-trial` (`anim_trial`) the stride speed of the
/// trial model for the shapes of the trial role ([`trial_strides`]). The runner builds its book here.
pub fn new_book(
    anim_trial: bool,
    roster: Option<&crate::roster::Roster>,
    tick_seconds: f64,
) -> AnimBook {
    let look = AnimLook::embedded();
    let mut book = AnimBook::new(look.clone(), tick_seconds);
    if anim_trial && let Some(roster) = roster {
        book.set_strides(trial_strides(roster, &look));
    }
    book
}

/// A unit's start phase, `0.0..1.0`, a fixed integer hash of its id (no random state, no clock).
pub fn phase_fraction(id: UnitId) -> f32 {
    let mut h = id.index().wrapping_mul(0x9E37_79B1) ^ id.generation().rotate_left(16);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    (h >> 8) as f32 / 16_777_216.0
}

/// What the book needs of a destroyed unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeathNote {
    pub index: u32,
    pub generation: u32,
    /// Left a wreck or rubble.
    pub wreck: bool,
    pub structure: bool,
}

/// The notes of a snapshot's deaths (`SimSnapshot::deaths`, lossy when the sim thread published
/// several steps at once: a death missed here is a unit that vanishes as before).
pub fn death_notes(deaths: &[sf_sim::Death]) -> Vec<DeathNote> {
    deaths
        .iter()
        .map(|d| DeathNote {
            index: d.victim.index(),
            generation: d.victim.generation(),
            wreck: d.wreck.is_some(),
            structure: d.class == sf_sim::UnitClass::Structure,
        })
        .collect()
}

/// What a shape's model can play: the lengths of its clips (zero = no such clip).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Caps {
    seconds: [f32; 4],
}

impl Caps {
    fn has(&self, s: AnimState) -> bool {
        self.seconds[s.index()] > 0.0
    }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    id: UnitId,
    motion: Motion,
    pose: AnimPose,
    /// Ticks since the unit last moved (large for a unit that never did).
    idle_ticks: u32,
    seen: bool,
}

#[derive(Clone, Copy, Debug)]
struct Dying {
    motion: Motion,
    pose: AnimPose,
    until: f64,
}

/// The animation state of every drawn unit with a skinned model. See the module documentation.
#[derive(Debug)]
pub struct AnimBook {
    look: AnimLook,
    /// Seconds of one tick.
    tick_seconds: f64,
    /// By shape (`u8`): the clips of its model, `None` for a rigid one. Set by `sync_models`.
    caps: Vec<Option<Caps>>,
    models_revision: Option<u64>,
    active: bool,
    /// By entity slot.
    slots: Vec<Option<Entry>>,
    dying: Vec<Dying>,
    /// The first slot of the dying units' ids: one past the highest slot of the motions of the tick,
    /// so the instancer's slots still rise from first to last and its per-slot tables do not grow.
    dying_base: u32,
    /// The motions of the last tick, with the dying units after them (reused).
    scratch: Vec<Motion>,
    /// The death notes of the last snapshot (reused).
    notes: Vec<DeathNote>,
    /// Ticks the book has read (zero for a game without skinned models).
    ticks_read: u64,
    /// Stride speed by shape for the models that have their own (`anim_look.ron` `stride_speeds`); a shape
    /// not here walks at `look.stride_speed`.
    strides: std::collections::BTreeMap<u8, f32>,
    /// How many deaths [`AnimBook::feed_deaths`] has been given, in any game: a death must be fed once (WP13.2b).
    deaths_fed: u64,
}

impl AnimBook {
    /// A book for a sim whose tick lasts `tick_seconds`.
    pub fn new(look: AnimLook, tick_seconds: f64) -> AnimBook {
        AnimBook {
            look,
            tick_seconds: tick_seconds.max(1e-6),
            caps: Vec::new(),
            models_revision: None,
            active: false,
            slots: Vec::new(),
            dying: Vec::new(),
            dying_base: 0,
            scratch: Vec::new(),
            notes: Vec::new(),
            ticks_read: 0,
            strides: std::collections::BTreeMap::new(),
            deaths_fed: 0,
        }
    }

    /// Gives shapes the stride speed of their own model (replaces what was set before).
    pub fn set_strides(&mut self, strides: impl IntoIterator<Item = (u8, f32)>) {
        self.strides = strides.into_iter().collect();
    }

    /// The speed the `walk` clip of `shape` is planted at, metres per second.
    pub fn stride_of(&self, shape: u8) -> f32 {
        self.strides
            .get(&shape)
            .copied()
            .unwrap_or(self.look.stride_speed)
    }

    /// Whether any shape of the instancer's model set is skinned: with none the book does nothing
    /// and the game feeds the instancer as it always did.
    pub fn active(&self) -> bool {
        self.active
    }

    /// The animation clock at tick `tick` (ticks run) and interpolation factor `alpha`: the
    /// picture's own clock, `(tick - 1 + alpha) * period`. It steps back by one period when the first
    /// tick arrives after `start_paused` (tick 0 at alpha 1 is one period, tick 1 at alpha 0 is
    /// zero); [`AnimPose::resolve`] holds a base clip at its start while the clock is before it, so
    /// nothing runs backwards.
    pub fn clock_at(&self, tick: u64, alpha: f32) -> f64 {
        (tick.saturating_sub(1) as f64 + f64::from(alpha.clamp(0.0, 1.0))) * self.tick_seconds
    }

    /// Reads which shapes of the instancer are skinned and what clips they have. Cheap when the
    /// model set has not changed.
    pub fn sync_models(&mut self, instancer: &Instancer) {
        let revision = instancer.models().revision();
        if self.models_revision == Some(revision) {
            return;
        }
        self.models_revision = Some(revision);
        self.caps = (0..=u8::MAX)
            .map(|shape| {
                instancer.skin_clips_of_shape(shape).map(|c| Caps {
                    seconds: AnimState::ALL.map(|s| c.table.seconds(s)),
                })
            })
            .collect();
        self.active = self.caps.iter().any(Option::is_some);
        self.slots.clear();
        self.dying.clear();
    }

    fn caps_of(&self, shape: u8) -> Option<&Caps> {
        self.caps.get(usize::from(shape)).and_then(Option::as_ref)
    }

    /// Reads one unit's motion over the last tick (the walk rule).
    fn observe(&mut self, m: Motion, clock: f64) {
        if m.is_structure() || m.id == UnitId::NONE {
            return;
        }
        let Some(caps) = self.caps_of(m.shape).copied() else {
            return;
        };
        let slot = m.id.index() as usize;
        if slot >= self.slots.len() {
            self.slots.resize(slot + 1, None);
        }
        let moved = m.moved_metres();
        let speed = f64::from(moved) / self.tick_seconds;
        let walk_seconds = caps.seconds[AnimState::Walk.index()];
        let idle_seconds = caps.seconds[AnimState::Idle.index()];
        let stride = self.stride_of(m.shape);
        let look = &self.look;
        let entry = match &mut self.slots[slot] {
            Some(e) if e.id == m.id => e,
            other => other.insert(Entry {
                id: m.id,
                motion: m,
                pose: AnimPose::idle(clock, phase_fraction(m.id) * idle_seconds),
                idle_ticks: u32::MAX,
                seen: false,
            }),
        };
        entry.motion = m;
        entry.seen = true;
        entry.idle_ticks = if moved > 0.0 {
            0
        } else {
            entry.idle_ticks.saturating_add(1)
        };
        // A model without a `walk` clip never changes its base (it idles, as the fallback says).
        let walking = caps.has(AnimState::Walk) && entry.idle_ticks <= look.walk_hold_ticks;
        let p = &mut entry.pose;
        if walking {
            // The rate follows the speed while it moves; a held pause keeps the last rate.
            let rate = if moved > 0.0 {
                look.walk_rate_at(stride, speed as f32)
            } else {
                p.rate
            };
            if p.base == AnimState::Walk {
                // Rebase so the clip does not jump when the rate changes.
                p.base_offset += ((clock - p.base_since).max(0.0) * f64::from(p.rate)) as f32;
                p.base_since = clock;
                p.rate = rate;
            } else {
                *p = AnimPose {
                    base: AnimState::Walk,
                    base_since: clock,
                    base_offset: phase_fraction(m.id) * walk_seconds,
                    rate,
                    ..*p
                };
            }
        } else if p.base != AnimState::Idle {
            *p = AnimPose {
                base: AnimState::Idle,
                base_since: clock,
                base_offset: phase_fraction(m.id) * idle_seconds,
                rate: 1.0,
                ..*p
            };
        }
    }

    /// One new snapshot. `motions` is what the instancer would get (units, wrecks, ghosts); the book
    /// reads the skinned units out of it and returns the list to give the instancer: the same
    /// motions and then the units that are dying. `clock` is the animation clock at the start of
    /// the snapshot's tick (`clock_at(tick, 0.0)`), `deaths` its destroyed units.
    pub fn tick(
        &mut self,
        motions: impl IntoIterator<Item = Motion>,
        deaths: &[DeathNote],
        clock: f64,
    ) -> &[Motion] {
        for e in self.slots.iter_mut().flatten() {
            e.seen = false;
        }
        self.ticks_read += 1;
        let mut list = std::mem::take(&mut self.scratch);
        list.clear();
        let mut highest = 0;
        for m in motions {
            self.observe(m, clock);
            highest = highest.max(m.id.index());
            list.push(m);
        }
        self.dying_base = if list.is_empty() { 0 } else { highest + 1 };
        // The dead: a unit seen last tick and gone now, named by a death that left no wreck.
        for d in deaths {
            if d.wreck || d.structure {
                continue;
            }
            let id = UnitId::from_parts(d.index, d.generation);
            let Some(Some(e)) = self.slots.get(d.index as usize) else {
                continue;
            };
            if e.id != id || e.seen {
                continue;
            }
            let Some(caps) = self.caps_of(e.motion.shape) else {
                continue;
            };
            if !caps.has(AnimState::Die) {
                continue;
            }
            let hold = f64::from(self.look.die_hold_seconds);
            let until = clock + f64::from(caps.seconds[AnimState::Die.index()]) + hold;
            self.dying.push(Dying {
                motion: e.motion.standing(),
                pose: AnimPose {
                    die_since: Some(clock),
                    ..e.pose
                },
                until,
            });
        }
        for s in &mut self.slots {
            if s.as_ref().is_some_and(|e| !e.seen) {
                *s = None;
            }
        }
        self.dying.retain(|d| d.until > clock);
        for (n, d) in self.dying.iter().enumerate() {
            list.push(
                d.motion
                    .with_id(UnitId::from_parts(
                        self.dying_base + n as u32,
                        DYING_GENERATION,
                    ))
                    .with_inert(true),
            );
        }
        self.scratch = list;
        &self.scratch
    }

    /// The whole step of a new snapshot: reads the model set, and with skinned models in it hands
    /// the instancer the motions plus the dying units, otherwise just the motions. What the game and
    /// the tests call.
    pub fn feed(
        &mut self,
        instancer: &mut Instancer,
        motions: impl IntoIterator<Item = Motion>,
        deaths: &[DeathNote],
        clock: f64,
    ) {
        self.sync_models(instancer);
        if self.active {
            let list = self.tick(motions, deaths, clock);
            instancer.update_tick(list.iter().copied());
        } else {
            instancer.update_tick(motions);
        }
    }

    /// [`AnimBook::feed`] for a snapshot's deaths: with no skinned model in the game it only hands
    /// the instancer the motions (no allocation, no death read); with one it converts the deaths
    /// into notes in a buffer it keeps.
    pub fn feed_deaths(
        &mut self,
        instancer: &mut Instancer,
        motions: impl IntoIterator<Item = Motion>,
        deaths: &[sf_sim::Death],
        clock: f64,
    ) {
        self.deaths_fed += deaths.len() as u64;
        self.sync_models(instancer);
        if !self.active {
            instancer.update_tick(motions);
            return;
        }
        let mut notes = std::mem::take(&mut self.notes);
        notes.clear();
        notes.extend(death_notes(deaths));
        self.feed(instancer, motions, &notes, clock);
        self.notes = notes;
    }

    /// The shots of a frame (`FxPlayer::shown`): a shooter with a `fire` clip starts it at `clock`.
    /// A shot of a unit that is not in the book (hidden by fog, or of a rigid model) starts nothing,
    /// and a shot is matched to the unit in its slot only if that unit is of the shooter's player
    /// and stands where the shot left ([`FIRE_MATCH_METRES`]).
    pub fn on_fire(&mut self, shown: &[FxEvent], clock: f64) {
        if !self.active {
            return;
        }
        for ev in shown {
            if !matches!(ev.kind, FxKind::Fire { .. }) || ev.shooter == NO_SHOOTER {
                continue;
            }
            let Some(Some(e)) = self.slots.get_mut(ev.shooter as usize) else {
                continue;
            };
            let ([x, z], _) = e.motion.at(1.0);
            if e.motion.player != ev.player
                || (x - ev.pos[0]).hypot(z - ev.pos[1]) > FIRE_MATCH_METRES
            {
                continue;
            }
            if self
                .caps
                .get(usize::from(e.motion.shape))
                .and_then(Option::as_ref)
                .is_some_and(|c| c.has(AnimState::Fire))
            {
                e.pose.fire_since = Some(clock);
            }
        }
    }

    /// Units lying dying now (the tests read it).
    pub fn dying_count(&self) -> usize {
        self.dying.len()
    }

    /// Units with a skinned model the book holds a pose for (the tests read it).
    pub fn tracked_count(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    /// Ticks the book has read: zero while no skinned model is loaded (the tests read it).
    pub fn deaths_fed(&self) -> u64 {
        self.deaths_fed
    }

    pub fn ticks_read(&self) -> u64 {
        self.ticks_read
    }
}

impl AnimSource for AnimBook {
    fn pose(&self, id: UnitId) -> Option<AnimPose> {
        if id.generation() == DYING_GENERATION {
            let n = id.index().checked_sub(self.dying_base)? as usize;
            return self.dying.get(n).map(|d| d.pose);
        }
        match self.slots.get(id.index() as usize) {
            Some(Some(e)) if e.id == id => Some(e.pose),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
