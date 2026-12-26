//! Mission triggers (WP10.2a, `docs/rules/triggers.md`): the core of the runtime.
//!
//! A world given trigger rules ([`World::with_triggers`]) runs one stage per step,
//! [`World::run_triggers`], after the dead have been removed (`reap`) and before the outcome is
//! decided (`evaluate_match`). The rules are compiled: no strings, only indices and [`PlayerId`]s,
//! each index and range re-checked by [`TriggerRules::new`], so the simulation does not trust whoever
//! compiled them. Players are not checked: an unknown player has 0 credits and full power.
//!
//! **The firing rule.** Every trigger has events, conditions and actions. At each evaluation every
//! event has a *level* (true or false). An event *happens* when its level goes from false to true;
//! all levels start false, so an event that is true from the start happens at the first evaluation.
//! [`Event::Always`] happens at every evaluation. An event that happened sets the trigger *pending*
//! (the latch). A pending trigger *fires* at the first evaluation where all its conditions hold:
//! its actions run in order, `fired` goes up by one (saturating), `pending` is cleared and `since`
//! becomes the tick. A [`Lifetime::Once`] trigger is then done for good; a
//! [`Lifetime::Persistent`] one needs a new false-to-true edge before it fires again.
//! [`Event::Time`] counts from `since`, so a persistent `Time(600)` fires every 600 ticks.
//!
//! **Order.** Triggers are evaluated in file order, in one pass, with no fixpoint: a later trigger
//! sees the variable writes of an earlier one in the same tick, an earlier one sees them in the next
//! tick. The world-state events read things no action of WP10.2a changes (money, power), so reading
//! them during the pass is the same as sampling them at its start.
//!
//! **World events (WP10.2b).** `EnterZone` (a unit of the player stands in a zone: a rectangle of
//! cells), `Destroyed` (a named object is gone), `AllDestroyed` (the player has nothing left, the
//! rule of `Goal::NothingLeft`) and `Built` (a structure completed or a unit produced in this tick,
//! momentary) read the world, and so does the condition `ObjectStanding`. A named object is bound
//! once, in the first step, to the entity the start commands made (`World::bind_trigger_objects`);
//! one that could not be bound counts as destroyed ([`World::unbound_objects`]). Zone occupancy is
//! not state: it is recomputed from the positions each tick, only for the zones an armed trigger
//! watches.
//!
//! **Verdicts (WP10.2d).** `Win(p)` and `Lose(p)` do not touch the world: the stage collects them in
//! file order and hands them to the outcome ([`crate::outcome`]) at its end; `evaluate_match` runs
//! right after in the same step and decides on them with the goal checks. The list lives within one
//! step only (it is scratch of the outcome, emptied by every check), so it is not hashed or saved.
//!
//! **Teams (WP12.8-2).** `SpawnTeam` and `DisbandTeam`, the event `TeamDestroyed` and the condition
//! `TeamAlive` are about the teams of the rules ([`teams`]): groups of units with a list of orders, which
//! they carry out after the pass.
//!
//! **When.** Not before the match has begun ([`World::match_begun`]) and not after its result is
//! decided; in a world without match rules from the first tick on.
//!
//! **Determinism.** Integers only, vectors in file order, no maps. A world without trigger rules
//! pays one test of an `Option` per step and hashes as before (section `t` is written only when the
//! world has trigger rules).

use sf_math::hash::Fnv1a64;
use sf_math::{Fx, Vec2};

use crate::checksum::len64;
use crate::ids::{EntityId, Kind, PlayerId, Tick};
use crate::outcome::Ruling;
use crate::terrain::{Cell, NO_CELL};
use crate::world::{ConfigError, MAX_MAP_SIDE, World};

mod detect;
pub mod teams;

pub(crate) use detect::DetectState;

pub use teams::{Team, TeamOrder, TeamView};
use teams::{TeamAction, TeamState};

/// The most triggers a world can have.
pub const MAX_TRIGGERS: usize = 256;
/// The most events one trigger can have (one bit each in `levels`).
pub const MAX_EVENTS: usize = 16;
/// The most conditions one trigger can have.
pub const MAX_CONDITIONS: usize = 16;
/// The most actions one trigger can have.
pub const MAX_ACTIONS: usize = 16;
/// The most variables a world can have.
pub const MAX_VARIABLES: usize = 256;
/// The most zones a world can have (one bit each in the watch of a tick).
pub const MAX_ZONES: usize = 64;
/// The most named objects a world can have.
pub const MAX_OBJECTS: usize = 256;
/// The bound of a variable, both ways: a value stays within `-MAX_VALUE..=MAX_VALUE`.
/// [`Action::AddVariable`] clamps to it and never wraps.
pub const MAX_VALUE: i32 = 1_000_000;

/// Written first into the hash of the section; bump when the layout changes.
const SECTION_TAG: &[u8] = b"sf_sim/triggers/v1";

/// How often a trigger may fire.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Lifetime {
    /// Fires once, then never again.
    Once,
    /// Fires again after every new false-to-true edge of one of its events.
    Persistent,
}

/// Something that makes a trigger pending when it happens (a false-to-true edge of its level).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Event {
    /// Happens at every evaluation.
    Always,
    /// True once at least this many ticks have passed since the trigger was armed (tick 0, or the
    /// tick it last fired): `tick - since >= ticks`.
    Time(u32),
    /// True while the player holds at least this many credits ([`World::credits`]).
    MoneyAtLeast {
        /// Whose credits.
        player: PlayerId,
        /// The threshold, inclusive.
        credits: u64,
    },
    /// True while the player is short of power ([`World::power_speed_permille`] below 1000). Power
    /// is recounted at the start of the step, so this reads the count of the same step.
    PowerShortage(PlayerId),
    /// True while at least one live unit of `player` stands in the zone, by the cell of its
    /// position. Structures and the units of other players do not count.
    EnterZone {
        /// The index of the zone.
        zone: u16,
        /// Whose units count.
        player: PlayerId,
    },
    /// True once the named object is gone, by any way (killed, sold, despawned), or if it could
    /// not be bound at the start.
    Destroyed(u16),
    /// True while the player owns nothing that counts for `Goal::NothingLeft` (no structure that
    /// stands, no armed unit). Looked at only in a tick where what the players own changed
    /// (an entity left or was created, a structure completed or began its sale), and at the first
    /// evaluation; the level always follows the last look.
    AllDestroyed(PlayerId),
    /// Momentary: a structure of `kind` was completed for `player`, or a unit of `kind` produced
    /// for it, in this tick. Happens in every tick it is true (no edge needed).
    Built {
        /// Whose.
        player: PlayerId,
        /// The kind of the structure or the unit.
        kind: Kind,
    },
    /// True while the team has been on the map and has no living member (WP12.8-2). Never true for a
    /// team that has not come yet, waits for room or was disbanded; false again when it is spawned anew.
    /// It happens once at the end of every life, also of one that lasted less than a tick.
    TeamDestroyed(u16),
    /// Momentary (WP12.9-3): `by` notices `player`. Either `by` has had at least one unit of `player`
    /// in sight for `seen_for` ticks without a break (once per such episode), or a unit of `player`
    /// hit or killed a unit of `by` in this tick (a structure of `by` does not count). After it
    /// happened nothing counts for `pause` ticks: it can happen again from `tick + pause` on. Needs
    /// vision rules and two different players that are not neutral.
    Detected {
        /// The intruder.
        player: PlayerId,
        /// The watcher.
        by: PlayerId,
        /// 1 to [`MAX_DETECT_TICKS`].
        seen_for: u32,
        /// 0 to [`MAX_DETECT_TICKS`].
        pause: u32,
    },
}

/// The bound of `seen_for` and `pause` of [`Event::Detected`].
pub const MAX_DETECT_TICKS: u32 = 1_000_000;

/// Something that must hold for a pending trigger to fire.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Condition {
    /// The variable equals the value.
    VariableIs {
        /// The index of the variable.
        variable: u16,
        /// The value.
        value: i32,
    },
    /// The variable is at least the value.
    VariableAtLeast {
        /// The index of the variable.
        variable: u16,
        /// The value, inclusive.
        value: i32,
    },
    /// The variable is at most the value.
    VariableAtMost {
        /// The index of the variable.
        variable: u16,
        /// The value, inclusive.
        value: i32,
    },
    /// The player holds at least this many credits.
    MoneyAtLeast {
        /// Whose credits.
        player: PlayerId,
        /// The threshold, inclusive.
        credits: u64,
    },
    /// The named object stands: a structure that is complete with hit points left (the meaning the
    /// goals use, [`World::stands`]), a unit that is alive. An object that is not bound never does.
    ObjectStanding(u16),
    /// The team has a living member (WP12.8-2).
    TeamAlive(u16),
}

/// What a trigger does when it fires. `Win` and `Lose` (WP10.2d) are verdicts for the outcome, see
/// the module text; the variable actions change the variables.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Action {
    /// Sets the variable to the value.
    SetVariable {
        /// The index of the variable.
        variable: u16,
        /// The new value, within [`MAX_VALUE`].
        value: i32,
    },
    /// Adds the amount to the variable, clamped to `-MAX_VALUE..=MAX_VALUE` (never wrapping).
    AddVariable {
        /// The index of the variable.
        variable: u16,
        /// The amount, within [`MAX_VALUE`] both ways.
        amount: i32,
    },
    /// The player wins this tick: every other player of the match that is not yet defeated is
    /// defeated in this tick, then the outcome decides as usual (WP10.2d). It wins **even when its
    /// own victory goals do not hold** (the trigger bypasses them; decision Tijmen 11-12-2026), and
    /// it can defeat players that still have standing structures and armed units. With a `Lose` of
    /// the same player in the same tick the result is a draw. Needs match rules and a
    /// player that takes part ([`World::with_triggers`] refuses anything else).
    Win(PlayerId),
    /// The player is defeated in this tick (WP10.2d). Same requirements as [`Action::Win`].
    Lose(PlayerId),
    /// Destroys the named object if it still stands (WP10.3a): **after the pass**, through the death
    /// path of the weapons (a wreck or rubble, a death in the report, a loss in the tally, no
    /// killer). A `Destroyed` event sees it gone in the next pass. An object that is gone (or was
    /// never bound) is left alone. In a world without destruction rules it is removed without a
    /// wreck.
    Destroy(u16),
    /// Fires the trigger with this index as if its events had happened and its conditions held
    /// (WP10.3a): in the same pass, right after the trigger that forced it (a queue, first in first
    /// out). A trigger fires at most once per pass, so a trigger that forces itself or a cycle ends;
    /// a `Once` trigger that is done is not fired again, and one that is forced is done.
    ForceTrigger(u16),
    /// A message for the host (WP10.3a): the index of a text the host keeps
    /// (`sf_bridge::mission_messages`). Changes nothing in the world; it appears in
    /// [`World::trigger_notes`] for the tick.
    Message(u16),
    /// Marks the cells of the zone (inside the map) explored for the player, for good (WP10.3a):
    /// the shroud is lifted, the cells show as fog. After the pass. Nothing in a world without vision
    /// rules (where everything is visible).
    RevealZone {
        /// The index of the zone.
        zone: u16,
        /// Who sees it.
        player: PlayerId,
    },
    /// Asks the host to move the camera of the player to the zone (WP10.3a). Changes nothing in the
    /// world; it appears in [`World::trigger_notes`] for the tick.
    CameraTo {
        /// The index of the zone.
        zone: u16,
        /// Whose camera.
        player: PlayerId,
    },
    /// Brings the team onto the map round the middle of the zone and starts its list of orders, after the
    /// pass (WP12.8-2, [`teams`]). Nothing for a team that has living members or waits for room.
    SpawnTeam {
        /// The index of the team.
        team: u16,
        /// The index of the zone.
        zone: u16,
    },
    /// Ends the team, after the pass (WP12.8-2): its units stay on the map with the order they have, and
    /// nothing leads them any more. It is not destroyed by that.
    DisbandTeam(u16),
}

/// What a trigger told the host in a tick (WP10.3a): read with [`World::trigger_notes`] after the
/// step. Not state: made again by every run of the stage (empty in a tick it does not run), not
/// hashed (it follows from the hashed rules and state) and not saved.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum TriggerNote {
    /// [`Action::Message`].
    Message {
        /// The tick of the step.
        tick: Tick,
        /// The index of the text.
        text: u16,
    },
    /// [`Action::CameraTo`].
    Camera {
        /// The tick of the step.
        tick: Tick,
        /// The index of the zone.
        zone: u16,
        /// Whose camera.
        player: PlayerId,
    },
}

/// A rectangle of cells, both corners included: `min` is the north-west cell, `max` the south-east.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Zone {
    /// The corner with the smallest `x` and `y`.
    pub min: Cell,
    /// The corner with the largest `x` and `y`.
    pub max: Cell,
}

/// A named object of a mission: what the start commands made at `cell` for `owner`, found again by
/// kind. A structure is found by the cell it occupies, a unit by standing exactly in the middle of
/// the cell.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct NamedObject {
    /// Whose it is.
    pub owner: PlayerId,
    /// Its kind.
    pub kind: Kind,
    /// Its cell (a structure: any cell of its footprint).
    pub cell: Cell,
    /// A structure (it occupies cells) or a unit.
    pub is_structure: bool,
}

/// One compiled trigger.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Trigger {
    /// How often it may fire.
    pub lifetime: Lifetime,
    /// One to [`MAX_EVENTS`] events; any of them happening makes the trigger pending.
    pub events: Vec<Event>,
    /// At most [`MAX_CONDITIONS`]; all must hold.
    pub conditions: Vec<Condition>,
    /// At most [`MAX_ACTIONS`], run in order.
    pub actions: Vec<Action>,
}

/// Why [`TriggerRules::new`] refused the rules. `trigger` is the index in file order.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum TriggerError {
    /// More than [`MAX_VARIABLES`] variables.
    TooManyVariables,
    /// A start value outside [`MAX_VALUE`].
    StartOutOfRange {
        /// The variable.
        variable: usize,
    },
    /// More than [`MAX_TRIGGERS`] triggers.
    TooManyTriggers,
    /// A trigger without events (it could never fire) or with more than [`MAX_EVENTS`].
    Events {
        /// The trigger.
        trigger: usize,
    },
    /// More than [`MAX_CONDITIONS`] conditions.
    TooManyConditions {
        /// The trigger.
        trigger: usize,
    },
    /// More than [`MAX_ACTIONS`] actions.
    TooManyActions {
        /// The trigger.
        trigger: usize,
    },
    /// A variable index the rules do not have.
    UnknownVariable {
        /// The trigger.
        trigger: usize,
    },
    /// A value or amount outside [`MAX_VALUE`].
    ValueOutOfRange {
        /// The trigger.
        trigger: usize,
    },
    /// More than [`MAX_ZONES`] zones.
    TooManyZones,
    /// A zone whose `min` is east or south of its `max`.
    ZoneCorners {
        /// The zone.
        zone: usize,
    },
    /// A zone corner at or beyond [`MAX_MAP_SIDE`] cells.
    ZoneOutOfBounds {
        /// The zone.
        zone: usize,
    },
    /// More than [`MAX_OBJECTS`] named objects.
    TooManyObjects,
    /// A named object at or beyond [`MAX_MAP_SIDE`] cells.
    ObjectOutOfBounds {
        /// The object.
        object: usize,
    },
    /// An event names a zone the rules do not have.
    UnknownZone {
        /// The trigger.
        trigger: usize,
    },
    /// An event, condition or action names an object the rules do not have.
    UnknownObject {
        /// The trigger.
        trigger: usize,
    },
    /// A `ForceTrigger` names a trigger the rules do not have (WP10.3a).
    UnknownTrigger {
        /// The trigger.
        trigger: usize,
    },
    /// An event, condition or action names a team the rules do not have (WP12.8-2).
    UnknownTeam {
        /// The trigger.
        trigger: usize,
    },
    /// A `Detected` event of a player that watches itself, or with `seen_for` or `pause` out of range.
    Detected {
        /// The trigger.
        trigger: usize,
    },
    /// More than [`teams::MAX_TEAMS`] teams.
    TooManyTeams,
    /// A team without members, with more than [`teams::MAX_TEAM_LINES`] lines, with a count of zero or with
    /// more than [`teams::MAX_TEAM_SIZE`] units.
    TeamMembers {
        /// The team.
        team: usize,
    },
    /// A team with more than [`teams::MAX_TEAM_ORDERS`] orders.
    TooManyTeamOrders {
        /// The team.
        team: usize,
    },
    /// An order that names a zone or a variable the rules do not have, a value or a number of ticks out of
    /// range, or a `Loop` to a later step.
    TeamOrder {
        /// The team.
        team: usize,
        /// The order's place in the list.
        step: usize,
    },
}

/// The compiled trigger rules: the variables with their start values and the triggers in file
/// order. Built only through [`TriggerRules::new`], which checks every index and range.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TriggerRules {
    zones: Vec<Zone>,
    objects: Vec<NamedObject>,
    variables: Vec<i32>,
    triggers: Vec<Trigger>,
    teams: Vec<Team>,
}

fn in_range(v: i32) -> bool {
    (-MAX_VALUE..=MAX_VALUE).contains(&v)
}

impl TriggerRules {
    /// Checks and keeps the rules of a world without teams.
    pub fn new(
        zones: Vec<Zone>,
        objects: Vec<NamedObject>,
        variables: Vec<i32>,
        triggers: Vec<Trigger>,
    ) -> Result<TriggerRules, TriggerError> {
        TriggerRules::with_teams(zones, objects, variables, triggers, Vec::new())
    }

    /// Checks and keeps the rules, teams included (WP12.8-2).
    pub fn with_teams(
        zones: Vec<Zone>,
        objects: Vec<NamedObject>,
        variables: Vec<i32>,
        triggers: Vec<Trigger>,
        teams: Vec<Team>,
    ) -> Result<TriggerRules, TriggerError> {
        if zones.len() > MAX_ZONES {
            return Err(TriggerError::TooManyZones);
        }
        for (zone, z) in zones.iter().enumerate() {
            if z.min.x > z.max.x || z.min.y > z.max.y {
                return Err(TriggerError::ZoneCorners { zone });
            }
            if z.max.x >= MAX_MAP_SIDE || z.max.y >= MAX_MAP_SIDE {
                return Err(TriggerError::ZoneOutOfBounds { zone });
            }
        }
        if objects.len() > MAX_OBJECTS {
            return Err(TriggerError::TooManyObjects);
        }
        if let Some(object) = objects
            .iter()
            .position(|o| o.cell.x >= MAX_MAP_SIDE || o.cell.y >= MAX_MAP_SIDE)
        {
            return Err(TriggerError::ObjectOutOfBounds { object });
        }
        if variables.len() > MAX_VARIABLES {
            return Err(TriggerError::TooManyVariables);
        }
        if let Some(variable) = variables.iter().position(|&v| !in_range(v)) {
            return Err(TriggerError::StartOutOfRange { variable });
        }
        if triggers.len() > MAX_TRIGGERS {
            return Err(TriggerError::TooManyTriggers);
        }
        teams::check(&teams, zones.len(), variables.len())?;
        let known = |v: u16| usize::from(v) < variables.len();
        let known_team = |t: u16| usize::from(t) < teams.len();
        let known_zone = |z: u16| usize::from(z) < zones.len();
        let known_object = |o: u16| usize::from(o) < objects.len();
        for (trigger, t) in triggers.iter().enumerate() {
            if t.events.is_empty() || t.events.len() > MAX_EVENTS {
                return Err(TriggerError::Events { trigger });
            }
            if t.conditions.len() > MAX_CONDITIONS {
                return Err(TriggerError::TooManyConditions { trigger });
            }
            if t.actions.len() > MAX_ACTIONS {
                return Err(TriggerError::TooManyActions { trigger });
            }
            for e in &t.events {
                match *e {
                    Event::EnterZone { zone, .. } if !known_zone(zone) => {
                        return Err(TriggerError::UnknownZone { trigger });
                    }
                    Event::Destroyed(object) if !known_object(object) => {
                        return Err(TriggerError::UnknownObject { trigger });
                    }
                    Event::TeamDestroyed(team) if !known_team(team) => {
                        return Err(TriggerError::UnknownTeam { trigger });
                    }
                    Event::Detected {
                        player,
                        by,
                        seen_for,
                        pause,
                    } if player == by
                        || seen_for == 0
                        || seen_for > MAX_DETECT_TICKS
                        || pause > MAX_DETECT_TICKS =>
                    {
                        return Err(TriggerError::Detected { trigger });
                    }
                    _ => {}
                }
            }
            for c in &t.conditions {
                match *c {
                    Condition::VariableIs { variable, value }
                    | Condition::VariableAtLeast { variable, value }
                    | Condition::VariableAtMost { variable, value } => {
                        if !known(variable) {
                            return Err(TriggerError::UnknownVariable { trigger });
                        }
                        if !in_range(value) {
                            return Err(TriggerError::ValueOutOfRange { trigger });
                        }
                    }
                    Condition::ObjectStanding(object) => {
                        if !known_object(object) {
                            return Err(TriggerError::UnknownObject { trigger });
                        }
                    }
                    Condition::TeamAlive(team) => {
                        if !known_team(team) {
                            return Err(TriggerError::UnknownTeam { trigger });
                        }
                    }
                    Condition::MoneyAtLeast { .. } => {}
                }
            }
            for a in &t.actions {
                let (variable, value) = match *a {
                    Action::SetVariable { variable, value } => (variable, value),
                    Action::AddVariable { variable, amount } => (variable, amount),
                    // The player is checked against the match rules by `World::with_triggers`.
                    Action::Win(_) | Action::Lose(_) => continue,
                    // Any index: the host keeps the texts.
                    Action::Message(_) => continue,
                    Action::Destroy(object) => {
                        if !known_object(object) {
                            return Err(TriggerError::UnknownObject { trigger });
                        }
                        continue;
                    }
                    Action::ForceTrigger(other) => {
                        if usize::from(other) >= triggers.len() {
                            return Err(TriggerError::UnknownTrigger { trigger });
                        }
                        continue;
                    }
                    Action::RevealZone { zone, .. } | Action::CameraTo { zone, .. } => {
                        if !known_zone(zone) {
                            return Err(TriggerError::UnknownZone { trigger });
                        }
                        continue;
                    }
                    Action::SpawnTeam { team, zone } => {
                        if !known_team(team) {
                            return Err(TriggerError::UnknownTeam { trigger });
                        }
                        if !known_zone(zone) {
                            return Err(TriggerError::UnknownZone { trigger });
                        }
                        continue;
                    }
                    Action::DisbandTeam(team) => {
                        if !known_team(team) {
                            return Err(TriggerError::UnknownTeam { trigger });
                        }
                        continue;
                    }
                };
                if !known(variable) {
                    return Err(TriggerError::UnknownVariable { trigger });
                }
                if !in_range(value) {
                    return Err(TriggerError::ValueOutOfRange { trigger });
                }
            }
        }
        Ok(TriggerRules {
            zones,
            objects,
            variables,
            triggers,
            teams,
        })
    }

    /// The players of the `Detected` events, intruders and watchers.
    pub(crate) fn detected_players(&self) -> impl Iterator<Item = PlayerId> {
        self.triggers
            .iter()
            .flat_map(|t| &t.events)
            .filter_map(|e| match *e {
                Event::Detected { player, by, .. } => Some([player, by]),
                _ => None,
            })
            .flatten()
    }

    /// The zones, in file order.
    pub fn zones(&self) -> &[Zone] {
        &self.zones
    }

    /// The named objects, in file order.
    pub fn objects(&self) -> &[NamedObject] {
        &self.objects
    }

    /// The start values of the variables, in file order.
    pub fn variables(&self) -> &[i32] {
        &self.variables
    }

    /// The triggers, in file order.
    pub fn triggers(&self) -> &[Trigger] {
        &self.triggers
    }

    /// The teams, in file order.
    pub fn teams(&self) -> &[Team] {
        &self.teams
    }

    /// The rules as hash input. Destructured without `..`: a new rule fails to compile until it is
    /// hashed.
    pub(crate) fn write_hash(&self, h: &mut Fnv1a64) {
        let TriggerRules {
            zones,
            objects,
            variables,
            triggers,
            teams,
        } = self;
        h.write_u64(len64(zones.len()));
        for z in zones {
            let Zone { min, max } = *z;
            h.write_u32(min.x);
            h.write_u32(min.y);
            h.write_u32(max.x);
            h.write_u32(max.y);
        }
        h.write_u64(len64(objects.len()));
        for o in objects {
            let NamedObject {
                owner,
                kind,
                cell,
                is_structure,
            } = *o;
            h.write_u8(owner.0);
            h.write_u32(u32::from(kind.0));
            h.write_u32(cell.x);
            h.write_u32(cell.y);
            h.write_u8(u8::from(is_structure));
        }
        h.write_u64(len64(variables.len()));
        for &v in variables {
            h.write_i32(v);
        }
        h.write_u64(len64(triggers.len()));
        for t in triggers {
            let Trigger {
                lifetime,
                events,
                conditions,
                actions,
            } = t;
            h.write_u8(match lifetime {
                Lifetime::Once => 0,
                Lifetime::Persistent => 1,
            });
            h.write_u64(len64(events.len()));
            for e in events {
                match *e {
                    Event::Always => h.write_u8(0),
                    Event::Time(ticks) => {
                        h.write_u8(1);
                        h.write_u32(ticks);
                    }
                    Event::MoneyAtLeast { player, credits } => {
                        h.write_u8(2);
                        h.write_u8(player.0);
                        h.write_u64(credits);
                    }
                    Event::PowerShortage(player) => {
                        h.write_u8(3);
                        h.write_u8(player.0);
                    }
                    Event::EnterZone { zone, player } => {
                        h.write_u8(4);
                        h.write_u32(u32::from(zone));
                        h.write_u8(player.0);
                    }
                    Event::Destroyed(object) => {
                        h.write_u8(5);
                        h.write_u32(u32::from(object));
                    }
                    Event::AllDestroyed(player) => {
                        h.write_u8(6);
                        h.write_u8(player.0);
                    }
                    Event::Built { player, kind } => {
                        h.write_u8(7);
                        h.write_u8(player.0);
                        h.write_u32(u32::from(kind.0));
                    }
                    // WP12.8-2, as condition tag 5 and the action tags 9 and 10 below.
                    Event::TeamDestroyed(team) => {
                        h.write_u8(8);
                        h.write_u32(u32::from(team));
                    }
                    Event::Detected {
                        player,
                        by,
                        seen_for,
                        pause,
                    } => {
                        h.write_u8(9);
                        h.write_u8(player.0);
                        h.write_u8(by.0);
                        h.write_u32(seen_for);
                        h.write_u32(pause);
                    }
                }
            }
            h.write_u64(len64(conditions.len()));
            for c in conditions {
                match *c {
                    Condition::VariableIs { variable, value } => {
                        h.write_u8(0);
                        h.write_u32(u32::from(variable));
                        h.write_i32(value);
                    }
                    Condition::VariableAtLeast { variable, value } => {
                        h.write_u8(1);
                        h.write_u32(u32::from(variable));
                        h.write_i32(value);
                    }
                    Condition::VariableAtMost { variable, value } => {
                        h.write_u8(2);
                        h.write_u32(u32::from(variable));
                        h.write_i32(value);
                    }
                    Condition::MoneyAtLeast { player, credits } => {
                        h.write_u8(3);
                        h.write_u8(player.0);
                        h.write_u64(credits);
                    }
                    Condition::ObjectStanding(object) => {
                        h.write_u8(4);
                        h.write_u32(u32::from(object));
                    }
                    Condition::TeamAlive(team) => {
                        h.write_u8(5);
                        h.write_u32(u32::from(team));
                    }
                }
            }
            h.write_u64(len64(actions.len()));
            for a in actions {
                match *a {
                    Action::SetVariable { variable, value } => {
                        h.write_u8(0);
                        h.write_u32(u32::from(variable));
                        h.write_i32(value);
                    }
                    Action::AddVariable { variable, amount } => {
                        h.write_u8(1);
                        h.write_u32(u32::from(variable));
                        h.write_i32(amount);
                    }
                    // Tags 2 and 3 (WP10.2d); 0 and 1 are as before, so no existing rules hash moves.
                    Action::Win(player) => {
                        h.write_u8(2);
                        h.write_u8(player.0);
                    }
                    Action::Lose(player) => {
                        h.write_u8(3);
                        h.write_u8(player.0);
                    }
                    // Tags 4 to 8 (WP10.3a). The text of a message is the host's, only its index
                    // is hashed.
                    Action::Destroy(object) => {
                        h.write_u8(4);
                        h.write_u32(u32::from(object));
                    }
                    Action::ForceTrigger(other) => {
                        h.write_u8(5);
                        h.write_u32(u32::from(other));
                    }
                    Action::Message(text) => {
                        h.write_u8(6);
                        h.write_u32(u32::from(text));
                    }
                    Action::RevealZone { zone, player } => {
                        h.write_u8(7);
                        h.write_u32(u32::from(zone));
                        h.write_u8(player.0);
                    }
                    Action::CameraTo { zone, player } => {
                        h.write_u8(8);
                        h.write_u32(u32::from(zone));
                        h.write_u8(player.0);
                    }
                    Action::SpawnTeam { team, zone } => {
                        h.write_u8(9);
                        h.write_u32(u32::from(team));
                        h.write_u32(u32::from(zone));
                    }
                    Action::DisbandTeam(team) => {
                        h.write_u8(10);
                        h.write_u32(u32::from(team));
                    }
                }
            }
        }
        // Last, and nothing at all without teams: the digest of every earlier set of rules stays.
        teams::write_rules_hash(teams, h);
    }
}

/// The state of one trigger between steps.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct TriggerState {
    /// A `Once` trigger that fired; never evaluated again.
    pub(crate) done: bool,
    /// An event happened and the conditions did not hold yet (the latch).
    pub(crate) pending: bool,
    /// The level of each event at the last evaluation, bit `k` for event `k`.
    pub(crate) levels: u16,
    /// The tick the trigger was armed: 0, or the tick it last fired.
    pub(crate) since: Tick,
    /// How often it fired (saturating).
    pub(crate) fired: u32,
}

/// The rules and the state of the triggers of a world. `PartialEq` is written out so that the
/// test probe is not part of equality (nor of the hash, nor of a save).
#[derive(Clone, Debug)]
pub(crate) struct Triggers {
    pub(crate) rules: TriggerRules,
    /// One digest of the rules, made once in [`Triggers::new`]: what the checksum of every tick
    /// hashes of them (the rules never change in a world).
    pub(crate) digest: u64,
    /// The variables, in file order.
    pub(crate) variables: Vec<i32>,
    /// One per trigger, in file order.
    pub(crate) state: Vec<TriggerState>,
    /// Derived from the zones and the map size when the rules are given: for each cell of the
    /// zones' bounding box (inside the map) which zones contain it. Not state: not hashed, not
    /// saved, rebuilt by [`Triggers::new`].
    pub(crate) zone_grid: ZoneGrid,
    /// The entity of each named object, in file order; set in the first step
    /// ([`World::bind_trigger_objects`]), `None` for one that could not be bound.
    pub(crate) bound: Vec<Option<EntityId>>,
    /// The stage has evaluated the triggers at least once. Until then `AllDestroyed` looks at the
    /// world whether or not something was removed: its level starts false, and a player who has
    /// nothing at the first evaluation makes the edge.
    pub(crate) evaluated: bool,
    /// What the players own changed since the stage last ran: an entity left or was created, a
    /// structure was completed or began its sale ([`World::note_loss`], [`World::note_gain`]).
    /// Scratch: false between steps, not hashed, not saved. `AllDestroyed` scans only while it is
    /// set (and at the first evaluation).
    pub(crate) changed: bool,
    /// What the stage told the host in the last step (WP10.3a, `Message`, `CameraTo`). Scratch: made
    /// again by every run of the stage, not hashed, not saved.
    pub(crate) notes: Vec<TriggerNote>,
    /// Derived from the rules (WP10.3a): per trigger, whether it has a `Destroy` action.
    pub(crate) destroys: Vec<bool>,
    /// One per team, in file order (WP12.8-2).
    pub(crate) teams: Vec<TeamState>,
    /// One per `Detected` event, in file order over all triggers (WP12.9-3); empty without one.
    pub(crate) detect: Vec<DetectState>,
    /// Test only: the tick and the number of live entities at each run of the stage, to show
    /// where the stage sits in the step. Not state, not hashed.
    #[cfg(test)]
    pub(crate) probe: Vec<(Tick, u32)>,
    /// Test only: how many times `AllDestroyed` asked the world (one scan each). Not state.
    #[cfg(test)]
    pub(crate) scans: u32,
    /// Test only: how often the stage walked the units for the zones.
    #[cfg(test)]
    pub(crate) walks: u32,
}

impl PartialEq for Triggers {
    /// Destructured without `..`: a new field fails to compile until it is compared (or, like the
    /// probe, deliberately left out).
    fn eq(&self, other: &Triggers) -> bool {
        let Triggers {
            rules,
            digest,
            variables,
            state,
            // Derived from the rules and the map.
            zone_grid: _,
            bound,
            evaluated,
            // Scratch, false between steps.
            changed: _,
            // Scratch of the step (WP10.3a): made by every run of the stage.
            notes: _,
            // Derived from the rules: which triggers have a `Destroy`.
            destroys: _,
            teams,
            detect,
            #[cfg(test)]
                probe: _,
            #[cfg(test)]
                scans: _,
            #[cfg(test)]
                walks: _,
        } = self;
        *rules == other.rules
            && *digest == other.digest
            && *variables == other.variables
            && *state == other.state
            && *bound == other.bound
            && *evaluated == other.evaluated
            && *teams == other.teams
            && *detect == other.detect
    }
}

impl Eq for Triggers {}

impl Triggers {
    fn new(rules: TriggerRules, map: (u32, u32)) -> Triggers {
        let mut h = Fnv1a64::new();
        rules.write_hash(&mut h);
        Triggers {
            digest: h.finish(),
            zone_grid: ZoneGrid::new(&rules.zones, map),
            variables: rules.variables.clone(),
            state: vec![TriggerState::default(); rules.triggers.len()],
            bound: vec![None; rules.objects.len()],
            evaluated: false,
            changed: false,
            notes: Vec::new(),
            destroys: rules
                .triggers
                .iter()
                .map(|t| t.actions.iter().any(|a| matches!(a, Action::Destroy(_))))
                .collect(),
            teams: vec![TeamState::default(); rules.teams.len()],
            detect: vec![
                DetectState::default();
                rules.triggers.iter().map(detect::events_in).sum()
            ],
            rules,
            #[cfg(test)]
            probe: Vec::new(),
            #[cfg(test)]
            scans: 0,
            #[cfg(test)]
            walks: 0,
        }
    }

    /// Section `t`: the digest of the rules, then the variables, the state of every trigger in
    /// file order, the bound objects, whether the stage has evaluated, and the teams. The state is
    /// destructured without `..`: a new field fails to compile until it is hashed.
    pub(crate) fn write_hash(&self, h: &mut Fnv1a64) {
        let Triggers {
            rules: _, // Hashed once, as `digest`.
            digest,
            variables,
            state,
            // Derived from the rules and the map.
            zone_grid: _,
            bound,
            evaluated,
            // Scratch, false between steps.
            changed: _,
            // Scratch of the step (WP10.3a): made by every run of the stage.
            notes: _,
            // Derived from the rules: which triggers have a `Destroy`.
            destroys: _,
            teams,
            detect,
            // Test only, not state.
            #[cfg(test)]
                probe: _,
            #[cfg(test)]
                scans: _,
            #[cfg(test)]
                walks: _,
        } = self;
        h.write_bytes(SECTION_TAG);
        h.write_u64(*digest);
        h.write_u64(len64(variables.len()));
        for &v in variables {
            h.write_i32(v);
        }
        h.write_u64(len64(state.len()));
        for s in state {
            let TriggerState {
                done,
                pending,
                levels,
                since,
                fired,
            } = *s;
            h.write_u8(u8::from(done) | (u8::from(pending) << 1));
            h.write_u32(u32::from(levels));
            h.write_u64(since.0);
            h.write_u32(fired);
        }
        h.write_u64(len64(bound.len()));
        for b in bound {
            match *b {
                None => h.write_u8(0),
                Some(id) => {
                    h.write_u8(1);
                    h.write_u32(id.index());
                    h.write_u32(id.generation());
                }
            }
        }
        h.write_u8(u8::from(*evaluated));
        // Nothing at all without teams (WP12.8-2).
        teams::write_state_hash(teams, h);
        // Nor without a `Detected` event (WP12.9-3).
        detect::write_state_hash(detect, h);
    }
}

/// A set of players (a [`PlayerId`] is a byte).
#[derive(Copy, Clone, Default)]
struct PlayerSet([u64; 4]);

impl PlayerSet {
    fn insert(&mut self, p: PlayerId) {
        self.0[usize::from(p.0 >> 6)] |= 1 << (p.0 & 63);
    }

    fn contains(&self, p: PlayerId) -> bool {
        (self.0[usize::from(p.0 >> 6)] >> (p.0 & 63)) & 1 != 0
    }
}

/// Which zones contain each cell, for the cells of the bounding box of the zones that lie inside the
/// map: one `u64` per cell, bit `z` for zone `z`. Units do not occupy cells, so the stage looks up
/// the cell of every unit's position here: one test of the box and one load per unit, whatever the
/// number of zones.
#[derive(Clone, Debug)]
pub(crate) struct ZoneGrid {
    x0: u32,
    y0: u32,
    width: u32,
    height: u32,
    masks: Vec<u64>,
}

impl ZoneGrid {
    fn new(zones: &[Zone], (map_width, map_height): (u32, u32)) -> ZoneGrid {
        // The box of the zones, cut to the map: nothing stands outside it.
        let x1 = zones.iter().map(|z| z.max.x).max().unwrap_or(0);
        let y1 = zones.iter().map(|z| z.max.y).max().unwrap_or(0);
        let x0 = zones.iter().map(|z| z.min.x).min().unwrap_or(0);
        let y0 = zones.iter().map(|z| z.min.y).min().unwrap_or(0);
        let width = (x1.min(map_width.saturating_sub(1)) + 1).saturating_sub(x0);
        let height = (y1.min(map_height.saturating_sub(1)) + 1).saturating_sub(y0);
        let mut masks = vec![0u64; width as usize * height as usize];
        for (z, zone) in zones.iter().enumerate() {
            for y in zone.min.y.max(y0)..(zone.max.y + 1).min(y0 + height) {
                for x in zone.min.x.max(x0)..(zone.max.x + 1).min(x0 + width) {
                    masks[((y - y0) * width + (x - x0)) as usize] |= 1u64 << z;
                }
            }
        }
        ZoneGrid {
            x0,
            y0,
            width,
            height,
            masks,
        }
    }

    /// The zones that contain the cell `(x, y)` (a position's cell, which can lie outside the map).
    #[inline]
    fn zones_at(&self, (x, y): (i32, i32)) -> u64 {
        let (x, y) = (
            i64::from(x) - i64::from(self.x0),
            i64::from(y) - i64::from(self.y0),
        );
        if x < 0 || y < 0 || x >= i64::from(self.width) || y >= i64::from(self.height) {
            return 0;
        }
        self.masks[(y * i64::from(self.width) + x) as usize]
    }
}

/// What the units say about the zones in one tick: which (zone, player) pairs an armed trigger
/// watches, and which of them have a unit inside. Made fresh each tick, never kept.
struct ZoneWatch {
    /// The zones some armed trigger watches, one bit each.
    zones: u64,
    /// The players some armed trigger watches in some zone.
    players: PlayerSet,
    watched: [PlayerSet; MAX_ZONES],
    occupied: [PlayerSet; MAX_ZONES],
}

impl ZoneWatch {
    fn new() -> ZoneWatch {
        ZoneWatch {
            zones: 0,
            players: PlayerSet::default(),
            watched: [PlayerSet::default(); MAX_ZONES],
            occupied: [PlayerSet::default(); MAX_ZONES],
        }
    }
}

impl World {
    /// The same world with trigger rules (WP10.2a, `docs/rules/triggers.md`). Give them after the
    /// match rules, if any: [`ConfigError::Triggers`] after the world has started or twice.
    ///
    /// `Win` and `Lose` (WP10.2d) are checked here, not in [`TriggerRules::new`], because this is where
    /// the trigger rules meet the match rules (the rules do not know the players): without match
    /// rules, [`ConfigError::TriggerVerdictNoMatch`]; for a player that does not take part,
    /// [`ConfigError::TriggerVerdictPlayer`]. So are the members of the teams (WP12.8-2):
    /// [`ConfigError::TriggerTeam`] for a kind that is not a mobile unit of the unit table, which
    /// therefore has to be given before, and [`ConfigError::TriggerTeamOwner`] for an owner that does not take
    /// part in the match. A world without match rules knows no players, so there the owner is not checked.
    pub fn with_triggers(mut self, rules: TriggerRules) -> Result<World, ConfigError> {
        if self.tick != Tick::ZERO
            || self.entities.len() != 0
            || !self.queue.is_empty()
            || self.triggers.is_some()
        {
            return Err(ConfigError::Triggers);
        }
        for t in &rules.triggers {
            for a in &t.actions {
                if let Action::Win(p) | Action::Lose(p) = *a {
                    match self.outcome.as_deref() {
                        None => return Err(ConfigError::TriggerVerdictNoMatch),
                        Some(o) if !o.rules.players().contains(&p) => {
                            return Err(ConfigError::TriggerVerdictPlayer(p));
                        }
                        Some(_) => {}
                    }
                }
            }
        }
        // Here and not in the rules, which do not know the unit table.
        if let Some(team) = rules.teams.iter().position(|t| !self.team_kinds_known(t)) {
            return Err(ConfigError::TriggerTeam(team));
        }
        if let Some(o) = self.outcome.as_deref()
            && let Some(team) = rules
                .teams
                .iter()
                .position(|t| !o.rules.players().contains(&t.owner))
        {
            return Err(ConfigError::TriggerTeamOwner(team));
        }
        // WP12.9-3: `Detected` reads the fog of war and leaves the neutrals out.
        for t in &rules.triggers {
            for e in &t.events {
                let Event::Detected { player, by, .. } = *e else {
                    continue;
                };
                if self.vision.is_none() {
                    return Err(ConfigError::TriggerDetectedNoVision);
                }
                if let Some(&p) = [player, by]
                    .iter()
                    .find(|p| self.neutral_players().contains(p))
                {
                    return Err(ConfigError::TriggerDetectedNeutral(p));
                }
            }
        }
        self.triggers = Some(Box::new(Triggers::new(
            rules,
            (self.config.width, self.config.height),
        )));
        Ok(self)
    }

    /// Whether the world was given trigger rules.
    pub fn has_triggers(&self) -> bool {
        self.triggers.is_some()
    }

    /// The current values of the variables, in file order; empty without trigger rules.
    pub fn trigger_variables(&self) -> &[i32] {
        self.triggers.as_ref().map_or(&[], |t| &t.variables)
    }

    /// How often the trigger at `index` has fired; `None` if there is no such trigger.
    pub fn trigger_fired(&self, index: usize) -> Option<u32> {
        Some(self.triggers.as_ref()?.state.get(index)?.fired)
    }

    /// The named objects of the trigger rules that are not bound to an entity, as indices in file
    /// order. Meaningful from the end of the first step on, where they are bound (before it every
    /// object is unbound). An unbound object counts as destroyed, so a host that wants to be sure
    /// of its mission refuses a world where this is not empty (WP10.2e). Empty without trigger rules.
    pub fn unbound_objects(&self) -> Vec<usize> {
        self.triggers.as_ref().map_or_else(Vec::new, |t| {
            (0..t.bound.len())
                .filter(|&k| t.bound[k].is_none())
                .collect()
        })
    }

    /// What the triggers told the host in the last step (`Message`, `CameraTo`), in the order the
    /// actions ran (WP10.3a). Empty without trigger rules and in a step where the stage did not run.
    /// Not state: a restored world has none until its next step.
    pub fn trigger_notes(&self) -> &[TriggerNote] {
        self.triggers.as_ref().map_or(&[], |t| &t.notes)
    }

    /// The entity the named object `index` was bound to; `None` if it could not be bound, before the
    /// first step, or if there is no such object. The id can be stale (the object is destroyed).
    pub fn trigger_object(&self, index: usize) -> Option<EntityId> {
        *self.triggers.as_ref()?.bound.get(index)?
    }

    /// Binds the named objects in the first step, right after the commands of tick 0 (the start
    /// commands have made them; a command of a later tick makes an object nobody binds). A world
    /// without trigger rules pays one test of an `Option`.
    #[inline]
    pub(crate) fn bind_trigger_objects(&mut self, tick: Tick) {
        if tick == Tick::ZERO && self.triggers.is_some() {
            self.bind_objects();
        }
    }

    #[inline(never)]
    fn bind_objects(&mut self) {
        let Some(mut t) = self.triggers.take() else {
            return;
        };
        for k in 0..t.rules.objects.len() {
            let o = t.rules.objects[k];
            t.bound[k] = if o.is_structure {
                self.find_structure(o)
            } else {
                self.find_unit(o, &t.bound[..k])
            };
        }
        self.triggers = Some(t);
    }

    /// The structure on the object's cell, if its owner and kind are the object's.
    fn find_structure(&self, o: NamedObject) -> Option<EntityId> {
        let id = self.occupant_at(o.cell)?;
        let i = self.live_index(id)?;
        (self.entities.owner[i] == o.owner && self.entities.kind[i] == o.kind).then_some(id)
    }

    /// The first unit, in slot order, of the object's owner and kind that stands in the middle of
    /// its cell and is not already the bound entity of an object before it.
    fn find_unit(&self, o: NamedObject, taken: &[Option<EntityId>]) -> Option<EntityId> {
        let middle = Vec2::new(
            Fx::from_i64(i64::from(o.cell.x)) + Fx::HALF,
            Fx::from_i64(i64::from(o.cell.y)) + Fx::HALF,
        );
        (0..self.entities.len()).find_map(|i| {
            // `alive` is defensive: a freed slot is cleared (position zero, which is never the middle of a
            // cell), so it could not match anyway; the mutation without the test survives for that reason.
            if !self.entities.alive[i]
                || self.entities.cell[i] != NO_CELL
                || self.entities.owner[i] != o.owner
                || self.entities.kind[i] != o.kind
                || self.entities.pos[i] != middle
            {
                return None;
            }
            let id = EntityId::new(i as u32, self.entities.generation[i]);
            (!taken.contains(&Some(id))).then_some(id)
        })
    }

    /// Whether the bound entity of object `k` is gone: removed by any way, or never bound.
    fn object_gone(&self, bound: &[Option<EntityId>], k: usize) -> bool {
        bound[k].is_none_or(|id| self.live_index(id).is_none())
    }

    /// Fills `watch.occupied`: for each watched (zone, player), whether a live unit of the player
    /// stands in the zone. Units are the entities that occupy no cell; structures do not count.
    fn zone_occupancy(&self, grid: &ZoneGrid, watch: &mut ZoneWatch) {
        for i in 0..self.entities.len() {
            if !self.entities.alive[i] || self.entities.cell[i] != NO_CELL {
                continue;
            }
            let owner = self.entities.owner[i];
            if !watch.players.contains(owner) {
                continue;
            }
            // The watched zones that contain the unit's cell.
            let mut left = grid.zones_at(self.entities.pos[i].cell()) & watch.zones;
            while left != 0 {
                let z = left.trailing_zeros() as usize;
                left &= left - 1;
                if watch.watched[z].contains(owner) {
                    watch.occupied[z].insert(owner);
                }
            }
        }
    }

    /// The trigger stage of a step. A world without trigger rules pays one test of an `Option`.
    #[inline]
    pub(crate) fn run_triggers(&mut self, tick: Tick) {
        if self.triggers.is_some() {
            self.run_trigger_rules(tick);
        }
    }

    #[inline(never)]
    fn run_trigger_rules(&mut self, tick: Tick) {
        // Not before the match has begun, and not once its result is decided.
        if let Some(o) = self.outcome.as_deref()
            && (!o.begun || o.result.is_some())
        {
            if let Some(t) = self.triggers.as_deref_mut() {
                t.changed = false;
                t.notes.clear();
            }
            return;
        }
        let Some(mut t) = self.triggers.take() else {
            return;
        };
        #[cfg(test)]
        t.probe.push((tick, self.live));
        let Triggers {
            rules,
            digest: _,
            variables,
            state,
            zone_grid,
            bound,
            evaluated,
            changed,
            notes,
            destroys,
            teams,
            detect,
            #[cfg(test)]
                probe: _,
            #[cfg(test)]
            scans,
            #[cfg(test)]
            walks,
        } = &mut *t;
        notes.clear();
        let ended = self.prune_teams(teams);
        // `AllDestroyed` asks the world only when `note_loss`/`note_gain` set `changed`, and at the
        // first evaluation. A `Destroy` runs after the pass, where it cannot set `changed` for the
        // next one (the flag is scratch, false between steps); so a look is also made in the tick
        // after a trigger with a `Destroy` fired, which the saved state (`fired`, `since`) tells.
        let after_destroy = tick.0 > 0
            && state
                .iter()
                .zip(destroys.iter())
                .any(|(s, &d)| d && s.fired > 0 && s.since.0 == tick.0 - 1);
        // The members of a team come after the pass too (WP12.8-2); `came` tells it.
        let after_spawn = teams
            .iter()
            .any(|s| s.came.is_some_and(|came| came.next() == tick));
        let look = *changed || !*evaluated || after_destroy || after_spawn;
        let mut asked = PlayerSet::default();
        let mut nothing_left = PlayerSet::default();
        // The zones some armed trigger watches. Only then are the units walked, once.
        let mut watch: Option<ZoneWatch> = None;
        for (trigger, st) in rules.triggers.iter().zip(state.iter()) {
            if st.done {
                continue;
            }
            for e in &trigger.events {
                if let Event::EnterZone { zone, player } = *e {
                    let w = watch.get_or_insert_with(ZoneWatch::new);
                    w.zones |= 1u64 << zone;
                    w.players.insert(player);
                    w.watched[usize::from(zone)].insert(player);
                }
            }
        }
        if let Some(w) = watch.as_mut() {
            #[cfg(test)]
            {
                *walks += 1;
            }
            self.zone_occupancy(zone_grid, w);
        }
        // The verdicts of this tick, in run order (`Win`, `Lose`; file order, with each forced trigger
        // after the trigger that forced it; the outcome does not depend on that order). Not state: made empty here, handed
        // to the outcome at the end of the stage, which decides on them in the same step (no
        // `evaluate_match` is skipped between the two), so nothing of it crosses a tick.
        let mut out = Fired {
            rulings: Vec::new(),
            effects: Vec::new(),
            notes: std::mem::take(notes),
            queue: Vec::new(),
        };
        let mut fired_now = TriggerSet::default();
        // Where the states of this trigger's `Detected` events start, done triggers counted.
        let mut detect_next = 0;
        for i in 0..rules.triggers.len() {
            let trigger = &rules.triggers[i];
            let st = &mut state[i];
            let mut detect_at = detect_next;
            detect_next += detect::events_in(trigger);
            // A trigger fires at most once per pass: one that a `ForceTrigger` already fired still
            // has its events looked at, so its levels stay current (else a stale level makes a
            // false edge in the next pass), but it is not made pending and does not fire again.
            if st.done {
                continue;
            }
            let mut levels = 0u16;
            let mut happened = false;
            for (k, e) in trigger.events.iter().enumerate() {
                let bit = 1u16 << k;
                let level = match *e {
                    Event::Always => {
                        happened = true;
                        true
                    }
                    Event::Time(ticks) => tick.0.saturating_sub(st.since.0) >= u64::from(ticks),
                    Event::MoneyAtLeast { player, credits } => self.credits(player) >= credits,
                    Event::PowerShortage(player) => {
                        self.power_speed_permille(player) < crate::production::FULL_SPEED_PERMILLE
                    }
                    Event::EnterZone { zone, player } => watch
                        .as_ref()
                        .is_some_and(|w| w.occupied[usize::from(zone)].contains(player)),
                    Event::Destroyed(object) => self.object_gone(bound, usize::from(object)),
                    Event::AllDestroyed(player) => {
                        if look {
                            if !asked.contains(player) {
                                asked.insert(player);
                                #[cfg(test)]
                                {
                                    *scans += 1;
                                }
                                if !self.owns_anything(player) {
                                    nothing_left.insert(player);
                                }
                            }
                            nothing_left.contains(player)
                        } else {
                            st.levels & bit != 0
                        }
                    }
                    Event::Built { player, kind } => {
                        // Momentary: it happens in every tick it is true, not only on an edge.
                        let level = self
                            .completions
                            .iter()
                            .any(|c| c.owner == player && c.kind == kind)
                            || self
                                .produced()
                                .iter()
                                .any(|p| p.owner == player && p.kind == kind);
                        happened |= level;
                        level
                    }
                    Event::TeamDestroyed(team) => {
                        // The end of a life happens also without an edge: a team that came again in the
                        // tick it was destroyed may lose everybody before the next pass, and then the
                        // level is true in both.
                        happened |= (ended >> team) & 1 != 0;
                        let s = &teams[usize::from(team)];
                        s.spawned && s.members.is_empty()
                    }
                    Event::Detected {
                        player,
                        by,
                        seen_for,
                        pause,
                    } => {
                        let hit = self.arsenal.unit_hits.contains(&(by, player));
                        let sighted = self.sights_unit(by, player);
                        let level = detect[detect_at].step(tick, sighted, hit, seen_for, pause);
                        detect_at += 1;
                        happened |= level;
                        level
                    }
                };
                if level {
                    levels |= bit;
                    if st.levels & bit == 0 {
                        happened = true;
                    }
                }
            }
            st.levels = levels;
            if fired_now.contains(i) {
                continue;
            }
            if happened {
                st.pending = true;
            }
            if !st.pending {
                continue;
            }
            let holds = trigger.conditions.iter().all(|c| match *c {
                Condition::VariableIs { variable, value } => {
                    variables[usize::from(variable)] == value
                }
                Condition::VariableAtLeast { variable, value } => {
                    variables[usize::from(variable)] >= value
                }
                Condition::VariableAtMost { variable, value } => {
                    variables[usize::from(variable)] <= value
                }
                Condition::MoneyAtLeast { player, credits } => self.credits(player) >= credits,
                Condition::ObjectStanding(object) => {
                    let k = usize::from(object);
                    match bound[k] {
                        // A structure stands when it is complete with hit points left; a unit,
                        // when it is alive.
                        Some(id) if rules.objects[k].is_structure => self.stands(id),
                        Some(id) => self.live_index(id).is_some(),
                        None => false,
                    }
                }
                Condition::TeamAlive(team) => !teams[usize::from(team)].members.is_empty(),
            });
            if !holds {
                continue;
            }
            fire(trigger, st, tick, variables, &mut out);
            fired_now.insert(i);
            // The triggers it forced, first in first out, each right after the one that forced it
            // has run all its actions; what they force joins the end of the queue. Their events and
            // conditions are not looked at. Each fires at most once per pass, so this ends.
            let mut head = 0;
            while let Some(&j) = out.queue.get(head) {
                head += 1;
                let j = usize::from(j);
                if state[j].done || fired_now.contains(j) {
                    continue;
                }
                fire(&rules.triggers[j], &mut state[j], tick, variables, &mut out);
                fired_now.insert(j);
            }
            out.queue.clear();
        }
        *evaluated = true;
        *changed = false;
        let Fired {
            mut rulings,
            effects,
            notes: made,
            queue: _,
        } = out;
        *notes = made;
        // What changes the world, after the pass, in the order the actions ran.
        let mut destroy: Vec<EntityId> = Vec::new();
        let mut reveal: Vec<(Zone, PlayerId)> = Vec::new();
        let mut team_actions: Vec<TeamAction> = Vec::new();
        let has_teams = !rules.teams.is_empty();
        for e in effects {
            match e {
                Effect::Destroy(object) => {
                    if let Some(id) = bound[usize::from(object)] {
                        destroy.push(id);
                    }
                }
                Effect::Reveal { zone, player } => {
                    reveal.push((rules.zones[usize::from(zone)], player));
                }
                Effect::Team(action) => team_actions.push(action),
            }
        }
        self.triggers = Some(t);
        if !rulings.is_empty()
            && let Some(o) = self.outcome.as_deref_mut()
        {
            o.rulings.append(&mut rulings);
        }
        if !destroy.is_empty() {
            self.destroy_by_trigger(tick, &destroy);
            // `despawn` set the scratch flag; it must be false between steps. The next pass looks
            // anyway (`after_destroy`).
            if let Some(t) = self.triggers.as_deref_mut() {
                t.changed = false;
            }
        }
        if !reveal.is_empty() {
            for (zone, player) in reveal {
                self.reveal_cells(player, zone.min, zone.max);
            }
            // Every player a reveal gave a new cell gets one new version now, so nothing is pending
            // between steps (`dirty` is not saved).
            self.finish_reveals();
        }
        // The teams last: a cell a `Destroy` freed is free for them (WP12.8-2).
        if has_teams {
            self.run_teams(tick, &team_actions);
        }
    }
}

/// What the actions of a pass produced.
struct Fired {
    rulings: Vec<Ruling>,
    effects: Vec<Effect>,
    notes: Vec<TriggerNote>,
    queue: Vec<u16>,
}

/// An action that changes the world, carried out after the pass.
#[derive(Copy, Clone)]
enum Effect {
    Destroy(u16),
    Reveal { zone: u16, player: PlayerId },
    Team(TeamAction),
}

/// A set of trigger indices (at most [`MAX_TRIGGERS`]).
#[derive(Copy, Clone, Default)]
struct TriggerSet([u64; MAX_TRIGGERS / 64]);

impl TriggerSet {
    fn insert(&mut self, i: usize) {
        self.0[i >> 6] |= 1 << (i & 63);
    }

    fn contains(&self, i: usize) -> bool {
        (self.0[i >> 6] >> (i & 63)) & 1 != 0
    }
}

/// Fires one trigger: its actions in order, then the bookkeeping of a firing.
fn fire(
    trigger: &Trigger,
    st: &mut TriggerState,
    tick: Tick,
    variables: &mut [i32],
    out: &mut Fired,
) {
    for a in &trigger.actions {
        match *a {
            Action::SetVariable { variable, value } => {
                variables[usize::from(variable)] = value;
            }
            Action::AddVariable { variable, amount } => {
                let v = &mut variables[usize::from(variable)];
                // Both within MAX_VALUE, so the sum fits an i64 and the clamp is exact.
                *v = (i64::from(*v) + i64::from(amount))
                    .clamp(i64::from(-MAX_VALUE), i64::from(MAX_VALUE)) as i32;
            }
            Action::Win(player) => out.rulings.push(Ruling::Win(player)),
            Action::Lose(player) => out.rulings.push(Ruling::Lose(player)),
            Action::Destroy(object) => out.effects.push(Effect::Destroy(object)),
            Action::ForceTrigger(other) => out.queue.push(other),
            Action::Message(text) => out.notes.push(TriggerNote::Message { tick, text }),
            Action::RevealZone { zone, player } => {
                out.effects.push(Effect::Reveal { zone, player });
            }
            Action::CameraTo { zone, player } => {
                out.notes.push(TriggerNote::Camera { tick, zone, player });
            }
            Action::SpawnTeam { team, zone } => {
                out.effects
                    .push(Effect::Team(TeamAction::Spawn { team, zone }));
            }
            Action::DisbandTeam(team) => {
                out.effects.push(Effect::Team(TeamAction::Disband(team)));
            }
        }
    }
    st.fired = st.fired.saturating_add(1);
    st.pending = false;
    st.since = tick;
    // With the new `since` every `Time` event is false again (its ticks are at least one or it never
    // drops): clear its level, so it can make an edge when it is reached again.
    for (k, e) in trigger.events.iter().enumerate() {
        if matches!(e, Event::Time(n) if *n > 0) {
            st.levels &= !(1u16 << k);
        }
    }
    if trigger.lifetime == Lifetime::Once {
        st.done = true;
    }
}

#[cfg(test)]
mod tests;
