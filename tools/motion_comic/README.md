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

| File | What |
|---|---|
| `cut_layers.py` | `cut`: one panel to `chars` (rembg cutout) and `bg` (inpainted set); `fg`: a generated haze-and-vignette layer |
| `render_voices.py` | Piper (one voice per speaker) to WAV, then OGG with ffmpeg |

## Make the layers again

```
pip install rembg==2.0.91 onnxruntime pillow numpy opencv-python-headless
python tools/motion_comic/cut_layers.py cut w1.png assets/art/motion_comic/f1_m01/p1_table   # _chars.png, _bg.png
python tools/motion_comic/cut_layers.py fg assets/art/motion_comic/f1_m01/p1_table_fg.png 1  # seeds 1, 2, 3
pngquant --quality 80-95 --force --ext .png <chars files>   # then back to RGBA, see below
```

* `chars`: rembg, model `isnet-general-use`, alpha matting on.
* `bg`: the figure area (alpha > 20) dilated by 12 px, OpenCV Telea inpaint at half size, blurred, feathered in.
  The patch is crude: it stays hidden only while no layer moves more than **10 px against the figures**
  (scene comment and the test `the_camera_never_pans_past_the_edge_of_a_picture`).
* `fg`: generated, no shapes: a soft dark vignette with a faint warm dust tint towards the edges (a noise haze was
  tried and showed as grey blotches over the faces). Parallax 1.15 (was 1.2) so that it, too, stays within 10 px of
  the figures.
* All layers are stored as 8-bit RGB(A): the game's PNG reader does not read palette PNGs, so a pngquant result is
  converted back to RGBA (it stays smaller because it keeps its few colours).

Sizes (bytes, shipped / the Blender file it replaces): p1 bg 2,031,174 / 2,770,881, chars 1,051,343 / 1,314,008,
fg 140,861 / 1,186,462; p2 bg 2,073,148 / 2,762,192, chars 880,443 / 890,228, fg 140,583 / 708,401; p3 bg
1,899,160 / 2,345,554, chars 487,039 / 778,753, fg 140,525 / 957,639. bg: Pillow `optimize=True`. chars: RGB of
fully clear pixels set to 0, then `pngquant --quality 80-95` (p2: `pngquant 128`, to stay under the old file),
back to RGBA with Pillow `optimize=True`. Together 8.43 MiB (was 13.1 MiB).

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
* **The inpainted set** is a smear where the figures stood; any pan that moves a layer more than 10 px against the
  figures shows it.
* **Cutout edges** come from rembg; thin things (antenna, hair) can be soft.
* **No mouth animation** (still pictures).
* The panels are 1920 x 1080; the scene's camera may only pan as far as the zoom leaves room (see
  `docs/cutscene-format.md` section 12).
