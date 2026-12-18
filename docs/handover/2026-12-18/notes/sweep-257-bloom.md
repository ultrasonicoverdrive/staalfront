# Sweep PR #257 wp/11.11l-bloom (head 955ae818, base wp/11.11k-haze 06aeaa67)

Read-only, by git show/diff; nothing built or run. CI at sweep time: lint, headless (Linux, Windows), checksums,
headless-save-game, headless-save-economy pass; test (workspace) and test (game) pending; no failure yet.

## Concrete defects (builder, before review)

1. Worst-case claim of the halo test is false. `crates/sf_render/tests/bloom_gpu.rs` (`the_halo_beyond_its_reach_is_inside_the_readability_budget`,
   comment "the most light the pool puts in one place") and `docs/rules/bloom_look.md` Readability item 3 use nine 50-68 px glows.
   `assets/config/effects.ron` has `explosion_large` count 14 and `blast_demolition` count 10, both capped at `max_px` 64, and
   `flash_howitzer` 7; several explosions overlap in a crowd fight. The scene is `explosion_medium`. Margin today 0.00003 against
   0.0002, so it probably still passes. Fix: 14 glows of 64 px (and one case of two explosions side by side), or reword to
   "one medium explosion" in test and doc.
2. `terrain_readability.rs` doc of `the_haze_and_the_margins_at_21_to_9_are_reported`: says it asserts "that the haze there is more
   than at 16:9 and what it is"; it only asserts `wide > normal`. 0.0521 is not pinned. Fix: assert `(wide - 0.0521).abs() < 0.0005`
   or drop "and what it is".
3. `min_px` pin does not cross the threshold. `the_shares_scale_each_source_and_a_grown_quad_keeps_its_light` compares a 1 px and a
   4 px dot; both are grown to 12 px, so it pins `keep^2` between two grown quads only. A wrong normalisation against an ungrown quad
   (for example keep instead of keep^2 is caught, but a constant factor on grown quads is not) passes. Fix: add `dot(24.0, c)` and
   assert `dot(24)/dot(4)` about 36.
4. `HALO_BUDGET` 0.0002 is two unlinked literals (`terrain_readability.rs` f64, `bloom_gpu.rs` f32). One can move without the other.
   Fix: one `pub const` in `sf_render::bloom` (or a doc-hidden test constant) used by both.
5. "No glow in the frame = old picture bit for bit" is tested only at MSAA 1, neutral grade, no haze, no occlusion, flat smoke
   (`bloom_on_with_nothing_glowing_...`); `off_check` covers MSAA 1 and 4 only. By reading the code it holds on every path (strength 0
   skips the branch in `post.wgsl`, depth store op unchanged, no pass), but the PR body claims it generally. Fix: run the no-glow
   case once with `set_msaa(4)`, haze + ao on, a graded look (mode 1, LUT) and a soft smoke puff.

## For the reviewer's brief (judgement, not clear defects)

- Readability: `every_shipped_light_keeps_the_three_limits_under_the_haze_and_the_bloom_halo` loops over `[("plain", light)]` only. The
  game ships with occlusion on; under the occlusion's mean day and overcast have budget 0, so for the shipped configuration the test
  asserts nothing. And the budget is only enforced by `bloom_gpu` beyond 128 px from a glow's edge; inside, the same test prints
  halo above 0.05 (250 times the budget; doc 0.119). So the limit is knowingly missed near every explosion: owner decision, stated in body and doc.
  The halo is modelled as equal in all channels; real glows are orange.
- No existing readability assertion or golden weakened: `terrain_readability.rs` diff only adds (`add` field 0.0 in old cases, a
  new stripe assert, new tests); the 10.5 bound is old. Only golden change is new `bloom_256.png`. Golden tolerance 12/255 at 2 % may be
  blind to strength changes (other tests pin strength by order only: `stronger > base`).
- "Karis average" is an unnormalised damping 1/(1+luma/knee) per group: every bright core loses energy (gain 2.5-3 times a flash of
  luma about 0.8 gives luma 2 to 2.4: about 35 % off at the core). Doc states 8 % at 0.7 "and more above". Energy test uses a dim glow on purpose.
- Depth test: instance-centre depth against 4 taps (columns/rows 1 and 3 of the 4x4 block, sample 0 under MSAA). Thin geometry on
  columns 0/2 is missed (sub-pixel leak, harmless). When the screen is not a multiple of 4 the target is `div_ceil`, NDC spans up to
  3 px more than the screen, but the taps use `x * 4`: up to 3 px misregistration of the depth test at the right/bottom edge. Sky
  (depth 1) passes. Tested only with a large wall (MSAA 1 and 4).
- Class marker: only `effects::instance` and `tracer_dots` make instances; glow flag gives alpha exactly 0, smoke alpha above 0, a
  fully faded smoke has rgb 0 and is dropped (CPU count and shader both). Robust for today's callers. CPU `glow_count` counts off-screen
  and hidden glows, so the chain runs for those too (picture unchanged, cost not).
- HDR/order: bloom added to the HDR scene before `mode == 0` return, clamp and LUT: as planned. It samples with the LUT's sampler
  (linear, clamp today): a change to that sampler changes the bloom.
- Numbers in code: `DOWNSCALE` 4 in Rust and literal `* 4`, taps `1 + 2 * i` in `effect.wgsl` (coupled, no test ties them);
  `DEFAULT_BLOOM_LIGHT` 0.8/2.5 in Rust (compared with the neutral preset by a test, as the haze does); `max(.., 0.5)`, `radius + 1.0`.
- RON: both files range-checked on load, both ends tested, unknown fields refused, shipped values pinned as literals. `bloom` in a
  light preset is required (no default): any other light_look text in tests must have it (CI decides).
- VRAM: `bloom_vram_bytes()` is the formula, 0 when `None`; release is by drop (post pass rebinds the black texel). 2.74 MB at 1080p, plan 3 MB.
- Resize and MSAA switch call `rebuild_bloom` beside `rebuild_haze` (both sites). Test resizes to 480 x 270 but does not compare
  the picture with a fresh renderer of that size.
- Cost: 0.03 ms mean is over all frames, most without a chain; two of three runs read; no explosion frame measured. Plan budget
  0.25 typical / 0.45 worst is not shown for a recorded frame.
- Mutations: all eight named tests exist. "min_px ignored" relies on rasterisation of a 1 px quad at quarter size (plausible, not re-run here).
- Haze fixes of 76fe6f3a: 1 zeroed uniform write on off + smoke puff in off test: done; 2 stripe assert: done; 3 tier rows
  `bloom_gpu`, `haze_gpu` (gpu): present; 4 doc test name exists (`haze_gpu.rs:657`); 5 MSAA 4 variants of off, three states,
  GPU-vs-CPU: done; 6 21:9 report: done, asserts one inequality (defect 2). Day/overcast miss body 12 at 21:9: owner decision.
- `sf_sim` not in the diff. `fx.rs:2314` (a bench in tests) still calls `set_effects` (all particles): fine, bloom off there.
- Not verified: anything that needs a run (tests, mutations, cost, goldens of the skipped sf_game screenshot targets).
