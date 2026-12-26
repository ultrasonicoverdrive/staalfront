//! Section `T`: the trigger state (WP10.2c, `docs/rules/save.md`). The variables, the bound named
//! objects, the state of every trigger in file order, whether the stage has evaluated and, only when the
//! rules have teams, the state of every team (WP12.8-4). Empty in a
//! world without trigger rules. The rules are rules (in the rules digest, as the digest
//! `Triggers::new` made of them); what is derived is named in [`save`].

use sf_math::bytes::{ByteReader, ByteWriter};

use super::{SaveError, SaveResult, ensure, get_ids, get_opt_tick, put_ids, put_opt_tick};
use crate::entities::Entities;
use crate::ids::{EntityId, Tick};
use crate::terrain::NO_CELL;
use crate::triggers::teams::{Team, TeamOrder, TeamState};
use crate::triggers::{DetectState, Event, Lifetime, MAX_VALUE, TriggerState, Triggers, Zone};

/// Every saved field; destructured without `..`.
pub(crate) fn save(w: &mut ByteWriter, t: &Triggers) -> SaveResult<()> {
    let Triggers {
        // Rules: from the fresh world, in the rules digest.
        rules: _,
        // Derived: the hash of the rules, made by `Triggers::new` of the fresh world.
        digest: _,
        variables,
        state,
        // Derived: rebuilt by `Triggers::new` from the zones (rules) and the map size (rules).
        zone_grid: _,
        bound,
        evaluated,
        // Scratch: false between steps (the stage clears it at its end and in the ticks it does not
        // evaluate; only `note_loss`/`note_gain`, inside a step before the stage, set it).
        changed: _,
        // Scratch of the step (WP10.3a): the notes of the last stage, for the host only.
        notes: _,
        // Derived from the rules (WP10.3a).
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
    } = t;
    // Not in `Triggers` at all, so nothing to name: the watched-zone list and the zone occupancy
    // (`ZoneWatch`) are made fresh in each run of the stage, and `removed` (WP10.2b's word for a
    // removal in the tick) is the `changed` flag above.
    w.usize(variables.len())?;
    for &v in variables {
        w.i32(v);
    }
    w.usize(bound.len())?;
    for b in bound {
        match *b {
            None => w.u8(0),
            Some(id) => {
                w.u8(1);
                w.u32(id.index());
                w.u32(id.generation());
            }
        }
    }
    w.usize(state.len())?;
    for s in state {
        let TriggerState {
            done,
            pending,
            levels,
            since,
            fired,
        } = *s;
        w.bool(done);
        w.bool(pending);
        w.u16(levels);
        w.u64(since.0);
        w.u32(fired);
    }
    w.bool(*evaluated);
    // Nothing at all without teams, not even a count: the reader knows it from the rules, and the bytes
    // of every world without teams are the ones format 8 had.
    for t in teams {
        save_team(w, t)?;
    }
    // Likewise (WP12.9-3): one entry per `Detected` event, none without one.
    for d in detect {
        let DetectState { seen, last } = *d;
        w.u32(seen);
        put_opt_tick(w, last);
    }
    Ok(())
}

/// One team, every field; destructured without `..`.
fn save_team(w: &mut ByteWriter, t: &TeamState) -> SaveResult<()> {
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
    w.bool(*spawned);
    put_opt_zone(w, *waiting);
    put_ids(w, members)?;
    w.u16(*step);
    w.bool(*begun);
    w.u64(since.0);
    put_opt_zone(w, *place);
    put_opt_tick(w, *came);
    Ok(())
}

fn read_team(r: &mut ByteReader<'_>) -> SaveResult<TeamState> {
    Ok(TeamState {
        spawned: r.bool()?,
        waiting: get_opt_zone(r)?,
        members: get_ids(r)?,
        step: r.u16()?,
        begun: r.bool()?,
        since: Tick(r.u64()?),
        place: get_opt_zone(r)?,
        came: get_opt_tick(r)?,
    })
}

fn put_opt_zone(w: &mut ByteWriter, zone: Option<u16>) {
    w.bool(zone.is_some());
    if let Some(z) = zone {
        w.u16(z);
    }
}

fn get_opt_zone(r: &mut ByteReader<'_>) -> SaveResult<Option<u16>> {
    Ok(if r.bool()? { Some(r.u16()?) } else { None })
}

/// The trigger state of a world at tick `now` whose entities are restored. Refused when it is not one
/// the trigger stage leaves (the checks, each with its writer, are in `docs/rules/save.md`).
pub(crate) fn restore(
    r: &mut ByteReader<'_>,
    t: &mut Triggers,
    now: Tick,
    entities: &Entities,
) -> SaveResult<()> {
    let n = r.count(4)?;
    let mut variables = Vec::with_capacity(n);
    for _ in 0..n {
        variables.push(r.i32()?);
    }
    let n = r.count(1)?;
    let mut bound: Vec<Option<EntityId>> = Vec::with_capacity(n);
    for _ in 0..n {
        bound.push(match r.u8()? {
            0 => None,
            1 => Some(EntityId::new(r.u32()?, r.u32()?)),
            _ => return Err(SaveError::Corrupt("unknown bound object tag")),
        });
    }
    let n = r.count(16)?;
    let mut state = Vec::with_capacity(n);
    for _ in 0..n {
        state.push(TriggerState {
            done: r.bool()?,
            pending: r.bool()?,
            levels: r.u16()?,
            since: Tick(r.u64()?),
            fired: r.u32()?,
        });
    }
    let evaluated = r.bool()?;
    let teams = (0..t.rules.teams().len())
        .map(|_| read_team(r))
        .collect::<SaveResult<Vec<TeamState>>>()?;
    let detect = (0..t.detect.len())
        .map(|_| {
            Ok(DetectState {
                seen: r.u32()?,
                last: get_opt_tick(r)?,
            })
        })
        .collect::<SaveResult<Vec<DetectState>>>()?;

    let rules = &t.rules;
    ensure(
        variables.len() == rules.variables().len()
            && bound.len() == rules.objects().len()
            && state.len() == rules.triggers().len(),
        "the trigger counts are not the rules'",
    )?;
    // `AddVariable` clamps, `SetVariable` takes a checked value, the start values are checked.
    ensure(
        variables
            .iter()
            .all(|v| (-MAX_VALUE..=MAX_VALUE).contains(v)),
        "a trigger variable outside its bound",
    )?;
    // Bit `k` is the level of event `k`; there are at most 16 events.
    ensure(
        state
            .iter()
            .zip(rules.triggers())
            .all(|(s, tr)| tr.events.len() >= 16 || s.levels >> tr.events.len() == 0),
        "a trigger level of an event the trigger does not have",
    )?;
    // `done` is set only in the firing of a `Once` trigger, which is its first and last.
    ensure(
        state
            .iter()
            .zip(rules.triggers())
            .all(|(s, tr)| !s.done || (tr.lifetime == Lifetime::Once && s.fired == 1)),
        "a trigger done that is not a Once trigger fired once",
    )?;
    // And a `Once` trigger that fired is done (it is never evaluated again).
    ensure(
        state
            .iter()
            .zip(rules.triggers())
            .all(|(s, tr)| tr.lifetime != Lifetime::Once || s.done || s.fired == 0),
        "a Once trigger that fired and is not done",
    )?;
    // A firing clears `pending`, and a done trigger is never evaluated again.
    ensure(
        state.iter().all(|s| !(s.done && s.pending)),
        "a trigger pending and done",
    )?;
    // `since` is the tick of the last firing, a tick that ran; 0 before the first.
    ensure(
        state.iter().all(|s| {
            if s.fired > 0 {
                s.since < now
            } else {
                s.since == Tick::ZERO
            }
        }),
        "a trigger armed at a tick that does not fit its firings",
    )?;
    let slots = entities.len();
    ensure(
        bound
            .iter()
            .flatten()
            .all(|id| (id.index() as usize) < slots),
        "a bound object outside the entity slots",
    )?;
    // A bound id was live when it was bound; its slot's generation only grows after that.
    ensure(
        bound
            .iter()
            .flatten()
            .all(|id| id.generation() <= entities.generation[id.index() as usize]),
        "a bound object newer than its slot",
    )?;
    // A bound id whose slot still holds it (same generation, alive) is the entity the binding found:
    // the object's owner and kind, a structure for a structure object and a unit for a unit object.
    let rules_objects = rules.objects();
    ensure(
        bound.iter().zip(rules_objects).all(|(b, o)| {
            b.is_none_or(|id| {
                let i = id.index() as usize;
                entities.generation[i] != id.generation()
                    || !entities.alive[i]
                    || (entities.owner[i] == o.owner
                        && entities.kind[i] == o.kind
                        && (entities.cell[i] != NO_CELL) == o.is_structure)
            })
        }),
        "a bound object that is not the object's owner and kind",
    )?;
    // The binding never gives one entity to two objects (`find_unit` skips the taken ones, and a
    // structure is one per cell).
    ensure(
        bound
            .iter()
            .enumerate()
            .all(|(k, b)| b.is_none() || !bound[..k].contains(b)),
        "two objects bound to one entity",
    )?;
    // Before the first evaluation nothing has changed: the start values, every trigger at rest. The
    // stage evaluates in a step, so a world that has run no step has not evaluated. (A bound object
    // at tick 0 is refused by the slot check above: there are no slots yet.)
    let rest = variables.as_slice() == rules.variables()
        && state.iter().all(|s| *s == TriggerState::default())
        && teams.iter().all(|s| *s == TeamState::default())
        && detect.iter().all(|s| *s == DetectState::default());
    ensure(
        (evaluated || rest) && (now > Tick::ZERO || !evaluated),
        "a trigger state before the first step or evaluation",
    )?;
    // `seen` stops one past `seen_for` and counts ticks that ran; `last` is a tick that ran.
    let events = rules.triggers().iter().flat_map(|tr| &tr.events);
    let seen_for = events.filter_map(|e| match *e {
        Event::Detected { seen_for, .. } => Some(seen_for),
        _ => None,
    });
    ensure(
        detect.iter().zip(seen_for).all(|(d, seen_for)| {
            d.seen <= seen_for + 1
                && u64::from(d.seen) <= now.0
                && d.last.is_none_or(|last| last < now)
        }),
        "a detection state that does not fit its event",
    )?;
    for (s, team) in teams.iter().zip(rules.teams()) {
        check_team(s, team, rules.zones(), now, entities)?;
    }
    // A unit is a member once: every life makes its own units.
    let mut ids: Vec<EntityId> = teams.iter().flat_map(|s| &s.members).copied().collect();
    ids.sort_unstable();
    ensure(
        ids.windows(2).all(|p| p[0] != p[1]),
        "a unit twice in the teams",
    )?;
    t.teams = teams;
    t.detect = detect;
    t.variables = variables;
    t.bound = bound;
    t.state = state;
    t.evaluated = evaluated;
    // Scratch, not saved; the fresh world's is already false (`Triggers::new`), so this only says so.
    t.changed = false;
    Ok(())
}

/// The checks of one team's state at tick `now` (WP12.8-4, `docs/rules/save.md`): it is one
/// `World::run_teams` leaves. Everything that is an index later (a zone, a step, a slot) is checked here.
fn check_team(
    s: &TeamState,
    team: &Team,
    zones: &[Zone],
    now: Tick,
    entities: &Entities,
) -> SaveResult<()> {
    ensure(
        s.waiting.is_none_or(|z| usize::from(z) < zones.len()),
        "a team waits for a zone that does not exist",
    )?;
    // `Disband` and a `SpawnTeam` without room leave everything but `came` (and, waiting, `since`) at rest;
    // who finds room does not wait any more.
    let at_rest = TeamState {
        waiting: s.waiting,
        since: if s.waiting.is_some() {
            s.since
        } else {
            Tick::ZERO
        },
        came: s.came,
        ..TeamState::default()
    };
    ensure(
        if s.spawned {
            s.waiting.is_none()
        } else {
            *s == at_rest
        },
        "a team that is not on the map and not at rest",
    )?;
    // A team on the map came, and nothing happened in a tick that did not run.
    ensure(
        (!s.spawned || s.came.is_some()) && s.came.is_none_or(|c| c < now),
        "a team that came at a tick that did not run",
    )?;
    // The step or the wait began in a tick that ran, not before the team last came. Nothing began yet in a
    // list without a step to begin (empty, or only a `Loop`).
    let nothing_began = !s.begun && s.waiting.is_none() && s.since == Tick::ZERO;
    ensure(
        nothing_began || (s.since < now && s.came.is_none_or(|c| c <= s.since)),
        "a team whose step began at a tick that does not fit",
    )?;
    // Between ticks the list stands at a step that lasts and has begun, at the second `Loop` of a tick, or
    // at its end.
    let order = team.orders.get(usize::from(s.step));
    let fits = match order {
        Some(
            TeamOrder::MoveTo(_)
            | TeamOrder::AttackMove(_)
            | TeamOrder::Guard(_)
            | TeamOrder::Wait(_),
        ) => s.begun,
        Some(TeamOrder::Loop(_)) => !s.begun,
        Some(TeamOrder::SetVariable { .. }) => false,
        None => !s.begun && usize::from(s.step) == team.orders.len(),
    };
    ensure(
        !s.spawned || fits,
        "a team at a step its list cannot stand at",
    )?;
    // The place is the zone of a march of the list; at a march that began, of that one.
    ensure(
        match (order, s.place) {
            (Some(TeamOrder::MoveTo(z) | TeamOrder::AttackMove(z)), place) if s.begun => {
                place == Some(*z)
            }
            (_, None) => true,
            (_, Some(z)) => team.orders.iter().any(
                |o| matches!(*o, TeamOrder::MoveTo(to) | TeamOrder::AttackMove(to) if to == z),
            ),
        },
        "a team at a place its list does not go to",
    )?;
    let size: u32 = team.members.iter().map(|m| m.1).sum();
    ensure(
        s.members.len() <= size as usize,
        "a team with more members than its rules have",
    )?;
    let slots = entities.len();
    ensure(
        s.members.iter().all(|id| (id.index() as usize) < slots),
        "a team member outside the entity slots",
    )?;
    // A member was alive when it came; its slot's generation only grows after that.
    ensure(
        s.members
            .iter()
            .all(|id| id.generation() <= entities.generation[id.index() as usize]),
        "a team member newer than its slot",
    )?;
    // One that is dead stays on the list until the next stage; one that lives is what the team brought.
    ensure(
        s.members.iter().all(|id| {
            let i = id.index() as usize;
            entities.generation[i] != id.generation()
                || !entities.alive[i]
                || (entities.owner[i] == team.owner
                    && team.members.iter().any(|m| m.0 == entities.kind[i]))
        }),
        "a team member that is not one of the team's units",
    )
}

/// The coverage record of the section (`World::save_coverage`).
pub(crate) fn coverage(t: &Triggers, out: &mut Vec<&'static str>) {
    let mut add = |name: &'static str, on: bool| {
        if on && !out.contains(&name) {
            out.push(name);
        }
    };
    add("triggers.variables", t.variables != t.rules.variables());
    add("triggers.bound", t.bound.iter().any(Option::is_some));
    add("triggers.done", t.state.iter().any(|s| s.done));
    add("triggers.pending", t.state.iter().any(|s| s.pending));
    add("triggers.levels", t.state.iter().any(|s| s.levels != 0));
    add(
        "triggers.since",
        t.state.iter().any(|s| s.since != Tick::ZERO),
    );
    add("triggers.fired", t.state.iter().any(|s| s.fired > 0));
    add("triggers.evaluated", t.evaluated);
    let mut team = |name: &'static str, on: &dyn Fn(&TeamState) -> bool| {
        add(name, t.teams.iter().any(on));
    };
    team("teams.spawned", &|s| s.spawned);
    team("teams.waiting", &|s| s.waiting.is_some());
    team("teams.members", &|s| !s.members.is_empty());
    team("teams.step", &|s| s.step > 0);
    team("teams.begun", &|s| s.begun);
    team("teams.since", &|s| s.since != Tick::ZERO);
    team("teams.place", &|s| s.place.is_some());
    team("teams.came", &|s| s.came.is_some());
    add("detect.seen", t.detect.iter().any(|d| d.seen > 0));
    add("detect.last", t.detect.iter().any(|d| d.last.is_some()));
}
