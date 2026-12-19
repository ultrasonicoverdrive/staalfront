# Fix plan PR #269 (WP11.17h hud-pictures)

Commit 530ecf2b, base `join/look-v2` (da9b4450). Read-only check by `onderzoeker` (Fable low) on 18-12-2026; written down by the orchestrator from its report. Nothing was built or run by the checker.

Verdict: sound to build on. Loader, input hash, three-pass draw and fallback are right. Nothing in `sf_sim`, no outside assets.

## 1. Defects

Line numbers are at 530ecf2b.

| id | sev | what | evidence | fix |
|---|---|---|---|---|
| D1 | medium | `heavy_gun_team_veyran` is cropped as infantry; the gun is cut off. | `assets/config/unit_defs.ron:440`; `tools/sf_icon_gen/src/pictures.rs:547` (every Infantry role gets `infantry_top_pct` 58). `shipped_pictures` only asks "ends on the lower edge". | Recipe field `whole: ["heavy_gun_team"]`. Step 2. |
| D2 | medium | The downscale takes 4x4 point samples per output pixel, not an area filter. At 60x44 about 16 of 200 source texels are read. Aliasing on structures. | `tools/sf_icon_gen/src/pictures.rs:287-332` (`SUB = 4`). | Integer area average. Step 2. |
| D3 | medium | The game draws 60x44 at 52x38 through a linear sampler without mips: blur. Above UI scale 1 the 60x44 is upscaled. | `crates/sf_ui/src/gpu.rs:174-175`; `sidebar_pictures.rs` `picture_rect`. | Goes to 11.17i (see Decisions). |
| D4 | medium | The runner-to-HUD wiring has no test. Deleting `runner.rs:3923-3929` or passing `None` in `Hud::frame` fails nothing. | `hud.rs:705`; `gpu::sidebar_screenshot` draws `frame` without pictures. | Step 4. |
| D5 | medium | With a picture, no text names the item. Removed on purpose; tooltips are 11.17j. `docs/rules/sidebar.md:139` and `:272` still say the name is shown. | `sidebar_view.rs:444-449`. | Step 5. |
| D6 | medium | Staleness gaps: (a) PNG bytes not tied to the manifest; (b) generator code changes need a manual `version` bump; (c) role category drives the crop but is not hashed; (d) `gpu_pictures` compares only the alpha box. | `crates/sf_data/src/pictures.rs:379`, `:444`; `tools/sf_icon_gen/src/main.rs` `write_pictures`; `tests/gpu_pictures.rs`. | Step 3. |
| D7 | low | Veyran scout is green: `set_v3/veyran_scout.glb` carries an olive `camo` material. Model data. | GLB materials: `veyran_char, veyran_slate, team, camo, skin, leather`. | Infantry lane 11.13. |
| D8 | low | Rifleman, scout and engineer look alike at tile size. | Contact sheets. | Step 7. |
| D9 | low | Repo growth 6,187,809 B: pictures 1,858,508, screenshots 4,329,301 (two full frames 3,839,316). | — | Step 6. |
| D10 | low | Doc numbers stale (2.0 MiB against 1.77 MiB measured; atlas rows assume width 512). Atlas pin only asserts `height <= 1024`. | `sidebar_pictures/tests.rs:79-119`; `docs/pipeline/hud_pictures.md`. | Step 6. |
| D11 | low | Mixed fallback (one role without a sprite) and the load-failure path are untested. | `sidebar_view.rs:379-430`; `hud.rs:227-255`. | Step 4. |
| D12 | low | Any edit of the `day` preset, `recipe.ron` or a model makes pictures stale and turns `the_committed_pictures_are_fresh` red in other lanes. Orphan PNGs are not flagged. | `stale_pictures`. | Step 3 flags orphans; rule goes into other lanes' briefs. |

Confirmed fine: click rects unchanged; fallback tile is the old code moved; 1 px pad per sprite; two batches in all, pinned; disk read once per faction. The two-figure picture is `demolition_team_veyran` and its crop is right.

## 2. Guards for the input hash (D6)

- PNG hash (FNV-1a of file bytes) per size in `pictures.ron`; `stale_pictures` compares.
- Generator source pin: a test in `sf_icon_gen` holds `(version, fnv of src/pictures.rs, CRLF normalised)`.
- Mean-colour guard in `gpu_pictures`: mean per channel over opaque pixels within a tolerance of the committed file. The tolerance must be measured on lavapipe, not guessed.
- The crop percent used goes into the hashed parts.

## 3. Merge against #267

Order: #267 fix round first, then this branch merges the join.

| file | expected |
|---|---|
| `docs/progress.md` | conflict; keep both blocks |
| `crates/sf_game/src/sidebar_view.rs` | conflict after the #267 fix round: it edits the label block in `draw_tile`; h moved that block to `draw_tile_under` (:444-461). Re-apply the rule there. |
| `crates/sf_ui/src/ui.rs`, `hud.rs`, `assets/LICENSES.md` | clean |
| `crates/sf_ui/src/atlas.rs` (WIDTH 1024) | no text conflict; atlas rows in h's test and docs change |
| `sidebar_pictures/tests.rs` | the quad count assumes one quad per label character; update if the fix round changes label text |

Run the #267 fix round's new sidebar tests through `frame_with_pictures` as well.

## 4. Fix build plan

| step | h | what | files | test that pins it |
|---|---|---|---|---|
| 1 | 0.5 | Merge the join that holds the #267 fix round. Resolve section 3. | as listed | picker run; `the_sidebar_draws_the_pictures_instead_of_the_coloured_tiles` |
| 2 | 1.5 | Area filter in `resample`. Recipe field `whole` with `heavy_gun_team`. Crop percent into the hash. `version: 2`. Sizes become 60x44, 120x88 and a 240x176 master; drop 192x144. Regenerate all and the sheets. | `tools/sf_icon_gen/src/pictures.rs`, `crates/sf_data/src/pictures.rs`, `recipe.ron`, `assets/ui/pictures/*` | new `a_fine_pattern_filters_to_its_mean` (fails with point samples); new `a_role_listed_whole_is_not_cropped`; hash test extended with the crop |
| 3 | 1.5 | PNG hashes per size in the manifest; orphan files flagged; generator source pin; mean-colour guard. | `sf_data/src/pictures.rs`, `sf_icon_gen/src/pictures.rs`, `main.rs`, `tests/gpu_pictures.rs`, `pictures.ron` | `a_changed_png_is_found`, `an_orphan_file_is_found`, `the_generator_source_matches_the_recipe_version`. Mutations: flip one PNG byte; edit `resample` without a bump. |
| 4 | 1.0 | Wiring tests: `Hud::frame` after `set_sidebar_pictures` draws 2 sprite quads per shown item; a wrong asset root keeps the tiles and reports once; a set without one role draws that tile coloured with its label. One `gpu::sidebar_screenshot` case with pictures. | `hud.rs` tests, `sidebar_pictures/tests.rs`, `tests/gpu/sidebar_screenshot.rs` | the tests. Mutations: `pictures = None` in `Hud::frame`; early return in the fallback branch. |
| 5 | 0.5 | The short label right-aligned in the strip while the tile is idle. Correct `sidebar.md:139` and `:272`. | `sidebar_view.rs`, `docs/rules/sidebar.md` | `every_pictured_tile_names_its_item`; `no_two_texts_meet...` through `frame_with_pictures` |
| 6 | 0.75 | Full-frame screenshots to JPG; new sheets and crops; doc numbers; atlas test asserts measured rows exactly. | `docs/screenshots/wp11.17h/`, `docs/pipeline/hud_pictures.md`, `sidebar_pictures/tests.rs`, `LICENSES.md` | `the_atlas_room_of_the_pictures_is_pinned` with exact rows |
| 7 | 0.75 | Bake the role's strategic icon (`icon` in `unit_defs.ron`) into the bottom-left corner of infantry pictures, in the generator. First check that every infantry role has distinct icon art; say so if not. | `sf_icon_gen/src/pictures.rs`, `recipe.ron` | `an_infantry_picture_carries_its_role_glyph` |

Total: 6.5 h.

## 5. Decisions by the orchestrator (18-12-2026)

- D5: show the short label (step 5).
- Step 7 is in.
- D3 goes to 11.17i: the loader box-filters on the CPU from the 240x176 master to the exact physical well size and draws 1:1 on whole pixels, with the same integer filter as the generator (move it to `sf_data::pictures`). Reload on a scale change.
- D7 goes to the infantry lane 11.13.
- D12 goes into the briefs of the structures and look lanes.

## 6. Points for the final review

1. CI: `test (game)` and `test (workspace)` were pending at check time.
2. After step 2, look at `heavy_gun_team_veyran` and three structures at 1:1.
3. The matting rule (`pictures.rs:244`) drops every partly covered edge pixel; check that antennas and masts survive the filter change.
4. Straight-alpha sprites through a linear sampler: look for dark fringes at UI scales 0.75 and 2.
5. Not verified: whether `pick_tests.py` selects `sf_asset_check` and `sf_data` when only `assets/set_v*` or `light_look.ron` changes.
6. Not verified by the checker: any test run, the builder's mutation table, the adapter measurements.
