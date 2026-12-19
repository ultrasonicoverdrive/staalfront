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
| Normals | Leaf cards are lit by their normal on the side the viewer sees: the back face uses the flipped normal. |

## Rules

| Rule | Pinned by |
|---|---|
| The file is range-checked (cutoff range, wind numbers, zoom fade; unknown field or NaN refused); shipped values pinned. | `the_shipped_look_is_pinned`, `a_broken_look_is_refused` (sf_data) |
| Loader: MASK + `alphaCutoff` read per vertex into `MeshData::foliage` (`[weight, cutoff]`); out-of-range cutoff, MASK without texture, MASK on `team`, a cutout and an opaque textured material in one part are refused with a message; BLEND with transparent texels stays refused; a team vertex has cutoff 0 whether before or after the leaves. | `the_loader_reads_the_cutoff_and_the_sway_weights`, `without_colour_alpha_there_is_no_sway`, `the_loader_refuses_what_cannot_be_drawn`, `a_part_is_cutout_or_opaque_textured_never_both`, `a_team_vertex_in_a_cutout_part_is_never_dropped`, `the_loader_refuses_a_mask_that_says_two_things` |
| Cutout pipeline (`vs_cutout`, `fs_cutout`, vertex buffer 3 = `[weight, cutoff]`, no culling) draws cutout meshes after the opaque and skinned ones, one instanced call per mesh; the opaque pass skips them. At 4 samples with `alpha_to_coverage` the fragment is `fs_cutout_a2c` (alpha sharpened to one pixel, hardware coverage). | `dropped_texels_show_what_is_behind_and_kept_ones_the_leaf`, `the_cutoff_of_the_file_decides_which_texels_stay`, `four_samples_are_accepted_and_alpha_to_coverage_softens_the_edge`, `the_grove_at_*` (draw counts) |
| Both faces drawn; the back face is lit by the flipped normal. | `both_faces_are_drawn_and_the_back_is_lit_by_its_flipped_normal` |
| The sun shadow pass draws cutout meshes with the same alpha test and the same sway (`fs_cutout_shadow`, wind also in the light's globals): the shadow has the holes of the cards and moves with them. | `the_shadow_of_a_leaf_card_has_its_holes`, `the_shadow_sways_with_the_leaves` |
| Wind: `WindFrame::new(look, time_s, zoom)`; `Globals` carries 3 more `vec4` (272 bytes; copies in `terrain/decal/smoke.wgsl` follow). A vertex moves downwind by `amplitude x weight x lean` (travelling wave, gusts, sideways flutter, droop); weight 0 and calm are exact no-ops. The shader (`wind_offset`) agrees with the CPU `sway_offset` to 1.5 px on a 12 px move. | `foliage::tests::*`, `the_wind_moves_a_tip_as_the_cpu_says_and_leaves_the_foot_alone`, `a_model_without_sway_weights_does_not_move_in_the_wind`, `globals_size_matches_shader_layout` |
| Zoom aware: the amplitude is `strength_m` times the zoom share (full up to 0.35, smoothstep down to 0.1 at 0.9); the game passes the camera zoom and the **game clock** (`AnimBook::clock_at`, the clock of the units' clips and the decals) each frame (`set_wind`), never the wall clock: a paused game stands the trees still and `--shots` gives the same sway for the same tick. | `zoomed_out_the_wind_is_weaker_and_off_is_calm`, `the_zoom_fade_is_full_close_and_the_far_share_far`, `the_wind_follows_the_game_clock_not_the_wall_clock` (sf_game) |
| Goldens: `foliage_msaa1_256.png`, `foliage_msaa4_256.png` (five trees, day light and shadow, wind at 0.8 s). 4 then 1 sample is the picture of 1. Earlier goldens did not move (all of `foliage`-unrelated GPU suites passed unchanged). | `the_grove_at_one_sample_matches_the_golden`, `the_grove_at_four_samples_matches_the_golden_and_is_the_same_picture` |

## Mutation checks

Each applied in the working tree, the named test run, then reverted: M1 fs_cutout never discards -> `dropped_texels_show_what_is_behind...`; M2 back face keeps its normal -> `both_faces_are_drawn...`; M3 wind_offset moves nothing -> `the_wind_moves_a_tip...`; M4 wind ignores the weight -> `a_model_without_sway_weights...`; M5 shadow caster without alpha test -> `the_shadow_of_a_leaf_card_has_its_holes`; M5b light globals without wind -> `the_shadow_sways_with_the_leaves`; M6 cutoff range unchecked -> `the_loader_refuses_what_cannot_be_drawn`; M7 weight read as 1 -> `the_loader_reads_the_cutoff...`; M8 alpha to coverage off -> `four_samples_are_accepted...`; M9 zoom share ignored -> `zoomed_out_the_wind_is_weaker...`; M10 opaque pass also draws cutout meshes -> `the_grove_at_one_sample_matches_the_golden`; M11 team vertex gets the cutoff -> `a_team_vertex_in_a_cutout_part_is_never_dropped` (first NOT caught, the test then got the team-after-leaves order, then caught).

## Measured

`crates/sf_render/tests/foliage_cost.rs` (`--ignored`): 4,000 trees (3 crossed cards + sway, one mesh, one instanced call), 1280x720, GTX 1650 (DX12), dev profile opt-level 1, the renderer's GPU timestamps, 120 frames, two rounds. The machine was not idle (other builders may have been running; GPU times at this size are 0.2 to 1 ms and the two rounds differ by up to 0.2 ms, so treat differences below that as noise). "opaque" is the same mesh through the ordinary pipeline with a fully opaque texture (more pixels, no test).

Scene pass ms, round 0 / round 1: far camera (all 4,000 in view), 1 sample, no shadow: cutout 0.33 / 0.43, opaque 0.24 / 0.19; 4 samples: 0.46 / 0.42 vs 0.37 / 0.42; with sun shadow at 4 samples: 0.67 / 0.53 vs 0.46 / 0.57. Shadow pass (cutout casters): 0.17 / 0.09 vs 0.14 / 0.16. So at 4,000 trees the cutout costs about 0.1 ms over opaque in the scene pass at best, within noise at worst. Close camera: scene 0.64 / 0.50 vs 0.50 / 0.62 (1 sample, shadow). The game's `--bench` with 4,000 cutout trees was not possible: no foliage model is in the game yet (PR #234's props are not merged), so the in-engine test stands in; the laptop M0 benchmarks should rerun it once props exist.

## Screenshots

`docs/screenshots/wp11.11g/` (made by `SF_SAVE_SHOTS=... cargo test -p sf_render --test gpu -- foliage_gpu::`, software adapter, 256 px, hand-built tree atlas): `grove_calm_msaa1.png`, `grove_calm_msaa4.png` (wind off, t = 0), `grove_wind_t0.8s_msaa4.png`, `grove_wind_t1.9s_msaa4.png` (shipped wind at 0.8 s and 1.9 s). They show leaf cards with holes, soft edges at 4 samples, and dappled shadows with the holes of the cards.

## Gaps

* Zoom-aware haze is not done (not small: it needs the fog look and a distance term in every shader).
* No real foliage asset yet; the game wiring (`set_wind` each frame in the runner) has no test of its own and could not be shown in the game.
* Alpha is mip-filtered without coverage preservation, so leaves thin out at long distances (the atlas should keep a thick alpha; a fix is a shader mip bias or baked coverage).
* Cutout is rigid only (no skin), vertex sway only (no per-leaf flutter), and back faces get no translucency.
* The shadow caster tests alpha with a hard cutoff at one sample.
