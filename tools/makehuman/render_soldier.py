"""WP11.7d-0 spike: render the exported soldier GLB in an own Blender scene.

    blender -b --factory-startup --python tools/makehuman/render_soldier.py -- \
        --glb meridian_rifleman.glb --front soldier_front.png --zoom soldier_game_zoom.png

Own lighting and a plain grey ground; no third-party backdrop. The "game zoom" image
renders the figure about ZOOM_FIGURE_PX pixels tall and scales it up with nearest-neighbour.
"""

import argparse
import math
import os
import sys

import bpy
import mathutils

ZOOM_FRAME_PX = 48  # render size of the small image (square)
ZOOM_FIGURE_PX = 20  # figure height in that image
ZOOM_SCALE = 12  # nearest-neighbour upscale factor
ZOOM_PITCH_DEG = 55.0  # camera pitch from the horizon, RTS-like view
FRONT_SIZE = (512, 768)
SAMPLES = 48


def parse():
    argv = sys.argv[sys.argv.index("--") + 1 :]
    ap = argparse.ArgumentParser()
    ap.add_argument("--glb", required=True)
    ap.add_argument("--front", required=True)
    ap.add_argument("--zoom", required=True)
    a = ap.parse_args(argv)
    for k in ("glb", "front", "zoom"):
        setattr(a, k, os.path.abspath(getattr(a, k)))
    return a


def look_at(obj, target):
    d = mathutils.Vector(target) - obj.location
    obj.rotation_euler = d.to_track_quat("-Z", "Y").to_euler()


def build_scene():
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = SAMPLES
    scene.cycles.use_denoising = False
    scene.render.film_transparent = False
    scene.view_settings.view_transform = "Standard"
    world = bpy.data.worlds.new("w")
    world.use_nodes = True
    bg = world.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (0.32, 0.34, 0.36, 1.0)
    bg.inputs["Strength"].default_value = 0.8
    scene.world = world

    bpy.ops.mesh.primitive_plane_add(size=6, location=(0, 0, 0))
    ground = bpy.context.active_object
    gm = bpy.data.materials.new("ground")
    gm.use_nodes = True
    gm.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.25, 0.27, 0.2, 1.0)
    gm.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 1.0
    ground.data.materials.append(gm)

    sun = bpy.data.lights.new("sun", "SUN")
    sun.energy = 3.0
    sun.angle = math.radians(8)
    so = bpy.data.objects.new("sun", sun)
    bpy.context.collection.objects.link(so)
    so.rotation_euler = (math.radians(50), 0, math.radians(-35))
    fill = bpy.data.lights.new("fill", "AREA")
    fill.energy = 120
    fill.size = 3
    fo = bpy.data.objects.new("fill", fill)
    bpy.context.collection.objects.link(fo)
    fo.location = (-3, -2, 2.5)
    look_at(fo, (0, 0, 1))


def render(path, size, cam):
    scene = bpy.context.scene
    scene.camera = cam
    scene.render.resolution_x, scene.render.resolution_y = size
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.compression = 100
    scene.render.filepath = path
    bpy.ops.render.render(write_still=True)


def main():
    a = parse()
    bpy.ops.wm.read_factory_settings(use_empty=True)
    build_scene()
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=a.glb)
    # Only LOD0 is rendered. The file faces +X (docs/conventions.md); a quarter turn back about
    # Blender Z makes it face -Y, toward the cameras below.
    for obj in list(bpy.data.objects):
        if obj.name.startswith(("body_LOD1", "body_LOD2")):
            bpy.data.objects.remove(obj, do_unlink=True)
    for obj in bpy.data.objects:
        if obj not in before and obj.parent is None:
            obj.rotation_mode = "XYZ"
            obj.rotation_euler.z -= math.pi / 2

    cam_data = bpy.data.cameras.new("front")
    cam_data.lens = 85
    cam_data.sensor_width = 36
    cam = bpy.data.objects.new("front", cam_data)
    bpy.context.collection.objects.link(cam)
    cam.location = (0, -6.0, 0.95)
    look_at(cam, (0, 0, 0.9))
    render(a.front, FRONT_SIZE, cam)

    # game zoom: orthographic, pitched, figure ZOOM_FIGURE_PX px tall in a ZOOM_FRAME_PX frame
    zc = bpy.data.cameras.new("zoom")
    zc.type = "ORTHO"
    height = 1.75
    pitch = math.radians(ZOOM_PITCH_DEG)
    # projected height of a vertical figure under pitch is height*cos(pitch); add the body depth
    proj = height * math.cos(pitch) + 0.3 * math.sin(pitch)
    zc.ortho_scale = ZOOM_FRAME_PX / ZOOM_FIGURE_PX * proj
    zo = bpy.data.objects.new("zoom", zc)
    bpy.context.collection.objects.link(zo)
    dist = 8.0
    centre = mathutils.Vector((0, 0, 0.9))
    zo.location = centre + mathutils.Vector((0, -dist * math.cos(pitch), dist * math.sin(pitch)))
    look_at(zo, centre)
    small = a.zoom + ".small.png"
    render(small, (ZOOM_FRAME_PX, ZOOM_FRAME_PX), zo)

    img = bpy.data.images.load(small)
    w, h = img.size
    px = list(img.pixels)
    out = bpy.data.images.new("zoom_big", w * ZOOM_SCALE, h * ZOOM_SCALE, alpha=False)
    big = [0.0] * (w * h * ZOOM_SCALE * ZOOM_SCALE * 4)
    W = w * ZOOM_SCALE
    for y in range(h * ZOOM_SCALE):
        sy = y // ZOOM_SCALE
        for x in range(W):
            sx = x // ZOOM_SCALE
            si = (sy * w + sx) * 4
            di = (y * W + x) * 4
            big[di : di + 4] = px[si : si + 4]
    out.pixels = big
    out.filepath_raw = a.zoom
    out.file_format = "PNG"
    out.save()
    os.remove(small)


main()
