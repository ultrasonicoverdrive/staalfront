# Pre-review sweep #252 (11.12l-3, head 0dd961e5, base bd2a46af) and the look-round commit bd2a46af of #250 — Fable low, 18-12-2026, read-only

Method: git diff/show on the remote branches, gh pr view/checks, CI log of run 50174548287. Nothing built, nothing run
with cargo, no contact sheet viewed this time. "Not verified" is said where so.

## CI
- #250 (run 50174548287): FAIL in `test (ubuntu-latest, workspace)` only. One failing test:
  `sf_render --test terrain_readability`
  `every_shipped_light_keeps_the_three_limits_under_the_ambient_occlusion_at_its_measured_mean`
  (terrain_readability.rs:1025; 11 passed, 1 failed). All other jobs pass, `test (game)` included (so D1/D2 of the
  earlier sweep are fixed). The other panics in the log are should_panic tests.
  join/look-v2 J3c (2da56262, "AO test collects every case") is NOT an ancestor of l2 or l3 (J3b 0aa027ef is). Likely
  the fix is there; not verified that J3c makes this test green on these branches.
- #252 (run 50192908003) at the time of writing: lint, headless (ubuntu), headless-save-game pass; test (game),
  test (workspace), headless-rest, save-economy, headless (windows), checksums pending. Expect the same
  terrain_readability failure (inherited) until join/look-v2 is merged in.

## Concrete defects (#252)
D1 `tools/sf_model_gen/tests/structures_l3.rs` `the_scaffolding_shows_the_standing_ribs_and_studs`: the barracks half
   pins nothing on the state file. It takes the highest point of the whole scaffolding file and asks >= 2750 and
   > 2980; `barracks.rs` (bare branch, end of `build`) puts the 4500 mm flag pole into the scaffolding body, so the
   maximum is the pole whatever the harness does with `standing`. The factory half is real (flag 4500+100 < 5700).
   M2 ("scaffolding drops standing") is caught by the factory half only. Fix: take the maximum over triangles inside
   the huts' x/z boxes (`b.huts_mm`), or over triangles of the stud material.
D2 same file, `the_heavy_break_leaves_the_yard_pieces_whole`: last assert `hi[1] < c.stack_mm.1` (9000) with the
   comment "nothing of the halls stands at the finished crown". The crown is eave+rise = 5900; the assert is true as
   soon as the stack is short (7500), broken halls or not. Also "the broken first lies on the ground" (docstring) is
   not asserted, and the barracks' yard (pole 6500, antenna, nest) has no such test at all. Fix: assert the highest
   point inside the hall volumes is under `eave_mm + rise_mm`, and the same style of check for one barracks yard piece.
D3 same file, docstring of `the_triangles_fit_the_aims_and_the_budget`: "every state under the finished one" is false
   and not asserted: barracks heavy 6033 > finished 5813, damaged L1 2278 and heavy L1 2296 > 2228; factory heavy L1
   2303 > 2188, L2 440 > 432. The barracks aim 6100 is set by the HEAVY state, not the finished model, while
   docs/rules/structures_v6.md says "the new values sit just above the measured finished models". Fix the two texts.
D4 Checklist 12/"All numbers are in structures_v6.ron" overstated again (same as D5 of the #250 sweep, now for l3).
   Literals in `vehicle_factory.rs::build`: the hull block inside the door (1300, 4200, 900, 1700), pilaster `z1 - 10`,
   band offsets 60 / +25, vent `top - 60`, team patches (count 5, `p*200+15 .. +185`), gutter +-60 and 260, rib counts
   [4,2,1], bare stack `sh*6/10`, anchor offsets 300/400/2400/200/+400, rut/stain/joint lifts 6/8/4 and seeds 71/13/29/41,
   track links 260/70/150/190, crate cloth h 1250 and (2,2),(60,40),14. `barracks.rs`: stud 45/90/50, pitches 600/1200,
   porch posts 80/50/150, stove sides 8/4 and +300, board offsets 80/15, tarp lift 60 and 12, mud tone 780 and lift 6,
   gun block 80/100, 30, ring cloth +40 and (60,30),14, antenna `ridge*4/10`, 25/12, +200, wire `ph - 300`, pole turn 8.
   `states.rs` (look round): foundation pegs/strings/marker (300, 30, 450, 380/396, 8, 700, 40, 450x300, 4/10, 1/10,
   6/10), `corner_marks` 300 and y 4, `aim / 4`. Fix: move to RON or correct the PR body and the doc line
   ("all RON") and list them under gaps, as was done for the center.
D5 `docs/rules/structures_v6.md:50` says "Each record has an aim (`team_aim_permille`, 90-100)"; the factory is 85.
   Line 52-53 says the fit fills "the finished and the damaged state to the aim"; measured damaged shares are
   44/52/36 (factory, aim 85), 39/44/26 (barracks, aim 90), 52/54/46 (center, aim 90): the candidates run out long
   before the aim. Fix the text (or say why the damaged state has fewer candidates).
D6 Checker result of the ten new files is pinned nowhere. `structures_l3.rs` never calls `Checker` (PR checklist 13
   says it does); the center has `the_engine_loads_the_files_and_the_checker_lists_its_warnings`, l3 has no twin.
   `source_assets.rs` checks only `team-mask-top` (and exempts the eight state files) and the mask list; it does not
   assert `status != Fail`. A failing rule or a new warning on the factory or barracks would pass CI. Fix: the center's
   test copied for the two structures (load by `load_glb_in`, no Fail, the warning list pinned).
D7 `tools/sf_asset_check/tests/source_assets.rs:38-47`: the exemption is a name prefix (`<structure>_`), so all four
   states of each structure are exempt from `team-mask-top` for ever, with no record of which files have the finding
   today. The damaged state is fitted to the full aim, so it has no stated reason to be exempt. No measurement in
   the PR or docs says which of the 12 state files actually get the finding. Fix: replace the prefix by the exact
   list of files that have the finding (assert equality), so a state that starts or stops failing shows.
D8 `crates/sf_render/tests/structure_upload.rs`: `FILES` is still the center only. "The engine still uploads it once
   for the five states" is proven for the center; for the factory and barracks nothing loads the shipped sibling PNGs
   through the texture cache. Fix: loop the test over the three stems (expected bytes are the same formula).
D9 Level changes of the broken states are stated in code comments only and pinned by triangle counts only.
   Factory heavy: the lying tank and the pipe runs exist at level 0 only (`cx.wear < 2 || lod.0 == 0`), crates and
   barrels go at level 1 (`far_broken`), the generator at level 2. Barracks heavy at level 1: porch, steps, gun,
   crates, barrels gone, the ring in its far form (doc line 189-190 says so; the factory's drops are not in the doc).
   Harness (bd2a46af): level 2 breaks every volume level at the mean (`coarse`), and the cell that keeps its roof at
   levels 0 and 1 is cut too at level 2 (the mean skips it, the merged cell cuts it). No test looks at a heavy file
   at level 1 or 2 except counts, shares and ground extent. Fix (smallest): add the factory's drops and the level-2
   roof loss to docs/rules/structures_v6.md; a test that the heavy file's height at level 1 equals level 0 over the
   volumes and that level 2 is level.

## Part A (48c3660e): security and robustness
- Rule: `sibling_image_name` (glb.rs:~412): 1..=120 bytes, none of `/ \ : %`, no `..`, not starting with `.`, ends
  with lowercase `.png`, longer than 4. Used by `decode_images` only when `dir` is given (`load_glb_file`,
  `load_glb_in(.., Some)`); `load_glb(bytes)` passes `None` and refuses every URI as before. `decode_details`
  (normalTexture) still refuses every URI. Buffers by URI are still refused (not touched).
- Traversal / absolute / separators / drive / scheme / percent escape: refused by the name rule; pinned by
  `a_glb_read_by_path_takes_a_sibling_png_and_nothing_else` (10 bad names through both `sibling_image_name` and
  `load_glb_file`; the backslash case is refused by the JSON parser of the test writer, so `load_glb_file` with a
  correctly escaped backslash is covered only by the direct `sibling_image_name` assert).
- Not covered, low risk for own assets: Windows device names with an extension (`nul.png`, `con.png`; behaviour
  differs per Windows version, not verified); a symlinked sibling; `.PNG` in capitals is refused (not tested); a name
  differing only in case loads on Windows and fails on Linux (the committed names match exactly: the fresh-run pin
  test compares generator output to the committed files and CI loads the pack on Linux).
- Missing sibling / glb moved without its PNG: `GlbError::Io` naming the PNG path (pinned in the test above).
  `load_pack` (glb.rs:2450) fails the whole pack; `load_pack_model` (glb.rs:2499) returns the error and
  `roster.rs:~260` logs it and falls back to the generic model or a primitive. No panic by reading. Not tested for a
  structure in sf_game.
- Sibling larger than the budget: dimensions are checked from the PNG header before the texels are allocated
  (texture.rs:199), same as embedded. But `std::fs::read` reads the whole sibling first with no byte cap (an embedded
  image had the same exposure through the glb read). No test of an oversized sibling. Low.
- Code paths from bytes: non-test callers of `load_glb(bytes)` are none in the game (`sf_asset_check/src/geom.rs:222`
  is a test). The game loads through `load_pack` / `load_pack_model` -> `load_glb_file`; `fx.rs:1722` and
  `instancing.rs:2402` use `load_glb_file` too. Saves hold no model bytes (earlier sweep: rules digest from sim
  stats). No editor or mission-pack loader from bytes was found by grep (`load_glb(` in crates/ and tools/). No
  packaging or installer script exists in the repo (scripts/: determinism, log compare, menus e2e; ci.yml has no
  release step), so nothing can leave the PNG behind today; a future packager that copies `*.glb` would. Not covered
  by a test: "every image URI of a committed glb names a file that exists" outside the pack-load test.
- `sf_asset_check`: `check_path` passes `path.parent()`; `check_bytes` refuses as `load_glb`. The CLI's folder
  expansion takes `.glb` only, so the PNG is not itself checked or listed. Texture budgets are on the decoded model
  (dimensions, gpu bytes), so the sibling counts. There is no byte-size-on-disk budget in the checker; the only size
  pins are the `< 9_000_000` per structure asserts in the two generator tests.
- Folder scans: vehicles.rs and props_v6.rs filter by prefix, painted_vehicle_pictures/source_assets/cli by `.glb`;
  the three PNGs do not break any of them (by reading). Nobody asserts that the folder holds exactly three PNGs or
  that each is named by a glb (an orphan PNG would go unnoticed).
- Texture cache: content-keyed, so one upload per image; pinned for the center only (D8). Each state file still
  decodes the same 2048 PNG on its own before the cache dedups: the roster now loads 13 structure files of set v6
  (3 + 5 + 5), so 13 decodes of a 2048 image at start where there were 3. Checklist 5 says "Perf n/a"; start-up time
  and VRAM (three images, about 22.4 MB each with mips) are not measured. `.gitattributes` has `*.png binary`.
- Writer: `ImageSrc::Sibling(name)` is put into the JSON unescaped (generator-only, stems are constants). The image
  entry of a sibling has no `mimeType` (valid glTF).

## Part B (0dd961e5): rules changed, users, pins
- `Built.standing` (states.rs scaffolding: added whole, never cut): users factory (vault ribs), barracks (studs,
  rafters); center and probe empty. Pin: D1 (factory half real).
- `Built.rubble` / `rubble_mats` (states.rs debris and broken): empty -> old three materials (center, probe: the
  hash pins and probe list say unchanged if green). Indexing changed from `% 3` to `% mats.len()`: same for 3
  materials. Pin: `the_rubble_is_in_the_walls_materials` (no tile in the heavy files, first material).
- Records: factory aim 100 -> 85, tris -> 7000/2400/500; barracks aim 100 -> 90, tris -> 6100/2400/500. Pins:
  literals in structures_v6.rs and structures_l3.rs. Probe warning list +1 (`meridian_barracks_damaged team-mask`),
  cause stated ("aim 100 gives the old list"), a hand measurement, no test.
- `dirt` moved from construction_center.rs to yard.rs unchanged (center hash pins cover it; they were re-pinned in
  the same PR for the image move, so "the center files did not move" rests on the builder's "geometry chunks equal,
  measured": no test compares the old and new geometry. Sizes fit: old glb minus PNG is 47 bytes off the new glb).
- `st_olive_dark`, `yard`, `vehicle_factory`, `barracks` sections: literals test and six bad-value cases
  (`check_l3`); most fields have one or no range case (not enumerated).
- Game wiring: unit_defs.ron two paths, models.ron +10. Pins: sf_data units.rs counts, vehicles.rs (pack 16+40+15,
  19 `set_v6/`), anim_tests PAINTED_VEHICLES 19 -> 29, vehicle_trial_look list. The Veyran factory and barracks stay
  set v5. Foundation and scaffolding of the two are now in the scene's model list (the deployed center's are not).
  Production code that keys on "textured": none found (`texture.is_some()` only in glb.rs part building and in the
  two tests); `shadow_class_of` goes by category. `roster.rs` damaged-looks test derives from disk. Not verified by
  a run: sf_game pixel or screenshot tests that show a Meridian barracks or factory (CI game job pending).
  `PAINTED_VEHICLES` now holds 13 structure names; a rename is due.
- Tests that do not call production code: none found in structures_l3.rs (all go through `paint_structure`,
  `files`, the recipes, `yard::*`, `Config::parse`). Weak ones: D1, D2. `every_state_has_the_footprint...` uses
  literal halves (6000, 8000), (4000, 6000) instead of the record's cells (fine as a pin).

## Look round bd2a46af (#250), not swept before
- Team band (50,150), floor 2, aims: pins `structures_v6.rs:77-78` (literals), bad-value cases at 169-176, center
  shares pinned [67,70,62] etc. with `aim-30..=aim` on the finished level 0. Decision Tijmen stated in docs.
  Config still allows band low 50..500. For l3 there is no aim-near check at all: the aim constrains only the fit
  loop; the test asks band membership. Factory 81/84/82 under 85 (all candidates on? not stated), barracks 93/97/67
  around 90: level 2 is 23 under the aim, level 1 is 7 over (stated as a gap).
- State aims: finished and damaged the record's aim, the others `aim / 4` (literal in states.rs:~211). Pin: shares
  tables only.
- `break_cells` / `coarse` / `apply_break`: jag pinned on the center at level 0 (16 cells, 2 keep the roof, >= 8
  heights, plaster under its cell's break, crane leg 6257); probe: one cell at the mean. Not pinned: the level-2
  level break (D9), the `retain` that drops caps reaching over a cell line (no test; a wrong sign would only show in
  the hash pin), `coarse` on a real structure. On l3 the break is pinned only through D2's stack and tank heights.
- `corner_marks`: four 300 mm earth quads at y = 4 mm on the footprint corners, every state and level, added after
  the fit. Pin: l3 `every_state_has_the_footprint_as_its_ground_extent`; the center's twin was not re-read here.
  They lie outside the apron on the map's ground: visible as four small earth squares (not looked at on a sheet).
- Foundation: one marker board as the only team candidate, pegs and strings; literals (D4).
- `team-mask-top` exemption: introduced here for `meridian_construction_center_`, widened in l3 (D7). The stated
  cause is the design rule (little team on build and broken states), not a measurement per file.

## Exemptions and re-pins without a measured cause
- Aim 100 -> 85 (factory): no cause given anywhere ("muted" only). The measured 81-84 suggests the aim was moved to
  what the candidates give. Aim 100 -> 90 (barracks): "the real barracks' sheet" (probe comment), no number.
- tris aims: moved to just over the measured maximum (factory finished 6982 -> 7000; barracks heavy 6033 -> 6100),
  levels 1 and 2 set to the hard budget. As in #250 the aim is a second pin of the count. Level 1 has 97-104
  triangles left under 2400 in three heavy/finished files.
- `team-mask-top` for eight more files: D7.
- Probe `team-mask` warning: cause measured by hand, plausible.

## Claims in the PR body without proof
- "tests call paint_structure/files/Checker": no Checker in structures_l3.rs (D6).
- "All numbers are in structures_v6.ron" / checklist 12: D4.
- "The engine still uploads it once for the five states": center only (D8).
- "The center image is byte-identical to the old embedded one, and the geometry chunks are equal": hand
  measurement; the pins were re-written in the same commit.
- "Perf n/a": 13 PNG decodes at start, VRAM for three 2048 images, not measured.
- Mutation "strips following the coarser vault fail no_committed_model_has_a_top_down_mask_finding (2.5 % at LOD1)":
  that test exempts state files but not the finished one, so plausible; not re-run.
- Files 8.69 / 8.12 / 8.5 MB: recomputed from the pins, correct (8,692,523 / 8,116,812 / 8,486,813 bytes).
- "12 set_v6 lines" in LICENSES: 13 were added (12 for l3 plus the center's PNG); all 18 files have a line.
- Luminance against the sheets, the blue barracks tarps: admitted gaps.

## Likely review findings
D1, D2, D6, D7 first. Then: factory/barracks config fields with thin range checks; the heavy factory's level-0-only
lying tank (a large object popping at the first level switch); barracks finished level-2 share 67; start-up decode
cost; `PAINTED_VEHICLES` name; temp folders `sf_center_<pid>` and `sf_probe_<pid>` never removed.
