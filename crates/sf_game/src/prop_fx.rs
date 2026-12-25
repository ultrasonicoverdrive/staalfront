//! How map props fall and burn (WP11.14j, `docs/rules/props_view.md`): the fall animation of a tree, a wall or a
//! house, the dust when it lands, and the smoke of a house that is damaged or lies in ruins. The numbers live in
//! `assets/config/prop_fx.ron`, compiled in like `prop_looks.ron` and checked when it is parsed, against
//! `prop_defs.ron` and against `effects.ron`. Presentation only: nothing here reaches the simulation.

use std::sync::OnceLock;

use serde::Deserialize;
use sf_data::effects::Effects;
use sf_data::props::PropDefs;
use sf_render::FallPose;

/// The text of `assets/config/prop_fx.ron`, compiled in.
pub const EMBEDDED_PROP_FX: &str = include_str!("../../../assets/config/prop_fx.ron");

/// The longest fall, in ticks.
pub const MAX_FALL_TICKS: u32 = 200;

/// How a prop goes down.
#[derive(Copy, Clone, Debug, Deserialize, PartialEq, Eq)]
pub enum FallStyle {
    /// It tips about its foot toward the direction it fell in.
    Tip,
    /// It sinks into the ground.
    Sink,
}

/// How one kind falls.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fall {
    /// The kind's id in `prop_defs.ron`.
    pub id: String,
    /// How it goes down.
    pub style: FallStyle,
    /// How many sim ticks it takes.
    pub ticks: u32,
    /// For `Tip`: the angle the top has tipped when it lands, degrees.
    pub tip_degrees: f32,
    /// For `Sink`: the depth it has sunk when it lands, metres.
    pub sink_m: f32,
    /// Dust puffs when it lands.
    pub dust_count: u32,
    /// The dust starts within this radius of the middle of the footprint, metres.
    pub dust_radius_m: f32,
}

impl Fall {
    /// The pose `elapsed` ticks after the fall began: accelerating like a fall (the share gone by, squared), at its
    /// end the whole tip or sink. A fall that is over (`elapsed >= ticks`) is the end pose.
    pub fn pose_at(&self, elapsed: u64) -> FallPose {
        let p = (elapsed as f32 / self.ticks as f32).min(1.0);
        let eased = p * p;
        match self.style {
            FallStyle::Tip => FallPose {
                tilt: self.tip_degrees.to_radians() * eased,
                roll: 0.0,
                sink: 0.0,
            },
            FallStyle::Sink => FallPose {
                tilt: 0.0,
                roll: 0.0,
                sink: self.sink_m * eased,
            },
        }
    }
}

/// What a kind that burns gives off.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Burning {
    /// The kind's id in `prop_defs.ron`.
    pub id: String,
    /// The rubble smokes this many ticks after the kind fell.
    pub rubble_smoke_ticks: u32,
    /// Puffs a second at the start.
    pub rubble_per_second: f32,
    /// The smoke fades out over this share of its time (the last part).
    pub rubble_fade_fraction: f32,
}

/// The whole of `prop_fx.ron`, checked.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PropFx {
    /// The effect of `effects.ron` a landing raises.
    pub dust_effect: String,
    /// One entry per kind that has a fall to watch.
    pub falls: Vec<Fall>,
    /// The kinds that smoke.
    pub burning: Vec<Burning>,
}

impl PropFx {
    /// Parses and checks `text` by itself. What needs the kinds is [`PropFx::check_against`].
    pub fn from_ron(text: &str) -> Result<PropFx, String> {
        let fx: PropFx = ron::from_str(text).map_err(|e| e.to_string())?;
        fx.check()?;
        Ok(fx)
    }

    /// The compiled-in file, checked against the shipped `prop_defs.ron` and `effects.ron`.
    pub fn shipped() -> &'static PropFx {
        static SHIPPED: OnceLock<PropFx> = OnceLock::new();
        SHIPPED.get_or_init(|| {
            let fx = PropFx::from_ron(EMBEDDED_PROP_FX)
                .unwrap_or_else(|e| panic!("assets/config/prop_fx.ron: {e}"));
            fx.check_against(&PropDefs::embedded(), &Effects::embedded())
                .unwrap_or_else(|e| panic!("assets/config/prop_fx.ron: {e}"));
            fx
        })
    }

    fn check(&self) -> Result<(), String> {
        for (i, f) in self.falls.iter().enumerate() {
            if self.falls[..i].iter().any(|o| o.id == f.id) {
                return Err(format!("falls: \"{}\" twice", f.id));
            }
            if !(1..=MAX_FALL_TICKS).contains(&f.ticks) {
                return Err(format!(
                    "{}: ticks {} must be 1 to {MAX_FALL_TICKS}",
                    f.id, f.ticks
                ));
            }
            if !(0.0..=90.0).contains(&f.tip_degrees) || !(0.0..=20.0).contains(&f.sink_m) {
                return Err(format!(
                    "{}: tip_degrees 0 to 90 and sink_m 0 to 20 metres",
                    f.id
                ));
            }
            let moves = match f.style {
                FallStyle::Tip => f.tip_degrees > 0.0,
                FallStyle::Sink => f.sink_m > 0.0,
            };
            if !moves {
                return Err(format!("{}: the fall does not move anything", f.id));
            }
            if f.dust_radius_m < 0.0 || f.dust_radius_m > 20.0 || f.dust_count > 64 {
                return Err(format!(
                    "{}: dust_radius_m 0 to 20 and dust_count at most 64",
                    f.id
                ));
            }
        }
        for (i, b) in self.burning.iter().enumerate() {
            if self.burning[..i].iter().any(|o| o.id == b.id) {
                return Err(format!("burning: \"{}\" twice", b.id));
            }
            if b.rubble_smoke_ticks == 0
                || b.rubble_per_second <= 0.0
                || !(0.0..=1.0).contains(&b.rubble_fade_fraction)
            {
                return Err(format!(
                    "{}: rubble_smoke_ticks above 0, rubble_per_second above 0, rubble_fade_fraction 0 to 1",
                    b.id
                ));
            }
        }
        Ok(())
    }

    /// Every id is a kind that can be destroyed, and the dust effect exists in `effects`.
    pub fn check_against(&self, defs: &PropDefs, effects: &Effects) -> Result<(), String> {
        let ids = self
            .falls
            .iter()
            .map(|f| &f.id)
            .chain(self.burning.iter().map(|b| &b.id));
        for id in ids {
            match defs.get(id) {
                None => return Err(format!("\"{id}\" is no prop kind")),
                Some(d) if !d.destructible() => {
                    return Err(format!("\"{id}\" cannot be destroyed, so it never falls"));
                }
                Some(_) => {}
            }
        }
        if !effects.effects.contains_key(&self.dust_effect) {
            return Err(format!(
                "dust_effect \"{}\" is not in effects.ron",
                self.dust_effect
            ));
        }
        Ok(())
    }

    /// How kind `id` falls, if it has a fall to watch.
    pub fn fall_of(&self, id: &str) -> Option<&Fall> {
        self.falls.iter().find(|f| f.id == id)
    }

    /// What kind `id` gives off, if it burns.
    pub fn burning_of(&self, id: &str) -> Option<&Burning> {
        self.burning.iter().find(|b| b.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers the game ships with, as literals.
    #[test]
    fn the_shipped_file_is_valid_and_pinned() {
        let fx = PropFx::shipped();
        assert_eq!(fx.dust_effect, "dust_puff");
        let rows: Vec<_> = fx
            .falls
            .iter()
            .map(|f| {
                (
                    f.id.as_str(),
                    f.style,
                    f.ticks,
                    f.tip_degrees,
                    f.sink_m,
                    f.dust_count,
                    f.dust_radius_m,
                )
            })
            .collect();
        use FallStyle::{Sink, Tip};
        assert_eq!(
            rows,
            [
                ("sapling", Tip, 12, 90.0, 0.0, 2, 0.8),
                ("pine", Tip, 24, 90.0, 0.0, 6, 2.0),
                ("broadleaf", Tip, 22, 90.0, 0.0, 6, 2.0),
                ("hedge", Sink, 8, 0.0, 0.8, 2, 1.0),
                ("fence", Tip, 8, 90.0, 0.0, 2, 1.0),
                ("sandbag_wall", Sink, 8, 0.0, 1.0, 3, 1.2),
                ("stone_wall", Sink, 12, 0.0, 2.0, 4, 1.6),
                ("house_small", Sink, 30, 0.0, 4.0, 14, 4.0),
                ("house_large", Sink, 36, 0.0, 4.5, 20, 5.5),
            ]
        );
        let burning: Vec<_> = fx
            .burning
            .iter()
            .map(|b| {
                (
                    b.id.as_str(),
                    b.rubble_smoke_ticks,
                    b.rubble_per_second,
                    b.rubble_fade_fraction,
                )
            })
            .collect();
        assert_eq!(
            burning,
            [
                ("house_small", 400, 3.0, 0.4),
                ("house_large", 600, 5.0, 0.4)
            ]
        );
    }

    /// Every edit that breaks a rule is refused with the reason.
    #[test]
    fn a_broken_file_is_refused() {
        // A Windows checkout may give the embedded file CRLF line ends; the edits below span a line break.
        let ok = EMBEDDED_PROP_FX.replace("\r\n", "\n");
        let defs = PropDefs::embedded();
        let effects = Effects::embedded();
        let broken = |from: &str, to: &str| {
            assert!(ok.contains(from), "{from}");
            let text = ok.replacen(from, to, 1);
            PropFx::from_ron(&text).and_then(|f| f.check_against(&defs, &effects))
        };
        assert!(
            broken("ticks: 24", "ticks: 0")
                .unwrap_err()
                .contains("ticks")
        );
        assert!(
            broken("ticks: 24", "ticks: 201")
                .unwrap_err()
                .contains("ticks")
        );
        assert!(
            broken(
                "tip_degrees: 90.0, sink_m: 0.0, dust_count: 6",
                "tip_degrees: 0.0, sink_m: 0.0, dust_count: 6"
            )
            .unwrap_err()
            .contains("does not move")
        );
        assert!(
            broken("id: \"hedge\"", "id: \"pine\"")
                .unwrap_err()
                .contains("twice")
        );
        assert!(
            broken("id: \"hedge\"", "id: \"rock_small\"")
                .unwrap_err()
                .contains("cannot be destroyed")
        );
        assert!(
            broken("id: \"hedge\"", "id: \"no_such_kind\"")
                .unwrap_err()
                .contains("no prop kind")
        );
        assert!(
            broken(
                "dust_effect: \"dust_puff\"",
                "dust_effect: \"no_such_effect\""
            )
            .unwrap_err()
            .contains("effects.ron")
        );
        assert!(
            broken(
                "rubble_fade_fraction: 0.4),\n        (id: \"house_large\"",
                "rubble_fade_fraction: 1.5),\n        (id: \"house_large\""
            )
            .is_err()
        );
        assert!(
            PropFx::from_ron("(dust_effect: \"x\", falls: [], burning: [], extra: 1)").is_err()
        );
    }

    /// The pose at the start is upright, at the end the whole tip or sink, and it accelerates.
    #[test]
    fn a_fall_starts_upright_ends_whole_and_speeds_up() {
        let fx = PropFx::shipped();
        let pine = fx.fall_of("pine").unwrap();
        assert!(pine.pose_at(0).is_upright());
        let end = pine.pose_at(24);
        assert!((end.tilt - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        assert_eq!(pine.pose_at(1000), end, "a fall that is over stays down");
        let (a, b) = (pine.pose_at(6).tilt, pine.pose_at(12).tilt);
        assert!(a > 0.0 && b - a > a, "it speeds up: {a} then {b}");
        let house = fx.fall_of("house_large").unwrap();
        assert_eq!(
            house.pose_at(36),
            FallPose {
                tilt: 0.0,
                roll: 0.0,
                sink: 4.5
            }
        );
        assert_eq!(house.pose_at(18).sink, 4.5 * 0.25);
    }
}
