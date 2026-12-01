"""Measure and check a GLB made by build_soldier.py. Plain Python 3, no Blender needed.

    python -I tools/makehuman/check_glb.py assets/source/makehuman/meridian_rifleman.glb [--max-tris 1500]

Prints the counts the findings page quotes and exits 1 if a rule below is broken:
glTF 2.0 binary, one skin with the expected joint count, one weight set only (so at most
4 joints per vertex), weights sum to 1, LOD0 triangles within the budget, feet on Y = 0,
a human height in metres, textures embedded in the file.
"""

import argparse
import json
import struct
import sys

EXPECTED_JOINTS = 53  # MPFB2 game_engine rig


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("glb")
    ap.add_argument("--max-tris", type=int, default=1500)
    a = ap.parse_args()

    d = open(a.glb, "rb").read()
    magic, version, _ = struct.unpack("<4sII", d[:12])
    clen, _ = struct.unpack("<I4s", d[12:20])
    j = json.loads(d[20 : 20 + clen])
    bin_off = 20 + clen + 8
    acc = j["accessors"]
    fails = []

    if magic != b"glTF" or version != 2:
        fails.append(f"not a glTF 2.0 binary: {magic} v{version}")

    tris = verts = 0
    per_mesh = {}
    ymin, ymax = 1e9, -1e9
    wsum_min, wsum_max = 9.0, 0.0
    for m in j["meshes"]:
        for p in m["primitives"]:
            at = p["attributes"]
            verts += acc[at["POSITION"]]["count"]
            tris += acc[p["indices"]]["count"] // 3
            per_mesh[m.get("name", "?")] = per_mesh.get(m.get("name", "?"), 0) + acc[p["indices"]]["count"] // 3
            pa = acc[at["POSITION"]]
            ymin, ymax = min(ymin, pa["min"][1]), max(ymax, pa["max"][1])
            extra = [k for k in at if k.startswith("JOINTS_") and k != "JOINTS_0"]
            if extra:
                fails.append(f"more than 4 joints per vertex: {extra}")
            wa = acc[at["WEIGHTS_0"]]
            bv = j["bufferViews"][wa["bufferView"]]
            off = bin_off + bv.get("byteOffset", 0) + wa.get("byteOffset", 0)
            n = wa["count"]
            if wa["componentType"] != 5126:
                fails.append("weights are not float32")
                continue
            w = struct.unpack(f"<{n * 4}f", d[off : off + n * 16])
            for i in range(n):
                s = w[i * 4] + w[i * 4 + 1] + w[i * 4 + 2] + w[i * 4 + 3]
                wsum_min, wsum_max = min(wsum_min, s), max(wsum_max, s)

    joints = [len(s["joints"]) for s in j.get("skins", [])]
    images = [(i.get("mimeType"), j["bufferViews"][i["bufferView"]]["byteLength"]) for i in j.get("images", [])]
    print(f"file bytes {len(d)}, meshes {len(j['meshes'])}, primitives {sum(len(m['primitives']) for m in j['meshes'])}")
    print(f"triangles {tris}, vertices {verts} (per primitive, as the GPU sees them), per mesh {per_mesh}")
    print(f"skins {len(joints)}, joints {joints}, materials {[m['name'] for m in j['materials']]}")
    print(f"images {images}, height {ymax - ymin:.3f} m, lowest Y {ymin:.4f}")
    for sk in j.get("skins", []):
        print("joint names:", " ".join(j["nodes"][i]["name"] for i in sk["joints"]))
    print(f"weight sum min {wsum_min:.6f} max {wsum_max:.6f}")

    lod0 = per_mesh.get("body_LOD0", tris)
    if lod0 > a.max_tris:
        fails.append(f"LOD0 has {lod0} triangles > budget {a.max_tris}")
    if joints != [EXPECTED_JOINTS]:
        fails.append(f"joints {joints}, expected one skin with {EXPECTED_JOINTS}")
    if not (0.999 < wsum_min and wsum_max < 1.001):
        fails.append("weights are not normalised")
    if abs(ymin) > 0.01:
        fails.append(f"feet not on Y = 0 (lowest {ymin})")
    if not (1.5 < ymax - ymin < 2.0):
        fails.append(f"height {ymax - ymin} m is not a human in metres")
    if not images or any("uri" in i for i in j["images"]):
        fails.append("textures are not embedded")
    for f in fails:
        print("FAIL", f)
    print("OK" if not fails else f"{len(fails)} FAIL")
    sys.exit(1 if fails else 0)


main()
