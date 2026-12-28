# Campaign mission F1-M01, version 1 (WP12.8-1, WP12.8-5)

"Ashes at First Light", the first mission of the Meridian campaign, after `content/missions/F1-M01.md` (that
document leads). Build a base, take the camp at the junction, beat the patrol of 5:00 and the group of 10:00.

* The mission: `assets/missions/f1_m01.ron`. Play it from **Campaign** in the start menu (WP12.8-6,
  [`menus.md`](menus.md) "The campaign") or with `sf_game --match assets/missions/f1_m01.ron`.
* The map: `assets/maps/f1_m01`, drawn by
  `cargo run -p sf_headless --example gen_campaign_maps -- f1_m01 assets/maps/f1_m01`, props included.
* Tests: `tools/sf_headless/tests/mission_f1_m01.rs`; the pinned games
  `assets/scenarios/f1_m01_win.ron` and `f1_m01_idle.ron`.

## The map

64 x 64 cells, no symmetry. Outlines come from fixed integer noise (`gen_campaign_maps/shape.rs`), so nothing is a
rectangle and no road is straight, and the files are the same on every machine.

| what | where |
|---|---|
| start | south-west; construction centre on (6, 54), so that its middle is the document's (8, 56) |
| ore | 25 cells on a rise north of the start: 25 x 120 = the document's 3000 credits |
| roads | from the start to the crossroads at (32, 32), on to the east edge and to the north edge |
| camp | a ring of stone wall round the crossroads |
| farm | two ruined barns with broken walls between the ore and the road (ruins for the picture, `props_view.md`) |
| hills | rock in patches in the north, with the north road between them |

Terrain cells: grass 3563, road 205, rock 303, ore 25. Relief is gentle: the start and the junction are at height
0, the rise under the ore is at most 1.4 m, the hills in the north stay under 4 m. Height is for the picture only;
the simulation is flat.

**Ways into the camp.** Two gaps are open, south-west (25..29, 35..39) and east (36..40, 30..34); each alone lets a
vehicle three cells wide through. The north road is shut at the ring by a fence: infantry walks through it, wheels
do not, tracks crush it. With both gaps shut no vehicle gets in without crushing something.

**First contact.** A player who follows the road reaches the south-west gap. Beside the road on the way there stand
the walled farm (west) and a hedge from (27, 40) to (27, 47) (east), the nearest piece two cells from the mouth of
the gap: within rifle range (4 cells), so a squad can form up beside the road there. The nearest tank stands on (32, 33),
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

The player has 3000 credits, a construction centre and five riflemen.

| enemy | what | when |
|---|---|---|
| camp | 14 riflemen, 2 light tanks | from the start; a static opponent (`match.md`): holds its ground and fires back; a man who is shot calls those within 5 cells (`alert_allies`, `targeting.md`) |
| patrol (team `patrol`) | 4 riflemen, 1 light tank | 5:00, from the east edge |
| later groups (team `raid`) | 5 riflemen, 1 light tank | 10:00, then every 5:00 unless the last one still lives |

**The patrol** attack-moves down the road to the junction, stands guard there for 90 seconds beside what is left of
the camp, and then attack-moves on to the player's base. **The later groups** go through the junction to the base
without a stop. In the base both go round seven cells (`sweep_1` .. `sweep_7`) until they are dead. From one of the
seven or another a rifle reaches every place a barracks can stand on; the test reads the places from the orders of each team
(`the_round_through_the_base_reaches_every_place_for_a_barracks`), so no structure that keeps the player in the game
is out of their way. Teams and their orders: [`triggers.md`](triggers.md).

| trigger | when | does | document |
|---|---|---|---|
| `opening` | the start | MSG_01, MSG_02, reveals start and ore, objective A (`objective_a` 1) | TR_01 |
| `power_built`, `barracks_built` | a power plant, a barracks is finished | remembers it | TR_03 |
| `tutorial` | 3:00 (3600 ticks) and no power plant built | MSG_03 | TR_02 |
| `base_ready` | both built | `base_built`, MSG_04, reveals the junction, objective B (`objective_a` 2, `objective_b` 1) | TR_03 |
| `early_contact` | a player unit in the junction before the base stands | reveals the junction | TR_04 |
| `patrol_comes` | 5:00 (6000 ticks) | the patrol, MSG_05, MSG_06, reveals the east road | TR_05 |
| `patrol_falls` | the last of the patrol falls | `patrol_down` | TR_06 |
| `camp_1_down` .. `camp_16_down` | that one falls | counts it | TR_06 |
| `junction_clear` | base built, sixteen of the camp, the patrol and the first later group down, in any order | MSG_07, `evidence_m01_schedule`, `objective_b` 2, win | TR_06 |
| `overrun` | the construction centre falls and no barracks was built | MSG_08 | TR_07, TR_08 |
| `patrol_marches_on` | the patrol leaves the junction | MSG_09 | TR_09 |
| `raids_begin`, `raid_comes` | 10:00 (12000 ticks), then every 6000 ticks | a later group, unless the last one still lives | TR_10 |
| `raid_is_here` | a later group is on the map: its first order sets `raid_here` | MSG_10, one tick after the group | TR_10 |
| `raid_falls` | the last of the first later group falls | `raid_down` | TR_06 |
| `one_more` | camp and patrol are down before 10:00 | MSG_11 | TR_11 |
| `base_reminder` | 3:30 (4200 ticks) and every 3:30 after it, while the base is not built | objective A again | TR_12 |
| `hold_reminder` | base and camp are done and `raid_down` is not: as soon as that is so (from 2:00 on), then every 2:00 (2400 ticks) | what the player waits for | TR_13 |
| `camp_reminder` | base, patrol and `raid_down` are done and the camp is not: as soon as that is so (from 2:00 on), then every 2:00 (2400 ticks) | the camp is what is left | TR_14 |

**Reminders.** A message stands for eight seconds. The list of objectives says what to do, not what is still missing for it, so the three things
a player can wait for without knowing it are said again: the base that is not built, the groups that still come, and the camp that still
stands when both groups are beaten (`a_player_who_took_the_camp_early_hears_what_he_waits_for`,
`a_player_who_beat_camp_and_patrol_is_not_left_in_silence`, `a_player_without_a_base_hears_what_is_missing`,
`a_player_who_beat_both_groups_hears_that_the_camp_is_left`). A
reminder is one line under the others (up to four stand at once), and it does not take the place of a message that comes
with it, such as MSG_05 and MSG_06. The first reminder comes half a minute after MSG_03 and does not share its ticks with the patrol or
a later group in the first half hour. The second can come together with MSG_11, under it, as an objective stands under MSG_04. It stops when
the group of 10:00 has fallen; the third begins there and stops with the win. So the last word of a won mission is MSG_07.

**A group is announced when it is there.** `raid_comes` fires every five minutes whatever lives, and `SpawnTeam` does
nothing while the last group lives; the message hangs on the group's own first order
(`a_group_that_does_not_come_is_not_announced`).

**Why the win waits for the group of 10:00.** A stronger camp alone does not make the mission longer. A script that
puts all its money in 20 riflemen and attacks at once took every camp that was tried, up to 20 riflemen and 3 light
tanks, before 3:00, met the patrol on the road and had won at about 5:30. So the last group the win waits for comes
later. The groups after it do not hold the win up.

**Lost** when neither a construction centre nor a barracks of the player stands (a goal of the mission, not a
trigger). There is no other way to lose. The outpost has the victory goal `LastInMatch`: without it the fall of the
player would defeat him and decide nothing (found by `without_centre_and_barracks_the_mission_is_lost_with_its_message`).

**Nobody gets stuck.** A player without money, refinery and soldiers whose base still stands is ended by the patrol,
and when the patrol was beaten before, by the later groups, which never stop coming
(`a_player_with_nothing_left_after_the_patrol_is_not_stuck`).

Where version 1 differs from the document:

* `timer_patrol`, `timer_tutorial` and `patrol_arrived` are not variables: a trigger on the time does their work, and
  `patrol_down` can only be set once the patrol came.
* The camp counts as cleared when its sixteen are dead, wherever they fell; the document looks at who stands in the
  junction.
* An objective is said as a message that starts with "Objective: " when it comes, and stands in the list of objectives (below).
* The speaker is written in front of the text ("MIRA: ..."). The texts are the document's, word for word.
* The loss is simpler than TR_07 and TR_08: credits and living soldiers are not looked at.
* "Built" is remembered: a plant that is sold or destroyed later still counts, and so does a barracks. A player who
  loses the centre after having lost a barracks loses without MSG_08. That is the usual defeat, so most losses end without a
  spoken word; since WP12.8-8 the list shows the open objectives as failed. A message for every loss is still open.
* The camp radio is a hut without a rule, and the two barns of the farm are ruins to look at only: the rules take them for whole houses.
* What can be built (WP12.8-8): the roster of the mission file is the power plant, the barracks, the refinery, the rifleman and the harvester, as
  the document has it; the rest of the faction (the vehicle factory and the advanced defences among them) is not offered
  (`docs/rules/sidebar.md`, "What a mission offers"). The harvester has no tile and comes with the refinery.
* MSG_04 says "no entrenchments"; there are no sandbags; the tank traps are a road block on the east road.

**Objectives on the screen (WP12.8-8).** The mission file lists objective A (the base) and B (the junction), with the variables
`objective_a` and `objective_b` (0 hidden, 1 open, 2 done, 3 failed; `mission.md`). `opening` sets A open; `base_ready` sets A done and B open; the
win trigger sets B done. A new trigger `camp_reminder` (TR_14) says every two minutes, once the base stands and both groups have fallen but the camp has not,
that the camp is what is left (it keeps away from a won mission by `junction_clear`); the TR_13 text now names both groups. The texts of the list are the two
objective rows of `content/missions/F1-M01.md` word for word (`the_messages_are_the_documents_word_for_word`). A lost match shows the open ones as failed.
Tests: `the_objectives_follow_the_mission`, `a_player_who_beat_both_groups_hears_that_the_camp_is_left` (`mission_f1_m01.rs`).

**The pinned games.** Two games play the shipped mission on frozen definitions (`assets/scenarios/f1_m01_win_defs`):
`f1_m01_win`, by the commands of the ordinary player below, and `f1_m01_idle`, without a command. When the mission or
its props change, copy them to that directory and pin both games again. WP12.8-8 did that: the end ticks (12594, 11774) and the losses are the same, and
per tick the units (id, kind, owner, position, hit points) are the same as before; only the checksums moved, by the two new variables and the new
trigger (measured, see the PR); `print_the_commands_of_the_pinned_game` (an
ignored test) prints the commands. The other tests play the shipped data by state and pin no tick but the times of the
triggers.

**How long it takes**, played by scripts (1200 ticks are a minute). The scripts see the whole map and look round every
five seconds, so a human is slower and loses more.

| player | what he does | end | his losses |
|---|---|---|---|
| ordinary (`f1_m01_win`) | plant, barracks, refinery; up to 40 riflemen; holds the base against the patrol, takes the camp, beats the group of 10:00 | wins at tick 12934, 10:46 | 18 |
| no refinery | the same without income | wins at 10:36 | 17 |
| one early group | 20 or 27 riflemen, all at once at the camp (down before 3:00), then the patrol, then the group of 10:00 | wins (27 riflemen: 10:23) | 13 (27) |
| twenty early, with a refinery | attacks before the patrol comes | **loses** at 13:11 | 36 |
| careless | everybody runs to the camp alone, nobody at home | loses at 10:20 | all 30 |
| nobody (`f1_m01_idle`) | nothing | loses at tick 11774, 9:48 | all 5 |

The ticks of the first and the last row are pinned. Of the other rows the tests hold **who wins**, that the early groups
do not win before the group of 10:00 has fallen, and nothing else; their times and losses were measured on 28-12-2026,
with the camp calling its neighbours (`alert_allies: 5`). Before that the twenty early riflemen with a refinery won.

Against the patrol alone five riflemen kept at the base, with the fallen replaced, are enough (15 losses); twelve lose
four (measured once, no test).

**Known limits.** A reminder that comes in the last two seconds before a defeat without MSG_08 is the closing line of the
result screen. No trigger condition says "the mission is being lost", and WP12.8-8 added none: this is still open.

## Difficulty (WP12.8-9)

| | Easy | Normal | Hard |
|---|---|---|---|
| credits | 3500 | 3000 | 3000 |
| patrol | 6:30, 4 riflemen | 5:00, 4 riflemen and a tank | 4:00, 6 riflemen and a tank |
| extra group | none | none | 8:00, 4 riflemen (the win does not wait for it) |

The ordinary scripted player wins on all three (Easy at 10:40 losing 9, Hard at 11:16 losing 27); doing nothing loses
on all three. Scripts, not players: how hard each level feels is not measured.
