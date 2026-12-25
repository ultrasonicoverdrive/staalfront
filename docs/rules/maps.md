# The skirmish maps m3 to m7 (WP15.1b-1, WP15.1c, WP15.1d)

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
whose plots are in `docs/screenshots/wp15.1b-1/`).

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

Open land for large armies. Two ridges of rock lie on the diagonal from north-west to south-east, one in each half,
so that three broad ways join the bases: the middle gap, round the north-western end and round the south-eastern one.
Two spurs of hills stand in each half, loose rocks lie about, and one road from base to base runs over each outer way,
its corners cut. Each base has two ore fields of radius 4 on its north side (its half turn: south). There are eleven contested
fields and their images: 26 fields.

Terrain cells: grass 44424, road 1968, rock 2510, ore 1274.

Its crossing names are the three ways: `centre`, `north-west`, `south-east`; each is a rectangle whose closing shuts
that way.

## m7: wide river

A river twenty rows wide across the middle (y 102..121), wider round two islands. Four crossings, eight cells wide: a
bridge west of the western island, the route over that island (two bridges) and their half turns. From the river an
arm runs down the west side of base A and east below it (its half turn serves base B), so each base has water for a
shipyard. Each base has two ore fields to its north, and there are eleven contested fields and their images (24
fields, one of them on each island). Roads run from base to base over an island, with branches to the direct bridges.

Terrain cells: grass 38328, road 2098, water 7094, rock 632, ore 1218, bridge 806.

**Ships.** River and arms are one water; water that the noise or a road would cut off is turned into grass. A test
walks a body 8 cells wide on water and under bridges from the western edge of the river to the eastern one, past each
island on both sides, and down each arm. By the game's placement rule base A has 22 shipyard places and base B 122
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
(3), `m5` 44.5 % (18). `m5` had been accepted at that value (24-12-2026). All three maps are measured again once the
props (trees, hedges, farms; WP11.14g) stand on them; `m3` to `m5` have none yet.

## m6 and m7: fairness, length and cost

The method, the cap of 60,000 ticks and the targets are those above (on a confirmation seed: 45 to 55 % of the decided
games and under 10 % undecided). The search seeds were 458758, 777 and 999; the confirmation seed 3001, which no search
saw. **Neither map reaches the target.**

| map | seed | games | decided | site 0 : site 1 | site 0 share of decided | seat 0 won | undecided (all capped, no stalemate) | median / max ticks (decided) |
|---|---|---|---|---|---|---|---|---|
| m6 | 3001 | 200 | 167 | 92 : 75 | 55.1 % | 84 | 33 (16.5 %) | 16,977 / 59,853 |
| m6 | 458758 | 200 | 170 | 91 : 79 | 53.5 % | 94 | 30 (15.0 %) | 16,688 / 58,328 |
| m6 | 777 | 200 | 173 | 91 : 82 | 52.6 % | 85 | 27 (13.5 %) | 16,842 / 59,327 |
| m6 | 999 | 200 | 180 | 100 : 80 | 55.6 % | 75 | 20 (10.0 %) | 16,404 / 58,604 |
| m7 | 3001 | 200 | 190 | 115 : 75 | 60.5 % | 88 | 10 (5.0 %) | 14,582 / 56,140 |
| m7 | 458758 | 200 | 189 | 114 : 75 | 60.3 % | 95 | 11 (5.5 %) | 14,652 / 59,336 |
| m7 | 777 | 200 | 187 | 116 : 71 | 62.0 % | 94 | 13 (6.5 %) | 14,596 / 59,185 |
| m7 | 999 | 200 | 192 | 120 : 72 | 62.5 % | 97 | 8 (4.0 %) | 14,653 / 57,078 |

* **`m6`**: pooled over the search seeds 282 : 241 (53.9 %) with 77 of 600 undecided (12.8 %); over all four runs
  374 : 316 (54.2 %) with 110 of 800 undecided (13.8 %). The share is close; **too many games are undecided**.
* **`m7`**: pooled over the search seeds 350 : 218 (61.6 %) with 32 of 600 undecided (5.3 %); over all four runs
  465 : 293 (61.3 %) with 42 of 800 undecided (5.3 %). The undecided games are inside; **the south-west start wins too
  often**.

**Undecided games** are long, not stuck: with `--cap 150000`, 40 games of seed 3001 all ended on both maps (longest
122,875 ticks on `m6`, 125,239 on `m7`), and none of the runs above had a stalemate.

**Length.** The median is short for such large maps: about half of the decided `m6` games and four in five of `m7`'s
end by tick 20,000. A guess: the first wave that arrives often decides; this was not examined.

**Time per tick** (release, one process on an otherwise idle 4-core machine, `--games 40 --seed 458758`, wall time of
the games over their ticks; two passes): `m3` 19.8 and 20.0 us, `m5` 27.7 and 22.3 us, `m6` 50.0 and 46.0 us, `m7` 56.7
and 43.2 us. So about twice `m5`; the two passes differ by up to 31 %. The tool does not report peak object
counts.

**The search.** First rough maps: with the construction centres on (48, 172) and (172, 48), 15 of 16 `m6` games were
undecided at 60,000 ticks (5 of 16 still at 150,000), and `m7` (centres on (56, 172) and (164, 48)) had 7 of 16.
Where the two own fields lie moved this far more than the distance between the bases did (16 games per variant). Then
only the map was varied (place of the own fields, noise seed, and for `m7` the arms, islands and roads), never a unit,
a config value or the computer player: 16 games per candidate, then 40, then 200 on each search seed. No candidate
passed the gate of 47 to 53 % and under 8 % undecided, so the committed maps are the best of the last round, not
passing ones. The other `m6` finalist had 59.1 % with 48 of 600 undecided. The committed `m7` differs from the
candidate the search picked (which failed the structure tests) in a branch road and a few water cells; it was measured
again in full, and the table is that measurement.

**The east side (a hypothesis).** Every building's exit side is east, which does not turn with the map. The own fields
were therefore placed with their middle at about equal distance to the east and the west side of the centre. Whether
this helps was not measured on its own.

## How to repeat

From the repository root, after `cargo build --release -p sf_headless`:

```text
# <map>: m3 to m7; <seed>: a seed of a table
target/release/sf_headless tournament assets/matches/<map>_duel.ron --games 200 --profiles normal,normal --seed <seed>
```

## Gaps

- `m6` and `m7` miss the fairness target (above), and the computer builds no shipyard, so the water of `m7` is untested
  in play.
- The maps have no trees, hedges, farms or other props; large grass areas are left open for them. The fairness
  numbers hold for the maps as they are; props that block ground will change them.
- For the props: `gen_map_props` knows the half turn and both mirrors ([`props.md`](props.md)), so `m4` can get
  mirrored props; the fairness numbers come from the `_duel` files, so the new measurement needs the props in those
  files too.
- Measured only computer against computer with the `normal` profile on both sides. Nothing is measured for a
  human player or for the other profiles.
- The computer player builds no shipyard, so `m5`'s water is untested in play; the tests check only that a
  shipyard can be placed.
