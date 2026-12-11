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
| `cut_layers.py` | `cut`: one original to `chars` (rembg cutout, quantised) and `bg` (set with the figures inpainted); `fg`: a generated vignette layer |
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
  the figure** (alpha > 20, plus 2 px, feather sigma 1). Everywhere else the set is the original, pixel for pixel
  (test `outside_the_figures_the_set_is_the_untouched_original`). The fill is crude: as soon as the figures slide
  against the set, a thin soft halo shows at their edge. The scene keeps that slide to at most 3.4 px (rule: 4 px,
  test `the_camera_never_pans_past_the_edge_of_a_picture`).
* `fg`: a soft dark vignette in one colour, alpha a smoothstep of the distance from the centre (no steps, no
  noise; a noise haze was tried and showed as grey blotches over the faces). The seed only shifts the centre.

**Reproducibility.** rembg is not installed in the build container, so the check on 11-12-2026 started from the saved
rembg results of 10-12-2026 (`--rembg-out FILE`; not in the repo): the script then gives the shipped chars and bg
files byte for byte. A fresh rembg run (another rembg or onnxruntime version) may give a slightly different alpha.

Sizes (bytes, shipped / the Blender file it replaced): p1 bg 1,624,361 / 2,770,881, chars 1,051,343 / 1,314,008,
fg 105,785 / 1,186,462; p2 bg 1,693,411 / 2,762,192, chars 880,443 / 890,228, fg 105,951 / 708,401; p3 bg
1,912,003 / 2,345,554, chars 487,039 / 778,753, fg 105,979 / 957,639. Together 7.6 MiB (was 13.1 MiB); the three
originals add 6.9 MiB.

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
* **The inpainted set** is a smear under the figures; at the pan ends (3.4 px slide) a thin soft halo can show
  at a figure's edge against a light background (the sky on panel 1).
* **Cutout edges** come from rembg; thin things (antenna, hair) can be soft.
* **No mouth animation** (still pictures).
* The panels are 1920 x 1080; the scene's camera may only pan as far as the zoom leaves room (see
  `docs/cutscene-format.md` section 12).
