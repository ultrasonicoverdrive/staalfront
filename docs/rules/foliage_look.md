# Cutout foliage and wind (WP11.11g)

Alpha-tested (cutout) leaf cards, and a vertex sway driven by a per-vertex weight and one global wind. Presentation only:
`sf_sim` is untouched, no checksum depends on it. Numbers are in `assets/config/foliage_look.ron` (`sf_data::foliage_look`,
range-checked when parsed, compiled in).

## glb conventions (what a prop generator must write)

| Item | Convention |
|---|---|
| Material | `alphaMode: "MASK"` on a material with a `baseColorTexture` (PNG, `TEXCOORD_0`). Not `team`, no skin. `doubleSided` is ignored: cutout is always two-sided. |
| Cutoff | `alphaCutoff` (glTF default 0.5) must lie in `cutout.cutoff_min..=cutoff_max` of `foliage_look.ron` (0.05 to 0.95), else the load fails. |
| Alpha | The texture's alpha is coverage (not the team mask): texels with alpha below the cutoff are dropped. |
| Sway weight | **`COLOR_0` alpha** (a `VEC4`, normalised u8/u16 or float): 0 = rigid (trunk), 1 = full wind (leaf tip). No `COLOR_0`, or a `VEC3` one: weight 0. `COLOR_0` rgb still multiplies the colour (baked shading). |
| Part | A part is cutout or opaque-textured, never both (one texture per part). A `team` primitive may sit in a cutout part; it is never dropped and never swayed. One atlas holds trunk (opaque, weight 0) and leaves. |
| Atlas | Pad islands by at least 2 to 4 texels, keep the card's UVs inside the island (the sampler filters across an island's edge), and paint the transparent texels in the leaf's own colour (mips and filtering blend colour by texel, not by alpha). |
| Normals | Leaf cards are lit by their normal on the side the viewer sees: a normal that points away from the viewer is mirrored in the plane across the view (`towards_viewer`), whichever face is seen. So a card may carry the normal of its crown; for a flat card seen straight on it is the flipped normal. |

## Rules

| Rule | Pinned by |
|---|---|
| The file is range-checked (cutoff range, wind numbers, zoom fade; unknown field or NaN refused); shipped values pinned. | `the_shipped_look_is_pinned`, `a_broken_look_is_refused` (sf_data) |
| Loader: MASK + `alphaCutoff` read per vertex into `MeshData::foliage` (`[weight, cutoff]`); out-of-range cutoff, MASK without texture, MASK on `team`, a cutout and an opaque textured material in one part are refused with a message; BLEND with transparent texels stays refused; a team vertex has cutoff 0 whether before or after the leaves. | `the_loader_reads_the_cutoff_and_the_sway_weights`, `without_colour_alpha_there_is_no_sway`, `the_loader_refuses_what_cannot_be_drawn`, `a_part_is_cutout_or_opaque_textured_never_both`, `a_team_vertex_in_a_cutout_part_is_never_dropped`, `the_loader_refuses_a_mask_that_says_two_things` |
| Cutout pipeline (`vs_cutout`, `fs_cutout`, vertex buffer 3 = `[weight, cutoff]`, no culling) draws cutout meshes after the opaque and skinned ones, one instanced call per mesh; the opaque pass skips them. At 4 samples with `alpha_to_coverage` the fragment is `fs_cutout_a2c` (alpha sharpened to one pixel, hardware coverage). | `dropped_texels_show_what_is_behind_and_kept_ones_the_leaf`, `the_cutoff_of_the_file_decides_which_texels_stay`, `four_samples_are_accepted_and_alpha_to_coverage_softens_the_edge`, `the_grove_at_*` (draw counts) |
| Both faces drawn; the back face is lit by the normal turned to the viewer. | `both_faces_are_drawn_and_the_normal_of_the_crown_is_turned_to_the_viewer` |
| The sun shadow pass draws cutout meshes with the same alpha test and the same sway (`fs_cutout_shadow`, wind also in the light's globals): the shadow has the holes of the cards and moves with them. | `the_shadow_of_a_leaf_card_has_its_holes`, `the_shadow_sways_with_the_leaves` |
| Wind: `WindFrame::new(look, time_s, zoom)`; `Globals` carries 3 more `vec4` (272 bytes; copies in `terrain/decal/smoke.wgsl` follow). A vertex moves downwind by `amplitude x weight x lean` (travelling wave, gusts, sideways flutter, droop); weight 0 and calm are exact no-ops. The shader (`wind_offset`) agrees with the CPU `sway_offset` to 1.5 px on a 12 px move. | `foliage::tests::*`, `the_wind_moves_a_tip_as_the_cpu_says_and_leaves_the_foot_alone`, `a_model_without_sway_weights_does_not_move_in_the_wind`, `globals_size_matches_shader_layout` |
| Zoom aware: the amplitude is `strength_m` times the zoom share (full up to 0.35, smoothstep down to 0.1 at 0.9); the game passes the camera zoom and the **game clock** (`AnimBook::clock_at`, the clock of the units' clips and the decals) each frame (`set_wind`), never the wall clock: a paused game stands the trees still and `--shots` gives the same sway for the same tick. | `zoomed_out_the_wind_is_weaker_and_off_is_calm`, `the_zoom_fade_is_full_close_and_the_far_share_far`, `the_wind_follows_the_game_clock_not_the_wall_clock` (sf_game) |
| Goldens: `foliage_msaa1_256.png`, `foliage_msaa4_256.png` (five trees, day light and shadow, wind at 0.8 s). 4 then 1 sample is the picture of 1. Earlier goldens did not move (all of `foliage`-unrelated GPU suites passed unchanged). | `the_grove_at_one_sample_matches_the_golden`, `the_grove_at_four_samples_matches_the_golden_and_is_the_same_picture` |

## What a wood costs (WP11.20w-1)

Two pine woods in view at the zoom a match starts at (0.30) cost about 2.9 ms GPU before this package (table below). Three cures, each a commit and a switch of its own (two more, skipping a fragment that alpha to coverage leaves uncovered and drawing the leaf lists near to far, were measured at under 0.05 ms and went out again); `sf_game --woods all|none|LIST` leaves only the named ones on, for a measurement.

| Cure (`--woods` name) | Rule | Pinned by |
|---|---|---|
| `levels` | A model of a pack may have its own `lod_px` in `models.ron`; without it the pack's holds. The pine and oak files leave level 0 at 9 px per metre of the **diameter** of their box (that, not the height, is what is compared), the sapling files at 8, the four hedge files at 48. The level goes by the distance to the eye, so a tree at the top of the picture is the first to change: the sizes are such that at zoom 0.30 (1920x1080, a map of up to 448 m, flat ground: m2, m5 and the others; **not** the 896 m maps m6 and m7, see below) also the smallest tree a map places, with its foot in the far corner, is on level 0, also when it comes back from level 1 (15 per cent hysteresis). About 4 per cent is left for ground that lies lower. **On the 896 m maps (m6, m7) the claim does not hold:** the camera stands farther off and the pine in the far corner, coming back from zoom 0.60, stays on level 1 (the first part of the test, coming from close up, passed; the test stops at its first failure, so oak and sapling were not checked there; the sizes were not changed and no px figure was taken for 896 m). A gap, not a fix. In the middle of the picture the trees are on level 1 at 0.60; the hedges are on level 1 at 0.30. The change to level 2 stays at 30 px. | `foliage_levels::the_smallest_tree_in_the_far_corner_keeps_its_finest_level_at_the_start_zoom`, `a_tree_in_the_middle_is_on_level_1_at_060_and_a_hedge_on_its_second_level_at_the_start_zoom`, `the_switch_sizes_are_pinned_and_only_the_plants_have_their_own`, `switch_sizes_of_a_model_that_do_not_fall_are_refused` |
| `shadow` | `cost.shadow_level`: a leaf model casts from this level, or from the drawn one when that is coarser. The scene pass never draws the stand-in. Only for a model that is one fixed cutout part in every level (`ModelSet::shadow_casters`). | `a_coarser_level_casts_the_shadow_and_the_finest_is_still_the_one_you_see`, `foliage_levels::a_plant_casts_its_shadow_from_the_level_of_the_look_or_a_coarser_one`, `the_shadow_of_a_leaf_card_has_its_holes` |
| `taps` | `cost.shadow_taps`: 1, 4 or 9 lookups per lit leaf fragment. Four stand at the corners of a square that blurs as wide as the nine. Other surfaces keep nine. | `fewer_shadow_taps_keep_the_grove_and_reach_the_shader`, `the_steps_in_the_edge_of_a_shadow_on_a_leaf_are_those_of_the_number_of_taps`, `a_leaf_in_the_open_is_as_bright_at_every_number_of_shadow_taps` |

The numbers are range-checked and pinned with the rest of `foliage_look.ron`. A cure that gives under 0.05 ms goes out again.

**What the levels cover.** The plants were made anew for this (`docs/rules/props_v6.md`, "Leaf cards"): before, level 1 of the pine covered 0.73 of level 0 and of the broadleaf 0.74. That was not seen at play zoom, where the trees were on level 0 down to 60 px, but it stood in the way of changing earlier: the crowns would have thinned. Now, from the test named below (mean of three turns; pitch 45 / pitch 80 / a sun 38 degrees up; overdraw as cards over a covered pixel, cut out or not):

| Model | level 1 over level 0 | level 2 over level 1 | card overdraw level 1 | card overdraw level 2 |
|---|---|---|---|---|
| pine | 0.95 / 1.01 / 0.93 | 0.97 / 1.02 / 0.95 | 1.6 / 3.0 / 1.4 | 1.7 / 2.9 / 1.5 |
| broadleaf | 0.97 / 1.01 / 0.93 | 0.91 / 1.02 / 0.90 | 2.2 / 3.0 / 2.0 | 1.9 / 2.4 / 1.8 |
| sapling | 0.97 / 1.01 / 0.93 | 0.94 / 0.93 / 0.94 | 1.7 / 3.0 / 1.6 | 1.7 / 3.0 / 1.6 |
| hedge | 0.95 / 0.98 / 0.95 | 1.05 / 0.99 / 1.06 | 2.6 / 1.0 / 2.9 | 1.9 / 0.8 / 2.0 |

`props_v6::a_coarser_level_covers_and_colours_like_the_finer_one_and_is_cheap` holds the committed files to at least 0.93 and 0.85, at most 3.0 and at most 3 dE. Level 2 is now full enough to cast the shadow; `shadow_level` stays 1 until that is measured.

**The bench.** `--reveal` shows the whole map, only together with `--shots` or `--gpu-times`: without it most of the wood lies in the fog and is not drawn. With `--gpu-times` the seconds of `--exit-after` count from the first frame, and the script stops with an error at a run without models or with too few samples. `assets/bench/m2_wood.ron` (the map m2, nobody plays) and `m2_wood_fight.ron` (waves on the strip south of the pine woods, `--waves`; pinned by `sf_game` `logic::wood_bench`). A match with `--waves` is in no file: the waves are not in its command log, so F5, the autosave and the last match are refused (`a_match_with_waves_is_never_saved`), and a match, a load or a replay started from the menu has no waves (`a_scene_started_from_the_menu_has_no_waves`); a restart keeps them. `python -I scripts/woods_cost.py --game target/release/sf_game --view wood|bare|fight` plays the lists of cures in alternating rounds and prints shadow, scene and frame ms; a wood costs `wood` less `bare`.

What the numbers say and what not: `none` is a fair stand-in for the game before this package for **pines** (level 0 has the same 1089 triangles); the oak has 1374 against 1180, so with oaks `none` is a little dearer than before. Both woods of the bench are pine: oaks and hedges were not measured, and "a wood" below is a pine wood.

Measured on a quiet GTX 1650, 1920x1080, `--reveal`, release build of this head (the shipped switch sizes), alternating rounds. GPU ms as shadow / scene / whole frame (medians over the rounds), and the worst p99 of the frame over the rounds:

| View | Rounds | `none` | `all` (shipped) |
|---|---|---|---|
| bare, zoom 0.30 | 4 | 0.20 / 2.76 / 4.18, worst p99 4.34 | 0.07 / 2.70 / 3.99, worst p99 4.16 |
| wood, zoom 0.30 | 4 | 0.77 / 4.98 / 7.07, worst p99 7.31 | 0.22 / 4.68 / 6.20, worst p99 6.40 |
| wood, zoom 0.60 | 4 | 0.52 / 3.07 / 4.69, worst p99 4.92 | 0.16 / 2.32 / 3.56, worst p99 3.73 |
| fight, zoom 0.30 | 4 | 0.92 / 5.84 / 8.15, worst p99 8.92 | 0.31 / 5.53 / 7.22, worst p99 8.13 |
| fight, zoom 0.30, second set | 5 | 1.02 / 5.83 / 8.24, worst p99 9.07 | 0.33 / 5.53 / 7.24, worst p99 8.16 |

A pine wood costs 6.20 - 3.99 = 2.2 ms at zoom 0.30 (2.9 ms with `none`, the game before this package) (7.07 - 4.18). At zoom 0.60 the whole frame of the wood is 1.13 ms under `none` (3.56 against 4.69); no bare view was measured at 0.60.

**What was missed.** The aim was a worst p99 of at most 8.0 ms in the fight beside a wood. It is 8.13 and 8.16, so **just missed**; per round the worst p99 lies between 7.89 and 8.16. It is about 0.9 ms under the old woods (frame median 7.22 against 8.15). This is accepted because the cheaper first switch sizes (trees on level 1 at zoom 0.30: fight frame 6.72, worst p99 7.49) show holes in the oaks and smooth cones for the pines, and a size halfway (13 px per metre: 7.16, worst p99 8.02) saved no more than the noise. The shipped sizes stay.

The picture `docs/screenshots/wp11.20w-1/wood_zoom_0.30.jpg` is the game at zoom 0.30 with the shipped sizes (1920x1080, a wood of pines and oaks, sun shadow): the trees are on their finest level.

**A tree changing level while the camera zooms.** `foliage_gpu::a_tree_changes_level_between_zoom_030_and_060_without_a_jump_in_colour_or_cover` draws the shipped oak and pine through the instancer, in the light of `day` with its sun shadow, at six zoom steps round the zoom of their change (0.540 for both, in the middle of the picture; three steps on each level) and compares the crown's mean colour (per channel, of 255) and its cover (share of the square of its diameter). Measured (software adapter) across the change: oak 1.6 and 0.008, pine 1.3 and 0.002; between two steps on one level at most 0.7 and 0.002. The limits are 3 and 0.01. The colour and the cover do not jump; the shape does: level 1 has no visible trunk and its crown is made of clumps (strip in `docs/screenshots/wp11.20w-1/`).

## Mutation checks

Each applied in the working tree, the named test run, then reverted: M1 fs_cutout never discards -> `dropped_texels_show_what_is_behind...`; M2 back face keeps its normal -> `both_faces_are_drawn...`; M3 wind_offset moves nothing -> `the_wind_moves_a_tip...`; M4 wind ignores the weight -> `a_model_without_sway_weights...`; M5 shadow caster without alpha test -> `the_shadow_of_a_leaf_card_has_its_holes`; M5b light globals without wind -> `the_shadow_sways_with_the_leaves`; M6 cutoff range unchecked -> `the_loader_refuses_what_cannot_be_drawn`; M7 weight read as 1 -> `the_loader_reads_the_cutoff...`; M8 alpha to coverage off -> `four_samples_are_accepted...`; M9 zoom share ignored -> `zoomed_out_the_wind_is_weaker...`; M10 opaque pass also draws cutout meshes -> `the_grove_at_one_sample_matches_the_golden`; M11 team vertex gets the cutoff -> `a_team_vertex_in_a_cutout_part_is_never_dropped` (first NOT caught, the test then got the team-after-leaves order, then caught).

## Measured

`crates/sf_render/tests/foliage_cost.rs` (`--ignored`): 4,000 trees (3 crossed cards + sway, one mesh, one instanced call), 1280x720, GTX 1650 (DX12), dev profile opt-level 1, the renderer's GPU timestamps, 120 frames, two rounds. The machine was not idle (other builders may have been running; GPU times at this size are 0.2 to 1 ms and the two rounds differ by up to 0.2 ms, so treat differences below that as noise). "opaque" is the same mesh through the ordinary pipeline with a fully opaque texture (more pixels, no test).

Scene pass ms, round 0 / round 1: far camera (all 4,000 in view), 1 sample, no shadow: cutout 0.33 / 0.43, opaque 0.24 / 0.19; 4 samples: 0.46 / 0.42 vs 0.37 / 0.42; with sun shadow at 4 samples: 0.67 / 0.53 vs 0.46 / 0.57. Shadow pass (cutout casters): 0.17 / 0.09 vs 0.14 / 0.16. So at 4,000 trees the cutout costs about 0.1 ms over opaque in the scene pass at best, within noise at worst. Close camera: scene 0.64 / 0.50 vs 0.50 / 0.62 (1 sample, shadow). The game's `--bench` with 4,000 cutout trees was not possible: no foliage model is in the game yet (PR #234's props are not merged), so the in-engine test stands in; the laptop M0 benchmarks should rerun it once props exist.

## Screenshots

`docs/screenshots/wp11.11g/` (made by `SF_SAVE_SHOTS=... cargo test -p sf_render --test gpu -- foliage_gpu::`, software adapter, 256 px, hand-built tree atlas): `grove_calm_msaa1.png`, `grove_calm_msaa4.png` (wind off, t = 0), `grove_wind_t0.8s_msaa4.png`, `grove_wind_t1.9s_msaa4.png` (shipped wind at 0.8 s and 1.9 s). They show leaf cards with holes, soft edges at 4 samples, and dappled shadows with the holes of the cards.

## Gaps

* Plants change level at once, without a fade: the jump is only as small as the two levels are alike.
* Zoom-aware haze is not done (not small: it needs the fog look and a distance term in every shader).
* No real foliage asset yet; the game wiring (`set_wind` each frame in the runner) has no test of its own and could not be shown in the game.
* Alpha is mip-filtered without coverage preservation, so leaves thin out at long distances (the atlas should keep a thick alpha; a fix is a shader mip bias or baked coverage).
* Cutout is rigid only (no skin), vertex sway only (no per-leaf flutter), and back faces get no translucency.
* The shadow caster tests alpha with a hard cutoff at one sample.
