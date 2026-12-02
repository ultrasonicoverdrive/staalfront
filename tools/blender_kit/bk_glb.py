"""GLB building blocks of the Blender kit (WP11.8a, from the writer of WP11.8-0): a deterministic
buffer builder, vertex de-duplication, the file packer and a small reader.

The engine and `sf_asset_check` want one scene with roots `<id>_LOD0..2` (docs/conventions.md). The
files are written here, not by Blender's exporter, so every byte is under the script's control: the
JSON is written in a fixed key order, the buffer in a fixed block order, and nothing carries a
timestamp or a UUID. The node tree of one model kind (a vehicle's `hull` -> `turret` -> `barrel`)
is built by that tool (`tools/vehicles/vk_glb.py`); `pack_glb` finishes any of them.
"""
import json
import struct

import numpy as np


def pad4(b, fill=b"\x00"):
    return b + fill * (-len(b) % 4)


def dedupe(pos, nrm, uv):
    """Merge corner vertices with identical position, normal and uv (deterministic: np.unique sorts)."""
    key = np.hstack([pos, nrm, uv]).astype("<f4")
    uniq, first, inv = np.unique(key, axis=0, return_index=True, return_inverse=True)
    order = np.argsort(first, kind="stable")  # keep first-seen order, not the sort order
    rank = np.empty_like(order)
    rank[order] = np.arange(len(order))
    return pos[first[order]], nrm[first[order]], uv[first[order]], rank[inv.reshape(-1)]


class Blob:
    def __init__(self):
        self.data = bytearray()
        self.views = []
        self.accessors = []

    def view(self, raw, target=None):
        while len(self.data) % 4:
            self.data.append(0)
        v = {"buffer": 0, "byteOffset": len(self.data), "byteLength": len(raw)}
        if target:
            v["target"] = target
        self.views.append(v)
        self.data += raw
        return len(self.views) - 1

    def accessor(self, arr, comp, kind, target, with_bounds=False):
        arr = np.ascontiguousarray(arr)
        bv = self.view(arr.tobytes(), target)
        a = {"bufferView": bv, "componentType": comp, "count": int(arr.shape[0]), "type": kind}
        if with_bounds:
            a["min"] = [float(x) for x in arr.min(axis=0)]
            a["max"] = [float(x) for x in arr.max(axis=0)]
        self.accessors.append(a)
        return len(self.accessors) - 1


FLOAT, USHORT = 5126, 5123


def pack_glb(gltf, blob):
    """The GLB bytes of a glTF dict whose `accessors`, `bufferViews` and `buffers` are filled from
    `blob` by the caller."""
    js = pad4(json.dumps(gltf, separators=(",", ":")).encode(), b" ")
    bn = pad4(bytes(blob.data))
    total = 12 + 8 + len(js) + 8 + len(bn)
    out = struct.pack("<4sII", b"glTF", 2, total)
    return out + struct.pack("<I4s", len(js), b"JSON") + js + struct.pack("<I4s", len(bn), b"BIN\x00") + bn


def read_glb(path):
    """(json, bin) of a GLB file."""
    with open(path, "rb") as f:
        data = f.read()
    jl = struct.unpack("<I", data[12:16])[0]
    j = json.loads(data[20:20 + jl])
    off = 20 + jl
    bl = struct.unpack("<I", data[off:off + 4])[0]
    return j, data[off + 8:off + 8 + bl]


_COMP = {5126: "<f4", 5123: "<u2", 5125: "<u4", 5121: "u1", 5120: "i1", 5122: "<i2"}
_NCOMP = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


def accessor_array(j, blob, index):
    a = j["accessors"][index]
    v = j["bufferViews"][a["bufferView"]]
    n = _NCOMP[a["type"]]
    dt = np.dtype(_COMP[a["componentType"]])
    start = v.get("byteOffset", 0) + a.get("byteOffset", 0)
    arr = np.frombuffer(blob, dtype=dt, count=a["count"] * n, offset=start).reshape(a["count"], n)
    if a.get("normalized"):
        arr = arr.astype(np.float64) / np.iinfo(dt).max
    return arr


def level_meshes(path, level=0):
    """The meshes of one level of a model GLB in the model frame (glTF axes: +Y up, front +X): a list
    of dicts with `pos`, `nrm`, `uv` (or None), `col` (or None), `tri` (index triples) and `material`.
    Node transforms must be translations (the pipeline's files have nothing else)."""
    j, blob = read_glb(path)
    scene = j["scenes"][j.get("scene", 0)]
    root = [n for n in scene["nodes"] if j["nodes"][n]["name"].endswith(f"_LOD{level}")][0]
    out = []

    def walk(i, base):
        node = j["nodes"][i]
        assert not any(k in node for k in ("rotation", "scale", "matrix")), "only translations are read"
        here = base + np.array(node.get("translation", [0, 0, 0]), float)
        if "mesh" in node:
            for prim in j["meshes"][node["mesh"]]["primitives"]:
                at = prim["attributes"]
                out.append({
                    "node": node["name"],
                    "offset": here,
                    "pos": accessor_array(j, blob, at["POSITION"]).astype(float) + here,
                    "nrm": accessor_array(j, blob, at["NORMAL"]).astype(float),
                    "uv": accessor_array(j, blob, at["TEXCOORD_0"]).astype(float) if "TEXCOORD_0" in at else None,
                    "col": accessor_array(j, blob, at["COLOR_0"]).astype(float) if "COLOR_0" in at else None,
                    "tri": accessor_array(j, blob, prim["indices"]).reshape(-1, 3).astype(int),
                    "material": prim.get("material", 0),
                })
        for c in node.get("children", []):
            walk(c, here)

    walk(root, np.zeros(3))
    return j, blob, out
