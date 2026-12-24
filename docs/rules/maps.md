# The skirmish maps m3, m4 and m5 (WP15.1b-1)

Three original maps for two players, each with its own character, next to `m1` and `m2`
([`match.md`](match.md)). Flat, one material. One generator draws all three:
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

## What the tests check

`tools/sf_headless/tests/skirmish_maps.rs`, over all maps of the generator: the committed files equal what the
generator draws (terrain, heights, materials and `map.ron`); every cell equals its image; size, terrain counts, a
digest of all cells, start cells and crossing names are pinned; the protected cells are as before the outlines; each
own ore field is within 24 steps to its nearest ore cell of its start;
the starts reach each other on foot, on wheels and on tracks, also over each crossing alone, and closing every
crossing cuts the map (`m4`, `m5`; `m3` has none); a body 5 x 5 cells wide (wider than any unit) gets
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

## How to repeat

From the repository root, after `cargo build --release -p sf_headless`:

```text
# <map>: m3, m4 or m5; <seed>: a seed of the table
target/release/sf_headless tournament assets/matches/<map>_duel.ron --games 200 --profiles normal,normal --seed <seed>
```

## Gaps

- The maps have no trees, hedges, farms or other props; large grass areas are left open for them. The fairness
  numbers hold for the maps as they are; props that block ground will change them.
- For the props: `gen_map_props` knows the half turn and both mirrors ([`props.md`](props.md)), so `m4` can get
  mirrored props; the fairness numbers come from the `_duel` files, so the new measurement needs the props in those
  files too.
- Measured only computer against computer with the `normal` profile on both sides. Nothing is measured for a
  human player or for the other profiles.
- The computer player builds no shipyard, so `m5`'s water is untested in play; the tests check only that a
  shipyard can be placed.
