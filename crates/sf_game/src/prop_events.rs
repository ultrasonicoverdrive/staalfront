//! What the picture needs to know about map props (WP11.14i, `docs/rules/props_view.md`): the whole table of
//! props once, then the props that changed, with none of the changes lost.
//!
//! The snapshot does **not** carry the props. A snapshot is rebuilt up to every tick and thousands of props that
//! almost never change would be copied every time. Instead:
//!
//! * [`table_of`] reads the whole table (kind, place, hit points, how it fell) once, when the sim thread is made
//!   (a new game or a loaded one) and again after a jump of a replay (the thread skipped the steps in between).
//!   The main thread takes it with the first [`PropQueue::drain`] after it was put in.
//! * [`record`] runs after **every** `World::step`, like the effects of `fx_events`, reads the tick's
//!   [`sf_sim::props::PropReport`] (the props hurt and the props that fell) and files one [`PropEvent`] per prop
//!   with what it is now. A second event for the same prop replaces the first: only the newest state of a prop
//!   matters to the picture, so the queue holds at most one entry per prop (at most
//!   [`sf_sim::props::MAX_PROPS`]) and never drops one. That is the difference from the `FxQueue`, whose cap
//!   drops the oldest event when a fight outruns the frames.
//!
//! `sf_sim` is untouched: this only reads the world.

use std::collections::BTreeMap;

use sf_sim::World;
use sf_sim::props::PropView;

/// The `fell` of an event for a prop that still stands.
pub const STANDING: u8 = u8::MAX;

/// What one prop is now, after a tick that changed it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PropEvent {
    /// The tick that changed it.
    pub tick: u64,
    /// Its index in the props file.
    pub index: u32,
    /// Hit points left.
    pub hp: u32,
    /// The direction it fell in (`0..16`), or [`STANDING`].
    pub fell: u8,
}

/// What the main thread takes: a whole table when there is a new one (first, replacing everything it knows),
/// then the events since, ascending by prop index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PropUpdate {
    /// The table of every prop, if one was put in since the last drain.
    pub table: Option<Vec<PropView>>,
    /// The props that changed since the table (or the last drain).
    pub events: Vec<PropEvent>,
}

/// The queue the sim thread fills and the main thread empties.
#[derive(Debug, Default)]
pub struct PropQueue {
    table: Option<Vec<PropView>>,
    pending: BTreeMap<u32, PropEvent>,
    recorded: u64,
}

impl PropQueue {
    /// A queue that hands out `table` first. An empty table (a world without props) is none.
    pub fn with_table(table: Vec<PropView>) -> PropQueue {
        PropQueue {
            table: (!table.is_empty()).then_some(table),
            ..PropQueue::default()
        }
    }

    /// Files the state of one prop; an older event of the same prop goes.
    pub fn push(&mut self, event: PropEvent) {
        self.pending.insert(event.index, event);
        self.recorded += 1;
    }

    /// Puts a whole new table in: what was filed before is as stale as the steps the table skips over.
    pub fn resync(&mut self, table: Vec<PropView>) {
        self.pending.clear();
        self.table = (!table.is_empty()).then_some(table);
    }

    /// Takes everything that waits.
    pub fn drain(&mut self) -> PropUpdate {
        PropUpdate {
            table: self.table.take(),
            events: std::mem::take(&mut self.pending).into_values().collect(),
        }
    }

    /// Events waiting now (one per prop at most).
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    /// Whether nothing waits.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.table.is_none()
    }

    /// Events filed since the queue was made, replaced ones included.
    pub fn recorded(&self) -> u64 {
        self.recorded
    }
}

/// Every prop of `world` as it is now, in index order; empty for a world without props.
pub fn table_of(world: &World) -> Vec<PropView> {
    (0..world.prop_count() as u32)
        .filter_map(|i| world.prop(i))
        .collect()
}

/// Files the props the tick that `world` has just run changed: every prop of its report, with its state now.
/// Returns how many events it filed. Nothing for a world without props.
pub fn record(world: &World, queue: &mut PropQueue) -> usize {
    let Some(report) = world.prop_report() else {
        return 0;
    };
    let mut filed = 0;
    let indices = report
        .hurt
        .iter()
        .map(|&(i, _)| i)
        .chain(report.fell.iter().map(|f| f.index));
    for index in indices {
        let Some(view) = world.prop(index) else {
            continue;
        };
        queue.push(PropEvent {
            tick: report.tick.0,
            index,
            hp: view.hp,
            fell: view.fell.unwrap_or(STANDING),
        });
        filed += 1;
    }
    filed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(tick: u64, index: u32, hp: u32, fell: u8) -> PropEvent {
        PropEvent {
            tick,
            index,
            hp,
            fell,
        }
    }

    /// The newest event of a prop is the one that stays; none is dropped however many arrive.
    #[test]
    fn a_prop_keeps_its_newest_event_and_nothing_is_dropped() {
        let mut q = PropQueue::default();
        for tick in 0..10_000u64 {
            // 20,000 props (the most a world has), each hurt in every pass.
            for index in 0..20_000u32 {
                if tick == 0 || index % 997 == 0 {
                    q.push(event(tick, index, 100 - (tick % 100) as u32, STANDING));
                }
            }
            if tick == 3 {
                break;
            }
        }
        assert_eq!(q.len(), 20_000, "one entry per prop, none dropped");
        let update = q.drain();
        assert_eq!(update.events.len(), 20_000);
        assert!(update.events.windows(2).all(|w| w[0].index < w[1].index));
        assert_eq!(update.events[0].tick, 3, "prop 0 was hurt last in tick 3");
        assert_eq!(update.events[1].tick, 0, "prop 1 only in tick 0");
        assert!(q.is_empty());
        assert!(q.drain().events.is_empty(), "each event is given once");
    }

    #[test]
    fn a_table_is_given_once_and_a_resync_drops_what_was_filed() {
        let mut q = PropQueue::with_table(Vec::new());
        assert!(q.is_empty(), "a world without props has nothing to give");
        q.push(event(1, 0, 5, STANDING));
        q.resync(Vec::new());
        assert!(q.drain().events.is_empty(), "stale events go with a resync");
    }
}
