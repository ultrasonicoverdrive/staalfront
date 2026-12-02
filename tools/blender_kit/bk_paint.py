"""Texture atlas, noise, photo sampling, surface sampling and occlusion of the Blender kit (WP11.8a;
made for the vehicle pipeline of WP11.8-0).

One base-colour image serves all three levels of detail. Every piece of the model (see
`bk_mesh.group`) is projected onto its own charts, one per dominant axis and sign of its faces; the
charts are packed into the image by a deterministic shelf packer. The colour of every texel is then
a function of where that texel is on the model (its 3D position, normal and zone), never of where
it is in the image, so charts of different levels, and neighbouring charts, agree at their seams.

What the function is made of, all composed here (no renderer, so the same inputs always give the
same bytes): camouflage from seeded 3D noise, wear on convex edges, rust and dirt taken from CC0
photographs sampled triplanar, ambient occlusion by ray casting, tread lines, and the team mask
(alpha 0 over grey paint) in narrow bands that face up.
"""
import hashlib
import math

import numpy as np

from bk_mesh import GROUP_NAMES, ZONE_ID
from bk_raster import rasterise_uv

# ---------------------------------------------------------------- normals and charts


def face_normals(P, T):
    n = np.cross(P[T[:, 1]] - P[T[:, 0]], P[T[:, 2]] - P[T[:, 0]])
    ln = np.linalg.norm(n, axis=1)
    area = ln / 2
    return n / np.maximum(ln, 1e-12)[:, None], area


def corner_normals(P, T, angle_deg):
    """Per-corner normals (m, 3, 3): the area-weighted mean of the faces around a vertex whose
    normal is within `angle_deg` of the face's own, so rounded parts shade smooth and box edges stay sharp."""
    fn, area = face_normals(P, T)
    inc = [[] for _ in range(len(P))]
    for fi, t in enumerate(T):
        for v in t:
            inc[v].append(fi)
    cos_t = math.cos(math.radians(angle_deg))
    out = np.zeros((len(T), 3, 3))
    for fi, t in enumerate(T):
        for c, v in enumerate(t):
            fs = np.array(inc[v])
            ok = (fn[fs] @ fn[fi]) >= cos_t
            s = (fn[fs][ok] * area[fs][ok][:, None]).sum(axis=0)
            ln = np.linalg.norm(s)
            out[fi, c] = s / ln if ln > 1e-12 else fn[fi]
    return out


def chart_axis(fn):
    """Dominant axis (0..2) and sign (+1/-1) of each face normal."""
    axis = np.argmax(np.abs(fn), axis=1)
    sign = np.where(fn[np.arange(len(fn)), axis] >= 0, 1, -1)
    return axis, sign


def project(axis, sign, P):
    """(u, v) metres of points P (..., 3) on the chart plane of (axis, sign)."""
    x, y, z = P[..., 0], P[..., 1], P[..., 2]
    if axis == 0:
        return z * sign, y
    if axis == 1:
        return x, z * sign
    return -x * sign, y


HIDDEN_PATCH = 6  # pixels: a corner of the image that every hidden face is mapped to


def hidden_faces(part, mesh):
    """Faces nobody sees from the game camera: the undersides, and on the hull the faces of the side
    pieces that look in towards the middle (the inner track faces, the back of the skirts). They do
    not get a chart; they are mapped to one small dark patch."""
    fn, _ = face_normals(mesh.P, mesh.T)
    axis, sign = chart_axis(fn)
    hid = (axis == 1) & (sign < 0)
    if part.split("#")[0] == "hull":
        cz = mesh.P[mesh.T][:, :, 2].mean(axis=1)
        hid |= (axis == 2) & (np.abs(cz) > 0.9) & (sign * np.sign(cz) < 0)
    return hid


class Atlas:
    """Chart layout. A chart holds the pieces of one part that face the same way and do not overlap
    in that projection (so a row of wheels shares one chart); charts are packed by a shelf packer."""

    def __init__(self, side, gutter):
        self.side, self.gutter = side, gutter
        self.piece_rect = {}
        self.members = {}
        self.chart_of = {}
        self.rect = {}
        self.place = {}
        self.density = 0.0

    def collect(self, part, mesh):
        fn, _ = face_normals(mesh.P, mesh.T)
        axis, sign = chart_axis(fn)
        hid = hidden_faces(part, mesh)
        for ti, t in enumerate(mesh.T):
            if hid[ti]:
                continue
            key = (part, GROUP_NAMES[mesh.G[ti]], int(axis[ti]), int(sign[ti]))
            u, v = project(int(axis[ti]), int(sign[ti]), mesh.P[t])
            a = (float(u.min()), float(v.min()), float(u.max()), float(v.max()))
            lo = self.piece_rect.get(key)
            self.piece_rect[key] = a if lo is None else (min(lo[0], a[0]), min(lo[1], a[1]), max(lo[2], a[2]), max(lo[3], a[3]))

    def _layers(self):
        """Group the pieces of every (part, axis, sign) into layers (charts) whose pieces do not
        overlap in the projection and fill their common rectangle well, so a row of wheels shares
        a chart and scattered small pieces do not drag a huge empty rectangle along."""
        pad = 0.04

        def area(r):
            return (r[2] - r[0]) * (r[3] - r[1])

        layers = {}  # (part, axis, sign) -> list of [union rect, summed area, member count]
        order = sorted(self.piece_rect, key=lambda k: (-area(self.piece_rect[k]), k))
        for key in order:
            part, piece, axis, sign = key
            r = self.piece_rect[key]
            lay = layers.setdefault((part, axis, sign), [])
            members = self.members.setdefault((part, axis, sign), [])
            chosen = None
            for li, L in enumerate(lay):
                u = (min(L[0][0], r[0]), min(L[0][1], r[1]), max(L[0][2], r[2]), max(L[0][3], r[3]))
                clear = all(r[2] + pad < m[0] or m[2] + pad < r[0] or r[3] + pad < m[1] or m[3] + pad < r[1] for m in members[li])
                if clear and area(u) <= 1.3 * (L[1] + area(r)):
                    chosen = li
                    lay[li] = [u, L[1] + area(r)]
                    members[li].append(r)
                    break
            if chosen is None:
                lay.append([r, area(r)])
                members.append([r])
                chosen = len(lay) - 1
            self.chart_of[key] = (part, axis, sign, chosen)
        self.rect = {}
        for (part, axis, sign), lay in layers.items():
            for li, L in enumerate(lay):
                self.rect[(part, axis, sign, li)] = L[0]

    def _try(self, d):
        g, S = self.gutter, self.side
        items = []
        for key in sorted(self.rect):
            u0, v0, u1, v1 = self.rect[key]
            w = int(math.ceil((u1 - u0) * d)) + 2 * g + 1
            h = int(math.ceil((v1 - v0) * d)) + 2 * g + 1
            items.append((-h, -w, key, w, h))
        items.sort()
        x = y = shelf = 0
        out = {}
        for _, _, key, w, h in items:
            if w > S:
                return None
            if x + w > S:
                x, y, shelf = 0, y + shelf, 0
            if y + h > S - HIDDEN_PATCH - 1 and x + w > S - HIDDEN_PATCH - 1:
                return None
            if y + h > S:
                return None
            out[key] = (x, y)
            x += w
            shelf = max(shelf, h)
        return out

    def pack(self):
        self._layers()
        lo, hi = 5.0, 400.0
        for _ in range(26):
            mid = (lo + hi) / 2
            if self._try(mid) is None:
                hi = mid
            else:
                lo = mid
        self.density = math.floor(lo * 100) / 100  # texels per metre
        self.place = self._try(self.density)
        assert self.place is not None
        return self

    def uv_px(self, key, P):
        """Pixel coordinates (..., 2) of points P of the piece `key` = (part, piece, axis, sign)."""
        ck = self.chart_of[key]
        u0, v0, _, _ = self.rect[ck]
        ox, oy = self.place[ck]
        u, v = project(key[2], key[3], P)
        return np.stack([ox + self.gutter + (u - u0) * self.density, oy + self.gutter + (v - v0) * self.density], axis=-1)


def corner_uv_px(atlas, part, mesh):
    """Pixel coordinates of every corner of `mesh`: (m, 3, 2). A hidden face has all three corners
    at the middle of the hidden patch, so its triangle has no area in the image."""
    if hasattr(atlas, "corner_uv"):
        return atlas.corner_uv(part, mesh)
    fn, _ = face_normals(mesh.P, mesh.T)
    axis, sign = chart_axis(fn)
    hid = hidden_faces(part, mesh)
    out = np.zeros((len(mesh.T), 3, 2))
    for ti, t in enumerate(mesh.T):
        if hid[ti]:
            out[ti] = (atlas.side - HIDDEN_PATCH / 2, atlas.side - HIDDEN_PATCH / 2)
            continue
        key = (part, GROUP_NAMES[mesh.G[ti]], int(axis[ti]), int(sign[ti]))
        out[ti] = atlas.uv_px(key, mesh.P[t])
    return out


# ---------------------------------------------------------------- noise and image sampling


def _hash(ix, iy, iz, seed):
    """A well-mixed hash of three integers and a seed to 0..1 (a murmur-style finaliser, uint32)."""
    with np.errstate(over="ignore"):
        h = (ix.astype(np.uint32) * np.uint32(0x8DA6B343)) ^ (iy.astype(np.uint32) * np.uint32(0xD8163841)) ^ (iz.astype(np.uint32) * np.uint32(0xCB1AB31F))
        h ^= np.uint32((seed * 0x9E3779B1) % (2 ** 32))
        h ^= h >> np.uint32(16)
        h = h * np.uint32(0x7FEB352D)
        h ^= h >> np.uint32(15)
        h = h * np.uint32(0x846CA68B)
        h ^= h >> np.uint32(16)
    return (h >> np.uint32(8)).astype(np.float64) / 16777215.0


def vnoise(p, seed):
    """Value noise in 0..1 at points p (N, 3)."""
    i = np.floor(p).astype(np.int64)
    f = p - i
    s = f * f * (3 - 2 * f)
    out = 0.0
    for dx in (0, 1):
        for dy in (0, 1):
            for dz in (0, 1):
                w = (s[:, 0] if dx else 1 - s[:, 0]) * (s[:, 1] if dy else 1 - s[:, 1]) * (s[:, 2] if dz else 1 - s[:, 2])
                out = out + w * _hash(i[:, 0] + dx, i[:, 1] + dy, i[:, 2] + dz, seed)
    return out


def fbm(p, octaves, seed):
    total, amp, norm = 0.0, 0.5, 0.0
    for o in range(octaves):
        total = total + amp * vnoise(p * (2 ** o), seed + 101 * o)
        norm += amp
        amp *= 0.5
    return total / norm


def lin_to_srgb01(c):
    """Linear light 0..1 to sRGB 0..1."""
    c = np.clip(np.asarray(c, float), 0.0, 1.0)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def smoothstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0.0, 1.0)
    return t * t * (3 - 2 * t)


class Photo:
    """A CC0 photograph with a box-filtered mip chain, sampled triplanar in world space."""

    def __init__(self, rgb01):
        self.mips = [rgb01.astype(np.float64)]
        while self.mips[-1].shape[0] > 8:
            a = self.mips[-1]
            h, w, c = a.shape
            self.mips.append(a.reshape(h // 2, 2, w // 2, 2, c).mean(axis=(1, 3)))

    def sample(self, pos, nrm, scale_m, density):
        size = self.mips[0].shape[0]
        level = int(np.clip(round(math.log2(size / max(scale_m * density, 1.0))), 0, len(self.mips) - 1))
        img = self.mips[level]
        n = img.shape[0]
        ax = np.argmax(np.abs(nrm), axis=1)
        u = np.where(ax == 0, pos[:, 2], pos[:, 0]) / scale_m
        v = np.where(ax == 1, pos[:, 2], pos[:, 1]) / scale_m
        fx = (u - np.floor(u)) * n
        fy = (v - np.floor(v)) * n
        x0 = np.floor(fx).astype(int) % n
        y0 = np.floor(fy).astype(int) % n
        x1, y1 = (x0 + 1) % n, (y0 + 1) % n
        tx, ty = (fx - np.floor(fx))[:, None], (fy - np.floor(fy))[:, None]
        top = img[y0, x0] * (1 - tx) + img[y0, x1] * tx
        bot = img[y1, x0] * (1 - tx) + img[y1, x1] * tx
        return top * (1 - ty) + bot * ty


def sha256_file(path):
    return hashlib.sha256(open(path, "rb").read()).hexdigest()


# ---------------------------------------------------------------- surface sampling


def hard_edges(P, T, angle_deg, Tadj=None):
    """Per triangle, which of its three edges (edge k is opposite corner k) is a convex edge sharper
    than `angle_deg`, and the altitude from corner k onto that edge in metres."""
    fn, area = face_normals(P, T)
    cen = P[T].mean(axis=1)
    edges = {}
    for fi, t in enumerate(T if Tadj is None else Tadj):
        for k in range(3):
            a, b = t[(k + 1) % 3], t[(k + 2) % 3]
            edges.setdefault((min(a, b), max(a, b)), []).append((fi, k))
    flags = np.zeros((len(T), 3), bool)
    cos_t = math.cos(math.radians(angle_deg))
    for fs in edges.values():
        if len(fs) != 2:
            continue
        (f1, k1), (f2, k2) = fs
        if fn[f1] @ fn[f2] < cos_t and (cen[f2] - cen[f1]) @ fn[f1] < 0:
            flags[f1, k1] = flags[f2, k2] = True
    alt = np.zeros((len(T), 3))
    for k in range(3):
        e = np.linalg.norm(P[T[:, (k + 2) % 3]] - P[T[:, (k + 1) % 3]], axis=1)
        alt[:, k] = 2 * area / np.maximum(e, 1e-12)
    return flags, alt


class Surface:
    """The model on the atlas: per texel the world position, normal, zone, part and edge distance."""

    def __init__(self, side):
        S = side
        self.side = S
        self.pos = np.zeros((S, S, 3), np.float64)
        self.nrm = np.zeros((S, S, 3), np.float64)
        self.local = np.zeros((S, S, 3), np.float64)
        self.zone = np.full((S, S), -1, np.int16)
        self.part = np.zeros((S, S), np.int16)
        self.edge = np.full((S, S), 1e3, np.float64)
        self.col = np.zeros((S, S, 3), np.float64)  # optional baked colour (vertex-colour variant)

    def add(self, atlas, part_id, mesh, offset, angle_edge, smooth_deg, colours=None, key=None):
        S = self.side
        uv = corner_uv_px(atlas, key or PART_NAMES[part_id], mesh)
        tri, bary = rasterise_uv(uv, S, S)
        sel = tri >= 0
        ti = tri[sel]
        b = bary[sel].astype(np.float64)
        cn = getattr(mesh, "Nc", None)
        if cn is None:
            cn = corner_normals(mesh.P, mesh.T, smooth_deg)
        loc = np.einsum("nk,nkc->nc", b, mesh.P[mesh.T[ti]])
        nrm = np.einsum("nk,nkc->nc", b, cn[ti])
        nrm /= np.maximum(np.linalg.norm(nrm, axis=1), 1e-12)[:, None]
        weld = getattr(mesh, "weld", None)
        flags, alt = hard_edges(mesh.P, mesh.T, angle_edge, None if weld is None else weld[mesh.T])
        d = np.where(flags[ti], b * alt[ti], 1e3).min(axis=1)
        self.local[sel] = loc
        self.pos[sel] = loc + offset
        self.nrm[sel] = nrm
        self.zone[sel] = mesh.Z[ti]
        self.part[sel] = part_id
        self.edge[sel] = d
        if colours is not None:
            self.col[sel] = np.einsum("nk,nkc->nc", b, colours[mesh.T[ti]])
        return int(sel.sum())


PART_NAMES = ["hull", "turret", "barrel"]


def ambient_occlusion(bvh, pos, nrm, rays, reach, seed):
    """Occlusion per texel in 0..1 (0 = open) by ray casting on `bvh` (a mathutils BVHTree)."""
    N = len(pos)
    # cosine-weighted hemisphere directions (Fibonacci spiral), turned about the normal by a hash per texel
    k = (np.arange(rays) + 0.5) / rays
    r = np.sqrt(k)
    phi = np.arange(rays) * 2.399963229728653
    helper = np.where(np.abs(nrm[:, 1:2]) < 0.9, np.array([[0.0, 1.0, 0.0]]), np.array([[1.0, 0.0, 0.0]]))
    t = np.cross(nrm, helper)
    t /= np.linalg.norm(t, axis=1)[:, None]
    b = np.cross(nrm, t)
    spin = _hash(np.arange(N), np.arange(N) * 7, np.arange(N) * 13, seed) * 2 * math.pi
    ang = phi[None, :] + spin[:, None]
    dirs = (np.cos(ang) * r[None, :])[:, :, None] * t[:, None, :] + (np.sin(ang) * r[None, :])[:, :, None] * b[:, None, :] \
        + np.sqrt(1 - k)[None, :, None] * nrm[:, None, :]
    org = pos + nrm * 0.012
    occ = np.zeros(N)
    cast = bvh.ray_cast
    for i in range(N):
        o = tuple(org[i])
        acc = 0.0
        for j in range(rays):
            loc, _, _, dist = cast(o, tuple(dirs[i, j]), reach)
            if loc is not None:
                acc += 1.0 - dist / reach
        occ[i] = acc / rays
    return occ


def dilate(img, covered, iterations):
    """Fill texels outside the charts with the colour of their covered neighbours, so mip levels and
    bilinear taps at a chart edge never read black."""
    img = img.copy()
    cov = covered.copy()
    for _ in range(iterations):
        acc = np.zeros_like(img, dtype=np.float64)
        cnt = np.zeros(cov.shape, np.float64)
        for dy in (-1, 0, 1):
            for dx in (-1, 0, 1):
                if dx == 0 and dy == 0:
                    continue
                sh = np.roll(np.roll(img, dy, axis=0), dx, axis=1).astype(np.float64)
                sc = np.roll(np.roll(cov, dy, axis=0), dx, axis=1)
                acc += sh * sc[..., None]
                cnt += sc
        fill = (~cov) & (cnt > 0)
        img[fill] = (acc[fill] / cnt[fill][:, None]).round().astype(img.dtype)
        cov = cov | fill
    return img, cov


