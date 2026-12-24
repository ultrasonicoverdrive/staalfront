# Moving water (WP11.19a, presentation only)

Water that is murky, runs with its river and catches the sky, in place of a flat colour with drawn lines. Nothing here reads or writes
`sf_sim`; no checksum depends on it, and who can cross water is still `movement.md`.

Switch: `sf_game --water on|off`, on by default, honouring `water.enabled`. It needs the splat (`--splat off` and `--terrain-photo` have the flat look
of [`terrain.md`](terrain.md)): it is drawn against the splat's shore and bridge decks. `Renderer` itself has none until `set_terrain_water`; without it every
picture is the one of before.

## How it is drawn

1. **The bed** is the terrain as it was, without the foam that lies still along the shore
   (`no_foam_lies_still_under_the_moving_water`). The minimap keeps the colour of the type.
2. **The water** (`sf_render::water_gpu`, `assets/shaders/water.wgsl`) draws the chunks that hold water once more, with straight alpha, right after the
   terrain and before everything that lies or stands on the ground: decals, tufts, contact shadows, units. So no wave and no glint ever lies over a unit. It uses the
   terrain's own mesh at the level the terrain chose, so it lies on the bed at every zoom (`the_draw_list_of_some_chunks_covers_those_and_no_other`), writes no depth and leaves the haze
   mask alone. It is **not lower than the land yet**: see the gaps.
3. **Its edge** is the line the terrain draws: the same wandering border, blend and torn line, formula for formula (`the_water_ends_on_the_line_of_the_terrain`). At a bridge it stops at the crisp
   edge of the deck and is dark beside it. The first `cover_m` let the bed through.
4. **Light**: sun, sky, sun shadow and fog as on the ground (the functions are copies, `the_copies_in_the_water_shader_are_the_ones_of_the_terrain`). On top of its own colour come the sky,
   more where a ripple mirrors the low sky, and the sun on the ripples. The sun's part is capped at `glint.max` (never over 1.2, so the water stays under every threshold of the scene's bloom,
   `no_glint_is_bright_enough_to_bloom`) and fades out where a pixel is as large as a ripple, so that it does not flicker.
5. The debug views (level tint, cell grid) show the bed.

## Where it runs

`sf_render::water_map` works out one RGBA8 texel a metre, once per map: the distance to the shore (4 m onto the land to 12 m out) and the current.

* A body of water that touches the **edge of the map** is a river or a sea and has a current. It comes in at one place on that edge and runs away from it, through bends and round islands
  on both sides (`the_current_turns_with_a_bend`, `the_current_goes_round_an_island`). Which end is the spring follows from the map alone; a map cannot choose it.
* A body that does not is a **pond**: no current (`a_pond_has_no_current`), only the drift of the large waves.
* The types in `joins` (a bridge) belong to the water they stand in: their edge is no shore and the current goes through (`a_bridge_is_no_shore_and_the_current_goes_through`). The edge of the map is no shore.

## What moves

`WaterFrame::new(look, seconds)`: the seconds are the **game clock**, so a paused game stands the water still and the same tick is the same picture
(`the_water_follows_the_game_clock_and_reduce_motion_holds_it`). **Reduce motion** (Accessibility) holds it at 0 (`reduce_motion_holds_the_water`).

* The **ripples** go with the current. Two stretches, half a period apart, blend into each other; each is laid anew at the moment it has no share of the picture (`a_stretch_is_laid_anew_only_while_it_is_not_seen`).
* The **swell** drifts one way everywhere.
* The **lines of foam** run in to the shore (`the_foam_runs_in_to_both_shores`).
* All of it is wrapped where it repeats, so after a day of play a frame is still the same step (`a_long_game_keeps_the_water_smooth`).

## Numbers: `terrain_look.ron` `water`

Refused by name when out of range (`a_water_block_with_a_wrong_number_is_refused_by_name`); the shipped ones are pinned (`the_shipped_water_is_pinned`).

| Key | Shipped | Range | Meaning |
|---|---|---|---|
| `terrain`, `joins` | `water`, `bridge` | terrain types | the type that is water, and those it runs on under |
| `deep`, `shallow` | (60, 67, 38), (104, 98, 60) | sRGB | colour far out and by the shore |
| `deep_m` | 9.0 | 0.5..=12 | metres from the shore where it is deep |
| `edge_cover`, `cover_m` | 1.0, 1.6 | 0..=1, 0.1..=12 | how much of the bed its edge hides, and from where all of it |
| `murk`, `murk_m` | 0.20, 53 | 0..=0.8, 8..=400 | slow light and dark, and its size |
| `ripple`, `swell` | (9, 0.15), (23, 0.09) | 2..=100, 0..=0.5 | metres of one repeat of the wave tile; slope of the waves (root mean square) |
| `flow` | 0.8, 5.0 | 0..=5, 1..=30 | speed of the current (m/s); seconds of a stretch of ripples |
| `drift` | 0.35, 28 | 0..=5, 0..=360 | speed (m/s) and way of the swell, degrees from +X towards +Z |
| `sky` | 0.03, 0.45 | 0..=1, 0..=2 | share of the sky light everywhere, and by how low the mirrored ray points, squared |
| `glint` | 0.32, 1.0, 0.6, 0.25 | 0.1..=1, 0..=10, 0..=1.2, 0.02..=2 | roughness, strength, most light, metres a pixel at which it is gone |
| `fronts` | see the file | | foam: colour, amount, distance between lines, speed, width (at most half that distance), reach, share of the length |

The wave tile has no file: `water::wave_tile` makes its 256 x 256 texels when a map is built.

## What is held

* Water is no ground: 15 dE from every type the game draws, 12 from the mud and the wet bank, in the open and by the shore, in every shipped light (`moving_water_is_no_ground`).
* `every_unit_reads_against_moving_water` judges only what can move on water, by the movement class in the unit data (a land unit is never
  asked to read against water).
* Every unit keeps the limits it has on flat water, the gunboat its 12.5 (`every_unit_reads_against_moving_water`). Both tests use `water::open_water`, the copy of the
  shader's colour on the CPU: keep the two in step.

## Gaps

* **The water lies at the height of the land.** Lowering it needs a mesh with a dip and a `Ground` that knows it; both belong with the bank.
* The CPU copy is compared with the shader by its constants and by eye, not pixel by pixel.
* Nothing reacts to ships: no wake, no foam at a bow or round a post. No reeds.
* A map cannot say which way its river runs.

## Look round 2 (written without a build, NOT yet drawn or tested)

* Colour: brown-olive deep and shallow, the sky in the water is the ambient light with 80 % of its colour taken out
  (`SKY_GREY` in water.wgsl, an engine constant of the look).
* Edge: wanders on two scales crossways to the cell grid, is soft (0.25 m), and ends in a darker wet band.
* Foam: pieces cut by noise finer than a metre; no line longer than about 1 m is wanted. Unmeasured.
* Depth: the map is averaged over a ring of 0.9 cells and moved by slow noise, so that the change does not follow the cells.
* Open: the contrast of units on this water is not measured; `the_foam_runs_in_to_both_shores` may need the pieces change
  looked at.

