# Triggers in the simulation (WP10.2a, WP10.2b, WP10.2e, WP10.3a, WP12.8-2)

A mission's triggers (`mission.md`) run in `sf_sim::triggers`. This file is the rule for the runtime. WP10.2a
is the core, WP10.2b the events that read the world (zones, named objects, `Destroyed`, `AllDestroyed`,
`Built`), WP10.2d the verdicts, WP10.2e the mission file's vocabulary and `sf_bridge::mission_triggers` (see
*From the mission file* below); what is still missing is listed at the end. Design: the WP10.2 design memo,
decision Tijmen 02-12-2026 (edge plus latch). Tests: `crates/sf_sim/src/triggers/tests.rs` and, for 10.2b, `crates/sf_sim/src/triggers/tests/world_events.rs`.

## The rules

`TriggerRules::new(zones, objects, variables, triggers)` takes compiled rules: no strings, only indices and
`PlayerId`s. It re-checks every index and range, so the simulation does not trust whoever compiled them (the
bridge, WP10.2e):

* at most 256 variables, each start value within ±1,000,000 (`MAX_VALUE`);
* at most 256 triggers; each has 1 to 16 events (a trigger without events could never fire), at most 16
  conditions and at most 16 actions;
* every variable index names a variable; every value of a condition or action is within ±`MAX_VALUE`;
* **zones** (WP10.2b): at most 64 (`MAX_ZONES`), each a rectangle of cells with both corners included (`min` is
  the north-west cell, `max` the south-east one); `min` must not lie east or south of `max` (a one-cell zone has
  both equal), and both corners must lie below `MAX_MAP_SIDE` (1024). A zone may reach past the edge of the
  actual map: only its cells inside the map can hold a unit;
* **named objects** (WP10.2b): at most 256 (`MAX_OBJECTS`), each `(owner, kind, cell, is_structure)` with the
  cell below `MAX_MAP_SIDE`;
* every zone index of an `EnterZone` and every object index of a `Destroyed` or `ObjectStanding` names one;
* **teams** (WP12.8-2, `TriggerRules::with_teams`; `new` is the same without teams): see *Teams*.

**Players are not checked.** A `PlayerId` the world does not know reads 0 credits and full power, so a trigger
that names one is silently dead. The bridge (`mission_triggers`, WP10.2e) refuses a player the mission does not
list, naming it. There is **no owner of a trigger**: every event names its own player (`EnterZone { zone,
player }`), so one trigger can mix players.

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

* after movement and combat, so `EnterZone` sees where bodies ended and `Destroyed` and `AllDestroyed` see the
  dead gone (a stage placed before the movement fires an `EnterZone` one tick late:
  `a_unit_walking_in_out_and_in_fires_twice` compares the firing with the position after the step);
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

## Events

| Event | Level |
|---|---|
| `Always` | always true, and happens at every evaluation |
| `Time(ticks)` | `tick - since >= ticks`. Counted from `since`: tick 0, or the tick the trigger last fired. On firing the levels of the trigger's `Time` events are cleared (with the new `since` they are false), so a persistent `Time(600)` fires every 600 ticks and `Time(1)` every tick. `Time(0)` is true from the start and never goes false, so it fires once |
| `MoneyAtLeast { player, credits }` | the player's credits (`World::credits`) are at least `credits` |
| `PowerShortage(player)` | `World::power_speed_permille(player) < 1000`. Power is recounted at the start of the step, before the commands: a consumer placed in tick `t` counts from tick `t + 1` |
| `EnterZone { zone, player }` (10.2b) | at least one live **unit** of `player` stands in the zone, by the cell of its position after the movement of the tick. A unit is an entity that occupies no cell: structures do not count, and neither do the units of other players. The event happens on each false-to-true edge: a unit that walks in, out and in again makes two. A unit that stands in the zone at the first evaluation makes the first edge there |
| `Destroyed(object)` (10.2b) | the entity the named object was bound to is gone, **by any way**: killed, sold (it leaves when the sale time is over), removed by a command. An object that could not be bound counts as destroyed from the first evaluation. Once true it stays true |
| `AllDestroyed(player)` (10.2b) | the player owns nothing that counts for `Goal::NothingLeft`: no structure that stands and no armed unit (`World::owns_anything`, which asks `answers(Question::Anything)` of `outcome.rs`, the code `NothingLeft` itself uses). Looked at only in a tick where what the players own changed (the `changed` flag: an entity left or was created, a structure was completed or began its sale) and at the first evaluation. The level is always the answer of the last look, and every change that can flip the answer makes a look, so a player who has nothing, gains something and loses it again makes the edge twice |
| `Built { player, kind }` (10.2b) | **momentary**: a structure of `kind` was completed for `player` (`World::completions`) or a unit of `kind` was produced for it (`World::produced`) in this tick. It happens in every tick it is true, not only on an edge, so two completions in consecutive ticks fire a persistent trigger twice. A start object placed by `PlaceStructure` is not a completion and does not fire it |

The event `TeamDestroyed(team)` (WP12.8-2) is described under *Teams*, the event `Detected` (WP12.9-3) below.

## Detected (WP12.9-3)

`Detected { player, by, seen_for, pause }`: the watcher `by` notices the intruder `player`. In the mission file
`Detected(player: 0, by: 1, seen_for: 40, pause: 400)`. Code `crates/sf_sim/src/triggers/detect.rs`, tests
`crates/sf_sim/src/triggers/tests/detect.rs`. It is **momentary**, as `Built`: it happens in a tick or it does not.

* **Sighting.** `by` has had at least one live **unit** of `player` in sight in `seen_for` evaluations in a row
  (ticks). It happens in the `seen_for`th, once; a new one needs a tick without sight first. In sight is the measure
  of the targeting gate (`vision.md`, *Measured to the edge*): the cell of the unit, or a neighbour cell its body
  reaches, is visible to `by` (its units and structures give sight, shared vision included). So a unit `by` may open
  fire on is seen. Which unit of `player` is in sight may change during the episode. Structures of `player` do not
  count.
* **Attack.** A **unit** of `by` took damage above zero from `player` in this tick, direct or splash, also the
  damage that killed it. No sight is needed. Damage to a structure of `by` does not count, nor does a trigger's
  `Destroy` (it has no attacker).
* **Pause.** After it happened nothing counts in the next `pause - 1` ticks: it can happen again from
  `tick + pause` on. A sighting that reaches `seen_for` inside the pause, or a hit there, is dropped and not
  remembered; a sighting that goes on past the pause stays used up. An episode that starts inside the pause and
  reaches `seen_for` after it counts. This is inside the event, because a condition would only latch it.
* **Cover.** A unit that is hidden ([`targeting.md`](targeting.md), *Cover that hides*, WP12.9-7) is not in sight.
* **Who.** Two different players, neither neutral (`TriggerError::Detected`, `ConfigError::TriggerDetectedNeutral`,
  in either order of `with_neutrals` and `with_triggers`), `seen_for` 1 to 1,000,000, `pause` 0 to 1,000,000. The
  world needs vision rules, given before the triggers (`ConfigError::TriggerDetectedNoVision`): without them
  everything is visible, and the event would mean nothing.
* **State**, per event in file order: the length of the sighting that goes on (stopped at `seen_for + 1`) and the
  tick it last happened. Like all levels it is only looked at while the stage runs and the trigger is not done.
* **Cost.** Each event walks the entities once per tick, until the first unit in sight. Not measured.
* **Headless.** The scenario `trigger_detected` pins one detection by sight and, after the pause, one by a hit
  (`tools/sf_headless/tests/trigger_missions.rs`).

## Conditions

`VariableIs`, `VariableAtLeast`, `VariableAtMost` (inclusive), `MoneyAtLeast { player, credits }` (inclusive).
They read the variables as they are at that moment in the pass.

`ObjectStanding(object)` (10.2b): a structure object stands (`World::stands`: complete, hit points left, not
being sold: the meaning the goals use), a unit object is alive. `TeamAlive(team)` (WP12.8-2): see *Teams*. An object that is not bound never stands. A
structure being sold stops standing in the tick of the `Sell` command and is `Destroyed` when the sale ends.

## Named objects (10.2b)

A named object is what the start commands made: `(owner, kind, cell, is_structure)`. It is **bound in the first
step**, in tick 0 right after the command loop (so the commands of tick 0 have run, nothing has moved):

* a structure is the entity that `occupant_at(cell)` finds (any cell of its footprint), with owner and kind
  equal to the object's;
* a unit is the first entity in slot order that occupies no cell, is alive, has the owner and kind, and stands
  **exactly in the middle of the cell**; two objects never bind the same entity (the second takes the next unit
  in slot order).

`Command` and the start commands are not changed: there is no tag in a command. A command of a later tick makes
an object nobody binds. An object that could not be bound counts as destroyed and is listed by
`World::unbound_objects()` (indices in file order; meaningful from the end of tick 0), so a host can refuse the
mission (`sf_headless` does since WP10.2e: the run stops after the first step with the name of the object); `World::trigger_object(index)` gives the bound entity. The bound ids are state: hashed in
section `t`.

## Zones (10.2b)

Zone occupancy is not state: it is recomputed from the positions each tick, for the zones an armed (not done)
trigger watches, and only when at least one is watched; only the event's level bit in `levels` is kept. Units
do not occupy cells, so the stage looks up the cell of each unit's position in a per-cell mask derived from the
zones when the rules are given (`ZoneGrid`: one `u64` per cell of the bounding box of the zones inside the map,
bit `z` for zone `z`; not hashed, not saved, rebuilt by `Triggers::new`). Measured: the plain pass (each unit
against each watched zone) cost 53 µs per tick in the perf test below, the mask 19 µs (one run each, machine
load about 11-13). With walking units (a tick of about 5000 µs) the stage stayed inside the noise, so the perf
test now keeps the units still (see below). The budget of the design memo is the **mean**; the numbers are
under *Perf test*.

## `changed` and the first evaluation (10.2b)

Two small functions of `World` set the flag, and they are the only places that do:

* `note_loss`: something stopped counting for the players. `World::despawn` (the one place an entity leaves
  the world) and the start of a sale (`sell_command`) call it. It also sets `outcome.dirty`, the flag that
  makes the match look again, so a trigger and the `NothingLeft` goal look in the same tick, whatever the
  reason; the two can no longer drift apart.
* `note_gain`: something may have started to count. `spawn_with` (every entity that is created: a command,
  production, a placed structure) and the completion of a structure call it. The match needs no look for a
  gain (nobody who is out comes back), so `outcome.dirty` stays as it was.

The flag is scratch: false between steps (the stage clears it, also in a tick it does not run), not hashed, not
saved. `AllDestroyed` asks the world only when `changed` is set, and in the **first evaluation** of the stage
whatever `changed` says, because its level starts false: a player who has nothing at the first evaluation makes
the edge there and fires. `evaluated` records that the stage ran once; it is state (hashed, and WP10.2c saves
it) so that a world restored before its first evaluation still looks. Several `AllDestroyed` events of one
player in a tick cost one look (`all_destroyed_is_asked_once_per_player_and_look`).

A sale counts as a loss from the tick of the `Sell` command, as in the `NothingLeft` goal (`is_standing` is
false while `sell_left` runs): `all_destroyed_is_the_rule_of_nothing_left` pins the firing tick of a sale and
shows that an unrelated birth or death at another tick does not move it.

## Ticks where the stage does not run

The stage does not run before the match has begun and not after its result (the existing rule, 10.2a). Every
event of the stage is then not evaluated, `Time` included. `Built` is momentary, so a completion or a
production in such a tick is **lost**, not delayed. That is harmless here: before the match begins the players
are still placing their start objects (the stage does not look at them either: the first evaluation after the
start looks at the world as it is), and after the result nothing a trigger does can change the outcome. A
mission that wants to react to a structure built in the first ticks must use `ObjectStanding` or a named
object, which look at the state and not at the moment.

## Actions (WP10.2a)

* `SetVariable { variable, value }`.
* `AddVariable { variable, amount }`: the result is clamped to ±1,000,000 (`MAX_VALUE`). It never wraps and
  never panics.
* `Win(player)`, `Lose(player)` (WP10.2d): see *Verdicts* below.
* `Destroy(object)`, `ForceTrigger(trigger)`, `Message(text)`, `RevealZone { zone, player }`,
  `CameraTo { zone, player }` (WP10.3a): see *The actions of WP10.3a* below.
* `SpawnTeam { team, zone }`, `DisbandTeam(team)` (WP12.8-2): see *Teams* below.

## The actions of WP10.3a

Decisions of WP10.3a (orchestrator split 15-12-2026: 10.3a are the actions without teams, 10.3b the teams).
Tests: `crates/sf_sim/src/triggers/tests/actions.rs`, the scenario `trigger_actions`
(`tools/sf_headless/tests/trigger_missions.rs`) and the game (`crates/sf_game/src/runner/trigger_tests.rs`).

**What runs when.** In the pass the actions run in file order, as before. An action that only writes
the trigger state (variables, `ForceTrigger`) or a note for the host (`Message`, `CameraTo`) or a verdict
acts in the pass. An action that **changes the world** (`Destroy`, `RevealZone`) is collected in the pass
and carried out **after** it, in the order the actions ran (forced triggers included), before
`evaluate_match`. So every event of a pass reads the world as it was at the start of the pass (the rule the
old "Still missing" asked for), and a `Destroy` is seen by the events in the **next** pass.

* **`Destroy(object)`.** After the pass the bound entity of the named object, if it is still alive, dies
  through the death path of the weapons (`World::destroy_by_trigger`, which shares the steps of `reap`):
  its hit points go to 0, a death joins the report of the tick (`World::deaths`, sorted again by place),
  a wreck or rubble is left as the destruction rules say, the owner's tally counts a loss, there is **no
  killer** (no shooter hurt it), and the cells are freed through `despawn`. In a world without destruction
  rules, or for an entity without a unit table entry, it is removed plainly (no wreck, no death in the
  report). An object that is gone, or was never bound, is left alone; two `Destroy`s of one object in a tick
  destroy it once (`a_double_destroy_in_one_pass_kills_once`). `Destroyed` fires in the next tick
  (`destroy_kills_after_the_pass_and_the_events_see_it_in_the_next`). The goals see it in the same tick (the
  outcome check comes after): a `Destroy` of the last construction centre defeats its owner in that tick
  (`destroying_the_last_centre_defeats_in_the_same_tick`). **Unlike `reap`**, `Destroy` also kills an entity
  whose unit table entry has no hit points (`hp == 0`, which weapons cannot hurt and `reap` never takes): the
  trigger says so (`destroy_buries_an_object_without_hit_points`).
  **`AllDestroyed` after a `Destroy`.** `despawn` sets the scratch flag `changed`, but after the pass, where
  it must be false between steps (it is not saved). So the stage clears it again and instead makes a look
  in the tick after any trigger that has a `Destroy` fired: `fired > 0` and `since == tick - 1`, both
  saved state, so a restored world looks too (`all_destroyed_looks_in_the_tick_after_a_destroy`). A look
  is always the true answer, so an extra look (the object was already gone) changes nothing.
* **`ForceTrigger(trigger)`.** Decision: **in the same pass, right after the forcing trigger**. When a
  trigger has run all its actions, the triggers it forced run from a queue, first in first out; what they
  force joins the end of the queue. A forced trigger runs its actions as if it fired: its events and
  conditions are not looked at, `fired` goes up, `pending` is cleared, `since` becomes the tick, its `Time`
  levels are cleared, and a `Once` trigger is **done**. **A trigger fires at most once per pass** (by its
  events or by force): a forced trigger that is already done, or that already fired in this pass, is
  skipped, and one that was forced is not fired again later in the same pass: its events are still looked
  at there and its levels stored (also the `AllDestroyed` look), so an event that became true in the tick of
  the force gives no second edge in the next pass, but it is not made pending. So a trigger that forces itself, or a cycle, ends after at most 256 firings, the same
  way on every machine (`force_trigger_runs_after_the_forcing_trigger_once_per_pass`,
  `a_trigger_that_forces_itself_fires_once_per_tick`). A forced trigger earlier in the file than the forcing
  one runs too. A `Win` or `Lose` of a forced trigger joins the verdicts of the same tick, after those of the
  forcing trigger; the result does not depend on that order (`a_forced_win_decides_in_the_same_tick`).
* **`Message(text)`.** `text` is an index; the simulation has no strings. The bridge numbers the `Message`
  actions of the file trigger after trigger, action after action (`sf_bridge::mission_messages` gives the
  texts in that order; the same text twice is two numbers). Running it changes nothing in the world: it
  adds a `TriggerNote::Message { tick, text }` to the notes of the step (`World::trigger_notes`).
* **`CameraTo { zone, player }`.** The same: a `TriggerNote::Camera { tick, zone, player }`, nothing else.
  The game moves the camera of the local player to the middle of the zone; a note for another player is
  ignored by that host.
* **`RevealZone { zone, player }`.** Decision (10.2e left it to 10.3): the zone's cells inside the map are
  marked **explored** for the player, for good, through the vision's own `explore` (`World::reveal_cells`).
  The shroud is lifted: the cells show as fog until a disc of the player covers them, and explored never
  shrinks, so the reveal lasts. Visible is not touched (it is the count of discs), so the targeting gate
  does not change. When a cell was new, the player's picture version goes up **once at the end of the
  stage's reveals** (`finish_reveals`, the same bump as the vision pass), so nothing is pending between steps (the vision's `dirty` flag is not saved): a host redraws after the
  step of the reveal, and a save cut right after it restores to the same version and the same bytes
  (`a_save_cut_after_a_reveal_keeps_the_version_and_the_bytes`). A step can so bump a version twice (the
  pass and the stage); the save check allows up to twice the tick (`docs/rules/save.md`). A player that never
  had a picture gets one with version 1, as the pass that makes a player gives it, and saves
  (`reveal_for_a_player_without_objects_saves`). In a world without vision rules it does nothing (every
  cell is visible there). The vision audit allows it: explored may hold more than the discs make.

**The notes.** `World::trigger_notes()` is the list of the last step, in the order the actions ran. It is
**not state**: made again by every run of the stage, empty in a step where the stage does not run, not
hashed and not saved (it follows from the hashed rules and trigger state; a restored world has none until
its next step). Decision on the hash: only the index of a message and the zone and player of a camera move
are hashed, as part of the rules digest; the texts are the host's.

**Hash.** Rules hash tags: `Destroy` 4 and the object (`u32`), `ForceTrigger` 5 and the trigger (`u32`),
`Message` 6 and the text index (`u32`), `RevealZone` 7, zone (`u32`) and player (`u8`), `CameraTo` 8, zone
and player (`the_bytes_of_the_new_actions_in_the_rules_hash_are_pinned`). Tags 0 to 3 are as before, and
nothing new is in section `t` or the save: no existing pin moved.

**Checks.** `TriggerRules::new` refuses a `Destroy` of an object it does not have (`UnknownObject`), a
`ForceTrigger` of a trigger it does not have (`UnknownTrigger`, new) and a `RevealZone`/`CameraTo` of a
zone it does not have (`UnknownZone`). Players are not checked (as before); the bridge refuses a player the
mission does not list.

**Hosts.** `sf_headless` writes every note of a run to the log as `trigger_notes` (a message with its index
and text, a camera move with zone and player; only when there are any, so other logs keep their shape) and
prints them as `note:` lines. The game takes the notes from a queue of the sim thread
(`SimHandle::drain_notes`), which keeps every note unless more than 256 wait (then the oldest are dropped,
`the_note_queue_keeps_the_newest_256`), once per frame
(`crate::mission_notes::MissionView`): a message stands in a panel at the top middle for `show_ms`, at
most `max_lines` (2) at once, a later one waits for a place and then has its `show_ms`, none is lost, the look in `assets/config/mission_look.ron`; the panel is not saved.

## Teams (WP12.8-2, the simulation part of WP10.3b)

A **team** is a scripted group of units, not an alliance: an owner, members (lines of a unit kind and a count)
and a list of orders. Where it comes is in the action, as in the mission file: `SpawnTeam { team, zone }`. Code
`crates/sf_sim/src/triggers/teams.rs`, tests `crates/sf_sim/src/triggers/tests/teams.rs`.

**Limits** (`the_limits_of_a_team_are_checked`): 64 teams; per team 1 to 32 lines with a count of at least 1,
256 units in all, 32 orders; a guard or a wait of 1 to 1,000,000 ticks. Every zone, variable and team named has
to exist, and a `Loop` names its own step or an earlier one. `World::with_triggers` refuses a member that is not
a mobile unit of the unit table (`ConfigError::TriggerTeam`), and in a world with match rules an owner that does
not take part (`ConfigError::TriggerTeamOwner`, `the_owner_of_a_team_takes_part_in_the_match`). Without match rules
the simulation knows no players and the owner is not checked. A team of a player who is already defeated still comes.

**Order of work in a tick.** The dead leave the member lists at the start of the trigger stage. Then the pass,
in which events and conditions read the teams as they are. After the pass: the `Destroy`s, the `RevealZone`s, then
the teams: first `SpawnTeam` and `DisbandTeam` in the order the actions ran, then the order list of every team in
file order. So

* a cell that a `Destroy` of the same pass freed is free for the team (`a_team_comes_after_what_the_pass_destroyed`);
* a team gets its first order in the tick it comes and starts walking in the next;
* `TeamAlive` holds from the tick after the team came;
* the triggers see a variable a team set in the next tick.

**Where the members come.** Round the **middle cell of the zone** (rounded to the north-west, and put on the map
if it lies outside): that cell, then rings of growing chessboard distance out to 16 cells, each ring row by row
from the north-west, the order of a factory's exit. The lines go in file order; each member takes the first cell
where no structure and no unit stands, that its movement class can enter and where no prop is in its way. One
member to a cell, in its middle; the ring may reach past the zone. It is **not** checked that a way leads out of
those cells: that is the map maker's to see to.

**Too little room.** Members that find no cell are left out for good, and the team is what came. If **nobody**
finds one, the team waits and tries again every 20 ticks; until then it is neither alive nor destroyed
(`who_finds_no_room_is_left_out`, `a_team_without_room_waits_for_it`). The teams take turns: the team with index `k`
tries in the ticks where `tick + k` is a multiple of 20, so the first new try is 1 to 20 ticks after the `SpawnTeam`
and at most four of the 64 teams try again in one tick (`waiting_teams_take_turns`).

**One life at a time.** A `SpawnTeam` for a team that has living members or waits for room does nothing. For a team
that was destroyed or disbanded it starts a new life, with its list from the start.

**`TeamDestroyed(team)`** is true while the team has been on the map and has no living member, so it can never be
true before the team came: a persistent trigger fires once at the end of each life, in the tick of the last death
(`a_team_has_one_life_at_a_time_and_is_destroyed_at_each_end`). That holds for a life shorter than a tick too: a
team that comes again in the tick it was destroyed and loses everybody before the next pass is destroyed again there,
so a chain of follow-up groups goes on (`a_group_that_dies_within_a_tick_does_not_break_the_chain`). **`TeamAlive(team)`** holds while it has a living
member. Wrong use is still possible: "not `TeamAlive`" does not exist, on purpose; a mission that waits for the end
of a team uses `TeamDestroyed`.

**`DisbandTeam(team)`**: the units stay on the map with the order they have, and nothing leads them any more. The
team is then neither alive nor destroyed, whatever happens to them; a wait for room ends.

### Orders

| Order | What it does | Over |
|---|---|---|
| `MoveTo(zone)` | every member moves to the middle of the zone | on arrival, or at the limit |
| `AttackMove(zone)` | the same as an attack-move: a member stops for every unit **and structure** of another player it can hurt and has in reach, then goes on | on arrival, or at the limit |
| `Guard(ticks)` | every member guards a point (`orders.md`): fires back, follows an attacker a little way, comes back. The point is where it stands; a member more than 8 cells from the middle of the zone of the last `MoveTo` or `AttackMove` guards that middle, so stragglers close up | after `ticks` |
| `Wait(ticks)` | no order: the members go on with what they were doing | after `ticks` |
| `Loop(step)` | goes on with that step | at once |
| `SetVariable(variable, value)` | writes the variable | at once |

A step begins in the tick the one before it ends, and any number of steps can end in one tick, up to a **second**
`Loop`: there the list stops until the next tick. So a list that only loops does at most two rounds in a tick
(`a_loop_without_progress_ends_within_the_tick`). After the last step the members keep the order they have: a list that
ends in an `AttackMove` ends with the team at the target, idle, and an idle unit fires at what comes into its reach.

**Arrival.** The team has arrived when **no living member is on its way**, looked at from the tick after the
order. A member is on its way while its order is the `Move` or `AttackMove`, also while it follows an enemy and
will resume it (`a_member_that_still_fights_is_on_its_way`, `who_is_on_its_way`). So these are not: one that arrived, also in the crowd round the goal; one that the engine's
give-up rule let stop (`collision.md`); one that stands at the end of a route to a place nobody can reach
(`a_zone_nobody_can_reach_does_not_hold_the_list`). **The limit**: after 6000 ticks (five minutes) in one step the
list goes on whatever the members do, so one stuck member never hangs it
(`a_member_that_never_comes_holds_the_list_no_longer_than_the_limit`). A fight on the way counts in those five
minutes. A member that **has arrived and still fights** there is idle for this rule: it does not hold the list, and a
`MoveTo` that follows takes it out of its fight, for a move does not fire back (`targeting.md`).

**A new member and the shots of the tick.** The members come before the units that were hurt fire back, and may take
the slot of one that died in the same tick. The return fire knows its victims by id, so the new member does not answer
for the dead one (`a_member_in_the_slot_of_a_dead_one_does_not_fire_back_for_it`).

**`AllDestroyed` and teams.** The members come after the pass, where the scratch flag `changed` must stay false; so
the stage looks in the tick after a team came (its state says when) and an owner who had nothing before has
something again (`all_destroyed_sees_a_team_come_and_go`). Not so when the whole team is dead before that look: then the
owner had nothing at both looks and `AllDestroyed` does not fire again. Use `TeamDestroyed` for the end of a team.
**If the last thing an owner has is a team, its death makes `TeamDestroyed` and `AllDestroyed` true in the same pass**,
before the follow-up of that pass is on the map: "`TeamDestroyed`: `SpawnTeam`" next to "`AllDestroyed`: `Win`" wins in
the tick the follow-up comes, and it wins too while a team waits for room; the way out is a variable that the last
group sets, as a condition of the win (`trigger_teams` does it so).

**Checksum.** Rules hash tags: event 8, condition 5, actions 9 (team and zone) and 10 (team); the teams themselves
at the end of the rules hash behind the tag `teams/v1`, and their state at the end of section `t` behind
`team-state/v1`. Both only when there are teams: no pin of a world without teams moved. **Save**: the state of the
teams stands at the end of section `T` since format 9 (`save.md`, *WP12.8-4: teams*).

**Cost.** Without teams: one look at an empty list per use in the stage. With teams, per tick: each member is looked
at a few times (alive, on its way, in the checksum). A search for room that fails tries at most 1089 cells per movement
class among its members (a class that ran out of cells is not tried again,
`a_class_without_room_does_not_take_the_room_of_another`), and at most four such new tries fall in one tick. The
**first** search of a team falls in the tick of its `SpawnTeam` and is not spread, so very large groups are better brought
in over several ticks (one trigger per team, their `Time`s some ticks apart).

**Known gaps.** The units belong to their owner like any other: a computer player that owns the team commands them
too, and a player can. A harvester as a member is not tried.

## Verdicts: `Win` and `Lose` (WP10.2d)

* `Win(player)` and `Lose(player)` do not touch the world. The stage collects the verdicts of the tick in
  **file order** (a list that lives only in this step: scratch of the outcome, emptied by every check, not hashed,
  not saved) and hands it to the outcome at its end. `evaluate_match` runs right after, in the same step, and
  forces its check in a tick that has a verdict.
* `Lose(p)`: `p` is defeated in this tick. `Win(p)`: every other player of the match that is not yet defeated is
  defeated in this tick, and `p` wins, **even when its own victory goals do not hold** (the trigger says so; with an
  empty victory list, which never decides by itself, the match still ends). Then `decide` (default goals) or
  `decide_goals` runs as before, so the verdicts work in both paths.
* Consequences, each with a test in `triggers/tests/verdicts.rs`: a `Won(p)` result has every other player
  defeated; two `Win`s for different players in one tick are a **draw**; a `Lose` and a goal defeat of the other
  player in one tick are decided together (a draw if nobody is left), because the stage runs before
  `evaluate_match`; a verdict for a player that is already defeated does nothing (its defeat tick stays); after the
  result the stage does not run, and the outcome ignores verdicts handed to it once decided; a verdict and a goal
  defeat of one player in one tick give **one** defeat tick.
* `Win(p)` and `Lose(p)` for the same player in one tick: `Win` defeats everyone else, `Lose` defeats `p`, nobody is
  left: a **draw**, in either order (`win_and_lose_for_the_same_player_in_one_tick_are_a_draw`). A `Win(p)` wins whatever the victory
  goals of `p` say, also a goal that does not hold (decision Tijmen 11-12-2026; `a_win_counts_whatever_...`). The verdicts defeat
  players that may still own structures and armed units (see `match.md`, *Trigger verdicts*). A verdict trigger whose event
  happens before the match has begun does not run (the stage does not), so it is not spent
  (`a_verdict_trigger_does_not_run_before_the_match_has_begun`).
* `Win(p)` does not save `p` from its own defeat goals in the same tick: if a defeat goal of `p` holds in the tick
  of the `Win`, `p` is defeated together with everyone else and the result is a **draw** (`a_lose_and_a_goal_defeat_in_one_tick_are_a_draw`,
  its last case).
* The order of the verdicts of a tick cannot change the result: they only add players to the set defeated in this
  tick. `the_order_of_the_verdicts_of_a_tick_does_not_change_the_result` runs five sets, each in four orders (as
  written, reversed, all in one trigger, and the actions of that one trigger reversed), with and without goals.
  That is two of the six orders of a set of three verdicts, not all of them; the argument is that the verdicts
  only add players to a set.
* **Where the checks run.** `TriggerRules::new` does not know the players, so it accepts any `PlayerId` in `Win`
  and `Lose`. The check is in `World::with_triggers`, where the trigger rules meet the match rules (the match rules
  come first): without match rules `ConfigError::TriggerVerdictNoMatch`, for a player that does not take part
  `ConfigError::TriggerVerdictPlayer(player)`.
* **Hash.** The rules hash writes tag 2 and the player for `Win`, tag 3 and the player for `Lose`; tags 0 and 1 are
  as before, so no existing digest or checksum moves. Nothing else is hashed or saved: the defeats and the result
  were already in section `G`.

## Checksum and save

Section `t` (tag `sf_sim/triggers/v1`), after `v`, is written **only when the world has trigger rules**: a
digest of the rules (one `u64`, made once when the rules are given, nit A of the #189 review: the rules are
no longer hashed again in every tick; it includes the zones and the named objects), then the variables, then per
trigger `done`, `pending`, `levels`, `since` and `fired`, then the bound ids (each `None`, or index and
generation) and the `evaluated` flag, then, only when the rules have teams, the state of the teams (WP12.8-2). WP10.2b moved the one literal pin of a world with triggers
(`a_world_with_triggers_has_a_pinned_checksum`, 0x22a1_1b93_b86d_0dff to 0x9dad_d67b_faf2_c27a): measured, with
the stored digest, the zone and object counts and the `bound`/`evaluated` bytes switched off the old value
comes back. Worlds without trigger rules were not touched.
`Detected` (WP12.9-3) is rules tag 9 (players, `seen_for`, `pause`), and its states end section `t` behind
`detect-state/v1`; a world without the event writes neither (`the_bytes_of_detected_are_pinned`; checksum and save
bytes of the three `teams/saving.rs` worlds measured equal before and after the change).
A world without trigger rules hashes exactly as before (`worlds_without_triggers_hash_as_before` pins two
literals that are the same on the code before WP10.2a).

A world with trigger rules saves (WP10.2c, save section `T`, the teams since WP12.8-4; the trigger rules enter the save rules digest
only when the world has them, so a world without triggers keeps its digest; `docs/rules/save.md`,
*WP10.2c: triggers*).

## Cost

A world without trigger rules pays one test of an `Option` per step, and one more for the binding. This is
argued from the code (the stage is a small inline function that tests `self.triggers.is_some()`), not measured.

Perf test `tools/sf_headless/tests/trigger_perf.rs` (assertions in release only): 1,000 units standing still
inside and around 16 zones, 64 triggers (24 `EnterZone`, 8 `Destroyed`, 4 `AllDestroyed`, 8 `Built`, 8 `Time`, 4 `MoneyAtLeast` with
conditions, 8 `Always` with conditions), a unit spawned or despawned in every tick (so `changed` is set and
`AllDestroyed` looks every tick) and the eight named units removed in the first 80 ticks. The stage runs inside `World::step`,
so two identical worlds are stepped in alternating order, one with the triggers (their actions only write
variables), and the cost is the mean difference of the step times; the difference includes the hash of the
state; the test asserts that both worlds end with the same entities in the same places. Budget: a mean of at
most 20 µs per tick; the test asserts ten times that. `Built` is evaluated against empty reports of
the tick in this test (nothing is built), and the four `AllDestroyed` events look at players without armed
units (no weapons table, so every look walks every slot), in every tick: the worst case for that event.

Measured 09-12-2026, release, 5000 ticks, six runs, machine load average 5.6 to 6.3 (shared container): the
mean tick without triggers 162 to 175 µs; the mean stage cost per tick 17.3, 20.5, 21.4, 15.7, 15.1 and
15.1 µs (mean of the six 17.5 µs), the median of the per-tick differences 15.0 to 16.5 µs. The stage now
stands out of the noise; four of the six means are under the 20 µs budget and two are just over it, on a
loaded machine. The PLAN §13 laptop benchmark is the final word.

**Teams** (WP12.8-2, the same test file). Three cases; both worlds have the same trigger rules and the same units and
orders, one gets them from teams and the other by command, so the difference is what the teams cost:
four patrols of five units; the most the rules allow (64 teams of 256 units that take their whole list of 32 orders in
every tick); 64 teams of 32 lines in five movement classes that never find room.

Measured 24-12-2026, release, three runs, other builds running on the machine. What the teams cost per tick on average:

| Case | Ticks | Tick without teams | Teams, mean of each run | In the tick they come |
|---|---|---|---|---|
| 4 patrols of 5, 1,000 other units | 5000 | 202 to 300 µs | 2.0, 1.0, 0.8 µs | lost in the noise (-0.1 to 0.3 ms) |
| 64 teams of 256 | 500 | 2.5 to 2.6 ms | 183, 196, 186 µs | 13 to 17 ms, once |
| 64 teams without room | 2000 | 126 to 133 µs | 504, 513, 530 µs | 10 to 11 ms, once |

A tick lasts 50 ms. The test asserts a mean of at most 200 µs for the first case and 5 ms for the other two, in release only.
Not measured: the largest teams while they march or fight.

## The test probe

`Triggers` has a `#[cfg(test)]` field `probe` (tick and live count at each run of the stage) for the test of
the stage's place, and (WP10.2b) a counter `scans` of how often `AllDestroyed` asked the world and a counter `walks` of how often the stage
walked the units for the zones. They are not
state: not in `PartialEq` (written out by hand), not in the hash. WP10.2c leaves them out of the save
section too (it names them as `probe: _`, `scans: _` and `walks: _` in its destructure), and also leaves out `changed`
(scratch) and `zone_grid` (derived) and save `bound` and `evaluated`.

## From the mission file (WP10.2e)

`sf_bridge::mission_triggers(def, defs) -> Result<Option<TriggerRules>, String>` compiles the file's zones,
variables, named objects, teams (WP12.8-4) and triggers; the world gets them with `World::with_triggers` after its match rules
(`sf_headless`: `Scenario::match_triggers`, applied after `with_match`). The vocabulary of the file is that of the
simulation: `EnterZone { zone, player }`, `Time` counts from arming, `MoneyAtLeast` (event and condition, `>=`),
`VariableAtMost`, `AddVariable { amount }` (clamps), no `owner` on a trigger, and since WP12.8-4 `TeamDestroyed` and
`Wait`: every word of the simulation is a word of the file.

* Names become indices **in file order**: zones, variables, teams, triggers and named objects (player after player,
  object after object). A role becomes its `Kind`. A named object records `is_structure` as `match_commands`
  decides it (a structure role is placed, every other role is spawned).
* A mission without zones, variables, teams, triggers and named objects gives `Ok(None)`: no section `t`, no pin moves.
  A mission with only a named object or a zone does give rules (and so a world with section `t`).
* A message becomes its number, `ForceTrigger` the trigger's index in the file, `RevealZone` and `CameraTo` carry the
  player the file names (WP10.3a). A team becomes its owner, its members as kinds and its orders; a `Loop` keeps the
  step it names (`the_example_mission_compiles_with_its_team`, `team_names_become_their_index_in_the_file`).
* **Nothing in the file is without a runtime any more** (until WP12.8-4 the team parts were refused at world build).
  What is refused, with the trigger (`triggers[i] "name"`) or the team (`teams[i] "name"`), the part and the wrong name:
  a zone, variable, object, team, trigger or role that does not exist, a member that is not infantry or a vehicle, and a
  player the mission does not list, the **owner of a team** too, so an owner who does not take part in the match is named
  before the world sees it. The file check (`MissionDef::from_ron`, `check`) says so first; a hand-built `MissionDef` gets it
  from the bridge (`a_wrong_name_in_a_team_is_refused_with_the_name`). The game shows it as a load error
  (`a_mission_with_a_wrong_team_is_refused_by_the_game_naming_it`).
* **Unbound objects.** A named object the start commands did not make (a placement the world refuses) counts as
  destroyed from the first tick. Every path that builds a world with trigger rules refuses it after the first
  step, naming the object, through one helper (`sf_bridge::refuse_unbound_objects`): `run::drive`,
  `run::replay_log`, the world of a `game` scenario and of the tournament (`scenario/game.rs`), and, since
  WP10.1c, the game itself (`runner::match_start`). WP10.1c also gave the game the call of `mission_triggers` plus
  `with_triggers` after `with_match` (`playfield::with_match`), in `scenario/game.rs` too; the tests are
  listed in `mission.md`, *The game reads a mission*.
* The data caps named objects at 256, the limit of the simulation (`MAX_NAMED_OBJECTS`); variables at 64 (the
  simulation allows 256), zones at 64, triggers at 256. The team limits are the simulation's
  (`the_team_limits_of_the_file_are_the_simulations`), but for the count of one member line: 64 in the file.

Pinned scenarios (`trigger_hold`, `trigger_ford`, `trigger_teams`; tests `tools/sf_headless/tests/trigger_missions.rs`):

* `trigger_hold`: `Once Time(600) -> Win(0)` and `Once Destroyed("hq") -> Win(0)`, nothing attacks ("hq" is
  player 1's construction centre: if it fell, player 0 would win; until WP10.1c the second action was
  `Lose(0)`, which read backwards, and WP10.1c turned it, which moved the pin of this scenario, see below). The result
  is `Won(0)` in tick **600** (`Time` counts from tick 0 and the stage of the step of tick 600 sees `600 - 0 >= 600`),
  player 1 is defeated in that tick with its construction centre standing, the second trigger never fires.
  **The pin moved in WP10.1c**, `0x4f92_4483_0be7_3d7b` to `0x8ac2_ac78_6ae6_a6e1`, and only for that reason: the
  action bytes of the rules hash (`Lose` is tag 3, `Win` tag 2). Measured: with the old `Lose(0)` back in
  `mission.ron` the old value comes back; renaming the object alone moves nothing (the names are not hashed);
  naming player 0's centre instead moves it (the binding is state).
* `trigger_ford`: a unit of player 0 walks into the zone `ford`, out and in again, with a unit and a structure of
  player 1 in the zone all the time. `Persistent EnterZone(ford, 0) -> AddVariable(crossings, 1)` counts in
  ticks **130** and **531** (an edge: the unit stands in the zone for about 130 ticks after the first entry and
  `crossings` stays 1); `Once Always + crossings >= 2 + MoneyAtLeast(0, 500) -> Win(0)` is written before it in
  the file, so it wins in tick **532**, one tick after the second count.

A third, `trigger_teams` (WP12.8-4), has teams, on frozen copies of the shipped definitions and so with the shipped
movement table, and no command at all: at tick **40** a patrol of three riflemen and a light tank comes on the road, walks to the
corner (there at tick **312**), waits, attacks a post of five light tanks and is destroyed at tick **858**; in that tick
`TeamDestroyed` brings the reserve, which goes the same way and is destroyed at tick **1937**, where player 0 wins by the
variable the last group's trigger sets. A scout walks a `Loop` meanwhile and is let go at the end
(`teams_a_patrol_comes_walks_fights_and_a_follow_up_comes`). Its mission also runs through the game's runner: played, saved,
loaded and replayed to `Proven` (`a_mission_with_teams_plays_saves_loads_and_replays_through_the_runner`).

## Still missing

* The start cutscene and the victory/defeat screens of the PLAN line of WP10.3 are not in 10.3a (PLAN.md,
  phase 10, note of 15-12-2026).
* (WP10.1c paid its three debts: the game and `scenario/game.rs` give the world its trigger rules, and every path refuses an unbound named object.)
