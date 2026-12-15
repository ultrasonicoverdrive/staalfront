"""Cut a painted panel into the three motion-comic layers (WP12.7-0).

The panels of F1-M01 are Canva AI pictures (Canva generate-image, 10-12-2026, made at the
project owner's request; see assets/LICENSES.md). The unmodified originals are in
assets/source/motion_comic/f1_m01/. This script turns one 1920 x 1080 original into the layers
the scene uses:

  chars  the figures: rembg (model `isnet-general-use`, alpha matting on); then the RGB of fully
         clear pixels set to 0, pngquant (settings per panel in CHARS_PNGQUANT), and back to
         8-bit RGBA with Pillow optimize=True.
  bg     8-bit RGB. The fill comes from OpenCV Telea inpaint (radius 12, at half size, then
         Gaussian blur sigma 6) over the figure area (rembg alpha > 20) dilated 25 x 25 px. That
         fill is blended in ONLY inside the figure: alpha > 20 dilated 5 x 5 px (2 px each way),
         feathered with sigma 1, so the blend reaches about 5 px past the figure. Further out the
         set equals the original up to the colour quantisation below (a test checks this). The
         fill is crude: it shows as soon as a figure moves more than about 2 px against the set,
         and from then on its edge shows as a soft halo. Then pngquant (BG_PNGQUANT, 256 colours
         at most, light dithering) and back to 8-bit RGB: this is what brings a briefing under
         the 6 MiB budget (decision 12-12-2026).
  fg     generated, no cut: a soft dark vignette, one colour, alpha a smooth function of the
         distance from the centre; `seed` only shifts that centre by up to 20 px.

Usage:
  python cut_layers.py cut ORIGINAL.png OUT_PREFIX [--rembg-out FILE]
      writes OUT_PREFIX_chars.png and OUT_PREFIX_bg.png. With --rembg-out an existing rembg
      result is used instead of running rembg (rembg is the only step that needs a model).
  python cut_layers.py fg OUT.png SEED
  python cut_layers.py shrink SET.png OUT.png
      quantises an existing set (BG_PNGQUANT, then the BG_KEEP boxes of its panel); this is how the three F1-M01 sets got under
      the budget (the set before it is in git at f1ecadc).
  python cut_layers.py plain FIGURES.png PLATE.png OUT_PREFIX
      the pipeline for NEW briefings (tools/motion_comic/README.md): the figures were generated
      on a plain grey background and the set as a second picture without figures; writes
      OUT_PREFIX_chars.png and OUT_PREFIX_bg.png. No rembg, no inpainting.

Dependencies (pip): rembg==2.0.91 onnxruntime pillow numpy opencv-python-headless;
pngquant 3.0.3 on PATH (pip install pngquant-cli gives it).

Reproducibility: from the rembg results of 10-12-2026 (not in the repo, about 1 MB each) this
gives the shipped chars and bg byte for byte with the versions above. rembg itself was not rerun
for this check; a newer rembg or onnxruntime can give a slightly different alpha.
"""
import os
import subprocess
import sys
import tempfile

import numpy as np
from PIL import Image

W, H = 1920, 1080

# The sets are quantised too (the budget of 6 MiB per briefing, decision 12-12-2026): fewer
# colours than the film grain asks for, and only a light dither, which is what measured best for
# bytes and for error (README, "Image budget"). The engine reads 8-bit RGB/RGBA, so the result
# is saved as RGB again, never as a palette PNG.
BG_PNGQUANT = ["--quality", "70-90", "--floyd=0.3", "256"]

# Per panel (by the output file name): the places where one 256-colour palette for the whole set
# visibly fails at 1:1 (review of #206): the glowing core of the p1 lamp posterises into a flat
# disc, the p2 hand on the map gets blue dither dots. Inside these boxes (x0, y0, x1, y1) the set
# keeps the unquantised pixels, blended in over a soft edge (BG_KEEP_SIGMA) so no seam shows.
# Cost: about 37 kB for p1 and 15 kB for p2 (README, "Image budget").
BG_KEEP = {
    "p1_table": [(1560, 60, 1800, 260)],
    "p2_radio": [(1130, 450, 1280, 550)],
}
BG_KEEP_SIGMA = 4

# Alpha ramp of the plain-background cutout: the distance (largest channel difference) to the
# background grey; at or below LO fully clear, at or above HI fully solid, linear between.
PLAIN_LO, PLAIN_HI = 12, 40

# pngquant arguments per panel (by the output file name); p2 needs 128 colours to stay under
# the size of the file it replaced.
CHARS_PNGQUANT = {
    "p1_table": ["--quality", "80-95"],
    "p2_radio": ["128"],
    "p3_junction": ["--quality", "80-95"],
}


def rembg_cut(src):
    from rembg import new_session, remove

    im = Image.open(src).convert("RGB")
    return remove(im, session=new_session("isnet-general-use"), alpha_matting=True)


def quantise(img, dst, args, mode, fallback=False):
    """pngquant `img` (a PIL image) with `args`, then save as 8-bit `mode` ("RGB" or "RGBA")."""
    with tempfile.TemporaryDirectory() as tmp:
        clean = os.path.join(tmp, "clean.png")
        quant = os.path.join(tmp, "quant.png")
        img.save(clean, optimize=True)
        run = subprocess.run(["pngquant", *args, "--force", "--output", quant, clean])
        if fallback and run.returncode == 99:  # sets only: the quality floor could not be met: keep the picture, say so
            print(f"warning: {dst}: pngquant could not reach the quality floor of {args}; using 256 colours", file=sys.stderr)
            run = subprocess.run(["pngquant", "256", "--force", "--output", quant, clean])
        run.check_returncode()
        Image.open(quant).convert(mode).save(dst, optimize=True)


def keep_boxes(src, dst):
    """Blend the unquantised `src` (PIL RGB) back into the saved set `dst` inside BG_KEEP."""
    from PIL import ImageDraw, ImageFilter

    boxes = BG_KEEP.get(os.path.basename(dst).removesuffix("_bg.png"), [])
    if not boxes:
        return
    mask = Image.new("L", src.size, 0)
    for x0, y0, x1, y1 in boxes:
        ImageDraw.Draw(mask).rectangle((x0, y0, x1 - 1, y1 - 1), fill=255)
    mask = mask.filter(ImageFilter.GaussianBlur(BG_KEEP_SIGMA))
    Image.composite(src, Image.open(dst).convert("RGB"), mask).save(dst, optimize=True)


def quantise_bg(img, dst):
    """A set: pngquant (BG_PNGQUANT, sets-only fallback), then the BG_KEEP boxes."""
    quantise(img, dst, BG_PNGQUANT, "RGB", fallback=True)
    keep_boxes(img, dst)


def chars_file(raw, dst, args):
    a = np.array(raw.convert("RGBA"))
    a[a[:, :, 3] == 0, :3] = 0
    quantise(Image.fromarray(a), dst, args, "RGBA")


def bg_file(src, raw, dst):
    import cv2

    img = np.array(Image.open(src).convert("RGB"))[:, :, ::-1].copy()
    fig = (np.array(raw.convert("RGBA"))[:, :, 3] > 20).astype(np.uint8) * 255
    big = cv2.dilate(fig, np.ones((25, 25), np.uint8))
    small = cv2.resize(img, None, fx=0.5, fy=0.5)
    ms = cv2.resize(big, None, fx=0.5, fy=0.5)
    fill = cv2.inpaint(small, ms, 12, cv2.INPAINT_TELEA)
    fill = cv2.resize(fill, (img.shape[1], img.shape[0]))
    fill = cv2.GaussianBlur(fill, (0, 0), 6)
    near = cv2.dilate(fig, np.ones((5, 5), np.uint8))
    mf = cv2.GaussianBlur(near, (0, 0), 1)[:, :, None] / 255.0
    out = np.rint(img * (1 - mf) + fill * mf).astype(np.uint8)
    out[mf[:, :, 0] == 0] = img[mf[:, :, 0] == 0]
    quantise_bg(Image.fromarray(out[:, :, ::-1]), dst)


def shrink(src, dst):
    quantise_bg(Image.open(src).convert("RGB"), dst)


def plain(figures, plate, prefix):
    """Figures on a plain grey background to `chars`, the figure-free plate to `bg`."""
    for pic in (figures, plate):
        w, h = Image.open(pic).size
        if w * 9 != h * 16:
            print(f"warning: {pic} is {w} x {h}, not 16:9; it is stretched to {W} x {H}", file=sys.stderr)
    im = np.array(Image.open(figures).convert("RGB").resize((W, H), Image.LANCZOS)).astype(np.float64)
    border = np.concatenate([im[0], im[-1], im[:, 0], im[:, -1]])
    grey = np.median(border, axis=0)  # the background colour: the median of the frame's edge
    d = np.abs(im - grey).max(axis=2)
    alpha = np.clip((d - PLAIN_LO) / (PLAIN_HI - PLAIN_LO), 0, 1)
    a = alpha[:, :, None]
    # take the grey out of the soft edge: c = (p - (1 - a) * grey) / a
    rgb = np.where(a > 0, (im - (1 - a) * grey) / np.maximum(a, 1e-3), 0)
    out = np.zeros((H, W, 4), np.uint8)
    out[:, :, :3] = np.clip(np.rint(rgb), 0, 255).astype(np.uint8)
    out[:, :, 3] = np.rint(alpha * 255).astype(np.uint8)
    out[out[:, :, 3] == 0, :3] = 0
    quantise(Image.fromarray(out, "RGBA"), f"{prefix}_chars.png", ["--quality", "80-95"], "RGBA")
    quantise(Image.open(plate).convert("RGB").resize((W, H), Image.LANCZOS), f"{prefix}_bg.png", BG_PNGQUANT, "RGB", fallback=True)


def cut(src, prefix, rembg_out=None):
    raw = Image.open(rembg_out) if rembg_out else rembg_cut(src)
    panel = os.path.basename(prefix)
    chars_file(raw, f"{prefix}_chars.png", CHARS_PNGQUANT[panel])
    bg_file(src, raw, f"{prefix}_bg.png")


def fg(dst, seed):
    rng = np.random.default_rng(seed)
    dx, dy = rng.integers(-20, 21, 2)
    y, x = np.mgrid[0:H, 0:W]
    r = np.sqrt(((x - W / 2 - dx) / (W / 2)) ** 2 + ((y - H / 2 - dy) / (H / 2)) ** 2)
    # smoothstep from r = 0.7 to r = 1.45: no step anywhere
    t = np.clip((r - 0.7) / 0.75, 0, 1)
    a = (t * t * (3 - 2 * t)) * 235
    out = np.zeros((H, W, 4), np.uint8)
    out[:, :, :3] = (8, 6, 4)
    out[:, :, 3] = np.rint(a).astype(np.uint8)
    Image.fromarray(out, "RGBA").save(dst, optimize=True)


if __name__ == "__main__":
    args = sys.argv[1:]
    if args[:1] == ["cut"] and len(args) in (3, 5):
        cut(args[1], args[2], args[4] if len(args) == 5 and args[3] == "--rembg-out" else None)
    elif args[:1] == ["shrink"] and len(args) == 3:
        shrink(args[1], args[2])
    elif args[:1] == ["plain"] and len(args) == 4:
        plain(args[1], args[2], args[3])
    elif args[:1] == ["fg"] and len(args) == 3:
        fg(args[1], int(args[2]))
    else:
        sys.exit(__doc__)
