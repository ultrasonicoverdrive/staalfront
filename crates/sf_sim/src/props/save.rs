//! Section `p` of a world save: the state of the props (WP11.14d, `docs/rules/save.md`, `docs/rules/props.md`).
//!
//! The rules and the placements are rules (their digest is in the rules digest of the header, only in a
//! world given props). What changes while the game runs is, per prop, its hit points, the direction it fell in
//! and the tick it fell. Everything else is rebuilt or derived: which props ever took damage (`touched`,
//! those whose hit points are not the kind's), the cell index (from the placements), the marks in the
//! occupancy grid (from the state, `Props::mark_occupancy`). Empty in a world without props.

use sf_math::bytes::{ByteReader, ByteWriter};

use super::{FALL_STEPS, Props, STANDING};
use crate::ids::Tick;
use crate::save::{SaveResult, ensure};

impl Props {
    /// Every saved field; destructured without `..`: a new field fails to compile until it is saved,
    /// derived or named as scratch here.
    pub(crate) fn save(&self, w: &mut ByteWriter) -> SaveResult<()> {
        let Props {
            // Rules: in the rules digest of the header.
            rules: _,
            digest: _,
            // Derived from the map size (rules).
            width: _,
            height: _,
            // Derived: the position of the kind of each placement (rules).
            def: _,
            hp,
            fell,
            fell_at,
            // Derived: the props whose hit points are not their kind's.
            cell_prop: _,
            touched: _,
            // Scratch of one tick: both are empty between ticks (`reap` takes them), and a save is
            // always written between ticks.
            hurt: _,
            crushed: _,
            // The report of the last tick: not hashed, and nothing reads it.
            report: _,
        } = self;
        w.usize(hp.len())?;
        for i in 0..hp.len() {
            w.u32(hp[i]);
            w.u8(fell[i]);
            w.u64(fell_at[i].0);
        }
        Ok(())
    }

    /// Reads the state back onto the props of the fresh world; `tick` is the tick of the save. Refused
    /// (`Corrupt`): another number of props, hit points above the kind's, a direction outside the
    /// sixteen, a fallen prop that is indestructible, has hit points left or fell at or after the save, a
    /// standing prop with a fall tick, with no hit points while its kind has some, or an indestructible one
    /// with hit points.
    pub(crate) fn restore(&mut self, r: &mut ByteReader<'_>, tick: Tick) -> SaveResult<()> {
        let n = r.count(1 + 4 + 8)?;
        ensure(n == self.def.len(), "the props of another map")?;
        let mut hp = Vec::with_capacity(n);
        let mut fell = Vec::with_capacity(n);
        let mut fell_at = Vec::with_capacity(n);
        let mut touched = Vec::new();
        for i in 0..n {
            let (h, f, at) = (r.u32()?, r.u8()?, Tick(r.u64()?));
            let kind_hp = self.kind_of(i).hp;
            ensure(h <= kind_hp, "a prop with more hit points than its kind")?;
            if f == STANDING {
                ensure(at == Tick::ZERO, "a standing prop with a fall tick")?;
                // A destructible prop stands with hit points left (it falls the tick they run out);
                // an indestructible one has none to lose.
                ensure(
                    (h == 0) == (kind_hp == 0),
                    "a standing prop with no hit points left",
                )?;
            } else {
                ensure(f < FALL_STEPS, "a prop fell in a direction it cannot")?;
                ensure(
                    kind_hp > 0 && h == 0,
                    "a fallen prop that is indestructible or has hit points left",
                )?;
                ensure(at.0 < tick.0, "a prop that fell at or after the save")?;
            }
            if h != kind_hp {
                touched.push(i as u32);
            }
            hp.push(h);
            fell.push(f);
            fell_at.push(at);
        }
        self.hp = hp;
        self.fell = fell;
        self.fell_at = fell_at;
        self.touched = touched;
        self.hurt.clear();
        self.crushed.clear();
        self.report = super::PropReport::default();
        Ok(())
    }

    /// `(props that ever took damage, props that fell)`, for `SaveContents`.
    pub(crate) fn counts(&self) -> (u32, u32) {
        let fell = self.fell.iter().filter(|&&f| f != STANDING).count();
        (self.touched.len() as u32, fell as u32)
    }

    /// How many props fell in tick `tick`. The route planner moved its epoch once for each of them in
    /// that tick's death stage, so a path job saved after it is this many epochs behind (`Pathing::restore`).
    pub(crate) fn fell_in(&self, tick: Tick) -> u32 {
        (0..self.fell.len())
            .filter(|&i| self.fell[i] != STANDING && self.fell_at[i] == tick)
            .count() as u32
    }
}
