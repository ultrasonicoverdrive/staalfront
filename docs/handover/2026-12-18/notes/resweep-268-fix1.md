# Re-sweep PR #268 (WP11.12r) after fix round 1 + r2, head 062b9729

Read-only. Nothing built, no cargo. Numbers marked (m) are my own numpy measurements on the committed PNGs in the builder's worktree (clean, at 062b9729).

## Verdict

**Yes, #268 may merge into `join/look-v2`**, on one condition: the last pending CI job, `test (ubuntu-latest, game)`, ends green on 062b9729. No code change is needed first.

- Every fix-plan step is done or was changed with a stated reason.
- I found no concrete defect to send back to the builder.
- The PR is MERGEABLE, the join is still da9b4450 (= merge base), and no `wp/11.12s*` or `wp/11.11j*` branch exists on origin.

## CI

| Run | Commit | State |
|---|---|---|
| 50324161975 | b186467f (r1 fixes + sheet) | all green |
| 50339433264 | 062b9729 (head, r2) | 8 of 9 green, including `test (ubuntu-latest, workspace)`; `game` still running at my last check |
| 50320330460 | dfc58dca | cancelled (superseded) |

- No failing tests.
- The workspace job is the Linux byte proof (`committed_files_match_the_generator`, `committed_tuft_files_match_the_generator`, pins). It has now passed for the splat tiles and the tuft atlas.
- The `game` job does not touch these crates.

## The seven weak spots

| # | Weak spot | Judgement | Action |
|---|---|---|---|
| 1 | Stone 128 px luma std exactly at 14.0 | Real value 14.03 (m) against a floor of 14.0. It cannot flake, because the output is byte-pinned. The cost is that any later stone tweak trips it. Mutation M1a lands at 13.7, so the test separates by only 0.3. Mud's block std has the same thin margin: 1.14 against 1.2. | Keep. Do not loosen. Final review. |
| 2 | M3 passes; is the plate shade pinned? | Yes. `no_tile_sized_blotch` (limit 1.20) reads 0.96 for earth (m) and the builder's M3c (shade back to r1) gives 1.71. The shade is the `/ 2` in `layers.rs` `cracked`, a code literal, not in the RON. `patch_pct` 10 is pinned only as a config literal, not by a look test; that is honest since it was not the cause. | Fine. Later: move the shade factor to the RON (§5 presentation data). |
| 3 | M6 passes | Correct behaviour: dry grass is grass-coloured. After the orchestrator decision the test is not a j1 rule. `far_means_are_pinned` and the layer-mean test already catch tile colour drift, so its only extra value is printing the two distances and catching a brown or grey share (M6b). | Keep as written. Drop or replace when j1's per-map bound exists. |
| 4 | Bleed test allows 200, not 140 | Harmless. The fill is one constant colour per cell (the opaque mean), so the number only measures how far a blade colour sits from its cell mean. The "max channel >= 24" check is what catches black. The fill is weaker than the decal atlas's in one way: in `mixed`, green blades get a slightly tan fringe. Edge texels keep their own colour (straight alpha), so the fringe is under one texel. | Accept. Optional later: fill by nearest opaque colour. |
| 5 | Sheets not pinned, not in `--check` | Acceptable for docs pictures. They can go stale silently after a regen. | Later: let `--check --preview <dir>` compare them. Not blocking. |
| 6 | Mud gloss invisible on sheets | True; the lit panel is diffuse only. Roughness is tested (27 % water at the low end, bimodal). The gloss can only be judged in j1 with its BRDF. The puddles do read on the colour panel. | Goes to j1's screenshots. |
| 7 | Dry tufts as separate dots in the far view | It is the sheet, not the atlas, mips or alpha. See below. | j2 brief. |

### Weak spot 7 in detail

Causes, in order of weight:

1. **Variant choice on the sheet.** The sheet picks any of the 8 cells at random on a `grass_green` ground. Dry and mixed cards (3 of 8) are tan, about (120, 110, 54), on a ground of (75, 91, 25). Green cards vanish into the ground, as they should.
2. **Scale.** At 32 px/m a 0.5 x 0.4 m card is 16 x 12 px, which is mip level 4. No blade can resolve; each card is a soft blob in the cell's mean colour.
3. **Density and no fade.** The sheet places about 4.4 cards per m² at full strength at both zooms. j2's planned default is `per_m2` 1.2 with a zoom fade.

What it is not:

- **Alpha handling.** The sheet resamples with premultiplied area averaging (`preview.rs` `resample`), which is correct.
- **Mip coverage.** Coverage at alpha 128 through plain box mips holds for every grass cell (m, whole 256 cell):

| Level | 0 | 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|---|
| Lowest grass cell, % | 21.5 | 20.5 | 19.5 | 18.4 | 20.3 | 18.8 |

The test pins only level 3 (32 texels per cell, about 64 px/m). The game's start zoom reads level 4 to 5. The numbers there are fine, but they are unpinned.

What j2 must do so tufts fade with distance:

- Choose the cell by `kind` from the ground under the root: `Dry` only where the dry layer leads, `mixed` at the transition, `Grass` on green, `Stones` anywhere sparse.
- Between `full_until` and `far_at`, thin by a per-instance hash threshold and shrink the height to zero. With A2C, alpha may also be multiplied by the fade. With MSAA 1 (hard cut at 128), only thinning and shrinking work.
- Pull the card colour toward the ground's `far_mean` as it fades, so the last step is not a tint pop.
- Build colour mips alpha-weighted (premultiply, average in linear light, divide back), so the fill colour never weighs in.
- Keep the coverage rescale per level as a guard; this atlas does not need it today.
- Zero instances past `far_at`.

## Fix-plan steps against the diff

| Step | State | Note |
|---|---|---|
| 0 Merge the join | Done | dfc58dca; both tier rows kept. |
| 1 Stone | Done | Three pebble layers, `tints` in the RON, contact ring, clipped domes, relief 25, grain 3, two large-stone sizes at jitter 90. Stone std 14.03 / 9.64 at 128 / 64 (m). |
| 2 Mud | Done, changed | Rut gone. 36 puddles (every 0.7 m cell) instead of about 12; the reason (block std) is given. |
| 3 Blotch | Done, changed | Patch 10 % / 500 mm as planned, plus the plate shade halved (the real cause). Block std (m): earth 0.96, mud 1.14, stone 0.72, grass 0.56 to 0.60. |
| 4 Exact seam test | Done | See next section. |
| 5 Track tests | Done | Config check, two tests, `bars: 15` and `bars: 64` rejected. fx pins unchanged. |
| 6 Linear-light mix, itemised fx bound | Done | `light.rs` table, `far_mean`, `check_mix_pct`, three named fx bounds. |
| 7 Conventions, sheets | Done, one item skipped | The optional specular term was skipped (the plan's own cut line). The README covers decode, the G direction trap, the mip chain, far colour, the decal formula and the repeat fix. |
| Orchestrator decision | Followed | 84/10/3/2/1 kept as a check value, named so in the manifest, README and `docs/rules/terrain.md`. |
| r2.1 to r2.4 | Done | One deviation: `sway_top_pct` (0 or 100) instead of `sway_top` 0..1, to keep the lib integer. |

## Does the exact seam test cover every noise source?

Yes for every continuous field.

- All four layer kinds reach noise only through `Grid::fbm`, `Grid::voronoi` and `Grid::grain`, and one `hash` in `clump` keyed on a wrapped cell id. The test compares the whole `layers::sample` at x + side and y + side on 304 probes, for all five layers. The lattice coordinate shifts by exactly a whole number of cells, so equality is exact.
- Outside `sample`, `tile.rs` has three further steps:
- The colour grain `texel_hash(seed ^ 0xABCD, x, y)` is white noise per texel, so it has no continuity to break.
- `grade` is one global scale.
- The wrapped Sobel has its own test.
- Not covered, and not a seam matter: the Voronoi search looks at 3 x 3 cells with jitter 85 to 90 %. At that jitter the true nearest point can in rare cases sit two cells away, which gives a small step along a lattice cell line anywhere in the tile. I did not measure whether it occurs. Final review.

## `Grid::grain` and the byte claim

Confirmed.

- `grain` is `texel_hash(seed, x % side, y % side)`. `pattern` only calls it with x, y below the side, so it is identical there.
- Proof in the diff: no grass file changed, the 8 grass pin rows are untouched, and `earth_cracked_nr.png` is unchanged although `cracked` now calls `g.grain`.

## New `pub` items in `sf_fx_gen`

- `decals::track_ridge`, `sobel_normal`, `normal_texel` (new, extracted from `build_normal_atlas` with the same arithmetic) and `relief_of` (documented "for tests").
- Used only by `tests/fx.rs`; nothing in `crates/` references them.
- No fx pin moved.
- For 11.12s the collision surface is small: `decals.rs`, one check in `config.rs`, and `gpu_byte_cost_is_modest`, where s now adds its own named term. Start s from the join after this merge.

## Manifest fields against j1 and j2

| Field | Verdict |
|---|---|
| `far_mean` | Matches j1's "past `detail_until_m` the picture is the tile mean". It is the linear-light mean written as sRGB, 1 to 3 above `mean`, and pinned. |
| `check_mix_pct` | The rename from `mix_pct` breaks nothing: no engine reader of `splat_manifest.ron` exists yet. j1 must not read it; the README says so. |
| `sway_top_pct` | j2 divides by 100 before writing `COLOR_0` alpha; the README says so. |
| `root_v` | It is the last texel row of the rect. The card's bottom UV edge should be `rect.y + rect.h` (row + 1). The README is one texel vague here; tell j2. |
| `kind` | `mixed` is `Grass`. j2 cannot tell it from green by kind alone, only by name. This matters for the variant choice above. |

`deny_unknown_fields` sits on the generator's own structs only; j1 and j2 write their own readers.

## Alpha in `tufts.png`

- Straight alpha. The README (bold), the manifest header and the code (`Canvas::paint`, straight "over") all say so.
- The README wording "alpha is 0 or 255 with a soft edge" undersells the soft part: 71.9 % of texels are 0, 15.5 % are 255 and 12.6 % are partial (m). About 45 % of the covered texels are partial. That suits A2C; under a hard cut the blades lose about half a texel per side. One README sentence, later.

## Repo growth

| Measure | Bytes |
|---|---|
| New or changed blobs in the tree against the join | 13.70 MB |
| All new blobs in the branch history (merge without squash) | 21.75 MB, of which 17.85 MB PNG |
| Of the tree: splat tiles | about 6.30 MB |
| Of the tree: contact sheets | about 5.59 MB |
| Of the tree: tuft atlas | 0.27 MB |
| Of the tree: rut normal | 0.21 MB |

A squash merge saves about 8 MB of superseded r1 PNGs.

## Clean-room and determinism

- Clean-room: no mention of other games in `tools/sf_terrain_gen` or the two asset folders. Everything is generated from integer noise, curves and ellipses, and the LICENSES rows for `terrain/tufts/*` and the sheets are present. I consulted no EA or OpenRA source.
- Determinism: no `f32`, `f64`, `HashMap`, sort or clock in the lib. `Instant` is only in `main.rs`. The light table is integer literals; blades are drawn in index order.
- `sf_sim` is untouched.

## For a later round (not blocking)

1. Move the plate shade factor and the pebble and puddle literals still in `layers.rs` to the RON.
2. Pin tuft coverage at levels 4 and 5, the levels the start zoom reads.
3. README: the partial-alpha share, and the `root_v` + 1 rule for the card's bottom edge.
4. Sheets under `--check --preview`.
5. Add a specular term to the sheet, or judge mud in j1.
6. Tuft fill by nearest opaque colour.
7. The all-layers mix swatch still shows the arithmetic mix.
8. PLAN.md still has no 11.12r row (orchestrator).

## For the final review

1. Look at 32 px/m on `before_after_fix1.png`:
 - Stone now reads as gravel, but the cool-grey tint reads bluish and the three tints give a slight confetti look.
 - Mud's 36 puddles sit in a visibly regular grid.
 - Earth's plaid is gone.
2. The thin margins: stone 14.03 against 14.0, mud block std 1.14 against 1.2.
3. The possible Voronoi step from the 3 x 3 search at jitter 85 to 90 %.
4. The mix test's standing after j1.
5. The j2 brief items from weak spot 7 and the `mixed` kind.

## Not verified

- Nothing was compiled or run by me. The builder's mutation results (M1a to M10, r2's four) are taken from the PR body.
- The `game` CI job had not finished.
- I did not read the 11.11g cutout shaders or `BaseTexture::mip_chain`, so whether the engine's sRGB mip chain weights colour by alpha is unknown.
- Camera px/m at the start zoom was not checked against the camera code.

## Paths

- Fix plan: `C:\Users\Tijmen!\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\side-session-notes\local_1582f71c-8e68-4dbe-a70d-461593c0c636\fixplan-268-terrain-tiles.md`
- Sheets viewed: `C:\Users\Tijmen!\staalfront\.claude\worktrees\agent-ae7b5f583c1c50cdf\docs\screenshots\wp11.12r\tufts_cards_sheet.png` and `before_after_fix1.png` in the same folder
- Measurement script (scratch, outside the repo): `C:\Users\Tijmen!\AppData\Local\Temp\claude\s\217019419651\scratchpad\m.py`
