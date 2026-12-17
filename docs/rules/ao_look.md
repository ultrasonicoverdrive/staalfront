# Ambient occlusion (WP11.11i, presentation only)

Screen-space ambient occlusion from the resolved scene depth: contact darkening under tanks, in building corners and at tree
feet. Nothing here reads or writes `sf_sim`; no checksum depends on it. `--ao on|off` (default on) and `enabled` in
`assets/config/ao_look.ron`; off draws the old picture bit for bit. `--ao-debug` draws the occlusion alone, as grey.

## Pass layout (per frame, between the scene pass and the smoke pass)

1. `fs_depth`: the scene depth (sample 0 at MSAA 4) to a linear view depth, R32Float, at half resolution (`half_res`, default).
2. `fs_ao`: 8 taps on a golden-angle spiral, rotated by interleaved gradient noise per pixel, R8Unorm. The normal is rebuilt
   from the depth neighbours (the nearer one per axis, border-aware, turned to face the eye). Per tap: the cosine rise above
   the tangent plane (minus `bias_m`) times a linear falloff to `radius_m`; the sum times `OCCLUSION_GAIN` (5, calibrated:
   `strength` 1 takes the foot of a tall wall to about 0.56) gives the occlusion.
3. `fs_blur_x`, `fs_blur_y`: +-3 taps, Gaussian (sigma 1.5), weighted by depth and by the plane (`blur_sharpness`).
4. Composite (`composite.wgsl`, full resolution): bilateral upsample (depth weight, `upsample_footprints`) and a blend
   `dst * ao` onto the HDR scene (colour One / SrcAlpha, alpha Zero / One). Haze (11.11k) can ride on this pass.

Zoom-aware: the radius is in world metres; per pixel `fade = smoothstep(fade_px.to, fade_px.from, radius in pixels)`, so the
darkening goes away smoothly where the radius is a few pixels (far zoom). On the CPU `ao::worth_recording` skips all five passes
(`DrawStats.ao_passes == 0`, depth not stored) when the radius at the nearest ground is at most `fade_px.to`: from zoom about
0.76 at 1600x900 on a 1024 map; zooms 0.06 and 0.12 record.

## Rules

| Rule | Where | Pinned by |
|---|---|---|
| The numbers are RON, range-checked (radius 0.1..3, strength 0..2, bias 0..0.2, samples 4/8/12/16, ...) | `assets/config/ao_look.ron`, `sf_data::ao_look` | `the_shipped_look_is_pinned`, `a_broken_look_is_refused`, `every_number_of_the_shipped_look_is_inside_its_range_at_both_ends` |
| `AoParams` is 80 bytes and the same text in both shaders; the uniform carries look and camera | `ao.rs`, `ao.wgsl`, `composite.wgsl` | `ao::tests::the_params_are_five_vec4_and_the_two_shaders_have_the_same_struct`, `the_uniform_carries_the_look_and_the_camera` (strength 1.0 as a literal) |
| Both depth sample counts are read (token swap) | `ao::shader_source` | `every_depth_token_is_replaced_for_both_sample_counts`, `it_works_at_1_and_4_samples_after_switching_and_after_a_resize` |
| Flat ground is exactly 1 at pitch 45 and 80, MSAA 1 and 4, 4/16 taps, full resolution, and at 150 m and 300 m (radius 3) | `fs_ao` | `flat_ground_alone_has_the_value_one_exactly_...`, `flat_ground_is_one_with_every_tap_count_...`, `far_flat_ground_is_one_at_the_depths_of_a_far_zoom_...` |
| A box darkens its foot (0.56) and not the ground 0.95 m or 3 m away | `fs_ao` | `a_box_darkens_its_foot_and_not_the_ground_three_metres_away` |
| The radius is in metres: the same spot has the same value from 14 m and 28 m; a wider radius reaches further | `fs_ao` | `the_radius_is_in_metres_...` (0.809 / 0.809; 0.991 vs 0.872) |
| `strength` scales the darkening, 0 is none | `fs_ao` | `the_strength_scales_the_darkening_and_zero_is_none` (1.000, 0.779, 0.559, 0.230) |
| A step under `bias_m` does not darken, one above does | `fs_ao` | `a_step_under_the_bias_does_not_darken_and_one_above_it_does` (2 cm 0.991, 10 cm 0.691) |
| No halo: the top of a low slab and the ground behind a tower's top edge keep 1.0; the lit edge of a unit before a dark foot keeps 1.0 | blur depth weight, `near` falloff, upsample depth weight | `the_top_of_a_low_slab_...`, `the_ground_far_behind_the_top_edge_...`, `the_edge_of_a_unit_standing_before_a_dark_foot_...` |
| The fade makes a few-pixel radius darken less | `fade` | `where_the_radius_is_a_few_pixels_the_darkening_is_less` (0.559 vs 0.640) |
| Past the fade zoom nothing is recorded and the picture is the old one | `ao::worth_recording` | `far_past_the_fade_zoom_...`, `the_passes_are_skipped_...` |
| Off (no look, `enabled: false`, strength 0, switched on then off) is the old picture bit for bit; on only darkens | `Renderer::set_ao` | `off_is_the_old_picture_bit_for_bit_and_the_occlusion_only_darkens` (7948 bytes darker, 0 lighter) |
| MSAA 1 and 4 agree (0 of 65536 pixels differ by more than 40); resize rebuilds the targets | `rebuild_ao` | `it_works_at_1_and_4_samples_...` |
| The composite blend is `dst * a + rgb` and keeps the alpha channel | `composite::BLEND` | `the_composite_blend_is_dst_times_alpha_plus_rgb_...`, `off_is_...` |
| Readability limits (11.11b) hold under the occlusion at its measured mean over a unit and a 0.7 m ring (floor 0.85; measured 0.966 / 0.981) | `terrain_readability.rs` | `every_shipped_light_keeps_the_three_limits_under_the_ambient_occlusion_at_its_measured_mean`; the earlier readability tests unchanged |
| Goldens | `tests/golden/ao_{msaa1,msaa4,only}_256.png` | `the_scene_with_the_occlusion_matches_the_goldens` |
| `--ao on|off`, `--ao-debug` | `sf_game::args` | `the_ambient_occlusion_is_on_unless_switched_off` |

## Mutations (each reverted; test that failed)

| Mutation | Failing test |
|---|---|
| blur without the depth weight | `the_top_of_a_low_slab_keeps_the_value_one_beside_its_dark_foot` |
| no `bias_m` | `a_step_under_the_bias_does_not_darken_and_one_above_it_does` (flat-ground tests do not catch it) |
| upsample without the depth weight | `the_edge_of_a_unit_standing_before_a_dark_foot_keeps_its_value` (needs the quarter-pixel shifts to cover both texel parities) |
| no range term `near` | `the_ground_far_behind_the_top_edge_of_a_tower_is_not_darkened_by_it` |
| no fade | `where_the_radius_is_a_few_pixels_the_darkening_is_less` |
| `worth_recording` always true | `far_past_the_fade_zoom_the_passes_are_not_recorded_and_the_picture_is_the_old_one` |
| depth not stored when only the AO needs it | `a_box_darkens_its_foot_and_not_the_ground_three_metres_away` |
| normal not turned to the eye | `a_box_darkens_its_foot_and_not_the_ground_three_metres_away` |
| blend destination factor One instead of SrcAlpha | `off_is_the_old_picture_bit_for_bit_and_the_occlusion_only_darkens` |
| depth read at sample 1 in `fs_depth` | `it_works_at_1_and_4_samples_...`, `the_scene_with_the_occlusion_matches_the_goldens` |
| depth read at sample 1 in the composite | `the_edge_of_a_unit_standing_before_a_dark_foot_keeps_its_value` (the goldens and 1/4 tests do not catch it) |

## Cost and memory (GTX 1650 laptop, release, `sf_game --crowd --fight --focus 512,512 --bench --frames 1200`, 1600x900, msaa 4)

Three alternating runs each. Machine idle (load 2 %, two background rustc) for the first set: ao pass mean 0.562 / 0.561 / 0.547 ms,
p99 1.041 / 1.041 / 0.911 ms; GPU frame p99 2.83-2.87 ms with ao against 1.93-1.95 without. Second set with the final shader while the
laptop was 44 % busy (other builders compiling): ao mean 0.549 / 0.555 / 0.552, p99 1.026 / 1.031 / 1.041. Scene pass unchanged
(0.89 off, 0.90-0.93 on, inside the spread). Budget 0.9 ms typical / 1.2 ms worst: about 0.35 ms and 0.16 ms under. The `ao` figure is a
GPU timestamp span (depth, occlusion, two blurs, composite). Not an fps statement (PLAN section 13). The view holds few close objects;
a view full of vehicles at close zoom is not measured.

VRAM at 1600x900, half resolution: 800x450 x (4 B linear depth + 1 B + 1 B) = 2,160,000 bytes (2.06 MiB); full resolution 8,640,000.
Off or skipped: the targets are not built. With AO active the scene depth is stored (it was stored only when smoke was drawn).

## Gaps and deviations from the plan

* `sun_relief` (the plan's sun-side relief term) is dropped: the composite blends into the HDR and cannot read it.
* Effects and glow drawn inside the scene pass are dimmed by the occlusion like surfaces (the pass cannot tell them apart).
* The default `strength` is 1.0 with `OCCLUSION_GAIN` 5; the first formula (height over radius, squared falloff) was far too weak (foot 0.944).
* The occlusion formula has no CPU mirror; only `fade`, `linear_depth`, `projected_radius_px` have.
* The half-resolution upsample can leak at most one pixel at a depth edge: the test above catches a missing depth weight only via the shifts.
* The skip rule looks at the ground at the bottom-centre of the screen; tall objects near the camera at far zoom lose their AO.
* Cutout foliage (alpha to coverage) was not checked for noise in the occlusion; there are no shipped trees yet.
* The effect is subtle in the pictures: the sun shadow already darkens most contact areas; the look shows mostly under tank hulls, beside box feet and at the ring of a building.
