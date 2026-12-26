# The skirmish maps m3 to m7 (WP15.1b-1, WP15.1c, WP15.1d, WP15.1e)

Five original maps for two players, each with its own character, next to `m1` and `m2`
([`match.md`](match.md)). Flat, one material. `m3` to `m5` are small (96 or 112 cells a side), `m6` and `m7` large (224).
One generator draws all five:
`cargo run -p sf_headless --example gen_skirmish_maps -- <name> assets/maps/<name>`
(`tools/sf_headless/examples/gen_skirmish_maps/`, the layout of each map in its own module). Each map has two
match files: `<name>_ai` (the human, Meridian, against the `normal` computer player, Veyran) and `<name>_duel`
(both `normal`, for measuring), 4000 credits each. Play one with `sf_game --match m5_ai`; the player chooses
one in the menu ("Match against the computer", `docs/rules/menus.md` "The map choice"). No unit, weapon, building, config or profile number differs from `m1`.

Every feature is written together with its image under the map's symmetry, so the maps are symmetric by
construction. Start 0 is the site of player 0 in the match file.

| map | size | symmetry | start 0 / start 1 (construction centre) |
|---|---|---|---|
| `m3` open | 96 x 96 | half turn | (18, 80) south-west / (74, 12) north-east |
| `m4` ridges | 96 x 96 | mirror north to south | (46, 80) south / (46, 12) north |
| `m5` delta | 112 x 112 | half turn | (20, 88) south-west / (88, 20) north-east |
| `m6` open land ("Longridge Flats") | 224 x 224 | half turn | (48, 172) south-west / (172, 48) north-east |
| `m7` wide river ("Twin Eyot Reach") | 224 x 224 | half turn | (56, 160) south-west / (164, 60) north-east |

Plots (one square per cell, `python3 tools/plot_map.py <map_dir> <match.ron> <out.png>`): the current maps in
`docs/screenshots/wp15.1c/` (`m3_after.png` and so on; `before_after.png` side by side with the first version,
whose plots are in `docs/screenshots/wp15.1b-1/`); `m7` in `docs/screenshots/wp15.1d/`, `m6` in
`docs/screenshots/wp15.1e/` (its first layout in `wp15.1d/`).

## Outlines (WP15.1c)

The first version drew discs and rectangles. The outlines are now drawn with integer value noise from a fixed seed
per map (`SEED` in the map's module), so every run and machine gives the same cells. The shared drawing is in
`draw.rs`:

* `Canvas::patch` / `ore_patch`: a patch of an exact number of cells that grows from its middle, the nearest cell first
  with the distance bent by noise. Used for the ore fields and the loose rocks; a rock that would come out as a full
  rectangle gets one cell moved.
* `wander`: the offset of an edge along its length, for banks, coasts and the ridge of `m4`; `Canvas::calm` lets an
  edge wander less near a protected cell. The island of `m5` is an ellipse with noisy half axes.
* `Canvas::bent_road`: a road that moves by at most one cell per step (`m3` only; the roads of `m4` and `m5` lie mostly
  in protected cells and stay straight).
* `Canvas::path_road` (`m6`, `m7`): a road through named points, legs at any angle that wander a little, so corners
  are cut; it moves one cell along x or y at a time.
* `Canvas::fill_slivers`: ground that is no part of an open 3 x 3 block becomes rock or water (beside a protected cell
  the ground is widened instead).
* `Canvas::ragged`, a rectangle with cut corners and a rough edge, is there for later maps; no map uses it yet (a
  test draws one).

Everything is written through the canvas with its image, so the maps stay symmetric.

**Protected cells.** Cell for cell as before the outlines (a test holds a digest of each map's set): the construction
centres with 3 cells round them; the crossing rectangles of `m4`; for `m5` each bridge road with 3 cells round it, and
a quay by each base (x 9..32, y 97..108) and a piece of the western coast (x 5..8, y 79..84) with their half turns.
With these every shipyard place of the straight coast is still one (a test tries each of them on a base with its first
buildings); the wandering coast adds a few.
The crossing names, start cells, sizes and symmetries are as before.

A search can draw another seed without building again: `gen_skirmish_maps <name> <dir> <seed>`.

## m3: open

Open grass with one large ore field in the middle and a square ring road round it that bends lightly, a road from
each base to the ring, six irregular rocks. Each base has two ore fields; two more contested fields lie in the other
two corners. There is no passage that can be closed: the ring road is ordinary open ground with a faster surface.

Terrain cells: grass 8484, road 370, rock 96, ore 266. The rims of the ore fields are bent less than on the other
maps (`ORE_ROUGH`): with the rougher rim the computer left about twice as many games undecided.

## m4: ridges

A line of rock ridges with ragged sides across the middle with three passes: west (7 cells), centre (8 cells) and
east (7 cells), a road through each. The pass walls are straight, because the crossing rectangles are protected. Each
base has two ore fields; before the passes lie three contested fields on each side; two small rocks on each side.

Terrain cells: grass 8102, road 128, rock 696, ore 290.

## m5: delta

A river with wandering banks across the middle, wider towards the sea, splitting round an island with an ore field.
Three crossings, six cells wide: a bridge in the west, one in the east and the route over the island (two bridges). A
sea with a wandering coast runs along the west edge south of the river and along the west half of the south edge; the
other side is its half turn. River and seas are one water body, and vessels pass under the bridges. Each base has two
ore fields, each side has a neutral field, and the island's field is the contested one. Two rocks on each side.

Terrain cells: grass 9286, road 164, water 2552, rock 64, ore 298, bridge 180.

**Shipyards.** By the game's placement rule each start has at least one place for a shipyard (4 x 5, inside the
building radius of the construction centre) with water within the exit radius (4) of its exit cell. The exit
side of a shipyard is east for both players, so the half turn does not give the two sites the same places: the
south-west start builds towards the southern sea, the north-east start has the northern and the eastern one.
The computer player builds no shipyard, so the water does not enter the measured results below except as ground
that cannot be crossed.

## m6: open land

Open land for large armies. Two ridges of rock lie on the diagonal from north-west to south-east, one in each half, so
that three broad ways join the bases: the middle gap, round the north-western end and round the south-eastern one. Two
spurs of hills stand in each half, loose rocks lie about, and one road from base to base runs over each outer way, its
corners cut. Each base has two ore fields of radius 4 on its north side (its half turn: south). There are eleven
contested fields and their images: 26 fields.

Terrain cells: grass 44336, road 2000, rock 2566, ore 1274.

Its crossing names are the three ways: `centre`, `north-west`, `south-east`; each is a rectangle whose closing shuts
that way.

## m7: wide river

A river twenty rows wide across the middle (y 102..121), wider round two islands. Four crossings, eight cells wide: a
bridge west of the western island, the route over that island (two bridges) and their half turns. From the river an
arm runs down the west side of base A and east below it (its half turn serves base B), so each base has water for a
shipyard. Each base has two ore fields on its north side (its half turn: south). The road is drawn after the ore: of
the 49 cells of a field it leaves 44 of the one and 27 of the other, which it cuts in two (21 and 6 cells). So a base
has 71 cells of own ore here, against 98 on `m6`. There are eleven contested fields and their images (24 fields, one
of them on each island). Roads run from base to
base over an island, with branches to the direct bridges.

Terrain cells: grass 38504, road 2078, water 7006, rock 626, ore 1180, bridge 782.

**Ships.** River and arms are one water; water that the noise or a road would cut off is turned into grass. A test
walks a body 8 cells wide on water and under bridges from the western edge of the river to the eastern one, past each
island on both sides, and down each arm. By the game's placement rule base A has 46 shipyard places and base B 139
(pinned): the exit side of a shipyard is east for both, so the half turn does not give the two the same places. The
computer player builds no shipyard.

## What the tests check

For `m6` and `m7` too: each way of `m6` takes a body 12 cells wide and each crossing of `m7` one 6 cells wide, alone;
`m7` has the channel and the island crossings above; a road one cell wide is in one piece. The size range is a column
of the test's table per map, and the protected cells of `m6` and `m7` pin the committed cells (there is no older
version of them). The limits of `m3` to `m5` are unchanged, and the dead-corner limit of 45 steps and the 24 steps to
own ore hold for the large maps too. The test binary took 2.0 s before (14 tests) and 6.1 s with the two new maps and
five new tests (19 tests, debug build, one machine).

`tools/sf_headless/tests/skirmish_maps.rs`, over all maps of the generator: the committed files equal what the
generator draws (terrain, heights, materials and `map.ron`); every cell equals its image; size, terrain counts, a
digest of all cells, start cells and crossing names are pinned; the protected cells are as before the outlines; each
own ore field is within 24 steps to its nearest ore cell of its start;
the starts reach each other on foot, on wheels and on tracks, also over each crossing alone, and closing every
crossing cuts the map (every map but `m3`, which has none); a body 5 x 5 cells wide (wider than any unit) gets
everywhere such a body fits, over each crossing alone, and every ground cell lies in an open 3 x 3 block; all
ore is reachable from both starts; the base rectangles are free of rock and water; every ground cell is within
45 steps of a start, an ore field or a crossing;
the match files; a short duel per map is deterministic. For `m5` also: one water body, and every shipyard
place of the straight coast.

## Fairness

**Method.** A map is fair here when, of the decided games of the computer against itself, each start site wins
45 to 55 % and under 10 % stay undecided. No symmetry kind gives that by itself: the result of a layout is
very sensitive to single cells and nearly fixed per layout, so each map was found by a search: first for the layout
(bridge or pass places, ore offsets and radius, start cells, rocks; WP15.1b-1), then over the outlines (WP15.1c). Only
the map was changed, never a unit, a config value or the computer player.

The samples are small against the sensitivity: a 40-game split is good to about 15 points either way, and a
200-game share to about 7 (95 %). So a measured 45 to 55 % does not prove that the true share lies there.

**Measured** (release build, `sf_headless tournament assets/matches/<name>_duel.ron --games 200
--profiles normal,normal --seed <seed>`, cap 60,000 ticks; factions and start sites on the 8-cycle of the
tool), on the committed files. Site 0 is the start of player 0 in the match file. The search saw seeds 458758 and
777; seeds 2001, 2002 and 2003 are confirmations that no search saw.

| map | seed | games | decided | site 0 : site 1 | site 0 share of decided [95 %] | seat 0 won | undecided (stalemate, capped) | median length (decided) |
|---|---|---|---|---|---|---|---|---|
| m3 | 2001 | 200 | 191 | 92 : 99 | 48.2 % [41.2, 55.2] | 108 | 9 (1, 8) | 37,609 ticks |
| m3 | 458758 | 200 | 191 | 92 : 99 | 48.2 % [41.2, 55.2] | 108 | 9 (0, 9) | 38,323 ticks |
| m3 | 777 | 200 | 187 | 87 : 100 | 46.5 % [39.5, 53.7] | 89 | 13 (0, 13) | 37,911 ticks |
| m4 | 2001 | 200 | 197 | 107 : 90 | 54.3 % [47.3, 61.1] | 92 | 3 (0, 3) | 34,116 ticks |
| m4 | 458758 | 200 | 195 | 102 : 93 | 52.3 % [45.3, 59.2] | 96 | 5 (0, 5) | 33,754 ticks |
| m4 | 777 | 200 | 194 | 103 : 91 | 53.1 % [46.1, 60.0] | 83 | 6 (0, 6) | 33,100 ticks |
| m5 | 2003 | 200 | 178 | 109 : 69 | 61.2 % [53.9, 68.1] | 85 | 22 (1, 21) | 30,421 ticks |
| m5 | 2002 | 200 | 180 | 96 : 84 | 53.3 % [46.1, 60.5] | 89 | 20 (1, 19) | 35,085 ticks |
| m5 | 458758 | 200 | 192 | 103 : 89 | 53.6 % [46.6, 60.6] | 105 | 8 (0, 8) | 35,167 ticks |
| m5 | 777 | 200 | 187 | 101 : 86 | 54.0 % [46.9, 61.0] | 84 | 13 (0, 13) | 33,563 ticks |

(The two `m3` rows with 92 : 99 are different games with the same totals.)

**`m4` measured again (WP15.1g, 25-12-2026)**, because one run of 200 games with the computer player of WP9.7a had given 58.1 % (seed 3002, `ai.md`).
The same command on `main` at `2ee33c87`; the four seeds were fixed before the first was played, and all four count:

| map | seed | games | decided | site 0 : site 1 | site 0 share of decided [95 %] | seat 0 won | undecided (stalemate, capped) | median length (decided) |
|---|---|---|---|---|---|---|---|---|
| m4 | 6001 | 200 | 199 | 105 : 94 | 52.8 % [45.8, 59.6] | 102 | 1 (0, 1) | 33,261 ticks |
| m4 | 6002 | 200 | 197 | 104 : 93 | 52.8 % [45.8, 59.6] | 92 | 3 (0, 3) | 32,793 ticks |
| m4 | 6003 | 200 | 192 | 105 : 87 | 54.7 % [47.6, 61.6] | 91 | 8 (0, 8) | 33,455 ticks |
| m4 | 6004 | 200 | 197 | 109 : 88 | 55.3 % [48.4, 62.1] | 92 | 3 (0, 3) | 34,315 ticks |

Together 423 : 362, **53.9 %** [50.4, 57.3], 15 of 800 undecided (1.9 %). Inside the target of 45 to 55 %, so the map stays as it is. A small advantage for
the south start is likely (it is above half in every run of `m4` in this file), and a true share above 55 % is not excluded.

**Result.** `m3` and `m4` are inside the target on the fresh seed. **`m5` is not.** On its last fresh seed (2003) site 0
won 61.2 % and 22 of 200 games stayed undecided. The run before it (2002) was inside on the share and just out on the
undecided games (10.0 %, the target is under 10 %). The two fresh seeds together are 205 : 153, 57.3 % [52.1, 62.3], 42 of
400 undecided; all four runs 409 : 328, 55.5 % [51.9, 59.0], 63 of 800 undecided (7.9 %). So the south-west start has an
advantage that the search seeds did not show. The search was stopped there, at three confirmations: a fourth would
pick the kindest seed.

The rows of `m5` are played on the committed file. Seeds 2002, 458758 and 777 were first played before the last shipyard
places were put back in the coast. Played again after that, 2002 gave the same games one by one and the other two the same
totals and lengths; the computer probably never uses that strip.

**Rejected on the fresh seed.** The first `m5` outline that passed the search (seed 71 of the drawing: 193 : 182 over
458758 and 777) gave 107 : 75 on seed 2001, 58.8 % [51.5, 65.7], 18 undecided. The committed outline (seed 5) had not passed
the search's own gate of 47 to 53 % (53.8 % on the search seeds).

**The search.** Only the noise seed of each map was varied (and for `m3` the roughness and size of the ore fields),
never a unit, a config value or the computer player: per candidate 16 games, then 40, then 200 on each of 458758 and
777, with a pooled share of 47 to 53 % and under 8 % undecided to go on. Candidates at 16 games: `m3` 131 over three
versions of the drawing, `m4` 60, `m5` 252. `m3` was short of candidates that leave few games undecided.

**Before the outlines** (WP15.1b-1, site 0 share on its fresh seed 1001): `m3` 52.2 % (16 undecided), `m4` 54.3 %
(3), `m5` 44.5 % (18). `m5` had been accepted at that value (24-12-2026). All three have props since WP15.1h; see
"With props (WP15.1h)" for the measurement with them.

## m6 and m7: fairness, length and cost

**`m6` was searched again (WP15.1e, 25-12-2026)** with the computer player of WP9.7a, whose attack patience grows with the distance
([`ai.md`](ai.md), "Attack patience by distance (WP9.7a)"). With it site 0 won only 12.1 % on the layout of WP15.1d. The ore and the starts stayed where
they were; only the noise seed of the outlines changed (15 to 1). Released build, `normal` against `normal`, cap 60,000 ticks:

| map | seed | games | decided | site 0 : site 1 | site 0 share of decided [95 %] | seat 0 won | undecided (stalemate, capped) | median / max ticks (decided) |
|---|---|---|---|---|---|---|---|---|
| m6 | 3002 | 200 | 193 | 82 : 111 | **42.5 %** [35.7, 49.5] | 96 | 7 (4, 3) | 19,543 / 59,209 |
| m6 | 3003 | 200 | 187 | 96 : 91 | 51.3 % [44.2, 58.4] | 107 | 13 (2, 11) | 20,400 / 59,795 |
| m6 | 5001 | 200 | 190 | 95 : 95 | 50.0 % [43.0, 57.0] | 100 | 10 (1, 9) | 19,625 / 57,962 |
| m6 | 5002 | 200 | 193 | 99 : 94 | 51.3 % [44.3, 58.3] | 101 | 7 (3, 4) | 19,402 / 59,530 |
| m6 | 458758 | 200 | 188 | 106 : 82 | 56.4 % [49.2, 63.3] | 92 | 12 (2, 10) | 20,032 / 58,887 |
| m6 | 777 | 200 | 191 | 100 : 91 | 52.4 % [45.3, 59.3] | 101 | 9 (2, 7) | 20,139 / 58,239 |
| m6 | 999 | 200 | 195 | 88 : 107 | 45.1 % [38.3, 52.1] | 91 | 5 (0, 5) | 19,004 / 57,449 |

* **Fresh seeds** (3002, 3003, 5001, 5002; chosen before the first of them was played, all four count): 372 : 391, **48.8 %** [45.2, 52.3], 37 of 800
  undecided (4.6 %), 10 of them stalemates. That meets the target of 45 to 55 % and under 10 % undecided. Seed 3002 alone is outside it.
* Search seeds (458758, 777, 999): 294 : 280, 51.2 % [47.1, 55.3], 26 of 600 undecided.
* **The search.** The 124 layouts of `m6` that pass the structure tests: 16 games each on 458758; the 21 within 34 to 66 % 48 more on 777; the best 10
  with few undecided 200 on each search seed. Gate as before (47 to 53 %, under 8 % undecided). Two passed, seed 1 and seed 20 of the same ore places;
  the one nearer to even (51.2 % against 48.0 %) was taken and is the only one that saw a fresh seed.
* **The balance hangs on small things.** Outlines that differ only in the noise seed give shares from 12 to 94 % in the 16-game round (same ore places, 16 seeds). So a
  change of the computer player, of the units or of the map (props) can tip `m6` again; measure it after each.
* The stalemates (10 of 800) were not looked into; those of WP15.1d were bankrupt computer players.

`m7` was not changed: with the computer player of WP9.7a it is even (484 : 510 over 1,000 games, 48.7 %, 6 undecided; the table in `ai.md`).

### The first search (WP15.1d)

**These tables and the text up to "How to repeat" are from before WP9.7a.** The `m6` rows are of its old layout. The layouts were searched with the fixed
attack patience, under which a march across these maps was often given up short of the target.

| map | seed | games | decided | site 0 : site 1 | site 0 share of decided [95 %] | seat 0 won | undecided (stalemate, capped) | median / max ticks (decided) |
|---|---|---|---|---|---|---|---|---|
| m6 | 3002 | 200 | 189 | 100 : 89 | 52.9 % [45.8, 59.9] | 95 | 11 (6, 5) | 27,995 / 54,280 |
| m6 | 458758 | 200 | 194 | 94 : 100 | 48.5 % [41.5, 55.4] | 105 | 6 (4, 2) | 18,647 / 56,043 |
| m6 | 777 | 200 | 184 | 88 : 96 | 47.8 % [40.7, 55.0] | 92 | 16 (11, 5) | 18,083 / 59,468 |
| m6 | 999 | 200 | 186 | 93 : 93 | 50.0 % [42.9, 57.1] | 95 | 14 (5, 9) | 27,538 / 57,878 |
| m7 | 3002 | 200 | 196 | 109 : 87 | **55.6 %** [48.6, 62.4] | 108 | 4 (0, 4) | 18,711 / 59,396 |
| m7 | 3003 | 200 | 198 | 103 : 95 | 52.0 % [45.1, 58.9] | 96 | 2 (0, 2) | 18,073 / 54,283 |
| m7 | 458758 | 200 | 197 | 99 : 98 | 50.3 % [43.3, 57.2] | 100 | 3 (0, 3) | 18,003 / 59,354 |
| m7 | 777 | 200 | 198 | 105 : 93 | 53.0 % [46.1, 59.9] | 105 | 2 (0, 2) | 18,340 / 57,128 |
| m7 | 999 | 200 | 198 | 108 : 90 | 54.5 % [47.6, 61.3] | 114 | 2 (0, 2) | 18,695 / 56,233 |

* **`m6`** meets the target on its first fresh seed: 52.9 %, 5.5 % undecided. Search seeds together 275 : 289 (48.8 %),
  36 of 600 undecided (6.0 %).
* **`m7`** missed it by 0.6 points on its first fresh seed (3002). Seed 3003 was played because of that miss, and met it.
  Both fresh seeds together give 212 : 182 (53.8 % [48.9, 58.7], so a true share above 55 % is not excluded) with 6 of 400 undecided (1.5 %), inside the target. Search seeds together 312 : 281 (52.6 %), 7 of
  600 undecided (1.2 %). A small advantage for the south-west start is likely.

**Games that do not end.** 40 games per map of seed 3002 with `--cap 150000`: on `m7` all ended (the longest after
77,249 ticks); on `m6` 37 ended, one was still fighting and **two had stood still for more than 10,000 ticks**. All 26
stalemates of the `m6` table were played again and looked into. In 25 of them both players had at most 1 credit and no
harvester at work: the harvesters are dead, or (8 games) the refinery was destroyed and its replacement is placed but
cannot be paid, and a harvester waits beside it. In the last one mining still went on. So the terrain blocks nobody:
the computer player has no way back from bankruptcy, and here it happens to both in the same game. That is a gap of
the computer player, not repaired in this package.

**Length.** About half of the decided games on both maps end by tick 20,000 (`m6` 367 of 753, `m7` 568 of 987).

**Time per tick** (release, one process on a 4-core machine, `--games 40 --seed 458758`, wall time of the games over
their ticks; two passes): `m3` 24.7 and 24.9 us, `m5` 30.0 and 27.7 us, `m6` 68.1 and 52.7 us, `m7` 65.3 and 50.4 us.
So about twice `m5`. The tool does not report peak object counts.

**The search.** Only the map was varied (place of the two own fields, the first contested field, noise seed), never a
unit, a config value or the computer player. A first round of layouts had one own field on each side of the centre or
beside it; its best were measured in full and rejected: `m6` 374 : 316 (54.2 %) with 110 of 800 undecided (13.8 %) and
`m7` 465 : 293 (61.3 %) with 42 of 800 undecided (5.3 %), both on 3001, 458758, 777 and 999. With both own fields on
the north side far fewer games stayed undecided, so the second round kept them there: 124 layouts of `m6` and 155 of `m7`
that pass the structure tests, each 16 games, the better ones 48 more, and the best 4 of `m6` and 18 of `m7` 200 games on
each search seed. The gate was 47 to 53 % and under 8 % undecided. One layout of each map passed and is the committed
one. For `m7` the place of the first contested field made no difference at all to the results.

## How to repeat

From the repository root, after `cargo build --release -p sf_headless`:

```text
# <map>: m3 to m7; <seed>: a seed of a table
target/release/sf_headless tournament assets/matches/<map>_duel.ron --games 200 --profiles normal,normal --seed <seed>
```

## With props (WP15.1h)

The `_ai` matches of `m3`, `m4`, `m5` and `m7` name `props.ron` ([`props.md`](props.md)); `m6_ai` and the `_duel`
files do not. Measured with a scratch copy of
the duel file that names the props, `--profiles normal,normal`, seeds 3002, 458758, 777 and 999; the share is of the
decided games.

| map | games | site 0 : site 1 | site 0 share | undecided | without props |
|---|---|---|---|---|---|
| m3 | 800 | 323 : 435 | 42.6 % | 42 | 47.6 % (200 games) |
| m4 | 600 (no seed 3002) | 302 : 291 | 50.9 % | 7 | 53.9 % (800 games) |
| m5 | 800 | 347 : 369 | 48.5 % | 84 | 52.7 % (200 games) |
| m6 (not shipped) | 408 | 228 : 152 | 60.0 % | 28 | 48.8 % (800 games) |
| m7 | 800 | 415 : 364 | 53.3 % | 21 | 48.7 % (1,000 games) |

`m3` is outside the 45 to 55 % target above; this is accepted for now. So is `m5` with 10.5 games in 100 without a winner, just over
the 10 of [`props.md`](props.md). `m6` has no props: it is very sensitive to them.
A full scatter (the numbers of the other maps) gave site 0 89.2 % of 557 decided games, and the thin scatter with
woods, farms and fields by hand round the border, the row above, still 60.0 %. It stays bare for now.

## Gaps

- On `m6` 10 of 800 fresh games stand still (WP15.1e), not looked into. The computer builds no shipyard, so the water of `m7` is untested in play.
- The fairness numbers of the sections above are of the maps without props; with props see "With props (WP15.1h)".
- Measured only computer against computer with the `normal` profile on both sides. Nothing is measured for a
  human player or for the other profiles.
- The computer player builds no shipyard, so `m5`'s water is untested in play; the tests check only that a
  shipyard can be placed.
