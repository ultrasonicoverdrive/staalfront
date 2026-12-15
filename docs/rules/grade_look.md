# The colour grade (WP11.11a-0)

A pure function, `sf_render::grade::grade(look, rgb_linear) -> rgb_linear`, with its numbers in
`assets/config/grade_look.ron` (`sf_data::grade_look`, four named presets, every number range-checked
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

## Presets

`neutral` is the identity (within 1/255 on every 8-bit colour of a grid). `bleach`: global
saturation 0.75, greens x0.55 and -10 degrees, bleach 0.4, slope 1.2 with toe 0.7, vignette 15 %,
grain 2.5 %. `overcast`: cooler, flatter (slope 1.1), saturation 0.65. `dusk`: warm highlights and
cool shadows. All are start values to judge on the contact sheets, not final art.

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
