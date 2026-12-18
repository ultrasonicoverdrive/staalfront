# Distance haze (WP11.11k, WP11.11k-2, presentation only)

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

## The haze mask and the clear islands (WP11.11k-2)

The haze is made visible at the game's cameras without lowering a readability limit by leaving units and the ground they stand on out
of it. The limit is read as the owner reads it: **a unit against the ground it stands on and directly round it** (what
`terrain_readability.rs` measures: one unit, one ground). Against hazed ground farther away a unit is not held to the limits; that number
is reported below.

* **The mask.** The scene pass has a second colour target, `R8Unorm` (`haze_mask::HazeMask`), at the scene's sample count with a
  one-sample resolve, cleared to 0 each frame; 1 = keep clear. It is always there (also while the haze is off: every scene pipeline has
  two targets); it is resolved and stored only while the haze is on.
* **Who writes it.** Terrain, cell overlay, decals, contact shadows and effects have the target with an empty write mask and no shader
  output. The rigid, skinned and gear pipelines write `1 * blend constant` (`haze_mask::UNIT_BLEND`): the renderer sets the constant to
  `STATIC_CLEAR` (0) before the static meshes (structures, props are hazed like the ground) and to `1 - units.share` before the units.
  In the game the structures are not static meshes but instances of the unit lists (`Instancer`): there the build puts the
  structures and the objects without a contact shadow (`ShadowClass::None`, an ore field) at the head of each mesh list, counts
  them (`Instancer::mesh_hazed`), and the renderer draws that head with `STATIC_CLEAR` and the rest with the units' value (WP11.11t,
  owner decision of 18-12-2026: buildings are hazed). A mesh list with both kinds costs one draw call more. Wrecks and crates keep
  their contact shadow and so their island; they are drawn as units.
  Cutout foliage writes 0 itself (`fs_cutout`, `fs_cutout_a2c`): a tree is hazed. (The design had the cutout through the blend constant
  too; a constant output is the same and needs no state.)
* **The clear island.** One ground quad per contact shadow (`haze_island.wgsl`, the `ShadowInstance` buffer, one instanced draw right
  after the contact shadows, only while the haze is on) writes `Max` into the mask: `clear_strength` inside the ellipse
  `half * clear_flat.radii + clear_flat.plus_m`, a smoothstep down to 0 at `half * clear_outer.radii + clear_outer.plus_m` (`half`: the
  contact shadow's half extents; CPU copy `haze_mask::island_value`). The numbers are pipeline constants from `haze_look.ron` `units`.
  The quad is **not depth tested**: it lies on the plane of the shadow's four corner heights (carried out to the island's size), and
  what is drawn after it in front (structures, trees, units) writes the mask again. On a bumpy ground the island's edge is where that
  plane puts it, not exactly the metres over every bump (the GPU test allows 25 % of the distance for that).
* **The composite.** `haze_of` in `composite.wgsl` multiplies the amount by `1 - mask` (binding 7, the resolved mask), in `fs_both` and
  `fs_haze_only`. Inside the flat part the amount is exactly 0, so the picture is the one without haze bit for bit, for any haze colour
  and amount. Smoke is unchanged (a puff is air, hazed at its own distance).
* **What it costs.** One byte a sample plus the resolve: 10.4 MB at 1920 x 1080 MSAA 4, 13.8 MB at 2560 x 1080 MSAA 4, 2.1 MB at one
  sample (`haze_mask::tests::the_mask_costs_one_byte_a_sample_and_the_resolve`; `Renderer::haze_mask_vram_bytes`). Frame cost: below.

Numbers (`haze_look.ron`): `near: (start: 1.0, reach: 1.0, max: 0.35)` (was `(1.5, 3.0, 0.04)`; `far` unchanged); `units: (share: 0.0,
clear_flat: (radii: 1.25, plus_m: 1.0), clear_outer: (radii: 2.5, plus_m: 2.0), clear_strength: 1.0)`, range-checked (share and strength
0..1, radii 1..6, plus_m 0..8, outer at least flat on both numbers and larger on one). Colours (`light_look.ron`, linear, an air colour
now that the readability limits are not in the way): neutral (0.28, 0.31, 0.36) / sun (0.36, 0.33, 0.28), day (0.30, 0.34, 0.40) /
(0.38, 0.35, 0.30), overcast (0.30, 0.31, 0.33) / (0.32, 0.32, 0.32), dusk (0.32, 0.24, 0.20) / (0.40, 0.24, 0.14) (the design gave the
colours; the sun tints of the first three are mine, a little warmer than the colour; dusk was raised once from the design's (0.20, 0.15, 0.14) / (0.22, 0.13, 0.08) after the first screenshots, where it was not seen).

The haze of flat ground away from units (`haze::tests::the_shipped_numbers_give_these_values_...`, literals): 0 up to the focus (u = 1),
0.052 at u = 1.16, 0.118 at 1.41, 0.191 at 1.79 (the top edge of zoom 0.12), 0.256 at 2.235 (the top corner of the nearest zoom at
1920 x 1080), 0.302 at 2.495 (the same at 2560 x 1080), 0.369 at u = 3, 0.600 at u = 8. Seen: at zoom 0.12, 1920 x 1080, day colours, the
Lab dE between haze on and off is **11.4 at the top edge and 7.4 in the middle of the top third** (`haze_gpu::the_haze_is_visible_at_the_top_of_the_game_camera_and_not_at_the_bottom`,
asserted at least 7 and 4). "Nothing below the centre" (the design) holds for the centre column only: off the axis the ground in the
lower half is farther than the focus and takes a little haze down to row 889 of 1080; from row 900 down the picture is bit for bit the
same.

## The budget the readability limits leave (WP11.11k, before the mask; history)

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
| The formula; nothing up to the first start; monotone; caps; height term; layers combine as two filters | `haze::amount` (CPU copy of `haze_amount`) | `nothing_is_hazed_up_to_the_start_...`, `the_shipped_numbers_give_these_values_...` (WP11.11k-2: 0, 0.0517, 0.1177, 0.1912, 0.2561, 0.3016, 0.3694, 0.5995 as literals), `it_is_thicker_low_down_...`, `each_layer_adds_its_part_...` |
| Scale: the same view at twice the distance with twice the focus is the same picture; a wrong focus is not | `HazeParams.eye.w` | `the_haze_scales_with_the_focus_distance_not_with_metres`, `gpu: the_haze_is_the_same_at_every_zoom` |
| `HazeParams` 208 bytes, the same struct in both shaders; the three functions are the same text in both | `haze.rs`, `composite.wgsl`, `smoke.wgsl` | `the_params_are_a_matrix_and_nine_vec4_...`, `the_haze_functions_are_the_same_text_...` |
| GPU = CPU copy within 2/255 (measured 0.86) on a ground column at pitch 25 | `fs_both`/`fs_haze_only` | `the_haze_grows_up_the_screen_at_a_low_pitch_and_the_gpu_is_the_cpu_copy` |
| Unchanged bit for bit up to the first start; changed far out | composite | `the_picture_up_to_the_first_start_is_unchanged_and_far_ground_is_not` |
| Off is the old picture bit for bit (no look, `enabled: false`, on then off, no focus) | `Renderer::set_haze` | `off_is_the_old_picture_bit_for_bit` |
| The shroud is bit for bit the same; explored ground is hazed; the fog copy follows `set_terrain` and `clear_fog` | `fog_explored`, `HazeFog` | `the_shroud_is_the_same_with_the_haze_on_...`, `the_fog_map_of_the_haze_follows_...` |
| Three states of the composite: haze-only past the occlusion's fade (0 ao passes, 1 haze pass), occlusion only unchanged (the `ao_gpu` goldens), both = the haze alone on flat ground | `renderer.rs draw` | `the_haze_alone_is_recorded_where_the_occlusion_is_not_...`, `with_both_the_haze_on_flat_ground_...`, `ao_gpu.rs` unchanged |
| A smoke puff is hazed like the ground at its distance, within 2/255 (measured 0.47) | `smoke.wgsl` | `a_smoke_puff_at_a_distance_is_hazed_like_the_ground_at_that_distance` |
| The ground dust of WP11.11p (flat discs in the scene pass, before the models) is hazed like the ground it lies on and does not write the mask; a unit is never under it | `renderer.rs` (`set_ground_effects`) | `a_cloud_of_the_shipped_dust_is_hazed_like_the_ground_it_lies_on`, `the_shipped_dust_does_not_write_the_haze_mask`, `a_unit_is_never_under_the_dust` (`docs/rules/dust.md`) |
| A static box at a light haze (0.033) keeps 95 % of its colour contrast (measured 97.3 %) | composite | `a_unit_in_the_haze_keeps_its_colour_contrast_by_the_haze_it_takes` |
| The readability limits hold for a unit and its ground in the clear island at the worst haze of the screen, every light, both colours, plain, occlusion mean and floor, 16:9 and 21:9 | `terrain_readability.rs` | `every_shipped_light_keeps_the_three_limits_under_the_distance_haze`, `..._at_21_to_9`; far ground reported and pinned: `the_far_ground_margins_are_reported` |
| WP11.11k-2: the `units` block is RON, range-checked, outer larger than flat | `haze_look.ron`, `sf_data::haze_look::Units` | `the_shipped_look_is_pinned`, `a_broken_look_is_refused_...`, `every_number_is_inside_its_range_...` |
| WP11.11k-2: the island's shape (flat, smoothstep, 0 past the outer edge); the five pipeline constants are the RON numbers and named in the shader; the blends; the mask's memory | `haze_mask.rs`, `haze_island.wgsl` | `haze_mask::tests::*` |
| WP11.11k-2: a unit and its ground inside the flat part are the haze-off picture bit for bit; past the outer edge the hazed picture without the unit bit for bit (no halo larger than the island) and hazed; MSAA 1 and 4 | mask, island, composite | `the_island_keeps_a_unit_and_its_ground_clear_bit_for_bit`, `..._under_msaa_4` |
| WP11.11k-2: a static mesh on an island is hazed (68 % of its and its shadow's pixels change); the `set_scene` path | blend constant `STATIC_CLEAR` | `a_structure_on_an_island_is_hazed_and_a_unit_is_not` |
| WP11.11t: through `Instancer` and `upload_units` a structure and a shadowless object are hazed, a unit of the same model on the same spot is not (none of its pixels change) | `Instancer::mesh_hazed`, the split draw | `a_structure_is_hazed_through_the_instancer_and_a_unit_is_not` |
| WP11.11t: the hazed instances head their list, counted, and every drawn record points at its own instance | the build's partition | `instancing::tests::hazed_instances_come_first_and_the_records_follow_them` |
| WP11.11k-2: the islands are one instanced draw (50 shadows: 1 call, 50 instances) while the haze is on, none while off | `renderer.rs draw`, `DrawStats::haze_island_*` | `the_islands_are_one_draw_call_while_the_haze_is_on` |
| WP11.11k-2: visible at the game camera (zoom 0.12, 1920 x 1080: dE 11.4 top edge, 7.4 top third); bottom rows unchanged | `haze_look.ron` `near` | `the_haze_is_visible_at_the_top_of_the_game_camera_and_not_at_the_bottom` |
| Golden | `tests/golden/haze_256.png` | `the_hazed_scene_matches_the_golden` |
| `--haze on|off` | `sf_game::args` | `the_distance_haze_is_on_unless_switched_off` |
| One more GPU stamp: the composite pass alone (`PassTimes::composite_ms`, part of `ao_ms`) | `gpu_timer.rs` | the bench line |

## Measured readability (limits unchanged: body dE 12, close share 0.5, stripe dE 30)

With the mask a unit and the ground in its island take `worst * units.share` and `worst * (1 - clear_strength)` of the screen's worst
haze: 0 and 0 as shipped, so the margins are the ones without haze. Asserted (no exception list) for every light, both haze colours,
plain, under the occlusion's measured mean 0.966 and its floor 0.85, at 16:9 (`every_shipped_light_keeps_the_three_limits_under_the_distance_haze`,
worst haze pinned 0.2561 at 2.235 focus distances, at least 0.22) and at 21:9 (`..._at_21_to_9`, worst 0.3016 at 2.495). The two report
tests of WP11.11k (`the_haze_and_the_occlusion_floor_together_are_reported`, `the_haze_and_the_margins_at_21_to_9_are_reported`) are
replaced by these asserts: every limit holds.

| Light | Smallest body dE plain / ao 0.966 / ao 0.85 | Largest close share | Smallest stripe dE |
|---|---|---|---|
| neutral | 14.8 / 15.0 / 14.3 | 0.14 | 34.6 |
| day | 12.6 / 12.5 / 12.1 | 0.18 | 31.2 |
| overcast | 13.3 / 13.1 / 12.4 | 0.18 | 31.9 |
| dusk | 15.2 / 14.7 / 14.3 | 0.13 | 30.9 |

(The same at 16:9 and 21:9: the unit and its ground take no haze at either.)

**Far ground, reported, not held** (`the_far_ground_margins_are_reported`, the smallest body dE per light pinned within 0.1): a unit
(unhazed) against ground hazed by the screen's worst at 16:9 (0.256), plain: neutral 7.26, day 7.38, overcast 6.74, dusk 10.68 (with the
haze colour; with the sun tint 10.5 to 10.9, overcast 7.7); 6 to 23 of 3060 cases are under 12 and the close share reaches 0.62. This is the
contrast of a unit at the edge of its island against the hazed ground beyond it: the island's fade lies between them.

The bloom's halo budget (`HALO_BUDGET` 0.0002, now `sf_render::bloom::HALO_BUDGET`) is now held under the occlusion's mean too: the
smallest body dE under island haze and halo is 12.54 (day, colour, ao 0.966)
(`every_shipped_light_keeps_the_three_limits_under_the_haze_and_the_bloom_halo`).

## Mutations (each reverted; the tests are the `haze_gpu` ones unless named)

| Mutation | Fails |
|---|---|
| focus fixed to 1 m in `HazeParams.eye.w` | `the_haze_is_the_same_at_every_zoom`, `the_haze_grows_up_the_screen_...`, `the_picture_up_to_the_first_start_...`, `the_hazed_scene_matches_the_golden`, `a_smoke_puff_...`, `a_unit_in_the_haze_...` (6 of 12) |
| no explored factor in `composite.wgsl` | `the_shroud_is_the_same_with_the_haze_on_...` (WP11.11k-2: the mask only lowers the amount, which is 0 in the shroud already; the shroud test runs with the mask in place) |
| smoke haze switched off in `smoke.wgsl` | `a_smoke_puff_at_a_distance_...` |
| far layer packed as the near layer in `HazeParams` | `a_smoke_puff_...`, `a_unit_in_the_haze_...`, `the_haze_grows_up_the_screen_...` |
| occlusion passes recorded past their fade zoom | `the_haze_alone_is_recorded_where_the_occlusion_is_not_...` |
| WP11.11k-2: `STATIC_CLEAR` 1.0 (statics clear) | `a_structure_on_an_island_is_hazed_and_a_unit_is_not` |
| WP11.11t: the count of hazed instances ignored (every instance drawn with the units' value) | `a_structure_is_hazed_through_the_instancer_and_a_unit_is_not` |
| WP11.11t: the records not moved with their instances | `hazed_instances_come_first_and_the_records_follow_them` |
| WP11.11k-2: island flat radius halved in `haze_island.wgsl` | `the_island_keeps_a_unit_and_its_ground_clear_bit_for_bit`, `..._under_msaa_4` |
| WP11.11k-2: the mask ignored in `haze_of` (`unmasked = 1`) | the same two |
| WP11.11k-2: `near.max` back to 0.04 | `the_haze_is_visible_at_the_top_of_the_game_camera_and_not_at_the_bottom` |
| WP11.11k-2: `units.clear_strength` 0.6 in `haze_look.ron` | `terrain_readability::every_shipped_light_keeps_the_three_limits_under_the_distance_haze` (24 to 80 of 3060 cases under a limit per light and case, neutral and day measured) |
| swapping near and far in the formula | not detectable: the two layers combine symmetrically, so only the values of the two layers matter; the pins are on the values |

## Cost (GTX 1650, 1600 x 900, MSAA 4, `--crowd --fight --focus 512,512 --bench --frames 700`, three alternating runs, laptop shared with another builder's compiles)

| | haze off | haze on |
|---|---|---|
| ao total (composite + occlusion) mean / p99 | 0.546 to 0.557 / 0.91 to 1.05 ms | 0.638 to 0.646 / 1.10 to 1.11 ms |
| composite pass alone mean / p99 | 0.240 / 0.39 ms | 0.327 / 0.463 ms |

So the haze costs **about 0.09 ms mean, 0.07 ms p99** on this scene, inside the 0.9 / 1.2 ms budget of the occlusion together. Where the
occlusion is not recorded the haze-only pass is one full-screen pass of depth + fog taps (its cost was not measured separately: the bench scene
is at the near zoom; gap).

**WP11.11k-2 (mask and islands), 18-12-2026**, GTX 1650, 1920 x 1080 borderless, MSAA 4, the same scene (2048 units, 76 to 81 drawn),
700 frames, three alternating off/on runs, `--light day`; the laptop was idle apart from this (the other builder's compiles not running
during the six runs). GPU frame (`gpu_ms`) mean / p99: off 1.961, 1.960, 1.957 / 2.93, 2.95, 2.93 ms; on 2.296, 2.306, 2.305 / 3.47,
3.48, 3.47 ms: **the haze with mask and islands costs about 0.34 ms mean, 0.54 ms p99** at this size (the WP11.11k haze alone at 1600 x 900
was 0.09 ms; the difference contains the larger screen, the mask resolve and the 76 island quads; not split further, gap). Whole frame
mean: off 4.65, 4.65, 4.60; on 4.90, 4.90, 4.93 ms. Draw calls 44 off, 45 on (the one island call). VRAM of the mask: 10.4 MB at this size.
The cost of the second target while the haze is **off** (the target is there but neither resolved nor stored) was not measured against
the parent branch (gap).

## Pictures of WP11.11t

`docs/screenshots/wp11.11t/base_day_haze_{on,off}_zoom0.35_tick102.jpg`: `sf_game --sandbox --fight --light day --haze on|off --shots
DIR --shots-zooms 0.35 --shots-tick 40 --focus 560,500`, release, GTX 1650, the same tick (102). In the far third the yellow pads, the
derrick and the grey buildings are paler with the haze on, like the ground round them (structures are hazed); a unit there keeps a
darker, unhazed patch of ground round it (its island), which reads as a dark blot at this zoom (the tiers of step 7 / 8 of the fix plan,
not done in this branch).

## Gaps

* WP11.11k-2: islands come from the contact shadows: a unit without one (`ShadowClass::None`, or `shadow_look.ron` `enabled: false`) has
  no island and its ground is hazed (the unit itself is still clear).
* WP11.11k-2: a static mesh drawn under a unit (a bridge deck, a road piece) overwrites the island with 0: the ground round a unit on
  it is hazed. Structures are hazed, team colour included (outside the readability test).
* WP11.11k-2: the islands are not depth tested: an island behind a hill clears the hill's pixels over it (the unit itself is hidden).
* WP11.11k-2: not built from the design: the test that a cutout tree in front of a unit is hazed (the cutout writes 0 in the shader;
  no GPU test of foliage over a unit), and the stripe tested apart from the body (the stripe is part of the unit's pixels in
  `the_island_keeps_a_unit_and_its_ground_clear_bit_for_bit`).
* Bloom, when it comes, is added after the composite and is not hazed; glow particles are hazed by the composite.
* `sky_amount` is shipped 0: no sky is drawn yet; the value is range-checked and drawn on depth-1 pixels (not pinned by a test at a value above 0: gap).
* The depth is read at MSAA sample 0 (as the occlusion does): a one-pixel fringe at silhouettes can take the haze of the neighbour.
* The haze-only pass was not timed separately.
