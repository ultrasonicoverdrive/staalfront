//! The income bonus of each AI level (WP9.4b-2), in `assets/config/ai_bonus.ron`: the cheat of the unfair level,
//! in permille of the worth of the ore a player unloads at a refinery. `sf_bridge::income_bonus` turns it into
//! the list `World::with_income_bonus` takes. The rules are in `docs/rules/economy.md`, "The income bonus", and
//! `docs/rules/ai.md`, "The unfair level (WP9.4b-2)".
//!
//! ```
//! use sf_data::ai_bonus::AiBonus;
//!
//! let b = AiBonus::embedded();
//! assert_eq!(b.permille_of("hard"), 0);
//! assert!(b.permille_of("unfair") > 0);
//! assert_eq!(b.permille_of("no_such_profile"), 0);
//! ```

use std::fmt;

use serde::{Deserialize, Serialize};

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_AI_BONUS: &str = include_str!("../../../assets/config/ai_bonus.ron");

/// The most the file may give (the simulation's limit, `sf_sim::MAX_INCOME_PERMILLE`; a test in `sf_bridge`
/// holds the two equal).
pub const MAX_INCOME_PERMILLE: u32 = 1000;

/// The bonus of each profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiBonus {
    /// `(profile name, permille)`: the profile name is the file name under `assets/ai` without `.ron`, which is
    /// also the level's name. 0 is no bonus.
    pub permille: Vec<(String, u32)>,
}

/// Why a bonus file was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AiBonusError {
    /// The text is not valid RON for the table.
    Ron(String),
    /// The numbers or names are out of bounds.
    Invalid(String),
}

impl fmt::Display for AiBonusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AiBonusError::Ron(e) | AiBonusError::Invalid(e) => write!(f, "ai_bonus.ron: {e}"),
        }
    }
}

impl std::error::Error for AiBonusError {}

impl AiBonus {
    /// Reads and checks the text of a bonus file: every name a plain profile name (lower-case letters, digits and
    /// `_`), none twice, every permille at most [`MAX_INCOME_PERMILLE`].
    pub fn from_ron(text: &str) -> Result<AiBonus, AiBonusError> {
        let b: AiBonus = ron::from_str(text).map_err(|e| AiBonusError::Ron(e.to_string()))?;
        for (i, (name, permille)) in b.permille.iter().enumerate() {
            let plain = !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if !plain {
                return Err(AiBonusError::Invalid(format!(
                    "\"{name}\" must be a profile name of lower-case letters, digits and '_'"
                )));
            }
            if b.permille[..i].iter().any(|(n, _)| n == name) {
                return Err(AiBonusError::Invalid(format!("\"{name}\" is listed twice")));
            }
            if *permille > MAX_INCOME_PERMILLE {
                return Err(AiBonusError::Invalid(format!(
                    "the bonus of \"{name}\" must be 0 to {MAX_INCOME_PERMILLE} permille, not {permille}"
                )));
            }
        }
        Ok(b)
    }

    /// The shipped table, parsed once and cached.
    ///
    /// # Panics
    ///
    /// Never for the file in the repository: a test reads it.
    pub fn embedded() -> &'static AiBonus {
        static BONUS: std::sync::OnceLock<AiBonus> = std::sync::OnceLock::new();
        BONUS.get_or_init(|| {
            AiBonus::from_ron(EMBEDDED_AI_BONUS).expect("the embedded ai_bonus.ron is valid")
        })
    }

    /// The bonus of the profile called `profile`, in permille; 0 for a profile that is not listed.
    pub fn permille_of(&self, profile: &str) -> u32 {
        self.permille
            .iter()
            .find(|(n, _)| n == profile)
            .map_or(0, |&(_, p)| p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped table, pinned as literals: a changed number or a renamed level fails here on purpose.
    #[test]
    fn the_shipped_table_is_pinned() {
        let b = AiBonus::embedded();
        assert_eq!(
            b.permille,
            [
                ("easy".to_owned(), 0),
                ("normal".to_owned(), 0),
                ("hard".to_owned(), 0),
                ("unfair".to_owned(), UNFAIR),
            ]
        );
        assert_eq!(b.permille_of("unfair"), UNFAIR);
        assert_eq!(b.permille_of("hard"), 0);
        // A profile that is not listed has no bonus (the frozen copies of the scenarios, a mod's profile).
        assert_eq!(b.permille_of("normal_9_3c"), 0);
        assert_eq!(b.permille_of(""), 0);
    }

    /// The tuned permille of the unfair level (docs/rules/ai.md, "The unfair level (WP9.4b-2)").
    const UNFAIR: u32 = 250;

    #[test]
    fn a_bad_file_is_an_error_and_not_a_panic() {
        let ok = |t: &str| AiBonus::from_ron(&format!("(permille: [{t}])"));
        assert!(ok("").is_ok());
        assert!(ok("(\"unfair\", 1000), (\"hard\", 0)").is_ok());
        for bad in [
            "(\"unfair\", 1001)",
            "(\"unfair\", 5), (\"unfair\", 6)",
            "(\"Unfair\", 5)",
            "(\"un fair\", 5)",
            "(\"\", 5)",
            "(\"../hard\", 5)",
        ] {
            assert!(
                matches!(ok(bad), Err(AiBonusError::Invalid(_))),
                "{bad}: {:?}",
                ok(bad)
            );
        }
        for bad in [
            "(permille: [(\"unfair\", -1)])",
            "(permille: [(\"unfair\", 5)], extra: 1)",
            "(permille: 5)",
            "",
        ] {
            assert!(
                matches!(AiBonus::from_ron(bad), Err(AiBonusError::Ron(_))),
                "{bad}"
            );
        }
    }
}
