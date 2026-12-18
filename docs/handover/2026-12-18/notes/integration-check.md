# Integration check look-v2 (onderzoeker, Fable low, 18-12-2026, read-only)

Method: `git fetch`, then git show / diff / merge-tree / grep and `gh`. No checkout, no cargo, nothing built or run.
The one thing run: `python -I scripts/pick_tests.py --check` on an extracted copy of a simulated merge tree in the
scratch folder, with a hand-made metadata file (see 1.2; cargo metadata was not called).
Marks: **BREAKS** (build or CI red), **WRONG** (wrong in the game), **RISK**, **COSMETIC**. "Not verified" is said where so.

Tips read
- `origin/main` 4aeb907f (#249 merged; NOT in the join: 1 commit ahead of it).
- `origin/join/look-v2` d3058bb9. Push run 50218197054: success on Linux and Windows (closes open-items A6).
- Engine: `origin/wp/11.11k-haze` 06aeaa67, `-l-bloom` 955ae818, `-k-2-haze-mask` da51a7be (9 behind the join);
  `wp/11.11p-dust-trails` exists only locally (worktree agent-ad3ce0dac24ad1f3a) at 93089467 = merge of the join plus
  the move of haze_gpu/bloom_gpu into the gpu program; no dust code yet. I used it as the engine tip.
- Structures: `origin/wp/11.12l-5-power-radar-silo` ac650390 (9 behind the join), `origin/wp/11.12l-6-structures-look`
  374a194c (PR #260, holds the join, 0 behind).

## 1. Merge reality

### 1.1 Textual (`git merge-tree --write-tree --name-only`)
| Merge | Result |
|---|---|
| main x join | clean |
| join x haze-mask da51a7be | CONFLICT `docs/progress.md`, `scripts/test-tiers.tsv` (old flat rows against the WP0.12 `gpu::` rows). Already resolved in the local dust-trails merge 93089467 |
| join x dust-trails 93089467 | clean (fast-forward) |
| join x l5 ac650390 | clean textually, but see 1.2 |
| join x l6 374a194c | clean (fast-forward) |
| haze-mask x l5 | CONFLICT `assets/LICENSES.md` |
| haze-mask x l6 | CONFLICT `assets/LICENSES.md`, `docs/progress.md`, `scripts/test-tiers.tsv` |
| **dust-trails 93089467 x l6 374a194c** (the real coming merge) | CONFLICT `assets/LICENSES.md` only (both append rows at the same place: keep both blocks). Auto-merged: `crates/sf_game/src/fx.rs`, `crates/sf_render/tests/gpu/main.rs`, `docs/progress.md`, `scripts/test-tiers.tsv` |

Files both lanes changed since the join (merge-base d3058bb9): only those five. Neither lane touches `crates/sf_sim`.

### 1.2 Semantic
1. **BREAKS (when main meets the join).** #249 on main adds the test target `crates/sf_data/tests/campaign.rs`. The
   join's `scripts/test-tiers.tsv` has 14 `sf_data` rows and none for `campaign`, so the lint step
   (`pick_tests.py --check`, ci.yml:71 on the join) fails on the first merge of main into the join, or of the join
   into main. Fix: row `sf_data	campaign	fast	-	-` in the merge commit. The four doc PRs #261-#264 (base main) add no
   test files. Not verified: whether `campaign.rs` (reads `unit_defs.ron`, the tech tree and unlock names) passes
   against the join's and l6's `unit_defs.ron`; only CI on the merged tip says.
2. **BREAKS (#260, now).** `tools/sf_asset_check/tests/source_assets.rs:155`
   `no_committed_model_has_a_top_down_mask_finding`: the exact list misses `set_v6/meridian_power_plant.glb` and
   `set_v6/meridian_radar.glb` (run 50243572901, job 154961696396; 28 files found, 26 listed). The look round changed
   the finished plant and radar so they now have the `team-mask-top` finding. Fix: add the two with the reason, or
   change the two models so the finished state stays clean (it was clean in l5: say which is meant).
3. `test-tiers.tsv` and moved test files on the simulated merge dust-trails x l6 (tree b55e42a4): the picker's
   `--check` answers "ok, 287 test targets and program modules, each listed once". So the two lanes' rows and `mod`
   lines fit. Caveat: my metadata was built from the Cargo.toml files by a 40-line script, not by cargo.
4. Second colour target of the scene pass (haze mask). Every scene-pass pipeline on the engine tip declares it:
   terrain (`terrain_gpu.rs:377`), cell overlay (`:324`), decals (`decal.rs:759`), contact shadow (`shadow.rs:210`),
   cutout (`renderer.rs:4013-4019` `cutout_target`), rigid/skinned/gear (`renderer.rs:4143-4149` `unit_target`),
   effects (`renderer.rs:4348` `untouched_target`), island (`haze_mask.rs:260`). One-target pipelines are all in
   their own passes (icons `renderer.rs:4279`, AO, bloom, grade, smoke, sf_ui, sf_cutscene). The structures lane adds
   no pipeline: its whole diff in `crates/sf_render/src` against the join is `glb.rs` (88 lines, sibling image
   loading). The join added none since the haze base (only WP0.10-0.12). So nothing is missing. **RISK** for later:
   dust trails (11.11p), particle v2 (q1), tufts (j2), lights/cones (r1) each add or change a scene-pass pipeline and
   must declare the second target; a missing one is a wgpu validation error at draw, so it fails loudly.
5. Shader layouts and uniform sizes: the structures lane changes none. `HazeParams` (208 bytes, pinned in
   `haze/tests.rs`), bloom and AO layouts are engine-lane only.
6. `light_look.ron` gained a required `bloom` block per preset (engine). The structures lane and #249 add no
   light-preset text, so nothing breaks. **RISK**: any later mission file or test text with its own light preset
   (10.5 campaign work on main, 11.11r2 night) fails to parse until it has `bloom`.
7. Licence list: textual conflict only (1.1). Not verified: whether a test compares LICENSES.md with the files on
   disk for `docs/screenshots/wp11.11k*`, `wp11.11l`, `wp11.12l-*` after the hand resolution.
8. Exact-list tests the structures lane extends (`source_assets`, `vehicle_trial_look`, `anim_tests` PAINTED_VEHICLES,
   `painted_vehicle_pictures`, `design_sheets`, `structure_upload`): the engine lane touches none of them.
9. **RISK (first combined run).** Haze and bloom are on by default in the game (`sf_game/src/args.rs:282-283`). The
   structures lane's sf_game picture tests (`damage_screenshot`, the l6 base pictures, `vehicle_trial_look`
   thresholds) were measured on a tree without haze, bloom or the mask. Each lane is green alone (#259: 9 pass; #260:
   game job passes); no run has both. The first is whichever lane merges the join second.

## 2. Cross-lane contracts

### 2.1 Structures and the haze mask: **WRONG**
Unchanged from sweep-259 defect 1, re-read on 93089467: `renderer.rs:2923-2924` sets `STATIC_CLEAR` only for the
`set_scene` meshes; `renderer.rs:2954` sets `unit_clear` for everything that comes through `upload_units`. The game
sends structures, rubble, wrecks, crates, ore fields and props through `upload_units` (`runner.rs:4055`; `set_scene`
gets only `scene_markers`, `runner.rs:1490`, `:3842`). So with the haze on, every building, ore patch and prop at the
top of the screen is drawn clear on hazed ground, with a hard edge and no island (structures have no contact shadow).
`docs/rules/haze_look.md:209` still says "Structures are hazed". With the seven v6 Meridian structures (8 x 12 m and
larger) this is the most visible cross-lane defect. Fix in 2.1 of the plan (per-slot "hazed" flag from the instancer's
`structure` motion and `ShadowClass::None`).

### 2.2 Structure anchors and the game's effects
- Damage smoke and fire: fixed on l6. Chimneys are now `fx_chimney_*`; every damaged state has an `fx_smoke*` anchor
  and every heavy state an `fx_fire*` anchor (`states.rs` `damage_anchors`), pinned by
  `sf_game/src/fx.rs:2330-2377` `the_damage_fx_takes_the_structures_own_damage_anchor_never_a_chimney`. #258's red
  test `a_structure_shot_up_shows_its_damaged_models_smoke_and_fire` is in the game job that passes on #260.
  So #258 can only go green from #260.
- **RISK**: `fx_chimney_*`, `fx_steam_*`, `fx_dust_chute` are read by nothing; `light_*` nodes are dropped by the
  loader (`glb.rs:222` keeps only `muzzle*` and `fx_*`). 11.11q2 (chimney smoke, steam) and 11.11r1 (lamps, cones)
  will need them; there is no table of anchor names both lanes agree on. If r1 expects other names or a direction
  (a cone needs an axis, an anchor today is a point), 35 structure files are regenerated and re-pinned.
- Bloom: the emissive class marker (alpha exactly 0 = glow) is made only by `effects::instance` and `tracer_dots`
  (sweep-257). Structures emit nothing yet; no conflict. **RISK** for 11.12s: the fx atlas is premultiplied, where
  flame texels have alpha near 0 and bright RGB. If q1 keeps "alpha 0 = glow class" on the instance colour while the
  texture alpha is also low, the two meanings of alpha meet in one shader; q1 must carry the class in its own field.
- Dust trails (not built): dust is smoke-class (alpha above 0), so it must not enter the bloom chain; it draws in
  the effects or smoke pass, so it writes nothing into the haze mask (`untouched_target`), which means dust over a
  unit's island is not hazed and dust over open ground takes the haze only if drawn in the smoke pass (which reads the
  haze uniform). Which pass it uses decides this; the plan must say it.

### 2.3 Team colour: no conflict found
l6 mutes in the texture (worn paint, soft mask edge; `structures/paint.rs` `team_paint`); the game still tints in the
one shader branch (`scene.wgsl` `fs_main`, the mute from `light_look.ron`). `crates/sf_render/src` is untouched by
l6, so vehicles, infantry, the minimap and selection are unaffected. **RISK**: structures are outside the
readability test by design (`terrain_readability.rs:60-93` takes Infantry, Vehicle, Vessel only); the only pin on
structure team colour is l6's own `every_pair_of_team_colours_stays_apart_on_every_structure` (>= 12 dE between
colours, not against the ground, and without haze).

### 2.4 Destruction lane and the v6 states
- Damage states: picked by file suffix next to the finished file (`build_stages.ron:14-15`, `damage.rs:371`,
  `roster.rs:2072-2100`). The seven Meridian structures name `set_v6/` in `unit_defs.ron`, so their v6 foundation,
  scaffolding, damaged and heavy files are used with no further wiring. Fits.
- **WRONG (look, until 11.14l)**: a destroyed v6 structure leaves `set_v5/neutral_rubble_<w>x<h>.glb`
  (`wrecks.ron:20-25`), the old style, and nothing uses the rubble lists the v6 recipes declare. The other four
  Meridian structures (defence tower, advanced defences, shipyard, decoy) and all eleven Veyran ones are still set_v5,
  so a base shows two styles side by side until l7/11.12m.
- The 28 scenario copies `assets/scenarios/*_defs/unit_defs.ron` name set_v4 models. The model field is never read
  by the simulation (the file's own header, `match_defs/unit_defs.ron:39`), so checksums are unaffected:
  **COSMETIC**, unless sf_game is started on such a defs folder (not verified whether any path does).

### 2.5 Shared 2048 image, checker, VRAM: **RISK**
- One 2048 image per structure = 22,369,620 bytes with mips (pinned, `structure_upload.rs:59-63`); the five states
  share it. No detail image on structures yet.
- Projection (arithmetic, not measured): 7 Meridian now = 157 MB. All 11 Meridian + 11 Veyran = 492 MB. If 11.12q
  later gives structures a detail image: 984 MB. The look-v2 plan's total (§13) is "about 200-270 MB new" and did not
  count structure images; with them the new total is about 700-760 MB, about 1.25 GB with structure detail images,
  against the 2 GB gate of 11.14m. Vehicle and neutral-object images come on top (sizes not read).
- No test or tool sums VRAM over everything the game loads; `sf_asset_check` budgets one model at a time. Whether
  the game uploads every set at start or only the factions in the match was not verified (sweep-255 asks the same for
  start-up time).
- Repo size: about 41 MB for seven structures; 22 structures is about 130 MB of binaries in git.

### 2.6 Terrain plan (11.12r, j1-j3)
- r ships files only and does not edit `terrain_look.ron`; j1 adds the `splat` section. The r tests hold the grass
  mix within 12 RGB of the type colour (81, 84, 27) and 50 RGB from every other minimap colour. **RISK**: the
  readability tests measure units against the type colours and the photo tiles, not against splat tiles; j1 must add
  the splat albedo means (and the contrast, 10-26 luma std) to `terrain_readability.rs`, or the limits are held
  against ground the game no longer draws.
- Tufts (j2) are cutout: cutout writes 0 into the haze mask (hazed) and has no test (sweep-259 defect 4). A tuft in
  front of a unit on its island then hazes part of the unit's pixels. Tracks (j3) are decals (`ColorWrites::empty`
  on the mask): fine.

### 2.7 Readability limits: where they are enforced
All in `crates/sf_render/tests/terrain_readability.rs` (line numbers on 93089467); limits 12 / 0.5 / 30 (`:37-46`).
| Test (line) | Includes |
|---|---|
| `every_unit_reads_against_every_terrain_as_rendered` (426), `no_unit_hides_in_the_texture_noise` (505), `the_team_stripes_read_against_every_terrain` (533) | paint and terrain only, ungraded |
| `every_shipped_light_with_its_grade_keeps_the_three_limits` (934) | light + grade |
| `..._in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases` (991) | sun shadow; 141 pinned misses (owner decision B1) |
| `the_gunboat_keeps_half_a_unit_over_the_body_limit_on_every_ground` (1052) | one model, 12.5 |
| `..._under_the_ambient_occlusion_at_its_measured_mean` (1095) | AO at 0.966; the floor 0.85 is a separate constant (1085) |
| `..._under_the_distance_haze` (1265), `..._at_21_to_9` (1277) | haze x island: with shipped numbers the amount is multiplied by 0, so these are the no-haze tests (sweep-259) |
| `the_far_ground_margins_are_reported` (1291) | report only; body dE 6.7-10.7, close share to 0.62: under the limits |
| `..._under_the_haze_and_the_bloom_halo` (1374) | plain light only, halo 0.0002; under the AO mean the budget is 0 |
Not in any test: dust, soft smoke, the island's fade ring, structures, splat tiles, night.
**Where the sum goes over**: each veil has its own budget against the same 12. A unit at the top of a 21:9 screen
under AO (floor 0.85), on the island's fade ring, within 128 px of an explosion and in a column's dust has four veils
at once; the tests give AO alone a margin of 0.1 dE on day (12.1) and give the haze its margin only by the island.
Bloom inside 128 px is 250 times its budget (sweep-257). **RISK**, owner decision 2 in the plan.

### 2.8 Frame cost and VRAM against the plan (look-v2 §13: GPU p99 <= 8 ms)
| Package | Budget typ / worst ms | Measured (busy laptop, 1600 x 900) |
|---|---|---|
| k haze | 0.1 / 0.3 | +0.09 mean, 0.07 p99 on the composite; haze-only pass not timed |
| k-2 mask | 0.3 over off; off <= 0.1 over parent | 0.34 mean, 0.54 p99; off against parent not measured: **over budget** |
| l bloom | 0.25 / 0.45 | 0.03 mean over all frames; no explosion frame measured |
| i AO, h normal maps | 0.9 / 1.2, 0.2 / 0.4 | not re-read here |
Engine targets VRAM: AO 6 MB, bloom 2.74 MB, haze mask 10.4 MB (design said 7.2). Gate G2 (bench at 1,000 and 5,000
units) is still owed, so no sum is a measured sum. **RISK**.

### 2.9 Determinism
No diff under `crates/sf_sim` on either stack. Presentation reads the snapshot only; nothing found that writes sim
state. Carried over (not re-checked): wind runs at game speed and gear phase depends on zoom history (picture only).
`scripts/check-sim-determinism.sh` runs in lint.

### 2.10 Test tiers and the picker
- Engine: fixed in 93089467 (haze_gpu, bloom_gpu moved, rows `gpu::`). Structures: fixed in 27d9758b. The merged
  tree passes `--check` (1.2.3). Until those tips are merged, #253, #257, #259 (engine) and #247-#258 (structures)
  each fail `--check` or conflict if merged into the join on their own: they can only land through their stack tip.
- **COSMETIC**: live docs still give commands that no longer exist, e.g. `docs/bench/README.md:157`,
  `docs/rules/foliage_look.md:44`, `docs/rules/icons.md:165, 179, 197` (sweep-256 defect 2, open on l6).
- Picker holes of sweep-256 (a `#[test]` in a program root is in no unit) are open (`pick_tests.py:214-236`).

## 3. Process state
| PR | CI | Why | Goes green from |
|---|---|---|---|
| #247 | no result (conflicts with the join in progress.md) | - | stack tip |
| #248 | game + workspace red | inherited join tests, later fixed | #255 or later |
| #250, #252 | workspace red | readability AO test (join J3c), design_sheets, structures_cloth | #255 |
| #255 | green | | |
| #258 | game red | damage smoke test, chimney anchor | #260 |
| #260 | workspace red | source_assets list, 1.2.2 | its own fix |
| #253, #257, #259 | green, but predate WP0.12 | merge needs the tier move | 11.11p (93089467, not pushed) |
| #254 | red on Windows | run 50215213662 at 84900e60 was cancelled; superseded by #256 | #256 (24 pass) |
| #256, #246 | green | #254/#256 are already inside the join | - |
| #261-#264 | pending | doc PRs on main | - |
- Stale bases: 31 PRs (#211-#246) are inside the join; #254 and #256 too (the join head is #256's head). They stay
  open until the join lands. #247/#248/#250/#252/#255/#258 are ancestors of #260.
- Stale bodies: the list of open-items D stands (not re-read). New: #256 body (wrong open-branch list, "58" tests,
  "14 min"), #259 body ("0 for statics"), #258 body (M3 reason).
- Closed, unmerged PR branches still on the remote: `wp/11.14e-props-in-game` (#229), `wp/11.16-test-opt-level`
  (#236). 268 remote heads in all.
- PLAN.md names none of 11.11h-r, 11.12g-v, 11.13, 11.14 (grep on main and the join): the final review has no
  package list in the repo.
- Size the final review faces: main...join 784 files, +75,150 -926 (409 files, +68,031 outside binaries and
  pictures; 192 commits). Engine stack on top: 91 files, +6,462. Structures stack on top: 217 files, +19,254
  (51 code/config/doc files, +19,161). One review of 100,000 lines is not reviewable; see the end game in the plan.

## Not verified
Anything that needs a run: the combined tip's tests, the campaign test on the join, costs, VRAM in use, pictures.
The dust-trails code (not written yet). PR bodies beyond the ones named. Whether structure images load per match.
