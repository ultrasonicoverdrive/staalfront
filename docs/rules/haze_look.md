# Distance haze (WP11.11k, presentation only)

Air that takes colour from what is far from the camera: exponential distance haze with a height term, a sun-side tint, aware of
the fog of war. Nothing here reads or writes `sf_sim`; no checksum depends on it. `--haze on|off` (default on) and `enabled` in
`assets/config/haze_look.ron`; off draws the old picture bit for bit. The colours are per light preset (`light_look.ron`,
`haze: (colour, sun_tint)`), because light and grade are per mission.

## What it does

For a point of the world at distance `d` from the eye, with the camera focused `f` metres away (the eye-to-pivot distance the game
gives, `Renderer::set_focus_distance`; the view axis against the ground when it gives none) and `u = d / f`:

```text
layer(l)  = l.max * (1 - exp(-max(u - l.start, 0) / l.reach))          near and far, haze_look.ron
distance  = 1 - (1 - layer(near)) * (1 - layer(far))
amount    = distance * ((1 - share) + share * exp(-max(y, 0) / falloff_m)) * explored
colour    = mix(haze.colour, haze.sun_tint, sun_glow.amount * max(cos, 0) ^ power * amount)     cos: horizontal view dir . dir to the sun
pixel     = pixel * (1 - amount) + colour * amount
```

`u` is in focus distances, so the picture is the same at every zoom (test `the_haze_is_the_same_at_every_zoom`). `explored` is the
terrain shader's `smoothstep(0, 1, red channel of the fog texture)` at the world point (1 without a fog image): the shroud keeps its
colour bit for bit. A pixel with nothing drawn (depth 1) takes `sky_amount` (shipped 0) of the colour.

## Where it runs

It rides on the composite pass (WP11.11i), one full-screen pass over the resolved HDR target after the scene pass, before the smoke,
blended `dst * a + rgb`; the world position of a pixel is rebuilt from the depth (sample 0 under MSAA, as the occlusion does) and
the inverse view-projection. Three states, three entry points of `composite.wgsl`:

| State | Entry | Pipeline | `DrawStats` |
|---|---|---|---|
| occlusion only (haze off) | `fs_main`, untouched | `CompositeGpu::pipeline` | `ao_passes` 5, `haze_passes` 0 |
| occlusion and haze | `fs_both`: `src = (colour * amount, ao * (1 - amount))` | `CompositeGpu::both_pipeline` | 5, 0 |
| haze only (the occlusion is off or past its fade zoom) | `fs_haze_only` (reads depth, `HazeParams` and the fog map only) | `haze::HazeGpu` | 0, 1 |

Smoke is drawn after the composite, so `smoke.wgsl` applies the same `haze_amount` / `fog_explored` / `haze_colour` (text-compared by
a test) once per puff, at the puff's middle, to the puff's colour before the alpha. Glow particles are drawn inside the scene pass and
are hazed by the composite (right for a far flash); bloom, when it comes, is added later and is not hazed.

The haze reads its own copy of the explored map (`haze::HazeFog`, written by `Renderer::set_fog`, resized by `set_terrain`, off after
`clear_fog`/`clear_terrain`), so the composite does not depend on the terrain's lifetime. The uniform (`HazeParams`, 208 bytes) is
written every frame while a look is in force; while it is off the buffer stays zero and the smoke keeps its colour.

## The budget the readability limits leave (the main finding)

A haze moves a unit and the ground it stands on towards one colour, so the difference between them shrinks by about `1 - amount`,
and more where the haze is brighter than the scene (the Lab distance is bigger in the dark). The limits of
`terrain_readability.rs` (body dE 12, close share 0.5, stripe dE 30) have little room: the smallest body dE of the `day` light with its
grade is 12.6 (12.5 under the occlusion's measured mean of 0.966). Measured on the shipped data (`probe_a_haze`):

| Haze colour (day) | Amount | Smallest body dE, alone / under the occlusion 0.966 |
|---|---|---|
| none | 0 | 12.6 / 12.5 |
| (0.34, 0.38, 0.44), the first try | 0.010 | 12.0 / 11.9 (1 case under 12) |
| (0.34, 0.38, 0.44) | 0.020 | 11.7 / 11.4 (19 cases under) |
| (0.12, 0.14, 0.18), the scene's own brightness | 0.020 | 12.2 / 12.2 |
| (0.12, 0.14, 0.18) | 0.040 | 12.0 / 11.6 |
| (0.12, 0.14, 0.18) at the first numbers of this PR, amount 0.122 (top corner of the nearest zoom) | 0.122 | 6.7 (654 of 3060 cases under) |

So the shipped numbers hold the limits at the worst place a unit can stand: the top corner of the screen at the nearest zoom (pitch 45,
1920 x 1080: 2.235 focus distances; `terrain_readability.rs::worst_screen_haze`), where the haze is **0.019**. The haze colours are the
scene's own brightness (linear 0.09 to 0.18), not a bright sky colour.

Consequence, stated plainly: **at the game's own cameras (pitch 45 to 80) the haze is 0 to 2 % on the screen**: 0.4 % at the top edge of
the nearest zoom, 0.019 in its top corner, less at higher pitches (the top of the screen is nearer in focus units the steeper the
camera). It is there for a lower camera (a mission camera, `CameraTo`), the horizon, and the map's far edge: at u = 3 it is 0.11, at
u = 4 0.20, at u = 8 (a camera at pitch 25) 0.41. To show at game zoom it needs more than the limits give; that is a decision about the
limits (or about a haze that avoids units, which the composite cannot tell apart from ground), not about this pass.

## Rules

| Rule | Where | Pinned by |
|---|---|---|
| The numbers are RON, range-checked (near/far start 0.5..4, reach 1..16, max 0..0.8; height falloff 1..500, share 0..1; glow amount 0..1, power 1..32; sky 0..1) | `assets/config/haze_look.ron`, `sf_data::haze_look` | `the_shipped_look_is_pinned` (literals), `a_broken_look_is_refused_with_the_name_of_the_number`, `every_number_is_inside_its_range_at_both_ends` |
| The colours are per light preset, 0..2 per channel, not optional | `light_look.ron` `haze`, `sf_data::light_look::HazeColours` | `the_shipped_haze_colours_are_pinned_and_range_checked` |
| The formula; nothing up to the first start; monotone; caps; height term; layers combine as two filters | `haze::amount` (CPU copy of `haze_amount`) | `nothing_is_hazed_up_to_the_start_...`, `the_shipped_numbers_give_these_values_...` (0, 0.0044, 0.0191, 0.110, 0.406 as literals), `it_is_thicker_low_down_...`, `each_layer_adds_its_part_...` |
| Scale: the same view at twice the distance with twice the focus is the same picture; a wrong focus is not | `HazeParams.eye.w` | `the_haze_scales_with_the_focus_distance_not_with_metres`, `gpu: the_haze_is_the_same_at_every_zoom` |
| `HazeParams` 208 bytes, the same struct in both shaders; the three functions are the same text in both | `haze.rs`, `composite.wgsl`, `smoke.wgsl` | `the_params_are_a_matrix_and_nine_vec4_...`, `the_haze_functions_are_the_same_text_...` |
| GPU = CPU copy within 2/255 (measured 0.86) on a ground column at pitch 25 | `fs_both`/`fs_haze_only` | `the_haze_grows_up_the_screen_at_a_low_pitch_and_the_gpu_is_the_cpu_copy` |
| Unchanged bit for bit up to the first start; changed far out | composite | `the_picture_up_to_the_first_start_is_unchanged_and_far_ground_is_not` |
| Off is the old picture bit for bit (no look, `enabled: false`, on then off, no focus) | `Renderer::set_haze` | `off_is_the_old_picture_bit_for_bit` |
| The shroud is bit for bit the same; explored ground is hazed; the fog copy follows `set_terrain` and `clear_fog` | `fog_explored`, `HazeFog` | `the_shroud_is_the_same_with_the_haze_on_...`, `the_fog_map_of_the_haze_follows_...` |
| Three states of the composite: haze-only past the occlusion's fade (0 ao passes, 1 haze pass), occlusion only unchanged (the `ao_gpu` goldens), both = the haze alone on flat ground | `renderer.rs draw` | `the_haze_alone_is_recorded_where_the_occlusion_is_not_...`, `with_both_the_haze_on_flat_ground_...`, `ao_gpu.rs` unchanged |
| A smoke puff is hazed like the ground at its distance, within 2/255 (measured 0.47) | `smoke.wgsl` | `a_smoke_puff_at_a_distance_is_hazed_like_the_ground_at_that_distance` |
| A unit at the haze of the top corner keeps 95 % of its colour contrast (measured 97 %) | composite | `a_unit_in_the_haze_keeps_its_colour_contrast_by_the_haze_it_takes` |
| The readability limits hold under the worst haze of the screen, for the colour and the sun tint of every light, alone and under the occlusion's mean | `terrain_readability.rs` | `every_shipped_light_keeps_the_three_limits_under_the_distance_haze`; the report of the occlusion floor too: `the_haze_and_the_occlusion_floor_together_are_reported` |
| Golden | `tests/golden/haze_256.png` | `the_hazed_scene_matches_the_golden` |
| `--haze on|off` | `sf_game::args` | `the_distance_haze_is_on_unless_switched_off` |
| One more GPU stamp: the composite pass alone (`PassTimes::composite_ms`, part of `ao_ms`) | `gpu_timer.rs` | the bench line |

## Measured readability (the smallest margins; limits unchanged: body dE 12, close share 0.5, stripe dE 30)

Worst place of the screen (zoom 0.0, top corner, 1920 x 1080, haze 0.0191), every combination of unit and ground of the graded cases (3060),
for the haze colour and the sun tint of each light:

| Light | Haze alone: smallest body dE (colour / sun tint) | Under the occlusion's measured mean 0.966 | Smallest stripe dE | Largest close share |
|---|---|---|---|---|
| neutral | 13.8 / 13.9 | 13.6 / 13.4 | 30.9 | 0.18 |
| day | 12.4 / 12.3 | 12.1 / 12.1 | 31.0 | 0.18 |
| overcast | 12.4 / 12.3 | 12.2 / 12.1 | 31.0 | 0.18 |
| dusk | 14.9 / 14.7 | 14.8 / 14.4 | 31.0 | 0.18 |

Smallest margin: **0.1 dE** over the limit (day and overcast, under the occlusion at its mean). Without any haze the same day case is 12.5.
The `sun_tint` of the day light was first (0.22, 0.19, 0.14): 11.9 under the occlusion, two cases under the limit and the test red; it is
now (0.16, 0.14, 0.12) (probe: 12.1). Where the occlusion is at its floor (0.85, a unit deep in a corner; the occlusion's own tests keep
that out of the limits) the haze takes day to 11.1 to 11.7 and overcast to 11.4 to 11.5, which is under 12 already without the haze (day 12.1);
`the_haze_and_the_occlusion_floor_together_are_reported` only asserts body dE above 10.5 and writes the numbers. This is a gap, not a pass.

## Mutations (each reverted; the tests are the `haze_gpu` ones unless named)

| Mutation | Fails |
|---|---|
| focus fixed to 1 m in `HazeParams.eye.w` | `the_haze_is_the_same_at_every_zoom`, `the_haze_grows_up_the_screen_...`, `the_picture_up_to_the_first_start_...`, `the_hazed_scene_matches_the_golden`, `a_smoke_puff_...`, `a_unit_in_the_haze_...` (6 of 12) |
| no explored factor in `composite.wgsl` | `the_shroud_is_the_same_with_the_haze_on_...` |
| smoke haze switched off in `smoke.wgsl` | `a_smoke_puff_at_a_distance_...` |
| far layer packed as the near layer in `HazeParams` | `a_smoke_puff_...`, `a_unit_in_the_haze_...`, `the_haze_grows_up_the_screen_...` |
| occlusion passes recorded past their fade zoom | `the_haze_alone_is_recorded_where_the_occlusion_is_not_...` |
| swapping near and far in the formula | not detectable: the two layers combine symmetrically, so only the values of the two layers matter; the pins are on the values |

## Cost (GTX 1650, 1600 x 900, MSAA 4, `--crowd --fight --focus 512,512 --bench --frames 700`, three alternating runs, laptop shared with another builder's compiles)

| | haze off | haze on |
|---|---|---|
| ao total (composite + occlusion) mean / p99 | 0.546 to 0.557 / 0.91 to 1.05 ms | 0.638 to 0.646 / 1.10 to 1.11 ms |
| composite pass alone mean / p99 | 0.240 / 0.39 ms | 0.327 / 0.463 ms |

So the haze costs **about 0.09 ms mean, 0.07 ms p99** on this scene, inside the 0.9 / 1.2 ms budget of the occlusion together. Where the
occlusion is not recorded the haze-only pass is one full-screen pass of depth + fog taps (its cost was not measured separately: the bench scene
is at the near zoom; gap).

## Gaps

* At the game's pitches the haze is nearly invisible by design (see above); the limits decide, not the pass.
* Bloom, when it comes, is added after the composite and is not hazed; glow particles are hazed by the composite.
* `sky_amount` is shipped 0: no sky is drawn yet; the value is range-checked and drawn on depth-1 pixels (not pinned by a test at a value above 0: gap).
* The depth is read at MSAA sample 0 (as the occlusion does): a one-pixel fringe at silhouettes can take the haze of the neighbour.
* The haze-only pass was not timed separately.

## 21:9 (2560 x 1080), reported, not retuned (sweep of PR #253)

`the_haze_and_the_margins_at_21_to_9_are_reported` (prints the numbers; asserts the haze there is more than at 16:9). The top corner of a wide
screen is farther from the focus: worst haze 0.0521 (at 2.495 focus distances) against 0.0191 at 1920 x 1080. Smallest margins at that haze (limits
12 / 0.5 / 30), plain and under the occlusion's mean 0.966: neutral 12.4 / 0.33 / 34.8 (11.8 with the sun tint under occlusion); **day 11.5 plain, 11.0
under occlusion, close share 0.44, stripe 30.5**; **overcast 11.0 plain, 10.6 under occlusion, close share 0.49, stripe 31.5**; dusk 14.0 / 0.18 / 31.4.
So on a 21:9 screen day and overcast miss the body limit of 12 by up to 1.4 dE and overcast's close share is 0.01 from its limit; no limit was lowered and the
haze was not retuned: an open decision of the owner. The active test at 16:9 keeps its 10.5 bound as a reported value beside the unchanged limits.
