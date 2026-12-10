"""WP12.7-0: render the three motion-comic panels of the F1-M01 briefing as layers with alpha.

    blender -b --factory-startup --python tools/motion_comic/render_panels.py -- \
        --glb assets/source/makehuman/meridian_rifleman.glb --out assets/art/motion_comic/f1_m01 \
        [--panel 1|2|3|all] [--size 1920x1080] [--samples 48] [--layers bg,chars,fg] [--times times.txt]

Needs Blender 4.0 or newer (tested with 4.0.2) and numpy inside Blender's Python for the glTF importer
(`pip install --target <dir> --python-version 3.12 --only-binary=:all: numpy<2`, then `PYTHONPATH=<dir>`).
The figures are the MakeHuman soldier of tools/makehuman (the committed GLB); everything else (tent, table,
map, radio, landscape, camp) is built here from primitives and procedural materials. No outside picture is
used anywhere. Style: decolourised, gritty war realism, drawn: Freestyle ink lines plus a Kuwahara
brush-stroke filter, a bleach-bypass grade and film grain, all in Blender's compositor.

Each panel is written as `<out>/pN_<name>_<layer>.png`, layers `bg` (opaque, with the sky), `chars` (the
figures, cut out where something of the set stands in front of them) and `fg` (what is nearest the camera).
All numbers that tune the look are in LOOK below; the picture sizes and parallax values in the scene are
in assets/scenes/f1_m01_motion_comic.ron.
"""

import argparse
import math
import os
import sys
import time

import bpy
import mathutils
import numpy as np
from mathutils import Matrix, Vector

# Everything that tunes the look of the drawing (one place, so the style can be adjusted and re-rendered).
LOOK = {
    "saturation": 0.5,  # bleach bypass: colour pulled back
    "contrast": 0.20,  # harder blacks and highs
    "kuwahara_size": 10,  # brush size in pixels at 1080p (scaled with the picture)
    "line_px": 2.4,  # ink line thickness at 1080p
    "line_color": (0.045, 0.038, 0.030),
    "grain": 0.22,
    "exposure": -0.55,  # darker overall: deep shadows, nothing blown out  # film grain strength
    "samples": 48,
}
NO_LINES = "--no-lines" in sys.argv
PANELS = {1: "table", 2: "radio", 3: "junction"}


# ----------------------------------------------------------------------------------------------- helpers
def args():
    a = sys.argv[sys.argv.index("--") + 1 :]
    ap = argparse.ArgumentParser()
    ap.add_argument("--glb", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--panel", default="all")
    ap.add_argument("--size", default="1920x1080")
    ap.add_argument("--samples", type=int, default=LOOK["samples"])
    ap.add_argument("--layers", default="bg,chars,fg")
    ap.add_argument("--times", default="")
    ap.add_argument("--no-lines", action="store_true")
    r = ap.parse_args(a)
    r.w, r.h = (int(x) for x in r.size.split("x"))
    r.out = os.path.abspath(r.out)
    r.glb = os.path.abspath(r.glb)
    return r


class Stage:
    """Collects the objects of one panel by layer so each layer can be rendered alone."""

    def __init__(self):
        self.layer_of = {}

    def add(self, obj, layer):
        self.layer_of[obj] = layer
        for c in obj.children_recursive:
            self.layer_of[c] = layer
        return obj


def mat(name, color, rough=0.9, emit=None, strength=0.0, dirt=0.0, scale=40.0, metal=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = rough
    bsdf.inputs["Metallic"].default_value = metal
    base = (*color, 1.0)
    if dirt > 0:
        noise = nt.nodes.new("ShaderNodeTexNoise")
        noise.inputs["Scale"].default_value = scale
        noise.inputs["Detail"].default_value = 8.0
        ramp = nt.nodes.new("ShaderNodeMixRGB")
        ramp.blend_type = "MULTIPLY"
        ramp.inputs["Fac"].default_value = dirt
        ramp.inputs["Color1"].default_value = base
        rm = nt.nodes.new("ShaderNodeMapRange")
        rm.inputs["To Min"].default_value = 0.45
        rm.inputs["To Max"].default_value = 1.0
        nt.links.new(noise.outputs["Fac"], rm.inputs["Value"])
        nt.links.new(rm.outputs["Result"], ramp.inputs["Color2"])
        nt.links.new(ramp.outputs["Color"], bsdf.inputs["Base Color"])
    else:
        bsdf.inputs["Base Color"].default_value = base
    if emit is not None:
        bsdf.inputs["Emission Color"].default_value = (*emit, 1.0)
        bsdf.inputs["Emission Strength"].default_value = strength
    return m


def put(obj, m, smooth=True):
    obj.data.materials.append(m)
    if smooth:
        for p in obj.data.polygons:
            p.use_smooth = True
    return obj


def box(name, size, loc, m, rot=(0, 0, 0)):
    bpy.ops.mesh.primitive_cube_add(size=1, location=loc, rotation=[math.radians(r) for r in rot])
    o = bpy.context.active_object
    o.name = name
    o.scale = size
    return put(o, m, smooth=False)


def cyl(name, r, depth, loc, m, rot=(0, 0, 0), verts=24):
    bpy.ops.mesh.primitive_cylinder_add(vertices=verts, radius=r, depth=depth, location=loc,
                                        rotation=[math.radians(x) for x in rot])
    o = bpy.context.active_object
    o.name = name
    return put(o, m)


def sphere(name, r, loc, m, scale=(1, 1, 1)):
    bpy.ops.mesh.primitive_uv_sphere_add(radius=r, location=loc, segments=32, ring_count=16)
    o = bpy.context.active_object
    o.name = name
    o.scale = scale
    return put(o, m)


def cone(name, r1, r2, depth, loc, m, rot=(0, 0, 0), verts=4):
    bpy.ops.mesh.primitive_cone_add(vertices=verts, radius1=r1, radius2=r2, depth=depth, location=loc,
                                    rotation=[math.radians(x) for x in rot])
    o = bpy.context.active_object
    o.name = name
    return put(o, m, smooth=False)


def plane(name, w, h, loc, m, rot=(0, 0, 0)):
    bpy.ops.mesh.primitive_plane_add(size=1, location=loc, rotation=[math.radians(r) for r in rot])
    o = bpy.context.active_object
    o.name = name
    o.scale = (w, h, 1)
    return put(o, m, smooth=False)


def look_at(obj, target, roll_deg=0.0):
    d = Vector(target) - obj.location
    q = d.to_track_quat("-Z", "Y")
    obj.rotation_euler = q.to_euler()
    if roll_deg:
        obj.rotation_euler = (q @ mathutils.Quaternion((0, 0, -1), math.radians(roll_deg))).to_euler()


def camera(loc, target, lens, roll=0.0, dof=None):
    cd = bpy.data.cameras.new("cam")
    cd.lens = lens
    cd.sensor_width = 36
    co = bpy.data.objects.new("cam", cd)
    bpy.context.collection.objects.link(co)
    co.location = loc
    look_at(co, target, roll)
    bpy.context.scene.camera = co
    return co


def sun(rot_deg, energy, color):
    ld = bpy.data.lights.new("sun", "SUN")
    ld.energy = energy
    ld.color = color
    ld.angle = math.radians(2.5)  # hard-edged shadows
    o = bpy.data.objects.new("sun", ld)
    bpy.context.collection.objects.link(o)
    o.rotation_euler = [math.radians(r) for r in rot_deg]
    return o


def point(loc, energy, color, radius=0.06):
    ld = bpy.data.lights.new("pt", "POINT")
    ld.energy = energy
    ld.color = color
    ld.shadow_soft_size = radius
    o = bpy.data.objects.new("pt", ld)
    bpy.context.collection.objects.link(o)
    o.location = loc
    return o


def area(loc, target, energy, color, size):
    ld = bpy.data.lights.new("area", "AREA")
    ld.energy = energy
    ld.color = color
    ld.size = size
    o = bpy.data.objects.new("area", ld)
    bpy.context.collection.objects.link(o)
    o.location = loc
    look_at(o, target)
    return o


def world(top, horizon, strength, glow=None):
    w = bpy.data.worlds.new("w")
    w.use_nodes = True
    nt = w.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputWorld")
    bg = nt.nodes.new("ShaderNodeBackground")
    bg.inputs["Strength"].default_value = strength
    coord = nt.nodes.new("ShaderNodeTexCoord")
    sep = nt.nodes.new("ShaderNodeSeparateXYZ")
    nt.links.new(coord.outputs["Generated"], sep.inputs["Vector"])
    ramp = nt.nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].position = 0.42
    ramp.color_ramp.elements[0].color = (*horizon, 1)
    ramp.color_ramp.elements[1].position = 0.72
    ramp.color_ramp.elements[1].color = (*top, 1)
    if glow is not None:
        e = ramp.color_ramp.elements.new(0.46)
        e.color = (*glow, 1)
    nt.links.new(sep.outputs["Z"], ramp.inputs["Fac"])
    # cloud texture mixed in so the sky is not a flat gradient
    noise = nt.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 2.2
    noise.inputs["Detail"].default_value = 7.0
    nt.links.new(coord.outputs["Generated"], noise.inputs["Vector"])
    mix = nt.nodes.new("ShaderNodeMixRGB")
    mix.blend_type = "MULTIPLY"
    mix.inputs["Fac"].default_value = 0.25
    nt.links.new(ramp.outputs["Color"], mix.inputs["Color1"])
    nt.links.new(noise.outputs["Color"], mix.inputs["Color2"])
    nt.links.new(mix.outputs["Color"], bg.inputs["Color"])
    nt.links.new(bg.outputs["Background"], out.inputs["Surface"])
    bpy.context.scene.world = w


# ----------------------------------------------------------------------------------------------- figures
def import_figure(a, st, name, loc, yaw_deg, tint, scale=1.0, dirt=0.55):
    """The MakeHuman soldier, placed and tinted; faces -Y at yaw 0 (the file faces +X)."""
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=a.glb)
    new = [o for o in bpy.data.objects if o not in before]
    arm = next(o for o in new if o.type == "ARMATURE")
    drop = [o for o in new if o.name.startswith(("body_LOD1", "body_LOD2", "Icosphere"))]
    new = [o for o in new if o not in drop]
    for o in drop:
        bpy.data.objects.remove(o, do_unlink=True)
    arm.name = name
    arm.rotation_mode = "XYZ"
    arm.rotation_euler = (0, 0, math.radians(-90 + yaw_deg))
    arm.location = loc
    arm.scale = (scale, scale, scale)
    for o in new:
        if o.type == "MESH":
            # smoother silhouette: the proxy has only ~1400 triangles
            mod = o.modifiers.new("sub", "SUBSURF")
            mod.levels = 1
            mod.render_levels = 2
            for p in o.data.polygons:
                p.use_smooth = True
            m = o.active_material.copy()
            o.active_material = m
            nt = m.node_tree
            bsdf = nt.nodes["Principled BSDF"]
            link = bsdf.inputs["Base Color"].links[0]
            src = link.from_socket
            # the shirt is the transparent "team mask" area of the texture (the game tints it); paint it olive here
            shirt = nt.nodes.new("ShaderNodeMixRGB")
            shirt.inputs["Color1"].default_value = (0.15, 0.20, 0.10, 1.0)
            nt.links.new(link.from_node.outputs["Alpha"], shirt.inputs["Fac"])
            nt.links.new(src, shirt.inputs["Color2"])
            src = shirt.outputs["Color"]
            mul = nt.nodes.new("ShaderNodeMixRGB")
            mul.blend_type = "MULTIPLY"
            mul.inputs["Fac"].default_value = 1.0
            mul.inputs["Color2"].default_value = (*tint, 1)
            nt.links.new(src, mul.inputs["Color1"])
            noise = nt.nodes.new("ShaderNodeTexNoise")
            noise.inputs["Scale"].default_value = 18.0
            noise.inputs["Detail"].default_value = 9.0
            tc = nt.nodes.new("ShaderNodeTexCoord")
            nt.links.new(tc.outputs["Object"], noise.inputs["Vector"])
            dm = nt.nodes.new("ShaderNodeMixRGB")
            dm.blend_type = "MULTIPLY"
            dm.inputs["Fac"].default_value = dirt
            nt.links.new(mul.outputs["Color"], dm.inputs["Color1"])
            rm = nt.nodes.new("ShaderNodeMapRange")
            rm.inputs["To Min"].default_value = 0.6
            rm.inputs["To Max"].default_value = 1.1
            nt.links.new(noise.outputs["Fac"], rm.inputs["Value"])
            nt.links.new(rm.outputs["Result"], dm.inputs["Color2"])
            nt.links.new(dm.outputs["Color"], bsdf.inputs["Base Color"])
            bsdf.inputs["Roughness"].default_value = 0.95
    st.add(arm, "chars")
    bpy.context.view_layer.update()
    return arm


def rot_world(arm, bone, axis, deg):
    """Rotate a pose bone about a world axis through its head (parent first, then children)."""
    pb = arm.pose.bones[bone]
    mw = arm.matrix_world
    head = mw @ pb.head
    R = Matrix.Rotation(math.radians(deg), 4, axis)
    T = Matrix.Translation(head)
    pb.matrix = mw.inverted() @ (T @ R @ T.inverted() @ (mw @ pb.matrix))
    bpy.context.view_layer.update()


def ik_hand(arm, side, target_loc, chain=2):
    t = bpy.data.objects.new(f"ik_{arm.name}_{side}", None)
    bpy.context.collection.objects.link(t)
    t.location = target_loc
    c = arm.pose.bones[f"lowerarm_{side}"].constraints.new("IK")
    c.target = t
    c.chain_count = chain
    bpy.context.view_layer.update()
    pb = arm.pose.bones[f"lowerarm_{side}"]
    d = (arm.matrix_world @ pb.tail - Vector(target_loc)).length
    print(f"IKCHECK {arm.name} {side}: {d:.2f} m from its target", flush=True)
    return t


def pose_bones(arm, spec):
    for bone, axis, deg in spec:
        rot_world(arm, bone, axis, deg)


def dress(st, arm, kind, tint_metal):
    """Cap with a brim (Elian) or cropped hair and a radio headset (Mira), glued to the head bone."""
    head = arm.pose.bones["head"]
    mw = arm.matrix_world
    h = mw @ head.head  # head bone start (about the base of the skull)
    up = (mw.to_3x3() @ Vector((0, 0, 1))).normalized()
    s = arm.scale.x
    face = mw.to_3x3() @ Vector((1, 0, 0))  # figure's own +X is its front
    face.normalize()
    objs = []
    if kind == "cap":
        cm = mat("cap", (0.17, 0.18, 0.12), rough=1.0, dirt=0.6, scale=60)
        objs.append(sphere("cap", 0.108 * s, h + up * 0.1 * s + face * 0.0 * s, cm, scale=(1.0, 1.0, 0.72)))
        brim = cyl("cap_brim", 0.085 * s, 0.01 * s, h + up * 0.115 * s + face * 0.1 * s, cm)
        brim.scale = (1.0, 1.35, 1.0)
        objs.append(brim)
    else:
        hm = mat("hair", (0.05, 0.04, 0.035), rough=0.8)
        objs.append(sphere("hair", 0.105 * s, h + up * 0.105 * s - face * 0.01 * s, hm, scale=(1.0, 1.0, 0.72)))
        mm = mat("headset", (0.04, 0.04, 0.04), rough=0.5, metal=0.4)
        side = mw.to_3x3() @ Vector((0, 1, 0))
        side.normalize()
        for sgn in (-1, 1):
            objs.append(cyl("cup", 0.035 * s, 0.03 * s, h + up * 0.05 * s + side * sgn * 0.098 * s, mm,
                            rot=(0, 90, math.degrees(math.atan2(face.y, face.x)))))
    for o in objs:
        st.add(o, "chars")
    return objs


# ----------------------------------------------------------------------------------------------- map art
def map_image(name, w=1536, h=1024, seed=3):
    """The briefing map, drawn with numpy: farmland SW, ore ridge N, road junction at the centre, the east road
    fading into dark hills. Parchment in dull olive; ink marks; no text (labels are the scene's overlay)."""
    rng = np.random.default_rng(seed)
    img = np.zeros((h, w, 3), np.float32)
    img[:] = (0.60, 0.57, 0.44)
    yy, xx = np.mgrid[0:h, 0:w]
    img *= (0.9 + 0.1 * rng.random((h // 8 + 1, w // 8 + 1)).repeat(8, 0).repeat(8, 1)[:h, :w, None])

    def fill(mask, col, a=1.0):
        img[mask] = img[mask] * (1 - a) + np.array(col, np.float32) * a

    # farmland patches (south-west): rows of strips
    for i in range(7):
        x0, y0 = 90 + (i % 4) * 150, h - 380 + (i // 4) * 170
        m = (xx > x0) & (xx < x0 + 135) & (yy > y0) & (yy < y0 + 150)
        fill(m, (0.50, 0.50, 0.33) if i % 2 else (0.46, 0.45, 0.30), 0.85)
        fill(m & ((xx - x0) % 14 < 3), (0.38, 0.38, 0.24), 0.8)
    # ore ridge in the north: hatched band
    ridge = (yy < 260 + 40 * np.sin(xx / 120.0)) & (yy > 90 + 30 * np.sin(xx / 90.0)) & (xx > 380) & (xx < 1180)
    fill(ridge, (0.42, 0.37, 0.32), 0.9)
    fill(ridge & ((xx + yy) % 16 < 3), (0.25, 0.22, 0.20), 0.9)
    # roads: one from the south-west to the junction, one to the east that fades out
    cx, cy = w // 2 + 40, h // 2 + 30
    line = np.abs((yy - cy) - (xx - cx) * (-0.85)) < 6
    fill(line & (xx < cx), (0.33, 0.28, 0.20), 0.95)
    east = (np.abs(yy - cy - 0.06 * (xx - cx)) < 6) & (xx >= cx)
    fade = np.clip(1.0 - (xx - cx) / (w - cx), 0, 1)
    img[east] = img[east] * (1 - fade[east, None] * 0.95) + np.array((0.33, 0.28, 0.20), np.float32) * fade[east, None] * 0.95
    # junction mark and the hostile camp (red ink, three small tents)
    ring = np.abs(np.hypot(xx - cx, yy - cy) - 34) < 3.5
    fill(ring, (0.55, 0.16, 0.10), 0.95)
    for dx, dy in ((70, -45), (105, -10), (58, 40)):
        m = (np.abs(xx - cx - dx) + np.abs(yy - cy - dy) * 1.4) < 15
        fill(m, (0.50, 0.14, 0.09), 0.9)
    # unlit hills in the east: dark with the edge of the sheet burning out
    dark = np.clip((xx - (w - 330)) / 330.0, 0, 1) ** 1.3
    img *= (1 - 0.8 * dark[..., None])
    # folds and a brown stain
    for fx in (w // 3, 2 * w // 3):
        img *= 1 - 0.18 * np.exp(-((xx - fx) / 5.0) ** 2)[..., None]
    img *= 1 - 0.25 * np.exp(-(((xx - 330) / 170.0) ** 2 + ((yy - 760) / 110.0) ** 2))[..., None]
    img = np.clip(img, 0, 1)
    rgba = np.concatenate([img, np.ones((h, w, 1), np.float32)], axis=2)
    im = bpy.data.images.new(name, w, h, alpha=False)
    im.pixels = rgba[::-1].reshape(-1).tolist()  # bottom row first
    im.pack()
    return im


def textured(name, image, rough=0.9):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = image
    nt.links.new(tex.outputs["Color"], nt.nodes["Principled BSDF"].inputs["Base Color"])
    nt.nodes["Principled BSDF"].inputs["Roughness"].default_value = rough
    return m


LAND_X = (-150.0, 150.0)  # the land mesh of panel 3 in metres (x), and
LAND_Y = (-5.0, 300.0)  # (y); the painted ground covers exactly this rectangle
CAMP = (14.0, 60.0)  # the hostile camp, at the road junction


def land_px(x, y, w, h):
    """World position (metres) to a pixel of the ground picture (row 0 = far edge)."""
    return (x - LAND_X[0]) / (LAND_X[1] - LAND_X[0]) * w, (1.0 - (y - LAND_Y[0]) / (LAND_Y[1] - LAND_Y[0])) * h


def land_height(x, y):
    """The land: a flat ridge top at the camera, a steep fall into the valley, hills far away. Pure numpy."""
    t = np.clip(y / 14.0, 0, 1)
    fall = -9.0 * (t * t * (3 - 2 * t))
    far = np.clip((y - 130.0) / 120.0, 0, 1)
    hills = 38.0 * far * far * (0.55 + 0.25 * np.sin(x / 23.0) + 0.2 * np.sin(x / 9.0 + y / 31.0))
    small = 0.35 * np.sin(x / 7.0 + 1.3) * np.sin(y / 9.0) * np.clip(y / 20.0, 0, 1)
    return fall + hills + small


def ground_image(name, w=2048, h=2048, seed=11):
    """The ground seen in panel 3, painted to match the map: mud, fields, the road and the junction."""
    rng = np.random.default_rng(seed)
    img = np.zeros((h, w, 3), np.float32)
    img[:] = (0.27, 0.26, 0.17)
    yy, xx = np.mgrid[0:h, 0:w]
    coarse = rng.random((h // 64 + 2, w // 64 + 2))
    big = np.kron(coarse, np.ones((64, 64)))[:h, :w]
    for _ in range(3):  # blur the blocks into soft mud patches
        k = 31
        big = np.cumsum(np.pad(big, ((k, k), (0, 0)), mode='edge'), axis=0)
        big = (big[2 * k:] - big[: -2 * k]) / (2 * k)
        big = np.cumsum(np.pad(big, ((0, 0), (k, k)), mode='edge'), axis=1)
        big = (big[:, 2 * k:] - big[:, : -2 * k]) / (2 * k)
    img *= (0.75 + 0.5 * big[..., None])
    # fields: strips
    for i in range(10):
        x0, y0 = 150 + (i % 5) * 190, 1660 + (i // 5) * 190
        m = (xx > x0) & (xx < x0 + 170) & (yy > y0) & (yy < y0 + 175)
        img[m] *= np.array((1.15, 1.1, 0.8), np.float32) if i % 2 else np.array((0.85, 0.85, 0.7), np.float32)
        img[m & ((xx - x0) % 16 < 4)] *= 0.7
    # roads meeting at the junction (image centre)
    cx, cy = (int(v) for v in land_px(CAMP[0], CAMP[1], w, h))
    for ang, ln in ((2.35, 1500), (0.08, 1300), (-1.57, 800)):
        d = np.abs((xx - cx) * math.sin(ang) - (yy - cy) * math.cos(ang))
        along = (xx - cx) * math.cos(ang) + (yy - cy) * math.sin(ang)
        m = (d < 22) & (along > -40) & (along < ln)
        img[m] = img[m] * 0.3 + np.array((0.34, 0.29, 0.21), np.float32) * 0.7
    img[np.hypot(xx - cx, yy - cy) < 60] = (0.31, 0.26, 0.19)
    # trampled mud and a burnt patch where the camp is
    img *= (1 - 0.5 * np.exp(-(((xx - cx) / 160.0) ** 2 + ((yy - cy) / 120.0) ** 2)))[..., None]
    img = np.clip(img, 0, 1)
    rgba = np.concatenate([img, np.ones((h, w, 1), np.float32)], axis=2)
    im = bpy.data.images.new(name, w, h, alpha=False)
    im.pixels = rgba[::-1].reshape(-1).tolist()
    im.pack()
    if os.environ.get("MC_DEBUG"):
        print("GROUNDPIX", np.mean(img), list(im.pixels[1000:1008]), flush=True)
        im.filepath_raw = os.environ["MC_DEBUG"] + "/ground.png"
        im.file_format = "PNG"
        im.save()
    return im


# ----------------------------------------------------------------------------------------------- panels
def build_table(a, st):
    """Panel 1: Captain Elian and Mira bent over the map on the trestle table, tent, dawn at the flap."""
    world((0.22, 0.24, 0.26), (0.55, 0.50, 0.40), 0.5)
    canvas = mat("canvas", (0.46, 0.43, 0.32), rough=1.0, dirt=0.5, scale=25)
    dark = mat("dark_canvas", (0.20, 0.19, 0.14), rough=1.0, dirt=0.5, scale=30)
    wood = mat("wood", (0.30, 0.22, 0.14), rough=0.9, dirt=0.6, scale=14)
    ground = mat("ground", (0.20, 0.18, 0.12), rough=1.0, dirt=0.8, scale=9)
    # tent: floor, back wall in two pieces around the flap, side wall, dawn behind the flap, pole
    st.add(plane("floor", 14, 14, (0, 1, 0), ground), "bg")
    st.add(box("wall_l", (4.2, 0.05, 4), (-3.9, 2.6, 2.0), canvas), "bg")
    st.add(box("wall_r", (6.6, 0.05, 4), (3.8, 2.6, 2.0), canvas), "bg")
    st.add(box("wall_top", (1.4, 0.05, 1.5), (-1.4, 2.6, 3.25), canvas), "bg")
    dawn_m = mat("dawn", (0.0, 0.0, 0.0), emit=(0.80, 0.70, 0.52), strength=0.8)
    st.add(plane("dawn", 3.0, 3.5, (-1.4, 4.2, 1.8), dawn_m, rot=(90, 0, 0)), "bg")
    hills = mat("hills", (0.1, 0.11, 0.1), rough=1.0)
    st.add(box("hill", (3.0, 0.2, 0.5), (-1.4, 4.0, 0.35), hills), "bg")
    st.add(box("flap", (0.5, 0.05, 2.0), (-0.65, 2.45, 1.1), dark, rot=(0, 0, -25)), "bg")
    st.add(cyl("pole", 0.045, 3.8, (1.0, 2.0, 1.9), wood), "bg")
    st.add(box("board", (0.9, 0.04, 0.6), (2.6, 2.5, 1.7), wood), "bg")
    st.add(box("board_sheet", (0.6, 0.02, 0.4), (2.6, 2.47, 1.7), mat("paper", (0.5, 0.47, 0.36), rough=1)), "bg")
    st.add(box("crate", (0.7, 0.5, 0.45), (3.0, 1.6, 0.22), dark, rot=(0, 0, 8)), "bg")
    # table (foreground layer) with the map, a tin mug and a pencil
    st.add(box("table_top", (2.7, 1.0, 0.07), (0, 0.0, 0.88), wood), "fg")
    for sx in (-1.25, 1.25):
        for sy in (-0.42, 0.42):
            st.add(box("table_leg", (0.07, 0.07, 0.88), (sx, sy, 0.44), wood), "fg")
    mp = textured("map", map_image("map1"))
    st.add(plane("map", 1.5, 1.0, (0.05, 0.02, 0.9255), mp, rot=(0, 0, 3)), "fg")
    st.add(cyl("mug", 0.05, 0.1, (-0.95, -0.3, 0.97), mat("tin", (0.35, 0.35, 0.33), rough=0.45, metal=0.7)), "fg")
    st.add(cyl("pencil", 0.006, 0.18, (0.45, -0.1, 0.935), mat("pencil", (0.5, 0.35, 0.1)), rot=(0, 90, 20)), "fg")
    # lantern hanging from the top, in front of the figures' heads (nearest layer), warm accent
    lant_glass = mat("lantern", (0.9, 0.6, 0.25), emit=(1.0, 0.62, 0.25), strength=14.0)
    st.add(cyl("lantern", 0.07, 0.2, (1.55, 0.35, 2.15), lant_glass), "fg")
    st.add(cyl("cord", 0.006, 1.2, (1.55, 0.35, 2.85), mat("cord", (0.05, 0.04, 0.03))), "fg")
    lamp = point((1.55, 0.35, 2.15), 220, (1.0, 0.6, 0.28), radius=0.07)
    st.add(lamp, "bg")  # lights are not drawn
    # light: hard dawn from the flap side, cold; the lantern is the only warm light
    sun((62, 0, 55), 3.6, (0.78, 0.84, 0.95))
    area((-2.2, -2.6, 2.4), (0, 0.4, 1.2), 90, (0.75, 0.8, 0.85), 2.0)
    area((1.2, -2.2, 2.3), (0, 0.8, 1.2), 70, (0.8, 0.82, 0.78), 2.5)
    # figures: both stand behind the table, facing the camera, leaning over the map
    elian = import_figure(a, st, "elian", (-0.5, 0.78, 0.0), 5, (0.82, 0.8, 0.72), scale=1.04)
    pose_bones(elian, [("spine_01", "X", 18), ("spine_02", "X", 14), ("neck_01", "X", -12), ("head", "X", 6)])
    ik_hand(elian, "r", (-0.7, 0.2, 0.95))
    ik_hand(elian, "l", (-0.3, 0.12, 0.95))
    dress(st, elian, "cap", None)
    mira = import_figure(a, st, "mira", (0.62, 0.84, 0.0), -12, (0.8, 0.8, 0.72), scale=0.95)
    pose_bones(mira, [("spine_01", "X", 20), ("spine_02", "X", 12), ("neck_01", "X", -10), ("head", "Z", 8)])
    ik_hand(mira, "r", (0.45, 0.2, 0.95))
    ik_hand(mira, "l", (0.85, 0.3, 0.93))
    dress(st, mira, "headset", None)
    camera((0.55, -1.7, 1.28), (0.1, 0.6, 1.22), 35, roll=-2.5)


def build_radio(a, st):
    """Panel 2: Mira at the field radio, handset to her ear; Captain Elian's shoulder soft in the foreground."""
    world((0.18, 0.2, 0.2), (0.35, 0.33, 0.27), 0.35)
    canvas = mat("canvas", (0.36, 0.34, 0.25), rough=1.0, dirt=0.55, scale=25)
    wood = mat("wood", (0.27, 0.2, 0.13), rough=0.9, dirt=0.6, scale=14)
    metal = mat("metal", (0.14, 0.15, 0.13), rough=0.5, metal=0.6, dirt=0.4, scale=30)
    st.add(box("wall", (8, 0.05, 4), (0, 2.0, 2.0), canvas), "bg")
    st.add(plane("floor", 12, 12, (0, 0, 0), mat("ground", (0.18, 0.16, 0.11), rough=1.0, dirt=0.8, scale=9)), "bg")
    st.add(box("board", (1.6, 0.04, 1.1), (-0.9, 1.9, 1.9), wood), "bg")
    st.add(box("board_map", (1.3, 0.02, 0.85), (-0.9, 1.87, 1.9), textured("map2", map_image("map2", seed=5))), "bg")
    # radio set on an ammo crate: a metal case with dials, a speaker grille, a battery, cables, a whip aerial
    st.add(box("crate", (0.9, 0.55, 0.5), (0.55, 1.2, 0.25), wood), "bg")
    st.add(box("radio", (0.62, 0.34, 0.34), (0.55, 1.2, 0.67), metal), "bg")
    for i, x in enumerate((0.38, 0.55, 0.72)):
        st.add(cyl(f"dial{i}", 0.04, 0.03, (x, 1.02, 0.7), mat("knob", (0.05, 0.05, 0.05), rough=0.4), rot=(90, 0, 0)), "bg")
    st.add(box("panel", (0.5, 0.012, 0.1), (0.55, 1.026, 0.78), mat("scale", (0.55, 0.5, 0.35), rough=0.6,
                                                             emit=(0.8, 0.55, 0.25), strength=2.0)), "bg")
    st.add(cyl("aerial", 0.006, 2.4, (0.8, 1.3, 1.9), metal), "bg")
    st.add(box("battery", (0.3, 0.2, 0.22), (0.1, 1.3, 0.62), mat("batt", (0.12, 0.14, 0.1), rough=0.6), rot=(0, 0, 12)), "bg")
    # lantern behind the radio, the warm accent
    st.add(cyl("lantern", 0.07, 0.2, (1.3, 1.5, 1.5), mat("lantern", (0.9, 0.6, 0.25), emit=(1.0, 0.6, 0.25), strength=14)), "bg")
    st.add(point((1.3, 1.5, 1.5), 170, (1.0, 0.6, 0.28), radius=0.07), "bg")
    sun((70, 0, -55), 3.4, (0.75, 0.82, 0.95))
    area((-2.0, -2.5, 2.0), (0, 1.0, 1.4), 110, (0.7, 0.75, 0.8), 2.0)
    mira = import_figure(a, st, "mira", (-0.3, 0.9, 0.0), 60, (0.8, 0.8, 0.72), scale=0.95)
    pose_bones(mira, [("spine_01", "X", 8), ("neck_01", "X", -4), ("head", "Z", 12)])
    ik_hand(mira, "l", (-0.24, 1.0, 1.6))  # handset to the ear
    ik_hand(mira, "r", (0.28, 1.0, 0.86))  # on the radio
    dress(st, mira, "headset", None)
    # nearest layer: the dark edge of the canvas and a hanging cable at the frame edge
    st.add(box("fg_canvas", (0.5, 0.05, 3.2), (-0.78, -0.6, 1.4), mat("fgcanvas", (0.12, 0.12, 0.09), rough=1.0, dirt=0.5, scale=20), rot=(0, 0, 14)), "fg")
    st.add(cyl("fg_cable", 0.012, 2.4, (0.62, -0.5, 1.5), mat("cable", (0.04, 0.04, 0.03))), "fg")
    camera((0.1, -1.7, 1.35), (0.1, 1.0, 1.25), 42, roll=3.0)


def build_junction(a, st):
    """Panel 3: the ridge above the junction: the hostile camp in the valley, smoke, the road east into the hills,
    Captain Elian seen from behind with the folded map."""
    world((0.30, 0.31, 0.32), (0.62, 0.56, 0.44), 1.0, glow=(0.78, 0.55, 0.32))
    # ground: a grid built from numpy heights, with the painted ground picture on it
    nx, ny = 240, 240
    gx = np.linspace(LAND_X[0], LAND_X[1], nx)
    gy = np.linspace(LAND_Y[0], LAND_Y[1], ny)
    X, Y = np.meshgrid(gx, gy)
    Z = land_height(X, Y)
    verts = [(float(X[j, i]), float(Y[j, i]), float(Z[j, i])) for j in range(ny) for i in range(nx)]
    faces = [(j * nx + i, j * nx + i + 1, (j + 1) * nx + i + 1, (j + 1) * nx + i) for j in range(ny - 1) for i in range(nx - 1)]
    me = bpy.data.meshes.new("land")
    me.from_pydata(verts, [], faces)
    me.update()
    uv = me.uv_layers.new(name="UVMap")
    for poly in me.polygons:
        for li in poly.loop_indices:
            vi = me.loops[li].vertex_index
            uv.data[li].uv = ((verts[vi][0] - LAND_X[0]) / (LAND_X[1] - LAND_X[0]), (verts[vi][1] - LAND_Y[0]) / (LAND_Y[1] - LAND_Y[0]))
    g = bpy.data.objects.new("land", me)
    bpy.context.collection.objects.link(g)
    st.add(put(g, textured("ground", ground_image("ground"), rough=1.0)), "bg")
    # camp: tents, crates, a fire and smoke
    tent_m = mat("tent", (0.30, 0.31, 0.24), rough=1.0, dirt=0.5)
    cx, cy = CAMP
    z0 = float(land_height(cx, cy))
    for i, (dx, dy, s, r) in enumerate(((0, 0, 1.0, 10), (9, 5, 0.8, -20), (-8, 7, 0.9, 30), (4, -9, 0.8, 80), (-13, -3, 0.7, 5))):
        st.add(cone(f"camp_tent{i}", 3.0 * s, 0.0, 2.6 * s, (cx + dx, cy + dy, z0 + 1.3 * s), tent_m, rot=(0, 0, r + 45)), "bg")
    st.add(box("camp_truck", (1.9, 4.2, 1.8), (cx + 14, cy + 11, z0 + 0.9), mat("truck", (0.16, 0.17, 0.13), rough=0.9), rot=(0, 0, 40)), "bg")
    fire = mat("fire", (1, 0.5, 0.2), emit=(1.0, 0.45, 0.15), strength=30)
    st.add(sphere("fire", 0.6, (cx + 2, cy - 4, z0 + 0.4), fire), "bg")
    st.add(point((cx + 2, cy - 4, z0 + 2.0), 6000, (1.0, 0.5, 0.2), radius=0.5), "bg")
    smoke = mat("smoke", (0.33, 0.32, 0.30), rough=1.0, dirt=0.6, scale=6)
    rng_s = np.random.default_rng(5)
    for i in range(34):
        t = i / 33.0
        r = 1.2 + 4.0 * t + rng_s.uniform(0, 1.2)
        st.add(sphere(f"smoke{i}", r, (cx + 2 + 14 * t * t + rng_s.uniform(-1.5, 1.5), cy - 4 + 5 * t + rng_s.uniform(-1.5, 1.5),
                                       z0 + 3 + 38 * t + rng_s.uniform(-1, 1)), smoke, scale=(1.0, 1.0, 0.85)), "bg")
    # low, hard morning sun from the left, cold white; the fire is the only warm accent
    sun((38, 0, 105), 6.0, (0.9, 0.86, 0.78))
    # figures: Elian from behind, on the ridge in the left foreground, map and hand at his brow; Mira a few paces back
    elian = import_figure(a, st, "elian", (-0.3, 1.2, -0.2), 180 + 8, (0.82, 0.8, 0.72), scale=1.04)
    pose_bones(elian, [("spine_01", "X", -4), ("head", "Z", -15)])
    ik_hand(elian, "r", (-0.1, 1.55, 1.62))
    ik_hand(elian, "l", (-0.55, 1.5, 1.1))
    dress(st, elian, "cap", None)
    # foreground: rocks and dead grass at the bottom of the frame
    rockm = mat("rock", (0.22, 0.21, 0.17), rough=1.0, dirt=0.7, scale=12)
    for i, (x, y, s) in enumerate(((-3.4, -0.4, 0.3), (2.6, -0.55, 0.35), (-0.9, -1.2, 0.2), (3.6, 0.3, 0.4))):
        st.add(sphere(f"rock{i}", s, (x, y, -0.15 + s * 0.2), rockm, scale=(1.3, 1.0, 0.7)), "fg")
    grass = mat("grass", (0.20, 0.19, 0.11), rough=1.0)
    rng = np.random.default_rng(7)
    for i in range(46):
        x, y = rng.uniform(-3.4, 3.4), rng.uniform(-1.4, -0.3)
        hgt = rng.uniform(0.5, 1.4)
        st.add(cone(f"blade{i}", 0.012, 0.0, hgt, (x, y, hgt / 2 - 0.05), grass, rot=(rng.uniform(-14, 14), rng.uniform(-14, 14), 0), verts=3), "fg")
    camera((0.6, -4.2, 1.0), (0.0, 60.0, -1.8), 38, roll=-3.0)


# ----------------------------------------------------------------------------------------------- rendering
def setup_render(a):
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    s.cycles.device = "CPU"
    s.cycles.samples = a.samples
    s.cycles.use_denoising = False  # this Blender build has no OpenImageDenoise; the Kuwahara filter smooths the noise
    s.cycles.sample_clamp_indirect = 3.0
    s.cycles.sample_clamp_direct = 12.0
    s.render.resolution_x, s.render.resolution_y = a.w, a.h
    s.render.resolution_percentage = 100
    s.render.image_settings.file_format = "PNG"
    s.render.image_settings.color_mode = "RGBA"
    s.render.image_settings.compression = 60
    s.view_settings.view_transform = "Standard"
    s.view_settings.exposure = LOOK["exposure"]
    s.render.use_freestyle = not NO_LINES
    vl = s.view_layers[0]
    vl.use_freestyle = not NO_LINES
    fs = vl.freestyle_settings
    fs.as_render_pass = True
    fs.crease_angle = math.radians(140)
    ls = fs.linesets[0] if fs.linesets else fs.linesets.new("ink")
    ls.select_silhouette = True
    ls.select_border = True
    ls.select_crease = True
    ls.select_by_visibility = True
    ls.select_by_collection = True
    ls.visibility = "VISIBLE"
    s.render.line_thickness_mode = "ABSOLUTE"
    s.render.line_thickness = LOOK["line_px"] * a.h / 1080.0
    if ls.linestyle is None:
        ls.linestyle = bpy.data.linestyles.new("ink")
    lst = ls.linestyle
    lst.color = LOOK["line_color"]
    lst.alpha = 0.92
    lst.thickness = 1.0
    lst.thickness_position = "CENTER"
    s.render.use_motion_blur = False
    return ls


def setup_compositor(a):
    s = bpy.context.scene
    s.use_nodes = True
    nt = s.node_tree
    nt.nodes.clear()
    n = nt.nodes
    rl = n.new("CompositorNodeRLayers")
    conv = n.new("CompositorNodePremulKey")
    conv.mapping = "PREMUL_TO_STRAIGHT"
    kuw = n.new("CompositorNodeKuwahara")
    kuw.variation = "ANISOTROPIC"
    kuw.size = max(2, round(LOOK["kuwahara_size"] * a.h / 1080.0))
    hs = n.new("CompositorNodeHueSat")
    hs.inputs["Saturation"].default_value = LOOK["saturation"]
    bc = n.new("CompositorNodeBrightContrast")
    bc.inputs["Contrast"].default_value = LOOK["contrast"] * 100.0
    bc.use_premultiply = False
    tex = bpy.data.textures.new("grain", "NOISE")
    tn = n.new("CompositorNodeTexture")
    tn.texture = tex
    grain = n.new("CompositorNodeMixRGB")
    grain.blend_type = "OVERLAY"
    grain.inputs["Fac"].default_value = LOOK["grain"]
    sa = n.new("CompositorNodeSetAlpha")
    sa.mode = "REPLACE_ALPHA"
    back = n.new("CompositorNodePremulKey")
    back.mapping = "STRAIGHT_TO_PREMUL"
    ao = n.new("CompositorNodeAlphaOver")
    comp = n.new("CompositorNodeComposite")
    L = nt.links.new
    L(rl.outputs["Image"], conv.inputs["Image"])
    L(conv.outputs["Image"], kuw.inputs["Image"])
    L(kuw.outputs["Image"], hs.inputs["Image"])
    L(hs.outputs["Image"], bc.inputs["Image"])
    L(bc.outputs["Image"], grain.inputs[1])
    L(tn.outputs["Color"], grain.inputs[2])
    L(grain.outputs["Image"], sa.inputs["Image"])
    L(rl.outputs["Alpha"], sa.inputs["Alpha"])
    L(sa.outputs["Image"], back.inputs["Image"])
    L(back.outputs["Image"], ao.inputs[1])
    if NO_LINES:
        ao.inputs[2].default_value = (0, 0, 0, 0)
    else:
        L(rl.outputs["Freestyle"], ao.inputs[2])
    L(ao.outputs["Image"], comp.inputs["Image"])
    return nt


def render_layers(a, st, ls, panel_no, name, layers, times):
    s = bpy.context.scene
    colls = {}
    for lay in ("bg", "chars", "fg"):
        c = bpy.data.collections.new(f"lay_{lay}")
        s.collection.children.link(c)
        colls[lay] = c
    for o, lay in st.layer_of.items():
        for old in list(o.users_collection):
            old.objects.unlink(o)
        colls[lay].objects.link(o)
    for lay in layers:
        t0 = time.time()
        for o, ol in st.layer_of.items():
            o.visible_camera = ol == lay
            o.is_holdout = lay == "chars" and ol in ("bg", "fg")
            if lay == "chars" and ol in ("bg", "fg"):
                o.visible_camera = True
            if o.type == "LIGHT":
                o.visible_camera = True
        # lights were put in the "bg" list but they are not geometry
        ls.collection = colls[lay]
        s.render.film_transparent = lay != "bg"
        # compositor picks nothing else: the layer decides the alpha
        path = os.path.join(a.out, f"p{panel_no}_{name}_{lay}.png")
        s.render.filepath = path
        bpy.ops.render.render(write_still=True)
        dt = time.time() - t0
        print(f"RENDERTIME panel {panel_no} {name} {lay}: {dt:.1f} s", flush=True)
        times.append((panel_no, name, lay, dt))


def main():
    a = args()
    os.makedirs(a.out, exist_ok=True)
    wanted = list(PANELS) if a.panel == "all" else [int(a.panel)]
    layers = a.layers.split(",")
    times = []
    for no in wanted:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        ls = setup_render(a)
        setup_compositor(a)
        st = Stage()
        {1: build_table, 2: build_radio, 3: build_junction}[no](a, st)
        for o in bpy.data.objects:
            if o.type == "LIGHT" and o not in st.layer_of:
                st.layer_of[o] = "bg"
        render_layers(a, st, ls, no, PANELS[no], layers, times)
    if a.times:
        with open(a.times, "a") as f:
            for no, name, lay, dt in times:
                f.write(f"{no} {name} {lay} {dt:.1f}\n")


main()
