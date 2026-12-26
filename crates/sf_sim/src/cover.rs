//! Cover that hides (WP12.9-7, `docs/rules/targeting.md`): a unit of a stealth kind that stands still with no
//! order to move or fire, in one of the cover zones the mission names, is **unseen** by other players.
//!
//! Nothing of it is state: it is read from the entity as it is now (kind, order, position and the position one
//! tick earlier), so a save carries it without a field of its own. A world without cover rules hides nobody,
//! hashes and saves as before.

use sf_math::hash::Fnv1a64;

use crate::entities::Entities;
use crate::ids::{EntityId, Kind};
use crate::orders::Order;
use crate::terrain::NO_CELL;
use crate::triggers::Zone;
use crate::world::{ConfigError, World};

/// Where a unit can hide and which kinds can.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverRules {
    /// The cover zones, both corners included.
    pub zones: Vec<Zone>,
    /// The kinds with the flag `stealth_in_cover`.
    pub kinds: Vec<Kind>,
}

impl CoverRules {
    /// In the rules digest of a save, only for a world that has cover.
    pub(crate) fn write_rules(&self, h: &mut Fnv1a64) {
        h.write_bytes(b"cover");
        h.write_u64(self.zones.len() as u64);
        for z in &self.zones {
            for v in [z.min.x, z.min.y, z.max.x, z.max.y] {
                h.write_u32(v);
            }
        }
        h.write_u64(self.kinds.len() as u64);
        for k in &self.kinds {
            h.write_bytes(&k.0.to_le_bytes());
        }
    }

    /// Whether the unit in slot `i` is unseen by other players now.
    pub(crate) fn unseen(&self, e: &Entities, i: usize) -> bool {
        // A unit that moves, fires or may walk after something has another order than these three: an
        // order to move shows it in the tick it is given, before its first step.
        e.alive[i]
            && e.cell[i] == NO_CELL
            && matches!(e.order[i], Order::Idle | Order::HoldPosition | Order::Guard(_))
            // It did not move in the last step, walked or pushed.
            && e.pos[i] == e.prev_pos[i]
            && self.kinds.contains(&e.kind[i])
            && {
                let (x, y) = e.pos[i].cell();
                let within = |v: i32, min: u32, max: u32| {
                    u32::try_from(v).is_ok_and(|v| (min..=max).contains(&v))
                };
                self.zones
                    .iter()
                    .any(|z| within(x, z.min.x, z.max.x) && within(y, z.min.y, z.max.y))
            }
    }
}

impl World {
    /// The same world with cover that hides (WP12.9-7). Give it before the world starts, once.
    pub fn with_cover(mut self, rules: CoverRules) -> Result<World, ConfigError> {
        if self.tick != crate::ids::Tick::ZERO
            || self.entities.len() != 0
            || !self.queue.is_empty()
            || self.cover.is_some()
        {
            return Err(ConfigError::Cover);
        }
        self.cover = Some(Box::new(rules));
        Ok(self)
    }

    /// Whether the world was given cover rules.
    pub fn has_cover(&self) -> bool {
        self.cover.is_some()
    }

    /// Whether the unit `id` is hidden from other players now; false for a stale id and without cover rules.
    pub fn is_hidden(&self, id: EntityId) -> bool {
        self.live_index(id).is_some_and(|i| self.unseen(i))
    }

    /// Whether the entity in slot `i` is hidden from other players now.
    pub(crate) fn unseen(&self, i: usize) -> bool {
        self.cover
            .as_deref()
            .is_some_and(|c| c.unseen(&self.entities, i))
    }

    /// The slots of the hidden units, ascending; empty (no allocation) without cover rules.
    pub(crate) fn unseen_slots(&self) -> Vec<u32> {
        if self.cover.is_none() {
            return Vec::new();
        }
        (0..self.entities.len())
            .filter(|&i| self.unseen(i))
            .map(|i| i as u32)
            .collect()
    }

    /// An explicit order on a hidden unit of another player ends, like one on a target that is gone, before
    /// anybody walks to it or fires at it. A world without cover rules pays one test of an `Option`.
    pub(crate) fn end_orders_on_hidden(&mut self, tick: crate::ids::Tick) {
        if self.cover.is_none() {
            return;
        }
        let bounds = self.pos_range();
        for i in 0..self.entities.len() {
            let (Order::Attack(victim) | Order::Guard(crate::orders::GuardTarget::Entity(victim))) =
                self.entities.order[i]
            else {
                continue;
            };
            if self.entities.alive[i] && self.hidden_from(i, victim) {
                crate::orders::finish(&mut self.entities, i, tick, bounds);
            }
        }
    }

    /// Whether `victim` is a hidden unit of another player than that of the unit in slot `i`.
    pub(crate) fn hidden_from(&self, i: usize, victim: EntityId) -> bool {
        self.live_index(victim)
            .is_some_and(|j| self.entities.owner[j] != self.entities.owner[i] && self.unseen(j))
    }
}

#[cfg(test)]
mod tests;
