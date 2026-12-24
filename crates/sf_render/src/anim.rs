//! Which clip a skinned unit plays (WP11.7e-2): the four animation states, the clip names they map
//! to, and what the picture needs to know about one unit to choose its pose each frame.
//!
//! Everything here is render side. The simulation is only read (by `sf_game`, which fills an
//! [`AnimPose`] per unit from what it already reads of the world); nothing here is part of a
//! checksum. The rules are in `docs/conventions.md` section 12 ("Unit animation").
//!
//! # Clock
//!
//! Times are seconds on one clock, the **animation clock** the caller passes in the frame
//! ([`crate::FrameView::with_anim_clock`]): the game derives it from the sim's own interpolation
//! clock (tick plus alpha times the tick period), so a paused game, a changed tick period and a
//! test with a fixed clock all behave the way movement does.

use std::sync::Arc;

use crate::pick::UnitId;
use crate::skin::{Animator, BakedAnimation};

/// The four states of a skinned unit, in the order of [`AnimState::index`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnimState {
    Idle,
    Walk,
    Fire,
    Die,
}

/// The clip names of the four states, in the order of [`AnimState::index`]. Exact, lower case; the
/// convention for a GLB (`docs/conventions.md` section 12).
pub const CLIP_NAMES: [&str; 4] = ["idle", "walk", "fire", "die"];

impl AnimState {
    pub const ALL: [AnimState; 4] = [
        AnimState::Idle,
        AnimState::Walk,
        AnimState::Fire,
        AnimState::Die,
    ];

    /// 0 to 3: the place of the state's clip in [`CLIP_NAMES`] and in a [`ClipTable`].
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The name of the clip the state plays.
    pub const fn clip_name(self) -> &'static str {
        CLIP_NAMES[self as usize]
    }

    /// `idle` and `walk` loop; `fire` and `die` play once and hold their last key.
    pub const fn looping(self) -> bool {
        matches!(self, AnimState::Idle | AnimState::Walk)
    }
}

/// Where the four clips of one skinned model are in its baked animation, and how long each is.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipTable {
    clip: [Option<u16>; 4],
    seconds: [f32; 4],
}

impl ClipTable {
    /// The clips of `baked` named by [`CLIP_NAMES`] (exact match; a clip with another name is not
    /// used).
    pub fn of(baked: &BakedAnimation) -> ClipTable {
        let mut t = ClipTable {
            clip: [None; 4],
            seconds: [0.0; 4],
        };
        for s in AnimState::ALL {
            if let Some(i) = baked.clip(s.clip_name()) {
                t.clip[s.index()] = u16::try_from(i).ok();
                t.seconds[s.index()] = baked.clips[i].duration;
            }
        }
        t
    }

    /// Whether the model has a clip of this state's own name.
    pub fn has(&self, state: AnimState) -> bool {
        self.clip[state.index()].is_some()
    }

    /// The length in seconds of the state's clip; zero for a missing clip.
    pub fn seconds(&self, state: AnimState) -> f32 {
        self.seconds[state.index()]
    }

    /// The clip a state plays and whether it loops: the state's own clip, else `idle` (looping), else
    /// none (the bind pose).
    pub fn clip_for(&self, state: AnimState) -> Option<(usize, bool)> {
        match self.clip[state.index()] {
            Some(c) => Some((usize::from(c), state.looping())),
            None => self.clip[AnimState::Idle.index()].map(|c| (usize::from(c), true)),
        }
    }

    /// The instance data of `state` at `seconds` into it (see [`ClipTable::clip_for`] for a missing
    /// clip).
    pub fn pose(
        &self,
        baked: &BakedAnimation,
        state: AnimState,
        seconds: f64,
    ) -> crate::skin::AnimInstance {
        match self.clip_for(state) {
            Some((clip, looping)) => Animator::pose(baked, clip, seconds, looping),
            None => crate::skin::AnimInstance::REST,
        }
    }
}

/// A skinned model's baked clips with their table.
#[derive(Clone, Debug)]
pub struct SkinClips {
    pub baked: Arc<BakedAnimation>,
    pub table: ClipTable,
}

impl SkinClips {
    pub fn new(baked: Arc<BakedAnimation>) -> SkinClips {
        let table = ClipTable::of(&baked);
        SkinClips { baked, table }
    }
}

/// What the picture knows of one unit's animation. The base state (`idle` or `walk`) loops; a shot
/// and a death are one-shots on top of it. [`AnimPose::resolve`] picks what plays at a clock time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimPose {
    /// `Idle` or `Walk`: what the unit does when nothing else plays.
    pub base: AnimState,
    /// The clock time the base clip's time `base_offset` was taken at.
    pub base_since: f64,
    /// Seconds into the base clip at `base_since`: the unit's start phase when the base began.
    pub base_offset: f32,
    /// Clip seconds per clock second of the base clip (1 for `idle`, the walk rate for `walk`).
    pub rate: f32,
    /// The clock time of the last shot, while it still counts.
    pub fire_since: Option<f64>,
    /// Seconds after that shot in which a unit that stands still holds the last frame of its `fire` clip (its aim)
    /// before it goes back to `idle`; no more than the clip when it is shorter.
    pub fire_hold: f32,
    /// The clock time the unit was destroyed.
    pub die_since: Option<f64>,
    /// The tone of the man ([`crate::skin::AnimInstance::tone`]).
    pub tone: f32,
}

impl AnimPose {
    /// A unit standing still from `since`, with start phase `phase` seconds into the idle clip.
    pub fn idle(since: f64, phase: f32) -> AnimPose {
        AnimPose {
            base: AnimState::Idle,
            base_since: since,
            base_offset: phase,
            rate: 1.0,
            fire_since: None,
            fire_hold: 0.0,
            die_since: None,
            tone: 0.0,
        }
    }

    /// What plays at clock time `clock` and how many seconds into its clip. Priority: a death plays
    /// once and holds (nothing overrides it); a shot plays for the length of the model's `fire` clip
    /// (`fire_seconds`, zero when the model has none) and wins over walking, so a unit that fires
    /// on the move shows the shot; a unit that stands then keeps its aim until `fire_hold` seconds after the shot (the
    /// clip holds its last key), a unit that walks does not; then the base state.
    pub fn resolve(&self, clock: f64, fire_seconds: f32) -> (AnimState, f64) {
        if let Some(t) = self.die_since {
            return (AnimState::Die, (clock - t).max(0.0));
        }
        if let Some(t) = self.fire_since {
            let age = clock - t;
            let shows = if self.base == AnimState::Idle {
                fire_seconds.max(self.fire_hold)
            } else {
                fire_seconds
            };
            if fire_seconds > 0.0 && (0.0..f64::from(shows)).contains(&age) {
                return (AnimState::Fire, age);
            }
        }
        let t =
            f64::from(self.base_offset) + (clock - self.base_since).max(0.0) * f64::from(self.rate);
        (self.base, t)
    }
}

/// Gives the instancer the animation of the units it draws, by their [`UnitId`]. A unit it does not
/// know draws its `idle` clip from time zero (or the bind pose, for a model without one).
pub trait AnimSource: std::fmt::Debug {
    fn pose(&self, id: UnitId) -> Option<AnimPose>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(state: AnimState) -> AnimPose {
        AnimPose {
            base: state,
            base_since: 10.0,
            base_offset: 0.25,
            rate: 2.0,
            fire_since: None,
            fire_hold: 0.0,
            die_since: None,
            tone: 0.0,
        }
    }

    #[test]
    fn the_names_and_loops_are_pinned() {
        assert_eq!(CLIP_NAMES, ["idle", "walk", "fire", "die"]);
        let names: Vec<_> = AnimState::ALL.iter().map(|s| s.clip_name()).collect();
        assert_eq!(names, CLIP_NAMES);
        let idx: Vec<_> = AnimState::ALL.iter().map(|s| s.index()).collect();
        assert_eq!(idx, [0, 1, 2, 3]);
        let looping: Vec<_> = AnimState::ALL.iter().map(|s| s.looping()).collect();
        assert_eq!(looping, [true, true, false, false]);
    }

    #[test]
    fn the_base_clip_runs_at_its_rate_from_its_offset() {
        let p = base(AnimState::Walk);
        assert_eq!(p.resolve(10.0, 0.5), (AnimState::Walk, 0.25));
        assert_eq!(p.resolve(11.0, 0.5), (AnimState::Walk, 2.25));
        // Before the base began: held at its start, never negative.
        assert_eq!(p.resolve(9.0, 0.5), (AnimState::Walk, 0.25));
    }

    #[test]
    fn a_shot_wins_for_the_length_of_the_clip_then_the_base_returns() {
        let mut p = base(AnimState::Walk);
        p.fire_since = Some(20.0);
        assert_eq!(p.resolve(20.0, 0.5), (AnimState::Fire, 0.0));
        assert_eq!(p.resolve(20.25, 0.5).0, AnimState::Fire);
        assert_eq!(p.resolve(20.5, 0.5).0, AnimState::Walk);
        // A model without a fire clip never shows the state.
        assert_eq!(p.resolve(20.1, 0.0).0, AnimState::Walk);
        // A shot in the future (clock behind) is not shown.
        assert_eq!(p.resolve(19.9, 0.5).0, AnimState::Walk);
    }

    #[test]
    fn a_standing_unit_keeps_its_aim_for_the_hold_and_a_walking_one_does_not() {
        let mut p = base(AnimState::Idle);
        p.fire_since = Some(20.0);
        p.fire_hold = 1.25;
        assert_eq!(p.resolve(20.25, 0.5), (AnimState::Fire, 0.25));
        // Past the clip's end: the state holds its last key.
        assert!(!AnimState::Fire.looping());
        assert_eq!(p.resolve(21.0, 0.5), (AnimState::Fire, 1.0));
        assert_eq!(p.resolve(21.25, 0.5).0, AnimState::Idle);
        // A hold shorter than the clip does not cut it.
        p.fire_hold = 0.1;
        assert_eq!(p.resolve(20.4, 0.5).0, AnimState::Fire);
        // No fire clip, no hold.
        p.fire_hold = 1.25;
        assert_eq!(p.resolve(20.1, 0.0).0, AnimState::Idle);
        // It walks off: the legs go at once.
        p.base = AnimState::Walk;
        assert_eq!(p.resolve(20.4, 0.5).0, AnimState::Fire);
        assert_eq!(p.resolve(20.5, 0.5).0, AnimState::Walk);
    }

    #[test]
    fn a_death_beats_everything_and_keeps_counting() {
        let mut p = base(AnimState::Walk);
        p.fire_since = Some(20.0);
        p.die_since = Some(20.1);
        assert_eq!(p.resolve(20.2, 0.5), (AnimState::Die, 20.2 - 20.1));
        assert_eq!(p.resolve(500.0, 0.5).0, AnimState::Die);
    }
}
