# Effect sprites and the light of a flash (WP11.11q1b)

Flames, fountains of earth, smoke wisps and muzzle flashes are pictures of the sprite atlas
([`fx_gen.md`](../pipeline/fx_gen.md)) on cards in the world, and a flash throws a short light on what is round it.
Presentation only: `sf_sim` does not know of it. This package is the renderer's side (`sf_render::sprite`,
`assets/shaders/sprite.wgsl`); the fight uses it ([`effects.md`](effects.md), section 12) and `--fx-full`. What each event
will show is in [`sprite_look.md`](sprite_look.md). The caller decides what is drawn, how long and
within which budget.

## Rules

| Rule | Pinned by |
|---|---|
| Nothing is drawn, and nothing changes, until a sheet and a sprite or a light are given: the picture is the old one bit for bit, with no draw call and no stored depth. | `without_sprites_and_lights_the_picture_is_the_old_one_bit_for_bit` |
| One pass after the scene pass and the smoke, into the resolved single-sample target: one call for the lights, then one for the sprites. The scene's depth is read at 1 or 4 samples (sample 0). | `without_sprites_...`, `it_follows_a_resize_and_the_sample_count_and_cuts_what_is_too_much` |
| At most 2,048 sprites and 64 lights a frame; the setters say how many were cut. Sprites are drawn far to near by their pivot, whatever the order they came in; one that names no entry is left out. | `it_follows_a_resize_...`, `a_near_sprite_lies_over_a_far_one_whatever_the_order`, `the_farthest_is_drawn_first_and_what_is_nowhere_is_not` |
| A sprite or a light with NaN, an infinite number or one over 10,000 in any field is left out before it is sorted or uploaded; so is a light without a radius or with negative light. | `what_holds_no_number_is_left_out`, `what_is_no_number_leaves_the_picture_alone` |
| The sheet is the atlas of `sf_data::sprites` with its picture (`SpriteSheet::load`). It is checked against its picture: whole cells, the size of the manifest, a gutter of at least 4 px, 1 to 16 entries, cells inside the picture, columns, frames, sizes and pivots that make sense, a time a frame for what loops. A bad one is refused with the reason and the old one stays. | `a_sheet_that_does_not_fit_its_picture_is_refused`, `it_follows_a_resize_...` |
| The texel is premultiplied light and is multiplied by the instance's colour on **all four channels**, then blended `One, OneMinusSrcAlpha`. Light without alpha adds, soot covers, and a colour with alpha 0 makes anything add. Light of sun and sky is put in by the caller, for the `lit` entries (`SpriteEntry::colour`). | `fire_adds_and_soot_covers_and_a_fade_fades_both`, `the_light_of_the_scene_falls_on_the_lit_ones_only` |
| A book blends the two frames next to each other; it stops at its last frame or comes round. | `a_frame_and_a_half_is_the_mean_of_the_two_in_light`, `a_book_stops_at_its_last_frame_or_comes_round` |
| Three levels of the atlas, averaged in light; no farther, so nothing of a neighbour is seen. | `a_far_sprite_shows_nothing_of_its_neighbours` |
| **Along**: +x of the picture along a direction of the world, foreshortened with it; the wind does not bend it. `stretched` makes it longer along that direction and no thicker (a tracer), and it counts for as much more fill. | `a_flash_lies_along_a_direction_of_the_world`, `a_stretched_sprite_is_longer_along_its_way_and_no_thicker` |
| **Upright**: a card that stands in the world, turned to the camera, and as much taller as the camera looks down on it (at most twice): seen from above, smoke is as thick as drawn and not a flat streak. Its top leans in the wind of the frame by the metres of the instance; its foot stays. | `a_standing_sprite_leans_in_the_wind_and_its_foot_stays`, `the_glow_of_a_standing_flame_is_where_the_flame_is_seen` |
| **Free**: flat on the screen at any angle. | `a_frame_and_a_half_...` |
| A sprite is hidden behind ground and models and fades out over `fade_m` (0.6 m unless the caller says) before them. | `a_sprite_in_the_ground_is_hidden_and_its_foot_fades` |
| A `lit` sprite is lighter on the side of the sun and darker on the other, whatever way it is turned, so that it reads as a body. | `a_lit_sprite_is_lighter_on_the_side_of_the_sun` |
| It is hazed like the scene, at its pivot. | `a_far_sprite_takes_the_colour_of_the_haze` (the amount and the colour; the share of the fog map by eye only) |
| A light multiplies what is seen inside its ball by `1 + F L (1 - d²/r²)² / (1 + 6 d²/r²)`: ground and models alike, with their own colours, strong at the flash and thin long before the edge, nothing outside the ball and nothing in the air. `F` is `flash` of the light preset in force (`light_look.ron`: 0.18 on a clear day, 1.5 at low dusk). It has no direction and no shadow. | `a_light_brightens_ground_and_model_inside_its_ball_and_nothing_outside`, `a_flash_shows_little_by_day_and_more_at_dusk` (sf_data) |
| Lights over each other **add up**, partly or wholly: `1 + F (L1 + L2 + ...)`, and the sum stops at 12 (`LIGHT_CAP`, brightest channel, the colour kept), so the 16-bit target never overflows. The strongest single light of `sprites.ron` gives 6.75 at low dusk and is not touched by the cap. | `lights_on_one_spot_add_up_and_stay_under_the_cap`, `two_lights_half_over_each_other_are_the_sum_everywhere` |
| `FxLight::fill_px` is the area of the box that is drawn, clipped to the screen: `r / (depth - r)`, not `r / depth`. | `a_light_counts_the_pixels_of_the_box_the_shader_draws` |
| With too many lights the **weakest go first**: brightest channel times radius, equal ones in the order given (the caller gives the newest first). The camera has no say in the order. `lights_in_budget` does this for an area, the setter for the number of 64, both by the same order. The light that no longer fits whole is dimmed to the share that does, so a moving camera switches none on or off; the strongest is always whole. | `the_weakest_lights_go_first_and_none_is_switched_by_the_camera` |
| What gives light gives it to the bloom too: a round spot that holds the light of the frame, where it is brightest (the place is weighed by the square of the light: the head of a tracer), in the share `flames` of `bloom_look.ron`. Light that matter could give (not over the alpha) does not count, unless the colour has alpha 0; `lit` entries never glow. | `a_flame_glows_and_smoke_does_not`, `a_glow_lies_where_the_frame_is_brightest`, `a_glow_holds_as_much_light_as_the_sprite_and_matter_has_none` |
| A sprite is 64 bytes, a light 32, the uniform 1,104; the copies of the haze in the shader are the smoke's. | `the_layouts_are_the_ones_the_shader_reads`, `the_copies_in_the_shader_are_the_ones_of_the_smoke` |

`flash` is a number of the preset and is not worked out from its sun and sky: on flat ground those are as strong at low
dusk as on a clear day (0.9 against 1.0), the grade makes the difference.

A multiplied light was tried on grass, on dark mud and on a tank at dusk before the rest was built. It is warm and clear
on all three, so nothing is added to it.

**How the lights add up.** Every light is a quad that multiplies the picture, so two would give `(1 + L1)(1 + L2)`. The
quad of a light therefore works out the sum of the lights before it at the same pixel (`had`) and multiplies by
`(1 + has) / (1 + had)`, with its own light in `has`: together exactly `1 +` the capped sum. Two other ways were weighed.
Merging lights that lie close together is wrong for lights that lie half over each other, and jumps when two are just
near enough. Gathering them in a quarter-size target costs a pass and a target, and its coarse depth smears the light
over the edges of models. This way needs neither, costs nothing without lights and leaves a single light as it was. The
price: a pixel inside the ball of light `n` works out `n - 1` more, so many big lights on one spot cost more than they
cover (+3.6 ms for 64 at zoom 0.30, table under Cost); the area budget keeps that small.

## What the caller must do

* **Filter for the shroud.** The pass does not hide a sprite, its glow or a light in fog: `fog_explored` only changes the
  haze on a sprite. What the player may not see must not be handed over.
* **Keep the budgets**: sprites with `SpriteInstance::fill_px`, lights with `lights_in_budget`, the newest light first.
* **Give steady lights a reserved share or a short fade.** A new strong light takes its whole area at once and the weakest go
  first, so a steady fire can go out at a shell hit and come back a moment later. Keep a part of the budget for fires that
  burn on, or fade a light out over a few frames before it is dropped.
* **Load behind the menu** (done in q1c, measured: about 0.27 to 0.29 s, and 0.04 to 0.05 s more to read the atlas). `Renderer::set_sprite_sheet` builds two pipelines, the levels of the atlas and
  the glow of every frame on the calling thread. A match does it in the start step
  behind the menu, beside `set_smoke_flipbook`.
* **Do not compile again at a resize** (still open). `rebind` makes both pipelines again at every resize and every new
  map, though only the sample count changes them (the smoke does the same).

## Cost

Development laptop with a discrete GPU, 1920 x 1080, 4 samples, ground with tufts, haze, occlusion, bloom, sun shadow; GPU time of the frame over
the same frame without, in ms; three pairs by turns of 300 frames
(`sprite_pictures::what_a_full_load_costs`), measured on this head with the lights adding up and the right `fill_px`; another program used the
laptop and one pair in each run had a spike, so the table is of the pairs without one. The load is that of `--fx-full`: sprites over 0.5 screens, lights over 0.5 screens.

| | zoom 0.12 | zoom 0.30 |
|---|---|---|
| sprites and lights | +0.21 (24 sprites, 2 lights), p99 +0.22 | +0.27 (145 sprites, 6 lights), p99 +0.27 |
| sprites alone (their glow in the bloom with them) | +0.14 to 0.15 | +0.19 |
| lights alone | +0.08 | +0.08 |
| one small sprite: the pass by itself | +0.02 | 0.00 to +0.01 |

**Lights cost what they cover, and what lies under them.** The quad of a light sums the lights before it in the list, so a
pixel inside the ball of light `n` works out `n - 1` more. At zoom 0.30 (`sprite_pictures::what_many_lights_cost`, three
pairs, lights handed over without the budget; frame time over the same frame without lights, pairs without a spike):

| lights | cost |
|---|---|
| 16 of 7 m on one spot | +0.31 to 0.32 ms |
| 64 of 7 m on one spot | +3.63 ms (p99 +3.63) |
| 64 of 1.5 m, 4 m apart, none over another | +0.18 ms |

So many lights far apart cost no more than their area, even though each still loops over the earlier ones; many *big* lights
on one spot are expensive, and that is what the area budget (`lights_in_budget`, `lights.max_light_screens`) stops: it counts
the area of every light, so 64 of 7 m never get through whole. Sixteen lights of 7 m cost 0.81 ms at zoom 0.12 with the
older, separate quads; that number is not measured again. `lights.max_lights` is no budget by itself. Discarding the
pixels outside the ball saves nothing.

**Memory.** The atlas is 2,048 x 1,024 texels of 4 bytes: 8.4 MB, about 11 MB with its two smaller levels. The buffers
take about 0.2 MB.

## Known gaps

* A sprite takes its light from the caller: it is not in the sun's shadow and not lit by a flash beside it.
* A light goes through walls and does not ask which way a surface looks. A dark surface, or one in the shade, stays dark:
  it is multiplied. Light on such a surface needs a second draw of the lights that adds, about 0.08 ms at half a screen.
* Sprites lie over the soft smoke always, also when the smoke is nearer: its pass comes first and leaves no depth.
* A light brightens the smoke before the ground too, by the distance of the ground behind it, not of the smoke.
* Tracers and the discs of `effect.wgsl` are drawn in the scene pass, so a light multiplies them too.
* Sparks and embers under about 3 px change by up to 15 % in brightness from step to step of a slow zoom. The larger
  sprites stay under 3 %.
* `fade_m` thins what lies flat on the ground most: a fountain of earth seen from above loses its lower part.

## Lamp glow depth (window clipping fix)

The glow at a lamp is a flat card facing the eye. It is drawn `working.glow_pull_m` nearer than its anchor and fades
over `working.glow_fade_m` before what is behind it (`sprites.ron`), so a wall, window frame or eave at the lamp does
not cut a hard line through it.
