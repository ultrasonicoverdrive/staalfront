# Bridge kit of art set v6 (WP11.19b)

Presentation only; nothing here reaches `sf_sim`. The models of a wooden pontoon bridge, made by our own generator
(`tools/sf_model_gen/src/v6/bridge/`), to stand beside and under the edge of the deck. The deck top (planks, lanes, torn ends) stays in the ground shader
(`terrain.md`); the kit is what the ground cannot draw: a kerb beam with a fascia, posts and a rope, the post that ends a row, the visible end of a
float, and the cheek at the bank. Placing the parts on a map, the water and the drop of the water plane are other work packages
(B2, W1); this one only makes the files and says how they are to be placed.

```
cargo run -p sf_model_gen -- --set v6 --only bridge [--check]
```

Nine files in `assets/set_v6`, stems `neutral_bridge_*` (the checker role is `bridge_*`, a decor role; the old
`bridge_segment` of sets v3 and v5 is a different thing and keeps its own rules). Three levels of detail each
(`_LOD0..2`, one `body` node, one painted texture, a painter of its own: see Look).

## Axes and origin (what B2 needs)

A cell is 4 m. All lengths below are millimetres in the generator and metres in the files.

* **x** runs along the deck edge, **+z is the outward normal** (away from the deck, over the water; for the cheek onto
  the bank), **+y is up**, **y = 0 is the deck top** (the ground mesh), the cell edge is the plane **z = 0**.
* The origin of `side` and `ramp_cheek` is the middle of the cell edge; of `side_corner_*` the corner point of the deck; of
  `side_end` the end of the section it closes (x = -2.0 or +2.0 of that section, z = 0).
* **`float_end` has the origin of its section**: x = 0 and z = 0, the cell edge, *not* the face of the fascia (z = 0.185 to 0.20). Only
  there does its rope meet the collar of the section's post. The first 0.2 m of the float lie behind the fascia; about 2.3 m show.
* The checker (`sf_asset_check`) gives an `origin` warning for three files, `float_end`, `side_corner_inner` and `side_corner_outer`: their
  origin is the point they are placed by and not their middle. A test names the three; a warning on any other file fails it.
* To place a section on the south edge of a cell whose neighbour to the south is water: translate to the middle of that edge
  and turn so that +z points south (a quarter turn about y per compass step). Turned this way the section's x runs along the edge.
* **Only turn the parts, never mirror them.** The engine places a model with a turn and a scale; a negative scale turns the faces inside
  out and they are culled. No part needs it: the end post is the same toward both sides, and a half turn serves the opposite edge.

## The parts

| File | What it is | Extent (x, y, z) | Triangles budget (L0 / L1 / L2) |
|---|---|---|---|
| `side` | a 4 m section: kerb of two heavy boards side by side (0.25 m high, from 0.12 m over the deck to 0.40 m over the water), a fascia of five heavy planks (0.2 m each, down to y = -0.99, so under the water 0.6 m below the deck) with seams and steps, four cross-beam ends standing 0.16 m out of the fascia, a plate across every section joint (each section has the half of it: 0.25 m at each end) with four bolts, vertical iron straps, an iron strap over the joint of the outer kerb board and the half of a plate with bolts over the kerb at each end, two posts of 0.70 m (0.14 m thick, x = +-1.0 m, z = 0.25 m) with an iron collar and a rope of 26 mm, wound once round each post, that sags between the posts and on to the next section | -2.0..2.0, -0.99..0.71, -0.12..0.43 | 700 / 220 / 60 |
| `side_gap`, `side_patched`, `side_slack` | the same, with a plank missing in row 2 (1 m, dark behind), a lighter board over the seam of rows 0 and 1 with four bolts, a rope that sags 0.30 m instead of 0.13 m between its own two posts | same | same |
| `side_end` | what ends a row of sections at the bank: two squared timbers (0.43 m along the edge, 0.29 and 0.30 m across) side by side in line with the kerb, the inner one 0.42 m high, the outer one 0.72 m, down to y = -1.0 in the ground, tops with cut edges and a sawn face, an iron strap with two bolts round both over the kerb and one on the fascia, the rope wound three times round the outer timber at 0.51 m with a loose end. Closed toward both x sides over the whole end profile of kerb and fascia; open underneath | -0.23..0.23, -1.00..0.72, -0.15..0.48 | 700 / 220 / 60 |
| `side_corner_outer` | the square (0.4 m) that two sections leave open outside an outer corner of the deck: kerb block, corner fascia, a corner post at (0.25, 0.25) and two rope ends down to the sections' end height | 0..0.4, -0.99..0.71, 0..0.4 | 700 / 220 / 60 |
| `side_corner_inner` | a post where the two ropes of an inner corner cross, at (-0.331, 0.331) | -0.42..-0.25, 0.24..0.71, 0.25..0.42 | 700 / 220 / 60 |
| `float_end` | the end of a heavy, boxy float, 2.5 m from the cell edge, of which about 2.3 m show outside the fascia: 1.8 m wide to z = 2.0 m, then cut corners to a flat bow 1.04 m wide, root behind the fascia; top y = -0.40, keel y = -1.15 (the hull narrows to 78 % in x and 90 % in z at the keel), eight boards along it with open seams, a gunwale of 0.12 m, two bolted cross battens, iron over the four corners, a bollard and a mooring rope that sags to the collar of the post of the section | -1.01..0.93, -1.15..0.43, 0..2.53 | 500 / 150 / 40 |
| `ramp_cheek` | the end at the bank: a sill beam (0.045 m high, 0.3 m deep) across the end of the deck, packed mud falling from the sill to a ragged foot 0.9 to 1.4 m further on, three sleepers half sunk in it, six flat stones, all at z >= 0 and nowhere over 0.05 m (see Height at the bank) | -2.0..2.0, 0..0.045, 0..1.74 | 700 / 220 / 60 |

Extents are measured at level 0 (the float's includes its bollard and rope, up to y = 0.43). Measured triangles (a test compares this table with the generator; another pins extents and counts as literals):

| File | L0 | L1 | L2 |
|---|---|---|---|
| `neutral_bridge_float_end` | 250 | 68 | 18 |
| `neutral_bridge_ramp_cheek` | 398 | 80 | 20 |
| `neutral_bridge_side` | 458 | 106 | 42 |
| `neutral_bridge_side_corner_inner` | 32 | 12 | 8 |
| `neutral_bridge_side_corner_outer` | 84 | 38 | 26 |
| `neutral_bridge_side_end` | 108 | 38 | 18 |
| `neutral_bridge_side_gap` | 464 | 110 | 42 |
| `neutral_bridge_side_patched` | 484 | 116 | 42 |
| `neutral_bridge_side_slack` | 458 | 106 | 42 |

## How sections join

* A section is exactly 4 m (x = -2..2). The kerb, the fascia planks, the iron plates and the rope end on the planes x = +-2.0
  with the **same profile at both ends and in every look**: a section of any of the four looks can follow any other in a row. The end faces
  of beams and planks are left out (the next section covers them); a plate is two halves.
* **Every row of sections gets a `side_end` at both its ends**, at x = -2.0 of the first and x = +2.0 of the last section, turned like the
  section. Without it the kerb and the fascia are open holes there and the rope hangs in the air. A rectangular bridge has four. The post
  reaches 0.215 m past the end onto the bank, over the end of the cheek's sill, and 0.14 m (its strap 0.154 m) over the deck.
* The rope: parabolic spans between posts 2 m apart; the span that crosses a section end sags 0.13 m (a level lowest point at
  the end, height 0.51 m, whatever the look); only the span between a section's own two posts differs (`side_slack`: 0.30 m).
  Posts are 0.7 m, the rope is tied at 0.64 m.
* Looks (plain, gap, patched, slack) are picked by a hash per section by B2, so a long bridge does not repeat.
* **Corners.** The rectangular bridges of m2, m5 and `bridge` never need a corner piece: a long edge runs to the bank and ends in
  a `side_end`, and nothing perpendicular follows. Corners arise only where a bridge is not a rectangle (a staircase, an L, a cell that is
  water on two sides). Then: at an outer corner the two sections end at the corner point and `side_corner_outer` fills the
  open square; at an inner corner the two sections overlap by 0.4 m under the kerb, and `side_corner_inner` puts a post where the
  ropes cross. Overlapping kerb tops are at the same height: B2 lifts one of the two sections by 5 mm.
* Floats: `float_end` is placed at the origin of the section (x = 0, z = 0, same turn), on every second cell by B2; its rope ends at the
  collar of the section's post at x = -1.0 m.

## Height at the bank

Units stand and drive at y = 0, on the deck and on the bank. In their lane, the clear width between the kerbs, **nothing rises more
than 0.05 m**: wheels, boots and prone men sink that far into the sill and the mud and no further. The cheek repeats in every cell of
that width, so the limit holds for the whole cheek; the generator panics over it (`cheek.lane_max`) and a test pins it. What the
placement has to keep to:

* Nothing higher than 0.05 m in the lane. Higher mud, stones or posts only outside the kerbs. The end posts take 0.154 m of
  the width on each side (the kerb 0.12 m): with 0.034 m inside the kerb line they are the one exception to the limit.
* Ground decals (tracks, scorch marks, contact shadows) lie at the height of the ground, so the cheek covers them for the
  1.7 m of its depth: draw them over it, or accept that they stop at the sill.

## Look

Weathered grey-brown timber close to the deck's colour and a little darker; the floats darker and browner; dark iron with
rust along its edges; dark rope; dark packed mud. No flags, signs or letters. The painter is `src/v6/bridge/paint.rs`, its
colours and `paint.*` numbers are in `assets/design/bridge_v6.ron`, the cells and depths of its smallest noise in the code; the props' painter only gives the charts and the
ambient occlusion, and no prop file changes. How a material is painted goes by its name:

* **Wood** (`wood*`, `post`, `float_*`, `sleeper`): every face is a board. The grain runs along the longer side of the face,
  low in contrast, with few thin cracks; the face's edge is a dark seam; the board's tone comes from its `tone`; mud lies in
  clouds on what looks up. `wood_end` is a sawn end with rings.
* **Iron** (`iron`, `bolt`): rust in a band along the edges and in few patches. **Rope**: a slanting lay. **Mud**, **stone**.
* **Damp**: everything darkens toward the water, from y = -0.44 to full at y = -0.56.

The images are 1024 texels wide for `side*` and `float_end`, 512 for the corners, the end post and the cheek.

**Cost.** The nine files are 2.4 MB (2503888 bytes) in the repository (largest 419 KB). In video memory the engine keeps every base-colour
image as RGBA8 with its full mip chain (4/3 of the base): five 1024 images at 5.33 MiB and four 512 images at 1.33 MiB, about
32.0 MiB for the nine if all are loaded at once (computed from the sizes, not read off a GPU). The end post has an image of its own because
the engine does not share images between files. The files stay well under 6 MB, so `paint.side` stays at 1024.
Possible saving, not done: more than half of each 1024 image is filler, so tighter packing into 1024 x 512 would save about 13 MiB.

## Limits the tests hold

* Nothing reaches above 0.75 m over the deck (`max_height`; the generator panics over it), nothing lies lower than 1.2 m under it.
* No face lies over the walkable deck (z < 0) except the kerb beam of `side` (0.12 m) and the end post (0.154 m).
* Nothing of the cheek is higher than 0.05 m.
* The end post covers the end profile of a section of every look from both sides, and the section's rope ends inside its turns.
* The float's plan is a box with a blunt bow at every level (1.8 m wide to z = 2.0 m, 1.0 to 1.12 m at the bow, symmetric). A pointed bow read as a rowing boat.
* The kerb's top is 5 to 25 sRGB steps darker than the deck in every channel, and no redder.
* Numbers: `assets/design/bridge_v6.ron`, read by name, and none is left unread. The geometry (every `dims` and `tables` name that is not
  `paint.*`) and the fifteen material colours are pinned as literals; the `paint.*` numbers, and the small constants in the recipes and
  the painter, are held by the byte pins of the files only. The byte pins run on Linux for a PR, on Windows too for a push to main.

## Tests

`tools/sf_model_gen/tests/fast/bridge_kit.rs`: `the_numbers_of_the_ron_file_are_pinned`, `a_broken_file_is_refused`,
`the_generator_reads_every_number`, `the_models_are_the_nine_stems_in_three_levels`,
`triangles_are_inside_the_budgets_and_fall_per_level`, `sections_of_any_look_join_at_four_metres`,
`the_variants_differ_where_they_should`, `the_float_end_is_a_pontoon_with_a_blunt_bow`, `nothing_reaches_over_075_m_or_far_under_the_water`,
`only_the_kerb_and_the_end_post_lie_over_the_walkable_deck`, `nothing_in_the_lane_at_the_bank_rises_over_005_m`,
`the_end_post_covers_the_open_end_of_a_section_from_both_sides`, `the_rope_of_a_section_ends_in_the_turns_round_the_end_post`, `the_float_rope_ends_at_the_tie_of_a_post`,
`the_corner_ropes_meet_the_ends_of_the_sections`, `the_kerb_is_a_little_darker_than_the_deck`, `the_triangle_counts_are_the_ones_in_the_rules`,
`the_ramp_cheek_stays_low_and_on_the_bank`, `the_outer_corner_post_stands_at_250_250`,
`the_extents_and_triangles_are_pinned_as_literals`. `tests/pins/bridge_kit.rs`: committed files equal a fresh run and are pinned by
length and FNV-1a 64 (`PINS`), the pack lists them, licence lines, the checker with its three known warnings. `crates/sf_render/tests/gpu/bridge_kit_pictures.rs`:
`the_nine_files_load_and_draw_something` loads the nine files through the engine and draws each (a normal test). `tools/sf_asset_check`: `the_parts_of_the_bridge_kit_are_decor`,
`a_bridge_part_may_hang_120_cm_under_the_deck_and_no_deeper`.

## On the map (WP11.19c)

`sf_render::bridge::parts(layer, deck, water)` works out which parts stand where from the terrain layer alone, for a bridge of any width, length and staircase shape (`a_staircase_has_its_corners`,
`a_bridge_of_one_cell_is_whole`, `nothing_stands_beyond_the_map`). A section stands on every edge of a bridge cell with water beside it (one of four looks by a hash), an end post where a row
does not meet the next section, a corner piece at a corner, a float under every second section counted from the west or north (so both sides agree) and a cheek on every edge with land beside it.
`sf_game::bridge_view::BridgeBook` turns them into motions. They are not props and no sim object: never picked, hovered or shown as an icon, true size at every zoom, id generation `BRIDGE_GENERATION`, slots of their own
after every slot a prop can have (`BRIDGE_SLOT_BASE`, `the_slots_of_the_parts_are_no_props`). It stands only where the water lies low, see [`terrain.md`](terrain.md) "All of it or nothing"; it stays after a reload of
`units.ron` (`the_kit_stays_after_a_reload_of_the_unit_style`). The foam round a float is made for its size (`a_float_is_as_large_as_its_model`).

* **Fog.** A part is drawn when the cell it belongs to (for a cheek: the cell of land it lies on) is explored, dimmed by `fog_dim` when it is not in sight, and left out in the shroud
  (`the_parts_are_ground_and_hide_in_the_fog`, `the_mud_at_an_end_shares_the_fog_of_the_land`).
* The parts are placed on the deck at the height of the land; the water lies 0.6 m lower (`terrain.md`).
* The ground's painted beam is `deck.kit.beam_m` 0.12 m wide there, as wide as the kerb hides.
* Pictures: `crates/sf_game/tests/gpu/bridge_pictures.rs`.

## Not measured / not done

* The three picture tests (`turntable_of_the_nine_parts`, `an_assembled_stretch`, `the_south_end_of_a_north_south_bridge`) are `#[ignore]`: they only write PNGs, with
  `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test gpu bridge_kit_pictures -- --ignored --test-threads 1`. Pictures of this
  package are in `docs/screenshots/wp11.19b/`. They put the kit along the bridge of `assets/maps/bridge`, as it is and turned to run north to south. The
  engine draws deck and water at one height today, so they are put together from two renderings, with the water 0.6 m lower
  and brown-green instead of the shipped teal. No sun shadow.
* Known weak points: the rope is drawn as dashes at zoom 0.30; the mud meets the road at the bank with a hard edge; every
  `ramp_cheek` is the same, so a row of cheeks repeats; a metre of bare ground lies between the deck's torn end and the cheek.
* The ground shader draws a painted beam along the deck edge (`beam_m` 0.33 m); the kerb covers 0.12 m of it, so a light strip
  stays in sight beside the kerb until the ground leaves it out (B2). The deck's torn end leaves a strip of ground before the
  cheek's sill.
* No placement, water or shader work; the inner corner is a post only (the kerb overlap is handled by B2, see above).
* The mud and wet band are painted, not animated.
* Not done in WP11.19c: vessels still pass through bridge cells in the sim; the deck is cleaner than the look planned for it (no mud, tracks or wear); no reeds; the one-cell creek stays because the 1 m limit of the shore line keeps it.
* A boat that crosses a bridge cell steps up onto the deck.
* The nine models are read where those of the units are: on the thread of the scene at the start of the game, on the main thread for a scene chosen later, which finds them decoded (`glb::cache`).
* Cost: the kit takes about 0.5 ms of a GTX 1650 with the camera low over a bridge at 1920 x 1080, 0.04 to 0.4 from the height of the game; the fight bench is in [`water_look.md`](water_look.md) "Cost of the lower water and the kit".

## Dry ditches and wheel tracks

* A cell of a `ditches` patch of the props file beside a bridge counts as the drop, like water: sides, posts and cheeks as usual, no float.
* Under such a bridge the ground of the picture is level with the highest ground on or one cell round it (`sf_render::bridge::level_over_ditches`), only when the kit stands. The simulation keeps its own heights.
* Under the kit on a low bed two ragged wheel tracks run along the deck, `kit.rut_dark` dark within about 2 m of an end on land and half of that further on. A bridge over a dry ditch has no bed and so no tracks.
* Known gap: the straight edge of the ramp on `m7` is mostly the cheek models, which this change does not touch.
