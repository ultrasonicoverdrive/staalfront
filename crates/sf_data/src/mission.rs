//! The mission file (WP10.1a): the match file of WP7.6 with the things a mission needs on top of it.
//!
//! [`MissionDef`] is the one type the game, the headless runner and the AI read a match file with (WP10.1c:
//! the old `MatchDef` is gone). It started as a **strict superset** of the match file of WP7.6: the same
//! field names with the same meaning, and every new field is `#[serde(default)]`, so every match file that
//! exists loads as a mission with the defaults and means what it meant (`tests/mission_files.rs` shows it
//! for every shipped and every frozen file). The match file keeps its place in the repo as
//! `assets/matches/*.ron` and as the command line's `--match`; only the type is gone. What a mission adds:
//!
//! * per player `goals`: when the player is defeated (`defeat`, **any** goal holding is enough) and when it
//!   has won (`victory`, **all** goals must hold); left out it is today's rule ([`Goals::default`]);
//! * `zones`: named rectangles of cells; `variables`: named integers; `teams`: scripted groups (a
//!   composition and an order list, not alliances); `triggers`: event, condition and action lists;
//! * per object an optional `name`, which a trigger can refer to;
//! * `objectives`: what the player reads that he has to do, and `roster`: what his sidebar offers (WP12.8-8). Both
//!   are for the game alone: the simulation reads neither.
//!
//! **What this module does.** It defines the types, reads them ([`MissionDef::from_ron`]) and checks every
//! reference and range ([`MissionDef::from_ron`] for what the file alone can say, [`MissionDef::check`]
//! against the unit definitions and the map). The goal model in `sf_sim::outcome` is WP10.1b, the trigger
//! runtime WP10.2, the game and the headless runner build their worlds from it since WP10.1c, the actions
//! are WP10.3. The vocabularies of [`Event`], [`Condition`], [`Action`] and [`TeamOrder`] are those of the
//! simulation (`docs/rules/triggers.md`): WP10.2e brought the parts of WP10.2, WP10.3a `Message`,
//! `RevealZone { zone, player }`, `CameraTo { zone, player }`, `Destroy` and `ForceTrigger`, and WP12.8-4 the
//! teams (`TeamDestroyed`, `TeamAlive`, `SpawnTeam`, `DisbandTeam` and the team orders, `Wait` among them).
//! Nothing in the format is without a runtime. See `docs/rules/mission.md`.
//!
//! The format has no floats: cells, ticks and counts are integers. Every list keeps the order of the
//! file (players give slots, triggers are evaluated in file order), except the goal lists, whose order
//! means nothing and which are sorted and de-duplicated on reading ([`Goals::canonical`]).

use std::collections::BTreeSet;
use std::fmt;

use serde::Deserialize;

use crate::units::{BuildingFunction, Category, Faction, UnitDefs};

/// The shipped first match, compiled in.
pub const EMBEDDED_M1: &str = include_str!("../../../assets/matches/m1.ron");

/// The shipped match against a computer opponent (WP9.1d), compiled in.
pub const EMBEDDED_M1_AI: &str = include_str!("../../../assets/matches/m1_ai.ron");

/// The most players a mission can list (the simulation's limit, `sf_sim::MAX_MATCH_PLAYERS`).
pub const MAX_PLAYERS: usize = 8;
/// The most credits a player can start with (the money rules' limit, `sf_sim::MAX_STARTING_CREDITS`).
pub const MAX_CREDITS: u64 = 1_000_000_000;

/// The longest a name (object, zone, variable, team, trigger) can be.
pub const MAX_NAME: usize = 32;
/// The most zones a mission can have.
pub const MAX_ZONES: usize = 64;
/// The most named objects a mission can have (the limit of the simulation).
pub const MAX_NAMED_OBJECTS: usize = 256;
/// The most variables a mission can have.
pub const MAX_VARIABLES: usize = 64;
/// The most teams a mission can have.
pub const MAX_TEAMS: usize = 64;
/// The most triggers a mission can have.
pub const MAX_TRIGGERS: usize = 256;
/// The most member lines a team can have.
pub const MAX_TEAM_MEMBER_LINES: usize = 32;
/// The most of one role in a team member line.
pub const MAX_TEAM_COUNT: u32 = 64;
/// The most units a team can have, all lines together (the simulation's limit).
pub const MAX_TEAM_SIZE: u32 = 256;
/// The most orders a team can have.
pub const MAX_TEAM_ORDERS: usize = 32;
/// The most events, conditions or actions a trigger can have, each.
pub const MAX_TRIGGER_PARTS: usize = 16;
/// The longest a tick count in the file can be (a time, a guard duration): 1,000,000 ticks.
pub const MAX_TICKS: u32 = 1_000_000;
/// A variable, a value written to one and a change to one lie between minus and plus this.
pub const MAX_VALUE: i32 = 1_000_000;
/// The longest a message can be, in characters.
pub const MAX_MESSAGE: usize = 200;
/// The most objectives a mission can have.
pub const MAX_OBJECTIVES: usize = 8;
/// The longest the text of an objective can be, in characters.
pub const MAX_OBJECTIVE_TEXT: usize = 120;
/// The values the variable of an objective takes: hidden, open, done, failed.
pub const OBJECTIVE_STATES: std::ops::RangeInclusive<i32> = 0..=3;

/// Why a mission file was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionError(pub String);

impl fmt::Display for MissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "mission file: {}", self.0)
    }
}

impl std::error::Error for MissionError {}

fn err<T>(message: impl Into<String>) -> Result<T, MissionError> {
    Err(MissionError(message.into()))
}

/// One object a player starts with: a structure (its footprint is anchored on `cell`, its smallest x and
/// y) or a unit (it stands in the middle of `cell`), plus an optional name.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionObject {
    /// The id of a role in `unit_defs.ron`.
    pub role: String,
    /// The cell `(x, y)`: a structure is anchored on it, a unit stands in the middle of it.
    pub cell: (u32, u32),
    /// What triggers call it. Unique in the whole file.
    #[serde(default)]
    pub name: Option<String>,
}

/// One thing a goal asks about a player. The four here are the ones the state scan of
/// `sf_sim::outcome` can answer; more may be added.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Goal {
    /// The player owns no standing structure with this building function (the default defeat rule is
    /// `NoStanding(function: Anchor)`: the construction centre).
    NoStanding {
        /// The function.
        function: BuildingFunction,
    },
    /// The player owns no standing structure of any of these roles.
    NoStandingRoles {
        /// The role ids (sorted and without doubles after reading).
        roles: Vec<String>,
    },
    /// The player owns no standing structure and no armed unit (the rule of WP7.6, replaced in WP7.7).
    NothingLeft,
    /// Every other player is defeated. A victory goal only.
    LastInMatch,
}

/// A player's goals. Left out of the file this is [`Goals::default`], today's rule.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goals {
    /// The player is defeated when **any** of these holds. Empty: it cannot be defeated by the state of
    /// the world (a trigger can still make it lose).
    #[serde(default = "default_defeat")]
    pub defeat: Vec<Goal>,
    /// The player has won when **all** of these hold. Empty: it cannot win by the state of the world
    /// (never vacuously true; a trigger can still make it win).
    #[serde(default = "default_victory")]
    pub victory: Vec<Goal>,
}

fn default_defeat() -> Vec<Goal> {
    vec![Goal::NoStanding {
        function: BuildingFunction::Anchor,
    }]
}

fn default_victory() -> Vec<Goal> {
    vec![Goal::LastInMatch]
}

impl Default for Goals {
    fn default() -> Goals {
        Goals {
            defeat: default_defeat(),
            victory: default_victory(),
        }
    }
}

impl Goals {
    /// Whether these are the default goals (the only case the simulation will not hash, WP10.1b).
    pub fn is_default(&self) -> bool {
        *self == Goals::default()
    }

    /// The goals with both lists sorted and without doubles: the order of a list means nothing, so this
    /// is the one form that is hashed and compared.
    pub fn canonical(&self) -> Goals {
        fn canon(list: &[Goal]) -> Vec<Goal> {
            let mut out: Vec<Goal> = list
                .iter()
                .map(|g| match g {
                    Goal::NoStandingRoles { roles } => {
                        let mut r = roles.clone();
                        r.sort();
                        r.dedup();
                        Goal::NoStandingRoles { roles: r }
                    }
                    other => other.clone(),
                })
                .collect();
            out.sort();
            out.dedup();
            out
        }
        Goals {
            defeat: canon(&self.defeat),
            victory: canon(&self.victory),
        }
    }

    /// **Any** defeat goal holds: the player is defeated. `holds` answers one goal for this player.
    pub fn is_defeated(&self, holds: impl FnMut(&Goal) -> bool) -> bool {
        self.defeat.iter().any(holds)
    }

    /// **All** victory goals hold, and there is at least one: the player has won.
    pub fn has_won(&self, holds: impl FnMut(&Goal) -> bool) -> bool {
        !self.victory.is_empty() && self.victory.iter().all(holds)
    }
}

/// Who plays a seat (WP9.1d). Left out of the file it is [`Controller::Standard`], which is what every
/// match file before WP9.1d meant.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Controller {
    /// The rules of the first match: the player with the id of the game's local player is the human at the
    /// keyboard, every other player is static (it builds, produces and attacks nothing).
    #[default]
    Standard,
    /// A computer opponent (`sf_ai`) with the profile `assets/ai/<profile>.ron` (the name without `.ron`,
    /// for example `normal`). The game's sim thread thinks for it before every step it is due. That the
    /// name is a plain name is checked here; that the file exists and fits the player's faction where the
    /// game reads it (`sf_game::matchplay::ais`), which names the profile in its error.
    Ai {
        /// The profile's file name under `assets/ai/`, without `.ron`.
        profile: String,
    },
}

/// One player: its faction, credits, starting objects and controller (the match file's), plus goals.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionPlayer {
    /// The player number.
    pub id: u8,
    /// Which faction the player is.
    pub faction: Faction,
    /// The credits it starts with, 0 to [`MAX_CREDITS`].
    pub credits: u64,
    /// What it starts with, in the order the objects enter the world.
    pub objects: Vec<MissionObject>,
    /// Who plays it.
    #[serde(default)]
    pub controller: Controller,
    /// When it is defeated and when it has won. Not used for a neutral player.
    #[serde(default)]
    pub goals: Goals,
    /// A neutral player (the civilians): nothing picks its things by itself and they pick nothing
    /// (`docs/rules/targeting.md`), and it takes no part in victory or defeat. Only such a player may
    /// have the faction `Neutral`.
    #[serde(default)]
    pub neutral: bool,
    /// How far in cells a unit of this player calls its allies when it is hurt
    /// (`docs/rules/targeting.md`), at most [`MAX_ALERT_ALLIES`]; 0, the default, calls nobody.
    #[serde(default)]
    pub alert_allies: u8,
}

/// The most cells [`MissionPlayer::alert_allies`] may be.
pub const MAX_ALERT_ALLIES: u8 = 32;

/// A named rectangle of cells, both corners included.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    /// Unique name.
    pub name: String,
    /// The smallest x and y.
    pub min: (u32, u32),
    /// The largest x and y.
    pub max: (u32, u32),
}

/// A named integer that triggers read and write.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variable {
    /// Unique name.
    pub name: String,
    /// The value at the start, between minus and plus [`MAX_VALUE`].
    #[serde(default)]
    pub start: i32,
}

/// One step of a team's order list. The runtime is `sf_sim::triggers::teams` (WP12.8-2).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum TeamOrder {
    /// Move to the middle of a zone.
    MoveTo {
        /// A zone.
        zone: String,
    },
    /// Move to a zone and fight what is met on the way.
    AttackMove {
        /// A zone.
        zone: String,
    },
    /// Stay and fight what comes, for this many ticks.
    Guard {
        /// 1 to [`MAX_TICKS`].
        ticks: u32,
    },
    /// Order nothing for this many ticks: the members go on with what they were doing (WP12.8-4).
    Wait {
        /// 1 to [`MAX_TICKS`].
        ticks: u32,
    },
    /// Go back to an earlier step (its index in this list, counted from 0, at most this step's own).
    Loop {
        /// The step.
        to: u32,
    },
    /// Write a variable.
    SetVariable {
        /// A variable.
        variable: String,
        /// The value.
        value: i32,
    },
}

/// A scripted group: a composition and an order list. Not an alliance: nothing here changes who is
/// hostile to whom.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Team {
    /// Unique name.
    pub name: String,
    /// The player the team belongs to.
    pub owner: u8,
    /// `(role, count)` lines, 1 to [`MAX_TEAM_COUNT`] of each, at most [`MAX_TEAM_SIZE`] together.
    pub members: Vec<(String, u32)>,
    /// What the team does, step by step.
    #[serde(default)]
    pub orders: Vec<TeamOrder>,
}

/// What a trigger waits for. The runtime is `sf_sim::triggers` (WP10.2); an event happens when its level
/// goes from false to true (`docs/rules/triggers.md`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Event {
    /// Happens at every evaluation.
    Always,
    /// This many ticks after the trigger was armed: from the start, or from the tick it last fired (a
    /// persistent `Time` fires every `ticks` ticks).
    Time {
        /// 1 to [`MAX_TICKS`].
        ticks: u32,
    },
    /// A unit of the player stands in a zone (a structure or a unit of another player does not count). The
    /// event happens when the first one steps in, and again after the zone has been empty of them.
    EnterZone {
        /// A zone.
        zone: String,
        /// Whose units count.
        player: u8,
    },
    /// A named start object is gone, by any way (killed, sold, despawned), or could not be made.
    Destroyed {
        /// An object name.
        object: String,
    },
    /// The last living member of a team fell (WP12.8-4). Never true before the team came; it happens at the
    /// end of every life of the team.
    TeamDestroyed {
        /// A team.
        team: String,
    },
    /// The player `by` notices `player` (WP12.9-3): it has had one of its units in sight for
    /// `seen_for` ticks without a break, or one of its own units was hit or killed by them. Then nothing
    /// counts for `pause` ticks. Both players are different and not neutral.
    Detected {
        /// The intruder.
        player: u8,
        /// The watcher.
        by: u8,
        /// 1 to [`MAX_TICKS`].
        seen_for: u32,
        /// 0 to [`MAX_TICKS`].
        pause: u32,
    },
    /// The player has nothing left: no standing structure and no armed unit (the rule of
    /// `Goal::NothingLeft`).
    AllDestroyed {
        /// A player.
        player: u8,
    },
    /// A player holds at least this many credits (inclusive).
    MoneyAtLeast {
        /// A player.
        player: u8,
        /// 0 to [`MAX_CREDITS`].
        credits: u64,
    },
    /// Momentary: in this tick a structure of the role was completed for the player, or a unit of it
    /// produced. Start objects do not count.
    Built {
        /// A player.
        player: u8,
        /// A role id.
        role: String,
    },
    /// A player's power is short.
    PowerShortage {
        /// A player.
        player: u8,
    },
}

/// What must also hold when a pending trigger fires.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Condition {
    /// A variable has exactly this value.
    VariableIs {
        /// A variable.
        variable: String,
        /// The value.
        value: i32,
    },
    /// A variable is at least this (inclusive).
    VariableAtLeast {
        /// A variable.
        variable: String,
        /// The value.
        value: i32,
    },
    /// A variable is at most this (inclusive).
    VariableAtMost {
        /// A variable.
        variable: String,
        /// The value.
        value: i32,
    },
    /// A named start object still stands: a structure that is complete with hit points left, a unit that
    /// is alive.
    ObjectStanding {
        /// An object name.
        object: String,
    },
    /// A team has been created and has members left.
    TeamAlive {
        /// A team.
        team: String,
    },
    /// A player has at least this many credits (inclusive).
    MoneyAtLeast {
        /// A player.
        player: u8,
        /// 0 to [`MAX_CREDITS`].
        credits: u64,
    },
}

/// What a trigger does. `Win`, `Lose`, `SetVariable` and `AddVariable` run (WP10.2); `Message`,
/// `RevealZone`, `CameraTo`, `Destroy` and `ForceTrigger` run since WP10.3a, the team actions since WP12.8-4.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Action {
    /// The player wins in this tick: every other player not yet defeated is defeated, even where the
    /// player's own victory goals do not hold.
    Win {
        /// A player.
        player: u8,
    },
    /// The player is defeated in this tick.
    Lose {
        /// A player.
        player: u8,
    },
    /// Show a text.
    Message {
        /// 1 to [`MAX_MESSAGE`] characters.
        text: String,
    },
    /// Bring a team onto the map in a zone (nothing while the team is alive or waits for room).
    SpawnTeam {
        /// A team.
        team: String,
        /// A zone.
        zone: String,
    },
    /// Disband a team: its units stay with the order they have, and nothing leads them any more.
    DisbandTeam {
        /// A team.
        team: String,
    },
    /// Write a variable.
    SetVariable {
        /// A variable.
        variable: String,
        /// The value.
        value: i32,
    },
    /// Add to a variable (the amount may be negative); the result is clamped to
    /// `-MAX_VALUE..=MAX_VALUE`, never wrapped.
    AddVariable {
        /// A variable.
        variable: String,
        /// The amount.
        amount: i32,
    },
    /// Lift the shroud over a zone for a player, for good (WP10.3a): the cells become explored and
    /// show as fog until the player's units see them.
    RevealZone {
        /// A zone.
        zone: String,
        /// Who sees it (WP10.3a: the format had no player before).
        player: u8,
    },
    /// Move the camera of a player to the middle of a zone (WP10.3a). A host effect only: the
    /// simulation records it and changes nothing.
    CameraTo {
        /// A zone.
        zone: String,
        /// Whose camera.
        player: u8,
    },
    /// Destroy a named start object.
    Destroy {
        /// An object name.
        object: String,
    },
    /// Fire another trigger.
    ForceTrigger {
        /// A trigger name.
        trigger: String,
    },
}

/// How often a trigger can fire.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Deserialize)]
pub enum Lifetime {
    /// Once; then it is gone.
    Once,
    /// Again after every new false-to-true edge of one of its events (the trigger is re-armed by it;
    /// an event that stays true does not fire it every tick).
    Persistent,
}

/// event, condition, action. It fires when **any** listed event happens and **all** conditions hold.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    /// Unique name.
    pub name: String,
    /// Once or persistent.
    pub lifetime: Lifetime,
    /// At least one.
    pub events: Vec<Event>,
    /// Possibly none.
    #[serde(default)]
    pub conditions: Vec<Condition>,
    /// At least one.
    pub actions: Vec<Action>,
}

/// An objective as the player reads it (WP12.8-8). Its state is a variable that the triggers write, so a save, a load
/// and a replay carry it like every other: 0 hidden, 1 open, 2 done, 3 failed.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Objective {
    /// Unique id.
    pub id: String,
    /// 1 to [`MAX_OBJECTIVE_TEXT`] characters.
    pub text: String,
    /// The variable with its state.
    pub variable: String,
}

/// The credits of one player at one level: 0 Easy, 1 Normal, 2 Hard.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelCredits {
    pub level: u8,
    pub player: u8,
    pub credits: u64,
}

/// The trigger variable that holds the level of a campaign mission (WP12.8-9, `docs/rules/mission.md`). Its start
/// value in the file is 1 (Normal); a mission that has it declares it **last** and never writes it.
pub const DIFFICULTY_VARIABLE: &str = "difficulty";

/// The file as written.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionDef {
    /// A short name for the console and the window.
    pub name: String,
    /// The map: the name of a directory under `assets/maps`.
    pub map: String,
    /// The world seed.
    pub seed: u64,
    /// The players, in the order their objects are made.
    pub players: Vec<MissionPlayer>,
    /// Named rectangles.
    #[serde(default)]
    pub zones: Vec<Zone>,
    /// The zones that are cover (WP12.9-7, `docs/rules/targeting.md`): a unit with the flag `stealth_in_cover`
    /// that stands still in one of them is unseen by other players. None by default: nobody hides.
    #[serde(default)]
    pub cover: Vec<String>,
    /// Named integers.
    #[serde(default)]
    pub variables: Vec<Variable>,
    /// Scripted groups.
    #[serde(default)]
    pub teams: Vec<Team>,
    /// Event, condition, action, in the order they are evaluated.
    #[serde(default)]
    pub triggers: Vec<Trigger>,
    /// A props file in the map's directory (`crate::props::PropsFile`), e.g. `"props.ron"`; none by default.
    /// Nothing reads it yet (WP11.14b).
    #[serde(default)]
    pub props: Option<String>,
    /// The light of the world (WP11.11b): a preset name of `assets/config/light_look.ron`. Presentation
    /// only: the simulation never reads it and no checksum depends on it. Left out, the game uses the
    /// file's `active` preset. The name is checked against that file where the game reads it
    /// (`sf_data::light_look::LightLook::for_mission`), not here.
    #[serde(default)]
    pub light: Option<String>,
    /// What the player has to do, in the order of the panel. Presentation only: the simulation knows the
    /// variables and not the objectives.
    #[serde(default)]
    pub objectives: Vec<Objective>,
    /// The roles the sidebar of the player at the keyboard offers; empty = everything its faction has.
    /// Presentation only: no rule of the simulation reads it.
    #[serde(default)]
    pub roster: Vec<String>,
    /// The start credits that a level of the mission changes (WP12.8-9, `docs/rules/mission.md`); the game reads
    /// them through `sf_bridge::with_difficulty`.
    #[serde(default)]
    pub level_credits: Vec<LevelCredits>,
}

/// The names a reference can point at.
struct Names<'a> {
    players: BTreeSet<u8>,
    zones: BTreeSet<&'a str>,
    variables: BTreeSet<&'a str>,
    teams: BTreeSet<&'a str>,
    objects: BTreeSet<&'a str>,
    triggers: BTreeSet<&'a str>,
}

impl Names<'_> {
    fn player(&self, at: &str, field: &str, id: u8) -> Result<(), MissionError> {
        if self.players.contains(&id) {
            Ok(())
        } else {
            err(format!("{at}: {field} {id} is not a listed player"))
        }
    }
    fn zone(&self, at: &str, name: &str) -> Result<(), MissionError> {
        reference(at, "zone", name, &self.zones, "zones")
    }
    fn variable(&self, at: &str, name: &str) -> Result<(), MissionError> {
        reference(at, "variable", name, &self.variables, "variables")
    }
    fn team(&self, at: &str, name: &str) -> Result<(), MissionError> {
        reference(at, "team", name, &self.teams, "teams")
    }
    fn object(&self, at: &str, name: &str) -> Result<(), MissionError> {
        reference(at, "object", name, &self.objects, "named objects")
    }
    fn trigger(&self, at: &str, name: &str) -> Result<(), MissionError> {
        reference(at, "trigger", name, &self.triggers, "triggers")
    }
}

fn reference(
    at: &str,
    field: &str,
    name: &str,
    set: &BTreeSet<&str>,
    what: &str,
) -> Result<(), MissionError> {
    if set.contains(name) {
        Ok(())
    } else {
        err(format!("{at}: {field} \"{name}\" is not among the {what}"))
    }
}

/// A name of lower-case letters, digits and '_', 1 to [`MAX_NAME`] long.
fn check_name(at: &str, field: &str, name: &str) -> Result<(), MissionError> {
    if name.is_empty()
        || name.len() > MAX_NAME
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return err(format!(
            "{at}: {field} \"{name}\" must be 1 to {MAX_NAME} lower-case letters, digits or '_'"
        ));
    }
    Ok(())
}

fn unique<'a>(
    set: &mut BTreeSet<&'a str>,
    at: &str,
    field: &str,
    name: &'a str,
) -> Result<(), MissionError> {
    check_name(at, field, name)?;
    if !set.insert(name) {
        return err(format!("{at}: {field} \"{name}\" is used twice"));
    }
    Ok(())
}

fn in_range(at: &str, field: &str, value: i64, lo: i64, hi: i64) -> Result<(), MissionError> {
    if (lo..=hi).contains(&value) {
        Ok(())
    } else {
        err(format!("{at}: {field} {value} is outside {lo} to {hi}"))
    }
}

fn credits_in_range(at: &str, credits: u64) -> Result<(), MissionError> {
    if credits <= MAX_CREDITS {
        Ok(())
    } else {
        err(format!(
            "{at}: credits {credits} is above the limit of {MAX_CREDITS}"
        ))
    }
}

fn value_in_range(at: &str, field: &str, v: i32) -> Result<(), MissionError> {
    in_range(at, field, v.into(), -i64::from(MAX_VALUE), MAX_VALUE.into())
}

impl MissionDef {
    /// Reads a mission file and checks everything the file can say by itself: the shape, the players, every
    /// name, every reference (zone, object, team, variable, trigger, player) and every range. The goal
    /// lists are put in canonical form. The error names the field. What needs the unit definitions or the
    /// map (roles, cells on the map) is [`MissionDef::check`].
    pub fn from_ron(text: &str) -> Result<MissionDef, MissionError> {
        let mut def: MissionDef = ron::from_str(text).map_err(|e| MissionError(e.to_string()))?;
        def.validate()?;
        for p in &mut def.players {
            p.goals = p.goals.canonical();
        }
        Ok(def)
    }

    /// The shipped first match (`assets/matches/m1.ron`), compiled in. Panics if the shipped file is wrong
    /// (a test reads it).
    pub fn embedded() -> MissionDef {
        MissionDef::from_ron(EMBEDDED_M1).unwrap_or_else(|e| panic!("assets/matches/m1.ron: {e}"))
    }

    /// The shipped match against a computer opponent (WP9.1d, `assets/matches/m1_ai.ron`), compiled in.
    pub fn embedded_ai() -> MissionDef {
        MissionDef::from_ron(EMBEDDED_M1_AI)
            .unwrap_or_else(|e| panic!("assets/matches/m1_ai.ron: {e}"))
    }

    fn validate(&self) -> Result<(), MissionError> {
        // The part a match file has too.
        if self.name.trim().is_empty() {
            return err("name must not be empty");
        }
        crate::map::check_file_name("map", &self.map).map_err(|e| MissionError(e.to_string()))?;
        if self.map.contains('/') {
            return err(format!(
                "map \"{}\" must be the name of one map directory, without '/'",
                self.map
            ));
        }
        if let Some(props) = &self.props {
            crate::map::check_file_name("props", props).map_err(|e| MissionError(e.to_string()))?;
            if props.contains('/') || !props.ends_with(".ron") {
                return err(format!(
                    "props \"{props}\" must be a file name ending in .ron inside the map directory, without '/'"
                ));
            }
        }
        if let Some(light) = &self.light {
            check_name("mission", "light", light)?;
            // A misspelt light fails when the file is loaded, not with a note at the start of the game.
            crate::light_look::LightLook::embedded()
                .for_mission(Some(light))
                .map_err(|e| MissionError(format!("mission: {e}")))?;
        }
        if !(2..=MAX_PLAYERS).contains(&self.players.len()) {
            return err(format!(
                "{} players listed, a mission has 2 to {MAX_PLAYERS}",
                self.players.len()
            ));
        }
        let mut names = Names {
            players: BTreeSet::new(),
            zones: BTreeSet::new(),
            variables: BTreeSet::new(),
            teams: BTreeSet::new(),
            objects: BTreeSet::new(),
            triggers: BTreeSet::new(),
        };
        for p in &self.players {
            let at = format!("player {}", p.id);
            if !names.players.insert(p.id) {
                return err(format!("{at}: player {} is listed twice", p.id));
            }
            if p.alert_allies > MAX_ALERT_ALLIES {
                return err(format!(
                    "{at}: alert_allies {} is over {MAX_ALERT_ALLIES}",
                    p.alert_allies
                ));
            }
            if p.faction == Faction::Neutral && !p.neutral {
                return err(format!(
                    "{at}: the faction cannot be Neutral unless the player is neutral"
                ));
            }
            if p.neutral && p.controller != Controller::Standard {
                return err(format!(
                    "{at}: a neutral player cannot have the controller {:?} (nobody plays it)",
                    p.controller
                ));
            }
            if p.credits > MAX_CREDITS {
                return err(format!(
                    "{at}: {} credits is above the limit of {MAX_CREDITS}",
                    p.credits
                ));
            }
            if p.objects.is_empty() {
                return err(format!("{at}: starts with nothing"));
            }
            if let Controller::Ai { profile } = &p.controller
                && (profile.is_empty()
                    || !profile
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
            {
                return err(format!(
                    "{at}: ai profile \"{profile}\" must be a name of lower-case letters, digits and '_' \
                     (the file assets/ai/<name>.ron), like \"normal\""
                ));
            }
            for (i, o) in p.objects.iter().enumerate() {
                if let Some(n) = &o.name {
                    unique(
                        &mut names.objects,
                        &format!("{at} object {i} ({})", o.role),
                        "name",
                        n,
                    )?;
                }
            }
            check_goals(&p.goals, &at)?;
        }
        if self.players.iter().filter(|p| !p.neutral).count() < 2 {
            return err("fewer than 2 players that are not neutral: there is no match");
        }
        if names.objects.len() > MAX_NAMED_OBJECTS {
            return err(format!(
                "{} named objects, at most {MAX_NAMED_OBJECTS}",
                names.objects.len()
            ));
        }
        // Names of the new lists, before anything refers to them.
        let sizes = [
            ("zones", self.zones.len(), MAX_ZONES),
            ("variables", self.variables.len(), MAX_VARIABLES),
            ("teams", self.teams.len(), MAX_TEAMS),
            ("triggers", self.triggers.len(), MAX_TRIGGERS),
            ("objectives", self.objectives.len(), MAX_OBJECTIVES),
        ];
        for (field, n, max) in sizes {
            if n > max {
                return err(format!("{field} has {n} entries, at most {max}"));
            }
        }
        for (i, z) in self.zones.iter().enumerate() {
            let at = format!("zones[{i}]");
            unique(&mut names.zones, &at, "name", &z.name)?;
            if z.min.0 > z.max.0 || z.min.1 > z.max.1 {
                return err(format!(
                    "{at} \"{}\": min {:?} must not be above max {:?} in x or y",
                    z.name, z.min, z.max
                ));
            }
        }
        let mut cover = BTreeSet::new();
        for (i, name) in self.cover.iter().enumerate() {
            names.zone(&format!("cover[{i}]"), name)?;
            if !cover.insert(name.as_str()) {
                return err(format!("cover[{i}]: zone \"{name}\" is listed twice"));
            }
        }
        for (i, v) in self.variables.iter().enumerate() {
            let at = format!("variables[{i}]");
            unique(&mut names.variables, &at, "name", &v.name)?;
            value_in_range(&at, "start", v.start)?;
        }
        for (i, t) in self.teams.iter().enumerate() {
            unique(&mut names.teams, &format!("teams[{i}]"), "name", &t.name)?;
        }
        for (i, t) in self.triggers.iter().enumerate() {
            unique(
                &mut names.triggers,
                &format!("triggers[{i}]"),
                "name",
                &t.name,
            )?;
        }
        // The references.
        let neutral = |id: u8| self.players.iter().any(|p| p.id == id && p.neutral);
        for (i, t) in self.teams.iter().enumerate() {
            let at = format!("teams[{i}] \"{}\"", t.name);
            check_team(&at, t, &names)?;
            if neutral(t.owner) {
                return err(format!("{at}: owner: player {} is neutral", t.owner));
            }
        }
        for (i, t) in self.triggers.iter().enumerate() {
            let at = format!("triggers[{i}] \"{}\"", t.name);
            check_trigger(&at, t, &names)?;
            for e in &t.events {
                if let Event::Detected { player, by, .. } = e
                    && let Some(p) = [*player, *by].into_iter().find(|&p| neutral(p))
                {
                    return err(format!("{at}: player {p} is neutral, it is not detected"));
                }
            }
            for a in &t.actions {
                if let Action::Win { player } | Action::Lose { player } = a
                    && neutral(*player)
                {
                    return err(format!(
                        "{at}: player {player} is neutral, it neither wins nor loses"
                    ));
                }
            }
        }
        self.check_objectives(&names)?;
        self.check_levels(&names)?;
        let mut roles = BTreeSet::new();
        for (i, role) in self.roster.iter().enumerate() {
            unique(&mut roles, &format!("roster[{i}]"), "role", role)?;
        }
        Ok(())
    }

    /// `level_credits` changes Easy (0) or Hard (2) of a listed player, once each, within the limit; the level
    /// variable is the last one, starts at 1 and is written by nothing.
    fn check_levels(&self, names: &Names) -> Result<(), MissionError> {
        let mut seen = BTreeSet::new();
        for (i, c) in self.level_credits.iter().enumerate() {
            let at = format!("level_credits[{i}]");
            if c.level != 0 && c.level != 2 {
                return err(format!(
                    "{at}: level {} must be 0 (Easy) or 2 (Hard); Normal is the player's own credits",
                    c.level
                ));
            }
            names.player(&at, "player", c.player)?;
            if !seen.insert((c.level, c.player)) {
                return err(format!(
                    "{at}: level {} of player {} is listed twice",
                    c.level, c.player
                ));
            }
            credits_in_range(&at, c.credits)?;
        }
        for (i, v) in self.variables.iter().enumerate() {
            if v.name != DIFFICULTY_VARIABLE {
                continue;
            }
            if i + 1 != self.variables.len() {
                return err(format!(
                    "variables[{i}]: \"{DIFFICULTY_VARIABLE}\" must be the last variable"
                ));
            }
            if v.start != 1 {
                return err(format!(
                    "variables[{i}]: \"{DIFFICULTY_VARIABLE}\" must start at 1 (Normal)"
                ));
            }
        }
        let written = |at: String, variable: &str| {
            if variable == DIFFICULTY_VARIABLE {
                return err(format!(
                    "{at}: \"{DIFFICULTY_VARIABLE}\" is the level, nothing writes it"
                ));
            }
            Ok(())
        };
        for t in &self.teams {
            for o in &t.orders {
                if let TeamOrder::SetVariable { variable, .. } = o {
                    written(format!("team \"{}\"", t.name), variable)?;
                }
            }
        }
        for t in &self.triggers {
            for a in &t.actions {
                if let Action::SetVariable { variable, .. } | Action::AddVariable { variable, .. } =
                    a
                {
                    written(format!("trigger \"{}\"", t.name), variable)?;
                }
            }
        }
        Ok(())
    }

    /// The objectives, and that nothing writes a value into the variable of one that is no state.
    fn check_objectives(&self, names: &Names) -> Result<(), MissionError> {
        let mut ids = BTreeSet::new();
        let mut states = BTreeSet::new();
        for (i, o) in self.objectives.iter().enumerate() {
            unique(&mut ids, &format!("objectives[{i}]"), "id", &o.id)?;
            let at = format!("objectives[{i}] \"{}\"", o.id);
            if o.text.trim().is_empty() {
                return err(format!("{at}: text must not be empty"));
            }
            let length = o.text.chars().count() as i64;
            in_range(&at, "text length", length, 1, MAX_OBJECTIVE_TEXT as i64)?;
            names.variable(&at, &o.variable)?;
            states.insert(o.variable.as_str());
        }
        let state = |at: String, variable: &str, value: i32| {
            if states.contains(variable) && !OBJECTIVE_STATES.contains(&value) {
                return err(format!(
                    "{at}: {value} is no state of the objective of \"{variable}\" \
                     (0 hidden, 1 open, 2 done, 3 failed)"
                ));
            }
            Ok(())
        };
        for v in &self.variables {
            state(format!("variable \"{}\"", v.name), &v.name, v.start)?;
        }
        for t in &self.teams {
            for o in &t.orders {
                if let TeamOrder::SetVariable { variable, value } = o {
                    state(format!("team \"{}\"", t.name), variable, *value)?;
                }
            }
        }
        for t in &self.triggers {
            let at = format!("trigger \"{}\"", t.name);
            for a in &t.actions {
                match a {
                    Action::SetVariable { variable, value } => state(at.clone(), variable, *value)?,
                    Action::AddVariable { variable, .. } if states.contains(variable.as_str()) => {
                        return err(format!(
                            "{at}: AddVariable on \"{variable}\", the state of an objective: use SetVariable"
                        ));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// Checks the mission against the unit definitions and the size of its map (in cells): what
    /// the match file of WP7.6 checked of the objects (the role exists, is a structure, infantry or a
    /// vehicle, is open to the faction (a structure open to Neutral is open to every
    /// player, WP12.9-1), lies on the map, structures do not overlap), the roles of
    /// goals, team members and `Built` events, the zones lie on the map, and every player starts with
    /// what its own defeat goals ask for: a player whose defeat goal is `NoStanding` of a function or of
    /// roles must start with a structure of it (it would be defeated before it began); with the default
    /// goals that is the construction centre of the match file.
    pub fn check(&self, defs: &UnitDefs, map_cells: (u32, u32)) -> Result<(), MissionError> {
        let mut taken = BTreeSet::new();
        for p in &self.players {
            let mut started_functions = BTreeSet::new();
            let mut started_roles = BTreeSet::new();
            for (i, o) in p.objects.iter().enumerate() {
                let at = format!("player {} object {i} ({})", p.id, o.role);
                let Some(def) = defs.unit(&o.role) else {
                    return err(format!("{at}: no such role in unit_defs.ron"));
                };
                // WP12.9-1: a neutral STRUCTURE (a transmitter) may be the property of any player, so
                // that the other side can destroy it. Neutral units stay refused.
                let neutral_structure =
                    def.category == Category::Structure && def.factions.contains(&Faction::Neutral);
                if !def.factions.contains(&p.faction) && !neutral_structure {
                    return err(format!(
                        "{at}: the role is not open to the faction {:?}",
                        p.faction
                    ));
                }
                let (w, h) = match def.category {
                    Category::Structure => defs
                        .sim_unit(def.kind)
                        .and_then(|u| u.footprint)
                        .ok_or_else(|| {
                            MissionError(format!("{at}: a structure without a footprint"))
                        })?,
                    Category::Infantry | Category::Vehicle => (1, 1),
                    Category::Vessel | Category::Object => {
                        return err(format!(
                            "{at}: only structures, infantry and vehicles can start a mission"
                        ));
                    }
                };
                if def.category == Category::Structure {
                    started_roles.insert(o.role.as_str());
                    if let Some(b) = &def.building {
                        started_functions.insert(b.function);
                    }
                }
                let ends = (
                    o.cell.0.checked_add(u32::from(w)),
                    o.cell.1.checked_add(u32::from(h)),
                );
                let (x1, y1) = match ends {
                    (Some(x1), Some(y1)) if x1 <= map_cells.0 && y1 <= map_cells.1 => (x1, y1),
                    _ => {
                        return err(format!(
                            "{at}: cell {:?} with its footprint lies outside the {}x{} map",
                            o.cell, map_cells.0, map_cells.1
                        ));
                    }
                };
                if def.category == Category::Structure {
                    for y in o.cell.1..y1 {
                        for x in o.cell.0..x1 {
                            if !taken.insert((x, y)) {
                                return err(format!(
                                    "{at}: overlaps another structure on cell ({x}, {y})"
                                ));
                            }
                        }
                    }
                }
            }
            // A neutral player's goals are not used.
            if p.neutral {
                continue;
            }
            for g in p.goals.defeat.iter().chain(&p.goals.victory) {
                if let Goal::NoStandingRoles { roles } = g {
                    for r in roles {
                        match defs.unit(r) {
                            Some(d) if d.category == Category::Structure => {}
                            Some(_) => {
                                return err(format!(
                                    "player {} goals: role \"{r}\" is not a structure",
                                    p.id
                                ));
                            }
                            None => {
                                return err(format!(
                                    "player {} goals: role \"{r}\" is not in unit_defs.ron",
                                    p.id
                                ));
                            }
                        }
                    }
                }
            }
            for g in &p.goals.defeat {
                match g {
                    Goal::NoStanding { function } if !started_functions.contains(function) => {
                        return err(format!(
                            "player {} starts without a structure of the function {function:?}, \
                             which its defeat goal NoStanding asks for: it would be defeated before it began \
                             (the default goals ask for a construction center)",
                            p.id
                        ));
                    }
                    Goal::NoStandingRoles { roles }
                        if !roles.iter().any(|r| started_roles.contains(r.as_str())) =>
                    {
                        return err(format!(
                            "player {} starts without a structure of any of the roles {roles:?}, \
                             which its defeat goal NoStandingRoles asks for: it would be defeated before it began",
                            p.id
                        ));
                    }
                    _ => {}
                }
            }
            // WP10.1b: a victory goal NoStanding* asks about the player's OWN structures; one that
            // already holds at the start would let the player win at the first check.
            for g in &p.goals.victory {
                match g {
                    Goal::NoStanding { function } if !started_functions.contains(function) => {
                        return err(format!(
                            "player {} starts without a structure of the function {function:?}, so its \
                             victory goal NoStanding already holds at the start (it asks about the \
                             player's own structures): it would win at once",
                            p.id
                        ));
                    }
                    Goal::NoStandingRoles { roles }
                        if !roles.iter().any(|r| started_roles.contains(r.as_str())) =>
                    {
                        return err(format!(
                            "player {} starts without a structure of any of the roles {roles:?}, so its \
                             victory goal NoStandingRoles already holds at the start (it asks about the \
                             player's own structures): it would win at once",
                            p.id
                        ));
                    }
                    _ => {}
                }
            }
        }
        for (i, z) in self.zones.iter().enumerate() {
            if z.max.0 >= map_cells.0 || z.max.1 >= map_cells.1 {
                return err(format!(
                    "zones[{i}] \"{}\": max {:?} lies outside the {}x{} map",
                    z.name, z.max, map_cells.0, map_cells.1
                ));
            }
        }
        for (i, t) in self.teams.iter().enumerate() {
            let faction = self
                .players
                .iter()
                .find(|p| p.id == t.owner)
                .map_or(Faction::Neutral, |p| p.faction);
            for (m, (role, _)) in t.members.iter().enumerate() {
                let at = format!("teams[{i}] \"{}\" members[{m}]", t.name);
                let Some(d) = defs.unit(role) else {
                    return err(format!("{at}: role \"{role}\" is not in unit_defs.ron"));
                };
                if !matches!(d.category, Category::Infantry | Category::Vehicle) {
                    return err(format!(
                        "{at}: role \"{role}\" is not infantry or a vehicle"
                    ));
                }
                if !d.factions.contains(&faction) {
                    return err(format!(
                        "{at}: role \"{role}\" is not open to the faction {faction:?}"
                    ));
                }
            }
        }
        for (i, t) in self.triggers.iter().enumerate() {
            for (e, ev) in t.events.iter().enumerate() {
                if let Event::Built { role, .. } = ev
                    && defs.unit(role).is_none()
                {
                    return err(format!(
                        "triggers[{i}] \"{}\" events[{e}]: role \"{role}\" is not in unit_defs.ron",
                        t.name
                    ));
                }
            }
        }
        for (i, role) in self.roster.iter().enumerate() {
            let at = format!("roster[{i}]: role \"{role}\"");
            let Some(d) = defs.unit(role) else {
                return err(format!("{at} is not in unit_defs.ron"));
            };
            if d.cost.is_none() || d.category == Category::Object {
                return err(format!("{at} is nothing a player can build"));
            }
        }
        Ok(())
    }
}

fn check_goals(goals: &Goals, at: &str) -> Result<(), MissionError> {
    if goals.defeat.contains(&Goal::LastInMatch) {
        return err(format!(
            "{at}: goals.defeat: LastInMatch is a victory goal (it would defeat the winner)"
        ));
    }
    for (side, list) in [("defeat", &goals.defeat), ("victory", &goals.victory)] {
        for g in list {
            if let Goal::NoStandingRoles { roles } = g {
                if roles.is_empty() {
                    return err(format!("{at}: goals.{side}: NoStandingRoles needs roles"));
                }
                for r in roles {
                    check_name(&format!("{at}: goals.{side}"), "role", r)?;
                }
            }
        }
    }
    Ok(())
}

fn check_team(at: &str, t: &Team, names: &Names) -> Result<(), MissionError> {
    names.player(at, "owner", t.owner)?;
    if t.members.is_empty() || t.members.len() > MAX_TEAM_MEMBER_LINES {
        return err(format!(
            "{at}: members has {} lines, a team has 1 to {MAX_TEAM_MEMBER_LINES}",
            t.members.len()
        ));
    }
    for (m, (role, count)) in t.members.iter().enumerate() {
        let at = format!("{at} members[{m}]");
        check_name(&at, "role", role)?;
        in_range(&at, "count", (*count).into(), 1, MAX_TEAM_COUNT.into())?;
    }
    // At most 32 lines of at most 64 here, so the sum fits.
    let size: u32 = t.members.iter().map(|(_, count)| count).sum();
    if size > MAX_TEAM_SIZE {
        return err(format!(
            "{at}: members has {size} units in all, a team has at most {MAX_TEAM_SIZE}"
        ));
    }
    if t.orders.len() > MAX_TEAM_ORDERS {
        return err(format!(
            "{at}: orders has {} steps, at most {MAX_TEAM_ORDERS}",
            t.orders.len()
        ));
    }
    for (s, o) in t.orders.iter().enumerate() {
        let at = format!("{at} orders[{s}]");
        match o {
            TeamOrder::MoveTo { zone } | TeamOrder::AttackMove { zone } => names.zone(&at, zone)?,
            TeamOrder::Guard { ticks } | TeamOrder::Wait { ticks } => {
                in_range(&at, "ticks", (*ticks).into(), 1, MAX_TICKS.into())?;
            }
            TeamOrder::Loop { to } => in_range(&at, "to", (*to).into(), 0, s as i64)?,
            TeamOrder::SetVariable { variable, value } => {
                names.variable(&at, variable)?;
                value_in_range(&at, "value", *value)?;
            }
        }
    }
    Ok(())
}

fn check_trigger(at: &str, t: &Trigger, names: &Names) -> Result<(), MissionError> {
    for (field, n, min) in [
        ("events", t.events.len(), 1),
        ("conditions", t.conditions.len(), 0),
        ("actions", t.actions.len(), 1),
    ] {
        if n < min || n > MAX_TRIGGER_PARTS {
            return err(format!(
                "{at}: {field} has {n} entries, a trigger has {min} to {MAX_TRIGGER_PARTS}"
            ));
        }
    }
    for (i, e) in t.events.iter().enumerate() {
        let at = format!("{at} events[{i}]");
        match e {
            Event::Always => {}
            Event::Time { ticks } => in_range(&at, "ticks", (*ticks).into(), 1, MAX_TICKS.into())?,
            Event::EnterZone { zone, player } => {
                names.zone(&at, zone)?;
                names.player(&at, "player", *player)?;
            }
            Event::Destroyed { object } => names.object(&at, object)?,
            Event::TeamDestroyed { team } => names.team(&at, team)?,
            Event::Detected {
                player,
                by,
                seen_for,
                pause,
            } => {
                names.player(&at, "player", *player)?;
                names.player(&at, "by", *by)?;
                if player == by {
                    return err(format!("{at}: by: player {by} watches itself"));
                }
                in_range(&at, "seen_for", (*seen_for).into(), 1, MAX_TICKS.into())?;
                in_range(&at, "pause", (*pause).into(), 0, MAX_TICKS.into())?;
            }
            Event::AllDestroyed { player } | Event::PowerShortage { player } => {
                names.player(&at, "player", *player)?;
            }
            Event::MoneyAtLeast { player, credits } => {
                names.player(&at, "player", *player)?;
                credits_in_range(&at, *credits)?;
            }
            Event::Built { player, role } => {
                names.player(&at, "player", *player)?;
                check_name(&at, "role", role)?;
            }
        }
    }
    for (i, c) in t.conditions.iter().enumerate() {
        let at = format!("{at} conditions[{i}]");
        match c {
            Condition::VariableIs { variable, value }
            | Condition::VariableAtLeast { variable, value }
            | Condition::VariableAtMost { variable, value } => {
                names.variable(&at, variable)?;
                value_in_range(&at, "value", *value)?;
            }
            Condition::ObjectStanding { object } => names.object(&at, object)?,
            Condition::TeamAlive { team } => names.team(&at, team)?,
            Condition::MoneyAtLeast { player, credits } => {
                names.player(&at, "player", *player)?;
                credits_in_range(&at, *credits)?;
            }
        }
    }
    for (i, a) in t.actions.iter().enumerate() {
        let at = format!("{at} actions[{i}]");
        match a {
            Action::Win { player } | Action::Lose { player } => {
                names.player(&at, "player", *player)?;
            }
            Action::Message { text } => in_range(
                &at,
                "text length",
                text.chars().count() as i64,
                1,
                MAX_MESSAGE as i64,
            )?,
            Action::SpawnTeam { team, zone } => {
                names.team(&at, team)?;
                names.zone(&at, zone)?;
            }
            Action::DisbandTeam { team } => names.team(&at, team)?,
            Action::SetVariable { variable, value } => {
                names.variable(&at, variable)?;
                value_in_range(&at, "value", *value)?;
            }
            Action::AddVariable { variable, amount } => {
                names.variable(&at, variable)?;
                value_in_range(&at, "amount", *amount)?;
            }
            Action::RevealZone { zone, player } | Action::CameraTo { zone, player } => {
                names.zone(&at, zone)?;
                names.player(&at, "player", *player)?;
            }
            Action::Destroy { object } => names.object(&at, object)?,
            Action::ForceTrigger { trigger } => names.trigger(&at, trigger)?,
        }
    }
    Ok(())
}
