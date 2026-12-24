//! Section `T`: the trigger state (WP10.2c, `docs/rules/save.md`). The variables, the bound named
//! objects, the state of every trigger in file order and whether the stage has evaluated. Empty in a
//! world without trigger rules. The rules are rules (in the rules digest, as the digest
//! `Triggers::new` made of them); what is derived is named in [`save`].

use sf_math::bytes::{ByteReader, ByteWriter};

use super::{SaveError, SaveResult, ensure};
use crate::entities::Entities;
use crate::ids::{EntityId, Tick};
use crate::terrain::NO_CELL;
use crate::triggers::{Lifetime, MAX_VALUE, TriggerState, Triggers};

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
        // Empty here: `check_unsaved_sections` refuses a world with teams (WP12.8-2).
        teams: _,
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
    Ok(())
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
        && state.iter().all(|s| *s == TriggerState::default());
    ensure(
        (evaluated || rest) && (now > Tick::ZERO || !evaluated),
        "a trigger state before the first step or evaluation",
    )?;
    t.variables = variables;
    t.bound = bound;
    t.state = state;
    t.evaluated = evaluated;
    // Scratch, not saved; the fresh world's is already false (`Triggers::new`), so this only says so.
    t.changed = false;
    Ok(())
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
}
