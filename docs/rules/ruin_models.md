# The rubble of destroyed buildings, set v6 (WP11.14l-1)

Not a game rule: how the rubble that a destroyed structure leaves is built and painted. Nothing here reaches `sf_sim`; which
structure leaves rubble and how long it lies is `destruction.md`. Three models, each with its own image, from
`cargo run -p sf_model_gen -- --set v6 --only rubble`: `neutral_rubble_1x1`, `neutral_rubble_2x2` and `neutral_rubble_2x3`.
`wrecks.ron` names them for those footprints; 3x4, 4x4 and 4x5 still take the heaps of set v5.

## What a heap is made of

`rubble_heap` in `tools/sf_model_gen/src/v6/structures/ruin.rs` is the shared piece; every number is in the `ruin` block of
`assets/design/structures_v6.ron` and checked on load; a bad one is refused by name.

* **The mound**: a low uneven dome. Its outline is torn (every point pulled in by a hash, three of every four a little more), and it runs
  out to the ground at the rim. There is no plate under it.
* **Walls**: the corners of the building that still stand, 600 to 2600 mm high, each with an arm along x and one along z that
  falls away to about a third. The top is broken in teeth of different heights. Brick outside and plaster inside, or concrete.
* **Shards** of floor slab, tilted, their low edge in the heap.
* **Lumps** of brick, concrete and charred wood; most lie along the walls, thinning outwards, the rest anywhere on the heap.
* **Beams**: bent girders and straight charred timbers, their lowest end in the heap at the place of that end.
* **Corner stones**: four flat stones on the corners of the footprint, so that a heap is exactly as large as its footprint and
  the game does not stretch it.

A coarser level takes the same outline points and the same walls, fewer of them, and keeps the largest shards.

## The paint

The mound has its own surface, `rubble` (`rubble_paint.rs`, numbers in `props_paint_v6.ron`): three layers of bricks and broken
concrete lying over one another, each piece with a lit and a dark edge and a shadow, more brick in some places than others,
dust in clouds. Towards the ground it turns to earth, so the rim has no hard edge. Round every fire the soot darkens all that lies
there. The alpha is 255 everywhere: rubble shows no player colour.

## Fires

`fx_fire_<n>` and `fx_smoke_<n>`, one pair per entry of `fires`: one on 1x1, two on 2x2, three on 2x3. They are the same in every
level. Each stands on the mound or on a slab shard at that spot, never on the tip of a wall, a beam or a lump. The game
(`wreck_fires` in `crates/sf_game/src/fx.rs`, `effects.md`) burns at the first two `fx_fire` and lets the smoke rise from the first
`fx_smoke`. The other flames stand round those two, no further off than a quarter of the shorter side of the heap.

## Budget

That of decor, 1500 / 500 / 150 triangles.

| | LOD0 | LOD1 | LOD2 |
|---|---|---|---|
| 1x1 | 1428 | 470 | 78 |
| 2x2 | 1348 | 474 | 128 |
| 2x3 | 1338 | 470 | 128 |

## What is pinned

* `tests/fast/ruin.rs`: the outline is ragged at every level (`the_outline_is_ragged_and_no_rectangle_at_any_level`); no
  plate (`no_plate_lies_under_the_heap`); walls over 1.5 m, two on the larger ones, at every level
  (`walls_of_the_building_still_stand`), their tops in uneven steps and slanted (`the_tops_of_the_walls_are_broken_unevenly`); no player colour (`a_heap_has_no_player_colour`); every fire on the mound and
  shards, within 0.3 m of them at the coarser levels, at most 0.5 m above them on a ring of 0.8 m, and 1.5 m from the next
  (`every_fire_stands_on_the_surface_and_big_heaps_have_more_than_one`); every beam with an end in the heap
  (`every_beam_has_an_end_in_the_heap`); the extent
  (`a_heap_reaches_exactly_as_far_as_its_footprint_at_every_level`); the triangles (`the_heaps_fit_the_budget_of_decor`); a bad
  block refused (`a_bad_block_is_refused`, `a_bad_paint_of_the_mound_is_refused`).
* `tests/pins/ruin.rs`: the bytes, two equal runs, the checker without a finding, no texel under alpha 255, the fires the engine
  loads, the rows of `wrecks.ron`.
* `crates/sf_game/src/wreck_looks.rs`: which footprint takes which file.
* `crates/sf_render/tests/gpu/rubble_pictures.rs`: each heap draws at three zooms and is not the heap it replaces; its ignored
  tests write the pictures.

## Gaps

* The third fire of 2x3 does not burn: the game reads two.
* 3x4, 4x4 and 4x5 are still the heaps of set v5.
* A heap always lies the same way round: two destroyed buildings of one size look the same.
* The rubble is the same for every building of a footprint; a ruin of its own per structure is a later package.
* The heap is there at once: nothing collapses, and it goes at once when its time is over.
