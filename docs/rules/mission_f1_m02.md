# Campaign mission F1-M02: the map (WP12.9-4) and the mission file (WP12.9-5)

"The Silent Relay", after `content/missions/F1-M02.md` (that document leads). The map first, then the mission file.

* The map: `assets/maps/f1_m02`, drawn by
  `cargo run -p sf_headless --example gen_campaign_maps -- f1_m02 assets/maps/f1_m02`, props included.
* Tests of both, and of the whole games below: `tools/sf_headless/tests/mission_f1_m02.rs`.

64 x 64 cells; the playable area is rows 0..47, rows 48..63 are rock. Cells are (x, y), x from the west, y from
the north. Terrain: grass 2865, road 203, rock 1024, bridge 4. The ground is 1.2 m above the bed of the channel;
height is for the picture only.

## Zones

Both corners are part of the zone. The names are the ones the generator exports (`f1_m02::ZONES`).

| zone | from | to | what is there |
|---|---|---|---|
| `z_start` | (0, 20) | (7, 29) | the start, in a tree line (open to the east at rows 24..27, to the south at x 3..4) |
| `z_service_path` | (8, 22) | (37, 29) | grass; broken farm walls north and south of the middle, rows 25..26 open all along |
| `z_scrub_west` | (14, 27) | (17, 29) | scrub |
| `z_scrub_middle` | (23, 22) | (26, 24) | scrub |
| `z_scrub_east` | (33, 27) | (36, 29) | scrub, in part within 5 of the west gate |
| `z_compound` | (38, 20) | (51, 31) | the fence, two gates, guard hut, sandbags, two huts, the mast |
| `z_service_yard` | (49, 7) | (60, 16) | workshop, second set, fuel depot; walls behind it (north and east) |
| `z_north_road` | (42, 0) | (47, 19) | the gravel road (x 43..45), with a spur into the yard (rows 12..13) |
| `z_channel` | (0, 46) | (63, 47) | the drainage channel |
| `z_exit` | (43, 46) | (46, 47) | the footbridge (x 44..45) and two channel cells on each side of it |

## Points

| point | cell | note |
|---|---|---|
| `p_player_start` | (4, 25) | |
| `p_west_gate` | (38, 26) | the gate is (38, 25..27) |
| `p_north_gate` | (44, 20) | the gate is (43..46, 20) |
| `p_patrol_mast` | (43, 26) | where the patrol goes when the design says P_MAST (the mast stands there) |
| `p_mast` | (44, 25) | top-left of the 2 x 2 `guarded_transmitter`, `OBJ_MAST` |
| `p_water_tower` | (58, 8) | top-left of the 2 x 2 `guarded_transmitter`, `OBJ_HIDDEN_SET` |
| `p_workshop` | (54, 12) | in front of the workshop |
| `p_north_entry` | (44, 2) | where `T_RESPONSE` comes on |
| `p_exit` | (44, 46) | on the footbridge |

The fuel depot (2 x 2) has its top-left on (58, 11).

## Where the units stand

`f1_m02::STANDS`; no prop on these cells.

| who | cells |
|---|---|
| player (8) | (3..6, 24..25) |
| `T_GATE_WEST` | (39, 25), (39, 27) |
| `T_GATE_NORTH` | (43, 21), (46, 21) |
| `T_COMPOUND_PATROL` | (40, 26), (41, 26), (42, 26) |
| `T_YARD_GUARD` | (52, 12), (56, 12) |
| `OBJ_TECHNICIANS` | (53, 12), (54, 12), (55, 12) |

The patrol loop is `p_west_gate` -> `p_patrol_mast` -> `p_north_gate` -> `p_patrol_mast`: straight distances of
5, about 6, about 6 and 5 cells.

## Hiding

There is no line of sight and no height in the rules: only distance hides. The channel is 15 rows south of the
compound. The test stamps the simulation's own disc (`sf_sim::Mask`) for: the gate guards anywhere within 3 of
their gate with a sight of 7 (a wider bound for the test than the 5 they keep after the alarm), the patrol anywhere in the compound, the yard guards within
4 of the workshop (sight 5), and both transmitters (sight 0 since WP12.9-5). No channel cell is in any of them, and a walk from
the start to the exit exists that stays out of all of them. The response team, which moves through the compound
and along the service path after the alarm, is not part of this; the channel is 17 rows south of the path.

## What is different from the design

* **The fence** is the `fence` prop: it stops wheels, **infantry walks through it** (`props.md`), and a tank
  drives through it, a little slowed, and crushes it. The gates are where the guards and the road are, not the only
  way in. The map test shows a way for the tank that needs no crushing (the two gates).
* **No water tower and no parked trucks** (no model). Walls north and east of the second set stand for the
  tower, three short walls in the yard for the trucks. "Under the water tower" is only a place.
* **Sunk channel:** the bed is lower in the picture; it does not hide by itself. Its floor is the road terrain, so
  infantry walks a little faster there (110 %).
* **How the channel is drawn** (WP12.9-8, picture only): the props file names rows 46 and 47 as `ditches`. The ground is
  made from a copy of the map in which those road cells are grass (`sf_game::wear_feed::picture_map`); the wear map holds
  wet mud there from the start (`decal_look.ron` `wear.ditch`) and a wear of 1.0 along a wandering strip, which
  `terrain.wgsl` draws as standing water (only a ditch wears that high). The muddy floor beside the water is darkened (`terrain_look.ron` `splat.standing.damp`)
  so that it reads as lying low; scrub litter and trodden ground stay under the wear where this starts. Clusters of knee-high tufts (the oak drawn
  small) with long gaps and a bush here and there grow along both banks (`prop_looks.ron` `reeds`): no prop, no cover, none beside the bridge. The north bank slopes over 3 to 5 m with a
  wandering brow; the south bank rises in two steps (a quarter of the height at metre 191, half at 192). Without the splat tiles the channel looks as the road did. The minimap still shows road.
* **The footbridge** is 2 x 2 cells of bridge terrain in the channel: a man on the bridge and one under it share
  the cell. Without water the picture shows the deck and its ramps, no sides or floats.
* **Scrub** is the `hedge` prop on every cell of the three patches: infantry stands in it, a tank crushes it.
  A ruin cell (`stone_wall`) cannot be stood on; a scout hides in the scrub beside the ruins (WP12.9-7,
  below). **How it is drawn** (WP12.9-8, picture only): the props file names the patches as `scrub`; a standing hedge
  there is drawn as eight small bushes scattered over its cell (`prop_looks.ron` `scrub`), on spotted dark litter
  (`decal_look.ron` `wear.litter`). Crushed or shot down it looks like a broken hedge.
* **The north road** from `p_north_entry` to the north gate is 18 cells; the design's timing takes 20. Muster
  and road together are about 116 s against its 2:00.
* **The patrol loop** is shorter on one leg and as long on the other than the design's 7 and 6 cells; the mission
  file sets the pauses to keep the loop's time.

## The mission file

`assets/missions/f1_m02.ron`, in the campaign (`assets/campaigns/f1.ron`) as F1-M02; alone with
`sf_game --match assets/missions/f1_m02.ron`.

**Sides.** Player 0 (Meridian): 2 `demolition_engineer`, 2 scouts, 4 riflemen, no credits, no base; no goals, the
triggers decide. Player 1 (Veyran, no computer player): two riflemen at each gate, two in the yard, both
`guarded_transmitter`s; a patrol and the response team as trigger teams; defeat goals empty, victory `LastInMatch`.
Player 2 (neutral): three technicians, the middle one the lead. The roster names only the harvester: nothing here
can make one, so every tab of the sidebar reads "Not in this mission" (an empty roster would offer everything).

**Teams.** The patrol (3 riflemen): west gate, mast, north gate, mast, with a guard of 215 ticks at each gate; a
round took 1,098 to 1,101 ticks (55 s) in the test. The response team (6 riflemen, 1 light tank) comes on at
`p_north_entry`, guards 1,800 ticks (90 s), attack-moves through the north gate, the compound, the service path to
the start, back to the west gate and then to the yard, where it guards. That order list is the 240 s fallback of
TR_15: undisturbed it was in the yard 5,066 ticks (253 s) after the alarm. A fight on the way delays it.

**Triggers**, by the design's codes:

| design | in the file |
|---|---|
| TR_01 | `opening`: MSG_01 and MSG_02, reveals the start and the first ten cells of path and channel, brings the patrol, objectives A and C |
| TR_02 | `service_path`: MSG_03 |
| TR_03 | `sighting`: `Detected(player: 0, by: 1, seen_for: 40, pause: 400)` adds 1 to `alarm_level` |
| TR_04, TR_05 | `first_sighting` at exactly 1 (MSG_04), `alarm` at 2 or more (MSG_05, the response team, the north road revealed) |
| TR_06 | `mast_falls`: MSG_06 and 1 more alarm |
| TR_07 | `lead_found` (a unit in the 7 x 7 cells round the lead technician) and `yard_entered` (the mast down and a unit has been in the yard) |
| TR_08 | `lead_lost`: the yard revealed, the objective "Find the second transmitter." |
| TR_09 | `set_falls`, `both_silent`, `set_done`, `found_set_done` |
| TR_10 | `exit_entered`, `exit_too_early`, `team_out` |
| TR_11, TR_12 | a trigger per technician counts; `civilians_lost` at 2 |
| TR_13, TR_14 | a trigger per engineer counts; `engineers_lost` at 2. A team that is gone has no engineer, so TR_14 is this one |

**What a player meets**

* A scout that stands still in one of the three scrub patches is unseen (WP12.9-7, [`targeting.md`](targeting.md),
  *Cover that hides*): the file names them as `cover`, the same rectangles as the map's `z_scrub_*`. He holds his
  fire while hidden. The panel of a selected scout says "hidden". The design says "scrub with ruin cells"; the ruin
  cells cannot be stood on, so it is the scrub beside them.
* The pinned win and loss go as they did (same tick, losses and variables, with and without the cover); their
  checksums moved by the three new zones alone, measured by leaving `cover` and then the zones out.
* The charge needs no order: an engineer who stands idle within its reach of a transmitter he sees sets it off,
  also the second set before anybody has spoken of it. It is used again on the second one.
* Its range is 0.75 cells (`weapons.md`). At 0.5 an engineer who walked to a transmitter came to rest out of reach
  and stood there for ever.
* The transmitters see nothing (sight 0, `units.md`). With sight 5 they belonged to the enemy's eyes: whoever came
  to blow one up was seen, and the mast gone was two steps of the alarm, against acceptance test 4.
* Rifles, pistols and the tank cannot hurt a transmitter and do not pick it. An explicit attack order by one of
  them never ends by itself.
* On the footbridge the win takes a unit that **comes onto** one of its eight cells after both sets fell. Each
  cell is a zone of its own, so a unit parked on one does not keep others from winning; a unit that waited on the
  bridge has to move to another cell of it, or off and on again.
* "Has been in the yard" (`yard_entered`) is remembered from before the mast fell, so MSG_07 can come with MSG_06.
* The second set has no hiding of its own: the yard is dark until revealed, but a scout that gets within sight of
  it sees it.
* The technicians count by whatever killed them, also an enemy's stray hit; the events do not name a killer.

**Left out or simpler than the design:** the technicians do
not flee; the guards keep sight 5 after the alarm; no fuel depot, so no blast (its cells stay free); the evidence
flag `evidence_m02_frequency` is a variable of the mission and goes nowhere after it; TR_15 has no count of the
living.

## Whole games (WP12.9-6)

Two games are pinned: `assets/scenarios/f1_m02_win` and `f1_m02_loss`, on frozen definitions (`f1_m02_win_defs`,
with copies of the shipped mission and props). Player orders only; the commands are written by the ignored test
`print_the_commands_of_the_pinned_games` from the plans in the test file. CI runs both against their checksums.
Pinned again when each cell of the footbridge got a zone of its own (`exit_1` to `exit_8`): with the mission as it
was before, both games give their old checksums, so the zones and their events are the whole difference.

| game | end | his losses | the garrison's | alarm |
|---|---|---|---|---|
| `f1_m02_win` | wins at tick 6,925 (5:46) | 0 | 6 | 4 |
| `f1_m02_loss` | loses at tick 942 (0:47) | both engineers, which ends it; all 8 by tick 1,500 | 0 | 1 |

**The win** follows the walkthrough of the design. The scouts lead up the service path; the four riflemen take the west
gate while the patrol is at the north one (first sighting); the engineers wait south of the compound and charge the mast
from there, through the fence, when the patrol has gone north (second step: the alarm); the yard is taken from the east
side of the map, away from the road; the technician speaks, the second set falls, and the team goes down the east edge
into the channel and along it to the footbridge. The script does not wait or hesitate as a player does, so a player
takes longer than 5:46; how long, and whether it comes near the design's 15 minutes, is not measured.

**The loss** is the whole team walking up the path and on to the mast, past the west gate. Doing nothing cannot lose
this mission: the guards stay where they are.

## Balance: fighting instead of sneaking

Four plans that never use the channel to get in and never wait for the patrol, played on the shipped mission
(`fighting_instead_of_sneaking_is_paid_for` holds that each ends and costs at least 4 of the 8, and that the plan of the
pinned win costs nobody; no tick is held):

| plan | shooters | end | his losses | alarm |
|---|---|---|---:|---|
| west gate, compound, yard, home by the east side | 4 riflemen | loses at tick 2,652 | 6 | 5 |
| the same | 4 riflemen, 2 scouts | wins at tick 4,418 (3:41) | 4 | 4 |
| yard first, then the compound from the south | 4 riflemen | wins at tick 6,887 (5:44) | 5 | 4 |
| the same | 4 riflemen, 2 scouts | wins at tick 6,897 (5:45) | 5 | 4 |

So the four riflemen can win by fighting alone, but not easily, and no such plan tried kept more than half the team. A
fight can be quicker than the sneaking script (3:41 against 5:46); it pays in men. The garrison was therefore left as it
was. These are scripts, not players: somebody who draws single guards out or uses the four rifles better than a script
may do better, and no hand has played the mission yet.

## Difficulty (WP12.8-9)

| | Easy | Normal | Hard |
|---|---|---|---|
| patrol | 2 riflemen | 3 riflemen | 4 riflemen |
| sighting counts after | 4 s | 2 s | 1.5 s |
| response team | 4 riflemen, no tank, musters 3 min | 6 riflemen, 1 tank, 90 s | 8 riflemen, 1 tank, 60 s |

The alarm stays at two sightings on every level, so the messages stay true. Guards at the gates and in the yard do not
change. The plan of the pinned win also wins on Easy (tick 6,862) and Hard (tick 6,966) without losses, and walking in
still loses: the script never meets what differs much, so the levels are felt by a player who is seen or fights.
