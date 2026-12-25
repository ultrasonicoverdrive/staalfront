//! How a mission's messages are shown (WP10.3a), in `assets/config/mission_look.ron`: a panel of text lines
//! at the top middle of the window. Presentation only; when a message is said is the simulation's
//! (`docs/rules/triggers.md`, `Message`).
//!
//! ```
//! use sf_data::mission_look::MissionLook;
//!
//! let look = MissionLook::embedded();
//! assert_eq!(look.max_lines, 4);
//! ```

use serde::Deserialize;

/// The shipped file, compiled in, like the other tables.
pub const EMBEDDED_MISSION_LOOK: &str = include_str!("../../../assets/config/mission_look.ron");

/// The sizes of the objectives panel in one set of metrics, logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectiveSizes {
    /// The width of the open panel, and what it keeps when the window is narrow.
    pub width_px: u16,
    pub least_px: u16,
    /// The height of the head.
    pub head_px: u16,
    /// The text of an objective, and the heading with its key.
    pub text_px: u16,
    pub small_px: u16,
    /// The mark of the state.
    pub mark_px: u16,
    /// Beside the text, over and under a row, and to the other parts of the HUD.
    pub pad_px: u16,
    pub row_px: u16,
    pub gap_px: u16,
}

/// The objectives panel (WP12.8-8).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectivesLook {
    /// The heading.
    pub title: String,
    /// The most lines an objective has.
    pub max_lines: u8,
    /// How long one that is new or has changed is lit, the bar before it, and how strong its row is lit.
    pub emphasis_ms: u16,
    pub emphasis_px: u16,
    pub emphasis_alpha: u8,
    /// How long the list takes to fold or to grow.
    pub fold_ms: u16,
    pub full: ObjectiveSizes,
    pub compact: ObjectiveSizes,
}

impl ObjectivesLook {
    fn check(&self) -> Result<(), String> {
        if self.title.trim().is_empty() {
            return Err("objectives: title must not be empty".into());
        }
        if !(1..=4).contains(&self.max_lines) {
            return Err("objectives: max_lines must be 1 to 4".into());
        }
        if self.emphasis_ms > 10_000 || self.fold_ms > 1_000 {
            return Err("objectives: emphasis_ms at most 10000, fold_ms at most 1000".into());
        }
        if self.emphasis_px > 8 {
            return Err("objectives: emphasis_px at most 8, it stands beside the marks".into());
        }
        if self.emphasis_alpha > 128 {
            return Err("objectives: emphasis_alpha at most 128, the text stands over it".into());
        }
        for (name, s) in [("full", &self.full), ("compact", &self.compact)] {
            if s.text_px < 12 || s.small_px < 12 {
                return Err(format!("objectives.{name}: no text under 12 px"));
            }
            if s.least_px < 160 || s.width_px < s.least_px || s.width_px > 480 {
                return Err(format!(
                    "objectives.{name}: least_px at least 160, width_px from there to 480"
                ));
            }
            if s.head_px < s.small_px || s.mark_px == 0 || s.mark_px > s.head_px {
                return Err(format!(
                    "objectives.{name}: the head must hold its text and a mark"
                ));
            }
        }
        Ok(())
    }
}

/// The look of the message panel and of the objectives.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionLook {
    /// How long a line stands, in milliseconds.
    pub show_ms: u32,
    /// The most lines at once.
    pub max_lines: u8,
    /// The objectives panel.
    pub objectives: ObjectivesLook,
}

impl MissionLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<MissionLook, String> {
        let look: MissionLook = ron::from_str(text).map_err(|e| e.to_string())?;
        if look.show_ms == 0 || look.show_ms > 120_000 {
            return Err("show_ms must be 1 to 120000".into());
        }
        if look.max_lines == 0 || look.max_lines > 16 {
            return Err("max_lines must be 1 to 16".into());
        }
        look.objectives.check()?;
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> MissionLook {
        MissionLook::parse(EMBEDDED_MISSION_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/mission_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_look_is_pinned() {
        let look = MissionLook::embedded();
        assert_eq!((look.show_ms, look.max_lines), (8000, 4));
        let o = &look.objectives;
        assert_eq!((o.title.as_str(), o.max_lines), ("OBJECTIVES", 3));
        assert_eq!(
            (o.emphasis_ms, o.emphasis_px, o.emphasis_alpha, o.fold_ms),
            (2600, 3, 20, 180)
        );
        let sizes = |s: &ObjectiveSizes| {
            [
                s.width_px, s.least_px, s.head_px, s.text_px, s.small_px, s.mark_px, s.pad_px,
                s.row_px, s.gap_px,
            ]
        };
        assert_eq!(sizes(&o.full), [340, 220, 32, 16, 14, 14, 11, 8, 8]);
        assert_eq!(sizes(&o.compact), [270, 180, 26, 14, 12, 12, 9, 6, 6]);
    }

    #[test]
    fn a_wrong_look_is_refused_with_the_reason() {
        let ok = EMBEDDED_MISSION_LOOK;
        let bad = |from: &str, to: &str, what: &str| {
            let e = MissionLook::parse(&ok.replace(from, to)).unwrap_err();
            assert!(e.contains(what), "{e:?} should mention {what:?}");
        };
        bad("show_ms: 8000", "show_ms: 0", "show_ms");
        bad("max_lines: 4", "max_lines: 0", "max_lines");
        bad("max_lines: 4", "max_lines: 17", "max_lines");
        bad("max_lines: 4,", "max_lines: 4, extra: 1,", "extra");
        bad("\"OBJECTIVES\"", "\" \"", "title");
        bad("max_lines: 3", "max_lines: 5", "objectives: max_lines");
        bad("emphasis_ms: 2600", "emphasis_ms: 10001", "emphasis_ms");
        bad("emphasis_px: 3", "emphasis_px: 9", "emphasis_px");
        bad("fold_ms: 180", "fold_ms: 1001", "fold_ms");
        bad(
            "emphasis_alpha: 20",
            "emphasis_alpha: 129",
            "emphasis_alpha",
        );
        bad("text_px: 16", "text_px: 11", "objectives.full: no text");
        bad(
            "small_px: 12",
            "small_px: 11",
            "objectives.compact: no text",
        );
        bad("width_px: 340", "width_px: 481", "width_px");
        bad("least_px: 220", "least_px: 341", "least_px");
        bad("least_px: 180", "least_px: 159", "least_px");
        bad("mark_px: 14", "mark_px: 33", "mark");
    }
}
