# MSAA 4x on the scene pass (WP11.11d)

The scene pass (terrain, cell grid, models, skinned models, contact shadows, particles) can draw with 4
samples a pixel. Presentation only: the simulation does not know of it.

| Rule | Pinned by |
|---|---|
| The setting is 1 (off) or 4. Other counts, or a count the adapter cannot render for `Rgba16Float` and `Depth32Float`, leave it at 1. | `only_one_and_four_are_offered` |
| The renderer's own default is 1, so the 14 older goldens are untouched; the game starts at 4 (`--msaa 1\|4`, `DEFAULT_MSAA`), and the F1 panel switches between off and 4x. | `off_is_the_default_and_four_then_one_is_the_old_picture`, `msaa_takes_one_or_four` |
| At 4 the depth buffer and a colour target of the pass have 4 samples and resolve into the single-sample HDR target before the grade pass; the sun shadow, grade and icon passes stay single-sample. | `the_targets_of_the_scene_pass_agree_on_the_sample_count` |
| Every pipeline of the scene pass (scene, skinned, effect, contact shadow, terrain, cell grid) is made again for the count; wgpu refuses a draw whose pipeline and attachments differ. A terrain or cell layer made while 4x is on uses it too. | `a_full_frame_is_accepted_at_four_samples`, `a_resize_keeps_the_targets_in_step_at_four_samples`, `skinned_units_are_drawn_at_four_samples_too` |
| 4 then 1 gives the picture of before bit for bit. | `off_is_the_default_and_four_then_one_is_the_old_picture` |
| 4x has more in-between colours on the silhouettes, is otherwise the same picture, and matches `tests/golden/msaa4_256.png`. | `four_samples_smooth_the_edges_and_match_the_golden` |
| Memory at 1080p: 24,883,200 bytes (HDR, depth) off, 116,121,600 on: **+91.2 MB**. | `the_scene_targets_take_the_memory_written_down` |

## Measured (GTX 1650 laptop, 1920 x 1080 fullscreen, `--bench --frames 1800`, release, sun shadows on)

Runs alternated off, 4x, off, 4x; the machine was otherwise idle (mains power, no other GPU work).

| Scene | scene pass mean / p99 ms (off -> 4x) | frame p99 ms (off -> 4x) | GPU p99 ms |
|---|---|---|---|
| sandbox, 64 units | 0.505 / 0.969 -> 0.763 / 1.470 (second pair 0.504 / 0.963 -> 0.755 / 1.468) | 5.57 -> 5.96 (5.49 -> 5.97) | 1.44 -> 1.93 (1.43 -> 1.93) |
| `--crowd` | 0.524 / 0.930 -> 0.827 / 1.549 (0.523 / 0.928 -> 0.824 / 1.590) | 5.38 -> 5.79 (5.49 -> 6.03) | 1.29 -> 1.90 (1.29 -> 1.95) |

So 4x costs about 0.25 to 0.30 ms mean (0.5 to 0.65 ms p99) in the scene pass and 0.4 to 0.5 ms in the frame p99, far under
the 16.7 ms budget; that is the reason for the default of 4. The grade pass p99 moved between runs of the same setting
(0.22 and 0.41 ms), so it is not attributed to MSAA. The 5,000-unit M0 flight was not run with this change.

## The order of the game start (WP0.114c)

* The game start (`Runner::on_start`, `crates/sf_game/src/runner.rs`) calls `set_msaa` straight after `set_surface_look`, then the icon
  atlas, the terrain, the decal atlas, the smoke flipbook and the cell layer, and only then the occlusion, the haze and the bloom.
  Each of those is then made once, for the sample count in force; before, the occlusion was made three times, the haze three
  times, the bloom and the terrain pipeline twice. The eight scene pipelines are still made twice: `Renderer::build` makes them
  for one sample and `set_msaa` again.
* Since WP11.11v the order is that of `Runner::start_step`, done at once before the first frame or, behind the start menu, one step after each
  frame (`docs/rules/menus.md`, "While the ground is made"); the terrain pipelines are started before all of it, for the sample count asked for.
* Two orders give the same picture: looks, terrain, sample count (the old start) and sample count, terrain, looks (the new
  one): `set_msaa` and a resize make the occlusion, haze and bloom again when they are on, `set_terrain` the occlusion and
  the haze (the bloom does not need the terrain). This does not hold for every setter: `set_terrain_lod`, for one, does nothing
  without a terrain. Pinned by `look_reload::the_sample_count_first_start_draws_the_picture_of_the_old_order` (both orders on
  one renderer, same pictures bit for bit, with a glow half behind the ground so that the bloom is drawn, and once more
  without the occlusion, whose composite otherwise does the haze) and, for the order
  itself, by `look_reload::the_game_start_sets_the_samples_first_and_the_looks_after_the_terrain` (reads the start's source text).
* `SF_GPU_TRACE=1` prints `sf_render lap: <step> <ms> ms, done at <ms since the program began> ms` for every pipeline (WP11.11v) and for the renderer set-up steps (`Renderer::headless`, `build`,
  `set_msaa`, `set_terrain_with` (`GroundJob::make` and `take_ground`; the parts of `terrain_gpu::build`), `set_model_meshes`, `set_ao`, `set_haze`, `set_bloom`, `set_smoke_flipbook`, `set_decal_atlas`, the build pictures of the HUD, the decal, tuft and smoke pipelines, the terrain pipeline), and the game's own steps between the start of the program and the window.
  Nested steps print before the step that contains them; a step that returns early and builds nothing prints no line. The
  `Renderer::headless` lap starts once the process has its device slot, so waiting for the slot is not in it.
