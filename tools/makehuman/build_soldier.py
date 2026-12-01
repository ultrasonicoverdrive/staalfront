"""WP11.7d-0 spike: build one MakeHuman soldier and export it as GLB.

Run inside Blender 4.2 LTS with the MPFB2 2.0.18 extension installed (see README.md):

    blender -b --factory-startup --python tools/makehuman/build_soldier.py -- \
        --out meridian_rifleman.glb [--assets <makehuman_system_assets dir>] [--seed N]

All body parameters are fixed in this file (adult male, average build); the same
inputs give the same file. `--seed` only seeds Python's `random`, which the script
does not otherwise use; it exists so a later variant script can add variation
without changing the command line.

Tool, not shipped: Blender (GPL) and MPFB2 (GPLv3 code) are only run. The output
carries no claim from them (MPFB2 LICENSE.md section D); the bundled MPFB2 data and
the makehuman_system_assets pack used here are CC0 1.0.
"""

import argparse
import importlib
import json
import math
import os
import random
import struct
import sys
import time
import zlib

import bpy

# ---- fixed build parameters (spike: one soldier) -------------------------------------

EXTENSION_MODULE = "bl_ext.user_default.mpfb"

# MakeHuman macro sliders, 0..1. gender 1.0 = male (MakeHuman: 0 female, 1 male),
# age 0.5 = 25 years. Average build = muscle/weight/proportions/height at 0.5.
MACRO = {
    "gender": 1.0,
    "age": 0.5,
    "muscle": 0.5,
    "weight": 0.5,
    "proportions": 0.5,
    "height": 0.5,
    "cupsize": 0.5,
    "firmness": 0.5,
    "race": {"asian": 0.0, "caucasian": 1.0, "african": 0.0},
}

RIG = "game_engine"  # MPFB2 built-in rig
PROXY_FILE = "proxy741.proxy"  # low-poly body proxy from makehuman_system_assets, 741 verts
SKIN_FILE = "young_caucasian_male.mhmat"  # CC0 skin from makehuman_system_assets
# Triangles per level: the infantry budget of sf_asset_check (tools/sf_asset_check/src/class.rs).
# A level is decimated only if it is above its budget.
TRI_BUDGET = (1500, 250, 60)
TEXTURE_SIZE = 512  # the skin texture is scaled to this square size before export
IMAGE_NAME = "soldier_basecolor"  # the one embedded image, a PNG written by png_rgba()
MAX_INFLUENCES = 4  # glTF joints per vertex

# Plain olive "uniform": the texels of faces whose vertices are all dominated by these bone
# groups are painted olive in the skin texture. A texture split, not extra geometry.
UNIFORM_COLOUR = (0.16, 0.19, 0.09, 1.0)  # linear RGB, muted olive
UNIFORM_BONES = (
    "pelvis spine_01 upperarm_l upperarm_r "
    "lowerarm_l lowerarm_r thigh_l thigh_r calf_l calf_r foot_l foot_r ball_l ball_r"
).split()
# Faces dominated by these bones are the shirt: olive under alpha 0, the team mask (WP11.7c).
TEAM_BONES = "spine_02 spine_03 clavicle_l clavicle_r".split()
# Empty marker nodes with the infantry node names of sf_asset_check (FIGURE_NODES), each under
# the joint it stands for; `head` is already a joint of the rig.
FIGURE_MARKERS = (
    ("torso", "spine_02"),
    ("arm_l", "upperarm_l"),
    ("arm_r", "upperarm_r"),
    ("leg_l", "thigh_l"),
    ("leg_r", "thigh_r"),
)


def log(msg):
    print(f"[build_soldier] {msg}", flush=True)


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    ap = argparse.ArgumentParser(prog="build_soldier.py")
    ap.add_argument("--out", required=True, help="output .glb path")
    ap.add_argument(
        "--assets",
        default=os.environ.get("MH_SYSTEM_ASSETS", ""),
        help="folder of the unpacked makehuman_system_assets pack (default: env MH_SYSTEM_ASSETS)",
    )
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--proxy", default=PROXY_FILE, help="body proxy file in proxymeshes (default proxy741.proxy)")
    return ap.parse_args(argv)


def dyn(package_suffix, key):
    """MPFB lives under an unknown package path inside bl_ext; find it by suffix."""
    for name in sorted(sys.modules):
        if name.endswith(package_suffix):
            return getattr(importlib.import_module(name), key)
    raise ValueError(f"module ending in {package_suffix} not loaded")


def dominant_group_names(obj):
    """For each vertex, the name of its highest-weight vertex group ('' if none)."""
    names = {g.index: g.name for g in obj.vertex_groups}
    out = []
    for v in obj.data.vertices:
        best, best_w = "", 0.0
        for ge in v.groups:
            if ge.weight > best_w:
                best, best_w = names[ge.group], ge.weight
        out.append(best)
    return out


def main():
    t0 = time.perf_counter()
    args = parse_args()
    random.seed(args.seed)
    if not args.assets or not os.path.isdir(args.assets):
        sys.exit("need --assets <makehuman_system_assets folder> (or env MH_SYSTEM_ASSETS)")

    bpy.ops.preferences.addon_enable(module=EXTENSION_MODULE)
    prefs = bpy.context.preferences.addons[EXTENSION_MODULE].preferences
    prefs.mpfb_second_root = os.path.abspath(args.assets)
    dyn("mpfb.services.locationservice", "LocationService").update_second_root()

    HumanService = dyn("mpfb.services.humanservice", "HumanService")
    AssetService = dyn("mpfb.services.assetservice", "AssetService")
    ObjectService = dyn("mpfb.services.objectservice", "ObjectService")
    ExportService = dyn("mpfb.services.exportservice", "ExportService")

    # 1. human
    basemesh = HumanService.create_human(macro_detail_dict=MACRO)
    log(f"basemesh: {len(basemesh.data.vertices)} verts, {len(basemesh.data.polygons)} faces")

    # 2. rig
    rig = HumanService.add_builtin_rig(basemesh, RIG)
    if rig is None:
        sys.exit("rig not created")
    log(f"rig {RIG}: {len(rig.data.bones)} bones")

    # 3. low-poly body proxy (rigged by interpolating the basemesh weights)
    proxy_path = AssetService.find_asset_absolute_path(args.proxy, asset_subdir="proxymeshes")
    skin_path = AssetService.find_asset_absolute_path(SKIN_FILE, asset_subdir="skins")
    if not proxy_path or not skin_path:
        sys.exit(f"missing asset: proxy={proxy_path} skin={skin_path}")
    proxy = HumanService.add_mhclo_asset(
        proxy_path, basemesh, asset_type="Proxymeshes", subdiv_levels=0, material_type="NONE"
    )
    log(f"proxy {args.proxy}: {len(proxy.data.vertices)} verts")

    # 4. skin (CC0 texture, Principled BSDF)
    HumanService.set_character_skin(skin_path, basemesh, bodyproxy=proxy, skin_type="GAMEENGINE")


    # 5. stage a copy for export; bake modifiers, drop helper geometry
    export_root = ExportService.create_character_copy(basemesh, name_suffix="_export")
    export_base = ObjectService.find_object_of_type_amongst_nearest_relatives(export_root, "Basemesh")
    ExportService.bake_modifiers_remove_helpers(
        export_base, bake_masks=True, bake_subdiv=True, remove_helpers=True, also_proxy=True
    )
    body = ObjectService.find_object_of_type_amongst_nearest_relatives(export_root, "Proxymeshes")
    arm = ObjectService.find_object_of_type_amongst_nearest_relatives(export_root, "Skeleton")
    if body is None or arm is None:
        sys.exit("export copy has no proxy or skeleton")
    # only the proxy ships; the high-poly basemesh is removed from the export copy
    bpy.data.objects.remove(export_base, do_unlink=True)

    # 6. front along +X (docs/conventions.md: front +X, up +Y in the file). MakeHuman faces
    # Blender -Y; a quarter turn about Blender Z turns -Y into +X, and the glTF exporter keeps
    # Blender X as glTF X. Applied to the rest pose and the vertices, so no node carries it.
    if bpy.context.object and bpy.context.object.mode != "OBJECT":
        bpy.ops.object.mode_set(mode="OBJECT")
    bpy.ops.object.select_all(action="DESELECT")
    arm.rotation_euler = (0.0, 0.0, math.pi / 2)
    arm.select_set(True)
    body.select_set(True)
    bpy.context.view_layer.objects.active = arm
    bpy.ops.object.transform_apply(location=False, rotation=True, scale=False)
    toe, ankle = arm.data.bones["ball_l"].head_local, arm.data.bones["foot_l"].head_local
    log(f"front check: toe x {toe.x:.3f} > ankle x {ankle.x:.3f}")
    if not toe.x > ankle.x:
        sys.exit("the figure does not face +X")
    body.parent = arm

    # 7. one material: uniform and team region are painted into the skin texture, so every
    # primitive of the skinned mesh is textured (the engine allows one texture per part)
    mesh = body.data
    skin_mat = mesh.materials[0] if mesh.materials else None
    img = None
    if skin_mat and skin_mat.node_tree:
        for node in skin_mat.node_tree.nodes:
            if node.type == "TEX_IMAGE" and node.image:
                img = node.image
                break
    if img is None:
        sys.exit("the skin material has no image")
    while len(mesh.materials) > 1:
        mesh.materials.pop(index=len(mesh.materials) - 1)
    for p in mesh.polygons:
        p.material_index = 0
    skin_mat.name = "soldier"
    src = tuple(img.size)
    img.scale(TEXTURE_SIZE, TEXTURE_SIZE)
    img.name = IMAGE_NAME
    log(f"skin texture: {src[0]}x{src[1]} -> {TEXTURE_SIZE}x{TEXTURE_SIZE}")
    rgba = paint_uniform(body, img)

    # 8. LOD0 budget, weights, then LOD1 and LOD2 as decimated copies on the same skeleton
    lods = [body]
    for _ in range(1, len(TRI_BUDGET)):
        copy = body.copy()
        copy.data = body.data.copy()
        bpy.context.collection.objects.link(copy)
        lods.append(copy)
    for n, obj in enumerate(lods):
        tris = fit_budget(obj, TRI_BUDGET[n])
        obj.name = f"body_LOD{n}"
        obj.data.name = f"body_LOD{n}"
        log(f"LOD{n} triangles: {tris} (budget {TRI_BUDGET[n]})")

    # 9. export: skeleton + three bodies; Y up, metres, no animation
    arm.name = "SoldierRig"
    arm.data.name = "SoldierRig"
    bpy.ops.object.select_all(action="DESELECT")
    arm.select_set(True)
    for obj in lods:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = arm
    out = os.path.abspath(args.out)
    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
    bpy.ops.export_scene.gltf(
        filepath=out,
        export_format="GLB",
        use_selection=True,
        export_yup=True,
        export_apply=False,
        export_texcoords=True,
        export_normals=True,
        export_materials="EXPORT",
        export_image_format="AUTO",
        export_skins=True,
        export_all_influences=False,
        export_def_bones=False,
        export_animations=False,
        export_extras=False,
        export_cameras=False,
        export_lights=False,
    )
    model_id = os.path.splitext(os.path.basename(out))[0]
    restructure_glb(out, model_id, png_rgba(rgba, TEXTURE_SIZE, TEXTURE_SIZE))
    log(f"wrote {out} ({os.path.getsize(out)} bytes) in {time.perf_counter() - t0:.1f} s")


def srgb_byte(linear):
    c = linear * 12.92 if linear <= 0.0031308 else 1.055 * linear ** (1 / 2.4) - 0.055
    return max(0, min(255, round(c * 255)))


def paint_uniform(body, img):
    """Paint the uniform into the texels of the uniform faces: olive and opaque on the limbs,
    olive under alpha 0 on the shirt (the team mask, WP11.7c). Returns the RGBA bytes, bottom
    row first (Blender's order)."""
    w, h = img.size
    px = [0.0] * (w * h * 4)
    img.pixels.foreach_get(px)
    rgba = bytearray(max(0, min(255, round(v * 255))) for v in px)
    label = bytearray(w * h)  # 0 skin, 1 olive, 2 team
    dom = dominant_group_names(body)
    team, olive = set(TEAM_BONES), set(UNIFORM_BONES) | set(TEAM_BONES)
    uv = body.data.uv_layers.active.data
    counts = [0, 0, 0]
    for p in body.data.polygons:
        names = [dom[i] for i in p.vertices]
        kind = 2 if all(n in team for n in names) else 1 if all(n in olive for n in names) else 0
        counts[kind] += 1
        if kind == 0:
            continue
        loops = [uv[li].uv for li in p.loop_indices]
        for k in range(1, len(loops) - 1):
            raster(label, w, h, loops[0], loops[k], loops[k + 1], kind)
    log(f"faces: skin {counts[0]}, olive {counts[1]}, team {counts[2]}")
    # grow each region by one texel so filtering never picks up skin at a seam
    grown = bytearray(label)
    for y in range(h):
        for x in range(w):
            if label[y * w + x]:
                continue
            best = 0
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                xx, yy = x + dx, y + dy
                if 0 <= xx < w and 0 <= yy < h:
                    best = max(best, label[yy * w + xx])
            grown[y * w + x] = best
    olive_rgb = bytes(srgb_byte(c) for c in UNIFORM_COLOUR[:3])
    for i, kind in enumerate(grown):
        if kind:
            rgba[4 * i : 4 * i + 3] = olive_rgb
            rgba[4 * i + 3] = 0 if kind == 2 else 255
        else:
            rgba[4 * i + 3] = 255
    return rgba


def raster(label, w, h, a, b, c, kind):
    """Mark the texels whose centres lie in UV triangle abc (edges included)."""
    ax, ay, bx, by, cx, cy = a[0] * w, a[1] * h, b[0] * w, b[1] * h, c[0] * w, c[1] * h
    den = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy)
    if abs(den) < 1e-12:
        return
    x0, x1 = max(0, int(min(ax, bx, cx))), min(w - 1, int(max(ax, bx, cx)) + 1)
    y0, y1 = max(0, int(min(ay, by, cy))), min(h - 1, int(max(ay, by, cy)) + 1)
    for y in range(y0, y1 + 1):
        py = y + 0.5
        for x in range(x0, x1 + 1):
            pxx = x + 0.5
            l1 = ((by - cy) * (pxx - cx) + (cx - bx) * (py - cy)) / den
            l2 = ((cy - ay) * (pxx - cx) + (ax - cx) * (py - cy)) / den
            if l1 >= 0 and l2 >= 0 and l1 + l2 <= 1:
                label[y * w + x] = max(label[y * w + x], kind)


def fit_budget(obj, budget):
    """Decimate obj until it has at most `budget` triangles, then clean its weights (at most 4
    influences, normalised, no zero weights). Returns the triangle count."""
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    tris = tri_count(obj)
    while tris > budget:
        dec = obj.modifiers.new("budget", "DECIMATE")
        dec.ratio = budget / tris * 0.98
        bpy.ops.object.modifier_move_to_index(modifier=dec.name, index=0)
        bpy.ops.object.modifier_apply(modifier=dec.name)
        tris = tri_count(obj)
    bpy.ops.object.vertex_group_clean(group_select_mode="ALL", limit=0.001)
    bpy.ops.object.vertex_group_limit_total(group_select_mode="ALL", limit=MAX_INFLUENCES)
    bpy.ops.object.vertex_group_normalize_all(group_select_mode="ALL", lock_active=False)
    return tris


def tri_count(o):
    dg = bpy.context.evaluated_depsgraph_get()
    m = o.evaluated_get(dg).to_mesh()
    n = sum(len(p.vertices) - 2 for p in m.polygons)
    o.evaluated_get(dg).to_mesh_clear()
    return n


def png_rgba(rgba, w, h):
    """An 8-bit RGBA PNG of `rgba` (bottom row first), written here so the colour under alpha 0
    is kept exactly and the bytes do not depend on an image library."""
    rows = b"".join(b"\x00" + bytes(rgba[(h - 1 - y) * w * 4 : (h - y) * w * 4]) for y in range(h))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def restructure_glb(path, model_id, png):
    """Give the exported GLB the shape the engine and sf_asset_check want: one scene with the
    roots `<id>_LOD0..2` (the armature node renamed to LOD0, holding the skeleton and
    body_LOD0), empty marker nodes for the
    infantry node names, one material with alphaMode OPAQUE, and our own PNG as the image."""
    with open(path, "rb") as f:
        data = f.read()
    jlen = struct.unpack("<I", data[12:16])[0]
    j = json.loads(data[20 : 20 + jlen])
    blob = data[20 + jlen + 8 :]
    nodes = j["nodes"]
    by_name = {n.get("name"): i for i, n in enumerate(nodes)}
    lod_meshes = [by_name[f"body_LOD{n}"] for n in range(len(TRI_BUDGET))]
    rig = by_name["SoldierRig"]
    for n in nodes:  # detach the bodies; they hang under their LOD roots below
        if "children" in n:
            n["children"] = [c for c in n["children"] if c not in lod_meshes]
            if not n["children"]:
                del n["children"]
    for marker, joint in FIGURE_MARKERS:
        if marker in by_name:
            continue
        nodes.append({"name": marker})
        nodes[by_name[joint]].setdefault("children", []).append(len(nodes) - 1)
    # The armature node (no transform: the rotation is applied) becomes the LOD0 root, so the
    # levels differ only in their joints, which sf_asset_check leaves out of the comparison.
    if any(k in nodes[rig] for k in ("translation", "rotation", "scale", "matrix")):
        sys.exit("the armature node carries a transform")
    nodes[rig]["name"] = f"{model_id}_LOD0"
    nodes[rig].setdefault("children", []).append(lod_meshes[0])
    roots = [rig]
    for n, mesh_node in enumerate(lod_meshes[1:], start=1):
        nodes.append({"name": f"{model_id}_LOD{n}", "children": [mesh_node]})
        roots.append(len(nodes) - 1)
    j["scenes"] = [{"name": "Scene", "nodes": roots}]
    j["scene"] = 0
    if len(j.get("materials", [])) != 1:
        sys.exit(f"expected one material, found {len(j.get('materials', []))}")
    mat = j["materials"][0]
    mat["name"] = "soldier"
    mat.pop("alphaMode", None)  # glTF default: OPAQUE (the alpha channel is the team mask)
    mat.pop("alphaCutoff", None)
    if len(j.get("images", [])) != 1:
        sys.exit("expected one image")
    image = j["images"][0]
    image["name"] = IMAGE_NAME
    image["mimeType"] = "image/png"
    # rebuild the binary chunk with the image view replaced, views 4-byte aligned
    out = bytearray()
    for i, view in enumerate(j["bufferViews"]):
        start = view.get("byteOffset", 0)
        part = png if i == image["bufferView"] else blob[start : start + view["byteLength"]]
        while len(out) % 4:
            out.append(0)
        view["byteOffset"] = len(out)
        view["byteLength"] = len(part)
        out += part
    while len(out) % 4:
        out.append(0)
    j["buffers"] = [{"byteLength": len(out)}]
    text = json.dumps(j, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    total = 12 + 8 + len(text) + 8 + len(out)
    glb = struct.pack("<4sII", b"glTF", 2, total)
    glb += struct.pack("<I4s", len(text), b"JSON") + text
    glb += struct.pack("<I4s", len(out), b"BIN\x00") + bytes(out)
    with open(path, "wb") as f:
        f.write(glb)


main()
