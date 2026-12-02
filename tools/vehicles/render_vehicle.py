"""Review renders and the silhouette sheet of vehicle GLBs (WP11.8-0).

    blender -b --factory-startup -P tools/vehicles/render_vehicle.py -- --out-dir <dir>
        --model new=<file.glb> [--model a2=<file.glb> --model v5=<set_v5 file>] [--only new]

Cycles on the CPU, an own scene (a sun, a grey sky, a sand-coloured ground), LOD0 only. The player
colour is applied the way the engine does it (see `team_composite`): texels with alpha < 255 take
the player colour times the brightness of the texel. A model without a texture (set v5) is drawn
from its vertex colours times the material colour, its `team` material in the player colour.

Writes, per model: `<name>_three_quarter.png`, `<name>_top_colours.png` (the four player colours
from above) and `<name>_game_zoom.png` (about 30 px long, nearest-neighbour upscaled); and for all
models together `compare_three_quarter.png`, `compare_game_zoom.png`; and per model the silhouette
sheet `<name>_silhouette.png` (top and side, black on white, with a metre grid and the footprint).
"""
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "blender_kit"))

import numpy as np  # noqa: E402

import bk_glb  # noqa: E402
from bk_png import png_bytes  # noqa: E402
from bk_raster import box_downscale, render_ortho  # noqa: E402

PLAYER_COLOURS = [("red", (214, 40, 40)), ("blue", (40, 100, 235)), ("yellow", (245, 205, 40)), ("magenta", (200, 60, 210))]
GROUND_SRGB = (112, 100, 78)


def srgb_to_lin(c):
    c = np.asarray(c, float)
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def lin_to_srgb(c):
    c = np.clip(np.asarray(c, float), 0, 1)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def team_composite(rgba, colour):
    """The picture of a base-colour image with the player colour in its mask (docs/conventions.md,
    "Team mask in the texture"): mask = 1 - alpha, the colour is multiplied by the texel's Rec. 709
    luminance in linear light."""
    lin = srgb_to_lin(rgba[..., :3] / 255.0)
    lum = lin @ np.array([0.2126, 0.7152, 0.0722])
    m = 1.0 - rgba[..., 3] / 255.0
    team = srgb_to_lin(np.array(colour) / 255.0)[None, None, :] * lum[..., None]
    out = lin * (1 - m[..., None]) + team * m[..., None]
    return np.round(lin_to_srgb(out) * 255).astype(np.uint8)


def image_of(j, blob, material_index):
    """The decoded base-colour image of a material (RGBA uint8, top row first), or None."""
    mat = j["materials"][material_index]
    tex = mat.get("pbrMetallicRoughness", {}).get("baseColorTexture")
    if tex is None:
        return None
    view = j["bufferViews"][j["images"][j["textures"][tex["index"]]["source"]]["bufferView"]]
    raw = blob[view["byteOffset"]:view["byteOffset"] + view["byteLength"]]
    import bpy

    tmp = os.path.join(os.environ.get("TEMP", "."), "vk_decode.png")
    open(tmp, "wb").write(raw)
    img = bpy.data.images.load(tmp)
    img.colorspace_settings.name = "Non-Color"
    w, h = img.size
    px = np.empty(w * h * 4, np.float32)
    img.pixels.foreach_get(px)
    bpy.data.images.remove(img)
    return np.round(px.reshape(h, w, 4)[::-1] * 255).astype(np.uint8)


def gl_to_b(p):
    """glTF (x, y up, z right) to Blender (x, -z, y up): a proper rotation, so triangle winding is kept."""
    p = np.asarray(p, float)
    return np.stack([p[..., 0], -p[..., 2], p[..., 1]], axis=-1)


class Model:
    def __init__(self, name, path):
        self.name = name
        self.path = path
        self.j, self.blob, self.meshes = bk_glb.level_meshes(path, 0)
        self.textured = any(image_of_cached(self, m["material"]) is not None for m in self.meshes)

    def bounds(self):
        allp = np.vstack([m["pos"] for m in self.meshes])
        return allp.min(axis=0), allp.max(axis=0)


_IMG_CACHE = {}


def image_of_cached(model, mi):
    key = (model.path, mi)
    if key not in _IMG_CACHE:
        _IMG_CACHE[key] = image_of(model.j, model.blob, mi)
    return _IMG_CACHE[key]


def add_model(bpy, model, colour, offset, tmpdir):
    """Create Blender objects for `model` at `offset` (glTF axes) with the player `colour`."""
    texture = None
    if model.textured:
        base = image_of_cached(model, model.meshes[0]["material"])
        comp = team_composite(base, colour)
        rgba = np.concatenate([comp, np.full(comp.shape[:2] + (1,), 255, np.uint8)], axis=-1)
        path = os.path.join(tmpdir, f"_tex_{model.name}_{colour[0]}_{colour[1]}_{colour[2]}.png")
        open(path, "wb").write(png_bytes(rgba))
        texture = bpy.data.images.load(path)
        texture.colorspace_settings.name = "sRGB"
    mat = bpy.data.materials.new(f"{model.name}_mat")
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 0.85
    bsdf.inputs["Specular IOR Level"].default_value = 0.15
    if texture is not None:
        tn = nt.nodes.new("ShaderNodeTexImage")
        tn.image = texture
        tn.interpolation = "Linear"
        nt.links.new(tn.outputs["Color"], bsdf.inputs["Base Color"])
    else:
        an = nt.nodes.new("ShaderNodeAttribute")
        an.attribute_name = "col"
        nt.links.new(an.outputs["Color"], bsdf.inputs["Base Color"])
    for k, m in enumerate(model.meshes):
        pos = gl_to_b(m["pos"] + np.array(offset))
        mesh = bpy.data.meshes.new(f"{model.name}_{k}")
        mesh.from_pydata([tuple(p) for p in pos], [], [tuple(t) for t in m["tri"]])
        mesh.update()
        mesh.shade_smooth()
        mesh.normals_split_custom_set_from_vertices([tuple(n) for n in gl_to_b(m["nrm"])])
        if texture is not None:
            uvl = mesh.uv_layers.new(name="UV")
            li = np.empty(len(mesh.loops), np.int32)
            mesh.loops.foreach_get("vertex_index", li)
            uvl.data.foreach_set("uv", np.column_stack([m["uv"][li, 0], 1.0 - m["uv"][li, 1]]).reshape(-1))
        else:
            mi = m["material"]
            mat_j = model.j["materials"][mi]
            factor = np.array(mat_j["pbrMetallicRoughness"].get("baseColorFactor", [1, 1, 1, 1])[:3])
            col = m["col"][:, :3] if m["col"] is not None else np.ones((len(pos), 3))
            if mat_j["name"] == "team":
                lin = srgb_to_lin(np.array(colour) / 255.0)
                rgb = np.tile(lin, (len(pos), 1))
            else:
                rgb = factor[None, :] * col
            ca = mesh.color_attributes.new("col", "FLOAT_COLOR", "POINT")
            ca.data.foreach_set("color", np.column_stack([rgb, np.ones(len(pos))]).reshape(-1))
        obj = bpy.data.objects.new(f"{model.name}_{k}", mesh)
        obj.data.materials.append(mat)
        bpy.context.scene.collection.objects.link(obj)


def setup_scene(bpy, res, samples, ortho_scale=None):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    sc.cycles.device = "CPU"
    sc.cycles.samples = samples
    sc.cycles.use_denoising = True
    sc.view_settings.view_transform = "Standard"
    sc.render.resolution_x, sc.render.resolution_y = res
    sc.render.resolution_percentage = 100
    sc.render.image_settings.file_format = "PNG"
    sc.render.image_settings.color_mode = "RGB"
    world = bpy.data.worlds.new("sky")
    world.use_nodes = True
    bg = world.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (0.62, 0.68, 0.76, 1.0)
    bg.inputs["Strength"].default_value = 0.9
    sc.world = world
    # ground
    mesh = bpy.data.meshes.new("ground")
    s = 60.0
    mesh.from_pydata([(-s, -s, 0), (s, -s, 0), (s, s, 0), (-s, s, 0)], [], [(0, 1, 2, 3)])
    g = bpy.data.objects.new("ground", mesh)
    gm = bpy.data.materials.new("ground")
    gm.use_nodes = True
    gm.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = tuple(srgb_to_lin(np.array(GROUND_SRGB) / 255.0)) + (1,)
    gm.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 1.0
    g.data.materials.append(gm)
    sc.collection.objects.link(g)
    # sun from the front left, high
    sun = bpy.data.lights.new("sun", "SUN")
    sun.energy = 2.8
    sun.angle = math.radians(4)
    so = bpy.data.objects.new("sun", sun)
    L = np.array([0.35, 0.55, 0.75])
    L /= np.linalg.norm(L)
    from mathutils import Vector

    so.rotation_euler = Vector(tuple(-L)).to_track_quat("-Z", "Y").to_euler()
    sc.collection.objects.link(so)
    return sc


def camera(bpy, sc, target, direction, dist, ortho_scale=None, lens=50.0):
    from mathutils import Vector

    cam = bpy.data.cameras.new("cam")
    co = bpy.data.objects.new("cam", cam)
    d = np.array(direction, float)
    d /= np.linalg.norm(d)
    t = np.array(target, float)
    co.location = tuple(t + d * dist)
    if abs(d[2]) > 0.999:
        co.rotation_euler = (0, 0, 0)
    else:
        co.rotation_euler = Vector(tuple(-d)).to_track_quat("-Z", "Y").to_euler()
    if ortho_scale:
        cam.type = "ORTHO"
        cam.ortho_scale = ortho_scale
    else:
        cam.lens = lens
    sc.collection.objects.link(co)
    sc.camera = co


def render(bpy, path):
    bpy.context.scene.render.filepath = path
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(path)
    w, h = img.size
    px = np.empty(w * h * 4, np.float32)
    img.pixels.foreach_get(px)
    bpy.data.images.remove(img)
    return np.round(px.reshape(h, w, 4)[::-1, :, :3] * 255).astype(np.uint8)


def shot(bpy, models, colours, view, res, samples, tmpdir):
    """One picture of `models` (a list of Model) in a row, `colours` the player colour of each."""
    sc = setup_scene(bpy, res, samples)
    spacing = 7.6
    n = len(models)
    offs = [(-(n - 1) * spacing / 2 + i * spacing if view in ("compare", "compare_game") else 0.0) for i in range(n)]
    for m, c, ox in zip(models, colours, offs):
        add_model(bpy, m, c, (ox, 0.0, 0.0), tmpdir)
    lo, hi = models[0].bounds()
    centre = gl_to_b(np.array([0.3, 1.1, 0.0]))
    if view == "three_quarter":
        camera(bpy, sc, centre, (0.62, -0.62, 0.50), 12.5, lens=50.0)
    elif view == "top":
        camera(bpy, sc, centre, (0, 0, 1), 20.0, ortho_scale=7.6)
    elif view == "game":
        camera(bpy, sc, gl_to_b(np.array([0.3, 0.9, 0.0])), (0.0, -0.5, 0.866), 30.0, ortho_scale=12.8)
    elif view == "compare":
        camera(bpy, sc, centre, (0.30, -0.80, 0.52), 14 + 8.5 * n, lens=50.0)
    elif view == "compare_game":
        camera(bpy, sc, gl_to_b(np.array([0.3, 0.9, 0.0])), (0.0, -0.5, 0.866), 40.0, ortho_scale=7.6 * n + 1.6)
    return render(bpy, os.path.join(tmpdir, "_shot.png"))


def pixelate(img, factor):
    """The picture at 1/factor of its size (box filter) and back by nearest neighbour: what the game
    screen shows at this zoom."""
    h, w, c = img.shape
    h, w = h // factor * factor, w // factor * factor
    small = np.round(box_downscale(img[:h, :w], factor)).astype(np.uint8)
    return np.repeat(np.repeat(small, factor, axis=0), factor, axis=1)


def silhouette_sheet(model, path):
    """Top and side silhouettes (black on white) with a metre grid, the 6 m footprint of
    `unit_defs.ron` (1.5 cells) and the 4 m cell lines."""
    P = np.vstack([m["pos"] for m in model.meshes])
    T = np.vstack([m["tri"] + sum(len(x["pos"]) for x in model.meshes[:i]) for i, m in enumerate(model.meshes)])
    black = np.tile(np.array([20, 20, 24, 255], np.uint8), (len(T), 1))
    scale, wpx, hpx = 100.0, 760, 420
    sheets = []
    for view in ("top", "side"):
        img = render_ortho(P, T, black, view, wpx, hpx, scale, (0.4, 1.3, 0.0), background=(250, 250, 250, 255))
        # metre grid: light lines every metre, stronger every 4 m (one cell), ground line in the side view
        for k in range(-4, 5):
            x = int(round(wpx / 2 + (k - 0.4) * scale))
            if 0 <= x < wpx:
                strong = k % 4 == 0
                img[:, x][img[:, x, 0] > 200] = (200, 120, 120, 255) if strong else (225, 225, 235, 255)
        if view == "side":
            yg = int(round(hpx / 2 + 1.3 * scale))  # Y = 0 in the picture
            img[min(yg, hpx - 1), :] = (60, 160, 60, 255)
        sheets.append(img)
    out = np.vstack([sheets[0], np.full((8, wpx, 4), 255, np.uint8), sheets[1]])
    open(path, "wb").write(png_bytes(out))


def label_gap(h, w):
    return np.full((h, w, 3), 255, np.uint8)


def main():
    argv = sys.argv[sys.argv.index("--") + 1:]
    out_dir, models, only = None, [], None
    i = 0
    while i < len(argv):
        if argv[i] == "--out-dir":
            out_dir = argv[i + 1]
        elif argv[i] == "--model":
            name, _, path = argv[i + 1].partition("=")
            models.append(Model(name, path))
        elif argv[i] == "--only":
            only = argv[i + 1]
        i += 2
    out_dir = os.path.abspath(out_dir)
    os.makedirs(out_dir, exist_ok=True)
    tmp = os.path.join(out_dir, "_tmp")
    os.makedirs(tmp, exist_ok=True)
    import bpy

    red = PLAYER_COLOURS[0][1]
    for m in models:
        silhouette_sheet(m, os.path.join(out_dir, f"{m.name}_silhouette.png"))
    todo = [m for m in models if only in (None, m.name)]
    for m in todo:
        img = shot(bpy, [m], [red], "three_quarter", (960, 600), 48, tmp)
        open(os.path.join(out_dir, f"{m.name}_three_quarter.png"), "wb").write(png_bytes(np.dstack([img, np.full(img.shape[:2], 255, np.uint8)])))
        quads = [shot(bpy, [m], [c], "top", (640, 400), 32, tmp) for _, c in PLAYER_COLOURS]
        grid = np.vstack([np.hstack(quads[:2]), np.hstack(quads[2:])])
        open(os.path.join(out_dir, f"{m.name}_top_colours.png"), "wb").write(png_bytes(np.dstack([grid, np.full(grid.shape[:2], 255, np.uint8)])))
        g = pixelate(shot(bpy, [m], [red], "game", (512, 320), 32, tmp), 8)
        open(os.path.join(out_dir, f"{m.name}_game_zoom.png"), "wb").write(png_bytes(np.dstack([g, np.full(g.shape[:2], 255, np.uint8)])))
    if len(models) > 1:
        reds = [red] * len(models)
        img = shot(bpy, models, reds, "compare", (1500, 620), 48, tmp)
        open(os.path.join(out_dir, "compare_three_quarter.png"), "wb").write(png_bytes(np.dstack([img, np.full(img.shape[:2], 255, np.uint8)])))
        w = int(round(8 * 40 * (7.6 * len(models) + 1.6) / 8)) // 8 * 8
        g = pixelate(shot(bpy, models, reds, "compare_game", (w, 320), 32, tmp), 8)
        open(os.path.join(out_dir, "compare_game_zoom.png"), "wb").write(png_bytes(np.dstack([g, np.full(g.shape[:2], 255, np.uint8)])))
    for f in os.listdir(tmp):
        os.remove(os.path.join(tmp, f))
    os.rmdir(tmp)


main()
