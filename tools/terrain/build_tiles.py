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
import sys

import bpy
import numpy as np

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "blender_kit"))

from bk_png import png_bytes  # noqa: E402  (the kit's PNG writer, WP11.8a)
import bk_register  # noqa: E402  (the input hashes, WP11.8a register)

# name -> source (the register ids are ph_<src>_diff_2k and ph_<src>_disp_2k in
# tools/blender_kit/textures.json, which holds their SHA-256) and the look values.
# `contrast` scales the deviation from the mean (the photo is busier than the muted 11.6e look);
# `relief` is the strength of the baked light-and-shade from the height map.
TILES = {
    "grass": {
        "src": "grass_ground",
        "contrast": 0.75,
        "relief": 0.45,
    },
    "road": {
        "src": "gravel_road",
        "contrast": 0.75,
        "relief": 0.45,
    },
}
TILES["rock"] = {
    "src": "rock_boulder_cracked",
    "contrast": 0.75,
    "relief": 0.45,
}
TILES["bridge"] = {
    "src": "wood_floor_deck",
    "mono": True,
    "contrast": 0.75,
    "relief": 0.45,
}
# Ore (WP11.10a): four tiles, one per fill level of terrain_look.ron `resource`, from one ground
# (stones in red soil). The stones that stand highest in the height map turn copper-coloured; the area
# they cover grows with the level's flecks_percent (a superset from level to level, so the field only
# gains ore), up to ORE_MAX_FLECK_AREA of the tile at 100. Each tile's mean is graded onto the
# minimap colour of its level.
ORE_SRC = {
    "src": "red_laterite_soil_stones",
    "contrast": 0.75,
    "relief": 0.45,
}
ORE_LEVELS = 4
for _n in range(ORE_LEVELS):
    TILES["ore_%d" % _n] = dict(ORE_SRC, ore_level=_n)
ORE_MAX_FLECK_AREA = 0.15
# Width of the soft edge of a fleck, as a share of the height range.
ORE_FLECK_EDGE = 0.04
# Direction of the baked light in tile space (x right, y up the image, z out of it), normalised below.
BAKE_LIGHT = (-0.45, 0.55, 0.70)
# How many height units one pixel step is worth in the normal: sets how steep the relief looks.
HEIGHT_SCALE = 6.0
# The edge check: the seam may differ from its neighbour rows by at most this factor.
SEAM_RATIO = 1.5

REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))


def load(register, entry_id, src):
    """Reads the register's input `entry_id` below `src`, after checking its SHA-256."""
    try:
        path = bk_register.resolve(register, entry_id, src, tool="terrain")
    except bk_register.RegisterError as e:
        sys.exit("input: %s" % e)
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
    """The colour a photo tile is graded onto: the look's `minimap` override when it names one (join J3c: the
    bridge's 3D `color` was lifted to (88, 40, 30), the photo deck stays graded onto (70, 34, 26)), else `color`."""
    text = open(os.path.join(REPO, "assets", "config", "terrain_look.ron")).read()
    start = re.search(r'terrain:\s*"%s",' % name, text).end()
    block = text[start:].split("terrain:")[0]
    mm = re.search(r'minimap:\s*\((\d+),\s*(\d+),\s*(\d+)\)', block)
    m = mm or re.search(r'color:\s*\((\d+),\s*(\d+),\s*(\d+)\)', block)
    return np.array([int(v) for v in m.groups()], dtype=np.float64)


def ore_look():
    """(levels, fleck colour) of the `resource` block of terrain_look.ron: [(flecks_percent, minimap rgb)]."""
    text = open(os.path.join(REPO, "assets", "config", "terrain_look.ron")).read()
    block = text[text.index("resource:"):text.index("looks:")]
    levels = [(int(f), np.array([int(a), int(b), int(c)], dtype=np.float64)) for f, a, b, c in re.findall(
        r"flecks_percent:\s*(\d+),\s*minimap:\s*\((\d+),\s*(\d+),\s*(\d+)\)", block)]
    m = re.search(r'terrain:\s*"ore",.*?Flecks\(color:\s*\((\d+),\s*(\d+),\s*(\d+)\)', text, re.S)
    return levels, np.array([int(v) for v in m.groups()], dtype=np.float64)


def fleck_mask(height, area):
    """Soft mask of the highest `area` share of the height map (no randomness)."""
    if area <= 0.0:
        return np.zeros_like(height)
    thr = np.quantile(height, 1.0 - area)
    width = ORE_FLECK_EDGE * (height.max() - height.min())
    return np.clip((height - thr) / width + 0.5, 0.0, 1.0)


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


def main():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    opts = {"--size": "1024"}
    for i in range(0, len(argv), 2):
        opts[argv[i]] = argv[i + 1]
    src, out, size = opts["--src"], opts["--out"], int(opts["--size"])
    os.makedirs(out, exist_ok=True)
    register = bk_register.load_register()
    cache = {}
    for name, t in TILES.items():
        if t["src"] not in cache:
            diff = load(register, "ph_%s_diff_2k" % t["src"], src)
            disp = load(register, "ph_%s_disp_2k" % t["src"], src)[..., :1]
            cache[t["src"]] = (box_down(srgb_to_lin(diff), size), box_down(disp / 255.0, size)[..., 0])
        lin, height = cache[t["src"]]
        if "ore_level" in t:
            levels, fleck = ore_look()
            pct, target = levels[t["ore_level"]]
            m = fleck_mask(height, ORE_MAX_FLECK_AREA * pct / 100.0)[..., None]
            lum = (lin * np.array([0.2126, 0.7152, 0.0722])).sum(axis=2, keepdims=True)
            shade = np.sqrt(lum / lum.mean())
            lin = lin * (1.0 - m) + srgb_to_lin(fleck) * shade * m
        else:
            target = look_color(name)
        if t.get("mono"):
            # Luminance only: the grading then gives the whole tile the hue of its type (the varnished
            # deck's blue-ish gaps turned purple under a per-channel gain otherwise).
            lin = np.repeat((lin * np.array([0.2126, 0.7152, 0.0722])).sum(axis=2, keepdims=True), 3, axis=2)
        lin = lin * relief_shade(height, t["relief"])[..., None]
        px = np.rint(grade(lin_to_srgb(lin), target, t["contrast"])).astype(np.uint8)
        seams = seam_check(px)
        for axis, (seam, adj) in seams.items():
            if seam > SEAM_RATIO * adj:
                sys.exit("%s: edge %s does not tile: seam %.2f, neighbour rows %.2f" % (name, axis, seam, adj))
        data = png_bytes(px)
        path = os.path.join(out, name + ".png")
        with open(path, "wb") as f:
            f.write(data)
        mean = px.reshape(-1, 3).mean(axis=0)
        print("%s: %dx%d mean (%.1f, %.1f, %.1f) target %s seam/adjacent x %.2f/%.2f y %.2f/%.2f sha256 %s"
              % (name, size, size, *mean, target.astype(int).tolist(), *seams["x"], *seams["y"],
                 hashlib.sha256(data).hexdigest()))


main()
