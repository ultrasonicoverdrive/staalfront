"""Builds the photo terrain tiles of WP11.10-0 (grass, road) from CC0 sources, headless.

    blender -b --factory-startup -P tools/terrain/build_tiles.py -- --src DIR --out DIR [--size 1024]

Blender is only the image reader here (its own PNG decoder, colour management off); every pixel
is computed with numpy in float64 and the PNG is written by this script with fixed settings, so
the bytes do not depend on an image library. See tools/terrain/README.md for the inputs and the
pins, docs/pipeline/terrain.md for the findings.

Per tile: check the input hash; downscale the 2048 source to `--size` (box filter, linear light);
bake relief shading from the height map into the colour (computed here, no renderer); pull the
contrast down; grade the mean (sRGB bytes) onto the colour of the type in assets/config/terrain_look.ron;
check that the edges tile; write the PNG.
"""

import hashlib
import os
import re
import struct
import sys
import zlib

import bpy
import numpy as np

# name -> source folder, file stem, SHA-256 of the diffuse and height PNG, and the look values.
# `contrast` scales the deviation from the mean (the photo is busier than the muted 11.6e look);
# `relief` is the strength of the baked light-and-shade from the height map.
TILES = {
    "grass": {
        "src": "grass_ground",
        "diff_sha": "711341bcef8c1e7317a70e6bb39e1e63878e3946e26c93b78e3835f26bd26620",
        "disp_sha": "536f0c619ba74e3b29c9d38b7e9dcdcc2d8f597acb6cf297a6c752ec9e90e082",
        "contrast": 0.75,
        "relief": 0.45,
    },
    "road": {
        "src": "gravel_road",
        "diff_sha": "a726578e0e085302b4a80c0e273f48d3b6cb0019fef95e4b7532293ee9ed7471",
        "disp_sha": "5dec89f740f9bb15e88f081aa33a21782bc5baf50abfe7036017574e2d49017a",
        "contrast": 0.75,
        "relief": 0.45,
    },
}
# Direction of the baked light in tile space (x right, y up the image, z out of it), normalised below.
BAKE_LIGHT = (-0.45, 0.55, 0.70)
# How many height units one pixel step is worth in the normal: sets how steep the relief looks.
HEIGHT_SCALE = 6.0
# The edge check: the seam may differ from its neighbour rows by at most this factor.
SEAM_RATIO = 1.5

REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def load(path, expect_sha):
    got = sha256(path)
    if got != expect_sha:
        sys.exit("input %s: sha256 %s, expected %s" % (path, got, expect_sha))
    im = bpy.data.images.load(path)
    im.colorspace_settings.name = "Non-Color"  # raw 8-bit values, no transfer function
    w, h, c = im.size[0], im.size[1], im.channels
    a = np.array(im.pixels[:], dtype=np.float32).reshape(h, w, c)
    bpy.data.images.remove(im)
    # Blender stores rows bottom first; flip so row 0 is the top, as in the file.
    return np.rint(a[::-1] * 255.0).astype(np.float64)[..., :3]


def srgb_to_lin(x):
    x = x / 255.0
    return np.where(x <= 0.04045, x / 12.92, ((x + 0.055) / 1.055) ** 2.4)


def lin_to_srgb(y):
    y = np.clip(y, 0.0, 1.0)
    return 255.0 * np.where(y <= 0.0031308, y * 12.92, 1.055 * y ** (1 / 2.4) - 0.055)


def box_down(a, n):
    f = a.shape[0] // n
    assert f * n == a.shape[0] and a.shape[0] == a.shape[1]
    return a.reshape(n, f, n, f, -1).mean(axis=(1, 3))


def relief_shade(height, amount):
    """Light and shade from the height map, wrapped so the tile keeps tiling. 1.0 = flat."""
    dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * 0.5
    dy = (np.roll(height, 1, axis=0) - np.roll(height, -1, axis=0)) * 0.5  # y up the image
    nx, ny, nz = -dx * HEIGHT_SCALE, -dy * HEIGHT_SCALE, np.ones_like(dx)
    inv = 1.0 / np.sqrt(nx * nx + ny * ny + nz * nz)
    lx, ly, lz = BAKE_LIGHT
    ln = (lx * lx + ly * ly + lz * lz) ** 0.5
    lit = (nx * lx + ny * ly + nz * lz) * inv / ln
    flat = lz / ln
    return 1.0 + amount * (lit / flat - 1.0)


def look_color(name):
    text = open(os.path.join(REPO, "assets", "config", "terrain_look.ron")).read()
    m = re.search(r'terrain:\s*"%s",\s*color:\s*\((\d+),\s*(\d+),\s*(\d+)\)' % name, text)
    return np.array([int(v) for v in m.groups()], dtype=np.float64)


def grade(x, target, contrast):
    """Contrast about the mean, then per-channel gain until the mean is the target (clipped data)."""
    m = x.reshape(-1, 3).mean(axis=0)
    x = m + (x - m) * contrast
    for _ in range(40):
        cur = np.clip(x, 0, 255).reshape(-1, 3).mean(axis=0)
        if np.abs(cur - target).max() < 0.05:
            break
        x = x * (target / cur)
    return np.clip(x, 0, 255)


def seam_check(px):
    a = px.astype(np.float64)
    out = {}
    for axis, label in ((1, "x"), (0, "y")):
        first, last, second = (np.take(a, i, axis=axis) for i in (0, -1, 1))
        out[label] = (np.abs(first - last).mean(), np.abs(first - second).mean())
    return out


def png_rgb(px):
    h, w, _ = px.shape
    rows = b"".join(b"\x00" + px[y].tobytes() for y in range(h))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def main():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    opts = {"--size": "1024"}
    for i in range(0, len(argv), 2):
        opts[argv[i]] = argv[i + 1]
    src, out, size = opts["--src"], opts["--out"], int(opts["--size"])
    os.makedirs(out, exist_ok=True)
    for name, t in TILES.items():
        base = os.path.join(src, t["src"], t["src"])
        diff = load(base + "_diff_2k.png", t["diff_sha"])
        disp = load(base + "_disp_2k.png", t["disp_sha"])[..., :1]
        lin = box_down(srgb_to_lin(diff), size)
        height = box_down(disp / 255.0, size)[..., 0]
        lin = lin * relief_shade(height, t["relief"])[..., None]
        target = look_color(name)
        px = np.rint(grade(lin_to_srgb(lin), target, t["contrast"])).astype(np.uint8)
        seams = seam_check(px)
        for axis, (seam, adj) in seams.items():
            if seam > SEAM_RATIO * adj:
                sys.exit("%s: edge %s does not tile: seam %.2f, neighbour rows %.2f" % (name, axis, seam, adj))
        data = png_rgb(px)
        path = os.path.join(out, name + ".png")
        with open(path, "wb") as f:
            f.write(data)
        mean = px.reshape(-1, 3).mean(axis=0)
        print("%s: %dx%d mean (%.1f, %.1f, %.1f) target %s seam/adjacent x %.2f/%.2f y %.2f/%.2f sha256 %s"
              % (name, size, size, *mean, target.astype(int).tolist(), *seams["x"], *seams["y"],
                 hashlib.sha256(data).hexdigest()))


main()
