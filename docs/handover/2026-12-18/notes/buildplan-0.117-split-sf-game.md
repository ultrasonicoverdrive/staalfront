# Build plan WP0.117: the HUD out of sf_game, to shorten rebuilds

Read-only study on `main` 6a4301e3, 23-12-2026; nothing compiled, nothing timed. Goal: an edit of the HUD no longer rebuilds the whole of `sf_game`.

**Decided (orchestrator):** steps 0 to 4, and only if step 0 passes its threshold; it is not known whether incremental compilation already hides most of the cost. The two later crates (effects, the CPU half of `sf_render`) wait for the numbers of step 5. The step comes after #313 and 11.18a/b are in `main` and before HUD package G1. Lines may have moved since: find the items by name.

## VERDICT
- Two new crates under sf_game (`sf_game_core`, then `sf_hud`) make the HUD inner loop independent of the runner. The cut is clean: only 2 non-test edges point the wrong way.
- One crate cannot do it: the HUD needs the snapshot/sim-thread layer below it, and the runner sits above both.
- I would not do the sf_render split or an fx crate before measuring. Everything above sf_render is rebuilt after a renderer edit either way.
- The mandatory end-of-WP run (clippy on reverse deps, picker on dependents) still builds sf_game once. The gain is in the edit-test loop.

## WHAT I READ VERSUS ASSUME
- Read: root Cargo.toml, crate manifests, ci.yml test job, the docstrings and constants of check_ci_groups.py and pick_tests.py, cargo_slot.py, the determinism lint header, PLAN §1/§5/§13, conventions §10, the 18-12 test-speed note.
- Module graph: from a regex scan of `crate::x` uses with comments and inline `#[cfg(test)] mod` cut off. It is not compiler output; macro-generated uses could be missed. Line numbers below were read directly.
- Assumed: that compile time follows crate size. Incremental compilation may already absorb much of it; only the recipe in section 3 tells.

## 1. CRATES AND FILES
Direction: sf_render, sf_ui, sf_headless, sf_ai -> sf_game_core -> sf_hud -> sf_game. New crates sit in `crates/<name>/src`, the same depth as today.

sf_game_core (14 modules, about 10,100 lines with tests, 84 lib tests):
- fx_events, prop_events, sim_thread, sim_snapshot, sandbox, playfield, population, looks, roster, prop_looks, wreck_looks, prop_view, prop_fx, cell_overlay.
- looks/roster/prop_view must be this low because fog_view.rs:33, construction_view.rs:16 and cursor.rs:256 use them.

sf_hud (32 modules, about 27,700 lines with tests, 446 lib tests):
- hud, hud_layout, hud_material, match_view, menu, menu_look, menu_view, mission_notes, money_view, production_view, selection_panel, selection_panel_view
- sidebar, sidebar_layout, sidebar_pictures, sidebar_view, commands, cursor, rally, selection, repair_mode
- fog_view, construction_view, placement_view, vision_view, ai_level, palette, quick_save, settings, repair_view, storage_view, selection_view

sf_game keeps: runner (+runner/*), args, fx (+fx/*), fx_sound, announce, unit_voice, recoil, decal_feed, anim_book, gear_book, debug_ui, debug_gizmos, sound_browser, bench, bench_scene, hitch, matchplay, skirmish, record, save_host, look_reload, light_state, grade_state, build_mode, cargo_view, ore_view, vehicle_trial, lib, main.

Non-test edges to break first (the complete list from the scan):
- sim_snapshot.rs:309-310 (and :614 and :1228, found in review) uses `commands::LOCAL_PLAYER` (commands.rs:48). Move the constant to sandbox.rs, next to MERIDIAN, and `pub use` it from commands.
- settings.rs:518 (`path_for`) and settings.rs:541 (`startup`) take `&args::Options`. Move both functions and their tests in settings/tests.rs to args.rs; the callers are lib.rs:229 and lib.rs:249.

Test-only edges to break:
- roster.rs:1872 calls `decal_feed::leaves_tracks`, and decal_feed stays: move that test to sf_game or the function down (found in review).
- roster.rs:1923, 1967, 2286 and fog_view/tests.rs:21, 268 call `runner::motion_of`, `view_motion`, `motions_of`, `scene_motions`.
  - Move the first three (runner.rs:1719-1770; they use only Looks and SimSnapshot) to looks.rs, with a `pub use` in runner.
  - `scene_motions*` (runner.rs:1773-1800) uses only GhostBook and PropBook, so it can move to fog_view.rs.
- hud.rs:1957 reads runner.rs through `include_str!`. Move that test to a runner test file.
- lib.rs:317 `drawn_scale_at_zoom_one` is `#[cfg(test)]` and used by roster.rs:2424-2428 and fog_view/tests.rs:443, 452. Move it to core.
- Trap: `#[cfg(test)]` helpers are invisible to another crate's tests. This hits sim_snapshot.rs:321-406 and :679 (11 functions), hud.rs:693, 701, 713, and sidebar.rs:110.
  - Make them plain `pub` with `#[doc(hidden)]`.
  - A `test-support` feature would build core twice (once per feature set) and undo part of the gain.
- `pub(crate)` items that now cross a crate line become `pub`: sim_snapshot 17, sidebar_view 7, hud 3, roster 2, cursor 2, sidebar 1, construction_view 1. The compiler names the ones that matter.

Keeping the moves pure:
- sf_hud's lib.rs does `pub use sf_game_core::{...modules}`, and sf_game's lib.rs replaces the `pub mod` lines with `pub use sf_hud::{...}`.
- Every `crate::sim_snapshot` and `sf_game::hud` path then keeps compiling, so the moved files need no edits.
- I found no inherent impl of a moved type in a staying file.

Optional later crate sf_game_fx (about 9,900 lines, 177 tests): fx, fx/*, recoil, decal_feed, fx_sound, announce, unit_voice.
- It sits above sf_hud because of fx_sound.rs:25 (settings) and announce.rs:25, 243 (sidebar).
- fx, recoil and decal_feed alone need only core.
- The stated tie "fx_events uses fx" does not exist outside comments.

Optional sf_render_cpu (30 modules, about 31,600 lines with tests); sf_render keeps the wgpu part (about 17,100):
- Moves: anim, camera, detail, effects, fog, foliage, frustum, gear, glb, grade, ground, icon_atlas, icons, image, instancing, lod, mesh, model, pick, scene, skin, style, surface, terrain, terrain_look, terrain_photo, terrain_splat, texture, tufts, zoom.
- None of these names a wgpu or egui type outside comments.
- The references to `renderer` from terrain, lod, icons, shadow and gizmo are doc comments only. haze.rs:358 and bloom.rs:265, 288 use renderer constants, but both stay in sf_render.
- The glb/gear/skin/mesh/style/model/texture/detail cycle lies wholly inside the CPU crate and needs no cut.
- Two edges to break:
  - effects.rs:42 uses smoke.rs:43 `SmokeInstance`, :171 `frame_of`, :176 `angle_of`. Move those three into effects.rs or a new CPU file.
  - instancing.rs:68, 1526-1537 uses the CPU half of shadow.rs (lines 22-156: MAX_SLOPE, ShadowClass, ShadowInstance, ShadowSpec, CORNERS, half_extents, make). Move that half down; lines 18 and 157-229 (shader, pipeline) stay.
- sf_render re-exports the moved modules, so downstream paths do not change.

## 2. TESTS AND SCRIPTS
- Inline tests and `src/<mod>/tests.rs` move with their module. All of `crates/sf_game/tests/` can stay at first, because the re-exports keep it compiling.
- Later, for cheap HUD screenshots, move these gpu modules to `sf_hud/tests/gpu`: hud_draw_calls, menu_screenshot, power_screenshot, production_screenshot, sidebar_screenshot, repair_screenshot, cursor_screenshot, selection_screenshot.
  - They use only core and hud modules, but gpu/main.rs holds helpers they share: `fill_px` (power, repair) and `fill_colour` (sidebar) go along (found in review).
  - hud_pictures can follow only if grade_state and light_state (leaf modules) also move down.
  - sidebar_cost (a standalone timing target) can move too.
- ci.yml:
  - A new crate falls into group `rest` by itself. Add `--exclude sf_game_core --exclude sf_hud` there, and one new group (cache family `game`, save false) running `-p sf_game_core -p sf_hud`.
  - `game-lib-rest` has floor 400; about 345 lib tests remain outside the runner, so the step goes red. Set it near 170. `game-lib-runner` (floor 80, 170 tests) is unchanged.
  - If gpu modules move, the filters of game-gpu-a/b/rest name hud_draw_calls, sidebar_screenshot and selection_screenshot. A filter that matches no module is an offence, so edit the three lines and floors (5, 12, 20) and give the new program its own guard.
  - Not verified: whether `-p sf_game_core -p sf_hud` resolves dependency features like `-p sf_game`. If not, the group rebuilds wgpu despite the cache, as WP0.114f found. Look for "Compiling wgpu" in the first run.
- check_ci_groups.py needs no code change; it reads targets from cargo metadata. Its unit-test fixture (the sf_game target list in scripts/tests) changes only if targets move.
- pick_tests.py: add the new `src/` directories to RENDER_PREFIXES (lines 104-116), or the "render inputs changed" warning stops firing for HUD edits. Moved test targets need their rows renamed in test-tiers.tsv and test-costs.tsv.
- Paths:
  - `include_str!("../../../assets/...")` and `env!("CARGO_MANIFEST_DIR")/../../assets` keep working at the same depth.
  - The only crate-local fixture is tests/fixtures/trigger_count.ron (tests/logic, stays).
  - Source-reading tests besides hud.rs:1957 all stay in sf_game: runner/last_match_tests.rs:621, runner/writer_tests.rs:346, tests/gpu/look_reload.rs:222, tests/sim_thread.rs:728.
  - sf_render goldens stay; `tests/cpu` can move to sf_render_cpu.
- Determinism lint: scans only sf_sim, sf_math and sf_ai sources, so it is unaffected.
- cargo_slot.py: `crates/` is already a build-input prefix.

## 3. WHAT AN EDIT REBUILDS
Before:
- Any sf_game source edit rebuilds the lib (about 35,600 lines without tests). Then, per target asked for: the lib test crate (72,000 lines), the `gpu` program (14,000 lines, 32 modules), `logic`, 11 standalone programs and the bin.
- Any sf_render edit rebuilds sf_render, sf_ui, sf_cutscene, sf_game and all of the above.

After:
| Edit | Rebuilt | Not rebuilt |
|---|---|---|
| hud.rs | sf_hud lib and its lib tests; sf_game and its programs only when a command asks for them | core |
| fx.rs | sf_game, about 34,000 lines with tests instead of 72,000 | core, hud |
| runner.rs | sf_game only; HUD gpu tests moved to sf_hud are not relinked | core, hud |
| renderer.rs | sf_render (17,000 instead of 49,000 with tests), then sf_ui, sf_cutscene, core, hud, game as today | sf_render_cpu |
| terrain_look.rs | sf_render_cpu, then everything above: one unit more than today | none |

For terrain_look.rs the only gain is `cargo test -p sf_render_cpu`, which links no wgpu.

Measuring recipe (one slot, the other builder idle, `-j 6`):
1. Warm up: `cargo test -p sf_game --lib --test gpu --no-run`.
2. Make a real edit in the file, not a touch. First a statement inside a function body, then separately a new `pub fn`.
3. Run the same command with `--timings`. Note the wall time and, per unit in the timing report, frontend, codegen and link. Take the median of 3.
4. Repeat for the five files. For sf_render files use `-p sf_render --lib --test gpu`, then the sf_game command.
5. After the split, measure `-p sf_hud --lib --no-run` (inner loop) and the old command (full).

Thresholds:
- Skip the whole split if, in the "before" run for hud.rs, the sf_game lib and lib-test units together are under a third of the wall time. Then linking and test programs dominate; use section 4.
- Keep the split only if the hud.rs inner loop at least halves and saves a minute or more per cycle.
- Do the sf_render split only if sf_render's own units are over a third of the wall time for a renderer.rs edit.

## 4. CHEAPER ALTERNATIVES
Already in place:
- Dev opt-level 1 for workspace crates; dependencies at opt-level 2 without debug info; line tables only.
- Merged test programs (WP0.12); one target dir per slot.
- rust-lld on Windows CI through an env variable.
- The repo has no `.cargo/config.toml`. The 18-12 note says linker and compiler cache are set per user outside the repo; I did not check that.

Options:
- Opt-level 0 for sf_game (and sf_hud) only, through a `[profile.dev.package]` block: one line, less codegen per edit. Risk: the 180 tests that build a Runner run slower. Measure build and run together.
- `debug = false` for those crates: smaller links. Risk: backtraces lose line numbers; panic locations stay.
- Linker in a repo `.cargo/config.toml` so every worktree gets it. Risk: it changes the CI cache key once and touches all slots.
- Merge the 10 standalone timing programs of sf_game into one run with `--test-threads=1`: 9 fewer links per full run. Risk: it breaks the rule "timing keeps its own target", timing asserts share a process, and builders seldom run them all locally.
- Use `cargo check`/clippy as the inner loop and build tests once at the end: free, no risk.
- Not available on the pinned stable toolchain as far as I know (not verified for 1.97): parallel frontend, Cranelift.
- Nothing to gain: codegen-units (dev already uses many with incremental), and turning incremental off (it would hurt).

## 5. STEPS (one commit each, each green, pure moves)
0. Measure "before" (section 3). Stop here if under the threshold; no profit yet.
1. In sf_game only:
   - LOCAL_PLAYER to sandbox with a re-export;
   - `path_for` and `startup` to args;
   - motion functions to looks and fog_view with re-exports;
   - the hud.rs:1957 test to the runner tests;
   - `drawn_scale_at_zoom_one` next to roster;
   - cfg(test) helpers to doc-hidden `pub`.
   No new crate yet. Harmless on its own.
2. Create sf_game_core, move the 14 modules, re-export from sf_game, add the CI exclude and new group, extend RENDER_PREFIXES. Profit kept: runner and fx edits no longer rebuild 10,000 lines.
3. Create sf_hud, move the 32 modules, lower the lib floor to about 170. Main profit: the HUD loop is free of the runner. By the decision at the top the HUD PRs start after step 4.
4. Move the HUD gpu modules (and sidebar_cost) to sf_hud; update tier and cost rows, CI filters and floors. Profit: HUD screenshots without sf_game.
5. Measure "after". Then decide on sf_game_fx and sf_render_cpu, each as preparation commit plus move commit like steps 1-2.

## CONFLICTS WITH THE OPEN BRANCHES (both merge first)
- wp/11.12h-harvester-load touches runner.rs, cargo_view.rs, tests/gpu/main.rs, test-tiers.tsv, and in sf_render glb.rs, instancing.rs, model.rs.
  - If it merges first: no conflict.
  - If it slips: step 1 conflicts in runner.rs around the motion functions, step 4 in gpu/main.rs and the tier table, and the sf_render_cpu move renames three files it edits.
- wp/11.18ab-light-haze touches haze.rs and renderer.rs (both stay in sf_render) and gpu tests damage_screenshot, gizmo_pictures, look_reload (all stay in sf_game). No conflict with steps 1-4.
- Step 1 rewrites parts of runner.rs, the most edited file (61 commits in 14 days). Land it in a quiet moment and keep it small.

## NOT VERIFIED
- Any time.
- Whether incremental compilation already hides most of the cost.
- Feature unification of the new CI group.
- Whether CI needs rustdoc links to stay valid (no `cargo doc` step found; `crate::runner` doc links in moved files would dangle).
- Clippy lints triggered by items becoming `pub`.
- The exact count of tests left in each lib (counted `#[test]` markers, not run).
