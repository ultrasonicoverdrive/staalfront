# Motion-comic pipeline (WP12.7-0, a trial)

Style, in one sentence: **decolourised, gritty war realism, drawn** (muted olive, mud and grey with one warm
accent of lamp or fire, hard side light and deep shadow, ink line and brush strokes, film grain; not a photo
filter and not a cartoon).

Briefings are motion comics (decision Tijmen 10-12-2026): painted still panels in layers with alpha that the
cutscene player moves (pan, zoom, parallax, dips between panels), with subtitles and voices.
This folder makes the pictures and the voices for the trial briefing F1-M01. Everything is our own: the figures are the
MakeHuman soldier of `tools/makehuman` (`assets/source/makehuman/meridian_rifleman.glb`, CC0), the rest is built
in the script from primitives, procedural materials and two pictures drawn with numpy (the briefing map, the
ground of the landscape). No outside picture and nothing made by an image model.

| File | What |
|---|---|
| `render_panels.py` | Blender script: builds the three panels, renders each as `bg`, `chars` and `fg` layers (PNG with alpha) |
| `render_voices.py` | Piper (one voice per speaker) to WAV, then OGG with ffmpeg |

## Render the panels again

Needs Blender 4.0 or newer (made with 4.0.2, the Linux distribution package, CPU only) and **numpy inside Blender's
Python**, which the glTF importer wants and the distribution package does not bring:

```
pip install --target /some/dir --python-version 3.12 --only-binary=:all: "numpy<2"
PYTHONPATH=/some/dir blender -b --factory-startup -P tools/motion_comic/render_panels.py -- \
    --glb assets/source/makehuman/meridian_rifleman.glb --out assets/art/motion_comic/f1_m01 \
    --panel all --size 1920x1080 --samples 64
```

Options: `--panel 1|2|3|all`, `--layers bg,chars,fg`, `--size WxH` (try `960x540 --samples 24` while you
tune: about 40 s a panel), `--times FILE` (appends `panel name layer seconds`), `--no-lines` (without the ink).
The look is tuned in the `LOOK` table at the top of the script (saturation, contrast, brush size, line width,
grain, exposure); each panel is one `build_*` function (set, lights, figures, camera).

How a panel is made: the figures are posed in Blender (bone rotations and IK targets for the hands), dressed
(cap and headset are small primitives on the head), and every object belongs to one of three layers. A layer is
rendered with the other layers hidden from the camera but still casting shadows (`bg`), or, for the figures,
with the set held out so that the table cuts them off where it stands in front (`chars`). Freestyle draws the ink
lines of one layer; the compositor turns the render into a drawing: Kuwahara (anisotropic) brush strokes,
saturation pulled back, contrast up, film grain, ink lines over it.

## Render the voices again

```
python -m venv venv && venv/bin/pip install piper-tts==1.8.0
venv/bin/python tools/motion_comic/render_voices.py <folder with the two voices> <wav work folder> assets/audio/voice/briefing
```

Voices: Captain Elian is `en_US-joe-medium` (the unit voice already in the game), Mira is `en_GB-cori-high` (the Veyran
unit voice's female voice); both are in `assets/LICENSES.md`. The script prints each file's length;
the scene's `duration_ms` is that plus about 0.1 s (a test measures the Ogg files).

## Rough edges of the trial (so nobody is surprised)

* **One body.** There is only the one MakeHuman male soldier (building another needs Blender 4.2 with MPFB2 and
  the asset pack, `tools/makehuman/README.md`). Mira is the same body, slightly smaller, with cropped hair and a
  headset made of primitives. A proper female body and faces are the first thing to fix if the style is chosen.
* **Faces and hands are the proxy mesh's** (1,460 triangles, one subdivision), not sculpted. At this size they read as
  figures, not as portraits.
* **The set is simple**: a tent, a table, a radio, a hill with tents. The look comes from light, grade and brush filter.
* **No mouth animation** (still pictures); no handset in Mira's hand on the radio panel.
* **No denoiser** in this Blender build (no OpenImageDenoise): 64 samples and the brush filter hide most noise.
* The panels are 1920 x 1080; the scene's camera may only pan as far as the zoom leaves room (see
  `docs/cutscene-format.md` section 12).

## Render times

Measured on the build container (4 CPU cores, Cycles on the CPU, 64 samples, 1920 x 1080; another agent was compiling
Rust on the same cores for part of the time, so read them as upper bounds), 10-12-2026, one run:

| Panel | bg | chars | fg | together |
|---|---|---|---|---|
| 1 table | 221.8 s | 68.8 s | 65.4 s | 356.0 s |
| 2 radio | 180.0 s | 59.2 s | 29.9 s | 269.1 s |
| 3 junction | 137.4 s | 43.0 s | 36.6 s | 217.0 s |

All nine layers: 842.1 s (14 min). The same panels at 960 x 540 with 24 samples take about 35 to 45 s each (that is
what the tuning runs used). The bg layer is the slow one (the whole set, with the Kuwahara filter on a full opaque picture).
The 9 PNG files together are 13.1 MiB; the 8 voice files 0.20 MiB.
