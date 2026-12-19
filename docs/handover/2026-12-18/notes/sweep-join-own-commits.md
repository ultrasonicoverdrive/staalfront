# Sweep of the join's own work on `join/look-v2` (Fable low, 17-12-2026, read-only)

Head swept: 0aa027ef. Nothing built or run here; read from `git show`, `git show --cc`, the tree and the CI logs.
Scope: non-merge commits 9077899b, 685537bf, 31d29f4b (J2), ab31ce95, 7da8660f (J3), 0aa027ef (J3b) and the
hand-made parts of the merges f0adb351, e3089622, dde894b1, d03139f9, 869ef058, 716ca537, 6dbe8878, b832bf94.
`origin/main` is an ancestor of the join.

## 0. CI

| Run | Head | State |
|-----|------|-------|
| 50157041182 | 0aa027ef (J3b) | in progress when read: 13 jobs green, `test (ubuntu, workspace)` FAILED, `test (windows, workspace)` still running |
| 50144679557 | 7da8660f (J3) | cancelled; ubuntu workspace failed, everything else that finished was green |
| 50117146916 | 31d29f4b (J2) | failure (the two tests of join-j3-brief.md) |

Only failing test at 0aa027ef (ubuntu workspace, `-p sf_render --test terrain_readability`, 11 passed, 1 failed):
`every_shipped_light_keeps_the_three_limits_under_the_ambient_occlusion_at_its_measured_mean`
(terrain_readability.rs:1025): `overcast: {"body mean on water": 1}`; printed `overcast/ao 0.85: smallest body dE
12.0 (limit 12) ... 1 of 3060 cases`. This is the Veyran gunboat on water at 11.96 that the J3b commit message
names as still red. The same failure is to be expected on Windows (not finished when read).
Green at 0aa027ef on both systems: lint (so the determinism lint), headless, headless-rest, both save groups,
game (so `vehicle_trial_look`), and "headless checksums equal on Linux and Windows". The shadow exception test
passes on Linux with the re-pinned list. So the #244 merge moved no sim pin and the cross-OS checksums agree.

## 1. Rules the join changed or decided

### 1.1 Force fire has no contact term (7da8660f, `crates/sf_sim/src/weapons.rs:1407-1425`)
- `can_fire_at` calls `in_reach(w, d2, edge, Fx::ZERO)`. Used once, weapons.rs:1137 (the forced branch for
  `Order::AttackGround` / `Order::AttackProp`, via `Order::force_aim`, orders.rs:219-222).
- Consistent with arrival: orders.rs:765-769 walks to `weapon_range_of + edge`, no contact either. So a unit
  that arrived can fire, as before the merge. Force fire on a structure or unit is `Order::Attack` and keeps
  the contact rule (orders.rs:738-742, weapons.rs:1383; a structure counts body 0).
- Determinism: no risk. `Fx::ZERO`, fixed point only, no new state, nothing hashed changes. Lint and the
  cross-OS checksum job are green.
- Pinned: indirectly by `tools/sf_headless/tests/props.rs` (`the_force_fire_scenario_is_pinned`,
  `force_fire_fells_props_...`), green. No test pins the decision itself (range edge of a force-fire shot, or
  "arrived implies may fire" for a prop). A later change of one side only (arrival or fire check) would only
  show if the scenario happens to stand at the range edge.
- Not documented: `docs/rules/weapons.md:104-113` says one helper gives arrival, fire check and target choice
  and does not name the force-fire exception; the doc of `reach_to` (weapons.rs:1436-1441) says "Arrival, the
  fire check and target choice all measure with this". `docs/rules/props.md:137-138` does describe range to edge.
- Unverified risk (data only, no shipped case found): if the wider bodies of #244 keep a unit's middle farther
  from a blocking prop than `range + edge`, a force-fire order on that prop never arrives and never ends. Only
  a weapon shorter than the shooter's own body radius could hit this; the only such shipped weapon is the
  satchel charge (infantry, body 0.5). Not checked against path clearance code.
- The merge commit b832bf94 itself does not compile (`in_reach` with three arguments in `can_fire_at`); fixed
  one commit later in 7da8660f. Matters only for bisecting.

### 1.2 `terrain_readability` measures the paint (ab31ce95, `crates/sf_render/tests/terrain_readability.rs`)
- `texel_body` (:189-220): nine fixed barycentric samples per triangle (the centroids of the nine sub-triangles;
  checked, they are right), nearest texel, sRGB to linear, team texels (`BaseTexture::is_team_texel`) left out,
  face weight scaled by the non-team share. `body()` (:229-298) multiplies with the vertex colour and panics on a
  textured part without UVs.
- Guard `every_measured_model_is_measured_by_its_paint` (:388-423): every model has a texture or an off-white
  vertex colour; a textured body is more than dE 20 from white; exactly 14 textured models. Passes in CI.
- Small defect: the guard was inserted between the doc comment of `every_unit_reads_against_every_terrain_as_rendered`
  and that test. Lines :385-387 ("Both factions, every unit model ...") now head the guard's doc, and
  `every_unit_reads_...` (:425) has no doc.
- Nearest-texel sampling at 9 points is a coarse estimate for large triangles (LOD2) on a detailed texture; no
  test compares it with a full raster. Margins of 0.04 dE (11.96 against 12) are inside that uncertainty.
  Not measured here.

### 1.3 `vehicle_trial_look` (ab31ce95, `crates/sf_game/tests/vehicle_trial_look.rs:36-90`)
- Splits on `neutral_prop_`; every prop name must be a model stem of `PropLooks::shipped()` (after stripping
  `_heavily_damaged` / `_damaged`); count pinned at 40; the 16 vehicles as before. Green.
- One direction only: a look model missing from the pack is caught only through the count 40. Acceptable.

### 1.4 J2 engine fixes (685537bf, 31d29f4b)
- D1: doc only (`docs/rules/grade_look.md` names `frame_seed`). The seed-from-tick behaviour came with the
  engine lane. No runner test of the grain tick (still open, see 5).
- D2: `GearPhase.generation` (`crates/sf_render/src/instancing.rs:601-603`, :930-942; filled in
  `crates/sf_game/src/gear_book.rs:174`). Pinned by `a_reused_slot_does_not_inherit_the_dead_units_gear_phase`
  (`instancing/gear_tests.rs`). The test builds the phases by hand; nothing pins that `GearBook` passes the real
  generation (a `GearBook` that always wrote 0 would pass every test).
- D3: `the_icon_lies_over_the_death_flash` (`crates/sf_render/tests/grade_gpu.rs:350-385`) now proves the flash
  lights at least half the icon pixels without the icon. Strengthened.
- D4: `scratch()` has a per-process counter (`runner/save_tests.rs:45-53`), `replay_tests.rs:158` uses its own name.
- `replace_scene` light, grade and sun shadow pinned (`runner/scene_look_tests.rs:8-27`); shipped decal atlas and
  smoke flipbook read without fallback (:33-42); `crates/sf_render/tests/detail_asset.rs` loads the committed
  detail asset (the former `--ignored` test of #240/#241 is now a normal test).
- Merge 6dbe8878, instancing.rs:1427-1428: `posed_matrix(x, y, z, steps, drawn_size, m.fall_at(alpha))` with
  `drawn_size` and `slot` kept, as the join plan said. Pinned by
  `a_standing_unit_with_gear_has_the_matrix_of_the_engine_lane` for the standing pose only; a unit that has both
  a fall pose and gear is not pinned (no shipped model has both: props fall, vehicles have gear).

### 1.5 Bridge deck (0aa027ef, `assets/config/terrain_look.ron:97-109`)
- `color: (88, 40, 30)`, `minimap: (70, 34, 26)`. Pinned: `the_shipped_terrain_colours_are_pinned`
  (`crates/sf_render/src/terrain_look/tests.rs:459-466`), `the_minimap_colour_stays_near_the_look` (:312, within
  40 of the texture mean), `the_minimap_colours_are_clearly_different` (:336), and
  `crates/sf_render/tests/terrain_photo.rs:274` (minimap literal 70, 34, 26). All green on Linux.
- DEFECT, pipeline: `tools/terrain/build_tiles.py:126-129` `look_color()` reads `color:` of the type from
  `terrain_look.ron` and grades the photo tile onto it. After J3b a re-run grades `assets/terrain/bridge.png`
  onto (88, 40, 30): the sha in `assets/LICENSES.md:37` and `docs/pipeline/terrain.md:193` is no longer
  reproducible, and `terrain_photo.rs:302` (`d <= 0.5` against the minimap colour 70, 34, 26) would fail on the
  new tile (distance about 19). `assets/LICENSES.md:37` also still says "graded onto the bridge colour of
  `terrain_look.ron` (70, 34, 26)". Nothing in CI runs the script, so it stays hidden until someone rebuilds tiles.
- The photo deck (`--terrain-photo`, a dev switch; the default game draws the generated deck) keeps the dark
  colour. It carries 59 of the new shadow cases (see 1.6).
- Doc mismatch: the RON comment (:99) says the new deck is "within 3 dE of the photo deck";
  `docs/rules/terrain.md:149-150` says 2.8 to 4.2 dE.
- `docs/art-style.md:397` still lists the bridge look as (70, 34, 26) (column meaning not checked).
- `crates/sf_render/tests/bridge_look_pictures.rs` is new and `#[ignore]` (writes pictures only, stated). Licence
  row for `docs/screenshots/j3b/` is in `assets/LICENSES.md:726`.

### 1.6 Shadow exception list re-pinned (0aa027ef, terrain_readability.rs:936-970)
- Cause stated in the test comment and the commit. Totals per preset, old pins (white-box numbers on set v5) to
  new: neutral 5 -> 9, day 62 -> 90, overcast 2 -> 10, dusk 10 -> 32 (CI print: 9 / 90 / 10 / 32 of 3060, test green).
- New rows: `bridge_photo` body mean day 39, overcast 2, dusk 18, close share day 2 (the old rows were on
  `bridge`); water body mean neutral 1 -> 5, day 10 -> 8, overcast +6, dusk +4.
- The J3 brief (4.2 step 4) said: a list that grows a lot is reported before pinning. It was pinned in the same
  commit. No owner decision on this is recorded in the repo. The claim "every other shadow line is identical with
  old and new deck" has no committed proof (the J3 list by texture with the old deck was never committed).
- DEFECT, stale doc: `docs/rules/shadow_look.md:104` still says 5 / 62 / 2 / 10 of 3060 and "mostly ... grass,
  water and the bridge".
- `docs/progress.md` J3 note still says the three graded tests "stay red until paint, light or limit is decided";
  J3b changed that and wrote no progress entry (the commit touches no `docs/progress.md`).

### 1.7 Small rule and doc changes
- `tools/sf_model_gen/tests/wheeled.rs:191`: geometry team share band widened from `0.10..=0.18` to `0.08..=0.18`.
  A weakened test. Cause is in join-j3-brief.md 4.3 (sister tests and `docs/rules/vehicle_kit.md:150` say 8 to 18;
  measured 0.101 / 0.102) but not in the commit message or the progress note.
- `docs/rules/vehicle_kit.md:150` harvester triangles, `paint/detail.rs:320` thread counts,
  `runner/vehicle_look_tests.rs:111-116` barrel comment: doc fixes as briefed.
- `docs/rules/smoke_look.md:91-93`: `dust_puff` / `explosion_smoke` flipbooks are read by no code ("checked by
  grep"); not re-checked here.
- 9077899b: `docs/pipeline/rust_painter.md` renormalised to LF.

## 2. Conflict resolutions

Method: `git show --cc` per merge, plus a function-name comparison of the result against both parents for the
conflicted and the main auto-merged files (weapons, orders, targeting, save, world, instancing, runner, mission,
out.rs, design_sheets.rs, config.rs, tracked.rs, vehicles.rs, check.rs). No function or test of either parent is
missing from a result; no conflict markers in the tree; `#[ignore]` counts equal the first parent's in every merge.

Code conflicts, all resolved as a union:
- d03139f9 `tools/sf_model_gen/src/paint/out.rs`: `glb_bytes_with` gained the `detail` argument; `glb_bytes_crease`
  passes `None`, `glb_bytes_with_detail` goes through it. `v6/props/paint.rs` one-line call fix. `design_sheets.rs`
  12 + 15 -> 15 tests.
- 6dbe8878 `mission.rs` (props check and light check both kept), `runner.rs` (props and gear both kept, gear reset
  in `replace_scene`), `instancing.rs` (see 1.4), `lib.rs` (both exports).
- b832bf94 `weapons.rs`: adjacency only; the semantic part is 1.1.
- f0adb351 and dde894b1: no hand-made change.

Duplicated text from the doc resolutions (DEFECTS, no test catches them):
- e3089622: `assets/LICENSES.md:122` and `:124` are the same `matches/m2_ai.ron, matches/m2_duel.ron` row;
  `docs/progress.md:4475` and `:4647` both carry `### WP15.1a note (15-12-2026)`.
- 869ef058: `assets/LICENSES.md:577` and `:621` both describe `design/model_paint_vehicle.ron` (577 is the older
  WP11.12h text, 621 the WP11.12k text).
- b832bf94: `docs/progress.md:4479` and `:4949` both carry `### WP0.9 note (16-12-2026)`.
(The duplicate rows for `config/model_palette.ron`, `wp11.6a` and `restyle_v5` are already on main.)

Nothing dropped was found. Not compared line by line: the bodies of auto-merged functions outside the files above.

## 3. Tests weakened, ignored or re-pinned

| What | Where | Cause stated? |
|------|-------|---------------|
| Shadow exception list, 79 -> 141 cases | terrain_readability.rs:940-970 | yes (comment, commit); owner report skipped, docs stale (1.6) |
| Team share band 0.10 -> 0.08 | tools/sf_model_gen/tests/wheeled.rs:191 | only in the side brief |
| Terrain colour pin for the bridge | terrain_look/tests.rs:459-466 | yes |
| New ignored test | bridge_look_pictures.rs:32 | yes (pictures only) |
| Textured-name list split into vehicles and props | vehicle_trial_look.rs | yes |
No test was deleted. No limit (12 / 0.5 / 30) was changed. The AO test was not given an exception list.

## 4. Determinism in `sf_sim`

The join's only own change in `sf_sim` is the `Fx::ZERO` argument and a comment (weapons.rs:1415-1418). No float,
no HashMap, no clock, no I/O. The lint job and the cross-OS checksum job are green at 0aa027ef. The e3089622
merge had no hand-made `sf_sim` change.

## 5. Skipped items from the notes

Done since the notes: 4.1, 4.2 (measure, guard), all of 4.3 except the two below, `replace_scene` test, no-fallback
fx test, detail loader test un-ignored, D1-D4, CRLF, `dust_puff` / `explosion_smoke` named as unused in
`smoke_look.md`.

Still open:
1. AO test red: overcast, Veyran gunboat on water, 11.96 against 12 (owner decision: paint, light or limit).
2. Owner sign-off on the grown shadow list, and the photo deck at the old colour (59 shadow cases).
3. Doc numbers after the re-measure: `docs/rules/shadow_look.md:104`; progress note for J3b; the J3 brief also
   named `light_look.md`, `ao_look.md`, `terrain.md`, `docs/pipeline/terrain.md` (only `terrain.md` was touched;
   the others were not checked line by line here).
4. Unpinned: runner lines for the grain tick and the wind call (no test found by name).
5. Unpinned: the zero/NaN guard in `scene.wgsl` for a texel tilted on a dead UV axis (no test found; NaN tests
   exist only for gear data and the loader).
6. Unpinned: the "detail image over budget" branch in `tools/sf_asset_check/src/check.rs` (no test found in
   `tests/rules.rs`).
7. Gear and skin in one part: the refusal exists (`glb.rs:1310`, `:1386`); a test of it was not found (not searched fully).
8. Turret team triangles are still outside the stripe-width check (`tools/sf_model_gen/tests/tracked.rs:172-181`
   checks the hull only).
9. `docs/screenshots/wp11.11a-0/stats.txt` and grade sheets: refreshed by the engine merge, still no test that
   keeps them fresh.
10. Screenshots of wp11.12j, j2 and k (old stripe layouts) not retaken (not checked picture by picture).
11. Prop smoke port: no trace in `docs/rules` or `docs/progress.md`.
12. `tools/sf_model_gen/src/v6/vehicles.rs` "v5 geometry" sentence: gone (grep empty). Closed.
13. Paper work at the end of the join (stale PR bodies, #213 / #216 progress, close #236): orchestrator, not checked.
14. Reviewer notes to carry over: wind at game speed, gear phase and zoom history, matte team fragments in detail
    parts, the 30 MB PNG rewrite, review #234 / #242 by their own commits.

## 6. Could not verify
- Any measured number (nothing was run): the dE values of J3 / J3b, the "mutation fails the guard" claim, the
  "identical with old and new deck" claim.
- The Windows workspace job of run 50157041182 (still running).
- Whether path clearance of #244 can keep a short-range shooter out of reach of a prop (1.1).
- Line-by-line equality of auto-merged function bodies outside the listed files.
