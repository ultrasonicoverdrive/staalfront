//! The event `Detected` (WP12.9-3, `docs/rules/triggers.md`): a watcher notices an intruder, by a
//! sighting that lasts or by a hit on one of its units, then nothing counts for a pause.
//!
//! The pause sits inside the event: what comes in it is dropped, where a condition of the trigger would
//! only latch it.

use sf_math::hash::Fnv1a64;

use crate::ids::{PlayerId, Tick};
use crate::orders::radius_of;
use crate::terrain::NO_CELL;
use crate::world::World;

use super::{Event, Trigger};

/// Written before the state in section `t`, only when the rules have a `Detected` event.
const STATE_TAG: &[u8] = b"detect-state/v1";

/// The state of one `Detected` event between steps, in file order over all triggers.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct DetectState {
    /// The ticks of the sighting that goes on, stopped one past `seen_for`: that value is an
    /// episode already used up.
    pub(crate) seen: u32,
    /// The tick the event last happened.
    pub(crate) last: Option<Tick>,
}

impl DetectState {
    /// One evaluation: whether the event happens in `tick`. `sighted` says that the watcher has a
    /// unit of the intruder in sight, `hit` that the intruder hit a unit of the watcher in this tick.
    pub(crate) fn step(
        &mut self,
        tick: Tick,
        sighted: bool,
        hit: bool,
        seen_for: u32,
        pause: u32,
    ) -> bool {
        self.seen = if sighted {
            (self.seen + 1).min(seen_for + 1)
        } else {
            0
        };
        let paused = self
            .last
            .is_some_and(|last| tick.0.saturating_sub(last.0) < u64::from(pause));
        let happens = !paused && (hit || self.seen == seen_for);
        if happens {
            self.last = Some(tick);
        }
        happens
    }
}

/// How many `Detected` events the trigger has.
pub(crate) fn events_in(trigger: &Trigger) -> usize {
    trigger
        .events
        .iter()
        .filter(|e| matches!(e, Event::Detected { .. }))
        .count()
}

/// Nothing at all without the event, so no hash of a world without it moves.
pub(crate) fn write_state_hash(states: &[DetectState], h: &mut Fnv1a64) {
    if states.is_empty() {
        return;
    }
    h.write_bytes(STATE_TAG);
    for s in states {
        let DetectState { seen, last } = *s;
        h.write_u32(seen);
        h.write_u8(u8::from(last.is_some()));
        h.write_u64(last.map_or(0, |t| t.0));
    }
}

impl World {
    /// Whether `watcher` has a live unit of `intruder` in sight: the measure of the targeting gate
    /// (`Vision::sees_body`), so a unit the watcher may open fire on is seen. Structures of the
    /// intruder do not count.
    pub(crate) fn sights_unit(&self, watcher: PlayerId, intruder: PlayerId) -> bool {
        let Some(vision) = self.vision.as_deref() else {
            return false;
        };
        let e = &self.entities;
        (0..e.len()).any(|i| {
            e.alive[i]
                && e.owner[i] == intruder
                && e.cell[i] == NO_CELL
                && !self.unseen(i)
                && vision.sees_body(watcher, e.pos[i], radius_of(e, i, &self.units))
        })
    }
}
