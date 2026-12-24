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

Plots (one square per cell, `python3 tools/plot_map.py <map_dir> <match.ron> <out.png>`):
`docs/screenshots/wp15.1b-1/m3.png`, `m4.png`, `m5.png`.

## m3: open

Open grass with one large ore field of radius 5 in the middle and a square ring road round it, a road from
each base to the ring, six small rock blocks. Each base has two ore fields of radius 3; two more contested
fields of radius 3 lie in the other two corners. There is no passage that can be closed: the ring road is
ordinary open ground with a faster surface.

Terrain cells: grass 8480, road 370, rock 96, ore 270.

## m4: ridges

A line of rock ridges, eight cells thick, across the middle with three passes: west (7 cells), centre
(8 cells) and east (7 cells), a road through each. Each base has two ore fields of radius 3; before the passes
lie three contested fields of radius 3 on each side; two small rock blocks on each side.

Terrain cells: grass 8142, road 128, rock 656, ore 290.

## m5: delta

A river eight cells wide across the middle, splitting round an island with an ore field. Three crossings, six
cells wide: a bridge in the west, one in the east and the route over the island (two bridges). A sea eight
cells wide runs along the west edge south of the river and along the west half of the south edge; the other
side is its half turn. River and seas are one water body, and vessels pass under the bridges. Each base has two
ore fields of radius 4, each side has a neutral field of radius 3, and the island's field is the contested one.
Two rock blocks on each side.

Terrain cells: grass 9402, road 164, water 2436, rock 64, ore 298, bridge 180.

**Shipyards.** By the game's placement rule each start has at least one place for a shipyard (4 x 5, inside the
building radius of the construction centre) with water within the exit radius (4) of its exit cell. The exit
side of a shipyard is east for both players, so the half turn does not give the two sites the same places: the
south-west start builds towards the southern sea, the north-east start has the northern and the eastern one.
The computer player builds no shipyard, so the water does not enter the measured results below except as ground
that cannot be crossed.

## What the tests check

`tools/sf_headless/tests/skirmish_maps.rs`, over all maps of the generator: the committed files equal what the
generator draws (terrain, heights, materials and `map.ron`); every cell equals its image; size, terrain counts, a
digest of all cells, start cells and crossing names are pinned; each own ore field is near its own start;
the starts reach each other on foot, on wheels and on tracks, also over each crossing alone, and closing every
crossing cuts the map (`m4`, `m5`; `m3` has none); a body 5 x 5 cells wide (wider than any unit) gets
everywhere such a body fits, over each crossing alone, and every ground cell lies in an open 3 x 3 block; all
ore is reachable from both starts; the base rectangles are free of rock and water; every ground cell is within
45 steps of a start, an ore field or a crossing (the largest distance measured: `m3` 36, `m4` 41, `m5` 44);
the match files; a short duel per map is deterministic. For `m5` also: one water body, and a shipyard site per
start.

## Fairness

**Method.** A map is fair here when, of the decided games of the computer against itself, each start site wins
45 to 55 % and under 10 % stay undecided. No symmetry kind gives that by itself: the result of a layout is
very sensitive to single cells and nearly fixed per layout, so each map was found by a search. Variants of a
layout (bridge or pass places, ore offsets and radius, start cells, rocks) were screened with 16 games, the
promising ones with 40 to 200 games, on seeds 458758 and (`m3`, `m4`) 777. The chosen layout was ported to the
generator and then measured on the committed files with a seed the search never used: 999 first, and 1001 for
the second layout after the first one failed on 999. All three maps needed that second try. Only the map
was changed, never a unit, a config value or the computer player.

The samples are small against the sensitivity: a 40-game split is good to about 15 points either way, and a
200-game share to about 7 (95 %). So a measured 45 to 55 % does not prove that the true share lies there.

**Measured** (release build, `sf_headless tournament assets/matches/<name>_duel.ron --games 200
--profiles normal,normal --seed <seed>`, cap 60,000 ticks; factions and start sites on the 8-cycle of the
tool). Site 0 is the start of player 0 in the match file. Seed 1001 is the confirmation and the number that
counts; the search saw seed 458758, so that row is not independent.

| map | seed | games | decided | site 0 : site 1 | site 0 share of decided [95 %] | seat 0 won | undecided | median length (decided) |
|---|---|---|---|---|---|---|---|---|
| m3 | 1001 | 200 | 184 | 96 : 88 | 52.2 % [45.0, 59.3] | 101 | 16 (3 stalemate, 13 capped) | 37,020 ticks |
| m3 | 458758 | 200 | 186 | 102 : 84 | 54.8 % [47.7, 61.8] | 88 | 14 (6 stalemate, 8 capped) | 38,129 ticks |
| m4 | 1001 | 200 | 197 | 107 : 90 | 54.3 % [47.3, 61.1] | 107 | 3 (0 stalemate, 3 capped) | 33,787 ticks |
| m4 | 458758 | 200 | 199 | 106 : 93 | 53.3 % [46.3, 60.1] | 96 | 1 (0 stalemate, 1 capped) | 33,670 ticks |
| m5 | 1001 | 200 | 182 | 81 : 101 | 44.5 % [37.5, 51.8] | 92 | 18 (0 stalemate, 18 capped) | 35,384 ticks |
| m5 | 999 | 200 | 182 | 84 : 98 | 46.2 % [39.1, 53.4] | 97 | 18 (0 stalemate, 18 capped) | 32,535 ticks |
| m5 | 458758 | 200 | 187 | 91 : 96 | 48.7 % [41.6, 55.8] | 108 | 13 (0 stalemate, 13 capped) | 34,457 ticks |

**Rejected first layouts** (seed 999, 200 games, site 0 : site 1):

| map | result | undecided | what changed for the committed layout |
|---|---|---|---|
| m3 | 111 : 74, 60.0 % [52.8, 66.8] | 15 | a corner field from (78, 76) to (76, 74), a rock block three rows up |
| m4 | 89 : 110, 44.7 % [38.0, 51.7] | 1 | the start sites from (44, 81) to (46, 80) and their mirrors |
| m5 | 76 : 105, 42.0 % [35.0, 49.3] | 19 | the second rock block two cells north |

**Result.** `m3` and `m4` are inside the target on the fresh seed, `m5` is **just outside** it (below). The first
layouts of `m3` and `m5` looked even on the search seed and were not on the next, so read every share as "about
even in this sample", not as proven.

**The search for m3 and m4.** 24 variants of one factor at a time, then about 94 random variants and 50 small
changes of each map at 16 games, and about 15 of each in the second stage. Undecided games went with ore and
size: fields of radius 3 on 96 x 96 gave 0 to 3 undecided of 16, radius 5 or a larger map 7 to 16. That is why
both maps are at the small end. The cause inside the games was not traced.

For `m5` the three rows are 551 decided games, 256 : 295, a site 0 share of 46.5 % [42.3, 50.6], 49 of 600
undecided (8.2 %). The seed 458758 took part in the search and seed 999 rejected the first layout, so only
seed 1001 is fresh.

**The search for m5.** The first sketches (mirrored north to south, starts in the middle of an edge) gave 0 to
1 wins of 40 for one site. With a half turn and corner starts, about 125 layouts were screened (53 runs of 16
games, 64 of 40, 6 of 200). What moved the result most was the size of the island's ore field and the place of
the western bridge; the width of the sea had no measurable effect in the runs that varied only it.

Two confirmations on a fresh seed were tried. The first layout (second rock block at x 46..49, y 82..86) gave
87 : 99 (46.8 % for site 0) on seed 458758 and then 76 : 105 (42.0 % [35.0, 49.3], 19 undecided) on seed 999:
rejected. The committed layout moves that block two cells north.

**Result for m5:** on the fresh seed it is **outside the target by half a point** (44.5 % for site 0 against a
floor of 45 %); undecided is under 10 % on all three seeds. The other two seeds and the pooled share are
inside. The interval of every row covers 45 %, so these samples cannot tell this map from a fair one, nor
show that it is one. The search was stopped there; further tuning on 200-game samples would fit noise.

**Decision (24-12-2026).** `m5` is accepted as it is, at 44.5 %. All three maps are measured again once the props
(trees, hedges, farms; WP11.14g) stand on them, because props that block ground will move the balance; a map that is
then outside the target is adjusted at that point.

## How to repeat

From the repository root, after `cargo build --release -p sf_headless`:

```text
# <map>: m3, m4 or m5; <seed>: a seed of the table
target/release/sf_headless tournament assets/matches/<map>_duel.ron --games 200 --profiles normal,normal --seed <seed>
```

## Gaps

- The maps have no trees, hedges, farms or other props; large grass areas are left open for them. The fairness
  numbers hold for the maps as they are; props that block ground will change them.
- What WP11.14g needs to know: `m4` is mirrored north to south, so a scatter tool that knows only the half turn
  would give its two sites different props; and the fairness numbers come from the `_duel` files, so the new
  measurement needs the props in those files too.
- Measured only computer against computer with the `normal` profile on both sides. Nothing is measured for a
  human player or for the other profiles.
- The computer player builds no shipyard, so `m5`'s water is untested in play; the tests check only that a
  shipyard can be placed.
