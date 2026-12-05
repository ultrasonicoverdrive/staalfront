# Triggers in the simulation (WP10.2a)

A mission's triggers (`mission.md`) run in `sf_sim::triggers`. This file is the rule for the runtime. WP10.2a
is the core; what is still missing is listed at the end. Design: the WP10.2 design memo, decision Tijmen
02-12-2026 (edge plus latch). Tests: `crates/sf_sim/src/triggers/tests.rs`.

## The rules

`TriggerRules::new(variables, triggers)` takes compiled rules: no strings, only indices and `PlayerId`s. It
re-checks every index and range, so the simulation does not trust whoever compiled them (the bridge, WP10.2e):

* at most 256 variables, each start value within ±1,000,000 (`MAX_VALUE`);
* at most 256 triggers; each has 1 to 16 events (a trigger without events could never fire), at most 16
  conditions and at most 16 actions;
* every variable index names a variable; every value of a condition or action is within ±`MAX_VALUE`.

**Players are not checked.** A `PlayerId` the world does not know reads 0 credits and full power, so a trigger
that names one is silently dead. The bridge (WP10.2e) must only compile players of the mission.

A trigger has a lifetime: `Once` or `Persistent`. `World::with_triggers` gives the rules to a world: once,
before the world starts, after the match rules (`with_match` refuses a world that already has triggers).

## The firing rule

At each evaluation every event of a trigger has a **level**, true or false.

* An event **happens** when its level goes from false to true. All levels start false, so an event that is
  true from the start happens at the first evaluation. `Always` happens at every evaluation.
* An event that happened makes the trigger **pending** (the latch). Any one of its events is enough, and the
  edge is per event: event B going from false to true fires a persistent trigger again while event A stays
  true (`a_second_event_edges_while_the_first_stays_true`).
* A pending trigger **fires** at the first evaluation where all its conditions hold. An event that happens
  while a condition is false is not lost: the trigger fires later, when the conditions hold.
* On firing: the actions run in file order, `fired` goes up by one (saturating), `pending` is cleared and
  `since` becomes the tick. A `Once` trigger is then **done** and never evaluated again.
* A `Persistent` trigger needs a new false-to-true edge before it fires again. A level that stays true does
  not fire it again. A persistent `Always` fires in every tick its conditions hold.

## Order in the tick

One stage, `World::run_triggers`, between `reap` (the dead are removed) and `evaluate_match` (the outcome):

* after movement and combat, so the world events of WP10.2b see where bodies ended and the dead are gone;
* before the outcome, so a trigger verdict (WP10.2d) and a goal defeat of the same tick are decided together.

Triggers run in file order, in one pass, with no fixpoint. A later trigger sees the variable writes of an
earlier one in the same tick; an earlier one sees them in the next tick.

The stage does not run before the match has begun (`Outcome::begun`) and does not run once the result is
decided. The match begins in the outcome check, after the stage, so the first evaluation is in the tick after
it began. The tick of the result still has its evaluation (the stage comes first). In a world without match
rules the stage runs from tick 0. A world whose match never begins never runs its triggers.

`Time` counts from world tick 0 (`since` starts at 0), not from the begin of the match: the time before the
begin also runs, and a `Time(n)` with `n` at or below the begin tick fires at the first evaluation. A mission
sets `n` accordingly (`time_counts_from_world_tick_zero_in_a_match`).

## Events (WP10.2a)

| Event | Level |
|---|---|
| `Always` | always true, and happens at every evaluation |
| `Time(ticks)` | `tick - since >= ticks`. Counted from `since`: tick 0, or the tick the trigger last fired. On firing the levels of the trigger's `Time` events are cleared (with the new `since` they are false), so a persistent `Time(600)` fires every 600 ticks and `Time(1)` every tick. `Time(0)` is true from the start and never goes false, so it fires once |
| `MoneyAtLeast { player, credits }` | the player's credits (`World::credits`) are at least `credits` |
| `PowerShortage(player)` | `World::power_speed_permille(player) < 1000`. Power is recounted at the start of the step, before the commands: a consumer placed in tick `t` counts from tick `t + 1` |

## Conditions (WP10.2a)

`VariableIs`, `VariableAtLeast`, `VariableAtMost` (inclusive), `MoneyAtLeast { player, credits }` (inclusive).
They read the variables as they are at that moment in the pass.

## Actions (WP10.2a)

* `SetVariable { variable, value }`.
* `AddVariable { variable, amount }`: the result is clamped to ±1,000,000 (`MAX_VALUE`). It never wraps and
  never panics.

## Checksum and save

Section `t` (tag `sf_sim/triggers/v1`), after `v`, is written **only when the world has trigger rules**: a
digest of the rules, then the variables, then per trigger `done`, `pending`, `levels`, `since` and `fired`.
A world without trigger rules hashes exactly as before (`worlds_without_triggers_hash_as_before` pins two
literals that are the same on the code before WP10.2a).

`World::save` refuses a world with trigger rules with `SaveError::Unsupported("triggers")` until the save
section exists (WP10.2c).

## Cost

A world without trigger rules pays one test of an `Option` per step. This is argued from the code (the stage
is a small inline function that tests `self.triggers.is_some()`), not measured; the perf test is WP10.2b.

## The test probe

`Triggers` has a `#[cfg(test)]` field `probe` (tick and live count at each run of the stage) for the test of
the stage's place. It is not state: not in `PartialEq` (written out by hand), not in the hash. WP10.2c must
leave it out of the save section too (name it as `probe: _` in its destructure).

## Still missing

* **WP10.2b**: zones and `EnterZone`, named objects, `Destroyed`, `ObjectStanding`, `AllDestroyed`, `Built`,
  the perf test.
* **WP10.2c**: the save section `T`, its restore checks, the rules digest, save format 7.
* **WP10.2d**: the actions `Win` and `Lose` into the outcome.
* **WP10.2e**: the vocabulary changes, `sf_bridge::mission_triggers`, the narrowed bridge refusal (the bridge
  refuses every mission with triggers until then), the two pinned scenarios.
* **WP10.3**: every other action, and teams.
