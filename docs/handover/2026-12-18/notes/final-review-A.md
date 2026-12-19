# Final review A (Opus high), join/look-v2 at 02b11019

CHANGES REQUESTED (engine scope, part A). I found no blocker in the engine code. The only blocker is the merge gate: Windows CI has not passed on this code yet. Once run 50457856517 on the new join head 37bc2c45 is green on Windows, I would give the engine part APPROVE. The should and nit findings below can follow in a later PR.

Nothing was posted as a PR comment: there is no open PR from join/look-v2 to main.

**Heads up: the join branch was force-pushed during this review.** The head moved from 02b11019 to 37bc2c45 (history rewritten: c39b88b7 and 37bc2c45 replace ee97fce3 and 02b11019). `git diff 02b11019 37bc2c45` touches 14 files, all under docs/handover. There is no difference in crates/, assets/config/ or assets/shaders/, so this review holds for 37bc2c45.

## CI state (read with gh, nothing run locally)
- **Run 50456052248 (02b11019):** cancelled after about 2 minutes, superseded by the next push.
- **Run 50456245789 (7c189f43, same code as 02b11019):** cancelled by the force-push, not failed. Before the cancel these were green:
- lint on both systems (fmt and clippy);
- headless on both systems, headless-rest, save-economy and save-game on both systems;
- checksums equal on Linux and Windows;
- sf_game tests on Linux;
- "Workspace tests without sf_headless and sf_game" on Linux (this step holds the sf_render cpu and gpu programs).
- **Cancelled, so unknown:**
- Windows workspace tests;
- Windows sf_game tests;
- the Linux demo smoke step, after the workspace tests had already passed.
- **Run 50457856517 (37bc2c45):** in progress when I stopped.
- This is the first CI run that has the engine stack together with #268, #267, #269, #273 and #274. On Linux it is green.
- **Merge gate:** docs/conventions.md §10 says "green on Linux and Windows". The Windows part is not met yet.

## Checks against the rules (my scope)
- **No sim changes:** nothing in my scope touches sf_sim.
- Dust reads only the SimSnapshot and the static terrain layer (sf_game fx/dust.rs).
- The particle generator is presentation-only.
- The grain seed follows the tick under --shots and --bench.
- Wind uses the animation clock.
- **Dependencies:** sf_render adds none (Cargo.toml only gains test targets).
- **Look data:** all of it is RON with range checks. I read haze_look, bloom_look, ao_look, surface_look, the dust block of effects.ron and decal_look; levels, fade_band, clear_outer > clear_flat and reach are all checked.
- **Rule docs:** present for every feature: ao_look, bloom_look, haze_look, dust, smoke_look, decal_look, shadow_look, msaa, surface_look, foliage_look, grade_look, gear_data, light_look.
- **Clean-room:** no EA, OpenRA, Westwood or Relic text in the engine diff. The shader comments cite public graphics papers (Jimenez 2014, Karis 2014, Schueler 2006, Hammon); those are fine.
- **Ignored tests:** all of them are picture writers, measurements or probes, and each says so.

## What I traced and found sound
- **Second colour target (haze mask):** declared on every scene-pass pipeline.
- **MSAA and resize rebuild everything that depends on them:** depth, MSAA colour, haze mask, terrain, cell overlay, decals, smoke depth, AO and its composite, haze and island pipeline, bloom, and post rebinding. `set_msaa` and `resize` rebuild the mask before AO and haze; `set_terrain` rebuilds the fog-dependent bind groups.
- **Zero sizes are guarded:** headless and window size use max(1), resize ignores 0, the mask, AO size and bloom levels use max(1).
- **Store ops:** depth is kept only when smoke, AO, haze or bloom reads it; the mask is resolved and kept only while the haze is on.
- **Blending:**
- premultiplied alpha for effects, dust and smoke;
- straight alpha for decals and contact shadows;
- the composite blend `dst*a + rgb` keeps the target's alpha;
- islands use Max;
- models write the mask through the blend constant;
- cutout uses REPLACE 0.
- **Colour spaces:**
- sRGB: base textures, decal atlas;
- linear: detail images, flipbook;
- LUT in the encoded domain, post output linear into an sRGB target.
- **`instance_model` vs the gear phases in w:** `instance_model` drops the w row that carries the gear phases, in every vertex entry point and in the sun casters. No CPU path reads the instance matrices as projective.
- **Loader refusals:** gear together with skin or cutout, and skin on a cutout part, are refused. Sibling PNG names are guarded against paths.
- **Gear phases:** wrapped on the CPU (`wrap_phase`) and reset when a slot gets a new unit (generation).

## Findings, most severe first

| # | Severity | Status | Where | What is wrong | Failure scenario | Fix |
|---|---|---|---|---|---|---|
| 1 | blocker (gate only) | CONFIRMED | CI runs 50456052248, 50456245789, 50457856517 | No completed Windows run of the workspace or sf_game tests on this code. The first combined run (engine stack plus the HUD, UI and terrain-tile joins) was cancelled twice by pushes. | A Windows-only failure would reach main. Earlier the CRLF RON test and the temp-folder flakes were Windows or concurrency issues. | Let run 50457856517 finish without pushing. Merge only when every job is green on both systems. |
| 2 | should | CONFIRMED | renderer.rs:3884-3900 (`draw_hazed_first`), :2106 (`upload_units`); instancing.rs:1595-1639 (`put_hazed_first`); test haze_gpu.rs:1190-1266 | Nothing tests the split draw, where one mesh list holds hazed structures or shadowless objects first and units after, with two blend constants. The GPU test draws one object per picture; only the CPU ordering has a test. The fix plan (step 5) asked for "the same and of different meshes". | A regression that swaps the constants for the head and the tail, or an off-by-one in `slot.hazed`, passes every test. Units sharing a mesh with props or structures would then be hazed, or buildings would be clear. | Add a GPU case with a structure motion and a unit motion of the same mesh in one frame through Instancer and `upload_units`: the structure pixels hazed, the unit pixels bit-for-bit clear. Mutation: draw the head with `unit_clear`. |
| 3 | should | PLAUSIBLE (arithmetic, not seen in a picture) | effect.wgsl `vs_ground` (the disc lies flat at the particle's y); renderer.rs:4457-4463 (ground-effect pipeline: LessEqual, no depth bias); tests use `flat_test_map` (haze_gpu.rs:1591, 1619) | The dust disc is horizontal at birth height plus `lift_m` 0.15 m. Over its 1.8 s life it drifts about 1-1.5 m (kick 0.7 m/s plus spread plus wind). The fix plan (step 1) asked for "a small constant bias"; there is none. | On ground with more than about 10 % slope, the uphill part of the disc fails the depth test and leaves a hard edge. A puff that drifts uphill disappears under the terrain. The flat test map cannot see this. | Lay the disc on the terrain (per-corner height, as decals and islands do), or add a slope-scaled depth bias. Add a sloped-map case to `a_dust_disc_is_whole_and_lies_on_the_ground`. |
| 4 | nit | CONFIRMED | terrain_readability.rs:1214-1296 (`island_cases`, `every_shipped_light_keeps_the_three_limits_under_the_distance_haze` and its `_at_21_to_9` twin) | Both tests evaluate unit and ground at haze 0: worst × (1 − clear_strength 1.0) and worst × share 0.0. Their name and doc claim the haze is on. The fix plan (step 7) said "replaces" them. The real check is `the_readability_tiers_hold_behind_the_silhouette` (1707). | Any change to the haze colours, `near` or `far` can never fail these two; only the 0.2561 and 0.3016 pins bite. Readers think they prove more than they do. | Rename them to "inside the island (no haze there)", or drop the limits part and keep the pins. |
| 5 | nit | CONFIRMED | bloom.rs:322-323, 403-404, 441, 133-135 | `BloomGpu::build` panics for `levels < 2`: `up_views[0]` is out of range and `levels - 1` underflows as u32 (`vram_bytes` too). Yet `BloomGpu::new` and `Renderer::set_bloom` say a look the GPU cannot take "is refused with the reason". The loader refuses levels outside 2..6 (sf_data bloom_look.rs:61). | Only a hand-built `BloomLook` (a tool, a test) triggers it; it crashes instead of returning Err. | Check `levels >= 2` in `BloomGpu::new` and return Err. |
| 6 | nit | PLAUSIBLE | renderer.rs:1306-1315 (`msaa_supported`), :1403 | Checks the HDR and depth formats at the sample count, but not `MASK_FORMAT` (R8Unorm), which is also a multisampled attachment. | An adapter without 4x on R8Unorm would panic in `set_msaa` ("the scene pipelines at 4 samples are invalid") instead of falling back to 1. Unlikely on D3D12 and Vulkan. | Add `ok(crate::haze_mask::MASK_FORMAT)`. |
| 7 | nit | PLAUSIBLE | haze_mask.rs:242-248 (island pipeline, depth compare Always) | Islands are not depth tested, and the terrain is drawn before them. A unit hidden behind a ridge or cliff still clears the haze on the terrain in front of it. | A clear patch on hazed far terrain where no unit is visible. This may feed the known "unhazed blot" (HANDOVER §6); I don't raise it as a blocker. | Consider it together with the §6 island-shift idea. |
| 8 | nit | CONFIRMED | sf_game runner.rs:3821-3868 | Startup makes the AO, haze and bloom GPU objects up to three times: `set_ao`/`set_haze`/`set_bloom`, then `set_terrain` rebuilds AO and haze, then `set_msaa(4)` rebuilds everything. | Extra shader compiles at game start and on every new scene. Startup time only. | Call `set_msaa` first, or set the looks after the terrain and MSAA. |

## Known items I did not re-raise
HANDOVER §6 and earlier sweeps cover these; the docs state each one:
- the unhazed blot around far units;
- faint dust (alpha cap 0.6);
- no test of the 128 px glow tier;
- unsorted smoke (smoke_look.md:82);
- AO and haze dim glow particles drawn in the scene pass (ao_look.md:76, haze_look.md:38);
- sun shadows of models culled off-screen can pop at the screen edge (shadow_look.md:78);
- the smoke worst-case p99 6.8 ms (measured on the GTX 1650, smoke_look.md:59-67).

## What I did not read or do
- Not read in detail:
- glb.rs beyond the new refusals and the URI guard;
- instancing.rs beyond the hazed ordering and the gear phases;
- the decal book build (I only checked the zoom cut);
- the bodies of the GPU test files other than haze_gpu.rs and terrain_readability.rs;
- camera.rs, lod.rs, pick.rs, icons.rs;
- sf_game runner.rs except the renderer setup, resize, focus, grain and wind lines;
- the light, grade and terrain_gen data values.
- I measured no performance. GTX 1650 figures are taken from the docs (haze_look.md, ao_look.md, msaa.md, smoke_look.md).
- I ran no cargo, as instructed.

## Files referred to
- crates\sf_render\src\renderer.rs
- crates\sf_render\src\instancing.rs
- crates\sf_render\src\bloom.rs
- crates\sf_render\src\haze_mask.rs
- assets\shaders\effect.wgsl
- crates\sf_render\tests\gpu\haze_gpu.rs
- crates\sf_render\tests\terrain_readability.rs
- crates\sf_game\src\runner.rs
