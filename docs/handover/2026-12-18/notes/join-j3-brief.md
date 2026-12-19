# Join J3 fix brief, from the first full CI run (Fable low, 17-12-2026, read-only)

Run 50117146916, `join/look-v2` at 31d29f4b, `--no-fail-fast`, Linux and Windows. Nothing compiled or run here;
everything below is read from the CI log and from the code at 31d29f4b.

## 1. What failed

Only two tests fail, each on both systems, with identical messages. Every other test binary passed
(workspace: 187 binaries per system, game: 54 per system; sf_game lib 881 passed on both).

| # | Jobs | Binary | Test | Where |
|---|------|--------|------|-------|
| A | test (ubuntu, workspace), test (windows, workspace) | `-p sf_render --test terrain_readability` (10 passed, 1 failed) | `every_shipped_light_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases` | `crates/sf_render/tests/terrain_readability.rs:877` |
| B | test (ubuntu, game), test (windows, game) | `-p sf_game --test vehicle_trial_look` (3 passed, 1 failed) | `without_the_flag_the_textured_role_models_are_the_painted_vehicles_of_set_v6` | `crates/sf_game/tests/vehicle_trial_look.rs:46` |

A, message: `assertion left == right failed: the cases under a limit in shadow changed`. Found (left) against
pinned (right), only these four rows differ, the other 21 rows are equal:
- `("neutral", "body mean on water", 1)` pinned, not found
- `("day", "body mean on bridge", 9)` pinned, found 7
- `("day", "body mean on water", 10)` pinned, found 2
- `("day", "close share on water", 2)` pinned, not found
Printed by the same run: `dusk/shade: smallest body dE 10.1 (limit 12), largest close share 0.53 (limit 0.5),
smallest stripe dE 31.0 (limit 30); 10 of 3060 cases under a limit`.

B, message: `assertion left == right failed`. Found 56 names: the 16 pinned vehicles plus 40 `neutral_prop_*`
(broadleaf, fence, hedge, house_large, house_small, pine, sandbag_wall, sapling, stone_wall each in 4 states
plain/damaged/fallen/heavily_damaged; cliff, rock_large, rock_small, tank_trap one each). Pinned: the 16 vehicles.

The many other `panicked at` lines in the log (sf_model_gen config.rs, gpu.rs:379, renderer.rs:3318, replan.rs:262,
writer.rs:282, sim_thread.rs:1745) belong to tests that expect the panic; all of those passed.

## 2. Cause and kind

### B: stale test, change the assumption (certain)
The props lane added 40 textured prop models to the roster pack (5e42938e, WP11.12o). The lib test
`runner::anim_tests::the_default_game_draws_exactly_the_painted_vehicles_textured` (anim_tests.rs:268) was already
taught: it splits the names on the prefix `neutral_prop_` and compares against `PAINTED_VEHICLES` and
`PAINTED_PROPS`; it passes on both systems. The integration test `tests/vehicle_trial_look.rs` (last touched by
9334d160, WP11.12b) was not. No bug in the game.

### A: NOT a plain re-pin. The test is blind to the paint of set v6 (test assumption, and it hides a possible real miss)
- The pins were measured on the engine lane (f9eabdbd, WP11.11c). At the engine tip 9925e5a0 `unit_defs.ron` names
  set v5 for all vehicles (49 x set_v5, no set_v6 directory at all). On the join the 16 vehicle and vessel roles
  name set v6; of the 27 Meridian/Veyran unit models the test measures, 14 are now set v6 (12 infantry stay set v3).
- `body()` (terrain_readability.rs:177-227) takes a face's colour from the vertex colours only
  (`v[i].color`), and skips a face only if its vertex team weight is over 0.
- A painted v6 file has one material `<stem>_painted` with a base-colour texture, no base colour factor and no
  `COLOR_0` (`tools/sf_model_gen/src/paint/out.rs:262`, `glb_bytes` passes `None` for the colour). The loader gives
  such a mesh vertex colour = factor = white, team weight 0 (`crates/sf_render/src/glb.rs:1104-1106`); the drawn
  colour is texture x vertex colour (glb.rs:44), the team region is the texture's alpha.
- So for 14 of 27 models the test now measures a white body, with the team stripe counted as body. White is far
  from water and bridge, which explains exactly the rows that shrank; the grass rows (infantry, set v3) are
  unchanged. Not verified by running; read from the code only.
- The same holds for the tests in this file that PASS and share `body()`/`graded_margins`:
  `every_shipped_light_with_its_grade_keeps_the_three_limits`,
  `every_shipped_light_keeps_the_three_limits_under_the_ambient_occlusion_at_its_measured_mean`,
  `no_unit_hides_in_the_texture_noise`, `graded_readability_report`, and the ungraded tests above them. For the
  painted vehicles they currently prove nothing.
- Kind: test assumption to change first, then re-measure. Whether the painted vehicles really keep the three
  limits is unknown until then. A real miss outside shadow is an owner decision (the join plan already says so),
  not something to pin away.
- Could not tell: the real numbers of the painted models; whether other tests (`tools/sf_model_gen/tests/shade.rs`,
  `models.rs`, which mention readability) already measure the painted texture.

## 3. Linux against Windows
No difference. Both failures have byte-identical left and right lists on both systems (compared in the log).
Only the run times differ (sf_game lib 227 s against 593 s; terrain_readability 66 s against 79 s). The two
tests with the shared scratch name passed on both; no flake seen in this run.

## 4. Fix brief (builder on Opus low, branch `join/look-v2`, package J3)

Order: 4.1 first (small, certain), then 4.2 (measure once, then every pin in that file), then 4.3 and 4.4.

### 4.1 `crates/sf_game/tests/vehicle_trial_look.rs`
1. In `without_the_flag_...` split the textured names like anim_tests.rs:268 does: names starting with
   `neutral_prop_` against the prop list, the rest against the 16 vehicles.
2. Do not copy the 40 names a third time if it can be avoided: derive the expected prop names from
   `PropLooks::shipped()` (the model files of every look and piece), or assert that every prop name comes from
   there and that the count is 40. `PAINTED_PROPS` in anim_tests.rs is private to the lib tests.
3. Fix the module doc (lines 1-4: "the only textured models ... are the 16 painted vehicles") and the test name
   if it no longer fits.
4. Check `with_the_flag_...` in the same file still says what it means (it passes; it compares plain against
   trial, so props cancel out).

### 4.2 `crates/sf_render/tests/terrain_readability.rs`
Measure before any re-pin:
1. Make `body()` take the texture into account: for a part with `mesh.texture`, the face colour is the texture
   sampled over the triangle's `uvs` (mean of the texels under the triangle, or a fixed sample grid; say which in
   the doc) times the vertex colour, and texels whose alpha marks the team mask are left out like the vertex team
   faces are (weight the face by its non-team share). Untextured parts stay as they are. Keep the face count
   manageable (the comment at :573 counts 2.6 million faces; the grade cache rounds to 1/255).
2. Add a guard test so this cannot go blind again: for every measured model that has a textured part, the mean
   body colour is not white (for instance: differs from [1,1,1] by more than a set dE), or simply: `body()`
   panics on a textured part without uvs.
3. Run `graded_readability_report` and the shadow test with `--nocapture` and write down, per preset, plain,
   shade and ao 0.85: smallest body dE, largest close share, smallest stripe dE, cases under a limit, per row.
   Also the ungraded tests of the top half of the file.
4. Decide per result:
   - Limits hold outside shadow (plain and ao 0.85 empty): re-pin only the shadow exception list at :829-855 to
     what is measured, and update the numbers in the doc comments (:780 "27 unit models x 3 levels", the WP11.11i
     comment with 12.6 -> 12.1 and 31.6 -> 31.2) and in `docs/rules/shadow_look.md`, `light_look.md`,
     `ao_look.md`, `terrain.md`, `docs/pipeline/terrain.md` wherever they quote these numbers.
   - A case fails outside shadow: STOP, do not add an exception list and do not change a limit. Report the rows
     (preset, model, level, pitch, ground, dE) to the orchestrator: owner decision (paint, light or limit).
   - The shadow list grows a lot against the pinned one: report it as well before pinning.
5. `assert_eq!(m.checked, 27 * 3 * 2 * 18 + 8 * 18)` must still hold (same models, same grounds).
6. Report in the PR body: the old pins were measured on set v5, and between WP11.12b and this fix the test
   measured the painted vehicles as white.
Not to do: re-pin to the four numbers of this CI run (7, 2 and two rows gone). They are numbers of white boxes.

### 4.3 Small code items from the sweeps that are still open at 31d29f4b
- `tools/sf_model_gen/tests/wheeled.rs:191`: geometry team share band is still `0.10..=0.18` with 0.101/0.102
  measured; sister tests and `docs/rules/vehicle_kit.md:150` say 8 to 18. Set `0.08..=0.18`.
- `docs/rules/vehicle_kit.md:150`: harvester triangle counts read 3354/1062/234 and 3210/884/188;
  `tools/sf_model_gen/tests/tracked.rs:131-132` pins 3624/1016/242 and 3250/838/196. Fix the doc. (The heavy
  tank share 8.4/9.2 % is now at :229: done.)
- `tools/sf_model_gen/src/paint/detail.rs:319`: doc says the test compares one thread with eight; the sweep says
  the test uses 1, 3 and 8. Check `tests/paint_detail.rs` and fix the sentence. (Not checked here.)
- `crates/sf_game/src/runner/vehicle_look_tests.rs:110-114`: the comment still equates the sheet's 0.65 barrel
  share with the 4.0 m pivot-to-muzzle length. Reword (0.65 is the whole barrel subtree, about 4.48 m).
- `tools/sf_model_gen/src/v6/vehicles.rs` (sweep: lines 170, 177 say the others keep v5 geometry): the file is
  shorter now; grep it for "v5 geometry" and fix if the sentence survives. (Not found here, not searched fully.)
- `crates/sf_game/src/runner/save_tests.rs:699` still uses `scratch("refused")`. The race is gone
  (replay_tests.rs:158 uses `replay_refused`, and `scratch` has an `AtomicU32` counter at :48), so this is only
  a note: nothing to do unless the counter is not part of the directory name (check :45-50).

### 4.4 Open items the run cannot show (from the three notes)
Unpinned behaviour, add tests:
- Runner lines for the grain tick and the wind call.
- `replace_scene`: the `follow_light` call and the sun-shadow hand-over (runner.rs:1272-1288). Test: runner
  `--sandbox`, `replace_scene` with `--sandbox --light overcast`, assert light, grade and `renderer.sun_shadow()`.
  This also answers sweep item "light may stay that of the first mission on in-process restart or load".
- #240 guard for zero/NaN in `scene.wgsl` (~:170): a plate with uv along one axis, texel tilted on the dead axis.
- The "detail image over budget" branch in `check.rs`.
- Gear and skin in one part (`glb.rs` ~:1386).
- Turret triangles outside the stripe-width check (`tools/sf_model_gen/tests/tracked.rs:172-181`,
  `vehicle_kit.rs:586`); stripes of merged neighbours unchecked.
- `stats.txt` and the committed grade sheets in `docs/screenshots/wp11.11a-0/` against the code after the #217
  retune: re-run or drop the single sheets; no test makes them fresh.
Assets and pictures:
- Retake the screenshots of wp11.12j, j2 and k (old stripe layouts).
- `dust_puff.png` and `explosion_smoke.png`: both are in `assets/fx/fx_manifest.ron`; `dust_puff` is also the
  name of a particle effect in `effects.ron`/`prop_fx.ron`, which is not the flipbook. Whether any reader uses the
  two flipbooks was not settled here; if none, say so in `docs/rules/smoke_look.md` or drop them from the atlas.
- Prop smoke port: follow-up named in the join plan, not started as far as this read shows.
Paper work at the end of the join (orchestrator, not the builder): stale PR bodies (#245 base sha and CI, #243
lines 5 and 11, #211 saturation table, #217 line 71, #213 round-1 table, #237, #239, #241 "Re-pins: none",
"CI not waited for" in #224/#238/#240/#243, "reproducible" in #215/#238); #213 and #216 progress.md; close #236.
Reviewer notes to carry into the join review: wind runs at game speed; gear phase depends on zoom history; team
fragments matte in detail parts; 30 MB PNG rewrite in 20a82e58; review #234/#242 by their own commits
(6fb64724 5e42938e c135a6cc 7d78c557 0aab68ab dad9aedd).

### Already done at 31d29f4b (checked in the tree or the log, no work)
- Grain seed from the tick under `--shots`/`--bench`, and `docs/rules/grade_look.md` names `frame_seed` (D1).
- `GearDrawn` carries the generation (instancing.rs:601, :931) (D2).
- `the_icon_lies_over_the_death_flash` has the third frame, flash without icon (grade_gpu.rs:363-381) (D3).
- Scratch name race (D4), see 4.3.
- No-fallback test for the real fx files:
  `runner::scene_look_tests::the_game_reads_the_shipped_decal_atlas_and_smoke_flipbook` passes on both systems;
  `decal_look.md` and `smoke_look.md` now describe the join state.
- Mission `light` validated against `light_look.ron` (mission.rs:703).
- Skinned path of mute/hemisphere pinned (`sf_render/tests/skinning.rs:791`).
- Licence rows for wp11.11a-0, wp11.12h, wp11.12j, wp11.12j2 are in `assets/LICENSES.md`.
- No CRLF in `docs/pipeline`, `docs/rules`, `.github`, `assets/LICENSES.md` (first 20 kB of each file checked).
- `mission_files`, `source_assets`, `anim_tests` lists, `damage_screenshot` (the 716 against 706 case): all green.
- Cross-OS checksum job green.

## 5. What to hand back from J3
The measured table of 4.2 step 3, the decision taken in step 4, the list of files touched, and one full CI run
on both systems after the fixes (expected: all four test jobs green).
