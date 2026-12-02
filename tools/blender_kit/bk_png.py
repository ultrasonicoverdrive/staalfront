"""PNG writer of the Blender kit (WP11.8a): one function for every tool.

The bytes depend on nothing but the pixels: filter type 0 on every row, zlib level 9, no ancillary
chunks, and the colour under alpha 0 is kept exactly (an image library may clear it). Before the kit
each of `tools/vehicles`, `tools/makehuman` and `tools/terrain` had its own copy of this; the three
copies wrote the same bytes for the same pixels, and the committed files are pinned by hash tests.
"""
import struct
import zlib

import numpy as np


def png_bytes(px):
    """An 8-bit PNG of `px` (H, W, 3) as RGB or (H, W, 4) as RGBA, uint8, top row first."""
    px = np.ascontiguousarray(px, dtype=np.uint8)
    h, w, c = px.shape
    if c not in (3, 4):
        raise ValueError(f"png_bytes wants 3 or 4 channels, got {c}")
    rows = np.zeros((h, w * c + 1), np.uint8)
    rows[:, 1:] = px.reshape(h, w * c)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 2 if c == 3 else 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(rows.tobytes(), 9)) + chunk(b"IEND", b"")
