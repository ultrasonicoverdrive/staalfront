"""Small numpy rasteriser and PNG writer of the vehicle pipeline (WP11.8-0).

Used for three things: the texture atlas (triangles rasterised in UV space), the orthographic
silhouette and preview images (z-buffer), and the PNG files, which are written here (zlib level 9,
fixed filter byte) so the bytes depend on nothing but the pixels.
"""
import struct
import zlib

import numpy as np


def png_bytes(rgba):
    """An 8-bit RGBA PNG of `rgba` (H, W, 4 uint8, top row first). The colour under alpha 0 is kept."""
    rgba = np.ascontiguousarray(rgba, dtype=np.uint8)
    h, w, _ = rgba.shape
    rows = np.zeros((h, w * 4 + 1), np.uint8)
    rows[:, 1:] = rgba.reshape(h, w * 4)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(rows.tobytes(), 9)) + chunk(b"IEND", b"")


def rasterise_uv(tris_px, width, height):
    """Rasterise triangles given in pixel coordinates (m, 3, 2) (pixel centres at +0.5).

    Returns `tri` (H, W) int32, the index of the last triangle covering each pixel or -1, and
    `bary` (H, W, 3) float32, the barycentric weights there. A pixel is covered when its centre
    lies inside the triangle (edges included, with a small tolerance)."""
    tri = np.full((height, width), -1, np.int32)
    bary = np.zeros((height, width, 3), np.float32)
    for i, t in enumerate(tris_px):
        x0 = max(int(np.floor(t[:, 0].min())), 0)
        x1 = min(int(np.ceil(t[:, 0].max())), width - 1)
        y0 = max(int(np.floor(t[:, 1].min())), 0)
        y1 = min(int(np.ceil(t[:, 1].max())), height - 1)
        if x1 < x0 or y1 < y0:
            continue
        xs = np.arange(x0, x1 + 1) + 0.5
        ys = np.arange(y0, y1 + 1) + 0.5
        gx, gy = np.meshgrid(xs, ys)
        (ax, ay), (bx, by), (cx, cy) = t
        den = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy)
        if abs(den) < 1e-12:
            continue
        w0 = ((by - cy) * (gx - cx) + (cx - bx) * (gy - cy)) / den
        w1 = ((cy - ay) * (gx - cx) + (ax - cx) * (gy - cy)) / den
        w2 = 1.0 - w0 - w1
        eps = -1e-4
        inside = (w0 >= eps) & (w1 >= eps) & (w2 >= eps)
        if not inside.any():
            continue
        sl = (slice(y0, y1 + 1), slice(x0, x1 + 1))
        tri[sl][inside] = i
        b = np.stack([w0, w1, w2], axis=-1).astype(np.float32)
        bary[sl][inside] = b[inside]
    return tri, bary


def render_ortho(P, T, shade, view, width, height, scale, centre, background=(0, 0, 0, 0)):
    """An orthographic z-buffer picture of triangles `T` of points `P`.

    `view` is "top" (looking down -Y, +X to the right, +Z down the picture), "side" (looking along
    -Z so the right side of the vehicle faces the camera, +X to the right, +Y up) or "front".
    `shade` is one RGBA colour (m, 4) per triangle. `scale` is pixels per metre, `centre` the world
    point in the middle of the picture."""
    if view == "top":
        sx, sy, depth = P[:, 0], P[:, 2], P[:, 1]  # nearer = higher Y
    elif view == "side":
        sx, sy, depth = P[:, 0], -P[:, 1], P[:, 2]  # camera on +Z, nearer = larger Z
    else:
        sx, sy, depth = P[:, 2], -P[:, 1], P[:, 0]
    cx = {"top": centre[0], "side": centre[0], "front": centre[2]}[view]
    cy = {"top": centre[2], "side": -centre[1], "front": -centre[1]}[view]
    px = (sx - cx) * scale + width / 2
    py = (sy - cy) * scale + height / 2
    img = np.zeros((height, width, 4), np.uint8)
    img[:] = background
    zbuf = np.full((height, width), -1e9, np.float32)
    for i, t in enumerate(T):
        xs, ys, zs = px[t], py[t], depth[t]
        x0, x1 = max(int(np.floor(xs.min())), 0), min(int(np.ceil(xs.max())), width - 1)
        y0, y1 = max(int(np.floor(ys.min())), 0), min(int(np.ceil(ys.max())), height - 1)
        if x1 < x0 or y1 < y0:
            continue
        gx, gy = np.meshgrid(np.arange(x0, x1 + 1) + 0.5, np.arange(y0, y1 + 1) + 0.5)
        den = (ys[1] - ys[2]) * (xs[0] - xs[2]) + (xs[2] - xs[1]) * (ys[0] - ys[2])
        if abs(den) < 1e-12:
            continue
        w0 = ((ys[1] - ys[2]) * (gx - xs[2]) + (xs[2] - xs[1]) * (gy - ys[2])) / den
        w1 = ((ys[2] - ys[0]) * (gx - xs[2]) + (xs[0] - xs[2]) * (gy - ys[2])) / den
        w2 = 1.0 - w0 - w1
        inside = (w0 >= -1e-4) & (w1 >= -1e-4) & (w2 >= -1e-4)
        z = w0 * zs[0] + w1 * zs[1] + w2 * zs[2]
        sl = (slice(y0, y1 + 1), slice(x0, x1 + 1))
        win = inside & (z > zbuf[sl])
        if not win.any():
            continue
        zbuf[sl][win] = z[win]
        img[sl][win] = shade[i]
    return img


def box_downscale(img, factor):
    """Average `factor` x `factor` blocks (img H, W, C float or uint8); H and W must divide."""
    h, w, c = img.shape
    a = img.astype(np.float64).reshape(h // factor, factor, w // factor, factor, c)
    return a.mean(axis=(1, 3))
