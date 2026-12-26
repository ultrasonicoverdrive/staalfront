//! The campaign file (WP10.5a): a linear list of missions with their briefings, what each one unlocks and
//! the story interludes between them.
//!
//! This is the data side only, like WP10.1a was for the mission file: the format, the loader, the checks and
//! [`roster_for`]. The campaign menu, the progress save and playing the missions in order are WP10.5b.
//! There are no choices between branches in v1: a campaign is a list in the order it is played (a `choices`
//! field may come later). See `docs/rules/campaign.md`.
//!
//! Two steps, as for missions. [`Campaign::from_ron`] checks what the file says by itself (ids, order,
//! interludes, empty names, doubles). [`Campaign::check`] checks it against the world: the kinds against the
//! unit definitions, the briefing and interlude scripts against the files, and a mission path against the
//! mission loader. Paths are relative to a root (the repository root) that the caller passes in, so nothing
//! here knows an absolute path. The format has no floats.

use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;

use serde::Deserialize;

use crate::mission::MissionDef;
use crate::units::{Faction, UnitDefs};

/// The shipped Meridian Compact campaign, compiled in.
pub const EMBEDDED_F1: &str = include_str!("../../../assets/campaigns/f1.ron");

/// The most missions a campaign can have.
pub const MAX_MISSIONS: usize = 99;
/// The most interludes a campaign can have.
pub const MAX_INTERLUDES: usize = 64;
/// The longest a title can be, in characters.
pub const MAX_TITLE: usize = 80;
/// The longest a mission's place can be, in characters: one short cell of the campaign screen.
pub const MAX_PLACE: usize = 40;
/// The longest the line about a mission can be, in characters: one line of the campaign screen.
pub const MAX_ABOUT: usize = 100;
/// Every mission path must start with this (the mission file lies under the assets).
pub const MISSION_DIR: &str = "assets/";

/// Why a campaign file was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CampaignError(pub String);

impl fmt::Display for CampaignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "campaign file: {}", self.0)
    }
}

impl std::error::Error for CampaignError {}

fn err<T>(message: impl Into<String>) -> Result<T, CampaignError> {
    Err(CampaignError(message.into()))
}

/// One mission of the campaign.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignMission {
    /// `F<faction>-M<nn>`, for example `F1-M03`; the faction digit is the campaign's and `nn` counts from 01
    /// in file order.
    pub id: String,
    /// The title, as in `content/campaign.md`.
    pub title: String,
    /// Where it is, in a few words, for the campaign screen (WP12.8-6). At most [`MAX_PLACE`] characters.
    pub place: String,
    /// One line of what the mission is about, for the campaign screen. At most [`MAX_ABOUT`] characters.
    pub about: String,
    /// The mission file, relative to the root and under `assets/`; `None` while the mission is not playable
    /// yet. A `Some` path must exist and load as a [`MissionDef`].
    #[serde(default)]
    pub mission: Option<String>,
    /// The briefing script (Fountain), relative to the root.
    pub briefing: String,
    /// The briefing as a playable cutscene scene, relative to the root and under `assets/` (WP12.8-7); `None` = the
    /// mission starts at once. A file that is missing or broken is skipped with a warning.
    #[serde(default)]
    pub scene: Option<String>,
    /// Kinds (units and structures) that become buildable **during** this mission (and stay so). Each must exist in the
    /// unit definitions and be open to the campaign's faction.
    #[serde(default)]
    pub unlocks: Vec<String>,
    /// Kinds `content/units.md` names that do not exist as definitions yet. Not checked against the
    /// definitions; never part of a roster.
    #[serde(default)]
    pub planned_unlocks: Vec<String>,
    /// From this mission on every kind of the faction is buildable ("full roster").
    #[serde(default)]
    pub full_roster: bool,
}

/// A story interlude between missions: placed `after` or `before` one mission.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interlude {
    /// The title.
    pub title: String,
    /// The mission it plays after. Exactly one of `after` and `before` is set.
    #[serde(default)]
    pub after: Option<String>,
    /// The mission it plays before.
    #[serde(default)]
    pub before: Option<String>,
    /// The script (Fountain), relative to the root, if there is one yet.
    #[serde(default)]
    pub script: Option<String>,
}

/// A campaign file.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Campaign {
    /// The campaign's id (`f1`).
    pub id: String,
    /// The faction that plays it (`Meridian` or `Veyran`); its number is the digit in the mission ids.
    pub faction: Faction,
    /// The campaign's title.
    pub title: String,
    /// The kinds buildable before any mission's unlocks (only the base structure).
    pub start_roster: Vec<String>,
    /// The missions, in the order they are played.
    pub missions: Vec<CampaignMission>,
    /// The story interludes. Several at one mission play in file order.
    #[serde(default)]
    pub interludes: Vec<Interlude>,
}

fn faction_digit(f: Faction) -> Option<u32> {
    match f {
        Faction::Meridian => Some(1),
        Faction::Veyran => Some(2),
        Faction::Neutral => None,
    }
}

fn name_ok(what: &str, text: &str) -> Result<(), CampaignError> {
    line_ok(what, text, MAX_TITLE)
}

/// A text of the file that is shown as one line: not empty, no line break, at most `max` characters.
fn line_ok(what: &str, text: &str, max: usize) -> Result<(), CampaignError> {
    if text.trim().is_empty() {
        return err(format!("{what} is empty"));
    }
    if text.contains(['\n', '\r']) {
        return err(format!("{what} must be one line"));
    }
    if text.chars().count() > max {
        return err(format!("{what} is longer than {max} characters"));
    }
    Ok(())
}

fn path_ok(what: &str, path: &str) -> Result<(), CampaignError> {
    if path.is_empty() || path.starts_with('/') || path.contains('\\') || path.contains("..") {
        return err(format!(
            "{what} `{path}` must be a relative path under the root without `..`"
        ));
    }
    Ok(())
}

/// Is `id` of the form `F<digit>-M<two digits>`? Returns the faction digit and the number.
fn parse_id(id: &str) -> Option<(u32, u32)> {
    let b = id.as_bytes();
    if b.len() != 6 || b[0] != b'F' || b[2] != b'-' || b[3] != b'M' {
        return None;
    }
    if !(b[1].is_ascii_digit() && b[4].is_ascii_digit() && b[5].is_ascii_digit()) {
        return None;
    }
    let digit = u32::from(b[1] - b'0');
    let number = u32::from(b[4] - b'0') * 10 + u32::from(b[5] - b'0');
    Some((digit, number))
}

impl Campaign {
    /// The place of the mission with this id in the list.
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.missions.iter().position(|m| m.id == id)
    }

    /// Reads a campaign file and checks what the file can say by itself. What needs the unit definitions or
    /// the files on disk is [`Campaign::check`].
    pub fn from_ron(text: &str) -> Result<Campaign, CampaignError> {
        let campaign: Campaign = ron::from_str(text).map_err(|e| CampaignError(e.to_string()))?;
        campaign.validate()?;
        Ok(campaign)
    }

    /// The shipped Meridian campaign, compiled in. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded_f1() -> Campaign {
        Campaign::from_ron(EMBEDDED_F1).unwrap_or_else(|e| panic!("assets/campaigns/f1.ron: {e}"))
    }

    fn validate(&self) -> Result<(), CampaignError> {
        name_ok("campaign id", &self.id)?;
        name_ok("campaign title", &self.title)?;
        let Some(digit) = faction_digit(self.faction) else {
            return err("faction must be Meridian or Veyran");
        };
        if self.missions.is_empty() {
            return err("the campaign has no missions");
        }
        if self.missions.len() > MAX_MISSIONS {
            return err(format!("more than {MAX_MISSIONS} missions"));
        }
        if self.interludes.len() > MAX_INTERLUDES {
            return err(format!("more than {MAX_INTERLUDES} interludes"));
        }
        no_doubles("start_roster", &self.start_roster)?;
        let mut seen = BTreeSet::new();
        for (i, m) in self.missions.iter().enumerate() {
            if !seen.insert(m.id.as_str()) {
                return err(format!("mission id {} appears twice", m.id));
            }
            let Some((d, n)) = parse_id(&m.id) else {
                return err(format!(
                    "mission id `{}` is not of the form F<faction>-M<nn> (for example F1-M03)",
                    m.id
                ));
            };
            if d != digit {
                return err(format!(
                    "mission {} has faction digit {d}, the campaign's faction is {digit}",
                    m.id
                ));
            }
            let want = u32::try_from(i + 1).unwrap_or(u32::MAX);
            if n != want {
                return err(format!(
                    "mission {} stands at position {want}; ids must run F{digit}-M01, M02, ... in order",
                    m.id
                ));
            }
            name_ok(&format!("mission {} title", m.id), &m.title)?;
            line_ok(&format!("mission {} place", m.id), &m.place, MAX_PLACE)?;
            line_ok(&format!("mission {} about", m.id), &m.about, MAX_ABOUT)?;
            path_ok(&format!("mission {} briefing", m.id), &m.briefing)?;
            if let Some(p) = &m.scene {
                path_ok(&format!("mission {} scene", m.id), p)?;
            }
            if let Some(p) = &m.mission {
                path_ok(&format!("mission {} mission file", m.id), p)?;
                if !p.starts_with(MISSION_DIR) {
                    return err(format!(
                        "mission {} mission file `{p}` must lie under {MISSION_DIR}",
                        m.id
                    ));
                }
            }
            no_doubles(&format!("mission {} unlocks", m.id), &m.unlocks)?;
            no_doubles(
                &format!("mission {} planned_unlocks", m.id),
                &m.planned_unlocks,
            )?;
            if let Some(k) = m.unlocks.iter().find(|k| m.planned_unlocks.contains(k)) {
                return err(format!(
                    "mission {}: `{k}` is both in unlocks and in planned_unlocks",
                    m.id
                ));
            }
        }
        for (i, it) in self.interludes.iter().enumerate() {
            name_ok(&format!("interlude {i} title"), &it.title)?;
            let target = match (&it.after, &it.before) {
                (Some(a), None) => a,
                (None, Some(b)) => b,
                _ => {
                    return err(format!(
                        "interlude `{}` must have exactly one of `after` and `before`",
                        it.title
                    ));
                }
            };
            if !self.missions.iter().any(|m| &m.id == target) {
                return err(format!(
                    "interlude `{}` refers to unknown mission {target}",
                    it.title
                ));
            }
            if let Some(s) = &it.script {
                path_ok(&format!("interlude `{}` script", it.title), s)?;
            }
        }
        Ok(())
    }

    /// Checks the campaign against the world: every kind in `start_roster` and `unlocks` exists in `defs`
    /// and is open to the campaign's faction; every briefing and interlude script exists under `root`; every
    /// mission path exists under `root` and loads as a [`MissionDef`].
    pub fn check(&self, defs: &UnitDefs, root: &Path) -> Result<(), CampaignError> {
        let known = |kind: &str, at: &str| -> Result<(), CampaignError> {
            let Some(def) = defs.unit(kind) else {
                return err(format!(
                    "{at}: unknown kind `{kind}` (not in unit_defs.ron)"
                ));
            };
            if !def.factions.contains(&self.faction) {
                return err(format!(
                    "{at}: kind `{kind}` is not open to {:?}",
                    self.faction
                ));
            }
            Ok(())
        };
        for k in &self.start_roster {
            known(k, "start_roster")?;
        }
        for m in &self.missions {
            for k in &m.unlocks {
                known(k, &format!("mission {} unlocks", m.id))?;
            }
            if !root.join(&m.briefing).is_file() {
                return err(format!(
                    "mission {}: briefing file `{}` does not exist",
                    m.id, m.briefing
                ));
            }
            if let Some(p) = &m.mission {
                let text = std::fs::read_to_string(root.join(p)).map_err(|e| {
                    CampaignError(format!(
                        "mission {}: mission file `{p}` cannot be read: {e}",
                        m.id
                    ))
                })?;
                MissionDef::from_ron(&text).map_err(|e| {
                    CampaignError(format!(
                        "mission {}: mission file `{p}` does not load: {e}",
                        m.id
                    ))
                })?;
            }
        }
        for it in &self.interludes {
            if let Some(s) = &it.script
                && !root.join(s).is_file()
            {
                return err(format!(
                    "interlude `{}`: script file `{s}` does not exist",
                    it.title
                ));
            }
        }
        Ok(())
    }
}

fn no_doubles(what: &str, list: &[String]) -> Result<(), CampaignError> {
    let mut seen = BTreeSet::new();
    for k in list {
        if k.trim().is_empty() {
            return err(format!("{what} has an empty name"));
        }
        if !seen.insert(k.as_str()) {
            return err(format!("{what} lists `{k}` twice"));
        }
    }
    Ok(())
}

/// The kinds the player may build **during** the mission at `index` (0 is the first): the start roster plus
/// the unlocks of the missions `0..=index`, sorted and without doubles (the rule of `content/units.md`:
/// "unlocks listed for a mission apply during that mission"). If one of those missions has `full_roster`,
/// every kind in `defs` that is open to the campaign's faction (neutral roles and the other faction's roles
/// are not in it). An `index` past the last mission gives the roster of the whole campaign.
pub fn roster_for(campaign: &Campaign, defs: &UnitDefs, index: usize) -> Vec<String> {
    let upto = index.saturating_add(1).min(campaign.missions.len());
    let mut roster: BTreeSet<String> = campaign.start_roster.iter().cloned().collect();
    for m in &campaign.missions[..upto] {
        roster.extend(m.unlocks.iter().cloned());
        if m.full_roster {
            roster.extend(
                defs.units()
                    .iter()
                    .filter(|u| u.factions.contains(&campaign.faction))
                    .map(|u| u.id.clone()),
            );
        }
    }
    roster.into_iter().collect()
}
