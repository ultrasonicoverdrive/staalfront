# Build plan WP11.11j2 tufts, and a check of the WP1.19 plan (Fable low, 22-12-2026)

Read-only work: no file written, no cargo run, nothing rendered. All line numbers are `origin/main` at d45c2825 (PR #284 merged). PR #285 was read on `origin/wp/1.18-gizmos` at 2535edc9 (open, based on d45c2825). No EA, OpenRA or Relic source was consulted.

---

# Part 1: Build plan WP11.11j2 tufts

Branch `wp/11.11j2-tufts`, PR against `main`, about 14 h. **Complex package** (new pipeline and shader, a shared bind-group layout change, game wiring, goldens, readability). It can be split into j2a (CPU only, steps S1 to S3, simple) and j2b (GPU and game, S4 to S9, complex).

## 1. Goal and out of scope

Goal: draw the committed tuft atlas on grass-family ground. Tufts are scattered once per map on the CPU from the j0 weight mask, drawn instanced in the scene pass, and fade out with distance from the eye. They obey fog of war, the wear map, and seen structures.

Out of scope:
- No stamping of the wear map (j3). j2 only reads it.
- No change to `sf_sim`, the map format, `sf_terrain_gen`, the atlas or its manifest.
- No sun-shadow casting by tufts (they receive only).
- No per-unit trampling (decision 12).
- No new look file (decision 1).
- No change to `terrain.wgsl` beyond none at all: the terrain picture must stay bit-identical.

## 2. What exists today

| Fact | Where |
|---|---|
| `Layer` (5 values), `WeightMask::texel`, `green`, `leading`, `generate` | `crates/sf_data/src/terrain_weights.rs:37, 252, 263, 270, 416` |
| The mask is generated inside the terrain build when splat is on and no override is given; it is not kept on the CPU afterwards | `crates/sf_render/src/terrain_gpu.rs:775`, wear map made at `:823`, dummy at `:869` |
| Splat is on only with a terrain layer, a non-empty family and no photo mode | `terrain_gpu.rs:671-686` |
| Terrain bind group (group 1): bindings 0..6 old, 7..11 splat; `wear_map` is binding 10; all are fragment-only | `assets/shaders/terrain.wgsl:149-163`, `terrain_gpu.rs:958, 1056-1100` |
| Wear in the terrain shader; eye distance for the detail fade (120 to 320 m) | `terrain.wgsl:366-369, 382-384` |
| Fog of war on the terrain, and the copy the decals use (colour mix, alpha times explored) | `terrain.wgsl:703-712`, `assets/shaders/decal.wgsl:244-253` |
| The decal shader is the model for a ground shader: copies `Globals`, `sun_visibility`, `TerrainParams`, binds group 1 = terrain, group 2 = own atlas | `decal.wgsl:22-136` |
| `WearMap` with CPU mirror, `write_rect`, `fill`, `data()` | `crates/sf_render/src/wear.rs:7-125` |
| Renderer splat state and setters; `set_terrain_with` | `crates/sf_render/src/renderer.rs:309-314, 2656-2693, 2696-2730` |
| Scene pass: terrain, cell overlay, decals; then contact shadows and haze islands; ground dust; static meshes; units; cutout foliage; effects | `renderer.rs:2923-3011, 3014-3026, 3028-3036, 3038, 3069, 3195-3231, 3236` |
| Haze mask targets: `untouched_target` (ground pipelines), `cutout_target` (writes 0). Islands use depth compare `Always` and blend `Max` | `crates/sf_render/src/haze_mask.rs:25-33, 60-67, 244-245` |
| Cutout foliage pipeline, A2C choice, `fs_cutout`, `fs_cutout_a2c`, `wind_offset` | `renderer.rs:4117-4175`, `assets/shaders/scene.wgsl:523, 584, 596` |
| Wind per frame and its CPU copy | `crates/sf_render/src/foliage.rs:19, 64`; `Globals.wind*`, `Globals.eye` at `scene.wgsl:17-45`; eye written at `renderer.rs:2802` |
| The test that lists every shader copy of `Globals` | `crates/sf_render/src/scene.rs:484` |
| `SplatLook` and its range checks; the shipped `splat` block | `crates/sf_render/src/terrain_look.rs:151, 596`; end of `assets/config/terrain_look.ron` |
| Atlas: 1024 x 512, 8 cells of 256, straight alpha, sRGB; manifest with `kind`, `rect`, `world_mm`, `root_v`, `sway_top_pct`, `coverage_pct` | `assets/terrain/tufts/README.md`, `assets/terrain/tufts/tufts_manifest.ron` |
| `BaseTexture::mip_chain` averages colour in linear light, alpha as stored, no coverage fix | `crates/sf_render/src/texture.rs:290, 321-350` |
| Game wiring of splat: `--splat on|off`, decision per scene, hand-over before `set_terrain` | `crates/sf_game/src/args.rs:181-184, 593`; `crates/sf_game/src/runner.rs:1468-1493, 5296-5314` |
| Aprons: seen structures only, footprint grown by `apron.margin_m` | `crates/sf_game/src/decal_feed.rs:109-127` |
| Readability limits: body mean 12, ring 10.5; the only splat test is the per-map far mean | `crates/sf_render/tests/terrain_readability.rs:37, 1324, 2156` |
| Golden helper and the two splat goldens | `crates/sf_render/tests/gpu/terrain_splat_gpu.rs:697, 714` |
| Camera: distance 12 m at zoom 0, pitch 45 degrees near to 80 far, fov 45, start zoom 0.30 | `assets/config/camera.ron` |
| `terrain_look.ron` is a "restart needed" route | `crates/sf_game/src/look_reload.rs:108` |

Differences from the earlier design notes:
- `engine-upgrades-plan.md` j2 put `vs_tuft` in `scene.wgsl` with the 11.11g fragment. That path carries a 96-byte instance, the material group and the cutout haze target (writes 0). This plan uses an own small shader instead (decision 2).
- The same note faded by camera zoom. j1 fades by eye distance in metres; j2 does the same (decision 8).
- "Old terrain goldens stay because splat and tufts are off in the test default" still holds, but by a different mechanism: the shipped RON has `splat.enabled: true` and the `Renderer` default is `terrain_splat: None`. j2 copies that pattern.

## 3. Design decisions (the builder does not choose)

1. **Look data.** A block `tufts` in `assets/config/terrain_look.ron`, parsed by `terrain_look.rs` as `Option<TuftLook>` next to `splat`. No new file, so no new reload route and no new LICENSES row.
2. **Own shader and pipeline.** New `assets/shaders/tufts.wgsl`, new `crates/sf_render/src/tufts.rs` (CPU) and `crates/sf_render/src/tufts_gpu.rs` (GPU). Bind groups: 0 = globals, 1 = the terrain's group (params, fog, wear), 2 = tuft atlas and sampler. The full `Globals` copy goes into the `full` list of the test at `scene.rs:484`.
3. **Instance: 16 bytes.** `root: [f32; 3]`, `packed: u32` (bits 0..2 cell, 3..10 yaw in 1/256 turn, 11..18 scale, 19..26 fade hash, 27 hidden). One static buffer for the whole map, instances stored contiguously per 32 m chunk.
4. **Geometry.** Two crossed vertical cards per tuft (8 vertices, 12 indices, one shared index buffer), built in the vertex stage from the instance. Card size from the manifest's `world_mm` times the instance scale. Bottom edge at `root_v + 1` (resweep note). Both faces drawn. Normal is straight up, so a tuft is lit like level ground: the decal's light line (`decal.wgsl:236-241`) with `sun_visibility`.
5. **Atlas upload.** Cut the 8 cells into a `texture_2d_array` of 8 layers of 256 x 256, sRGB, with per-layer mips and clamp to edge. Small mips then cannot bleed between cells. Mips via the linear-light average of `texture.rs`, then a coverage guard per level: if the share of texels with alpha >= 128 is below the manifest's `coverage_pct` minus 1, scale that level's alpha up until it is met. VRAM: 8 x 256 x 256 x 4 x 4/3 = 2.80 MB.
6. **Scatter rule (CPU, at `set_terrain_with`, after the terrain build).** Integer hash of `(seed, x, z, k)` built like the mask's patches. Per metre texel `(x, z)`:
 - Skip if the 4 m cell's type is not in `splat.family`.
 - Skip if the texel centre is within `border_clear_m` of a cell outside the family (the terrain's border ramp is 2 m plus 0.7 m wobble).
 - `leading(x, z)` picks the kind: `GrassGreen` gives `green_a/b/c`, or `mixed` when the dry byte is at least `mixed_from`; `GrassDry` gives `dry_a/b`; `EarthCracked` and `StonePebbles` give `stones_a/b`; `Mud` gives nothing.
 - Count = `per_m2 x density[kind]`, whole part plus one more when the hash is under the fraction.
 - Position inside the texel, yaw, scale (`scale_min..scale_max`) and fade hash come from further hash bits. Root height from `TerrainGround` (`crates/sf_render/src/ground.rs:82`).
 - If the map total passes `max_total`, every candidate is kept with probability `max_total / total` (same hash), so the thinning is even.
7. **The mask on the CPU.** `TerrainGpu` keeps the `WeightMask` it used when splat is active (one field, 4 bytes per square metre). Do not generate it twice. **Tufts exist only when splat is active**: `--splat off`, photo mode, or a map without a terrain layer gives zero tufts.
8. **Distance fade, in metres from the eye, per instance in the vertex stage.** `t = smoothstep(fade_from_m, fade_until_m, distance)`.
 - Thinning: an instance whose fade hash is below `t` collapses to a point.
 - Shrink: height times `1 - t`.
 - Colour: pulled toward the leading layer's `far_mean` by `max(ground_blend, t)`.
 - With A2C the alpha is also multiplied by `1 - t`. With one sample only thinning and shrinking act.
 - When `Globals.eye` is the zero vector (orthographic test views) `t = 0`, as the terrain does.
9. **Chunk selection (CPU, per frame).** A 32 m chunk is drawn when its box intersects the frustum (`crates/sf_render/src/frustum.rs:77`) and its nearest point is within `fade_until_m` of the eye. Adjacent selected chunks merge into one draw. If the selected instances pass `max_drawn`, whole chunks are dropped farthest first. Nothing is drawn past `fade_until_m`: zero draw calls.
10. **Draw slot and haze mask.** Directly after the decals inside the terrain block (`renderer.rs:3011`), before the contact shadows. Depth test and depth write on. Haze target `untouched_target()`: a tuft is ground. Because the islands ignore depth, a tuft on a unit's island is as clear as the ground beside it, and a tuft elsewhere is hazed like the ground. Do not use `cutout_target()`: it would punch hazed holes into the islands.
11. **Fog of war, in the fragment stage, the decal's lines.** Colour mixed to the fog tint by `fog_dim` where not visible; alpha times `explored`. Under the shroud alpha is 0, so every fragment is discarded (one sample) or has zero coverage (A2C).
12. **Wear map, in the vertex stage.** `textureLoad(wear_map, root texel, 0).r`; height times `1 - smoothstep(wear_from, wear_cut, wear)`. This needs binding 10's visibility to become vertex and fragment (`terrain_gpu.rs` layout). The layout is shared with the terrain and decal pipelines; the picture must not change. With the 1 x 1 dummy there are no tufts anyway (decision 7).
13. **Units on tufts.** Tufts are not removed under units in j2. They are short (largest card 0.5 m times `scale_max`), depth-tested, and j3's wear removes them under tracks. The contact shadow does not darken a tuft that stands in it; judge that on picture P4.
14. **Structures.** New `Renderer::set_tuft_blockers(&[TuftBlocker { min: [f32; 2], max: [f32; 2] }])`. An instance whose root lies in a blocker gets the hidden bit; only chunks touched by a changed blocker are rewritten. The game passes the footprint of every **seen** structure (the `view_shown` rule of `decal_feed.rs:112`), grown by `apron.margin_m`. An unseen structure hides nothing, or missing tufts would reveal it.
15. **MSAA.** At 4 samples with `foliage_look.cutout.alpha_to_coverage` the fragment uses the sharpening of `fs_cutout_a2c`; at 1 sample a discard at `cutoff`.
16. **Wind.** A copy of `wind_offset`; the weight is `sway_top_pct / 100` on the top vertices and 0 at the root. No own wind numbers.
17. **Switch.** `sf_game --tufts on|off`, default on, honouring `tufts.enabled`. `Renderer` default is no tufts, so every existing GPU test stays bit-identical. The renderer gets `set_terrain_tufts(Option<TuftSet>)` and a test override `set_terrain_tuft_look`.
18. **Stats.** `DrawGroup::Tufts`, `DrawStats.tuft_draw_calls`, `tuft_instances`, and `Renderer::terrain_tuft_bytes()` (atlas plus instance buffer).
19. **Shader reload.** `tufts.wgsl` joins the rebuild tuple at `renderer.rs:1385-1407` and the MSAA rebuild.

The `tufts` block and its range checks (`deny_unknown_fields`):

```
tufts: (
  enabled: true,
  manifest: "terrain/tufts/tufts_manifest.ron",
  seed: 20261222,
  per_m2: 1.2,
  density: (green: 1.0, dry: 0.7, stones_on_earth: 0.15, stones_on_stone: 0.3),
  mixed_from: 48,
  border_clear_m: 2.0,
  scale_min: 0.8,
  scale_max: 1.2,
  cutoff: 0.5,
  ground_blend: 0.35,
  fade_from_m: 55.0,
  fade_until_m: 110.0,
  wear_from: 0.15,
  wear_cut: 0.45,
  chunk_m: 32,
  max_drawn: 24000,
  max_total: 400000,
),
```

| Key | Range |
|---|---|
| `manifest` | relative, normal components only (the splat rule) |
| `per_m2` | 0..=4 |
| `density.*` | 0..=1 |
| `mixed_from` | 1..=255 |
| `border_clear_m` | 0..=8 |
| `scale_min`, `scale_max` | 0.25..=2, `min <= max` |
| `cutoff` | 0.05..=0.95 (the foliage range) |
| `ground_blend` | 0..=1 |
| `fade_from_m`, `fade_until_m` | 5..=400, `from < until` |
| `wear_from`, `wear_cut` | 0..=1, `from < cut` |
| `chunk_m` | 8..=128, power of two |
| `max_drawn` | 0..=60000 |
| `max_total` | 0..=1000000 |

Budget arithmetic (mine, from `camera.ron`; not measured): at 110 m a 0.5 m card is about 6 px high at 1080p, at 55 m about 12 px. `m1` is 384 x 384 m: at most about 177,000 instances, 2.8 MB. The cap of 400,000 is 6.4 MB. The old estimate for the pass was 0.3 ms typical and 0.6 ms worst on the GTX 1650; that stays the target.

## 4. Steps

| Step | What | Files | Hours |
|---|---|---|---|
| S0 | `git fetch origin`; branch from `origin/main`. If #285 is merged first, start from that main | - | 0.1 |
| S1 | `TuftLook`, parse, range checks, the RON block, loader tests | `terrain_look.rs`, `terrain_look/tests.rs`, `terrain_look.ron` | 1.0 |
| S2 | Manifest reader, atlas cut into 8 layers, mips with the coverage guard, `TuftSet::load` | `tufts.rs`, `tufts/tests.rs`, `lib.rs` | 1.5 |
| S3 | Scatter, chunk index, blockers, chunk selection, CPU copy of the fade | `tufts.rs`, `tufts/tests.rs` | 2.5 |
| S4 | Readability probe first (prints only), then the two tests of section 5 | `tests/terrain_readability.rs` | 1.0 |
| S5 | `tufts.wgsl`, pipeline, atlas upload, instance buffer, binding 10 visibility, `Globals` list | `tufts.wgsl`, `tufts_gpu.rs`, `terrain_gpu.rs`, `scene.rs` | 2.5 |
| S6 | Renderer: setters, scatter after the terrain build, draw slot, stats, shader reload, MSAA rebuild | `renderer.rs` | 1.5 |
| S7 | GPU tests and the two goldens; ignored cost probe | `tests/gpu/tufts_gpu.rs`, `tests/gpu/tufts_cost.rs`, `tests/gpu/main.rs`, `scripts/test-tiers.tsv` | 2.0 |
| S8 | Game: `--tufts`, hand-over beside the splat set, blockers from seen structures | `args.rs`, `runner.rs`, `runner/terrain_photo_tests.rs` | 1.0 |
| S9 | Pictures, bench on the laptop GPU, docs, mutations, PR body | docs | 1.5 |

Total about 14.6 h.

## 5. Tests to add

CPU, `crates/sf_render/src/terrain_look/tests.rs`:

| Test | Asserts |
|---|---|
| `the_shipped_tuft_numbers_are_pinned` | every key of the block against literals |
| `the_loader_refuses_broken_tuft_numbers` | `fade_from >= fade_until`, `wear_from >= wear_cut`, `scale_min > scale_max`, `per_m2` 4.1, `chunk_m` 24, `max_drawn` 60001, cutoff 0.01, an unknown key: each refused with its reason |
| `a_look_without_a_tufts_block_has_no_tufts` | `tufts()` is `None`, nothing else changes |

CPU, `crates/sf_render/src/tufts/tests.rs`:

| Test | Asserts |
|---|---|
| `the_manifest_has_eight_cells_in_the_documented_order` | names, kinds, `world_mm`, `root_v` of the committed manifest |
| `the_layers_are_the_atlas_cells` | layer i, texel (0, 0) and (255, 255), equal the atlas texels of cell i |
| `every_mip_keeps_the_cells_coverage` | for each layer and each level down to 8 texels, coverage at 128 is at least `coverage_pct - 1` |
| `the_same_map_gives_the_same_tufts` | two scatters of the generated 64-cell map are equal; another seed differs; an FNV of the instance bytes is pinned for seed 1 |
| `no_tuft_stands_off_the_grass_family` | on the generated 64-cell map and on `m2`: every root lies in a family cell and at least `border_clear_m` from any other cell |
| `the_leading_layer_picks_the_kind` | hand-built masks: all green gives only `green_*`; green with dry byte 60 gives only `mixed`; dry leading gives only `dry_*`; earth and stone give only `stones_*`; mud gives none |
| `the_density_is_per_square_metre` | an all-green 64 x 64 m map at `per_m2` 1.0 gives 4096 instances within 5 percent; at 0 none |
| `the_map_total_holds_the_cap` | `max_total` 500 on that map gives at most 500, spread over at least 3 of the 4 chunks |
| `a_blocker_hides_only_what_stands_in_it` | hidden bit set exactly for roots inside the rectangle; clearing the list unsets them; only touched chunks are reported dirty |
| `chunks_past_the_fade_are_not_selected` | an eye 200 m away selects nothing; an eye above the map selects only chunks within `fade_until_m` and inside the frustum |
| `the_drawn_cap_drops_the_farthest_chunks` | with `max_drawn` 1000 the selection sums to at most 1000 and holds the nearest chunk |
| `the_fade_thins_and_shrinks` | CPU copy: at `fade_from_m` every instance is full height; at the midpoint about half are collapsed (within 10 percent) and the rest are half height; at `fade_until_m` none remain |
| `worn_ground_has_no_tufts` | CPU copy: wear below `wear_from` gives full height, at `wear_cut` and above zero |

Readability, `crates/sf_render/tests/terrain_readability.rs`:

| Test | Asserts |
|---|---|
| `a_tuft_is_close_to_the_ground_it_stands_on` | per grass cell: the opaque mean, pulled by `ground_blend` toward its layer's `far_mean` and lit as level ground, is within dE 8 of that layer's lit mean |
| `tufted_grass_keeps_the_body_limit_of_12` | ground colour = green (and dry) layer mean mixed with the tuft mean at the shipped screen coverage; every unit body, every level of detail: dE at least 12 wherever the bare layer already gives 12. A unit under 12 on the bare layer is listed in a named constant table with its number, not skipped silently |

GPU, `crates/sf_render/tests/gpu/tufts_gpu.rs` (software adapter):

| Test | Asserts |
|---|---|
| `tufts_off_is_bit_identical` | splat on, tufts never set: equal to a render before this package's path existed (same picture as tufts set then set to `None`); `terrain_tuft_bytes()` is 0; `tuft_draw_calls` is 0 |
| `the_terrain_picture_is_unchanged_by_the_shared_layout` | the two splat goldens pass unmodified (run `terrain_splat_gpu`) |
| `tufts_goldens_match_on_the_software_adapter` | `tufts_msaa1_256.png`, `tufts_msaa4_256.png` |
| `no_tuft_is_visible_in_the_shroud` | fog all unexplored: tufts on and tufts off give the same bytes |
| `fogged_tufts_are_dimmed_like_the_ground` | explored but not visible: the mean of the tufted area is darker than the visible render and is not the shroud colour |
| `a_tuft_on_an_island_is_as_clear_as_the_ground` | haze on, one unit: inside the flat part of its island the picture with haze equals the picture without haze, with tufts drawn there |
| `a_tuft_outside_an_island_is_hazed_like_the_ground` | read the haze mask: 0 on a tuft pixel away from every unit |
| `worn_ground_shows_no_tufts` | `fill_terrain_wear(255)`: `tuft_instances` selected may be non-zero, but the picture equals the tufts-off picture of the same wear |
| `a_blocker_clears_its_rectangle` | inside the rectangle the picture equals tufts off; outside it differs |
| `past_the_fade_nothing_is_drawn` | eye 150 m up: `tuft_draw_calls` 0 and the picture equals tufts off |
| `the_drawn_cap_holds` | `tuft_instances <= max_drawn` at every tested camera |
| `tufts_take_the_wind` | two wind frames give different pictures; `CALM` twice gives equal ones |

`crates/sf_render/tests/gpu/tufts_cost.rs`: one ignored-by-default probe in the pattern of `foliage_cost.rs` (prints shadow, scene and frame ms with tufts off and on, MSAA 1 and 4, at 20 m and 100 m). No assertion.

`sf_game`: `the_tufts_flag_is_on_by_default_and_accepts_on_or_off` (beside the splat one, `args.rs:1268`); `tufts_follow_the_splat_decision` (no tuft set when `--splat off` or `--terrain-photo`); `an_unseen_structure_hides_no_tufts` (the blocker list holds only footprints with `view_shown`).

## 6. Mutations that must fail a named test

| Mutation | Fails |
|---|---|
| Haze target `cutout_target()` instead of `untouched_target()` | `a_tuft_on_an_island_is_as_clear_as_the_ground` |
| Drop `alpha * explored` | `no_tuft_is_visible_in_the_shroud` |
| Drop the fog colour mix | `fogged_tufts_are_dimmed_like_the_ground` |
| Drop the wear read | `worn_ground_shows_no_tufts` |
| Wear read at `(z, x)` | `worn_ground_shows_no_tufts` with a rectangle stamp on a non-square map (add that case) |
| No distance test in the chunk selection | `past_the_fade_nothing_is_drawn`, `chunks_past_the_fade_are_not_selected` |
| No `max_drawn` check | `the_drawn_cap_holds`, `the_drawn_cap_drops_the_farthest_chunks` |
| No `max_total` thinning | `the_map_total_holds_the_cap` |
| Family check dropped | `no_tuft_stands_off_the_grass_family` |
| `border_clear_m` ignored | same test |
| Kind picked by cell order, not by `leading` | `the_leading_layer_picks_the_kind` |
| Seed left out of the hash | `the_same_map_gives_the_same_tufts` |
| Coverage guard removed | `every_mip_keeps_the_cells_coverage` (if it still passes, say so: the README states plain mips nearly hold; then tighten the test to a synthetic thin-blade layer) |
| Atlas uploaded as one 1024 x 512 texture | `the_layers_are_the_atlas_cells` |
| Blocker list built from all structures | `an_unseen_structure_hides_no_tufts` |
| `fade_until_m` 110 to 111 in the RON | `the_shipped_tuft_numbers_are_pinned` |
| `ground_blend` 0 | `a_tuft_is_close_to_the_ground_it_stands_on` (expected; if it passes, report the margin) |
| Tufts built when splat is inactive | `tufts_follow_the_splat_decision`, `tufts_off_is_bit_identical` |

## 7. Pins and goldens

- New: `tufts_msaa1_256.png`, `tufts_msaa4_256.png`, the instance hash of the generated 64-cell map, the shipped tuft numbers.
- Must not move: `terrain_splat_close_320.png`, `terrain_splat_far_320.png`, `decals_256.png`, `foliage_msaa1_256.png`, `foliage_msaa4_256.png`, every other picture golden under `crates/sf_render/tests/golden/`, every `sf_game` GPU picture test that does not pass `--tufts`, the five mask pins of `crates/sf_data/tests/terrain_weights.rs`, the `sf_terrain_gen` byte pins, `sf_sim` goldens, every `assets/scenarios/*.expected`.
- May move, with the cause named in the PR: `sf_game` pictures taken through the full game path with splat on, because tufts default on there. The builder lists each one by file; if none exists, say so. I did not enumerate them.
- The binding 10 visibility change must move nothing. If a terrain or decal golden moves, stop and report.

## 8. Docs

- `docs/rules/terrain.md`: new section "Grass tufts (WP11.11j2)" after the splat section: the block with shipped numbers and ranges, the scatter rule, kind per leading layer, the fade, fog, wear, blockers, the haze rule, VRAM ledger, measured counts per map (`m1`, `m2`, generated 64), measured cost, mutations verified. Update the line "j2 tufts" in "How j1 and j2 read it" to what was built (stones on earth and stone, `mixed`).
- `assets/terrain/tufts/README.md`: replace "Nothing in the game reads these files yet" (only if the generator's `--check` does not own that file; it does own it, so change the README text in `tools/sf_terrain_gen` and regenerate, or leave it and note it. Check first: `committed_tuft_files_match_the_generator`).
- `docs/rules/haze_look.md`: one line, tufts are ground for the mask.
- `docs/progress.md`: one self-contained note. `docs/architecture.md` renderer section: the new draw slot.
- `scripts/test-tiers.tsv`: `sf_render	gpu::tufts_gpu	gpu	-	-` and `sf_render	gpu::tufts_cost	gpu	-	-` (tab separated).
- `PLAN.md` has no j2 row today; the orchestrator adds it.
- `assets/LICENSES.md`: nothing new (the atlas rows exist; the block lives in an existing file).

## 9. Local commands (slot a shown)

```
python -I scripts/cargo_slot.py a fmt -p sf_render -p sf_game -- --check
python -I scripts/cargo_slot.py a clippy -j 2 -p sf_data -p sf_render -p sf_game -p sf_editor -p sf_headless -p sf_look_preview --all-targets -- -D warnings
python -I scripts/pick_tests.py --base origin/main --run --slot a --also sf_render/gpu::tufts_gpu --also sf_render/gpu::terrain_splat_gpu --also sf_render/gpu::decal_gpu --also sf_render/gpu::haze_gpu --also sf_render/gpu::foliage_gpu --also sf_render/terrain_readability
python -I scripts/pick_tests.py --check
```

Goldens are written and checked on the software adapter (no `SF_TEST_GPU`). The cost probe and the bench run on the laptop GPU, by hand, once.

## 10. Pictures (`docs/screenshots/wp11.11j2/`, JPG)

Made the way j1 made its six (`--shots` with the switch off and on):

| # | Picture | What to look at |
|---|---|---|
| P1 | `tufts_off_day_close.jpg`, `tufts_on_day_close.jpg` (zoom 0.12) | blades readable, dry tufts only on dry ground, none on road edges |
| P2 | `tufts_on_day_mid.jpg` (zoom 0.30) | no separate tan dots (resweep weak spot 7) |
| P3 | `tufts_on_day_wide.jpg` (zoom 0.60) | no tufts, no pop line where they end |
| P4 | `tufts_units.jpg`: a rifle squad and a tank on the densest green, zoom 0.12 | feet and tracks, the contact shadow, body still reads |
| P5 | `tufts_fog_edge.jpg` | dimmed in fog, gone in shroud |
| P6 | `tufts_msaa1_vs_4.jpg` (crop pair) | edge quality at one sample |
| P7 | `tufts_ao_on_off.jpg` (crop pair) | speckle from depth noise |
| P8 | `tufts_structure.jpg`: a seen structure with apron | no blade through the pad or the walls |
| P9 | `tufts_dusk.jpg` | tufts not brighter than the ground in low sun |

## 11. Risks and decisions for the orchestrator

| # | Point | My recommendation |
|---|---|---|
| 1 | AO reads the tufts' depth and may speckle | Keep depth write (needed without sorting). Judge on P7. If ugly: report, do not self-fix; the options are an AO fade or a depth-less blended pass |
| 2 | Bodies against dry ground were never tested by j1 (only the map-wide far mean is) | S4 probes first. A unit under 12 on a bare layer is a j1 gap: pin it in the named table, report it, do not loosen the limit |
| 3 | Tufts in a unit's contact shadow stay lit | Accept for j2 if P4 reads well. Otherwise darken by the shadow instance list in a later package |
| 4 | Tufts under units are not removed | Accept. j3's wear clears them under tracks |
| 5 | Overdraw at 45 degrees near the fade start | `max_drawn` and the fade bound it. Measure with the probe at MSAA 4 |
| 6 | Root height against the terrain's level of detail | Within 110 m the terrain should be at level 0; not verified. If tufts float on a hill, clamp the fade to the level-0 range |
| 7 | #285 touches `renderer.rs` (`DrawGroup`, the reload tuple) and the shader list in `scene.rs` | Merge #285 first or rebase after it; the conflicts are small and mechanical |
| 8 | Scatter time on a 1024 m map | Print it once in release. Report if above 50 ms; do not optimise blind |
| 9 | The fade numbers 55 and 110 m and `per_m2` 1.2 are my arithmetic | The builder pins them as given; a retune after P1 to P3 re-pins the numbers and the two goldens, with the cause named |
| 10 | Tufts depend on splat being active | Accept. Without the mask there is no leading layer |
| 11 | Size of the package | If the orchestrator wants a simple first PR: j2a = S1 to S3 (no GPU, no picture) |

## 12. Not verified

- Nothing was run. Every cost and pixel number is arithmetic from `camera.ron`, not a measurement.
- Whether any `sf_game` picture golden goes through the full game path with splat on.
- That vertex-stage `textureLoad` of the wear map works on the software adapters CI uses.
- The terrain's level of detail within 110 m of the eye.
- Whether `sf_math`'s hash helper is the one the mask uses verbatim (the crate is a dependency of `sf_render`; I did not read the helper).
- How the j1 screenshots were produced exactly (no README in `docs/screenshots/wp11.11j1/`).
- The real body-against-dry-ground dE numbers.
- Whether the tuft README is regenerated by the tool (it says it is generated).

Files read for part 1: `crates/sf_data/src/terrain_weights.rs`; in `crates/sf_render/src/`: `renderer.rs`, `terrain_gpu.rs`, `terrain_look.rs`, `terrain_splat.rs`, `wear.rs`, `foliage.rs`, `haze_mask.rs`, `scene.rs`, `texture.rs`, `surface.rs`, `decal.rs`; `assets/shaders/terrain.wgsl`, `decal.wgsl`, `scene.wgsl`, `haze_island.wgsl`; `assets/config/terrain_look.ron`, `foliage_look.ron`, `camera.ron`; `assets/terrain/tufts/*`; `docs/rules/terrain.md`; `crates/sf_game/src/runner.rs`, `args.rs`, `decal_feed.rs`, `look_reload.rs`; `crates/sf_render/tests/terrain_readability.rs`, `tests/gpu/terrain_splat_gpu.rs`; the four design notes named in the task.

---

# Part 2: Is the WP1.19 plan still right?

The design holds (sequential queries, `SpanBook`, names, `PassTimes` as a view, store in `sf_game`). Only the following changed. Line numbers are given for `main` now and, where they differ, for main after #285.

**Line numbers that matter**

| Plan says | main (d45c2825) | after #285 |
|---|---|---|
| `gpu_timer.rs:28-42, 79-216` | `STAMPS` at 41, `PassTimes` 46, `mark` 129, `end` 135, `collect` 162: unchanged | same |
| Marks in `draw`, `renderer.rs:2861-2868, 3196-3273` | closure 2915-2920; marks at 2922, 3250, 3253, 3262, 3265, 3267, 3303, 3324, 3325, 3327 | `draw` 3033; marks 3040, 3377, 3380, 3389, 3392, 3394, 3430, 3451, 3452 |
| Frame begin, UI hook, egui paint, `renderer.rs:1768-1801` | `render_with` 1730; timer 1778; `paint_overlay` 1791; end and submit 1800-1808 | `render_with` 1789; `paint_overlay` 1850 |
| `take_gpu_*`, `renderer.rs:1074-1093` | 1083 and 1095 | 1132 and 1144 |
| F1 feed, `runner.rs:4187-4191` | 4283-4285 | 4300-4301 |
| Bench, `runner.rs:3416-3432` | 3510 | 3527 |
| Panel data, `runner.rs:2580` | 2590 | 2601 |
| `debug_ui.rs:264-286, 717-731` | `frame_time` 248, `gpu_line` 269, its test 718 | `frame_time` 252, `gpu_line` 273, its test 739 |
| 10 px graph label, `debug_ui.rs:307` | 307 | 311 |
| `GRAPH_SIZE`, `debug_ui.rs:203` | 203 | 207 |
| `dust_cost.rs:165`, `foliage_cost.rs:188`, `skinning.rs:503` | `take_gpu_pass_times` at `dust_cost.rs:128, 136`, `foliage_cost.rs:158, 169`; `take_gpu_frame_times` at `skinning.rs:513, 519` | same |
| `hitch.rs:50-73, 215-220, 347-382` | `FrameParts` 52, `HitchLog` 215, `parts` 220, `lap` 347, `end_frame` 382: unchanged | same |
| `bench.rs:220`, tests 715 and 801 | tests still at 715 and 801 | same |

Note: the cost tests use `take_gpu_pass_times`, not only `take_gpu_frame_times`. The plan's "Goldens and pins" line names only the latter; both views must be kept.

**Steps already done by 1.17 or 1.18**

- `crates/sf_game/src/look_reload.rs` exists on main (1.17).
- `assets/config/debug_look.ron` and `crates/sf_data/src/debug_look.rs` are created by #285 with the block `gizmos` and `deny_unknown_fields`. 1.19 only adds the block `timing` (S4) and updates the shipped file and its pin test.
- `debug_look.ron` already has a reload route: `Route::Reload(Target::Gizmos)` (`look_reload.rs:69` on the branch). The runner holds the parsed file as `reload_looks.gizmos` and applies changes at about `runner.rs:2864`. So `window_frames` and `text_px` can follow a reload there. The plan did not say this; decide it: the store's window follows the reload, as `gizmos.cap` does.
- The look-reload tests rewrite `EMBEDDED_DEBUG_LOOK` by text replacement (`look_reload.rs:459, 533` on the branch). Adding a block must not break their search strings: run them.
- The F1 panel got a "Debug lines" group in `view_toggles` (branch `debug_ui.rs:521-590`) and `PanelState.gizmos` (184). 1.19's table goes under the frame graph as planned; no overlap, but `PanelData` and `PanelState` moved to 74 and 153.
- `docs/rules/hot_reload.md` and `docs/rules/debug_gizmos.md` exist after #285; `docs/rules/frame_timing.md` is still new in 1.19.

**New passes and span names**

- None is needed. Terrain splat (j1) is inside the terrain draw of the scene pass. The gizmo draw (#285) is the last draw of the scene pass (branch `renderer.rs:3362-3369`), before stamp 4, so it sits inside the `scene` span as the plan assumed. Particle curves (q0) added no pass.
- The mark order (4, 6, 5, 7, 8, 2, 3) is unchanged.
- If j2 lands first, tufts are also inside `scene`. No span.
- The new `DrawStats` fields (`gizmo_draw_calls`, later `tuft_draw_calls`) do not touch the timer.

**Other**

- #285 adds `gizmo` to the shader list of the `Globals` test (`scene.rs:522` on the branch); not 1.19's concern.
- The tier rows `sf_render gpu::gizmo_gpu` and `sf_game gpu::gizmo_pictures` exist after #285. 1.19's row `sf_render	gpu::gpu_spans	gpu	-	-` is still to add. `sf_game logic::bench_scene` exists (tsv line 167).
- Commands: replace `scripts/cargo-slot.sh a ...` with `python -I scripts/cargo_slot.py a ...`; the `pick_tests.py` line stands.
- The plan's base "starts after 1.18 is merged" still holds: #285 is open.

Not verified for part 2: nothing was run; I did not re-read `bench.rs:220` or the body of `hitch.rs` beyond the line anchors; I did not check the CI state of #285.
