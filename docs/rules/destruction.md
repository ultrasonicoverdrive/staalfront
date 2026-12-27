# Destruction (WP5.5)

Until WP5.5 a unit or structure shot to zero hit points stayed in the world: it held where it fell, was nobody's
target and fired no more ([`weapons.md`](weapons.md), [`targeting.md`](targeting.md)). Since WP5.5 a world that is
given the **destruction settings** removes it, frees its cells, may leave a wreck or rubble, and settles who is
credited with the kill. The rules and every number are ours (clean-room, B5); `docs/red-alert-analysis.md` only
says that a destroyed object leaves the map and may leave debris.

**It is opt-in per world**, like targeting. `World::with_destruction(config)` turns it on,
`sf_bridge::destruction_config` makes the config from `sim.ron`, and the headless runner gives it to a scenario
that says `destruction: true` (which needs `combat: true`). A world that is not given one behaves exactly as it
did: a unit at zero stays where it fell, nothing about destruction is hashed, and every checksum that was pinned
before is what it was (below). `sf_game` gives its world the settings (below, "The game").

## The settings (data)

`assets/config/sim.ron`, read by `sf_data::sim_settings`:

| Field | Meaning | Bounds | Shipped |
|---|---|---|---|
| `wreck_ticks` | how long a vehicle wreck lies where the vehicle was destroyed (20 ticks are a second) | 1 to 72000 | 600 (30 s) |
| `rubble_ticks` | how long the rubble of a structure lies where it stood | 1 to 72000 | 1200 (a minute) |
| `wreck_min_size_tenths` | the smallest body, in tenths of a cell across (`size` of `unit_defs.ron`), of a mobile unit that leaves a wreck; 0 means every mobile unit does | 0 to 80 | 10 (one cell) |

`DestructionConfig::DEFAULT` is the same three numbers; a test keeps them equal. Worlds, tests and scenarios that
are not given settings use the defaults. Which units leave a wreck is the one rule that is not a class of its own:
the simulation has no "vehicle" category (the unit table knows mobile, structure and object), so a mobile unit
leaves a wreck when its body is at least `wreck_min_size_tenths` across. In the shipped data that is every
vehicle (1.2 to 1.5 cells) and no infantryman (0.4 to 0.6). Objects (a crate, an ore field) have zero hit points
and are never destroyed.

## Death: one point in the tick

Death happens at **one defined point of the tick**: `World::reap`, right after the weapon stage and before the
return fire. The weapon stage keeps the two-pass rule ([`projectiles.md`](projectiles.md)): everything is decided
from the state at the start of the tick, then all the damage of the tick is applied at once, summed per victim
and saturating at zero. Nothing in a tick has seen a death, so two units that shoot each other to zero on the same
tick both fire and both die (test `damage_of_the_whole_tick_is_in_before_anyone_dies_...`). The stage:

1. removes the wrecks that are due (a wreck made on tick *t* lasts `wreck_ticks` ticks: it is in the world after
   ticks *t* to *t* + N - 1 and gone after tick *t* + N);
2. finds the dead: every entity made from the unit table whose kind has hit points and whose hit points are now
   zero, in slot order;
3. works out, from the state as it stands (nobody is removed yet), what each one was, where, and who is credited
   (below);
4. counts the credit, leaves the wrecks, and only then removes the dead with the same `despawn` a `Despawn`
   command uses: the slot's generation goes up (every id issued for it is stale), a structure frees all its cells
   in the same call, and the routes and flowfields over those cells are rebuilt;
5. replaces the list of the tick's deaths (`World::deaths`, `Snapshot::deaths`).

### Zero hit points no longer mean two things

The WP5.1 follow-up: zero hit points meant both "cannot be damaged" (a kind with no hit points) and "shot
down". In a world with destruction an entity at zero is **always** the first (a crate, a legacy entity that was
not made from the table); a shot-down entity does not exist any more, so no flag is needed. A world without
destruction still has the old reading and the old workaround (`Targeting` holds a unit at zero where it fell).

### What pointed at the dead

All of it already ended cleanly for a despawned entity, because ids are generation-checked; WP5.5 adds tests
that it does for a destroyed one:

* an `Attack` order, a `Pursue` engagement, a `Guard` of an entity, a turret aim, a queued attack: the target is
  no longer a live entity, so the order ends (the unit goes idle or begins the order it had) and nothing is fired;
* a command that names the dead id is ignored;
* a projectile in the air that was aimed at it: a guided one goes on to the last place it saw, a straight or
  arcing one to where it was aimed, and goes off there with no victim (`ImpactCause::Arrived`); it was already
  so for a `Despawn`;
* a formation loses the member and goes on with the rest;
* a shell that outlives its gunner still counts for the gunner's side (below).

## Cells

A destroyed structure frees **every cell of its footprint** (`occupied_cells()` goes down by the footprint, the
cells can be built on at once), and the pathfinding graphs of the sectors they lie in are rebuilt (the epoch
changes, which makes walking units ask for a new route and a flowfield through the area recompute). Several
structures that fall on the same tick give the same result in every order (test
`structures_that_fall_on_the_same_tick_free_the_same_cells_in_every_spawn_order`).

## Wrecks and rubble

What dies may leave a **`Wreck`** (`World::wrecks`, `Snapshot::wrecks`):

| Dead | Leaves | Size |
|---|---|---|
| a mobile unit whose body is at least `wreck_min_size_tenths` across | a vehicle wreck (`WreckKind::Vehicle`), lying for `wreck_ticks`, with its facing | the diameter of the unit |
| a structure | rubble (`WreckKind::Rubble`), lying for `rubble_ticks` | its footprint and anchor cell |
| a smaller mobile unit (infantry) | nothing | |

**A wreck blocks nothing.** Decision: a wreck or a pile of rubble is a record in the world, not an entity and not
an occupant of a cell. It has no slot and no id, takes no order, cannot be shot, does not push anyone in the
crowd pass, and a unit walks straight over it; the rubble's cells are free the moment the structure falls.
Reasons: it is the simplest rule that cannot trap anyone (a field of wrecks after a big fight must not become a
maze), it keeps the pathfinding graphs as they are, and it costs nothing per tick. The price is that a unit can
stand on top of a wreck, which is what the picture shows (a vehicle wreck is low; the walls of rubble are not, see
Deferred, 6). A slowing or blocking wreck would
be a data field of the settings and a use of the occupancy; nothing needs it yet.

**A building clears what lies under it.** `place_footprint` removes the rubble that overlaps the new footprint
and the wrecks whose middle is in it, so a base can be rebuilt on its own ruins without the old picture showing
through.

**Order.** The wrecks are kept sorted by a total key (where they lie, y then x, then kind, unit, owner, born,
expires), not in the order the dead were found in (the slot order), so nothing about the list depends on which
slot a unit had. The same holds for the list of a tick's deaths.

**They expire.** After the number of ticks of the settings (`Wreck::expires`, `ticks_left`): the wreck simply
leaves the list; the presentation may fade it over its last ticks (`WreckView::ticks_left` counts the states of
the world it is still in, the last being 1).

## Kill credit

Recorded with the death (`Death::killer`, `Death::assists`), counted per player (`World::tally_of`: kills,
assists, losses) and per unit (`World::kills_of`), all of it **state**, hashed.
The tally counters saturate at `u32::MAX` (WP13.1c-1; were `+= 1`): a debug build would panic and a
release build wrap to 0 on one more death, so the builds would differ. Unreachable in play; below
the maximum nothing changes (`docs/rules/save.md`).

The rule, which does not read `Shot::hp_after`, `Impact::hp_after` or the order of the shots (the WP5.1 and
WP5.4 follow-ups: that order follows the slots and would give the kill to whoever has the lowest slot):

* The weapon stage notes every piece of damage with its shooter (`Hurt`), once, whatever hit it came from
  (an instant shot, a projectile, a splash). For a victim that died this tick the pieces are summed **per
  shooter**.
* Only damage of an **enemy** counts (another owner). Damage of the victim's own side, and of the victim itself
  (a blast that reaches its shooter), is no one's kill: a victim that only its own side hurt has no killer and
  scores nobody a kill.
* The shooter with the **most damage** in that tick is the killer; the others are assists, in the same
  order. Ties are broken by where the shooter stood, `(y, x)` (north first, then west), then by player, and only
  then by the shooter's id, which can decide only between two shooters of one player at exactly the same spot
  that did exactly the same damage. A shooter that is gone (a shell that outlived its gunner) has no place and
  comes after those that have one; it still scores for its player.
* The killer's player gets a kill, each assist's player an assist, the victim's player a loss. The killer's
  unit gets one kill in its own count if it is still in the world (a unit that dies on the same tick keeps its
  credit with its player but loses its own count with its slot): that is the number a later veterancy rule reads.

Only the killing tick's damage counts. A unit that took 90 percent of a victim's hit points on earlier ticks
gets nothing if another finishes it. That is the brief's rule and the simplest; an accumulated share (damage
per attacker kept in the victim until it dies, or until it has not been hurt for a while) is a column and a
hash section, and the first rule that needs it (veterancy, score) can ask for it.

## Effects hook

`Snapshot::deaths()` lists, for the last tick, each death with its tick, the victim's (stale) id, kind, owner,
class (mobile or structure), position, facing, size (a diameter) and footprint, what it left (`wreck`), and
the killer and assists. WP5.6a draws the explosions from the deaths of its own queue (`sf_game::fx_events`, which is
lossless; see [`effects.md`](effects.md)), not from this list. It is a report: replaced by every step, not hashed.
`StepReport::deaths` counts them. In the simulation the list is complete per tick. `sf_game`'s
`SimSnapshot::deaths` is not: the sim thread runs up to `1 + max_catch_up` steps in one pass and publishes one
snapshot after them, so it carries only the last step's deaths, and the deaths of the earlier steps of a
catch-up pass reach no snapshot at all; reading every snapshot does not help. Lossless delivery to the
presentation is WP5.6a's effects event queue in `sf_game`, filled in the sim thread right after each
`world.step()`.

## The checksum

A new section `X` is written **only in a world with destruction settings**:
the settings, every wreck (kind, unit, owner, place, facing, size, footprint and anchor, born, expires), the
tally of each player, and the kills of each live unit. It comes after the targeting section and before the buildings section `B`. The deaths of the last tick are not hashed. A world
without the settings hashes as before. Tests: `destruction::tests::every_part_of_the_state_is_in_the_checksum`
and `..._report_of_the_last_tick_is_not_in_the_checksum`.

## Order independence

Everything in a tick that has to choose between units is decided by position, not by slot: the dead are found
in slot order but the wrecks and the list of deaths are sorted by place, the killer is chosen by damage and
place, and the structures that fall together give the same cells in every order. Permutation tests spawn the
cast in every order and compare the outcome by starting place: a fight with deaths (5 units, 120 orders), equal
damage from three shooters (24 orders), two walls that fall together (720 orders). The known exception from
WP5.4 stays: a mobile unit is born with a random facing drawn from its spawn serial, so these tests use units
that turn in one tick.

## Deferred

1. **Death blasts.** `fuel_depot` has `death_blast: (radius 3, damage 200)` in the definitions; destroying it
   does nothing special yet. A blast would be a hit at the structure's place applied in the same death stage (and
   would have to settle chains of deaths in one tick, in rounds).
2. **Veterancy, score, a kill feed:** the data is there (`kills_of`, `tally_of`, `Death`); nothing reads it.
3. **Damaged and destroyed models of structures** (`_damaged`, `_foundation` in the art pack), slowing rubble,
   wrecks that can be repaired or salvaged, vessel wrecks (a vessel takes the heavy vehicle wreck for now).
4. **Accumulated credit** (above).
5. **Visual effects** (explosions, smoke): done in WP5.6a ([`effects.md`](effects.md)). Rubble sinks away at its
   end (below, "How a structure comes down"); the wreck of a vehicle still goes from one frame to the next.
6. **A unit in the walls of rubble.** A unit may stand on rubble, and since WP11.14l-1 up to 2.6 m of the walls of a building still
   stands there: the unit then sticks through them. Nothing keeps it out or moves the walls aside.

## The game (`sf_game`)

The sandbox world gets the weapon table, the targeting settings and the destruction settings
(`playfield::with_combat`, the numbers of the shipped `sim.ron`), so the units fire and fall in the viewer. The
sandbox used to put the two gatherings six cells apart, which with units that pick their own targets would have
started a battle on the first tick. **In a world that has a weapon table the bases stand ten cells farther out
from the middle (24 instead of 14), so that the gatherings are about 24 cells apart, more than any mobile unit's
reach (the howitzer's 10)**; a world without weapons keeps the old layout, which the tests of formations in a
base are measured on (`formation_base.rs`). The sandbox test `the_sandbox_does_not_attack_itself_once_the_world_has_weapons`
runs a minute of game time on three maps and requires no shot. A fight starts when the player sends units
across, or with the `--fight` option of `sf_game` (every armed mobile unit attack-moves to the other side's
base), which `--shots-tick N` waits for before taking the screenshots of `--shots`.

The wrecks and rubble are drawn from the models of the art sets (the vehicle wrecks `neutral_wreck_light_vehicle`,
`..._medium_...` and `..._heavy_...` of set v5 since WP11.6d, set v3 before (it lacked the LOD2 nodes), and the rubble: `neutral_rubble_1x1`, `2x2` and `2x3` of set v6 since WP11.14l-1 (`ruin_models.md`), `3x4`, `4x4` and `4x5` of set v5 since WP11.6c): a
vehicle's by its size (in the shipped data up to 1.2 cells light, up to 1.3 medium, the rest heavy), rubble by the nearest footprint
area, scaled to fit the structure's real footprint; a dark primitive of the right size stands in if a model does
not load (with a warning). The model files, the size bounds and the colour are data in
`assets/config/wrecks.ron` (compiled in like `units.ron`, checked when parsed, `sf_game::wreck_looks`). They are drawn in an added colour of the style (`looks::with_wreck_colour`, dark grey,
after the four players': the players' palette in `units.ron` is unchanged), as instances that are not entities:
they have an id no entity has, so a click on one selects nothing. The `fx` nodes of these models are missing (the
checker's finding); WP5.6a's smoke does not need them (the fallback of `effects.md`), WP5.6b reads them. The
screenshots are in `docs/screenshots/wp5.5/`.

**A ruin by structure (WP11.14l-5).** `wrecks.ron` also has the table `ruins: [(unit, faction, model)]`, each pair once, at most 64 (look kinds `0xFF40 + index`): the rubble of a listed structure of a listed faction (that of the owner) is drawn as that model, fitted to its footprint; every other rubble as before. Listed: the seven Meridian structures of set v6, and the Veyran power plant, barracks, refinery, construction center, vehicle factory, radar and ore silo ([`structures_v6.md`](structures_v6.md), "The cold ruin"). Also listed (WP12.9-10): the `relay_transmitter` and `guarded_transmitter`, for either owner faction, drawn as the mast's own rubble `set_v5/neutral_relay_transmitter_rubble.glb`; the mast also has a `_heavily_damaged` model beside `_damaged` (both roles). A model that cannot be loaded is a warning by name and the structure leaves the rubble of its footprint; a unit id that is no structure of the definitions is refused when the roster is built. The ruin shapes count with the other shapes against `sf_render::MAX_SHAPES`, the only bound of the roster since WP13.1g.

**A wreck by unit kind (WP11.12n-1, n-3).** `wrecks.ron` also has the table `by_unit: [(unit, faction, model, ways)]`. It lists the burnt-out heavy tank (WP11.12n-3), light tank (WP11.12n-5), siege artillery and harvester (WP11.12n-5b; the siege artillery without `turret_off`, the harvester only `side_torn`), and the six wheeled vehicles (WP11.12n-6: light and amphibious transport Meridian, repair truck Meridian and Veyran, transport truck Veyran, supply truck Neutral; only `side_torn`), each once per faction that has it (`faction: Some(Meridian)` / `Some(Veyran)`; the faction is that of the owner, found as for the living tank by `faction_of_owner`; an entry without `faction` serves any faction without its own; unit and faction together are unique), a unit or faction without an entry takes its size class. A wreck whose `WreckView::unit` is listed
takes that entry's model (its own look kind `0xFF00 + index`, at most 64 entries, one more shape in the style per model file not used yet);
an unlisted unit falls back to its size class; rubble is never remapped. `ways` is the list of ways of breaking
(`turret_off`, `turret_twisted`, `barrel_droop`, `side_torn`; how each is drawn: [`wreck_models.md`](wreck_models.md), "The four ways"); the way of a wreck is
`way_of(wreck, ways)`, an FNV-1a hash of `(pos.x, pos.y, born)` modulo the number of ways (no RNG, no clock, the
same in a replay; `Roster::wreck_way`). A way the model has no turret or guns for is left out when the roster is built. Refused when parsed: an empty or repeated unit id,
a model that is no relative `.glb`, no ways, a way twice, an unknown way name, a number of `poses` out of its bounds; refused when the roster is built, by
name: a unit id the definitions do not know. A model that cannot be loaded is a warning by name and the wreck of that unit takes its size class (the other models stay). Without models (`--models none`, or the
shapes-only roster the game falls back to after such a refusal) the models and the ways of the table are not used: every
wreck takes its size class, no wreck has a way, and an entry with a bad model is no error. The block `collapse` holds there
too. Presentation only: `sf_sim` and the checksum are untouched.

### The time stages of a vehicle wreck (WP11.12n-7)

A vehicle wreck goes through four stages, worked out in integers from its age (`lifetime - ticks_left`) alone
(`wreck_looks::stage_of`), so a paused game, a replay and a loaded game show the same one. The bounds are in
`wrecks.ron` `stages`, permille of the lifetime; with the shipped 600 ticks:

| Stage | Age, ticks | Light shown | Fire (`flames.wreck.life`, `sprites.ron`) |
|---|---|---|---|
| blast | under 30 (50 permille) | 0.55 | full |
| fierce fire | 30 to 179 | 0.62 | full (to `at: 0.3`) |
| smoulder | 180 to 389 | 0.80 | dying; gone at `at: 0.65` |
| cold | 390 and on | 1.0 | none |

The light is the share of its light the model shows (`Motion::with_dim`, in `Looks::wreck_motion`); rubble has none of
this. A lifetime of 0 is cold. The fire and smoke keep their own `life` table; a test holds the two bounds equal to it.
A vehicle wreck **stays solid** to its last tick: it does not sink or fade (rubble does), it just leaves the list.

The scorch under a vehicle that leaves a wreck has its own factor (`wreck_size_factor` of `decal_look.ron`, 1.7
against 1.3, same `min_m` and `max_m`), so the burnt ground reaches past the hull; it lives 90 s against the wreck's
30 s. Tests: `the_stages_follow_the_age_at_their_pinned_bounds`, `the_stages_line_up_with_the_fire_of_the_wreck`,
`bad_stages_are_refused`, `a_vehicle_wreck_is_dim_by_its_stage_and_rubble_is_not`,
`a_vehicle_wreck_has_a_wider_scorch_that_outlasts_it`. Pictures: the ignored test `a_wreck_at_its_four_time_stages`
(`tests/effects_screenshot.rs`, `SF_SAVE_SHOTS`).

### How a structure comes down (WP11.14l-3)

`sf_game::collapse`, numbers in the block `collapse` of `wrecks.ron`. Presentation only. Everything follows from the record of
the rubble (`lifetime - ticks_left` is its age, which is the tick minus `born`), the frame's alpha and a hash of place and
`born`; there is no memory, so a pause, the game speed, a loaded game and a replay show the same.

| Age, ticks | What is drawn |
|---|---|
| 0 (nothing has moved yet) to `shell_ticks` (30) | **the shell**: the structure's `_heavily_damaged` model (its ordinary one if it has none) in its owner's look, sinking by the square of the time to `shell_sink_m`, tipping 3 to 7 degrees any way (`FallPose::roll` is new beside `tilt`), shaking at first, and going dark, all its parts, to `shell_dim` of its light; a gun points straight ahead |
| 0 to about 72 | the dust ([`effects.md`](effects.md), "The dust of a collapse") |
| from `rubble_from_ticks` (8) | **the rubble**, rising from `rubble_sink_m` deep in `rubble_rise_ticks` (14) |
| from `fire_from_ticks` (46) | its fire, from small to its full size in `fire_grow_ticks` (20): earlier it would burn on top of the dust |
| the last `end_ticks` (40) of `ticks_left` | the rubble sinks as deep again |

Rubble that is older when it is first seen (a loaded game, out of the fog) lies there at once; one that comes into sight in
the middle of its fall is seen from that moment on. The shell and the dust ask the fog what the rubble asks (`wreck_shown`). The shell is inert (no pick, no icon) and has a slot after those of the wrecks; ghosts are
numbered after the shells. Numbers out of their bounds are refused by name. With `--sprites off` the shell and the rubble
move the same, with the old puffs in place of the cloud.

| Test (`collapse/tests.rs`, `fx/collapse_tests.rs`) | Catches |
|---|---|
| `the_shell_is_there_until_it_is_down_and_falls_faster_and_faster` | the bound of the shell dropped or one off, a linear sink, the first tick played twice |
| `the_gun_of_a_defence_building_stays_ahead_as_it_goes_down` | the gun turning to the middle of the map |
| `it_leans_a_few_degrees_any_way_by_where_and_when_it_died` | no lean, a hash without place or tick |
| `the_rubble_is_hidden_before_its_moment_and_then_comes_up` | rubble there from the start |
| `old_rubble_simply_lies_there` | a late collapse |
| `at_the_end_of_its_time_the_rubble_sinks_away` | an end worked out from the age in place of `ticks_left` |
| `the_shell_carries_the_owners_look_and_has_a_slot_of_its_own` | the wreck colour, the other faction's model, a shared slot, a living structure drawn otherwise |
| `nothing_comes_down_under_the_fog` | the fog not asked for the shell or the dust |
| `bad_numbers_are_refused_by_name` | a number not checked |

**Gaps.** The record does not say how far the structure was built or how damaged it was, so one that dies as a building site
also falls as its heavily damaged model. Nor does it say where its gun pointed: the gun of a defence building jumps to
straight ahead as it dies. A new building on the place clears the rubble early, and the shell and the cloud end with it, at
once. The wreck of a vehicle does not sink at its end. The model sinks in one piece: no wall falls over.
