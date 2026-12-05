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
//! **When.** Not before the match has begun ([`World::match_begun`]) and not after its result is
//! decided; in a world without match rules from the first tick on.
//!
//! **Determinism.** Integers only, vectors in file order, no maps. A world without trigger rules
//! pays one test of an `Option` per step and hashes as before (section `t` is written only when the
//! world has trigger rules).

use sf_math::hash::Fnv1a64;

use crate::checksum::len64;
use crate::ids::{PlayerId, Tick};
use crate::world::{ConfigError, World};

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
}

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
}

/// What a trigger does when it fires. `Win` and `Lose` come with WP10.2d (into the outcome).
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
}

/// The compiled trigger rules: the variables with their start values and the triggers in file
/// order. Built only through [`TriggerRules::new`], which checks every index and range.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TriggerRules {
    variables: Vec<i32>,
    triggers: Vec<Trigger>,
}

fn in_range(v: i32) -> bool {
    (-MAX_VALUE..=MAX_VALUE).contains(&v)
}

impl TriggerRules {
    /// Checks and keeps the rules.
    pub fn new(variables: Vec<i32>, triggers: Vec<Trigger>) -> Result<TriggerRules, TriggerError> {
        if variables.len() > MAX_VARIABLES {
            return Err(TriggerError::TooManyVariables);
        }
        if let Some(variable) = variables.iter().position(|&v| !in_range(v)) {
            return Err(TriggerError::StartOutOfRange { variable });
        }
        if triggers.len() > MAX_TRIGGERS {
            return Err(TriggerError::TooManyTriggers);
        }
        let known = |v: u16| usize::from(v) < variables.len();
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
                    Condition::MoneyAtLeast { .. } => {}
                }
            }
            for a in &t.actions {
                let (variable, value) = match *a {
                    Action::SetVariable { variable, value } => (variable, value),
                    Action::AddVariable { variable, amount } => (variable, amount),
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
            variables,
            triggers,
        })
    }

    /// The start values of the variables, in file order.
    pub fn variables(&self) -> &[i32] {
        &self.variables
    }

    /// The triggers, in file order.
    pub fn triggers(&self) -> &[Trigger] {
        &self.triggers
    }

    /// The rules as hash input. Destructured without `..`: a new rule fails to compile until it is
    /// hashed.
    pub(crate) fn write_hash(&self, h: &mut Fnv1a64) {
        let TriggerRules {
            variables,
            triggers,
        } = self;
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
                }
            }
        }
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
    /// The variables, in file order.
    pub(crate) variables: Vec<i32>,
    /// One per trigger, in file order.
    pub(crate) state: Vec<TriggerState>,
    // Zones, `bound` (named objects) and `removed` come with WP10.2b.
    /// Test only: the tick and the number of live entities at each run of the stage, to show
    /// where the stage sits in the step. Not state, not hashed.
    #[cfg(test)]
    pub(crate) probe: Vec<(Tick, u32)>,
}

impl PartialEq for Triggers {
    /// Destructured without `..`: a new field fails to compile until it is compared (or, like the
    /// probe, deliberately left out).
    fn eq(&self, other: &Triggers) -> bool {
        let Triggers {
            rules,
            variables,
            state,
            #[cfg(test)]
                probe: _,
        } = self;
        *rules == other.rules && *variables == other.variables && *state == other.state
    }
}

impl Eq for Triggers {}

impl Triggers {
    fn new(rules: TriggerRules) -> Triggers {
        Triggers {
            variables: rules.variables.clone(),
            state: vec![TriggerState::default(); rules.triggers.len()],
            rules,
            #[cfg(test)]
            probe: Vec::new(),
        }
    }

    /// Section `t`: the rules, then the variables, then the state of every trigger in file order.
    /// The state is destructured without `..`: a new field fails to compile until it is hashed.
    pub(crate) fn write_hash(&self, h: &mut Fnv1a64) {
        // Every field named: a new one (WP10.2b's `bound`) fails to compile until it is hashed.
        let Triggers {
            rules,
            variables,
            state,
            // Test only, not state.
            #[cfg(test)]
                probe: _,
        } = self;
        h.write_bytes(SECTION_TAG);
        rules.write_hash(h);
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
    }
}

impl World {
    /// The same world with trigger rules (WP10.2a, `docs/rules/triggers.md`). Give them after the
    /// match rules, if any: [`ConfigError::Triggers`] after the world has started or twice.
    pub fn with_triggers(mut self, rules: TriggerRules) -> Result<World, ConfigError> {
        if self.tick != Tick::ZERO
            || self.entities.len() != 0
            || !self.queue.is_empty()
            || self.triggers.is_some()
        {
            return Err(ConfigError::Triggers);
        }
        self.triggers = Some(Box::new(Triggers::new(rules)));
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
            return;
        }
        let Some(mut t) = self.triggers.take() else {
            return;
        };
        #[cfg(test)]
        t.probe.push((tick, self.live));
        let Triggers {
            rules,
            variables,
            state,
            #[cfg(test)]
                probe: _,
        } = &mut *t;
        for (trigger, st) in rules.triggers.iter().zip(state.iter_mut()) {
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
                };
                if level {
                    levels |= bit;
                    if st.levels & bit == 0 {
                        happened = true;
                    }
                }
            }
            st.levels = levels;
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
            });
            if !holds {
                continue;
            }
            for a in &trigger.actions {
                match *a {
                    Action::SetVariable { variable, value } => {
                        variables[usize::from(variable)] = value;
                    }
                    Action::AddVariable { variable, amount } => {
                        let v = &mut variables[usize::from(variable)];
                        // Both within MAX_VALUE, so the sum fits an i64 and the clamp is exact.
                        *v = (i64::from(*v) + i64::from(amount))
                            .clamp(i64::from(-MAX_VALUE), i64::from(MAX_VALUE))
                            as i32;
                    } // `Win` and `Lose` (WP10.2d) go here: verdicts handed to the outcome.
                }
            }
            st.fired = st.fired.saturating_add(1);
            st.pending = false;
            st.since = tick;
            // With the new `since` every `Time` event is false again (its ticks are at least one
            // or it never drops): clear its level, so it can make an edge when it is reached again.
            for (k, e) in trigger.events.iter().enumerate() {
                if matches!(e, Event::Time(n) if *n > 0) {
                    st.levels &= !(1u16 << k);
                }
            }
            if trigger.lifetime == Lifetime::Once {
                st.done = true;
            }
        }
        self.triggers = Some(t);
    }
}

#[cfg(test)]
mod tests;
