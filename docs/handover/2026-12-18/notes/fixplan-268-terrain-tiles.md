# PR #268 (WP11.12r r1) outcome check + fix build plan (with r2 tufts)

onderzoeker, Fable low, 18-12-2026. Read-only: `git show/diff`, `gh`, the PNGs measured with a scratch numpy
script (nothing built, no cargo). Branch `origin/wp/11.12r-terrain-tiles` 33dc5237, merge-base b07b36fa, join
now da9b4450. Numbers below marked (m) are my own measurements on the committed PNGs.

## A. Verdict

r1 is sound to build on: integer-only generator, real tests, honest gaps. It is not mergeable as is:
1. **No CI has ever run on it.** `gh pr checks 268` = "no checks reported"; the PR is `CONFLICTING` with the
   join, so GitHub made no merge commit and started no workflow. The byte-equal claim has Windows evidence only.
2. **Look**: stone and mud do not read as their material at game scale (section C).
3. Test gaps: low-amplitude seams, the two track mutations, the mix measured in the wrong light space.

## B. Findings with evidence

| # | Topic | Finding | Evidence |
|---|---|---|---|
| 1 | Merge | One conflict: `scripts/test-tiers.tsv` (both sides append after `sf_fx_gen fx`). Cargo.lock, LICENSES.md, progress.md auto-merge | `git merge-tree --write-tree` join x branch |
| 2 | CI | PR CI is ubuntu only; windows runs on push to `join/**` (ci.yml:5, :30, :87). The workspace job runs `cargo test --workspace`, so `committed_files_match_the_generator`, `outputs_are_pinned_by_length_and_fnv` (png + raw rgba) and the fx twins regenerate and compare on Linux. That is the cross-platform proof; it has not run yet | ci.yml; tests/terrain.rs |
| 3 | Determinism | No `f32/f64/powf/sin/cos/sort/thread/HashMap` in either lib (grep clean; `Instant` only in the two `main.rs`). Directions are a Q12 table (layers.rs DIRS), roots are `isqrt`. PNG bytes hang on the `png` crate + its pure-Rust deflate (Cargo.lock); the `.rgba` pins guard the pixels apart from the encoder. `*.png binary` in .gitattributes | grep; .gitattributes |
| 4 | Seam rule | Fails only if edge > 1.25 x mean + 0.1 **and** edge > roughest inside line (a 1-in-512 rank test per channel and axis). A hard seam cannot pass: joining unrelated lines is caught on 11-14 of 14 channel-axes in every tile, a 3-texel skip on 10-14 (m). A **soft seam can pass**, and would pass the plan's plain 1.25 rule too: a coherent tone step of 4/255 along the whole edge is caught on 0 of 3 colour channels in all five tiles; 8/255 is mostly caught (m). That is the "only the slow patch noise lost its wrap" bug (patch_pct 15-25 %). The loosening itself is honest: 4 channel-axes of earth, 1 of mud and 3 of stone exceed plain 1.25 on correct tiles (m) | tiles_cleanly, terrain.rs |
| 5 | Mix | The plan's 45/25/15/5/10 is unreachable: with the plan means the mix is 26.6 from grass; with every mean anywhere inside the plan tolerances the best is 17.6 (m). The real binder is not the 12 rule but **ore level 0 (102,60,68), which is only 51.9 from the grass colour itself**; any brown or grey moves toward it. 84 % is more cautious than needed: 75/15/4/3/3 gives 8.1 / 51.7 in the test's own arithmetic (m); green may go down to about 61 % if the rest is dry grass + mud (m). But see 6 |  |
| 6 | Mix, light space | The test mixes the arithmetic sRGB means. The engine averages mips and blends in linear light (`texture.rs` downsample). Linear-light far colour per tile is +1.1 to +4.6 RGB brighter (stone 4.6, earth 3.5) (m); the shipped mix in linear light is (79.8, 91.6, 31.8): **9.1 from grass, 52.9 from ore 0**, not 7.0 / 54.7. Still passes; 75/15/4/3/3 would not (about 49.8). So the real room is about 78-80 % green |  |
| 7 | Mix for j1 | `mix_pct` is not an engine input. j1 sets the shares per map (slope, patch noise, wear; baked mask P1). The rule as written binds j1 to "at most about 20 % of a grass cell's area is not green grass, map average", which is less variety than look-v2 wants. Options for the orchestrator (not this PR): (a) keep it as a bound j1's mask test checks per map; (b) apply the rule to green + dry only and let earth/mud/stone be accents the minimap ignores; (c) move ore level 0's minimap colour away from grass. Until decided: keep 84/10/3/2/1, call it a check value |  |
| 8 | Normal convention, splat | `_nr`: R = world +X (columns right), G = world +Z (rows down, v rising), `128 + 127 n`, z rebuilt = world up (Y). With UV = world XZ / tile no tangent frame is needed: `n_world = (R', z, G')`. Matches engine-upgrades j1 text. **Trap:** the model detail image (11.11h) has G = up in the picture (v falling) and decodes `v/255*2-1` (`detail.rs:6-12`, scene.wgsl:111-147). If j1 runs `_nr` through `detail_normal()` the Z slope flips. README states the axes but not this difference | tile.rs build/encode; README |
| 9 | Normal convention, decals | `ground_decals_nrm.png`: R = +u (across the strip), G = +v (along, rows down), B = 255, A = colour alpha. decal.wgsl maps u = across `(-s, c)`, v = along `(c, s)` (decal.wgsl:171-176, 202-206), so j3 needs `n.xz = R'*(-s,c) + G'*(c,s)`. Same sign rule as the splat tiles, opposite G to 11.11h. sf_render's manifest reader has no `deny_unknown_fields` (decal/atlas.rs:90-99), so `normal_file` breaks nothing; a test pins that (`an_older_manifest_reader_still_parses_the_manifest`) |  |
| 10 | Photo tile mode | Untouched (no file of `tools/terrain`, `terrain_photo.rs`, `terrain_photo.ron` in the diff). Its repeat fix (two offset samples + mean correction, terrain.wgsl:207-240) is what j1 should reuse for the 4 m repeat; the generator cannot remove a repeat |  |
| 11 | Mips, colour | Mean holds down the chain in linear light (drift only level 0 -> 1-3, then stable) (m). Manifest `mean` is the sRGB arithmetic mean, so j1's "past detail_until_m the picture is the tile mean" will be off by up to 4.6 unless the manifest carries the linear-light mean |  |
| 12 | Mips, normals | Averaged normals shorten: stone length 0.80 at mip 2 and 0.75 from mip 3, grass 0.89, earth 0.98, mud 1.0 (m). The packing equals 11.11h's (B rough, A metal), so `DetailTexture::mip_chain` (renormalise + Toksvig) fits as is. `BaseTexture::mip_chain` must not be used on `_nr` (it sRGB-decodes RGB). README is silent on mips |  |
| 13 | Stone normals | mean tilt 0.59, 1 % of texels above 0.87, min z 0.44 (m): pebbles of 2-3 texels radius with 40 mm relief. Sparkle at close zoom, static at far zoom |  |
| 14 | Track bars 0.4 m | Right call. The colour strip has `bars: 16` on 6.4 m and 50 mm texels (64 x 128 px for 3.2 x 6.4 m); 0.2 m would be 4 texels per bar and out of step with the colour | fx_gen.ron, fx_manifest.ron |
| 15 | fx bound 24 -> 25 MiB | Justified by the numbers: 19.0 + 5.33 = 24.33 MiB, and the plan priced the rut normal at 5.3 MB. Weak form: one loose total that 11.12s (+ about 11 MiB) must bump again. Make it itemised (step 6) |  |
| 16 | Track mutations M10, M10c | Pins only. Both can get a real test (step 5) |  |
| 17 | Collisions | No `wp/11.12s*` branch exists on origin. r2 stays inside `sf_terrain_gen` (new module, new output dir); it must not touch `sf_fx_gen` (the atlas bleed there is private: write the tuft's own fill). 11.12s will edit `sf_fx_gen` lib.rs (`Rendered`, `files_of`), the PINS array (now 11) and the GPU bound: start it from the join **after** #268 merges |  |
| 18 | Licences, tiers, `--check` | LICENSES rows for all new files and the sheets: present. Tier row present (the conflict). `--check` covers the splat files and the manifest (missing file counts as stale); the contact sheets are neither pinned nor checked, so they go stale silently after any regen |  |
| 19 | PLAN.md | `git grep -c "11\.12r" origin/join/look-v2 -- PLAN.md` finds nothing: the PR body's "PLAN wording (11.12r)" has no PLAN.md entry. Orchestrator: add the row or say where it lives |  |

## C. Look at game scale (sheets viewed)

Worst: **stone_pebbles**. At 32 px/m it is grey static, concrete or asphalt, not pebbles. Why: pebble cells are
52 and 39 mm, pebble radius 13-23 mm = 1.7-3 texels, under one screen pixel at the start zoom; every pebble has
the same grey family; grain on top. Luma std 22 at level 0 falls to 11.8 at mip 2 and 6.5 at mip 3, and 1 m
block means differ by only 0.25 (m): no structure between 5 cm and 4 m. The 12-20 cm stones sit in visible rows
and columns (Voronoi 450 mm, jitter 60 %, one layer).
Second: **mud**. A flat dark carpet: luma std 7.8, normal tilt 0.033 (flat), wetness only in roughness, which the
sheet's lit panel (diffuse only) cannot show. A straight north-south band every 4 m from the baked rut.
Third: **earth_cracked** reads well close; at 32 px/m it shows a plaid every 4 m (patch noise of 3 cells per tile
at 25 %, 1 m block std 1.87 against 0.25-0.6 for the others) (m).
Grass (both): even turf, acceptable; r2 tufts and j1's patch noise carry its variety. Leave untouched.

## D. Fix build plan: one Opus-medium round on `wp/11.12r-terrain-tiles` (about 3 h + r2 2 h)

Order matters: 0 first (it starts CI), then 1-7, commit, then r2 as its own commit(s).

| # | Step | Files | Change | Proving test | Mutation | Pins that move | h |
|---|---|---|---|---|---|---|---|
| 0 | Merge the join | `scripts/test-tiers.tsv` | `git merge origin/join/look-v2`; keep both sides, `sf_terrain_gen terrain fast` after the join's rows; `pick_tests.py --check`; push at once so CI starts | CI workspace job green on ubuntu = Linux bytes equal the Windows files | - | none | 0.25 |
| 1 | Stone reads as pebbles | `layers.rs` (pebbles), `terrain_gen.ron`, `config.rs` if a field is added | Three pebble layers with cells of about 110 / 70 / 45 mm (diameters 3-10 cm = 1-3 px at 32 px/m); per-pebble tint from three stone colours picked by cell id (warm grey, cool grey, buff) instead of one ramp; a dark contact ring in the bed just outside each pebble; flatter tops (clip the dome) and `relief_mm` 40 -> about 25; grain 6 -> 3; large stones: jitter 90 and two cell sizes so no rows show | new `detail_survives_the_start_zoom`: luma std of the linear-light 128 px level >= 14 for stone (now 11.8), 64 px level >= 9 (now 6.5); new `normals_are_not_needles`: mean tilt <= 0.45 and z >= 0.5 for every layer (stone now 0.59 / 0.44) | drop the 110 mm layer -> first test; relief back to 40 -> second | stone png + rgba (4 rows), manifest, config literals | 0.9 |
| 2 | Mud reads as mud | `layers.rs` (mud), `terrain_gen.ron` | Remove the baked rut (ruts are j3's). Puddles as wrapped Voronoi cells of about 700 mm (some 12 per tile) with a crisp shore: darker (about -10 luma), flat, roughness at the low end; between them clods of 8-20 cm with real relief; contrast 8 -> 10 (top of the plan range); roughness bimodal inside the plan's 89..153 | new `mud_has_puddles_and_clods`: >= 15 % of texels in the lowest fifth of the roughness range and >= 40 % in the top two fifths; puddle texels >= 6 luma darker and tilt <= 0.03; clod texels mean tilt >= 0.10; `detail_survives_the_start_zoom` mud >= 7 at 128 px | puddle tone term removed -> test; clod relief zero -> test | mud png + rgba (4 rows), manifest, config literals | 0.7 |
| 3 | No tile-sized blotch | `terrain_gen.ron` (earth `patch_pct` 25 -> about 10, `patch_mm` 1200 -> about 500), tests | Numbers only | new `no_tile_sized_blotch`: std of the 1 m block luma means <= 1.2 for every layer (earth now 1.87, mud 1.50) | earth patch_pct back to 25 -> test | earth png + rgba (4 rows), manifest, config literals | 0.2 |
| 4 | Seam: exact periodicity | `tests/terrain.rs` (+ `field.rs` only if a getter is needed) | Add `every_field_repeats_exactly_once_per_tile`: for each layer's feature sizes (patch, feature, feature2 and the derived /2 /3 /4 /6, x3/4) `Grid::fbm(.., x + side, y, ..) == fbm(.., x, y, ..)` and the same for `voronoi`, both axes, a few hundred texels. Exact, so it catches an unwrapped field of any amplitude; keep the statistical test for the Sobel and for whole images | the new test | unwrap only the `patches` fbm (the soft seam of finding 4): new test fails, old one does not | none | 0.2 |
| 5 | Track mutations get tests | `tools/sf_fx_gen/src/decals.rs` (make `track_ridge`, `sobel_normal` and a `relief_of(config, name)` `pub`), `config.rs`, `tests/fx.rs` | (a) `Config::check`: a Track entry needs `size_px.1 % bars == 0` and a period of >= 4 texels. (b) test `the_track_bars_repeat_and_close_the_loop`: `track_ridge(y) == track_ridge(y + h / bars)` for all y, and the step from row h-1 to row 0 is no larger than the largest inside step. (c) test `the_track_normal_wraps_along_v`: the strip's rows 0 and h-1 in the atlas equal `encode(sobel_normal(relief, wrap_y = true))` and differ from the clamped result on at least one texel | (a) `config_checks_reject_bad_values` with `bars: 15`; (b), (c) | M10c (period not dividing) -> a, b; M10 (clamp along v) -> c | none (colour and normal bytes unchanged; visibility only) | 0.4 |
| 6 | Mix measured as the engine sees it; fx bound itemised | `manifest.rs`, `tests/terrain.rs`, `tests/fx.rs`, README, `docs/rules/terrain.md` | Manifest gains `far_mean` = linear-light mean as sRGB (integer: a 256-entry sRGB->linear u16 table as literals, generated once and pinned by a test against 5 known values; no float in the lib). The mix test blends the `far_mean`s in linear light and prints both distances (expect about 9.1 / 52.9). README and rules: "`mix_pct` is the check mix, not an engine input; j1 sets shares per map; the binder is ore level 0". fx: `gpu_byte_cost` asserts `decals + normals + flipbooks` as three named terms with their own bounds | mix test with new numbers; `far_mean` pinned for the five layers | green share 84 -> 74 in the RON (valid config): mix test fails on ore 0 | `splat_manifest.ron`, README numbers | 0.4 |
| 7 | Conventions written down; sheets | `assets/terrain/splat/README.md`, `docs/pipeline/terrain_gen.md`, `docs/pipeline/fx_gen.md`, `docs/progress.md`, `docs/screenshots/wp11.12r/*` | README: `n_world = (R', z, G')`, exact decode `(v - 128) / 127`; G is rows-down, opposite to the 11.11h detail image, so do not reuse `detail_normal()`; mips of `_nr` through the Toksvig chain of `detail.rs`, never the sRGB chain; decals: `n.xz = R'*across + G'*along`; reuse the photo mode's repeat fix. Regenerate all sheets; view stone and mud at 32 px/m. Optional if time is left: a specular term in the sheet's lit panel (integer, from roughness) so mud's puddles can be judged | - (docs); sheets viewed with Read | - | sheets (not pinned) | 0.25 |

Sum r1 fixes: about 3.3 h. Cut line if short: the optional specular in 7, then the `far_mean` table of 6 (keep the
wording and the itemised fx bound).

### r2: tuft atlas (same branch, own commit, about 2 h), per content-11.12r-s-plan.md §2

| # | Step | Files | Change | Proving test | Mutation | h |
|---|---|---|---|---|---|---|
| r2.1 | Config + module | `terrain_gen.ron` (new `tufts` section, range-checked), `config.rs`, new `src/tufts.rs`, `lib.rs` | 1024 x 512 RGBA8 sRGB, straight alpha, 8 cells of 256 px (4 x 2), 4 px clear border in each: 3 green, 2 dry, 1 mixed, 2 stone clusters. Blades as tapered curves in fixed point (root x, height, lean, bend, width 2-6 px), drawn in index order (no sort), root dark to tip light; tint from the measured means of `grass_green` / `grass_dry` (tip +15 % luma), stones from the stone layer's three tints. Alpha 0 or 255 with a 1 px soft edge. Transparent texels take the cell's mean opaque colour (own fill; do not touch `sf_fx_gen`) | pins (png + rgba) and `committed_files_match_the_generator` extended to the tuft files | - | 0.8 |
| r2.2 | Manifest | `manifest.rs`, `assets/terrain/tufts/{tufts.png,tufts_manifest.ron,README.md}`, `main.rs` | Per cell: `name`, `kind` (Grass, Dry, Stones), `rect`, `world_mm`, `root_v`, `sway_top` (grass 1.0, stones 0.0), `coverage_pct`. `main.rs` takes the root `assets/terrain` and writes `splat/` and `tufts/`; `--check` covers both; usage text and docs updated | `tuft_manifest_matches_the_atlas` (rects inside, apart, measured coverage equals the manifest) | - | 0.3 |
| r2.3 | Rules | `tests/terrain.rs` or new `tests/tufts.rs` (then one more row in `scripts/test-tiers.tsv`: `sf_terrain_gen tufts fast`) | Plan check 6: coverage 20-45 % grass, 10-30 % stones; nothing with alpha > 0 within 4 px of a cell edge; root row covered, top row empty; no black next to opaque; green tuft mean within 10 RGB of the tint target; GPU cost <= 2.7 MiB. Extra: coverage at alpha 128 per mip level printed and its floor at the 32 px level pinned (thin blades vanish in plain mips: README tells j2 to rescale alpha per level to keep `coverage_pct`) | each test | drop the border -> cell-bounds; fill black -> bleed test; tint +30 -> colour test; no root row -> root test | 0.5 |
| r2.4 | Sheets, paperwork | `docs/screenshots/wp11.12r/tufts_*.png`, `preview.rs`, LICENSES (`terrain/tufts/*`), `docs/pipeline/terrain_gen.md`, progress | Atlas on mid-grey and cards at world size on the `grass_green` tile at 64 and 32 px/m; view them | viewed with Read | - | 0.4 |

Pins expected to move in the whole round: stone, mud, earth (png + rgba each, 12 rows), `splat_manifest.ron`,
config literals in `shipped_config_is_pinned`; new rows for the tuft atlas and its manifest. Must not move: both
grass layers (4 png + 4 rgba rows), every `sf_fx_gen` pin, any sim golden. If a grass or fx pin moves, stop and say why.

## E. Not verified

- Nothing was compiled or run; every "test would fail/pass" for the new tests is from the measured PNGs, and the
  thresholds in steps 1-3 are targets the builder may need to move by a point or two (say so in the PR).
- Linux bytes: unproven until step 0's CI run.
- Game-camera px/m (the PR assumes 25-30 at start zoom, 108 closest) not checked against the camera code.
- How the height blend shifts the effective shares (j1) cannot be judged from files.
- The 11.11g rule for sway in `COLOR_0` and the A2C cut were taken from the content plan, not re-read in code.

## Orchestrator decision (18-12-2026): the minimap rule and the mix
The 12-RGB rule guards the minimap, which draws each terrain type in its own fixed colour from `terrain_look.ron`, not the splat mix. So: the minimap keeps that fixed colour (unchanged); the splat mix is a look matter set per map by 11.11j1. In this PR `mix_pct` stays 84/10/3/2/1 as a check value only, named so in the manifest and README; j1 gets a per-map bound instead (far mean of the map's grass area, in linear light, within 20 RGB of the grass colour and at least 40 from every other type's minimap colour), to be confirmed against j1's code when it is built. If the minimap turns out to sample the rendered ground, say so and stop that part.
