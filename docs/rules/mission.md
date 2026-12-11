# The mission file (WP10.1a)

The mission file is the match file of WP7.6 (`match.md`) with what a mission needs on top of it: **goals** per
player, **zones**, **variables**, **teams** and **triggers**. Code: `crates/sf_data/src/mission.rs`
(`MissionDef`). Tests: `crates/sf_data/tests/mission_rules.rs` (every rule), `mission_files.rs` (the files that
exist, and the example), fixture `crates/sf_data/tests/fixtures/mission_example.ron`.

**Where the line falls.** WP10.1a was the format and its validation in `sf_data` and nothing else. Since
**WP10.1b** two consumers read a `MissionDef`: the bridge (`sf_bridge::mission_rules`) and the headless tool
(a scenario's `match_file` is read as a mission); the goals run in `sf_sim::outcome` (see *The goals in the
simulation* below). The game and the AI still read `MatchDef` (`match_def.rs`).
WP10.1c moves the other consumers over and removes `MatchDef`. The simulation runs events, conditions and
variables (WP10.2a to c) and `Win`/`Lose` into the same outcome (WP10.2d); WP10.3 adds the other actions. Since WP10.2e the
bridge gives a mission's zones, variables, named objects and triggers to the world (`sf_bridge::mission_triggers`) and the
headless tool applies them; the game does not (it reads `MatchDef`, which refuses a file with triggers; the call moves into
the game with WP10.1c, which owes three things, listed under *Not done*). The example mission has teams and parts of WP10.3, so it is still only parsed and checked.

**The trigger runtime (WP10.2a).** How triggers fire in the simulation (the firing rule, the place in the tick,
the events, conditions and actions that run so far) is in `triggers.md`. The bridge refuses the parts that nothing
runs yet (WP10.3: teams, `TeamAlive`, `Message`, `SpawnTeam`, `DisbandTeam`, `RevealZone`, `CameraTo`, `Destroy`,
`ForceTrigger`) at world build, naming the trigger and the part. Where goals and triggers meet (WP10.2d): a trigger `Win(p)`/`Lose(p)` is decided in the same
check as the goals of its tick, in both paths (`decide` and `decide_goals`), and a `Win(p)` wins even when the
victory goals of `p` do not hold (`triggers.md`, *Verdicts*).

**Provisional.** The parts WP10.2 runs (`Always`, `Time`, `EnterZone`, `Destroyed`, `AllDestroyed`,
`MoneyAtLeast`, `Built`, `PowerShortage`; `VariableIs`, `VariableAtLeast`, `VariableAtMost`, `MoneyAtLeast`,
`ObjectStanding`; `Win`, `Lose`, `SetVariable`, `AddVariable`) are the vocabulary of the simulation since WP10.2e and
no longer provisional. The vocabularies of `TeamOrder` and of the WP10.3 parts are the lists PLAN names, fixed so
that the editor (WP10.4) has a target; WP10.3 may change them. Everything
else (goals, zones, variables, names, the match-file part) is meant to stay.

## A superset of the match file

Every field of a match file keeps its name and meaning; every new field is `#[serde(default)]`. So every file
in `assets/matches/` and every frozen `assets/scenarios/*_defs/match.ron` loads as a mission with the defaults
and `MissionDef::as_match_def()` gives back exactly the `MatchDef` (`every_shipped_and_frozen_match_file_loads_as_a_mission_and_equals_its_match_def`,
field by field: 3 shipped and 11 frozen files, counted so that a vanished file fails the test). No file moves
in this WP. Added: `name: Some("hq")` on an object (an `Option`, so RON wants `Some(..)`), and per player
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

## Zones, variables, teams, triggers

* `zones: [(name, min: (x, y), max: (x, y))]`: integer cells, both corners included, `min` not above `max`;
  `check` puts `max` on the map.
* `variables: [(name, start)]`: integers from -1,000,000 to 1,000,000 (`start` defaults to 0).
* `teams: [(name, owner, members: [(role, count)], orders: [..])]`: a **scripted group**, not an alliance
  (nothing changes who is hostile to whom; alliances would be their own sim work package). 1 to 32 member
  lines of 1 to 64 each, at most 32 orders: `MoveTo(zone)`, `AttackMove(zone)`, `Guard(ticks)`,
  `Loop(to)` (to a step at or before itself), `SetVariable(variable, value)`. `check`: each role is infantry
  or a vehicle and open to the owner's faction.
* `triggers: [(name, lifetime: Once | Persistent, events, conditions, actions)]` (no owner since WP10.2e: every
  event names its player): it fires when **any** event happens and **all** conditions hold. 1 to 16 events,
  0 to 16 conditions, 1 to 16 actions. Events: `Always`, `Time(ticks)` (from the start, or from the last firing),
  `EnterZone(zone, player)`, `Destroyed(object)`, `AllDestroyed(player)`, `MoneyAtLeast(player, credits)` (`>=`),
  `Built(player, role)`, `PowerShortage(player)`. Conditions: `VariableIs`, `VariableAtLeast`, `VariableAtMost`,
  `ObjectStanding(object)`, `TeamAlive(team)`, `MoneyAtLeast(player, credits)`. Actions: `Win`, `Lose`,
  `Message(text)`, `SpawnTeam(team, zone)`, `DisbandTeam`, `SetVariable`, `AddVariable(variable, amount)`
  (clamps), `RevealZone`, `CameraTo`, `Destroy(object)`, `ForceTrigger(trigger)`. What runs and what is refused at
  world build is in `triggers.md`; the WP10.3 parts (`TeamAlive`, `Message`, `SpawnTeam`, `DisbandTeam`,
  `RevealZone`, `CameraTo`, `Destroy`, `ForceTrigger`) are still provisional.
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

`MissionDef::check(defs, map_cells)` is `MatchDef::check` plus: roles in goals, teams and `Built` events exist
(`an_unknown_role_is_refused_by_check_naming_the_field`), zones lie on the map
(`a_zone_outside_the_map_is_refused_by_check`), and the goal-based start rule above. The three shipped match
files pass both checks (`the_shipped_match_files_pass_the_mission_check_like_the_match_check`).

## Not done

No runtime of any kind (see the line above). `match_def.rs`, `sf_sim`, `sf_bridge`, `sf_game`, `sf_ai`,
`sf_headless`, CI and every `.expected` are untouched. Start objects have no extras (hit points, facing: they
need new sim commands).
Every enum of the format (`Goal`, `TeamOrder`, `Event`, `Condition`, `Action`) refuses unknown fields
inside a variant (`unknown_fields_inside_a_variant_are_refused`), and a start cell near `u32::MAX` is
refused as outside the map instead of overflowing (`a_start_cell_at_u32_max_is_refused_as_outside_the_map`).
Left open, on purpose:

* For 10.1c: `Controller` in `match_def.rs` has the same gap (`Ai(profile: .., x: 1)` is accepted), and
  `MatchDef::check` has the same overflow on `cell + footprint`; `match_def.rs` is out of scope here.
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
* **What nothing runs is refused at world build** (WP10.2e narrowed the refusal of WP10.1b, which refused every
  trigger). `sf_bridge::mission_triggers` refuses teams and the WP10.3 parts (`TeamAlive`, `Message`, `SpawnTeam`,
  `DisbandTeam`, `RevealZone`, `CameraTo`, `Destroy`, `ForceTrigger`), naming the trigger and the part, because a
  trigger must never be silently dead (`what_no_wp_runs_is_refused_naming_the_trigger_and_the_part`,
  `a_mission_with_teams_is_refused_when_the_world_is_built`). Such a file still parses and passes `check`. A
  mission with only the parts WP10.2 runs builds (`a_mission_with_a_trigger_that_runs_builds_and_its_trigger_decides`).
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
  `goal_roles.expected` and run by CI (49 scenarios before WP10.2e, 51 with `trigger_hold` and `trigger_ford`).

Mutations, each failing a named test: the default goals hashed (`a_default_world_hashes_as_before_goals_existed`);
`any` turned into `all` for the defeat list (`defeat_is_any_goal_and_victory_is_all_goals` and two more);
`NoStandingKinds` counting a structure under construction or being sold (both `no_standing_roles_*` tests);
the draw of two winners in one tick turned into a win (`two_goals_reached_in_one_tick_are_a_draw`); goal lists
not sorted (`the_order_of_a_goal_list_means_nothing`); a mission with teams accepted
(`what_no_wp_runs_is_refused_naming_the_trigger_and_the_part`; WP10.1b's test of the blanket refusal was replaced by it in WP10.2e). These are 6 of the 17 mutations; the full list,
each with its failing test, is in the body of PR #187.

**Not done (WP10.1c and later).** `sf_game` (matchplay, playfield), `sf_ai/sites.rs` and `tournament.rs` still
read `MatchDef`, and `MatchDef` stays; only the scenarios of `sf_headless` read a mission. WP10.1c owes for triggers: (1) `mission_triggers` plus `with_triggers` after `with_match` in `sf_game`; (2) the same in `tools/sf_headless/src/scenario/game.rs`; (3) the refusal of a non-empty `unbound_objects()` after the first step in the game. No goal of the form
"destroy the enemy's X", no time-based goal.
