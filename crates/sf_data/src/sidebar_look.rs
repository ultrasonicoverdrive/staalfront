//! How the build deck looks (WP11.1; the geometry moved to `hud.ron` in WP11.17i), in
//! `assets/config/sidebar.ron`: the text sizes, the colours, the words and the default picture of a
//! role that has none. Presentation only; what an item costs and how long it takes is `unit_defs.ron`, and what the sidebar does is
//! `docs/rules/sidebar.md`.
//!
//! ```
//! use sf_data::sidebar_look::SidebarLook;
//!
//! let look = SidebarLook::embedded();
//! assert!(look.small_px >= 12 && look.chosen_ring_px > 0);
//! ```

use serde::Deserialize;

/// The shipped file, compiled in, like the other tables.
pub const EMBEDDED_SIDEBAR_LOOK: &str = include_str!("../../../assets/config/sidebar.ron");

/// An sRGB colour with alpha last.
pub type Rgba = (u8, u8, u8, u8);

/// The four build tabs' values, in the order structures, infantry, vehicles, vessels.
pub type PerTab<T> = (T, T, T, T);

/// The words on the sidebar.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
    /// The label of the power bar.
    pub power: String,
    /// What the power bar says for its numbers while the world has no power rules.
    pub power_none: String,
    /// On an item whose factory waits for credits.
    pub waiting_credits: String,
    /// On an item that is finished but cannot leave the factory.
    pub exit_blocked: String,
    /// On an item whose factory is stopped.
    pub stopped: String,
    /// On an item that advances more slowly because its player is short of power (WP6.4).
    pub low_power: String,
    /// Before the name of the structure an item waits for.
    pub needs: String,
    /// What an empty tab says when nothing is missing, there is just nothing to build.
    pub nothing: String,
    /// The label of the repeat button (WP6.10).
    pub repeat: String,
    /// The small sign on an item of a factory that repeats (WP6.10).
    pub repeating: String,
    /// In the tooltip of an item, before its price.
    pub cost: String,
    /// In the tooltip of an item, before its build time.
    pub time: String,
    /// In the tooltip of an item, after its build time in whole seconds.
    pub seconds: String,
}

/// The colours of the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Colors {
    /// The loop sign on an item of a repeating factory (WP6.10). The tabs and the mode buttons are
    /// steel plates of the shared theme (`ui_theme.ron`) since the fix round of WP11.17a.
    pub tool_active: Rgba,
    /// The back of an item.
    pub tile_back: Rgba,
    /// The back of the strip under a picture (the price and the state).
    pub strip_back: Rgba,
    /// Laid over the item under the cursor.
    pub tile_hover: Rgba,
    /// The ring round the structure chosen to be placed.
    pub tile_chosen: Rgba,
    /// Text.
    pub text: Rgba,
    /// Less important text (the price).
    pub text_dim: Rgba,
    /// A price the player cannot pay now, and the words of a waiting item.
    pub warn: Rgba,
    /// The part of the progress bar that is done.
    pub bar_fill: Rgba,
    /// The back of the progress bar.
    pub bar_back: Rgba,
    /// The fill while the item waits.
    pub bar_waiting: Rgba,
    /// The fill while the item advances at less than full speed (low power, WP6.4).
    pub bar_low: Rgba,
    /// The back of the queue count.
    pub badge_back: Rgba,
    /// The back of the power bar.
    pub power_back: Rgba,
    /// The power bar while the world has no power rules.
    pub power_neutral: Rgba,
    /// The power bar's fill.
    pub power_fill: Rgba,
    /// The fill when more power is used than made.
    pub power_low: Rgba,
    /// The track of the scroll mark.
    pub scroll_back: Rgba,
    /// The thumb of the scroll mark.
    pub scroll_thumb: Rgba,
}

/// The look of the sidebar.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SidebarLook {
    /// The names of the two buttons, Repair then Sell.
    pub tool_labels: (String, String),
    /// The names of the tabs.
    pub tab_labels: PerTab<String>,
    /// What an empty unit tab says while the factory for it does not stand.
    pub empty_hints: PerTab<String>,
    /// Size of the text.
    pub text_px: u16,
    /// Size of the small text (the state, the count).
    pub small_px: u16,
    /// Size of the price in a tile's strip.
    pub price_px: u16,
    /// Size of the label on a picture.
    pub label_px: u16,
    /// Size of the loop sign on a picture (WP6.10 follow-up); the label of that picture sits below it.
    pub repeating_px: u16,
    /// Size of the credits figure, in percent of `text_px`.
    pub credits_text_pct: u16,
    /// Distance of the credits figure from the left edge of its block.
    pub credits_inset_px: u16,
    /// Padding of the queue count and of the strip text.
    pub text_pad_px: u16,
    /// Width of the ring round the chosen structure.
    pub chosen_ring_px: u16,
    /// Side of the sign of an item that waits or goes slower.
    pub state_sign_px: u16,
    /// The dashes of the bar of an item that waits: pixels on, pixels off.
    pub bar_dash_px: (u16, u16),
    /// Width of the scroll mark.
    pub scroll_px: u16,
    /// The colour of the default picture, per tab.
    pub default_colors: PerTab<(u8, u8, u8)>,
    /// How many letters of the id the default picture shows.
    pub default_label_chars: u8,
    /// The words.
    pub words: Words,
    /// The colours.
    pub colors: Colors,
}

impl SidebarLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<SidebarLook, String> {
        let look: SidebarLook = ron::from_str(text).map_err(|e| e.to_string())?;
        for (name, v) in [
            ("text_px", look.text_px),
            ("small_px", look.small_px),
            ("label_px", look.label_px),
            ("repeating_px", look.repeating_px),
            ("credits_text_pct", look.credits_text_pct),
            ("chosen_ring_px", look.chosen_ring_px),
            ("price_px", look.price_px),
            ("state_sign_px", look.state_sign_px),
            ("bar_dash_px.0", look.bar_dash_px.0),
            ("bar_dash_px.1", look.bar_dash_px.1),
            ("scroll_px", look.scroll_px),
        ] {
            if v == 0 {
                return Err(format!("{name} must be above 0"));
            }
        }
        if look.default_label_chars == 0 || look.default_label_chars > 6 {
            return Err("default_label_chars must be 1 to 6".into());
        }
        if look.credits_text_pct > 300 {
            return Err("credits_text_pct must be 1 to 300".into());
        }
        if look.text_pad_px > 16 || look.chosen_ring_px > 8 {
            return Err("text_pad_px or chosen_ring_px is too large".into());
        }
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> SidebarLook {
        SidebarLook::parse(EMBEDDED_SIDEBAR_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/sidebar.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_look_is_pinned() {
        let look = SidebarLook::embedded();
        assert_eq!(look.tool_labels, ("Repair".to_owned(), "Sell".to_owned()));
        assert_eq!(
            look.tab_labels,
            (
                "Structures".to_owned(),
                "Infantry".to_owned(),
                "Vehicles".to_owned(),
                "Vessels".to_owned()
            )
        );
        assert_eq!(
            (
                look.text_px,
                look.small_px,
                look.label_px,
                look.repeating_px
            ),
            (14, 12, 17, 8)
        );
        assert_eq!(
            (
                look.price_px,
                look.state_sign_px,
                look.bar_dash_px,
                look.scroll_px
            ),
            (13, 8, (4, 2), 4)
        );
        assert_eq!(
            (
                look.credits_text_pct,
                look.credits_inset_px,
                look.text_pad_px,
                look.chosen_ring_px
            ),
            (115, 6, 3, 2)
        );
        assert_eq!(
            look.default_colors,
            (
                (80, 100, 140),
                (80, 130, 90),
                (140, 110, 70),
                (70, 120, 140)
            )
        );
        assert_eq!(look.default_label_chars, 4);
        assert_eq!(
            look.words,
            Words {
                power: "Power".into(),
                power_none: "–".into(),
                waiting_credits: "no credits".into(),
                exit_blocked: "exit blocked".into(),
                stopped: "stopped".into(),
                low_power: "low power".into(),
                needs: "needs".into(),
                nothing: "Nothing to build".into(),
                repeat: "Loop".into(),
                repeating: "loop".into(),
                cost: "Cost".into(),
                time: "Time".into(),
                seconds: "s".into(),
            }
        );
        assert_eq!(
            look.empty_hints,
            (
                "Needs a construction centre".to_owned(),
                "Needs a barracks".to_owned(),
                "Needs a vehicle factory".to_owned(),
                "Needs a shipyard".to_owned()
            )
        );
        assert_eq!(
            look.colors,
            Colors {
                tool_active: (214, 196, 140, 255),
                tile_back: (30, 33, 27, 255),
                strip_back: (12, 13, 11, 255),
                tile_hover: (255, 250, 235, 36),
                tile_chosen: (222, 182, 96, 255),
                text: (232, 228, 214, 255),
                text_dim: (186, 182, 166, 255),
                warn: (230, 124, 84, 255),
                bar_fill: (128, 196, 116, 235),
                bar_back: (12, 13, 11, 190),
                bar_waiting: (214, 100, 62, 245),
                bar_low: (250, 214, 120, 245),
                badge_back: (16, 18, 14, 240),
                power_back: (22, 24, 20, 255),
                power_neutral: (90, 92, 78, 255),
                power_fill: (69, 109, 60, 255),
                power_low: (168, 68, 40, 255),
                scroll_back: (12, 13, 11, 255),
                scroll_thumb: (232, 228, 214, 255),
            }
        );
    }

    #[test]
    fn a_broken_look_is_refused() {
        let good = EMBEDDED_SIDEBAR_LOOK;
        let zero = good.replacen("small_px: 12", "small_px: 0", 1);
        assert!(SidebarLook::parse(&zero).unwrap_err().contains("small_px"));
        let ring = good.replacen("chosen_ring_px: 2", "chosen_ring_px: 20", 1);
        assert!(SidebarLook::parse(&ring).unwrap_err().contains("too large"));
        // The geometry is `hud.ron`'s now: the old fields are refused, not ignored.
        let old = good.replacen("text_px: 14,", "text_px: 14, width_px: 200,", 1);
        assert!(SidebarLook::parse(&old).is_err());
        let unknown = good.replacen("text_px: 14", "text_px: 14, unknown: 1", 1);
        assert!(SidebarLook::parse(&unknown).is_err());
    }
}
