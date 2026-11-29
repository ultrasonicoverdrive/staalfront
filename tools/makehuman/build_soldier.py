"""WP11.7d-0 spike: build one MakeHuman soldier and export it as GLB.

Run inside Blender 4.2 LTS with the MPFB2 2.0.18 extension installed (see README.md):

    blender -b --factory-startup --python tools/makehuman/build_soldier.py -- \
        --out soldier_spike.glb [--assets <makehuman_system_assets dir>] [--seed N]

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
import os
import random
import sys
import time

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
PROXY_FILE = "male1591.proxy"  # low-poly body proxy from makehuman_system_assets, 1591 verts
SKIN_FILE = "young_caucasian_male.mhmat"  # CC0 skin from makehuman_system_assets
MAX_TRIANGLES = 3000  # default LOD0 budget (--max-tris); a Decimate modifier is added only if the proxy is above it
TEXTURE_SIZE = 512  # the skin texture is scaled to this square size before export
JPEG_QUALITY = 85
MAX_INFLUENCES = 4  # glTF joints per vertex

# Plain olive "uniform": faces whose vertices are all dominated by these bone groups get
# the flat olive material instead of the skin. It is a material split, not extra geometry.
UNIFORM_COLOUR = (0.16, 0.19, 0.09, 1.0)  # linear RGB, muted olive
UNIFORM_BONES = (
    "pelvis spine_01 spine_02 spine_03 clavicle_l clavicle_r upperarm_l upperarm_r "
    "lowerarm_l lowerarm_r thigh_l thigh_r calf_l calf_r foot_l foot_r ball_l ball_r"
).split()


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
    ap.add_argument("--proxy", default=PROXY_FILE, help="body proxy file in proxymeshes (default male1591.proxy)")
    ap.add_argument("--max-tris", type=int, default=MAX_TRIANGLES, help="LOD0 triangle budget")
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

    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.view_layer.objects.active = body
    body.select_set(True)

    # triangle budget: only decimate if the proxy is over it
    def tri_count(o):
        dg = bpy.context.evaluated_depsgraph_get()
        m = o.evaluated_get(dg).to_mesh()
        n = sum(len(p.vertices) - 2 for p in m.polygons)
        o.evaluated_get(dg).to_mesh_clear()
        return n

    tris = tri_count(body)
    if tris > args.max_tris:
        dec = body.modifiers.new("budget", "DECIMATE")
        dec.ratio = args.max_tris / tris * 0.99
        bpy.ops.object.modifier_apply(modifier=dec.name)
        tris = tri_count(body)
    log(f"LOD0 triangles: {tris}")

    # weights: at most 4 influences per vertex, normalised, zero weights dropped
    bpy.ops.object.mode_set(mode="OBJECT")
    bpy.ops.object.vertex_group_clean(group_select_mode="ALL", limit=0.001)
    bpy.ops.object.vertex_group_limit_total(group_select_mode="ALL", limit=MAX_INFLUENCES)
    bpy.ops.object.vertex_group_normalize_all(group_select_mode="ALL", lock_active=False)

    # 6. uniform: flat olive material on the dominated-by-body faces
    mesh = body.data
    skin_mat = mesh.materials[0] if mesh.materials else None
    uni = bpy.data.materials.new("uniform_olive")
    uni.use_nodes = True
    bsdf = uni.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = UNIFORM_COLOUR
    bsdf.inputs["Roughness"].default_value = 0.9
    mesh.materials.append(uni)
    uni_idx = len(mesh.materials) - 1
    dom = dominant_group_names(body)
    uniform_set = set(UNIFORM_BONES)
    n_uni = 0
    for p in mesh.polygons:
        if all(dom[i] in uniform_set for i in p.vertices):
            p.material_index = uni_idx
            n_uni += 1
    log(f"uniform faces: {n_uni} of {len(mesh.polygons)}")

    # 7. skin texture: scale to TEXTURE_SIZE (a 20 px figure does not need 2048)
    tex_info = "none"
    if skin_mat and skin_mat.node_tree:
        for node in skin_mat.node_tree.nodes:
            if node.type == "TEX_IMAGE" and node.image:
                img = node.image
                src = tuple(img.size)
                img.scale(TEXTURE_SIZE, TEXTURE_SIZE)
                img.name = "skin_basecolor"
                tex_info = f"{src[0]}x{src[1]} -> {TEXTURE_SIZE}x{TEXTURE_SIZE}"
                break
    log(f"skin texture: {tex_info}")

    # 8. export: only skeleton + body; Y up, metres, no animation
    arm.name = "SoldierRig"
    arm.data.name = "SoldierRig"
    body.name = "Soldier"
    body.data.name = "Soldier"
    body.parent = arm
    bpy.ops.object.select_all(action="DESELECT")
    arm.select_set(True)
    body.select_set(True)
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
        export_image_format="JPEG",
        export_jpeg_quality=JPEG_QUALITY,
        export_skins=True,
        export_all_influences=False,
        export_def_bones=False,
        export_animations=False,
        export_extras=False,
        export_cameras=False,
        export_lights=False,
    )
    log(f"wrote {out} ({os.path.getsize(out)} bytes) in {time.perf_counter() - t0:.1f} s")


main()
