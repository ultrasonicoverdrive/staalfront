//! The barrel recoil of the units that fired (WP11.8b): when the picture shows a `Fire` event of a weapon
//! that recoils (`assets/config/vehicle_look.ron`), the shooter's barrel slides back and returns. This holds
//! which units are recoiling and how far back each barrel is at a time; the instancer draws it
//! (`Instancer::set_recoils`) and a muzzle anchor follows it. Presentation only: the simulation never sees
//! it. The rules are in `docs/rules/vehicle_look.md`.

use crate::fx_events::{FxEvent, FxKind, NO_SHOOTER};
use sf_data::units::UnitDefs;
use sf_data::vehicle_look::{Recoil, VehicleLook};
use std::collections::BTreeMap;

/// The units whose barrels are sliding, and how.
pub struct Recoils {
    look: VehicleLook,
    /// The recoil of each weapon kind that has one.
    by_weapon: BTreeMap<u16, Recoil>,
    /// By shooter slot: the recoil it is in and the clock (seconds) of the shot.
    ///
    /// Keyed by slot only: a shot event carries the shooter's slot and not its generation, so a unit
    /// that dies and whose slot a new unit takes within the recoil's second inherits the tail of it.
    live: BTreeMap<u32, (Recoil, f64)>,
    /// The list `Recoils::offsets` hands out, kept to be reused every frame.
    out: Vec<(u32, f32)>,
}

impl Recoils {
    /// The recoil table of `look` against the weapons of `defs`; an error if it names a weapon `defs` lacks.
    pub fn new(look: VehicleLook, defs: &UnitDefs) -> Result<Recoils, String> {
        look.check_against(defs)?;
        let by_weapon = defs
            .weapons()
            .iter()
            .filter_map(|w| Some((w.kind, look.recoil(&w.id)?)))
            .collect();
        Ok(Recoils {
            look,
            by_weapon,
            live: BTreeMap::new(),
            out: Vec::new(),
        })
    }

    /// The shipped look against the shipped definitions.
    pub fn embedded() -> Recoils {
        Recoils::new(VehicleLook::embedded(), &UnitDefs::embedded())
            .unwrap_or_else(|e| panic!("the shipped vehicle look matches the shipped weapons: {e}"))
    }

    /// The shots the picture showed this frame, at `clock` (the animation clock, seconds): a shooter of a
    /// weapon that recoils starts its recoil over from the shot. A shooter in a slot from
    /// `first_wreck_slot` on is a wreck's (the shooter died since it fired) and starts nothing.
    pub fn on_fire(&mut self, shown: &[FxEvent], first_wreck_slot: u32, clock: f64) {
        for ev in shown {
            if !matches!(ev.kind, FxKind::Fire { .. })
                || ev.shooter == NO_SHOOTER
                || ev.shooter >= first_wreck_slot
            {
                continue;
            }
            if let Some(r) = self.by_weapon.get(&ev.weapon) {
                self.live.insert(ev.shooter, (*r, clock));
            }
        }
    }

    /// How far back each recoiling barrel is at `clock`: `(slot, metres)`, in slot order. A recoil that
    /// has run its time is dropped here. The slice is ascending by slot (what
    /// `Instancer::set_recoils` wants) and lives in a buffer reused by the next call.
    pub fn offsets(&mut self, clock: f64) -> &[(u32, f32)] {
        let look = &self.look;
        self.live
            .retain(|_, (r, since)| (clock - *since) < f64::from(r.duration_s()));
        self.out.clear();
        self.out.extend(
            self.live
                .iter()
                .map(|(slot, (r, since))| (*slot, look.recoil_offset(*r, (clock - *since) as f32))),
        );
        &self.out
    }

    /// How many barrels are recoiling (the tests read it).
    pub fn active(&self) -> usize {
        self.live.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weapon(id: &str) -> u16 {
        UnitDefs::embedded()
            .weapon(id)
            .expect("a shipped weapon")
            .kind
    }

    fn fire(shooter: u32, weapon: u16) -> FxEvent {
        FxEvent {
            tick: 1,
            kind: FxKind::Fire { slot: 0 },
            weapon,
            player: 0,
            pos: [0.0, 0.0],
            facing: 0,
            size: 4.0,
            shooter,
        }
    }

    fn at(r: &mut Recoils, slot: u32, clock: f64) -> Option<f32> {
        r.offsets(clock)
            .iter()
            .find(|(s, _)| *s == slot)
            .map(|(_, m)| *m)
    }

    /// A cannon shot slides the shooter's barrel back and returns it, by the curve of the file; a rifle shot
    /// (no recoil in the file) and a shot of nobody start nothing.
    #[test]
    fn a_shot_of_a_recoiling_weapon_slides_the_shooters_barrel_back_and_returns_it() {
        let mut r = Recoils::embedded();
        let cannon = weapon("cannon");
        r.on_fire(
            &[
                fire(5, cannon),
                fire(6, weapon("rifle")),
                fire(NO_SHOOTER, cannon),
            ],
            100,
            10.0,
        );
        assert_eq!(r.active(), 1);
        let look = VehicleLook::embedded();
        let c = look.recoil("cannon").unwrap();
        assert_eq!(at(&mut r, 5, 10.0), Some(0.0));
        let peak = at(&mut r, 5, 10.0 + f64::from(c.back_s)).unwrap();
        assert!((peak - c.distance_m).abs() < 1e-5, "peak {peak}");
        let half = at(&mut r, 5, 10.0 + f64::from(c.back_s + 0.5 * c.return_s)).unwrap();
        assert!(
            (half - 0.5 * c.distance_m).abs() < 1e-4,
            "half way back {half}"
        );
        // Over: the barrel is dropped, so the instancer's list is empty again.
        assert_eq!(at(&mut r, 5, 10.0 + f64::from(c.duration_s()) + 0.01), None);
        assert_eq!(r.active(), 0);
    }

    /// A second shot while the barrel is out starts the movement over (the shooter fires every reload);
    /// two shooters recoil independently, and a wreck's slot is not a shooter.
    #[test]
    fn a_second_shot_restarts_it_and_shooters_are_independent() {
        let mut r = Recoils::embedded();
        let howitzer = weapon("howitzer");
        r.on_fire(&[fire(1, howitzer)], 100, 0.0);
        r.on_fire(&[fire(2, howitzer)], 100, 0.07);
        let (a, b) = (at(&mut r, 1, 0.07).unwrap(), at(&mut r, 2, 0.07).unwrap());
        assert!((a - 0.5).abs() < 1e-5, "shooter 1 is at its peak: {a}");
        assert_eq!(b, 0.0, "shooter 2 has just fired");
        r.on_fire(&[fire(1, howitzer)], 100, 0.5);
        assert_eq!(at(&mut r, 1, 0.5), Some(0.0), "restarted");
        r.on_fire(&[fire(100, howitzer), fire(101, howitzer)], 100, 0.5);
        assert_eq!(
            r.active(),
            2,
            "slots from the first wreck slot on start nothing"
        );
    }

    /// A look that names a weapon the definitions lack is refused.
    #[test]
    fn a_look_with_an_unknown_weapon_is_refused() {
        let mut look = VehicleLook::embedded();
        let rec = look.recoil("cannon").unwrap();
        look.recoil.weapons.insert("slingshot".to_owned(), rec);
        assert!(
            Recoils::new(look, &UnitDefs::embedded())
                .err()
                .is_some_and(|e| e.contains("slingshot"))
        );
    }
}
