"""Builds the parts of the Meridian heavy tank from its design sheet (WP11.8-0).

`build_parts(sheet, lod)` returns the meshes of `hull`, `turret` and `barrel`, each in its own
node's frame (the origin of a part is its pivot, like set v5): the turret yaws about its local +Y,
the barrel pitches about its local +Z. `lod` is the dict of the sheet's `lod` list; the three
levels come from the same numbers with fewer segments and details, so their silhouettes agree.
Pieces keep their names across levels (`hull.wheel2` is the same wheel in LOD0 and LOD1), which is
what lets one texture atlas serve all three.
"""
import numpy as np

from bk_mesh import Mesh, cylinder, mirror_z, prism, rbox, rrect_loft, slab_xz, stadium


def _wheels(sheet, lod):
    w = sheet["hull"]["wheel"]
    t = sheet["hull"]["track"]
    out = Mesh()
    if lod["wheels"] <= 0 or lod["wheel_sides"] <= 0:
        return out
    n = lod["wheels"]
    step = w["x_step"] * 5 / max(n - 1, 1)
    width = w["z_out"] - (t["z_out"] - 0.04)
    zc = w["z_out"] - width / 2
    for i in range(n):
        x = w["x_first"] + i * step
        out.add(cylinder("z", (x, w["y"], zc), width, w["radius"], lod["wheel_sides"], "rim", f"hull.wheel{i}"))
    sp, idl = w["sprocket"], w["idler"]
    out.add(cylinder("z", (sp["x"], t["y0"] + t["r"], zc), width, sp["radius"], lod["wheel_sides"], "metal", "hull.sprocket"))
    out.add(cylinder("z", (idl["x"], t["y0"] + t["r"], zc), width, idl["radius"], lod["wheel_sides"], "metal", "hull.idler"))
    r = sheet["hull"]["roller"]
    for i in range(lod["rollers"]):
        x = r["x_first"] + i * r["x_step"]
        out.add(cylinder("z", (x, r["y"], t["z_out"] - 0.05), 0.2, r["radius"], max(lod["wheel_sides"] - 4, 6), "rubber", f"hull.roller{i}"))
    return out


def _side(sheet, lod):
    """Everything of one side (the +Z side) that is mirrored to the other."""
    h = sheet["hull"]
    t = h["track"]
    poly = stadium(t["x0"], t["x1"], t["y0"], t["y1"], t["r"], lod["track_k"])
    out = prism(poly, t["z_in"], t["z_out"], t["chamfer"] if lod["track_chamfer"] else 0.0, "rubber", "hull.track")
    out.add(_wheels(sheet, lod))
    if lod["fender"]:
        f = h["fender"]
        cf, cr = f["front_cut"], f["rear_cut"]
        poly = [(f["x0"] + cr, f["z0"]), (f["x1"] - cf, f["z0"]), (f["x1"], f["z0"] + cf), (f["x1"], f["z1"] - cf),
                (f["x1"] - cf, f["z1"]), (f["x0"] + cr, f["z1"]), (f["x0"], f["z1"] - cr), (f["x0"], f["z0"] + cr)]
        out.add(slab_xz(poly, f["y0"], f["y1"], "paint2", "hull.fender"))
    if lod["skirts"] != "none":
        s = h["skirt"]
        panels = s["panels"] if lod["skirts"] == "panels" else [[s["panels"][0][0], s["panels"][-1][1]]]
        for i, (x0, x1) in enumerate(panels):
            out.add(rbox(x0, x1, s["y0"], s["y1"], s["z0"], s["z1"], f"hull.skirt{i}", r=s["r"],
                         ch=s["chamfer"] if lod["skirts"] == "panels" else 0.0, k=1, zone="paint"))
    return out


def _hull(sheet, lod):
    h = sheet["hull"]
    out = rrect_loft([h["stations"][i] for i in lod["hull_idx"]], 0.3, lod["k"], "paint", "hull.body")
    side = _side(sheet, lod)
    out.add(side)
    out.add(mirror_z(side))
    if lod["details"]:
        d = h["deck_louvres"]
        for i in range(d["count"]):
            x = d["x0"] + (d["x1"] - d["x0"]) * i / (d["count"] - 1)
            out.add(rbox(x - 0.06, x + 0.06, d["y"] - 0.02, d["y"] + d["height"], -d["width"] / 2, d["width"] / 2,
                         f"hull.louvre{i}", r=0.015, zone="dark"))
        e = h["exhausts"]
        for j, sgn in enumerate((-1, 1)):
            out.add(cylinder("x", (e["x"], e["y"], sgn * e["z"]), e["length"], e["radius"], lod["sides"], "dark", f"hull.exhaust{j}", ch=0.02))
        dh = h["driver_hatch"]
        out.add(cylinder("y", (dh["x"], dh["y"], dh["z"]), dh["height"], dh["radius"], lod["sides"], "paint2", "hull.driver_hatch", ch=0.025))
        lp = h["lamps"]
        for j, sgn in enumerate((-1, 1)):
            out.add(rbox(lp["x"] - 0.04, lp["x"] + 0.06, lp["y"] - lp["size"] / 2, lp["y"] + lp["size"] / 2,
                         sgn * lp["z"] - lp["size"], sgn * lp["z"] + lp["size"], f"hull.lamp{j}", zone="glass"))
    return out


def _turret(sheet, lod):
    t = sheet["turret"]
    out = rrect_loft([t["stations"][i] for i in lod["turret_idx"]], 0.4, lod["k"] + (1 if lod["k"] >= 2 else 0), "paint", "turret.body")
    m = t["mantlet"]
    out.add(rbox(m["x0"], m["x1"], m["y0"], m["y1"], -m["hw"], m["hw"], "turret.mantlet", r=m["r"], k=lod["k"], zone="paint2"))
    if lod["details"]:
        c = t["cupola"]
        out.add(cylinder("y", (c["x"], c["y"], c["z"]), c["height"], c["radius"], lod["sides"], "paint2", "turret.cupola", ch=0.04))
        out.add(cylinder("y", (c["x"], c["y"] + c["height"] / 2, c["z"]), 0.05, c["hatch_radius"], lod["sides"], "dark", "turret.cupola_lid"))
        out.add(rbox(c["x"] + 0.18, c["x"] + 0.34, c["y"] - 0.02, c["y"] + 0.14, c["z"] - 0.14, c["z"] + 0.14, "turret.periscope", zone="glass"))
        lh = t["loader_hatch"]
        out.add(rbox(lh["x0"], lh["x1"], lh["y0"], lh["y1"], lh["z0"], lh["z1"], "turret.loader_hatch", r=0.02, ch=0.05, zone="paint2"))
        st = t["stowage"]
        out.add(rbox(st["x0"], st["x1"], st["y0"], st["y1"], -st["hw"], st["hw"], "turret.stowage", r=st["r"], ch=0.06, zone="paint2"))
        sl = t["smoke_launchers"]
        for j, sgn in enumerate((-1, 1)):
            for i in range(sl["count"]):
                out.add(cylinder("x", (sl["x"], sl["y"] + i * sl["step"] * 0.5, sgn * (sl["z"] + i * sl["step"] * 0.25)),
                                 sl["length"], sl["radius"], 6, "dark", f"turret.smoke{j}{i}"))
        a = t["antenna"]
        out.add(cylinder("y", (a["x"], a["y"] + a["height"] / 2, a["z"]), a["height"], a["radius"], 4, "dark", "turret.antenna", r_end=a["radius"] * 0.5))
    return out


def _barrel(sheet, lod):
    b = sheet["barrel"]
    out = Mesh()
    sides = lod["sides"]
    for j, sgn in enumerate((-1, 1)):
        z = sgn * b["gun_z"]
        out.add(cylinder("x", ((b["x0"] + b["x1"]) / 2, 0, z), b["x1"] - b["x0"], b["radius"], sides, "metal", f"barrel.tube{j}"))
        if lod["brake"]:
            sl = b["sleeve"]
            out.add(cylinder("x", ((sl["x0"] + sl["x1"]) / 2, 0, z), sl["x1"] - sl["x0"], sl["radius"], sides, "paint2", f"barrel.sleeve{j}"))
            br = b["brake"]
            out.add(cylinder("x", ((br["x0"] + br["x1"]) / 2, 0, z), br["x1"] - br["x0"], br["radius"], sides, "metal", f"barrel.brake{j}",
                             ch=0.03 if lod["details"] else 0.0))
        if lod["details"]:
            ex = b["extractor"]
            out.add(cylinder("x", ((ex["x0"] + ex["x1"]) / 2, 0, z), ex["x1"] - ex["x0"], ex["radius"], sides, "metal", f"barrel.extractor{j}"))
    return out


def build_parts(sheet, lod):
    """The meshes of hull, turret and barrel, each in its own node's frame."""
    return {"hull": _hull(sheet, lod), "turret": _turret(sheet, lod), "barrel": _barrel(sheet, lod)}


def part_offsets(sheet):
    """The translation of each part's node from the model origin: the hull at the origin, the turret
    on the hull, the barrel on the turret."""
    t = np.array(sheet["turret"]["pivot"], float)
    b = np.array(sheet["barrel"]["pivot"], float)
    return {"hull": np.zeros(3), "turret": t, "barrel": t + b}
