# Re-sweep PR #260 fix round 1 (head 90bfacf5, on bda33390) - onderzoeker, Fable low, 18-12-2026, read-only

Method: git fetch, git diff/show/grep/merge-tree, gh. No checkout, no cargo. The one thing run: `pick_tests.py --check`
(python, read-only) on a `git archive` of the merged tree in the scratch folder. No test was run by me; the builder's
mutation runs are not verified (the commit messages do not show them).

## 1. The six plan steps
1. Checker shares: DONE. `sf_asset_check` `the_finished_v6_structures_show_their_worn_paint_from_above`: 7 finished
   files, 3 levels each `Some`, every level >= 0.040, plant (5.36/5.70/4.66 %) and radar (4.97/5.32/5.79 %) inside
   +-0.003. Real: a loss of more than 0.3 points on either listed file fails; the five unlisted ones fail through
   `assert_eq!(top, want_top)` the moment a level drops under 5 %. Lowest margin to the 4 % floor: plant level 2, 0.66.
2. dE test: DONE, changed from the plan (see section 2).
3. Chute: DONE. `pins::structures_l5::the_ore_silo_chute_falls_at_its_high_end` on `yard::conveyor` with the silo's
   numbers. Bounds from the RON (depth 700, chord 45, sag 900, bend 450): whole >= 1900 (measured 2740); fallen top
   <= 2400 (1695); fallen near b <= 1645 (1296). The plan's mutation (`end = b`) puts both near 2740: fails. Weak spot,
   small: `near(Fallen).unwrap_or(0)` passes if no vertex is near b at all.
4. fx.rs doc sentence: DONE, text only.
5. Paperwork: DONE (LICENSES row, progress note, structures_v6.md lines 136/304 and anchors paragraph, probe comment,
   l5 docstring, tier row text, dead commands in 8 docs). PR body not read.
6. Scratch hygiene: not checkable from git.

## 2. Team dE test (`fast::structures_v6::every_pair_of_team_colours_stays_apart_on_every_structure`)
- Production path: yes, as CPU code. `LightLook::parse` of the shipped `light_look.ron`, `GradeLook::embedded`,
  `Lighting::from_params/lit/ambient_for/mute_team` (scene.rs:94-127), `SunShadow::from_params/in_full_shadow`
  (sun_shadow.rs:39-62), `sf_render::grade::grade` (grade.rs:128). These are the CPU copies of the shaders; the GPU
  is held to `grade()` by `gpu::grade_gpu` (2/255) and to the others by their own tests. The texel blend
  `mix(texel, player x luma, mask)` is still written by hand in the test. Not a rendered pixel (said in doc and test).
- Pin: 12 numbers, +-0.05 on values 4.53 to 14.41. Any change of a preset's light, mute, shadow strength, grade, a
  player colour or one of the 7 images moves at least one number by more than that: catches a regression in both
  directions. No floor is asserted, so a re-pin can lower it: only review guards that.
- Honest: yes. `docs/rules/structures_v6.md` "Identification" has the 4x3 table and the ungraded rows; "Gaps" says
  12 on a sun-lit roof holds only under neutral, 10.5 in shadow only under neutral, and names day upright 5.81 and
  dusk upright 4.53. The const's doc and progress.md say the same. Arithmetic of "grade takes 1.4 to 2.3 dE" checks.
- Cosmetic: the test name still says "stays apart" while it asserts no floor. Rename with the flag round.

## 3. Scope
- `assets/set_v6`: 0 files changed. No assertion removed or widened elsewhere (the old `DE_MIN 12` assert is
  replaced by the 12 pins: the accepted change). 19 files, all inside the plan.
- Cargo.lock: one line, the edge `sf_data` under sf_model_gen. Cargo.toml: one dev-dependency, path crate.
- Tier file: one row's note text; no row added or removed (no new test file).
- `--check` on the merged tree (tip + join): ok, 286 targets.

## 4. CI (18-12, at time of writing)
- #260 (90bfacf5): 7 pass, `test (game)` and `test (workspace)` still pending. No failure.
- #247 l0 (0a915318): no checks reported, mergeable UNKNOWN.
- #248 l1: game FAIL, workspace FAIL. #250 l2: workspace FAIL. #252 l3: workspace FAIL. #255 l4: 9/9 pass.
  #258 l5: game FAIL. Runs unchanged since the fix plan; failing test names as listed there (section 0), all
  fixed further up the stack. Not re-read from the logs.

## 5. Merge with `origin/join/look-v2` (b07b36fa)
The tip holds join d3058bb9; the join is 8 commits ahead (WP0.13: main merged in, picker, doc fixes).
`git merge-tree --write-tree`: ONE conflict, `docs/progress.md` (both sides appended a note at the end of the
file: keep both, l6 note and WP0.13 note). Auto-merged: LICENSES.md, conventions.md, test-tiers.tsv. The join's 8
commits touch no light, grade, unit-colour or set_v6 file, so the dE and share pins hold after the merge.

## Verdict
Yes: the stack l0...l6 may go into `join/look-v2` from the l6 tip, once the two pending jobs of #260 are green.
While merging the orchestrator must:
1. Wait for `test (game)` and `test (workspace)` on 90bfacf5.
2. Merge the join into the tip (or the tip into the join) by merge commit; resolve `docs/progress.md` by keeping
   both notes; run `python -I scripts/pick_tests.py --check`; let CI run on the result before pushing the join.
3. Merge only through the tip: #248, #250, #252, #258 are red on their own heads; #247 has no checks.
4. Carry as known gaps into the join: graded team dE under the floors (flag round next), F3, F4, F5 (148.8 MB).
5. Reviewer slice (b) on the join afterwards; it is owed before join -> main.
