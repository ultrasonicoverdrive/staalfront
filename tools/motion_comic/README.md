# Motion-comic pipeline (WP12.7-0, a trial)

Style, in one sentence: **decolourised, gritty war realism, drawn** (muted olive, mud and grey with one warm
accent of lamp or fire, hard side light and deep shadow, ink line and brush strokes, film grain; not a photo
filter and not a cartoon).

Briefings are motion comics (decision Tijmen 10-12-2026): painted still panels in layers with alpha that the
cutscene player moves (pan, zoom, parallax, dips between panels), with subtitles and voices.

**Where the panels come from.** The three panels of F1-M01 are **Canva AI pictures** (Canva generate-image,
10-12-2026), made at the project owner's request ("gebruik canva"). On 11-12-2026 the owner decided they may go
into the public repository under the Canva terms, although that licence has not been checked
(`assets/LICENSES.md`). The earlier Blender/MakeHuman renders (`render_panels.py`) were replaced and the script
removed; it is in the git history of PR #196.

The unmodified originals are in `assets/source/motion_comic/f1_m01/` (`p1_table.png`, `p2_radio.png`,
`p3_junction.png`, 8-bit RGB, 1920 x 1080).

| File | What |
|---|---|
| `cut_layers.py` | `cut`: one original to `chars` (rembg cutout, quantised) and `bg` (set with the figures inpainted, quantised); `shrink`: quantise an existing set; `plain`: the pipeline for new briefings (figures on plain grey + a set without figures); `fg`: a generated vignette layer |
| `render_voices.py` | Piper (one voice per speaker) to WAV, then OGG with ffmpeg |

## Make the layers again

```
pip install rembg==2.0.91 onnxruntime pillow numpy opencv-python-headless pngquant-cli   # pngquant 3.0.3
S=assets/source/motion_comic/f1_m01; A=assets/art/motion_comic/f1_m01
python tools/motion_comic/cut_layers.py cut $S/p1_table.png    $A/p1_table      # p1_table_chars.png, p1_table_bg.png
python tools/motion_comic/cut_layers.py cut $S/p2_radio.png    $A/p2_radio
python tools/motion_comic/cut_layers.py cut $S/p3_junction.png $A/p3_junction
python tools/motion_comic/cut_layers.py fg $A/p1_table_fg.png 1                 # seeds 1, 2, 3 for p1, p2, p3
```

All steps are in the script (its docstring has the settings):

* `chars`: rembg (`isnet-general-use`, alpha matting); the RGB of fully clear pixels set to 0; pngquant
  (`--quality 80-95`, for p2 `128` colours to stay under the size of the file it replaced); back to 8-bit RGBA with
  Pillow `optimize=True`. The game's reader (`sf_render::image::decode_png`) accepts 8-bit RGB, RGBA and grey only,
  so a palette PNG straight from pngquant would not load (the player then draws a magenta box,
  `docs/cutscene-format.md` section 8).
* `bg`: the inpaint fill (OpenCV Telea over the figure area dilated by 12 px, blurred) is blended in **only inside
  the figure** (alpha > 20, plus 2 px dilation, feather sigma 1, so it reaches about 5 px past the figure).
  Everywhere else the set is the original up to the colour quantisation of the image budget below (test
  `outside_the_figures_the_set_is_the_canva_original_up_to_the_quantisation`, margin 6 px). The fill is crude: as soon as the figures slide
  against the set, a thin soft halo shows at their edge. The scene keeps that slide to at most 3.4 px (rule: 4 px,
  test `the_camera_never_pans_past_the_edge_of_a_picture`).
* `fg`: a soft dark vignette in one colour, alpha a smoothstep of the distance from the centre (no steps, no
  noise; a noise haze was tried and showed as grey blotches over the faces). The seed only shifts the centre.

**Reproducibility.** rembg is not installed in the build container. On 11-12-2026 the script, started from the saved
rembg results of 10-12-2026 (`--rembg-out FILE`; not in the repo), gave the then-shipped chars and bg files byte for
byte. The sets have been quantised since (WP12.7-1), so `cut` no longer reproduces the shipped sets by itself:
`cut_layers.py shrink` on the previous set (git at f1ecadc) gives the shipped set byte for byte with pngquant 3.0.3
(checked for all three panels, with the BG_KEEP boxes of fix round 1). The chars files are unchanged. A fresh rembg run (another rembg or onnxruntime version) may give a slightly different alpha.

Sizes (bytes, WP12.7-0 / now): p1 bg 1,624,361 / 1,140,299, chars 1,051,343 (same), fg 105,785 (same); p2 bg
1,693,411 / 1,146,858, chars 880,443, fg 105,951; p3 bg 1,912,003 / 1,164,921, chars 487,039, fg 105,979. Together 7.6
MiB, now 5.90 MiB (6,188,618 bytes, budget 6 MiB); the three originals add 6.9 MiB and stay in `assets/source/`.

## Image budget (decision orchestrator 12-12-2026)

One briefing is **at most 6 MiB** (6 x 1024 x 1024 bytes) of files under `assets/art/motion_comic/<briefing>/`; a test
(`every_briefing_stays_within_the_image_budget`) names the briefing and its size when it is over. There is no Git LFS; the
engine reads PNG only (`png` 0.18, no WebP decoder), so the budget is reached with PNG:

* **Quantise the sets** (`bg`), not the figures: pngquant `--quality 70-90 --floyd=0.3 256` (`BG_PNGQUANT`), then back to
  8-bit RGB. A palette PNG straight from pngquant does not load in the game. Measured on F1-M01, against the
  unquantised sets: PSNR 38.5 to 39.2 dB, largest 61 (table in `docs/progress.md`, crops in
  `docs/screenshots/wp12.7-1/`). Figures and fg stay as they were.
* **Keep boxes per panel** (`BG_KEEP`): one 256-colour palette posterised the glowing p1 lamp into a flat disc and put
  blue dither dots on the p2 hand; more colours or dither did not help (the lamp stayed at a largest difference of 58).
  Inside those boxes the set keeps the unquantised pixels, blended over a soft edge (sigma 4). Cost about 23 kB (p1)
  and 14 kB (p2). Add a box for a new briefing only where 1:1 shows such a failure.
* Other settings measured on the same files (p1 / p2 / p3 bytes, PSNR): `256` plain 1.58 / 1.57 / 1.89 MB, 41.7 / 41.2 /
  42.9 dB (too big); `--quality 60-85 --floyd=0.3` 0.88 / 0.93 / 0.94 MB, 36.7 / 36.8 / 37.6 dB (smaller, visibly softer
  grain); `--quality 75-95 --floyd=0.3` 1.37 / 1.44 / 1.58 MB, 41.5 / 41.1 / 42.0 dB. The shipped choice is the largest
  quality that fits all three panels with a margin.
* The budget is per briefing and the test enforces it (all files, subfolders included). F1-M01 fits with sets of about
  1.1 MB each, but sets of that size plus figures of up to 1 MB per panel would not (about 6.6 MB). A new briefing
  gets under 6 MiB with a tighter `BG_PNGQUANT` and/or fewer layers (for example no vignette on every panel); the
  size of a real new briefing is not measured yet.

## New briefings: the pipeline (decisions 12-12-2026)

1. **Generate the figures and the set separately.** One picture with the figures alone on a **plain grey background**
   (one flat grey, no shadow on the ground, no gradient), and one picture of the same place **without figures** (the
   set). Then the cutout needs no inpainting and no model: nothing is smeared under the figures and the parallax rule of
   4 px does not apply to the set (the scene may still keep it).
2. `python tools/motion_comic/cut_layers.py plain FIGURES.png SET.png OUT_PREFIX` writes `OUT_PREFIX_chars.png` (alpha
   from the distance to the grey, which is the median colour of the frame's edge; the grey is taken out of the soft
   edge; pngquant `--quality 80-95`; 8-bit RGBA) and `OUT_PREFIX_bg.png` (resized to 1920 x 1080, quantised as above).
   Check the result by eye: a figure with grey in its own clothes loses those parts (change `PLAIN_LO`/`PLAIN_HI` or
   regenerate). **Not yet tried on a real generated picture** (only on a synthetic test image); the first new briefing
   shows what needs tuning. Add `fg` as above.
3. **The originals of new briefings are not committed.** They go as attachments of a separate source release tagged
   `motion-comic-sources` (not a game release, in line with "`assets/source/` is not in releases", 08-12-2026); the
   `LICENSES.md` row names the release asset. F1-M01's originals stay in `assets/source/` as merged. That release does
   not exist yet; it is made with the first new briefing.

## Render the voices again

```
python -m venv venv && venv/bin/pip install piper-tts==1.8.0
venv/bin/python tools/motion_comic/render_voices.py <folder with the two voices> <wav work folder> assets/audio/voice/briefing
```

Voices: Captain Elian is `en_US-joe-medium` (the unit voice already in the game), Mira is `en_GB-cori-high` (the Veyran
unit voice's female voice); both are in `assets/LICENSES.md`. The script prints each file's length;
the scene's `duration_ms` is that plus about 0.1 s (a test measures the Ogg files).

## Rough edges of the trial (so nobody is surprised)

* **The licence of the pictures is not checked**; they ship on the owner's decision of 11-12-2026.
* **The inpainted set** (F1-M01 only; new briefings use a figure-free set) is a smear under the figures; at the pan
  ends (3.4 px slide) a thin soft halo can show at a figure's edge against a light background (the sky on panel 1).
* **Cutout edges** come from rembg; thin things (antenna, hair) can be soft.
* **No mouth animation** (still pictures).
* The panels are 1920 x 1080; the scene's camera may only pan as far as the zoom leaves room (see
  `docs/cutscene-format.md` section 12).
