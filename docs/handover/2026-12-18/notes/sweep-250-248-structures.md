# Pre-review sweep #248 (11.12l-1, head 9daa75b1) and #250 (11.12l-2, head c2c19b4e) — Fable low, 17-12-2026, read-only

Method: git diff/show on the remote branches, gh pr view/checks, CI logs of run 50131911746, the five shipped glb parsed
(JSON chunk, bounds), the two contact sheets viewed. Nothing built or run with cargo. "Not verified" is said where so.

## CI
- #248: FAIL, two tests, both inherited from join/look-v2 at J2 (31d29f4b), neither caused by l1:
  - `test (game)`: `sf_game --test vehicle_trial_look`
    `without_the_flag_the_textured_role_models_are_the_painted_vehicles_of_set_v6` (list lacks the 40 neutral_prop_*).
  - `test (workspace)`: `sf_render --test terrain_readability`
    `every_shipped_light_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases` (pinned shadow cases).
  Both are fixed on join/look-v2 by J3/J3b (ab31ce95, 0aa027ef), which are NOT in #248 or #250. The same run shows
  sf_model_gen (props_v6, vehicles, structures_v6, structures_cloth, arch_kit) and sf_asset_check source_assets green
  on Linux for l1 (the workspace job does not stop at the first failure). headless, lint, checksums: pass.
- #250 (run 50161130832) at the time of writing: lint, headless x2, checksums, headless-rest, save-economy, save-game
  pass; `test (game)` and `test (workspace)` still pending. Expected to fail: see D1, D2 below plus the two inherited
  tests above until join/look-v2 (J3b) is merged in.

## #250 concrete defects
D1 `crates/sf_game/tests/vehicle_trial_look.rs:36-70` not updated. It lists every textured model of the roster pack;
   the Meridian construction center files are now textured. Fails today (inherited) and still fails after merging J3,
   whose version partitions only `neutral_prop_`. Fix: merge join/look-v2, then split off
   `meridian_construction_center*` the way anim_tests.rs does (expect the names the roster loads: finished, damaged,
   heavily_damaged, and the two build stages if the roster pack holds them — not verified which).
D2 `tools/sf_asset_check/tests/source_assets.rs:26-80` `no_committed_model_has_a_top_down_mask_finding`: scans all of
   `assets/set_v6`, and `masked` (files with `facts.mask_share.is_some()`) must equal a pinned list of 4 + 14 files.
   The five center files carry a team mask in the image alpha, so they join `masked` and the assert fails. The builder
   ran sf_model_gen only. Fix: add the five `set_v6/meridian_construction_center*.glb` to `want` (and the comment).
   Not verified by a run (CI pending); certain by reading unless check.rs:633 is skipped for these files.
D3 Heavily damaged state: `states.rs::broken` clips and caps the WHOLE body (`clip_capped(&b.body, plane, ...)`) and
   burns it, so the yard pieces are cut by the house's slanted break plane. Measured on the shipped file: the highest
   point of `..._heavily_damaged.glb` is 3.319 m. The standing crane leg (6257 mm in the recipe), the mast stub
   (3520 mm) and the fuel tank are sliced, charred and get 400 mm wall caps (a 48 mm mast leg and a 12-sided tube get
   caps made for a 400 mm wall): visible in states_zoom_012.jpg as a black spiked strip where the tank lay and a black
   stump of the crane. The test `the_wear_opens_the_roof_and_brings_the_yard_down` asserts 6257 / 7465 on the recipe's
   `Built` (before the cut), not on the state file, so it pins something the game never shows. Fix: cut, cap and burn
   only triangles inside `Built.volumes` (pass the yard through whole), and assert crane/mast heights on `models[4]`.
D4 Per-file fit: `roster.rs:248-261` scales every structure file on its own to its footprint (`load_pack_model` fit).
   The five files have different ground extents (largest of x/z, all levels: finished 15.56 m, damaged 15.58,
   foundation 15.66, scaffolding 15.48, heavy 15.20), so they are drawn at 1.028 / 1.027 / 1.022 / 1.034 / 1.053: the
   building grows 2.5 % (about 0.2 m at each edge) when it turns heavily damaged, and shared walls shift between
   states. Also the "true metres" model is never drawn at true size. Fix (smallest): give every state the same ground
   extent (e.g. keep the apron or an invisible corner marker out to the footprint in all five), or a no-fit flag for
   structures like the props' `natural_size`. Pin with a test that the five LOD0 x/z extents are equal.
D5 Rule 6 / checklist 12 overstated. PR and docs say "all numbers ... in structures_v6.ron (all RON, pinned as
   literals)" with three exceptions. `construction_center.rs` holds far more: `holes()` (every roof hole position and
   row range, lines 33-50), window x positions (-3300, -1500, 3500, 100, +-2500, -900, 900), first-floor offset 1900,
   chimney `ridge - 500`, dormer `roof.at(560)` and `- 120`, roof overhang `l + 400`, annex roof overhang 150, sandbag
   `len - 1000` / `- 100`, stripe lift 18, anchor offsets 2500 / 300 / 200 / 400 / 1500, `3/10`, `/6`, tarp (250, 770)
   and 90. None is pinned as a literal by a RON test. Fix: move to RON in this PR or correct the claim in the PR body
   and `docs/rules/structures_v6.md` and list them as the gap.
D6 Docs: `docs/rules/structures_v6.md` says "15 tests", the PR and the file have 16; the charts rule says "same
   corners and direction" (docs and `paint/charts.rs` comment) but the code sorts the three corners
   (`c.sort_unstable()`), so a back-to-back pair (opposite winding) is split too. Fix the text, or compare the
   unsorted rotation if direction is meant.
D7 `crates/sf_render/tests/painted_vehicle_pictures.rs:157-170` `sf_stems()` filters only `neutral_prop_`; the two
   ignored picture/timing tests now take the five center files as vehicles (grid `stems.len() / 2`, "16 files" text).
   Ignored tests, so no CI failure. Fix: same prefix filter as vehicles.rs.

## #250 rules changed, users, pins
- AO of a shared triangle: now cast against the triangles ALL sharing files have (was: first file). Only in
  `structures/paint.rs::paint_set` (scenes/group built locally). Users: structures only. Pin: structures_v6.rs
  `the_five_files_share_one_image_and_paint_the_same_twice` (scene_of == set of files showing it) on the probe; the
  center's bytes by the length+hash pin. No pixel test that a prop shadow is absent on a state lacking the prop.
- Atlas node per owner (`FlatTri.node = own`): only in `paint_set`. Pin: probe warning list (3 new foundation
  `team-mask-top` at 256 texels), center density/joined/used pins. Mutation reported by the builder.
- `paint/charts.rs::components` copy number for coincident triangles: SHARED code (vehicle painter and props painter
  go through it). Output of vehicles/props changes only where a chart group holds two triangles with the same three
  corners. Pinned by the hash pins in `tests/props_v6.rs` (40 files) and `tests/vehicles.rs` PINS; the builder reports
  them green locally; CI for #250 pending, so not yet confirmed on Linux. On #248 (without this change) they are green.
- `Built.roof_level / volumes / ground`: users states.rs (scaffolding, break_plane, debris, broken) and probe.rs
  (None / empty / 0, so the probe's output is as before: vols.len() == 1 keeps `side = i % 4`, `sv = seed`). Pins:
  roof level test (4400 vs measured 4900, cut 2640), rubble test (loose: 70 % of chunk triangles inside), probe pins.
- `debris` skips a chunk inside another volume: no test of its own (covered only by the 70 % test and footprint test).
- `records.tris` construction_center re-pin, `st_olive`, concrete `streak_depth` 260 -> 150: literals in
  structures_v6.rs / structures_center.rs / structures_cloth.rs. streak_depth is a painter number shared with any
  future concrete user; no shipped prop uses `concrete` (props hashes say so if green).
- Game wiring: `unit_defs.ron` Meridian construction_center -> set_v6; `models.ron` +5 files. Pins:
  sf_data units.rs `every_role_is_wired_to_its_art_set`, anim_tests PAINTED_VEHICLES (19), vehicles.rs (17 names,
  16+40+5), design_sheets.rs. Missing: D1, D2.

## #250 answers
1 Image sharing. Today the loader cannot do either: `glb.rs:589` and `:640` refuse an image URI ("embed the images
  in the GLB"), `glb.rs:444` refuses URI buffers, `load_glb(bytes, axes)` has no path, and one file is one model
  (`lod_roots`: scenes are only LOD levels; the roster finds states by file suffix on disk, `state_file`).
  sf_asset_check uses the same `load_glb`. Measured: the five blobs are stored whole in git (no delta), 18.9 MB packed,
  22.3 MB on disk; each holds the same 3,644,009-byte PNG (the image name differs per file, the bytes do not).
  Smallest change that ships it once: external sibling image.
  - Writer (`structures/paint.rs`, the glb writer): image `{"uri": "<stem>_basecolor.png"}`, write the PNG once next
    to the five files (about 3.6 MB + 5 x 0.2-1.3 MB of geometry, roughly 7.5 MB in place of 22.3).
  - Loader: `load_glb_file(path, axes)` (glb.rs:393) passes a resolver for a bare file name in the glb's own folder
    (no separators, no `..`, `.png` only) to the two image sites (588, 639); `load_glb(bytes)` keeps refusing. The
    texture cache keys on content (`equal_images_upload_once...`, structure_upload.rs), so one upload stays.
  - Also touch: sf_asset_check `check_path` (resolve the same way; `check_bytes` cannot), the tests that pin the
    refusal (glb/tests.rs, glb_texture.rs), `docs/conventions.md` asset rules, LICENSES line for the PNG,
    structures_center.rs (the "glb contains the png" window search and the hash pins), structure_upload.rs (load by
    path). One glb with five scenes is the larger change: scene naming, model_set, roster stage/damage lookup and
    models.ron all assume file = model.
  No engine-free way ships it once. A palliative without loader work: none found that keeps 2048 (PNG is already
  compressed; 89.5 % of it is painted).
2 AO rule and atlas split vs props_v6 / vehicles: the AO rule and the per-owner nodes live only in
  `structures/paint.rs::paint_set`; props and vehicles do not call it. The one shared change is
  `charts.rs::components` (above), pinned by the props_v6 and vehicles hash pins; not confirmed on CI yet. Texel
  density 27 -> 25 and 89.5 % concern the center's image only; pinned (`the_joined_levels_and_the_texel_density_at_2048`).
  The "27 without the split" figure is a builder measurement with no test.
3 tris re-pin 5700/2000/420 -> 6100/2350/460: credible. The plan wrote the old numbers with "~" as guesses; measured
  6023/2316/453 is under the kit budget 8000/2400/500. But the aim was moved to the result and the test demands
  95-100 % of the aim, so the aim constrains nothing: it is a second pin of the count. LOD1 is at 96.5 % of the hard
  budget (84 triangles left), LOD2 at 91 %. "A wall costs 440 triangles at level 1" is stated in test comment and
  docs, pinned by no test. l3/l4 records still hold plan guesses and will need the same re-pin.
4 Game wiring. Saves/replays: safe by reading — the save's `rules_digest` is built from sim stats
  (sf_sim armor/buildings/movement/production digests), model paths are presentation; headless checksum jobs pass on
  #250. Frozen copies: no file under `assets/scenarios` in the diff; set_v5 center files remain, so frozen defs that
  name them still load. Roster: stage and damage files are found by suffix and exist for set_v6; the damaged-looks
  count test (`10 * 2 * 2 + ...`) is unchanged. anim_tests updated. Not safe: D1, D2 (tests not updated), D4 (fit).
  Not verified: sf_game screenshot/pixel tests that show a Meridian construction center (builder did not run them;
  CI game job pending).

## #250 claims without proof
- "Each claim is backed by a test or measurement": the heavy state's standing crane leg / mast stub (D3); "all
  numbers in RON" (D5); density 27 without the split; the 440-triangle wall; "the foundation and scaffolding files are
  found by suffix" in the running game (no screenshot, no test named); "same path the game takes" for
  `set_model_meshes` in structure_upload.rs (plausible, not shown).
- Load time: five files each decode the same 2048 PNG before the cache dedups — not measured. VRAM: +22.3 MB per
  structure; eight structures (l3, l4, both factions) would be about 180 MB — no budget stated.
- `density` pins use f64 `powi`/`sqrt` (generator only, not sf_sim); fine on Linux+Windows in practice, unproven.

## #250 likely review findings
- D3 (yard cut by the break) and the near-black heavy house (admitted gap) make the heavy state the weakest; the
  reviewer will likely ask for D3 before l3 copies the pattern.
- Team: stripes are large saturated panels on the apron; the foundation is nearly all stripes (admitted). Stripe 0
  (x 1000..2000) runs under the generator (x 1750..3650 if its length lies along x; not verified).
- Finished team share 160 against aim 180 (inside +-30); plan asked 12-22 %.
- Config: many new fields have no range check (whips, cable, trolley_z, dish arm/turn/tilt, tank cradle/cap, machine
  skid/pipe/vents, annex roof_mm/courses, dormers, chimney_x, door_x, tarps_x, crates/tarps against the roof).
- `the_triangles_follow_the_records_aim` is circular (answer 3). Rubble test is loose (70 %).
- Upload test has no mutation (stated). The `bare` tarp guard is an equivalent mutant (stated).
- Repo size 22.3 MB per structure: decide before l3 (answer 1).
- PAINTED_VEHICLES now names structures; a rename would read better.

## #248 (11.12l-1)
Rules changed and pins (own commit 9daa75b1; the rest of the diff against l0 is the join merge):
- `clip_capped(centres)` nearest-centre rule, tie by direction, `cap_width = max(cap_mm, wall.thick)`: users
  states.rs scaffolding and broken; pins `a_wall_off_the_origin_is_capped_on_its_outside`,
  `a_face_on_the_line_through_the_middle_ties_by_direction`, `the_cap_covers_the_wall_thickness`. Team candidates are
  clipped with `&[]` and cap 0 (falls back to the origin; harmless at cap 0).
- Scaffold LOD2 keeps four crossed-strip poles: pin `the_scaffolding_keeps_its_poles_at_level_two`, warning list.
- Soot `scar_reach_permille` 1600 -> 2200, `char_permille` 160 -> 110: literals in structures_v6.rs; effect pinned
  only through the probe's warning list (one lod-size warning gone). Never looked at on a real structure in l1; on
  the center (l2) the heavy house comes out nearly black, which this retune feeds.
- Canvas `fold_*`, layers `concrete` and `plate`, surfaces usable from props painter (`props/paint.rs` Kind):
  pins in structures_cloth.rs and arch_kit.rs; `the_canvas_without_folds_is_the_old_canvas` holds 16 points captured
  from the l0 head (a value copy, credible, not reproducible from the repo). props_v6 hashes green on CI (Linux).
- Cloth pieces: triangle counts per level pinned; numbers in RON `cloth`.
Claims without proof: "folds change only the kit demo sheets" (holds by the green props hashes); soot "subtle before"
(no measurement); the VRAM note by code reading (measured later in l2).
Defects: none found in l1's own code. Admitted gap: plank thickness 140 and pole/rope radii are literals in cloth.rs
(rule 6). Docs line "the engine's sharing ... is still not measured" is overtaken by l2 (l2 edits it).
Likely review findings: draped stack and spans look stiff (admitted); the cap rule is sized for walls only (see D3,
which l2 exposes); CI red until join J3b is merged in.
