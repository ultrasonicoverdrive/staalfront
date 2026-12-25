# Ground dress: the rock outcrop kit (WP11.20d-1)

Presentation only; nothing here reaches `sf_sim`. **Nothing places these pieces in a match yet.** This package makes the
six models, the file that tells a placer what they cover (`assets/config/outcrop_kit.ron`), and a test that lays them out
(`Placer` in `crates/sf_render/tests/gpu/outcrop_kit_pictures.rs`). The game does not use that placer; a later
placement package has to.

```
cargo run -p sf_model_gen -- --set v6 --only outcrop [--check]
```

Numbers (sizes, tiers, colours, paint) are in `assets/design/outcrop_v6.ron`; the generator reads every one (test
`the_generator_reads_every_number`). Integer millimetres, so the bytes are the same on every platform.

## The six pieces

Heights are the highest point (`height_mm` of `outcrop_kit.ron`, pinned against the models).

| File (`assets/set_v6/`) | Height | Main tier, about | Use |
|---|---|---|---|
| `neutral_outcrop_ledge_a` | 1.03 m | 7.3 x 2.8 m | the outer, lower long step |
| `neutral_outcrop_ledge_b` | 1.70 m | 5.5 x 2.7 m | the inner, higher long step |
| `neutral_outcrop_corner` | 0.93 m | 3.5 x 3.0 m | rounded nose for ends and outer corners |
| `neutral_outcrop_cap` | 1.50 m | 8.6 x 7.2 m | broad flat middle |
| `neutral_outcrop_knoll` | 2.35 m | 6.3 x 4.4 m | the high spot on the middle |
| `neutral_outcrop_scree` | 0.25 m | loose stones | low stones round the foot |

Every piece stands on the ground by itself (lowest point between -50 mm and 0), is closed on all sides and has broken
ends. A ledge, corner and knoll is one to three stacked tiers; the ledges rise inward (`ledge_b` at least 400 mm over
`ledge_a`, the knoll at least 400 mm over `ledge_b`). Tests: `every_piece_stands_on_the_ground_and_keeps_its_height`
(upper limits 1.6, 1.2, 2.5, 1.15, 1.85 and 0.3 m), `the_pieces_rise_inward`, `tops_are_flat_and_sides_are_steep` (at
least 60 % of the upward-facing area within 12 degrees of flat, at least a quarter as much steep side).

## Triangle budgets and levels of detail

Three levels per model, at most 600 / 250 / 80 triangles (`budgets` in `outcrop_v6.ron`), strictly falling per level
(`triangles_are_inside_the_budgets_and_fall_per_level`).

## Joining rules (for the placer)

Pieces join by standing in one another, not edge to edge; a gap shows as a pit.

* Turn in steps of a sixteenth, the outer side toward the nearest border, a step or two off the line of the border.
* Along a border `ledge_a` and `ledge_b` by turns, origins 4 to 5.5 m apart (each stands 1 to 3 m in the next); a
  `corner` at every outer corner and where a run ends.
* Every piece but the scree keeps inside the rock (`south_mm` per turn and side) and clear of the north border
  (`clear_north_mm`): a unit north of the rock is never hidden. Test `the_placing_keeps_to_the_rock`; the distances
  themselves are checked against the models by `the_distances_say_what_a_piece_covers_and_hides`.
* The middle first: as many `cap` as it takes to leave no bare tile, each over the edge of the next, turned any way;
  ledges and corners fill what a cap leaves.
* A `knoll` where the rock is at least 6 m wide to every side, 11 m or more from the next, and in no row. At 2 x 2
  cells two ledges or corners in one another are the whole rock.
* Never the same piece at the same turn within 8 m.
* `scree` along the foot, large stones (-z) against the rock, over the border and onto the grass.

The test placer does this for rocks of 2 x 2 to 8 x 8 cells of any outline (`rocks_of_other_outlines`).

## Colour and light

* **Colour.** The mean colour of each piece, seen from four sides, is at most dE 6 (Lab) from the mean of the rock
  ground tile; measured worst 4.7 (`the_stone_has_the_colour_of_the_rock_tile`).
* **Sides darker than tops** (`sides_are_darker_than_tops_in_every_light`): for every piece but the scree, the side area
  as the camera sees it lit is compared to the top area. Clear day and grey day: at most 0.70 of the tops from every one
  of four sides. Low dusk: the mean of the four turns at most 0.72 and no single turn above 0.95, because the low sun
  shines straight on the sides that face it. Cast shadow is not counted (it only makes sides darker).

## Cost

Measured on a GTX 1650 at 1920 x 1080 (test `gpu_time_of_two_rocks`): about 0.11 ms per 100,000 covered pixels at zoom
0.30 (0.09 ms of that in the scene pass, no dearer than the ground it covers), and about 0.2 ms per 100 pieces at zoom
0.60. This is the budget the placement package has to keep to.

## Known gaps

* Nothing places the pieces in a match (see the top). No map uses them.
* Overlapping caps repeat a little on an 8 x 8 rock.
* The rectangle of the rock ground tile still shows under the scree.
