//! Mission teams (WP12.8-2, `docs/rules/triggers.md`, *Teams*): a group of units a trigger brings onto
//! the map and that carries out a list of orders.
//!
//! A [`Team`] is rules: an owner, members by kind and count, a list of [`TeamOrder`]s. Its
//! [`TeamState`] is what it did so far. The trigger pass only reads the state (`TeamDestroyed`,
//! `TeamAlive`); everything a team does happens in [`World::run_teams`], after the pass and after what
//! the triggers destroyed and revealed: first the `SpawnTeam` and `DisbandTeam` actions in the order they
//! ran, then every team in file order (one that waits for room tries again, one that has members goes on
//! with its list). So an order given in a tick is walked in the next one.
//!
//! **Bounded.** At most [`MAX_TEAMS`] teams of at most [`MAX_TEAM_SIZE`] members; per tick a team looks at
//! each member at most once per step and takes at most one [`TeamOrder::Loop`], so it runs at most two
//! lists of [`MAX_TEAM_ORDERS`] steps. A search that finds room for nobody tries the cells within
//! [`SPAWN_RADIUS`] once per movement class. A team without room searches again only every
//! [`SPAWN_RETRY_TICKS`], each at its own turn, so at most four of the [`MAX_TEAMS`] search
//! again in one tick.

use sf_math::hash::Fnv1a64;
use sf_math::{Fx, Vec2};

use super::{MAX_VALUE, TriggerError, Triggers, Zone};
use crate::checksum::len64;
use crate::command::Command;
use crate::entities::Entities;
use crate::ids::{EntityId, Kind, PlayerId, Tick};
use crate::orders::{GuardTarget, Order};
use crate::path::RouteState;
use crate::terrain::{Cell, NO_CELL};
use crate::units::UnitClass;
use crate::world::World;

/// The most teams a world can have.
pub const MAX_TEAMS: usize = 64;
/// The most lines of members (a kind and a count) one team can have.
pub const MAX_TEAM_LINES: usize = 32;
/// The most units one team can have, all lines together.
pub const MAX_TEAM_SIZE: u32 = 256;
/// The most orders one team can have.
pub const MAX_TEAM_ORDERS: usize = 32;
/// The most ticks a [`TeamOrder::Guard`] or [`TeamOrder::Wait`] can last.
pub const MAX_TEAM_TICKS: u32 = 1_000_000;
/// How far from the middle of the zone a team looks for free cells, in cells (chessboard distance).
pub const SPAWN_RADIUS: u32 = 16;
/// Ticks between two tries of a team that found room for nobody. Team `k` tries in the ticks where
/// `tick + k` is a multiple of it, so the teams that wait do not all search in the same tick.
pub const SPAWN_RETRY_TICKS: u64 = 20;
/// The most ticks a team spends on one `MoveTo` or `AttackMove` before it goes on with its list,
/// arrived or not: five minutes.
pub const MARCH_LIMIT_TICKS: u64 = 6000;
/// A member within this many cells of the place its team went to guards where it stands; one farther
/// away guards the place itself, so it walks there.
pub const HOLD_NEAR: Fx = Fx::from_int(8);

/// Written before the teams in the hash of the rules, only when there are any.
const RULES_TAG: &[u8] = b"teams/v1";
/// Written before the state of the teams in section `t`, only when there are any.
const STATE_TAG: &[u8] = b"team-state/v1";

/// One step of a team's list.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum TeamOrder {
    /// Every member moves to the middle of the zone. Over when the team has arrived
    /// (`docs/rules/triggers.md`, *Arrival*).
    MoveTo(u16),
    /// Every member attack-moves to the middle of the zone: it stops for every unit and structure of
    /// another player it can hurt and has in reach. Over when the team has arrived.
    AttackMove(u16),
    /// Every member holds its place for this many ticks: fires back, follows an attacker a little way,
    /// comes back.
    Guard(u32),
    /// Nothing is ordered for this many ticks: the members go on with what they were doing.
    Wait(u32),
    /// Goes on with the step of this index, at or before this one. A team takes one `Loop` per tick; at a
    /// second one it stops until the next tick.
    Loop(u16),
    /// Writes a variable. The triggers see it in the next tick.
    SetVariable {
        /// The index of the variable.
        variable: u16,
        /// The new value, within [`MAX_VALUE`].
        value: i32,
    },
}

/// A team: who, what and which orders. Not an alliance: nothing here changes who is hostile to whom.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Team {
    /// Whose units they are.
    pub owner: PlayerId,
    /// Kinds and counts, one to [`MAX_TEAM_LINES`] lines; they enter in this order. Every kind must be a
    /// mobile unit of the unit table ([`World::with_triggers`] checks it).
    pub members: Vec<(Kind, u32)>,
    /// At most [`MAX_TEAM_ORDERS`], carried out one after another. After the last one the members keep the
    /// order they have.
    pub orders: Vec<TeamOrder>,
}

/// The state of one team between steps.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct TeamState {
    /// At least one member came onto the map since the last `SpawnTeam` that took effect, and the team
    /// was not disbanded since.
    pub(crate) spawned: bool,
    /// The zone of a `SpawnTeam` that found room for nobody yet.
    pub(crate) waiting: Option<u16>,
    /// The living members in the order they came. The dead leave the list at the start of the stage.
    pub(crate) members: Vec<EntityId>,
    /// The step of the list the team is at; the length of the list when it is through.
    pub(crate) step: u16,
    /// Whether that step has begun.
    pub(crate) begun: bool,
    /// The tick the step began, or for a team that waits the tick of its `SpawnTeam`.
    pub(crate) since: Tick,
    /// The zone of the last `MoveTo` or `AttackMove` that began: the place a `Guard` holds.
    pub(crate) place: Option<u16>,
    /// The tick members last came onto the map. `AllDestroyed` looks in the tick after it.
    pub(crate) came: Option<Tick>,
}

/// What a trigger asked of a team in a pass, carried out after it.
#[derive(Copy, Clone)]
pub(crate) enum TeamAction {
    Spawn { team: u16, zone: u16 },
    Disband(u16),
}

/// A read-only view of a team ([`World::trigger_team`]).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct TeamView<'a> {
    /// The team has been on the map and was not disbanded; with no members left it is destroyed.
    pub spawned: bool,
    /// A `SpawnTeam` found no room yet; the team tries again.
    pub waiting: bool,
    /// The members that were alive at the last run of the trigger stage.
    pub members: &'a [EntityId],
    /// The step of the list it is at; the length of the list when it is through.
    pub step: usize,
}

/// Checks the teams of a set of rules against its zones and variables.
pub(super) fn check(teams: &[Team], zones: usize, variables: usize) -> Result<(), TriggerError> {
    if teams.len() > MAX_TEAMS {
        return Err(TriggerError::TooManyTeams);
    }
    for (team, t) in teams.iter().enumerate() {
        let size: u64 = t.members.iter().map(|m| u64::from(m.1)).sum();
        if t.members.is_empty()
            || t.members.len() > MAX_TEAM_LINES
            || t.members.iter().any(|m| m.1 == 0)
            || size > u64::from(MAX_TEAM_SIZE)
        {
            return Err(TriggerError::TeamMembers { team });
        }
        if t.orders.len() > MAX_TEAM_ORDERS {
            return Err(TriggerError::TooManyTeamOrders { team });
        }
        for (step, o) in t.orders.iter().enumerate() {
            let ok = match *o {
                TeamOrder::MoveTo(zone) | TeamOrder::AttackMove(zone) => usize::from(zone) < zones,
                TeamOrder::Guard(ticks) | TeamOrder::Wait(ticks) => {
                    (1..=MAX_TEAM_TICKS).contains(&ticks)
                }
                TeamOrder::Loop(to) => usize::from(to) <= step,
                TeamOrder::SetVariable { variable, value } => {
                    usize::from(variable) < variables && (-MAX_VALUE..=MAX_VALUE).contains(&value)
                }
            };
            if !ok {
                return Err(TriggerError::TeamOrder { team, step });
            }
        }
    }
    Ok(())
}

/// The teams as part of the hash of the rules: nothing at all without teams, so the digest of rules
/// without them is what it was.
pub(super) fn write_rules_hash(teams: &[Team], h: &mut Fnv1a64) {
    if teams.is_empty() {
        return;
    }
    h.write_bytes(RULES_TAG);
    h.write_u64(len64(teams.len()));
    for t in teams {
        let Team {
            owner,
            members,
            orders,
        } = t;
        h.write_u8(owner.0);
        h.write_u64(len64(members.len()));
        for &(kind, count) in members {
            h.write_u32(u32::from(kind.0));
            h.write_u32(count);
        }
        h.write_u64(len64(orders.len()));
        for o in orders {
            match *o {
                TeamOrder::MoveTo(zone) => {
                    h.write_u8(0);
                    h.write_u32(u32::from(zone));
                }
                TeamOrder::AttackMove(zone) => {
                    h.write_u8(1);
                    h.write_u32(u32::from(zone));
                }
                TeamOrder::Guard(ticks) => {
                    h.write_u8(2);
                    h.write_u32(ticks);
                }
                TeamOrder::Wait(ticks) => {
                    h.write_u8(3);
                    h.write_u32(ticks);
                }
                TeamOrder::Loop(to) => {
                    h.write_u8(4);
                    h.write_u32(u32::from(to));
                }
                TeamOrder::SetVariable { variable, value } => {
                    h.write_u8(5);
                    h.write_u32(u32::from(variable));
                    h.write_i32(value);
                }
            }
        }
    }
}

/// The state of the teams at the end of section `t`: nothing at all without teams. Destructured without
/// `..`: a new field fails to compile until it is hashed.
pub(super) fn write_state_hash(teams: &[TeamState], h: &mut Fnv1a64) {
    if teams.is_empty() {
        return;
    }
    h.write_bytes(STATE_TAG);
    h.write_u64(len64(teams.len()));
    let zone = |h: &mut Fnv1a64, z: Option<u16>| match z {
        None => h.write_u8(0),
        Some(z) => {
            h.write_u8(1);
            h.write_u32(u32::from(z));
        }
    };
    for t in teams {
        let TeamState {
            spawned,
            waiting,
            members,
            step,
            begun,
            since,
            place,
            came,
        } = t;
        h.write_u8(u8::from(*spawned) | (u8::from(*begun) << 1));
        zone(h, *waiting);
        h.write_u64(len64(members.len()));
        for id in members {
            h.write_u32(id.index());
            h.write_u32(id.generation());
        }
        h.write_u32(u32::from(*step));
        h.write_u64(since.0);
        zone(h, *place);
        match came {
            None => h.write_u8(0),
            Some(tick) => {
                h.write_u8(1);
                h.write_u64(tick.0);
            }
        }
    }
}

/// The middle of a cell.
fn middle_of(cell: Cell) -> Vec2 {
    Vec2::new(
        Fx::from_i64(i64::from(cell.x)) + Fx::HALF,
        Fx::from_i64(i64::from(cell.y)) + Fx::HALF,
    )
}

/// Whether unit `i` is still on its way: it has a `Move` or `AttackMove`, or will go on with one after
/// the fight it is in. A unit at the end of a route to a place nobody can reach is not on its way (its
/// order never ends), and neither is one that gave its order up or was given something else to do.
pub(super) fn under_way(e: &Entities, i: usize) -> bool {
    let order = match e.order[i] {
        Order::Pursue(_) => e.eng[i].resume.unwrap_or(Order::Idle),
        order => order,
    };
    let stranded = e.route[i].state == RouteState::Stranded && e.route[i].unreachable;
    matches!(order, Order::Move(_) | Order::AttackMove(_)) && !stranded
}

impl World {
    /// Team `index` of the trigger rules; `None` if there is no such team.
    pub fn trigger_team(&self, index: usize) -> Option<TeamView<'_>> {
        let s = self.triggers.as_ref()?.teams.get(index)?;
        Some(TeamView {
            spawned: s.spawned,
            waiting: s.waiting.is_some(),
            members: &s.members,
            step: usize::from(s.step),
        })
    }

    /// Whether every member kind of `team` is a mobile unit of the unit table.
    pub(super) fn team_kinds_known(&self, team: &Team) -> bool {
        team.members.iter().all(|&(kind, _)| {
            self.units
                .get(kind)
                .is_some_and(|s| s.class() == UnitClass::Mobile)
        })
    }

    /// Takes the dead off the lists of the teams (the start of the stage). Returns the teams that lost
    /// their last member since the last run, one bit each ([`MAX_TEAMS`] is 64).
    pub(super) fn prune_teams(&self, teams: &mut [TeamState]) -> u64 {
        let mut ended = 0;
        for (k, s) in teams.iter_mut().enumerate() {
            let before = s.members.len();
            s.members.retain(|&id| self.live_index(id).is_some());
            if before > 0 && s.members.is_empty() {
                ended |= 1u64 << k;
            }
        }
        ended
    }

    /// What the teams do in a tick, after the trigger pass: the actions of the pass, then every team in
    /// file order. The rules and the state are out of the world meanwhile, so the units made here do not
    /// set the scratch flag `changed` (it must be false between steps); `came` tells the next pass.
    #[inline(never)]
    pub(super) fn run_teams(&mut self, tick: Tick, actions: &[TeamAction]) {
        let Some(mut t) = self.triggers.take() else {
            return;
        };
        let Triggers {
            rules,
            variables,
            teams,
            ..
        } = &mut *t;
        for a in actions {
            match *a {
                TeamAction::Spawn { team, zone } => {
                    let k = usize::from(team);
                    // One life at a time: a team that is on the map or waits for room is left alone.
                    if teams[k].members.is_empty() && teams[k].waiting.is_none() {
                        teams[k] = TeamState {
                            waiting: Some(zone),
                            since: tick,
                            came: teams[k].came,
                            ..TeamState::default()
                        };
                        self.bring_in(tick, &rules.teams[k], &rules.zones, &mut teams[k]);
                    }
                }
                // The units stay, with the order they have; the team forgets them.
                TeamAction::Disband(team) => {
                    let s = &mut teams[usize::from(team)];
                    *s = TeamState {
                        came: s.came,
                        ..TeamState::default()
                    };
                }
            }
        }
        for (k, (team, s)) in rules.teams.iter().zip(teams.iter_mut()).enumerate() {
            // Not again in the tick of its `SpawnTeam`.
            if s.waiting.is_some()
                && tick > s.since
                // The remainder first: a restored world may be at any tick, the last ones too.
                && (tick.0 % SPAWN_RETRY_TICKS + len64(k)).is_multiple_of(SPAWN_RETRY_TICKS)
            {
                self.bring_in(tick, team, &rules.zones, s);
            }
            if !s.members.is_empty() {
                self.advance_team(tick, team, &rules.zones, variables, s);
            }
        }
        self.triggers = Some(t);
    }

    /// The middle cell of a zone (the north-western one of an even side), on the map.
    fn zone_middle(&self, zone: Zone) -> Cell {
        let (width, height) = self.map_size();
        Cell::new(
            (zone.min.x + (zone.max.x - zone.min.x) / 2).min(width - 1),
            (zone.min.y + (zone.max.y - zone.min.y) / 2).min(height - 1),
        )
    }

    /// Tries to bring the waiting team `s` onto the map: every member that finds a cell comes, the others
    /// never do. When nobody finds one the team goes on waiting.
    fn bring_in(&mut self, tick: Tick, team: &Team, zones: &[Zone], s: &mut TeamState) {
        let Some(zone) = s.waiting else {
            return;
        };
        let members = self.spawn_members(team, self.zone_middle(zones[usize::from(zone)]));
        if !members.is_empty() {
            *s = TeamState {
                spawned: true,
                members,
                came: Some(tick),
                ..TeamState::default()
            };
        }
    }

    /// Makes the members of `team` round `middle`, each in the middle of a cell of its own. The search
    /// order is that of a factory's exit: rings of growing chessboard distance out to [`SPAWN_RADIUS`],
    /// each ring row by row from the north-west. The lines go in file order and each takes the first
    /// cells its kind may stand on ([`World::spawn_unit`]: no structure, ground its movement class can
    /// enter, no prop in its way) where no unit stands. What a cell refuses a kind for is its movement class
    /// only, so once a line ran out of cells the later lines of its class are not tried.
    fn spawn_members(&mut self, team: &Team, middle: Cell) -> Vec<EntityId> {
        let r = i64::from(SPAWN_RADIUS);
        let (mx, my) = (i64::from(middle.x), i64::from(middle.y));
        // The cells near the middle a unit stands on, sorted for the search below.
        let mut taken: Vec<(i64, i64)> = Vec::new();
        for i in 0..self.entities.len() {
            if self.entities.alive[i] && self.entities.cell[i] == NO_CELL {
                let pos = self.entities.pos[i];
                let (x, y) = (pos.x.floor_int(), pos.y.floor_int());
                if (x - mx).abs().max((y - my).abs()) <= r {
                    taken.push((x, y));
                }
            }
        }
        taken.sort_unstable();
        let (width, height) = self.map_size();
        let mut free: Vec<Option<Cell>> = Vec::new();
        for d in 0..=r {
            for y in (my - d)..=(my + d) {
                for x in (mx - d)..=(mx + d) {
                    if (x - mx).abs().max((y - my).abs()) != d
                        || taken.binary_search(&(x, y)).is_ok()
                    {
                        continue;
                    }
                    if let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y))
                        && x < width
                        && y < height
                    {
                        free.push(Some(Cell::new(x, y)));
                    }
                }
            }
        }
        let mut made = Vec::new();
        let mut no_room: Vec<Option<u16>> = Vec::new();
        for &(kind, count) in &team.members {
            let class = self.units.get(kind).and_then(|s| s.movement_class);
            if no_room.contains(&class) {
                continue;
            }
            let mut left = count;
            for slot in &mut free {
                if left == 0 {
                    break;
                }
                let Some(cell) = *slot else {
                    continue;
                };
                if let Some(id) = self.spawn_unit(kind, middle_of(cell), team.owner) {
                    made.push(id);
                    *slot = None;
                    left -= 1;
                }
            }
            if left > 0 {
                no_room.push(class);
            }
        }
        made
    }

    /// Goes on with the list of a team that has members: ends the step it is at when that is over and
    /// begins the next, as many as end in this tick, up to a second `Loop`.
    fn advance_team(
        &mut self,
        tick: Tick,
        team: &Team,
        zones: &[Zone],
        variables: &mut [i32],
        s: &mut TeamState,
    ) {
        let mut looped = false;
        while let Some(&order) = team.orders.get(usize::from(s.step)) {
            if let TeamOrder::Loop(to) = order {
                if looped {
                    return;
                }
                looped = true;
                s.step = to;
                s.begun = false;
                continue;
            }
            if !s.begun {
                s.begun = true;
                s.since = tick;
                self.begin_team_order(order, zones, s);
            }
            let lasted = tick.0.saturating_sub(s.since.0);
            let over = match order {
                // From the tick after it began on. (Who took the order is on its way at once, so this only
                // matters for a team of which nobody could take it.)
                TeamOrder::MoveTo(_) | TeamOrder::AttackMove(_) => {
                    lasted >= MARCH_LIMIT_TICKS || (lasted > 0 && self.team_arrived(s))
                }
                TeamOrder::Guard(ticks) | TeamOrder::Wait(ticks) => lasted >= u64::from(ticks),
                TeamOrder::SetVariable { variable, value } => {
                    variables[usize::from(variable)] = value;
                    true
                }
                // Taken above.
                TeamOrder::Loop(_) => return,
            };
            if !over {
                return;
            }
            s.step += 1;
            s.begun = false;
        }
    }

    /// Whether no living member is on its way any more.
    fn team_arrived(&self, s: &TeamState) -> bool {
        !s.members.iter().any(|&id| {
            self.live_index(id)
                .is_some_and(|i| under_way(&self.entities, i))
        })
    }

    /// Gives the members the order of a step that begins; nothing for a step without one.
    fn begin_team_order(&mut self, order: TeamOrder, zones: &[Zone], s: &mut TeamState) {
        match order {
            TeamOrder::MoveTo(zone) | TeamOrder::AttackMove(zone) => {
                let at = middle_of(self.zone_middle(zones[usize::from(zone)]));
                s.place = Some(zone);
                self.apply(Command::Order {
                    ids: s.members.clone(),
                    order: if matches!(order, TeamOrder::AttackMove(_)) {
                        Order::AttackMove(at)
                    } else {
                        Order::Move(at)
                    },
                    queued: false,
                });
            }
            TeamOrder::Guard(_) => {
                let place = s
                    .place
                    .map(|z| middle_of(self.zone_middle(zones[usize::from(z)])));
                for &id in &s.members {
                    let Some(i) = self.live_index(id) else {
                        continue;
                    };
                    let here = self.entities.pos[i];
                    let post = place
                        .filter(|&p| here.distance_squared(p) > HOLD_NEAR * HOLD_NEAR)
                        .unwrap_or(here);
                    self.apply(Command::Order {
                        ids: vec![id],
                        order: Order::Guard(GuardTarget::Point(post)),
                        queued: false,
                    });
                }
            }
            TeamOrder::Wait(_) | TeamOrder::Loop(_) | TeamOrder::SetVariable { .. } => {}
        }
    }
}
