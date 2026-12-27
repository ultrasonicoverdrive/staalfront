# Saving and restoring the world

WP13.1a, extended by WP13.1b (pathing, flowfields, formations, turning), WP13.1c-1 (weapons,
projectiles, targeting, destruction) and WP13.1c-2 (ore, harvesters, stores and money, construction,
production, power). The code is `crates/sf_sim/src/save.rs` (format, sections,
gates, the weapon and engagement columns), the `save`/`restore` functions next to each struct of
`crates/sf_sim/src/path/`, `formation.rs`, `projectiles.rs` and `destruction.rs`, and
`crates/sf_math/src/bytes.rs` (the byte writer and reader). Tests:
`crates/sf_sim/src/save/tests.rs`, `crates/sf_sim/src/save/path_tests.rs`,
`crates/sf_sim/src/save/combat_tests.rs`, `crates/sf_sim/src/save/economy_tests.rs`,
`tools/sf_headless/tests/save_paths.rs`, `tools/sf_headless/tests/save_combat.rs`,
`tools/sf_headless/tests/save_economy.rs` (all run by `tools/sf_headless/tests/common/saves.rs`)
and the tests in `bytes.rs`.

## What a save is

A save holds the **dynamic state** of a world, never its rules. The configuration, the terrain, the
unit, movement, weapon and building tables and every setting stay out of the file. To load, the host
builds a fresh tick-0 world from the same match and assets exactly as for a new match, and calls

```rust
World::restore(fresh, &bytes) -> Result<World, SaveError>
```

after `World::save(&self) -> Result<Vec<u8>, SaveError>` made the bytes. `sf_sim` does no I/O: the
file is the host's (WP13.1e). Why: the tables are fixed when the world is made, untrusted bytes
never install rules, and a replay (WP13.2) needs the same header. The price: a save made with other
assets does not load (`SaveError::Rules`); a save of an older *format* is migrated by the host first (WP13.3b-2,
"Migration" below).

The test of a save is `restore(fresh, save(w)) == w` by `PartialEq` (with the reports of the last
tick, the stats, the interpolation columns and the checksum history put equal on both sides, see
"Derived" below), a resave that is byte for byte the first save, and a restored world whose
checksums tick for tick equal an uninterrupted run.

## Format

Everything is little-endian and fixed width. A `usize` (a length, a count) is written as a `u32`;
one that does not fit is an error, so the bytes are the same on every platform.

Header:

| Bytes | Field |
|---|---|
| 4 | magic `SFSV` |
| 4 | `format_version`, `u32`, now **9** (1 was WP13.1a, without `P`, `F`, `M` and `prev_pos`; 2 was WP13.1b, without `X`, `D` and the combat columns of `E`; 3 was WP13.1c-1, without `O`, `H`, `C`, `U`, `I` and `build_left`; 4 was WP13.1c-2, without `G`, `repairing` and `sell_left`; 5 was WP13.1c-3a, without `V`; 6 was WP13.1c-3b to WP10.2b, without `T`; 7 was WP10.2c to WP11.14c, without `p`; 8 was WP11.14d to WP12.8-2, without the teams in `T`) |
| 8 | `rules_digest`, `u64` (`World::rules_digest`) |
| 8 | `tick`, `u64`: the number of the next tick to run |
| 4 | the number of sections, `u32`, now 17 |

Then the sections, each a tag byte and a `u32` length, in this order:

* `W` world scalars: `spawn_serial` (`u64`), the free list (count, then each slot index in stack
  order, the last freed last), the number of occupied cells (a corruption check, see below).
* `E` entities: the slot count, then per slot its generation and a live flag; a live slot then has
  kind, owner, position (two raw `Fx`), the position before the last step (`prev_pos`, WP13.1b),
  facing, behaviour tag, target (flag + point), wander area
  (two points, as stored), random stream (state and increment), anchor cell, unit-table position
  (`def`), hit points, order, the queued orders (count + orders), `guard_walking`, turret facing,
  turret target (flag + id), the whole crowd memory (every field of `CrowdState`), the turn carry
  (`u16`, thousandths of a step) and the formation memory (every field of `Member`; member modes 0
  none, 1 lead, 2 direct, 3 flow, 4 wait); then (WP13.1c-1) the four weapon slots (each the reload
  count `wait`, `u32`, and the shots left of a burst `burst_left`, `u8`), the engagement memory
  (every field of `Engage`: the order to resume as a flag and an order, `chase`, `anchor`, `held`,
  `rest`, `aim`, `reach`, `cool`) and the kills (`u16`); then (WP13.1c-2) the construction ticks
  left (`build_left`, `u32`); then (WP13.1c-3a) the repair flag (`repairing`, a flag) and the sale
  ticks left (`sell_left`, `u32`). A free slot
  holds the neutral values `Entities::clear` writes, so only its generation is written.
* `Q` command queue: every pending command with its `(tick, player, sequence)` key, then every
  player's next sequence number.
* `X` projectiles (WP13.1c-1): the store whole: the generation of every slot (count, then each),
  every slot (a flag, then for a live one every field of `Projectile`: weapon, owner, player,
  target (0 a point, 1 an entity and its id), aim, position, the position and height of the tick
  before (not hashed, saved so that a restored store is equal by `PartialEq`), height, heading,
  span, fuse), then the free list in stack order. `live` is counted.
* `D` destruction (WP13.1c-1): every wreck in its order (kind 0 vehicle, 1 rubble; unit kind,
  owner, position, facing, size, footprint as a flag and two `u8`, anchor as a flag and two `u32`,
  born, expires), then the tally (count, then player, kills, assists, losses). Before `P`: the
  epoch rule of the path service counts the rubble of the last tick.
* `P` path service (WP13.1b): `epoch`, the sector epochs, `next_ticket`, `next_slot`, `scan`, the
  planner's memory (`Work`: the local search arrays and heap, the abstract search, the start and
  goal links, the leg's cells, the portal path, the raw route being smoothed), the job in flight
  (flag + every field), and the route column: its length (the service looks at the slots below it,
  so the length is state even though `Routes` compares equal whatever its length), then each route
  with its ring and portal path written from the front.
* `F` flowfields: every pool entry whole (identity, layout, region sectors, the `cost` and `dir`
  arrays, slots, holders, the running digest of the integration), the build in flight (`Cur`), the
  builder's memory (`Scratch`, with its local search, corridor search and integration heap) when it
  was made, and the counters and the clock (`next_serial`, `next_born`, `next_order`, `clock`,
  claims and looks left, the look lap, `built`, `nodes_last_tick`). Saved whole because the checksum
  sees the arrays only through the running digest.
* `M` formations: `next_serial`, then every formation (every field).

The sections of WP13.1c-2 follow, each empty in a world without that rule set (the rules digest says
which rule sets the fresh world has, so the reader knows):

* `O` ore: the number of field cells, the amount of each (`u16`, in field order), the `version`
  (`u64`). The running sum is derived (recomputed).
* `H` harvest: the record count, then per slot a bound flag and for a bound harvester `generation`,
  `load`, the phase (the checksum's tag, 0 search ... 10 manual), `wait`, `cell`, `focus`, `bad`,
  `dock` (flag + id), `own` (an order), `tries`, `spot` and the mail (count + replies; always empty,
  see below); then every dock of the last sync (id, owner, point, exit cell as two `i64`, side 0..3,
  bay: 0 free, 1 reserved + who + `left`, 2 unloading + who + `wait`; the queue as ids; the inbox as
  sender and message 0 request, 1 arrived, 2 cancel); then the ore delivered per player and, with
  storage rules, the store and the capacity per player (each a count and `(player, u64)` pairs).
* `C` money: what each player spent (pairs).
* `U` production: every factory record (id, rally as flag + cell, `repeat`, the items as kind and
  free flag, `done`, the status 0 idle, 1 building, 2 waiting for money, 3 waiting for exit, 4
  missing prerequisite + kind, 5 stopped, 6 not standing).
* `I` power: the totals of the last recount (player, made, used).
* `G` the match outcome (WP13.1c-3a), empty in a world without match rules: `begun` (a flag), the
  defeats in their order (count, then player `u8` and tick `u64`), the result (0 none; 1 won + tick
  + player; 2 draw + tick).
* `V` vision (WP13.1c-3b), empty in a world without vision rules: the stamp column (its length, then
  per slot 0 for none or 1 and the stamp: owner `u8`, anchor `x` and `y` `u32`, footprint `w` and `h`
  `u8`, sight `u32` in thousandths, and the `disc` flag), then the players (the length of the list,
  then per index 0 for no picture or 1, the `version` `u64` and the explored words, a count and
  `u64`s). Everything else is rebuilt (see *WP13.1c-3b* below).
* `T` triggers (WP10.2c), empty in a world without trigger rules: the variables (count, each `i32`),
  the bound named objects (count, each 0 for unbound or 1 and the id: index `u32`, generation `u32`),
  the triggers (count, each `done` and `pending` flags, `levels` `u16`, `since` `u64`, `fired` `u32`)
  and the `evaluated` flag; then (WP12.8-4, format 9), only when the rules have teams, per team in the order of the rules, without
  a count: `spawned` (flag), `waiting` (flag + zone `u16`), the members (count + ids), `step` `u16`, `begun` (flag), `since` `u64`,
  `place` (flag + zone `u16`) and `came` (flag + tick). See *WP10.2c: triggers* and *WP12.8-4: teams* below.
* `p` props (WP11.14d, format 8), empty in a world without props, **the last section**: the number of props, then per prop, in the
  order of the props file, its hit points `u32`, its fall direction `u8` (255 standing, else `0..16`) and the tick it fell `u64`
  (0 while it stands). 13 bytes a prop. See *WP11.14d: props* below.

Order tags are the checksum's (0 idle, 1 move, 2 attack, 3 attack-move, 4 guard point, 5 guard
entity, 6 scatter, 7 hold, 8 pursue, and since WP11.14k 9 attack-ground with its point, 10 attack-prop with the prop's
index `u32`, its aim point and its edge `Fx`; see *WP11.14k: force fire* below). Command tags: 0 `Spawn`, 1 `Place`, 2 `SpawnUnit`, 3
`PlaceStructure`, 4 `BuildStructure`, 5 `QueueUnit`, 6 `CancelUnit`, 7 `SetRally`, 8 `SetRepeat`, 9
`Repair`, 10 `Sell`, 11 `Order`, 12 `Stop`, 13 `AimTurret`, 14 `TakeOre`, 15 `Despawn`, 16
`SetWanderArea`, 17 `MoveTo`, 18 `CancelStructure` (WP6.12); the fields follow in declaration order. The binary command encoding
(`save::write_command` / `read_command`) is public: the replay of WP13.2 and the command log of
WP13.1e use it. All tags are pinned by `command_tags_are_pinned` and `the_header_is_pinned`.

## The rules digest

`World::rules_digest()` hashes (FNV-1a 64) the configuration (seed, size, speed, turn rate), the
terrain (whether it has a layer and its digest), the unit-table digests (stats, reach, turret, and since
WP11.12p round 2 the collision bodies, `UnitTable::body_digest`, written only when a kind has a `body` apart from
its `size`, so a world without them hashes as before), the
movement table, the kinds used up by their charge (`consumed_on_use`, WP4.5-consume; written only when there
are any, so a world without them hashes as before), the weapon table, the building table and its placement digest, who is which faction,
every collision and formation setting (each struct destructured without `..`, so a new setting is a
compile error until it is hashed), the path budget, the flowfield threshold and the replan settings,
the targeting and destruction settings (or that there are none; both `write_hash` destructure their
settings without `..`, WP13.1c-1), and for each optional rule set a flag whether the world has it
and its numbers (WP13.1c-2, each destructured without `..`): the ore (`Ore::write_rules`: `start`,
`max`, `regrow_amount`, `regrow_period` and the number of field cells; which cells are fields comes
from the terrain digest), the harvest (`Harvest::write_rules`: all 26 numbers of `HarvestRules`,
the harvester kinds, and with storage the capacity table and the price of a unit of ore, and (WP9.4b-1) the
income bonus, written only when the world has one: the bytes `income`, the number of players and each
(player, permille), so a world without it keeps its digest byte for byte), the money
(`credits_per_ore`), production (`queue_limit`, `exit_radius`, the build speed `num` and `den`, and
the production table by its stored digest, `ProductionTable::rules_digest`, which `new` takes over
every field of every `UnitBuild`, destructured), power (`shortage_floor_permille`,
`defence_cutoff_permille`), repair and sale (all four numbers, destructured without `..` since
WP13.1c-3a) and (WP13.1c-3a) the match rules (`Outcome::write_rules`, `MatchRules` destructured: the
number of players and each player, ascending, then (WP10.1b) the goals of every player, only when some
are not the default, so a default world's digest is as before) and (WP13.1c-3b) the vision rules (`VisionRules`
destructured without `..` in `rules_digest`, all four fields unconditionally: a flag, the legacy
sight, the number of sights and each kind and sight, the gate flag `acquire_needs_sight`, the number
of shared pairs and each pair; the checksum's `write_hash` hashes the gate and the pairs only when
set, the digest always) and (WP10.2c) the trigger rules: **only when the world has them**, the bytes
`triggers` and the stored digest of the whole compiled `TriggerRules` (made once by `Triggers::new` with
`TriggerRules::write_hash`, which destructures the rules without `..`); a world without trigger rules
writes nothing for them, no flag byte, so its digest is byte for byte the one of format 6 (the pattern of
the goals of WP10.1b; it lets WP13.3b-2 migrate a v6 save by inserting the empty section `T` only) and (WP11.14d) the props: **only when
the world has them**, the bytes `props` and the digest of the props rules (`PropRules::digest`: every kind with its crush rule, the infantry
classes, every placement in order); a world without props writes nothing for them, so its digest is the one of format 7 and the migration
7 -> 8 appends the empty section `p` only. The teams are part of the digest of the trigger rules, only when there are any, so the step 8 -> 9
leaves the digest alone. Cover that hides (WP12.9-7) is in the digest only when the world has it, the bytes `cover`, the zones and
the kinds (`CoverRules::write_rules`); it has no state, so no section and no new format. The building table enters by its
two digests as since WP13.1a; `digest_of` now destructures `BuildingStats` without `..` (the same
bytes, no pin moves). Until WP13.1c-2 the ore entered by its fingerprint (the current amounts, so
only an ore at its start could restore) and harvest, production and power only by their presence;
that is replaced by the numbers above. Until WP13.1c-3b only the presence of vision rules was
hashed; `every_vision_rule_is_in_the_digest` (`vision/save_tests.rs`) now changes each on its own
(the legacy sight, a sight, a kind, a kind less, the gate, no pair, another pair, one pair more, gate
and pairs both off, no vision rules) and asserts another digest. Until WP13.1c-3a the match rules too entered only by their
presence; another player list now gives another digest (`the_match_and_repair_numbers_are_in_the_digest`:
two, three other and four players, each of the four repair numbers, no match rules). The starting credits are not rules: they are the stores
at tick 0, state in section `H`. The AI profile digests are
checked by each AI part on its own (WP13.1d, "The AI" below). The weapon table enters through `WeaponTable::rules_digest`, which destructures the
table without `..` and returns its stored digest (nothing is recomputed on save or restore); that
digest is made by `digest_of` when the table is built, which destructures every weapon and loadout
and hashes the armor table's stored digest (the bytes are the ones the checksum always hashed, so no
pin moves). The armor table's `rules_digest` destructures its fields and works the digest out again,
but only a `debug_assert_eq!` against the stored digest uses it. The test
`every_weapon_loadout_and_armor_field_is_in_the_rules_digest` changes each weapon, loadout and armor
field on its own and asserts the digest changes, and asserts the armor work-out equals the stored
digest (so dropping a field fails it in a release build too). A different digest on restore is `SaveError::Rules`
(`other_assets_or_settings_are_refused`: other hit points in the unit table, another collision
setting, another seed; `other_ore_money_or_repair_numbers_are_other_rules`: another ore start
amount, another `credits_per_ore`, another sale time; `other_combat_rules_are_refused`: another
weapon damage or fire arc, another scan cooldown or pursuit reset, another wreck time or wreck
size, a world without targeting or without destruction).
The per-tick checksum leaves the collision bodies out: its unit section `U` hashes the table's `digest()`
(stats and size), not `body_digest()` (`crates/sf_sim/src/checksum.rs`, module doc). Two peers with other bodies
are told apart by the save's rules digest above and, in a running match, by the checksum as soon as the bodies
move a unit differently (not before). Adding them to `U` would move every checksum pin of a world with bodies;
that is left as it is (an open item of the WP11.12p sweeps, written here instead).

## Errors

`SaveError`: `Truncated` (the bytes end early), `BadMagic`, `Version(found)`, `Rules`,
`Corrupt(what)`, `Unsupported(section)` (WP10.2a to WP10.2b refused a world with trigger rules with
`Unsupported("triggers")`; WP10.2c saves them in section `T` and the gate is gone), `NotFresh` (the world given to `restore` has run a tick, or
has entities or commands). The reader (`sf_math::bytes::ByteReader`) returns an error on every short
or bad input and never panics; a count is checked against the bytes that are left before anything
is reserved, so a forged length cannot make it allocate more than the file holds. `restore` also
refuses, as `Corrupt`:

* a tick of `u64::MAX` (the counter could not advance);
* an entity outside the map (`0 <= x <= width`, `0 <= y <= height`), a walk target, a wander-area
  corner or an order point (the current order and every queued one) outside it, an anchor cell
  outside it, a `def` that is not `NO_DEF` and not a table entry of the entity's kind, more hit
  points than the kind has (zero for an entity without a table entry), a table structure without an
  anchor cell or a table entry that is not a structure with one, an entity that cannot move (a
  structure, an object) with a behaviour other than idle or an order, an unknown behaviour, order or
  command tag, a current order `Scatter` (`begin` turns it into a move), a `Pursue` without an
  engagement (see *Restore checks of WP13.1c-1*), a queue longer than its ring, a random stream with
  an even increment;
* a free list with a slot that is live, out of range or listed twice, and a free slot that is not
  on the list without being retired (generation `u32::MAX`);
* a command queue out of key order (or with a key twice), sequence counters out of player order, a
  command for a past tick, with the reserved number `u64::MAX`, or numbered
  at or past its player's counter;
* two structures on one cell, a footprint off the map, and an occupied-cell count that is not the
  one the file gives;
* a wrong section count, a section with another tag, a section with bytes left over, and bytes after
  the last section.

## Derived, rebuilt on restore

* `live` (the number of live slots): counted from the live flags.
* `prev_facing`, `prev_turret`: set equal to the current values. They exist for render
  interpolation; the movement stage and the turret pass set them before anything reads them.
  `prev_pos` was derived the same way in WP13.1a, which was wrong once formations save: the
  formation pass runs **before** the movement stage and reads how far the leader moved
  (`pos - prev_pos`, `formation.rs`). Restoring it as `pos` moved the checksum of `formation_move`
  and `crowd_jam` after the first save (measured: final `0x3b18e217c26aaaa4` and
  `0xd3e4fac5d4184e80` instead of the pins); saving it gives the pins back. It is not hashed, so
  this is state the checksum does not see.
* The path graphs (WP13.1b): every cell of every class graph is read again from the terrain and the
  structures and every sector rebuilt (`Pathing::rebuild_graphs`), as a placement rebuilds the
  sectors it touches; the heuristic floor stays the one the fresh world built at the start, as in
  the saved world. **Proof** (risk 1 of the design memo, portal numbering after incremental
  rebuilds): the restored graphs equal the original ones by `PartialEq` after each of three
  placements made one at a time and after one structure was taken away again, and the fresh
  world's graphs do not (`rebuilt_graphs_equal_the_ones_placements_made`); also at every save tick
  of `a_moving_world_round_trips_at_every_save_tick`, and implicitly in the CI scenarios below
  (a wrong graph diverges the checksum). So the graphs are rebuilt, not saved. The rebuild uses a
  scratch local search, not the saved planner memory, which it would otherwise overwrite.
* `Field::sector_slot`: the places of the field's region sectors, rebuilt from `sectors`.
* The heap places (`IndexedHeap::pos`): rebuilt from the heap order.
* The flowfield spiral (a constant table) and the held-slot grid of a claim (scratch of one call;
  any two compare equal).
* The occupancy grid: every live structure claims its footprint again, in slot order (the anchor
  is the `cell` column, the footprint the table entry's or one cell for a legacy `Place`). The count
  in section `W` is compared afterwards.
* The checksum history is not saved. A restored world starts a new history at its tick:
  `World::checksum_history_start()` says which (zero for a world that ran from the start), and
  `checksum_after(tick)` counts from it. The history was never hashed, so this changes no checksum
  (`tests/golden.rs` and every `assets/scenarios/*.expected` are unchanged).
* The reports of the last tick (shots, impacts, attacks, deaths, completions, stalled builds,
  placement and repair refusals) and the stats of the path, crowd and formation passes start empty;
  they are replaced by the next step and are not hashed. For the four of the weapon stage
  (WP13.1c-1): `weapons::update_all` clears `shots`, `impacts`, `attacks` and `hurt` before it does
  anything else, and nothing in a step reads them before that call (the targeting stage before the
  weapons reads the entities; the return fire after it reads the `attacks` the same call filled;
  `reap` reads the `hurt` of the same call and empties it, so `hurt` is empty between ticks
  anyway). `reap` clears `deaths` first. Only the host reads them between ticks (the presentation,
  `sf_game/src/fx_events.rs`). Shown: `the_battle_restores_after_every_tick` and the CI scenarios
  of `save_combat.rs` restore with the reports empty and go on with the same checksums, with saves
  at ticks where the reports are not empty (claim "reports of the weapon stage").

`def` is saved although it looks derived: a legacy `Spawn` or `Place` entity has `NO_DEF` whatever
its kind, so the kind alone does not say which.

## Not saved yet: the gates

**None.** Every world saves, vision included (WP13.1c-3b). The gate `teams` of WP12.8-2 (a world whose trigger rules have
teams refused with `Unsupported("teams")`) is gone since WP12.8-4 (section `T`), the gate `triggers` of WP10.2a (a
world with trigger rules) is gone too (WP10.2c, section `T`), and so is the gate `props` of WP11.14b (a world with props refused
with `Unsupported("props")`; WP11.14d, section `p`).

The gate `vision` (a world with vision rules at all) is gone (WP13.1c-3b, section `V`).
The gates `repair` (a structure repairing or being sold) and `outcome` (a world with match rules)
are gone (WP13.1c-3a), and with them the last column gate (`check_unsaved_columns` is removed). The
gates `economy`, `production`, `power` and `buildings` are gone (WP13.1c-2). The `targeting` and
`crowd` tests in `check_unsaved_sections` stay as guards; they never refuse (their state is the
entity columns, `Targeting::has_state` and `Crowd::has_state` say so).

The pathing, flowfield, formation and turning gates of WP13.1a are gone (WP13.1b saves those sections),
and so are the projectile, weapon, destruction and targeting gates (WP13.1c-1 saves them; a world
with a weapon table, targeting and destruction saves, `save_combat.rs`).

| Part | WP13.1c-1 |
|---|---|
| weapon slots (`wait`, `burst_left`) | saved, `E` |
| shots, impacts, attacks, `hurt` of the last tick | derived (reports, see above) |
| turret facing and turret target | saved, `E` (since WP13.1a); `prev_turret` derived |
| weapon table, `by_def`, `armor_of_def`, `widest` | rules (digest) and derived from them |
| splash index, targeting scratch | scratch (compare equal whatever they hold) |
| projectiles (generations, rows, free list) | saved, `X`; `live` counted |
| engagement memory (`Engage`) | saved, `E` |
| wrecks, tally | saved, `D` |
| deaths of the last tick | derived (report) |
| kills | saved, `E` |
| targeting and destruction settings | rules (digest) |

Not checked on restore, on purpose: an owner against a player count (a world without match or
placement rules has no player count; nothing outside the gated sections indexes by owner), and a
live slot whose generation is `u32::MAX` (legal: its death retires the slot through `checked_add`
instead of putting it on the free list, so nothing overflows). The bit-flip test restores every
single-bit change of a save and steps each world that restores four ticks; none panics
(`every_truncation_is_an_error_and_no_flip_panics`). Every `Corrupt` check above has a case in
`every_impossible_world_is_corrupt`; `no_section_is_gated_any_more` saves and restores a world with
vision rules at tick 0 and after a step (the gate test of the earlier phases, now without gates).

**Crowd is saved in this WP**, not in 13.1b as the split planned: its whole state is the per-entity
`CrowdState` (the `Crowd` struct holds settings, shapes derived from the tables, scratch and stats),
and even a world with the crowd pass switched off changes it in the first tick of a unit, so without
it no world with a unit would save at all. `the_crowd_memory_round_trips_with_the_crowd_pass_on`
pins it, and `a_restored_jam_continues_like_the_original` saves in the middle of a jam (three units
ordered one by one into a block of idle units; `crowd::any_state` holds at every save tick) and
compares the checksums of the rest of the run.

`restore` refuses as `Corrupt` crowd memory the simulation cannot reach, because the next step could
overflow it: `quiet < stuck_ticks`, `attempts <= stuck_attempts`, `calm < SHOVE_CALM`, `replans <=
ReplanConfig::max`, `cool <= ReplanConfig::cooldown`, `retarget <= ReplanConfig::retarget_cooldown`,
`home_wait <= HOME_WAIT`, sidestep ticks in `1..=SIDESTEP_TICKS`, `0 <= shoved <= SHOVE_LIMIT +
Fx::EPSILON` (a push is clamped to the room left, and the clamp rounds per component, so the sum can
end one raw unit over), `best >= 0`, `disc >= 0`, `gave_up_at` not after the tick, and `mark`,
`home` and the sidestep spot on the map. The flags, `pressed` (saturating) and the claim (looked up,
never indexed) take any value. `crowd_counters_at_their_maximum_restore_and_step` saves every
counter at its maximum, restores and steps 80 ticks with the crowd pass on, and refuses each one set
one past it.

## Restore checks of WP13.1b

Refused as `Corrupt` (each with a case in `every_impossible_path_or_formation_state_is_corrupt`):

* **Path service**: sector epochs of another count; `next_slot` neither 0 nor below
  `min(route length, slots)` (the service sets it to the slot after one it looked at, modulo that
  count, which only grows); more routes than slots; a route cell (`want`, `goal`, `frontier`, ring,
  overlay) off the map, a portal node out of range, rings or overlays longer than they hold, overlay
  cells not strictly ascending, an unknown route state.
* **Job**: a slot or graph that does not exist, a banned sector out of range or more than `BAN_CAP`,
  a point or cell off the map, `legs > REFINE_LEGS`, `near_stage > 1`, in the smoothing stage a raw
  route that is empty or cursors past it, an unknown mode or stage, and a state the planner never
  saves (below, *Job state*). A job of another epoch than the service's: "a job of another epoch
  than the path service".
* **Job state** (`Job::restore`; cases in `every_impossible_job_state_is_corrupt`, each from a real
  world in the stage it needs). `Pathing::serve` keeps a job only after it yielded, so a saved job
  is one the planner stopped in. Refused: the stage Begin or Finish, or a leg ready (it is used in
  the call that made it): "a job stopped where the planner never yields"; `searching` other than
  exactly in ConnectStart, ConnectGoal, Nearest and Refine (the stages that yield inside a search):
  "a job's search flag does not match its stage"; Abstract or Nearest without the abstract search
  begun, Refine without it unless the job is a Refill, an overlay on a job that is not Fresh,
  `strict` without an overlay: "a job's abstract search was never begun".
  A job with ticket 0: "a job ticket at zero". The ticket counter skips 0 when it wraps
  (`next_ticket_after`), and every route a command writes (`Route::IDLE`, a flowfield member in
  `Pathing::group_order`) has ticket 0. So a route that is not owned by the saved job cannot become
  owned before the next `serve` (commands run first), and skipping the checks of such a job is
  safe. No job is made from a ticket-0 route: `next_job` takes `Wanted` routes (always given a
  ticket) and `Active` routes that are not complete (made by a job, with its ticket); flowfield
  routes are complete. A saved `next_ticket` of 0 stays valid: it is the state before the first
  request.
* **Epoch** (rewritten in WP13.1c-1): only `refresh_sectors` moves the service's epoch, by one per
  call. It is called from the command loop (before the service, which then replans a job of the old
  epoch at once: the budget is at least 512 and the fields take at most half, so the job always
  runs, and `Job::run` answers `Replan` to another epoch before it reads anything) or, after the
  service, from the death stage: `World::reap` despawns every structure the weapons took to zero,
  and `World::despawn` refreshes the cells of each one once (`refresh_cells`). Nothing else after
  the service changes the map. So a job saved after tick T is behind the service by exactly the
  number of structures destroyed in T, and each of them left rubble born on T (a structure always
  leaves rubble, `reap`; only a placement in the commands of a later tick clears rubble). The
  restore counts that rubble (`Destruction::rubble_born(tick - 1)`, which is why section `D` comes
  before `P`) and refuses a job whose distance to the service's epoch (`epoch - job epoch`,
  wrapping) is anything else: "a job of another epoch than the path service". The bound K is the
  rubble count; the reachable distance is exactly K, not a range. A job behind the service is
  replanned by the next service without reading its memory, and its memory was made on a graph the
  restore does not rebuild (the map before the destruction), so **the memory checks below
  (`Job::search_fits`, `Job::memory_fits`) are skipped for it** (`Pathing::check_in_flight`); the
  checks of `Job::restore` (sizes, stages, ticket) still apply. A command before the next service
  can only move the epoch further on, never back to the job's, so such a job never reads its memory.
  Shown by `a_job_behind_the_service_restores_and_replans` (the battle of `combat_tests.rs` saved on
  a tick a structure fell while a route was planned; restored, it runs 120 ticks with the same
  checksums as the original; the service's epoch one more, or the rubble of that tick taken away,
  is refused), by `a_job_two_epochs_behind_restores_and_runs_on` (two structures and more fall on
  that tick, so the job is K >= 2 epochs behind; it restores with K and runs on equal, and one
  rubble of the tick forgotten is refused) and by `the_battle_restores_after_every_tick`, which
  saves after every tick and holds a job behind the service at two save ticks.
  **Why the skip stays without a test that needs it** (fix round 0 of WP13.1c-1): no case was found
  in which a lagging job's memory fails the rebuilt graph (with the skip removed every test still
  passes, also with every structure of the battle falling on that tick). It is kept because nothing
  ties the old memory to the new graph: a structure that falls opens cells, and the portals of the
  sectors it stood in are made again, so a portal the memory names may not exist on the rebuilt
  graph; judging that memory could refuse a save the game wrote, and the job never reads it.
* **Search memory** (the local, abstract and corridor searches, the field builder): arrays of
  another size than the map gives, a heap element out of range, in twice or out of heap order, a
  local parent outside the window or a parent chain that goes round, a local heap element never
  reached, fewer wanted cells left than are marked (the counter is decremented per mark), a node of
  the search going on (`seen == generation`) whose parent is not of it or whose chain goes round, a
  mark from a later search than the current one, a cost above `(nodes + 2) × u32::MAX` (one edge per
  node at most; the sums stay below `u64::MAX`), a corridor sector reached from a node of another
  sector, a walk mark from a later walk, a sector mark other than 0..=3, a wanted cell outside the
  window or more than `SLOTS`.
* **Flowfields**: more entries than `FIELD_POOL`, a graph or cell out of range, region sectors not
  strictly ascending or more than `FIELD_SECTORS`, `cost`/`dir` not the size of the region (or not
  empty without one), a direction other than 0..=8 and `UNSET`, more slots or holders than
  `MAX_SLOTS`, more cells integrated than the region has, a build of an entry that does not exist,
  a build cursor past what its stage walks (slots, sectors, the spiral), a chain node out of range,
  an integration heap element outside the region of the field being built, a serial, born or order
  counter at 0 (they skip it), more claims or looks left than a tick gives, more units found than
  the build looked at (at most the cursor while gathering, the slots after).
* **A search in flight** (checked after the graphs are rebuilt, `Pathing::check_in_flight`): a job
  whose local search is begun and not over (`searching`) goes on with the rectangle its stage
  computes (the start sector, the goal sector, the sector of the nearest portal, or the leg of
  `next_leg`), without beginning it again; a field build searching from its goal goes on in the
  goal's sector. The cells in the local heap and the parent of every cell of that rectangle must lie
  in it. Otherwise a cell number past the rectangle gives a row below it, and on a rectangle at the
  bottom edge of the map the step costs are read past the grid (a panic); refused as "a job's search
  does not fit its stage" / "a field build's search does not fit its stage". `searching` must
  belong to a stage that goes on with a search: a job searching in a stage that runs none (Begin,
  Direct, Abstract, Smooth, Finish, or a Refine leg that pops, steps, arrives or has used up its
  plan) or in a Refine leg whose cells are ready (which skips the search) is refused the same way;
  the planner clears `searching` whenever a search ends, so no valid save has it (the stage rule is
  now in *Job state*; the rectangle rule keeps the Refine legs that need no search). Then the
  memory the job will read (`Job::memory_fits`): once the abstract search is begun, every node of
  the start and goal links and every node the search reached (its heap, parents and nearest node;
  not the goal node) must be a portal of the job's graph, and in ConnectGoal the start links must:
  "the planner's memory names a portal that does not exist" (otherwise `NO_PORTAL` is taken as a
  cell: an index past the grid). The abstract search's nearest node must be one the search going on
  reached (`AbstractSearch::restore`, "an abstract search node or sector"; otherwise `path_to`
  walks parents never checked). Without the abstract search begun a job may carry an earlier job's
  links and reads none of them: those are not judged (a Refill job; `a_refill_job_carries_links_it_never_reads`).
  The job that reached its goal in its own sector (Smooth, not a Refill, no abstract search) must
  smooth a leg that ends its route: no abstract path, not cut short, the raw route ending on the
  route's goal: "a job's leg does not end its route".
  The two checks that read the unit's route (the rectangle of a Refine leg and this one) apply
  only to a job its route still belongs to (`Job::owns`: the route has the job's ticket and is
  Wanted or Active). After the service an arrival (`orders`), a formation (`forget_way`) or a
  stuck replan may reset or re-ticket the route while the job stays; the next service drops that
  job unread (`Job::run`), so its save is valid (`a_job_whose_route_was_reset_restores`). The
  stage rules and the epoch rule apply to every job, the portal checks to every job of the
  service's epoch; they rest on the epoch rule (see *Epoch* above: a job behind the service skips
  them).
* **Formations**: the serial counter at 0, a formation numbered 0 or twice, `turn_wait` at or above
  the longest turn period (40), `patience` above the setting, `loose` above 20 (`LOOSE_TICKS`),
  members not strictly ascending or not slots, a leader that is not a member, a slot whose `form`
  names no formation that lists it, an unknown state or member mode. A listed member whose own `form`
  names no formation (or another) is **not** refused: the formation pass prunes its list before the
  movement stage, and an order that ends afterwards (arrival, give-up) clears the unit's `form`, so
  for one tick the list still names it (found with a save after every tick of `crowd_jam`, tick 219;
  `formation_scenarios_restore_after_every_tick`).
* **Turning**: a turn carry of 1000 or more (`turn_carrying` keeps the rest of a division by 1000).
* `prev_pos` outside the map.

`path_and_formation_counters_at_their_maximum_restore_and_step` restores a world with the turn carry
at 999, every formation counter at its most, a listed member that left, the field builds counted at
`u64::MAX` and a local search's expansions at `u32::MAX`, and steps it 60 ticks. Those two counters
only count up and are now saturating (`built`, `Run::expanded`; the same values below their maximum,
so no checksum moves); before, a restored maximum overflowed on the next increment.

Not checked, on purpose: the wrapping counters (`epoch`, sector epochs, tickets, field clock,
`version`, `born`, the generations), which reach every value; the costs in the search arrays (added
with saturation); flags. **A known gap**: beyond the rectangle above, the memory of a search in
flight is checked for structure, not for being the search its job describes (for example that its
costs are the costs of that search). A hand-made save can therefore make a job plan a strange route (kept in WP13.1h, row 11 of "WP13.1h:
hand-made files").
Single-bit flips of real saves are tried in `no_flip_in_the_path_sections_panics` (every bit
of the first 48 bytes of `P`, `F`, `M`, then one bit in every 509th byte; each restored world steps
four ticks) and none panics; that is a sample, not a proof for every byte string.

## Restore checks of WP13.1c-1

Refused as `Corrupt`; each bound is what the stage that writes the value leaves at the end of a
tick (the writers are named), and each check has a case in `every_impossible_combat_state_is_corrupt`.

* **Weapon slots** ("a weapon slot the weapon stage never leaves"; `weapons::update_all` is the
  only writer besides `Entities::fill`/`clear`, which write rest). A slot the entity's table entry
  has no weapon for (no table entry, an unarmed kind, a slot past the loadout) is at rest. A slot
  with weapon `w`: `burst_left < w.burst` (a shot takes one off at once: `remaining = left - 1`);
  inside a burst (`burst_left > 0`) `wait <= w.burst_delay_ticks`, else `wait <= w.tail_ticks()`
  (the last value set, counted down from the next tick on; a dropped burst sets the tail).
* **Engagement memory** ("an engagement the targeting stage never leaves"; writers: `targeting.rs`
  `engage`, `end_engagement`, `update`, `scan`, `return_fire`, `check`, `fall`, and `Engage::forget`
  from `orders::begin`/`clear`). Without the targeting stage for the entity (no targeting settings,
  no weapon table, an unarmed kind, no table entry, an object) the memory is at rest and the order is
  no `Pursue`. Otherwise `cool <= scan_cooldown` (set to it, counted down), `anchor` and `aim` on the
  map. A mobile unit: its order is a `Pursue` exactly when it has an order to resume (`engage` sets
  both, every other order change `forget`s); the order to resume is one a unit scans from (idle,
  hold, guard, attack-move) with its point on the map; when engaged `reach` is the range of one of
  its weapons (`best_against` gives `w.range`), `held` is set and `rest` is 0 (only a unit that is
  not pursuing counts rest; `engage` and `return_fire` set it to 0); when not engaged `chase` is off
  and `aim` and `reach` are zero (`forget`). `rest < pursuit_reset` (at the setting it starts again
  from 0 and drops `held`), and without `held` `rest` is 0 and the anchor zero. A structure (a
  defence): no order to resume, no chase, not held, `rest` 0, anchor zero, `reach` zero or the range
  of one of its weapons.
* **Kills** ("kills without a weapon or destruction"; "more kills than the tally"). Kills only on an
  armed entity of a world with destruction; per player the kills of the live entities add up to at
  most the player's tally of kills (each kill counts in both, `reap`; a death or a new entity in the
  slot clears the entity's count). A tally at `u32::MAX` is not compared (it saturates). The check
  assumes **an entity never changes owner**: its kills are summed under its owner now, which is the
  player whose tally counted them. Nothing in the simulation changes an owner today; a rule that
  does (capture) must move or clear the kills with it, or this check refuses a real save.
* **Projectiles** ("a projectile the weapon stage never leaves in flight", `projectiles::reachable`;
  writers `launch`, `fly` and the `fly_*` functions, `Projectiles::insert`/`remove`). The weapon is
  in the table and launches one (not instant); a point target only for a guided one (it gives its
  entity up), and since WP11.14k for every kind (a force-fire shot is aimed at a point); the aim on the map (where a target stood); `1 <= fuse <=` the fuse it was launched with
  (`fuse_for(w, span)`; at zero it goes off); the span of a falling shell zero, of the others at most
  width + height; the height (and the height of the tick before) zero for a straight or guided one,
  between zero and the flight height for an arc, above zero and at most the flight height for a
  falling one; a falling shell (and its place of the tick before) on its aim point; a straight or
  arcing one within the map grown by `STEP_SLACK` (a 256th of a cell: `with_length` rounds each
  component of a step, so a shell can stand a few raw units past the edge; not measured, the error
  does not add up as each step starts from where the last ended); a guided one within the map grown
  by `speed × (launched fuse - fuse)`, the most it can have flown. The store: generations and rows of
  one length ("projectile slots of two lengths"), the free list with no live slot, no slot out of
  range or twice ("the projectile free list"), every free slot on it unless retired at `u32::MAX`
  ("a free projectile slot is missing from the free list"), an unknown target tag.
* **Wrecks** ("a wreck the death stage never leaves", `destruction::wreck_reachable`; writers
  `reap`, `clear_under`). Only in a world with destruction; born before the saved tick, `expires`
  not before it (`reap` drops it on its `expires` tick), `expires = born + wreck_ticks` (vehicle) or
  `+ rubble_ticks` (rubble); a kind of the unit table: a vehicle wreck of a mobile kind at least
  `wreck_min_size` across, of that kind's size, without footprint and anchor; rubble of a structure
  kind, size zero, facing zero, its footprint the kind's, an anchor with the footprint on the map;
  the position on the map. In key order, equal keys allowed ("the wrecks are out of order");
  an unknown kind tag.
* **Tally** ("a tally out of order, all zero or without destruction"): only with destruction,
  players strictly ascending, no tally of all zero (`tally_of` adds one only to count something).
* **Epoch**: see *Epoch* above.

Saturating now (WP13.1c-1, a behaviour change in sf_sim, R7): the tally counters (`kills`,
`assists`, `losses`, were `+= 1`). Reason: with `+= 1` a restored tally at `u32::MAX` panics in a
debug build and wraps to 0 in a release build, so the two builds would differ; a saturated counter
is the same in both. A real game never gets there (four billion deaths). Below
their maximum the numbers are the same, so no checksum moves (`a_tally_at_its_most_saturates_on_one_more_death`
pins it, in a release build too); a restored tally at `u32::MAX`
steps on (`combat_state_at_its_bounds_restores_and_steps`, which also restores every new bound at
its value: a burst at its delay, a reload at its tail, a cooldown at the setting, `rest` one below
`pursuit_reset`, kills at `u16::MAX`, an arc at its peak with its launch fuse, a guided missile as
far off the map as it could fly, and steps 80 ticks). Not checked, on purpose: the projectile and
engagement ids (looked up, a stale one finds nothing), a projectile's owner, player and heading, a
wreck's owner, a turret target (since WP13.1a; kept in WP13.1h, row 8 of "WP13.1h: hand-made files"). Single-bit flips of a real save:
`no_flip_in_the_combat_sections_panics` (every bit of the first 64 bytes of `X` and `D`, one bit in
every 97th byte of `E`; each restored world steps four ticks). A sample, not a proof.

## WP13.1c-2: economy, buildings, production, power

| Part | WP13.1c-2 |
|---|---|
| ore amounts, `version` | saved, `O`; the running sum derived |
| harvester records (`units`), docks, delivered, stores, capacity | saved, `H` |
| claims on ore cells | derived: rebuilt as the inverse of the bound harvesters' cells (`apply` and `sync` keep them so) |
| `live` (harvester slots of the tick) | derived: the bound slots ascending (only `sync` binds and unbinds, and it lists exactly the slots it binds) |
| harvester mail | saved as a count, always 0 between ticks: `apply` clears the mail of every bound harvester, and `run_dock` only answers bound ones |
| harvest rules, kinds, `harvester_def`, `dock_def`, storage table, `per_def`, price | rules (digest) and derived from them |
| money spent | saved, `C` |
| `build_left` | saved, `E` |
| completions, stalled builds | derived (reports): `advance_construction` clears both first; nothing before it in a step reads them (`refresh_power` reads entities only) |
| placement rejections, production rejections | derived (reports): `World::step` clears them before the commands |
| units put out (`produced`) | derived (report): `advance_production` clears it first; nothing earlier in the step reads it |
| factory records (id, rally, repeat, items, done, status) | saved, `U`; `status` is not hashed and no step reads it before writing it, but it is the readout between ticks, so it is saved |
| power totals | saved, `I`: recounted at the start of every step before anything reads them, but the readout between ticks (`power_of`) and `PartialEq` see the last count, and a plant that fell after it is no longer in a recount |
| unpowered defences | derived inside the step from the totals |
| occupancy | derived: rebuilt from the structures as since WP13.1a (a structure under construction occupies its cells, so the same rebuild covers it) |

**Host side, lost for one tick after a load:** the reports above start empty in a
restored world. A host that shows "structure completed", "unit ready", "build stalled: no money" or a
refusal of the last tick before the load does not show it again after the load. Nothing in the
simulation reads them across a tick.

**Host side, the ore caches:** the ore `version` says "equal versions mean equal
amounts" only within one run. After a load in a running host the restored version can equal the one
the host cached (`SimSnapshot.ore_version` in `crates/sf_game/src/sim_snapshot.rs`, `OreView.version`
in `ore_view.rs`) while the amounts differ. Both start blank on a load: the snapshot's on the new sim thread
(WP13.1e-2), the runner's `OreView` with the new scene (WP13.1e-3, "Saving and loading in the game").

**Restore checks** (each the value the writer can leave, with the writer; each with a case in
`every_economy_bound_restores_and_one_past_it_is_refused`, the value at the bound restoring and
stepping 30 ticks, one past refused with the message):

* Ore: another number of field cells ("another number of ore cells", a byte edit in
  `another_number_of_ore_cells_is_refused`); an amount above `max` ("more ore in a cell than the
  rules allow": `start <= max`, `regrow` stops at `max`, `take` only lowers). The `version` takes any
  value: it now wraps (`Ore::set`, was `+= 1`; a behaviour change in sf_sim with the reason that a
  restored `u64::MAX` overflowed on the next change, panicking in a debug build; below the maximum the
  numbers are the same and the version is not hashed, so no pin moves;
  `an_ore_version_at_its_maximum_restores_and_wraps`).
* Harvesters: more records than entity slots (`sync` grows them to the slot count, which never
  shrinks; a record past it would not be unbound by `sync` and `run_dock` would index the entities
  past their end); `load > capacity` (`decide` takes at most the room left); `wait` above
  `max(retry_period, recheck_period, call_timeout, mine_period - 1)` (every value `decide`,
  `search`, `park`, `go_return`, `dock_walk_failed` and `apply` set; otherwise it counts down);
  `cell`, `focus` or `bad` neither `NO_CELL` nor a field cell (chosen from cells with ore, a
  player's order onto a cell with ore, a claimed cell); `own` with a point off the map (cell centres,
  dock, queue and park points on the map, or the unit's own order, checked in `E`); `tries >
  max_tries` (at `max_tries` the walk is given up or the counter reset; it can stay at `max_tries`
  after a search that parks); `spot > 2 * queue_rows` (`queue_walk`: `1 + 2 * row + side`); a
  non-empty mail; two bound harvesters on one cell ("two harvesters claim one ore cell"); an
  unknown phase.
* Docks: ids not ascending by slot (`sync` builds the list in slot order; `dock_index` searches
  it); an exit cell off the map or a point that is not its centre (`new_dock` clamps the exit onto
  the map); a dock whose refinery still lives in its slot with another owner, point, exit or side
  than `new_dock` gives it (owner and anchor never change; a dock whose refinery died after the
  harvest stage is not compared and is dropped by the next `sync`); `left > grant_timeout` (set to
  it, counted down from the next tick); unloading `wait >= unload_period` (set to `unload_period`
  on arrival and counted down once in the same `run_dock`, or set to `unload_period - 1`); a queue
  with a harvester twice or with the holder (`run_dock` queues only one that is neither); an inbox
  not strictly ascending by sender slot (`apply` sends at most one message per harvester, in slot
  order, and `run_dock` empties it every tick); an unknown side, bay or message.
* Per-player lists (delivered, stores, capacity, spent): players not strictly ascending ("player
  totals out of order"; `add_to`, `pay` insert sorted); power totals the same ("power totals out of
  order", `refresh_power`).
* Construction: `build_left` above the build ticks of the kind's building entry, or non-zero on an
  entity without a table entry or a cell ("a construction the construction stage never leaves";
  `apply_from` sets the scaled `build_ticks` right after `place_structure`, `advance_construction`
  counts down).
* Production: factories not ascending by slot (`get_or_insert`); a rally cell off the map
  (`set_rally`); more items than `queue_limit`, plus one if one of them is free (`queue_unit` and the
  repeat refuse a full queue; the free unit of a finished structure is pushed without that check,
  behind whatever a `QueueUnit` of the same tick put in, since a `comes_with` structure that is a
  factory takes orders from the tick it finishes; so it can stand one over the limit and at any
  place in the queue); two free items in one queue ("two free units in one queue": a structure
  finishes once); a paid item whose kind is not in the table, a free item that is not the unit of a
  `comes_with` pair ("a queue item the production stage never holds"); `done` above `build_ticks * 1000` of a paid front item, or non-zero
  on an empty queue or a free front item ("progress the production stage never leaves":
  `advance_production` clamps at the total, and every change of the front item resets it); an
  unknown status.

Not checked, on purpose (looser than reachable, not needed for safety; decided in WP13.1h, rows 12 and 13 of
"WP13.1h: hand-made files"): that a harvester
in ToOre or Mine has a cell and one in ToDock a dock; a harvester's `generation` against its slot;
that a harvester waits in at most one dock queue; the bay holder and queue entries being harvesters;
`MissingPrerequisite(kind)` naming a building; the free item's kind against the factory's own
`comes_with`; the power totals against the standing structures (they are the count of the start of
the last step, which the restore cannot redo); the stores and capacities against the structures.
None of them is reached by a save the game writes; each only by a hand-made file.

**Coverage record** (lesson 3; `the_coverage_record_is_pinned` in `save_economy.rs`): over the saves
every 97 ticks of the eleven scenarios below, these saved values are non-default at some save tick:
the ore amounts and version; bound and unbound harvester records, load, phases to ore, mine, no
dock, driving, queued, granted and unload, wait, cell, dock, own, spot; docks, their free, reserved
and unloading bays, queues and an `arrived` message in an inbox; delivered, stores, capacity, money
spent; `build_left`; factory records with rally, repeat, items, progress and the statuses idle,
building, waiting for money, waiting for exit; power made and used. Never non-default there: a
harvester's `generation` (every scenario spawns harvesters into fresh slots), `focus`, `bad`,
`tries`, the phases search, park, called and manual at a save tick, the mail (empty by the rule
above), a dock's owner other than 0 and side other than +x (in the eleven scenarios), request and
cancel messages, a free queue item, the statuses missing prerequisite, stopped and not standing.
`fields_no_scenario_reaches_round_trip` (sf_sim) sets every one of them (the mail excepted) and
round-trips the world by `PartialEq` with a byte-equal resave.

**Mutations** (each made in a scratch edit, the named test failing, then undone): listed in the PR
of WP13.1c-2.

## WP13.1c-3a: repair, sale and the match outcome

| Part | WP13.1c-3a |
|---|---|
| `repairing`, `sell_left` (entity columns) | saved, `E` |
| repair rules | rules (digest, all four numbers) |
| repair refusals (`rejections`) | derived (report): `World::step` clears them before the commands |
| repairs waiting for money (`waiting`), sales finished (`sold`) | derived (reports): `advance_repair_sell` clears both first; nothing in the simulation reads them (only `repair_status` and `sales()`, host side) |
| match players | rules (digest, the number and each player) |
| `begun`, defeats, result | saved, `G` |
| `dirty` | derived: false between steps (`evaluate_match_rules` clears it at the end of every step; only `despawn` and `sell_command` set it, both inside a step and before that call) |

The repair and sale columns are read in `E`, before every later section and before the occupancy and
path-graph rebuild, so every check or rebuild that asks `is_standing` (which reads `build_left`,
`sell_left` and the hit points) sees the saved values.

**Restore checks, each with its writer.** Both processes start only through `repair_target`
(`repair.rs`): a live structure with a table entry (`def` not `NO_DEF`) and a cell, of the sender,
complete (`build_left == 0`), not being sold, standing; and only in a world with repair rules
(`apply_repair` returns false without them). Nothing makes a structure incomplete again, and nothing
moves its cell. Refused as `Corrupt`:

* `repairing` set on an entity that is not a table structure with a cell, in a world without repair
  rules, on one under construction, or at (or above) the kind's full hit points, or on a kind that
  cannot be damaged ("a repair the repair stage never leaves"). Writers: `repair_command` sets the
  flag only for `hp < max` with `max > 0`; `repair_step` clears it when the structure is full, no
  longer stands, or its `max` is 0; `sell_command` clears it; `Entities::clear` and the spawn write
  false. The only writer that raises hit points is `repair_step`, which clears the flag at full. The
  hit points may be 0: an order at tick `t` (accepted while the structure stands) and a shot in the
  weapon stage of the same tick that takes it to 0, in a world without destruction (with destruction
  `reap` removes it in the same tick). The next `repair_step` clears it.
* `sell_left` above `sell_ticks`, set on an entity that is not a table structure with a cell, in a
  world without repair rules, on one under construction, or together with `repairing` ("a sale the
  repair stage never leaves"). Writers: `sell_command` writes `sell_ticks` (so a sale ordered in the
  step before the save is at the full value) and clears `repairing`; `repair_command` refuses a
  structure being sold (`BeingSold`); `advance_repair_sell` counts down by one at the start of the next
  step and removes the structure at 0 (`finish_sale` through `despawn`), so a live slot never holds 0
  after a sale started. Any hit points (0 included, a world without destruction) are allowed.
* A defeat of a player not in the match, of a player twice, or at a tick not below the world's tick
  ("a defeat the match stage never records"). Writer: `decide` pushes a defeat only for a player of
  the rules that is not yet defeated, with the tick of the running step; the tick counter advances
  after `evaluate_match`.
* The defeats not in ascending `(tick, player)` ("the defeats are out of order"): `decide` runs once
  per step and walks the players ascending.
* A defeat or a result while `begun` is false ("a defeat before the match began"): `decide` returns
  before the defeats until the match begins; a result is only set after the match began (with the
  default goals a result needs a defeat; under goals a win can come without one).
* The result against the defeats ("a match result the match stage never leaves"), with `n` players:
  none with at most `n - 2` defeats (two or more players left); won by `p` with `n - 1` defeats, `p`
  a player of the match not defeated, the result tick the tick of the last defeat; a draw with `n`
  defeats, the result tick the last defeat's and the last two defeats in that tick (with only one
  falling, the one before would have won in an earlier step). Writer: the end of `decide`, in the step
  of the defeats that leave one or no player. These are the checks for **default goals** only. **Under
  goals** (WP10.1b, any player with goals that are not the default; the writer is `decide_goals`):
  none with fewer than `n` defeats (with nobody left `decide_goals` always draws); won by `p`, a player
  of the match not defeated; a win or a draw at a tick below the world's tick and not before the last
  defeat (a goal can decide in a later check than the last defeat, never in an earlier one). Cases in
  `the_outcome_bounds_under_goals_restore_and_one_past_them_is_refused`.
* An unknown result tag ("unknown match result").

Each check has a case at its bound and one past it in
`every_repair_and_outcome_bound_restores_and_one_past_it_is_refused` (`save/outcome_tests.rs`, on the
match world after tick 100: one defeat of three players, a barn in sale), plus
`repair_or_sale_without_repair_rules_is_refused`.

Not checked, on purpose (looser than reachable; decided in WP13.1h, row 14 of "WP13.1h: hand-made files"): that `begun` is false only while some
player lacks a standing construction centre, and that every player not defeated in an undecided
match owns one (both true at every save: `decide` runs at the end of the step and nothing after it
changes what stands; but they judge the outcome against the entities); the owner of a repaired or
sold structure against the match players; a defeat tick against the begin tick (not saved). None of
them is reached by a save the game writes.

**The 13.1c-2 checks with a structure in sale.** A structure being sold does not stand. Of the
WP13.1c-2 restore checks none reads `is_standing`, the store against the capacity or the power
totals against the structures: the dock check rebuilds a dock with `new_dock` from the live slot
(owner, anchor and side do not change in a sale); the production and power checks read only their
own records. So no check refuses a state a sale writes: the store above its capacity after a sold
refinery or silo paid its refund (`finish_sale` pays after the removal, "whatever its capacity"), a
factory record of a factory in sale, power totals that still count a plant whose sale started after
the recount. `structures_in_sale_restore_after_every_tick` (`save/economy_tests.rs`) sells player 0's
refinery, factory and silo at tick 300 and player 1's plant at 305 in the economy world with repair
rules and saves after every tick from 295 to 380, every checksum the uninterrupted run's. It asserts
each state at the save tick that holds it: at 299 the refinery has a harvester in its bay and two
queued (the next step sells it); at 300 the factory in sale with a non-empty queue; at 305 the plant
in sale while player 1's power totals, counted at the start of that step, still have it; four
structures in sale at once; and a store above its capacity because of a refund, told apart from the
capacity that went with the sale (the store is above the capacity from tick 300 on without any
refund): a refinery or silo of player 0 went in that step and the store rose above the capacity
(a delivery stops at the capacity, production only spends).

**Host side, lost for one tick after a load:** `repair_status` reads `waiting`, so a
structure that waited for money in the tick before the load shows `Repairing` instead of
`WaitingForMoney` until the next step; `sales()` is empty until the next step; the repair refusals
start empty.

**For 13.1h (from the review of #163; decided in WP13.1h, rows 16 and 18 of "WP13.1h: hand-made files"):** bit flips inside the sections `O`, `H`, `C`, `U` and `I` on a
world with economy rules (the flip test of WP13.1a runs on a world without them); a free queue item
over the limit is only reachable as the last item of the queue (`advance_production` pushes it
behind the paid ones), while the check allows it at any place.

**Coverage record** (WP13.1c-3a part of `the_coverage_record_is_pinned`): at the saves every 97 ticks
of the CI scenarios, `repairing`, `sell_left`, `outcome.begun`, `outcome.defeats` and
`outcome.result.won` are non-default at some save tick (in `repair_sell` and `silo`); never
`outcome.result.draw` (no CI scenario ends in a draw). In `save/outcome_tests.rs`,
`repair_sale_and_the_outcome_restore_after_every_tick` saves after every tick of a three-player match
world, once ending in a win and once in a draw, and asserts at save ticks a structure under repair, a
sale at `sell_ticks` and at 1, one defeat undecided, three players, the win and the draw;
`a_match_that_has_not_begun_round_trips` (begun false); `repair_and_sale_at_zero_hit_points_round_trip`
(a world without destruction, both built through `World::step`); `the_repair_and_outcome_coverage_names_are_reached`
(every coverage name of this part, the draw included);
`repair_and_sale_together_and_under_fire_restore_after_every_tick` (every build, every tick: a repair
and a sale of an own structure in one tick in both orders, a structure destroyed while being
repaired and one while being sold, the freed slots holding neither).

## WP13.1c-3b: vision

| Part of `Vision` | WP13.1c-3b |
|---|---|
| `width`, `height`, `rules` | rules (the map size and every `VisionRules` field in the digest) |
| `def_sight` | derived from the rules and the unit table (`with_vision`), both in the digest |
| `masks` (the discs) | derived: `Vision::new` makes the disc of every sight above 0 of the rules; the pass never makes another (`mask_index` is reached only through `apply_disc`, for a stamp with a disc, whose sight comes from `vision_source`: the legacy sight or a table sight) |
| `stamps` (per slot: owner, anchor, footprint, sight, `disc`) | saved, `V`, the column length too |
| per player: present or not, the length of the list | saved, `V` |
| per player: `explored`, `version` | saved, `V` |
| per player: `count`, `visible`, `discs`, `sum`, `visible_cells`, `visible_mix` | rebuilt from the stamps |
| per player: `explored_cells`, `explored_mix` | rebuilt from the explored words |
| per player: `dirty` | derived: false between steps (`finish_pass` clears it at the end of every pass; the trigger action `RevealZone` of WP10.3a, the one other writer through `reveal_cells`, is followed in the same stage by `finish_reveals`, which bumps and clears it) |

**The rebuild.** `Vision::restore` (`vision/save.rs`) puts the stamps back directly (not through
`sync`, which would compare with the entities) and, slot by slot, explores each stamp's footprint and
adds the disc of each stamp whose `disc` flag is set, with the same `apply_disc` the pass uses. A disc
is added by integer addition, which commutes, so the counts, the visible words and the sums do not
depend on the order the pass added in. The one thing that does depend on order is which stamps the
cap refused (past 65,535 discs of one player the later slots in a pass are refused, and a refused
stamp is retried each pass): that is the saved `disc` flag, so the rebuild never decides it again.
The explored words cannot be rebuilt (they hold the history of every cell ever seen) and the version
counts passes, so both are saved. The rebuilt vision equals the saved one by `PartialEq` (all of
`Vision` derives it, the discs included) in every test below, and a resave is the save byte for byte.

**Restore checks, each with its writer.** Refused as `Corrupt`:

* A stamp column of another length than the slot count ("the vision stamps are not one per slot").
  Writer: `update_vision` syncs every slot `0..len`, and `sync` grows the column to the slot it looks
  at. Every slot is made before the pass in the step (`spawn_with`, reached from `World::apply` for the
  commands and from `advance_production` for the factories, both before `update_vision`), and a slot is
  never taken away, so after a step the column has exactly one entry per slot (none at tick 0).
* An unknown stamp tag or player tag ("unknown vision stamp tag", "unknown vision player tag").
* A player list longer than 256 ("a vision player out of range"): it is indexed by `PlayerId.0`
  (`player_mut` grows it to the one it makes).
* A player list that ends without a picture ("the vision players end with a gap"): `player_mut`
  resizes the list to `k + 1` and makes player `k` at once. A gap below the last is legal (a player
  index nobody owns anything of).
* A version of 0 or above the tick ("a vision version the pass never reaches"). Writer:
  `finish_pass` bumps a player's version once per pass in which its sets changed, one pass runs per
  step, and the trigger stage bumps it at most once more per step (`finish_reveals` after all the
  `RevealZone`s of the stage, WP10.3a), so at most **twice the tick**; a player is made by `explore_footprint` in the pass of its first object,
  which explores at least one cell (a footprint is never empty: `UnitTable::new` refuses one, a unit is
  1 by 1), so its version is at least 1 after that pass.
* Explored words of another count than `ceil(width * height / 64)` ("explored words of the wrong
  length"), a bit set past the last cell ("an explored cell off the map"). Writer: `PlayerVision::new`
  makes the words, and `explore` and `add_row` set only bits of cells of the map.
* A stamp with an empty footprint or a footprint past the map edge ("a vision stamp off the map").
  Writer: `vision_source` takes a unit's cell from `cell_at` (on the map) and a structure's anchor and
  footprint from the occupancy (a structure is placed only where its footprint fits).
* A stamp whose sight is not 0, the legacy sight or a sight of the table ("a vision stamp with a sight
  the rules do not give"). Writer: `vision_source` gives exactly those (0 for a structure that does not
  stand). This also keeps the rebuild from making a disc `Vision::new` did not make.
* A stamp with a `disc` flag and a sight of 0 ("a vision disc without a sight"): `add_source` adds no
  disc for a sight of nothing.
* A stamp of a player that has no picture ("a vision stamp of a player without a picture"):
  `add_source` explores the footprint through `player_mut`, which makes the player.
* More than 65,535 stamps with a disc for one player ("more vision discs than a count can hold"):
  `add_source` refuses the disc at the cap. Exactly 65,535 restores.
* A cell that the rebuild explores but the saved words do not hold: a visible cell, or a cell of a
  stamp's footprint, not explored ("a cell in sight that was never explored"). Writers: `add_row`
  explores every cell it makes visible, `explore_footprint` every footprint cell, and nothing ever
  clears an explored bit.

These are 14 checks. Each has a case at its bound and one past it in
`every_vision_bound_restores_and_one_past_it_is_refused` (`vision/save_tests.rs`, on the vision world
after tick 35; the tag cases are made in the bytes, and their bound is the tag 1 the save has); the
disc cap has its case in `a_stamp_the_cap_refused_round_trips`, which also asserts that the refused
stamp is the last slot's. The footprint has cases of an empty width, an empty height and a 2 by 2
footprint at the right and the bottom edge (its far column or row on the last cell passes, one
further is refused), so that a check on the anchor alone fails them. The two cases of "a cell in
sight that was never explored" clear, at their bound, an explored cell that is out of sight and in
no footprint, which restores.

**With the AI and with production.** `ai_scenario_worlds_save_with_their_ai` (`save_economy.rs`,
every build) runs each of the 15 `ai_*` CI scenarios with its AI, as CI does, for 194 ticks, and
`ai_scenario_worlds_save_up_to_the_pin` (release, ignored) up to the pin: every 97 ticks the world
is saved, restored onto a fresh world and resaved byte-equal, the restored checksum is the
original's, and the final checksum is the pin. The run goes on with the original world, not the
restored one: the world and its AI going on together after a restore is WP13.1e.
`completion_and_production_with_vision_restore_at_every_tick` (`save/economy_tests.rs`, every build)
saves, restores and goes on after every tick of 160 while, with vision on, a factory finishes and
comes with a harvester (`comes_with`) and then hands out a unit it built, every checksum the
uninterrupted run's.

**Not checked, on purpose (looser than reachable; decided in WP13.1h, row 15 of "WP13.1h: hand-made files"):** the stamp of a live slot against what
its entity gives now. Between steps they agree except where something after the pass changes the
entity in the same step: `reap` frees the slot of a unit killed by the weapon stage (its stamp stays
until the next pass, the "dead slot" below), and in a world without destruction a shot can take a
structure to 0 hit points after the pass, so it no longer stands while its stamp still has its
sight. A check would have to name every such writer; none of it is reached by a save the game
writes. Neither is the stamp of a free slot against its last owner, nor a stamp's sight against the
kind of the entity, nor a version against the explored cells. Nor a picture of a player index the
match does not have (the list may run to 256 whatever the players are), nor a refused stamp (`disc`
false with a sight) while its player is far below the cap: the cap check bounds the discs from
above only, and a refused stamp is retried by every pass, so a save the game writes has one only
while the player is at the cap.

**Coverage record.** `World::save_coverage` names the vision state at a save tick: `vision.player`,
`vision.player.gap`, `vision.stamp`, `vision.stamp.dead` (a stamp of a slot that is not alive),
`vision.stamp.blind` (a stamp of sight 0), `vision.stamp.selling`, `vision.stamp.building` (a sight-0
stamp of a structure in sale or under construction), `vision.stamp.refused` (a disc the cap refused),
`vision.fog` (a cell explored, not visible) and `vision.shared` (a viewer sees a cell only through its
sharer). At the saves every 97 ticks of `match`, `vision` and `vision_targeting`
(`the_vision_coverage_record_is_pinned`): `vision.fog`, `vision.player`, `vision.shared`,
`vision.stamp`, `vision.stamp.blind` and `vision.stamp.building`. The claim saves of the same runs
also hold a dead slot's stamp (all three scenarios). Never at a scenario save: `vision.player.gap`,
`vision.stamp.selling`, `vision.stamp.refused`; each has a round trip built through `World::step` in
`vision/save_tests.rs`: `vision_restores_after_every_tick` (every build, 120 ticks, a save, restore
and resave after every tick, the rebuilt vision audited and compared by `PartialEq` and checksum with
the uninterrupted run) reaches `vision.player`, `vision.player.gap` (players 0 and 2 have a picture,
1 none, from tick 1), `vision.stamp`, `vision.shared` (player 0 shares with 2), `vision.fog` (from
tick 9, a rifleman walking away), `vision.stamp.blind` and `vision.stamp.selling` (a barn sold at
tick 30, asserted first at 31), `vision.stamp.dead` (a barn shot down in the weapon stage, after the
pass, at tick 43), and asserts each at the tick it first holds;
`a_sale_stamps_nothing_until_the_barn_is_gone_and_restores_at_each_tick` (the sale and the removal,
round trips at each tick); `a_stamp_the_cap_refused_round_trips` (65,536 units of one player: the
last is refused, the round trip keeps it refused, and after a unit goes it gets its disc in the
restored world exactly as in the original).

**Host side (reset on load):** the game's fog caches compare a
version. `SimSnapshot` copies the fog bitsets only when `World::fog_version` changes
(`sf_game/src/sim_snapshot.rs`, `fog_version`), and `FogApplied` (`sf_game/src/fog_view.rs`) keeps what
the fog view last applied. A loaded world can have the same version number as the cached one with
other bits, so both start blank on a load: the snapshot's on the new sim thread (WP13.1e-2), `FogApplied` with
the runner's new scene (WP13.1e-3).

## WP10.2c: triggers

Section `T` (format 7) holds the trigger state of `Triggers` (`triggers.rs`, `docs/rules/triggers.md`):
the variables, the bound named objects (`bound`), per trigger `done`, `pending`, `levels`, `since` and
`fired` (`TriggerState`), and `evaluated`. Not saved, per field of `Triggers`: `rules` (rules, from the
fresh world, in the rules digest), `digest` (derived: the hash `Triggers::new` makes of the rules),
`zone_grid` (derived from the zones and the map size by `Triggers::new`), `changed` (scratch: false
between steps; `note_loss`/`note_gain` set it inside a step, before the stage, which clears it at its end
and in every tick it does not evaluate), `notes` (scratch, WP10.3a: the `Message`/`CameraTo` notes of the last
step, for the host; made again by every run of the stage and cleared in a tick it skips, so a restored world has
none until its first step; they follow from the hashed rules and the saved state), `destroys` (rules-derived,
WP10.3a: per trigger whether it has a `Destroy`, made by `Triggers::new`) and the test-only `probe`, `scans`
and `walks`. The watched-zone
list and the zone occupancy (`ZoneWatch`) are not fields at all: made fresh in every run of the stage.

**Restore checks** (`save/triggers.rs`), each with its own message:

| Check | Message (`SaveError::Corrupt`) |
|---|---|
| the counts of variables, bound objects and triggers equal the rules' | the trigger counts are not the rules' |
| every variable within `-MAX_VALUE..=MAX_VALUE` (`AddVariable` clamps) | a trigger variable outside its bound |
| no bit of `levels` at or above the trigger's event count | a trigger level of an event the trigger does not have |
| `done` only for a `Once` trigger with `fired == 1` | a trigger done that is not a Once trigger fired once |
| a `Once` trigger that fired is done | a Once trigger that fired and is not done |
| not `pending` when `done` | a trigger pending and done |
| `fired > 0` means `since < now`; `fired == 0` means `since == 0` | a trigger armed at a tick that does not fit its firings |
| a bound id's index below the slot count | a bound object outside the entity slots |
| a bound id's generation at most its slot's (a slot's generation only grows) | a bound object newer than its slot |
| a bound id that is still its slot's live entity has the object's owner and kind, and is a structure exactly for a structure object | a bound object that is not the object's owner and kind |
| no two objects bound to one id | two objects bound to one entity |
| before the first evaluation the variables are the start values and every trigger at rest; no evaluation at tick 0 | a trigger state before the first step or evaluation |
| a bound tag 0 or 1 | unknown bound object tag |

Tests (`crates/sf_sim/src/triggers/tests/world_events/saving.rs`):
`a_world_with_triggers_round_trips_after_every_tick` (a world with a zone, three named objects, one of
them unbound, three variables and five triggers: saved, restored, compared by `PartialEq` and resaved
byte-equal after every tick 0..220, ticks 1, 7, 33 and 97 among them, and run on from the restored world;
it ends equal to the run without saves), `a_restored_world_with_triggers_continues_like_the_original`
(saved at 1, 7, 33 and 97, the checksum tick for tick to 220), `every_trigger_restore_check_has_its_case`
(per check the value at its bound restores and steps, the one past it is refused with the message),
`a_trigger_state_at_tick_zero_and_an_unknown_tag_are_checked`, `both_halves_of_at_rest_are_checked` (the variables and the trigger states, each alone),
`every_cut_and_flip_of_section_t_is_refused_or_runs` (every cut of the file inside `T` refused, three flips of every byte of `T`: refused or restored and run five ticks, never a panic), `a_trigger_with_sixteen_events_restores_every_level` (all sixteen level bits of a 16-event trigger), `the_rules_digest_of_a_world_with_triggers_is_pinned` (`0x7166_fff6_d954_41d5`), `section_t_comes_after_v_and_is_empty_without_triggers`,
`the_trigger_rules_are_in_the_rules_digest` (another start value, no triggers, empty rules: `Rules`) and
`a_world_without_triggers_keeps_its_rules_digest` (two literal digests measured on main before WP10.2c;
`the_rules_digest_of_ai_raid_is_that_of_format_6` in `save_game.rs` pins the `ai_raid` digest
`0xd113_2bd9_ff13_d3b8` the same way). `a_save_file_of_a_world_with_triggers_loads_and_plays_on`
(`save_game.rs`) and `a_world_with_triggers_saves_and_plays_on_in_the_thread` (`sf_game`, the sim thread)
take a world with triggers through the save file and the game's save path.

**In the game (WP10.1c).** Until WP10.1c the game could not build a world with trigger rules from a match file, so a
game save never held section `T` of a real match. Since then `playfield::with_match` gives the fresh world of every
path (new match, `--load`, `--replay`, Watch last game) the same trigger rules as the match it was saved from; the
rules digest in the save's header then agrees with the fresh world's and `savefile::load` restores section `T` onto it.
Test: `a_save_in_a_trigger_mission_restores_its_trigger_state_and_ends_in_the_same_tick`
(`crates/sf_game/tests/trigger_match.rs`; the mission `fixtures/trigger_count.ron` counts a variable up in every
tick: a save after 250 ticks has it at 249, the restored thread decides the match in tick 401 like the
uninterrupted game and has its checksum after every tick), and for the replay
`a_replay_of_a_trigger_mission_gives_the_same_checksum` (verdict `Proven`) and
`a_recorded_trigger_mission_replays_headless_to_the_same_checksum_at_every_tick`.

**Coverage record.** `World::save_coverage` names `triggers.variables`, `triggers.bound`,
`triggers.done`, `triggers.pending`, `triggers.levels`, `triggers.since`, `triggers.fired` and
`triggers.evaluated`. Since WP10.2e two CI scenarios have trigger rules (`trigger_hold`, `trigger_ford`) and go
through the saves of every 97 ticks (`trigger_hold_through_save_files`, `trigger_ford_through_save_files`); the pinned
record of `save_economy.rs` is of other scenarios and did not move. The round trip above reaches all eight and
asserts that.

**The v6 file.** `tools/sf_headless/tests/fixtures/ai_raid_970_v6.sfsave` is the save file of `ai_raid`
at tick 970 written by the build of main before WP10.2c (the README next to it names the commit and the
command; self-generated; `the_v6_save_file_is_kept_as_written`). WP10.2c refused it with `world format 6, this
build reads 7`; from WP13.3b-2 it loaded through the migration ("Migration" below). Since WP13.1g the file as
committed is refused for its host version (2); the tests load it with only that version put to 3 in memory.

**For the player.** Between WP10.2c and WP13.3b-2 every format-6 save was refused on load. From WP13.3b-2 they
loaded again ("Migration"); since WP13.1g a file of host version 2, so every such save, is refused.

## Migration (WP13.3b-2)

`sf_sim::save::migrate(bytes) -> Result<Cow<[u8]>, SaveError>` (`crates/sf_sim/src/save/migrate.rs`) turns the
world save of an older format into the bytes of `FORMAT_VERSION`; `OLDEST_FORMAT` (6) is the oldest it reads.
Pure byte work with `ByteReader`/`ByteWriter`: no I/O, no clock, no float, never a panic. A format-9 world passes
through borrowed. `World::restore` still reads format 9 only, so there is one strict path; the host calls
`migrate` first.

**Policy.** One step per format version, `v(n) -> v(n+1)`, chained, and only where the step is format-only: the
migrated bytes must be exactly what this build's `World::save` writes for the same world, so the proof of the
current format (restore, byte-equal resave, tick-for-tick checksums) carries over. **Every future format bump
writes its step with that proof, or declares "no step: refused" and raises `OLDEST_FORMAT`, in its PR and in this
section.** A changed rule or asset is never migrated (other digest: `Rules`, "rules or assets").

**When a later PR moves `ai_raid` with cause.** The committed v6 file is frozen: it records the sim of its
commit. If a later PR deliberately changes `ai_raid`'s behaviour (a measured cause, its `.expected` re-pinned),
`the_migrated_older_worlds_are_the_v9_world_of_the_same_tick` and `the_v6_file_loads_resumes_to_its_pin_and_resaves_as_v9`
fail, because today's tick 970 is another state. That PR does not edit or regenerate the v6 bytes. It changes
those two tests to compare the migrated world with the step's own definition (the v6 `W` with version 7,
count 16 and an empty `T` appended), keeps the load of the v6 file (refused with `Rules` if the digest moved,
which is then the honest answer for old saves), and keeps the byte-equality to a fresh `World::save` on a v6
save derived from a fresh run of the same commands and tick, as `a_v6_save_goes_through_three_steps_to_the_v9_save_of_the_same_world`
(sf_sim) and `a_world_format_6_file_loads_from_the_list_and_with_f9` (sf_game) already do. The fuzz and layout
tests keep using the committed bytes. The same holds for test (b)'s `.expected` resume assert
(`the_v6_file_loads_resumes_to_its_pin_and_resaves_as_v9`): if `ai_raid`'s behaviour moves but the rules digest does not, the v6 file
still loads and cannot reach the new pin, so that PR replaces the resume-to-the-pin assert by the byte-equality to a fresh derived v6 save
(and keeps the load); it does not re-pin the v6 file.

| Step | What | Proof |
|---|---|---|
| 8 -> 9 (WP12.8-4) | version word 8 -> 9, nothing else. Total: a world with teams could not be saved before format 9, a world without teams writes the same section `T` as before, and its rules digest did not change | `a_v8_save_becomes_the_v9_save_of_the_same_world` (sf_sim, a world without trigger rules), `the_v8_save_of_a_world_with_triggers_loads` (one with them), `the_migrated_older_worlds_are_the_v9_world_of_the_same_tick`, `the_v8_file_loads_resumes_to_its_pin_and_resaves_as_v9`, `the_v8_pin_comes_back_when_the_version_is_put_back` |
| 7 -> 8 (WP11.14d) | version word 7 -> 8, section count 16 -> 17, the empty section `p` appended after `T` (where `World::save` writes it). Total: a world with props could not be saved before format 8, and the digest of a world without props did not change | `the_migrated_older_worlds_are_the_v9_world_of_the_same_tick` (the committed v6 file's world, migrated through every step, and a v7 and a v8 world made by hand from the v9 one, == the v9 `World::save` of `ai_raid` at tick 970, byte for byte; the digest sits in the header the step leaves alone), `the_v7_file_loads_resumes_to_its_pin_and_resaves_as_v9`, `a_v7_save_goes_through_two_steps_to_the_v9_save_of_the_same_world` and `the_v7_step_keeps_the_rules_digest_and_the_tick_of_the_header` (sf_sim, built worlds) |
| 6 -> 7 (WP10.2c) | version word 6 -> 7, section count 15 -> 16, the empty section `T` appended after `V` (where `World::save` writes it). Total: a world with trigger rules could not be saved before format 7, and the digest of a trigger-less world did not change | `the_migrated_older_worlds_are_the_v9_world_of_the_same_tick` (the committed v6 file's world goes through all three steps), `the_v6_file_loads_resumes_to_its_pin_and_resaves_as_v9` (resumed to the `.expected` pin, resave == the v9 file), `a_v6_save_goes_through_three_steps_to_the_v9_save_of_the_same_world` (sf_sim, built worlds) |

Before the step, `migrate` reads the 15 v6 sections with their tags in order and requires the end; another
count, a wrong tag or a byte after the last section is `Corrupt`; the step 7 -> 8 reads the 16 v7 sections and the step 8 -> 9 the 17 v8 sections the same way. A v6 save
goes through all three steps. A format below 6 or above 9 is `Version(n)`: "save format 5, this build reads 9" (the message of
`World::restore`'s own error, which reads 9 only; the file layer below names the range).

**The container.** `identity_section` (`read_header`, `load`, `read_log`) accepts world formats
`OLDEST_FORMAT..=FORMAT_VERSION`; outside it `Version { what: "world" }`: "world format 10, this build reads 6 to 9".
`Header::world_format` keeps the file's own number. `load` checks that the world header names the format the
copy in `I` names (else `Inconsistent("the world format")`; this check comes first, so a `W` shorter than 8
bytes, or a v7 `W` with a damaged version word, now reports `Inconsistent("the world format")` instead of
`World(BadMagic/Truncated/Version)`: still a refusal, another kind), then migrates section `W` and restores it. The file
is never rewritten in place: a loaded v6, v7 or v8 game is written in format 9 at its next save. The AI format and section
`H` have no step: the AI format did not change, and section `H` changed in WP13.1g without one (host version 2
is refused).

**The game.** The load list and F9 read `read_offered`: `read_header`, which accepts a v6 world, and the host
version of section `H`. A v6 world in a file of host version 3 shows as loadable (no status word); a world
format below 6 shows "older version", above 9 "newer version"
(`a_world_format_6_file_loads_from_the_list_and_with_f9`, sf_game: list status, load to a running match,
resave == the file of today's format, F9 finds it). That test's v6 file is made from a save of this build, so it
has host version 3. A file of host version 2, so every save a v6 build really wrote, shows "older version" and
F9 passes it over (`a_file_of_another_host_version_is_not_offered`).

**Fuzz.** `sweep_over_the_v6_file` (every build) and `full_sweep_of_the_v6_file_release` (ignored, release, every
cut point and 64 flips per section) mutate the committed v6 file; the world mutants go through `migrate`
and `World::restore` (not through `load`, so the format check against `I` is not on their path). Refused, stopped or ran; never a panic.

**For the player.** Since WP13.1g no save made by an earlier build loads (host version 2): it shows "older
version" on the list with Delete only, and F9 passes it over. The world migration stays for worlds of formats 6
to 8 in a file of host version 3.

## The CI scenarios through saves

`tools/sf_headless/tests/save_paths.rs` runs `bridge_200`, `replan`, `formation_move`, `crowd_jam`,
`turning`, `wander_5000`, `command_mix`, `terrain_256`, `units_spawn`, `orders`, `terrain_costs`,
`pathing` and `pathing_256` with a save every 97 ticks (plus, per claimed state, up to four saves at ticks where it
holds, at least three ticks apart), each restored onto
`Scenario::build_fresh_world` (the rules without any entity or command), the resave byte-equal and
the run continued with the restored world; the final checksum is the committed `.expected` pin. At
the save ticks it asserts the state is there: `bridge_200` a route being planned, a field
being built, fields, routes, turn carries; `formation_move` formations, a field being built, turn
carries, routes; `replan` routes, fields, formations and a stuck unit's request with an overlay;
`crowd_jam` routes, fields and formations; `turning` turn carries. Each claimed state is asserted at
each of its save ticks, in the world and in the restored one (`save_contents` equal). `formation_move`
and `crowd_jam` also run with a save after every one of their first 400 ticks.
`tools/sf_headless/tests/save_economy.rs` (WP13.1c-2) does the same for `placement`,
`construction`, `ore_256`, `harvest`, `storage`, `money`, `production`, `production_repeat`,
`power`, `defences`, `silo` and (WP13.1c-3a) `repair_sell`, each with its claims (a structure half built and the reports of
construction or placement; ore taken; harvesters to ore or mining, on their way, unloading, with a
load, in a dock queue, a message in a dock inbox, a bay granted, ore delivered, stores, money
spent; a factory, a unit half built, a rally point, a repeating factory; power totals, a player
short of power, defences without power; and the combat state of `power` and `defences`; a structure
being sold in `silo`; in `repair_sell` a structure being repaired, one being sold, a match begun, a
defeat, the decided match, the reports of the repair stage).
`every_tick_<name>` (twelve tests, `#[ignore]`, release: `cargo test --release -p sf_headless
--test save_economy -- --ignored every_tick`) saves, restores and resaves after every tick of each to
its pin. Until WP13.1c-3a the save of `silo` was refused as `repair` after ticks 4401 to 4460 (its
sale) and the probe skipped those ticks; since WP13.1c-3a no tick of any of the twelve is refused and
`run_through_saves_covered` fails on any refusal (the `Gated` exception is removed).
`the_repairs_and_sales_of_repair_sell_restore_after_every_tick` saves after every tick from 380 to 540
of `repair_sell` in every build (the refused repair and sale at 400, the repair from 410, the sale
from 480 at `sell_ticks` to 1 at 539). On the container (4 cores, shared with other builds, load 3
to 7) the eleven of WP13.1c-2 took 65 minutes side by side: a save and restore costs tens of
milliseconds on these maps (the fresh world is cloned and the path graphs rebuilt), so `harvest`
alone took 38 minutes, `money` 45; in WP13.1c-3a `every_tick_repair_sell` and `every_tick_silo`
(through the sale, no tick refused) passed together in 2116 s; `the_first_ticks_of_harvest_and_production_restore_after_every_tick`
does the first 200 ticks of `harvest` and `production_repeat` in every build, with the claims
they reach by then, and in sf_sim
`the_economy_world_restores_after_every_tick` saves after every one of 700 ticks of a world with
all of it (a dock queue, a full queue mid-item, a structure half built, player 0 short of power)
and compares by `PartialEq` and checksum. `tools/sf_headless/tests/save_vision.rs` (WP13.1c-3b) does
the same for `match`, `vision` and `vision_targeting` (until WP13.1c-3b refused as `vision`) with the
claims: a vision picture, two players with one, fog, a stamp of a slot that died in the tick, and in
`match` a stamp of sight nothing, the match begun, a defeat and the decided match; in
`vision_targeting` a cell seen only through shared vision and an engaged unit. `every_tick_match`, `every_tick_vision` and
`every_tick_vision_targeting` (`#[ignore]`, release) save after every tick to the pin;
`the_first_ticks_with_vision_restore_after_every_tick` saves after every one of the first 150 ticks of
each in every build. `every_ci_scenario_world_saves` reads the scenario list of the CI headless job
from `.github/workflows/ci.yml` and saves the world of every scenario at the first save tick (97),
restores it onto `build_fresh_world` and resaves the same bytes: all of them, since no gate is left.
The 15 `ai_*` scenarios (`WITH_AI`, checked against the scenarios that have an AI) are stepped without
their AI there: their world saves; the AI is saved apart (`sf_ai`, WP13.1d, `save_ai.rs`), and saving
world and AI together, so that a game with an AI goes on from a save, is the host's (WP13.1e), not
done here.

`tools/sf_headless/tests/save_combat.rs` (WP13.1c-1) does the same for the combat scenarios
`weapons_reload`, `projectiles`, `armour_splash`, `tanks_vs_infantry` and `destruction`, with the
claims: weapons_reload a reload, a burst, a projectile, reports; projectiles and armour_splash a
projectile, a reload, reports (armour_splash fires no burst at a save tick); tanks_vs_infantry an
engaged unit, engagement memory, a reload, a projectile, wrecks, a tally, kills, reports (its units
walk no routes); destruction a reload, a projectile, wrecks, a tally, kills, reports, routes. The
reports are asserted in the saved world only (they are derived and start empty). The restored
world's `SaveContents` equals the original's apart from the reports.
`every_combat_scenario_restores_after_every_tick` saves, restores and resaves after **every** tick
of all five to their pins (the every-tick probe: a save the game writes must always restore). It is
`#[ignore]`d because the workspace tests run in debug; in release on the container it takes about
30 s for the whole file (`cargo test --release -p sf_headless --test save_combat -- --include-ignored`).
In `sf_sim` itself `the_battle_restores_after_every_tick` does the same in every build, over the
battle of `combat_tests.rs` (a 64x48 walled map with the smallest path budget, every projectile
kind, a burst weapon, units choosing targets, a defence tower, HQs shot down while 18 walkers keep
the path service busy), comparing each restored world by `PartialEq` and every checksum with an
uninterrupted run.

## Guards against a forgotten field

* `World::save` destructures `World` without `..`; every field is bound by name or as `_` with a
  comment that says why it is rules, derived, a report or gated. `save_entities` does the same for
  the entity columns, `CommandQueue::parts`, `Pathing::save`, `Fields::save`, `Field::save`,
  `Work::save`, `Job::save`, `Route::save`, `Local::save`, `AbstractSearch::save`, `Corridor::save`,
  `Scratch::save`, `IndexedHeap::save`, `Formations::save`, `put_member`,
  `Arsenal::save_parts`, `Projectiles::save`, `Destruction::save` (and each `Wreck` and `Tally`),
  `put_weapon` (`SlotState`), `put_engage` and `Combat::engage_fits` (`Engage`),
  `TargetingConfig::write_hash`, `DestructionConfig::write_hash`, `WeaponTable::rules_digest`,
  the weapon digest (`WeaponStats`, `Loadout`), `ArmorTable::rules_digest`,
  `Ore::at_start`, `Crowd::has_state`, `Targeting::has_state`,
  `check_unsaved_sections` (money, repair, placement), `check_crowd`, `put_crowd`,
  `outcome::save` (`Outcome`), `Outcome::write_rules` (`MatchRules`), the repair rules in
  `rules_digest` (`RepairRules`, WP13.1c-3a), `Vision::save` (`Vision`, `Stamp`, `Source`,
  `PlayerVision`) and the vision rules in `rules_digest` (`VisionRules`, WP13.1c-3b),
  `save::triggers::save` (`Triggers`, `TriggerState`, WP10.2c), `TriggerRules::write_hash` (the
  trigger rules, through the stored digest),
  `rules_digest` (the collision, formation and replan settings) and `Turning::write_hash` (in the
  movement digest) for theirs. A field added to any of them is
  a compile error until it is handled here (shown in the PR of WP13.1a: a field `pub(crate) probe:
  u8` on `World` gives `error[E0027]: pattern does not mention field `probe``).
* `restore(fresh, save(w)) == w` by `PartialEq`, and a resave byte-equal to the save.
* Per-tick checksums after a restore equal an uninterrupted run
  (`a_restored_world_continues_like_the_original`, saves after 1, 7, 33 and 97 ticks, with and
  without the crowd pass).

## The AI (WP13.1d)

The state of a computer player (`sf_ai::AiState`) lives outside the world and is saved apart from it:
`crates/sf_ai/src/save.rs`, tests in `tools/sf_headless/tests/save_ai.rs`. The host (WP13.1e) puts one
such part per AI into the save file next to the world's.

```rust
Ai::save(&self) -> Result<Vec<u8>, SaveError>
Ai::restore(fresh: Ai, bytes: &[u8], world: &World) -> Result<Ai, SaveError>
// the same one level down, on a writer and a reader:
AiState::save(&self, w: &mut ByteWriter) -> Result<(), SaveError>
AiState::restore(fresh: AiState, r: &mut ByteReader, bounds: &SaveBounds) -> Result<AiState, SaveError>
```

`fresh` is the AI the host makes for the same player, profile and start sites as for a new match; its seed
does not matter, because the random stream is restored from the bytes
(`Scenario::ais`, `sf_ai::match_ais`); `world` is the world restored from the same save. `SaveBounds::of(world)`
(in `observe.rs`, the one file that names the world) takes the world's tick, map size, entity slot count and
unit-table kinds. The error type is the world's `SaveError`.

Format: one section, tag `A`, a `u32` length, then the AI format version (`u32`, now **1**), the profile
digest (`Profile::digest`, `u64`), the player, the start sites, and then every field of the state in
declaration order (options as a flag byte and the value; maps and lists as a count and the entries, maps in
key order; kinds as `u16`, cells as two `u32`, ids as index and generation, ticks as `u64`). Posture tags
0 gather, 1 attack, 2 defend; group role 0 strike; group stages 0 staging, 1 advancing, 2 engaged, 3
returning (the digest's numbers).

| Field | Saved | Why |
|---|---|---|
| `profile` | digest only | rules: another profile is `SaveError::Rules` |
| `player`, `start_sites` | written, compared | the match hands them over: another one is `SaveError::Rules` |
| `manager_runs` | no (`_`) | derived: one manager per think in rotation, rebuilt from `thinks` |
| every other field (42) | yes | the AI's memory |

Restore refuses, besides `Truncated`, a wrong tag and trailing bytes:

* `NotFresh`: `fresh` differs from a new state of its player, profile and start sites in anything but its
  random stream (it has thought, or holds a memory). `Version(n)`: another AI format version.
* `Corrupt` with its own message for: an entity id whose slot index is not below the world's slot count; a
  cell (gather cell, anchors, goals, staging cells, threat cell, refused places, seen cells) outside the
  map, or a structure seen that does not fit it or has a zero side; a kind not in the world's unit table;
  an even random-stream increment; more thinks than the world has run ticks, a last think that disagrees
  with the number of thinks or is not before the world's tick; a structure seen of the AI's own player; any
  tick of something that happened (seen, sent, hit, launched, staged, peak, bounce) after the last think; a
  backoff or block (`blocked_until`, `refused`, `repair_backoff`, `rally_backoff`, `rescue_after`) later
  than the last think plus `blocked_ticks` (every one of them is set that way); more than `REFUSED_CAP`
  refused places; maps or id lists not strictly ascending (a key twice would merge); unit orders not
  strictly ascending by factory; the scout past its last waypoint (the other start sites plus four); more
  scouts sent than `max(scouts_max, 1)`; more than `GROUPS_MAX` groups, groups not ascending by id, a group
  id not below `next_group`, a merge into itself or into an id never given out, a unit in two groups, a
  recalled or closing unit that is not a member of its group; a
  jitter outside plus or minus `timing_jitter_permille`; a cleared site that is not another player's start
  site; a tally with the counter mix off, a bounce ledger with the escalation off, harvesters seen with the
  harvester threat off; an unknown posture, group role or stage.

Dead entities: the AI keeps the ids of structures and units it has seen and drops them at its next look, so
a remembered id may name a dead entity or a reused slot. Restore keeps them as they are
(`a_dead_entity_the_ai_remembers_is_kept_as_the_live_ai_keeps_it` proves the round trip of such a state;
that the run then goes on as before is shown by the continue-equals runs, whose save points include such
states). Since WP13.1h (row 2 of "WP13.1h: hand-made files") the generation of a remembered id is checked
against its slot (`World::slot_generation`; WP13.1d had no accessor for it): a generation higher than the
slot's, a future id, is refused. A recycled slot (an id with the same index as a slot of a later generation)
is restored unchanged, pinned in `every_restore_check_refuses_its_value_with_its_message_and_passes_the_bound`
(on a slot whose generation the test raises in the bounds: the world there reuses no slot). The
counters the live AI never bounds (`previews`, `full_turns`, `stalled_turns`, `attacks_launched`,
`launch_value`, `bounce_value`, the per-unit order counts, the resumption skips) are not bounded either.

Bounds left for WP13.1h (decided there, row 17 of "WP13.1h: hand-made files"; looser than the live AI may keep, and harmless for the reasons given in that row): `thinks` against the number of ticks
`think_interval` allows (the host, not the AI, decides when it thinks); `last_think` against
`schedule::due`; the order, uniqueness and single tick of `sales`; `merge_into` naming a group that still
exists (the strike may be dissolved before its reinforcements notice).

Save point: the AI state is saved at a tick after the arrivals of that tick are scheduled and before the
AIs think, that is right before the AIs think ahead of `World::step` (`sf_game` `sim_thread.rs`). The
headless runner's `run_hooked` puts its hook there, and since WP13.1e-1 so does `run_saving`, the one save
point of world, AIs and command log together ("The save file" below).

Guard 1: `AiState::save` destructures `AiState` (and `Known`, `Group`, `Directive`) without `..`. A field
added by a later phase-9 work package is a compile error there until it is saved or named as derived
(shown: a field `probe: u8` gives `error[E0027]: pattern does not mention field `probe``).

Tests (`save_ai.rs`): every 97 ticks of the 15 AI scenarios of CI each AI round-trips by `PartialEq` and
resaves byte-equal, with a wave forming, an order in flight, an attack under way, a defence and scouting
memory among the saved states; continue-equals (the AI digest after every tick, the AI commands and the
final world checksum equal the uninterrupted run) with every AI restored every 97 ticks in all 15, at every
tick of `ai_raid`, at the single ticks 101, 1009, 2503 and 4001 of `ai_raid`, and at other spacings of
`ai_raid_guard` and `ai_bounce`; every check above with the value at its bound passing and one past it
refused with its message. The world is not saved in these tests (WP13.1c is not done): it runs on.

## The save file (WP13.1e-1)

The world and the AIs save themselves; the **save file** is the container the host writes around them:
`tools/sf_headless/src/savefile.rs`, in the `sf_headless` library because `sf_game` already depends on it
(as for the record format), so the headless runner and the game share one definition. Little-endian,
`ByteWriter`/`ByteReader` sections (a tag byte, a `u32` length, the body), FNV-1a 64 from `sf_math`; no
serde, no new dependency, nothing in it iterates a map, so the bytes are the same on every machine
(`the_save_file_of_ai_raid_at_tick_970_is_pinned` runs on Linux and Windows in CI).

```rust
savefile::write(identity: &Identity, world: &World, ais: &[Ai], log: &[LoggedCommand]) -> Result<Vec<u8>, SaveFileError>
savefile::read_header(bytes: &[u8]) -> Result<Header, SaveFileError>
savefile::load(bytes: &[u8], expected: &Identity, fresh: World, fresh_ais: Vec<Ai>) -> Result<Loaded, SaveFileError>
```

| Part | Content |
|---|---|
| magic | `SFSG` (not the world's `SFSV`: a bare world save is not a save file) |
| version | `u32` container version, **1** |
| section `I` | kind `u8` (0 a scenario of `sf_headless`, also a recorded game; 1 a match of `sf_game`); name (text: the scenario's display name, or the match path for a match); AI level (flag, then text: the `--ai` level of a match; for a scenario the profile file of each AI ascending by player, joined by `,`); seed `u64`; cells `u32` `u32`; speed `i64` (raw `WorldConfig::speed`); local player `u8`; then copies for a clear message before anything is built: world format `u32` (`FORMAT_VERSION`), AI format `u32` (`AI_FORMAT_VERSION`), rules digest `u64`, tick `u64`, world checksum `u64` |
| section `W` | the bytes of `World::save`, whole |
| section `A` | count `u8`, then per AI ascending by player: player `u8`, the bytes of `Ai::save` (a `u32` length in front) |
| section `L` | count `u32`, then per command: `arrived` `u64`, `effective` `u64`, player `u8`, the command (`save::write_command`, tags pinned above) |
| section `H` | host version `u32` (**3**), then a byte run: the host state, the ghosts and the camera of a game (`sf_game::save_host`, "Saving and loading in the game" below), empty for a scenario. Versions 1 (13.1e-1, always empty) and 2 (13.1e-3, a ghost's shape in one byte) are refused like any other version |
| trailer | `u64` FNV-1a 64 over every byte before it |

Text is a `u32` length and UTF-8 bytes. The kind, the section tags and the versions are pinned by
`the_numbers_of_the_layout_are_pinned` (unit test in `savefile.rs`) and
`the_layout_is_magic_version_five_sections_and_a_hash`.

**Read order** (all-or-nothing: nothing comes back unless every step passed):

1. Shorter than magic, version and trailer: `Truncated`. The hash over everything before the trailer must
   be the trailer, else `Damaged` (so any cut and any flipped bit is refused before a byte is parsed). Then
   the magic (`BadMagic`) and the container version (`Version { what: "save file" }`).
2. Section `I` only (`read_header`): the host decides from it what to build. Another world or AI format is
   refused there (`Version { what: "world" | "AI" }`), before any world is built.
3. `load`: the saved identity against the one the host would build (`expected`, `Identity::of_scenario` for
   a scenario): the first field that differs is named in `OtherMatch` (kind of game, match, AI level, seed,
   map size, speed, local player), then the rules digest against the fresh world's (`OtherMatch("rules or
   assets")`).
4. `World::restore` onto `fresh` (`World(SaveError)`); the restored tick and checksum must be the copies in
   `I` (`Inconsistent`).
5. Section `A`: as many AIs as `fresh_ais` (`OtherMatch("number of AIs")`), the same players in the same order
   (`OtherMatch("AI players")`), each `Ai::restore` against the **restored** world (`Ai(player, SaveError)`).
6. Section `L`: every command readable, `arrived <= effective`, `arrived <=` the save tick, ascending by
   `arrived` (each its own `Log` message).
7. Section `H`: host version 3 (`Version { what: "host" }`: "host format 2, this build reads 3"); its bytes are
   handed back, and the game reads them (`save_host::decode`).
8. Nothing between the last section and the trailer (`TrailingBytes`); a section with bytes left over or the
   wrong tag is `Malformed` (only a hand-made file with a matching hash gets there).

The hash is integrity, not security: a hand-made file with a right hash reaches the checks of the world and
the AI, which never panic but are not all tight (see "WP13.1h: hand-made files").

**The save point.** One for all three: at tick T, after the commands that arrived at T are scheduled and
before any AI thinks at T (`run.rs`: `Arrivals::schedule_due_logged`, then the hook, then the thinks, then
`World::step`). The world then holds the arrivals of T as pending commands, the log holds them too, and
the AI commands of T are in neither. `run::run_saving` hands a hook a `SavePoint` (`&mut` world, AIs and
log) there, which may replace all three; `run::run_hooked` is that hook with `&World`.

**The command log** is every command handed to the world after its start world: the arrivals of a recorded
game and the AIs' commands (`arrived = effective =` the tick they think at). What the start world schedules
itself is not in it: the scenario's spawns and timed commands, or a match's starting objects (the identity
names the match, which makes them). So a replay (WP13.2) is: build the start world (`Scenario::build_world`),
schedule each logged command when the world has run its `arrived` ticks, step. `run::replay_log` does that
and reaches the checksum the save stores (`the_log_of_an_ai_scenario_replays_to_the_saved_checksum`,
`a_recorded_game_round_trips_through_its_saves`). The sender's `requested` tick of the game's log is
diagnostic and not stored.

**Host state.** What a host keeps outside world and AIs and how it comes back after a load:

| State | After a load |
|---|---|
| the command log | from section `L` |
| the arrivals cursor of a recorded game | `Arrivals::skip_to(T)` passes over every recorded command that arrived by T: they are in the world already (without it they run twice; `run::resume` does it) |
| the AIs' think phase | none to keep: `due` is a function of tick, player, interval and stagger |
| a fresh world for a recorded game | `Scenario::build_fresh_world` (since WP13.1e-1: the game's world before its starting objects and its first tick) |
| the ghosts and the camera of the game | section `H` (13.1e-3) |
| the reports of the last tick, the game's view caches (ore, fog), selection, announcer | not in the file: blank on a load, the sim thread's part since 13.1e-2 ("A loaded game on the sim thread" below), the runner's since 13.1e-3 ("Saving and loading in the game") |

**The save point in the game (WP13.1e-2).** The game's sim thread (`crates/sf_game/src/sim_thread.rs`)
saves on a message, `Msg::Save`, sent by `SimHandle::request_save` (answer read with `SaveRequest::wait`) or
`SimHandle::save(timeout)` (both in one). The thread handles messages only between two steps, on every path
(stepped by hand, held by the pause menu or by `start_paused`, waiting for the clock, the drain before a tick), so
the save is the world after tick N and the AIs before their thinks of N + 1: the save point above, with the
thinks of the next tick still to come. The answer is `Result<SaveParts, SimSaveError>`: `SaveParts { tick,
checksum, rules_digest, world, ais, log, took }`, the bytes of `World::save` and of each `Ai::save` (ascending by
player) and the log converted to `savefile::LoggedCommand` (the sender's `requested` dropped); `rules_digest` is
there because section `I` needs it and the main thread has no world to ask, `took` is the time the saves took on
the sim thread. The file is built from them with `savefile::write_bytes`, which writes the same bytes as
`savefile::write` on the live world and AIs (the pinned file of `ai_raid` is unchanged). Commands sent before the
request are in the save (world queue and log); commands sent after it are in neither, also for the same tick of
arrival (`commands_before_the_save_are_in_it_commands_after_it_are_not`). `SimSaveError`: `NotAMatch` ("only a
match can be saved"), `World`, `Ai(player)`, `Stopped` (the thread has ended), `Timeout`: a dead or busy thread is
an error, never a hang.

**The command log is on in every match.** `SimConfig::saves` marks a thread that holds a match that can be saved;
it keeps the full log as `record_commands` does (`SimConfig::keeps_log`). The runner sets it for the match scene
without `--replay` (`runner::scene_sim_config` in `Runner::with_sim`, so also for a scene begun from the menu;
`a_runner_match_keeps_its_log_and_saves_a_sandbox_refuses` goes through a `Runner`); the sandbox, the crowd and
a match fed by `--replay` keep their log as before and refuse a save. `--record` output is unchanged: the log was
already complete with it, and `record_commands` still follows `--record` alone. Its size, measured on `m1_duel`
(the computer against the computer, 36,000 ticks = 30 minutes of game time, release,
`save_cost_and_log_size`): 166 commands, so 332 per hour; an entry is 96 bytes plus the heap of the ids it names,
so about 32 KB per hour in memory, and 13.6 KB per hour in section `L`. Two AIs send few commands; a human sends
more: at 100 commands a minute (a fast player) it would be 6,000 per hour, under 1 MB per hour in memory
(an estimate, not measured). A save on the sim thread costs 118 us median and 626 us at worst over 144 saves of
that game (world save 53-299 KB), against a tick budget of 50 ms.

**A loaded game on the sim thread.** `SimHandle::spawn_restored(world, config, ais, log)` is `spawn_with_ais` with
the loaded log in front of the thread's own (`requested = effective` for a loaded command), so the next save and
`--record` hold the full log since tick 0. A new thread starts every cache blank: the snapshot buffers fill from
the loaded world, so the first snapshot has the loaded ore and fog even where a game left behind had the same
`ore_version`/`fog_version` with other contents (`the_first_snapshot_after_a_load_shows_the_loaded_ore_and_fog`).
The checksum history of a restored thread begins at the save tick: `SimExit::checksums_start`
(`World::checksum_history_start`), read through `SimExit::checksum_after(tick)`. Every reader of
`SimExit::checksums` in the repository is a test of a thread that ran from tick 0; the ones that index it by tick
(`record_replay.rs`, `ai_in_game.rs`) assert `checksums_start == 0`. Lost until the first step after a load, by
name (`LOST_UNTIL_THE_FIRST_STEP` in `crates/sf_game/tests/save_sim_thread.rs`, each one shown to have something
at the save in a scripted `m1` game): the snapshot's `checksum` (the last entry of the history, `None`),
`stalled`, `deaths`, repairs waiting for money (they read `Repairing`), the handle's rejected builds and the
effects events; everything else the first snapshot shows equals the last snapshot of the game that was saved
(the test's `kept` list; no name is in both), and after one step the reports are back. The snapshot's sales in
progress are **kept**: `SimSnapshot::sales` reads the saved sale state (`sale_of`), not the world's report of
the last tick that the WP13.1c-3a paragraph above says starts empty. The split is not checked against every
field of `SimSnapshot` (its fields are private and a test cannot list them); a new report must be added to one
of the two lists by hand.

**Two things the main thread must know** (followed by 13.1e-3). With the realtime clock a save can be ahead of
`SimHandle::latest()`: the thread publishes a snapshot after a whole pass of ticks, and a save handled in the
drain between two ticks of that pass sees a world the published snapshot does not show yet. So
`SaveParts.tick` must not be paired with the snapshot the main thread holds; the runner names the save by
`SaveParts.tick` only. And a restored thread starts `SimHandle::checkpoints()` (and the tick times, slow ticks,
moved commands and counters) empty: they are diagnostics of this thread, not of the game.

**Resuming a game record.** `skip_to` by tick is right for the headless runner, where every arrival of tick T is
scheduled before the save point. In the game, commands keep arriving at tick T after a save is handled (between
steps, the world still at T), so a game record (`--record`) is resumed from a save by the **count** of the save's
log: `record::commands_after_save(recorded, record_ticks, log)` checks that the record begins with the log, one
for one, and returns the rest. A record leaves out the commands that arrived when its play had run its length or
more (`record::render`: they change no checksum of it), so a record of a game that ended at the save tick lacks
the commands of that tick that are in the save; only the part of the log that arrived before the record's end is
looked for, and the answer is then empty (`a_record_that_ends_at_the_save_tick_resumes_with_nothing_left`).
Why by count and not by tick: in `the_record_of_a_loaded_game_replays_and_resumes_by_count` a command arrives at
the save tick before the save and another at the same tick after it. The first is the last entry of the save's
log and the second is in the rest; a resume by tick (skip what arrived by the save tick) or by the last arrival
in the log would lose the second. The record of a game that was saved, loaded and played on replays in
`sf_headless` to the game's checksum at every tick.

**Tests** (`tools/sf_headless/tests/save_game.rs`):

* Every CI scenario (one test each, the list checked against `ci.yml` by
  `every_ci_scenario_has_its_save_file_test`): a save file every 97 ticks at the save point, loaded onto
  `build_fresh_world` and `Scenario::ais`, the run going on with the loaded world, AIs and log. At each save
  the loaded checksum, AIs (`PartialEq`) and log equal the live ones, the save holds as many AIs as the
  scenario (one in each of the 15 `ai_*` scenarios, counted per save), and the file written from what was
  loaded is the file. The final checksum is the `.expected` pin; for the `ai_*` scenarios the AI digests,
  the AI commands and the log equal the run without saves.
* `two_ais_round_trip_through_their_saves`: `ai_raid` with a second AI for player 1 (no CI scenario has
  two), every 97 ticks, ending where the run without saves ends.
* `the_first_ticks_of_ai_raid_load_after_every_tick` (every build): a save file at every tick up to 200, then
  every 97, to the pin. `every_tick_ai_raid` (`#[ignore]`, release): at every one of the 5599 save points
  to the pin.
* A recorded game of `m1_duel` (both seats the shipped AIs, recorded in the test, with commands delayed past
  the save points) through save files every 97 ticks, its log replayed, and resumed from tick 970 with
  `run::resume` to the recording's checksum.
* `ai_raid_resumed_from_a_save_file_ends_on_its_pin`; the pinned file (`ai_raid` at tick 970: format 7 was 55,301
  bytes, FNV-1a 64 of the whole file `0x1a3c_ef48_9de9_23fe` in format 7 (WP10.2c to WP11.13), then 55,306 bytes, `0xe32a_5e8b_0287_658e` in format 8 (WP11.14d to WP12.8-2), 55,306 bytes, `0x51fa_a5d4_37d0_f5e0` in format 9 with host version 2 (since host version 3 the value in `PINNED` is `0x15aa_25e0_532f_40ab`: "WP13.1g"); in format 6 it was 55,296 bytes,
  `0xb055_9a31_a09b_10d1`, re-pinned in WP10.2c with the cause measured in
  `the_v9_file_is_the_v6_file_with_the_versions_and_two_empty_sections`: the v6 file with only the world format
  6 -> 9 (world header and the copy in `I`), the section count 15 -> 17 and the empty `T` and `p` appended, hashed
  again, is the v9 file byte for byte; WP12.8-4 re-pinned it to the value in `PINNED` (`the_v8_pin_comes_back_when_the_version_is_put_back`:
  only the version differs), WP11.14d from (55,301, `0x1a3c_ef48_9de9_23fe`) to that of format 8 with the cause measured in `the_v7_pin_comes_back_when_the_props_section_and_the_version_are_taken_off`;
  it moves with every world or AI format
  change, every new AI state field and every host version, and re-pinning is part of that WP). Re-pinned in
  WP13.1e-3 from `0xfac0_fae0_a97b_7248`: the only byte that changed is the host version (1 to 2) at the start of
  section `H`, which is empty for a scenario; with `HOST_VERSION` set back to 1 the old hash comes back.
* Every cut length and every single-bit flip of a two-AI save refused without a panic (`Truncated` or
  `Damaged`); flips in `I`, `A`, `L` and `H` of a re-hashed (hand-made) file load or are refused, never panic;
  each refusal above with its message.

## Saving and loading in the game (WP13.1e-3)

A match of `sf_game` can be saved to a file and played on from it. There is no menu for it yet (the place and
the names of save files belong to the UI WP); two command-line flags do it:

* `--save-at TICK FILE`: save the match to `FILE` when the world has run `TICK` ticks, then play on. Only with a
  match (`--match` or `--load`); elsewhere the flag is dropped with the warning "--save-at needs --match or
  --load: nothing is saved", and with `--replay` too (a replayed game is not saved).
* `--load FILE`: play the match saved in `FILE` from its save instead of from the start. The match and the AI
  level are the file's; a `--match` or `--ai` given with it must be the file's, else the load is refused
  ("other match", "other AI level"). `--load` with `--replay` does not start: "--load cannot be used with
  --replay: a replay plays a file from the match's start".

**The save is exact.** `SimHandle::request_save_at(tick)` (`Msg::SaveAt`) asks the sim thread to save right after
the step that makes the world have run `TICK` ticks, before it handles another message or thinks for the next
tick: the save point of the game, at that tick, also with the realtime clock, which runs several ticks in one
pass when it catches up (`a_save_at_a_tick_is_exact_with_the_realtime_clock`: a hitch makes catch-up passes run
over the save tick, and the parts equal the save of that tick stepped by hand). A world that has passed the tick
answers `SimSaveError::Passed` ("a save at tick 20 was asked for, but the game is at tick 40 already"; a loaded
game asked to save at an earlier tick, `a_save_at_a_tick_that_has_passed_is_refused`).

**Writing the file** (`crates/sf_game/src/runner/save.rs`). The runner takes the answer once per frame
(`Runner::poll_save`, `SaveRequest::try_take`, so the frame never waits), adds section `I` (the identity the
match scene made: `Identity::of` the fresh world, the match path relative to the assets, the `--ai` level, local
player 0) and section `H`, builds the container with `savefile::write_bytes` and writes it with
`write_atomic`: a temporary file beside the target (`.NAME.PID.tmp`), the bytes, `sync_all`, then a rename over
the target (and on Unix a flush of the directory). A write that fails leaves the old file as it was and removes
the temporary file (`a_failed_write_leaves_the_old_file_intact`: a directory stands where the temporary file goes,
the write fails, the old bytes are there; through the runner the save is reported as "cannot write …"). None of
this runs on the sim thread, and the save is named by `SaveParts.tick` only, never by the snapshot the main thread
holds. Each save is printed ("save: tick T to FILE (N bytes): sim thread X ms, file Y ms") and kept in the hitch
log's `saves` (`HitchLog::saved`: frame, tick, bytes, `sim_ms` = `SaveParts::took`, `file_ms` = building and
writing the file), slow frame or not.

**Section `H`, host version 3** (`crates/sf_game/src/save_host.rs`, little-endian):

| Part | Content |
|---|---|
| ghosts | `u32` count, then per ghost ascending by id: `u32` index, `u32` generation, `u16` kind, `u8` owner, `u32` anchor x, `u32` anchor y, `u8` width, `u8` height, `i64` x and `i64` y (raw fixed point), `u8` facing, `u8` stage (0 intact, 1 damaged, 2 heavy), `u16` shape |
| camera | `u64` focus x, `u64` focus y, `u64` zoom: the bits of each `f64` |

The ghosts are the whole `GhostBook` at the moment the file is built (structures of the other side the player
saw, also those under fog now). That is not exactly the save tick: the book lives on the main thread and is
updated from the snapshots it pulls, which can be a few ticks behind or, once the sim has gone on, ahead of
`SaveParts.tick`; the sim thread cannot copy it at its save point because it never sees the book. It cannot make
the loaded picture show a wrong world: a ghost is only ever drawn where the player does not see (its footprint
under fog), the first snapshot of the loaded game rewrites every record of a structure it sees and removes every
record whose footprint is visible without the structure, and a ghost is never a unit, an order or anything the
world reads. At worst a structure that was seen in the ticks between the save tick and the moment the file is built
is remembered one view newer, or one destroyed in those ticks under fog is remembered as standing, exactly as if
the player had looked a moment later or earlier; the camera is its focus on the ground in metres and its zoom. Presentation state
only: nothing of it enters the world or its checksum. Refused without a panic: any cut, ghosts out of order or
twice, an unknown stage, a focus that is not finite, a zoom outside 0..=1, bytes after the camera (each with its
message, `the_layout_and_the_stage_codes_are_pinned`, `cuts_and_changed_bytes_are_refused_without_a_panic`,
`what_cannot_be_a_host_state_is_refused`); another host version is refused by the container before that ("host
format 1, this build reads 3", `a_damaged_or_unknown_host_section_is_refused`).

**Loading** is the restart path, not a message to the running thread (`Runner::load(path)`, `Runner::load_with`,
and at the start `runner::prepare_load` from `sf_game::run`):

1. `prepare_load` reads section `I` (`read_header`): refused when the file cannot be read, is damaged, is of
   another format or is the save of a scenario; the match and the level the command line did not give are
   taken from it.
2. The match scene is built in two parts: `match_fresh` (the map, `matchplay::configure`, the roster, the AIs,
   the identity), then for a new game `match_start` (`matchplay::schedule` and the first tick) or for a load
   `match_restored`: `savefile::load` onto that fresh world and those fresh AIs (it refuses another match, AI
   level, seed, map size, rules or assets and every damaged section), then `save_host::decode` of `H`.
3. `SimHandle::spawn_restored` with the loaded world, AIs and log; the camera takes the saved focus and zoom
   (`--focus` and `--zoom` still win, for screenshots), the ghost book the saved ghosts
   (`GhostBook::restored`).
4. Only when all of that passed does the new scene replace the running one (`replace_scene`, then
   `attach_scene`); a game that ends at a load keeps its record with `--record` as at a restart
   (`FILE.restartN`) and the loaded game records on, with the full log since tick 0.

**What a load restores, starts blank, and loses.**

| | After a load |
|---|---|
| world, AIs, command log | the save's (sections `W`, `A`, `L`) |
| ghosts under fog, camera focus and zoom | the save's (section `H`) |
| selection, hover, build and repair modes, sidebar tab | blank: nothing selected |
| `OreView`, `FogApplied` (the runner's ore and fog caches) | blank: the new scene's, so the first frame hands the renderer every ore cell and uploads the fog, even at the version the old game showed (`a_load_over_a_game_at_the_same_versions_shows_the_loaded_ore_and_fog`) |
| `Announcer` | `reset_loaded`: the first snapshot of the loaded game is its baseline, so a structure that stood or a match that was won at the save is not announced again; there is **no** `settle_ticks` window after a load (decision 28-11-2026, fix round 0 of #173): from the next snapshot on, a change is announced at once, and `raise_live` (base under attack, a refused placement) works at once (`a_load_announces_nothing_that_was_already_so`: nothing on the baseline, then a structure placed after the load is announced within 5 ticks). A new game and a restart keep the 100-tick settle window |
| refused builds seen, effects, sounds, unit voices | blank (the sim thread's are new; the effects of the last tick before the save are not played) |
| the reports of the last tick | lost until the first step: the named list of WP13.1e-2 (`LOST_UNTIL_THE_FIRST_STEP`: checksum, stalled, deaths, repairs waiting for money, rejected builds, effects events) |
| the start menu's reuse of an unplayed scene | never: a loaded scene is not pristine |
| a restart after a load | the match from its start (the restart drops `--load` and `--save-at`) |

**Refusals leave the running game as it was** (`a_refused_load_or_save_leaves_the_running_game_untouched`): a
damaged file, a missing file, another match, another AI level and `--load` with `--replay` are each refused with
their message, and the running game has the same tick, checksum, snapshot and record count after them and plays
on; a save in the sandbox (or the crowd, or a replayed match) is refused by the sim thread ("only a match can be
saved") and writes nothing. The pack of `--models` is taken from the running scene only when the new one is
made (`Runner::build`), so a refused load keeps it too.

**Tests through the runner** (`crates/sf_game/src/runner/save_tests.rs`, runners built as `sf_game` builds them,
stepped by hand): `a_match_saved_at_a_tick_and_loaded_plays_on_tick_for_tick` (`--match m1_ai --save-at 1500`,
played to 3000; `--load` played to 3000: the save is of tick 1500, the checksums after every tick from 1500 to
3000 and the logs are equal); `a_match_with_a_human_saved_and_loaded_plays_on_tick_for_tick` (the same with the
human opening of the pinned `match` scenario before, at and after tick 970); the ones named above; and
`the_record_of_a_loaded_game_replays_in_sf_headless` (`--record` over which a save is loaded: `FILE.restart1` for
the game that ended, and the loaded game's record replays in `sf_headless` to the game's checksum at every tick).
`m1_duel` (the computer against the computer) cannot be played in the game (its player 0, the local player, is an
AI, which `matchplay::check` refuses), so the AI-only run is `m1_ai` with nobody at the keyboard; `m1_duel` is
saved and loaded on the sim thread (`save_sim_thread.rs`) and in `sf_headless`.

**In the real game** (Xvfb + lavapipe, 28-11-2026): `sf_game --match m1_ai --save-at 100 g.sfsave --exit-after 20
--hitch-log hitch.json` saved at tick 100 with the realtime clock (53,405 bytes, sim thread 0.6 ms, file 4.1 ms in a
debug build; the hitch log's `saves` holds the same line), and `sf_game --load g.sfsave --shots …` started from tick
100 and drew the loaded game (`docs/screenshots/wp13.1e-3/loaded_tick*.png`, ticks 133, 180 and 202; `--shots`
sets its own camera, so the shots show the loaded world, fog and minimap, not the restored camera, which
`ghosts_and_camera_come_back_and_the_selection_is_empty` checks).

**Not yet** (the UI WP; the key, the pause menu and autosave came with WP13.3a, "WP13.3a" below): a load list with file names. Hand-made files and the
generation check of the AI's remembered ids were WP13.1h ("WP13.1h: hand-made files" below).

## WP13.1h: hand-made files

The save file's hash is integrity, not security: a hand-made file with a right hash (and right copies of the tick
and checksum in section `I`) reaches the restore checks of the world, the AIs and the host. WP13.1h collected
every open point into the table below and decided each. A row is **kept** only with a reason in the code (file and
line) why the looser value is harmless: the step that reads it bounds it, resets it, or treats every value alike.
"No panic in the sweep" alone is not such a reason; the sweep is evidence on top.

Why a save the game writes never holds ticket 0 on a `Wanted` route or an `Active` route that is not complete (row
1): every move to `Wanted` takes a new ticket (`path.rs` 960-996, 1022-1024, 1092-1095, 846-852; `next_ticket_after`
skips 0), and an `Active` route that is not complete is a job's (made with the job's ticket). The routes with
ticket 0 are a command's: `Route::IDLE`, and flowfield members, made `Active` and `complete` (`path.rs` 1395-1400);
a member that was `Stranded` and becomes `Active` again (`path.rs` 1152-1154, `field.rs` 781, `formation.rs` 1257)
keeps `complete`, because `clear_plan` (the one place that clears it) runs only for a route of a job or the
service's own replan (`path.rs` 842, 850, 1022, 1092; `job.rs` 405, 529), never for a member, whose service returns
early (`path.rs` 1148).

| # | Where | What a hand-made file can do | Consequence | Decision |
|---|---|---|---|---|
| 1 | `path/route.rs` `Route::restore` | a `Wanted` route, or an `Active` one that is not complete, with ticket 0 | a job could be made for it and not be told apart from a command's route | **fixed**: Corrupt "a route that waits for a search has no ticket" (`a_route_that_waits_for_a_search_needs_a_ticket`; through `World::restore`: `a_waiting_route_without_a_ticket_is_refused_by_the_world_restore`) |
| 2 | `sf_ai` `save.rs` `Reader::id` | a remembered id of a later generation than its slot (an entity that never was) | every lookup treats it as dead | **fixed** (listed since 13.1d): `SaveBounds::generations` from the new `World::slot_generation`, Corrupt "an entity id from a later generation than its slot"; an older generation (a dead entity) is kept, pinned on a slot whose generation the test raises in the bounds (both in `every_restore_check_refuses_its_value_with_its_message_and_passes_the_bound`) |
| 3 | `sf_game` `runner/save.rs` `prepare_load` | section `I` names the match by an absolute path or one with `..`; `--load` without `--match` read that file | reads any file on the disk as a match | **fixed**: only a relative path of plain names is followed (`saved_match_path`), else "the save names its match by a path outside the assets; give --match" (`a_saved_match_path_outside_the_assets_is_not_followed`, `prepare_load_does_not_follow_a_match_path_outside_the_assets`). A match outside the assets is still written with its absolute path; its load needs `--match` |
| 4 | `sf_game` `save_host.rs`, section `H` | a camera focus that is finite but far off the map | none | kept: `sf_render` `camera.rs` 247-248, `set_focus` clamps the focus to the map |
| 5 | `savefile::write_bytes` | tick, checksum and rules digest of section `I` that are not the world's | refused on load | kept: `savefile.rs` `load` refuses them (`Inconsistent("the tick")`, `Inconsistent("the checksum")`, `OtherMatch("rules or assets")`) |
| 6 | `destruction.rs` rubble, `save.rs` lag | forged or removed rubble born in the last tick shifts the epoch lag the job check allows | a job of another epoch than the service | kept: `path.rs` 569-574, such a job is not read: `Job::run` returns `Replan` on another epoch and the next service plans the route again |
| 7 | `destruction.rs` wreck check | a rubble wreck's `pos` not tied to its anchor | none in the simulation | kept: `destruction.rs` 438-442, `clear_under` uses the anchor for rubble; `pos` is in the checksum and the picture only |
| 8 | `projectiles.rs`, `destruction.rs` (13.1c-1 list, "Restore checks of WP13.1c-1") | the projectile and engagement ids, a projectile's owner, player and heading, a wreck's owner, a turret target | none | kept: ids are looked up and a stale one finds nothing (the owner may be dead by design, `projectiles.rs` 30-31); the player is only the key of a tally entry (`destruction.rs` 411-419 insert any player); the heading is a `Facing`, every byte value of which `turn_toward` handles (`projectiles.rs` 403-405) |
| 9 | `save.rs` `check_kills` | a tally at `u32::MAX` lets any kills column pass | none | kept: the counters saturate (`destruction.rs` 653-663) and are only read for the report (`world.rs` 1420-1422) |
| 10 | `projectiles.rs` `STEP_SLACK` | a straight or arcing shell up to 1/256 cell past the map edge | none | kept: it moves toward its aim point (on the map) from where it is, a reasoned bound (`projectiles.rs` 425-429), not a measured one |
| 11 | `path.rs` (13.1b list) | the wrapping counters (`epoch`, sector epochs, tickets, field clock, `version`, `born`, generations), and the memory of a search in flight not checked against the search its job describes | a job can plan a strange route | kept: the counters reach every value in a real game; the memory is checked for structure (`check_in_flight`, `path.rs` 568-597), so the search stays in its rectangle and ends; its route is a valid route of cells on the map |
| 12 | `harvest.rs` | a harvester's `generation` against its slot | none | kept: `harvest.rs` 864-870, the next pass drops a core whose generation is not its slot's and binds it again; the readers before that check it too (643, 690). Unlike row 2 no fix is needed: the world resets it itself |
| 13 | `harvest`, `production`, `power` (13.1c-2 list) | a harvester without its cell or dock, a harvester in two dock queues, a bay holder or entry not a harvester, `MissingPrerequisite` naming no building, a free item of another kind, the power totals and stores against the structures | the next step judges them as they stand | kept: docks are `Option` ids looked up (`harvest.rs` 761, 1221); the power totals are counted again at the very start of every step from the standing structures (`refresh_power`, `power.rs` 170-199, called first in the step at `world.rs` 1517) |
| 14 | `outcome` (13.1c-3a list) | `begun` against the standing centres, owners of repairs and sales, defeat ticks | the next check decides from what stands | kept: `outcome.rs` 255, the outcome is checked again while not begun or after any change, from the entities |
| 15 | `vision` (13.1c-3b list) | a live slot's stamp against its entity, stamps of free slots, pictures of unknown players | the next pass stamps again | kept: `vision.rs` 895-901, every step's vision pass brings every slot's stamp in line with its entity, in slot order |
| 16 | `production` | a free queue item over the limit at any place, not only the last | looser bound | kept: `production.rs` 906-911, each step advances only the front item of a queue, so a free item at another place only changes the order in which items come out; the length is bounded by the restore check |
| 17 | `sf_ai` (13.1d list) | `thinks`, `last_think`, `sales`, `merge_into` | none | kept: `thinks` is `u64` and only taken modulo the managers (`schedule.rs` 35-36); `last_think` is checked to be before the world's tick (`sf_ai` `save.rs` 508-510) and is only compared with ticks; `sales` is taken whole at the next think (`economy.rs` 351-352); `merge_into` is compared with group ids, a missing one matches none (`army.rs` 693, 785, 896) |
| 18 | sections `O`, `H`, `C`, `U`, `I`, `V` | bit flips and truncation on a world with economy rules and vision (asked by the review of #163 and #173) | none found | **tested**: the sweep below runs on `repair_sell`, `silo` and `vision` |
| 19 | file section `H` | a damaged host state | refused or read back | **tested** apart: a scenario's `H` is empty, so the sweep reaches only its version; the game's host bytes are cut at every byte and flipped at every bit in `every_cut_and_flip_of_the_host_state_is_refused_or_reads_back` (`sf_game`) |

Nothing went to a 13.1h-2.

**The sweep** (`tools/sf_headless/tests/save_fuzz.rs`): real save files of CI scenarios mutated per section (the
world's own sections, each AI's bytes, and the file's sections `I`, `A`, `L`, `H` with the trailer written again):
cut points of a section's body (its length written to match), seeded bit flips (splitmix64, no clock), and two
neighbouring sections' bodies swapped. Each mutant runs on its own thread with a two-minute limit (the hang guard).
It is refused; or it loads and `run::resume` refuses to go on ("stopped"); or it loads and runs 12 ticks with its
AIs, is then saved again, that file loaded and run 12 ticks too, and both runs end on the same checksum and AI
digests ("ran"). A panic, a divergence, a loaded state that cannot be saved or loaded again, or the limit fails the
test. What it does not show: memory use (not measured), and anything past 12 ticks. In every build: `ai_raid` at
tick 61, four cut points and four flips per section, the mutant counts per kind pinned, and
`a_known_bad_world_mutant_is_refused`. Full, ignored (release): `orders`, `destruction`, `repair_sell`, `silo`,
`vision`, `ai_raid` at ticks 61, 197 and 401, every cut point, 64 flips per section.

## WP13.3a: quick save, quick load and autosave

In-game saving without a menu of files. The save format (`SFSG`, its sections and version) and `sf_sim` and `sf_ai` are unchanged; this is
the host (`crates/sf_game/src/quick_save.rs` for the pure parts, `runner/quick_save.rs` for the runner). WP13.3b adds a load list with names and dates and
migration of old files (WP13.3b-1 is the load list, below; migration is 13.3b-2).

* **Where.** The saves folder lies beside the settings file: `<folder of settings.ron>/saves/`, so on Linux
  `$XDG_CONFIG_HOME/staalfront/saves/` (else `~/.config/staalfront/saves/`), on Windows `%APPDATA%\Staalfront\saves\`, on macOS
  `~/Library/Application Support/Staalfront/saves/`; `STAALFRONT_SETTINGS` moves it with the settings file. Files: `quick.sfsg` and `auto1.sfsg` to
  `auto3.sfsg`. Names, the folder and the notice time are `assets/config/menu_look.ron` (`saves`), pinned by
  `the_shipped_names_and_numbers_are_pinned`. With no settings file (the benchmark, the demo, a `--shots` run without `STAALFRONT_SETTINGS`)
  there is no folder and both keys say "No folder for saved games is known".
* **Quick save** (`Action::QuickSave`, default F5, also the pause menu's "Quick save"): `SimHandle::request_save()`, which the sim thread answers
  between two ticks whether the game is held or not and which only reads the world (`save_parts` takes `&self`); the runner writes the file once per
  frame with the same atomic write as `--save-at` (`poll_files`; since WP13.3b-3 the file is built on the render thread and written by the writer thread), names it `quick.sfsg`, prints the usual `save:` line, notes it in the hitch
  log and shows "Game saved" in the notice strip for 3 s (`notice_ms`); a failure shows "Save failed: <reason>". No voice line.
* **Quick load** (`Action::QuickLoad`, default F9; since WP13.3b-1 the pause menu has "Load game" instead of a button): takes the newest file by
  modification time of `quick.sfsg` and the autosaves **of the running match** (`SaveFiles::newest_of`, a folder with such a name is no file;
  see "WP13.3b-1" below) and goes through `Runner::load`, the path of `--load` (so the match and the AI
  level are the file's, and a refused load leaves the running match as it was and says "Load failed: <reason>"). F9 and F5 are free in the shipped
  `input.ron` (F1 debug, F11 fullscreen); a test that rebinds fullscreen to F9 was changed to F8.
* **Autosave.** Every `autosave_minutes` minutes of game time, counted in sim ticks (20 per second, so 6000 ticks at the default of 5) of the
  snapshot the frame shows, never by a wall clock (`Autosave::due`); a held game passes no ticks and so no time. The next one is due one interval after the
  frame that asked, so it is not exact to the tick (the save is of the tick the sim thread has reached when it answers). A rotating set of three: the
  slot with no file, else the one written longest ago, worked out when the file is written (`SaveFiles::next_auto`). The interval counts again from the
  loaded game's tick after a load or a restart. `autosave_minutes` is in `settings.ron` (default 5, `defaults.autosave_minutes`; 0 = off; above 60,
  `saves.autosave_minutes_max`, it is brought down to 60 with a warning at the start, `the_autosave_interval_defaults_to_five_minutes_and_is_range_checked`).
  **No slider in the settings menu**: the settings screen has no page that fits it, so it is the file only.
* **Refused** (a short line on the screen and nothing else): the sandbox and the crowd ("Only a match can be saved and loaded"), a
  `--replay` ("A replay cannot be saved or loaded"), a game the start menu has not started, and no saves folder (`scene_refusal`, for save and
  load alike). With any menu open the keys only say "Close the menu to use the quick keys"; a key that a rebinding waits for is not a quick key
  (`quick_keys_from(.., was_capturing, ..)`: the frame notes before the menu handles its input that a wait was on, because the menu ends the wait
  by taking the key while the frame's action state still shows the old binding; `a_key_taken_by_a_rebinding_is_not_a_quick_key`). Autosave never
  asks in those scenes.
* **After the match result** (decision of the orchestrator, 04-12-2026): once the match has a result (the Victory, Defeat or Draw banner) the autosave
  stops and a quick save, by key or button, is refused with "The match is over, nothing more to save" (`save_refusal` = `scene_refusal` plus the
  result of the snapshot the frame shows; `after_the_match_result_nothing_is_saved_but_a_load_still_works`). A quick load still works: the files are
  from before the end, and loading one is how the player goes back.
* **F5 then F9 before the sim thread has answered.** A quick load while a save asked for is not written yet (`pending_files` is not empty, and
  since WP13.3b-3 also a write in flight) is refused with "A save is still being made" and changes nothing; the player presses it again a moment later (the answer comes between two ticks,
  so it is a frame or two; with the game held it is the same). The alternative, waiting inside the load, would block the render thread on
  the sim thread. `a_quick_load_right_after_a_quick_save_waits_for_the_file`.
* **A scene change with saves waiting.** The sim thread of the game that ends takes the waiting requests with it: they are not written, a line
  on stderr says how many ("N save(s) asked for were not written") and `dropped_files` counts them (`replace_scene` says and clears before the
  fresh scene's empty list goes in; `a_pending_save_at_a_scene_change_is_said_and_dropped`). A quick load and a restart count the autosave from the
  tick of the game they start (`a_quick_load_and_a_restart_count_the_autosave_from_the_new_games_tick`).
* **Determinism.** A save only reads. `saving_does_not_change_the_simulation` (runner level, `m1` and `m1_ai`: autosave every minute plus a quick save, the
  checksum after every tick equal to a game that never saves, and the same command log, compared entry by entry; the runs record commands
  (`--record`) and the human's opening of the `match` scenario is sent into both). A save that adds a command to the sim is caught by the first; one that only steps one more tick is not visible at all (ticks are ticks), which is why the
  mutation of that test is the added command.
* **Frame cost** (before WP13.3b-3, which moved the write to a thread; see "WP13.3b-3" below). The file was written on the render thread, with two `fsync`s (`write_atomic`). Measured on `m1`, release, 4 alternating runs of 490
  frames with and without autosave (`/tmp`, load average about 5.5 on 4 cores): the frame's save calls take 0.000 to 0.02 ms without autosave; with it
  the frame that writes takes 1.1 to 2.8 ms (16 writes, median 1.4 ms), the other frames 0.01 ms. Not measured: a real disk with a slow `fsync`, and the
  whole frame (no GPU here).
* **Not done.** A load list with names and dates, migration of old files (13.3b); a settings-menu row for the interval; a screenshot of the
  "Game saved" line; a quick save is not cleaned up when a game is lost.
* **Tests**: `quick_save/tests.rs` (paths, rotation, newest, schedule), `runner/quick_save_tests.rs` (round trip, newest, refused loads leave the game
  untouched, refusals, menu open, pause entries, autosave interval and rotation, determinism, the order of pending saves, the result,
  the key mapping and the rebinding guard, an unwritable folder), the menu and settings tests named in `menus.md`.

## WP13.3b-1: the load list, F9 within the running match, the slot tie-break

Host only (`sf_game`, one RON file): `sf_sim`, `sf_ai`, the save format, `HOST_VERSION`, `.expected` files and every pinned save are unchanged.
The screen and its rows are in `menus.md` ("The load list"); this is what it does to saving and loading. Design: the WP13.3b memo (list,
migration and writer thread are three parts: **b-1** this one, **b-2** version migration [xhigh], **b-3** moving the file write off the render thread).

* **F9 loads the newest file of the running match** (`SaveFiles::newest_of(name, ai_level)`): the identity in section `I` of the file (the match
  path and the AI level, `Header::identity`) must equal the running game's (`Runner::save_identity`). A file of another match, or of the same
  match at another computer level, is not a candidate however new it is. A file whose header cannot be read (fails its hash, cut short, not
  a save, another format) has no identity and is not a candidate either, so F9 passes over it to an older file of the match; the list shows
  such a file as "damaged" or "older/newer version". When there is no candidate the notice reads **"No saved game of this match; use Load game"**
  (`words.save_none`, which said "No saved game found" before) and nothing changes. A candidate whose world is refused (a changed rules digest,
  a hand-made file with a good header) is still taken and the load is refused with "Load failed: <why>" as before
  (`a_refused_quick_load_leaves_the_running_match_alone_and_says_why`). This is a change for the player: F9 no longer loads another
  match's file; the list does (`f9_takes_only_a_file_of_the_running_match`, `the_list_loads_a_file_of_another_match_than_the_running_one`).
* **Equal modification times** (the file system's clock is coarse, two saves can share one) are broken by the **tick in the header**, then the
  slot. For the next autosave slot (`oldest_slot`): an empty slot first, else the oldest time, and among equal oldest times the **lower tick** (the
  older save), then the lower slot number; the header is read only when two slots tie. For F9's newest (`newest_of`) and the list's order
  (`sort_rows`): the later time, then the **higher tick**, then the quick save, then the autosave slots **by slot index** (their place in `saves.auto_files`, not their file name; WP13.3b-3 gave
  `sort_rows` that rank, before it the list ordered autosaves by name, which is the slot order only while the names ascend), then (list only) the file
  name: the top row of the list is the file F9 takes, also in a full tie (`a_full_tie_puts_the_file_f9_takes_on_top_of_the_list`, which
  fails when `newest_of` takes the last of equal files instead of the first). A file whose header cannot be read counts as tick 0. No format change: the tick is in section `I`
  (`equal_times_are_told_apart_by_the_tick_lower_is_older`, `equal_modification_times_are_broken_by_the_tick_for_both_the_oldest_and_the_newest_slot`,
  `rows_are_sorted_newest_first_by_time_then_tick_then_name`, `files_written_at_the_same_time_are_listed_by_their_tick`,
  `a_full_tie_between_autosaves_follows_the_slot_order_not_the_names`).
* **The list** (`quick_save::read_rows`, `Runner::refresh_saves`, `load_from_list`, `delete_from_list`): every `*.sfsg` of the saves
  folder, its header read once when the list opens; Load is `Runner::load` itself, so it works from the start menu (the pristine scene
  is replaced; no change to `load` was needed) and for any match; a refused load changes nothing. The row statuses come from
  `read_header`'s errors: a `Version` error with a lower number is "older version", a higher one "newer version", any other error, an
  unreadable file or a scenario save "damaged", and a match path of section `I` that is not a plain relative path to an existing file
  under the assets (`saved_match_path`, the rule of `--load`) "match file not found"
  (`a_file_that_cannot_load_shows_why_instead_of_a_load_button`; `the_list_loads_from_the_start_menu_where_no_match_runs`).
  The world and AI format numbers are not shown separately yet: only the container's version, the world's and the AI's come through
  `Version { found, reads }`; since WP13.3b-2 a world format 6 reads (it is migrated on load), see "Migration".
* **A save made just before the match result** loads with the result banner at once. The refusal of a save reads the snapshot the frame shows,
  so a save asked for in the frame before the banner is not refused, and its file holds a match that is already decided; loading it gives a
  first snapshot that has the result (`a_save_made_when_the_match_is_decided_loads_with_the_result_at_once`).
* **Refusals of a load from the list** (review round): a `--replay` ("A replay cannot be saved or loaded", `save_replay`) and a save not written
  yet (`save_busy`), nothing else; the list may load a match over the sandbox and the crowd scene, where F9 refuses
  (`the_list_refuses_a_load_in_a_replay_with_the_menus_own_text`, `the_list_loads_a_match_over_the_sandbox_and_the_crowd_scene`,
  `the_list_refuses_a_load_while_a_save_is_not_written_yet`).
* **Writes while the list is open.** `poll_files` reads the list again on the frame where a write ended and the list is the open screen; Delete of
  a file a write is on its way to (`is_being_written`: a write queued for the writer thread, matched by its path, or an ask the sim thread has not answered yet, matched against the slot `path_of` would give now) is refused (`saves_delete_busy`)
  (`the_open_list_follows_a_write_and_a_file_being_written_cannot_be_deleted`).
* **Cost on the frame thread.** Opening the list reads and hashes every `*.sfsg` in full (`read_header` checks the trailer hash). Measured in
  release (`list_open_cost`, `cargo test --release -p sf_game --lib -- --ignored list_open_cost --nocapture`, 09-12-2026, container, load average
  about 6, **with no recorded commands** (nobody played, so the command log in each file is empty) and **a warm page cache** (the same bytes written and read twenty times in a row, so no read went to the disk)): 20 files of 61,198 bytes (an `m1_ai` match at tick 12,000) open in **1.9 to 2.1 ms** (seven runs), F9's choice among the quick
  save and three autosaves in **0.36 ms**. Under the 8 ms line, so the read stays on the frame thread, once per open, per delete and per
  finished write. It grows with the file size and the number of files (about 0.1 ms per 61 KB file here); a much larger world or hundreds of
  files would need the read moved off the frame thread or only the header read from the front of the file, which the trailer hash rules out
  without a format change.
* **Date and time on the list are UTC** (the standard library knows no time zone; no dependency was added). Deviation from the brief's "local".
  `check_save_list` requires the word "UTC" in `words.saves_when`, so a RON edit cannot drop it silently.
* **Not done in b-1.** Version migration (b-2), the writer thread for the file write (b-3, done, below), typed save names, paging of a long list, a
  picture of the start menu with its seventh button, local time.

## WP13.3b-3: the save writer thread

Point 1 of #188 ("the file is written on the render thread"). `sf_game` only: no change to `sf_sim`, `sf_ai`, the save format,
`HOST_VERSION` or a pinned file.

* **What moved.** Only the file write (`write_atomic`: temporary file, `fsync`, rename, `fsync` of the folder). The bytes are still built on
  the render thread (`Runner::encode_save`: identity, host state, `savefile::write_bytes`), and so is the choice of the file, on the frame
  where the sim thread's answer is taken (`poll_files` -> `queue_file`, `poll_save` for `--save-at`). `runner/writer.rs`: `SaveWriter` owns
  one thread (`sf-save-writer`, made at the first job, so a runner that never saves has none), a channel of jobs (`Meta` + bytes) and a channel
  of results (`Written`). `poll_writes` takes the results once per frame into `Runner::landed`; `poll_files` tells the quick save and
  autosave ones (the same words as before: "Game saved", "Autosave saved", "Save failed: cannot write ..."), `poll_save` the `--save-at` ones
  (console line, hitch log; `poll_save` still returns the end of the write, so a `--save-at` result comes a frame or more after the answer). The
  `file` figure of `SaveDone` and of the hitch log is now the time from the start of the build to the end of the write, mostly the thread's.
* **A write in flight is "a save is being made".** `Runner::save_being_made` = an ask the sim thread has not answered, or a write the thread
  has not ended. Quick load (F9) and the list's Load refuse with "A save is still being made" (`save_busy`) while it is true, and Delete of a
  file with a write on its way is refused (`saves_delete_busy`). Decision for the **second save in flight: it is queued**, not refused.
  The thread writes in the order of the queue, so two quick saves end with the later one in `quick.sfsg`, and every autosave the player
  or the timer asked for is kept. The queue follows the order in which the saves were asked for: a save the sim thread has answered waits behind an
  earlier one it has not (WP13.3c, `an_answered_save_does_not_pass_an_earlier_one_that_waits`). An autosave takes the slot with the oldest file **among the slots with no write in flight**
  (`SaveFiles::path_avoiding`: a slot with a job in flight counts as written after every file there is; with all slots busy the choice is
  `path_of`'s and the writes follow each other, `an_autosave_with_every_slot_busy_takes_the_plain_choice`). Without that, two autosaves queued together would both see the same oldest file and
  choose the same slot (`a_second_save_in_flight_is_queued_and_an_autosave_takes_another_slot`, `an_autosave_avoids_the_slots_of_writes_in_flight`).
  The timer's autosave is not held back by a write in flight.
* **Joins.** `Runner::finish_writes` closes the job channel, lets the thread write what was queued, joins it, and tells every result
  as above (`SaveWriter::finish`). It runs at the start of `replace_scene` (restart, load, the start menu's new game), in `on_exit`, and
  `SaveWriter`'s `Drop` joins as well, so a runner that ends any other way leaves no file half written. A save asked of the sim thread and not
  answered when the game ends is still dropped and counted as before (`dropped_files`); only what was already built is written. The
  thread is made again by the next job.
* **Failure.** A write that fails (no folder, a full disk) comes back as `cannot write <path>: <io error>`, shown as "Save failed: ...", counted
  nowhere as saved. A thread that has died (a panic in the write) is noticed by `poll` (`JoinHandle::is_finished`): every job it had not
  answered is told as `cannot write <path>: the save writer thread stopped`, nothing stays "in flight" (so "A save is still being made" does not
  stick), and the next job makes a new thread; a job sent to a dead thread comes back from `submit` the same way
  (`a_dead_writer_thread_reports_the_lost_saves_and_the_next_save_works`).
* **Tests** (`runner/writer_tests.rs`; a gate holds the writer, the hook `before_join` opens it when the runner begins to wait for the
  thread, so no test sleeps on the clock): `the_file_is_written_off_the_render_thread` (the writing thread is not the test's and is
  named), `a_load_is_refused_while_a_write_is_in_flight_and_works_after` (also the list's Load and Delete), `a_second_save_in_flight_is_queued_and_an_autosave_takes_another_slot`,
  `a_scene_change_waits_for_the_write`, `the_end_of_the_runner_waits_for_the_write` (drop), `a_failed_write_reports_its_error`,
  `a_save_at_into_a_missing_folder_reports_the_write_error`, `the_list_shows_a_new_file_only_after_the_write_lands`,
  `a_dead_writer_thread_reports_the_lost_saves_and_the_next_save_works`. `on_exit` itself needs a window context and is not run by a test; a
  source check pins that it calls `finish_writes` (`on_exit_finishes_the_writes`).
* **Not measured.** The cost of a frame is not measured again: the render thread no longer does the two `fsync`s and the file write, and
  still builds the bytes. No before/after timing was taken in this WP, so nothing here says how much a frame gains; that needs the laptop
  (a slow `fsync` is where it would show), the container cannot show it.

## The test world

WP13.1a's tests build their own world (no CI scenario saved then): a 64x48 open map with five wanderers, four
units (two with a turret) on move, guard and queued orders, a legacy structure and a 2x2 structure,
three deaths with a slot reused, and pending commands of every variant from three players, one with
a sender's sequence number. WP13.1b adds a walled 96x64 map with the smallest path budget (512): twelve foot soldiers in one
group order (a flowfield and a formation), six trucks that turn in arcs on their own routes, three
structures placed one at a time and one taken away (`save/path_tests.rs`). WP13.1e-1 runs every CI
scenario through the save file ("The save file").

## WP13.2: the exact replay of a save file or a record (13.2a)

`sf_game --match --replay FILE` plays a game from its start with the commands it was played with, tick for tick, and says whether this build
plays it to the end the file says. 13.2a had no UI; the keys, the speeds and the line on the screen are 13.2b ("WP13.2b" below), the menu entry is 13.2c. `sf_sim`, `sf_ai`, the save format
and every `.expected` are untouched.

* **The file.** A save file is the player's replay: `--replay` looks at the first four bytes, `SFSG` is a save file, anything else is read as a
  `--record` file (a scenario). The flag needs `--match` as before (the parser drops it otherwise); a save file gives the match file and the
  AI level (`prepare_replay`, the same `take_identity` as `--load`; a `--match NAME` or `--ai LEVEL` that is given must be the file's).
  Reading takes the container checks of a load, the identity (kind, match, AI level, seed, map size, speed, local player), the rules digest
  against the fresh world's, the formats, the log and the host version, but restores nothing (`savefile::read_log`; the world and AI sections
  are passed over by their length). A file that is of another game, of other rules or assets, damaged, cut, of a scenario or not there is
  refused with the reason before the runner is built, so before a tick runs (`a_replay_of_other_rules_or_another_match_is_refused`). Where
  a replay can be started while a game runs (the menu, 13.2c) the running game has to stay as a refused load leaves it; nothing of that is built here.
* **The feed.** `SimConfig::feed: Option<Feed>` (`log`, `end`, `expect`). The sim thread schedules, at the top of `step_once`, before any
  think, every entry of the log whose `arrived` is at most the ticks the world has run, in log order, for its `effective` tick: the moment and the
  order in which the commands were handed to the world the first time, as `sf_headless::run::replay_log` does. It is `exact`: an entry for a tick
  that has run is refused, not moved to the next. The match starts as a new one (`match_start`: the starting objects, one tick) **without
  AIs**: their commands are in the log. The thread drops the AIs it is given when it has a feed (`a_replay_runs_no_ai_and_takes_no_command`).
* **No input.** With a feed `Msg::Command` is dropped and counted (`SimCounters::refused_in_replay`), and a save is refused as outside a match.
  The render thread does not send the record's commands any more: `feed_replay` is gone, and the old replay's "a tick ahead of the snapshot" with it.
* **The hold.** The thread runs no tick once the world has run `end` ticks, whatever else arrives (a release of the pause hold, `advance`,
  a command). It goes on answering messages and publishes nothing new (`a_replay_holds_at_its_end`).
* **The proof.** `end` is the save's tick and `expect` the save's `Header::checksum`, which is `World::checksum` at the save point, that is
  after the step of tick `end` **and after the arrivals of that tick** (a command that came at `end` waits in the queue, which the checksum
  includes). So the thread feeds the rest of the log once more after the last step and compares **then**, not the step report's checksum
  (`the_verdict_compares_at_the_save_point_not_the_last_step`). `SimHandle::replay_verdict()` is `None` while the replay plays, then `Proven`,
  `Diverged { expected, got }` or `Unverified` (a record: no checksum). A command the world refuses (for a tick that has run) is a `Diverged` at once,
  with `got` the checksum at that moment (and `expected` 0 for a file that stores none); the first divergence stays. The runner says the verdict once, on
  stdout (stderr for a divergence) and in the hitch log (`poll_replay`).
  A replay at its start tick (a save at tick 1) is judged before any tick (`a_replay_of_a_save_at_the_first_tick_is_judged_at_the_start`).
* **What one end checksum can say.** That the end differs, not where. It does not see a change that leaves the world at the saved tick the same
  (`a_changed_log_is_diverged_not_proven` uses changes with a lasting effect). A checksum every N ticks in the file would find the place; that is a
  format change and not done here.
* **A record** is converted (`record::feed`: `arrived`, `tick`, `player`, the command) and goes through the same feed, with `end` = its tick count
  and no checksum: `--replay play.ron` is now tick-exact (`a_record_replays_tick_exact_through_the_game`,
  `a_record_replays_tick_exact_on_the_sim_thread`), and holds where the record ends. It was not before (`hitch_log.md`).
* **A loaded game's log** is the full log since tick 0 (`spawn_restored`), so the file of a game that was saved, loaded, played on and saved again replays from the
  start (`the_log_of_a_loaded_and_continued_game_replays_from_tick_zero`). The game that was loaded is not needed.
* **Old formats** are refused as a load refuses them (container, host, world and AI format versions); a replay needs sections `I` and `L` only,
  but one refusal rule is easier to pin, and 13.3b may relax it. A change of `sf_sim` code that leaves the rules data the same is not in the
  digest; the end checksum is what catches it.
* **Tests.** `crates/sf_game/tests/replay_exact.rs` (sim thread: proof at every tick, the save point, no AI and no command, a changed or refused log, a
  loaded and continued game, the hold, the first tick), `runner/replay_tests.rs` (through the runner: a save file and a record, a diverging file, the
  refusals), `tests/record_replay.rs`, `tools/sf_headless/tests/save_game.rs` (`read_log` gives what `load` gives; sampled cuts and flips refused, see `swept`). No save
  file and no checksum of a match is committed: every test makes its file (a change of the save format must not break them).
* **Mutations tried and caught** (each on the sim thread's feed or the reader, one at a time): feed with `arrived < tick` (five of the seven
  `replay_exact` tests fail), scheduling at `arrived` instead of `effective` (four), no final feed before the verdict (only
  `the_verdict_compares_at_the_save_point_not_the_last_step`: no other test has a command arrive at the save tick), AIs kept in a replay and
  `Msg::Command` let through (`a_replay_runs_no_ai_and_takes_no_command`), a verdict that is always `Proven` and a refusal that says nothing
  (`a_changed_log_is_diverged_not_proven`), no hold (`a_replay_holds_at_its_end`), the digest check left out of `read_log` (the refusal test of the runner
  and `read_log_refuses_what_a_load_refuses_before_it_restores`), the host section not read, the runner dropping the feed (all three runner replays), a
  record converted with `tick` as `arrived` (`a_record_replays_tick_exact_on_the_sim_thread`). **Not caught, by design:** the feed placed after the
  thinks instead of before: a replay has no AI, so the order cannot show; the AIs are kept out instead.
* **Not done (13.2b and 13.2c: see below).** What 13.2b and 13.2c did is in "WP13.2b" and "WP13.2c"; still open: no rewind.

### WP13.2b: speeds, step, jump, the line on the screen, blocked input, the fog choice

`sf_game --match --replay FILE` can be watched now: keys for speed, hold, step, jump, restart and the fog, a line and the verdict on the screen, no
play input. Keys and words: `docs/rules/menus.md` "Watching a replay". `sf_sim`, `sf_ai`, the save format and every `.expected` are untouched; no
`.sfsg` is committed.

* **Speeds on the sim thread.** `Speed { Half, One, Two, Four, Eight, Max }`, `SimHandle::set_speed`. The thread reads its `period` at every pass
  (`Speed::period(base)`: 2x, 1x, 1/2, 1/4, 1/8 of the base tick; Max has no clock). A change sets `due = now` (an `interrupt`, also when it arrives during a pass): no tick is owed and none
  waits for the old speed's time (`a_speed_change_owes_no_ticks`). Max runs ticks for 12 ms (`MAX_PASS_BUDGET`), hears messages between ticks and
  publishes one snapshot per pass. The speeds change **how often** `step_once` is called and nothing else: the checksum after every tick is the
  game's at every speed and while the speed changes all the time (`every_speed_has_the_checksums_of_normal_speed`).
* **The picture.** `Pace` carries the period of the pass that made it; `interpolation_alpha(now, &Pace)` uses it, and the delay is
  `min(INTERP_DELAY, period * 3 / 5)`, so at 4x and 8x the picture still interpolates between two real ticks
  (`the_period_of_each_speed`, `the_picture_interpolates_at_every_speed`: 100/50/25/12.5/6.25 ms, Max 12 ms; delays 30/30/15/7.5 ms).
* **Only a replay.** `SimConfig::speed_control` is set by the runner for `--replay` alone; without it every viewer message is ignored
  (`a_normal_match_ignores_speed_messages`: speed Max, hold, step, jump and watch sent to a match change neither the ticks nor the period).
* **Two holds.** The pause menu's `paused` and the viewer's `viewer_hold` are separate; the thread runs only when neither holds it and the replay
  is not at its end. `StepHeld(n)` steps exactly n ticks, publishing after each, and stays held; it is ignored when the viewer does not hold,
  when the pause menu does, and at the end (`a_held_replay_steps_exactly_the_ticks_asked`).
* **Jump.** `SimHandle::run_to(tick)` runs the replay forward at Max, in chunks of 12 ms (a message is heard between them), through the same
  `step_once` (feed included). It records no effects for the ticks it skips and drops what was queued before it (`fx_quiet`, `FxQueue::clear`),
  is clipped at the end of the feed, an empty jump (a tick that has run) ends at once, `SimHandle::jumps_done()` counts the ends. The pause menu's
  hold stops a jump; the viewer's does not. The runner resets the announcer and the fight sounds when it ends
  (`a_jump_lands_on_the_tick_with_the_same_checksum_and_no_stale_effects`: the saved game on its own checksums, a fight with 54 effects by tick 150 stepped and 0 jumped over,
  45 stale events dropped). **Restart** builds the replay again through the load path (`the_replay_keys_drive_the_sim_thread`); no rewind.
* **Blocked input.** In a replay `handle_play_before_selection` and `handle_play_after_selection` (the sidebar, repair/sell, building, production, orders)
  return at once, the sidebar, credits and production lines are not drawn, and the announcer is quiet above 2x and in a jump. The five handlers now
  take a `Keys` (the input and the action state of a frame), which a test can build without a window.
* **The fog.** `Msg::Watch(Option<PlayerId>)` sets the player whose fog the snapshots carry; `None` shows the whole map (no fog, the snapshot as
  of a world without vision rules). The snapshot says whom it carries (`watching()`), and the runner forgets the fog it applied and the structures it
  remembers when that changes. A replay held on one tick publishes the same tick again for a change of fog, so `pull_snapshot` also compares
  `watching()` (`the_fog_follows_the_watched_player_and_none_shows_all`: bitsets equal to the world's for each player; `the_replay_keys_drive_the_sim_thread`:
  the runner follows while held). **Not tested:** the terrain and minimap upload itself (needs the renderer), and no picture shows another view: a screenshot run presses no key.
* **Nits of the review of 13.2a:** `--replay` with `--shots-tick` past the end is refused at startup
  (`a_shots_tick_past_the_end_of_a_replay_is_refused`); `read_log` doc and `LOAD_WITH_REPLAY` reworded; `read_log_refuses_every_cut_and_flip` is
  `read_log_refuses_sampled_cuts_and_flips` (it samples, see `swept`).
* **Mutations** (one at a time, the test that failed): a Max pass or a jump that calls `world.step()` instead of `step_once` (`every_speed_...`, `a_jump_lands_...`);
  no `interrupt` on a speed change (`a_speed_change_owes_no_ticks`: the next tick took 448 ms); 1/2x and 2x swapped (`the_period_of_each_speed`); a fixed
  30 ms picture delay (`the_picture_interpolates_at_every_speed`); `StepHeld` one tick too many (`a_held_replay_...`: 14 for 13); effects recorded in a jump (54 for 0) and the queue not cleared
  at its start (45 stale); `speed_control` ignored for `Speed` (`a_normal_match_ignores_speed_messages`); the viewer's hold stored in `paused`
  (`closing_the_pause_menu_...`); the gate removed from either handler function (`no_order_build_or_production_leaves_a_replay`, two different
  assertions); `Watch` not applied (`the_fog_follows_...`); `pull_snapshot` comparing the tick only (`the_replay_keys_drive_...`); the announcer limit moved to 8x
  (`the_announcer_is_quiet_...`, `the_rules_of_the_viewer_are_pinned`); the `--shots-tick` check off (`a_shots_tick_past_...`).
  Review round, one at a time, the test that failed: the clash check without `same_context` in the load, and in `rebind`
  (`the_replay_keys_do_not_clash_with_the_keys_of_the_game`); `options.replay` not cleared for a new match, and the fast path of `begin` without the replay check
  (`a_restart_keeps_the_replay_and_a_new_match_is_a_normal_one`, `a_pristine_replay_session_still_builds_a_new_match_anew`); `ticks_shown` not reset in `replace_scene`
  (the same restart test); `deaths_for_feed` handing the deaths over on a view-only snapshot (`a_view_switch_on_a_held_tick_feeds_no_deaths_again`; a call that skips the
  function is not caught, see above); `announcer_runs` without `!quiet` (`the_announcer_runs_only_when_a_match_is_not_quiet`); the `watching` clause out of
  `announcer_quiet` (`the_announcer_is_quiet_for_the_view_of_another_player`); in `poll_jump` no `fx_sound.reset()`, no `reset_announcer()`, no reset on leaving quiet (each:
  `a_jump_and_the_return_from_quiet_reset_the_sounds_and_the_announcer`); the gate out of `handle_play_before_selection` (`the_production_key_does_nothing_in_a_replay` and
  `no_order_build_or_production_leaves_a_replay`); the strip width not following the text (`the_verdict_strip_fits_its_text`); `wait_until` not returning on a pending
  change (`a_speed_change_owes_no_ticks`). **Equivalent, not tested:** the `speed_control &&` that `Msg::StepHeld` had before the review is removed, since `viewer_hold`
  can only be set with `speed_control`; no test can tell the two apart. **"Log length stays 0"** of the memo: the replay thread has no log that can be read, so
  the test asserts what would break it, `refused_in_replay == 0` (a command sent from a replay is counted there).
* **Review round of the PR (same WP).**
  * *Keys.* The replay keys are their own context for the clash check (`Action::same_context`): a game action on Space, Tab, Home, End, Page Down, `.`, `-`, `=`
    or a numpad plus or minus survives loading `settings.ron`, and replay keys still work in a replay (`the_replay_keys_do_not_clash_with_the_keys_of_the_game`).
* **Second review round of the PR (same WP).**
  * *Keys.* The exemption was too wide: only a game action a replay skips (`Action::skipped_in_replay`: the four orders, BuildCycle, the three production
    keys, RallySet) may share a key with a replay action; the camera, toggles, groups, selection and the rest clash (`only_skipped_game_actions_share_a_key_with_the_replay_keys`,
    `the_replay_keys_do_not_clash_with_the_keys_of_the_game`: CameraPanLeft on Tab and ReplayStep on W are refused).
  * *Pinned:* Tab forgets the old view's ghosts and fog (`a_view_switch_forgets_the_ghosts_and_the_fog_of_the_old_view`); Home after a step and a jump
    replays to `Proven` with the game's checksums (`a_restart_after_a_step_and_a_jump_replays_to_proven`).
  * *Same tick, other view.* `pull_snapshot` takes a snapshot of the tick the picture has already as a change of view only: the deaths are not handed to the
    animations again (`deaths_for_feed`, `the_view_switch_...`). **Limit of the test:** the pure function is pinned; the runner test shows that no tick ran and
    that nothing was fed, but `m1_ai` has no death at a tick that can be held, so no run of it shows a death animation that would have started twice.
  * *Restart and new games.* A restart is still a replay; a match started from the menus of a replay session is a game that is played
    (`a_restart_keeps_the_replay_and_a_new_match_is_a_normal_one`, `a_pristine_replay_session_still_builds_a_new_match_anew`).
  * *Announcer.* In a replay it speaks only while the watched player is the file's local player, at 2x or slower, not in a jump (`announcer_quiet`).
  * *Found by the wider margin of the timing test:* a speed change that arrived while a pass ran was handled between two ticks, but the wait for the next tick
    (`wait_until(due)`) still ran to the old period (8.5 s at 1/2x on a 4 s base; the old test only changed the speed while the thread was waiting).
    `wait_until` now returns at once when a change is pending (`a_speed_change_owes_no_ticks`). No sim rule is touched: only when the thread wakes.
  * *Timing tests* no longer count ticks in a short wall-clock window: `a_speed_change_owes_no_ticks` uses a 4 s base (the old tick is 8 s away, the limit 6 s)
    and bounds a burst by three times the ticks that fit; `a_normal_match_ignores_speed_messages` waits for ticks and bounds them by 400 (Max is thousands a
    second); the held test waits for the first picture before it asserts that nothing runs.
  * *Tunables.* The sizes of the strips (in `hud.ron`, `notice`, since WP11.17m-2) and the speed up to which the announcer speaks (`announcer_max_speed`) is in the
    `replay` block of `menu_look.ron`, checked at load and pinned. **Kept in code as engine constants** (they follow the clock and the display, not a look):
    `MAX_PASS_BUDGET` 12 ms (one picture per pass at about the display rate; the thread hears a message between ticks), the picture delay of 3/5 of the period (the
    picture shows a moment three fifths of a tick back, so that it lies between two real ticks at the fast speeds), and the speed factors 2, 1, 1/2, 1/4, 1/8
    (they are the names of the speeds: `Speed::period`, pinned by `the_period_of_each_speed`).
  * *`late_publishes` and the delay.* A snapshot is late when it comes after `interp_delay(period)`, not after the 30 ms of 1x. For a period under 50 ms (2x and faster) the delay is
    scaled (30 ms at 1x, 15, 7.5 and 3.75 ms at 2x, 4x and 8x), so `late_publishes` (`debug_ui.rs`, `bench.rs` summary) counts against the scaled delay in a replay at 2x and faster. A bench
    or a normal game runs at 1x and reads as before.
  * *Verdict strip.* The strip is as wide as the sentence needs (`verdict_fit`); the diverged sentence is 65 characters at 22 px and no longer runs out of
    the 520 px strip (`docs/screenshots/wp13.2b/replay_verdict_diverged_t01200.png`, made with a file whose stored checksum was flipped by the ignored test
    `write_a_diverged_file_for_the_screenshot`, shot with `--shots-zooms 0.45` so that no F1 panel covers the strip).
* **Measured** (release, `measure_replay_speeds`, `--ignored`, a 4-core machine on which other builds ran: load average about 11 a few minutes before; the real
  display rate is for the laptop benchmarks, PLAN §13). Ticks the sim thread ran in 5 s on the game's own 50 ms clock: `m1_ai` replay of a 40,000-tick save
  (no AI thinks in a replay): 1x 20 ticks/s, 8x 160 ticks/s, Max **at least 7,996 ticks/s** (the file ended: all 40,000 ticks in under 5 s, so this is a lower bound);
  the crowd scene (5,000 units, no commands): 1x 20, 8x 160, Max **730 ticks/s** (36 times 1x). 8x is exact on both, so the clock keeps its speed.
* **Pictures** (`docs/screenshots/wp13.2b/`; `sf_game --match --replay FILE --shots DIR --shots-tick N`, release, lavapipe, Xvfb 1280x800; FILE is
  `--match m1_ai --save-at 1200`): `replay_line_playing_t00656.png` (tick 656: "REPLAY 1x (1.0x) · 0:32 / 1:00 · tick 656 · view: player 0" under the top bar, no sidebar and no credits),
  `replay_verdict_proven_t01200.png` (tick 1200, the end: "REPLAY ended · 1:00 / 1:00 · tick 1200" and "Replay complete" in green). Not photographed: the
  whole-map view, the held/jumping lines and the fast speeds (no key can be pressed in a screenshot run; the line text is pinned by `the_replay_line_shows_mode_speed_and_tick`).
* **Not done.** The announcer gate in the render and the picture of the fog are not driven by a test (they need the window; screenshots only);
  rewind; a speed above the machine's: at Max the number shown is what the machine does.

### WP13.2c: the last match as a replay, and the menu entries
* **What it does.** The first frame whose snapshot shows a match result (`Runner::poll_last_match`, once per frame after `poll_files`) asks one save of the
  match (`Kind::Last`, `request_file`) and the writer thread (13.3b-3) writes it to `saves/last_match.sfsg` (the name is `saves.last_file` of `menu_look.ron`,
  checked as a plain name that differs from the quick and auto files and is named on the list as `LastMatch`). It is an ordinary save file taken at the save
  point after the result showed; the log in it is the whole game, so `--replay` plays it from tick 0 to that tick and proves it
  (`the_last_match_replays_to_proven`: verdict `Proven`, the checksum after every tick equal to the game that wrote it).
* **Once.** `Runner::last_match_asked` is set at the first frame with a result, whatever comes of the ask (a scene with no folder, a write that fails), and belongs to the
  scene (`replace_scene` takes it from the fresh runner: a restart or a new match has its own result). A game **loaded** already decided (the last match's file
  through `--load`/`Runner::load`) starts with it set, from the first snapshot (`snap.match_result()` at build), so loading it writes nothing. The tests
  `the_result_writes_the_last_match_once` and `the_last_match_replays_to_proven` pin both.
* **Where it is not written.** Not in a replay (`self.replay.is_some()`), not in the sandbox or the crowd scene (`save_identity` is `None`), not without a saves folder.
  It does not go through `save_refusal`: that refusal (the match is over) still stops F5, the pause menu's Quick save and the autosave
  (`the_result_writes_the_last_match_once` asserts `save_over` for F5 after the file is there).
* **Words.** A good write says nothing on the screen (no "Game saved" over the banner; the console line and the hitch note are as for any save); a failed one says
  "Save failed: <why>" (`a_failed_last_match_write_says_save_failed`).
* **Not for quick load.** `SaveFiles::newest_of` (what F9 takes) looks at the quick save and the autosave slots only, so it never names `last_match.sfsg`, however new
  it is and whatever match it holds (`quick_load_never_picks_the_last_match`: newer than the quick save, and alone in the folder). The load list shows it as "Last match"
  with "replay only" where Load would be, and a Load asked for anyway is refused in the menu's words (`load_replay_only`) with the list left open
  (`the_list_marks_the_last_match_replay_only_and_refuses_load`); Delete works and tells the start menu.
* **Watch.** `Runner::watch(path)` is `Runner::load(path)` for a replay: the options say `--replay path` (match and AI level the file's, `prepare_replay`), the new scene is
  built first (`Runner::build`, no AIs, the feed on its sim thread), and only then does it replace the running scene. A refusal (another rules digest, a damaged or
  cut file, another version, a file that is not a match) leaves the running game or the start menu untouched, keeps the menu open and says
  "Cannot watch: <why>" (`watch_failed`, with the reason of `savefile::read_log`; `a_refused_replay_from_the_menu_leaves_the_start_menu_open`). It works over a running game and from the start menu
  (the pristine scene is replaced, as a load does) and after a replay. A match started from the menus afterwards is a game again.
* **Pictures** (`docs/screenshots/wp13.2c/`, written by `menu_screenshot` with `SF_SAVE_SHOTS`; the menu drawn over a plain background as the HUD draws it, not the game):
  `start_menu_no_last_match.png` ("Watch last game" greyed out), `start_menu_last_match.png` (the same entry live), `saves_list_ui_only.png` (the list: Quick save and Autosave 2
  with Load, Watch from start and Delete; Last match with "replay only", Watch from start and Delete; a row of an older version, a damaged one and one whose match file is missing with a status and
  Delete). The list has its own width, `saves.list.width_px` (900, clamped to the window), because five columns ran into each other at the panel's 760 (seen in the first picture);
  `panel.width_px` stays 760 for every other screen. Every row has the same five columns: a row without Watch (or one asking "Delete?") has an empty place, so the columns line up (`every_row_of_the_list_has_the_same_five_columns`). **Not checked:** the game itself (a real window with a finished match, a click on the entry): the runner tests call the runner's own
  functions (`apply_to_game`, `poll_last_match`, `poll_files`) by hand, no window opened.
* **Mutations** (each reverted, the named tests fail): the ask at every frame with a result (`the_result_writes_the_last_match_once`,
  `no_last_match_without_a_result_a_match_or_a_folder`), the ask in a replay (`the_last_match_replays_to_proven`), the last file in `newest_of`
  (`quick_load_never_picks_the_last_match`), a game loaded decided that asks again (`the_last_match_replays_to_proven`), Load on the last row
  (`the_list_marks_the_last_match_replay_only_and_refuses_load`), no refusal of Load in the runner (same test), "Watch last game" never greyed
  (`watch_last_game_is_greyed_out_without_a_file`), a refused watch that closes the menu (`a_refused_replay_from_the_menu_leaves_the_start_menu_open`).
* **Mutations of the follow-up** (each reverted, the named test fails): `poll_saving` not called in `render` (`the_frame_writes_the_last_match`), no `refresh_last_match` in `set_settings` or in the Paused/MainMenu outcome (`the_start_menu_learns_about_the_last_match_by_the_games_own_paths`, each alone), the load flag for any replay, `options.replay` not cleared in `load`, or `from_menu` not carried over a restart (`a_load_after_a_watch_leaves_the_replay`, each alone), `options.load` kept in `watch` (`watching_from_a_loaded_game_plays_the_replay`), no `settle_last_match` (`a_restart_right_after_the_ask_still_writes_the_last_match`), no `save_identity` check (`no_last_match_in_a_scene_without_an_identity`), no empty place in a row (`every_row_of_the_list_has_the_same_five_columns`).
* **Follow-up after review.** (1) A Load from the list leaves a replay that was started from a menu (`Replay.from_menu`; `a_load_after_a_watch_leaves_the_replay`); a replay from the command line still returns the load flag. Watching from a loaded game plays the replay (`options.load = None`; `watching_from_a_loaded_game_plays_the_replay`).
  (2) The frame's four save polls are one function, `Runner::poll_saving`, and a test drives it and checks `render` calls it (`the_frame_writes_the_last_match`); `refresh_last_match` in `set_settings` and in the Paused/MainMenu outcome is pinned by `the_start_menu_learns_about_the_last_match_by_the_games_own_paths`.
  (3) `no_last_match_in_a_scene_without_an_identity` pins `save_identity.is_some()`; the refusal test also covers another container version and other rules (digest flipped and rehashed) and checks the notice names the file, not the path.
  (4) A format-6 world now reads Ok (migrated in 13.3b-2) and can be watched: `a_world_format_6_save_can_be_watched` (since WP13.1g only in a file of host version 3). (5) A scene change right after the ask waits for the ask and queues the job (`settle_last_match`, up to 2 s; `a_restart_right_after_the_ask_still_writes_the_last_match`).
* **Still open.** Rewind (not part of 13.2). The last match is one file: a second match overwrites it (a history of replays is not built). A file older than format 6
  or of host version 2 shows "older version" on the list and has Delete only (no Watch); "Watch last game" stays enabled for a host-2 `last_match.sfsg` and says why when clicked; a format-6 world in a host-3 file is migrated and reads Ok with Watch (format 7 is the world's, 6 is the last the migration reads); a file that passes the header but fails at the replay (rules changed) is refused when Watch is clicked.
* **Nits of the review of #200.** The loops in the writer's unit test have a deadline that panics with a message (`writer.rs`); `finish_save_at` waits only for `--save-at`
  results (a quick-save result in `landed` no longer spins it); the all-slots-busy sentence of "WP13.3b-3" is said once.

## WP9.4b-1: the income bonus

The income bonus (`World::with_income_bonus`, `economy.md` "The income bonus") is a **rule**: a host
rebuilds it from the match, like the price, and it is not saved. It is classified so in
`harvest/save.rs` (`Storage.income` is destructured in `write_rules` and ignored in `save` with the
other rules). It enters the rules digest and the section-`V` checksum **only when the list is not empty**,
so no world without it moved: pinned by literals in `a_world_without_the_bonus_hashes_as_before`. The
credits it adds are in the stores (saved in section `H`; `V` is vision in the file and storage only in the
checksum) and need no extra state, so no section and no format
bump (format stays 7). A save made with a bonus restores only onto a world built with the same bonus:
another permille, another player or none is `SaveError::Rules`
(`a_save_in_the_middle_of_an_unload_restores_to_the_same_run`). Section `I` names the AI level (or the
profile files).

**Checked in WP9.4b-2 (15-12-2026).** A host rebuilds the bonus from the level without a new field. In the game
the match is built at the level of the identity (`--load` takes the level from the file, `match_fresh` puts its profile on the seats,
`matchplay::configure` gives the bonus); a save of another level is refused by the identity, and, as a second line, by the rules digest,
which holds the bonus. In `sf_headless` a scenario made from a record carries `game.ai_level` (a field of the record, absent for
no level), which `load_game` puts on the seats, and the `savefile` write, `load`, `replay_log` and `resume` round trip is
`tools/sf_headless/tests/ai_bonus.rs` `a_game_at_the_unfair_level_saves_loads_replays_and_resumes`, with both refusals (a save with
the bonus onto a world without it and the other way round). The format stays 7. `sf_game --replay RECORD` takes the level from
`game.ai_level` of the record and refuses a contradicting `--ai`.

## WP11.14d: props (format 8)

Section `p` holds the state of `Props` (`crates/sf_sim/src/props.rs`, `props/save.rs`, `docs/rules/props.md`): per prop, in the order of the props
file, `hp` `u32`, the fall direction `u8` (255 standing) and the tick it fell `u64`; the number of props in front. Empty in a world without props.
It is the last section, so the step 7 -> 8 appends it empty.

* **Rules, not saved.** The kinds, the infantry classes and every placement are rules: in the rules digest, **only when the world has props** (the bytes
  `props` and `PropRules::digest`), so a world without props has the digest of format 7. A save of a world with props restores only onto a fresh world
  made from the same props file and `prop_defs.ron` (`Rules` otherwise: another placement order, another crush number, no props).
* **Derived, rebuilt.** The cell index (from the placements), the props that ever took damage (`touched`: those whose hit points are not their kind's;
  a hurt prop always has fewer, a prop at zero fell), and the **marks in the occupancy grid**: `rebuild_occupancy` makes a new grid, and
  `Props::mark_occupancy` (the same function `World::with_props` uses) gives it the prop layer from the restored state: a standing prop keeps its blocks and
  crush rule, a fallen one marks nothing. The route planner's graphs are rebuilt from that grid with the others.
* **Scratch and reports, not saved.** `hurt` and `crushed` (taken in `reap`, empty between ticks) and the `PropReport` of the last tick (not hashed; empty in
  a restored world, like the other reports). Every field of `Props` is named in `Props::save` (destructured without `..`).
* **The epoch.** Each prop that falls refreshes its cells in the death stage, which moves the path service's epoch once. A path job saved after that tick is
  therefore behind the service by the structures destroyed **plus the props that fell** in the last tick (`Props::fell_in`, the count of props with
  `fell_at` = last tick), the same law as in "Restore checks of WP13.1b". Because section `p` is the last of the file and the path section needs this number, restore
  reads `p` **first** from a copy of the reader, then walks the sections in order and steps over it.
* **Checks (`Corrupt`).** Another number of props; hit points above the kind's (an indestructible prop has none); a fall direction of 16 or more; a fallen prop
  that is indestructible or has hit points left; a prop that fell at or after the tick of the save; a standing prop with a fall tick; a destructible prop standing
  with no hit points left (it falls in the tick they run out); a byte after the last prop; a non-empty section in a world without props.
* **Tests.** `crates/sf_sim/src/props/tests.rs` (`a_saved_world_comes_back_exactly_and_goes_on_the_same`, `the_props_section_is_a_count_and_thirteen_bytes_a_prop`,
  `a_props_section_that_cannot_be_true_is_refused`, `a_world_without_props_wants_the_props_section_empty`, `a_save_only_restores_onto_the_same_props`),
  `tools/sf_headless/tests/save_props.rs` (the four props scenarios through saves every 97 ticks, after every tick of the first 100 ticks in every build (the
  ignored whole-run every-tick test ran in no CI job and was removed in WP0.109), with the claims "a prop that took damage and stands" and "a prop that fell" asserted in the saved and the restored world),
  and the four props scenarios in `save_game.rs` (through save files) and `save_economy.rs` (`every_ci_scenario_world_saves`).

## WP11.14k: force fire (still format 8)

Two orders were added (`crates/sf_sim/src/orders.rs`, `docs/rules/props.md`): `AttackGround(point)` (tag 9: the point) and
`AttackProp { index, at, edge }` (tag 10: the prop's place in the props file `u32`, the aim point, the edge `Fx`), in the current order, the
queued orders and an engagement's order to resume, wherever an order is saved.

* **`FORMAT_VERSION` stays 8.** No section changed its layout: an order is a tag and its fields, and the two tags are new values in the same
  place. Every save of format 8 written before WP11.14k holds none of them and restores unchanged; an older reader that meets tag 9 or 10 refuses it
  as an unknown order tag (`Corrupt`), not as a misread. No save file of this format has shipped, so no migration is needed (decision of this WP;
  a format bump with an empty migration would be the alternative if a shipped save had to be told apart).
* **Restore check** (after the occupancy grid is rebuilt, `save.rs`): every `AttackProp` in the current order or the queue of a unit names a prop
  that exists ("an attack on a prop that does not exist"), in a world with props ("an attack on a prop in a world without props"), and while that
  prop stands its aim and edge are the ones the prop gives (`Props::aim_of`; "an attack on a prop with another aim"). One at a prop that fell is
  legal in the current order: the world ends it at the start of the next tick (`end_fallen_prop_orders`, which since the sweep fix round of
  17-12-2026 also drops queued ones first).
* **Projectiles.** A point target (`Target::Point`) is now legal for every projectile kind, not only a guided one that gave its entity up
  (`projectiles::reachable`): a force-fire shell flies at a point. The other projectile checks are unchanged.
* **Tests.** The corruption list of `crates/sf_sim/src/save/combat_tests.rs` lost the case "a straight shell with a point target" (now legal) and
  gained "an attack on a prop in a world without props"; `tools/sf_headless/tests/save_props.rs` runs `props_force_fire` through saves.

## WP12.8-4: teams (format 9)

Section `T` ends with the state of the mission teams (`triggers.md`, *Teams*; `TeamState`, every field, destructured without `..`), one after
another in the order of the rules, and only when the rules have teams. There is no count and no tag for "no teams": the reader knows it from the
rules of the fresh world, which the rules digest has compared by then. So a world without teams writes the bytes of format 8 but for the version
word, which is what makes the step 8 -> 9 trivial. The turn on which a waiting team tries again follows from the tick and its place in the file and is not state.

**Restore checks** (`save/triggers.rs`, `check_team`), after those of *WP10.2c*, each with its own message and a case in
`every_team_restore_check_has_its_case`:

| Check | Message (`SaveError::Corrupt`) |
|---|---|
| the zone a team waits for exists | a team waits for a zone that does not exist |
| a team that is not on the map has nothing but its wait and the tick it last came; one on the map does not wait | a team that is not on the map and not at rest |
| a team on the map came, and in a tick that ran | a team that came at a tick that did not run |
| a step or a wait began in a tick that ran, not before the team came | a team whose step began at a tick that does not fit |
| the list stands at a step that lasts and has begun, at a `Loop` (the second one of a tick), or at its end | a team at a step its list cannot stand at |
| the place is the zone of a march of the list, at a march of that one | a team at a place its list does not go to |
| at most as many members as the rules have | a team with more members than its rules have |
| a member's index below the slot count | a team member outside the entity slots |
| a member's generation at most its slot's | a team member newer than its slot |
| a member that lives has the team's owner and one of its kinds | a team member that is not one of the team's units |
| no unit twice, in one team or in two | a unit twice in the teams |
| before the first evaluation every team is at rest too | a trigger state before the first step or evaluation |

Every index the stage uses later (zone, step, slot) is among them, so a damaged file is an error and never a panic
(`every_cut_and_flip_of_the_teams_is_refused_or_runs`).

**Tests** (`crates/sf_sim/src/triggers/tests/teams/saving.rs`): `a_world_with_teams_round_trips_and_goes_on` (saved, restored, equal, resaved
byte-equal and run on from the restored world, after every tick up to 80 and every fifth after that) with `the_saved_worlds_go_through_a_life_of_a_team` (those worlds hold a team that waits, marches,
waits a time, has died and was let go, and one whose second life waits for room and comes, WP12.8-5),
`a_waiting_team_has_its_turn_in_the_last_tick` (WP12.8-5: a world restored in the last tick that can run), `a_restored_world_with_teams_continues_like_the_original` (tick for tick),
`the_bytes_of_section_t_with_teams_are_pinned`, `the_v8_save_of_a_world_with_triggers_loads`,
`the_bytes_of_the_team_state_in_the_checksum_are_pinned` and `the_checksum_of_a_world_with_teams_is_pinned`. Through save files:
`trigger_teams_through_save_files` (every 97 ticks, to the pin) and, in the game,
`a_mission_with_teams_plays_saves_loads_and_replays_through_the_runner`.

**Coverage record.** `World::save_coverage` names `teams.spawned`, `teams.waiting`, `teams.members`, `teams.step`, `teams.begun`,
`teams.since`, `teams.place` and `teams.came`; the round trip reaches all eight.

## WP12.9-3: detection (no new format)

Section `T` ends, after the teams, with one entry per `Detected` event of the rules, in file order: the length of
the sighting that goes on (`u32`) and the tick the event last happened (flag + `u64`). No count: the reader knows it
from the rules of the fresh world. A world without the event writes nothing, so its bytes, rules digest and checksum
are as before and every earlier save loads; a world with the event could not exist before, so the format stays 9.
Restore checks: the length at most `seen_for + 1` and at most the tick, the last tick before the saved tick
(`a detection state that does not fit its event`), and at rest before the first evaluation. The list of unit hits of
a tick is not state: the trigger stage of the same step reads it.

## WP13.1g: the shape of a ghost in two bytes

A ghost's shape is a `u16` in section `H`, so `HOST_VERSION` is **3**. The roster no longer stops at 255 shapes for
the roles (past that the game fell back to shapes only and every unit lost its model); the only bound is the style's
`sf_render::MAX_SHAPES` (1024), for roles, variants, models and ruins together
(`the_roster_builds_past_255_shapes_up_to_the_style_limit`; a shape of 265 reads back in
`the_host_state_reads_back_as_it_was_written`).

**For the player.** Every save file made with host version 2 is refused ("host format 2, this build reads 3"): quick
saves, autosaves, `--save-at` files and replays of save files, `last_match.sfsg` included. The load list shows such a file as
"older version" (Delete only) and F9 passes it over (`read_offered`, `a_file_of_another_host_version_is_not_offered`). That also covers files of
world formats 6 to 9 made by earlier builds: the world migration ("Migration" above) still works on their world
section, but the file is refused at section `H`. The committed v6 fixture is therefore loaded with only its host
version changed (`the_v6_file_as_committed_is_refused_for_its_host_version`).

**Pin.** `PINNED` in `save_game.rs` moved from (55_306, `0x51fa_a5d4_37d0_f5e0`); the only changed byte before the
trailer is the host version, and with it put back the old value comes back
(`the_host_2_pin_comes_back_when_the_version_is_put_back`). `.expected` files and checksums did not move.
