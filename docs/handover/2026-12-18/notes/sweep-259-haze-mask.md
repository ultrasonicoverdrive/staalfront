# Sweep PR #259 wp/11.11k-2-haze-mask (head da51a7be, base origin/wp/11.11l-bloom)

Read-only, 18-12-2026. Read with git show/diff; no cargo, nothing run. Two screenshots of the PR looked at.

## Concrete defects (builder, before review)

1. **In the game, structures and every other non-unit model are NOT hazed; only the test's "static box" is.**
   `renderer.rs:2924` sets `STATIC_CLEAR` (0) only for `self.draws` (what `set_scene` uploads); `renderer.rs:2954` sets
   `unit_clear` (1) for everything in `self.dynamic`. In sf_game `set_scene` is called only with `scene_markers()`
   (`runner.rs:1490`, `:3842`; empty when fog is on, `runner.rs:1444`); structures, rubble, wrecks, crates, ore
   fields, props all come through `upload_units(&self.instancer)` (`runner.rs:4055`; `instancing.rs:108` `structure: bool`
   is a motion of the same instancer). So they write mask 1: clear of haze. Structures and `ShadowClass::None` objects have
   no contact shadow (`roster.rs:373-383`, "A structure gets none ... the instancer skips it"), so no island either: an
   unhazed building or ore patch on hazed ground with a hard edge. `docs/rules/haze_look.md:57` and `:209` ("Structures
   are hazed, team colour included") and the PR text ("0 for statics") are false for the game.
   `a_structure_on_an_island_is_hazed_and_a_unit_is_not` passes because it uses `set_scene`, a path the game does not
   use for structures. Smallest fix: a per-mesh (or per-slot) "hazed" flag from the instancer (structure motions, objects
   without a shadow), and `set_blend_constant` per group in the three dynamic loops; a GPU test through `upload_units`
   with a structure motion. Or: state it as the rule (structures clear) and correct doc, PR text and test name; then the
   owner decides.
2. **No island test runs with the occlusion on.** `island_scene` never calls `set_ao`, so all island tests go through
   `HazeGpu` (`fs_haze_only`). The game's normal path at near zoom is `CompositeGpu` (`fs_both`, `composite.rs` binding 7).
   A wrong or stale mask view there (after `set_msaa`/`resize`) fails nothing: the only AO+haze tests have no units
   (`haze_gpu.rs:550-560`, golden). Fix: run `island_exact` once more with `set_ao(Some(..))` on both sides (and once after
   `set_msaa(4)` on a live renderer / a resize).
3. **Cost is over the budget and the PR does not say so.** Measured on minus off: 0.34 ms mean, 0.54 ms p99 (haze_look.md
   cost section). Design budget (haze-visible-design.md, "Measurements"): at most 0.3 ms mean over off, and haze-off at most
   0.1 ms over the parent; engine-upgrades-plan.md row 11.11k: 0.1 / 0.25. Haze-off against the parent was not measured at
   all (admitted gap), though with the haze off the MSAA mask is still cleared every frame and every rigid/skinned/gear/
   cutout draw still blends into it (8.3 MB of samples at 1080p MSAA 4). Fix: measure off against the parent (three
   alternating runs) and state both numbers against the budget in the PR text.
4. **Cutout writing 0 has no test and no mutation** (design mutation list: "cutout not writing 0"). `fs_cutout` /
   `fs_cutout_a2c` returning 1.0 fails nothing. Fix: one GPU case with a foliage mesh over an island (or list it as not
   pinned in the mutation table, it is only under Gaps as "not built").
5. **The far-ground report is thinner than designed and than the PR text suggests.** `the_far_ground_margins_are_reported`
   (`terrain_readability.rs`) measures only: plain, 16:9, the single worst amount 0.256. Not 21:9 (0.3016), not under the
   occlusion, not the 8 amounts of the design (dE is not monotone in the amount: the ground can pass closest to the unit at
   a lower haze). The pinned minimum may not be the minimum. Fix: loop the amounts (and 21:9) and pin the smallest.
6. Screenshots do not show what the PR says. `game_day_zoom0.12_haze_on/off.jpg`: off is tick 330, on is tick 324 (not the
   same frame), HUD says 6 to 7 fps, and the crowd is so dense that the islands cover the top of the screen: no haze is
   visible in the pair. Fix: one pair at the same tick with open ground in the top third (the design asked for a mixed
   army in the top third and a 400 % crop of an island edge; neither is there).

## Reviewer brief

- **Readability asserts.** The three limit constants are untouched (12 / 0.5 / 30). The two "reported" tests were replaced:
  `the_haze_and_the_margins_at_21_to_9_are_reported` -> `every_shipped_light_keeps_the_three_limits_under_the_distance_haze_at_21_to_9`
  (real asserts, worst pinned 0.3016); `the_haze_and_the_occlusion_floor_together_are_reported` (body dE > 10.5, stripe,
  share at ao 0.85 under the full corner haze) -> removed; ao 0.85 is now a third case inside the island tests, and
  `the_far_ground_margins_are_reported` is new. BUT: `island_cases` gives ground amount `worst * (1 - clear_strength)` = 0
  and unit amount `worst * share` = 0. With the shipped numbers the "under the distance haze" tests are numerically the
  no-haze tests; the pinned 0.2561 is multiplied by 0. They cannot fail for any haze colour or `near` value; they bite only
  when `share` or `clear_strength` move. The same holds for the bloom halo test (only `add` is left). So the haze colours
  (dusk raised to 0.32, 0.24, 0.20 / 0.40, 0.24, 0.14 from the design's 0.20, 0.15, 0.14) are "inside the limits" only
  vacuously; what pins them is the sf_data literal test and the far-ground pin (dusk 10.68 +- 0.1).
- **What the owner's limit covers in the test:** the unit against ground with haze exactly 0, that is the flat part of
  the island: `half * 1.25 + 1.0 m` from the unit's middle on each axis (half = contact shadow half extents). The fade
  ring out to `half * 2.5 + 2.0 m` (ground between 0 and full haze) is measured by nothing; beyond it is the far-ground
  report (body dE 6.7 to 10.7, under 12; close share up to 0.62, over 0.5).
- **What a player sees at the top of the screen:** the unit and about a metre of ground round its footprint look as with
  the haze off; from there the ground fades over one to a few metres into ground hazed by up to 0.26 (16:9) or 0.30 (21:9).
  The island is centred on the footprint, not shifted up the screen: at pitch 45 a 2.4 m turret top or a 1.8 m man's head
  projects about its own height behind the footprint, so (my arithmetic, not measured) the upper silhouette of infantry
  and of a tank seen side-on lies against ring ground, not against clear ground. In a crowd the islands merge and the haze
  is parted over the whole group (see the screenshot). Owner decision; the doc says the reading plainly (haze_look.md
  "Far ground, reported, not held").
- **Loosened or changed asserts against the base:** `haze/tests.rs` `far_only > near_only` dropped to `far_only > 0`
  (follows the numbers); sf_data edge list lost `("reach: 3.0", "reach: 1.0")` (the shipped value is now the edge);
  `a_unit_in_the_haze_keeps_its_colour_contrast...` keeps its asserts, focus 11.2 -> 19.5 so the light case stays under
  0.04, and it now speaks of a static box; value pins in `the_shipped_numbers_give_these_values` re-pinned for the new
  `near`. Design test 6 "rows from the centre down equal" became "centre column below the centre + rows >= 900"; the side
  haze between rows 540 and 889 is in a comment only: where the haze starts at the sides and how much it is there is not
  pinned, and not looked at for 21:9 (reaches lower there).
- **Haze off = old picture.** Every pipeline drawn in the scene pass has the second target: terrain, cell overlay, decals,
  contact shadows, effects with `ColorWrites::empty()` and no shader output; rigid/skinned/gear (one builder,
  `build_pipeline_of`) `unit_target`; cutout `cutout_target`; island colour 0 empty. None forgotten (a missing one is a
  wgpu validation error at draw, so the suites would fail). Smoke, bloom emissive, AO, grade, icons, sf_ui, sf_cutscene
  have their own passes with one target: untouched. The target is NOT absent when off: attached, cleared, written by the
  model pipelines, `StoreOp::Discard`, no resolve. Colour 0 is unaffected by construction; `off_is_the_old_picture...`
  compares within one build, the unchanged goldens (msaa_gpu, ao_gpu) carry the claim against the parent. Not verified:
  whether wgpu re-clears the discarded one-sample mask each frame when it is bound by the AO composite while the haze is
  off (samples 1, AO on); empty-write-mask target without fragment output on GL/Metal (only run on this Vulkan/DX card and
  CI lavapipe).
- **Blend constant.** Only `UNIT_BLEND` uses `BlendFactor::Constant` (grep); nothing else in the pass depends on it. Set
  twice a frame, also when the haze is off. The islands are drawn before the first set and do not use it.
- **MSAA.** Mask at the scene's sample count, resolve only while the haze is on, composite reads the resolve (average), the
  depth is sample 0. `..._under_msaa_4` asserts every unit pixel bit for bit, edges included.
- **Deviations.** Islands not depth tested (`CompareFunction::Always`; the design said depth tested): an island behind a
  hill clears the hill. Statics overwrite islands: in the game that is only the world markers (see defect 1), so the bridge
  case as written does not occur; a structure in front of an island overwrites it with 1 (clear), the opposite of the doc.
  Units without a contact shadow: structures, `ShadowClass::None` (ore fields, hp 0 objects), everything when
  `shadow_look.ron` is off, wrecks/debris as far as they get none (not checked per kind). Infantry, vehicles, vessels have
  one. Aircraft: none exist. Not built: tree over unit, shroud/island overlap, infantry island, stripe apart.
- **Golden `haze_256.png`:** scene has statics only, cause is the new `near` and colours; the builder's "0 of 65536 with the
  old numbers" is the right kind of proof, not re-run here.
- **CRLF:** every blob at base, f0f6a4b3 and head has 0 CR bytes (haze_look.ron, light_look.ron, haze_island.wgsl,
  haze_look.md, haze_mask.rs); `.gitattributes` has `*.ron text eol=lf`. The CRLF was in the builder's working copy only.
- **VRAM:** 1920*1080*(4+1) = 10 368 000 bytes, pinned in `haze_mask::tests`; allocated always, also with the haze off (the
  design estimated 7.2 MB). Against B10's 2 GB it is small.
- **Mutations:** the five named tests exist. Not mutated: `unit_clear` to 0, islands drawn while off, cutout (defect 4),
  mask in `fs_both` (defect 2).
- **Bloom items of sweep 257:** 1 (14 x 64 px, two explosions) done; 2 (21:9 pin) done by the replacement test; 3 (24 px
  dot, ratio 36 within 20 %) done; 4 (one `HALO_BUDGET`) done; 5 (no-glow with MSAA 4, haze, AO, bleach, smoke) done;
  the AO-mean case in the halo test added; `DOWNSCALE` text test added.
- **Tiers:** no new test binary; `scripts/test-tiers.tsv` rows for haze_gpu, bloom_gpu, terrain_readability exist and are
  unchanged. `sf_sim`, scripts and `.github` are not in the diff.

## CI

- #259: lint, headless (both), headless-rest, save-economy, save-game pass; `test (workspace)` and `test (game)` still
  pending at the time of writing.
- #258: all pass except `test (ubuntu-latest, game)`: `a_structure_shot_up_shows_its_damaged_models_smoke_and_fire`
  (`crates/sf_game/tests/damage_screenshot.rs:680`, "meridian: smoke is drawn (0)").
