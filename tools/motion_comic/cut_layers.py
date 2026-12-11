"""Cut a painted panel into the three motion-comic layers (WP12.7-0).

The panels of F1-M01 are Canva AI pictures (Canva generate-image, 10-12-2026, made at the
project owner's request; see assets/LICENSES.md). This script turns one such 1920 x 1080
picture into the layers the scene uses:

  chars  the figures, cut out with rembg (model `isnet-general-use`, alpha matting on);
  bg     the original panel with the figure area inpainted: alpha > 20 as mask, dilated
         25 x 25 px (12 px each way), OpenCV Telea inpaint (radius 12) at half size, scaled
         back, Gaussian blur sigma 6, feathered in with a sigma 4 mask. The patch is crude; it
         stays hidden behind the figures while the figures move <= 10 px against the set;
  fg     no cut: a generated layer, the same for every panel up to its seed: faint warm dust
         tint towards the edges (alpha <= 12) and a soft dark vignette, no hard shapes; stored as RGBA.

Usage:
  python cut_layers.py cut PANEL.png OUT_PREFIX     # writes OUT_PREFIX_chars.png and _bg.png
  python cut_layers.py fg OUT.png SEED              # writes a fg layer

Dependencies (pip): rembg==2.0.91 onnxruntime pillow numpy opencv-python-headless.
The bg is saved with Pillow optimize=True; if it is larger than wanted, run
`pngquant --quality 80-95` over it.
"""
import sys

import numpy as np
from PIL import Image

W, H = 1920, 1080


def cut(src, prefix):
    import cv2
    from rembg import new_session, remove

    im = Image.open(src).convert("RGB")
    chars = remove(im, session=new_session("isnet-general-use"), alpha_matting=True)
    chars.save(f"{prefix}_chars.png", optimize=True)

    img = np.array(im)[:, :, ::-1].copy()
    m = (np.array(chars)[:, :, 3] > 20).astype(np.uint8) * 255
    m = cv2.dilate(m, np.ones((25, 25), np.uint8))
    small = cv2.resize(img, None, fx=0.5, fy=0.5)
    ms = cv2.resize(m, None, fx=0.5, fy=0.5)
    fill = cv2.inpaint(small, ms, 12, cv2.INPAINT_TELEA)
    fill = cv2.resize(fill, (img.shape[1], img.shape[0]))
    fill = cv2.GaussianBlur(fill, (0, 0), 6)
    mf = cv2.GaussianBlur(m, (0, 0), 4)[:, :, None] / 255.0
    out = (img * (1 - mf) + fill * mf).astype(np.uint8)
    Image.fromarray(out[:, :, ::-1]).save(f"{prefix}_bg.png", optimize=True)


def fg(dst, seed):
    # A noise haze was tried (11-12-2026) and showed as grey blotches over the faces in the
    # player, so the layer is only a soft vignette with a faint warm dust tint near the edge;
    # `seed` only shifts the vignette centre by a few pixels so the panels are not identical.
    rng = np.random.default_rng(seed)
    dx, dy = rng.integers(-20, 21, 2)
    # vignette: dark, soft, only towards the corners
    y, x = np.mgrid[0:H, 0:W]
    r = np.sqrt(((x - W / 2 - dx) / (W / 2)) ** 2 + ((y - H / 2 - dy) / (H / 2)) ** 2)
    haze_a = np.clip((r - 0.6) * 30, 0, 12)
    vig_a = np.clip((r - 0.85) / 0.55, 0, 1) ** 1.6 * 255
    a = np.maximum(haze_a, vig_a)
    t = vig_a / np.maximum(a, 1)  # colour: warm dust where haze, black where vignette
    rgb = np.stack([(1 - t) * 200 + t * 8, (1 - t) * 185 + t * 6, (1 - t) * 160 + t * 4], -1)
    rgb = np.round(rgb / 8) * 8  # coarse steps in colour; the alpha carries the softness
    out = np.dstack([rgb, a]).round().astype(np.uint8)
    # whole numbers only, so the smooth ramps compress; saved as 8-bit RGBA (what the game reads)
    Image.fromarray(out, "RGBA").save(dst, optimize=True)


if __name__ == "__main__":
    if sys.argv[1:2] == ["cut"]:
        cut(sys.argv[2], sys.argv[3])
    elif sys.argv[1:2] == ["fg"]:
        fg(sys.argv[2], int(sys.argv[3]))
    else:
        sys.exit(__doc__)
