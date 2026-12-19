# Improvement plan look-v2 (onderzoeker, Fable low, 18-12-2026)

Replaces the lists in `open-items.md` (A-E, R0-R3, the 13 steps) and the open items of the sweeps. Evidence for the
new findings is in `integration-check.md` (IC n.n). Hours are my estimates. Models by the house rule: first builds
Sonnet medium; fix rounds and heavy work Opus low; infantry first builds Opus low; sweeps Fable low.

Lanes (never the same files at once)
- **Lane A, engine and game picture**: `crates/sf_render/src`, `crates/sf_game/src` (runner, fx, light), shaders,
  `assets/config/*_look.ron`, `terrain_readability.rs`. Strictly serial.
- **Lane B, content and tools, later sim**: `tools/sf_model_gen`, `tools/sf_fx_gen`, `tools/sf_terrain_gen`,
  `tools/sf_asset_check`, `assets/set_v6`, `assets/design`; sim packages one at a time (each moves the save format).
- Shared by both, append-only, the second to merge keeps both blocks: `assets/LICENSES.md`, `docs/progress.md`,
  `scripts/test-tiers.tsv`, `tests/gpu/main.rs` `mod` lines. Sim packages and 11.13d/f, 11.14l never beside an
  11.11 package.
- Third slot (read-only): the sweep before each review, CI batch checks, section 5 paperwork.
Rules kept: picker-selected tests locally, no force-push, builders do not edit PLAN.md or CLAUDE.md, CI is read
later in batch.

## 0. Done since open-items.md (dropped)
A1, A2 (J3c is in the join), A6 (join push run 50218197054 green on both systems), S1-S3 and R0/R2's merge (l2..l6
hold the join; structures reviewed as one stack from the tip), B10 (shared sibling PNG shipped in l3), B18 (bound
back at 0.10, `docs/progress.md:4986`), #249 (merged to main), steps 0-3 of the build order except 11.12r/s:
11.11k, l, k-2 built; l3, l4, l5, l6 built. Sweep-253 D1-D5 and sweep-257 1-5 (done in #257/#259), sweep-255 1-6
(done in #258), sweep-254 D1, D3, D4, D6 (fix round 84900e60), sweep-258: radar flag / `lod-size`, `let _ = i`,
chimney anchors, tank torn (done in l6). Not re-checked, carried as open below: sweep-258 M3 and the weak l5
asserts (l6 says "new carrier tests": the sweep of #260 confirms), C17-C21.

## 1. Integration breakages (first)

**I1. l6 fix round** - branch `wp/11.12l-6-structures-look` (#260), Opus low, 1 h, lane B
- `tools/sf_asset_check/tests/source_assets.rs:155`: finished power plant and radar now have `team-mask-top`
  (IC 1.2.2). Either list the two with the reason or make the finished states clean again; say which in the doc.
- Dead test commands in live docs (`docs/bench/README.md:157`, `docs/rules/foliage_look.md:44`,
  `docs/rules/icons.md:165/179/197`, `docs/pipeline/likeness.md:9`, `rust_painter.md:13/274`, `collision.md:51`,
  `vehicles.md:151-152`) to `--test <program> -- <module>::`.
- Proof: `sf_asset_check/source_assets`, lint; CI workspace job green on #260. Then a Fable sweep of #260.

**I2. Join takes main** - branch `wp/0.13-join-sync` from `join/look-v2`, PR into the join, Opus low, 2 h, lane A slot
- `git merge origin/main` (after #261-#264 are merged there, so it is done once); row `sf_data	campaign	fast	-	-`
  (IC 1.2.1); run `sf_data/campaign` against the join's `unit_defs.ron` and fix what moves.
- Doc lines that were R1: A3 (`docs/rules/economy.md:884`, `harvest.ron:72-80`), A4 (`docs/progress.md:4884`), A5
  (exit spread paragraph in `docs/rules/ai.md:1167`), B3, B5 (`body_digest` line in `docs/rules/save.md`), B6, B7,
  B17, B21 (`docs/rules/props.md`), sweep-254 D5 (reviewer.md is not a builder file: hand to the orchestrator).
- Proof: `pick_tests.py --check`, picker tests, full CI on the join push (both systems).

**I3. Haze mask fix round** - branch `wp/11.11k-2-haze-mask` (#259), then merged up into 11.11p; Opus low, 5 h, lane A
- Structures and shadowless objects are hazed (IC 2.1, owner decision 1): a per-slot `hazed` flag from the
  instancer (`instancing.rs:110` `structure`, `ShadowClass::None`), `set_blend_constant` per group in the three
  dynamic loops (`renderer.rs:2954`); correct `docs/rules/haze_look.md:57/209` and the PR text.
- Tests: a GPU case through `upload_units` with a structure motion beside a unit (structure pixel hazed, unit not);
  `island_exact` with `set_ao(Some)` and after `set_msaa(4)`/resize (defect 2); a cutout mesh over an island
  (defect 4); the far-ground report over the 8 amounts and 21:9, smallest pinned (defect 5).
- Cost: haze off against the parent, three alternating runs, both numbers against 0.3 / 0.1 in the PR (defect 3);
  one screenshot pair at the same tick with open ground and a base in the top third (defect 6).
- Proof: `sf_render gpu::haze_gpu`, `terrain_readability`; mutation `hazed` flag ignored.

**I4. Structures stack into the join (J4)** - orchestrator, no builder, after I1 is green and swept
- Merge `wp/11.12l-6-structures-look` into `join/look-v2` with a merge commit (it already holds the join: fast
  merge). Read the join push run on both systems. #247-#260 then count as inside the join.

**I5. First combined tip** - branch `wp/11.11p-dust-trails`, first step of its next round, lane A (in 11.11p's hours)
- `git merge origin/join/look-v2` after I4; resolve `assets/LICENSES.md` by keeping both blocks (IC 1.1).
- This is the first run with haze, bloom, mask and v6 structures together (IC 1.2.9): run the picker with
  `--also sf_game/gpu --also sf_game/logic`; re-measure, do not loosen, any structure picture threshold that moves
  and report each with the cause.
- Add one game test: a v6 structure at the top of the screen with the haze on is hazed, and its damage smoke still
  starts at `fx_smoke*` (pins I3 and l6 together).

## 2. Cross-lane contracts

**X1. Readability under every veil at once** - `wp/11.11s-readability-sum` from the engine tip, Opus low, 4 h, lane A
- One test that applies the veils together as the game draws them: light + grade, AO at its floor 0.85, the
  island's fade ring (0 to full haze), the bloom halo at 128 px, dust at its densest (after 11.11p), at 16:9 and
  21:9; one table of budgets in `docs/rules/readability.md` whose sum is the limit (owner decision 2 gives the
  floor). Replace the two vacuous "under the distance haze" tests by cases that can fail for a haze colour.
- Add splat tiles to the same test when j1 lands (IC 2.6). Files: `terrain_readability.rs`, the doc.

**X2. VRAM ledger** - `wp/11.12w-vram-ledger` from the join after I4, Sonnet, 4 h, lane B
- A test in `sf_asset_check` (or sf_game logic) that sums `texture::texture_bytes` over every model the game loads
  for a two-faction match plus the engine targets' `vram_bytes` at 1080p MSAA 4, against a number in RON; prints the
  table. Structure image side per footprint as data (owner decision 3). Answers whether sets load per match.
- Proof: the test; a mutation (one more 2048 image) fails it.

**X3. Anchor names as one contract** - in X2's PR or the l7 PR, Sonnet, 1.5 h, lane B (doc + one test)
- `docs/rules/anchors.md`: every prefix (`muzzle`, `fx_smoke`, `fx_fire`, `fx_chimney`, `fx_steam`, `fx_dust`,
  `light_`), who writes it, who reads it, whether it carries a direction. A test that every anchor of every set_v6
  file has a listed prefix. The loader keeping `light_*` belongs to 11.11r1 and follows this table (IC 2.2).

**X4. Sim and game tests owed (was R1)** - `wp/11.14n-owed-tests` from the join, Opus low, 4 h, lane B sim slot
- C1-C8 in `sf_sim`/`sf_bridge` (no rule change expected; a failing C3 or C7 is a defect to report, not to pin);
  C9-C15 in sf_game, sf_render, tools (C12: only the over-budget branch is missing). C16 only if B3 stays open.

**X5. Structures tests owed (was R2 + sweep-258)** - in the l7 PR below, lane B
- C17-C21, range checks for the l3-l5 `detail` blocks and `yard.sheet`, team carriers asserted in 3D (M3), the
  quick-save test asserts `settle` returned Ok, the factory level-1 control assert, B11/B12 as doc lines.

**X6. Picker hardening** - `wp/0.14-picker-roots` from the join, Sonnet, 2 h, either lane when idle
- `--check` fails when a program root holds a `#[test]` (`pick_tests.py:214-236`); a `main.rs` diff that only adds
  `mod` lines selects only those modules; optional scan for process-wide state. Proof: picker unit tests.

## 3. Remaining build programme (two builders)

| Step | Lane A (engine, serial) | Lane B (content, then sim) |
|---|---|---|
| 1 | I3 haze mask fix round | I1 l6 fix round; then X2 + X3 |
| 2 | I2 join sync; 11.11p dust trails (with I5) | 11.12r1 splat sets + rut normal, r2 tufts (Sonnet, 4 + 2 h) |
| 3 | X1 readability sum | 11.12s fx atlas + water (Sonnet, 5 h) |
| 4 | 11.11j1 terrain splat (Opus low; needs r) | l7 rest Meridian: defence tower, advanced defences, decoy, shipyard, with X5 (Sonnet, two PRs, 10 h) |
| 5 | 11.11q1 particle v2 (Opus low; needs s; class marker in its own field, IC 2.2) | 11.12m Veyran structures (Sonnet, 3 PRs, 14 h) |
| 6 | 11.11q2 effects, prop smoke port, chimney and steam anchors | 11.13a clip tool -> 11.13b sf_human_gen (Opus low) |
| 7 | 11.11r1 lights (loader keeps `light_*`), r2 emissive + night | 11.13c kit + rifleman (look gate) -> 11.13g roles |
| 8 | ore crystals + bridge dressing, Roll style | n1 -> n2a -> n2b -> 11.12u -> n3 -> n4 -> n5 (Sonnet) |
| 9 | 11.13d blend [xhigh] | X4, then sim: 11.14f blast -> 11.14g maps -> 11.14h AI |
| 10 | 11.11j2 tufts -> j3 tracks -> n2 water | sim: cover + prone [xhigh]; 11.13e clip library |
| 11 | 11.13f roles in the game; 11.14l ruins (v6 rubble replaces set_v5, IC 2.4) | sim: bridge [xhigh]; 11.12q, t, v |
| 12 | 11.11m cascades (measure), n1; X6 | 11.14m bench with gate G2 (owner runs it) |
Each engine package states in its PR: the second colour target on any new scene-pass pipeline, what it writes into
the haze mask, its class for bloom, its line in the X1 budget table, measured cost against look-v2 §13.
Bench gates on the laptop after steps 2, 5 and 7 (look-v2 §13); if the worst cases sum past 6.5 ms before r1, build
the half-resolution smoke target first.

## 4. End game
1. Freeze points instead of one review: the reviewer (Opus medium) takes the join in slices that each compile and
   have green CI, by lane and by the own commits of each PR: (a) main...join as it is now, by lane (engine 11.11a-i/o,
   content 11.12a-p, props 11.14a-k, test speed 0.10-0.12); (b) structures l0-l6 from the l6 tip; (c) engine k, l,
   k-2, p from the p tip. The final Opus-high review then reads only cross-lane contracts (this file's sections 1-2)
   and the reviewer verdicts.
2. Order into the join: structures (I4), then engine p after I5; later packages merge into the join one by one as
   they pass sweep + review, lane B before lane A when both are ready (lane A re-measures pictures).
3. Join -> main: one PR, **merge commit** (decision 4), after `git merge origin/main` into the join (I2 repeated if
   main moved) and a green push run on both systems. Before it: PLAN.md gets the package list or a pointer
   (orchestrator), stale PR bodies of open-items D corrected, B19 handed to the reviewer as brief.
4. After the merge: close what GitHub did not close, delete `wp/11.14e-props-in-game`, `wp/11.16-test-opt-level`
   and the merged branches in one batch (268 heads today), remove the finished worktrees' target dirs.
5. Final review brief: IC sections 1-2, the X1 budget table, the X2 ledger output, the bench numbers of 11.14m,
   the owner decisions below with their answers, B19's list.

## 5. Paperwork for the third slot (no builder)
Stale bodies: open-items D list plus #256, #258, #259 (IC 3); retarget nothing (the stacks land through their
tips); sweep #260 after I1, sweep 11.11p before review; read CI in batch for #261-#264 and merge them before I2.

## 6. Decisions only the owner can make
1. Buildings in the haze: hazed like the ground, or clear like units? Recommend hazed (they are large and stand
   still; clear buildings on hazed ground look cut out). I3 builds this.
2. Readability with all veils together: hold 12 everywhere, or accept a stated lower floor at the top of the
   screen? Recommend: 12 on the island's flat part, a floor of 10.5 on the fade ring and far ground, and the halo
   inside 128 px of an explosion exempt, all in one table (X1).
3. Structure image size: 2048 for all 22 player structures (492 MB VRAM, about 130 MB in git) or 1024 for
   footprints of 2 x 2 and smaller? Recommend 1024 for the small ones and a stated VRAM budget (X2).
4. Join into main: merge commit or squash? Recommend merge commit (closes 40 PRs as merged, keeps the history; the
   one non-compiling commit b832bf94 gets a doc line).
5. Haze mask cost 0.34 ms mean against a budget of 0.3: accept, or spend a round on it? Recommend accept once "off
   against parent" is measured under 0.1.
6. Shadow exception list grown from 79 to 141 cases (B1) and the photo deck's old bridge colour (B2): accept?
   Recommend accept B1 with the report written, regrade the bridge tile with 11.12r.
7. AI exit spread worse with wide bodies (B4) and the loosened bounds of #244 (B9): accept for now with a follow-up
   package "staging spacing by body"? Recommend yes.
8. Unused flipbooks `dust_puff.png`, `explosion_smoke.png` (B13): keep for 11.11p/q or drop? Recommend keep until q2.
9. Old stripe layouts in the screenshots of 11.12j, j2, k (B14): retake? Recommend retake once, at the end.
10. Gate G2 bench on the laptop (B15) is still owed: when? Recommend after step 2 of section 3.
11. Delete `wp/11.7f-1-rifleman-role` once 11.13a merges (B16)? Recommend yes.

## Owner decisions, Tijmen 18-12-2026 ("doe wat je voorstelt")
1. Buildings are hazed.
2. Readability with all veils: body dE 12 on the unit's island; 10.5 on the island's fade ring and far ground; no limit within 128 px of a glow.
3. Structure images: 1024 for footprints 2x2 and smaller, 2048 otherwise; a VRAM budget is added.
4. Join into main as a merge commit.
5. Haze mask at 0.34 ms accepted once off-against-parent is under 0.1 ms.
6. Shadow exception list (141 cases) accepted; bridge regrade with 11.12r.
7. AI exit spread and the loosened #244 bounds accepted, follow-up package after the final review.
11. Delete `wp/11.7f-1-rifleman-role` after 11.13a is in main.
Order of work: the plan's order (I1, I3, I2, I4, I5, X1/X2, ...).
