//! The roster of a mission (WP12.8-8, `docs/rules/mission.md`): what the build deck, the build key, the command buttons
//! and the announcer offer the player at the keyboard. An empty roster offers everything its faction has.
//!
//! On the side of the game alone: the simulation has no such rule, so a saved game says nothing of it. A loaded game
//! and a replay read it from the mission file again; what was already queued then goes on and can be taken out.

use sf_data::mission::MissionDef;
use sf_data::units::UnitDefs;

use crate::build_mode::BuildMode;
use crate::sidebar::Catalog;

/// Takes what the roster of `def` does not name out of `build` and `catalog`.
pub fn restrict(def: &MissionDef, defs: &UnitDefs, build: &mut BuildMode, catalog: &mut Catalog) {
    if !def.roster.is_empty() {
        build.keep(|id| def.roster.iter().any(|r| r == id));
        catalog.keep(defs, |id| def.roster.iter().any(|r| r == id));
    }
}

#[cfg(test)]
mod tests;
