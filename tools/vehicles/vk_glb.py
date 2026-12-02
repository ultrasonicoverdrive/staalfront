"""The vehicle node tree of the GLB writer (WP11.8-0).

The writer makes exactly the file the engine and `sf_asset_check` want (docs/conventions.md): one
scene with the roots `<id>_LOD0..2`, the same node tree in each (`hull` -> `turret` -> `barrel` ->
`muzzle_*`, plus `fx_*` anchors under the hull), translations only (no node rotation), one
material with an embedded base-colour PNG, `alphaMode` OPAQUE. The buffer builder, the packer and
the reader are in `tools/blender_kit/bk_glb.py`.
"""
import numpy as np

import bk_glb


def write_glb(path, model_id, levels, offsets, anchors, pngs, material_names, level_image):
    """`levels`: three dicts part -> {pos, nrm, uv, tri} (corner arrays, `tri` unused) in node frames;
    `offsets`: node translation of hull, turret, barrel; `anchors`: ordered list of
    (name, parent part, translation); `pngs` the images, `material_names` one name per image and
    `level_image` the image index of each level (all zeros: one image shared by the three levels).
    Returns the bytes written."""
    blob = bk_glb.Blob()
    nodes, meshes = [], []
    roots = []
    for li, level in enumerate(levels):
        mesh_of = {}
        for part in ("hull", "turret", "barrel"):
            d = level[part]
            pos, nrm, uv, idx = bk_glb.dedupe(d["pos"], d["nrm"], d["uv"])
            assert len(pos) < 65535
            a_pos = blob.accessor(pos.astype("<f4"), bk_glb.FLOAT, "VEC3", 34962, with_bounds=True)
            a_nrm = blob.accessor(nrm.astype("<f4"), bk_glb.FLOAT, "VEC3", 34962)
            a_uv = blob.accessor(uv.astype("<f4"), bk_glb.FLOAT, "VEC2", 34962)
            a_idx = blob.accessor(idx.astype("<u2").reshape(-1), bk_glb.USHORT, "SCALAR", 34963)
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
        "buffers": [{"byteLength": len(bk_glb.pad4(bytes(blob.data)))}],
    }
    out = bk_glb.pack_glb(gltf, blob)
    with open(path, "wb") as f:
        f.write(out)
    return out
