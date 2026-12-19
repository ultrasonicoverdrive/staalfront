# Final review C (Opus high), join/look-v2 at 02b11019

CHANGES REQUESTED (scope C: content tools, assets, UI, game runner, docs)

I found no code blocker in scope C, and PR #273 reads as correct. The verdict is CHANGES REQUESTED for one reason: the merge gate is not met yet. Once the join's CI is green on Linux and Windows, scope C can go to main, and the "should" items below can follow in later PRs. Do not start a fix round for scope C because of this verdict.

Reviewed at 02b11019. The branch has since moved to 7c189f43, which only adds a section to `docs/handover/2026-12-18/HANDOVER.md`. Read-only: no cargo, no edits.

**CI state**
- `gh run list --branch join/look-v2`: the run for 02b11019 (50456052248) was cancelled. The run for 7c189f43 (50456245789) is still running. So far lint, headless and the checksum compare are green; the workspace and game test jobs on Linux and Windows are not finished.
- PR #273 ran CI on Linux only, and all 9 checks passed (`gh pr checks 273`). Its new test `gpu::hud_draw_calls` and the tighter mottle bounds in `ui_screenshot` (3 and 4, measured on WARP only) have never run in Windows CI. The current join run is their first Windows run.

**PR #273 (one-draw UI), read in full** (atlas.rs, gpu.rs, draw.rs, minimap.rs, ui.rs, cursor.rs, ui.wgsl, hud.rs, sidebar_view.rs, the tests and docs)
- Partial upload is correct:
- When the atlas grows, the log is cleared and `grown_at` is set; the renderer remakes the texture, resets its revision to `u64::MAX`, and uploads the whole atlas.
- A revision that is too old or from the future also gets a whole upload.
- The offset and row pitch passed to `write_texture` match the CPU image.
- The vertex mode (`Uint8x4`) matches the shader's `vec4<u32>`.
- sRGB is handled the same as before: the sRGB view is used only on an sRGB target.
- Index merge: the panels' indices are shifted by the world layer's vertex count, as u32, so there is no overflow risk.
- The tiling guard cannot loop forever: the steps are at least range/160, and NaN or infinite sizes end the loop.
- The minimap slot keeps a one-texel copied edge, and the image is drawn only when its size matches.
- One faction's pictures fill about half of the 1024 x 1024 atlas (from the committed atlas dump), so the "never grows" claim holds in the game.
- Force fire goes through `cursor::order_for` into an `Order`, so it uses the normal command path.

**Generators**
- No HashMap, HashSet or `read_dir` order in `sf_model_gen`, `sf_fx_gen`, `sf_terrain_gen` or `sf_icon_gen`.
- `sf_terrain_gen` uses integers only. `sf_model_gen` uses only `sqrt` and `powi`, which give the same result on every platform.
- The painter's threads join their chunks in order, so output does not depend on thread count. `Instant` is used only for timing.
- Every generator has a test that the committed files equal a fresh run (fx.rs:413, terrain.rs:222, tufts.rs:220, the `pins::*` modules), and these run on both OSes.
- The build pictures depend on the GPU. They are checked by input hash, which is a documented decision (`docs/pipeline/hud_pictures.md`).

**Licences and clean-room**
- Every asset file new in the join has a row in `assets/LICENSES.md`.
- Barlow Condensed SemiBold: 166,692 bytes as stated, OFL 1.1, and its licence file is in the repo.
- The `*_concept.png` files are renders of this project's own models, not concept pictures.
- No EA, OpenRA, Relic or Company of Heroes material found. The CoH3 reference screenshots are only named in the notes, not committed.

**Findings, most severe first**

| # | Sev | Where | What is wrong | Failure scenario | Status |
|---|---|---|---|---|---|
| 1 | gate | CI, join head | The join's latest push is not green on Linux and Windows yet (run 50456245789 still running; 02b11019 cancelled). #273 has had no Windows run. | A WARP-only failure in `gpu::hud_draw_calls` or in the mottle bounds would reach main. | CONFIRMED |
| 2 | should | `docs/handover/2026-12-18/**` (12 files, e.g. `notes/resweep-268-fix1.md`, `resweep-269-fix1.md`, `fixplan-267-ui-skin.md`, `test-speed-design.md:12,298`, `HANDOVER.md:243`, `rebuild-and-destruction-plan.md:182`) | The repo is PUBLIC (`gh repo view`). These notes contain local paths with the Windows user name, Claude-Data session folder IDs, scratch paths, advice on antivirus (the antivirus) exclusions, and the names of private CoH3 reference screenshots. | All of this becomes part of main on a public repo. The user name is already in main's README, so the new exposure is the session IDs and the antivirus details. | CONFIRMED |
| 3 | should | `docs/screenshots/**`, `assets/set_v6/**` | Repo size. The tree grows by 292 MB. History grows by 3,245 blobs: 659 MB raw, 375 MB on disk. Of that, screenshots are 183 MB in the tree and 240 MB in history (largest folders: `wp11.11a-0` 31 MB, `11.11o` 23 MB, `wp11.17a` 22.5 MB, `wp11.11i` 16 MB). `set_v6` is 234 MB raw / 113 MB on disk in history. | Every clone of main pays this permanently. With the chosen merge commit, deleting files afterwards does not shrink history. Recommend JPG for future pictures. | CONFIRMED |
| 4 | should | `PLAN.md:199`, `PLAN.md:615`, `PLAN.md` §1.1 tree | Line 199 says WP0.14 is "Planned, no branch yet", but #274 is merged. Line 615 says WP11.17 is "PR open, not on the base", but #267, #269 and #273 are merged, and 11.17g is not listed. `sf_terrain_gen` is missing from the workspace tree. | Main's plan contradicts main's code. | CONFIRMED |
| 5 | should | `assets/set_v6/meridian_radar_basecolor.png`, `meridian_ore_silo_basecolor.png`; `assets/design/structures_v6.ron:697` (`side: 2048`) | Both structures have a 2 x 2 footprint but ship 2048 images (3.0 MB each). The owner decided "1024 for 2x2 and smaller". The fix is queued as X2 (VRAM ledger). | VRAM and repo spend that the owner's decision does not allow. | CONFIRMED |
| 6 | nit | `crates/sf_ui/src/lib.rs:20-27` | The crate doc still says "The minimap is the second texture" and that the world layer is "one more draw call". Both are false since #273. | Misleading documentation. | CONFIRMED |
| 7 | nit | `crates/sf_ui/src/atlas.rs:135` | The doc on the change log says a logged rectangle includes the margin; `write` logs it without the margin. | Harmless (the margin stays transparent); the doc is wrong. | CONFIRMED |
| 8 | nit | `crates/sf_ui/src/minimap.rs:598-613` | `reserve_minimap` takes a new slot for every larger image and never frees the old one. | Not reachable in the game (the bake size is fixed at 256). Another caller that bakes ever larger maps would leak atlas space. | CONFIRMED |
| 9 | nit | `crates/sf_ui/src/theme.rs:241` | The theme loader accepts `min_text_px` from 10 to 24, while the rule is a 12 px floor. The shipped value 12 is pinned by a test (`ui.rs:1336`). | Editing the RON to 10 still loads and gives 10 px text. | CONFIRMED |
| 10 | nit | `docs/rules/README.md` | New rule files are not in the index: ao_look, bloom_look, decal_look, dust, gear_data, haze_look, light_look, msaa, smoke_look, structures_v6. The new `docs/pipeline/*.md` files are not linked from any README either. | Docs are hard to find. | CONFIRMED |
| 11 | nit | `PLAN.md` §12.1 vs `CLAUDE.md` | They give different model and effort levels for reviewer and fix rounds. This is already known (WP0.107, handover §7). | Agents get conflicting instructions. | CONFIRMED |

**Not read, or only skimmed**
- `sf_model_gen` v6 internals: structure recipes, vehicle kit, props painter.
- `sf_fx_gen` and `sf_terrain_gen` algorithms (I checked only reproducibility and the pins).
- In `sf_game`: prop_view, prop_fx, prop_looks, gear_book, fx/dust, decal_feed, sandbox and roster in full; menu_view and sidebar_view outside the #273 diff.
- `theme.rs` and `skin.rs` beyond the text floor.
- Most handover notes. Docs/rules beyond ui_theme, sidebar, cursor, economy and structures_v6 (part).
- Of the screenshots I only looked at `wp11.17g/atlas_1024.png` and one `*_concept.png`.
- I did not check that every `set_v6` file is covered by a fresh-run pin.

Main files:
- <worktree>/crates\sf_ui\src\gpu.rs
- <worktree>/crates\sf_ui\src\atlas.rs
- <worktree>/crates\sf_ui\src\lib.rs
- <worktree>/PLAN.md
- <worktree>/docs\handover\2026-12-18\
