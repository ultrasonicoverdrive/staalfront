# Open items before the final Opus-high review (onderzoeker, 17-12-2026, read-only)

Read from the notes in this folder and checked against the remote tips after `git fetch`:
`origin/join/look-v2` 0aa027ef (J3b; J3c not pushed yet), `origin/wp/11.12l-2-structures` c2c19b4e (fix round not
pushed yet), `origin/main` 56aaa972, and `gh pr list` (35 open PRs). Nothing built or run. "Line" = file:line at the
join tip unless a branch is named. Marks: FIXED (cited), OPEN, IN PROGRESS (a running builder has it, not re-checked),
CANNOT TELL (needs a run or a picture).

State of the tree
- 31 of the 35 open PRs are fully inside `join/look-v2` (every head is an ancestor): #211 #213 #215 #216 #217 #218
  #219 #220 #221 #222 #223 #224 #225 #226 #227 #228 #230 #231 #232 #233 #234 #237 #238 #239 #240 #241 #242 #243 #244
  #245 #246. Outside it: #247 #248 #250 (structures, stacked on the join) and #249 (campaign format, on main).
- `origin/main` is an ancestor of the join; `git merge-tree main join` is clean. There is no PR for the join yet.
- CI on the join, run 50157041182 at 0aa027ef: 13 jobs green (lint, headless, save groups, game on both systems,
  cross-OS checksums), `test (ubuntu, workspace)` FAILED (the gunboat case, A1), `test (windows, workspace)` had no
  result when read.
- CI on #250 at c2c19b4e: `test (game)` and `test (workspace)` fail (D1, D2 of its sweep plus the two tests the join
  fixed in J3/J3b, which l2 does not hold: it is 13 commits behind the join).

## A. Must fix before the final review

### A-join: `join/look-v2`
| # | Item | Where | State | Smallest fix | Size |
|---|------|-------|-------|--------------|------|
| A1 | AO readability test red: Veyran gunboat on water 11.96 against 12 (overcast) | `crates/sf_render/tests/terrain_readability.rs:1025` | IN PROGRESS (J3c: gunboat paint, new test with 12.5 floor seen in the J3c worktree) | - | S |
| A2 | The items of sweep-join-own-commits.md the J3c builder holds: duplicate rows `assets/LICENSES.md:122/124`, `:577/621`; duplicate headings `docs/progress.md:4475/4647`, `:4479/4949`; `tools/terrain/build_tiles.py:126-129` + `LICENSES.md:37` + `docs/pipeline/terrain.md:193` (bridge tile no longer reproducible); `terrain_look.ron:99` against `docs/rules/terrain.md:149`; `docs/art-style.md:397`; `docs/rules/shadow_look.md:104` (5/62/2/10 is now 9/90/10/32); J3b progress entry; misplaced doc comment `terrain_readability.rs:385-387`; force-fire exception in `docs/rules/weapons.md:104-113` and the `reach_to` doc; `GearBook` generation test | as listed | IN PROGRESS (J3c). I saw edits for most of these in the worktree; I cannot name which nine the builder was given, so check the J3c report against this row | - | S |
| A3 | Data file and rule doc contradict the game (PLAN 5.6): queue rows are spaced by the harvester body (3), the text says step 2 | `docs/rules/economy.md:884` ("the next 3 cells out"), `assets/config/harvest.ron:72-80` | OPEN (from sweep-244-round4 N2; #244 head is unchanged since that sweep) | Two comment/doc edits: rows 1, 4, 7 and "floor = widest harvester body, rounded up" | S |
| A4 | Status line stale: "built, in review (fix round 2)" after four rounds and the merge | `docs/progress.md:4874` | OPEN (J3c touches the file; not seen in its diff) | One line | S |
| A5 | Exit-spread regression of #244 (rules on 1-9 cells, off 0-2) is pinned and in the PR body, but not in the rule doc, and has no follow-up entry | `docs/rules/ai.md:1167` (old text says the rules do not hurt), `tools/sf_headless/tests/ai_march.rs` EXIT_SPREAD | OPEN | One paragraph in ai.md + owner line (see B4) | S |
| A6 | Windows workspace job of the join never seen finished | run 50157041182 | CANNOT TELL | Read the next full run after J3c on both systems; all 15 jobs must be green before the review | - |

Checked and FIXED on the join (no work): destruction B1 (`sf_sim/src/production.rs:1088` `prop_keeps_out`), B2
(`placement.rs:286`, `:351`, verdict documented `:108`), I1/CRLF (`.gitattributes` `eol=lf`), K1 (`world.rs:846-850`,
queue included), K2 (`sf_game/src/prop_view.rs:264-280` fog branch; #233 body names the mutation), K3
(`docs/rules/save.md:1989-1996`), K4 (#233 body line 3), A1 rebase (#218 base main, has main). Engine: all 22 lane
defects and D1-D4 (join-j3-brief "already done", sweep-join 1.4). Content fix round items 1-7 (J3 4.3, #244 round 4).
G-C1 on the shipped mask (`docs/pipeline/rust_painter.md:154` names the 10-18 % test in `tests/vehicles.rs`).
#244 A3 stale "not used for slots" comments (grep empty). Mission light check (`mission.rs:703`), no-fallback fx test,
`replace_scene` test, detail loader test un-ignored, zero-UV-axis guard (`sf_render/tests/surface_gpu.rs:818`
`a_degenerate_uv_frame_keeps_the_geometric_normal`; by name only, not read).

### A-structures: `wp/11.12l-2-structures` (#250, with #248 and #247 below it)
| # | Item | Where | State | Smallest fix | Size |
|---|------|-------|-------|--------------|------|
| S1 | D1-D7 of sweep-250-248-structures.md (vehicle_trial_look list, source_assets list, yard cut by the break plane, per-file fit, rule-6 claim, doc counts and charts text, `sf_stems` filter) and the look round (build-sheet rules R1-R7, team band (50,150)) | see the sweep | IN PROGRESS | - | M |
| S2 | l2 lacks J3, J3b and J3c of the join: two inherited red tests stay red until merged | branch is 13 commits behind `join/look-v2`; `git merge-tree` join x l2 is clean today | OPEN, do it last in the fix round, after J3c is pushed | `git merge origin/join/look-v2`, then add the center files to the J3 version of `vehicle_trial_look` (D1) | S |
| S3 | #247 conflicts with the join | `docs/progress.md` (merge-tree), GitHub shows UNKNOWN | OPEN | Not worth fixing on l0: l1 and l2 already hold the resolved merge. Review the three as one stack from the l2 tip, or retarget (see D) | S |

FIXED on the structures branches: #247 A3 cap side (l1: nearest-centre rule, three tests), A4 scaffold poles at LOD2
(l1 test), A2 stale "soot is vertex colour" text (grep at c2c19b4e finds only the corrected line
`tests/structures_v6.rs:6`), Slab foundation test (`tests/structures_center.rs:328`).

### A-other
- #249 (10.5a campaign format, base main, mergeable, 8 checks pass, 1 pending): no sweep note exists. CLAUDE.md asks
  for a Fable sweep before its first review. OPEN, S.

## B. Accept with a doc line or an owner decision

| # | Decision needed (one sentence) | Source |
|---|--------------------------------|--------|
| B1 | Owner: accept the shadow exception list grown from 79 to 141 cases (neutral 9, day 90, overcast 10, dusk 32 of 3060), pinned in J3b without the report the brief asked for? | sweep-join 1.6 |
| B2 | Owner: the photo deck (`--terrain-photo`, dev switch) keeps the old dark bridge colour and carries 59 of those cases: accept, or regrade the tile? | sweep-join 1.5 |
| B3 | Doc line: readability is measured with nine nearest-texel samples per triangle, so margins under about 0.5 dE are inside the measurement error (J3c's 12.5 floor for the gunboat answers this for one model only). | sweep-join 1.2 |
| B4 | Owner: accept the worse AI exit spread with wide bodies for now and open a follow-up WP "staging spacing by body" (same form as the m1_ai 12,200 decision already in the #244 body). | sweep-244-r4 5 |
| B5 | Orchestrator: `checksum.rs` leaves `body_digest` out (only `save.rs:1868` hashes it): add it or write one line in `docs/rules/save.md` why not. | sweep-244-r2 |
| B6 | Doc line in `economy.md`: the queue floor also applies in a world without bodies (N1), and in `weapons.md`/`targeting.rs:524`: the scan rectangle does not hold the contact distance, safe with shipped data only (G3). | sweep-244-r4 |
| B7 | Doc line or prune: `FxPlayer.anchor_puffs` (`sf_game/src/fx.rs:323`) is production state kept for tests and never cleared. | sweep-244-r4 4 |
| B8 | Doc line or test (C7): harvester parking spots one cell apart with body 2.2 were never measured. | sweep-244-r4 5 |
| B9 | Owner awareness, #244 loosened bounds: crowd_perf floor 50, formation members-near 65->35 and 64->41, leader pace bound 1.40 at 1.37 measured, repair_rate 3->4 tanks. | sweep-244-r2 |
| B10 | Orchestrator: ship the structure image once (external sibling PNG, loader + checker change) before l3, or accept 22.3 MB of git and about 22 MB VRAM per structure (eight more structures per faction follow; no VRAM budget stated against the 2 GB cap). | sweep-250 answer 1 |
| B11 | Orchestrator: `the_triangles_follow_the_records_aim` is circular (aim moved to the result); keep as a second pin and say so, or pin against the kit budget only. | sweep-250 answer 3 |
| B12 | Orchestrator: l1 literals in `cloth.rs` (plank 140, pole and rope radii) and the l2 literals of D5 stay in Rust or move to RON (rule 6 / R7). | sweep-250 |
| B13 | Owner: unused flipbooks `dust_puff.png`, `explosion_smoke.png` (said so in `smoke_look.md:91-93`): keep for 11.11q or drop from the atlas. | bottoms 11 |
| B14 | Owner/orchestrator: screenshots of wp11.12j, j2, k show old stripe layouts: retake, or say so in their licence rows. CANNOT TELL by reading. | content 8 |
| B15 | Owner: gate G2 of the art plan (laptop bench, set v6 at 1,000 and 5,000 units with shadows) is still owed; every GPU number in the lane is from a busy machine or an estimate. | engine plan 2 |
| B16 | Owner: close and delete `wp/11.7f-1-rifleman-role` once 11.13a merges (infantry plan asks for this confirmation). | infantry plan |
| B17 | Doc line for bisecting: merge commit b832bf94 does not compile (fixed in 7da8660f); moot if the join lands as one squash. | sweep-join 1.1 |
| B18 | Doc line: `wheeled.rs:191` band widened 0.10 -> 0.08 (measured 0.101/0.102); cause only in a side brief, not in progress.md. | sweep-join 1.7 |
| B19 | Reviewer brief, not defects (carry over unchanged): duplicated MAX_PROPS/MAX_SIDE/MAX_PERCENT in sf_data and sf_sim untied; crusher ignores `movement.restricts`; a weapon at 0 % against a prop kind fires forever; Ctrl shared with GroupAssign; FORMAT_VERSION stays 8; prop cell shown as Structure is a design choice; wind runs at game speed; gear phase depends on zoom history; team fragments matte in detail parts; no centroid interpolation at MSAA; smoke 1,500 puffs 6.8 ms scene p99; 30 MB PNG rewrite in 20a82e58; review #234/#242 by their own commits 6fb64724 5e42938e c135a6cc 7d78c557 0aab68ab dad9aedd; PAINTED_VEHICLES now names structures; many new structure config fields have no range check. | all sweeps |
| B20 | Unverified risk, CANNOT TELL: a satchel team force-firing on a blocking prop may never arrive (range 0.5 + edge against path clearance with wide bodies); needs test C3 to settle. | sweep-join 1.1 |
| B21 | Prop smoke still uses the old puffs, not the 11.11f soft smoke: follow-up named in the join plan, no trace in docs; fold into 11.11q2 and say so in `docs/rules/props.md`. | join plan |

## C. Missing tests worth adding (one line each)

Sim (`sf_sim`, on the join)
- C1 Target choice with contact (G2): idle demolition team 1.30 cells from an enemy harvester, no order -> hit; plus `best_against(.., contact, true)` Some with contact, None with ZERO (`weapons/tests.rs:219-232` pass `Fx::ZERO` everywhere).
- C2 Arrival with contact (G1): `Order::Attack` without combat, team stops, victim position unchanged over 100 ticks; one `Order::Pursue` case with non-zero contact (`orders.rs:739`).
- C3 Force fire at the range edge: a unit that arrived at a prop may fire, and a satchel team ordered on a blocking prop arrives (B20).
- C4 Mixed-kind arrival slots: one wide + three narrow, narrow first, least slot distance >= wide body (`path/body_tests.rs` has one kind).
- C5 Queue spots with two harvester kinds (catches max -> first).
- C6 `sf_bridge`: `unit_table(&shipped)` has `body_digest() != 0` and `body_of(harvester) == 11/5` (grep finds no `body_digest` in `crates/sf_bridge`).
- C7 Five idle harvesters with no ore keep their positions over the last 200 ticks (parking, B8).
- C8 Restore check: fallen `AttackProp` with wrong `at`/`edge` refused (destruction reviewer note).
Game and render (on the join)
- C9 Sandbox: every pair of one side >= `unit_lattice` apart after the first tick (the doc at `sandbox.rs` reads as if pinned).
- C10 Runner: the grain tick (`frame_seed`) and the wind call are reached from the frame loop (no test in `runner/` names either).
- C11 A unit with both a fall pose and gear gets both in its matrix (`instancing.rs:1427`; only the standing pose is pinned).
- C12 `sf_asset_check`: the "detail image over budget" branch (`tests/rules.rs` has no such case).
- C13 Loader: gear and skin in one part is refused (`glb.rs:1310/:1386`; `tests/gear_gpu.rs` only counts stages).
- C14 Turret team triangles in the stripe-width check, and merged neighbour stripes (`tools/sf_model_gen/tests/tracked.rs:172-181`; `:203` covers flank stripes on turret walls, the rest CANNOT TELL).
- C15 `docs/screenshots/wp11.11a-0/stats.txt` fresh against the code (`sf_look_preview` writes it; nothing compares it).
- C16 Readability estimate: nine samples against a full raster on one LOD2 model (B3).
Structures (on l2, after the fix round)
- C17 `debris` skips a chunk inside another volume (own test; today only the loose 70 % rubble test).
- C18 AO: a prop's shadow is absent in a state that lacks the prop (pixel test of the "all sharing files" rule).
- C19 Range checks for the new config fields (whips, cable, trolley_z, dish, tank, machine, annex, dormers, chimney_x, door_x, tarps_x).
- C20 Heavy state mean luminance >= 55 % of finished (build-sheet R4), if the look round did not add it.
- C21 A mutation for the upload test (`structure_upload.rs`), and anchors / `records.side` read by a test (#247 sweep "untested rules").

## D. Paperwork

Stale PR bodies (checked by grep on the bodies today)
- "CI not waited for / pending" lines still in #224 #237 #238 #240 #241 #243 #244 #245.
- #241 line 14 "Re-pins: none" is false; no fix-round section; test counts stale.
- #243 line 5 still says "phases divided by the drawn model scale" (old formula) and line 11 the Windows `foliage_look` failure (fixed by `.gitattributes`).
- #245 base sha and CI lines; #217 line 71 names CI head fa07d46a (tip is 1ce066b5); #211 saturation table; #213 round-1 table (CANNOT TELL: the body has the round-2 re-pins at line 70, table not compared); #237 round-3 paragraph; #239 CI lines.
- #244: add the B4 owner line once decided; body already has the m1_ai decision (line 104) and the regression (line 105).
- #224 FIXED (own body). #233 FIXED (base, PropBook).
PRs against their base
- #213 and #216: CONFLICTING with main (`docs/progress.md` only, merge-tree). Moot if the join lands as one PR; otherwise merge main into each.
- #247: conflicts with `join/look-v2` (`docs/progress.md`); mergeable UNKNOWN on GitHub. #234: mergeable UNKNOWN (GitHub has not computed it; its diff holds the #230 and #238 merges).
- Behind main by 2 (#235, #212): #220 #223 #226 #230 #234 #237 #239 #241 #242 #213; by 3: #216. All are inside the join, which holds main.
- Missing PR: `join/look-v2` -> main. If it is squash-merged the 31 stacked PRs must be closed by hand with a pointer; a merge commit closes them as merged. Decide before opening it.
- #248/#250 base chain goes through #247: after the join PR merges, retarget #250 (or one structures PR) straight to main.
Branches
- Of closed, unmerged PRs: `wp/11.14e-props-in-game` (#229, superseded) and `wp/11.16-test-opt-level` (#236, duplicate of #235) can be deleted. `wp/11.6i-trial-figure` (#169) and `wp/10.1a-mission-format` (#137) are closed too: look before deleting (not read here).
- 211 remote branches belong to merged PRs and can be deleted in one batch (list: `gh pr list --state merged` head names that still exist on the remote).
- No PR at all: `wp/11.7f-1-rifleman-role` (B16), `wp/1.8-terrain-lod-on-1.11`, `docs/cutscene-inspiration` (not read).
Docs
- `docs/progress.md`: J3b has no entry and the J3 note still says three graded tests stay red (IN PROGRESS, J3c); line 4874 (A4).
- PLAN.md names none of 11.11h-r, 11.12g-v, 11.13a-g, 11.14a-m (grep on the join): the plans live only in this notes folder. The final review needs the package list in PLAN.md or a pointer to it.

## E. Packages not yet built

Built and open (for reference): engine 11.11a-0..i and o; content 11.12a, b, f, g, h, i, j, j2, k, o, p, l0, l1, l2;
props 11.14a, b, c (crushing), d (save), i, j, k. Branch names differ from the plan's numbering for 11.14c-e.

| Group | Package | Needs | Size / model |
|-------|---------|-------|--------------|
| Structures | l3 vehicle factory + barracks, with shared `yard.rs` pieces (vault_roof, roller_door, stack, hoist_beam, flag_pole, sandbag_ring, wall_break, rubble_heap) | l2 fix round merged (D3 cut rule, D4 fit, team band), B10 decided | L, Sonnet |
| | l4 refinery (conveyor, crusher, hopper_ramp, silo, camo net) | l3 pieces | M/L |
| | Rest Meridian: power plant, radar, defence tower, advanced defences, ore silo (after l4), shipyard (budget edge) | l3/l4 pieces; turret split unverified | L, two PRs |
| | 11.12m Veyran structures (same records, plate/concrete parameters, concrete_ring) | Meridian set | L |
| Content | 11.12q detail image + gear data into the v6 vehicles (without it 11.11h/o show nothing in the game) | join merged | M, one PR per family |
| | 11.12r terrain tiles + tufts; 11.12s fx atlas + water normal | - | M + M |
| | 11.12t emblems, then team share 6-12 %; 11.12v stowage sets | t before v | M + M |
| Neutral | n1 kit additions -> n2a depot (+burnt), generator, crate -> n2b relay, archive -> u trench + rail-yard props + data -> n3 automated gun, unmanned artillery -> n4 bridge / rail spur / ore models; n5 wrecks v6 | l-kit (l1) merged; u and 11.14g never beside another `prop_defs.ron` package | 7+8+8+10+7+6+4 h, Sonnet |
| | Game: ore crystals blue-grey + bridge dressing; Roll fall style | n4; slot A | 6 h + 3 h |
| Infantry | 11.13a clip tool -> b sf_human_gen (H) -> c kit + painter, rifleman (H, look gate) -> g gear, all roles -> e clip library (H) | a starts from main; first builds Opus low, later rounds Fable low | 8+12+10+10+12 h |
| | 11.13d engine blend ([xhigh], slot A, independent); 11.13f roles in the game (last, slot A) | f needs c, g, e, d | 12 + 10 h |
| Engine | 11.11k haze -> l bloom -> p dust trails -> j1 terrain splat (H, needs 11.12r) -> q1 particle v2 (H, needs 11.12s) -> q2 effects (takes the prop smoke port) -> r1 lights (H) -> r2 emissive, night (H) -> j2 tufts -> j3 tracks -> n2 water -> m cascades (measure first); n1 coverage mips any time | strictly serial, one at a time | S..L |
| Sim | 11.14f death blast (fuel depot, barrels) | n2a for the look; serial sim slot | M |
| | 11.14g props on the maps (deliberate re-pins) -> 11.14h AI with props | u (so the maps are re-pinned once) | S/M + M |
| | Cover and prone [xhigh] (posture, cover per cell, save format step, `trench_cover` scenario) | u for trench defs; 11.13e shows prone | L, H |
| | Destructible / walk-over bridge [xhigh] | n4 models | 10-14 h, H |
| Ruins | 11.14l ruin stage and collapse for player structures | 11.12m, 11.14j (built), 11.11q; l0 has the ruin API only | M (+4 h remains add-on), H |
| Gate | 11.14m bench (5,000 units + 5,000 props), with B15 | all above; the owner runs it | S |

Suggested order for two laptop builders (A = engine and game picture, strictly serial; B = content, then sim; sim
packages one at a time, each moves the save format; never an 11.13d/f or 11.14l beside an 11.11 package):

| Step | Builder A | Builder B |
|------|-----------|-----------|
| 0 | J3c, then fix round R1 on the join | l2 fix round (running), then R2 |
| 1 | 11.11k haze | 11.12l-3 factory + barracks |
| 2 | 11.11l bloom | 11.12r tiles/tufts + 11.12s fx atlas |
| 3 | 11.11p dust trails | 11.12l-4 refinery |
| 4 | 11.11j1 terrain splat (H) | 11.13a -> 11.13b (H) |
| 5 | 11.11q1 particle v2 (H) | 11.13c (look gate) -> 11.13g |
| 6 | 11.11q2 effects (+ prop smoke port) | rest Meridian structures -> 11.12m Veyran |
| 7 | 11.11r1 lights | n1 -> n2a -> n2b |
| 8 | 11.11r2 emissive + night | 11.12u trench/rail -> n3 -> n4 -> n5 |
| 9 | ore crystals + bridge dressing, Roll style | sim: 11.14f blast -> 11.14g maps -> 11.14h AI |
| 10 | 11.13d blend [xhigh] | sim: cover + prone [xhigh] |
| 11 | 11.11j2 -> j3 -> n2 | 11.13e clip library; then sim: bridge [xhigh] |
| 12 | 11.13f roles in the game; 11.14l ruins | 11.12q, 11.12t, 11.12v |
| 13 | 11.11m cascades (measure), n1; 11.14m bench | spare / fix rounds |

## Proposed fix rounds for A and C (fewest rounds)

- R0 (running, no new brief): J3c on `join/look-v2` (A1, A2) and the structures round on `wp/11.12l-2-structures` (S1).
- R1, `join/look-v2`, one round after J3c is pushed (Opus low, about 3-4 h): docs A3, A4, A5, B5-B8 lines, B17, B18,
  B21 line; sim tests C1-C8 together (one crate, `sf_sim` + `sf_bridge`, no rule change expected; if C3 or C7 fails
  that is a new defect to report, not to pin); game/render/tools tests C9-C15. C16 only if B3 is not accepted as a
  doc line. Ends with one full CI run on both systems (A6).
- R2, `wp/11.12l-2-structures`, appended to the running round or one short round after it: S2 (merge the join after
  R1 so l2 picks up everything once), C17-C21, B11/B12 as doc lines.
- R3, orchestrator, no builder: section D (bodies, close #229/#236 branches, branch clean-up, open the join PR,
  PLAN.md pointer), the #249 sweep, and the owner questions B1, B2, B4, B9, B10, B13-B16 in one message.
