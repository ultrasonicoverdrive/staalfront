"""GLB writer and a small GLB reader of the vehicle pipeline (WP11.8-0).

The writer makes exactly the file the engine and `sf_asset_check` want (docs/conventions.md): one
scene with the roots `<id>_LOD0..2`, the same node tree in each (`hull` -> `turret` -> `barrel` ->
`muzzle_*`, plus `fx_*` anchors under the hull), translations only (no node rotation), one
material with an embedded base-colour PNG, `alphaMode` OPAQUE. It is written here, not by
Blender's exporter, so that every byte is under the script's control: the JSON is written in a
fixed key order, the buffer in a fixed block order, and nothing carries a timestamp or a UUID.
"""
import json
import struct

import numpy as np


def _pad4(b, fill=b"\x00"):
    return b + fill * (-len(b) % 4)


def dedupe(pos, nrm, uv):
    """Merge corner vertices with identical position, normal and uv (deterministic: np.unique sorts)."""
    key = np.hstack([pos, nrm, uv]).astype("<f4")
    uniq, first, inv = np.unique(key, axis=0, return_index=True, return_inverse=True)
    order = np.argsort(first, kind="stable")  # keep first-seen order, not the sort order
    rank = np.empty_like(order)
    rank[order] = np.arange(len(order))
    return pos[first[order]], nrm[first[order]], uv[first[order]], rank[inv.reshape(-1)]


class _Blob:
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


def write_glb(path, model_id, levels, offsets, anchors, pngs, material_names, level_image):
    """`levels`: three dicts part -> {pos, nrm, uv, tri} (corner arrays, `tri` unused) in node frames;
    `offsets`: node translation of hull, turret, barrel; `anchors`: ordered list of
    (name, parent part, translation); `pngs` the images, `material_names` one name per image and
    `level_image` the image index of each level (all zeros: one image shared by the three levels).
    Returns the bytes written."""
    blob = _Blob()
    nodes, meshes = [], []
    roots = []
    for li, level in enumerate(levels):
        mesh_of = {}
        for part in ("hull", "turret", "barrel"):
            d = level[part]
            pos, nrm, uv, idx = dedupe(d["pos"], d["nrm"], d["uv"])
            assert len(pos) < 65535
            a_pos = blob.accessor(pos.astype("<f4"), FLOAT, "VEC3", 34962, with_bounds=True)
            a_nrm = blob.accessor(nrm.astype("<f4"), FLOAT, "VEC3", 34962)
            a_uv = blob.accessor(uv.astype("<f4"), FLOAT, "VEC2", 34962)
            a_idx = blob.accessor(idx.astype("<u2").reshape(-1), USHORT, "SCALAR", 34963)
            meshes.append({
                "name": f"{part}_LOD{li}",
                "primitives": [{"attributes": {"POSITION": a_pos, "NORMAL": a_nrm, "TEXCOORD_0": a_uv},
                                "indices": a_idx, "material": level_image[li], "mode": 4}],
            })
            mesh_of[part] = len(meshes) - 1

        root = {"name": f"{model_id}_LOD{li}", "children": []}
        nodes.append(root)
        roots.append(len(nodes) - 1)
        # hull -> turret -> barrel -> muzzle_*, anchors under the part named in `anchors`
        part_node = {}
        for part, parent in (("hull", root), ("turret", None), ("barrel", None)):
            n = {"name": part, "mesh": mesh_of[part], "children": []}
            if part != "hull":
                n["translation"] = [round(float(x), 6) for x in (offsets[part] - offsets["turret"] if part == "barrel" else offsets[part])]
            nodes.append(n)
            part_node[part] = (len(nodes) - 1, n)
        root["children"].append(part_node["hull"][0])
        part_node["hull"][1]["children"].append(part_node["turret"][0])
        part_node["turret"][1]["children"].append(part_node["barrel"][0])
        for name, parent, tr in anchors:
            nodes.append({"name": name, "translation": [round(float(x), 6) for x in tr]})
            part_node[parent][1]["children"].append(len(nodes) - 1)
        for n in nodes:
            if n.get("children") == []:
                del n["children"]
    img_views = [blob.view(png) for png in pngs]
    gltf = {
        "asset": {"version": "2.0", "generator": "staalfront tools/vehicles/build_vehicle.py"},
        "scene": 0,
        "scenes": [{"name": "Scene", "nodes": roots}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": [{"name": name, "alphaMode": "OPAQUE",
                       "pbrMetallicRoughness": {"baseColorTexture": {"index": i}, "metallicFactor": 0.0, "roughnessFactor": 1.0}}
                      for i, name in enumerate(material_names)],
        "textures": [{"source": i} for i in range(len(pngs))],
        "images": [{"name": f"{model_id}_basecolor" + (f"_{i}" if len(pngs) > 1 else ""), "mimeType": "image/png", "bufferView": v}
                   for i, v in enumerate(img_views)],
        "accessors": blob.accessors,
        "bufferViews": blob.views,
        "buffers": [{"byteLength": len(_pad4(bytes(blob.data)))}],
    }
    js = _pad4(json.dumps(gltf, separators=(",", ":")).encode(), b" ")
    bn = _pad4(bytes(blob.data))
    total = 12 + 8 + len(js) + 8 + len(bn)
    out = struct.pack("<4sII", b"glTF", 2, total)
    out += struct.pack("<I4s", len(js), b"JSON") + js + struct.pack("<I4s", len(bn), b"BIN\x00") + bn
    with open(path, "wb") as f:
        f.write(out)
    return out


def read_glb(path):
    """(json, bin) of a GLB file."""
    data = open(path, "rb").read()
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
