# Ground dress: the rock outcrops (WP11.20d-1 the kit, WP11.20d-2 on the maps)

Presentation only; nothing here reaches `sf_sim`, a map or a checksum. Every rock cell of a map is dressed with the seven models
of a kit, by one rule:

| What | Where |
|---|---|
| The rule: from the rock cells to a list of pieces | `crates/sf_render/src/ground_dress.rs` (`place`, `place_on`) |
| Its numbers, checked on reading | `assets/config/ground_dress.ron` (`Dress`) |
| What a piece covers and hides, written from the models | `assets/config/outcrop_kit.ron` (`hull_mm`) |
| The pieces in a match: fog, drawing, hot reload | `crates/sf_game/src/ground_dress.rs` (`DressBook`) |
| The line the rock of the ground ends on | `crates/sf_render/src/rock_line.rs`, `line` of the rock in `terrain_look.ron` |

`sf_game --dress off` leaves the pieces out. In a debug build a saved `ground_dress.ron` places them anew.

```
cargo run -p sf_model_gen -- --set v6 --only outcrop [--check]
```

Numbers (sizes, tiers, colours, paint) are in `assets/design/outcrop_v6.ron`; the generator reads every one (test
`the_generator_reads_every_number`). Integer millimetres, so the bytes are the same on every platform.

## The seven pieces

Heights are the highest point (`height_mm` of `outcrop_kit.ron`, pinned against the models).

| File (`assets/set_v6/`) | Height | Main tier, about | Use |
|---|---|---|---|
| `neutral_outcrop_ledge_a` | 1.03 m | 7.3 x 2.8 m | the outer, lower long step |
| `neutral_outcrop_ledge_b` | 1.70 m | 5.5 x 2.7 m | the inner, higher long step |
| `neutral_outcrop_corner` | 0.93 m | 3.5 x 3.0 m | rounded nose for ends and outer corners |
| `neutral_outcrop_cap` | 1.50 m | 8.6 x 7.2 m | broad flat middle |
| `neutral_outcrop_cap_b` | 1.48 m | 9.4 x 5.9 m | the other cap: longer, broken into three plates |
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

## The placing

Whole numbers only (millimetres, sixteenths of a turn, per mille), and dice from a hash over the rock cells, so the same map gives
the same list on every machine (`the_rules_hold_on_the_maps_and_the_lists_are_pinned`, maps m1 to m7). In this order:

1. **Corners.** A `corner` at every outer corner of the rock.
2. **Ledges.** Along every border `ledge_a` and `ledge_b` by turns, 4 to 5.5 m apart (`ledges.step`).
3. **Caps.** `cap` and `cap_b` on a loose mesh over the middle, turned any way, sunk by up to `caps.sunk`.
4. **Groups in the middle of a big rock** ("The middle of a big rock" below).
5. **What is still bare:** the piece that covers most of it, down to half its size (`sizes`).
6. **Knolls** where the rock is at least 6 m wide to every side, 11 m from the next.
7. **The openings of the rim** of a big rock are closed ("The middle of a big rock" below).
8. **Scree** along the foot with gaps (`scree.gaps`), and on rock where no other piece fits: thin strips, the north border.

A piece stands with its outer side to the border, or one sixteenth off it, as big and as near to the border as it fits. The same
piece never stands within 8 m at about the same turn (`same`).

What holds for every piece, on sixteen outlines (one cell, strips, L, ring, diagonal, bays, the edge of a map, rock by water,
road and ore) and on eight maps (m1 to m7, and `f1_m01`, which has relief), worked out anew by the tests from the camera and the corners of the models:

* All of it but the scree stands on rock cells of the map.
* Scree lies on rock and grass only (`foot_on`), never on a road, water, ore or a bridge; no stone more than 1.5 m over the
  border. Beside the rock it is at most 0.16 m above the ground there, because it is sunk by 0.11 m: feet and tracks go through
  no more than that.
* On a slope a piece stands level and is sunk further, by as much as the ground falls from its origin to the lowest point of all
  it covers and hides (`lower`; scree: of what it lies on). So no side of it hangs in the air, and what it hides holds on
  a slope as on level ground. The price: on a steep bit a low piece or a heap of scree can lie in the ground for the greater part
  or all of it.
* What it hides: below.
* A least share of the rock is covered by pieces other than scree (`outlines` in the test names it per outline). Measured with
  and without scree: other pieces cover 36 % (one cell) to 93 % (a whole map of 6 by 6 cells) of the rock, 63 to 97 % with scree
  (the least: one cell 36 %, diagonal 38 %); `the_rules_hold_on_every_outline` pins a least share per outline.
  The big outline (20 by 16 cells) has 50 % as its least, measured 59 %: its middle is open on purpose.

### The middle of a big rock

A rock of up to 6 by 6 cells is dressed all over. On a bigger one (6 by 7 cells, a strip five wide: five cells near by lie two
or more from the border) that would be a closed floor of plates, so its middle is open: the ground tile of the rock, with groups
of pieces on it (`groups` in `ground_dress.ron`).

* **Where.** From a distance to the border that wanders between 1.5 and 9.5 m, so the dressed rim is broad here and absent
  there. Where the open ground comes near the border three quarters of the ledges are left out (`rim`).
* **A group** has a steep side any way round: one to four caps, up to three ledges along the steep side, at times a knoll, and
  stones before it. Three in ten are a ledge or two alone. Each has its own turn, size (0.65 to 1.4 times the models) and depth
  (up to 1 m, 1.2 m for the smaller caps beside it): of the deepest only an edge shows.
* A piece bigger than its model stands only 12 m or more from every border: nearer it would hide more at zoom 0 than below.
* **All of it stays impassable**, the open ground too: it is rock on the map. No rule of the simulation reads the pieces.
* **It must not look like a way.** No opening of the rim, seen from beside the rock, lets a tank through to the open ground: a
  disc of 3 m (`rim.wide`), gets no farther than 5 m from the border (`rim.deep`). Where one could, a low ledge or
  block (0.5 to 0.85 times the models) is put in its way, then the next, so a broad opening becomes a loose row of blocks and
  no wall. A narrower opening stays. (`no_tank_finds_a_way_into_a_big_rock`: m4, m6, m7, `f1_m01` and the big outline.)
* The other pieces are not counted as missing there: steps 3, 5 and 6 leave the open ground alone.
* What lies 12 m or more from every border is a quarter to six tenths under pieces (`the_middle_of_a_big_rock_is_open_ground_with_groups`;
  measured m4 43 %, m6 51 %, counted by outline, the sunk ones too).

## What a rock hides

The view rays spread: at the top of the screen they are 22.5 degrees flatter than in its middle, and to the sides they slant
sideways. So `clear_north_mm`, measured at 45 degrees, holds on the whole screen only from zoom 0.60 out, and the placing does
not use it. It takes the rays through the corners of a 16:9 screen (`rays` in `ground_dress.ron`, held equal to the camera by
`the_rays_are_the_corners_of_the_screen_at_zoom_030`), and lays the ground a piece hides along all of them over the cells:

* **Zoom 0.30 (the start) and farther out: no piece hides any ground beside the rock,** anywhere on the screen.
* **Nearer than 0.30,** toward the top of the screen, a piece hides some: at zoom 0, in the upper corners, at most 2 m past the
  border (half a cell). A soldier there is seen at least from 0.9 m up, the waist.
* A window wider than 16:9 has flatter rays at its sides than these; there the first rule does not hold to the last pixel.
* Ground outside the map may be hidden: nobody stands there.

The room this takes is why the north border has scree and low pieces, and the south border the steps.

## The line of the ground

The rock tile no longer ends in the squares of its cells. `rock_line` makes one map of the rock, a byte a square metre: the outline of
the cells rounded off and wandering, at most `most_m` from their border either way and along a straight side at most `in_m` inward (so no
grass shows between the stones farther in than half a metre), blended over `soft_m`. `terrain.wgsl`
`rock_share` lays the rock by it, frayed by the edge noise of the ground (`edge_noise`, `ROCK_FRAY_M`). It is the method of the shore line of the water, with a shorter sight.

## In a match

* **Fog.** A piece is drawn when every cell it stands on has been explored, and dimmed like a prop when none is in sight, so
  no stone shows in or over the shroud.
* **No contact.** The pieces are no units: a click, a frame, an order and the placing of a building do not find them
  (`the_outcrops_change_no_checksum_and_are_never_picked`; the same test runs the match with and without them to the same checksum).
* **Time.** The list is made on a thread of its own from the moment the map is known, while the water is laid. The start of the match
  waits for what is left of it then (the lap `the wait for the outcrops` with `SF_LAPS` set): the player never sees a map half
  dressed, but the start stands still that long. The placing, measured in release, median of 15: m2 703 pieces 25 ms, m6 3305 pieces 196 ms
  (worst 212 ms), the 256-square test field 13564 pieces 931 ms (worst 992 ms; 3.3 s was seen on a busy machine; a gap). `time_of_the_placing` (ignored, measures).

## Colour and light

* **Colour.** The mean colour of each piece, seen from four sides, is at most dE 6 (Lab) from the mean of the rock
  ground tile; measured worst 4.7 (`the_stone_has_the_colour_of_the_rock_tile`).
* **Sides darker than tops** (`sides_are_darker_than_tops_in_every_light`): for every piece but the scree, the side area
  as the camera sees it lit is compared to the top area. Clear day and grey day: at most 0.70 of the tops from every one
  of four sides. Low dusk: the mean of the four turns at most 0.72 and no single turn above 0.95, because the low sun
  shines straight on the sides that face it. Cast shadow is not counted (it only makes sides darker).

## Cost

The pieces cast their sun shadow from their coarsest level (`ModelSet::with_shadow_level`): no difference shows at zoom 0.30, and
the shadow pass costs 0.11 ms where it cost 0.51. In a match, at the view of m6 with the most pieces (zoom 0.30, GTX 1650, 1920 x 1080,
three rounds on and off by turns): the 99th percentile
of the frame rises by 0.10, 0.13 and 0.27 ms. An earlier three gave 0.11, 0.13 and one outlier of 1.70 whose shadow pass was no dearer (0.10 ms).

Measured on a GTX 1650 at 1920 x 1080 (test `gpu_time_of_the_outcrops`): about 0.11 ms per 100,000 covered pixels at zoom
0.30 (0.09 ms of that in the scene pass, no dearer than the ground it covers), and about 0.2 ms per 100 pieces at zoom
0.60. The match above keeps to it.

## Known gaps

* Every cap has about the same share of moss: it is painted into the model, and an instance can only be made darker.
* In a broad open middle the ground tile of the rock can be seen to repeat.
* On `m4` a wide bare stretch of rock shows where the ground tile repeats: the middle is open ground and carries no piece.
* The narrow parts of the long rock of `m6` are dressed all over: no part of it is left bare.
* The start of a match waits for the placing: up to 0.2 s on `m6`, 1 to 3 s on `playfield256`, less what the water took meanwhile.
* The open middle of a big rock is impassable, but only the closed rim and the cursor say so: seen alone, bare rock looks like
  ground to drive on.
* A straight side of ten cells and more still reads as straight from zoom 0.60 out.
