"""Geometry kit of the Blender kit (WP11.8a, from the vehicle pipeline of WP11.8-0): small deterministic mesh builders in numpy.

Axes: metres, +Y up, the front of the vehicle along +X, +Z to the right (docs/conventions.md).
A `Mesh` is welded points `P` (n,3), triangles `T` (m,3) and one zone id per triangle `Z` (m).
Zones say what a surface is made of (paint, rubber, ...); the painter (bk_paint, vk_compose) turns that into
colour. Nothing here is random and nothing touches the clock, so the same sheet gives the same mesh.
"""
import math

import numpy as np

ZONES = ["paint", "paint2", "metal", "rubber", "glass", "rim", "dark", "team"]
ZONE_ID = {n: i for i, n in enumerate(ZONES)}

# Every primitive is a named piece (`hull.track`, `hull.wheel3`, ...). The name gives the piece a
# texture chart, and the same name in every level of detail gives the same chart, so one atlas
# serves LOD0, LOD1 and LOD2. Ids are handed out in the order the names are first seen.
GROUPS = {}
GROUP_NAMES = []


def group(name):
    if name not in GROUPS:
        GROUPS[name] = len(GROUP_NAMES)
        GROUP_NAMES.append(name)
    return GROUPS[name]


class Mesh:
    def __init__(self, P=None, T=None, Z=None, G=None):
        self.P = np.zeros((0, 3)) if P is None else np.asarray(P, float).reshape(-1, 3)
        self.T = np.zeros((0, 3), int) if T is None else np.asarray(T, int).reshape(-1, 3)
        self.Z = np.zeros(0, int) if Z is None else np.asarray(Z, int)
        self.G = np.zeros(len(self.T), int) if G is None else np.asarray(G, int)

    def add(self, other):
        base = len(self.P)
        self.P = np.vstack([self.P, other.P])
        self.T = np.vstack([self.T, other.T + base])
        self.Z = np.concatenate([self.Z, other.Z])
        self.G = np.concatenate([self.G, other.G])
        return self

    def moved(self, dx=0.0, dy=0.0, dz=0.0):
        return Mesh(self.P + np.array([dx, dy, dz]), self.T.copy(), self.Z.copy(), self.G.copy())

    def tri_count(self):
        return len(self.T)

    def bounds(self):
        return self.P.min(axis=0), self.P.max(axis=0)


def _orient(P, T):
    """Flip every triangle whose normal points to the inside of its (convex-ish) piece."""
    if len(T) == 0:
        return T
    c = P.mean(axis=0)
    a, b, d = P[T[:, 0]], P[T[:, 1]], P[T[:, 2]]
    n = np.cross(b - a, d - a)
    out = (a + b + d) / 3 - c
    flip = (n * out).sum(axis=1) < 0
    T = T.copy()
    T[flip] = T[flip][:, [0, 2, 1]]
    return T


def loft(rings, zone, name, cap_start=True, cap_end=True):
    """Skin through `rings` (S, M, 3): quads between consecutive rings, fan caps on the ends."""
    rings = np.asarray(rings, float)
    S, M, _ = rings.shape
    P = [rings.reshape(-1, 3)]
    T = []
    for i in range(S - 1):
        for k in range(M):
            k2 = (k + 1) % M
            a, b = i * M + k, i * M + k2
            c, d = (i + 1) * M + k2, (i + 1) * M + k
            T.append((a, b, c))
            T.append((a, c, d))
    n = S * M
    for want, idx in ((cap_start, 0), (cap_end, S - 1)):
        if not want:
            continue
        P.append(rings[idx].mean(axis=0)[None, :])
        ci = n
        n += 1
        for k in range(M):
            T.append((ci, idx * M + k, idx * M + (k + 1) % M))
    P = np.vstack(P)
    T = _orient(P, np.array(T, int))
    return Mesh(P, T, np.full(len(T), ZONE_ID[zone], int), np.full(len(T), group(name), int))


def ring_rrect(hw, y0, y1, r, k):
    """Rounded rectangle in the (z, y) plane as 3D points with x = 0: half width `hw`, from `y0` to
    `y1`, corner radius `r`, `k >= 1` segments per corner (k = 1 is a chamfered rectangle). With
    `r` = 0 it is a plain rectangle of four points."""
    if r < 1e-3:
        return np.array([(0.0, y1, hw), (0.0, y1, -hw), (0.0, y0, -hw), (0.0, y0, hw)])
    r = min(r, 0.42 * 2 * hw, 0.42 * (y1 - y0))  # never a full semicircle: that makes zero-length edges
    pts = []
    corners = [(hw - r, y1 - r, 0.0), (-(hw - r), y1 - r, 90.0), (-(hw - r), y0 + r, 180.0), (hw - r, y0 + r, 270.0)]
    for cz, cy, a0 in corners:
        for s in range(k + 1):
            a = math.radians(a0 + 90.0 * s / k)
            pts.append((0.0, cy + r * math.sin(a), cz + r * math.cos(a)))
    return np.array(pts)


def ring_poly(poly, z):
    """A closed outline given in (x, y) lifted to the plane `z`."""
    poly = np.asarray(poly, float)
    return np.column_stack([poly[:, 0], poly[:, 1], np.full(len(poly), z)])


def rrect_loft(stations, r_default, k, zone, name):
    """Loft of rounded-rectangle sections along X. A station is (x, hw, y0, y1[, r])."""
    rings = []
    rs = [st[4] if len(st) > 4 else r_default for st in stations]
    rmax = max(rs)
    for st, r in zip(stations, rs):
        x, hw, y0, y1 = st[:4]
        # every ring of one loft needs the same number of points: with rounding at all, no ring
        # may fall to a point-sized radius (that would make zero-area triangles)
        r = 0.0 if rmax < 1e-3 else max(r, 0.35 * rmax)
        ring = ring_rrect(hw, y0, y1, r, k)
        ring[:, 0] = x
        rings.append(ring)
    return loft(rings, zone, name)


def rbox(x0, x1, y0, y1, z0, z1, name, r=0.0, ch=0.0, k=1, zone="paint"):
    """A box with rounded long edges (radius r, k segments) and chamfered ends (ch)."""
    hw = (z1 - z0) / 2
    ch = min(ch, 0.4 * min(y1 - y0, z1 - z0))  # a chamfer cannot be bigger than the box is thick
    r = min(r, 0.5 * min(y1 - y0, z1 - z0))
    if ch > 0:
        st = [
            (x0, hw - ch, y0 + ch, y1 - ch, max(r - ch, 0.0)),
            (x0 + ch, hw, y0, y1, r),
            (x1 - ch, hw, y0, y1, r),
            (x1, hw - ch, y0 + ch, y1 - ch, max(r - ch, 0.0)),
        ]
    else:
        st = [(x0, hw, y0, y1, r), (x1, hw, y0, y1, r)]
    return rrect_loft(st, r, k, zone, name).moved(0, 0, (z0 + z1) / 2)


def prism(poly, z0, z1, ch, zone, name):
    """Polygon given in (x, y) extruded between z0 and z1, both faces chamfered by about `ch`."""
    poly = np.asarray(poly, float)
    c = poly.mean(axis=0)
    ext = max(float(np.ptp(poly[:, 0])), float(np.ptp(poly[:, 1])))
    s = max(0.0, 1.0 - 2 * ch / ext) if ch > 0 else 1.0
    small = c + (poly - c) * s
    rings = [ring_poly(small, z0)]
    if ch > 0:
        rings += [ring_poly(poly, z0 + ch), ring_poly(poly, z1 - ch)]
    rings += [ring_poly(small, z1)]
    return loft(rings, zone, name)


def cylinder(axis, centre, length, radius, sides, zone, name, ch=0.0, r_end=None):
    """A cylinder along `axis` ('x', 'y' or 'z') centred on `centre`; `ch` chamfers both ends;
    `r_end` sets the radius of the +end (a tapered or flared tube)."""
    cx, cy, cz = centre
    h = length / 2
    ang = np.linspace(0, 2 * math.pi, sides, endpoint=False)
    st = [(-h, radius - ch if ch > 0 else radius)]
    if ch > 0:
        st += [(-h + ch, radius), (h - ch, radius if r_end is None else r_end)]
    st += [(h, (radius if r_end is None else r_end) - ch if ch > 0 else (radius if r_end is None else r_end))]
    rings = []
    for t, rad in st:
        a, b = rad * np.cos(ang), rad * np.sin(ang)
        if axis == "x":
            ring = np.column_stack([np.full(sides, cx + t), cy + a, cz + b])
        elif axis == "y":
            ring = np.column_stack([cx + a, np.full(sides, cy + t), cz + b])
        else:
            ring = np.column_stack([cx + a, cy + b, np.full(sides, cz + t)])
        rings.append(ring)
    return loft(rings, zone, name)


def slab_xz(poly, y0, y1, zone, name):
    """A flat slab: a convex polygon given in (x, z) between the heights y0 and y1."""
    poly = np.asarray(poly, float)
    e = np.roll(poly, -1, axis=0) - poly
    cross = e[:, 0] * np.roll(e[:, 1], -1) - e[:, 1] * np.roll(e[:, 0], -1)
    assert (cross > 1e-9).all() or (cross < -1e-9).all(), f"slab {name}: the polygon is not convex (cuts too big?)"
    ring0 = np.column_stack([poly[:, 0], np.full(len(poly), y0), poly[:, 1]])
    ring1 = np.column_stack([poly[:, 0], np.full(len(poly), y1), poly[:, 1]])
    return loft([ring0, ring1], zone, name)


def stadium(x0, x1, y0, y1, r, k):
    """Outline (x, y) of a long rounded shape (a track run): rounded ends, flat top and bottom."""
    pts = []
    for cx, a0 in ((x1 - r, -90.0), (x0 + r, 90.0)):
        for s in range(k + 1):
            a = math.radians(a0 + 180.0 * s / k)
            pts.append((cx + r * math.cos(a), (y0 + y1) / 2 + r * math.sin(a) * (y1 - y0) / (2 * r)))
    return np.array(pts)


def mirror_z(m):
    """Copy of `m` on the other side (z -> -z), triangles re-wound."""
    P = m.P.copy()
    P[:, 2] = -P[:, 2]
    G = np.array([group(GROUP_NAMES[g] + "~m") for g in m.G], int)
    return Mesh(P, m.T[:, [0, 2, 1]].copy(), m.Z.copy(), G)
