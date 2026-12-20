# Soft, lit smoke and dust (WP11.11f)

The smoke-class particles of `effects.ron` (everything that is not `glow`: muzzle smoke, wreck and damage smoke,
exhaust, dust) are drawn as soft puffs of a flipbook instead of flat discs. A puff fades out where it meets the
ground or a model, because its shader reads the scene's depth (1 or 4 samples), and it is lit by the sun and the sky
of the light preset in force (`light_look.ron`). Lights (muzzle flashes, fire, sparks, tracers, death flashes) stay
additive discs in the scene pass. Presentation only: the simulation does not know of it, no checksum depends on it,
and `sf_sim` is unchanged. All numbers are in `assets/config/smoke_look.ron` (`sf_data::smoke_look`, range-checked
when parsed, compiled in).

## Rules

| Rule | Pinned by |
|---|---|
| The file is read and range-checked (grid 1 to 8, frame 8 to 256 px, scale, density, fade, thickness, sun, ambient, wrap, scatter, spin; an unknown field or a NaN is refused). The shipped values: `sort` true, `size_scale` 1.6, `density_gain` 1.5, soft `fade_m` 1.2 and `thickness` 0.6, light `sun` 1.0, `ambient` 1.0, `wrap` 0.45, `scatter` 0.35, shadowed, `spin_rad_s` 0.3, frame blend on, placeholder 4 x 4 frames of 64 px. | `the_shipped_look_is_pinned`, `a_broken_look_is_refused`, `no_atlas_is_allowed` (sf_data) |
| A smoke-class particle (not `glow`, not a death flash) becomes a puff: world position, diameter `(size + growth x age) x size_scale` metres (not clamped in pixels), linear tint, alpha `effect alpha x smoke curve x zoom weight x density_gain` (using optional `alpha_curve` / `size_curve` from `effects.ron`, see `docs/rules/effects.md`), the flipbook frame running over its life, an angle from a seed of its serial plus `spin_rad_s x age`. Glowing particles, flashes and tracers are the instances they were, bit for bit. A puff off the screen or behind the camera is left out; at the strategic zoom (weight 0) there are none. | `emit_soft_sends_the_smoke_class_to_the_puffs_and_leaves_the_rest_as_before`, `a_puff_is_the_effects_numbers_times_the_look`, `a_puff_keeps_its_size_in_metres_and_is_left_out_off_screen_or_behind_the_camera` (sf_render); `soft_smoke_takes_the_smoke_class_and_leaves_the_light` (sf_game) |
| Sorting (`sort: true`): in `FxPlayer::frame_with`, right after `emit_soft`, puffs are sorted back to front by clip `w = view_proj.row(3).dot(pos.extend(1.0))` (larger `w` first; equal `w` keeps input/age order) via `sf_render::smoke::sort_back_to_front`, with a reusable `SortScratch` (no allocation after the first frame, NaN-safe). `Renderer::set_smoke` stays a plain copy. | `puffs_are_sorted_far_to_near`, `puffs_at_equal_depth_keep_their_order`, `sorting_does_not_allocate_after_the_first_frame`, `a_near_puff_is_drawn_over_a_far_puff_whatever_the_buffer_order` (sf_render); `the_games_puffs_are_sorted_far_to_near` (sf_game) |
| Off (`--smoke off`, `enabled: false`) draws the smoke-class particles as flat discs as before: no puff is built, uploaded or drawn. A flipbook the GPU does not take turns the smoke flat again. | `flat_smoke_is_the_default_and_makes_no_puffs`, `turning_it_off_gives_the_discs_again`, `smoke_is_soft_unless_switched_off` (args), `nothing_changes_without_smoke` (GPU) |
| The puffs are one instanced draw call in a pass of their own after the scene pass (premultiplied alpha, into the resolved single-sample HDR target, no depth attachment), and change only their part of the picture. The scene pass stores its depth only in a frame that has puffs. | `the_puffs_are_one_call_and_change_only_their_part_of_the_picture`, `nothing_changes_without_smoke` |
| Soft: the puff's front stands `thickness` of its radius before its card; its alpha falls to 0 over `fade_m` metres in front of the surface behind it (the depth buffer, linearised with the terms of the camera). A puff in the ground or behind a model is hidden; one in front of a model covers it; one that meets the ground shows less the wider `fade_m` is. | `a_puff_in_the_ground_or_behind_a_model_is_hidden_and_one_in_front_covers_it`, `a_puff_that_meets_the_ground_shows_less_the_wider_its_soft_edge`, `the_depth_terms_turn_a_depth_buffer_value_into_a_view_depth` |
| Lit: the flipbook's baked normal (card axes: right, up, towards the camera) is turned into the world with the camera's axes and the puff's angle, then lit by the preset's sun colour (wrapped round the dark side by `wrap`), the hemisphere ambient, the sun shadow map when `shadowed`, and `scatter` times the sun when the camera looks towards it. A sun on the left lights the left of a puff and one on the right the right; a dimmer light is a darker puff and a red sun a redder one. | `the_light_in_force_reaches_the_puff`, `a_puff_in_the_sun_shadow_is_darker_only_when_shadowed`, `the_looks_light_numbers_change_the_puff`, `the_camera_axes_are_the_screen_axes`, `the_baked_normals_look_out_of_the_card_and_tilt_with_the_surface` |
| A puff is drawn no bigger on the screen than `max_px` (320): when it would be, its size in metres is cut to that, which bounds the fill cost of smoke that fills the screen. | `a_puff_that_would_fill_the_screen_is_drawn_no_bigger_than_the_cap`, `a_broken_look_is_refused` (the range) |
| `--smoke-full` (a benchmark switch) fills the pool once with 1,500 smoke particles (3 m, in a 28 m disc at the middle of the map, aged past the fade-in, an hour of life) so that `--bench` measures a full load; `--smoke off` with it measures the flat discs on the same particles. | `the_benchmark_switch_fills_the_pool_once_with_puffs_at_full_alpha`, `smoke_is_soft_unless_switched_off` (args) |
| MSAA: the scene's depth is read as `texture_depth_2d` at 1 sample and as `texture_depth_multisampled_2d` at 4 (sample 0 of the pixel); the layout, the bind group and the pipeline are made again on a resize and on a change of the count. 4 then 1 gives the picture of 1 bit for bit. A flipbook given while 4 is on is drawn. | `smoke_is_accepted_at_four_samples_stays_soft_and_four_then_one_is_the_old_picture`, `a_flipbook_given_while_four_samples_are_on_is_drawn`, `the_shader_has_one_depth_type_for_each_sample_count` |
| One puff is 3 x vec4 (48 bytes), the uniform 7 x vec4 (112 bytes); the shader's copies of `Globals` and `sun_visibility` are the text of `terrain.wgsl`, `scene.wgsl` and `decal.wgsl`. | `an_instance_is_three_vec4_and_the_params_seven`, `the_params_struct_of_the_shader_is_the_seven_vec4_of_the_cpu`, `the_copies_in_the_smoke_shader_are_the_ones_of_the_terrain_the_decals_and_the_scene`, `the_params_carry_the_look` |
| The flipbook is the PNG and manifest of `tools/sf_fx_gen` (the entry of `flipbooks` named in the look: a grid, `frame_px`, `frames`, RGB = baked normal, A = density), checked against the picture and refused with the reason when it does not fit; if it is missing or wrong the engine draws a placeholder from the numbers of the look (hash pinned, every frame's edge empty) and says why on start. | `the_manifest_of_the_effect_generator_is_read`, `a_manifest_that_does_not_fit_the_picture_is_refused_with_the_reason`, `load_falls_back_to_the_placeholder_and_says_why`, `the_placeholder_flipbook_is_the_same_everywhere_and_is_a_flipbook` |
| The picture with puffs is `tests/golden/smoke_256.png`. The older goldens are untouched (the renderer draws no puff until it is given a flipbook and puffs). | `the_scene_with_smoke_matches_the_golden`; every other `sf_render` test passes unchanged |

## Pipeline

`sf_game::fx::FxPlayer::frame_with` calls `ParticlePool::emit_soft`, which writes the glowing instances as before and
the smoke-class ones as `sf_render::smoke::SmokeInstance`s; the runner hands both to the renderer
(`set_effects`, `set_smoke`) and the flipbook once per scene (`set_smoke_flipbook`). Order of a frame: sun shadow, scene
pass (terrain, decals, shadows, models, glowing effects; depth stored when there are puffs), smoke pass, grade pass.
The puffs are drawn after the glowing effects, so a puff in front of a flash dims it and one behind it also does: the
flash does not write depth (gap, below).

## Measured

GTX 1650 laptop (discrete, DX12), 1080p exclusive fullscreen, release, `--bench --fight --frames 1800`, MSAA 4, sun shadows
on, mains power; runs alternated soft / off / soft / off. The machine was not idle: the processor load seen just before
a run was 47, 5, 8 and 3 % (plain fight) and 7, 7, 15, 6 % (first full run), 22, 19, 1, 7 % (capped full run), because another
builder was compiling. "Scene pass" is the GPU time from the end of the sun shadow pass to the end of the smoke pass (the
smoke pass is inside it); `off` means the flat discs of before, from the same particles.

**The plain fight bench** (the shipped flight): soft and off cannot be told apart, because there is hardly any smoke in
view in that flight (puffs in 46 and 43 of 1,799 frames, at most 2).

| | off (2 runs) | soft (2 runs) |
|---|---|---|
| scene pass mean / p99 ms | 0.765 / 1.499 and 0.766 / 1.507 | 0.769 / 1.503 and 0.765 / 1.499 |
| GPU p99 ms (whole frame) | 1.96 and 1.97 | 1.97 and 1.96 |
| frame p99 ms (cpu p99) | 5.94 (5.75) and 6.22 (6.04) | 6.09 (5.89) and 6.04 (5.80) |

**A full load** (`--smoke-full`: 1,500 puffs 4.8 m across, puffs drawn in 861 of 1,799 frames, up to 1,504, mean 1,194). The
first rows are from the build before `max_px` existed (a puff was never clamped); the capped rows are the shipped 320 px.

| | off (flat discs) | soft, no cap | soft, `max_px` 320 |
|---|---|---|---|
| scene pass mean / p99 ms | 0.797 / 1.591 and 0.795 / 1.582 | 1.953 / 9.385 and 1.951 / 9.388 | 1.365 / 6.756 and 1.360 / 6.822 |
| scene pass mean in the frames with puffs / without | - | 3.335 and 3.334 / 0.683 and 0.681 | 2.112 and 2.109 / 0.679 and 0.671 |
| GPU p99 ms (whole frame) | 2.07 and 2.06 | 9.92 and 9.92 | 7.23 and 7.33 |
| frame p99 ms (cpu p99) | 6.46 (6.20) and 6.43 (6.24) | 10.41 (10.26) and 10.33 (10.16) | 8.57 (8.41) and 8.34 (8.14) |

So 1,500 large puffs cost about 0.57 ms of scene pass over the flight and 1.4 ms in the frames that draw them with the
cap, 1.15 and 2.65 ms without it; the worst frames (a camera close to many puffs) go from 1.6 to 6.8 ms. That is the fill
cost of overdraw, in a scene with about 700 times the smoke of the fight bench; it is within the 16.7 ms budget but it is the
cost to watch, and `max_px` and `size_scale` are the levers. The CPU side (building and uploading 1,500 puffs, 72 KB) is the
rest of the frame p99 rise. The 5,000-unit flight, a real heavy fight and the CI/lavapipe frame time were not run with smoke.

**Back-to-front sort cost (WP11.11q0):** `sf_game --fight --bench --smoke-full`, release, 3 alternating pairs (`sort: true` vs `sort: false` in `smoke_look.ron`, ~16,200 frames/run, up to 1,540 puffs, mean 1,271 in ~6,680 frames):

| Pair | `sort: true` cpu p99 (frame p99, gpu p99) | `sort: false` cpu p99 (frame p99, gpu p99) | `on - off` cpu p99 |
|---|---|---|---|
| 1 | 9.80 ms (9.95, 9.63) | 9.90 ms (10.08, 9.88) | -0.10 ms |
| 2 | 9.83 ms (9.99, 9.77) | 9.92 ms (10.09, 9.90) | -0.09 ms |
| 3 | 9.85 ms (10.00, 9.79) | 9.87 ms (10.05, 9.89) | -0.02 ms |

Sorting adds no measurable CPU p99 cost at 1,500+ puffs (zero allocation after the first frame).

## Screenshots

`docs/screenshots/wp11.11f/` (`sf_game --fight --vehicle-trial --windowed`, placeholder flipbook): `fight_soft_zoom_0.1_tick906.jpg`
and `fight_flat_zoom_0.1_tick906.jpg` (the same scene, soft and flat; tick 906), `fight_soft_zoom_0.3.jpg` and `fight_flat_zoom_0.3.jpg`
(tick 923 and 924: a burning wreck's smoke over the ground, soft against flat discs); `smoke_full_soft_zoom_0.05.jpg`
and `smoke_full_flat_zoom_0.05.jpg` (`--smoke-full`, tick 306: the red building is seen through smoke that fades where it meets
its walls and the ground, against flat discs), and the same at zoom 0.15 (tick 323 and 324). `real/` has two shots with the
flipbook of PR #216 in a scratch copy of `assets/fx/` (no start note about a fallback: the file was read and passed its
manifest).

## Gaps

* Two puffs very close in depth can swap draw order from frame to frame as they pass each other (no depth quantum yet).
* The depth is read at sample 0 of the pixel, so at 4 samples the soft edge along a model's silhouette is not
  multisampled.
* Glowing effects (flashes, fire) do not write depth, so smoke is drawn over them whatever their distance.
* The flipbook of PR #216 (`wp/11.12f-fx-gen`) is in `assets/fx/` since the join (J2); the game reads its
  `smoke_puff` entry with no fallback
  (`runner::scene_look_tests::the_game_reads_the_shipped_decal_atlas_and_smoke_flipbook`). One flipbook serves
  all smoke-class effects: `dust_puff` and `explosion_smoke` of that PR are not used yet.
  No code reads those two entries (only `smoke_look.ron` names a flipbook, and it names `smoke_puff`; checked
  by grep in join J3). The particle effect `dust_puff` of `effects.ron` and `prop_fx.ron` (`dust_effect`) is a
  different thing with the same name: a smoke-class particle, drawn with the `smoke_puff` flipbook.
* Puffs do not cast shadows and are not lit by fog-of-war tint; the runner is not covered by a test (the soft path
  is tested at `FxPlayer`, renderer and shader level; the wiring in `runner.rs` is seen in the screenshots and the
  `bench: smoke` line).
