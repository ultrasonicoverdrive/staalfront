# Moving water (WP11.19a, presentation only)

Water that is murky, runs with its river and catches the sky, in place of a flat colour with drawn lines. Nothing here reads or writes
`sf_sim`; no checksum depends on it, and who can cross water is still `movement.md`.

Switch: `sf_game --water on|off`, on by default, honouring `water.enabled`. It needs the splat (`--splat off` and `--terrain-photo` have the flat look
of [`terrain.md`](terrain.md)): it is drawn against the splat's shore and bridge decks. `Renderer` itself has none until `set_terrain_water`; without it every
picture is the one of before.

## How it is drawn

1. **The bed** is the terrain as it was, without the foam that lies still along the shore
   (`no_foam_lies_still_under_the_moving_water`). The radar map has colours of its own ([`terrain.md`](terrain.md)).
2. **The water** (`sf_render::water_gpu`, `assets/shaders/water.wgsl`) draws the chunks that hold water once more, with straight alpha: the open part of low water before the terrain ("What it costs"), its edge and all level water right after it, and
   both before everything that lies or stands on the ground: decals, tufts, contact shadows, units. So no wave and no glint ever lies over a unit. Since WP11.19c it has its own mesh at the surface of the water, `bed.drop_m` under the land, drawn only where water may be seen, up to 1.5 m from the line onto the land and not under a deck (`water_triangles`), and it writes depth. The haze
   mask is left alone. See "The water lies lower".
3. **Its edge** follows the one line of the shore that is worked out once per map (`water_map::ShoreLine`, the red channel of the map of the water): the terrain reads the same texel for its bed, bank and mud, so no line is
   worked out twice (`the_water_ends_on_the_line_of_the_shore`). On top of it comes a fine tear of at most `line.tear_m` (`shore_tear`, the same function in both shaders), which goes where a pixel is larger than it and beside a bridge. The edge is soft over `edge.soft_m`
   to each side. Water at the height of the land has a dark wet line along the bank outside it (`the_bank_is_dark_and_wet_along_the_edge_and_the_edge_is_crisp`); low water ends at a bank of mud that the terrain draws (`the_bank_of_low_water_is_dark_mud`). At a bridge it stops at the crisp edge of the deck and is dark beside it.
4. **Light**: sun, sky, sun shadow and fog as on the ground (the functions are copies, `the_copies_in_the_water_shader_are_the_ones_of_the_terrain`). When the sun stands lower than `full_sun` the
   waves take less of their slope from its light, by the square of the share: else their far sides, lit by the blue sky alone, are dark blue dots
   (`a_low_sun_makes_no_dents_in_the_water`). On top of its own colour come the sky, greyed by `sky.grey`,
   more where a ripple mirrors the low sky, and the sun on the ripples. The sun's part is capped at `glint.max` (never over 1.2, so the water stays under every threshold of the scene's bloom,
   `no_glint_is_bright_enough_to_bloom`) and fades out where a pixel is as large as a ripple, so that it does not flicker.
5. The debug views (level tint, cell grid) show the bed.

## Who makes it

What belongs to the map (the wave tile, the map of the water, the uniform) is made with the ground by `GroundJob::make`, on its thread. The pipeline belongs to the renderer:
it is the third one of `sf_render::terrain_pipelines` ([`terrain.md`](terrain.md)), made on a thread from the start on, kept from map to map and made again only for another sample count
(`the_pipeline_of_the_water_is_kept_from_map_to_map`). A map with moving water has **no ground at all until it is there**, because the bed is left out where the water hides it
(`a_map_with_moving_water_waits_for_the_pipeline_of_the_water`). A dry map, and any map without the splat or with `--water off`, does not wait for it. If it cannot be made, the start says so and names it, as for the
other two (`a_pipeline_of_the_water_that_fails_is_told_and_a_dry_map_is_drawn`).

## Where it runs

`sf_render::water_map` works out one RGBA8 texel a metre, once per map: the distance to the shore (4 m onto the land to 12 m out) and the current.

* A body of water that touches the **edge of the map** is a river or a sea and has a current. It comes in at one place on that edge and runs away from it, through bends and round islands
  on both sides (`the_current_turns_with_a_bend`, `the_current_goes_round_an_island`). Which end is the spring follows from the map alone; a map cannot choose it.
* A body that does not is a **pond**: no current (`a_pond_has_no_current`); the drift of the swell carries its ripples too (`the_ripples_of_a_pond_go_with_the_drift`), or they would stand still and only fade into others.
* `water.terrain` is the only `liquid` type: another one would have its bed left out with no water over it, so it is refused (`a_liquid_without_moving_water_over_it_is_refused`).
* The types in `joins` (a bridge) belong to the water they stand in: their edge is no shore and the current goes through (`a_bridge_is_no_shore_and_the_current_goes_through`). The edge of the map is no shore.

## What moves

`WaterFrame::new(look, seconds)`: the seconds are the **game clock**, so a paused game stands the water still and the same tick is the same picture
(`the_water_follows_the_game_clock_and_reduce_motion_holds_it`). **Reduce motion** (Accessibility) holds it at 0 (`reduce_motion_holds_the_water`).

* The **ripples** go with the current. Two stretches, half a period apart, blend into each other; each is laid anew at the moment it has no share of the picture (`a_stretch_is_laid_anew_only_while_it_is_not_seen`).
* The **swell** drifts one way everywhere, and takes the ripples of a pond along.
* The **lines of foam** run in to the shore (`the_foam_runs_in_to_both_shores`).
* All of it is wrapped where it repeats, so after a day of play a frame is still the same step (`a_long_game_keeps_the_water_smooth`).

## Numbers: `terrain_look.ron` `water`

Refused by name when out of range, and for low water also when they do not fit together: the water must hide its bed within 0.5 m of the line (`edge.soft_m`, or `cover_m` when `edge_cover` is under 1, with `line.tear_m`), and the mud (`mud_m` + `mud_torn_m` + `tear_m`) must end within 4 m (`a_water_block_with_a_wrong_number_is_refused_by_name`); the shipped ones are pinned (`the_shipped_water_is_pinned`).

| Key | Shipped | Range | Meaning |
|---|---|---|---|
| `terrain`, `joins` | `water`, `bridge` | terrain types | the type that is water, and those it runs on under |
| `deep`, `shallow` | (60, 67, 38), (104, 98, 60) | sRGB | colour far out and by the shore |
| `deep_m` | 9.0 | 0.5..=12 | metres from the shore where it is deep |
| `edge_cover`, `cover_m` | 1.0, 1.6 | 0..=1, 0.1..=12 | how much of the bed its edge hides, and from where all of it |
| `edge` | (0.125, 0.6, 1.2, 0.35, 0.45) | 0..=1, 0..=1, 0.1..=12, 0..=0.5, 0..=1 | half its softness (m); light left at it, and the metres over which that comes back; width (m) and darkness of the wet line |
| `full_sun` | 0.6 | 0.05..=1 | height of the sun (sine) from which the waves take its light with all of their slope |
| `murk`, `murk_m` | 0.20, 53 | 0..=0.8, 8..=400 | slow light and dark, and its size |
| `ripple`, `swell` | (9, 0.15), (23, 0.09) | 2..=100, 0..=0.5 | metres of one repeat of the wave tile; slope of the waves (root mean square) |
| `flow` | 0.8, 5.0 | 0..=5, 1..=30 | speed of the current (m/s); seconds of a stretch of ripples |
| `drift` | 0.35, 28 | 0..=5, 0..=360 | speed (m/s) and way of the swell, degrees from +X towards +Z |
| `sky` | 0.03, 0.45, 0.6 | 0..=1, 0..=2, 0..=1 | share of the sky light everywhere, and by how low the mirrored ray points, squared; how much of its colour it loses |
| `glint` | 0.32, 1.0, 0.6, 0.25 | 0.1..=1, 0..=10, 0..=1.2, 0.02..=2 | roughness, strength, most light, metres a pixel at which it is gone |
| `fronts` | see the file | | foam: colour, amount, distance between lines, speed, width (at most half that distance), reach, share of the length |

The wave tile has no file: `water::wave_tile` makes its 256 x 256 texels when a map is built.

## What is held

* Water is no ground, in the open and by the shore, in every shipped light, plain and under the mean occlusion (`moving_water_is_no_ground`):
  * 10 dE from road, rock, the four levels of ore and the layers of open ground, at the ends of their slow fields (`WATER_FROM_GROUND_DE`). Two types of ground are held to 15 because their mean colour is all that tells them apart. Water is also told by its motion, its glints
    and its dark bank, which the mean colour does not hold.
  * 6 from the deck of a bridge (`WATER_FROM_DECK_DE`), which is told by its planks, its beams and its place over the water: the same reason as `DECK_FROM_ROCK_DE` in [`terrain.md`](terrain.md).
  * 10 from mud and the wet bank (`WATER_FROM_BANK_DE`).
  * 7 between the **shallows** (1.5 m out) and dry grass, cracked earth and pebbles (`SHALLOWS_FROM_DRY_LAYER_DE`): measured 7.0, 8.0 and 8.9 at the least. The dark wet bank, 23 from the shallows, lies between.
    From 12 m out these are 14 or more.
* Other tests that name "water" measure the flat look of `--water off`: `the_terrain_types_tell_each_other_apart`, `the_deck_keeps_away_from_the_team_reds_and_the_other_grounds` and the body tests on every ground.
* `every_unit_reads_against_moving_water` judges only what can move on water, by the movement class in the unit data (a land unit is never
  asked to read against water).
  In the sun and under the mean occlusion:
  * The gunboat keeps its 12.5 (measured 13.3) and the amphibious transport its 12 (13.9). The stripes of the players keep their 30.
  * **Exception, pinned: the neutral ferry, 11.76** (`FERRY_ON_WATER_DE`; 24.3 on flat water). It is a large neutral vessel with a clear outline, so it was not repainted.
* **In a structure's shadow it got worse than on flat water.** There the limits do not all hold; the cases under them are pinned with their count and the worst of them
  (`a_vessel_in_a_structures_shadow_on_moving_water_misses_the_limits_only_in_the_pinned_cases`). Of the 84 cases of each model (seven lights, three levels, two pitches, two distances from the shore):

  | Model | under 12 | worst | on flat water |
  |---|---|---|---|
  | gunboat | 13 | 10.4 (`day`) | 1 of 42 |
  | amphibious transport | 2 | 11.8 (`clear_day`) | |
  | neutral ferry | 26 | **9.96** (`clear_day`) | |

  No vessel of a player may come under 10 (`VESSEL_IN_SHADE_DE`); the ferry is held to what it has (`FERRY_IN_SHADE_DE`).
* What is measured is the mean colour of the water. In its darkest patches (`murk`) a vessel can be nearer; no test holds that, nor the foam.
* The gunboat's hull is a pale cool grey for it: camo base (186, 190, 218) in `assets/design/model_paint_vehicle.ron`, was (158, 162, 170), which was 9.0 from the water at the least. Now 13.3; the amphibious
  transport has 13.9 (limit 12) with its paint as it was. A lighter hull ((214, 222, 240)) reads on water too but comes too near to rock and pebbles; one with more blue comes under a stripe's distance from the blue player colour. It stays a
  body limit from the other vessels and a stripe's distance from the player colours (`the_gunboat_keeps_apart_from_the_other_vessels_and_the_player_colours`).
* These tests take the water from `water::open_water`, the copy of the shader's colour on the CPU. The shader draws the same mean, within 6 % a channel, and the same spread of light, within 8 %, in three lights
  (`the_shader_draws_the_colour_of_the_copy_on_the_processor`).

## The water lies lower (WP11.19c)

Presentation only. `water_bed::WaterBed` and `water_map::ShoreLine` are described in [`terrain.md`](terrain.md) ("Bank, bed and flat squares"): the water is `bed.drop_m` 0.6 m under the land, the bank falls
to it over 3 m, the bed has a shelf, and one baked line serves the waterline, bed, mud and foam. What is new in the water itself:

* The water pass draws a mesh of its own at the surface. Its depth is written, so a hull or a post is cut off at the surface. On the bank it lies on the ground, a little nearer so that rounding never hides it.
* **Foam round floats** (`hull.foam` 0.45, `hull.width_m` 0.5): the alpha channel of the shore map holds the distance to the nearest float of a bridge (`WaterMap::stand_in`, `the_map_knows_how_far_the_floats_are`).
  Only a map with a bridge and a drop gets them. The ground makes the foam from the floats `sf_render::bridge` places (`a_float_has_foam_round_it`: with the foam off, pixels change, and only within its width of a float).
* The wet line on the bank is 0.25 to 0.5 m wide (was 0.6 to 1.4 m): the bank now falls away, so the line follows it.
* A dry map still gets no water pipeline or texture (`a_dry_map_draws_no_water`).
* A bridge stays level: the water is dark beside the deck and the kit stands in it. The pictures are made by `the_bridges_and_the_banks` (ignored, writes PNGs only; nothing in it asserts).

## What it costs

**Open water goes first** (WP11.19c, low water only). Where the water is opaque in every pixel (`WaterBed::is_open`: 0.925 m from the line with the shipped numbers, a cell from a bridge) its triangles are drawn before the
ground, and the depth test keeps the bed under them from being worked out at all; the edge of the water is drawn after the ground as before. No picture changes by the order (`the_open_water_goes_before_the_ground`, and with the camera of the game the two tests below). It costs: water behind a hill or a bridge is worked out and then covered.
For it the softness of the edge no longer grows for pixels over 1 m (`SOFT_PX_M`). No test holds that it is quicker; measured by hand it takes 0.15 to 0.2 ms off a view of the lake of `m1` and 0.12 off the river of `m2` at zoom 0.30, and nothing off a view close to a bridge.

**Dry land goes with the dry chunks**: of a chunk with a shore the triangles further than 6 m from the line and two cells from a bridge are drawn with the shader without the code for shores (`WaterBed::is_dry`, `the_parts_of_the_mesh_are_open_water_and_dry_land`, `the_dry_land_of_a_chunk_at_the_waterside_goes_with_the_dry_chunks`), for some more draw calls. It takes 0.16 ms off the view of the bridge of `m2` at zoom 0.30 (three rounds, 5.02 to 5.18 without it) and nothing off a closer view or the lake.

**Under the closed deck no ground** is worked out (`closed` in `terrain.wgsl`): no blend of cells, no earth, ruts, road or bank, since the deck covers it whole. This is the largest gain of all, 0.8 ms with the camera low over a bridge.
The bank is laid on as a few numbers (`bank_at`) and not as a whole surface kept over a branch, and its noise is left out where the mud is whole: 0.16 ms there.

What is left of the bed between the two:

Where the water hides all of its bed, `terrain.wgsl` does not work the bed out (`bed_hidden`, in its `WATERSIDE` code only): from `WaterLook::leaves_bed_out` out. That is where the torn edge hides all of it and
0.15 m to spare (0.475 m from the line with the shipped numbers), and for low water so much further as the eye looks in under the edge from the side, worked out for every pixel from its own view (`bed_cut`): the depth of the bed (`bed.deep_m`), times how far the look goes aside for every
metre down, times 2.1 because the line of the shore can rise more than a metre a metre: about 1.95 by its formula, at most 1.54 measured away from a deck; the 2.06 on `m7` lies at a deck, where the bed is always worked out (`the_line_of_the_shore_rises_no_faster_than_the_cut_of_the_bed_takes_it_to`). Straight down that is nothing, at 45 degrees 1.3 m, in the upper corners of a window of 32:9 5.4 m. A picture without an eye
takes 4.4 aside for a metre down, the flattest look there is in the game (`the_bed_is_left_out_only_where_no_view_reaches_it` holds it to the camera at 32:9). Only for pixels no larger than 1 m. No picture changes by it (`the_bed_that_is_left_out_is_hidden`; with the camera of the game and 4 samples on `m2` and the lake of `m1`
`the_bed_that_is_left_out_is_hidden_from_the_camera_of_the_game` and, at 32:9, `the_bed_that_is_left_out_is_hidden_in_the_widest_window`; both also see that nowhere on the map the colour behind the ground shows). The chunks with nothing but water are drawn with that code for it.

Milliseconds of the scene pass more than the flat look, measured on level water before WP11.19c, on a GTX 1650 at 1920 x 1080 with 4 samples (`water_pictures::what_a_screen_of_water_costs`), before and after that:

| View | zoom 0.12 | zoom 0.30 |
|---|---|---|
| a lake that fills the picture | +0.96 → +0.16 | +0.97 → +0.38 |
| the river with its bridge | +0.57 → +0.42 | +0.52 → +0.34 |
| no water in view | | 0.00 |

On the way of the bench of `sf_demo` it is 0 to +0.33 (`what_the_water_costs_on_the_way_of_the_bench`): its map has a narrow river. The textures of the water take 0.94 MB on `m1` and 1.15 MB on `m2`.

At the start of a map (`SF_GPU_TRACE=1`, `m2`, the same card, measured before both went to threads): the pipeline (`water build_pipeline`) 0.32 to 0.35 s the first time after a change of the shader, a few hundredths when the
driver knows it; the rest (`water made`) about 0.02 s.

### Cost of the lower water and the kit (WP11.19c)

GPU milliseconds of the whole frame on a GTX 1650 at 1920 x 1080, `m2`, by day, no units, the middle of five rounds (the ignored test `what_the_bridge_costs`):

| View | Level water | Low water | Low water with the kit |
|---|---|---|---|
| the bridge, zoom 0.12 | 3.94 | 4.08 | 4.46 |
| the bridge, zoom 0.30 | 4.40 | 4.38 | 4.50 |
| the bridge, zoom 0.60 | 3.74 | 3.77 | 3.81 |
| the bank, zoom 0.12 | 4.14 | 3.68 | 3.74 |

The fight bench (`sf_demo --bench --fight`, the same card and size), GPU p99 with the mean in brackets, four rounds turn about, the range of the p99:

| | close_up | low_pass |
|---|---|---|
| level water without kit (`main` before this package) | 8.16 to 8.19 (7.25) | 8.38 to 8.46 (4.96) in three rounds |
| low water with the kit | 8.63 to 8.66 (7.36) | 8.37 to 8.65 (4.80) |

So 0.47 ms more close up and 0.1 in the low pass; the goal is at most 0.5. The other phases are not dearer. Rounds in which another program used the card are left out (two of six).

What it was made of, p99 in the bench and, for the still camera low over the bridge of the bench, the whole frame (7.6 on `main`, 9.0 before the changes, 8.0 after):

| Part | Costs |
|---|---|
| the ground worked out under the closed deck | 0.8, gone (`closed`) |
| the bank: its mud, and a whole surface kept over a branch | 0.64, now 0.45 |
| the kit | 0.5: 0.05 of it the sun's shadow |
| the haze, switched on by the low bed of a river out of view (low pass) | 3.3 in the frames it ran in, gone: [`haze_look.md`](haze_look.md), "The frame skip" |

## Gaps

* A boat that crosses a bridge cell steps up onto the deck; a structure on a cell at the shore stands over the bank; where the line rounds a corner the bank is not dressed.
* Boats and vessels still pass through the cells of a bridge in the sim; the floats do not stop them.
* The deck is cleaner than the look planned for it: no mud, tracks or wear. No reeds on the banks. The one-cell creek stays, because `most_m` + `tear_m` (1 m) keeps the line near the border of the cells.
* The CPU copy is compared with the shader for open water only: not its shallows, its slow light and dark, its foam or its edge.
* That the sun's shadow lies on the water is held by the text of the shader, not in a picture.
* Nothing reacts to ships: no wake, no foam at a bow or round a post. No reeds.
* A map cannot say which way its river runs.
