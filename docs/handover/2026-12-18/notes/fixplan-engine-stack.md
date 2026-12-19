# Outcome check PR #266 (dust trails) and fix build plan for the engine stack

onderzoeker, Fable low, 18-12-2026. Read-only: `git show/diff`, `gh`; no checkout, no cargo, nothing run.
Head `origin/wp/11.11p-dust-trails` caf81d4f, base `origin/wp/11.11k-2-haze-mask` da51a7be, join merge 93089467
(second parent d3058bb9). Line numbers are of caf81d4f. "By arithmetic" = reasoned from the code, not measured.

## CI (18-12-2026, at the time of writing)

- #253, #257, #259: all 9 checks pass (both systems, checksums equal). No failing test.
- #266 (run 50284006956): 7 pass (lint, headless both systems, checksums equal, headless-rest, save-economy,
  save-game); `test (game)` and `test (workspace)` still pending. No failing test so far. Read them before the
  builder starts: a failure there is step 0.

## Part A. PR #266 checked

### Confirmed (with evidence)

- **Diff holds nothing outside the package.** `git diff 93089467 caf81d4f`: 36 files: effects.ron, LICENSES.md (1
  line), sf_data effects.rs, sf_game args.rs / fx.rs / fx/dust.rs / fx/dust_tests.rs / runner.rs (25 lines),
  sf_render effects.rs / renderer.rs (32 lines), 5 test files, 5 docs, 16 jpg. No `sf_sim`, no `.expected`, no
  golden, no `scripts/`, no `.github/`, no `.claude/`. The Bash-edit route left nothing behind.
- **Join merge 93089467 drops nothing.** Files that differ from both parents: only `tests/gpu/haze_gpu.rs`,
  `bloom_gpu.rs` (byte-identical to the parent's `tests/haze_gpu.rs`, `bloom_gpu.rs`: empty diff), `gpu/main.rs`
  (+2 `mod` lines), `scripts/test-tiers.tsv` (two rows renamed to `gpu::...`), `docs/progress.md` (both sides'
  notes kept). Files both sides changed since the merge base f8048324: only progress.md and test-tiers.tsv.
- **Determinism.** `dust_of_frame` takes `&SimSnapshot`; `terrain_under` (dust.rs:113) reads
  `self.map.terrain()` (`sf_data::terrain::TerrainLayer`, the map's static layer, `runner.rs:3187`) by
  `(x / 4 m) as u32`; nothing is written. The checksum test is true by construction (it cannot fail), which is fine.
- **Stripe limit: a new unasserted case, no existing assertion weakened.** `terrain_readability.rs` has 107 added
  and 0 removed lines; constants 12 / 0.5 / 30 untouched. The dust test (1534) asserts the body limit only and
  prints the rest.
- **Mask and bloom.** Dust uses the scene effect pipeline (mask target `untouched_target`, empty write mask) from a
  buffer of its own, which the emissive draw does not read. Drawn after the islands (renderer.rs:2946), so a disc
  lies over an island's ground but cannot change the mask: inside an island dust is unhazed, outside hazed.
- **"A unit is never under dust" holds for every mesh**: rigid, skinned (infantry), gear, cutout (trees), structures,
  wrecks are all drawn after line 2953; the dust writes no depth, so height differences do not matter. What the
  dust does cover: terrain, cell overlay, decals (tracks, scorch, aprons), contact shadows.
- **The 21 mutations**: every named test exists (dust_tests.rs 80-685, effects.rs tests, haze_gpu 1143-1225,
  bloom_gpu, sf_data). Not re-run.
- **Off = old picture** on the code paths: `dust_of_frame` returns before any state or generator use;
  `emit_ground` over an empty queue pushes nothing; `spawn`/`make_room`/`particle` consume the generator in the old
  order when the ground queue is empty; an empty list records no draw (renderer.rs:2947).
- **Ground order** (ore 1.0, road 0.7, grass 0.35) is stated openly as a deviation and pinned
  (`the_ground_decides_the_amount`, `the_shipped_dust_is_these_numbers`). Owner's call; see D6.

### Defects (builder, before review)

**D1. The discs are not flat on the ground; by arithmetic their lower half is cut off by the terrain.**
`emit_ground` (sf_render effects.rs:385) makes the ordinary screen-facing quad (`instance(pos, px, ..)`);
`effect.wgsl` gives the whole quad the depth of its centre and the pipeline tests `LessEqual` against the terrain
(renderer.rs:4333 ff.). The centre is 0.15 m above the ground (`lift_m`) and rises 0.25 m/s. At a pitch of 45 to
55 degrees every part of the quad more than about `height / cos(pitch)` (0.2 m at birth, about 1 m at the end of
life) below the centre lies behind nearer ground and fails the depth test, while the disc is 1.4 to 5 m across. So
each puff should show as an upper half disc with a hard straight lower edge near its brightest row. The GPU tests
do not see it: they lift the cloud 0.3 and 0.6 m and read its centre pixel. The docs and the PR call them "flat
discs on the ground", which the code is not. Not verified on a picture (the shots are at 6 fps and the puffs are
faint).

**D2. Under load the dust takes room from the smoke; "dust goes first" is true only against glow.**
`spawn` now refuses smoke when `self.len() > smoke_limit` (effects.rs:302), and `len()` counts the ground queue.
Dust may hold 40 % (1638); smoke (damage, wreck, exhaust, prop fires) is then refused from 75 % total, that is from
35 % of its own. `make_room` drops dust only at 100 %, which smoke never reaches. No test has dust and smoke in
the pool together in this direction (`dust_goes_first_when_the_pool_fills` fills smoke first;
`ground_dust_shares_the_budget..` uses glow). The other direction is also hard: with any 41 % of particles alive
(a battle) no dust at all is made (stated in the doc, fine).

**D3. The cap of 96 takes the first 96 in snapshot order and counts vehicles that make no dust.**
`dust_sources += 1` (dust.rs:214) comes before the ground lookup, so a vehicle on a bridge, on rock or with `n == 0`
uses a slot. The choice is stable from frame to frame (entity order, no flicker), but it is by entity number, not
by place on the screen: with more than 96 moving on screen, the same low-numbered vehicles have dust and the rest
never. `max_sources_holds` asserts counts only; which vehicles is pinned by nothing.

**D4. Cost is not shown against the plan's budget.** Plan (look-v2 section 6): 0.1 ms typical, 0.5 worst (40
vehicles abreast, close zoom). Measured: about 0.3 ms from frame counts in the 5000-unit crowd flight (mostly
middle and strategic zoom, 0 refused, capped at 96), one off run inside the on range; that is neither the typical
nor the worst case. The worst case is unmeasured and is a fill case: up to 1638 discs of up to 320 px, blended in
the multisampled scene pass; the bound by arithmetic is 1638 x pi x 160^2 = 132 Mpx, 64 screens of 1080p. There is
no fill budget on the ground draw (the plan said "inside the fill budget").

**D5. Stripe limit under dust is printed, not pinned.** Missed at dusk (yellow (240, 228, 66) on road from opacity
0.1, (245, 205, 40) on road from 0.45, (240, 228, 66) on grass at 1.0). A later colour change can add cases
silently. The test also runs in the plain light only (no occlusion, no haze): the sum is X1's.

**D6 (owner, no build).** Road 0.7 above grass 0.35 against the plan's "road less than grass". The road is where
the stripe limit is missed first. Recommend: keep the order (the road is drawn as packed earth), decide with the
pictures of step 1; one number in RON either way.

**D7 (small).** Screenshot pairs are not the same tick (on 194 / off 184, on 120 / off 116 ...) and were taken at
6 fps; no GPU test of "empty ground list = the picture bit for bit" and none of "dust on an island is unhazed"
(both true by construction, stated in the doc); a depleted ore cell stays type `ore` in the static layer, so it
keeps the full amount (not verified how the ore ground is drawn after harvest); `--check` and the tier rows were
not re-run here (the builder reports ok; no new test program, `dust_cloud.rs` is a helper).

## Part B. Fix build plan (one builder, Opus medium)

### Branches

- **Steps 0-4 (the dust's own defects) as new commits on `wp/11.11p-dust-trails`**: it is #266's fix round before
  its first review, and CLAUDE.md wants a fix round on the same branch.
- **Steps 5-12 on a new branch `wp/11.11t-engine-fixes` from the new dust tip, own PR with base
  `wp/11.11p-dust-trails`.** Why: one package per branch; the haze fixes are not dust and would double #266's diff
  for its reviewer; the dust tip is the only place where haze, bloom, mask and dust meet, and the tier tests must
  run there. #259's review then names 11.11t as the commit set that closes its defects. Same builder, one
  sequence. If the orchestrator wants one branch only: everything on `wp/11.11t-engine-fixes`, dust steps first.

### Order and steps

**Step 0. Sync, 0.5 h.** Read the two pending CI jobs of #266. `git merge origin/join/look-v2` (b07b36fa; the
branch holds d3058bb9, 8 commits behind: main merge, picker `--check` now fails on a `#[test]` in a program root).
Both sides touched `assets/LICENSES.md`, `sf_data/src/lib.rs`, `docs/progress.md`, `scripts/test-tiers.tsv`: keep
both. Proof: `python -I scripts/pick_tests.py --check`. No pin moves.

**Step 1. D1: a real flat disc, 2.5 h.** Files: `assets/shaders/effect.wgsl` (new `vs_ground`: the quad laid in
world x/z round the centre, size in metres, projected per corner; `fs_main` reused), `renderer.rs` (a
`ground_effect_pipeline` beside `build_effect_pipeline` 4333, same targets, depth `LessEqual` with a small
constant bias; used at 2946-2953), `effects.rs:373-405` (`emit_ground` writes the size in metres, `max_px` cap
converted, culled by the footprint), `dust.rs` (`lift_m` stays; `rise_mps` of `dust_trail` to 0 in effects.ron or
ignored for the ground queue), dust.md. First write the test and watch it fail on the present code. Test:
`gpu::haze_gpu::a_dust_disc_is_whole_and_lies_on_the_ground` (one shipped disc on level ground at the game's
pitch, no lift by the test: the drawn pixels are symmetric about the centre row within 5 %, and the height on the
screen is the width times sin(pitch) within 10 %). Mutation: use `vs_main` for the ground draw. Pins expected to
move: the three dust GPU tests' printed numbers (0.62, 0.41, 3267 px; they stay inside their limits), the 16
pictures (retake, same tick for on and off, D7), `ground_dust_is_emitted_only_by_its_own_draw` (size now metres).
Cheaper fallback if the look is worse: keep the billboard and give the ground draw depth compare `Always` (like the
islands); then the test asserts only the symmetry, and the doc drops "flat".

**Step 2. D2 + D3: pool and cap, 1.5 h.** `effects.rs:302`: smoke is refused by the count of non-dust particles
(`self.particles.len() > smoke_limit`); when the total would pass `smoke_limit`, the oldest dust is dropped for
each smoke particle made (extend `make_room` with the limit as argument). `dust.rs:210-216`: count a source only
after a ground with amount above 0 was found for at least one side; order the candidates by distance to the screen
centre before the cap (collect, sort by a total order on (distance, index), take 96) so the kept set is the middle
of the view and stable. Tests: `effects::tests::smoke_keeps_its_room_when_dust_is_in_the_pool` (40 % dust, then
smoke up to 75 %: none refused, dust dropped oldest first, glow still has its 25 %);
`dust_tests::the_cap_keeps_the_vehicles_nearest_the_middle_and_the_same_ones_every_frame`;
`a_vehicle_on_a_bridge_does_not_use_a_source`. Mutations: `self.len()` back in the refusal; the count before the
ground lookup. Pins that move: `max_sources_holds` (same counts expected), `dust_goes_first_when_the_pool_fills`
(the 41 % case stays), dust.md "shared pool" section rewritten.

**Step 3. D5: stripe cases pinned, 0.5 h.** `terrain_readability.rs:1534-1583`: assert the stripe and close-share
limits under dust for every case except a named list of the measured misses (dusk only), each pinned within 0.2;
a new miss fails. Mutation: road `lighten` 0.9. No limit moves.

**Step 4. D4: cost, 1.5 h (mostly waiting).** A bench scene for the worst case: `--dust-bench-close` or a small
match file: 40 vehicles abreast on ore ground at the nearest zoom, 20 s, alternating on/off, four pairs; and a
typical one (20 vehicles on road, close). Budget: 0.1 ms typical, 0.5 ms worst. If worst is over: lower `max_px`
(320) and `pool_percent`, or add an area budget in `emit_ground` (stop when the summed disc area passes
`dust.max_fill_screens`, new RON field, range-checked, pinned by a unit test with mutation "budget ignored").
Numbers into dust.md and the PR text. Push; #266 goes to its review with D1-D5 closed.

**Step 5. Structures and shadowless objects are hazed (sweep-259 defect 1, owner decision 1), 3 h.** New branch.
Files: `instancing.rs` (Motion 108-112, lists 680, build loop 1438-1480): an instance is hazed when
`motion.structure || shadow_class == ShadowClass::None`; per mesh the hazed instances are put first and
`hazed_counts: Vec<u32>` is kept (the `anim_lists` entry moves with its instance); `renderer.rs` `upload_units`
2074 stores the count per dynamic slot; the three dynamic loops (2986-3016 rigid, about 3054 skinned, about 3091
gear) draw `0..hazed` with `STATIC_CLEAR` and `hazed..count` with `unit_clear`, one extra draw call only for a mesh
that has both. Tests: `gpu::haze_gpu::a_structure_through_upload_units_is_hazed_and_the_unit_beside_it_is_not`
(structure motion and a unit motion of the same and of different meshes through `Instancer` + `upload_units`;
structure pixel hazed within 2/255 of the CPU haze, unit bit for bit clear; an ore-class object hazed);
`instancing` unit test on the order and counts. Mutation: `hazed` ignored (all `unit_clear`). Pins that move:
draw-call counts only where a mesh is mixed (expect none in shipped scenes; report any); game screenshots with
structures at the top of the screen (thresholds re-measured, never loosened, each with its cause);
`haze_look.md:57/209` become true; rename or keep `a_structure_on_an_island_is_hazed_and_a_unit_is_not` and say
it is the `set_scene` path. Wrecks and crates with a shadow keep their island (stated in the doc).

**Step 6. Islands with the occlusion, after live MSAA and resize; cutout (defects 2, 4), 1.5 h.**
`haze_gpu.rs:826 island_scene` gets an `ao: bool`; `island_exact` (887) runs also with `set_ao(Some(..))` on both
sides (path `fs_both`), once after `set_msaa(4)` on a live renderer and once after `resize`. New
`a_tree_over_an_island_is_hazed` (a foliage mesh over a unit's island writes 0). Mutations: `fs_both` reads a
constant 0 for the mask; the mask view not rebuilt in `set_msaa`; `fs_cutout` returns 1. No pin moves unless a
real stale-view bug shows, which is then fixed here.

**Step 7. Tier tests that can fail (defect 5 and the vacuous tests), 4 h.** `terrain_readability.rs:1183-1322`.
New helper `behind_silhouette(unit, level, pitch, heading)`: for the model's silhouette points the ground point
really behind each (footprint point pushed away from the camera by `height / tan(pitch)`), and for each the
island value from `sf_render::haze_mask::island_value` with the unit's contact-shadow half extents. The ground
there takes `screen_haze * (1 - island_value * clear_strength)`. Three asserted tiers, the owner's:
(a) silhouette ground with island value 1: body dE at least 12; (b) silhouette ground in the fade ring or past
it: body dE at least 10.5 at the haze it really gets; (c) no limit within 128 px of a glow (the halo test keeps
its exemption, stated). Loop: every shipped light, plain / ao 0.966 / ao 0.85, the 8 haze amounts of the design
up to the screen's worst, 16:9 and 21:9, both pitches, 8 headings, every unit model. Replaces
`every_shipped_light_keeps_the_three_limits_under_the_distance_haze` and `.._at_21_to_9` (keep the two pins 0.2561
and 0.3016) and turns `the_far_ground_margins_are_reported` into the far-ground minimum over amounts and both
ratios, pinned within 0.1 (FAR_GROUND_BODY_DE re-pinned: expect lower numbers than 7.26 / 7.38 / 6.74 / 10.68,
because dE is not monotone in the amount; reported, that ground is not behind a unit once step 8 holds).
Mutations: dusk haze colour to (0.6, 0.3, 0.1); `clear_flat.plus_m` 0; `near.max` 0.6. Each must fail a tier.

**Step 8. Make the tiers hold, 2 h.** Expected first result of step 7: tier (b) fails for tall units (the island
is centred on the footprint; a 2.4 m turret or a 1.8 m man projects its own height behind it, and far ground is
6.7 to 7.4 for three lights). Order of remedies, data first: raise `haze_look.ron` `units.clear_flat.plus_m`
(1.0) and `clear_outer.plus_m` (2.0) until (a) and (b) hold for every unit; if the screenshot then shows no haze
left between units in a loose group, instead add the unit's height to the island (one float in the island
instance, pushed up-screen by `height / tan(pitch)`: `haze_island.wgsl`, `haze_mask::island_value`,
`shadow.rs`); only if neither holds, lower `near.max` / `far.max`. Pins that move and why: sf_data literal pins
of haze_look.ron, `island_constants`, `the_haze_is_visible_at_the_top_of_the_game_camera..` (must still pass:
the haze stays visible on open ground), `haze_256.png` only if `max` moves. One screenshot pair at the same tick
with open ground and a base in the top third... the base waits for the join; open ground and a mixed army now
(defect 6).

**Step 9. Cost against 0.1 / 0.34 (defect 3, owner decision 5), 1.5 h (mostly waiting).** Release builds of
`origin/wp/11.11l-bloom` (parent of the mask) and of the tip in two slots; `--crowd --units 5000 --bench
--seconds 20`, three alternating runs each: parent, tip `--haze off`, tip `--haze on`. Accept: off minus parent
under 0.1 ms mean, on minus off at most 0.34 ms mean. If off is over 0.1: skip the mask clear and resolve while
the haze is off (attach still needed; `StoreOp::Discard` already), measure again. Numbers and budget into
`haze_look.md` and the PR text.

**Step 10. P3 decal and track cut-off by zoom, 2 h (fits; last, drop first if the hours run out).**
`sf_data/src/decal_look.rs` (`Tracks` 90, `Marks` 83: `far_at`, `fade_band`, range-checked), `decal_look.ron`,
`sf_render/src/decal.rs:492 DecalBook::build` (zoom argument: skip track and mark pieces past `far_at`, scale
opacity in the band; aprons stay), `sf_game/src/decal_feed.rs:83 frame`, `runner.rs:3144`. Tests: past `far_at`
no track instance; opacity falls monotonically in the band; `far_at: 1` is the old instance list bit for bit;
bench `--decals-full` at far zoom before and after. Mutation: band ignored. Pins: shipped `far_at` chosen so
`decals_256.png` and the decal game shots (near zoom) do not move; sf_data literal pins get two fields.

**Step 11. Docs, tiers, full local selection, 1 h.** dust.md, haze_look.md, effects.md, progress.md; picker
`--check`; `pick_tests.py --base origin/wp/11.11p-dust-trails --also sf_game/effects_screenshot --run`; fmt,
clippy; push, no CI wait.

### Total

Dust branch: steps 0-4 = 6.5 h. `wp/11.11t-engine-fixes`: steps 5-11 = 15 h (13 h without P3). Total 21.5 h,
two working sessions of one builder; steps 4 and 9 are mostly waiting for release builds and can overlap the
writing of the next step.

### Waits for the join (not possible on this stack)

- The game test "a v6 structure at the top of the screen is hazed and its damage smoke starts at `fx_smoke*`"
  (improvement-plan I5): structures #247-#260 are not in this stack. Step 5 proves the renderer path with a
  structure motion only.
- Structure picture thresholds under haze, bloom and mask together; the base in the top third of the haze
  screenshot; dust against structure aprons and yards; a structure's smoke share of the pool beside dust (D2's
  rule is tested with pool calls only).

### Left for X1 (`wp/11.11s-readability-sum`)

- The one sum-of-veils test: light + grade, occlusion floor 0.85, island ring, bloom halo at 128 px and dust at
  its densest together, 16:9 and 21:9; today step 7 has haze + occlusion, the halo test has haze + halo, the dust
  test has dust alone in the plain light.
- The budget table in `docs/rules/readability.md` whose rows sum to the limit, with the stripe-under-dust
  exceptions of step 3 as stated rows (or the road's `lighten` lowered there).
- Splat tiles (j1) in the same test.

### Condition for merging the engine stack into `join/look-v2`

All of: (1) #266 with steps 0-4 and the 11.11t PR each swept and APPROVED by `reviewer`; #253, #257, #259
APPROVED with their open sweep defects named as closed by 11.11t; (2) CI green on both systems on the 11.11t tip
after the merge of the current join, checksums equal, no `.expected` moved; (3) the three tier asserts of step 7
pass and each of their three mutations was shown to fail; (4) measured: haze off minus parent under 0.1 ms,
haze on minus off at most 0.34 ms, dust at most 0.5 ms in the close worst case; (5) every moved pin or golden is
listed with its cause in the PR text; (6) `pick_tests.py --check` ok. Then merge the tip into `join/look-v2`
with a merge commit (it holds all four PRs), read the join's push run on both systems, and only then I4/I5
(structures, the first combined tip) and X1.

## Not verified

- D1's half disc on a real picture (arithmetic from shader, pipeline and numbers; step 1's test settles it).
- The two pending CI jobs of #266; the builder's local test run, `--check`, and the 21 mutations (names checked,
  not run).
- The worst-case fill cost (a bound, not a measurement); whether the present island already covers some units'
  silhouettes (sweep-259's arithmetic, not measured); the exact line numbers of the skinned and gear loops.
- How the ore ground looks after harvest, and whether a mesh is ever shared by a structure and a unit.
