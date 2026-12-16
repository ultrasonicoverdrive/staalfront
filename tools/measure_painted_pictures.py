"""WP11.12a: the look numbers of the three-tank comparison pictures.

    SF_SAVE_BACKGROUND=1 SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test painted_tank_pictures -- --ignored
    python tools/measure_painted_pictures.py <dir>

Over the pixels a tank covers (told from the empty scene `bg_*.png`; the soft ground shadow, which is the
background times a factor, is not the tank) and that are not team colour (clearly more blue than red and
green), it prints the mean sRGB, the mean value (largest channel) and the mean saturation (HSV, per mille)
for set v5, the Blender tank and the Rust tank, and for the team colour: the share of pixels with
blueness (blue minus the mean of red and green) above 15 and 40, the 95th percentile of the blueness and the
sRGB distance between the mean team pixel and the mean base pixel (the stripe contrast).
Needs Pillow and numpy. Not part of the build; the numbers in `docs/pipeline/rust_painter.md` come from it.
"""
import sys

import numpy as np
from PIL import Image


def measure(tile, bg, name):
    p = tile.astype(float)
    b = bg.astype(float)
    k = (p.sum(2) / b.sum(2))[..., None]
    shadow = np.abs(p - b * k).max(2) < 10
    tank = (np.abs(p - b).sum(2) >= 30) & ~shadow
    r, g, bl = p[..., 0], p[..., 1], p[..., 2]
    team = tank & (bl >= r + 70) & (bl >= g + 40)
    base = tank & ~team
    px = p[base]
    hi, lo = px.max(1), px.min(1)
    sat = np.where(hi > 0, (hi - lo) / np.maximum(hi, 1), 0)
    tm = p[team].mean(0) if team.any() else np.zeros(3)
    blue = (bl - (r + g) / 2)[tank]
    print(
        f"{name}: base px {base.sum()}, mean sRGB {tuple(int(v) for v in px.mean(0))}, "
        f"value {hi.mean():.0f}/255, saturation {sat.mean() * 1000:.0f}, "
        f"team px {team.sum()} ({team.sum() * 1000 / max(tank.sum(), 1):.0f} per mille), "
        f"stripe contrast {np.linalg.norm(tm - px.mean(0)):.0f}, blueness>15 {100 * (blue > 15).mean():.1f}%, "
        f">40 {100 * (blue > 40).mean():.1f}%, p95 {np.percentile(blue, 95):.0f}"
    )


d = sys.argv[1]
for f, bgf, scale, label in (
    ("compare_three_quarter.png", "bg_big.png", 1, "3/4 "),
    ("compare_top.png", "bg_top.png", 1, "top "),
    ("compare_game_size.png", "bg_small.png", 5, "game"),
):
    a = np.array(Image.open(f"{d}/{f}").convert("RGB"))
    bg = np.array(Image.open(f"{d}/{bgf}").convert("RGB"))
    if scale > 1:
        bg = np.kron(bg, np.ones((scale, scale, 1), dtype=bg.dtype))
    w = a.shape[1] // 3
    for k, name in enumerate(["v5", "Blender", "Rust"]):
        measure(a[:, k * w:(k + 1) * w], bg, f"{label} {name}")
