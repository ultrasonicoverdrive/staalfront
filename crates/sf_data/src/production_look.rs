//! How production is shown (WP6.5), in `assets/config/production_look.ron`: the queue readout of
//! the selected factory, the progress bar under a factory and the rally flag. Presentation only;
//! what a unit costs and which factory builds it is `unit_defs.ron` and the numbers of the queue
//! are `production.ron` (`docs/rules/production.md`).
//!
//! ```
//! use sf_data::production_look::ProductionLook;
//!
//! let look = ProductionLook::embedded();
//! assert!(look.bar.height_px > 0);
//! ```

use serde::Deserialize;

use crate::build_stages::BarLook;

/// The shipped file, compiled in, like the other tables.
pub const EMBEDDED_PRODUCTION_LOOK: &str =
    include_str!("../../../assets/config/production_look.ron");

/// The look of production.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionLook {
    /// The progress bar under a factory that builds.
    pub bar: BarLook,
    /// The fill of that bar while the factory waits.
    pub waiting: (u8, u8, u8, u8),
    /// The readout panel.
    pub panel: PanelLook,
    /// The colour of the text.
    pub text: (u8, u8, u8, u8),
    /// The colour of the item being built.
    pub accent: (u8, u8, u8, u8),
    /// The colour of a factory that waits.
    pub warn: (u8, u8, u8, u8),
    /// The rally flag.
    pub rally: RallyLook,
    /// The selection panel in the slot (WP11.17i part two).
    pub selection: SelectionLook,
}

/// The selection panel's own numbers and colours (WP11.17i part two): the name, the health bar, the
/// small texts of a tile and the plates behind them. Sizes are logical pixels (the HUD's scale is
/// applied on top); the picture and the tile are the build deck's (`hud.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionLook {
    /// The size of the name.
    pub name_px: u16,
    /// The size of the health numbers, the counts and the percent of a tile.
    pub small_px: u16,
    /// The height of a health bar.
    pub bar_height_px: u16,
    /// The margin between the panel's edge and what is in it: more than the stitched line of the plate,
    /// which lies 6 px inside the edge.
    pub margin_px: u16,
    /// The strip under a queue tile's picture (the ordinal, the percent, the progress bar).
    pub strip_px: u16,
    /// The picture of one thing stands on a dark plate as high as the panel's inside, at least this
    /// high, at most `portrait_max_px` (a factory's plate is taller than its portrait needs).
    pub portrait_min_px: u16,
    pub portrait_max_px: u16,
    /// The padding of a small text in a tile, a count chip or a well without a picture.
    pub text_pad_px: u16,
    /// The space between two parts of the panel (the picture and the text, two tiles, a bar and
    /// what is over it).
    pub gap_px: u16,
    /// The back of a bar and of a well without a picture.
    pub back: (u8, u8, u8, u8),
    /// The chip behind a count over a picture.
    pub chip: (u8, u8, u8, u8),
    /// The fill of a health bar above `mid_permille`, between the two, and under `low_permille`.
    pub good: (u8, u8, u8, u8),
    pub mid: (u8, u8, u8, u8),
    pub low: (u8, u8, u8, u8),
    /// The health, in permille, under which the bar is `mid`, and under which `low`.
    pub mid_permille: u16,
    pub low_permille: u16,
    /// The colour of the name and of the bar of something that is not ours.
    pub enemy: (u8, u8, u8, u8),
}

/// The readout panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelLook {
    /// Width of a line.
    pub width_px: u16,
    /// Height of a line.
    pub line_px: u16,
    /// Distance from the left edge of the window.
    pub margin_px: u16,
    /// Distance of the first line from the top.
    pub top_px: u16,
    /// Left padding of the text.
    pub pad_px: u16,
    /// Size of the text.
    pub text_px: u16,
}

/// The rally flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RallyLook {
    /// The pole.
    pub pole: (u8, u8, u8, u8),
    /// The flag.
    pub flag: (u8, u8, u8, u8),
    /// The flag of the selected factory.
    pub flag_selected: (u8, u8, u8, u8),
    /// Height of the pole.
    pub pole_height_px: u16,
    /// Width of the pole.
    pub pole_width_px: u16,
    /// Width of the flag.
    pub flag_width_px: u16,
    /// Height of the flag.
    pub flag_height_px: u16,
    /// The line from the exit cell of a selected factory to its flag (WP6.9).
    pub line: (u8, u8, u8, u8),
    /// Width of that line.
    pub line_width_px: u16,
}

impl ProductionLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<ProductionLook, String> {
        let look: ProductionLook = ron::from_str(text).map_err(|e| e.to_string())?;
        if look.bar.height_px == 0 {
            return Err("bar.height_px must be above 0".into());
        }
        if look.bar.min_width_px == 0 || look.bar.max_width_px < look.bar.min_width_px {
            return Err(format!(
                "bar.min_width_px {} must be above 0 and at most bar.max_width_px {}",
                look.bar.min_width_px, look.bar.max_width_px
            ));
        }
        let p = &look.panel;
        if p.width_px == 0 || p.line_px == 0 || p.text_px == 0 {
            return Err("panel: width_px, line_px and text_px must be above 0".into());
        }
        let s = &look.selection;
        if s.name_px == 0 || s.small_px == 0 || s.bar_height_px == 0 {
            return Err("selection: name_px, small_px and bar_height_px must be above 0".into());
        }
        if s.margin_px < 7
            || s.strip_px <= look.bar.height_px
            || s.portrait_min_px > s.portrait_max_px
        {
            return Err("selection: margin_px must clear the 6 px stitch, strip_px hold the bar, portrait_min_px be at most portrait_max_px".into());
        }
        if s.low_permille >= s.mid_permille || s.mid_permille > 1000 {
            return Err(format!(
                "selection: low_permille {} must be under mid_permille {}, which is at most 1000",
                s.low_permille, s.mid_permille
            ));
        }
        let r = &look.rally;
        if r.pole_height_px == 0
            || r.pole_width_px == 0
            || r.flag_width_px == 0
            || r.flag_height_px == 0
            || r.flag_height_px > r.pole_height_px
            || r.line_width_px == 0
        {
            return Err(
                "rally: every size must be above 0 and the flag no higher than the pole".into(),
            );
        }
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> ProductionLook {
        ProductionLook::parse(EMBEDDED_PRODUCTION_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/production_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_look_is_pinned() {
        let look = ProductionLook::embedded();
        assert_eq!(look.bar.fill, (90, 200, 255, 235));
        assert_eq!(look.waiting, (255, 110, 80, 245));
        assert_eq!(
            (
                look.panel.width_px,
                look.panel.line_px,
                look.panel.margin_px,
                look.panel.top_px,
                look.panel.pad_px,
                look.panel.text_px
            ),
            (360, 22, 6, 100, 10, 15)
        );
        assert_eq!(look.text, (225, 230, 240, 255));
        assert_eq!(look.accent, (120, 220, 255, 255));
        assert_eq!(look.warn, (255, 110, 80, 255));
        assert_eq!(look.rally.pole, (235, 235, 240, 255));
        assert_eq!(look.rally.flag, (90, 200, 255, 235));
        assert_eq!(look.rally.flag_selected, (255, 220, 90, 245));
        assert_eq!(
            (
                look.rally.pole_height_px,
                look.rally.pole_width_px,
                look.rally.flag_width_px,
                look.rally.flag_height_px
            ),
            (30, 2, 18, 11)
        );
        assert_eq!(look.rally.line, (255, 240, 150, 255));
        assert_eq!(look.rally.line_width_px, 2);
        let s = look.selection;
        assert_eq!(
            (
                s.name_px,
                s.small_px,
                s.bar_height_px,
                s.gap_px,
                s.text_pad_px
            ),
            (16, 12, 6, 6, 3)
        );
        assert_eq!(
            (
                s.margin_px,
                s.strip_px,
                s.portrait_min_px,
                s.portrait_max_px
            ),
            (8, 20, 72, 96)
        );
        assert_eq!((s.back, s.chip), ((10, 14, 20, 220), (10, 14, 20, 200)));
        assert_eq!(
            (s.good, s.mid, s.low, s.enemy),
            (
                (126, 190, 110, 255),
                (214, 184, 96, 255),
                (200, 84, 70, 255),
                (214, 120, 100, 255)
            )
        );
        assert_eq!((s.mid_permille, s.low_permille), (600, 250));
    }

    #[test]
    fn a_broken_look_is_refused() {
        let good = EMBEDDED_PRODUCTION_LOOK;
        let zero_bar = good.replacen("height_px: 6", "height_px: 0", 1);
        assert!(
            ProductionLook::parse(&zero_bar)
                .unwrap_err()
                .contains("height_px")
        );
        let tall_flag = good.replacen("flag_height_px: 11", "flag_height_px: 31", 1);
        assert!(
            ProductionLook::parse(&tall_flag)
                .unwrap_err()
                .contains("pole")
        );
        let no_text = good.replacen("text_px: 15", "text_px: 0", 1);
        assert!(
            ProductionLook::parse(&no_text)
                .unwrap_err()
                .contains("panel")
        );
        let swapped = good.replacen("low_permille: 250", "low_permille: 700", 1);
        assert!(
            ProductionLook::parse(&swapped)
                .unwrap_err()
                .contains("low_permille")
        );
        assert!(ProductionLook::parse("(bar: 3)").is_err());
        let extra = good.replacen("waiting:", "extra: 1,\n    waiting:", 1);
        assert!(ProductionLook::parse(&extra).is_err());
    }
}
