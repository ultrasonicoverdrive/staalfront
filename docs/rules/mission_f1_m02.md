# Campaign mission F1-M02: the map (WP12.9-4)

"The Silent Relay", after `content/missions/F1-M02.md` (that document leads). This page covers the map only; the
mission file comes with the next package.

* The map: `assets/maps/f1_m02`, drawn by
  `cargo run -p sf_headless --example gen_campaign_maps -- f1_m02 assets/maps/f1_m02`, props included.
* Tests: `tools/sf_headless/tests/mission_f1_m02.rs`.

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
their gate with the sight of 7 that TR_05 gives them, the patrol anywhere in the compound, the yard guards within
4 of the workshop (sight 5), and both transmitters (sight 5). No channel cell is in any of them, and a walk from
the start to the exit exists that stays out of all of them. The response team, which moves through the compound
and along the service path after the alarm, is not part of this; the channel is 17 rows south of the path.

## What is different from the design

* **The fence** is the `fence` prop: it stops wheels, **infantry walks through it** (`props.md`), and a tank
  drives through it, a little slowed, and crushes it. The gates are where the guards and the road are, not the only
  way in. The map test shows a way for the tank that needs no crushing (the two gates).
* **No water tower and no parked trucks** (no model). Walls north and east of the second set stand for the
  tower, three short walls in the yard for the trucks. "Under the water tower" is only a place.
* **Sunk channel:** the bed is lower in the picture; it does not hide by itself. Its floor is the road terrain
  (concrete), so infantry walks a little faster there (110 %).
* **The footbridge** is 2 x 2 cells of bridge terrain in the channel: a man on the bridge and one under it share
  the cell. Without water the picture shows the deck and its ramps, no sides or floats.
* **Scrub** is the `hedge` prop on every cell of the three patches: infantry stands in it, a tank crushes it.
  A ruin cell (`stone_wall`) cannot be stood on; a scout hides in the scrub beside the ruins (package 7).
* **The patrol loop** is shorter on one leg and as long on the other than the design's 7 and 6 cells; the mission
  file sets the pauses to keep the loop's time.

## Left for the mission file

Zones for single points (a team's guard or entry zone), the reveal of the first 10 cells of the path
(x 8..17) and of the channel, the sight of 7 after the alarm, and hiding the second set until TR_07.
