# The colour grade (WP11.11a-0)

A pure function, `sf_render::grade::grade(look, rgb_linear) -> rgb_linear`, with its numbers in
`assets/config/grade_look.ron` (`sf_data::grade_look`, seven named presets, every number range-checked
on load: a bad value is refused with the preset and field named). No GPU, no window, no clock: the
later package 11.11a bakes this same function into a 3D LUT. Presentation only; no checksum, no
golden and no scenario depends on it. This package draws nothing in the game: it only feeds the dev
tool `tools/sf_look_preview`, which grades committed screenshots (`cargo run -p sf_look_preview`
from the repository root, writes `docs/screenshots/wp11.11a-0/`).

## Order of the steps (fixed)

1. **exposure** in stops (`2^exposure` gain on linear light).
2. **white balance**: `temperature` (positive warmer: red gain up, blue down by `0.5` stop per unit)
   and `tint` (green gain `2^(-0.3 * tint)`, so a positive tint is less green, towards magenta).
3. **curve**, per channel on linear light, pivot 0.18: `slope` (power curve about mid-grey), `toe`
   (0 = shade follows the power curve, 1 = shade keeps its input value; this is how a slope above 1
   does not crush shade), `shoulder` (exponential roll-off above `1 - shoulder`), `white_point`
   (the curve level that maps to 1; for no clipping use `0.18 * (1 / 0.18) ^ slope`).
4. **saturation** about the Rec. 709 luminance, linear light.
5. **greens band**: from here on the colour is sRGB-encoded (hue and contrast are judged there).
   Weight 1 within a quarter of `green_width` either side of `green_centre` (degrees), falling
   smoothly to 0 at half the width; there `green_saturation` scales HSV saturation and
   `green_hue_shift` moves the hue (negative is toward ochre).
6. **bleach bypass**: blend (`bleach` = amount) with the overlay of the pixel on its own luma.
7. **split tone**: `shadow_tint` / `highlight_tint` are offsets (encoded units) weighted by luma
   around a pivot of `0.5 + 0.25 * split_balance`.

`vignette(look, uv)` (factor on linear light, 1 up to `vignette_start`, `1 - vignette` at the corner)
and `grain(look, pixel, frame_seed)` (triangular noise within `+-grain`, added to the encoded value,
seeded integer hash of x, y and the seed, never a clock) are per pixel and come last in
`grade_image`.

## The tone curve (WP11.18a)

`tone: Some((pre_exposure, knee, desat))` puts a curve in front of the steps above, on the linear light of the scene after the bloom:
`grade::display(look, light) = grade(look, tone_map(light))`. With `p` the brightest channel, `k` the knee and `d = 1 - k`:

* `p <= k`: unchanged, bit for bit (at a pre-exposure of 0).
* above: `t = (p - k) / d`, `p' = k + d t / (1 + t)`; the colour is scaled by `p' / p` and mixed towards white by
  `1 - 1 / (desat (p - p') + 1)`.

So a lit wall and a flame keep their hue and never reach white, where the older looks cut each channel off at 1. The form is that of the
Khronos PBR Neutral tone mapper, written from its formula, without its toe. Shipped: knee 0.76, desat 0.15, pre-exposure 0 in `clear_day`, `low_dusk`
and `grey_day`. A look without `tone` clamps as before and runs the same shader mode as before (`post.mode` 1; the curve is mode 2).

Tests: `the_tone_curve_is_the_identity_up_to_the_knee_bit_for_bit`, `the_tone_curve_keeps_the_bright_apart_and_never_reaches_white`,
`a_hot_flame_keeps_its_hue_and_pales_as_it_gets_brighter`; on the GPU `display` against the picture up to light 8.0 (at most 2/255) and the golden
`tone_clear_day_320.png`.

## Presets

`neutral` is the identity (within 1/255 on every 8-bit colour of a grid). The three older looks (`bleach`, `overcast`, `dusk`; those of WP11.18a are below) were re-tuned in
WP11.11b because the first numbers (bleach: saturation 0.75, bleach 0.4, slope 1.2) broke the readability
limits (176 of 3060 cases): `bleach` now has global saturation 0.9, bleach 0.2, slope 1.1 (white point 1.18)
and a greens band of -5 degrees and x0.75 (softer, so that the LUT stays within 2/255); `overcast`:
exposure +0.1, saturation 0.9, bleach 0.2, same band; `dusk`: exposure +0.15, temperature 0.2, saturation
0.9, bleach 0.2, same band. Each goes with a light (`docs/rules/light_look.md`), whose stronger sun carries
a good part of the separation between units and ground; the grade alone does not pass. Vignette, grain and
the tints of `dusk` are unchanged. The price is a milder decolourisation: the mean grass saturation (HSV, as
the readability test measures it with the light) is 0.684 neutral, 0.573 `day`/`bleach`, 0.538 `overcast`,
0.579 `dusk` (11.11a `bleach`: 0.446, which was unreadable).

The looks of WP11.18a (`clear_day`, `low_dusk`, `grey_day`) have a tone curve and less or no bleach. In `clear_day` the greens band is centred
on 95, so that the grass (hue 73) lies in its full-strength core. `grey_day` has its centre at 105, saturation x0.75, bleach 0.15 and the curve of
`overcast`: its grass in the game's picture (map m1) is (84, 94, 52), HSV saturation 0.45, against (83, 93, 53), 0.43, in `overcast` (first round of
WP11.18a: (80, 93, 43), 0.54). With the centre at 95, or with `overcast`'s own numbers, bodies fall under the readability limit of 12 at the
occlusion's floor (11.0 and 11.6). `saturation_drops_in_every_graded_picture`
(`tools/sf_look_preview`) holds every look to less than 0.9 of the plain grass saturation of 0.681: `clear_day` 0.545, `low_dusk` 0.592,
`grey_day` 0.584 (was 0.654).

**Open: the navy shade of `low_dusk`.** Rock turned away from the low sun is (52, 62, 87). Two skies with less blue at the same brightness were
tried: (0.16, 0.172, 0.20) gives (58, 63, 72), a slate grey, but under the occlusion's floor the blue stripe on water falls to 28.3 (limit 30) and a
close share on grass rises to 0.53 (limit 0.5); (0.145, 0.171, 0.255) still misses the close share. Less blue in `shadow_tint` breaks the 0.9 above
(0.91 at (-0.02, 0, 0.035)). So the look is unchanged; no mission uses it.

## Guarantees (tests in `sf_render::grade`)

Identity of `neutral`; grey stays monotone in every preset; greens band acts by the configured
factor (+-0.03) and shift (+-1.5 degrees); with the whole grade a saturated green loses at least
25 % saturation and moves 2 to 30 degrees toward ochre, a red and a blue team colour keep their
hue within 12 degrees; a pixel at 35 % of a sunlit grass colour stays at 45/255 luma or above;
grain, vignette and a whole graded picture are the same bytes on every call; the tool writes the
same bytes on two runs.

## Known limits

* The sources are 8-bit stills that are already lit and tone-mapped, so there is no HDR headroom:
  the shoulder and white point act on values that were never above 1. The in-engine 11.11a result
  will differ in the highlights.
* The grade is applied to the whole screenshot, the HUD included; an in-engine pass can leave the
  HUD out.
* Hue of the greens is judged in sRGB HSV, which is coarse for the grass of M1 (its hue is about
  60 to 90 degrees, at the low edge of the band at centre 115, width 100).
* Output differs by an ulp across platforms (powf); the committed sheets are not compared in CI.

## In the engine (WP11.11a)

Every game frame goes through the grade of the preset named by `active` in `grade_look.ron`
(shipped: `clear_day` since WP11.18a; change that one word, or press "next" in the F1 panel's "View" section, or start
the game with `--grade NAME`). The HUD (`sf_ui`), the egui panels, the strategic icons, selection
rings and health bars are drawn after the grade and are not graded. Frame structure:
`docs/architecture.md` section 20.

### Where each step lives

| Step | Where | Why |
|---|---|---|
| exposure, white balance, curve, saturation, greens band, bleach bypass, split tone | the 33^3 LUT, baked on the CPU by `grade_gpu::bake_lut` from the same `grade()` the preview tool uses | one function is the spec; the GPU cannot drift from it |
| sRGB encode of the scene colour, LUT lookup, decode | `post.wgsl` | the LUT is indexed by the encoded colour (clamped to 0..1), so shade gets as many nodes as light |
| vignette (factor on linear light) | `post.wgsl`, same formula as `grade::vignette` | depends on the pixel position |
| grain (added to the encoded value) | `post.wgsl`, the same integer hash as `grade::grain` | depends on the pixel position and the seed |

The LUT stores the encoded result as `Rgba16Float` (hand-converted half floats, no dependency). It is baked
when the look changes (a switch of preset, a reload of the file), never per frame; the neutral look bakes
nothing and the shader copies. Colours of the scene above 1.0 are clamped before the lookup (a look with a tone curve rolls them off first): the HDR target
is there so that blending and the particles work in float, not for highlights above white; the exposure and
shoulder of the CPU function act on 0..1 as they were tuned.

### Grain

Seeded per held film frame: `seed = floor(seconds since the game began * grain_hz)` (`grain_hz` in the
file, 24), set by `sf_game::grade_state::GradeState::frame_seed`: under `--shots` and `--bench` the seconds
come from the drawn sim tick, so their pictures do not depend on the wall clock; in play from the window
clock. Pinned by `grade_state::tests::the_grain_of_shots_and_bench_follows_the_tick`; tests
of the renderer leave the seed at 0 or set it. It never touches `sf_sim`: the clock is the frame clock of the presentation.

### Checks (tests)

`crates/sf_render/tests/grade_gpu.rs`: the GPU against `grade()` on a 17^3 grid for every preset (at most
2/255; the grid values are offset from the LUT nodes so every colour is interpolated); the GPU vignette and
grain against `grade_image` (at most 2/255); the neutral look is a copy; the UI rectangle and the icon fill
are the same bytes with the grade on and off; a resize makes the HDR target again; one golden of `bleach`
(`golden/grade_bleach_320.png`). Readability of units against the terrain after each preset:
`terrain_readability.rs`, `graded_readability_report`.

### Known limits

* Highlights above 1.0 are clamped in the looks without a tone curve, see above.
* Particles are graded with the world; icons are drawn over them (see the architecture note).
* The LUT error reaches exactly 2/255 on some colours of `bleach`, `overcast` and `dusk` (measured, the
  limit of the test), so there is no margin; a finer LUT was not tried. With the first WP11.11b numbers
  (greens band -10 degrees, x0.55) it was 3/255 at a saturated light green, which is why the band is softer.
* The looks of WP11.18a, on 1.9 million random colours with a copy of the grade and the table outside the repository: worst error 2.2/255
  (`clear_day`), 2.7 (`low_dusk`), 2.0 (`grey_day`). The test's grid stays within 2. An overall saturation over 1 makes a kink the table cannot follow
  (16.8 at 1.12).
* The hot reload of `grade_look.ron` (debug builds, routed through `sf_game::look_reload`; see `docs/rules/hot_reload.md`)
  re-reads the presets, and the preset in force stays if the new file has it.
