# Bloom (WP11.11l, presentation only)

Light that spills round what glows: muzzle flashes, fire, explosions, tracers. Nothing here reads or writes `sf_sim`; no checksum
depends on it. `--bloom on|off` (default on) and `enabled` in `assets/config/bloom_look.ron`; off draws the old picture bit for bit.
How strong it is belongs to the light: `bloom: (strength, gain)` per preset in `light_look.ron` (so it is per mission, like the grade).

## What it does

1. **Emissive target.** `bloom::BloomGpu::record` draws batches of glow instances (`EmissiveBatch`: buffer, range, `Source`) into a
   quarter-size `Rgba16Float` target (`effect.wgsl`: `vs_emissive`, `fs_emissive`, additive). This is the shared service: WP11.11l has
   one caller (the effect buffer: particles, and tracer dots from `first_tracer` on); the flames of 11.11q1b are the second, and the lamps and cones of
   11.11r add batches with their own `Source` and share, not a redesign.
2. **Only glow enters.** `vs_emissive` drops every instance with blend alpha above 0 (smoke class); nothing is thresholded, so a lit
   white wall adds nothing. A quad is at least `min_px` bloom pixels (12 full pixels shipped) and keeps its light by area (a one-pixel
   tracer dot would otherwise flicker in and out of the grid).
3. **Depth test by hand.** `fs_emissive` reads four taps of the scene's depth (sample 0 under MSAA) under the target pixel: a flash behind a
   building does not bloom.
4. **Chain.** 4 levels (`levels`): 13-tap downsample (Karis average on the first step, knee `karis_knee`), then back up with a 3x3 tent,
   each level taking `scatter` of the wider ones (`bloom.wgsl`). Filter weights add up to 1: the mean is the same on every level.
5. **Added in the grade pass** (`post.wgsl`): `scene + bloom * strength` in linear light, before the clamp and the LUT, after the
   composite and the smoke. Bloom is **not hazed** and not occluded by smoke puffs (the target is tested against the scene depth only):
   gaps, below. With no glow source in the frame the chain is not recorded and strength 0 is written, so the picture is bit for bit the
   old one.

## Light of the scene (WP11.18a, built, off in every shipped light)

`bloom.scene: (threshold, knee, share)` in a preset of `light_look.ron` lets `share` of what lies over `threshold` (brightest channel, linear, soft
start of one `knee`) into level 0 before the glow is drawn (`fs_bright`, CPU copy `bloom::bright`). It needs no glow source and no extra pass
beside the chain. Share 0, the default, is the old code path bit for bit (`a_share_of_0_is_the_old_picture_and_records_nothing`).

The halo test holds: beyond 128 px of a patch of light 3.0 it is 0.000008, budget 0.0002
(`a_patch_over_the_threshold_blooms_and_its_halo_stays_in_the_budget`). It is off all the same, for two reasons measured with the planned
numbers (day 1.6 / 0.5 / 0.25, dusk 1.3 / 0.5 / 0.25): in the game's pictures on and off differ no more than two runs of the same build, for seven
passes in every frame; and at dusk the sunlit side of a rifleman reaches 2.12, so men would glow. The threshold a light must keep is pinned by
`no_ground_and_no_body_reaches_the_threshold_of_the_scene_bloom` (day 1.6, dusk 2.2). It waits for lamps and wet or metal surfaces (11.11r).

## Order of bloom and haze

As the plan says: the haze acts in the composite pass on the scene (glow particles are hazed there, right for a far flash); the bloom is
added later in the grade pass and is not hazed. At the game's cameras the haze is 0 to 2 %, so a far flash's halo is not noticeably
too strong; for a low camera (mission `CameraTo`) a flash at haze 0.4 would keep its full halo. Not done: scaling the emissive by `1 - haze`.

## Numbers

| File | Values | Range |
|---|---|---|
| `bloom_look.ron` | `enabled`, `levels` 4, `scatter` 0.6, `karis_knee` 4.0, `min_px` 3.0, `shares` (particles 1, tracers 0.5, flames 1, lamps 1, cones 0.5) | levels 2..6, scatter 0..1, karis_knee 0.5..64, min_px 0.5..4, shares 0..1 |
| `light_look.ron` `bloom` | neutral (0.8, 2.5), day (0.8, 2.5), overcast (0.6, 2.5), dusk (1.0, 3.0) as (strength, gain) | strength 0..2, gain 0..8 |

The plan had global `strength` 0.6 and `gain` 2.0; first looked at, they were faint (a 28 px bullet flash left a sum of 14/765 at 8 px, a
whole explosion a soft haze), so they went per light as asked and up once (look pictures: `docs/screenshots/wp11.11l/`). `karis_knee` and
`min_px` are RON, not constants: they tune what is seen. `flames` is the share of the effect sprites (WP11.11q1b); `lamps` and `cones` have no caller yet; they are read, range-checked and pinned.

## Pins

| Rule | Pinned by |
|---|---|
| shipped numbers and their ranges (both ends), unknown fields refused | `bloom_look::tests::*`, `light_look::tests::the_shipped_bloom_of_every_light_is_pinned_and_range_checked` |
| renderer default light = the neutral preset | `bloom::tests::the_renderers_default_light_is_the_neutral_presets_bloom` |
| uniforms 16 / 32 / 48 bytes; level sizes; 2.8 MB at 1080p; emissive parameters | `bloom::tests::*`, `grade_gpu::tests::the_uniform_is_48_bytes_...` |
| off = old picture (no look, `enabled: false`, on then off; on without glow, with smoke only; strength 0, gain 0) | `bloom_gpu`: `off_is_the_old_picture_bit_for_bit`, `bloom_on_with_nothing_glowing_...`, `the_lights_strength_and_gain_act_and_zero_is_off` |
| a flash raises the pixel 8 px away, not 200 px away; never darkens | `a_flash_raises_the_pixel_8_pixels_away_...` |
| smoke never glows (emissive texel exactly 0 under a bright puff) | `a_smoke_class_instance_writes_nothing_into_the_emissive_target` |
| the ground dust of WP11.11p never carries blend alpha 0 and is not in the emissive draw | `the_shipped_dust_never_carries_blend_alpha_0_and_writes_nothing_into_the_emissive_target` (`docs/rules/dust.md`) |
| behind a building does not bloom (also MSAA 4) | `a_flash_behind_a_building_does_not_bloom` |
| a sunlit white wall at dusk adds nothing | `a_sunlit_white_wall_at_dusk_adds_nothing_there_is_no_threshold` |
| energy within 5 % on every level | `the_energy_is_the_same_on_every_level_within_five_percent` (measured 2.8 %) |
| a hot pixel is tamed (496 to 3.8; 72 without the average) | `one_hot_pixel_does_not_light_the_chain_the_karis_average` |
| shares per source; a grown quad keeps its light | `the_shares_scale_each_source_and_a_grown_quad_keeps_its_light` (0.5000; 1 px dot x16 = 4 px dot) |
| the `grade_image` preview runs with bloom 0 | `the_grade_image_preview_runs_with_the_bloom_at_zero` |
| resize, MSAA switch | `it_survives_a_resize_and_works_under_msaa` |
| golden | `tests/golden/bloom_256.png`, `the_bloomed_scene_matches_the_golden` |
| `--bloom on|off` | `sf_game::args::tests::the_bloom_is_on_unless_switched_off` |

## Readability (limits unchanged: body dE 12, close share 0.5, stripe dE 30)

The limits are defined on pictures of units and ground. How the bloom keeps off unit bodies:

1. **No glow source in the frame: exactly zero** (bit for bit, tests above); the readability margins of the haze doc stand as they are
   (smallest 0.1 dE, day and overcast under the occlusion's mean).
2. **Smoke and lit surfaces never enter** (no threshold, glow class only).
3. **It does not reach far:** for the largest light the pool puts in one place (an explosion of nine 50 to 68 px glows) the halo is
   0.119 linear (day) within 8 px of the glow and **0.00002 (day) to 0.00003 (dusk) beyond 128 px from its edge**
   (`the_halo_beyond_its_reach_is_inside_the_readability_budget`; at 96 px 0.0006). A single 64 px glow: 0.0003 at 96 px.
4. **A halo budget measured against the limits** (`terrain_readability.rs`, halo added equally to unit and ground after the worst haze,
   bisection): neutral 0.0072, day 0.00039, overcast 0.00059, dusk 0.0086 linear (the full test at 0.0003 still missed the body limit in day/colour by 0.08 dE, so the budget is lower). `HALO_BUDGET` 0.0002 holds under the three limits in every
   light (`every_shipped_light_keeps_the_three_limits_under_the_haze_and_the_bloom_halo`) and the bloom is at most 0.00003 beyond 128 px (pinned at 0.0002).
   Since the WP11.11l sweep (in the WP11.11k-2 branch): the reach test puts 14 glows of 64 px in one explosion and also two explosions
   side by side (`halo_case`); beyond 128 px the halo is at most 0.000031 (one, day), 0.000045 (one, dusk), 0.000036 (two, dusk), all
   under the one shared `sf_render::bloom::HALO_BUDGET` (0.0002), which the readability test reads too. With the haze mask of WP11.11k-2
   the halo budget is checked against a unit and its island ground, plain and under the occlusion's mean 0.966: it holds at 0.0002,
   smallest body dE 12.54 (day, colour, ao 0.966). A 24 px dot carries about 36 times the light of the grown 4 px dot
   (`the_shares_scale_each_source_and_a_grown_quad_keeps_its_light`, within 20 %); `DOWNSCALE` is tied to the literals in `effect.wgsl`
   (`bloom::tests::the_emissive_shader_uses_the_same_downscale`); no glow is the old picture bit for bit also with MSAA 4, haze,
   occlusion, the "bleach" grade and a smoke puff (`no_glow_is_the_old_picture_with_msaa_haze_occlusion_grade_and_smoke`).

**Gap, stated plainly:** inside the reach (about 100 px of a glow at game zoom) the halo is a veil over units and ground and takes the
dE between them down, as haze does; there, day and overcast have no room at all under the occlusion's mean (budget 0.0; the haze had already
used the 0.1 dE), plain day 0.0004. So a unit standing in the halo of a fresh explosion can read under dE 12 for the few tenths of a second
the flash lives. That is the look of bloom; whether the limits apply there is a decision for the owner, not taken here. No limit was lowered.

## Mutations (each reverted)

| Mutation | Fails (`bloom_gpu` unless named) |
|---|---|
| no depth test in `fs_emissive` | `a_flash_behind_a_building_does_not_bloom` |
| no Karis damping (knee huge) | `one_hot_pixel_does_not_light_the_chain_the_karis_average` |
| up chain in the wrong order (level 0 first) | six tests: `a_flash_behind_...`, `a_flash_raises_...`, `it_survives_a_resize_...`, `the_energy_is_the_same_...`, `the_halo_beyond_its_reach_...`, `the_lights_strength_and_gain_act_...` |
| smoke-class instance let into `vs_emissive` | `a_smoke_class_instance_writes_nothing_into_the_emissive_target` |
| tracer batch uses the particle slot | `the_shares_scale_each_source_and_a_grown_quad_keeps_its_light` |
| `grade_image` keeps the frame's strength | `the_grade_image_preview_runs_with_the_bloom_at_zero` |
| chain recorded without a glow source | `bloom_on_with_nothing_glowing_records_nothing_and_is_the_old_picture` |
| `min_px` ignored | `one_hot_pixel_...`, `the_shares_scale_each_source_and_a_grown_quad_keeps_its_light` |

## Cost

GTX 1650 (DX12, release, MSAA 4, 1600 x 900 bench window), `sf_game --crowd --fight --focus 512,512 --light day --bench --frames 700`, three
alternating runs of bloom on and off, laptop shared with other builds: GPU timer `bloom mean 0.032 / 0.033 ms, p99 0.059 / 0.060 ms` (two of the three
on-runs were read, the third line was cut off my log) against 0.000 with it off; frame p50 4.72 / 4.37 ms on against 4.66 / 4.36 ms off, p99 7.61 / 7.44
against 7.21 / 7.23: the difference is inside the run-to-run noise. This flight has few glow instances in view (the mean is over every frame, the chain is only
recorded in frames with a glow), so a frame full of flashes costs more than the mean; the chain itself is 7 small passes at quarter size and below. Not
measured: a frame with a large explosion in view. VRAM 2.76 MB at 1920 x 1080.

## Gaps

* Bloom is not hazed (see above) and not hidden by smoke puffs in front of a glow (the target is tested against the scene depth only).
* Sun glints on surfaces do not bloom in any shipped light (see "Light of the scene"). Only glow-class effect instances do.
* `lamps`, `cones` have no caller (11.11r).
* The Karis average takes about 8 % of the energy of a texel of 0.7 on the first step and more above (knee 4); halos of very bright cores are a little weaker.
* Day and overcast: no halo room under the occlusion's mean without the haze mask (above); with the mask of WP11.11k-2 the budget 0.0002 holds there.
