# Build plans WP11.11q0 and WP11.11j0 (Fable low, 20-12-2026)

Read-only research at `origin/main` 90667d14 (the docs branch `wp/0.111-quick-wins-brief` only adds the hand-over text). Nothing built, no cargo run, no file written. Line numbers are those of `origin/main`. The opacity, slope and noise numbers are my own scratch calculations (Python, outside the repo).

**Can the two be built at the same time?** Yes: q0 on one slot, j0 on the other. Both touch `sf_data`, so they share four files, all by adding lines:

| Shared file | q0 | j0 | Conflict |
|---|---|---|---|
| `crates/sf_data/src/lib.rs` | `pub mod curve;` | `pub mod terrain_weights;` | trivial, keep both |
| `scripts/test-tiers.tsv` | no new row | 1 row | none |
| `assets/LICENSES.md` | none (no new file) | 1 row | none |
| `docs/progress.md` | append | append | keep both blocks |

- j0 touches no file of `sf_render` or `sf_game`.
- q0 edits `crates/sf_render/src/effects.rs`, `smoke.rs`, `crates/sf_game/src/fx.rs` and `effects.ron`. It must not run beside WP1.17, which reloads the dust block through the same `fx` code.
- Both rebuild everything above `sf_data` in their own slot.

---

# Build plan WP11.11q0 particle-curves

Branch `wp/11.11q0-particle-curves`, PR against `main`, 6 h, Opus medium, one slot.

## 1. Goal and out of scope

Goal:
- A shared presentation curve type `sf_data::curve::Curve` (2 to 4 linear keys).
- Optional `alpha_curve` and `size_curve` per effect in `assets/config/effects.ron`. Absent means today's shape, exactly.
- `dust_trail` gets a plateau, so the trail reads with the 0.6 cap unchanged.
- The soft smoke puffs are sorted back to front by view depth, stable, before upload.

Out of scope:
- No change to the 0.6 cap, to dust rate, colour, size, life or the fill budget.
- No `colour_end`, no fire class in the sorted list (q1), no flipbook change, no shader change.
- No sort of the ground dust discs or of the glow particles.
- No `sf_sim`, `sf_bridge` or snapshot change. No new dependency.

## 2. What exists today, and where the research is wrong

| Fact | Where |
|---|---|
| `EffectDef` has count, life, size, growth, colour, alpha, glow, rise, spread, sound; `deny_unknown_fields` | `crates/sf_data/src/effects.rs:107-130` |
| Per-effect range checks | `effects.rs:491-520` |
| Dust cap `in_range("dust.effect alpha", e.alpha, 0.05, 0.6)` | `effects.rs:627` |
| Shipped pins `every_shipped_effect_is_these_numbers`, `the_shipped_dust_is_these_numbers` | `effects.rs:862-905`, `:1100` |
| `dust_trail`: life 1.80, size 0.9, growth 1.3, alpha 0.60, smoke class; `smoke_fade_in: 8.0` | `assets/config/effects.ron:109`, `:40` |
| `BurstDef` (Copy, 8 fields) and `From<&EffectDef>` | `crates/sf_render/src/effects.rs:132-163` |
| `Particle` is 48 bytes, pinned; the `flags` byte is full | `effects.rs:166-180`, `:1235` |
| Ground dust alpha: `p.alpha * (t * fade_in).min(1.0) * (1.0 - t) * model_weight` | `effects.rs:417-419` (`emit_ground`) |
| Other particles: glow `1.0 - t`, smoke the same tent; flash has its own hold | `effects.rs:476-493` (`emit_with`) |
| Size sites: `p.size_m + p.growth * p.age` | `effects.rs:422`, `:499`, `:516` |
| Soft puffs pushed in pool (age) order | `effects.rs:504-514` |
| The game: `emit_soft` into `self.puffs`, then `renderer.set_smoke(self.fx.puffs())` | `crates/sf_game/src/fx.rs:578-581`, `runner.rs:3222` |
| `Renderer::set_smoke` copies the slice as given | `crates/sf_render/src/renderer.rs:2301` |
| Dust tables copy the effect with `..base` per terrain | `crates/sf_game/src/fx/dust.rs:77-92` |
| "Smoke is not sorted" gap | `docs/rules/smoke_look.md:82` |
| Readability under dust: body limit held at ground opacities 0.1, 0.25, 0.45, 0.7 and 1.0 | `crates/sf_render/tests/terrain_readability.rs:1991`, `:2038-2130` |

Research claims checked:

| Claim (`ideas-fyrox.md` §3, `ideas-bevy.md` §2) | Verdict |
|---|---|
| Alpha over life is hard-coded at `effects.rs:417-419` and `:476-480` | Correct. |
| Peak 0.875 of the file's alpha at t = 0.125; mean "about half" | Correct. The mean is 0.440. |
| A plateau "nearly doubles" the density | Overstated. Per puff it is 1.73 times. A road trail gains about 1.5 times, because overlapping discs saturate (section 3). |
| "Dust goldens re-pin for `dust_trail`" | Wrong. There is no dust golden picture. The only smoke golden is `tests/golden/smoke_256.png`, made of hand-built puffs. No picture pin moves. |
| `the_shipped_dust_is_these_numbers` re-pins | Half right. No existing number changes; the test gains the curve keys. |
| The sort fixes "unsorted smoke" and the curve fixes "faint dust" | Correct, but they are two separate draws. `dust_trail` is not in the smoke list. It is drawn as flat ground discs before the models (`emit_ground`, `docs/rules/dust.md`). The sort does not touch dust. |
| 4096 keys at most | Correct as an upper bound; smoke is refused above 75 % of the pool. |
| Sort under 0.1 ms | Not measured by anyone. The builder measures it (S7). |

## 3. The plateau, with numbers

Per puff, as a factor of the file's `alpha` (0.60):

| Shape | Keys | Mean factor | Peak factor | Mean opacity | Peak opacity |
|---|---|---|---|---|---|
| Today (tent, fade-in 8) | - | 0.440 | 0.875 | 0.264 | 0.525 |
| **A (recommended)** | (0, 0), (0.08, 1), (0.6, 1), (1, 0) | 0.760 | 1.0 | 0.456 | 0.600 |
| B | (0, 0), (0.08, 1), (0.5, 1), (1, 0) | 0.710 | 1.0 | 0.426 | 0.600 |
| D | (0, 0), (0.08, 1), (0.7, 1), (1, 0) | 0.810 | 1.0 | 0.486 | 0.600 |

Trail behind one source at 5 m/s, opacity on the centre line. My model uses the shipped rate, life, size, growth, kick and the disc's smoothstep profile. It leaves out spread, wind, the second source and the fill budget.

| Ground | Today mean / max | A mean / max | B mean / max |
|---|---|---|---|
| road (life 3.6 s) | 0.49 / 0.64 | 0.74 / 0.88 | 0.70 / 0.85 |
| ore (2.8 s) | 0.56 / 0.72 | 0.80 / 0.92 | 0.77 / 0.90 |
| grass (1.6 s) | 0.17 / 0.23 | 0.30 / 0.40 | 0.28 / 0.38 |

- At 3 and 8 m/s the numbers differ by at most 0.03.
- With A the road trail reaches the 0.85 the hand-over asks for, by overlap, with the cap unchanged.
- Fill cost does not change: same discs, same area, same `max_fill_screens`.
- The oldest disc is still the faintest, so the fill budget still drops the right ones.

Do the readability tiers hold by the existing tests?

| Tier | Test | Effect of the plateau |
|---|---|---|
| Body dE 12 on the island | `every_unit_keeps_the_body_limit_on_ground_under_any_amount_of_its_dust` | Holds, unchanged. The test never reads the effect's alpha or curve. It tests fixed ground opacities up to 1.0 (all dust). Smallest body dE stays 12.44. `DUST_MISSES` does not move. |
| A unit is never under dust | `gpu::haze_gpu::a_unit_is_never_under_the_dust` | Holds: draw order, not alpha. |
| Body dE 10.5 on ring and far ground | `the_readability_tiers_hold_behind_the_silhouette` | Not affected and not proven. This test has no dust in it. The sum of haze and dust is X1's job, as `dust.md` already says. |
| Stripe dE 30 | same dust test, `DUST_MISSES` | Pins unchanged. The known weak case (yellow stripe on a dusty road at dusk, 23.11 at opacity 0.7) will be on screen more often, because more of the trail sits at high opacity. Not new, but more visible. |

## 4. Design decisions (so the builder does not have to choose)

1. **Curve type.** `crates/sf_data/src/curve.rs`:
 - `pub const MAX_KEYS: usize = 4;`
 - `pub struct Curve { keys: [(f32, f32); MAX_KEYS], len: u8 }`, `Clone, Copy, Debug, PartialEq`, deserialised with `#[serde(try_from = "Vec<(f32, f32)>")]`.
 - `Curve::new(&[(f32, f32)]) -> Result<Curve, String>` refuses: fewer than 2 or more than 4 keys; a `t` or value that is not finite; first `t` not 0.0; last `t` not 1.0; `t` not strictly rising.
 - `eval(t) -> f32` (clamps `t` to 0..=1, linear between keys), `keys()`, `min()`, `max()`, `mean()` (exact trapezoid sum), `check_values(what, lo, hi) -> Result<(), String>`.
 - Presentation only, `f32`. The module doc says it never reaches the sim.
2. **RON keys** on an effect, both `#[serde(default)]` `Option<Curve>`. RON here writes options as `Some(...)` (as `map.ron` does):
 `alpha_curve: Some([(0.0, 0.0), (0.08, 1.0), (0.6, 1.0), (1.0, 0.0)])`.

 | Key | Meaning | Range checks in `Effects::check` |
 |---|---|---|
 | `alpha_curve` | Factor on `alpha` over the life; replaces the tent (smoke) or the fade (glow) | values 0.0..=1.0; the largest value is exactly 1.0 (so `alpha` stays the peak and the 0.6 cap keeps its meaning); the last value is 0.0 (no pop at death) |
 | `size_curve` | Factor on `size_m + growth_mps * age` | values 0.1..=4.0 |
 | dust only | `alpha * alpha_curve.mean()` of `dust.effect` | at most 0.5 (new bound; A gives 0.456). Stops a near-square curve from dodging the cap. |
3. **The flash particle ignores both curves** (it has its own hold rule). Say so in the doc and pin it.
4. **`BurstDef` gets one field** `pub shape: LifeShape`. `LifeShape { pub alpha: Option<Curve>, pub size: Option<Curve> }` is `Clone, Copy, Debug, Default, PartialEq`, in `sf_render::effects`. `From<&EffectDef>` fills it. The dust tables then carry it through `..base` with no change in `dust.rs`. About ten full `BurstDef` literals need `shape: LifeShape::default()` (the compiler names each one; `fx.rs:422`, `tests/effects_screenshot.rs:869`, `tests/gpu/dust_cost.rs:60`, and the tests in `effects.rs`).
5. **The particle stores a shape index, not the curves.** The pool keeps `shapes: Vec<LifeShape>` and interns by equality on spawn. `Particle` gets `shape: u8` (0 = none, n = `shapes[n - 1]`). A full table (255) falls back to 0. `Particle` grows from 48 to 52 bytes (16 KB more at 4096). The size pin at `effects.rs:1235` moves to 52 on purpose.
6. **Absent means the same bytes.** The `None` branches keep today's expressions character for character: `(t * fade_in).min(1.0) * (1.0 - t)`, `1.0 - t`, and `p.size_m + p.growth * p.age`. Do not rewrite today's tent as a curve.
7. **The sort is a function in `sf_render::smoke`, called by the game.**
 - `pub fn sort_back_to_front(puffs: &mut Vec<SmokeInstance>, view_proj: Mat4, scratch: &mut SortScratch)`.
 - `SortScratch { keys: Vec<(f32, u32)>, out: Vec<SmokeInstance> }`, `Default`.
 - Key = `view_proj.row(3).dot(position.extend(1.0))` (the clip `w` that `puff_size` already uses).
 - Order: larger `w` first; equal `w` keeps the input order (the index). Use `sort_unstable_by` on `(key, index)` with `total_cmp`, then write `out` and swap the vectors. That is stable, has no allocation after the first frame, and cannot panic on NaN.
 - Call it in `FxPlayer::frame_with` right after `emit_soft` (`fx.rs:578-581`). `FxPlayer` owns the scratch.
 - `Renderer::set_smoke` stays a plain copy. So every GPU test that hands puffs to the renderer keeps its picture.
8. **A switch in RON:** `sort: true` at the top level of `assets/config/smoke_look.ron` (`SmokeLook.sort: bool`). Off is the old order, bit for bit. It gives the before/after picture and the on/off timing.

## 5. Steps

| Step | What | Files | Hours |
|---|---|---|---|
| S0 | `git fetch origin`; branch from `origin/main`; check no open branch edits `effects.rs` or `fx.rs` | - | 0.1 |
| S1 | `Curve` with its tests | `crates/sf_data/src/curve.rs` (new), `lib.rs` | 0.7 |
| S2 | `alpha_curve`, `size_curve` on `EffectDef`; checks in `Effects::check` and `check_dust`; loader tests | `crates/sf_data/src/effects.rs` | 0.8 |
| S3 | `LifeShape`, `BurstDef.shape`, interning, `Particle.shape`, the two helpers `life_alpha` and `life_size` used at all five sites; fix the literals | `crates/sf_render/src/effects.rs`, `crates/sf_game/src/fx.rs`, test files named in 4.4 | 1.3 |
| S4 | The plateau A on `dust_trail` in `effects.ron`; pins | `assets/config/effects.ron`, `sf_data` tests, `sf_game/src/fx/dust_tests.rs` | 0.4 |
| S5 | `SmokeLook.sort`, `sort_back_to_front`, the call in `frame_with`, CPU tests | `crates/sf_data/src/smoke_look.rs`, `assets/config/smoke_look.ron`, `crates/sf_render/src/smoke.rs`, `smoke/tests.rs`, `crates/sf_game/src/fx.rs` | 1.0 |
| S6 | GPU test of the order | `crates/sf_render/tests/gpu/smoke_gpu.rs` | 0.7 |
| S7 | Pictures and the two timings | `docs/screenshots/wp11.11q0/` | 0.6 |
| S8 | Docs, mutations table, PR body with the checklist | `docs/rules/*.md`, `docs/progress.md` | 0.4 |

Total 6.0 h.

## 6. Tests to add

| Test (module) | Asserts |
|---|---|
| `curve::tests::a_curve_is_linear_between_its_keys` | `eval` at the keys, half way between, and clamped below 0 and above 1 |
| `curve::tests::a_broken_curve_is_refused` | 1 key, 5 keys, first `t` 0.1, last `t` 0.9, equal `t` twice, falling `t`, NaN, infinity: each refused with its reason |
| `curve::tests::the_mean_is_the_area_under_the_keys` | plateau A gives 0.76 within 1e-6; a two-key ramp gives 0.5 |
| `effects::tests::only_the_dust_trail_carries_a_curve` (sf_data) | on the shipped file every effect except `dust_trail` has `alpha_curve == None` and `size_curve == None` |
| `effects::tests::the_shipped_dust_curve_is_these_keys` | `dust_trail.alpha_curve` keys equal the four literals; `size_curve` is `None`; alpha times mean is 0.456 within 1e-3. Also add the keys to `the_shipped_dust_is_these_numbers` |
| `effects::tests::the_loader_refuses_a_broken_effect_curve` | alpha value 1.2; largest value 0.9; last value 0.2; size value 0.05 and 5.0; an unknown key beside it: each refused |
| `effects::tests::the_dust_mean_alpha_is_bounded` | a dust curve (0, 0), (0.02, 1), (0.98, 1), (1, 0) is refused with "mean alpha" |
| `effects::tests::effects_without_curves_keep_the_alpha_and_size_of_before` (sf_render) | for every shipped effect but `dust_trail`, with spread and rise set to 0, at t = 0.03, 0.125, 0.3, 0.5, 0.9: the emitted alpha equals `alpha * old(t) * weight` with `==`, and the size equals today's expression with `==`. Covers `emit`, `emit_soft` and `emit_ground` |
| `effects::tests::an_alpha_curve_replaces_the_tent` | a smoke def with plateau A at t = 0.04, 0.3, 0.8 gives `alpha * 0.5`, `alpha`, `alpha * 0.5`, on `emit_ground` and on `emit_soft` |
| `effects::tests::a_size_curve_scales_the_size` | curve (0, 1), (1, 2): the puff's metres at t = 0.5 are 1.5 times the linear size |
| `effects::tests::a_flash_ignores_the_curves` | a flash burst with both curves emits the same instance as without |
| `effects::tests::equal_shapes_share_one_slot_and_a_full_table_falls_back` | two bursts with equal shapes intern once; the 256th distinct shape draws as shape 0 |
| `fx::dust_tests::the_games_dust_carries_the_shipped_curve` (sf_game) | through `FxPlayer::dust_trails` and `frame_with` on a road: a disc at 30 % of its life has alpha `0.60 * weight` times the light rule, not `0.60 * 0.7` |
| `smoke::tests::puffs_are_sorted_far_to_near` | five puffs in mixed order come out with non-rising `w` |
| `smoke::tests::puffs_at_equal_depth_keep_their_order` | four puffs on one depth plane with seeds 1..4 keep 1, 2, 3, 4; a second call changes nothing |
| `smoke::tests::sorting_does_not_allocate_after_the_first_frame` | scratch capacities and pointers are the same after a second call of the same length; a NaN position does not panic |
| `gpu::smoke_gpu::a_near_puff_is_drawn_over_a_far_puff_whatever_the_buffer_order` | two overlapping puffs with different tints, 4 m apart in depth. Orders [far, near] and [near, far], each through `sort_back_to_front`, give byte-equal pictures, and the centre pixel is closer to the near tint. The unsorted [near, far] picture differs at the centre by more than 8 levels (shows the test can see order) |
| `fx::tests::the_games_puffs_are_sorted_far_to_near` (sf_game) | two smoke sources at different depths through `frame_with`: `puffs()` has non-rising `w`. With `sort: false` in the look, the order is the pool's |
| `smoke_look::tests::the_shipped_look_is_pinned` (extend) | `sort == true` |

## 7. Mutations that must fail a named test

| Mutation | Fails |
|---|---|
| `life_alpha` ignores the curve | `an_alpha_curve_replaces_the_tent`, `the_games_dust_carries_the_shipped_curve` |
| The `None` branch uses fade-in 10 or a curve-shaped tent | `effects_without_curves_keep_the_alpha_and_size_of_before` |
| `From<&EffectDef>` drops the shape | `the_games_dust_carries_the_shipped_curve` |
| The flash uses the curve | `a_flash_ignores_the_curves` |
| `eval` returns the left key's value (no interpolation) | `a_curve_is_linear_between_its_keys` |
| The "largest value is 1.0" check removed | `the_loader_refuses_a_broken_effect_curve` |
| The plateau key 0.6 changed to 0.7 in the RON | `the_shipped_dust_curve_is_these_keys` |
| The sort call removed from `frame_with` | `the_games_puffs_are_sorted_far_to_near` |
| The sort turned round (near first) | `puffs_are_sorted_far_to_near`, the GPU test |
| The tie-break dropped (plain `sort_unstable_by` on depth with puffs swapped by hand) | `puffs_at_equal_depth_keep_their_order` |
| `sort: false` ignored | `the_games_puffs_are_sorted_far_to_near` (second half) |

## 8. Pins and goldens

| May move, with the reason written down | Must not move |
|---|---|
| `size_of::<Particle>()` 48 to 52 (`effects.rs:1235`) | All 29 pictures in `crates/sf_render/tests/golden/`, `smoke_256.png` included |
| `the_shipped_dust_is_these_numbers` gains the curve | Every number in `every_shipped_effect_is_these_numbers` |
| `the_shipped_look_is_pinned` gains `sort` | `DUST_MISSES` and the 12.44 body margin |
| - | `ground_dust_is_emitted_only_by_its_own_draw` (its def has no curve) |
| - | `sf_sim` goldens and all `assets/scenarios/*.expected` (nothing near them changes) |

Watch four GPU tests that draw the shipped dust at a quarter of its life (`tests/gpu/dust_cloud.rs`): three in `haze_gpu` and one in `bloom_gpu`. Their discs go from alpha 0.45 to 0.60. They test thresholds, so they should pass with more margin. If one fails, report the value. Do not change a threshold without a measurement.

## 9. Docs and tiers

- `docs/rules/effects.md`: the two keys, their ranges, "absent = today's shape", the flash exception, the curve type.
- `docs/rules/dust.md`: the plateau, the table of section 3, the new mean bound, what the readability test does and does not show, new mutations. Update the "faint" paragraphs.
- `docs/rules/smoke_look.md`: `sort`, the rule (far first, ties keep age order), remove the first Gaps bullet, add the measured cost. New gap: two puffs close in depth swap as they pass each other.
- `docs/progress.md`: one self-contained note.
- `scripts/test-tiers.tsv`: no new row (no new target). `python -I scripts/pick_tests.py --check` must stay clean.
- `assets/LICENSES.md`: no new file, no new row.

## 10. Local commands (slot a shown)

```
scripts/cargo-slot.sh a fmt -p sf_data -p sf_render -p sf_game -- --check
scripts/cargo-slot.sh a clippy -j 2 -p sf_data -p sf_render -p sf_game -p sf_ui -p sf_ai -p sf_bridge -p sf_cutscene -p sf_headless -p sf_editor -p sf_asset_check -p sf_icon_gen -p sf_look_preview -p sf_model_gen --all-targets -- -D warnings
python -I scripts/pick_tests.py --base origin/main --run --slot a --also sf_render/gpu::smoke_gpu --also sf_render/gpu::haze_gpu --also sf_render/gpu::bloom_gpu --also sf_render/terrain_readability --also sf_game/effects_screenshot --also sf_game/fx_events
```

- GPU runs with `SF_TEST_GPU=hardware`; pictures and measurements without it.
- The clippy list is every crate whose `Cargo.toml` names `sf_data` or `sf_render`.
- No release scenario run is needed: no sim, bridge or scenario file changes.

## 11. Pictures (`docs/screenshots/wp11.11q0/`)

1. Dust trail before and after, day and dusk, at the same tick. Use the command of `docs/rules/dust.md`: `sf_game --sandbox --fight --light day|dusk --dust on --shots DIR --shots-zooms 0.25 --shots-tick 200 --focus 525,520`, release, 1600 x 900, JPG. "Before" is the same build with the `alpha_curve` line removed in a scratch copy of the RON. Four files. Look at them and say honestly whether the trail now reads.
2. Two crossing smoke columns, sorted and unsorted. Stage them in an ignored picture writer in `smoke_gpu.rs`: two columns of eight puffs, one dark and one pale, crossing on screen at different depths. Two small PNGs (512 px, under 200 KB each). Add one game shot from `--fight` if two burning wrecks happen to line up.

Timings for checklist line 5: `sf_game --fight --bench --smoke-full` with `sort` on and off, three alternating pairs, CPU frame p99; and say the dust cost bench is unchanged by design (same discs).

## 12. Risks and decisions for the orchestrator

| # | Point | My recommendation |
|---|---|---|
| 1 | Which plateau | A. If the picture shows the trail too heavy on ore, fall back to B. Do not raise the 0.6 cap in this package. |
| 2 | The new bound "dust mean alpha at most 0.5" | Take it. Without it the cap is only a peak rule. |
| 3 | `Particle` grows to 52 bytes | Accept. The alternative (curves in a side table keyed by effect name) costs a lookup per particle per frame. |
| 4 | `BurstDef` gains a field; about ten literals change | Accept. It is the only way the shape cannot be forgotten at a spawn site. |
| 5 | Sort in the game path, not in `Renderer::set_smoke` | Keep it in the game path. Sorting in the renderer would risk every hand-ordered GPU test. q1 merges its fire class into the same list before the same call. |
| 6 | `sort` as a RON switch | Yes. It makes the before/after picture and the on/off timing cheap. |
| 7 | Puffs close in depth can swap from frame to frame | Accept and write it as a gap. A depth quantum would be a look number with no evidence yet. |
| 8 | The stripe weak case at dusk shows more often | Report it in the PR; it is X1's row. |
| 9 | WP1.17 edits the same `fx` code | Run q0 after 1.17, as the hand-over orders. |

Not verified: the sort's CPU time; that the plateau reads as a "clear trail" in the game (my numbers are a model); whether the four GPU dust tests keep passing.

---

# Build plan WP11.11j0 terrain-weights

Branch `wp/11.11j0-terrain-weights`, PR against `main`, 4.5 h, Opus medium, the other slot.

## 1. Goal and out of scope

Goal: a pure CPU function that turns a loaded map into an RGBA8 weight mask at 1 texel per metre. The four channels are the weights of the grass sublayers `grass_dry`, `earth_cracked`, `mud`, `stone_pebbles`; `grass_green` is the rest. Integer and hash maths only. Rules in a RON file with range checks. Bytes pinned per test map.

Out of scope:
- No shader, no texture upload, no GPU test, no golden picture.
- No call from the game or the renderer yet (decision 6 below).
- No wear map (it stays j1's separate R8, stamped by j3).
- No change to the map format, to `sf_terrain_gen`, to `terrain_look.ron` or to `sf_sim`.
- No new dependency (`sf_data` already has `ron`, `serde`, `png`, `sf_math`).

## 2. Where it lives

| Part | Place |
|---|---|
| Rules loader and generator | `crates/sf_data/src/terrain_weights.rs` (new), unit tests in `crates/sf_data/src/terrain_weights/tests.rs` |
| Rules file | `assets/config/terrain_weights.ron` (new, compiled in with `include_str!` like the other looks) |
| Byte pins | `crates/sf_data/tests/terrain_weights.rs` (new test target) |
| Rules doc | `docs/rules/terrain.md`, new section "Weight mask of the grass family" |

Why `sf_data`: the map, the terrain layer and the look loaders are there; the crate has no GPU; the renderer, the editor, the look preview and the minimap can all call it. It also keeps j0 off every renderer file.

## 3. What exists today, and the research checked

Inputs in today's map data:

| Input | Where | Note |
|---|---|---|
| Size in metres | `Map::width()`, `Map::height()`, `crates/sf_data/src/map/mod.rs:464`, `:469` | 1 terrain cell = 1 m; at most 1024 (`MAX_SIDE`, `:74`) |
| Heights | `Map::heights()` `:492`, `Map::raw_height(vx, vz)` `:502` (clamps) | `u16` per corner, `(width+1) x (height+1)` |
| Height scale | `Map::height_scale()` `:483` | `f32`, metres at 65535. The only float input. |
| Sim terrain type per 4 m cell | `Map::terrain()` `:459`, `TerrainLayer::get(x, y)` `crates/sf_data/src/terrain.rs:233`, `ids()` `:228` | optional; size `Map::size_in_cells()` `:476` |
| Type names to ids | `TerrainTypes::id_of(name)` `terrain.rs:145`; `assets/config/terrain_types.ron` | grass 0, road 1, water 2, rock 3, ore 4, bridge 5 |
| Hash | `sf_math::hash::Fnv1a64`, `sf_math::Rng`; the pattern of `map/generate.rs:73-79` | integer, same on every platform |
| Integer square root | `u64::isqrt` (toolchain 1.97, `rust-toolchain.toml`) | - |
| Sublayer names and order | `assets/terrain/splat/splat_manifest.ron` | green, dry, earth, mud, stone |

Research claims (`ideas-fyrox.md` §2):

| Claim | Verdict |
|---|---|
| One layer per 4 m cell, four nearest blended, ramp 2 m with wobble | Correct: `assets/shaders/terrain.wgsl:271-330`, `assets/config/terrain_look.ron` `edge` (ramp 2.0, wobble 0.7). |
| Procedural layers of 128 px | Correct: `crates/sf_render/src/terrain.rs:71`. |
| Splat sets and tufts are committed; no engine code reads them | Correct: no file under `crates/` names `splat_manifest` or `tufts_manifest`. |
| Channels R, G, B, A = dry, earth, mud, stone; green is the rest | Matches the manifest order. Kept. |
| "Seeded" noise | There is no seed in the map format (`MapHeader`, `mod.rs:82-97`, `deny_unknown_fields`). The seed must come from the rules file. |
| "Slope from the height map (stone)" | True, but on shipped maps it does nothing. `m1`, `m1_boxed`, `m1_noore`, `m2` and `playfield256` have `height_scale: 0.0`. `bridge` and `terrain_costs` have scale 8.0 but I measured flat heights. Only generated maps (`test64`, `generate_cells`) have relief. Stone will be absent on the shipped maps. |
| "Ore cells (earth)" | Ore is a static terrain type in the layer. The ore fill level is sim state and is not an input: the mask is made once at load. |
| "Only the grass family gets sublayers" | Kept as the reader's rule. The mask itself is written for every texel (decision 2). |
| 1024² costs 4 MiB, 5.3 MiB with mips | Arithmetic correct. |
| "Terrain goldens stay because `splat.enabled` is false" | There is no `splat` key yet. They stay because j0 has no shader at all. |
| "About 10 ms at load" | Not verified. The builder measures it (S5). |

Slope on the generated 64-cell map, grass cells only (my measurement, steepest edge of each 1 m cell): median 233 permille, 90th percentile 414, 95th 478, 99th 601, largest 779. Share at or above 450 permille: 6.8 %.

## 4. Design decisions

1. **API.**
 - `pub enum Layer { GrassGreen, GrassDry, EarthCracked, Mud, StonePebbles }` with `name()` returning the manifest names.
 - `pub struct TerrainWeights` (the parsed rules): `parse(text) -> Result<_, String>`, `embedded()`, `check_against(&TerrainTypes) -> Result<(), String>`.
 - `pub struct WeightMask { width: u32, height: u32, rgba: Vec<u8> }` with `width()`, `height()`, `bytes()`, `texel(x, z) -> [u8; 4]`, `green(x, z) -> u8`, `leading(x, z) -> Layer`, `shares() -> [u32; 5]` (permille of the whole mask per layer, green first), `fnv() -> u64` (size then bytes).
 - `pub fn generate(map: &Map, types: &TerrainTypes, rules: &TerrainWeights) -> WeightMask`.
2. **Layout.** `width = map.width()`, `height = map.height()`. Texel `(x, z)` covers `[x, x+1] x [z, z+1]` metres; rows run along +z. Bytes `[R, G, B, A]` = dry, earth, mud, stone, each 0..=255, and `R + G + B + A <= 255` always. The mask is computed for **every** texel, also on road, water, rock and ore cells. A reader that filters bilinearly then sees no green rim at a road edge. Which cells use the mask is the reader's rule.
3. **Seed.** One `seed` in the RON. Same map and same rules give the same bytes. No per-map seed (that would change the map format).
4. **The one float.** `scale_mm = (height_scale * 1000.0).round() as u32` at the top of `generate`. Everything after is integer. Say so in the module doc.
5. **Maps without a terrain layer** get slope and patches only; bands add nothing.
6. **Not wired into the game in this package.** j1 calls `generate` in `Renderer::set_terrain_with` (`crates/sf_render/src/renderer.rs:2645`), next to `terrain_gpu::build`. Wiring it now would cost load time for no picture and would touch `runner.rs` beside WP1.17.

## 5. The rule per channel

Per texel, with the centre at `(x + 0.5, z + 0.5)` metres. All divisions round down.

**Slope (stone).** Corner heights `h00, h10, h01, h11` (raw). `gx = |(h10 - h00) + (h11 - h01)| / 2`, `gz = |(h01 - h00) + (h11 - h10)| / 2`, `slope = isqrt(gx² + gz²) * scale_mm / 65535` (permille: millimetres of rise per metre).
`stone = max * clamp(slope - from, 0, to - from) / (to - from)`.

**Bands (distance to a type).** For each band: the distance `d_cm` from the texel centre to the nearest gameplay cell whose type is in `near`. Work in half metres so all numbers are whole: centre `(2x + 1, 2z + 1)`, cell `(cx, cz)` spans `[8cx, 8cx + 8]`. `d2 = dx² + dz²` to the rectangle, `d_cm = isqrt(d2 * 2500)`. Inside such a cell the distance is 0. Search only the cells within `reach` (a window of at most 9 x 9 cells). `w = max * (reach_cm - d_cm) / reach_cm` for `d_cm < reach_cm`, else 0.

**Patches (noise).** Value noise on a lattice of `period_m` metres, two octaves (the second at half the period, half the weight), smoothstep in fixed point (fraction in 1/256). The lattice value is the top 16 bits of the hash of `(seed, salt, octave, ix, iz)`, built like `map/generate.rs:73-79`. Precompute each lattice once per map, not per texel. `n` is the noise in permille (0..=1000). `w = max * clamp(n - from, 0, to - from) / (to - from)`.

**Per layer:** the raw weight is the largest of its sources.

**Sum rule (fixed priority):** `left = 255`; stone takes `min(stone, left)`; then mud; then earth; then dry; each lowers `left`. Green is what is left. This is continuous and needs no division.

`assets/config/terrain_weights.ron`:

```
(
  seed: 20261220,
  slope: (from_permille: 450, to_permille: 700, max: 255),
  bands: [
      (near: ["road"],  layer: EarthCracked, reach_dm: 30, max: 200),
      (near: ["road"],  layer: GrassDry,     reach_dm: 80, max: 150),
      (near: ["water"], layer: Mud,          reach_dm: 60, max: 230),
      (near: ["ore"],   layer: EarthCracked, reach_dm: 50, max: 180),
  ],
  patches: [
      (layer: GrassDry,     period_m: 28, from_permille: 620, to_permille: 740, max: 210, salt: 1),
      (layer: EarthCracked, period_m: 17, from_permille: 720, to_permille: 800, max: 170, salt: 2),
      (layer: Mud,          period_m: 23, from_permille: 780, to_permille: 860, max: 120, salt: 3),
  ],
)
```

Range checks in `parse` (`deny_unknown_fields` on every struct):

| Key | Range |
|---|---|
| `seed` | any `u32` |
| `slope.from_permille`, `to_permille` | 0..=4000, `from < to` |
| `slope.max`, `bands[].max`, `patches[].max` | 0..=255 |
| `bands` | 0 to 8 entries; `near` 1 to 6 names, no name twice; `layer` not `GrassGreen` and not `StonePebbles`; `reach_dm` 5..=160 |
| `patches` | 0 to 8 entries; `layer` not `GrassGreen`; `period_m` 4..=256; `from_permille` and `to_permille` 0..=1000, `from < to`; `salt` unique in the list |
| `check_against(types)` | every `near` name is a terrain type |

What the shipped numbers should give. From my simulation of two-octave value noise (median 501 permille, 90th percentile about 712), patches alone give: dry about 12 % of the area (touching 25 % of the texels), earth about 3.7 %, mud about 1.0 %. Bands add to that near roads, water and ore. Stone is 0 on flat maps and about 7 % of texels touched on the generated 64-cell map. The builder pins the real shares from `shares()`; my percentages come from a different hash and are a guide only.

## 6. Steps

| Step | What | Files | Hours |
|---|---|---|---|
| S0 | `git fetch origin`; branch from `origin/main` | - | 0.1 |
| S1 | Rules structs, `parse`, `embedded`, `check_against`, the RON file, loader tests | `terrain_weights.rs`, `terrain_weights.ron`, `lib.rs` | 0.8 |
| S2 | `Layer`, `WeightMask`, slope, the sum rule, with tests on hand-built maps (`Map::from_parts`, `with_terrain`) | `terrain_weights.rs`, `terrain_weights/tests.rs` | 0.9 |
| S3 | Bands (distance window) with tests | same | 0.8 |
| S4 | Patches (lattice, two octaves) with tests | same | 0.7 |
| S5 | Pin target: hash and shares per map; an ignored timing probe on a 1024 m map; an ignored picture writer | `crates/sf_data/tests/terrain_weights.rs`, `scripts/test-tiers.tsv` | 0.6 |
| S6 | Docs, LICENSES row, mutations, PR body with the checklist | `docs/rules/terrain.md`, `docs/progress.md`, `assets/LICENSES.md` | 0.6 |

Total 4.5 h.

## 7. Tests to add

Unit tests (`terrain_weights/tests.rs`):

| Test | Asserts |
|---|---|
| `the_shipped_rules_are_these_numbers` | every key of the shipped RON against literals |
| `the_loader_refuses_broken_rules` | `from >= to`, `reach_dm` 4 and 161, `period_m` 3, a band on `GrassGreen`, a band on `StonePebbles`, a patch on `GrassGreen`, two equal salts, nine bands, an unknown key: each refused with its reason |
| `the_band_names_are_terrain_types` | shipped rules pass `check_against(TerrainTypes::embedded())`; a rules text naming "swamp" fails |
| `the_layer_names_are_the_splat_manifests` | the five `Layer::name()` strings appear in `assets/terrain/splat/splat_manifest.ron` in this order |
| `the_mask_is_one_texel_per_metre` | a 12 x 8 m map gives width 12, height 8, 384 bytes |
| `flat_ground_has_no_stone_and_steep_ground_is_all_stone` | rules without bands and patches: a flat map has A = 0 everywhere; a ramp of 800 permille has A = 255; a ramp of 575 permille has A = 127 |
| `the_slope_reads_both_axes` | a ramp along x and the same ramp along z give the same A |
| `a_band_is_full_on_its_cell_and_falls_to_nothing_at_its_reach` | one road cell, only the road-earth band: G = 200 inside the cell; at centre distance 1.5 m G = 100; at 3.5 m G = 0 |
| `a_band_is_round_at_a_corner` | the texel 2 m east and 2 m south of a road cell's corner (distance 2.83 m plus the half texel) has a smaller weight than the texel 2 m east |
| `a_map_without_a_terrain_layer_has_no_bands` | patches off: every texel is zero on flat ground |
| `the_weights_never_pass_255_and_stone_goes_first` | on the generated 64-cell map every texel has `R + G + B + A <= 255`; a texel with slope over `to` has A = 255 and R = G = B = 0 |
| `patches_follow_the_seed` | seed 1 and seed 2 give different bytes; the same seed twice gives equal bytes |
| `a_patch_is_smooth` | with one patch only, neighbouring texels differ by at most 24 levels |
| `the_leading_layer_is_the_largest_weight` | hand-set texels: green when the sum is under 128 and no channel beats the rest; ties go to the earlier layer in the enum |
| `the_generator_uses_no_float_after_the_scale` | a source check: the text of `terrain_weights.rs` outside `#[cfg(test)]` holds `f32` only on the `scale_mm` line and no `f64` (the same kind of guard `sf_terrain_gen` uses) |

Pin target (`crates/sf_data/tests/terrain_weights.rs`), in the style of `tests/golden.rs`: print and assert `fnv()` and `shares()`.

| Test | Map |
|---|---|
| `the_generated_64_cell_mask_is_pinned` | `generate_cells(64, 64, 1)` (relief, every type) |
| `another_seed_mask_is_pinned_too` | `generate_cells(64, 64, 7)` |
| `the_test64_mask_is_pinned` | `assets/maps/test64` through `Map::load` |
| `the_m1_mask_is_pinned` | `assets/maps/m1` |
| `the_m2_mask_is_pinned` | `assets/maps/m2` (has road, water, ore and bridge) |
| `the_shipped_maps_keep_green_in_the_lead` | on `m1` and `m2`: green share at least 600 permille, dry between 60 and 250, stone exactly 0 (flat maps) |
| `time_the_largest_map` (ignored) | prints the milliseconds for `generate_cells(256, 256, 1)`; no assertion |
| `write_the_weight_pictures` (ignored) | writes the pictures of section 11 |

## 8. Mutations that must fail a named test

| Mutation | Fails |
|---|---|
| Slope uses only `gx` | `the_slope_reads_both_axes` |
| Slope bounds swapped | `flat_ground_has_no_stone_and_steep_ground_is_all_stone` |
| Band distance is Chebyshev (`max(dx, dz)`) | `a_band_is_round_at_a_corner` |
| Band reach read as metres, not decimetres | `a_band_is_full_on_its_cell_and_falls_to_nothing_at_its_reach` |
| Terrain layer read as `(z, x)` | `the_m2_mask_is_pinned`, the band test with a non-square map |
| The sum rule takes dry first | `the_weights_never_pass_255_and_stone_goes_first` |
| The seed left out of the hash | `patches_follow_the_seed` |
| Channels G and B swapped | `a_band_is_full_on_its_cell...` (it reads G), every pin |
| `reach_dm` of the water band 60 to 61 in the RON | `the_shipped_rules_are_these_numbers`, the `m2` pin |
| A `f32` multiply added in the patch code | `the_generator_uses_no_float_after_the_scale` |

## 9. Pins and goldens

- New pins only: five mask hashes with their shares, and the shipped rule numbers.
- Nothing existing may move: `crates/sf_data/tests/golden.rs` (map and terrain layer hashes), every picture golden, `sf_sim` goldens, every `assets/scenarios/*.expected`, the `sf_terrain_gen` byte pins. The package changes no file that any of them reads.
- The mask is runtime data. No mask file is committed.

## 10. Docs and tiers

- `docs/rules/terrain.md`: new section with the layout, the channel table, the rule per channel with the shipped numbers, the sum rule, the ranges, what is not an input (ore fill, wear, fog), the measured shares per pinned map, the measured time, the mutations, and "How j1 and j2 read it" (section 12 below).
- `docs/rules/README.md`: one index line if the index lists sections.
- `docs/progress.md`: one self-contained note.
- `assets/LICENSES.md`: `config/terrain_weights.ron`, written for this project, project licence.
- `scripts/test-tiers.tsv`: `sf_data	terrain_weights	fast	-	-` (tab separated). Confirm with `python -I scripts/pick_tests.py --check`. If the debug run of the pin target takes 20 s or more on CI it must become `long` with a reason; keep the pinned maps small so it does not.
- `PLAN.md`: the orchestrator adds the j0 row; the builder does not edit the plan beyond its own WP line if asked.

## 11. Local commands (slot b shown)

```
scripts/cargo-slot.sh b fmt -p sf_data -- --check
scripts/cargo-slot.sh b clippy -j 2 -p sf_data -p sf_render -p sf_game -p sf_ui -p sf_ai -p sf_bridge -p sf_headless -p sf_editor -p sf_asset_check -p sf_icon_gen -p sf_look_preview -p sf_model_gen --all-targets -- -D warnings
python -I scripts/pick_tests.py --base origin/main --run --slot b --also sf_data/terrain_weights --also sf_data/golden
```

- No GPU target is needed. If the picker prints "render inputs changed" for the new config file, write one sentence in the PR body: no shader or renderer reads it yet.
- No release scenario run: no sim, bridge or scenario data changes.

Pictures (`docs/screenshots/wp11.11j0/`, optional but asked for the look check): false-colour PNGs of the mask for `m2` (448 px) and the generated 64-cell map (256 px), written by `write_the_weight_pictures` with the `png` crate `sf_data` already has. Dry yellow, earth brown, mud dark, stone grey, green for the rest. Two small files. Look at them: bands follow roads and water, patches are irregular, nothing is square.

## 12. How j1 and j2 read it later

| Reader | How |
|---|---|
| j1 upload | `generate(map, &types, &TerrainWeights::embedded())` in `Renderer::set_terrain_with`; upload `bytes()` as `Rgba8Unorm` (linear, not sRGB), size `width x height`, with box mips, linear filter, clamp to edge. In the VRAM ledger: 4 bytes a square metre, plus a third for mips. |
| j1 shader | One sample at `world_xz / vec2(width, height)`. `green = 1 - (r + g + b + a)`. Skip a layer under 0.02. Height-blend the five sublayers with the albedo alpha. Use the mask only where the index texel's type is in the grass family (j1's `terrain_look.ron` names the family). Apply the same height blend at borders between sim types. |
| j1 wear map | Stays a separate R8. j3 stamps it at runtime. j1 adds wear on top of the mask's earth and mud. |
| j2 tufts | At scatter time, on the CPU: `leading(x, z)` picks the tuft cell kind (dry where `GrassDry` leads, green where `GrassGreen` leads, none where earth, mud or stone leads). This is point 7 of `resweep-268-fix1.md`. The atlas kind `mixed` cannot be told from green by kind alone, so j2 matches it by name. |
| Minimap and far colour | `shares()` and the manifest's `far_mean` give a mean ground colour per map. Not built here. |

## 13. Risks and decisions for the orchestrator

| # | Point | My recommendation |
|---|---|---|
| 1 | Crate: `sf_data` or `sf_render` | `sf_data`. It keeps j0 off the renderer and lets tools call it. |
| 2 | The mask is written on every texel, also on non-grass cells | Yes. It avoids a green rim under bilinear filtering. The reader decides where it applies. |
| 3 | Not called by the game until j1 | Accept. It is pinned and documented; j1 wires it in one line. Say in the PR body that it is not yet used at run time. |
| 4 | One global seed | Accept. A per-map seed needs a map format change; decide in j1 if maps should differ. |
| 5 | No stone on the shipped maps (they are flat) | Accept for j0. If stone should show on `m1` and `m2`, add a small stone patch entry in j1 (the rules already allow a patch on `StonePebbles`). |
| 6 | Bridge cells give no band; rock cells give no band | Accept. Both are one RON line to add later. |
| 7 | The thresholds are my estimates | The builder pins what the code gives. j1 retunes with pictures; each retune re-pins the five hashes, with the cause named. |
| 8 | Debug-build time of the distance window | Compute the smallest distance for all bands in one pass over the window; precompute the noise lattices. If the ignored probe shows more than 50 ms in release on 1024 m, report it; do not optimise blind. |
| 9 | Fixed priority in the sum rule | Keep. A proportional scale needs a division per texel and gives the same picture where sums stay under 255, which is almost everywhere. |

Not verified: the load time; the real shares with the repo's hash; that the bands and patches look right once j1 draws them (j0 has only the false-colour pictures); whether `docs/rules/README.md` has an index that needs a line.

---

## Files referred to

- `crates/sf_data/src/effects.rs`, `crates/sf_data/src/smoke_look.rs`, `crates/sf_data/src/lib.rs`
- `crates/sf_data/src/map/mod.rs`, `crates/sf_data/src/map/generate.rs`, `crates/sf_data/src/terrain.rs`, `crates/sf_data/tests/golden.rs`
- `crates/sf_render/src/effects.rs`, `crates/sf_render/src/smoke.rs`, `crates/sf_render/src/renderer.rs`, `crates/sf_render/src/terrain.rs`
- `crates/sf_render/tests/gpu/smoke_gpu.rs`, `crates/sf_render/tests/gpu/dust_cloud.rs`, `crates/sf_render/tests/terrain_readability.rs`
- `crates/sf_game/src/fx.rs`, `crates/sf_game/src/fx/dust.rs`, `crates/sf_game/src/runner.rs`
- `assets/config/effects.ron`, `assets/config/smoke_look.ron`, `assets/config/terrain_look.ron`, `assets/config/terrain_types.ron`, `assets/shaders/effect.wgsl`, `assets/shaders/terrain.wgsl`, `assets/terrain/splat/splat_manifest.ron`
- `docs/rules/dust.md`, `docs/rules/smoke_look.md`, `docs/rules/effects.md`, `docs/rules/terrain.md`, `scripts/test-tiers.tsv`
- `docs/handover/2026-12-18/HANDOVER.md`, and in `docs/handover/2026-12-18/notes/`: `ideas-fyrox.md`, `ideas-bevy.md`, `engine-upgrades-plan.md`, `resweep-268-fix1.md`, `final-review-A.md`, `buildplan-11.17g-i.md`

Not read in full: `fixplan-engine-stack.md` (only its findings as quoted in `dust.md` and the final review), `PLAN.md` beyond what the hand-over and `CLAUDE.md` restate, and `docs/conventions.md`. No EA, OpenRA or Relic source was consulted; no Fyrox or Bevy code was read for this report.
