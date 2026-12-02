"""Builds one vehicle GLB from a design sheet, headless (WP11.8-0).

    blender -b --factory-startup -P tools/vehicles/build_vehicle.py -- <sheet.json> --out <file.glb>
        [--textures <dir>] [--side 512] [--png-out <file.png>] [--info-out <file.json>]

Blender is the host: its Python gives us numpy and `mathutils` (the BVH tree for the occlusion
rays) and it loads the CC0 photographs. The model, the texture and the GLB are made by this
script's own code (`vk_*.py` next to it), so every byte is under its control and two runs give the
same file. Nothing is random; the camouflage seed is in the sheet.
"""
import json
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "blender_kit"))

import numpy as np  # noqa: E402

import bk_paint  # noqa: E402
import bk_register  # noqa: E402
import bk_sheet  # noqa: E402
import vk_compose  # noqa: E402
import vk_glb  # noqa: E402
from bk_mesh import Mesh  # noqa: E402
from bk_png import png_bytes  # noqa: E402
from vk_design import build_parts, part_offsets  # noqa: E402

ARGS = {"--out": None, "--textures": None, "--side": "512", "--png-out": None, "--info-out": None, "--from-glb": None}
SMOOTH_DEG = 35.0
GUTTER = 2


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else sys.argv[1:]
    if not argv:
        sys.exit(__doc__)
    sheet = argv[0]
    a = dict(ARGS)
    i = 1
    while i < len(argv):
        if argv[i] not in a:
            sys.exit(f"unknown argument {argv[i]}")
        a[argv[i]] = argv[i + 1]
        i += 2
    if a["--out"] is None:
        sys.exit("--out <file.glb> is required")
    return sheet, a


def load_sheet(path):
    """The design sheet, refused unless it fits `sheet_schema.json` (unknown keys, missing fields,
    wrong types, texture ids that are not in the register)."""
    sheet = json.load(open(path, encoding="utf-8"))
    schema = json.load(open(os.path.join(HERE, "sheet_schema.json"), encoding="utf-8"))
    try:
        bk_sheet.validate_sheet(sheet, schema, bk_register.load_register())
    except (bk_sheet.SheetError, bk_register.RegisterError) as e:
        sys.exit(f"{path}: {e}")
    return sheet


def load_photos(sheet, folder):
    """The CC0 photographs of the sheet, checked against the SHA-256 of the texture register, as 0..1
    float images."""
    import bpy

    register = bk_register.load_register()
    photos = {}
    for src in sheet["textures"]["sources"]:
        try:
            path = bk_register.resolve(register, src["id"], folder, tool="vehicles")
        except bk_register.RegisterError as e:
            sys.exit(str(e))
        img = bpy.data.images.load(path)
        img.colorspace_settings.name = "Non-Color"  # the file's own numbers, not converted
        w, h = img.size
        px = np.empty(w * h * 4, np.float32)
        img.pixels.foreach_get(px)
        photos[src["key"]] = px.reshape(h, w, 4)[::-1, :, :3].astype(np.float64)
        bpy.data.images.remove(img)
    return photos


def world_bvh(parts, offsets):
    from mathutils.bvhtree import BVHTree

    w = Mesh()
    for k in ("hull", "turret", "barrel"):
        w.add(parts[k].moved(*offsets[k]))
    return BVHTree.FromPolygons([tuple(p) for p in w.P], [tuple(t) for t in w.T])


def level_corner_data(atlas, parts, side):
    """Per part the corner arrays the GLB stores: position, smooth normal, uv in 0..1."""
    out = {}
    for name, m in parts.items():
        uv = bk_paint.corner_uv_px(atlas, name, m) / side
        cn = bk_paint.corner_normals(m.P, m.T, SMOOTH_DEG)
        out[name] = {"pos": m.P[m.T].reshape(-1, 3), "nrm": cn.reshape(-1, 3), "uv": uv.reshape(-1, 2), "tri": len(m.T)}
    return out


def from_glb(sheet, args, side, model_id, t_start):
    """Option a2: the geometry of an existing GLB (set v5) with this pipeline's texture step."""
    import vk_v5

    photos = {k: bk_paint.Photo(v) for k, v in load_photos(sheet, args["--textures"]).items()}
    pngs, data, offsets, anchors, info = vk_v5.build(args["--from-glb"], sheet, photos, side, args["--out"])
    out = vk_glb.write_glb(args["--out"], model_id, data, offsets, anchors, pngs, [model_id], [0, 0, 0])
    if args["--png-out"]:
        open(args["--png-out"], "wb").write(pngs[0])
    stats = {"from": args["--from-glb"], "texture": info, "png_bytes": len(pngs[0]), "glb_bytes": len(out),
             "seconds_total": round(time.time() - t_start, 2)}
    if args["--info-out"]:
        json.dump(stats, open(args["--info-out"], "w"), indent=1)
    print("vehicle:", json.dumps(stats))


def main():
    sheet_path, args = parse_args()
    t_start = time.time()
    stamp = {}

    def lap(name):
        now = time.time()
        stamp[name] = round(now - lap.last, 2)
        lap.last = now

    lap.last = t_start
    sheet = load_sheet(sheet_path)
    side = int(args["--side"])
    model_id = sheet["id"]
    offsets = part_offsets(sheet)

    if args["--from-glb"]:
        return from_glb(sheet, args, side, model_id, t_start)

    levels = [build_parts(sheet, lod) for lod in sheet["lod"]]
    counts = [sum(m.tri_count() for m in lv.values()) for lv in levels]
    for lod, n in zip(sheet["lod"], counts):
        if n > lod["budget"]:
            sys.exit(f"{lod['name']}: {n} triangles, budget {lod['budget']}")
    lap("geometry")

    atlas = bk_paint.Atlas(side, GUTTER)
    for lv in levels:
        for name, m in lv.items():
            atlas.collect(name, m)
    atlas.pack()
    lap("atlas")

    surf = bk_paint.Surface(side)
    for lv in reversed(levels):  # LOD0 last, so it wins where charts are shared
        for pid, name in enumerate(bk_paint.PART_NAMES):
            surf.add(atlas, pid, lv[name], offsets[name], sheet["paint"]["wear"]["edge_angle_deg"], SMOOTH_DEG)
    lap("surface")

    cov = surf.zone >= 0
    bvh = world_bvh(levels[0], offsets)
    a = sheet["paint"]["ao"]
    ao_full = np.zeros((side, side))
    ao_full[cov] = bk_paint.ambient_occlusion(bvh, surf.pos[cov], surf.nrm[cov], a["rays"], a["reach"], int(sheet["paint"]["seed"]))
    ao = ao_full[cov]
    lap("occlusion")

    photos = {k: bk_paint.Photo(v) for k, v in load_photos(sheet, args["--textures"]).items()}
    lap("photos")
    img, _ = vk_compose.compose(surf, sheet, photos, ao, atlas.density, "camo")
    png = png_bytes(img)
    lap("paint")

    data = [level_corner_data(atlas, lv, side) for lv in levels]
    anchors = []
    for name, tr in sheet["anchors"].items():
        anchors.append((name, "hull", tr))
    b = sheet["barrel"]
    for name, z in (("muzzle_l", -b["gun_z"]), ("muzzle_r", b["gun_z"])):
        anchors.append((name, "barrel", [b["muzzle_x"], 0.0, z]))
    out = vk_glb.write_glb(args["--out"], model_id, data, offsets, anchors, [png], [model_id], [0, 0, 0])
    lap("export")

    stats = {
        "triangles": counts,
        "texture_side": side,
        "texels_per_metre": atlas.density,
        "chart_count": len(atlas.rect),
        "covered_texels": int(cov.sum()),
        "coverage": round(float(cov.mean()), 4),
        "team_texels": int((img[..., 3][cov] < 128).sum()),
        "team_share_of_covered": round(float((img[..., 3][cov] < 128).mean()), 4),
        "png_bytes": len(png),
        "glb_bytes": len(out),
        "seconds": stamp,
        "seconds_total": round(time.time() - t_start, 2),
    }
    if args["--png-out"]:
        open(args["--png-out"], "wb").write(png)
    if args["--info-out"]:
        json.dump(stats, open(args["--info-out"], "w"), indent=1)
    print("vehicle:", json.dumps(stats))


main()
