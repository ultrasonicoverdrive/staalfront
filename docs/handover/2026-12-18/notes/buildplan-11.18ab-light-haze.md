# Build plan 11.18a (light, tone curve, grade) and 11.18b (haze by height and far distance)

Base: main at 86e5fe8b. Read-only work; no cargo was run. All dE numbers below come from a Python port of the project's readability measure, not from the real tests. Hours and GPU costs are estimates.

**Decided by the orchestrator, 23-12-2026** (reversible, seen on the previews):
- **18b goes first, 18a second, on one branch and in one PR** (one CI run, one review). 18b is its own commit, with the haze tests green, before 18a starts; otherwise "every old golden unchanged" cannot be checked for 18a. If 18a stops at a stop point or waits for the owner on the dusk shade list, 18b is merged on its own. 18b is small and takes away the green discs, the thing that looks oldest after the light.
- **Day:** start with the numbers below, and also make one real screenshot at a ground shadow strength of 0.85. The day preview is only a little stronger than today; take the stronger one if the sunlit tiers hold and the shade list does not grow past today's.
- **Dusk:** first lower the unit shadow strength from 0.60 towards 0.45 until the misses in shade are near today's count. Do not re-pin a list of about 87 without the owner.
- The old presets stay until 18a is judged, then a small package takes them out.

**Three things to decide before building**
- **Shadow ratio.** The audit's target (shade at most 0.35 of sun on grass) is not reachable without more misses in shade than today. I propose 0.40 by day (today 0.55).
- **Day against dusk.** On flat sunlit ground the new dusk is closer to day in colour than today's dusk. The difference now sits in shadow length, shadow colour and sun-facing walls.
- **Shade at dusk.** Body misses in a structure's shadow rise from about 23 to about 87 (ported). That needs the owner's word before the list is re-pinned.

## 1. How it works today

Pass order, `renderer.rs` `draw()` (about line 3155):

| # | Pass | Where |
|---|---|---|
| 1 | Sun shadow map: one 2048 depth map fitted to the camera footprint, no cascades | `renderer.rs:3643`, `sun_shadow.rs:139-177` |
| 2 | Scene pass, MSAA into the HDR target plus the R8 haze mask: terrain, contact blobs, haze islands, ground dust, meshes, cutout, glow particles, gizmos | `renderer.rs:3164-3511` |
| 3 | AO from depth, then composite (AO and haze together, blend `dst * a + rgb`) | `renderer.rs:3520-3533`, `composite.wgsl:135-190` |
| 4 | Smoke | `renderer.rs:3543` |
| 5 | Bloom: glow particles and tracers only, quarter resolution, 4 levels | `renderer.rs:3575`, `effect.wgsl:186-201`, `bloom.wgsl` |
| 6 | Post: add bloom, clamp, sRGB encode, 33^3 LUT, vignette, grain | `post.wgsl:83-106`, `renderer.rs:3595` |
| 7 | Icons, then HUD, ungraded | `renderer.rs:3601` |

- **Light.** One sun, Lambert: `lit = ambient + sun * max(n.l, 0) * visibility`. `scene.wgsl:303-307`, `:327-334`, `:577-579`; `terrain.wgsl:681-686`; CPU copy `scene.rs:113-116`.
- **Ambient.** Hemisphere `ground + (sky - ground) * (n.y * 0.5 + 0.5)`. `scene.wgsl:305`, `terrain.wgsl:683`; reflected in `env_specular`, `scene.wgsl:198-208`.
- **Shadow.** 3x3 comparison taps, one strength and one softness per preset, the same for every receiver. `scene.wgsl:56-75`, `terrain.wgsl:129-147`, with copies in `decal.wgsl:139`, `tufts.wgsl:149`, `smoke.wgsl:136`. Full shadow is sun times `1 - strength` (`sun_shadow.rs:57-62`).
- **Day today.** Sun 1.0 at 51 degrees, shadow strength 0.6, so shade on flat ground is 0.55 of sunlit (ported). Contact blobs come from `shadow_look.ron` times `blob_factor` 0.5.
- **AO.** Half resolution, radius 0.7 m, strength 1.0 (`ao_look.ron`), depth-aware upsample `composite.wgsl:88-126`.
- **Grade.** `grade.rs:101-180`: exposure, white balance, curve, saturation, greens band, bleach, split tone. Baked by `grade_gpu.rs:29-33`. The `neutral` grade skips the LUT (mode 0 copy).
- **Bloom.** No threshold: "a lit white wall adds nothing" (`bloom_look.ron`). The halo budget is 0.0002 linear beyond 128 px (`bloom.rs:40`).
- **Haze.** Two layers in focus-distance units. `near` starts at the focus and reaches 0.19 at the top edge of zoom 0.12. Units and a clear island round each are masked out; those islands are the green discs.
- **Is scene colour stored above 1.0?** Yes. The target is `Rgba16Float` (`grade_gpu.rs:22`) and holds values above 1 (dusk sun 1.9, glow particles). They are discarded by the clamp in `srgb_encode` (`post.wgsl:50`) before the LUT, as `grade_look.md` states.

## 2. Design

### 2.1 Keep the old picture bit for bit
- The presets `neutral`, `day`, `overcast`, `dusk` and the grades `neutral`, `bleach`, `overcast`, `dusk` stay in the files with their numbers untouched.
- Three new light presets, each with a grade of the same name: `clear_day`, `low_dusk`, `grey_day`. `active` becomes `clear_day` in both files.
- `--light day` (which brings `bleach`) is today's picture bit for bit. The proof is that no existing golden moves in 18a.
- New fields default to today's behaviour, and each shader keeps the old code path verbatim behind a flag.
- `assets/ui/pictures/recipe.ron` keeps `light: "day"`, so the HUD unit pictures do not change.
- Cost of this choice: about 10 test files move. Renaming the new values onto `day`/`dusk`/`overcast` would move about 25 more, plus every HUD picture.

### 2.2 Tone curve
- **Where.** `post.wgsl`, analytic, after the bloom add and before the clamp and LUT. New `post.mode = 2`; mode 1 stays as it is. CPU copy `grade::tone_map`, called by a new `grade::display(look, hdr) = grade(look, tone_map(hdr * 2^pre_exposure))`.
- **Formula.** With `p = max(r, g, b)`, `k` the knee, `d = 1 - k`:
  - `p <= k`: colour unchanged.
  - else `p' = k + d * t / (1 + t)` with `t = (p - k) / d`, the same as `1 - d^2 / (p + d - k)`.
  - `c = c * p' / p`, then `c = mix(c, vec3(p'), 1 - 1 / (desat * (p - p') + 1))`.
- **Numbers.** Knee 0.76, desat 0.15, pre-exposure 0 stops for all three presets.
- **What it does.** Grey 1.0 maps to 0.880, 2.0 to 0.961, 4.0 to 0.983, 8.0 to 0.992. A flame colour of (4, 1.6, 0.32) becomes (0.98, 0.58, 0.36): an orange body with a pale core instead of a flat disc.
- **Source and licence.** This is the highlight compression and desaturation of the Khronos PBR Neutral tone mapper, without its black offset. The Khronos ToneMapping repository is Apache-2.0. The shoulder `t / (1 + t)` is the Reinhard form (Reinhard et al., 2002). Write the code from the formula above; copy no sample code.
- **LUT shaper: none.** The curve runs before the LUT, so the LUT stays indexed by sRGB of 0..1. Its bake, its 2/255 error and its tests do not move. A log shaper over 0..8 in 33 nodes would raise that error, which has no margin today.
- **Exposure.** The scene is already exposed so that sunlit flat ground receives about 1.0 times albedo. New field `pre_exposure` in stops, range -2..2, shipped 0. The grade's own `exposure` stays inside the LUT.

### 2.3 Light, shadow and grade per preset

| | clear_day | low_dusk | grey_day (overcast, no rain) |
|---|---|---|---|
| `sun_direction` | (0.62, -0.62, 0.48) | (0.80, -0.36, 0.48) | (0.35, -0.85, 0.40) |
| Sun elevation | 38 degrees | 21 degrees | 58 degrees |
| Shadow length | 1.26 x height | 2.59 x height | 0.63 x height |
| `sun_color` | (1.42, 1.30, 1.10) | (2.7, 1.85, 1.15) | (0.70, 0.72, 0.74) |
| `sky` | (0.20, 0.24, 0.32) | (0.13, 0.17, 0.31) | (0.42, 0.46, 0.52) |
| `ground` | (0.11, 0.10, 0.09) | (0.10, 0.07, 0.06) | (0.15, 0.15, 0.14) |
| Shadow strength, ground / units | 0.78 / 0.66 | 0.70 / 0.60 | 0.50 / 0.40 |
| Shadow softness in texels, ground / units | 6 / 1.0 | 9 / 1.5 | 14 / 2.5 |
| Shade to sun on flat ground | 0.40 | 0.44 | 0.71 |
| Team saturation, value | 0.9, 0.95 | same | same |
| Temperature, tint | 0.05, 0 | 0.04, 0 | -0.14, 0.03 |
| Slope, toe, shoulder, white point | 1.08, 0.9, 0.3, 1.15 | same | 1.08, 0.6, 0.3, 1.16 |
| Saturation, bleach | 1.0, 0.08 | 1.0, 0.08 | 0.98, 0.06 |
| Greens band, shift / saturation | -4 / 0.85 | -6 / 0.80 | -5 / 0.85 |
| Shadow tint | (-0.008, 0, 0.012) | (-0.025, 0, 0.045) | none |
| Highlight tint | (0.010, 0.005, -0.008) | (0.045, 0.018, -0.035) | none |
| Vignette, start, grain | 0.14, 0.5, 0.02 | 0.20, 0.45, 0.025 | 0.12, 0.5, 0.02 |
| Bloom on scene light: threshold, knee, share | 1.6, 0.5, 0.25 | 1.3, 0.5, 0.25 | off (share 0) |
| Glow bloom strength, gain | 0.8, 2.5 | 1.0, 3.0 | 0.6, 2.5 |

- **Range.** `sun_color` must widen from 0..2 to 0..4. The ground softness of 6, 9 and 14 is outside today's `shadow.softness` range of 0.5 to 4: give it a field of its own with a range up to 16.
- **"On units"** means everything drawn by `scene.wgsl`: units, structures, props. **"Ground"** means `terrain.wgsl`, `tufts.wgsl`, `decal.wgsl`. Smoke keeps the unit path.
- **Why units keep more sun in a cast shadow.** At the ground's strength, team stripes fail in shade (smallest 23 by day). At 0.66 none do.
- **Engine: per-receiver shadow.** Append one `vec4 shadow2` to `Globals`: ground strength, ground radius in texels, kernel flag, spare. Flag 0 is today's 3x3 code, untouched. `Globals` is copied in 11 shaders (`scene`, `terrain`, `tufts`, `decal`, `smoke`, `effect`, `shadow`, `haze_island`, `icon`, `gizmo`, `cell_overlay`) and in the Rust struct.
- **Engine: ground kernel.** Flag 1 is a 12-tap spiral disc of the given radius, turned per pixel by interleaved gradient noise (Jimenez, SIGGRAPH 2014 course; a published three-constant formula). Nine grid taps band at these radii.
- **AO.** Radius 0.7 to 0.9 m; strength stays 1.0. `ao_look.ron` is one file for all presets, and off stays bit for bit. This moves the three AO goldens. If the reviewer wants no golden moved in 18a, leave AO alone: the grounding comes mostly from the cast shadow.
- **Bloom on scene light.** A new `fs_bright` pass writes `share * max(c - threshold, 0)` with a soft knee into bloom level 0 before the glow draws. Share 0 is today's code path. Flat ground and unit bodies stay under the threshold; only glints and pale sun-facing walls at dusk exceed it. Glow particles are counted twice, by about 7 percent.

### 2.4 Haze for 18b
- **The formula does not change.** `amount = (1 - (1 - near(u)) * (1 - far(u))) * height(y) * explored * (1 - mask)`, with `u` the distance in focus distances.
- **Numbers.** `near.max` 0.35 to 0, so the near layer is off. `far.start` 2.15 to 3.2; reach 4.0, max 0.5 and height (60 m, 0.6) stay.
- **Effect.** The farthest point of a game screen is at u = 2.235 (16:9), 2.495 (21:9) and 3.12 (32:9, my arithmetic) at the nearest zoom, and less at every steeper pitch. So at every game zoom the amount is exactly 0: bit for bit equal to haze off, stronger than the 1 dE asked. This holds for flat ground (m1, m2 and playfield256 are flat). With 8 m of relief a corner can pass u = 3.2 at the nearest zoom: from about 3.7 m below the focus at 16:9 and 0.2 m at 32:9. The discs vanish because nothing is left to clear.
- **What keeps haze.** A low mission camera: 0.18 at u = 5 and 0.35 at u = 8 at height 0.
- **Engine.** When the largest `u` of the four screen corners on the lowest ground gives amount 0, clear `haze_active` for that frame. A corner ray that misses the ground counts as infinitely far, so the haze stays on. The composite then runs AO only, and the islands and the mask resolve are skipped.
- **Mask and islands** stay as they are for low cameras.
- **No veil at far zoom.** With units clear and all ground veiled, the worst body dE is 12.15 / 10.74 / 11.17 (day / dusk / grey) at a veil of 0.10, against the 10.5 tier. At 0.18 it fails. That is a crude bound without the island. A veil that passes is nearly invisible, so I leave it out.
- **Haze colours of the new presets.** Copy `day`, `dusk`, `overcast`.

## 3. Previews

Made: a small ray-cast model with grass, road and ore ground, a building, three tanks, soldiers, red and blue stripes, and three hot discs. Real mean albedos from the unit models; the grade ported from `grade.rs`. Today is on the left, the proposal on the right.

What I see:
- **Day.** Shadows are longer and clearly darker with a soft edge. Grass and road are richer and less grey. The flash keeps an orange body instead of a white disc.
- **Dusk.** Shadows about 2.6 heights long with a cool tint; road and sun-facing walls warm. It reads as another time of day, where today's dusk is day with a yellow cast.
- **Overcast.** Soft short shadows, cooler and flatter; the closest of the three to today.
- **A warning the model shows.** The red tank inside the building's shadow at dusk is dark on dark. Section 4 has the numbers.

What a preview cannot show:
- The real models with normal maps and specular, tufts, the real AO pass and the bloom blur.
- Shadow-map resolution, acne at a 21 degree sun, and noise of the disc kernel while panning.
- MSAA, motion, the HUD over the picture, and the haze.

For 18b, the picture at game zooms is the existing haze-off shot.

## 4. Readability

**Method.** The port covers body mean dE, close share 0.5 at dE 12, and stripe dE 30. It uses the 27 unit models, 3 levels, 2 pitches, 8 headings and 8 team colours. Grounds are the 18 of main plus four stand-ins for the ore tile of PR 305, taken as its minimap means.

**Calibration against main.** Day smallest body 12.56 (repo 12.6). Day's shade list matches the pinned one line for line except 38 against 39 on the photo bridge. The photo tiles are off by up to about 1.5 dE.

**Sunlit and under AO: every tier holds, with more room than today.**

| | Body, plain | Body, AO 0.966 | Body, AO 0.85 | Close share | Stripe, plain / AO 0.85 |
|---|---|---|---|---|---|
| today `day` | 12.6 | – | 12.1 | 0.18 | 31.6 / 31.2 |
| clear_day | 16.4 | 16.1 | 15.3 | 0.11 | 35.3 / 34.7 |
| low_dusk | 15.4 | 15.2 | 14.5 | 0.21 | 32.8 / 31.7 |
| grey_day | 14.0 | 13.8 | 13.0 | 0.15 | 33.5 / 31.4 |

- **Team red.** As a lit stripe, the smallest dE on any ground is 45.3 / 44.0 / 43.2 (day / dusk / grey), 46.5 on full orange ore by day. In shade it is 36.6 / 35.8 / 40.1.
- **Team blue.** 78 / 69 / 79 in sun, at least 56 in shade.
- **Orange ore.** The tightest stripe is the colour-blind vermilion on full ore: 34.7 by day under AO 0.85, and 31.1 in shade.
- **Empty ore field.** Brown soldiers on cracked earth are the tightest body case, as PR 305 already found: 14.0 in grey_day sun, about 8.1 to 10.3 in shade. This rests on the stand-in, so re-measure after 305.

**In a structure's shadow: the limits do not all hold.** They do not hold today either; the repo pins an exception list. Cases under a limit, body / close share / stripe, ported on the same 22 grounds:

| | Today | Proposed |
|---|---|---|
| day | 81 / 2 / 11 | 91 / 0 / 0 |
| dusk | 23 / 2 / 0 | 87 / 6 / 2 |
| overcast | 7 / 0 / 0 | 6 / 0 / 0 |

- **Day.** Stripes are fixed; body is about level with today.
- **Dusk is worse.** 48 of the 87 body cases are the photo bridge deck (a dev switch) and 18 are water.
- **Why not 0.35.** A day ratio of 0.34 gives about 120 body and 100 close-share cases; 0.32 gives 231 and 160.

**Tiers.**
- **Island (12).** Unchanged by 18b; inside the flat part the haze is 0.
- **Ring and far (10.5).** At game zooms the haze is 0 after 18b, so this tier equals the plain measurement, which holds. The real test must still pass for a low camera with the new presets. I could not port `behind_silhouette`.
- **None within 128 px of a glow.** The scene-light bloom must stay under the 0.0002 budget beyond 128 px of any pixel above the threshold. Add a test that no ground texel and no body face exceeds the threshold, so the exemption is never triggered by a unit or by ground.
- **Minimap and HUD icons.** Drawn after the grade with their own colours, and the picture recipe keeps `day`. No change.

**If a case fails in the real tests**, in this order:
1. Light: unit shadow strength, then ground strength, then sky level.
2. A look value: toe towards 1, then slope towards 1.0. Slope 1.0 roughly halves the shade misses.
3. The owner decides on a re-pinned exception list, as the shadow test already has.

Never a lower limit.

## 5. What moves

**18a: files touched**
- `light_look.ron`, `grade_look.ron`, `bloom_look.ron`, `ao_look.ron`.
- `sf_data`: `light_look.rs`, `grade_look.rs`, `bloom_look.rs`.
- `sf_render`: `grade.rs`, `grade_gpu.rs`, `scene.rs`, `sun_shadow.rs`, `bloom.rs`, `renderer.rs`.
- Shaders: `post.wgsl`, `bloom.wgsl`, `terrain.wgsl`, `tufts.wgsl`, `decal.wgsl`, and the `Globals` copy in the other eight.
- Rule docs: light, grade, bloom, shadow, ao.

**18a: pins that move**
- `sf_data/src/light_look/tests.rs`: name list and `active` (:9-13), the cycle (:183), shadow pins (:204-208), haze and bloom pins for the new presets, the sun range.
- `sf_data/src/grade_look.rs`: names (:236), `active` (:432-434), `next_name` (:451-454).
- `sf_game/src/grade_state.rs` :129-183; `light_state/tests.rs` :12-69; `runner.rs` :5569-5580. Check `runner/scene_look_tests.rs`.
- `tools/sf_model_gen/tests/fast/structures_v6.rs` :1113, the name list.
- `sf_render/src/grade_gpu.rs`: uniform size and mode. `sf_render/tests/gpu/grade_gpu.rs`: new tone tests; the existing ones stay.
- `sf_render/tests/terrain_readability.rs`:
  - the name asserts (:1007);
  - `shown` and `graded` must carry linear light above 1 and apply the tone curve before the clamp;
  - the shade test needs separate unit and ground lights and new pinned lists for the three presets;
  - `FAR_GROUND_BODY_DE` (:1379) gets three rows;
  - the grass rule "at most 85 % of neutral saturation" probably fails for the new presets by intent, so replace it with a pinned band.
- The 22 grounds of PR 305 are in `main`, with the real ore tile (`ore0_tile` to `ore3_tile`) in place of the stand-ins of section 4. Pinned misses in shade there, body / close share / stripe: day 83 / 4 / 11, dusk 26 / 2 / 0, overcast 9 / 0 / 1. "Near today's count" for dusk means 26.

**18a: goldens**
- None of the existing goldens may move, apart from `ao_msaa1_256`, `ao_msaa4_256` and `ao_only_256` if the AO radius changes.
- New goldens: `tone_clear_day_320`, `shadow_ground_soft_256`.
- The roughly 20 `sf_game/tests/gpu/*_screenshot.rs` tests render with the active light. No stored pictures exist for them, but any colour assert in them must be run. Not checked one by one.

**18b: files touched**
- `haze_look.ron`, `haze.rs`, `renderer.rs`, `docs/rules/haze_look.md`. `composite.wgsl` only if a comment needs it.

**18b: pins that move**

With `near.max` 0 and `far.start` 3.2 the haze is 0 up to u = 3.2, and many tests read the shipped look at a smaller u. **First step: give the tests of the mechanism a fixed test look with the old numbers** (near 1.0 / 1.0 / 0.35, far 2.15 / 4.0 / 0.5) in place of `HazeLook::embedded()`. In `haze_gpu.rs` that is the one function `look()` (:74). They and probably `haze_256.png` then stay as they are. Only tests about the shipped picture use the shipped look. Worked out from the code, not from a run:

- Tests of the shipped look, which change:
  - `sf_data/src/haze_look/tests.rs`: `the_shipped_look_is_pinned`; `a_broken_look_is_refused_...` replaces the literals `start: 2.15` and `max: 0.35`.
  - `sf_render/src/haze/tests.rs`: the eight literals of `the_shipped_numbers_give_these_values_...` (:111).
  - `haze_gpu.rs`: `the_haze_is_visible_at_the_top_of_the_game_camera_and_not_at_the_bottom` (:1463) turns into its opposite. This test and the probe at :1530 also call `look()`: let these two call `HazeLook::embedded()` themselves, or :1463 stays green on the old numbers.
  - `terrain_readability.rs`: `worst_screen_haze` becomes 0, so the island and tier tests need their haze amounts restated; `FAR_GROUND_BODY_DE`.
- Tests of the mechanism, which take the test look:
  - `sf_render/src/haze/tests.rs`: `each_layer_adds_its_part_...` (u = 3.0), `it_is_thicker_low_down_...` (u = 2.5), `nothing_is_hazed_up_to_the_start_...`, and `the_haze_scales_with_the_focus_distance_...`, which would stay green on 0 against 0 and test nothing.
  - `haze_gpu.rs`: `the_picture_up_to_the_first_start_...` (:274), golden `haze_256.png` (:749), the island tests (:994-1441), `the_islands_are_one_draw_call_while_the_haze_is_on`. Check :353, :582, :597, :676 and the dust tests from :1653.
  - `gizmo_gpu.rs`: `a_line_leaves_the_haze_mask_alone` (needs haze above 0.05 at u about 2).
  - `tufts_gpu.rs`: `a_tuft_outside_an_island_is_hazed_like_the_ground` (needs haze above 0.1 on every tuft pixel).
- The frame skip: `three_states` in `haze_gpu.rs` (:519, two tests) expects one haze pass at pitch 45; with the test look it stays 1, with the shipped look it is 0. Pin both.
- **Another crate:** `sf_game/tests/gpu/damage_screenshot.rs`, `a_damaged_structure_at_the_top_of_the_screen_is_hazed_...`, uses the game camera with the shipped look and needs 65 % of the box hazed. It fails with the shipped look: give it the test look too. `sf_render` alone does not show it.

**Who chooses a preset**
- No mission or map file names a light: nothing under `assets/` has `light: Some(..)`. Every match, mission and the menu backdrop take `active`.
- Precedence is `--light`, then the mission file, then `active` (`light_look.md`).
- The menu is drawn over the running game scene, so it follows.
- Briefings use `cutscene.wgsl` in window pixels and share nothing with the light or the grade.

## 6. Tests, cost, pictures

Never run the whole workspace. Targets: `cargo test -p sf_data --lib light_look` (likewise `grade_look`, `haze_look`, `bloom_look`); `cargo test -p sf_render --lib grade` (likewise `haze`, `sun_shadow`, `bloom`); `cargo test -p sf_render --test terrain_readability <name>`; `cargo test -p sf_render --test gpu grade_gpu::` (likewise `sun_shadow_gpu::`, `bloom_gpu::`, `light_gpu::`, `haze_gpu::`, `ao_gpu::`); `cargo test -p sf_game --lib light_state` (likewise `grade_state`).

**18a tests, each with its mutation**

| Test | Mutation that must fail it |
|---|---|
| Tone curve is the identity up to the knee, bit for bit | knee compared with `<` on a shifted value |
| 4.0 maps under 1.0 and above the map of 1.0; monotone to 64 | drop `1 + t` |
| A hot orange keeps its hue order and pales with brightness | desat 0 |
| GPU equals `grade::display` within 2/255 on a grid reaching 8.0 | exposure applied after the curve |
| A grade without a tone block draws mode 1; the `bleach` golden is unchanged | always mode 2 |
| `day` picture with new code equals the stored golden | kernel flag defaults to 1 |
| Shade to sun on grass is 0.40 +- 0.01 for `clear_day`, from the CPU light | ground strength 0.6 |
| A ground pixel in full shadow takes the ground strength, a box face the unit strength | swap the two |
| Ground penumbra is wider than the unit one by the configured ratio | both read the unit softness |
| Sunlit road and rock differ by at least 9 dE between day and dusk; dusk shadow is at least 2 x day's | copy the day sun into dusk |
| Three limits hold for the new presets, plain and at AO 0.966 and 0.85 | team value 0.8 |
| Shade lists are pinned per preset | unit strength set to the ground's |
| Scene bloom: nothing at share 0 (bit for bit); a 3.0 patch blooms; halo beyond 128 px is within budget | threshold 0 |
| No ground texel or body face exceeds the bloom threshold | threshold 0.9 |

**18b tests**

| Test | Mutation that must fail it |
|---|---|
| At zooms 0, 0.12, 0.30, 0.50, at 16:9, 21:9 and 32:9, haze on equals haze off bit for bit, with 0 haze passes | `far.start` 2.15 |
| A pitch 25 camera still shows haze at u = 6 within the CPU copy | `far.max` 0 |
| The frame skip never drops a visible haze; a low camera keeps it | skip decided from the focus alone |
| No island draw at game zooms | skip removed |

**GPU cost to measure** (bench at 1080p, MSAA 4, three runs each, `day` against `clear_day`)
- Spans: scene, bloom, post, composite.
- Expected: terrain shadow kernel +0.05 to 0.15 ms; post +0.01; bright pass +0.02.
- 18b: composite about -0.05, plus the mask resolve, at game zooms.
- State the card and the resolution with the numbers.

**Pictures for the look check**
- **18a.** The base view of the audit's no-HUD picture, the tufts-and-units view, a tank fight at zoom 0.12, and a unit standing in a structure's shadow. Zooms 0.12, 0.30, 0.60. Presets `day` against `clear_day`, `dusk` against `low_dusk`, `overcast` against `grey_day`. One three-frame pan strip for shadow-edge noise.
- **18b.** The tufts-and-units view and the base view with haze on and off (they must be identical), and one low mission-camera view where the haze remains.

## 7. Split, steps, risks

**One PR, 18b first and then 18a** (see the decisions at the top). Both edit `renderer.rs` and `terrain_readability.rs`. PR 305 is in `main`: branch from there.

**18b steps, about 4 h**
1. The fixed test look (section 5), then the numbers and CPU pins. 1 h.
2. Frame skip. 1 h.
3. Rework the GPU tests that read the shipped look, and the one in `sf_game`. 1.5 h. *Stop: haze tests green, own commit.*
4. Pictures and docs. 0.5 h.

**18a steps, about 15 h** (the audit's 8 h does not cover the per-receiver shadow and the test harness)
1. Data and CPU: tone block, new presets, ranges, `tone_map` and `display`, data pins. 2 h. *Stop: targeted data and grade tests green.*
2. Post shader mode 2 and uniform, GPU-equals-CPU test. 2 h. *Stop: every old golden unchanged.*
3. `Globals.shadow2`, ground kernel in the three ground shaders, unit strength. 3 h. *Stop: `day` bit for bit.*
4. Readability harness and pins. 3 h. *Stop: if sunlit tiers fail, go back to the light. If the shade lists are far from the ported counts, report before pinning.*
5. Scene-light bloom. 2 h. *Stop: if the halo test fails, ship share 0 and move it to 11.11r1.*
6. Bench, pictures, docs. 3 h.

Fallback if step 3 overruns: ship one strength for units and ground (day 0.78). The ported cost is about 16 stripe cases in shade against 11 today.

**Risks**
- The real dE numbers will differ from the port, most on photo tiles and the ore tile.
- Shadow acne or peter-panning at a 21 degree sun with one 2048 map. Texels stretch about 2.8 times along the shadow.
- The disc kernel's noise swims while panning. The grain may not hide it at radius 14.
- Seven presets make the readability tests about 75 % slower.
- The per-receiver strength makes units in shade lighter than physics says. The look check must accept that.
- Legacy presets stay in the file and in the F1 cycle; a later package should retire them.

**Not verified**
- No build, test or bench was run.
- Author and year of the Khronos tone mapper were not confirmed; only the repository licence was.
- Whether the `sf_game` screenshot tests assert colours.
- The shadow texel size at start zoom (the audit's 3 to 5 cm) and the 32:9 corner distance are arithmetic.
- Whether the "grass at most 85 % of neutral saturation" assert fails for the new presets.
