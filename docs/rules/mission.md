# The mission file (WP10.1a)

The mission file is the match file of WP7.6 (`match.md`) with what a mission needs on top of it: **goals** per
player, **zones**, **variables**, **teams** and **triggers**. Code: `crates/sf_data/src/mission.rs`
(`MissionDef`). Tests: `crates/sf_data/tests/mission_rules.rs` (every rule), `mission_files.rs` (the files that
exist, and the example), fixture `crates/sf_data/tests/fixtures/mission_example.ron`.

**Where the line falls.** WP10.1a was the format and its validation in `sf_data` and nothing else. Since
**WP10.1b** the bridge (`sf_bridge::mission_rules`) and the headless tool read a `MissionDef`; the goals run in
`sf_sim::outcome` (see *The goals in the simulation* below). Since **WP10.1c** `MissionDef` is the **only** type
that reads a match file: `MatchDef` (`match_def.rs`) is removed, and the game (`sf_game::matchplay`, `playfield`,
`runner`), the AI (`sf_ai::sites`), the tournament and `scenario/game.rs` read a mission. `--match` stays as the
command-line name, and `assets/matches/*.ron` stay where they are: a match file is a mission with the defaults.
`Controller`, the limits `MAX_PLAYERS` and `MAX_CREDITS` and the two compiled-in files (`MissionDef::embedded()`,
`MissionDef::embedded_ai()`) moved into `mission.rs`. The simulation runs events, conditions and
variables (WP10.2a to c) and `Win`/`Lose` into the same outcome (WP10.2d); WP10.3a adds `Message`, `RevealZone`,
`CameraTo`, `Destroy` and `ForceTrigger`, WP12.8-2 the teams. Since WP10.2e the
bridge gives a mission's zones, variables, named objects and triggers to the world (`sf_bridge::mission_triggers`) and the
headless tool applies them; since WP10.1c the game does too (`playfield::with_match` after the match rules, so a mission
with triggers is played by the game, saved, loaded and replayed; see *The game reads a mission* below), teams included since WP12.8-4. The example mission has every part of the format once
and compiles (`the_example_mission_compiles_with_its_team`).

**The trigger runtime (WP10.2a).** How triggers fire in the simulation (the firing rule, the place in the tick,
the events, conditions and actions, the teams) is in `triggers.md`. Every part of the format has a runtime. Where goals and triggers meet (WP10.2d): a trigger `Win(p)`/`Lose(p)` is decided in the same
check as the goals of its tick, in both paths (`decide` and `decide_goals`), and a `Win(p)` wins even when the
victory goals of `p` do not hold (`triggers.md`, *Verdicts*).

**Nothing is provisional any more.** The vocabulary of events, conditions, actions and team orders is that of the
simulation: the parts of WP10.2 since WP10.2e, `Message`, `RevealZone`, `CameraTo`, `Destroy` and `ForceTrigger` since
WP10.3a, and the teams (`TeamDestroyed`, `TeamAlive`, `SpawnTeam`, `DisbandTeam`, the team orders) since WP12.8-4.

## A superset of the match file

Every field of a match file keeps its name and meaning; every new field is `#[serde(default)]`. So every file
in `assets/matches/` and every frozen `assets/scenarios/*_defs/match.ron` loads as a mission with the defaults
(`every_shipped_and_frozen_match_file_loads_as_a_mission_with_the_defaults`: no goals, zones, variables, teams,
triggers or names; 3 shipped and 15 frozen files, counted so that a vanished file fails the test). Until
WP10.1c the old type `MatchDef` read them too and the test compared the two field by field; the type is gone,
and `tests/match_files.rs` holds the checks it had (the two shipped matches pinned as literals, the controller
default, the shape and the roles). No file moves. Added: `name: Some("hq")` on an object (an `Option`, so RON wants `Some(..)`), and per player
`goals`; top level `zones`, `variables`, `teams`, `triggers`.

## Goals

Per player, `goals: (defeat: [...], victory: [...])`; a list left out is its default. The default is today's
rule: `defeat: [NoStanding(function: Anchor)]`, `victory: [LastInMatch]` (`Goals::default()`, pinned by
`a_bare_match_file_gets_the_default_goals_and_nothing_else`).

| Goal | Means |
|---|---|
| `NoStanding(function: F)` | the player owns no standing structure with the building function `F` (`Anchor` is the construction centre) |
| `NoStandingRoles(roles: [..])` | the player owns no standing structure of any of these roles |
| `NothingLeft` | no standing structure and no armed unit (the rule of WP7.6, replaced in WP7.7) |
| `LastInMatch` | every other player is defeated; a victory goal only |

The memo wrote `NoStanding(function)` and `NoStanding(roles)` as one variant; serde cannot have one variant
with two shapes, so the roles form is `NoStandingRoles`.

* **`defeat`: any goal holding defeats the player. `victory`: all must hold**, and an empty `victory` never
  wins by the state of the world (it is not vacuously true); an empty `defeat` never loses by it (a trigger can
  still end a player). Pinned by `defeat_is_any_and_victory_is_all` (`Goals::is_defeated`, `Goals::has_won`,
  which WP10.1b will call).
* `LastInMatch` in `defeat` is refused (it would defeat the winner); `NoStandingRoles` needs at least one
  role, each a plain name.
* **Canonical form.** The order of a goal list means nothing, so on reading both lists are sorted and
  de-duplicated (roles inside `NoStandingRoles` too); this is the form a hash or a comparison sees
  (`goal_lists_are_sorted_and_without_doubles_and_triggers_keep_their_order`). Players, objects, teams and
  triggers keep **file order**: players and objects give slots, triggers are evaluated in that order.
* `check` (with the unit definitions): a role in a goal must exist and be a structure; and **a player must
  start with what its own defeat goals ask for**: `NoStanding(function: F)` needs a start structure with that
  function, `NoStandingRoles` needs one of the roles, else the player would be defeated before it began. With
  the default goals that is the old rule "every player starts with a construction centre", with a new
  message ("starts without a structure of the function Anchor … (the default goals ask for a construction
  center)"). A player whose defeat goals are something else, or empty, needs no construction centre
  (`a_player_must_start_with_what_its_defeat_goal_asks_for`).

## Neutral players (WP12.9-2)

A player with `neutral: true` (default false) is the civilians: nothing picks its things by itself and they pick
nothing ([`targeting.md`](targeting.md)).

* Only a neutral player may have the faction `Neutral`; it starts with the units and structures open to its
  faction, needs no construction centre, and at least one object as every player does.
* It takes no part in victory or defeat: it is not in the match rules, and its goals are not used.
* Refused: a controller other than the default, a team it owns, `Win` or `Lose` naming it, fewer than two players
  that are not neutral. The game also refuses a neutral local player and a neutral seat whose faction is not
  `Neutral` (cursor, map and panel know a neutral by that seat, number 2).
* A named neutral object that dies fires `Destroyed` like any other, so a mission counts civilian deaths with one
  trigger and `AddVariable` per technician
  (`a_civilian_is_left_alone_until_told_to_shoot_and_its_death_is_counted`). The event does not say who killed it.
* `sf_bridge::neutral_players` tells the world (`playfield::with_match` and both headless loaders).

## Zones, variables, teams, triggers

* `zones: [(name, min: (x, y), max: (x, y))]`: integer cells, both corners included, `min` not above `max`;
  `check` puts `max` on the map.
* `variables: [(name, start)]`: integers from -1,000,000 to 1,000,000 (`start` defaults to 0).
* `teams: [(name, owner, members: [(role, count)], orders: [..])]`: a **scripted group**, not an alliance
  (nothing changes who is hostile to whom; alliances would be their own sim work package). 1 to 32 member
  lines of 1 to 64 each, at most 256 units together, at most 32 orders: `MoveTo(zone)`, `AttackMove(zone)`, `Guard(ticks)`,
  `Wait(ticks)`, `Loop(to)` (to a step at or before itself), `SetVariable(variable, value)`. `check`: each role is infantry
  or a vehicle and open to the owner's faction. What each order does, where a team comes and when it has arrived is in
  `triggers.md`, *Teams*. A patrol and its follow-up, a shortened form of `assets/scenarios/trigger_teams_defs/mission.ron`:

  ```ron
  teams: [
      (name: "patrol", owner: 1, members: [("rifleman", 3), ("light_tank", 1)],
       orders: [MoveTo(zone: "corner"), Wait(ticks: 40), AttackMove(zone: "post")]),
      (name: "reserve", owner: 1, members: [("rifleman", 3), ("light_tank", 2)],
       orders: [AttackMove(zone: "post")]),
  ],
  triggers: [
      (name: "patrol_comes", lifetime: Once, events: [Time(ticks: 3600)],
       actions: [SpawnTeam(team: "patrol", zone: "road_in")]),
      (name: "reserve_comes", lifetime: Once, events: [TeamDestroyed(team: "patrol")],
       actions: [SpawnTeam(team: "reserve", zone: "road_in")]),
  ],
  ```
* `triggers: [(name, lifetime: Once | Persistent, events, conditions, actions)]` (no owner since WP10.2e: every
  event names its player): it fires when **any** event happens and **all** conditions hold. 1 to 16 events,
  0 to 16 conditions, 1 to 16 actions. Events: `Always`, `Time(ticks)` (from the start, or from the last firing),
  `EnterZone(zone, player)`, `Destroyed(object)`, `TeamDestroyed(team)` (WP12.8-4), `Detected(player, by, seen_for, pause)` (WP12.9-3: two different players, neither
  neutral, `seen_for` 1 to 1,000,000, `pause` 0 to 1,000,000, `triggers.md`), `AllDestroyed(player)`, `MoneyAtLeast(player, credits)` (`>=`),
  `Built(player, role)`, `PowerShortage(player)`. Conditions: `VariableIs`, `VariableAtLeast`, `VariableAtMost`,
  `ObjectStanding(object)`, `TeamAlive(team)`, `MoneyAtLeast(player, credits)`. Actions: `Win`, `Lose`,
  `Message(text)`, `SpawnTeam(team, zone)`, `DisbandTeam`, `SetVariable`, `AddVariable(variable, amount)`
  (clamps), `RevealZone(zone, player)`, `CameraTo(zone, player)`, `Destroy(object)`, `ForceTrigger(trigger)`. What
  is refused at world build is in `triggers.md`. WP10.3a made `Message`, `RevealZone`, `CameraTo`,
  `Destroy` and `ForceTrigger` run and gave `RevealZone` and `CameraTo` a `player` (required, a listed player; the
  file had no player there before, and no shipped file used them: the one fixture that did,
  `sf_data/tests/fixtures/mission_example.ron`, now names player 0). The team parts run since WP12.8-4.
* Counts: at most 64 zones, 64 variables, 64 teams, 256 triggers, 256 named objects (the limit of the simulation); ticks 1 to 1,000,000; messages 1 to 200
  characters. No floats anywhere: cells, ticks and counts are integers.

## Validation

`MissionDef::from_ron` checks what the file alone can say; the error names the place and the field
(`triggers[0] "tr" events[0]: zone "nowhere" is not among the zones`). Every rule has its own test:

| Rule | Test |
|---|---|
| a zone / team / variable / object / trigger / player that is named but does not exist | `a_dangling_{zone,team,variable,object,trigger,player}_reference_is_refused` |
| duplicate names (zones, variables, teams, triggers, object names across all players, player ids) | `duplicate_names_are_refused` |
| a name that is not 1 to 32 lower-case letters, digits or `_` | `a_name_must_be_a_plain_name` |
| a range outside its bound (zone corners, variable and value, ticks, credits, counts, message length, loop target, list sizes) | `ranges_outside_their_bounds_are_refused`; the edges are accepted in `the_edges_of_every_range_are_accepted` |
| `LastInMatch` as a defeat goal, empty or bad roles | `last_in_match_is_a_victory_goal_only`, `a_goal_with_empty_or_badly_named_roles_is_refused` |
| the match-file rules (name, map, 2 to 8 players, no Neutral, credits, AI profile, unknown fields) | `unknown_fields_and_the_match_file_checks_still_apply` |

`MissionDef::check(defs, map_cells)` is the check the match file had (every role exists and is open to the faction, no object off the map, no overlapping structures), except that a start **structure** whose role is open to Neutral (a `relay_transmitter`, a `guarded_transmitter`) may be given to any player, so that the other side can destroy it (WP12.9-1; a neutral unit is still refused, and such a structure counts as a standing structure of its owner like any other; `a_neutral_structure_may_be_given_to_any_player_and_nothing_else_of_another_faction`). Plus: roles in goals, teams and `Built` events exist
(`an_unknown_role_is_refused_by_check_naming_the_field`), zones lie on the map
(`a_zone_outside_the_map_is_refused_by_check`), and the goal-based start rule above. The three shipped match
files pass it (`the_shipped_match_files_pass_the_mission_check`).

## Objectives and the roster (WP12.8-8)

Two optional lists of the mission file, both for the game alone: the simulation reads neither, so no checksum of a game
depends on them but through the variables the triggers write.

* **`objectives`**: `(id, text, variable)`, in the order of the panel (`hud.md`, "Objectives"). The **variable** holds the
  state, written by the triggers like any other: **0 hidden, 1 open, 2 done, 3 failed** (`OBJECTIVE_STATES`). At most 8
  objectives (`MAX_OBJECTIVES`), a text of 1 to 120 characters that is not blank (`MAX_OBJECTIVE_TEXT`), a unique id, and a
  variable that exists. Nothing may write a value outside 0 to 3 into such a variable (its `start`, a `SetVariable` of a
  trigger or of a team order), and `AddVariable` on it is refused: `SetVariable` is how a state is set. Two objectives may
  read the same variable; they then change together. Test:
  `a_wrong_objective_or_roster_is_refused_with_the_reason` (`sf_data/tests/mission_files.rs`), each refusal naming the
  place.
* **`roster`**: the roles the build deck, the build key, the command buttons and the announcer of the player at the keyboard
  offer; empty means everything his faction has. Each role must be in `unit_defs.ron`, appear once, and be something that
  can be built (a price, not an object); `matchplay::check` also refuses a role that the faction of the local player
  does not have (`a_roster_of_the_other_side_is_refused`). A role outside the roster is not shown and not startable; a tab
  with nothing of the roster says "Not in this mission" (`sidebar.ron` `not_offered`, `sidebar.md`). A unit that was
  queued before goes on. The roster is **not in a save**: a load and a replay read it from the mission file again
  (`the_objectives_and_the_roster_come_back_with_a_save_and_a_replay`, `runner/trigger_tests.rs`). The harvester comes
  with the refinery, and has no tile of its own in F1-M01 (it is in the roster so that it is allowed).
* **What the state shows after a lost match** is display only: an objective that is open (1) in a match that the local player
  has lost shows as failed, however the match was lost; only the panel changes, no variable is written, and a done one stays done (`a_variable_is_the_state_of_an_objective`, `objectives/tests.rs`).

## Not done

(WP10.1a's list; the consumers are the *Where the line falls* paragraph above.) Start objects have no extras (hit points, facing: they
need new sim commands).
Every enum of the format (`Goal`, `TeamOrder`, `Event`, `Condition`, `Action`) refuses unknown fields
inside a variant (`unknown_fields_inside_a_variant_are_refused`), and a start cell near `u32::MAX` is
refused as outside the map instead of overflowing (`a_start_cell_at_u32_max_is_refused_as_outside_the_map`).
Left open, on purpose:

* Closed in WP10.1c: `Controller` refuses an unknown field inside `Ai(..)` like the other enums
  (`an_ai_controller_is_read_and_its_profile_name_is_checked` in `tests/match_files.rs`), and the old
  `MatchDef::check` with its overflow on `cell + footprint` is gone with the type.
* `defeat: [NothingLeft]` for a player that starts with only unarmed units (or nothing) is accepted by
  `check`, although that player would lose at once; the start rule covers only `NoStanding*`.
* Settled in 10.1b: a victory goal `NoStanding*` asks about the player's **own** structures, like a defeat
  goal (see below); "destroy the enemy's X" cannot be expressed with these goals and needs a later goal.
* Runtime questions for 10.2/10.3: a `Loop(to)` may point at its own step (a loop without progress), and a
  `ForceTrigger` may name its own trigger.

## The goals in the simulation (WP10.1b)

Code: `crates/sf_sim/src/outcome.rs` (`Goal`, `Goals`, `MatchRules::with_goals`, `decide_goals`),
`crates/sf_bridge/src/lib.rs` (`mission_goals`, `mission_rules`), `tools/sf_headless/src/scenario.rs` (a
`match_file` is read as a mission). The simulation has its own goal types, over `Kind` and building
functions, and does not depend on `sf_data`: `NoStanding(function)`, `NoStandingKinds(kinds)`, `NothingLeft`,
`LastInMatch`. **Names:** the format's `NoStandingRoles(roles)` is the sim's `NoStandingKinds(kinds)`; the
bridge turns each role into its kind. A function is hashed by its permanent number
(`BuildingFunction::number`), not by the enum's position. `Goals::new` sorts and de-duplicates
both lists (and the kinds), and refuses `LastInMatch` as a defeat goal and an empty kind list.

* **What a goal asks.** `NoStanding(F)`: the player owns no **standing** structure (complete, not being sold,
  with hit points left) of the function `F`. `NoStandingKinds`: no standing structure of those kinds; one under
  construction or being sold does not count (`no_standing_roles_does_not_count_a_structure_under_construction`,
  `no_standing_roles_does_not_count_a_structure_being_sold`). `NothingLeft`: no standing structure and no armed
  unit; a harvester or an object counts for nothing (`nothing_left_counts_standing_structures_and_armed_units_only`).
  `LastInMatch`: every other player is defeated. **All of them ask about the player's own things, in a victory
  list too**: a victory goal `NoStanding*` holds when the player itself owns no such structure. That is the 10.1a
  meaning, kept on purpose; "destroy the enemy's X" needs a goal of its own in a later work package.
* **When.** At the end of a tick, in the same place and on the same events as the default rule (`match.md`):
  every tick until the match began, afterwards only after a removal or the start of a sale. The scan walks the
  slots in ascending order and asks, per player still in the match, each distinct question its goals name; it
  stops once every question was answered yes. An answer can only turn from no to yes while scanning, so the
  early exit holds per player per question.
* **The match begins** at the first check at which no player is defeated by its own goals (with the default
  goals: everyone owns a construction centre). A player without defeat goals never holds it up
  (`under_goals_the_match_begins_when_no_player_is_defeated_by_them`).
* **Order inside one check.** First the defeats: every player still in whose defeat goals hold (**any**),
  ascending. Then the winners among those left: all victory goals hold and there is at least one (**all**);
  `LastInMatch` sees the defeats of this same check. Nobody left: **draw**. Exactly one winner: it wins. Two or
  more winners in the same tick: **draw**, as when the last players fall together
  (`two_goals_reached_in_one_tick_are_a_draw`). An empty `victory` never wins and an empty `defeat` never loses
  by the state of the world (`empty_lists_never_decide_by_the_state_of_the_world`); such a match can stay
  undecided.
* **Same as before for the default.** When every player has the default goals the old code path runs and the
  goals are **not hashed**, so section `Z`, the rules digest and every committed checksum are as before
  (`a_default_world_hashes_as_before_goals_existed` pins two literals; the 48 earlier CI scenarios keep their
  `.expected`). Other goals are hashed after the player list, in canonical order, so the order of a list in a
  file never moves a checksum (`the_order_of_a_goal_list_means_nothing`).
* **Save files.** The goals are rules (rules digest), not saved state. With goals that are not the default the
  restore check of section `G` asks only what holds for every goal, since a goal can decide without the others
  being defeated: while undecided, fewer defeats than players; a winner takes part and is not defeated; the
  result tick lies below the world's tick and not before the last defeat (`save.md`, *Restore checks*).
* **A trigger is never silently dead.** WP10.1b refused every trigger at world build, WP10.2e and WP10.3a only what nothing
  ran yet; since WP12.8-4 everything runs and only wrong names are refused (`triggers.md`, *From the mission file*;
  `a_mission_with_a_trigger_that_runs_builds_and_its_trigger_decides`,
  `a_mission_with_teams_builds_and_a_team_without_an_action_never_comes`).
* **A victory goal that already holds at the start is refused** by `MissionDef::check`: a victory
  `NoStanding(F)` for a player that starts without a structure of `F`, or `NoStandingRoles` for one that
  starts without any of the roles, would let it win at the first check
  (`a_victory_goal_that_already_holds_at_the_start_is_refused`). `NothingLeft` as a victory goal is not
  checked this way (like the defeat side, see *Left open*).
* **A default player in a world with goals** is decided by `decide_goals` exactly as by `decide`: its
  construction centre counts from completion and stops counting at the start of a sale, and nothing else
  keeps it in (`in_a_mixed_world_*`). Only structures count for `NoStandingKinds`, also when a unit's kind is
  listed (`a_unit_of_a_listed_kind_does_not_count_for_no_standing_kinds`).
* **`with_match` keeps its requirement.** A world with match rules still needs a construction-centre kind in
  its building table, also when no player's goals ask for one.
* **Scenario `goal_roles`** (`assets/scenarios/goal_roles.ron`, mission `goal_roles_defs/mission.ron`, test
  `tools/sf_headless/tests/goal_roles.rs`): player 1 starts without a construction centre with the defeat goal
  `NoStandingRoles(["power_plant", "barracks"])`; six light tanks of player 0 shoot down its two power plants
  and its barracks; it is defeated at tick 742, the tick the last one falls, and player 0 wins. Under the
  default goals the same world never begins (`with_the_default_goals_the_same_world_has_no_result`). Pinned in
  `goal_roles.expected` and run by CI (49 scenarios before WP10.2e, 51 with `trigger_hold` and `trigger_ford`; the list is in `ci.yml`).

Mutations, each failing a named test: the default goals hashed (`a_default_world_hashes_as_before_goals_existed`);
`any` turned into `all` for the defeat list (`defeat_is_any_goal_and_victory_is_all_goals` and two more);
`NoStandingKinds` counting a structure under construction or being sold (both `no_standing_roles_*` tests);
the draw of two winners in one tick turned into a win (`two_goals_reached_in_one_tick_are_a_draw`); goal lists
not sorted (`the_order_of_a_goal_list_means_nothing`); a mission with teams accepted (they were refused until
WP12.8-4). These are 6 of the 17 mutations; the full list,
each with its failing test, is in the body of PR #187.

**Not done (later).** No goal of the form "destroy the enemy's X", no time-based goal.

## The game reads a mission (WP10.1c)

* **One reader.** `matchplay::load` reads the match file (`--match NAME` or a path) with `MissionDef::from_ron`;
  `matchplay::check` and `MissionDef::check` check it against the definitions and the map; `matchplay::configure`
  builds the world with `playfield::with_match(world, def, defs)`, which gives the world the goals of the mission
  (`sf_bridge::mission_rules`) and, right after the match rules, its trigger rules
  (`sf_bridge::mission_triggers` plus `World::with_triggers`), exactly as `sf_headless` does. Every path of the
  game goes through `match_fresh` (a new match, a restart, `--load`, `--replay`, Watch last game), so every
  one of them rebuilds the same rules; `tools/sf_headless/src/scenario/game.rs` (the world of a recorded game
  and of the tournament) does the same, so a record of a trigger match replays headless.
* **Refused with the bridge's message**, as any other load error of the game (a `String` out of `match_scene`,
  no panic): a mission that names something it does not have. The message names the trigger or the team, the part and the
  name. Test: `a_mission_with_a_wrong_team_is_refused_by_the_game_naming_it` (`runner.rs`: an owner who does not take part,
  a unit class and a place that do not exist).
* **Unbound named objects are refused on every path** that builds a world with trigger rules and steps it:
  after the first step `sf_bridge::refuse_unbound_objects(world, names)` turns a non-empty
  `World::unbound_objects()` into an error that names the objects. It is the one helper behind the game
  (`runner::match_start`), `run::drive`, `run::replay_log`, and `scenario/game.rs` (`build_world_at_speed`: a
  `game` scenario and the tournament). Tests: `an_unbound_named_object_stops_the_game_from_starting`
  (`runner.rs`), `a_named_object_the_start_commands_did_not_make_is_refused_by_name` (the `drive` path),
  `replay_log_refuses_an_unbound_named_object`, `a_game_scenario_refuses_an_unbound_named_object`
  (`trigger_missions.rs`). In the game the world's own refusal of a start object (`commands_ignored`) comes
  first and is the usual cause; the helper is what catches a name the commands did not make for another reason.
* **Saves and replays.** A game save of a mission with triggers holds section `T` (`save.md`, *WP10.2c*) and
  restores it: `a_save_in_a_trigger_mission_restores_its_trigger_state_and_ends_in_the_same_tick`
  (`crates/sf_game/tests/trigger_match.rs`: the fixture `trigger_count.ron` counts a variable up in every tick;
  a save after 250 ticks has the variable at 249 and fired counts 0 and 249, loads into a new thread and the
  match is decided in the same tick, 401, with the checksum of the uninterrupted game after every tick).
  `a_replay_of_a_trigger_mission_gives_the_same_checksum` (a save replays on a second thread to its checksum,
  `Proven`) and `a_recorded_trigger_mission_replays_headless_to_the_same_checksum_at_every_tick` (`--record` and
  `sf_headless`) show that a replay and Watch last game rebuild the same rules. The clock mission is played
  through a real `Runner` and `sf_game --match`: `the_game_wins_a_trigger_mission_by_its_clock_at_tick_600`
  (sim thread), `a_runner_plays_a_trigger_mission_to_its_win` (`runner.rs`).

* **The actions of WP10.3a in the game.** A `Message` stands in a panel at the top middle of the window, a
  `CameraTo` for the local player moves its camera to the middle of the zone, a `RevealZone` lifts the shroud
  in the picture after the step it ran in (`triggers.md`, *The actions of WP10.3a*). The notes come from a
  queue of the sim thread (`SimHandle::drain_notes`; it keeps every note unless more than 256 wait, then the
  oldest are dropped) through `crate::mission_notes::MissionView`; the
  texts and zones come from the mission (`MissionHost::of`), the look from `assets/config/mission_look.ron`
  (pinned by `sf_data::mission_look`'s test). The panel is not saved: a loaded game starts with none. Test
  through a real `Runner`: `the_actions_of_wp10_3a_play_save_load_and_replay_through_the_runner`
  (`runner/trigger_tests.rs`, the fixture `trigger_actions_defs/mission_game.ron`: play, save at tick 5 and
  load with the same checksums to tick 20, replay to `Proven`).
  Two things a player can notice, both by design: (a) in a replay (`--replay`, Watch last game) the stage
  runs again, so every `Message` shows again and the camera follows the `CameraTo`s of the local player,
  which for a watcher is player 0; (b) a message stands for `show_ms` of **wall clock**, so it also runs
  out while the game is paused.

## Difficulty (WP12.8-9)

The campaign screen has a button "Difficulty: Easy / Normal / Hard" (Normal by default, kept for the session only).
The level is the start value of the trigger variable `difficulty` (0, 1, 2), which a mission declares **last** and never
writes (start 1; the file check refuses it elsewhere, at another start, or written, and `level_credits` for a level other
than 0 or 2, an unlisted player, a repeat or too many credits); `level_credits: [(level, player, credits)]` changes start credits. `sf_bridge::with_difficulty` sets both.
Because nothing writes the variable, `sf_bridge` settles it before the world is made: triggers whose level condition
fails are left out, the other level conditions, the variable and the teams nothing names are dropped. So `sf_sim` has no
new rule or state, and a mission at Normal is the same world, checksum for checksum, as before. Triggers that only
another level has stand at the end of the list.

A game at Easy or Hard carries `difficulty_easy` / `difficulty_hard` where a match carries its AI level (the identity of
a save, the `ai_level` of a record), so a save loads and a record replays at its own level. A save of a mission made
before the file changed follows the usual rules check.
