//! How the build deck looks (WP11.1; the geometry moved to `hud.ron` in WP11.17i), in
//! `assets/config/sidebar.ron`: the words, the short names, the tooltip and the default picture of a
//! role that has none (the text sizes of the deck are `hud.ron`, its colours `hud_material.ron`). Presentation only; what an item costs and how long it takes is `unit_defs.ron`, and what the sidebar does is
//! `docs/rules/sidebar.md`.
//!
//! ```
//! use sf_data::sidebar_look::SidebarLook;
//!
//! let look = SidebarLook::embedded();
//! assert_eq!(look.short_name("fortified bunker"), Some("Bunker"));
//! ```

use serde::Deserialize;

/// The shipped file, compiled in, like the other tables.
pub const EMBEDDED_SIDEBAR_LOOK: &str = include_str!("../../../assets/config/sidebar.ron");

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
    /// On the structure that is chosen: the next click on the field places it.
    pub place: String,
    /// What an empty tab says when nothing is missing, there is just nothing to build.
    pub nothing: String,
    /// What an empty tab says when the mission offers nothing of it (WP12.8-8).
    pub not_offered: String,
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
    /// Names (as the game shows them, lower case) and the short one a tile has room for.
    pub short_names: Vec<(String, String)>,
    /// Width of the tooltip.
    pub tip_width_px: u16,
    /// Space round the text of the tooltip.
    pub tip_pad_px: u16,
    /// Size of the name in the tooltip.
    pub tip_title_px: u16,
    /// Size of its other lines.
    pub tip_text_px: u16,
    /// Distance of the tooltip from the deck.
    pub tip_gap_px: u16,
    /// Size of the label of a tile without a picture.
    pub label_px: u16,
    /// Space left and right in a count chip.
    pub chip_pad_px: u16,
    /// Side of the sign of an item that waits or goes slower.
    pub state_sign_px: u16,
    /// The distance between two dashes of the bar of an item that waits.
    pub bar_dash_px: u16,
    /// Width of the scroll mark.
    pub scroll_px: u16,
    /// The colour of the default picture, per tab.
    pub default_colors: PerTab<(u8, u8, u8)>,
    /// How many letters of the id the default picture shows.
    pub default_label_chars: u8,
    /// The words.
    pub words: Words,
}

impl SidebarLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<SidebarLook, String> {
        let look: SidebarLook = ron::from_str(text).map_err(|e| e.to_string())?;
        for (name, v) in [
            ("tip_width_px", look.tip_width_px),
            ("tip_title_px", look.tip_title_px),
            ("tip_text_px", look.tip_text_px),
            ("label_px", look.label_px),
            ("state_sign_px", look.state_sign_px),
            ("bar_dash_px", look.bar_dash_px),
            ("scroll_px", look.scroll_px),
        ] {
            if v == 0 {
                return Err(format!("{name} must be above 0"));
            }
        }
        if look.default_label_chars == 0 || look.default_label_chars > 6 {
            return Err("default_label_chars must be 1 to 6".into());
        }
        if look.tip_title_px < 12 || look.tip_text_px < 12 || look.label_px < 12 {
            return Err("no text of the sidebar is under 12 px".into());
        }
        if look.chip_pad_px > 16 || look.tip_width_px <= 2 * look.tip_pad_px {
            return Err("chip_pad_px or tip_pad_px is too large".into());
        }
        for (i, (name, short)) in look.short_names.iter().enumerate() {
            if short.is_empty() || short.chars().count() >= name.chars().count() {
                return Err(format!("short_names: {short} is not shorter than {name}"));
            }
            if look.short_names[..i].iter().any(|(n, _)| n == name) {
                return Err(format!("short_names: {name} stands there twice"));
            }
        }
        Ok(look)
    }

    /// The short name of `name`, if it has one.
    pub fn short_name(&self, name: &str) -> Option<&str> {
        let hit = self.short_names.iter().find(|(n, _)| n == name);
        hit.map(|(_, short)| short.as_str())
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
                look.tip_width_px,
                look.tip_pad_px,
                look.tip_title_px,
                look.tip_text_px,
                look.tip_gap_px
            ),
            (240, 10, 18, 15, 8)
        );
        assert_eq!(
            (
                look.label_px,
                look.chip_pad_px,
                look.state_sign_px,
                look.bar_dash_px,
                look.scroll_px
            ),
            (17, 4, 12, 6, 4)
        );
        assert_eq!(look.short_names.len(), 12);
        assert_eq!(look.short_name("vehicle factory"), Some("Factory"));
        assert_eq!(look.short_name("refinery"), None);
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
                place: "Place".into(),
                nothing: "Nothing to build".into(),
                not_offered: "Not in this mission".into(),
                repeat: "Loop".into(),
                repeating: "loop".into(),
                cost: "Cost:".into(),
                time: "Time:".into(),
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
    }

    #[test]
    fn a_broken_look_is_refused() {
        let good = EMBEDDED_SIDEBAR_LOOK;
        let broken = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            SidebarLook::parse(&good.replacen(from, to, 1)).unwrap_err()
        };
        assert!(broken("label_px: 17", "label_px: 0").contains("label_px"));
        assert!(broken("tip_text_px: 15", "tip_text_px: 11").contains("under 12 px"));
        assert!(broken("tip_pad_px: 10", "tip_pad_px: 120").contains("too large"));
        assert!(broken("\"Bunker\"", "\"The fortified bunker\"").contains("not shorter"));
        assert!(broken("(\"light transport\"", "(\"combat engineer\"").contains("twice"));
        // The geometry is `hud.ron`'s now: the old fields are refused, not ignored.
        broken("label_px: 17,", "label_px: 17, width_px: 200,");
    }
}
