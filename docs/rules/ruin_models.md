# The rubble of destroyed buildings, set v6 (WP11.14l-1, WP11.14l-2)

Not a game rule: how the rubble that a destroyed structure leaves is built and painted. Nothing here reaches `sf_sim`; which
structure leaves rubble and how long it lies is `destruction.md`. Six models, each with its own image, from
`cargo run -p sf_model_gen -- --set v6 --only rubble`: `neutral_rubble_1x1`, `2x2`, `2x3` (WP11.14l-1) and `3x4`, `4x4`, `4x5`
(WP11.14l-2). `wrecks.ron` names them for those footprints; no footprint takes a heap of set v5 any more.

## What a heap is made of

`rubble_heap` in `tools/sf_model_gen/src/v6/structures/ruin.rs` is the shared piece; every number is in the `ruin` block of
`assets/design/structures_v6.ron` and checked on load; a bad one is refused by name.

* **The mound**: a low uneven dome. Its outline is torn (every point pulled in by a hash, three of every four a little more), and it runs
  out to the ground at the rim. There is no plate under it.
* **Walls**: the corners of the building that still stand, 600 to 2600 mm high (to 3000 mm on a large heap), each with an arm along x and one along z that
  falls away to about a third. The top is broken in teeth of different heights. Brick outside and plaster inside, or concrete.
* **Shards** of floor slab, tilted, their low edge in the heap.
* **Lumps** of brick, concrete and charred wood; most lie along the walls, thinning outwards, the rest anywhere on the heap.
* **Beams**: bent girders and straight charred timbers, their lowest end in the heap at the place of that end.
* **Corner stones**: four flat stones on the corners of the footprint, so that a heap is exactly as large as its footprint and
  the game does not stretch it.

### The large heaps (3x4, 4x4, 4x5)

Same piece, same budget, more ground: so larger pieces, not more of them. Four optional fields of a `heaps` row, which the
first three leave out (and so keep their bytes):

* `grow_permille`: slabs, girders and lumps this much bigger than the block's numbers (1500, 1700, 1900; lumps by half as much,
  girder sections likewise). Slabs of a grown heap are also darker (tone 640 to 890 against 820 to 986): the first three were
  too smooth and light.
* `humps`: (x, z per mille, radius mm, height mm): two big hills and, between them, a hollow (negative height), and a hill at
  the foot of two corners (three on 4x5) so that a wall stands in the heap and not beside it. Added to the mound's own relief; the
  mound never falls under 60 mm.
* The outline: a large heap's rim is rounder (the circle counts 70 per cent, not 40, against the rectangle) and is a line of
  lobes of uneven size: pulls (30 to 140 per mille of the radius) at eight anchors 3 to 5 points apart, a place that depends
  on the seed, the points between on the straight line; every third anchor reaches all the way out (a tongue of spill) and its
  neighbours are drawn in. No corner of the outline is sharper than about 110 degrees at any level
  (`the_outline_of_a_large_heap_has_no_sharp_corner_at_any_level`). The first three keep their torn rim. Not yet: an earth band of
  uneven width and loose bricks over it onto the grass.
* `rings`: one ring more at the finest level (four, so a hill of 4 m radius has the facets to show; falling, as the block's own), the others as the block.
* Walls up to 3000 mm (the check allows that only with `grow_permille` over 1000, else 2600): arms of 4 to 6.5 m, one corner of two arms that stands over 2.5 m, and
  one free wall (a single arm). Corners lie at 540 to 620 per mille of the half side, inside the torn outline.

Fires: three, four and five, each on a spot where in a ring of 0.8 m round it the surface drops by at most 0.5 m and no wall,
brick or concrete, stands within 1.2 m of it (to the wall's face) that is more than 0.3 m higher there. The game lights the
first two; round those the surface drops by at most 0.2 m (`the_fires_of_the_large_heaps_stand_on_open_ground`).

A coarser level takes the same outline points and the same walls, fewer of them, and keeps the largest shards.

## The paint

The mound has its own surface, `rubble` (`rubble_paint.rs`, numbers in `props_paint_v6.ron`): three layers of bricks and broken
concrete lying over one another, each piece with a lit and a dark edge and a shadow, more brick in some places than others,
dust in clouds. Towards the ground it turns to earth, so the rim has no hard edge. Round every fire the soot darkens all that lies
there. The alpha is 255 everywhere: rubble shows no player colour.

## Fires

`fx_fire_<n>` and `fx_smoke_<n>`, one pair per entry of `fires`: one on 1x1, two on 2x2, three on 2x3 and 3x4, four on 4x4,
five on 4x5. They are the same in every level. Each stands on the mound or on a slab shard at that spot, never on the tip of a
wall, a beam or a lump. The game (`wreck_fires` in `crates/sf_game/src/fx.rs`, `effects.md`) burns at the first two `fx_fire`
and lets the smoke rise from the first `fx_smoke`. The other flames stand round those two, no further off than a quarter of
the shorter side of the heap, and never more than `anchor_spread_m` (2 m, `sprites.ron`).

## Budget

That of decor, 1500 / 500 / 150 triangles.

| | LOD0 | LOD1 | LOD2 |
|---|---|---|---|
| 1x1 | 1428 | 470 | 78 |
| 2x2 | 1348 | 474 | 128 |
| 2x3 | 1338 | 470 | 128 |
| 3x4 | 1324 | 454 | 118 |
| 4x4 | 1374 | 478 | 128 |
| 4x5 | 1386 | 480 | 128 |

## What is pinned

* `tests/fast/ruin.rs`: the outline is ragged at every level (`the_outline_is_ragged_and_no_rectangle_at_any_level`); no
  plate (`no_plate_lies_under_the_heap`); walls over 1.5 m, two on the larger ones, at every level
  (`walls_of_the_building_still_stand`), their tops in uneven steps and slanted (`the_tops_of_the_walls_are_broken_unevenly`); no player colour (`a_heap_has_no_player_colour`); every fire on the mound and
  shards, within 0.3 m of them at the coarser levels, at most 0.5 m above them on a ring of 0.8 m, and 1.5 m from the next
  (`every_fire_stands_on_the_surface_and_big_heaps_have_more_than_one`); every beam with an end in the heap
  (`every_beam_has_an_end_in_the_heap`); the extent
  (`a_heap_reaches_exactly_as_far_as_its_footprint_at_every_level`); the triangles (`the_heaps_fit_the_budget_of_decor`); a bad
  block refused (`a_bad_block_is_refused`, `a_bad_paint_of_the_mound_is_refused`).
* On the large heaps: no corner of the outline sharper than 110 degrees
  (`the_outline_of_a_large_heap_has_no_sharp_corner_at_any_level`, at every level) and every fire on open ground
  (`the_fires_of_the_large_heaps_stand_on_open_ground`).
* `tests/pins/ruin.rs`: the bytes, two equal runs, the checker without a finding, no texel under alpha 255, the fires the engine
  loads, the rows of `wrecks.ron`.
* `crates/sf_game/src/wreck_looks.rs`: which footprint takes which file.
* `crates/sf_render/tests/gpu/rubble_pictures.rs`: each heap draws at three zooms and is not the heap it replaces; its ignored
  tests write the pictures.

## Gaps

* The image of a large heap is 1024 texels over 12 to 16 m by 16 to 20 m: coarser than on 2x3. Judged at zoom 0.12 (closest)
  the bricks of 4x4 and 4x5 are visibly blocky; tiling the surface or a 2048 image is the open fix.
* No window holes in the tall walls; the walls are slabs with broken tops.
* Only the first two fires of a heap burn: the third and later anchors of 2x3 and up are unused.
* The rim of a large heap is one even brown with few loose stones beyond it.
* Fire spots and girders are placed by hand against the built mesh; a changed seed or count needs them looked at again.
* A heap always lies the same way round: two destroyed buildings of one size look the same.
* The rubble is the same for every building of a footprint; a ruin of its own per structure is a later package.
* The heap is there at once: nothing collapses, and it goes at once when its time is over.
