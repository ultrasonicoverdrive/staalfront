# WP0.114 faster tests: research and build plan

Read-only at `origin/main` af6f9875 (after #285). Nothing compiled or run. Timings come from CI logs via `gh`; anything marked "est." is my estimate, not a measurement.

**Headline:** the biggest wins are not in renderer reuse. On the PR (Linux) path the wall time is one serial job, `test (ubuntu-latest, workspace)`, where two CPU-only test programs take 12 to 13 of its 19 to 34 minutes. Renderer reuse mainly helps the builder machine and Windows CI.

## 1. Where the time goes (measured)

Five green main runs (50467531486, 50604779747, 50634343956, 50647019425, 50663880640) plus both PR #285 runs.

| Job | Wall, min | Sets the wall of |
|---|---|---|
| `test (windows-latest, workspace)` | 54.8, 55.4, 55.4, 56.0, 74.1 | every push to main (run wall 55 to 74 min) |
| `test (windows-latest, game)` | 33.4, 33.9, 46.6, 55.7, 56.9 | second on push |
| `test (ubuntu-latest, workspace)` | 19.2, 19.6, 30.6, 31.1, 32.2 | every PR |
| `test (ubuntu-latest, game)` | 14.0 to 20.8 | second on PR |
| all other jobs | under 8 | nothing |

Split of the workspace job, in seconds:

| Part | Linux slow runner (50663880640) | Linux fast runner (50647019425) | Windows (50663880640) |
|---|---|---|---|
| checkout, toolchain, apt, cache restore (full hit, about 360 MB) | 43 | 40 | 56 |
| compile until cargo's `Finished` (dependencies cached; workspace crates and about 210 test programs) | 350 | 226 | 708 |
| test run | 954 | 586 | 1653 |
| demo smoke (shots / bench / fight bench) | 368 (31 / 142 / 194) | 162 | 1595 (119 / 549 / 925) |
| sandbox smoke | 37 | 18 | 131 |
| three release golden steps (mostly release compile) | 177 | 113 | 290 |

**Why PR #285's job took over 30 minutes (34 min, run 51109374658):** no test hung or regressed. The same branch's earlier run (50680003577) took 24.6 min. Every step scaled by about 1.4:

| Step | Slow run | Earlier run |
|---|---|---|
| compile | 351 s | 257 s |
| `pins` | 454 s | 322 s |
| `terrain_readability` | 326 s | 216 s |
| demo smoke | 379 s | 247 s |

So it was a slower runner, on a job that does everything in series: compile 5.9 min, tests 17.3 min (pins 7.6, terrain_readability 5.4, sf_render gpu 2.3), smoke 7 min, release goldens 2.8 min. The main runs show the same two speed classes (19 vs 31 min for identical work). I could not read the runner's CPU model; the uniform ratio is the evidence.

**Slowest test programs** (Linux run 50663880640, Windows in brackets):

| # | Program | Linux s | Windows s |
|---|---|---|---|
| 1 | sf_game lib (943 tests) | 554 | 1135 |
| 2 | sf_model_gen `pins` (154) | 400 | 413 |
| 3 | sf_render `terrain_readability` (19, CPU only) | 303 | 374 |
| 4 | sf_headless `save_economy` (whole step) | 273 | 366 |
| 5 | demo fight bench, 300 frames | 194 | 925 |
| 6 | sf_game `gpu` (69) | 168 | 1372 |
| 7 | demo bench, 300 frames | 142 | 549 |
| 8 | sf_render `gpu` (255) | 132 | 654 |
| 9 | sf_headless `save_game` (step) | 131 | 166 |
| 10 | sf_game `fog_screenshot` | 43 | 247 |
| 11 | sf_sim lib (debug) | 27 | 30 |
| 12 | sf_game `props_view` | 26 | 46 |
| 13 | sf_sim lib (release) | 24 | 25 |
| 14 | sf_game `logic` | 22 | 34 |
| 15 | sf_sim `determinism` | 21 | 21 |
| 16 | sf_game `sim_thread` | 15 | 17 |
| 17 | sf_model_gen `fast` | 14 | 14 |
| 18 | sf_asset_check `source_assets` | 12 | 12 |
| 19 | sf_game `harvest_minimap_cost` | 11 | 14 |
| 20 | sf_sim `golden` | 11 | 11 |

sf_game `effects_screenshot` took 100 s on Windows; its Linux time was not readable from the log.

**Slowest single tests.** Times are the gap between consecutive result lines: exact for GPU tests (the slot serialises them), an upper bound for CPU tests that run in parallel.
- `terrain_readability`: `every_unit_keeps_the_body_limit_on_ground_under_any_amount_of_its_dust` 112 s (135 Windows); `..._under_the_haze_and_the_bloom_halo` 63; `the_gunboat_keeps_half_a_unit...` 38; three more at 16 to 20.
- `pins`: `decor::the_set_holds_the_decor_and_the_wrecks` 73; `generator::two_runs_give_the_same_bytes...` 44; `structures_center`, `structures_l5`, `structures_l3` "fresh run" tests 31 to 32 each.
- sf_render `gpu`, Windows: `terrain_photo::the_repeat_fix_takes_the_grid_out_of_the_grass` 55; `haze_gpu::the_island_keeps_a_unit_and_its_ground_clear_bit_for_bit` 27.5; `haze_gpu::the_shroud_is_the_same...` 17; `set_v5_load::every_model_is_drawn...` 17; `haze_gpu::a_structure_on_an_island...` 14.
- sf_game `gpu`, Windows: `hud_draw_calls::the_whole_hud_with_the_menu_over_it_is_one_draw_call` 154 (one renderer, an outlier); `damage_screenshot::a_structure_shot_up...` 122.
- **Nearly every other sf_game GPU test takes 29 to 32 s on Windows CI**, against 2 to 10 s on Linux. That is a fixed per-test floor of roughly 25 s on WARP. Its cause is not identified (see section 3).

## 2. Tests that build more than one renderer

The count comes from a script over the sources, following helper calls and literal `for` loops. It is a lower bound: `bloom_gpu`, `gizmo_pictures`, `cursor_screenshot`, `ore_screenshot` and `force_fire_screenshot` reach their renderer in a way the script did not follow and show 0. Total: at least 377 renderers for 387 tests in the two `gpu` directories; about 50 tests build two or more.

| Test (`crates/sf_render/tests/gpu` unless noted) | Renderers | Reuse? |
|---|---|---|
| `haze_gpu::the_island_holds_after_set_msaa_and_resize_on_a_live_renderer` | 16 | yes, to 4 (one per setup) |
| `ao_gpu::the_edge_of_a_unit_standing_before_a_dark_foot_keeps_its_value` | 16 | likely; read first |
| `haze_gpu::the_island_holds_under_the_occlusion` | 8 | yes, to 2 |
| `haze_gpu::a_structure_is_hazed_through_the_instancer_and_a_unit_is_not` | 7 | yes, to 1 |
| `haze_gpu::a_tree_over_an_island_is_hazed` | 6 | yes, to 2 (one per sample count) |
| sf_game `look_reload::a_reloaded_look_draws_as_a_fresh_start_does` | 6 | **no**: the fresh renderer is the thing compared |
| `terrain_photo::the_repeat_fix_takes_the_grid_out_of_the_grass` | 5 | only by `set_terrain` again; read first |
| `haze_gpu::the_island_keeps..._bit_for_bit` and `..._under_msaa_4` | 4 each | yes, to 1 each |
| `haze_gpu::with_both_the_haze_on_flat_ground...`, `the_shipped_dust_does_not_write_the_haze_mask` | 4 each | yes |
| `ao_gpu::flat_ground_alone_has_the_value_one_exactly_at_pitch_45_and_80_at_1_and_4_samples` | 4 | to 2 (per sample count); the view only needs `set_view_proj` |
| 13 tests with 3: `haze_gpu` (3), `ao_gpu` (5), `terrain_types_screenshot`, `terrain_photo`, `painted_tank_pictures`, sf_game `rifleman_screenshot` and `anim_screenshot` "same clock" | 3 each | case by case; the two "same clock gives the same picture" tests compare fresh starts: **no** |
| 24 tests with 2 (`terrain_splat_gpu` 5, `surface_gpu` 4, `haze_gpu` 6, `ao_gpu` 3, `terrain_screenshot` 2, `terrain_lod_screenshot`, `gizmo_gpu`, `decal_gpu::the_order_of_setting_up_does_not_matter`) | 2 each | "off is the old picture" pairs can share one renderer where a toggle test already pins on/off/on; `decal_gpu::the_order...` **no** |

**State to reset when one renderer draws several frames** (setters in `crates/sf_render/src/renderer.rs`): `set_scene`, `set_instances` per mesh kind, `upload_units` (an empty `Instancer` for "no object"), `set_shadows`, `set_haze(None)`, `set_ao(None)`, `set_bloom(None)`, `set_view_proj`, `set_focus_distance`, `set_haze_light`, effects, decals, smoke. Sample count and size go back through `set_msaa` and `resize`.

**Two rules that keep the test as strong:**
- Close every shared-renderer test with a bookend: draw the first configuration again and assert it equals the first picture bit for bit. This costs one frame (0.04 to 0.7 s) and catches leaked state.
- Where the test is about a live transition (`Setup.live_msaa`, `Setup.resized`, haze_gpu.rs:828-918), the haze must be set before the transition for the "on" pictures. Order the frames: haze on with unit, draw once, transition, draw `on`; clear the unit, draw `empty_on`; `set_haze(None)`, draw `empty_off`; unit back, draw `off`.

**The "two renderers stalled the adapter" report.** From the code, two `Renderer::headless` alive on one thread can never work: `HeadlessSlot` is one process-wide slot held until the renderer drops (gpu.rs:345-402, renderer.rs:642-660). The second call waits `SLOT_WAIT`, 20 minutes, then panics. I think that is what was seen in #285; the PR discussion did not show it either way.

**Sharing a renderer per module or per thread:**
- Per thread: not possible. As far as I know libtest starts a new thread for each test, so a `thread_local` never survives (not re-checked against the toolchain source).
- Per module, through a `static Mutex<Option<Renderer>>`: possible in Rust, but I advise against it. A static renderer holds the slot for ever, so every other `Renderer::headless` in the same program waits 20 minutes and panics; all 255 tests of the program would have to move at once. Test order is not fixed, so a leak gives order-dependent failures that vanish when the test runs alone. A panicking test leaves unknown state behind. The earlier design note (`test-speed-design.md` section 8) rejected it for the same reason.
- Safe instead: share only immutable GPU objects process-wide (adapter, device, compiled pipelines keyed by shader text and sample count), while each test still gets a fresh `Renderer`. Risks: a lost device fails all later tests in the run; a wrong cache key gives wrong pictures (caught, as long as the game uses the same cache). Not in 0.114; see the follow-up.

## 3. What makes renderer setup slow

Not measured; the split below is from reading code. Step 0 of the plan measures it.

- **Instance, adapter and device per renderer**: `Gpu::headless` makes a new `wgpu::Instance`, enumerates adapters and requests a device every time (gpu.rs:279-335).
- **Eleven render pipelines in `Renderer::build`, all at one sample** (renderer.rs:662-963): scene 723, skinned 742, gear 751, cutout 757, icon 830, effect 873, ground effect 881, shadow 901, gizmo 930, post 961, haze mask 962. Each helper calls `create_shader_module` on the full text again (4261, 4385, 4538, 4620), so `scene.wgsl` (28 KB) is parsed and validated four times. On DX12 each pipeline also compiles HLSL per stage; `test-speed-design.md` suspected the FXC compiler and it is still the default (no `Dx12Compiler` setting anywhere in `sf_render`).
- **`set_msaa(4)` builds eight scene pipelines again** (1394-1459), then terrain, cell overlay, decal, smoke depth, AO, haze and bloom (1473-1483). A test that wants four samples pays for the one-sample set first.
- **`set_terrain_with`** builds the terrain pipeline from `terrain.wgsl` (32 KB), then rebuilds decal, smoke depth, AO and haze (2789-2820).
- **Game start, `crates/sf_game/src/runner.rs`** (final-review-A item 8; the lines have moved to 3936-3979): `set_ao` 3936, `set_haze` 3945, `set_bloom` 3953, then `set_terrain` 3960 (AO and haze again), decal atlas 3965, smoke flipbook 3969, then `set_msaa` 3979 (everything again). Count: AO 3 times, haze 3, bloom 2, the eight scene pipelines 2, terrain pipeline 2, decal up to 3.
- **Fix that also speeds game start:** `set_msaa` first, then terrain, then the three looks, so each is built once. Better still, pass the sample count into `build`, so the one-sample scene pipelines are never made when four are wanted.
- **The roughly 25 s floor per sf_game GPU test on Windows CI is unexplained.** Their helper does only `headless`, `set_scene`, `set_terrain`, `set_icon_atlas` (e.g. `selection_screenshot.rs:45-60`), then the test loads models. Candidates: terrain build, model and texture upload with mips, FXC. Step 0 decides.

## 4. The local picker

`select()` in `scripts/pick_tests.py` (605-698) gives every crate that depends on a touched crate its `--lib`, `--bins` and every `fast` unit (line 644). A one-line `sf_sim` change therefore selects sf_sim (lib plus 31 programs), sf_headless (lib plus 74 fast programs, each its own executable to link) and sf_game (lib: 943 tests, 554 s on Linux CI, 1135 s on Windows CI, plus 22 fast units), and the smaller dependents. I did not reproduce the 85 minutes; the CI numbers and 100-plus links at `-j 2` make it plausible.

**Proposal: `--budget MINUTES`**, default 15, `0` meaning no limit (today's behaviour).
- New file `scripts/test-costs.tsv`: crate, unit (or `lib`), seconds on Linux CI, seconds on Windows CI, source run. Written by a new `scripts/ci_times.py <job log>`. A unit without a row counts 5 s; each program adds a fixed 4 s for its link (est.).
- Never cut:
- `--also`, own sources changed, shared file changed, names a changed file, `scan-tests`, `pin`;
- for touched crates: lib, bins, fast units, doc;
- units with a new flag `judge` whenever any of their dependencies is touched: sf_headless `pinned`, sf_sim `golden` and `determinism`.
- Cut by budget: lib and fast units of dependent crates, taken nearest dependent first, cheapest first, until the estimate passes the budget. A unit that does not fit is skipped and cheaper ones are still tried.
- Output: a separate block `SKIPPED (over budget, CI runs them):` with the estimate per unit, and a last line `estimated run X min of budget Y; N units left to CI`. Both lists go in the PR body as today.

**What is lost:** a break in a dependent crate (typically an sf_game runner test or an sf_headless scenario test after a sim change) is found by PR CI about 15 to 20 minutes after the push, not locally. With the standing rule that builders push without waiting for CI, that means one more fix round on that PR when it happens. Determinism is not lost: the `judge` units and the release scenarios of the brief still run.

## 5. CI structure

Facts checked: standard hosted runners are free and unlimited for public repositories, 4 CPUs and 16 GB each; the Free plan allows 20 concurrent jobs; cache storage is 10 GB per repository. The cache now holds 56 entries, 10.07 GB, so it is at the limit; about 3 GB of that belongs to the merged `join/look-v2` branch.

**Shards (recommended).** Replace `workspace` and `game` by:

| Group | Command | Est. Linux wall on a slow runner |
|---|---|---|
| `rest` | `--workspace --exclude sf_headless --exclude sf_game --exclude sf_render --exclude sf_model_gen` | 7 min |
| `render` | `-p sf_render` | 13 min |
| `model-gen` | `-p sf_model_gen` | 12 min |
| `smoke` | demo and sandbox smoke, upload, three release golden steps, moved unchanged | 14 min |
| `game-lib-runner` | `-p sf_game --lib -- runner::` | 8 to 12 min |
| `game-lib-rest` | `-p sf_game --lib --bins -- --skip runner::`, plus `--doc` | 8 to 12 min |
| `game-tests` | `-p sf_game --tests` | 8 min |

- A new crate lands in `rest` by construction. The two lib halves are complementary by construction: libtest's filter and `--skip` use the same substring match.
- The two lib estimates assume most of the 554 s is `runner::` tests, as `sf-game-test-time.md` found; I did not re-measure that.
- Merge `headless-save-economy` and `headless-save-game` into one group (9 min on Linux) to hold the job count. A push then has 23 jobs, so three queue for the 2 to 4 minutes the headless jobs take.
- **Expected wall:** PR from 19 to 34 min down to est. 12 to 15 min. Push from 55 to 74 min down to est. 35 to 45 min; Windows `smoke` is then the longest, because the two 300-frame benches take 25 min on WARP.
- Splitting the benches over two jobs brings the push to about 30 min. Cutting the frame count would prove less, so I do not propose it.
- **Cost:** about 20 more Linux runner minutes per PR and about 60 more Windows minutes per push (compile repeated per shard). Free on a public repository.
- **Cache:** give `rest`, `render`, `model-gen` and `smoke` one `shared-key`, and the three game shards another, so no new cache families appear. Delete the stale `join/look-v2` caches once; that is an orchestrator action with `gh cache delete`.

**One build reused across jobs (not recommended).** A build job would have to upload the test executables (est. 1 to 3 GB) and the shards run them by hand. Doc-tests do not work that way, and the wall becomes build plus transfer plus run, which is no shorter than each shard compiling only its own packages on a warm dependency cache. `cargo-nextest` archives would make it clean, but nextest runs one process per test, which defeats the `OnceLock` fixtures; `test-speed-design.md` section 8 already rejected it.

## 6. Ranked table

| # | Measure | Expected saving | Basis | Hours | Risk |
|---|---|---|---|---|---|
| 1 | CI shards (section 5) | PR wall 19 to 34 min down to 12 to 15; push 55 to 74 down to 35 to 45 | step times measured; per-shard compile estimated | 2 | low; job count and cache limit as above |
| 2 | Picker `--budget` (section 4) | a sim-only change: from the reported 85 min to about 20 to 25 min including build | est. from CI seconds | 3 | low for quality; later detection as described |
| 3 | `terrain_readability`: load each model and terrain texture once per process | 303 s Linux, 374 s Windows, down to est. 100 to 180 s; same locally (it runs for look WPs) | code: `graded_margins_hazed` reloads every unit glb on each call (terrain_readability.rs:56-59, 789-820), called from 14 places inside loops; unmeasured | 2 | low: immutable inputs, printed margins must be identical |
| 4 | Renderer reuse in the haze island family, the instancer test, the tree test and the two `ao_gpu` loops | about 50 fewer renderers: est. 2.5 min on the builder machine (2.9 s each), est. 3 to 5 min on Windows CI, under 1 min on Linux CI | renderer count from sources; 2.9 s given; Windows about 6.5 s per renderer from the 27.5 s four-renderer test | 4 | medium: leaked state; bookend and mutations below |
| 5 | Start-up order in `runner.rs`, sample count into `build`, one shader module per source | game start and every four-sample test: est. 30 to 50 % of setup | code reading only | 3 | medium-low: pictures must not move; a new order test pins it |
| 6 | Step 0: lap times for renderer setup and for one sf_game GPU test | none by itself; decides 5, 7 and the 25 s floor | none | 1 | none |
| 7 | Follow-up: process-wide adapter, device and pipeline cache for headless renderers | up to most of the setup of 377-plus renderers; Windows `gpu` programs 654 s and 1372 s | unmeasured | 8 to 10 | medium-high; own PR after step 0 |
| 8 | Follow-up: merge the 74 sf_headless and 31 sf_sim test programs into a few, as WP0.12 did | est. 3 to 8 min locally per sim change; 1 to 2 min per CI job | link count; unmeasured | 4 | low: name-list diff |
| 9 | Follow-up: runner fixture for the sf_game lib tests | up to est. half of 554 s | earlier diagnosis | 6+ | medium |

## 7. Build plan WP0.114

One WP in three PRs, because open PR #286 touches `haze_gpu.rs`, `terrain_readability.rs` and `renderer.rs`.

### 7.1 Decisions taken
- **PR A, `wp/0.114-test-speed`**: CI shards, picker budget, `ci_times.py`. No Rust. Can start now, beside #286.
- **PR B, `wp/0.114b-test-fixtures`**: measures 3 and 4. Test files only. Branch after #286 merges.
- **PR C, `wp/0.114c-renderer-start`**: step 0 and measure 5. Engine code. After #286 and after B.
- No shared renderer between tests. No change to `HeadlessSlot`, `SLOT_WAIT`, `GpuOptions::software`, resolutions, tick counts, frame counts of the benches, thresholds or test names. No `#[ignore]`, no retries.
- `look_reload`, the two "same clock" tests and `decal_gpu::the_order_of_setting_up_does_not_matter` keep their fresh renderers.
- Measures 7, 8 and 9 are not in this WP.

### 7.2 PR A: steps
1. `scripts/ci_times.py <job log>...`: per test program the wall seconds, test count and ignored count; per step the seconds; `--totals` prints the sum of passed and ignored; `--costs` writes rows for `test-costs.tsv`. Standard library only.
2. `scripts/test-costs.tsv` from run 50663880640 (Linux job 156332531141 and 156332531264; Windows 156332531270 and 156332531172).
3. `pick_tests.py`: flag `judge` in `FLAGS`; `--budget`; the two-class selection of section 4; the new output block and last line. `scripts/test-tiers.tsv`: add `judge` to sf_headless `pinned`, sf_sim `golden`, sf_sim `determinism`.
4. `.github/workflows/ci.yml`: the groups of section 5; `shared-key` on the cache step; the smoke and release steps get `matrix.group == 'smoke'`; the group comment rewritten with the measured numbers. The `headless` and `headless-compare` jobs stay untouched.
5. Docs: `docs/conventions.md` section 10 (budget rule, what is left to CI), both builder agent files and `reviewer.md` (the picker line), `docs/progress.md`, PLAN.md row.

Tests (`scripts/tests/test_pick_tests.py`, new `scripts/tests/test_ci_times.py`):
- `--budget 0` gives exactly today's plan for every existing fixture.
- An `sf_sim` path with budget 15: every sf_sim unit kept, the three `judge` units kept, sf_game `lib` in the over-budget block, the last line present.
- A never-cut unit stays even when it alone exceeds the budget.
- The order is the same on two runs.
- `ci_times.py` on a small log fixture gives the known seconds and totals.

Mutations that must fail a named test: budget applied to the never-cut class; `judge` ignored; over-budget units dropped from the output; `--budget 0` treated as zero minutes.

Proof nothing ran less in CI: `ci_times.py --totals` over all jobs of the PR's own run equals the totals of the last main run per OS, corrected by hand for tests added since; paste both numbers.

### 7.3 PR B: steps
1. `terrain_readability.rs`: `load` returns `&'static LoadedModel` from a process-wide map keyed by path; the decoded terrain textures and photo tiles likewise. No change to any number, limit or loop. Before and after, save the `--nocapture` output; the diff must be empty.
2. `haze_gpu.rs`, one renderer per setup:
 - `island_exact_with` draws its four pictures on one renderer in the order of section 2;
 - `a_structure_is_hazed_through_the_instancer_and_a_unit_is_not`: one renderer, seven frames;
 - `a_tree_over_an_island_is_hazed`: one per sample count;
 - `a_structure_on_an_island_is_hazed_and_a_unit_is_not`: one;
 - `with_both...` and `the_shipped_dust_does_not_write_the_haze_mask`: one each.
 
 Every one ends with the bookend assertion.
3. `ao_gpu.rs`: `the_edge_of_a_unit...` and `flat_ground_alone...`: one renderer per sample count, if reading shows the cases differ only in view, scene or look. If not, leave them and say so.
4. Write the before and after seconds per changed test in the PR body (each run alone with `--exact`).

Mutations (each must fail the named test after the refactor, as it does before):
- remove `self.rebuild_haze()` from `set_msaa` (renderer.rs:1482): `the_island_holds_after_set_msaa_and_resize_on_a_live_renderer`;
- remove it from `resize` (1312): the same test;
- do not remake the haze mask in `set_msaa` (1393): the same test;
- the hazed-count mutation of #286 in `draw_hazed_first`: the instancer test;
- make a unit write 0 into the mask: the instancer test (`shares[0]`) and `the_island_keeps...`;
- drop `set_haze(None)` from the shared helper: the bookend assertion;
- make the model cache ignore the path: `every_measured_model_is_measured_by_its_paint`.

### 7.4 PR C: steps
1. Step 0: lap times under `SF_GPU_TRACE` in `Renderer::headless`, `build`, `set_msaa`, `set_terrain_with`, `set_ao`, `set_haze`, `set_bloom`, model upload. `sf_render` may read the clock; `sf_sim` is not touched. Run one `haze_gpu` test and one sf_game GPU test with it, software adapter, and put the table in the PR body. If device creation or shader compile is over half, say so: that opens follow-up 7.
2. `runner.rs` 3929-3979: `set_msaa` straight after `set_surface_look`, then icon atlas, terrain, decals, smoke, then the three looks, then the rest unchanged.
3. `renderer.rs`: `build` takes the sample count for the scene pipelines, only if step 0 shows the one-sample build costs over 10 % of setup. One `create_shader_module` per source per call site group (scene, skinned, gear and cutout share one module).
4. New GPU test in sf_game `gpu::look_reload`, or its own module with a tiers row: renderer A set up in the old order, renderer B in the new, same scene; the pictures are equal bit for bit.

Mutations: remove `rebuild_ao`, `rebuild_haze` or `rebuild_bloom` from `set_msaa` (each fails the new order test or an existing `msaa`, `ao` or `bloom` test; name which in the PR); swap the shared module for the wrong entry point (pipeline build panics in every GPU test).

### 7.5 What must not move
- `*.expected`, every `golden` directory and `golden.rs`, `tools/sf_headless/tests/pinned.rs`, `assets/**`: `git diff --name-only origin/main...HEAD` over those paths is empty in all three PRs.
- Test names and counts: `-- --list --format terse` for sf_render `gpu`, `terrain_readability` and sf_game `gpu`, before and after, differ only by the one test PR C adds.
- No row of `scripts/test-tiers.tsv` changes tier; only the three `judge` flags and one new row.
- No shader file changes.

### 7.6 Commands (slot a shown)
```
python -I scripts/pick_tests.py --check
python -I -m unittest discover -s scripts/tests -v
python -I scripts/cargo_slot.py a fmt -p sf_render -p sf_game -- --check
python -I scripts/cargo_slot.py a clippy -j 2 -p sf_render -p sf_game --all-targets -- -D warnings
python -I scripts/cargo_slot.py a test -j 2 -p sf_render --test gpu -- --list --format terse
python -I scripts/cargo_slot.py a test -j 2 -p sf_render --test gpu -- haze_gpu:: --nocapture
python -I scripts/cargo_slot.py a test -j 2 -p sf_render --test gpu -- ao_gpu:: --nocapture
python -I scripts/cargo_slot.py a test -j 2 -p sf_render --test terrain_readability -- --nocapture
python -I scripts/cargo_slot.py a test -j 2 -p sf_game --test gpu -- look_reload:: --nocapture
python -I scripts/pick_tests.py --base origin/main --run --slot a --also sf_render/gpu::haze_gpu --also sf_render/gpu::ao_gpu --also sf_render/terrain_readability --also sf_game/gpu::look_reload
```

### 7.7 Risks and decisions for the orchestrator
- Deleting the stale branch caches is needed before the shards, or main's caches get evicted.
- The budget default of 15 minutes is my choice; the owner may want another number.
- PR B and C wait for #286. The test the brief names as going from 10.5 s to 2.5 s is in #286, not on main.
- Splitting the Windows benches over two smoke jobs is optional; without it the push wall stays near 40 min.

## 8. Not verified
- Any timing on the builder machine, including the 2.9 s setup and the 85 minutes; I used CI numbers only.
- What renderer setup consists of, and the cause of the 25 s floor per sf_game GPU test on Windows CI.
- Whether wgpu 30 caches compiled DX12 shaders between pipelines, and how much FXC costs.
- The share of model loading in `terrain_readability`; the saving in row 3 is an estimate.
- Compile time per shard; I estimated it from the whole-job compile times.
- The renderer counts are a lower bound from a script and I read only the haze tests by hand; `ao_gpu`, `terrain_photo` and `terrain_splat_gpu` need reading before they are changed.
- That `upload_units` with an empty `Instancer` clears the previous units; the bookend assertion will show it.
- libtest's thread-per-test behaviour, and the runner CPU models behind the two speed classes.
- Per-test seconds of CPU tests are upper bounds, because they run in parallel with `--nocapture`.

## Sources
- CI: `gh api` on the five main runs listed in section 1 and on PR #285's runs 50680003577 and 51109374658; job logs 156332531141, 156332531270, 156332531172, 156332531264, 156279820592.
- Code at `origin/main` af6f9875: `crates/sf_render/src/renderer.rs`, `crates/sf_render/src/gpu.rs`, `crates/sf_game/src/runner.rs`, `crates/sf_render/tests/gpu/haze_gpu.rs`, `crates/sf_render/tests/terrain_readability.rs`, `scripts/pick_tests.py`, `scripts/test-tiers.tsv`, `.github/workflows/ci.yml`, root `Cargo.toml`.
- Notes: `docs/handover/2026-12-18/notes/test-speed-design.md`, `sf-game-test-time.md`, `final-review-A.md` (item 8).
- https://docs.github.com/en/actions/reference/runners/github-hosted-runners
- https://docs.github.com/en/actions/reference/limits
