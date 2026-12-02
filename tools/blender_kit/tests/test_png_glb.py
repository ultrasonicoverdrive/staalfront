"""Tests of the kit's PNG writer and GLB packer (WP11.8a). Needs numpy (Blender brings its own).

    python -I -m unittest discover -s tools/blender_kit/tests
"""
import json
import os
import struct
import sys
import tempfile
import unittest
import zlib

import numpy as np

KIT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path.insert(0, KIT)

import bk_glb  # noqa: E402
import bk_png  # noqa: E402


def reference_png(px):
    """The PNG the three tools wrote before the kit, written the plain way: no numpy, rows joined."""
    h, w, c = px.shape
    rows = b"".join(b"\x00" + px[y].tobytes() for y in range(h))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 2 if c == 3 else 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def decode(png):
    """(width, height, channels, pixels) of a PNG written with filter 0 only."""
    assert png[:8] == b"\x89PNG\r\n\x1a\n"
    pos, idat, ihdr = 8, b"", None
    while pos < len(png):
        n, kind = struct.unpack(">I4s", png[pos:pos + 8])
        data = png[pos + 8:pos + 8 + n]
        crc = struct.unpack(">I", png[pos + 8 + n:pos + 12 + n])[0]
        assert crc == zlib.crc32(kind + data), kind
        if kind == b"IHDR":
            ihdr = struct.unpack(">IIBBBBB", data)
        elif kind == b"IDAT":
            idat += data
        pos += 12 + n
    w, h, depth, ctype, _, _, _ = ihdr
    assert depth == 8
    c = {2: 3, 6: 4}[ctype]
    raw = np.frombuffer(zlib.decompress(idat), np.uint8).reshape(h, w * c + 1)
    assert not raw[:, 0].any(), "every row must use filter 0"
    return w, h, c, raw[:, 1:].reshape(h, w, c)


class Png(unittest.TestCase):
    def test_rgb_and_rgba_are_the_bytes_the_old_writers_made(self):
        rng = np.random.RandomState(7)
        for c in (3, 4):
            px = rng.randint(0, 256, (13, 17, c)).astype(np.uint8)
            self.assertEqual(bk_png.png_bytes(px), reference_png(px), c)

    def test_the_pixels_come_back_and_the_colour_under_alpha_zero_is_kept(self):
        px = np.zeros((4, 5, 4), np.uint8)
        px[..., :3] = (200, 100, 50)
        px[1, 2, 3] = 0  # a team texel: alpha 0 over a colour
        px[..., 3] = np.where(np.arange(5) == 2, 0, 255)
        w, h, c, back = decode(bk_png.png_bytes(px))
        self.assertEqual((w, h, c), (5, 4, 4))
        self.assertTrue((back == px).all())
        self.assertTrue((back[:, 2, :3] == (200, 100, 50)).all(), "colour under alpha 0 was cleared")

    def test_the_header_says_the_colour_type(self):
        self.assertEqual(bk_png.png_bytes(np.zeros((2, 2, 3), np.uint8))[25], 2)
        self.assertEqual(bk_png.png_bytes(np.zeros((2, 2, 4), np.uint8))[25], 6)

    def test_other_channel_counts_are_refused(self):
        with self.assertRaises(ValueError):
            bk_png.png_bytes(np.zeros((2, 2, 2), np.uint8))

    def test_the_same_pixels_give_the_same_bytes(self):
        px = np.arange(48, dtype=np.uint8).reshape(4, 4, 3)
        self.assertEqual(bk_png.png_bytes(px), bk_png.png_bytes(px.copy()))


class Glb(unittest.TestCase):
    def test_pack_glb_lays_out_a_valid_container_and_read_glb_reads_it_back(self):
        blob = bk_glb.Blob()
        pos = np.array([[0, 0, 0], [1, 0, 0], [0, 1, 0]], "<f4")
        a = blob.accessor(pos, bk_glb.FLOAT, "VEC3", 34962, with_bounds=True)
        idx = blob.accessor(np.array([0, 1, 2], "<u2").reshape(-1, 1), bk_glb.USHORT, "SCALAR", 34963)
        gltf = {"asset": {"version": "2.0"}, "accessors": blob.accessors, "bufferViews": blob.views,
                "buffers": [{"byteLength": len(bk_glb.pad4(bytes(blob.data)))}]}
        out = bk_glb.pack_glb(gltf, blob)
        magic, version, total = struct.unpack("<4sII", out[:12])
        self.assertEqual((magic, version, total), (b"glTF", 2, len(out)))
        self.assertEqual(len(out) % 4, 0)
        self.assertEqual(out[16:20], b"JSON")
        jl = struct.unpack("<I", out[12:16])[0]
        self.assertEqual(out[20 + jl + 4:20 + jl + 8], b"BIN\x00")
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "t.glb")
            open(path, "wb").write(out)
            j, binary = bk_glb.read_glb(path)
            self.assertEqual(j["asset"], {"version": "2.0"})
            self.assertTrue((bk_glb.accessor_array(j, binary, a) == pos).all())
            self.assertEqual(bk_glb.accessor_array(j, binary, idx).reshape(-1).tolist(), [0, 1, 2])
        self.assertEqual(blob.accessors[a]["min"], [0.0, 0.0, 0.0])
        self.assertEqual(blob.accessors[a]["max"], [1.0, 1.0, 0.0])

    def test_dedupe_merges_equal_corners_and_keeps_first_seen_order(self):
        pos = np.array([[0, 0, 0], [1, 0, 0], [0, 0, 0], [0, 1, 0]], float)
        nrm = np.tile([0.0, 0.0, 1.0], (4, 1))
        uv = np.zeros((4, 2))
        p, n, u, idx = bk_glb.dedupe(pos, nrm, uv)
        self.assertEqual(len(p), 3)
        self.assertEqual(idx.tolist(), [0, 1, 0, 2])
        self.assertEqual(p[2].tolist(), [0, 1, 0])

    def test_the_container_is_deterministic(self):
        blob = bk_glb.Blob()
        blob.accessor(np.arange(6, dtype="<f4").reshape(2, 3), bk_glb.FLOAT, "VEC3", 34962)
        gltf = {"asset": {"version": "2.0"}, "bufferViews": blob.views, "accessors": blob.accessors,
                "buffers": [{"byteLength": 24}]}
        self.assertEqual(bk_glb.pack_glb(json.loads(json.dumps(gltf)), blob), bk_glb.pack_glb(gltf, blob))


if __name__ == "__main__":
    unittest.main()
