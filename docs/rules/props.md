# Map props (WP11.14a)

Decision of the owner (16-12-2026): everything on the map can be shot to pieces except rocks, cliffs and tank traps. WP11.14a is the
**data**: the kinds, the file that places them and every check; WP11.14b puts them in the simulation (below). No existing checksum,
golden or scenario pin depends on them (the weapon digest does not move because the multipliers are not in the armor table, and a
world gets props only when its mission names a props file).

Code: `crates/sf_data/src/props.rs`. Data: `assets/config/prop_defs.ron`, `assets/maps/m1/props_example.ron`. Tests:
`crates/sf_data/tests/props.rs`.

## Kinds (`prop_defs.ron`)

| Field | Rule |
|---|---|
| `kind`, `id` | Permanent number and name, unique; a removed kind goes in `retired` and its number is not reused. `id`: 1 to 32 lower-case letters, digits or `_`. |
| `durability` | `Indestructible`, or `Hp(1..=20000)`. |
| `footprint` | (width, height), each 1 to 8 cells, anchored at the top-left cell, not turned with the facing. |
| `blocks` | `None`, `Vehicles` (infantry can enter) or `All`, for every cell of the footprint: **a standing tree blocks its own cell**, a forest blocks per tree. |
| `crushable_by` | Movement classes that drive over it and crush it (WP11.14c: see below). Only for a destructible prop that blocks something; each class once; the name must be a movement class of `unit_classes.ron` ([`PropDefs::check`]). Shipped: tanks (`tracked`) crush sapling, hedge, fence and sandbag wall; wheeled vehicles also the fence. |
| `damage_percent` | Percent (0 to 1000) of a hit that goes through, per damage type name. A destructible prop lists **every** damage type of `unit_classes.ron` once; an indestructible one lists none. Kept out of the armor table on purpose: a new armor type moves the weapon digest of every world with weapons (`armour.md`). |
| `leaves` | `Stump`, `Broken` or `Rubble` for a destructible prop (not `Nothing`); `Nothing` for an indestructible one. What is left **blocks nothing** (a fallen trunk does not block, like a wreck), so there is no field for it. |

An indestructible prop with leaves, multipliers or crushing is refused, so data cannot say "indestructible" and "crushable" at once.

## Props file and the mission

A props file is `(props: [(def: "<id>", cell: (x, y), facing: <0..=255, default 0>), ...])`, at most 20,000 props. Order is kept (the index is
the identity later). `PropsFile::check(defs, map_cells)` refuses an unknown `def`, a footprint that leaves the map (every cell, no overflow)
and two props that share a cell, naming `props[i]`.

`MissionDef.props: Option<String>` (default none): a file name ending in `.ron` inside the map's directory (`..`, `/`, drive prefixes and
device names refused, as for the map's own files). The mission format of a shipped mission is unchanged.

## Shipped values

Hit points and percentages are placeholders for the balance rounds. The kinds, footprints, blocking, crushing and leaves are pinned against
literals by `shipped_definitions_are_pinned`; the decision above by `the_decision_of_16_12_2026_holds_in_the_shipped_data`.

`infantry_classes` (top level of `prop_defs.ron`, WP11.14b): the movement classes, by name, that walk through a prop that blocks
`Vehicles`; each once, each a movement class of `unit_classes.ron`. Shipped: `["foot"]`. Empty would keep every ground class out.

## In the simulation (WP11.14b)

Code: `crates/sf_sim/src/props.rs` (rules, state, splash, fall, section `p`), the blocking mark in `terrain.rs` (`Occupancy`) and
`movement.rs` (`Ground::cost`), `World::with_props` and the hooks in `world.rs`, the props' death in `destruction.rs` (`reap`), the
splash points in `weapons.rs`. The bridge is `sf_bridge::prop_rules`. Tests: `crates/sf_sim/src/props/tests.rs`,
`tools/sf_headless/tests/props.rs` (scenarios `props_shelling` and `props_order`), `tools/sf_headless/tests/props_perf.rs`.

* **Loading.** A world gets props only through `World::with_props`, before it starts and once. The scenario runner gives them only
  when the mission names a props file (`MissionDef.props`); the props file and `prop_defs.ron` are read from the scenario's
  `unit_defs` directory. The game loads them when the mission names a file (`matchplay::with_props`, WP11.14i) and draws them (`props_view.md`). A prop's index is its place in the file.
* **Blocking.** Every cell of a standing prop's footprint is marked `None`, `Vehicles` or `All` in the occupancy grid. `Ground::cost`
  (movement, routes, flowfields) treats a marked cell as impassable for a class that terrain restricts when the mark is `All`, or
  `Vehicles` and the class is not an infantry class. Aircraft fly over. Like structures, this needs a terrain layer and a movement
  table. A structure (`Place`, `PlaceStructure`) is refused on a cell with any mark other than `None`; a unit (`SpawnUnit`) is
  refused on a cell its class may not enter. Placement (`placement.rs`) shows such a prop cell as `CellVerdict::Structure`, so the
  preview and `BuildStructure` give the same reason (`Occupied`, not `EntityLimit`); a factory exit on such a cell is not usable.
  This is a design choice: a prop reads as "built over", not as a new verdict. A factory delivers its unit on the first cell
  of the exit search where a unit of its class may be made, props included (`free_spot`; since WP11.14c a prop the
  class crushes counts too, as for `SpawnUnit`).
* **Damage.** Only splash: for each detonation with a splash radius, every standing destructible prop whose footprint (the
  rectangle) is nearer than the radius takes `damage x percent(damage type) x falloff`, with the falloff of units (full up to
  `splash_inner`, then straight down to nothing at `splash_radius`) measured from the blast to the nearest point of the footprint,
  rounded once (`armor::scaled_damage`). A damage type the kind does not list does nothing. All of it is summed per prop and taken
  off once, after the units' damage of the tick. Friendly fire does not matter: a prop belongs to nobody. Props are not targets.
* **Death.** First thing in the death stage (`reap`), with or without destruction settings: a destructible standing prop at zero
  falls. The killer is the shooter with the most splash on it this tick, ties by where it stands (north first, then west), then by
  player and id: `destruction::credit_key`, the kill-credit order, with every shooter counted. It falls in the direction from the
  killer to the middle of its footprint, rounded to 16 steps (step 0 is `+x`, step 4 is `+y`, half way rounds up). If the killer is
  gone, or stands on the middle, it falls in `mix64(index ^ 0x5052_4F50_4641_4C4C) % 16`. Its cells lose their mark, the route
  planner refreshes their sectors (the epoch moves) and what it leaves blocks nothing.
* **Checksum.** Section `p`, last, only in a world with props: the digest of the rules (kinds, infantry classes, every placement in
  order), the number of props, then every prop that ever took damage, by index: hit points, fall direction (255 standing) and the
  tick it fell. A world without props hashes exactly as before (no pinned value moved).
* **Report.** `World::prop_report()`: the props the splash hurt this tick (index, damage) and those that fell (index, direction,
  killer, leaves). Not hashed. `World::prop(i)` gives the state of one prop.
* **Save.** Since WP11.14d (save format 8) a world with props saves in section `p`; see `docs/rules/save.md`, "WP11.14d: props". (WP11.14b and
  WP11.14c refused it with `SaveError::Unsupported("props")`.)
* **Not here.** A direct hit on a prop is force fire (WP11.14k, below). (The game loads and draws props since WP11.14i: `props_view.md`.)

## Crushing (WP11.14c)

Code: `crates/sf_sim/src/props.rs` (`PropKind` crush fields, `Props::settle`, `Crusher`), `terrain.rs` (`Occupancy` crush layer),
`movement.rs` (`Ground::cost`), `World::splash_props`, `sf_bridge::prop_rules`. Data: `crush_speed_permille` and `crush_damage` in
`prop_defs.ron` (`crates/sf_data/src/props.rs`). Tests: `crates/sf_sim/src/props/tests.rs` (crush part), `crates/sf_data/tests/props.rs`,
`tools/sf_headless/tests/props.rs` (scenarios `props_crush` and `props_crush_order`).

| Field | Rule |
|---|---|
| `crush_speed_permille` | Only with `crushable_by`. `1..=1000`, left out = 1000. The speed of a crusher, in thousandths of its own, in every cell of the prop while it stands. |
| `crush_damage` | Only with `crushable_by`. `1..=20000`, left out = 20000 (destroyed on the first tick). The hit points every crusher on the prop takes off per tick. |

Shipped (placeholders for balance): sapling 700 / 20, hedge 800 / 20, fence 900 / 15, sandbag wall 600 / 25: two to four ticks.

* **Passable.** A standing prop is passable for the classes in its `crushable_by` (whatever it blocks), at the terrain's speed times the prop's.
  The occupancy marks the cell with the kind's crush rule; `Ground::cost` reads it, so movement, routes and flowfields see a speed lower than
  open ground, not a wall. A route weighs it: a short detour round one hedge can be cheaper than driving through, a row of them is not. Other
  classes meet the prop as before. A unit still may not be *made* on such a cell (`prop_keeps_out`), and a structure still may not be placed on it.
* **Crushing.** After the weapon stage, in slot order, every live unit whose position is in the cell of a standing prop its movement class
  crushes takes `crush_damage` hit points off that prop. This sums with the splash of the tick, once per prop, and is hashed the same way (the prop
  is in section `p` once it took damage). The prop is not a target and nothing hits back. A unit that only clips a corner can leave a prop damaged
  and standing; a vehicle that stands still on one keeps crushing.
* **Fall.** At zero, in `reap` like any prop. The killer is chosen as ever (`credit_key`); when it is a crusher, the prop falls the way the
  crusher *faces* (hull facing, 16 steps, step 12 is `-y`); the facing is hashed state, unlike the position of the tick before, so a restored game
  falls the same way. A prop brought down by splash falls away from the gun as in 11.14b. Cells and epoch as in 11.14b.
* **Checksum.** The digest of the rules gets the crush rules (kinds, classes, speed, damage) appended **only when some kind is crushable**, so a rule set
  with none hashes as in 11.14b. Section `p` has no new content: a crushed prop is a damaged one.
* **Moved pins.** `props_shelling` `0x5717cf4bf8f0a280` -> `0xbb8ad05821567ba1` and `props_order` `0xb12a89233942ddd6` -> `0xa6aa8a3b1edb003c`. Cause, measured:
  their frozen `prop_defs.ron` copies already listed `crushable_by` (11.14a data), which now means something (and the digest has the rules). A scratch copy with
  the `crushable_by` lists removed gives the old values back for both. The light tank of `props_shelling` now drives through the hedge row instead of round
  it. No other pin moved.
* **Not here.** Aircraft are not crushers (they fly over). No weight classes: the unit class decides. No crush by structures. Props in the game, the
  look of a crushed prop are other packages. Saving came with 11.14d.

## Saving (WP11.14d)

Section `p` of a world save (format 8) holds, per prop, its hit points, fall direction and fall tick. Nothing in the rules of this file changed: no pin of a
props scenario moved, the checksum section `p` is the same. What is rebuilt on restore (cell index, touched list, the occupancy marks, the route graphs) and what is
refused is in `docs/rules/save.md`, "WP11.14d: props". A prop that fell frees its cells for good: a restored world marks them free (`Props::mark_occupancy`
reads the fall state), and a restored crush rule is the kind's only for a prop that stands.

## Force fire (WP11.14k)

Decision G-D1 of the owner: the force-fire key is Ctrl. Props are still never targets of their own accord: the units' target choice
(`targeting`) never picks one, attack-move ignores them. Only an order of the player shoots at one.

Code: `crates/sf_sim/src/orders.rs` (`Order::AttackGround`, `Order::AttackProp`, `Order::force_aim`), `weapons.rs` (the shot at a point, the
direct damage of a point shot), `projectiles.rs` (`launch_at_point`, a point target for every kind), `turret.rs`, `world.rs`
(`Command::Order` fills the aim, `end_fallen_prop_orders`), `props.rs` (`Props::aim_of`), `save.rs` (tags 9 and 10, restore checks);
`tools/sf_headless` (`OrderAttackGround`, `OrderAttackProp`, `ExactOrder`); in the game `sf_engine` `Action::OrderForceFire`, `cursor.rs`
(`ForceFire`, `ForceFireProp`, `Hover::look_up_prop`), `prop_view.rs` (`PropBook::prop_at`), `commands.rs`. Data: `assets/config/input.ron`,
`assets/ui/cursors/force_fire*.png` (written by `sf_icon_gen --cursors`). Tests: `tools/sf_headless/tests/props.rs` (`props_force_fire`),
`save_props.rs`, `crates/sf_game/tests/force_fire.rs`, `cursor/tests.rs`.

| Order | Hash tag | Rule |
|---|---|---|
| `AttackGround(point)` | 9 | Goes until the point is within the first weapon's reach, faces it, and fires every weapon that reaches, again and again. A point is clamped into the map. Does not end by itself (a new order or a stop ends it, like a hold), with one exception: a point inside the minimum range when the unit cannot step back, see "Step back". |
| `AttackProp { index, at, edge }` | 10 | The same at the middle `at` of the footprint of prop `index`, with the reach measured to `edge` = half the longer side of the footprint (as an attack on a structure measures to its edge). Ends, at the start of the tick after the prop fell, with the next order of the queue or idle. |

* **The aim is the prop's.** `at` and `edge` in the command are ignored: `Command::Order` overwrites them from `Props::aim_of(index)`. A prop that is
  not standing, cannot be hurt (rock, cliff, tank trap) or does not exist makes the command change nothing (counted as ignored). A unit without a weapon takes
  neither order; a structure takes no order at all.
* **The shot.** A point shot is a normal weapon shot aimed at the point: an `Instant` weapon goes off there at once; a projectile flies there with a point
  target (a straight shell no longer stops at an entity on the way: it goes off at the point, as a missed straight shell does) and goes off. The turret
  turns to the point. The shot report (`Shot`) names the shooter as `target` and carries the point in `Shot::point`; there is no direct victim, the
  impact report has `victim: None`.
* **Damage to props.** A weapon with a splash does what it did (splash at the point, section "In the simulation"). A shot aimed at a point that goes off there
  (not on its fuse) also hurts the standing prop under that point **without** a splash: a circle of `HIT_SLACK` (a quarter cell) at full strength, so
  every weapon hurts a prop by its own percentage of the damage type (a bullet 40 percent of a fence). A guided rocket that lost its target and lands on a
  prop counts the same. Units under the point are not hurt by a weapon without a splash (there is no victim).
* **Save.** Orders 9 and 10 are in the order encoding (the format version does not move: no old file holds them). Restore refuses a prop order in a world without
  props, an index past the end, and, for a prop that stands, an `at`/`edge` that is not the prop's aim. A current order at a prop that fell in the tick
  before the save is legal (it ends at the start of the next tick). A point target on a projectile is legal for every kind (it was only for a guided one).
* **Checksum.** The order hash gets the two tags; a world that never gets these orders hashes as before (no pinned value moved).
* **Game.** Ctrl (`OrderForceFire`, held, shared with `GroupAssign`: that one is read with a number key) with at least one armed unit selected that may fire at a
  point (not a kind used up by its charge; such a kind also refuses `AttackGround` and `AttackProp`): over an enemy that the
  selection can harm the cursor and the order stay Attack; over anything else on the map (also water, cliff and an own unit) the cursor is `ForceFire` (a crosshair with a
  square) and a right-click gives `AttackGround(point)`, and over a standing destructible prop (`PropBook::prop_at`: every cell of the footprint, only
  props the player has explored) `ForceFireProp` (the same in a frame) and `AttackProp(index)`. Shift queues it. The prop is looked up only while Ctrl is held.
* **Step back (WP5.7, owner's decision 22-12-2026).** A unit with a force-fire order (ground or prop) whose point lies inside the
  minimum range of its first weapon, and that has no weapon that reaches the point from where it stands, moves away until the point is
  at the minimum range, then fires. It heads for a spot on the line from the point through the unit, at minimum range plus edge plus
  half a cell (or half the band between minimum range and range, if that is less). If that spot is off the map or on ground the unit
  cannot stand on, it tries the same distance turned 45, 90 and 135 degrees, each first in the direction facings count (from +x toward
  +y), then the other way. It keeps to the spot it chose, made from the cell its route was asked for, until it is there: the free directions
  change as it goes, and a unit that chose again would go to and fro. It chooses again only when that cell is shut meanwhile. With no
  spot, or with one the terrain (structures and props included) cuts off once the unit stands at the end of the way toward it, the order ends as
  an order given up (the next queued order starts); it does not try the other directions then. Bodies in the way do not end it at once: the
  stuck rule of [`orders.md`](orders.md) does, after its new routes. A unit standing exactly on the point drives the way it faces. A
  unit that cannot move stands as before. A body that stands on the spot does not count as an arrival. No state, save field or checksum field was added.
  Pinned in `crates/sf_sim/src/weapons/tests.rs`; with the shipped siege artillery in `tools/sf_headless/tests/props.rs`, and by the scenario `step_back`.
* **Gaps.** A band between minimum range and range narrower than two thirds of a cell is not handled, nor is a spot less
  than one and a half cells from the point (a minimum range under one cell): the unit can then take the point's own cell for its spot and stand too
  close with its order. No shipped weapon has either. A unit that got out of the minimum range on the way to a
  spot it cannot reach, and is shoved back in, gives the order up instead of trying again. `Order::Attack` inside the minimum range still stands and
  does not fire (`an_attack_order_inside_the_minimum_range_still_stands`); stepping back there is an open option.
  No friendly-fire warning. A force-fire order has no cursor over the UI. The AI never force fires (11.14h). No prop is a target of the units' own target
  choice. A `Shot` at a point has no fx impact for an instant weapon in the picture's list of events until the fx lane reads `Shot::point` (the game
  draws the muzzle fire; the spot of an instant shot at a prop is drawn by the prop's own fall/damage later).

## Props on the maps (WP11.14g)

The matches a player starts (`m1`, `m1_ai`, `m2_ai` and, since WP15.1h, `m3_ai`, `m4_ai`, `m5_ai` and `m7_ai`; `m6` is bare, see
[`maps.md`](maps.md) "With props") name `props.ron` in the directory of their map. Nobody writes those files by hand: the
example `gen_map_props` scatters them from one rules file. The duels (`m1_duel` to `m7_duel`) and every `ai_*` scenario stay without props,
because their results are pinned.

Code: `tools/sf_headless/examples/gen_map_props.rs`. Data: `assets/design/map_props.ron` (the rules, the seeds, the list of maps; every number has
its comment there), `assets/maps/m1/props.ron`, `assets/maps/m2/props.ron`, `assets/maps/m3/props.ron`, `assets/maps/m4/props.ron`, `assets/maps/m5/props.ron`, `assets/maps/m7/props.ron`. Tests: `tools/sf_headless/tests/map_props.rs`,
`crates/sf_game/tests/logic/map_props_view.rs`, `crates/sf_game/tests/gpu/map_props_screenshot.rs` (pictures).

`cargo run -p sf_headless --example gen_map_props` writes the files, `-- --check` compares them.

**A new map** is an entry in `maps`: the map, the file, a seed, `symmetry`, the match files whose starting objects stay clear, `seeded` (per
mille of the usual number of groups; 0 = none) and `by_hand`, a list of groups with a chosen place (`Wood`, `Copse`, `Field`, `Farm`), put
down before the seeded ones. Symmetry is a property of the map in that entry, not of the tool: `None`, `HalfTurn`, `MirrorNorthSouth` (the
north half is the south half in a mirror) or `MirrorWestEast`. A campaign map says `None` and names its places.

**Groups.** Woods with a dense heart broken by clearings and a loose, lumpy rim of mostly saplings (one kind of tree leads per wood); farms (two houses, a wall, a fence with openings, a few
trees); fields near the farms with a hedge or fence and a gate on two opposite sides; hedges along roads and the line a road would follow
on; loose rock at the foot of rock ground, in lumps; copses. The seed tries 60 places per group and takes the one with the most free ground.

**What stays clear** (cells, a square round the cell; for groups placed by hand too: a prop that would break a rule is left out):

| Where | Free |
|---|---|
| construction centre | 4 cells: nothing. Up to 14 cells (the build radius of 8, the longest structure, a lane): only the yard copses. |
| other starting objects | 2 |
| ore / road / bridge / water / border of the map | 3 / 1 / 4 / 2 / 1 |
| before a base: 12 to 26 cells from the centre on the straight line to every other centre | 5 on both sides (`clear.front`, below) |
| the middle line of a route | 2 on both sides: five cells, two harvesters of 2.2 cells side by side |
| south of a route, ore or a road | no tall prop (tree, house) for 2 cells: the camera looks north and it would hide the units behind it |

**Routes.** The tool finds them on the bare map: two between every two start positions, the second at least 9 cells from the middle third of the first
(so both ways round the lake of m1 and both bridges of m2), and one from a start position to every ore field that is not more than one and a half
times as far as from the nearest start position. The test drives a vehicle that needs three cells of ground and two cells free of props on every side
and reaches every start position and, with props, every ore cell that it reaches on the bare map (without any prop 2 ore cells of `m3`, 4 of `m4`, 2 of `m5` and
20 of `m7` are out of its reach), also with either way shut.

**Before a base.** The computer player halts its attack 14 cells short of its target on the straight line from its own army (`ai.md` G2). A wood stood
there on the first m1 (pine wood at (34, 51)): of 100 games between two computer players the site behind it won 64, the other 18, and 18 had no winner.
Without that one wood it was 55, 42 and 3, as on the bare map (55, 43, 2). So that ground stays open on every map. It is not the only place that counts: with another seed one
broadleaf wood 17 cells south of the other base made it 92 against 8. **A new layout is therefore played** (`sf_headless tournament`, 100 games, a duel file with the
`props` line) before it is kept: 40 to 60 of 100 for each site, at most 10 without a winner.
**m2 meets that rule since WP15.1f**: one ore field of each base moved two cells, and with the props the north-west site wins 53.5 % of the decided games of 800, 6.6 %
without a winner ([`match.md`](match.md) "The map m2"). Before, it was 71 against 24 and 5 without a winner, and one-sided on the bare map too (64, 26, 10), so the props were
not what made it so. Open: which rule of the computer player puts its first refinery on another place on the two sites.

**Ploughed ground.** Seven in ten fields (`field.ploughed`) are ploughed: the props file lists the plot under `ploughed` (cell, size, way of the furrows). Picture only: the terrain
type stays grass, the simulation is not told, no checksum counts it. The game writes the furrows into the wear map of the ground (`terrain.md` "Ground in use").

**No pocket.** A prop is refused where the free cells beside it would no longer be connected round it, crushable props counted as walls. So the props cannot
wall anything in, on any map, and a wood can still have a closed heart: a unit goes round it.

**Yard copses.** At zoom 0.30 the first view reaches about 7 cells north of the construction centre and 10 to either side, all of it inside the build
radius. An empty build area would mean an empty first picture. So up to four copses of at most five small props stand in the corners of the yard:
13 to 18 cells of about 380 within the build radius. Nothing can be built on them until they are shot or crushed.

**Symmetry.** On a map with `HalfTurn` or a mirror a prop is placed together with its image (cells and facing) or not at all; the tool refuses
the word for a map whose terrain does not have that symmetry. m1 has none: both sides get the same rules, not the same picture.

* **Cells.** A footprint is not turned with the facing, so its image is the mirrored rectangle: the anchor (lowest x and y) of a `w x h`
  footprint at (x, y) on a `W x H` map is (W-w-x, H-h-y) under `HalfTurn`, (x, H-h-y) under `MirrorNorthSouth` and (W-w-x, y) under
  `MirrorWestEast`.
* **Facing.** Facing 0 looks along +x and 64 along +y, which is south (`sf_math::Facing`). So the image of facing f is f + 128 under
  `HalfTurn`, -f under `MirrorNorthSouth` and 128 - f under `MirrorWestEast` (all modulo 256). Only the direction is mirrored; a model that
  is not mirror-shaped itself is turned, not mirrored.
* **On the axis.** A prop whose image would lie on it is left out. On a mirrored map a field, or a seeded farm, whose image would lie
  across it without being the same plot is left out too (a half turn keeps its old behaviour, so that m2 does not change). A ploughed
  plot that is its own image is listed once.

`m4` is mirrored north to south and has props (WP15.1h). `tests/map_props.rs` also runs both mirrors on small made-up maps.

| Map | Props | Trees | Hedge, fence, wall | Houses | Rock | Cells taken |
|---|---|---|---|---|---|---|
| m1 (96 x 96) | 705 | 480 | 148 | 6 | 71 | 741 of 9,216 |
| m2 (112 x 112) | 1,012 | 640 | 172 | 4 | 196 | 1,076 of 12,544 |
| m3 (96 x 96) | 668 | 394 | 238 | 4 | 32 | 684 of 9,216 |
| m4 (96 x 96) | 804 | 518 | 174 | 4 | 108 | 838 of 9,216 |
| m5 (112 x 112) | 800 | 582 | 184 | 4 | 30 | 816 of 12,544 |
| m7 (224 x 224) | 3,346 | 2,328 | 762 | 24 | 232 | 3,496 of 50,176 |

**The other loader.** `sf_headless` builds the world of a recorded game or a tournament itself (`scenario/game.rs`); it reads the props file of the match in
the same place of the order as the game (last). The rules of the world of these seven
matches changed with their props, so what was made before does not fit any more, and the game says so. A save, and the replay of a save, is refused by its
rules digest ("the save is of another game: other rules or assets"). A record (`--record`) has no digest of the rules; it has a number for its props since this
package (`game.props`, `hitch_log.md` "The command record") and is refused when that is missing or another one. A change of any other rule is still not noticed in a record.

**The AI does not know props yet (WP11.14h).** It reads terrain only. A building cell on a prop is refused by the simulation's own check and the search goes on, so
it costs tries (32 per search). A gathering place or a scouting goal can fall on a tree; the units then stop at the nearest cell they can reach.
