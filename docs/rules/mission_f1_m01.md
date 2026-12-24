# Campaign mission F1-M01, version 0 (WP12.8-1)

"Ashes at First Light", the first mission of the Meridian campaign, after `content/missions/F1-M01.md` (that
document leads). Version 0 is playable from start to win: build a base, take the camp at the junction. **There is
no patrol yet**: its teams need WP10.3b.

* The mission: `assets/missions/f1_m01.ron`. Play it from **Campaign** in the start menu (WP12.8-6,
  [`menus.md`](menus.md) "The campaign") or with `sf_game --match assets/missions/f1_m01.ron`.
* The map: `assets/maps/f1_m01`, drawn by
  `cargo run -p sf_headless --example gen_campaign_maps -- f1_m01 assets/maps/f1_m01`, props included.
* Tests: `tools/sf_headless/tests/mission_f1_m01.rs`; the pinned game `assets/scenarios/f1_m01_win.ron`.

## The map

64 x 64 cells, no symmetry. Outlines come from fixed integer noise (`gen_campaign_maps/shape.rs`), so nothing is a
rectangle and no road is straight, and the files are the same on every machine.

| what | where |
|---|---|
| start | south-west; construction centre on (6, 54), so that its middle is the document's (8, 56) |
| ore | 25 cells on a rise north of the start: 25 x 120 = the document's 3000 credits |
| roads | from the start to the crossroads at (32, 32), on to the east edge and to the north edge |
| camp | a ring of stone wall round the crossroads |
| farm | two barns with broken walls between the ore and the road |
| hills | rock in patches in the north, with the north road between them |

Terrain cells: grass 3563, road 205, rock 303, ore 25. Relief is gentle: the start and the junction are at height
0, the rise under the ore is at most 1.4 m, the hills in the north stay under 4 m. Height is for the picture only;
the simulation is flat.

**Ways into the camp.** Two gaps are open, south-west (25..29, 35..39) and east (36..40, 30..34); each alone lets a
vehicle three cells wide through. The north road is shut at the ring by a fence: infantry walks through it, wheels
do not, tracks crush it. With both gaps shut no vehicle gets in without crushing something.

**First contact.** A player who follows the road reaches the south-west gap. Beside the road on the way there stand
the walled farm (west) and a hedge from (27, 40) to (27, 47) (east), the nearest piece two cells from the mouth of
the gap: within rifle range (4 cells), so a squad can form up beside the road there. The tank stands on (32, 33),
more than seven cells from the mouth of the gap. **It is cover for the eye only**: a shot is not stopped by a prop
or a wall and there is no line of sight in the rules (`projectiles.md`), so what protects is the distance. The hedge does stop
vehicles on wheels.

**Props** (326): 127 trees, among them saplings, in copses; hedgerows and fences along the roads and over the
fields; four tank traps on the shoulders of the east road; loose rock at the foot
of the outcrops; the radio hut in the camp is a prop. None stands in the yard (3..15, 46..60), on a starting unit,
or so that it shuts in a free cell.

The props come from this generator and not from `assets/design/map_props.ron` (`props.md`): that tool scatters over
symmetrical maps and has no stone wall or tank traps. `gen_skirmish_maps/draw.rs` is not used either: its
canvas always mirrors and is flat.

## The mission

The player has 3000 credits, a construction centre and five riflemen. The camp has six riflemen and a light tank;
it is a static opponent (`match.md`): it holds its ground and fires back.

| trigger | when | does | document |
|---|---|---|---|
| `opening` | the start | MSG_01, MSG_02, reveals start and ore, objective A | TR_01 |
| `power_built`, `barracks_built` | a power plant, a barracks is finished | remembers it | TR_03 |
| `tutorial` | 3:00 (3600 ticks) and no power plant built | MSG_03 | TR_02 |
| `base_ready` | both built | `base_built`, MSG_04, reveals the junction, objective B | TR_03 |
| `early_contact` | a player unit in the junction before the base stands | reveals the junction | TR_04 |
| `camp_1_down` .. `camp_7_down` | that one falls | counts it | TR_06 |
| `junction_clear` | base built and seven down, in either order | MSG_07, `evidence_m01_schedule`, win | TR_06 |
| `overrun` | the construction centre falls and no barracks was built | MSG_08 | TR_07, TR_08 |

**Lost** when neither a construction centre nor a barracks of the player stands (a goal of the mission, not a
trigger). There is no other way to lose. The outpost has the victory goal `LastInMatch`: without it the fall of the
player would defeat him and decide nothing (found by `without_centre_and_barracks_the_mission_is_lost_with_its_message`).

**Known gap: a player can get stuck.** Without money, without a refinery and with all soldiers dead, while the
construction centre or a barracks still stands, the mission is neither won nor lost: nothing attacks the base in
version 0. Only selling the base or starting again ends it. The patrol that marches on to the base (package 5) closes
this.

Where version 0 differs from the document:

* No patrol, so no `timer_patrol`, TR_05, MSG_05 and MSG_06; the win does not wait for it. The zones `east_road` and
  `farm_walls` are there for it. MSG_07 speaks of "both groups" already.
* Objective B reads "Secure the road junction."; "and hold it against the eastern patrol" comes with the patrol.
* Objectives are messages that start with "Objective: ". There is no list of objectives yet.
* The speaker is written in front of the text ("MIRA: ..."). The texts are the document's, word for word.
* The loss is simpler than TR_07 and TR_08: credits and living soldiers are not looked at.
* "Built" is remembered: a plant that is sold or destroyed later still counts, and so does a barracks. A player who
  loses the centre after having lost a barracks loses without MSG_08.
* The camp radio is a hut without a rule.
* No limit on what can be built. The document allows a power plant, a barracks, a refinery, riflemen and a harvester
  and locks the rest, the vehicle factory and the advanced defences among them; version 0 offers all that the faction
  has (package 8).
* MSG_04 says "no entrenchments"; there are no sandbags; the tank traps are a road block on the east road.

**The pinned game.** `f1_m01_win` plays the shipped mission on frozen definitions
(`assets/scenarios/f1_m01_win_defs`): plant, barracks, fifteen riflemen, one attack through the south-west gap. When
the mission or its props change, copy them to that directory and pin the game again. The other tests play the
shipped data by state and pin no tick except the 3600 of the reminder.

**How long it takes.** The scripted win ends at tick 2929, about 2.5 minutes of play, and the player loses 4 units
on the way (counted as entities that leave the player's snapshot; pinned by `the_script_wins_in_the_pinned_tick`).
That is far under the 10 to 15 minutes of the document: the patrol at 5:00 and a stronger camp (package 5) are what
bring it there. Doing nothing for twelve minutes decides nothing (`doing_nothing_for_twelve_minutes_leaves_the_mission_open`).
