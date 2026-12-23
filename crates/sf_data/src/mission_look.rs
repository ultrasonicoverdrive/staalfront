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

/// The look of the message panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionLook {
    /// How long a line stands, in milliseconds.
    pub show_ms: u32,
    /// The most lines at once.
    pub max_lines: u8,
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
        assert_eq!(
            MissionLook::embedded(),
            MissionLook {
                show_ms: 8000,
                max_lines: 4,
            }
        );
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
    }
}
