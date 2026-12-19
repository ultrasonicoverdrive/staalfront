# Pre-review sweep #253 (WP11.11k haze, head 06aeaa67, base 2da56262 = merge-base with join/look-v2) — Fable low, 18-12-2026, read-only

Method: git diff/show on the remote branch, gh pr checks. Nothing built or run. "Not verified" is said where so.

## CI
All nine jobs pass on 06aeaa67 (run 50193240646; workspace 28m50s, game 13m19s). The branch predates WP0.10 on the
join: after a merge of join/look-v2 the lint (`pick_tests.py --check`) will fail until `haze_gpu` has a row (D3).

## Concrete defects
D1 `crates/sf_render/src/renderer.rs` `set_haze` (off branch, ~1371-1376): switching the haze off at run time leaves
   the uniform as last written. The frame loop writes `haze_params` only while `haze_look` is Some (~2622-2643), and
   `smoke.wgsl` decides by `haze.sun_tint.w > 0.5`. After on -> off the buffer still holds w = 1 and the old camera,
   so every smoke puff is still hazed (with a stale eye and focus). "Off is the old picture bit for bit" is false for
   smoke after a switch. Not reachable in the game today (`--haze off` never switches on), reachable through the
   public API and by any later settings toggle. `off_is_the_old_picture_bit_for_bit` has no smoke in its scene, so it
   passes. Fix: in the off branch `queue.write_buffer(&self.haze_params, 0, bytes_of(&HazeParams::zeroed()))`; add a
   puff to the "switched off again" step of the off test (or to the smoke test: on, off, compare with never on).
D2 `crates/sf_render/tests/terrain_readability.rs` `the_haze_and_the_occlusion_floor_together_are_reported`: the doc
   comment says "asserts only the stripe limit and the close share"; the code asserts `body_de > 10.5` and the close
   share, and does not assert the stripe. Fix: add `assert!(m.stripe_de >= MIN_STRIPE_DE)` (the comment's promise) and
   correct the sentence.
D3 `scripts/test-tiers.tsv` (arrives with the join): no row for the new target. Add after merging the join:
   `sf_render	haze_gpu	gpu	-	-`. (`haze/tests.rs` and `haze_look/tests.rs` are unit tests, no row.)
D4 `docs/rules/haze_look.md` Rules table names a test that does not exist:
   `a_unit_at_the_top_edge_keeps_its_colour_contrast_with_the_ground`; the test is
   `a_unit_in_the_haze_keeps_its_colour_contrast_by_the_haze_it_takes`. Fix the name.
D5 No haze test runs with MSAA 4 (no `set_msaa` in `haze_gpu.rs`; the headless default is 1 sample). The game ships
   MSAA 4, so the multisampled depth binding of `fs_both`, `fs_haze_only` (`HazeGpu` layout `depth_entry(1, true)`) and
   of the smoke group, `rebuild_haze` after `set_msaa`, and "off is bit for bit" at 4 samples are covered only by the
   hand bench. Fix: run the off test, the three-states test and the GPU-vs-CPU column once more after `set_msaa(4)`
   (skip when unsupported, as msaa_gpu does).

## Readability test, line by line against the base
- Existing assertions: none removed, moved, weakened or made conditional. The only edits above line 1100 are
  `graded_margins` becoming a wrapper of `graded_margins_hazed(.., None)` and three `hz(...)` pass-throughs (identity
  for None). Limits 12 / 0.5 / 30 and the two occlusion tests (mean and floor 0.85) are untouched.
- New `every_shipped_light_keeps_the_three_limits_under_the_distance_haze`: the full three limits, plain and at
  occlusion 0.966, haze colour and sun tint, 3060 cases checked by count. Real.
- New report test (> 10.5, occlusion 0.85): a new, weaker rule beside the unchanged ones, not a replacement. But it
  records a fact the owner should see: at the occlusion floor the day light is 12.1 without haze (existing test,
  green) and 11.1 to 11.7 with the shipped haze at the screen corner. So the body limit of 12 is missed in that
  combination and the PR accepts 10.5 there. The doc says "a gap, not a pass". For the reviewer: is 10.5 a new limit
  (decision Tijmen) or should the haze give way (the design note haze-visible-design.md replaces this anyway)?
- `worst_screen_haze` is 1920 x 1080 only, zooms 0 / 0.12 / 0.30, ground at height 0. A wider window has a farther
  corner: at 21:9 my arithmetic gives u about 2.5 and a haze of about 0.05 (far layer starts at 2.15, max 0.5) against
  0.019 at 16:9, with 0.1 dE of margin at 0.019. So "the limits hold at the worst place a unit can stand" holds for
  16:9 and narrower only. Not verified by a run. The smallest fix is a clamp of the aspect in the test's claim (say
  so in the doc) or a second resolution in `worst_screen_haze`.
- `Haze::over` mixes in linear light on the pre-grade colour clamped to 0..1; the pass mixes in HDR before the grade.
  Equal while the scene is under 1.0; not verified for highlights.
- The assert `amount > 0.015` pins that the haze reaches the corner; an upper pin is the literal 0.0191 in haze/tests.

## "Haze off is the old picture bit for bit": path by path
- Never switched on, AO off, MSAA 1, no smoke: test (off test). Uses `fs_main`/no pass; nothing recorded.
- `enabled: false`, on then off, no focus: test, same scene (no AO, no smoke, MSAA 1).
- AO on, haze off or switched off again: test `with_both...` (flat ground only) plus unchanged `ao_gpu` goldens (the
  `fs_main` pipeline and text are unchanged; the layout grew by three bindings).
- Past the AO fade, haze off: `passes == (0, 0)` asserted; no pixel compare (nothing is recorded, so by construction).
- MSAA 4: not tested (D5).
- Smoke, haze never on: the uniform is zero, the branch is skipped; by reading only (smoke_gpu goldens are tolerance
  goldens, they pass on CI). Smoke after on -> off: wrong (D1).
- Depth store: now also kept when only the haze needs it (`smoke_drawn() || ao_active || haze_active`). Correct.

## Shroud
`amount * fog_explored`; in the shroud `explored` = 0, so `src = (0, ao)` in `fs_both` and `(0, 1)` in
`fs_haze_only`: exact. Test compares shroud pixels bit for bit (haze-only path, MSAA 1, no AO). Not tested with AO on
(exact by the formula). Caveats: (a) the sky branch (`z >= 1`) does not apply `fog_explored`; harmless at
`sky_amount` 0, wrong for undrawn pixels the moment it is raised; (b) `set_terrain` makes a new `HazeFog` with
`on = false`, so until the next `set_fog` the shroud is hazed; the terrain's own fog is rebuilt the same way, so the
game must resend in both cases (the game calls `set_terrain` at load only: runner.rs:1479, 3805); (c) `set_fog` with
a size other than the haze map's is silently not copied (`renderer.rs` ~2338) although the terrain took it: cannot
happen while both are built from the same map.

## Depth reconstruction
- Standard Z, not reversed: the scene pass clears depth to 1.0 and `haze_of` treats `z >= 1.0` as nothing drawn. Right.
- `world_at`: pixel centre + 0.5, y flipped, NDC z = depth (wgpu 0..1), divide by w. Right. `haze.size` is the
  renderer's size; not verified that the HDR target can never have another size (no render scale found by grep).
- MSAA: `textureLoad(scene_depth, px, 0)` is sample 0 against a resolved colour: fringe at silhouettes, stated as a
  gap, as the plan accepted. Unpinned (D5).
- Far plane: a pixel on the far plane exactly is treated as sky; with `sky_amount` 0 that is amount 0.
- Precision: f32 inverse of the view-projection on a 1024-cell map; the GPU-vs-CPU test measures 0.86/255 on one
  column at pitch 25 on a small scene. Not measured at map scale.

## Duplicated shader functions
`HazeParams`, `haze_amount`, `fog_explored`, `haze_colour` are copied into smoke.wgsl. `haze/tests.rs` cuts the
struct (`struct X {` to `};`) and each function (`fn name(` to the first `\n}`), strips `//` comments and blank
space per line, and compares the texts; it also counts the fields (matrix + nine vec4, 208 bytes). `world_at` and
`haze_of` are composite only. The CPU copy `haze::amount` is tied to the GPU by the pitch-25 column test (2/255; the
plan asked 1/255) and by literals. Weakness: `fn_text` ends at the first "\n}" at column 0, fine for these bodies.

## RON fields
- `sky_amount: 0.0`: parsed, range-checked, packed, read by the shader, pinned as the literal 0; no test at a value
  above 0 (stated gap). Rule 6 is met; the code path is dead in the shipped data.
- `near` (1.5, 3.0, 0.04), `far` (2.15, 4.0, 0.5), `height`, `sun_glow`: pinned by literals and by value tests.
  Swapping near and far is not detectable (stated).
- `DEFAULT_HAZE_LIGHT` is a Rust literal equal to the neutral preset (a test compares): a second copy of data.

## `#[allow(clippy::too_many_arguments)]`
Three added: `AoGpu::new`, `AoGpu::build` (ao.rs:340, 369), `CompositeGpu::new` (composite.rs:40), each 8 or 9
arguments after `haze` and `fog`. A reviewer may ask for one `HazeBindings { params, fog }` struct, which would remove
all three. `HazeGpu::new` and `HazeParams::new` have 7 and need none.

## Frame cost
Measured: one scene (`--crowd --fight --focus 512,512`, near zoom, MSAA 4, GTX 1650, 1600 x 900), three alternating
runs, on a laptop shared with compiles: composite pass 0.240 -> 0.327 ms mean, 0.39 -> 0.463 p99; "about 0.09 ms
mean, 0.07 p99". The p99 of the whole AO block moved 0.91-1.05 -> 1.10-1.11, so 0.07 is the composite's own stamp.
Not measured: the haze-only pass (the plan's "0.3 ms worst" case, far zoom), the smoke shader's extra work per puff,
the frame p99. The new stamp `composite_ms = ms(word 6, word 5)` is right (6 is written before the composite, 5 after).

## Rules changed and their pins (short)
Formula, scale, struct, text equality, shroud, three states, smoke, golden, `--haze`: each has a test (table in the
doc is accurate except D4). Unpinned: MSAA 4 (D5), smoke after off (D1), `sky_amount` > 0, the sun-side tint on the
GPU (CPU test only: `the_colour_turns_to_the_sun_side...`; the golden may or may not look towards the sun, not
checked), wide aspect, the height term on the GPU (CPU only), `set_fog` size mismatch.

## Claims without proof
- "Every picture is then the one from before WP11.11k, bit for bit": see D1, D5.
- "0 to 2 % on the screen at the game's pitches": 16:9 only.
- Mutation table: not re-run.

## Likely review findings
D1, D5, the 10.5 report threshold, the aspect ratio, the three clippy allows, `sky_amount` dead path, haze-only cost
not timed, and the main one the PR states itself: the effect is invisible at game zoom (follow-up 11.11k-2).
