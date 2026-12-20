# Bevy ideas for Staalfront (onderzoeker, read-only, 20-12-2026)

I took ideas only and copied no code. I read our code at `origin/main` 90667d14. I read Bevy **0.20.1**, the current release: bevy.org says 0.20 came out on 8-10-2026, and docs.rs serves 0.20.1. I read the source at tag `v0.20.1` on GitHub. I ran nothing and wrote no file.

## Short answer

Bevy's ideas fit us in three places: look files that reload while the game runs, named GPU spans in the F1 panel, and debug lines drawn in the world. Its render world, render graph and ECS do not fit. Our code already does most of what the render staging does, without the machinery.

While reading I found one real defect. The game sets up the scene-shader watch (`crates/sf_game/src/runner.rs:3873`) but never calls `poll_shader_reload`. Only the GPU test calls it (`crates/sf_render/tests/gpu/screenshot.rs:270-293`). So shader hot-reload is dead in the game.

## 1. Hot reload of assets

**What Bevy does.** One `AssetServer` watches the asset folder; the feature is `file_watcher`, and `AssetPlugin::watch_for_changes_override` can switch it at run time.
- The file watcher waits 300 ms for duplicate events to settle (`crates/bevy_asset/src/io/source.rs:308`).
- It keeps a reverse map from each file to the assets that loaded it (`server/info.rs:130`, `loader_dependents`). On a change it reloads the file and every ancestor (`server/mod.rs:1950-1990`, `queue_ancestors`).
- A failed reload only logs the error (`server/mod.rs:796-800`). I believe the old value stays in `Assets`, but I did not trace that to the end.
- Users see `AssetEvent::Modified` and `LoadedWithDependencies`, and handles are reference counted.

**What we have today.** We already have four separate watchers:

| Watcher | Where | Covers |
|---|---|---|
| `notify` watcher, debug builds only, no debounce | `crates/sf_engine/src/assets.rs:82-125`, `app.rs:385-404` | every `*.ron` under `assets/`, delivered to `App::on_asset_changed` |
| Game routing of those events | `runner.rs:4344-4357`, `3277-3308` | only `units.ron`, `ui.ron`, `input.ron` and audio |
| mtime pollers | `grade_state.rs:141`, `light_state.rs:112`, polled at `runner.rs:2758,2776` | `grade_look.ron`, `light_look.ron` (light also re-picks the grade) |
| `ShaderWatch` | `crates/sf_render/src/shader_watch.rs`, `renderer.rs:1673-1703` | `scene.wgsl` only, and never polled by the game (defect above) |
| `SceneWatcher`, a poller with debounce | `crates/sf_cutscene/src/watch.rs` | cutscene files |

Haze, bloom and AO are read from compiled-in copies at startup (`HazeLook::embedded()`, `include_str!` at `crates/sf_data/src/haze_look.rs:15,138`; `runner.rs:3822-3845`). Decals and smoke are the same (`runner.rs:3042,3061`). So tuning any of these costs a recompile of `sf_data` and everything above it.

The range checks already sit in each `parse(text)` (`haze_look.rs:109`, `ao_look.rs:52`, `bloom_look.rs:59`). The renderer setters already rebuild their GPU objects: `set_ao` (renderer.rs:1423), `set_haze` (:1446), `set_bloom` (:1508), `set_surface_look` and `set_foliage_look` (:1603, :1623), `set_decal_atlas`, `set_smoke_flipbook`. `set_model_meshes` (:1964) rebuilds every mesh and texture. The other 14 WGSL files are `include_str!` only (`docs/architecture.md:660` says the icon shader is not reloaded).

**Smallest version worth building.**
- **Route the events.** Send the `notify` events `sf_engine` already delivers through one table in `sf_game`: file name → read the file → `parse` → apply.
- **Files and dependants.**
- `haze_look`, `bloom_look`, `ao_look`, `smoke_look`, `decal_look`, `surface_look` and `foliage_look` each apply through their own setter.
- `light_look` also pushes haze colours, bloom light and sun shadow.
- The `effects.ron` dust block goes through the fx book.
- The dependants are a hand-written list, not Bevy's dependency graph. We have about 10 files; a test checks that every `assets/config/*_look.ron` has either a route or a "restart needed" entry.
- **Merge the pollers.** Move grade and light onto the same path and remove their own pollers.
- **Debounce.** Add a debounce of one quiet interval (the `sf_cutscene` idea), so a half-written file is not read.
- **Bad files.** A refused file keeps the old look and prints the loader's reason. This pattern is already tested in `grade_state.rs:222`.
- **Fix the shader poll.** Call `poll_shader_reload` once per frame.
- **Never reload sim data.** `unit_defs`, `weapon_defs`, `sim.ron`, maps and anything that goes through `sf_bridge` must never reload during a match: that would break checksums and replays. Bevy does not have this concern; we do.

**Textures and models: later.** It needs the PNG/GLB extension filter in `sf_engine`, and the GLB → sibling-PNG → `models.ron` dependants. The cost is a full `set_model_meshes` hitch, which is acceptable in debug.

**Determinism and tests.**
- Watching stays debug-only, as today.
- Add an explicit guard: no watcher under `--shots`, `--bench` or tests. Today a debug `--shots` run still starts the `notify` watcher (`app.rs:470-479`).
- Tests keep using `embedded()`, so the goldens do not move.

| Hours (Opus medium) | Risks | Unblocks | Verdict |
|---|---|---|---|
| 6 (RON looks + shader poll fix); +5 later for textures/GLB | Rebuild order on reload (final-review-A finding 8); a reload compiles shaders, a hitch only in debug | Fast tuning of haze, bloom, dust and light for the open look points (HANDOVER §6: unhazed blot, faint dust) | **Build now** (RON part); textures/models **later** |

## 2. Render staging: extract → prepare → queue → render

**What Bevy does.**
- **Separate worlds.** A separate render world is filled by `ExtractSchedule`, and with pipelined rendering it runs beside the next main-world frame.
- **Fixed steps.** The render schedule has fixed sets: `ExtractCommands`, `PrepareAssets`, `PrepareMeshes`, `CreateViews`, `Specialize`, `PrepareViews`, `Queue` (with `QueueMeshes`, `QueueSweep`), `PhaseSort`, `Prepare` (resources, batch phases, bind groups), `Render`, `Cleanup` (`crates/bevy_render/src/lib.rs:186-239`).
- **Render graph.** In 0.20 the render graph is itself a schedule (`RenderGraph` with `Begin/Render/Submit/Finish`, `renderer/mod.rs:32-75`).
- **Phases.** Each view has phases. `BinnedRenderPhase` groups opaque items by key so they batch; `SortedRenderPhase` sorts transparent items (`render_phase/mod.rs:1-25, 109, 1893`).

**What we have today.** We already have the stages in effect, without the name:

| Bevy stage | Ours |
|---|---|
| Extract | Sim thread → `SimSnapshot` (`crates/sf_game/src/sim_snapshot.rs`, 1,463 lines) |
| Prepare + queue (cull, LOD, bin by mesh and level) | `Instancer::build_frame` (`instancing.rs:805-1999`; the file is 2,897 lines) |
| Prepare (uniforms, sun fit) | `Renderer::prepare_frame` (`renderer.rs:2742`) |
| Render | `Renderer::draw` (`renderer.rs:2861-3315`, one function of about 455 lines) |
| Batch counting | `CountedPass` + `DrawGroup` (`renderer.rs:3491`) |

`renderer.rs` is 4,580 lines. The `Renderer` struct (:261-452) has about 104 fields. `build` (:638) is about 390 lines. Every engine package touches this file; the 11.11 series added AO, haze, mask, bloom, smoke, decals and gear into it.

**What would pay off.**
- **Split by feature.** Move each feature into its own module (already half done: `bloom.rs`, `haze.rs`, `ao.rs`, `smoke.rs`). Each gets a struct with `resize/set_msaa`, `prepare(&Frame)` and `record(&mut Encoder or Pass)`.
- **Pass list.** `draw` becomes a short list of named passes. That list is also what named GPU spans (candidate 4) and the buffer viewer (candidate 5) hang on.
- **Pure refactor.** This must be a pure refactor: every GPU golden stays bit-identical. That is the test.
- **One sorted phase.** Sort the smoke puffs back to front on the CPU each frame. This fixes the known gap in `docs/rules/smoke_look.md` (the Gaps section, "Smoke is not sorted").

**What would not pay off.**
- A second world or pipelined rendering: the sim already has its own thread, and pipelining adds a frame of latency on a GPU-bound GTX 1650.
- A render graph or schedule.
- Pipeline specialisation caches.
- GPU-driven multi-draw: our draw counts are already low (one draw per mesh and level).

| Hours | Risks | Unblocks | Verdict |
|---|---|---|---|
| Split 10-12; smoke sort 2 | Merge conflicts with every lane-A package; must run while lane A is idle; goldens must not move | Cheaper engine packages later; spans and the viewer hang on the pass list | **Build later** (split, when lane A has a gap); smoke sort **now** as a small package |

## 3. Gizmos (debug lines in the world)

**What Bevy does.**
- **Drawing calls.** `Gizmos` is an immediate-mode system parameter: `line`, circles, arcs, arrows, grids, AABBs and frusta (`crates/bevy_gizmos/src/lib.rs:7-40`).
- **Config groups.** Each config group has `enabled`, line `width` in pixels, `perspective`, style (solid, dotted, dashed), joints, and `depth_bias` from -1 (always in front) to 1 (`config.rs`, `GizmoConfig` and `GizmoLineConfig`).
- **Fixed-tick lines.** Lines drawn in the fixed tick are kept in their own store until the next fixed tick (`lib.rs:160-177`).
- **Retained gizmos.** There are also retained gizmos.
- **Rendering.** Each segment is one instance (`position_a`, `position_b`, colours) expanded to a quad in the vertex shader (`bevy_gizmos_render/src/lines.wesl`).

**What we have today.**
- No world-space debug lines. No pipeline in the workspace uses a line topology.
- `sf_ui`'s world layer has screen-space `line` and `polyline` (`crates/sf_ui/src/draw.rs:368-374`). It is used for selection rings (`selection_view.rs:216`) and placement ghosts (`placement_view.rs:320`). It has no depth test and is gameplay UI, not debug.
- The terrain debug views are the cell grid and LOD tint in the terrain shader (`renderer.rs:531`, `DebugView`). There is also `set_ao_debug` (:1585).
- Nothing shows collision radii, weapon ranges, paths, haze islands or the sun-shadow fit.

**Smallest version worth building.**
- **The buffer.** `sf_render::gizmo::Gizmos`, cleared each frame. It offers `line(a, b, rgba)`, `ground_circle(centre, r, rgba)` (laid on the terrain height), `box` and `cross`.
- **The pipeline.** One instanced pipeline, 1 px lines first (thick lines later), drawn after the scene pass and before the grade. It is depth tested with a small bias and sits in the MSAA rebuild list.
- **Who fills it.** `sf_game` fills it only from the snapshot and the instancer, never from `sf_sim`. First data:
- weapon range (already in `UnitStats`);
- footprints (`sim_snapshot.rs:708`);
- contact/collision radius;
- haze islands (the contact-shadow instances);
- the sun-shadow fit box;
- the culled-tile grid.
- **Paths come later.** The snapshot does not carry routes today; that needs a read-only export, which is a separate package.
- **Toggles.** One F1 toggle per category, all off by default, and never on under `--shots`.

| Hours | Risks | Unblocks | Verdict |
|---|---|---|---|
| 7 | Forgetting the gizmo pipeline in `set_msaa` and `resize` (the final review lists everything rebuilt there); none for determinism if fed from the snapshot | Diagnosing A7 (islands not depth tested), the unhazed blot, B2/B5 (scan radius vs contact, minimum range), AI exit spread | **Build now** |

## 4. Diagnostics: frame time and pass timings

**What Bevy does.**
- `RenderDiagnosticsPlugin` records **named** CPU and GPU time spans per pass, plus pipeline statistics, from timestamp queries on Vulkan and DX12 (`crates/bevy_render/src/diagnostic/mod.rs:36-60`; usage is `time_span(encoder, "shadows")` … `end`).
- `DiagnosticsStore` keeps per-path history and a moving average: `FrameTimeDiagnosticsPlugin::new(len)` sets the smoothing to `2/(len+1)` (`frame_time_diagnostics_plugin.rs:17,30-33`).
- There are also mesh-allocator and render-asset diagnostics (counts and bytes), and an on-screen overlay in `bevy_dev_tools` (`diagnostics_overlay.rs`, `fps_overlay.rs`, `frame_time_graph`).

**What we have today.** More than the brief assumes:
- The F1 panel shows a frame graph of 300 frames with avg/p99/max (`crates/sf_game/src/debug_ui.rs:252,265`).
- It shows GPU frame, shadow, scene, grade, AO, composite and bloom (`debug_ui.rs:272`, `PassTimes` in `crates/sf_render/src/gpu_timer.rs:44-66`). Timing switches on only while F1 is open (`runner.rs:4187-4191`).
- It also shows draw stats, instance stats and the sim tick time.
- The hitch log records CPU laps per frame (`crates/sf_game/src/hitch.rs:1-20`), but only writes long frames, and the F1 panel does not show the laps.

**Weak points.**
- **Fixed slots.** The GPU timer has fixed slots (`STAMPS = 10`, `gpu_timer.rs:38-40`), written out of order in `draw` (stamps 4, 6, 5, 7, 8, 2, 3 around renderer.rs:3196-3273). The scene time is computed by subtracting AO and bloom. Each new pass means renumbering.
- **No time of their own.** Smoke, icons, UI and the egui overlay have no time of their own.
- **No history per pass.** There is no history or smoothing per pass.

**Smallest version worth building.**
- **Named spans.** Replace the fixed slots with a span recorder: `begin("smoke")` / `end`, at most 16 spans, the same non-blocking readback.
- **Store.** A small store in `sf_game`: a 120-frame ring per name, average and p99.
- **F1 table.** One table with GPU spans and CPU laps (taken every frame from the laps `hitch.rs` already measures).
- **Benchmark.** Keep `PassTimes` as a view built from the spans, so the bench output and its tests do not change.

| Hours | Risks | Unblocks | Verdict |
|---|---|---|---|
| 6 | Bench output format (keep `PassTimes`); some adapters have no `TIMESTAMP_QUERY_INSIDE_ENCODERS` (already handled with "n/a") | Smoke p99 work (6.8 ms worst), 11.11m shadow measuring, X1/X2, perf claims in PRs | **Build now** (after or with gizmos; both edit the F1 panel) |

## Extra candidates

| # | Bevy idea (source) | Ours today | Smallest version | Hours | Verdict |
|---|---|---|---|---|---|
| 5 | Render debug overlay: F1 cycles full-screen views of depth, normals and other buffers, F2 sets opacity (`bevy_dev_tools/src/render_debug.rs:48-68`, `RenderDebugMode`) | Only `set_ao_debug` (renderer.rs:1585) | One full-screen pass that shows a chosen target as grey or false colour: haze mask, raw AO, bloom level 0, sun shadow map, linear depth; chosen in F1 | 4-5 | **Build later**, right after gizmos; useful for the unhazed blot |
| 6 | Render-asset and mesh-allocator diagnostics (`bevy_render/src/diagnostic/`, `MeshAllocatorDiagnosticPlugin`, `RenderAssetDiagnosticPlugin`) | Nine separate `*_vram_bytes` functions in `sf_render/src`; X2 ledger planned, not built | One list of (name, bytes, count) from every GPU owner, shown in F1 and printed at exit | 0 extra | **Fold into X2** `wp/11.12w-vram-ledger` |
| 7 | Asset processor that writes processed copies; 0.20 adds compressed images with automatic mips (`CompressedImageSaver`, 0.20 release notes) | All textures uncompressed `Rgba8`; P6 in `article-engine-check.md` | Do the BC7/BC5 bake in the tools, not at load | 0 extra | **Fold into P6**, only if X2 shows the need |

## What not to take from Bevy, and why

| Bevy part | Why not |
|---|---|
| ECS and schedules in the sim | §1.0 and B3: fixed order, struct-of-arrays, no floats. Bevy orders conflicting systems only when told to; 0.20 even added schedule randomisation (`shuffle_seed`) to find hidden order bugs. That is the opposite of a fixed tick. |
| `Time<Fixed>` and fixed-update gizmo timing as a clock | Float time; our tick is the sim's own integer tick. |
| Separate render world, pipelined rendering, render graph as schedules | One frame of extra latency and a second copy of state. Our snapshot plus instancer already do the extract. |
| Async `AssetServer`, ref-counted handles, load states | We load at match start. Async arrival order would make `--shots` order-dependent, and handles add lifetime bugs we do not have. |
| Pipeline specialisation cache, bindless, GPU-driven multi-draw, mesh shaders, Solari | Our draw counts are already low; the GTX 1650 has no ray tracing or mesh shaders. |
| WESL shaders (0.20) | A new toolchain for 15 WGSL files. |
| `bevy_ui`/feathers, BSN scenes, Reflect inspector, remote protocol | We have our own `sf_ui`, egui for debug, and RON. |
| Bevy's failed-shader behaviour | From `pipeline_cache.rs` I read that a failed compile puts the pipeline into an error state (`CachedPipelineState::Err`). I did not check what happens to the old pipeline. Ours keeps the old pipeline on a bad shader, which is better for tuning; keep it. |

## Ranked list

1. Look hot reload (RON) plus the shader-poll fix: highest value per hour, and it unblocks the open look tuning.
2. Gizmos: no debug view of this kind exists today, and several open findings need one.
3. Named GPU spans and the F1 timing table.
4. Smoke back-to-front sort (Bevy's sorted phase, applied to one list).
5. Buffer viewer.
6. Splitting `renderer.rs` by feature (when lane A is idle).
7. Texture and model hot reload.

Items 6 and 7 in the extra table go into X2 and P6, which are already planned.

## Proposed work packages (lane A, serial; numbers 1.17-1.22 are free in PLAN.md)

| WP | Branch | Scope | Model / hours | Tests |
|---|---|---|---|---|
| 1.17 | `wp/1.17-look-hot-reload` | Route table for the ~10 look files plus dependants (light → haze, bloom, sun, grade); grade and light pollers merged in; debounce; no watcher under `--shots`/`--bench`; `poll_shader_reload` called each frame; sim data excluded; `docs/rules/hot_reload.md` | Opus medium, 6 h | Every `*_look.ron` has a route or "restart" entry; a bad file keeps the old look; sim files are never routed; no watcher under `--shots`; the game polls the shader (mutation: remove the call) |
| 1.18 | `wp/1.18-gizmos` | `sf_render::gizmo` buffer and line pipeline (MSAA and resize rebuilt); `sf_game` categories (ranges, footprints, contact radius, haze islands, sun fit, tiles) as F1 toggles, off by default | Opus medium, 7 h | CPU: segment generation and ground circle on a slope; GPU: a line lands on the expected pixel at 1x and 4x; off = golden unchanged |
| 1.19 | `wp/1.19-gpu-spans` | Named span recorder replaces `STAMPS`; smoke, icons, UI and overlay get their own spans; 120-frame store with average and p99; F1 table of GPU spans and CPU laps; `PassTimes` kept for the bench | Opus medium, 6 h | Spans nest and close; missing feature = "n/a"; bench output unchanged; store p99 by nearest rank |
| 1.20 | `wp/1.20-smoke-sort` | Back-to-front sort of smoke puffs by view depth before upload; update the Gaps section of `smoke_look.md` | Opus medium, 2 h | Two columns at different depths blend in the right order (GPU); sort is stable for equal depth |
| 1.21 | `wp/1.21-buffer-viewer` | F1 view of haze mask, AO, bloom level 0, sun shadow map and depth | Opus medium, 4-5 h | Each mode renders, and with the view off the picture is unchanged |
| 1.22 | `wp/1.22-renderer-split` | Move features out of `renderer.rs` behind prepare/record; `draw` becomes a named pass list | Opus medium, 10-12 h, only when lane A is idle | All GPU goldens bit-identical; the one `draw_indexed` call-site test stays |
| later | `wp/1.17b-asset-hot-reload` | PNG and GLB watching, model re-upload, dependants GLB → PNG → `models.ron` | Opus medium, 5 h | Reload swaps meshes; a bad GLB keeps the old set |

Order: 1.17 → 1.18 → 1.19 → 1.20 → 1.21 → 1.22. Packages 1.18 and 1.19 both edit `debug_ui.rs`, so never run them at the same time. Every one of them touches `renderer.rs`, so none of them runs beside another lane-A package.

## Not verified

- I did not run Bevy or our code; all statements come from reading source and docs.
- Whether Bevy keeps the old asset value after a failed reload (I read only the error branch).
- Whether `notify` on Windows sends a usable event for every editor's save style (the reason `sf_cutscene` chose polling).
- The GTX 1650 cost of the line pipeline and extra timestamps; I expect it to be negligible, but did not measure.
- That the snapshot has everything the gizmos need beyond ranges and footprints; contact radius and paths may need new read-only fields.

## Sources

- [Bevy 0.20 release notes](https://bevy.org/news/bevy-0-20/)
- [bevy_asset docs (0.20.1)](https://docs.rs/bevy/latest/bevy/asset/index.html), [AssetEvent](https://docs.rs/bevy/latest/bevy/asset/enum.AssetEvent.html), [AssetPlugin](https://docs.rs/bevy/latest/bevy/asset/struct.AssetPlugin.html)
- Source at tag v0.20.1 on https://github.com/bevyengine/bevy:
- `crates/bevy_asset/src/server/mod.rs`, `server/info.rs`, `io/source.rs`
- `crates/bevy_render/src/lib.rs`, `renderer/mod.rs`, `render_phase/mod.rs`, `diagnostic/mod.rs`, `diagnostic/internal.rs`, `render_resource/pipeline_cache.rs`
- `crates/bevy_diagnostic/src/diagnostic.rs`, `frame_time_diagnostics_plugin.rs`
- `crates/bevy_gizmos/src/lib.rs`, `config.rs`
- `crates/bevy_gizmos_render/src/lines.wesl`
- `crates/bevy_dev_tools/src/render_debug.rs`, `diagnostics_overlay.rs`
- Our files (repo-relative):
- `crates/sf_engine/src/assets.rs`, `crates/sf_engine/src/app.rs`
- `crates/sf_game/src/runner.rs`, `grade_state.rs`, `debug_ui.rs`, `hitch.rs`, `sim_snapshot.rs`
- `crates/sf_render/src/renderer.rs`, `instancing.rs`, `gpu_timer.rs`, `shader_watch.rs`
- `crates/sf_ui/src/draw.rs`
- `crates/sf_data/src/haze_look.rs`
- `docs/architecture.md`, `docs/rules/smoke_look.md`, `docs/handover/2026-12-18/notes/*`
