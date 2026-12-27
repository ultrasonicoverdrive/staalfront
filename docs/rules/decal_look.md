# Ground decals (WP11.11e)

Structure aprons, scorch marks, craters and vehicle tracks are drawn on the terrain, inside the scene pass,
after the terrain and its cell overlay and before the contact shadows and the units. Presentation only: the
simulation does not know of them, no checksum depends on them, and `sf_sim` is unchanged.
All numbers are in `assets/config/decal_look.ron` (`sf_data::decal_look`, range-checked when parsed, compiled in).

## Rules

| Rule | Pinned by |
|---|---|
| The file is read and range-checked (every length, time, opacity, capacity; a fade longer than the life, a capacity of 0 or over 65,536, an unknown field are refused). The shipped values are `lift` 0.03 (+0.02 a metre across), apron from 6 cells and 1.2 m margin, scorch x1.3, x1.7 under a vehicle wreck (2 to 7 m), crater x0.9 (1.8 to 6 m, 6 m for a structure), 256 marks, 3,072 track pieces of 1.2 m, 1.7 m wide, 45 s with a 20 s fade. | `the_shipped_look_is_pinned`, `a_broken_look_is_refused`, `no_atlas_is_allowed` (sf_data) |
| A ring has a fixed capacity: when it is full the next piece overwrites the oldest, and the ring says it did; it is walked oldest first. The track ring and the mark ring both are rings. | `a_ring_overwrites_the_oldest_when_it_is_full`, `a_full_track_ring_keeps_the_newest_pieces_and_counts_the_rest`, `the_mark_ring_is_capped_too` |
| A decal holds full opacity until `fade_s` before the end of its life, falls linearly to 0 and is not built after it. An apron never fades. | `the_fade_holds_then_falls_to_nothing_at_the_end_of_the_life`, `a_piece_fades_over_the_end_of_its_life_and_is_not_drawn_after_it`, `marks_live_by_their_own_numbers_and_the_newest_lies_on_top`, `an_apron_is_opaque_and_never_fades` |
| Sizes follow the file: scorch = body x factor clamped, crater = splash x factor clamped. | `the_size_rules_are_the_ones_of_the_file` |
| A structure death gives a 6 m crater and a scorch mark; another death a scorch mark only when the body is big enough (a rifleman leaves none); an impact a crater only when the splash is big enough; a shot leaves nothing. Only events the player sees (the same filter as the effects) make marks. | `an_event_leaves_what_the_file_says`, `events_make_marks_in_the_book_and_only_when_seen`, `what_the_player_does_not_see_leaves_no_mark` (sf_game) |
| A vehicle lays one track piece per `segment_m` driven, from its interpolated view position, in a line the strip texture continues along; a jump over `max_gap_m` starts a new line; infantry, vessels, structures and a vehicle out of sight leave none. | `a_vehicle_lays_a_piece_for_every_segment_it_drives_and_a_jump_starts_a_new_line`, `the_strip_continues_from_one_piece_to_the_next`, `a_moving_vehicle_leaves_a_track_and_the_view_interpolates`, `only_vehicles_leave_tracks_and_a_vehicle_that_is_not_seen_leaves_none`, `only_vehicles_leave_tracks` (roster: the function the game hands the feed) |
| An apron is made for a structure of at least `min_cells` cells and kept while the snapshot has it; when it is gone the apron is gone. WP11.18c2: its opacity is 0.50, so that the trodden ground of the wear map, which has the ragged edge, comes through (`docs/rules/terrain.md`, "Ground in use"). | `a_skirt_is_ragged_and_reaches_for_the_road` (sf_game), `an_apron_is_kept_while_given_and_dropped_when_not`, `a_structure_with_a_big_footprint_gets_a_pad_and_a_small_one_does_not`, `plinths_are_the_footprints_of_the_structures` |
| The decal is laid on the terrain at 3 x 3 points (a slope or a cliff is followed; a step bigger than `shadow::MAX_SLOPE` is clamped) and floats `lift` + `lift_per_m` x size over it. | `the_lattice_follows_the_ground_and_a_cliff_is_clamped`, `a_bigger_decal_floats_higher` |
| Off (`enabled: false`, `--decals off`) builds nothing; the picture and the draw call count are those of before. A decal outside the view is left out. The variant and the turn come from a hash of the place and the order, not a random generator. | `off_makes_nothing`, `a_decal_outside_the_view_is_left_out`, `the_variant_and_the_turn_are_not_random`, `nothing_changes_without_decals` (GPU), `decals_are_on_unless_switched_off` |
| One instance is 6 x vec4 (96 bytes), a quad is 9 vertices and 24 indices; the shader's copies of `Globals`, `TerrainParams` and `sun_visibility` are the text of `terrain.wgsl` / `scene.wgsl`. | `an_instance_is_six_vec4_and_the_shader_reads_the_same_lattice`, `the_copies_in_the_decal_shader_are_the_ones_of_the_terrain_and_the_scene` |
| All decals are one draw call (instanced, alpha blended, depth test `LessEqual`, no depth write, depth bias -2 / -1) and change only their own part of the picture; a unit in front covers one. | `the_decals_are_one_call_and_change_only_their_part_of_the_picture`, `a_unit_in_front_covers_the_decal` |
| Lit like terrain: a scorch mark is darker than the ground it lies on and goes through the same sun and shadow code (`sun_visibility`), fog colour and the explored alpha. | `a_scorch_mark_is_darker_than_the_ground_and_lit_like_it` |
| MSAA: the pipeline is made again for the sample count (`set_msaa`), not for a new terrain or atlas; 4 then 1 gives the picture of 1 bit for bit. Setting the atlas before or after the terrain gives the same picture. | `decals_are_accepted_at_four_samples_and_four_then_one_is_the_old_picture`, `the_order_of_setting_up_does_not_matter` |
| WP11.11t (P3): tracks and marks are cut by the camera's zoom (0 nearest, 1 farthest): past `far_at` none is built (the ring is not walked), over the `fade_band` before it the opacity falls linearly to 0, never rising; `far_at` 1 never cuts (the list of before, bit for bit at every zoom). Aprons stay at every zoom. Shipped: tracks `far_at` 0.6, marks 0.8, both bands 0.15; range-checked (`far_at` 0..1, `fade_band` 0.01..1). The game hands the zoom to the book each frame (`DecalBook::set_zoom`); 0 until set, so the GPU tests, the golden and the near-zoom game shots do not move. Mutation: the band ignored (a step at `far_at`) fails `in_the_fade_band_the_opacity_falls_with_the_zoom`. | `past_far_at_no_track_or_mark_is_drawn_and_the_apron_stays`, `in_the_fade_band_the_opacity_falls_with_the_zoom`, `far_at_one_is_the_old_list_bit_for_bit`, `the_shipped_look_is_pinned` (sf_data) |
| The picture with decals is `tests/golden/decals_256.png`. The 14 older goldens are untouched (they have no decals: the renderer draws none until it is given some). | `the_scene_with_decals_matches_the_golden` |
| The atlas is the PNG and manifest of `tools/sf_fx_gen` (`decal_atlas`: entries with a kind, a rect, a size in mm and `tile_y` for strips; `flipbooks` is ignored); a manifest that does not fit the picture is refused with the reason; if it is missing or wrong the engine draws a placeholder atlas from the colours of the file (hash pinned) and says why on start. | `the_manifest_of_the_effect_generator_is_read`, `a_manifest_that_does_not_fit_the_picture_is_refused_with_the_reason`, `load_falls_back_to_the_placeholder_and_says_why`, `the_placeholder_atlas_has_every_kind_and_is_the_same_everywhere`, `the_placeholder_strip_wraps_and_its_padding_keeps_a_colour` |

## Craters as relief (WP11.20c)

A crater is a shape, not a picture: `fx/ground_craters.png` (`docs/pipeline/fx_gen.md`) holds normal, height and cover, the shader
takes the colour from the ground the crater lies in and the light from the sun and sky of the scene. Numbers: `relief` in
`decal_look.ron`. It is the same draw call and the same instance; `shape[3] = -1` marks it.

| Rule | Pinned by |
|---|---|
| Size: the rim is `rim_share` (0.62) of the size above, more or less by up to `vary` (0.22); the class of pictures (2 small, 4 medium, 2 large) goes by the size. Picture, mirror image, turn and size come from a hash of the place and the order. | `relief_craters_vary_by_place_and_are_sized_by_the_shell`, `the_shipped_look_is_pinned` (sf_data) |
| A shell within `merge` (0.75) of a living crater's rim radius deepens that one: it grows by `grow` (1.08) up to `max_rim_m` (5 m) and is new again, also in the ring: it is the last to be overwritten. Beside it: a second crater. | `a_shell_in_an_older_crater_deepens_it_and_one_beside_it_does_not`, `a_renewed_crater_is_the_last_to_drop_out_of_a_full_ring` |
| Life and fade are those of `crater`. A crater lies over scorch marks. No grass tuft stands within `bare` (1.5) rim radii while it lives (`docs/rules/terrain.md`, "Grass tufts"). | `relief_craters_fade_as_the_flat_ones_lie_over_scorch_and_bare_the_ground` |
| Colour: `soil` under grass, `road`, `rock` and `ore` on those cells, bare earth, mud and stones their own far colour times `own` (1.3); worn grass goes to earth as the ground does. The bowl is darker (`bowl`), the rim lighter (`rim`). | `a_relief_crater_is_lit_from_the_side_of_the_sun_and_dark_in_its_bowl` (GPU), `no_unit_loses_against_a_crater`, `the_earth_of_a_crater_is_that_of_its_own_ground` (GPU) |
| Under a red sun soil is greyer, so that ore stays the only strong orange: `warm_grey` (0.55) times `(0.75 - blue / red) / 0.75` of the sun, nothing at a sun whiter than that. Ore, road and rock keep their colour. | `soil_is_greyer_under_a_red_sun_and_the_same_under_a_white_one` (GPU) |
| What was thrown out thins from `fringe.0` (1.05) rim radii, its lumps last; at `fringe.1` (2.0) the picture is cut off, without changing the scale of the crater. The quad is the eight-sided shape round that circle. | `a_crater_ends_at_its_fringe` (GPU), `a_crater_picture_is_cut_off_where_its_earth_ends_and_keeps_its_scale`, `the_eight_sides_of_a_crater_lie_round_its_circle` |
| No crater on water or on a bridge, and none reaches onto it from the bank. A shell that falls there is not in the book either (`Ground::can_dig`): it takes no place in the ring, clears no tufts and deepens no crater on the bank. | `no_relief_crater_on_water_or_on_a_bridge`, `a_crater_beside_water_or_a_bridge_stays_on_the_land` (GPU), `a_shell_on_water_or_a_bridge_is_not_in_the_book`, `only_water_and_bridges_cannot_be_dug`, `a_shell_in_the_water_leaves_nothing_in_the_book` (sf_game) |
| On a slope the quad of a crater lies in the slope and is lit with its normal. | `a_crater_on_a_slope_lies_in_it_and_is_lit_as_it` (GPU) |
| Readability: against the mean colour of a whole crater (within 1.6 radii of its rim, the shadow of the rim left out), in all seven lights, a unit's body keeps dE 12 on soil, cracked earth and stones and its player stripes 30. Mud is under 12 without a crater too; there a crater may cost at most 0.3. **Not held:** the bowl by itself (see "Not done"). | `no_unit_loses_against_a_crater` |
| `relief.enabled: false`, or a crater file that is missing or does not fit (the reason is printed, and that the craters are drawn flat), gives the flat craters of before, bit for bit. | `with_relief_off_the_craters_are_the_flat_ones_bit_for_bit`, `a_crater_file_that_does_not_fit_is_refused`, `load_falls_back_to_the_placeholder_and_says_why` |

**Cost.** `crater_pictures::what_the_craters_cost` (ignored), GTX 1650, 1920 x 1080, 4 samples, light `low_dusk`, median of the scene
pass in ms, the three kinds by turns, two runs that agree within 0.02 ms. "Shells" is how many fell in the field in view:

| shells | zoom | none | flat | relief | relief over flat |
|---|---|---|---|---|---|
| 20 | 0.12 / 0.30 / 0.55 | 2.95 / 2.67 / 2.65 | 3.11 / 2.77 / 2.67 | 3.10 / 2.81 / 2.67 | -0.01 / +0.04 / 0.00 |
| 60 | 0.12 / 0.30 / 0.55 | 3.07 / 2.69 / 2.65 | 3.63 / 3.01 / 2.69 | 3.77 / 3.10 / 2.70 | +0.14 / +0.09 / +0.01 |
| 200 | 0.12 / 0.30 / 0.55 | 3.06 / 2.68 / 2.65 | 3.86 / 3.42 / 2.77 | 4.02 / 3.59 / 2.79 | +0.16 / +0.17 / +0.03 |

The price is in the covered pixels: the picture cut off at the fringe with the eight-sided quad took +0.46 / +0.45 (200 shells) down
to +0.08 / +0.09; the wider fringe with its lumps gave back about 0.08.

**Not done.** The bowl alone does not keep the limit of 12 for a unit's body. Measured once with the maths of `no_unit_loses_against_a_crater`,
mud left out, the mean colour within 0.7 rim radii: in the sun the least is dE 6.0 (scout on stones, light `neutral`), under 12 in 25 of 42
pairs of light and earth; with the shadow of the rim on all of it 1.1 (heavy tank on road, `low_dusk`), under 12 in all 42. The player
stripes keep 30 in both (least 35.3, mud included). The ground itself is not lowered: a soldier or a vehicle in a crater stands at ground level, over the bowl. Craters on
mud are faint in high sun. The fight benchmark (`--bench --fight`) makes no crater at all: none of its 6,257 impacts has a splash
(`craters_in_view_of_the_fight_benchmark`, ignored, prints the count), so it cannot show what they cost.

Pictures: `docs/screenshots/wp11.20c/`.

## Pipeline

`sf_game::decal_feed::DecalFeed` (events, plinths of the snapshot, vehicle views, game clock) fills a
`sf_render::decal::DecalBook` (rings, aprons); `build(now, frustum)` returns the live `DecalInstance`s in the
order aprons, tracks, marks (the newest mark on top); `Renderer::set_decals` uploads them, `set_decal_atlas`
gives the texture (Rgba8UnormSrgb, mip chain, the strips wrap with explicit gradients). The shader
(`assets/shaders/decal.wgsl`) drapes the 3 x 3 lattice, lights the result like terrain and applies fog and the
explored alpha. Game time is the animation clock, so a paused game does not fade its marks.

## Measured

GTX 1650 laptop (discrete, DX12), 1080p fullscreen, release, `--bench --fight --frames 1800`, MSAA 4, sun shadows on, mains
power; runs alternated `--decals-full`, `--decals off`, `--decals-full`, `--decals off`. The machine was not idle: another
builder was compiling (processor load 44% before the first run, 11% earlier), which shows in the CPU numbers more than the GPU ones.
`--decals-full` fills the track ring (3,072 pieces) in a block in the middle of the map; the bench flight passes over it, so
decals are drawn in part of the frames (the new `bench: decals:` line counts them).

| | decals off (2 runs) | `--decals-full` (2 runs) |
|---|---|---|
| scene pass mean / p99 ms, whole flight | 0.765 / 1.470 and 0.766 / 1.466 | 0.911 / 1.812 and 0.909 / 1.823 |
| frames that drew decals | 0 | 1161 of 1798, up to 3,091 instances, mean 2,453 |
| scene pass mean in those frames / in the others | - | 0.968 and 0.966 ms / 0.806 ms (637 frames) |
| GPU p99 ms (whole frame) | 1.94 and 1.93 | 2.29 and 2.28 |
| frame p99 ms (cpu p99) | 5.86 and 5.79 (5.66, 5.63) | 7.23 and 7.09 (7.05, 6.91) |

So a full track ring costs about 0.15 ms of scene pass over the flight, about 0.16 to 0.2 ms in the frames that
draw it, and 0.35 ms in the GPU p99. The frame p99 rises 1.3 to 1.4 ms, and the CPU p99 rises by the same amount:
that is the cost of building 3,000 instances (frustum test, fade) and uploading 290 KB a frame on the worst frames, not
of the GPU; it is far under the 16.7 ms budget but it is the part worth lowering (cache the built list between frames) if the ring grows.
The 5,000-unit flight and the CI/lavapipe frame time were not run with decals.

Screenshots (`docs/screenshots/wp11.11e/`, `--fight --vehicle-trial`, placeholder atlas, zoom 0.1 and 0.3): `decals_off_zoom_*.jpg`
(tick 906 and 927) and `decals_on_zoom_*.jpg` (tick 907 and 924); `detail_off_left_on_right.jpg` crops the same part of zoom 0.3
at both settings: craters and scorch where the shells fell, two track lines behind the blue tank, none behind the infantry. No
structure with a footprint of 6 cells or more stands in this scene, so there is no apron in the screenshots; an apron is part of
the scene of the golden `crates/sf_render/tests/golden/decals_256.png` (not looked at separately in the game).

### WP11.11t: the cut by zoom (18-12-2026)

`sf_game --crowd --units 5000 --bench --seconds 20 --haze off --decals-full` (the flight goes to the middle and strategic zooms), release,
GTX 1650, two rounds each, no `rustc` running. The parent build (`wp/11.11l-bloom`, before the cut) against this branch: frames that drew
decals 3137 and 3140 of about 3300 against 2237 and 2238 of about 3400, **mean instances a frame 887 and 873 against 44 and 41** (up to
3072 against 782 and 799). The scene pass mean is the same (0.963, 0.964 against 0.971, 0.960 ms): at the far zooms the pieces are a
pixel or less and cost little fill, so what the cut saves is the instance upload and the vertex work, not measurable in the scene pass
on this machine. (The two builds differ by more than the cut: this branch carries the haze mask and the dust; the decal numbers are
the book's own counts.)

## Gaps

* The atlas of PR #216 (`wp/11.12f-fx-gen`) is in `assets/fx/` since the join (J2); the game reads it with no
  fallback (`runner::scene_look_tests::the_game_reads_the_shipped_decal_atlas_and_smoke_flipbook`). The
  screenshots of this doc were taken with the placeholder atlas and are not retaken.
* The decal follows the terrain at 9 points: on a rough slope a bump between them can show through (the extra
  lift hides a few decimetres); a quad is not cut at the edge of the map, and there is no shroud edge treatment
  other than the fog colour and explored alpha.
* An apron under a real structure was not seen in the running game (no scene of the screenshot set has a structure of 6 cells); it is tested through the feed (`a_structure_with_a_big_footprint_gets_a_pad_and_a_small_one_does_not`) and in the GPU golden.
* The mips come from `BaseTexture::mip_chain`; a track strip seen from a very low angle can alias.
* Marks and tracks are not saved or replayed: they live in the renderer's feed only (a new scene clears them).
