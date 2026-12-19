# Pre-review sweep #255 (11.12l-4 refinery, head 778af537, base 0dd961e5 = l3) — Fable low, 18-12-2026, read-only

Method: git diff/show on the remote branches, gh pr view/checks, CI log of #252. Nothing built or run, no contact
sheet viewed. "Not verified" is said where so.

## CI
- #255 (run 50204241831) at the time of writing: lint, both headless jobs, checksums, headless-rest, save-economy,
  save-game pass; `test (workspace)` and `test (game)` still running. The lint pass means `pick_tests.py --check`
  accepts the six new rows.
- #252 (run 50192908003): FAIL in `test (workspace)`, three tests:
  1. `sf_model_gen --test design_sheets` `the_v6_categories_are_these_names_and_the_stubs_are_empty`
     (design_sheets.rs:222, left 18 right 5): fixed in #255 (count is now 4 * 6).
  2. `sf_model_gen --test structures_cloth` `the_pieces_paint_and_load` (structures_cloth.rs:512, external image
     URI refused by `load_glb`): fixed in #255 (`load_glb_in` with a temp folder).
  3. `sf_render --test terrain_readability`
     `every_shipped_light_keeps_the_three_limits_under_the_ambient_occlusion_at_its_measured_mean`: inherited; the
     join (J3c) is merged into #255 by 0cf8771d. Green only when the #255 workspace job finishes.
  So #252 cannot go green on its own; it merges together with #255 or needs the two test fixes picked back.
- #250 (run 50174548287): FAIL in `test (workspace)`, the terrain_readability test of point 3 only (earlier sweep).

## Merge 0cf8771d
`git show --remerge-diff 0cf8771d` is empty: no conflict was resolved by hand, nothing dropped. The join side brings
WP0.10 (picker, tiers, cargo-slot, ci.yml) and J3c.

## Sweep #252 items
- D1 (scaffolding top): fixed. The maximum is now taken over triangles wholly inside `built(..).volumes` (x/z), so
  the 4500 flag pole is out provided it stands outside every hut box (by the comment; not verified by a run).
- D2 (heavy factory): changed, but the new hall assert is probably as weak as the old one.
  `structures_l3.rs` ~565-580: `halls < c.eave_mm + c.rise_mm` (5900). The new per-level test in the same file pins
  the highest point inside the volumes of the heavy file at level 0 as 5840, so the assert passes by 60 mm, and one
  cell keeps its roof on purpose. Nothing shows that the finished model fails the same assert (if the vault's top
  inside the box is 5840 in the finished file too, the assert holds broken or not). Fix: assert the finished file's
  same measure is over the heavy one, or use the area form of `structures_l4.rs` (`rh * 2 < rf`).
  The stack stump (>= break, <= break + 500) and the barracks pole (>= 85 % of its height) are new and real;
  "its top lies on the ground" is still in a comment only.
- D3 (docstring): fixed, the text now says which states pass the finished one.
- D4 (literals): center and states.rs moved to RON (`construction_center.detail`, `states.site`,
  `states.build_aim_div`), pinned by `the_center_detail_numbers_are_these` and `the_site_numbers_are_these`. The
  factory and barracks literals stay, stated as a gap. See defect 2 below for the refinery.
- D5 (aims text): fixed (structures_v6.md:50 now says 85-90 and why).
- D6 (checker): fixed. `structures_l3.rs` and `structures_l4.rs` each have
  `the_engine_loads_the_files_and_the_checker_lists_its_warnings`: no Fail, every finding a Warn, the rule list
  pinned in order.
- D7 (exemption): fixed. `source_assets.rs` collects every file with `team-mask-top` and compares with an exact
  list of 15 (the refinery's damaged state is not in it).
- D8 (upload): fixed, loop over four stems; the test is still named
  `five_states_of_the_construction_center_upload_one_image`.
- D9 (levels): test added for factory and barracks (5840/4200/3282, 3838/3838/2040) and for the refinery
  (6550/6550/3561); level drops are in the doc. See defect 3.

## "All 24 files byte-equal after moving literals"
Holds by the tree: between l3 (0dd961e5) and part B (324974f9) the only binary changes under assets/set_v6 are the
six new refinery files; between part A (50063172) and part B the only change is
`meridian_refinery_heavily_damaged.glb` (1,418,296 -> 1,419,944 bytes). The center's and l3's hash pins are not
edited in the diff, and their tests compare a fresh run with the committed files, so the claim is proven once the
workspace job is green. (Exactly: 23 files equal and one re-pinned, as the body says further down.)

## The one re-pin
Refinery heavy, cause `states::broken`: the team candidates were cut with the level-0 cells while the body at level 2
is cut with the merged cells, leaving a tarp at 6290 over a house broken at 3561. Now both use `cut_cells`. Pinned by
`the_heavy_file_breaks_the_same_at_level_one_and_level_at_level_two` (l4, exact heights) and reported as a mutation.
The fix runs for every structure; that the center, factory and barracks did not move rests on their unchanged pins.
The shared PNG did not change although the heavy file did (plausible: the charts are the same; not verified).
Record re-pin in `structures_v6.rs`: refinery aim 100 -> 90 and tris (4700, 1700, 400) -> (6700, 2400, 450). As in
#252 the aims follow the measurement: the finished share is 68/71/80 under an aim of 90 ("runs out of candidates"),
the level-1 aim is the hard budget with 37 triangles left in the heavy state (2363).

## Dock position against `placement::exit_cell`
`exit_cell(PosX)` = (x + w, y + h / 2) (placement.rs:185). For 3 x 4 with 4000 mm cells and the model centred on the
footprint that is model (+8000, +2000): the test's arithmetic is right and the hopper's z middle is asserted equal.
The test reads `unit_defs.ron` as text for `exit_side: PosX` and the footprint. What it assumes and does not check:
that model +z is map +y in the game (the engine's convention is front +X, up +Y, right +Z, and the fog map samples
world.xz, so it is consistent by reading) and that structures are drawn unrotated. No game test puts a harvester on
the ramp. The PR body names the test `the_dock_ramp_lies_on_the_dock_row`; it is
`the_dock_ramp_meets_the_harvesters_dock_row`. The ramp's foot is asserted at x == 6000, y <= 10 on that row.

## Tier rows (778af537)
`structures_center`, `structures_l3`, `structures_l4`: `long pin`, why "ran >= 20 s locally ... no CI timing yet".
Plausible: each paints 2048 images for five states and compares with committed files; the #252 CI log can confirm
after the fact (not looked up per target). The header defines long by CI runs, so the why text is honest but outside
the definition; replace by the CI run number when #255's workspace job is done. `pin` selects them whenever
`tools/sf_model_gen/src/` or `assets/set_v6` changes, like `vehicles` and `props_v6`: intended by the table's own
rule, and right (the harness is shared, a states.rs edit can move any of the 24 files). Cost: three long targets on
every generator edit. `structures_v6` and `structures_cloth` are `fast` (cloth ran 0.22 s on CI; structures_v6 not
timed, it paints the probe: check its CI time). `structure_upload` gpu: right. The rows are appended after
`sf_fx_gen` instead of inside the sf_model_gen block (cosmetic). `sf_asset_check/source_assets` (fast, no pin) now
holds a measured list that depends on generated files; pre-existing pattern.

## Concrete defects
1. `tools/sf_model_gen/tests/structures_l3.rs` ~578 `assert!(halls < c.eave_mm + c.rise_mm)`: see D2 above.
2. `tools/sf_model_gen/src/v6/structures/refinery.rs`: the PR body says "numbers in RON" and the gaps name only the
   factory and barracks, but the recipe has the same kind of literals: plinth +-40 (118-119), parapet 200 (135-138),
   smoke anchor +400 (169), lean-to 80 and posts 100/60/160/40/80 (181-187), door light +300/+400 (195), torn silo
   +600 (240), 700/350 and seeds 71.., 120.., 119, 83.., 17/31/43 (245-250, 329-383), walkway `r * 6 / 10`, 60/20,
   rail 20/1000 (263-272), heap `5/10, 6/10, 7/10` (324-328), flood +200 (426), cloth 1250, (60, 40), 14 (467-478).
   Fix: move them to `refinery`/`yard` in the RON or list them under gaps in the PR body and structures_v6.md.
3. `structures_l3.rs` `the_heavy_files_break_the_same_at_level_one_and_level_at_level_two`: for the factory level 1
   is 4200 against 5840 at level 0, so the name and the doc comment ("level 1 breaks as level 0") are false for it,
   and the explanation is "by reading `yard::vault_roof`, not measured apart". In the game this is a roof that
   disappears at the first level switch. Fix: either keep the kept cell's vault at level 1 or name it as a level
   drop in the doc with the cause measured; rename the test.
4. `crates/sf_render/tests/structure_upload.rs`: test name still says the construction center; rename
   (`five_states_of_a_structure_upload_one_image`).
5. PR body: wrong test name for the dock (above); "all 24 files byte-equal" should read 23 + the re-pin.
6. Tier rows: why text names local runs; put the CI timing in once the job is done.

## Not verified
The contact sheets; the workspace and game jobs of #255; that the flag pole is outside the hut volumes; the game's
orientation of the refinery model; `check_l4` range coverage per field (one bad-value test exists, cases not
counted); start-up time with 20 structure files of set v6.
