"""The paint of the vehicle pipeline (WP11.8-0): turns the surface samples (`bk_paint.Surface`) into
the base-colour image of one vehicle.

What the colour is made of, all composed here (no renderer, so the same inputs always give the
same bytes): camouflage from seeded 3D noise, wear on convex edges, rust and dirt taken from CC0
photographs sampled triplanar, ambient occlusion by ray casting, tread lines, and the team mask
(alpha 0 over grey paint) in narrow bands that face up. The generic pieces (atlas, noise, photo
sampling, surface, occlusion) are in `tools/blender_kit/bk_paint.py`.
"""
import numpy as np

from bk_mesh import ZONE_ID
from bk_paint import HIDDEN_PATCH, PART_NAMES, dilate, fbm, smoothstep, vnoise


# ---------------------------------------------------------------- the paint


def _c(rgb):
    return np.array(rgb, np.float64)


def compose(surf, sheet, photos, ao, density, mode):
    """The base-colour RGBA image (S, S, 4, uint8) from the surface samples.

    `mode` is "camo" (the new tank: zone colours with camouflage and the baked occlusion) or
    "vertex" (set v5 geometry: the colours baked into its vertices, plus the same wear, rust and
    dirt layers)."""
    p = sheet["paint"]
    pal = {k: _c(v) for k, v in p["palette"].items()}
    cov = surf.zone >= 0
    pos = surf.pos[cov]
    nrm = surf.nrm[cov]
    loc = surf.local[cov]
    zone = surf.zone[cov].astype(int)
    part = surf.part[cov]
    edge = surf.edge[cov]
    N = len(pos)
    seed = int(p["seed"])
    zid = lambda n: zone == ZONE_ID[n]  # noqa: E731

    if mode == "camo":
        c = p["camo"]
        q = pos / np.array([c["scale"] * c["stretch_x"], c["scale"], c["scale"]])
        warp = c["warp"] * (np.stack([vnoise(q * 1.7 + 11.0, seed + 1), vnoise(q * 1.7 + 29.0, seed + 2), vnoise(q * 1.7 + 47.0, seed + 3)], axis=1) - 0.5)
        f = fbm(q + warp, c["octaves"], seed)
        # the tone shares are set by quantiles of the field over the painted texels, so the camouflage
        # has the same amount of sand, olive and brown whatever the noise does
        pm = zid("paint")
        t_olive = np.quantile(f[pm], 1.0 - c["olive_share"] - c["brown_share"])
        t_brown = np.quantile(f[pm], 1.0 - c["brown_share"])
        sd_f = float(f[pm].std())
        e = c["edge"] * sd_f * 4
        t1 = smoothstep(t_olive - e, t_olive + e, f)
        t2 = smoothstep(t_brown - e, t_brown + e, f)
        camo = pal["sand"] * (1 - t1)[:, None] + pal["olive"] * (t1 - t2)[:, None] + pal["brown"] * t2[:, None]
        base = np.zeros((N, 3))
        base[:] = pal["metal"]
        m = zid("paint")
        base[m] = camo[m]
        m = zid("paint2")
        base[m] = (pal["olive"] * (0.92 + 0.16 * fbm(pos / 0.8, 2, seed + 5))[:, None])[m]
        base[zid("metal")] = pal["metal"]
        base[zid("rim")] = pal["metal"] * 1.25
        base[zid("rubber")] = pal["rubber"]
        base[zid("glass")] = pal["glass"]
        base[zid("dark")] = pal["rubber"] * 0.62
    else:
        base = surf.col[cov] * 255.0
        base[zid("team")] = pal["team_grey"]

    h = pos[:, 1]
    grain = fbm(pos / 0.16, 2, seed + 7)
    base = base * (0.93 + 0.14 * grain)[:, None]
    # large soft tone changes, and rain streaks running down the vertical faces
    tone = fbm(pos / 1.9, 2, seed + 21)
    base = base * (0.88 + 0.24 * tone)[:, None]
    wall = np.clip(1.0 - np.abs(nrm[:, 1]) * 1.4, 0, 1)
    streak = fbm(pos * np.array([2.2, 0.28, 2.2]), 2, seed + 23)
    base = base * (1.0 - 0.30 * wall * smoothstep(0.50, 0.75, streak) * (zone != ZONE_ID["glass"]))[:, None]
    # panel seams: thin dark lines on the upward faces
    seam = np.zeros(N)
    for ln in p.get("panel_lines", []):
        pid = PART_NAMES.index(ln["part"])
        coord = loc[:, 0] if ln["axis"] == "x" else loc[:, 2]
        for at in ln["at"]:
            seam = np.maximum(seam, ((part == pid) & (nrm[:, 1] >= ln["min_ny"]) & (np.abs(coord - at) < ln["width"] / 2)).astype(float))
    base = base * (1.0 - 0.55 * seam * (zid("paint") | zid("paint2")))[:, None]

    # track links: dark lines across the side faces of the rubber
    pitch = p["tread"]["pitch"]
    link = (loc[:, 0] / pitch) % 1.0
    side_face = np.abs(nrm[:, 2]) > 0.6
    tread = zid("rubber") & side_face
    base[tread] *= (1.0 - p["tread"]["dark"] * (link < 0.2)[tread])[:, None]

    paintish = zid("paint") | zid("paint2") | zid("metal") | zid("rim")
    low = fbm(pos / 1.3, 3, seed + 9)
    # rust: the orange of the CC0 photograph, where a low-frequency mask says the paint has gone
    rp = p["rust"]
    ph = photos["rusty_metal"].sample(pos, nrm, rp["scale_m"], density)
    rustiness = np.clip((ph[:, 0] - ph[:, 2]) * 3.2 - 0.25, 0, 1)
    where = smoothstep(0.52, 0.78, low) * smoothstep(rp["height_max"], 0.0, h * 0.9) + 0.0
    wrust = np.clip(rp["strength"] * where * rustiness, 0, 1) * paintish
    rust_col = ph * 255.0 * np.array([0.82, 0.74, 0.7])
    base = base * (1 - wrust[:, None]) + rust_col * wrust[:, None]

    # worn convex edges: paint chips to dark rust, the sharpest to bare steel
    w = p["wear"]
    chips = smoothstep(w["chip_from"] - 0.1, w["chip_from"] + 0.1, fbm(pos * w["chip_scale"], 2, seed + 13))
    near = smoothstep(w["edge_width"], w["edge_width"] * 0.25, edge)
    chip_a = np.clip(near * (0.35 + 0.65 * chips) * w["edge_strength"], 0, 1) * (paintish | zid("rubber"))
    rd = photos["rust"].sample(pos, nrm, 1.1, density) * 255.0 * 1.15
    steel = _c((128, 124, 116))
    deep = smoothstep(0.35, 0.8, near * chips)
    chip_col = rd * (1 - deep)[:, None] + steel * deep[:, None]
    base = base * (1 - chip_a[:, None]) + chip_col * chip_a[:, None]

    # dirt and dust from the ground up, more where the occlusion is dark; tracks collect most
    dp = p["dirt"]
    dcol = photos["dirt"].sample(pos, nrm, dp["scale_m"], density) * 255.0
    amount = smoothstep(dp["height_max"], 0.0, h) * (0.55 + 0.45 * np.clip(ao * 2.5, 0, 1)) * (0.7 + 0.5 * fbm(pos / 0.5, 2, seed + 17))
    amount = np.clip(dp["strength"] * amount, 0, 1)
    amount = np.where(zid("rubber"), np.clip(amount * 1.3 + 0.15, 0, 0.85), amount)
    base = base * (1 - amount[:, None]) + dcol * amount[:, None]

    # occlusion and the underside
    if mode == "camo":
        a = p["ao"]
        shade = np.clip(1.0 - a["gain"] * ao, a["floor"], 1.0)
        base = base * shade[:, None]
    else:
        shade = np.ones(N)
    base = base * (1.0 - 0.22 * np.clip(-nrm[:, 1], 0, 1))[:, None]

    # team mask: narrow bands that face up, alpha 0 over grey that keeps the shading
    sd = np.full(N, 1e3)
    for b in (sheet["team_bands"] if mode == "camo" else []):
        pid = PART_NAMES.index(b["part"])
        x, z = loc[:, 0], loc[:, 2]
        if b["kind"] == "ellipse_ring":
            r = np.sqrt(((x - b["cx"]) / b["rx"]) ** 2 + ((z - b["cz"]) / b["rz"]) ** 2)
            d = np.abs(r - 1.0) * (b["rx"] + b["rz"]) / 2 - b["width"] / 2
        else:
            hx, cx = (b["x"][1] - b["x"][0]) / 2, (b["x"][1] + b["x"][0]) / 2
            hz, cz = (b["z"][1] - b["z"][0]) / 2, (b["z"][1] + b["z"][0]) / 2
            d = np.maximum(np.abs(x - cx) - hx, np.abs(z - cz) - hz)
        d = np.where((part == pid) & (nrm[:, 1] >= b["min_ny"]), d, 1e3)
        sd = np.minimum(sd, d)
    if mode == "vertex":
        sd = np.where(zid("team"), -1.0, sd)
    texel = 1.0 / density
    alpha = smoothstep(-0.7 * texel, 0.7 * texel, sd)
    lum = np.clip(shade * (0.93 + 0.14 * grain), 0, 1)
    grey = pal["team_grey"][None, :] * lum[:, None] * (1.0 - 0.22 * np.clip(-nrm[:, 1], 0, 1))[:, None]
    mask = alpha < 1.0
    base[mask] = base[mask] * alpha[mask][:, None] + grey[mask] * (1 - alpha[mask])[:, None]

    img = np.zeros((surf.side, surf.side, 4), np.float64)
    img[..., :3] = 0
    rgba = np.concatenate([np.clip(base, 0, 255), (alpha * 255.0)[:, None]], axis=1)
    img[cov] = rgba
    img = np.clip(np.round(img), 0, 255).astype(np.uint8)
    img, reached = dilate(img, cov, 4)
    # Everything outside the charts is opaque (alpha 255): the engine reads alpha < 255 as team mask, and
    # the mip levels average these texels in. Texels the dilation did not reach get the mean paint colour.
    mean = img[cov][:, :3].astype(np.float64).mean(axis=0)
    img[~reached, :3] = np.round(mean).astype(np.uint8)
    img[~cov, 3] = 255
    hp = HIDDEN_PATCH
    img[-hp:, -hp:, :3] = np.clip(pal["rubber"] * 0.55, 0, 255).astype(np.uint8)
    img[-hp:, -hp:, 3] = 255
    return img, cov
