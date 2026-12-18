# Outcome check and fix build plan, PR #260 (11.12l-6 structures look; head bda33390, base l5 ac650390) - onderzoeker, Fable low, 18-12-2026, read-only

Method: `git fetch`, git show / diff / merge-tree / ls-tree, `gh`, the builder's session log, and my own Python
(PIL + numpy) on the seven shipped images taken with `git show` into the scratch folder. No checkout, no cargo, no
edit. "Estimate" = my Python arithmetic, not a run of the project's tests. Marks: **BREAKS** (build or CI red),
**WRONG** (wrong in the game), **RISK**, **COSMETIC**.

## 0. What holds (checked, no action)

- **CI #260 (run 50252173072): 9 of 9 pass**, no failing test. Workspace job 21m57s (test step 15m11s), game 19m38s,
  lint (with `pick_tests.py --check`) green, both headless systems and the checksum compare green.
- **Part 0 (27d9758b).** The commit's whole diff outside the tier file: 7 `mod` lines and one more `../` in 8
  `include_str!` lines. No assertion line changed. `#[test]` counts per file before = after the move:
  structure_upload 1, center 19, l3 12, l4 13, l5 18, v6 23, cloth 12 (the head has l4 14, l5 20, v6 26: the new
  tests of cd40cc9a). Tier rows: the 7 old rows became `pins::` / `fast::` / `gpu::` rows, same tier and text.
- **Merge c63f52a4.** `git merge-tree ac650390 d3058bb9` gives the same tree as the merge commit: nothing dropped,
  nothing hand-changed. Files changed on both sides: conventions.md, progress.md, test-tiers.tsv (auto-merged).
  At the merge commit itself the 7 structure test files are in no test program (fixed one commit later): COSMETIC.
- **No shader and no renderer change.** `assets/shaders/scene.wgsl` is NOT in the PR (the task text says "tint in
  scene.wgsl": the tint is the existing WP11.7c branch `mix(color x texel, player x shade, 1 - alpha)`, already
  continuous in alpha). l6's own diff (c63f52a4..bda33390) under `crates/` is: fx.rs (+49, a test),
  quick_save_tests.rs, and the moved test file. The 128 lines in `sf_render/src/gpu.rs` against l5 come from the
  join merge (WP0.11), not from l6.
- **Other models' pixels.** The only shared code changed is `tools/sf_model_gen/src/v6/props/paint.rs`; the new path
  is behind `cfg.team_paint.is_some()`, set only in `structures/paint.rs:110`. `git diff --name-only` under `assets/`
  for l6's own commits: `structures_v6.ron` and the 42 Meridian structure files, nothing else. Proof by test:
  `pins::props_v6::the_committed_files_are_what_a_fresh_run_writes_and_are_pinned`, `pins::vehicles::` (same name)
  and the sf_render/sf_game goldens all ran green in CI on Linux; the builder ran the pins green on Windows.
- **Engine threshold.** Alpha 128 (`TEAM_ALPHA_BELOW`) is used only for counting (`has_mask`, `is_team_texel`,
  checker, readability test for units); nothing in the draw path thresholds, so a partial mask is safe.
- **Stray files `orig.rs`, `orig_r.rs`: no generator and no test writes them.** They are copies of
  `crates/sf_render/src/decal.rs` and `renderer.rs`, left on 16-12 in the shared scratch folder `scratchpad/keep`
  by an earlier agent's mutation helper. The l6 builder used the same folder for its "old power plant files"
  mutation and restored with `cp "$S"/* assets/set_v6/` (its log, 18-12 07:35-07:39), which copied the two old
  files along. Never in git. Process hazard only: see step 6.
- **Damage anchors against `fx.rs`.** The game asks `anchors.anchor(slot, "fx_smoke" | "fx_fire", 0, ..)`
  (fx.rs:828-838, prefixes from `damage.ron:32-33`), fire only in the heavy state (`fire_per_s` 0 for damaged). All
  35 files read by me (glb JSON): every damaged and heavy state has an `fx_smoke*` anchor, every heavy state an
  `fx_fire*`; no finished, foundation or scaffolding file has `fx_smoke*`. Chimneys are `fx_chimney_*` everywhere.
- **CI of the ancestors** (all go green only through the tip): #258 game: `a_structure_shot_up_shows_its_damaged_
  models_smoke_and_fire` (fixed in l6). #255 9/9 pass. #252 workspace: AO readability test
  (`..._under_the_ambient_occlusion_at_its_measured_mean`), `the_pieces_paint_and_load`,
  `the_v6_categories_are_these_names_and_the_stubs_are_empty`. #250 workspace: the AO readability test. #248 game:
  `without_the_flag_the_textured_role_models_are_the_painted_vehicles_of_set_v6`; workspace:
  `every_shipped_light_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases`.

## 1. Findings

**F1. RISK - the `team-mask-top` list hides how much worn paint the checker still sees.**
`source_assets.rs:121-150` pins names only. Is the checker blind for the whole set? No: a clean spot is alpha 56
and a fully faded one alpha 86, both under 128, so the body of every mark still counts. What it loses is the 45 mm
edge ramp and the chips. Estimate on the shipped images: of the painted texels (alpha < 255) the checker counts
0.875 (center), 0.805 (refinery), 0.877 (barracks), 0.818 (factory), 0.825 (plant), 0.805 (radar), 0.855 (silo).
With the geometric shares of the tests (plant 64/68/56, radar 65/71/77 per mille) that puts the plant's level 2
near 4.6 % and the radar's level 0 near 5.2 % against the checker's 5 % floor: so the builder's cause is right and
"expected" is a fair reading. But two things are not right:
 (a) the generator's own band (`band_permille: (50, 150)`, geometric) no longer guarantees the checker's 5 %: every
     finished structure now sits 12-20 % lower in the checker than in the generator's rule, and no number says so;
 (b) once a file is on the list, any later loss (a share of 1 %, or "LOD shows nothing from above") raises the same
     finding and passes. For the two finished files that is a blind spot. The five other finished files are still
     guarded by not being on the list.
Smallest fix: pin the numbers (step 1). No model change.

**F2. RISK - the dE >= 12 test proves one condition, and its text claims more.**
`fast::structures_v6::every_pair_of_team_colours_stays_apart_on_every_structure` (structures_v6.rs:955-1015).
- Colours: the 4 of `units.ron` and the 4 of `palette_colour_blind.ron`, pairs inside each set (12 pairs, not "every
  pair of the 8" as the PR says; that is the right choice, the sets never mix).
- Surface: not a surface. The mean of the shader blend over ALL team texels of the image (10,000-24,000 texels of
  4.2 million), with the mute 0.9/0.95. One colour per structure; a dark or dirty mark is averaged away.
- Zoom: none. "As the game zoom sees a mark" is an argument, not a measurement. No rendered pixel (the builder says so).
- Light: none. The doc line "Lighting multiplies both colours alike and is left out" is wrong for dE: Lab is not
  linear, a darker light shrinks every distance. No preset, no grade, no shadow.
- My reproduction: closest pair 12.9 (builder: 12.8), vermilion against reddish purple on the refinery; the standard
  set's closest is 13.7 (blue against magenta). With each preset's own light and mute from `light_look.ron`
  (ungraded), a sun-lit face looking up: neutral 14.4, day 12.8, overcast 13.1, dusk 13.1. The same face in a
  structure's shadow (sun x 0.4): 11.8 / 10.7 / 10.9 / 10.9. An upright face out of the sun (tank bands, barrier and
  bunker stripes): 8.6 / 7.2 / 8.0 / 6.3.
- Is 12 a sound floor? It is the house number (unit body against ground) and it holds on sun-lit faces looking up
  in all four presets, with 0.8 to spare. In shadow it holds only against the owner's 10.5 (decision 2). On upright
  marks out of the sun it does not hold at all. CIE76 also flatters saturated pairs. So: sound as "the marks on the
  roofs tell the teams apart by day", not as "a structure's owner can always be read".
- Why the margin is thin: the texel under the paint got half as bright (mean linear brightness 0.35-0.41 in l5,
  0.18-0.19 now), and the shader multiplies the player colour by it. The muting is mostly darkening.
Fix: make the test say and hold what is true (step 2). No look change unless a number fails.

**F3. WRONG (look, small) - the heavy states of the factory and the barracks carry almost no team colour.**
`structures_l3.rs` SHARES: heavy factory 26/23/11 -> 6/11/11 per mille, heavy barracks 19/15/12 -> 4/7/12 (fallen
boards on two heaps a shell instead of every heap, `states.rs:1021-1026`). Inside the RON rule (`floor_permille: 2`),
but with the worn-paint loss about 0.3-0.5 % of the top view at the near level, and less team at the near level than
at the far one. In the start-zoom game picture of the PR the Meridian structures' marks are hard to find at all.
Not in this fix round (it regenerates 10 files, about 13 MB); goes to the l7 look pass, see section 3.

**F4. RISK - anchor names against the planned readers (11.11q2 chimney/steam/wreck fire, 11.11r1 lights).**
- `fx_fire_crusher` (`refinery.rs:367-370`) is pushed unconditionally: it is on the finished refinery, its
  foundation, scaffolding and damaged state. Today harmless (fire is emitted only in the heavy state, where it then
  burns at the whole crusher, not at a break: the chimney problem in small). A q2 reader that takes "`fx_fire*` =
  burning" will set a finished refinery on fire.
- Work anchors on states that do not work: `fx_chimney_*`, `fx_steam_*`, `fx_dust_chute` are on the foundations
  (barracks, center, plant, radar, refinery, factory, silo) and some scaffoldings; `fx_chimney_0/1` on the heavy
  plant and factory. A q2 chimney reader must gate on the state, or the generator must drop them.
- `fx_smoke_scar` / `fx_fire_break` sit at the first scar, a point; r1's cones need an axis (already in IC 2.2).
- `the_damage_fx_takes_the_structures_own_damage_anchor_never_a_chimney` (fx.rs:2330) re-implements "first with the
  prefix" on `levels[0]` instead of asking the instancer; and for fire it asserts only "some", so `fx_fire_crusher`
  passes. Good enough with `damage_screenshot` green; say so.
- Stale: `probe.rs:148` still writes `fx_smoke_0`; `docs/rules/structures_v6.md:136` and `:304` still call the
  chimney anchors `fx_smoke_0` / `fx_smoke_i`.
No model change now (it would re-pin about 20 files). The names go into X3's table; the doc lines in step 5.

**F5. RISK - repo growth.** This PR rewrites all 42 structure files: 51.4 MB of new blobs plus 2.4 MB of pictures
(48 jpg). The structures stack holds 209 blobs / 148.8 MB that the join does not have (142.3 MB under
`assets/set_v6` for a working tree of 51.4 MB): about three generations of every file. Each further full
regeneration adds up to 51 MB; owner decision 3 (1024 images for the radar and ore silo) will add one more for those
two. The fix round below regenerates nothing.

**F6. COSMETIC (paperwork the done-checklist asks for).**
- No row in `assets/LICENSES.md` for `docs/screenshots/wp11.12l-6/` (l5 has one, LICENSES.md:44); checklist item 6.
- No `docs/progress.md` note for 11.12l-6.
- `structures_l5.rs:944-945` still says "the chute's high end is down" with no assert (the dropped check);
  `:1009` still says "each over the harness's cut" (asserted for the plant only).
- `scripts/test-tiers.tsv` row `pins::structures_l5` still "39 s locally, no CI timing yet" (sweep item 9).
- Dead commands of WP0.12 in live docs (improvement plan I1), among them the one this PR's pictures were made with:
  `docs/pipeline/likeness.md:9` and `crates/sf_render/tests/gpu/concept_views.rs:7` (`--test concept_views`).
- PR text: "every pair of the 8 player colours" (12 pairs in two sets); item 6 "literals + checks" is partial (still
  in code: `power_plant.rs:207, 282, 449`, `radar.rs:168-169, 178, 196, 402, 409, 417-418, 500`; the long list of
  unchecked l5 fields of sweep-258 is untouched); #258's body still gives the wrong M3 reason.
- `the_team_mask_is_painted_where_the_team_is` (structures_v6.rs:600-611) was loosened from "alpha is 0 or 255" to
  "alpha > 0"; documented, fine. HEAVY ore silo 1090 / 983 "by reading, not measured apart": a claim without a
  measurement, and a 107 mm step between level 0 and 1.

**Sweep-258 items**: 1 carrier tests DONE for l4 and l5 (refinery silos; plant tanks and barriers, radar bunker
front, silo cones), mutation shown for the tank band only; NOT done for the radar awning front and the upright
pieces of the center, factory, barracks (X5). 2 radar flag DONE (HEAVY 7260 -> 3100, `lod-size` gone). 3 l3 control
DONE. 4 torn tank DONE (two-sided assert). 5 DONE except "each over the harness's cut". 6 PARTIAL (above).
7 chimneys DONE, game test added. 8 quick-save DONE. 9 NOT done. Also not done, as the builder says: the rubble
test still reads `Built.rubble`; anchor positions are pinned by hash only; `ground` on the ore silo not named.

**Re-pins**: every changed pin has a comment with its cause (center, l3, l4, l5 read line by line). The 42 files:
7 images (repainted), and all 35 glb because the five states of a structure share one image, so any changed
triangle in one state moves the charts and the UVs of all five; every structure has such a change (fallen boards:
center, factory, barracks; roof furniture: refinery; plant; radar; silo roof) plus the anchor rename. Six files
kept their byte size and still changed (UVs). The PR says this in one line, not per file: acceptable.

## 2. Fix build plan (builder on Opus medium, branch `wp/11.12l-6-structures-look`, same PR #260)

Rules for the round: no file under `assets/set_v6` changes (F5). Tests through the picker
(`SF_TEST_GPU=hardware python -I scripts/pick_tests.py --base origin/wp/11.12l-5-power-radar-silo --run --slot b`).
Keep mutation backups in a folder of your own (`scratchpad/<agent-id>/`), restore by file name, never `cp dir/*`.
Estimate: **4 hours** (steps 1-3 about 1 hour each with their runs, 4-6 one hour together). Expected pins to move:
none. If a step's measurement lands outside the stated bound, follow the "if not" line; do not loosen the bound.

**Step 1 - the checker's team count of the finished structures is pinned (F1).**
File `tools/sf_asset_check/tests/source_assets.rs`, after `no_committed_model_has_a_top_down_mask_finding` (ends
about line 150), modelled on `the_soldier_shows_its_mask_from_above_in_every_lod` right below it.
- New test `the_finished_v6_structures_show_their_worn_paint_from_above`: for the seven finished Meridian files
  (`set_v6/meridian_{construction_center,refinery,barracks,vehicle_factory,power_plant,radar,ore_silo}.glb`) take
  `Checker::embedded().check_path(..).facts.mask_top_share`; assert three levels, each `Some`; print them; assert
  every level >= 0.040; for the power plant and the radar assert each level inside a window of +-0.003 round the
  measured value (as the soldier test does) and name in a comment which level is under 0.05.
- Rewrite the comment at lines 121-126: the list holds two finished files since l6, why, and that the new test
  holds their numbers.
- If not: a level under 0.040 is a real loss of team colour; stop, report the numbers, change nothing.
- Proves: the list can no longer hide a collapse. Mutation: `TEAM_ALPHA_BELOW` 128 -> 64 in
  `crates/sf_render/src/texture.rs` (the faded texels at alpha 86 stop counting): the new test must fail. Restore.
- Expected (my estimate, not measured): plant about 5.3 / 5.6 / 4.6 %, radar about 5.2 / 5.7 / 6.2 %.

**Step 2 - the dE test under the game's lights (F2).**
File `tools/sf_model_gen/tests/fast/structures_v6.rs`, `every_pair_of_team_colours_stays_apart_on_every_structure`
and its doc (lines about 955-1015). sf_render is already a dependency of sf_model_gen.
- Load the four presets of `assets/config/light_look.ron` the way `crates/sf_render/tests/terrain_readability.rs`
  does (`shipped_pairs`), and use `sf_render::scene::Lighting::mute_team` (scene.rs:121) and `lit` (scene.rs:113)
  instead of the hand-written mute. Multiply the blended mean by the light before `lab`.
- Three cases per preset and structure, each over both colour sets:
  (a) a face looking up in the sun, `lit((0, 1, 0))`: assert >= 12.0 (estimate 14.4 / 12.8 / 13.1 / 13.1);
  (b) the same in a structure's shadow, ambient + sun x n.l x (1 - shadow.strength): assert >= 10.5, the owner's
      floor of decision 2 (estimate 11.8 / 10.7 / 10.9 / 10.9);
  (c) an upright face out of the sun, `ambient_for(0.0)`: `eprintln!` the number and assert >= 6.0, with the
      measured values in the comment (estimate 8.6 / 7.2 / 8.0 / 6.3).
- Doc: 12 pairs inside the two sets; a mean over the team texels of the image, not a rendered pixel; no grade, no
  haze, no zoom; drop the sentence that lighting can be left out. Same wording in `docs/rules/structures_v6.md`
  ("Identification") with the three rows of numbers, and one line under "Gaps": upright marks out of the sun do not
  tell the colour-blind vermilion from reddish purple.
- If not: only if (a) or (b) fails as measured, lower `team.paint.dirt_depth` 300 -> 200 in
  `assets/design/structures_v6.ron` (brighter undercoat, same mask), regenerate, re-pin the 7 image hashes and the
  literal in `the_shipped_file_has_these_numbers`, and say so in the PR. This is the one allowed regeneration
  (7 PNG, about 23 MB); the glb must come out byte-equal, check that with `git status`.
- Mutation: in the test, parse the presets from the RON text with `team_saturation: 0.9` replaced by `0.5`: case
  (a) must fail. Restore.

**Step 3 - the chute's fall is asserted on the piece (the dropped check).**
File `tools/sf_model_gen/tests/pins/structures_l5.rs`, in or right after
`the_ore_silo_breaks_the_shed_and_tears_one_silo` (lines 944-985). A world probe at the high end sees the shed
roof (the chute's high end, y 2700, sits at the shed's roof level 2600), which is why the builder's vertex probe
found nothing useful. Test the piece instead: build `yard::conveyor(&f.c.yard.conveyor, Lod(0), a, b, form, mats)`
(yard.rs:1075) with `(a, b) = o.chute_mm`:
- `Belt::Whole`: some vertex within 400 mm of `b` in x and z with y >= b.y - depth_mm - 100;
- `Belt::Fallen(o.bend_permille)`: no vertex within 600 mm of `b` in x and z above depth_mm + chord_mm + sag_mm;
  and the highest vertex of the piece is at most a.y + (b.y - a.y) x bend / 1000 + depth_mm + chord_mm.
Then the docstring's "the chute's high end is down" is true by test.
- If not: if the `Whole` case finds no vertex near `b`, the chute does not reach its high end in the shipped
  finished model: a geometry defect. Report it with the numbers in the PR; do not fix it in this round.
- Mutation: in `yard.rs` `Belt::Fallen`, `let end = [b[0], b[1], b[2]]`: the test must fail (the pins too). Restore.

**Step 4 - the game-side anchor test says what it covers (F4, text only).**
`crates/sf_game/src/fx.rs:2330-2377`: one sentence in the doc: the test mirrors the instancer's "first anchor with
the prefix" on level 0, and for fire it asks only that one exists (on the refinery that is `fx_fire_crusher`, an
anchor every refinery state carries; see `docs/rules/structures_v6.md`). No code change. No mutation needed.

**Step 5 - paperwork (F6).**
- `assets/LICENSES.md`: one row for `../docs/screenshots/wp11.12l-6/*.jpg` and its README, in the form of line 44.
- `docs/progress.md`: the 11.12l-6 note (what changed, the measured numbers of steps 1-2, what is left).
- `docs/rules/structures_v6.md:136` and `:304`: `fx_chimney_0` / `fx_chimney_i`; add under "Damage anchors": the
  work anchors (`fx_chimney`, `fx_steam`, `fx_dust`) are on foundations and scaffoldings too and `fx_fire_crusher`
  is on every refinery state; a reader must look at the state (to be settled in the anchor table, X3).
- `tools/sf_model_gen/src/v6/structures/probe.rs:148`: leave the name (the probe is not a shipped model), add a
  comment that it is the damage prefix on purpose, or rename it only if no pin moves.
- `structures_l5.rs:1008-1010`: "each over the harness's cut" -> say it is asserted for the plant.
- `scripts/test-tiers.tsv`, row `pins::structures_l5`: after WP0.12 the pins program runs as one, so write the
  workspace test step of run 50252173072 (15 min for the whole step) and that no per-module CI time exists.
- Dead commands: `docs/pipeline/likeness.md:9`, `crates/sf_render/tests/gpu/concept_views.rs:7`,
  `docs/rules/foliage_look.md:44`, `docs/rules/icons.md:165/179/197`, `docs/bench/README.md:157`, and the others
  of improvement-plan I1, to `--test <program> -- <module>::`. The same stale header lines in other
  `crates/sf_render/tests/gpu/*.rs` files belong to WP0.12's follow-up, not here.
- PR body: 12 pairs; item 6 partial with the lines left; the measured numbers of steps 1-3; the origin of the two
  stray files; #258's body gets the right M3 reason (an upright band adds 0 to a top-down share).
- Proof: `python -I scripts/pick_tests.py --check`, lint, the picker run.

**Step 6 - scratch hygiene (no commit).** Delete `scratchpad/keep/orig.rs`, `orig_r.rs` and `scratchpad/stray/`.

**Left for later packages, on purpose**
- F3, team colour on the heavy factory and barracks, and the brightness of the undercoat (the marks are dark more
  than muted): the l7 look pass, together with the rest of the Meridian set, one regeneration.
- F4, anchors: X3 (anchor table and "every anchor has a listed prefix" test); dropping work anchors from
  foundations and making `fx_fire_crusher` a heavy-state anchor in the same regeneration as owner decision 3 (1024
  images for the radar and ore silo, X2).
- Carrier tests for the radar awning and the l2/l3 structures, range checks for the unchecked l3-l5 fields, the
  remaining literals, the rubble test on the mesh, anchor positions, `ground` on the ore silo: X5 in the l7 PR.
- Structure marks in the readability sum (grade, haze, bloom, zoom, a rendered pixel): X1; it should take the three
  cases of step 2 as its structure rows.
- The fallen dish's pose; structures in the haze (I3, lane A); the first combined run with haze and bloom (I5).

## 3. Verdict

After this fix round the structures stack l0...l6 **may be merged into `join/look-v2`** (I4, merge commit from the
l6 tip). Nothing found breaks the build or is wrong in the game badly enough to hold it; the round closes the two
places where a pin hides a number (F1, F2) and the paperwork. What must be true first:
1. The new head of #260 has 9 of 9 checks green (lint with `--check`, workspace, game, both headless systems), and
   `git diff --stat bda33390 <new head> -- assets/set_v6` is empty, or it holds only the 7 images of step 2's
   fallback with their pins commented.
2. Steps 1-3 report measured numbers inside their bounds (or the stated "if not" was followed and reported).
3. The join has not moved, or it is merged into the branch once more first (today l6 holds d3058bb9: fast merge).
4. A short re-sweep of the fix commit (Fable low), then the reviewer's slice (b) "structures l0-l6 from the l6 tip"
   may run on the join; it is owed before join -> main, not before I4.
5. Accepted as known inside the join: F3, F4, F5 (148.8 MB of structure blobs enter the join's history), the
   structures drawn clear on hazed ground until I3, and that no run has haze, bloom and the v6 structures together
   until I5.

## Not verified
Anything that needs a run: the checker's real top-down shares (step 1's numbers are my estimate from texel counts),
the dE numbers with the project's own code and with the grade, the chute geometry, the look at game zoom beyond the
PR's own pictures (three viewed: plant before / after at zoom 12, the two-team base). Per-test CI seconds.
