"""Option a2 of the plan: the unchanged set v5 geometry with the same texture step (WP11.8-0).

The set v5 tank (`assets/set_v5/meridian_heavy_tank.glb`) is read as it is: its triangles, its node
tree, its vertex colours times material colours, its `team` material. Every triangle gets its own
small isometric island in an atlas (the file has no UVs and its pieces are not separate vertex
sets), the colour of each texel is the vertex colour interpolated over the triangle, and the same
wear, rust and dirt layers as the new tank are laid over it (`vk_compose.compose` in "vertex" mode).
The `team` triangles become the team mask (alpha 0 over grey). The three levels share one image: the
islands of LOD1 and LOD2 sit beside those of LOD0.
"""
import math

import numpy as np

import bk_glb
import bk_paint
import vk_compose
from bk_mesh import Mesh, ZONE_ID
from bk_paint import HIDDEN_PATCH, face_normals, hidden_faces, lin_to_srgb01
from bk_png import png_bytes

ZONE_OF_MATERIAL = {"paint": "paint", "paint2": "paint2", "team": "team", "metal": "metal", "rubber": "rubber", "accent": "glass"}


class TriAtlas:
    """One isometric island per visible triangle, shelf-packed; same interface as `bk_paint.Atlas`."""

    def __init__(self, side, gutter=1):
        self.side, self.gutter = side, gutter
        self.layout = {}
        self.place = {}
        self.density = 0.0

    @staticmethod
    def island(p):
        """2D coordinates (3, 2) in metres of triangle `p` (3, 3): longest edge along x."""
        e = [np.linalg.norm(p[(k + 1) % 3] - p[k]) for k in range(3)]
        k = int(np.argmax(e))
        a, b, c = p[k], p[(k + 1) % 3], p[(k + 2) % 3]
        ab = b - a
        L = np.linalg.norm(ab)
        if L < 1e-9:
            return np.zeros((3, 2))
        ux = ab / L
        x = float((c - a) @ ux)
        y = math.sqrt(max(float((c - a) @ (c - a)) - x * x, 0.0))
        lay = np.array([(0.0, 0.0), (L, 0.0), (x, y)])
        out = np.zeros((3, 2))
        out[k], out[(k + 1) % 3], out[(k + 2) % 3] = lay[0], lay[1], lay[2]
        return out

    @staticmethod
    def mult(part):
        """Texel density of a level relative to LOD0: LOD1 half, LOD2 a quarter (`name#level`)."""
        return 0.5 ** int(part.split("#")[1])

    def collect(self, part, mesh):
        hid = hidden_faces(part, mesh)
        for ti, t in enumerate(mesh.T):
            if hid[ti]:
                continue
            self.layout[(part, ti)] = self.island(mesh.P[t])

    def _try(self, d):
        g, S = self.gutter, self.side
        items = []
        for key, lay in self.layout.items():
            m = self.mult(key[0])
            w = int(math.ceil(lay[:, 0].max() * d * m)) + 2 * g + 1
            h = int(math.ceil(lay[:, 1].max() * d * m)) + 2 * g + 1
            items.append((-h, -w, key, w, h))
        items.sort()
        x = y = shelf = 0
        out = {}
        for _, _, key, w, h in items:
            if w > S:
                return None
            if x + w > S:
                x, y, shelf = 0, y + shelf, 0
            if y + h > S:
                return None
            if y + h > S - HIDDEN_PATCH - 1 and x + w > S - HIDDEN_PATCH - 1:
                return None
            out[key] = (x, y)
            x += w
            shelf = max(shelf, h)
        return out

    def pack(self):
        lo, hi = 2.0, 400.0
        for _ in range(26):
            mid = (lo + hi) / 2
            if self._try(mid) is None:
                hi = mid
            else:
                lo = mid
        self.density = math.floor(lo * 100) / 100
        self.place = self._try(self.density)
        assert self.place is not None
        return self

    def corner_uv(self, part, mesh):
        hid = hidden_faces(part, mesh)
        out = np.zeros((len(mesh.T), 3, 2))
        for ti in range(len(mesh.T)):
            if hid[ti]:
                out[ti] = (self.side - HIDDEN_PATCH / 2, self.side - HIDDEN_PATCH / 2)
                continue
            ox, oy = self.place[(part, ti)]
            out[ti] = np.array([ox + self.gutter, oy + self.gutter]) + self.layout[(part, ti)] * self.density * self.mult(part)
        return out


def read_levels(path):
    """Per level: {part: Mesh with colours and corner normals}, plus the node offsets and anchors."""
    levels = []
    offsets, anchors = None, None
    for lv in range(3):
        j, blob, prims = bk_glb.level_meshes(path, lv)
        parts = {}
        for name in ("hull", "turret", "barrel"):
            P, Z, C, N, T = [], [], [], [], []
            count = 0
            off = None
            for m in prims:
                if m["node"] != name:
                    continue
                off = m["offset"]
                mat = j["materials"][m["material"]]
                factor = np.array(mat["pbrMetallicRoughness"].get("baseColorFactor", [1, 1, 1, 1])[:3])
                col = m["col"][:, :3] if m["col"] is not None else np.ones((len(m["pos"]), 3))
                P.append(m["pos"] - m["offset"])
                C.append(lin_to_srgb01(factor[None, :] * col))
                N.append(m["nrm"])
                Z.append(np.full(len(m["tri"]), ZONE_ID[ZONE_OF_MATERIAL[mat["name"]]], int))
                T.append(m["tri"] + count)
                count += len(m["pos"])
            mesh = Mesh(np.vstack(P), np.vstack(T), np.concatenate(Z))
            mesh.colours = np.vstack(C)
            mesh.Nc = np.vstack(N)[mesh.T]
            keys = np.round(mesh.P * 1e4).astype(np.int64)
            _, inv = np.unique(keys, axis=0, return_inverse=True)
            mesh.weld = inv.reshape(-1)
            parts[name] = (mesh, off)
        levels.append(parts)
        if lv == 0:
            nodes = {n["name"]: n for n in j["nodes"]}
            offsets = {k: parts[k][1] for k in parts}
            anchors = []
            for n in j["nodes"]:
                if n["name"].startswith("muzzle") or n["name"].startswith("fx_"):
                    parent = [pn["name"] for pn in j["nodes"] if "children" in pn and j["nodes"].index(n) in pn["children"]][0]
                    anchors.append((n["name"], parent, n["translation"]))
    return levels, offsets, anchors


def build(path, sheet, photos, side, out_path):
    """One atlas for the three levels (the islands of LOD1 and LOD2 sit beside those of LOD0, so the
    checker's team-mask share is measured on LOD0 alone, like for the new tank)."""
    levels, offsets_world, anchors = read_levels(path)
    atlas = TriAtlas(side)
    for lv, parts in enumerate(levels):
        for name, (mesh, off) in parts.items():
            atlas.collect(f"{name}#{lv}", mesh)
    atlas.pack()
    surf = bk_paint.Surface(side)
    for lv in (2, 1, 0):  # LOD0 last
        for pid, name in enumerate(bk_paint.PART_NAMES):
            mesh, off = levels[lv][name]
            surf.add(atlas, pid, mesh, off, sheet["paint"]["wear"]["edge_angle_deg"], 35.0, colours=mesh.colours, key=f"{name}#{lv}")
    img, cov = vk_compose.compose(surf, sheet, photos, np.zeros(int((surf.zone >= 0).sum())), atlas.density, "vertex")
    data = []
    for lv, parts in enumerate(levels):
        corner = {}
        for name, (mesh, off) in parts.items():
            uv = bk_paint.corner_uv_px(atlas, f"{name}#{lv}", mesh) / side
            corner[name] = {"pos": mesh.P[mesh.T].reshape(-1, 3), "nrm": mesh.Nc.reshape(-1, 3), "uv": uv.reshape(-1, 2), "tri": len(mesh.T)}
        data.append(corner)
    info = {"side": side, "texels_per_metre": atlas.density, "coverage": round(float(cov.mean()), 4),
            "team_share_of_covered": round(float((img[..., 3][cov] < 128).mean()), 4)}
    offsets = {k: np.array(v) for k, v in offsets_world.items()}
    return [png_bytes(img)], data, offsets, anchors, info
