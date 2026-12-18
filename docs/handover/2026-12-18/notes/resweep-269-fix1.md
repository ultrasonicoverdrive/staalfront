# Re-sweep PR #269 (WP11.17h hud-pictures), head 7726e8f2

Read-only. Nothing built, nothing run with cargo. Read from git objects and `gh`.

## Verdict

**Yes, #269 may merge into `join/look-v2`**, on two conditions:

1. CI on 7726e8f2 ends green. At my last check 7 of 9 checks passed; `test (game)` and `test (workspace)` were still pending.
2. Decide the merge form first (section 8). 11.17g is stacked on this branch, so a squash is not free.

No blocking defect found. The open items below are for a later round or for 11.17i.

## 1. Fix-plan steps against the diff

| step | state | note |
|---|---|---|
| 1 merge | done | Merged `wp/11.17a-ui-skin` (d59e4e4e), which the join now holds. The `label_fits` condition moved into `draw_tile_under`. |
| 2 filter, `whole`, sizes | done | `area_weights` + `resample` are an exact integer box filter. `whole: ["heavy_gun_team"]`. Crop byte in the hash. Version 2. Sizes 60x44, 120x88, 240x176. No 192x144 file left. |
| 3 guards | done | `pngs` per size, `orphans`, `SOURCE_PIN`, `MEAN_TOL` 2. Gaps in section 4. |
| 4 wiring tests | done, one gap | Tests go through `Hud::draw_panels`, not `Hud::frame` or the runner. The 7 lines in `runner.rs` (3923-3929) that call `set_sidebar_pictures` are still unpinned. |
| 5 name in strip | done, thin proof | Section 6. |
| 6 pictures and docs | done | Full frames are JPG. Atlas rows pinned exactly (128, 256, 512; game 128 then 512). |
| 7 role glyph | done | 14 px at tile size, 9 infantry roles, glyphs pairwise different at tile size by test. |

| defect | state |
|---|---|
| D1 heavy gun team cropped | closed in code; the picture itself is still weak (section 7) |
| D2 point samples | closed; `a_fine_pattern_filters_to_its_mean` |
| D3 52x38 blur | handed to 11.17i; visible in the round-2 crop |
| D4 wiring untested | closed at HUD level; **open at runner level** |
| D5 no name | closed; docs lines corrected |
| D6 staleness gaps | (a) closed, (c) closed, (b) closed for one file only, (d) closed for 2 of 47 pictures |
| D7 green Veyran scout | handed to 11.13; still green on the sheet |
| D8 infantry look alike | closed by the glyph, with a look cost (section 7) |
| D9 repo growth | closed in the tree, not in history (section 8) |
| D10 doc numbers | closed |
| D11 fallback paths | closed |
| D12 orphans, other lanes | orphans closed; the lane rule is in `sidebar.md`; whether it is in the other briefs I could not check |

## 2. The two lowered floors

| floor | judgement | reason |
|---|---|---|
| Contrast 3.00 to 2.80 (harvester 2.90) | Acceptable for merge. Fix later. | The area filter is the right filter and it honestly darkens the top tenth. The item is also named in the strip. But the floor was moved to fit one picture and 3:1 is the usual floor for a UI graphic. Later: raise the harvester (per-role exposure in the recipe, or a slightly higher global exposure) and put the floor back at 3.00. |
| Infantry centring 1 px to 3 px | Acceptable, but the guard is weaker than it needs to be. | The placement code did not change; only the measure did. `without_glyph` clears the whole 14 px square, so figure pixels under it leave the box. Better measure, no tolerance change: take the box only over the rows above the glyph (rows 0 to 28 at tile size), or clear only the glyph's opaque pixels. Then the 1 px limit can return. |

## 3. `badge_back` alpha 220 to 240

Sound. The badge now lies over picture texels, not a flat tile colour. The test takes the brightest opaque texel of both factions' sets, which is the white glyph. The badge is top right and the glyph bottom left, so that is a worst case the badge never meets, but white domes on structures are nearly as bright. The pin in `sidebar_look.rs` and the comment in `sidebar.ron` moved with it. Fallback tiles only get a slightly darker badge. No doc names the old 220.

## 4. Staleness guards: what still slips through

| gap | effect |
|---|---|
| The source pin hashes only `tools/sf_icon_gen/src/pictures.rs`. | A change in `sf_render` (shaders, glb loader, lighting, `encode_png`) changes what would be drawn and trips nothing but the mean guard. |
| The mean guard draws 2 of 47 pictures (a Meridian tank, a Veyran infantry). | No structure and no set_v6 textured model is covered. A change local to one model class passes. |
| The mean is over all opaque pixels. | A local change (a stripe, a team area) under 2 levels of mean passes. Changes that cancel pass. |
| 11.17i moves the filter into `sf_data::pictures` (decision D3). | The moved code then lies outside the pin. 11.17i must extend the pin to the new file. |
| Any comment edit in `pictures.rs` trips the pin. | Noise, by design; the message says what to do. |
| PNG and its hash edited together by hand. | Not detectable without a render. Accept. |
| Bytes differ per adapter. | A regenerate on another machine or OS rewrites all 141 files (about 2.4 MB of new blobs each time). Regenerate only on WARP, or only the stems that changed. |
| `orphans` returns nothing if the folder cannot be read. | Harmless: the missing files are flagged elsewhere. |
| The contact sheets in `docs/` are not guarded. | They can go stale silently. |

CRLF: `.gitattributes` forces `eol=lf` for `.rs` and `.ron` and marks `.png` and `.glb` binary, so Windows and Linux hash the same bytes. The `replace("\r\n", "\n")` is a second safety. Sound.

Not verified: the "0 on three adapters" measurement and the mutation table are the builder's claims.

## 5. The role glyph and the corner

| what is drawn | where | collides today | collides in 11.17i |
|---|---|---|---|
| Price | strip under the well | no | no |
| Progress bar | bottom edge of the tile, under the strip | no | **yes**: the deck puts the 5 px bar on the well's lower edge. It covers about the lower 4 of the glyph's 14 rows while an item builds. |
| Loop sign | top left of the well | no; at scale 0.75 the gap between sign and glyph is a few px (arithmetic) | no at 60x44 |
| Count badge | top right | no | no |
| Key slot | n/a today | n/a | bottom right, no |
| Chosen ring, hover | tile edge, whole tile | no | no |

Other points. Today the picture is 52x38 centred in a 114 px wide well, so the glyph sits in the middle left of the well, not in its corner, and is about 12 px and blurred. At scale 0.75 it is about 9 px. 11.17i's 1:1 draw fixes the place and the blur at scale 1.

## 6. The name in the strip

| case | behaviour (from the code) | proof |
|---|---|---|
| Scale 1, 1600x900, Meridian structures, idle | price left, name right, apart, none over the well | `every_pictured_tile_names_its_item` |
| All offered scales, all tabs, count, waiting and building items, Meridian | no two texts meet, none leaves the column | `no_two_texts_meet...` with `pictured = true` |
| Scale 0.75 | room right of a 4-digit price is about 38 px (arithmetic). 3 and 4 letter labels fit; 5 and 6 letter labels (DECOY, REPAIR, HTANK) are cut to one or two letters plus "...". | **No test asserts that a name is shown or how much of it.** |
| State words, percent, "no credits" | they take the place of the name; if they do not fit beside the price, nothing is drawn | #267's rule, unchanged |
| Long names | labels are at most 6 letters (`unit_defs.ron`) | data |
| Veyran | not run in either text test | none |

Forward risk for 11.17i: the deck tile is 60 px wide (52 compact). Room right of a 4-digit price is then about 23 px. Almost no label fits. 11.17i must decide: no name on deck tiles (tooltips in 11.17j), or the name elsewhere. Hand arithmetic, not measured.

The labels themselves (PWR, REF, RDR, TWR) are codes, not names. That is #267 data, not this PR.

## 7. The three weakest things in the pictures

1. **Heavy gun team (Veyran).** Shown whole, it is a small dark shape behind a plate with a shadow blob. The gun does not read. It is the least clear picture on either sheet.
2. **The glyph discs.** A flat white disc is the brightest thing in every infantry picture and covers the hand and weapon stock at the lower left. Rifleman (ring) and scout (ring with a mark) are close at 1:1. A smaller or toned-down disc would serve better.
3. **Meridian structures at tile size in the column.** Refinery, radar and vehicle factory are grey-beige mush at 52x38 through the linear sampler in a 114 px wide dark well; most of each well is empty. Decoy, advanced defences and tower share one round silhouette. 11.17i's exact-size draw helps the blur, not the likeness.

Also seen: the three Meridian riflemen types share one pose and the rifle reads as a wooden stick; the Veyran scout is still green (D7); the round-2 crop cuts the first digit of the left prices.

## 8. Repo growth

| measure | raw bytes | packed (as stored now) |
|---|---|---|
| All new blobs on the branch beyond the join | 13,797,770 | 10,128,020 |
| Blobs in the final tree that the join lacks | 5,420,494 | 4,060,288 |
| A squash would save | about 8.4 MB | about 6.1 MB |

Final tree: pictures 2,449,410 B with the two RON files (the 240x176 master is 1,647,378); screenshots of this WP 1,231,979 B. The loss is round 1: all 141 old pictures including the 192x144 size, and two full-frame PNGs of 3.8 MB.

The join takes PRs as true merge commits (370f1be6 has two parents). A squash here breaks that pattern, and 11.17g is stacked on this branch: after a squash g still carries the old commits and blobs, so the saving is only real if g is rebased onto the squash before it merges. If that is not worth the handling, merge as is and accept the 6 MB.

## 9. CI and mergeability

- `gh pr view`: `MERGEABLE`, state `UNSTABLE` only because checks are running.
- `git merge-tree` of the join (370f1be6) and the head gives a tree with no conflict. The merge base is d59e4e4e, so the PR diff is now this WP's only (181 files, +3875 -45).
- Checks on 7726e8f2 at last look: lint, both headless, checksum compare, headless-save-economy, headless-save-game, headless-rest pass. `test (game)` and `test (workspace)` pending. No failing test so far.
- The builder's local run had 4 failures in `runner::quick_save_tests` and `last_match_tests` under load, green when run alone. Not verified by me. Watch them in `test (game)`.

## 10. Determinism and clean-room

- No file under `crates/sf_sim` or `crates/sf_bridge` in the diff.
- The filter, the hashes and the guards are integer only. Floats exist in the generator's camera and light setup and in tests; that is tool code, outside the sim.
- No `HashMap` in the three picture modules.
- Sources are the project's own models and its own generated strategic icons; `LICENSES.md` has both rows. Nothing from another game. I consulted no EA or OpenRA source.

## For a later round

- Pin the runner call (`set_sidebar_pictures` in `runner.rs`).
- Centring measure above the glyph rows, limit back to 1 px.
- Harvester contrast up, floor back to 3.00.
- Mean-colour guard on one structure too (a set_v6 model).
- A test that a name is shown at scale 0.75, and a Veyran run of the text tests.
- Heavy gun team picture: own yaw or a closer frame.
- Glyph disc smaller or dimmer.

## For 11.17i

- The bar on the well's lower edge covers part of the glyph.
- The strip of a 60 px tile has no room for the name.
- Extend the source pin when the filter moves to `sf_data::pictures`.

## Points for the final review

1. Final state of `test (game)` and `test (workspace)`.
2. Read `the_hud_draws_the_pictures_it_was_given`: it proves `draw_panels`, not the runner.
3. Look at `heavy_gun_team_veyran` and three Meridian structures at 1:1.
4. Check antennas and masts after the filter change (they survive on the sheets as faint lines; judge at 1:1).
5. Dark fringes of straight-alpha sprites at scales 0.75 and 2: not checked by me.
6. Whether `pick_tests.py` selects `sf_asset_check` and `sf_data` when only a model or `light_look.ron` changes: still not verified.
7. The builder's mutation table and adapter measurements: not verified.

Files read: `C:\Users\Tijmen!\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\side-session-notes\local_1582f71c-8e68-4dbe-a70d-461593c0c636\fixplan-269-hud-pictures.md`, `C:\Users\Tijmen!\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\side-session-notes\local_1582f71c-8e68-4dbe-a70d-461593c0c636\buildplan-11.17g-i.md`. Pictures viewed from copies in `C:\Users\Tijmen!\AppData\Local\Temp\claude\s\217019419651\scratchpad\` (`pictures_meridian.png`, `pictures_veyran.png`, `sidebar_round2_t00001_column_x2.png`).
