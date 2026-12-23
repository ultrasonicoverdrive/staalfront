# Build plan: soldiers that move (WP11.13c)

Read-only, written 23-12-2026 against `origin/main` 3fbb2db2 and `origin/wp/11.13a-rifleman-v6` 3a65dc9b. Nothing was compiled or run. Every number that is not followed by a file reference is a proposal. 11.13a is not in `main` yet (41 files differ); 11.13c branches from `main` after it merges, as `wp/11.13c-infantry-rig`.

## 1. What exists and works (do not build twice)

| Piece | Where | State |
|---|---|---|
| Skin bake: clips sampled at 30 fps into one `Rgba32Float` texture, 3 texels a joint, row 0 the rest pose | `crates/sf_render/src/skin.rs:26-35, 349` | works; limits 64 joints, 32 clips, 2048 rows |
| Skinned vertex (4 joints, unorm8 weights summing to 255) and per-instance clip state (16 bytes) | `skin.rs:43-62`, `quantise_weights` `:224` | works |
| Shader: 4 influences x 3 texels x 2 rows, CPU twin `skin_point` | `assets/shaders/scene.wgsl:365-385`, `skin.rs:207` | works; no early-out for zero weights |
| Loader: one skin per file, every skinned mesh node of every level merged into one `skin` part; `JOINTS_0`/`WEIGHTS_0` read | `crates/sf_render/src/glb.rs:538-556, 792-830, 1137-1165` | works |
| Bounds of a skinned part: union over every row of every clip | `glb.rs:1838-1860`, `skin.rs:169` | works; feeds the level choice (section 4) |
| Four states, clip names `idle walk fire die`, pure `AnimPose::resolve(clock)`; die over fire over base | `crates/sf_render/src/anim.rs:22-55, 164-177` | works |
| `AnimBook`: walk rule with hold ticks, rate = speed / stride, phase hash per unit, fire from the flash event, dying units kept as inert motions for clip + hold | `crates/sf_game/src/anim_book.rs:259-326, 332-398, 446-472` | works, fed by the runner (`runner.rs:747, 2687, 3059`) |
| Look numbers: `stride_speed`, `stride_speeds` per file, rate clamp 0.5..2.0, `walk_hold_ticks: 3`, `die_hold_seconds: 4.0` | `assets/config/anim_look.ron`, `crates/sf_data/src/anim_look.rs` | works |
| Rules text | `docs/conventions.md` section 12, "Skinned models and animation clips" and "Unit animation" | current |
| Checker: reads the skin, counts the baked texture in the texture budget, compares the level structure without the joints | `tools/sf_asset_check/src/check.rs:470-491, 545-567`, `doc.rs:24-38` | works |
| Cost bench of the animation path, 200 units | `crates/sf_game/tests/anim_bench.rs` (ignored, release) | works, on the trial rig |
| v6 rifleman: lofted parts over named joints, three levels, painted, `muzzle` empty node | `tools/sf_model_gen/src/v6/infantry/mod.rs:45-131, 134-158, 194-246`, `config.rs:31-70`, `assets/design/infantry_v6.ron` (23 joints) | built in 11.13a, static |
| Pins of the two files (length + FNV) and one generator run per test program (`LazyLock`) | `tools/sf_model_gen/tests/fast/infantry.rs:19-25` | built in 11.13a |

**What the two trial rigs already prove.** The 7-joint trial rig (`glb.rs:3075-3125`, `skinned_writer`) and the 53-joint MakeHuman rifleman (`crates/sf_render/src/glb/rifleman_clips.rs`, 1302 lines) prove, with tests: the whole chain file -> bake -> instanced draw -> states; a textured skinned file with a team share; clips made in Rust with two-bone IK where every frame is a key, so each baked row is the solved pose (`rifleman_clips.rs:20-35`); a jog planted at 2.8 m/s with a measured slide of 0.0005 mm (`conventions.md` section 12); death without a wreck lying for clip + hold. So 11.13c needs **no engine change in `sf_render`**: it is a generator package plus a small wiring port.

Not to reuse as code: `rifleman_clips.rs` sits in the engine crate, is tied to the MakeHuman bone rolls and uses `sin`/`cos`, which is why its file is compared within 1e-5 and not by bytes. Take its ideas (`two_bone` `:398`, `foot_cycle` `:690`, the stance/travel/front numbers `:89-99`), not its code. It and `assets/dev_anim_v1/` stay untouched.

## 2. Skeleton, weights, writer, muzzle

**Joints (17).** A bone is named after the joint point of `infantry_v6.ron` at its head; its bind position is that point, its bind rotation is identity (no bone roll, so a pose is plain world rotations).

| # | Bone | Parent | Carries |
|---|---|---|---|
| 0 | `root` (new, at the ground under `pelvis`) | - | translation + rotation: body height, fall |
| 1 | `pelvis` | root | hips, lower jacket ring |
| 2 | `chest` | pelvis | jacket, pack, flap, roll or canister, straps (the `back` point rides here) |
| 3 | `head` (pivot at `neck`) | chest | head, nose, chin strap, helmet, skirt |
| 4-6 | `shoulder_l`, `elbow_l`, `hand_l` | chest, then chain | left arm |
| 7-9 | `shoulder_r`, `elbow_r`, `hand_r` | chest, then chain | right arm |
| 10-12 | `hip_l`, `knee_l`, `ankle_l` | pelvis, then chain | thigh, shin, boot |
| 13-15 | `hip_r`, `knee_r`, `ankle_r` | pelvis, then chain | same |
| 16 | `rifle` (pivot at `grip`) | root | rifle, magazine; `butt grip guard front tip` are points on it |

`waist` is not a bone: its rings are shared by `pelvis` and `chest`. A baked row is 51 texels wide.

**Weights per lofted ring.** Add to a part in the RON either `bone: "head"` (rigid kit, helmet, rifle) or `chain: ["hip_l", "knee_l", "ankle_l"]`. For a chain the generator projects each ring centre on the polyline of the chain's joint points: inside a segment the ring is 100 % that bone; within `blend_mm` (proposal 60) of a joint point it is shared linearly, 50/50 at the point itself. A ring may override with `w: [("hip_l", 500), ("knee_l", 500)]`. So at most two influences, per mille in the file, the same for every vertex of a ring and its cap. Pouches, canteen and belt take `pelvis`. At level 2 the knee rings are already dropped (`lod: 1`), so a leg is one tube from the hip ring (thigh bone) to the ankle rings (shin bone): it still steps, with no blend.

**How the writer gets `JOINTS_0` / `WEIGHTS_0`.** Ring vertices are integer millimetres (`mod.rs:96`), and the crease and UV steps only duplicate corners, never move them. So `loft` also fills a map `(level, node, position) -> ([joint; 4], [weight; 4])`, and a new `paint::out::glb_bytes_skinned` (beside `glb_bytes_crease`, `tools/sf_model_gen/src/paint/out.rs:72-109`) looks every written corner up; a corner not in the map is an error that names the part. It writes `JOINTS_0` as u8 x4 and `WEIGHTS_0` as f32 x4, the 17 joint nodes under `<stem>_LOD0` only, one skin with inverse bind matrices (pure translations), and the skin index on each of the six mesh nodes of every level. The six nodes `leg_l leg_r torso head arm_l arm_r` (`config.rs:16`) stay as they are: the loader merges all skinned mesh nodes into one part (`glb.rs:1137-1155`), and the checker's node rule and level compare keep passing unchanged (`check.rs:938-950`). The node `head` and the bone `head` would share a name: name bones `j_<joint>` in the file if either reader objects (check in step 2).

**Clips in the file.** glTF animations, `LINEAR`, one key per baked frame at `i / 30` s: a rotation channel on all 17 bones and a translation channel on `root` and `rifle`. No scale channels (the loader refuses non-uniform scale).

**Muzzle.** The engine does not move an anchor with a joint yet (`conventions.md` section 12, "Not yet"). So in this package: the bind pose is exactly the 11.13a stance, `muzzle` stays the empty node at the bind tip, and the `fire` clip keeps the `rifle` bone within 50 mm (one pixel at the start zoom) of its bind place for the frames the flash shows. A shot wins over walking and the clip starts on the frame that shows the flash (`anim_book.rs:446-472`), so the flash is on the barrel. Hands are solved onto the `grip` and `front` points of the rifle bone every frame, never the other way round. Moving the anchor with the weapon bone stays in 11.13f.

## 3. Limits

| Limit | Value | This package |
|---|---|---|
| Joints | 64 (`skin.rs:28`) | 17 |
| Clips | 32 (`skin.rs:30`) | 4 |
| Baked rows | 2048 (`skin.rs:33`); checker side 1024 for infantry | 1 + 61 + 19 + 13 + 37 = 131 |
| Textures per file | 2 (`tools/sf_asset_check/src/class.rs:147-151`) | painted image + baked = 2, no room for a detail image |
| Triangles | 1500 / 320 / 60 (`class.rs`; 250 before the last round of #308), the rifleman uses 264 / 262 at level 1 | unchanged, skinning adds none |
| Levels | 60 and 30 px (`assets/config/models.ron`, pack `set_v6`, `lod_px`) | unchanged |
| Skinned levels | all three | one skin per file; a rigid level would pop the pose at a switch and slide |

Level 1 is what the player sees at the start zoom; design and judge every clip there. Level 0 only close up, level 2 only far out.

## 4. The four clips

**Made from numbers.** New `assets/design/infantry_clips_v6.ron`, read by `v6/infantry/clips.rs`. A pose is a set of targets in millimetres relative to the stance: pelvis shift and height, chest lean (as a point offset of `neck`), head look point, two ankle targets, rifle grip offset and tip direction. The generator turns targets into bones: legs and arms by two-bone IK (law of cosines), spine and head by the shortest turn between two directions. **Only `+ - * /` and `sqrt` on `f64`**, phases shaped by polynomials (smoothstep, parabola), no `sin`/`cos`/`atan`: the bytes are then the same on every platform and the files stay pinned by length and hash.

| Clip | Seconds, rows | Numbers in RON | Notes |
|---|---|---|---|
| `idle` | 2.0 loop, 61 | breath mm, sway mm, rifle dip mm | last key equals the first; amplitude at least 20 mm or nothing shows at 35 px |
| `walk` | 0.6 loop, 19 | `stance: 450`, `travel_mm: 756`, `front_mm`, `lift_mm`, `bob_mm`, `hip_drop_mm`, `lean_mm` | a jog, two steps |
| `fire` | 0.4 once, 13 | `recoil_mm`, `kick_at`, `shoulder_mm` | ends on the stance |
| `die` | 1.2 once, 37 | three key poses: buckle, fall, lying; `rifle_drop` | holds the last key |

**Walk planted at the real speed.** The rifleman moves 0.7 cells/s (`assets/config/unit_defs.ron:256`) of 4 m = 2.8 m/s. Planted speed = `travel / (stance x seconds)` = 0.756 / (0.45 x 0.6) = 2.8 m/s, so rate 1.0 on open ground, 1.1 on road, 0.8 on ore, never clamped (same reasoning as `anim_look.ron` for the MakeHuman file). The leg is 438 + 381 mm, so the hip must sit about 80 mm lower than the stance for the foot to reach 378 mm fore and aft: `hip_drop_mm` near 80, checked by the stretch test. While planted, the ankle moves back at constant speed and constant height.

**Stride mapping.** On `main` a per-file stride reaches the book only with `--anim-trial` (`anim_book.rs:64-93`); every other shape walks at the default 1.9 m/s, which would play the jog at rate 1.47 and slide. Port the general mapping, re-typed from reading `origin/wp/11.7f-1-rifleman-role` (do not rebase or merge that branch): `Roster::model_file_of(shape)`, `anim_book::model_strides`, `new_book(roster, tick_seconds)` without the trial flag, and two entries of 2.8 in `stride_speeds`.

**Die against today's corpse handling.** Infantry `size: 0.4` is under `wreck_min_size_tenths: 10` (`assets/config/sim.ron:157`), so the sim's `Death` has no wreck and the book's dying path takes over with no change: clip once, hold 4 s, then gone with a cut; inert, no icon, keeps its contact shadow (`anim_book.rs:351-395`). Two consequences to design for:
- The model's box is the union over all rows (`glb.rs:1838`), and the level choice uses the diagonal of that box (`crates/sf_render/src/model.rs:149`, `instancing.rs:1426`). A body that falls its full length forward grows the diagonal from about 2.3 m to about 3 m or more, which is 60 px at the start zoom: **every soldier would switch to level 0**. So the man buckles and ends lying across his own origin, and a test pins the diagonal under 2.70 m (60 px less the 0.15 hysteresis at 19.3 px per metre).
- The click box and contact shadow widen for every pose, standing too. Keep the lying body within about 1.0 m of the origin.

## 5. `sf_game`, and proof that `sf_sim` is untouched

- **Units and states:** nothing new. Four states and their rules exist. `unit_defs.ron` does not change at all: the skinned files replace `set_v6/*_rifleman.glb` in place.
- **Wiring:** only the stride port above (about 40 lines in `anim_book.rs` and `roster.rs`, two call sites in `runner.rs:747, 5500`).
- **Rule that changes:** the default game now has a skinned role, so the book is active in every game. `the_default_game_does_no_animation_work` (`crates/sf_game/src/runner/anim_tests.rs:15`) goes red by design and is rewritten as "only the skinned roles are tracked"; tell the reviewer. `with_no_skinned_model_the_book_reads_nothing` (`anim_book/tests.rs:375`) stays.
- **Proof for `sf_sim`:** `git diff --name-only origin/main...HEAD -- crates/sf_sim assets/config/sim.ron assets/config/unit_defs.ron` prints nothing; `scripts/check-sim-determinism.sh` passes; the replay and checksum tests are not re-pinned; `sf_model_gen` has no dependency on `sf_sim` (`tools/sf_model_gen/Cargo.toml`). All floats of this package live in the generator and the render side.

## 6. Cost for many soldiers

- Per vertex 24 texel loads (4 x 3 x 2), also in the sun shadow pass; per instance 16 bytes; per file one draw per level that has instances (at most 6 skinned draws for two factions) and a 131 x 51 texture of about 104 KiB.
- Estimate, not measured: 300 soldiers at level 1 are in the order of 10 million loads a frame over both passes. Small for a GPU, but unmeasured on the minimum card.
- **Measure once:** (a) `anim_bench` with a third scene on `set_v6/meridian_rifleman.glb`, one release run; (b) `sf_game --bench --crowd --fight` once on `main` after 11.13a and once on the branch, same frames, and report mean and worst frame time plus `skinned_instances` and `skinned_draw_calls` (`crates/sf_render/src/renderer.rs:205-209`). Build release once and reuse it for the look shots.
- **Stop:** more than 0.5 ms per frame extra at 200 soldiers at the start zoom. Do not tune silently; report. The cheap fixes then are an early-out for zero weights in the shader, or a shadow level one coarser, both engine packages of their own.

## 7. 11.13c before 11.13b?

**Yes, c first.**
- Seen first: sliding men and men that vanish when killed are the largest remaining defect of the new rifleman, and the rifleman is the most common soldier. After c, riflemen jog, fire and fall; the other nine roles and the gun team are still the old sets for either order.
- Done twice if b goes first: every role file would be built static, pinned, pictured and wired, then re-opened for `bone`/`chain`, re-pinned, re-pictured and its goldens moved again. With c first, each role of b is born skinned on the shared body and shared clips.
- Price: b grows by about 2 h (a hold pose per weapon, a stride entry per file, rows per file), and two-figure roles need two skeletons in one skin (34 joints, inside 64). That belongs in b's plan.

## 8. Files, tests, pins, pictures

**New:** `tools/sf_model_gen/src/v6/infantry/rig.rs` (bones, weights), `clips.rs` (poses, IK, keys), `assets/design/infantry_clips_v6.ron`, `tools/sf_model_gen/tests/fast/infantry_rig.rs`, `docs/screenshots/wp11.13c/`.
**Changed:** `v6/infantry/mod.rs`, `config.rs`, `assets/design/infantry_v6.ron` (`bone`/`chain`/`blend_mm` only), `paint/out.rs`, `assets/set_v6/{meridian,veyran}_rifleman.glb`, `assets/config/anim_look.ron`, `crates/sf_game/src/{anim_book.rs, roster.rs, runner.rs}`, their tests, `tests/logic/anim_trial_look.rs`, `tests/gpu/rifleman_screenshot.rs:98`, `tests/fast/main.rs`, `scripts/test-tiers.tsv`, `docs/rules/infantry_v6.md`, `docs/conventions.md` section 12, `assets/LICENSES.md` (the clips are generated in the repo, no outside source).

**May move:** the two `PINNED` rows (`tests/fast/infantry.rs:19`); the input hashes of the six rifleman HUD pictures (the pixels should not move: look if they do); game goldens with riflemen in them (idle instead of the frozen stance); the default-game animation test; the skin facts line of the checker report.

**May not move:** anything in `sf_sim`; `unit_defs.ron`, `sim.ron`; `size`, footprint, speed; `skin.rs` constants, the bake format, `scene.wgsl`, `CLIP_NAMES`; the 1500/320/60 budget and `lod_px` 60/30; the readability limits 12 and 10.5; the painted image and the rest geometry of 11.13a; triangle counts per level; set v3, set v5 pins, `dev_anim_v1/` and `rifleman_clips.rs`.

**Tests** (CPU, tier fast; the generator runs once per program through the existing `LazyLock`, the engine load and bake once through a second one). One mutation each:

| Test | Mutation that must turn it red |
|---|---|
| `the_skeleton_is_these_joints` | drop `rifle` or re-parent `head` |
| `every_vertex_has_at_most_two_joints_and_weights_that_sum_to_one` | a ring override that sums to 900 |
| `a_ring_at_a_joint_is_shared_and_one_inside_a_bone_is_rigid` | `blend_mm: 0` |
| `the_rest_pose_and_the_image_are_those_of_the_static_figure` (positions per level and PNG hash against the unskinned build) | inverse bind off by 10 mm |
| `the_walk_is_planted_at_the_units_speed` (RON numbers, `anim_look.ron` and `unit_defs.ron` agree; slide of the planted ankle on the baked rows under 1 mm) | `travel_mm: 700` |
| `the_loops_close` | idle last key off by one frame |
| `no_leg_or_arm_is_stretched_in_any_frame` | `hip_drop_mm: 0` |
| `nothing_goes_under_the_ground_and_the_dead_man_lies_on_it` | lying pelvis 200 mm higher |
| `the_barrel_tip_is_at_the_muzzle_while_the_flash_shows` | recoil 200 mm at frame 0 |
| `the_hands_stay_on_the_rifle` (idle, walk, fire; 30 mm) | rifle sway without re-solving the arms |
| `the_clips_fit_the_engine_and_checker_limits` | idle of 80 s |
| `the_union_box_keeps_level_one_at_the_start_zoom` | the fall 1 m further forward |
| `a_bad_clip_file_is_refused_with_the_field_named` | accept `stance: 0` |
| `sf_game`: `every_skinned_file_of_the_roster_gets_its_own_stride` | drop one `stride_speeds` entry |
| `sf_game`: `a_rifleman_on_open_ground_walks_at_rate_one` | stride 1.9 |
| `sf_game`: `a_killed_rifleman_lies_for_the_clip_and_the_hold_then_goes` (shipped file) | file without `die` |
| unchanged and green: `a_rifleman_flash_starts_at_the_barrel`, `the_engine_loads_both_and_the_checker_passes_them`, pin test | - |

## 9. Commands, looks, steps

`<dir>` is a folder outside the repo.
```
python -I scripts/cargo_slot.py b test -p sf_model_gen --test fast infantry
python -I scripts/cargo_slot.py b run -p sf_model_gen -- --set v6 --only infantry
python -I scripts/cargo_slot.py b test -p sf_asset_check --test source_assets
python -I scripts/cargo_slot.py b test -p sf_render --test cpu -- skin:: unit_clips::
python -I scripts/cargo_slot.py b test -p sf_game --lib anim_book:: runner::anim_tests::
python -I scripts/cargo_slot.py b test -p sf_game --test logic anim_trial_look
SF_SAVE_SHOTS=<dir> python -I scripts/cargo_slot.py b test -p sf_game --test gpu -- infantry_clips:: --ignored
python -I scripts/cargo_slot.py b run -p sf_icon_gen -- --pictures
python -I scripts/cargo_slot.py b test -p sf_icon_gen --test shipped_pictures
python -I scripts/cargo_slot.py b test --release -p sf_game --test anim_bench -- --ignored --nocapture
python -I scripts/cargo_slot.py b run --release -p sf_game -- --crowd --fight --bench --frames 600 --out <dir>/bench.txt
python -I scripts/cargo_slot.py b run --release -p sf_game -- --match assets/matches/m1.ron --shots <dir> --shots-tick <t> --shots-zooms 0.3 --focus <x,z> [--debug-lod]
```

**Look moments.** A moving thing is judged on a strip, never on one still. Add an ignored GPU test `infantry_clips` (pattern of `tests/gpu/rifleman_screenshot.rs`, fixed animation clock) that writes one strip per clip, at level 1 from the game camera and at level 0 from the side, with ground marks every 0.5 m that move back at the unit's speed.

| Look | Frames to shoot | Stop if |
|---|---|---|
| 1 Bend, before any clip | each of knee, elbow, hip, shoulder, neck at 0, 45, 90 degrees | a limb pinches under 100 mm at level 1, a tube tears, the kit pokes through the body |
| 2 Walk | 8 frames, one per eighth of the cycle | the planted boot leaves its ground mark by more than 50 mm; the bob or the leg swing cannot be seen at 35 px (raise `lift_mm`, `bob_mm` in RON); it reads as skating |
| 3 Idle | 0, 0.5, 1.0, 1.5 s | no difference visible at level 1, or the man wobbles |
| 4 Fire | frames 0, 1, 2, 4, 8, 12 with the flash drawn | the flash is off the barrel by more than a pixel; hands leave the rifle |
| 5 Die | 0, 0.2, 0.4, 0.7, 1.0, 1.2 s | the end does not read as a lying body from the game camera; a limb sinks into the ground |
| 6 In the game | six stills two ticks apart of one fight, zoom 0.30, day and dusk, plus one with `--debug-lod` | the tint shows level 0 at the start zoom; a squad steps in lockstep; corpses flicker |

Pictures in `docs/screenshots/wp11.13c/`: the five strips for both factions, the six in-game stills, one before/after pair.

**Steps**

| # | Step | Hours |
|---|---|---|
| 1 | `rig.rs`: bones, parents, `bone`/`chain`/`blend_mm` in the RON with range checks, weight map; tests 1-3 | 2.5 |
| 2 | `glb_bytes_skinned`, joint nodes, skin, inverse binds; engine load and checker pass; test 4. **Look 1** | 3 |
| 3 | `clips.rs`: pose targets, IK, keys, clip RON; `idle` and `walk`; tests 5-8. **Looks 2, 3** | 3.5 |
| 4 | `fire` and `die`; muzzle, hands, limits and box tests. **Looks 4, 5** | 2.5 |
| 5 | Stride port in `sf_game`, `anim_look.ron`, the three `sf_game` tests, the default-game test | 1.5 |
| 6 | Re-pin, pictures, goldens, bench once, **Look 6**, docs | 2.5 |
| | Total | 15.5 |

**Risks**
- The die pose flips the start zoom to level 0 (section 4). Measured by a test; if the box cannot be kept, an own pack with its own `lod_px` for infantry is an owner decision.
- Linear blend skinning pinches elbows and knees at 90 degrees. Two rings per joint and a 60 mm blend limit it; Look 1 decides.
- Rigid kit on `chest` and `pelvis` may cut into the thighs in the jog and the fall.
- State changes are cuts until 11.13d: walk to fire pops. Expected; do not fix here.
- The file pins assume `f64` `+ - * / sqrt` is bit-equal across platforms; one stray `sin` breaks the pin on the other CI system.
- A wider click box around every soldier.

**Not verified**
- That several skinned mesh nodes per level load and pass the checker (read in the code, not run), and whether a mesh node and a joint may both be called `head`.
- That the painted team mask in the image alpha draws the same through the skinned pipeline as through the rigid one.
- That `sf_icon_gen` draws a skinned file in its rest pose.
- That `model_file_of` of the 11.7f-1 branch covers per-faction models; that `--shots-tick` takes one tick only; the exact output of `--bench`.
- The vertex count per level after crease and UV splits, so the cost estimate.
- Which game goldens contain riflemen.
- No EA, OpenRA or Relic source was opened for this plan; no outside model or clip is used.

End of plan.
