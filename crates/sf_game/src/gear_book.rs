//! The running-gear phases of the vehicles (WP11.11o): how many metres each side of every unit has
//! driven, and its aux channel (the scoop roller of a harvester) has run. Presentation state like the
//! recoil list: the simulation never sees it and no checksum depends on it. The renderer turns the
//! wheels, runs the track shoes and scrolls the band by these numbers (`sf_render::gear`,
//! `Instancer::set_gear_phases`); the rules are in `docs/rules/vehicle_look.md`.
//!
//! The book advances once per sim tick, from what the snapshot already says: the unit's step over the tick
//! (the distance along its facing, signed, and the turn) and, for the aux channel, whether the unit is a
//! harvester that is mining. Each unit keeps its phases at the end of the previous and of the current tick;
//! the instancer interpolates them with the frame's `alpha`, so a paused game (no new tick) holds them.

use sf_data::vehicle_look::GearLook;
use sf_render::gear::{side_phases, wrap_phase};
use sf_render::{GearPhase, Motion};

/// What the book needs to know of one unit for one tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GearStep {
    /// The unit's slot and generation: a slot taken by another unit starts at phase 0.
    pub slot: u32,
    pub generation: u32,
    /// The unit's step over the tick ([`Motion::gear_step`]): metres along its facing, radians turned.
    pub moved: f32,
    pub turn: f32,
    /// The distance between its tracks, metres.
    pub gauge: f32,
    /// Whether it is a harvester taking ore.
    pub mining: bool,
}

impl GearStep {
    /// The step of `motion` (the unit `slot`, `generation`) on tracks `gauge` metres apart.
    pub fn of(motion: &Motion, slot: u32, generation: u32, gauge: f32, mining: bool) -> GearStep {
        let (moved, turn) = motion.gear_step();
        GearStep {
            slot,
            generation,
            moved,
            turn,
            gauge,
            mining,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Unit {
    generation: u32,
    prev: [f32; 3],
    cur: [f32; 3],
}

/// The phases of every unit, by slot.
pub struct GearBook {
    look: GearLook,
    /// By slot; `None` = no unit known there.
    units: Vec<Option<Unit>>,
    /// The tick the book last advanced to; `None` before the first and after a [`GearBook::reset`].
    tick: Option<u64>,
    /// What the instancer is given, ascending by slot; rebuilt on every advance.
    out: Vec<GearPhase>,
}

impl GearBook {
    /// A book that runs the gear by `look`.
    pub fn new(look: GearLook) -> GearBook {
        GearBook {
            look,
            units: Vec::new(),
            tick: None,
            out: Vec::new(),
        }
    }

    /// The shipped look.
    pub fn embedded() -> GearBook {
        GearBook::new(sf_data::vehicle_look::VehicleLook::embedded().gear)
    }

    /// The shipped look, with the gear off when `on` is false (`--gear off`).
    pub fn with_switch(on: bool) -> GearBook {
        let mut look = sf_data::vehicle_look::VehicleLook::embedded().gear;
        look.enabled &= on;
        GearBook::new(look)
    }

    /// The look in force.
    pub fn look(&self) -> &GearLook {
        &self.look
    }

    /// Whether the gear runs at all.
    pub fn enabled(&self) -> bool {
        self.look.enabled
    }

    /// Forget every unit (a new game, a loaded save).
    pub fn reset(&mut self) {
        self.units.clear();
        self.out.clear();
        self.tick = None;
    }

    /// Whether the book must advance for `tick`: it is not the tick it last advanced to. A tick that
    /// goes backwards (a loaded save or a replay restarting) resets the book first.
    pub fn is_due(&self, tick: u64) -> bool {
        self.tick != Some(tick)
    }

    /// The phases of the units, ascending by slot, as of the last advance.
    pub fn phases(&self) -> &[GearPhase] {
        &self.out
    }

    /// Advance to `tick` with the steps of every unit that exists in it (any order). A unit not given is
    /// gone. With the gear off ([`GearLook::enabled`]) nothing is kept and the list stays empty: every
    /// phase is 0, the picture of the model as authored.
    pub fn advance(&mut self, tick: u64, steps: impl IntoIterator<Item = GearStep>) {
        if self.tick.is_some_and(|t| tick < t) {
            self.units.clear();
        }
        self.tick = Some(tick);
        self.out.clear();
        if !self.look.enabled {
            self.units.clear();
            return;
        }
        // Units that exist now are marked by a new list; the rest are dropped.
        let mut alive = vec![false; self.units.len()];
        let seconds = 1.0 / sf_math::TICKS_PER_SECOND as f32;
        for step in steps {
            let at = step.slot as usize;
            if at >= self.units.len() {
                // A guard against a huge slot allocating gigabytes (as the instancer's LOD state does).
                if at >= (1 << 22) {
                    continue;
                }
                self.units.resize(at + 1, None);
                alive.resize(at + 1, false);
            }
            // A slot another unit took starts over at phase 0.
            let before = match self.units[at] {
                Some(u) if u.generation == step.generation => u.cur,
                _ => [0.0; 3],
            };
            let [left, right] = side_phases(step.moved, step.turn, step.gauge, self.look.slip);
            let aux = if step.mining {
                self.look.scoop_m_s * seconds
            } else {
                0.0
            };
            let mut prev = before;
            let mut cur = [before[0] + left, before[1] + right, before[2] + aux];
            // Wrap the pair together so that the interpolation between them stays smooth.
            for i in 0..3 {
                let wrapped = wrap_phase(cur[i]);
                let shift = cur[i] - wrapped;
                cur[i] = wrapped;
                prev[i] -= shift;
            }
            self.units[at] = Some(Unit {
                generation: step.generation,
                prev,
                cur,
            });
            alive[at] = true;
        }
        for (at, unit) in self.units.iter_mut().enumerate() {
            if !alive[at] {
                *unit = None;
            } else if let Some(u) = unit {
                self.out.push(GearPhase {
                    slot: at as u32,
                    generation: u.generation,
                    prev: u.prev,
                    cur: u.cur,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> GearBook {
        GearBook::embedded()
    }

    fn drive(slot: u32, moved: f32, turn: f32) -> GearStep {
        GearStep {
            slot,
            generation: 0,
            moved,
            turn,
            gauge: 2.0,
            mining: false,
        }
    }

    fn of(book: &GearBook, slot: u32) -> GearPhase {
        *book
            .phases()
            .iter()
            .find(|p| p.slot == slot)
            .expect("the unit has phases")
    }

    #[test]
    fn driving_forward_runs_both_sides_alike_and_reverse_runs_them_back() {
        let mut b = book();
        b.advance(1, [drive(3, 0.5, 0.0)]);
        assert_eq!(of(&b, 3).cur, [0.5, 0.5, 0.0]);
        assert_eq!(of(&b, 3).prev, [0.0, 0.0, 0.0]);
        b.advance(2, [drive(3, -0.25, 0.0)]);
        assert_eq!(of(&b, 3).prev, [0.5, 0.5, 0.0]);
        assert_eq!(of(&b, 3).cur, [0.25, 0.25, 0.0]);
    }

    #[test]
    fn a_pivot_turn_runs_the_sides_against_each_other() {
        let mut b = book();
        // 0.5 rad to the right on the spot, 2 m between the tracks: the left side runs 0.5 m forward, the
        // right one 0.5 m back.
        b.advance(1, [drive(1, 0.0, 0.5)]);
        assert_eq!(of(&b, 1).cur, [0.5, -0.5, 0.0]);
        // The other way round.
        b.advance(2, [drive(1, 0.0, -0.5)]);
        assert_eq!(of(&b, 1).cur, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_unit_that_stands_keeps_its_phases() {
        let mut b = book();
        b.advance(1, [drive(1, 1.0, 0.0)]);
        b.advance(2, [drive(1, 0.0, 0.0)]);
        assert_eq!(of(&b, 1).prev, of(&b, 1).cur);
        assert_eq!(of(&b, 1).cur, [1.0, 1.0, 0.0]);
    }

    /// A paused game shows the same tick again: the book is not due and nothing moves.
    #[test]
    fn the_same_tick_is_not_due_again() {
        let mut b = book();
        assert!(b.is_due(5));
        b.advance(5, [drive(1, 1.0, 0.0)]);
        assert!(!b.is_due(5));
        assert!(b.is_due(6));
    }

    #[test]
    fn a_reused_slot_starts_at_phase_0() {
        let mut b = book();
        b.advance(1, [drive(4, 2.0, 0.0)]);
        b.advance(2, [drive(4, 2.0, 0.0)]);
        assert_eq!(of(&b, 4).cur[0], 4.0);
        // The slot is taken by another unit (generation 1) that stands.
        let mut other = drive(4, 0.0, 0.0);
        other.generation = 1;
        b.advance(3, [other]);
        assert_eq!(of(&b, 4).cur, [0.0; 3]);
        assert_eq!(of(&b, 4).prev, [0.0; 3]);
    }

    /// Join J3c: the phase the book publishes carries the generation of the unit that holds the slot now, not 0
    /// and not the dead unit's (the instancer drops a phase whose generation is not the instance's).
    #[test]
    fn a_reused_slot_publishes_the_new_units_generation() {
        let mut b = book();
        let mut first = drive(4, 2.0, 0.0);
        first.generation = 3;
        b.advance(1, [first]);
        assert_eq!(of(&b, 4).generation, 3);
        let mut other = drive(4, 1.0, 0.0);
        other.generation = 7;
        b.advance(2, [other]);
        assert_eq!(of(&b, 4).generation, 7);
        assert_eq!(of(&b, 4).cur[0], 1.0);
    }

    #[test]
    fn a_unit_that_is_gone_has_no_phases_and_the_list_is_by_slot() {
        let mut b = book();
        b.advance(
            1,
            [drive(9, 1.0, 0.0), drive(2, 1.0, 0.0), drive(5, 1.0, 0.0)],
        );
        let slots: Vec<u32> = b.phases().iter().map(|p| p.slot).collect();
        assert_eq!(slots, [2, 5, 9]);
        b.advance(2, [drive(2, 1.0, 0.0), drive(9, 1.0, 0.0)]);
        let slots: Vec<u32> = b.phases().iter().map(|p| p.slot).collect();
        assert_eq!(slots, [2, 9]);
        // A slot that comes back under the same generation starts over: it was gone for a tick.
        b.advance(3, [drive(5, 1.0, 0.0)]);
        assert_eq!(of(&b, 5).cur[0], 1.0);
    }

    /// The aux channel runs at `scoop_m_s` while the unit mines, one tick's share a tick.
    #[test]
    fn the_scoop_runs_while_mining_and_stops_after() {
        let mut b = book();
        let per_tick = b.look().scoop_m_s / sf_math::TICKS_PER_SECOND as f32;
        let mut s = drive(7, 0.0, 0.0);
        s.mining = true;
        b.advance(1, [s]);
        b.advance(2, [s]);
        assert!((of(&b, 7).cur[2] - 2.0 * per_tick).abs() < 1e-6);
        assert_eq!(
            of(&b, 7).cur[0],
            0.0,
            "the sides stand: mining happens standing"
        );
        s.mining = false;
        b.advance(3, [s]);
        assert!((of(&b, 7).cur[2] - 2.0 * per_tick).abs() < 1e-6, "no more");
    }

    #[test]
    fn the_phase_wraps_at_4096_metres_without_a_jump_between_prev_and_cur() {
        let mut b = book();
        b.advance(1, [drive(1, 4095.5, 0.0)]);
        b.advance(2, [drive(1, 1.0, 0.0)]);
        let p = of(&b, 1);
        assert!(p.cur[0].abs() < 1.0, "wrapped: {}", p.cur[0]);
        assert!((p.cur[0] - p.prev[0] - 1.0).abs() < 1e-3, "{p:?}");
    }

    #[test]
    fn the_slip_scales_the_gear() {
        let mut look = sf_data::vehicle_look::VehicleLook::embedded().gear;
        look.slip = 2.0;
        let mut b = GearBook::new(look);
        b.advance(1, [drive(1, 1.0, 0.0)]);
        assert_eq!(of(&b, 1).cur, [2.0, 2.0, 0.0]);
    }

    /// With the gear off the list stays empty, whatever the units do: the old picture.
    #[test]
    fn with_the_gear_off_nothing_is_kept() {
        let mut look = sf_data::vehicle_look::VehicleLook::embedded().gear;
        look.enabled = false;
        let mut b = GearBook::new(look);
        let mut s = drive(1, 1.0, 0.3);
        s.mining = true;
        b.advance(1, [s]);
        assert!(b.phases().is_empty());
        assert!(!b.enabled());
    }

    #[test]
    fn a_tick_that_goes_back_starts_the_book_over() {
        let mut b = book();
        b.advance(10, [drive(1, 3.0, 0.0)]);
        b.advance(2, [drive(1, 1.0, 0.0)]);
        assert_eq!(of(&b, 1).cur[0], 1.0);
        b.reset();
        assert!(b.phases().is_empty());
        assert!(b.is_due(2));
    }
}
