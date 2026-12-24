//! How a selection looks on the field (WP11.17m-2), in `assets/config/selection_look.ron`: the ring under a
//! man and a vehicle, the corners round a structure, the health bars and the drag rectangle, and when a
//! man's bar shows. Presentation only (`docs/rules/hud.md`, "Selection marks").
//!
//! ```
//! use sf_data::selection_look::SelectionLook;
//!
//! assert!(SelectionLook::embedded().infantry.grow_pct > 0);
//! ```

use serde::Deserialize;

/// The shipped file, compiled in, like the other tables.
pub const EMBEDDED_SELECTION_LOOK: &str = include_str!("../../../assets/config/selection_look.ron");

/// Red, green, blue and strength.
pub type Rgba = (u8, u8, u8, u8);

/// The line of a ring as it is painted once; every ring is that picture, laid on the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RingPaint {
    /// Width of the light line and of the dark beside it, tenths of a pixel.
    pub line_tenths: u16,
    pub shade_tenths: u16,
    /// Strength of that dark, and of the light inside the ring, percent.
    pub shade_pct: u8,
    pub fill_pct: u8,
}

/// A health bar, logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bar {
    pub height_px: u16,
    /// As wide as `of_mark_pct` of the ring (or the corners) under it, between these two.
    pub width_px: (u16, u16),
    pub of_mark_pct: u16,
    /// Shown only while the thing is hurt or pointed at.
    pub when_needed: bool,
}

/// The mark of one sort of thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    /// How wide the ring is against the longer side of the model.
    pub grow_pct: u16,
    pub bar: Bar,
}

/// The corners round a structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Corners {
    /// How far they stand off from the footprint, centimetres.
    pub margin_cm: u16,
    /// How much of a side one arm of a corner takes.
    pub arm_pct: u16,
    pub line_tenths: u16,
    /// The dark line under the light one: how much it stands out on both sides, and its strength.
    pub under_tenths: u16,
    pub under: Rgba,
    pub bar: Bar,
}

/// The colours of the health of a thing, and under which share of its hit points each begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Health {
    pub good: Rgba,
    pub hurt: Rgba,
    pub bad: Rgba,
    /// At or under this many percent: `hurt`, `bad`.
    pub hurt_pct: u8,
    pub bad_pct: u8,
    /// The part that is lost, and the edge round the bar.
    pub back: Rgba,
    pub edge: Rgba,
    /// Between a model or an icon and its bar.
    pub gap_px: u16,
}

/// The drag rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drag {
    pub fill: Rgba,
    pub line: Rgba,
    pub line_tenths: u16,
}

/// The look of a selection.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionLook {
    /// The mark of what is one's own, of an enemy and of a neutral thing that is looked at.
    pub own: Rgba,
    pub enemy: Rgba,
    pub neutral: Rgba,
    pub ring: RingPaint,
    pub infantry: Mark,
    /// Vehicles, vessels and whatever else is no structure.
    pub vehicle: Mark,
    pub structure: Corners,
    pub health: Health,
    pub drag: Drag,
}

impl SelectionLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<SelectionLook, String> {
        let look: SelectionLook = ron::from_str(text).map_err(|e| e.to_string())?;
        let bars = [
            ("infantry", look.infantry.bar),
            ("vehicle", look.vehicle.bar),
            ("structure", look.structure.bar),
        ];
        for (name, bar) in bars {
            if bar.height_px == 0 || bar.width_px.0 == 0 || bar.width_px.0 > bar.width_px.1 {
                return Err(format!(
                    "{name}.bar: no size, or its least is over its most"
                ));
            }
        }
        if look.infantry.grow_pct < 50 || look.vehicle.grow_pct < 50 {
            return Err("a ring is at least half as wide as its model".into());
        }
        if look.ring.line_tenths == 0 || look.structure.line_tenths == 0 {
            return Err("a line must have a width".into());
        }
        if !(1..=50).contains(&look.structure.arm_pct) {
            return Err("structure.arm_pct must be 1 to 50".into());
        }
        if look.ring.shade_pct > 100 || look.ring.fill_pct > 100 {
            return Err("ring: a strength is at most 100 percent".into());
        }
        if look.health.bad_pct >= look.health.hurt_pct || look.health.hurt_pct >= 100 {
            return Err("health: bad_pct < hurt_pct < 100".into());
        }
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> SelectionLook {
        SelectionLook::parse(EMBEDDED_SELECTION_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/selection_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule of the owner's wish, not every number: calm rings, a man's mark smaller than a vehicle's and
    /// his bar only when it says something.
    #[test]
    fn the_shipped_marks_are_calm_and_a_man_has_the_smaller_one() {
        let look = SelectionLook::embedded();
        assert!(look.ring.line_tenths <= 18, "a thin line");
        assert!(
            look.own.3 < 255 && look.own.3 >= 170,
            "a little see-through"
        );
        assert!(look.infantry.grow_pct < look.vehicle.grow_pct);
        let (man, tank) = (look.infantry.bar, look.vehicle.bar);
        assert!(man.width_px.1 < tank.width_px.0);
        assert!(man.when_needed && !tank.when_needed && !look.structure.bar.when_needed);
    }

    #[test]
    fn a_broken_look_is_refused() {
        let text = EMBEDDED_SELECTION_LOOK;
        for (from, to, why) in [
            ("hurt_pct: 60", "hurt_pct: 20", "bad_pct < hurt_pct"),
            ("arm_pct: 20", "arm_pct: 60", "arm_pct"),
            ("line_tenths: 14", "line_tenths: 0", "width"),
            ("grow_pct: 90", "grow_pct: 20", "half as wide"),
            ("width_px: (16, 18)", "width_px: (19, 18)", "infantry.bar"),
        ] {
            assert!(text.contains(from), "{from}");
            let err = SelectionLook::parse(&text.replacen(from, to, 1)).unwrap_err();
            assert!(err.contains(why), "{from}: {err}");
        }
    }
}
