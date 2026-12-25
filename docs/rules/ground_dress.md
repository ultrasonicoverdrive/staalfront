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
  (`clear_north_mm`, which holds for a view ray that falls at 45 degrees or steeper; see "What a rock hides to the
  north"). Test `the_placing_keeps_to_the_rock`; the distances themselves are checked against the models by
  `the_distances_say_what_a_piece_covers_and_hides`.
* The middle first: as many `cap` as it takes to leave no bare tile, each over the edge of the next, turned any way;
  ledges and corners fill what a cap leaves.
* A `knoll` where the rock is at least 6 m wide to every side, 11 m or more from the next, and in no row. At 2 x 2
  cells two ledges or corners in one another are the whole rock.
* Never the same piece at the same turn within 8 m.
* `scree` along the foot, large stones (-z) against the rock, over the border and onto the grass.

The test placer is a plain greedy cover, not the reference for these rules. It has been run on four rocks: 4 x 6, 2 x 2
and 8 x 8 cells, and one stepped outline of 6 x 5. What it does there:

* It holds to: turns in sixteenths with the outer side toward the nearest border, one step off at most; inside the rock
  and `clear_north_mm` from its north border (`the_placing_keeps_to_the_rock`, on all four); caps first, then ledges and
  corners; a knoll only 6 m from every side and over 11 m from the next; `scree` along the whole foot. Never the same
  piece at the same turn within 8 m, for caps, ledges and corners.
* It does **not** do: `ledge_a` and `ledge_b` by turns, their 4 to 5.5 m between origins, a `corner` at every outer corner
  or run end, "no bare tile" (it stops when the best piece adds less than 2 square metres; counting only the inner 80 % of each
  piece, 14 % of the 8 x 8 rock and 44 % of the 2 x 2 rock stay uncovered) and knolls out of a row.
  Those are advice from looking at the pictures, and no test holds them.

`rocks_of_other_outlines` only writes pictures; it asserts nothing.

## What a rock hides to the north

`clear_north_mm` is measured for a view ray that falls at **45 degrees**. A piece that stands exactly that far south of the
north border hides nothing beyond it where the ray falls at 45 degrees or steeper, and it does hide ground, and the feet
of a unit there, where the ray is flatter. The camera (`assets/config/camera.ron`) has a pitch of 45 degrees at zoom 0
rising to 80, and a vertical field of view of 45, so the ray at the top edge of the screen falls 22.5 degrees flatter than
the one in the middle:

| Zoom | Ray in the middle | Ray at the top edge | The distance holds |
|---|---|---|---|
| 0 | 45.0 | 22.5 | from the middle of the screen down |
| 0.12 | 46.4 | 23.9 | from just above the middle down |
| 0.30 (start) | 52.6 | 30.1 | up to about a third of the way from the middle to the top |
| 0.60 and farther | 67.7 | 45.2 | on the whole screen |

How far past the border a piece at exactly its `clear_north_mm` hides flat ground at the top edge, for the worst of its
sixteen turns (calculated from the models and the camera numbers, not held by a test):

| Piece | Zoom 0 | Zoom 0.30 |
|---|---|---|
| `knoll` | 3.0 m | 1.5 m |
| `ledge_b` | 2.4 m | 1.2 m |
| `cap` | 1.9 m | 1.0 m |
| `ledge_a` | 1.4 m | 0.7 m |
| `corner` | 1.3 m | 0.7 m |

**Open for the placement package:** choose a flatter ray to measure the distance for, or accept this overshoot. This
package chooses neither. The rays also slant sideways away from the middle column of the screen, so a rock hides some
ground to its east or west there; no number covers that.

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
