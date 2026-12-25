//! The paint: the colour of one point of the model, a pure function of where the point is (its
//! position in millimetres, the normal and material of its triangle, the distance to the nearest
//! hard edge, the ambient occlusion and cavity measured there). Nothing here reads the image
//! position or a light direction.
//!
//! Layers, in order: base colour of the material slot (camouflage on the slots the config names,
//! three tones close in lightness in patches of about 1.5 m), the kit's own tone (panel lines,
//! recesses), slow tone drift and a fine grain, rain streaks on steep faces, a stain round every
//! hatch, chipped paint on convex hard edges, dust on faces that point up, dust and mud from the
//! ground up, soot round the muzzle and exhaust anchors, then ambient occlusion and cavity
//! (non-directional) and the darker underside. A `team` face that points up is not painted: its
//! texel is the alpha mask (alpha 0 over a grey that keeps the shading).

use std::collections::BTreeMap;

use super::bvh::Bvh;
use super::charts::{FlatLevel, FlatTri, isqrt, normal, unit_pm};
use super::config::Config;
use super::noise::{eased, fbm, ramp, value};
use crate::kit::{Model, P, cos64, sin64};

/// The surface kind of a material slot (by the slot's name in [`crate::palette::Palette`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Paint,
    Paint2,
    Team,
    Metal,
    Rubber,
    Accent,
    Paint3,
    /// The ore of a harvester's load: the stones, the lighter stones, the earth between them.
    Ore,
    OreLight,
    OreBed,
}

impl Role {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "paint" => Role::Paint,
            "paint2" => Role::Paint2,
            "team" => Role::Team,
            "metal" => Role::Metal,
            "rubber" => Role::Rubber,
            "accent" => Role::Accent,
            "paint3" => Role::Paint3,
            "ore" => Role::Ore,
            "ore_light" => Role::OreLight,
            "ore_bed" => Role::OreBed,
            _ => return None,
        })
    }

    /// Loose ore: no paint, so none of its wear, dust or rivets, and never part of a team stripe beside it.
    pub fn is_ore(self) -> bool {
        matches!(self, Role::Ore | Role::OreLight | Role::OreBed)
    }
}

/// The slot name of a role (the names of `model_palette.ron` and of the config's slot lists).
pub(super) fn role_name(r: Role) -> &'static str {
    match r {
        Role::Paint => "paint",
        Role::Paint2 => "paint2",
        Role::Team => "team",
        Role::Metal => "metal",
        Role::Rubber => "rubber",
        Role::Accent => "accent",
        Role::Paint3 => "paint3",
        Role::Ore => "ore",
        Role::OreLight => "ore_light",
        Role::OreBed => "ore_bed",
    }
}

/// What the painter knows about one triangle besides its corners.
#[derive(Clone, Debug)]
pub struct TriInfo {
    /// Unit normal, per mille.
    pub n: [i32; 3],
    pub mat: u8,
    pub tone: u16,
    /// The convex hard edges of this triangle (endpoints in model space).
    pub hard: Vec<[P; 2]>,
}

/// Per triangle info for one level: normals, and which edges are convex and sharper than the
/// config's `chip.hard_cos`.
pub fn tri_infos(level: &FlatLevel, cfg: &Config) -> Vec<TriInfo> {
    let normals: Vec<[i64; 3]> = level.tris.iter().map(|t| normal(&t.v)).collect();
    let mut edges: BTreeMap<(P, P), Vec<usize>> = BTreeMap::new();
    for (i, t) in level.tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let mut hard: Vec<Vec<[P; 2]>> = vec![Vec::new(); level.tris.len()];
    for ((a, b), tris) in &edges {
        let [i, j] = tris[..] else { continue };
        let (n1, n2) = (normals[i], normals[j]);
        let dot: i128 = (0..3).map(|k| i128::from(n1[k]) * i128::from(n2[k])).sum();
        let len = |n: [i64; 3]| -> i128 {
            n.iter()
                .map(|&c| i128::from(c) * i128::from(c))
                .sum::<i128>()
        };
        let both = isqrt(len(n1) * len(n2));
        if both == 0 || dot * 1000 >= i128::from(cfg.chip.hard_cos) * both {
            continue;
        }
        // Convex: the other triangle lies behind this one's plane.
        let sum = |t: &FlatTri| -> [i64; 3] {
            [0, 1, 2].map(|k| t.v.iter().map(|p| i64::from(p[k])).sum::<i64>())
        };
        let (s1, s2) = (sum(&level.tris[i]), sum(&level.tris[j]));
        let side: i128 = (0..3)
            .map(|k| i128::from(n1[k]) * i128::from(s2[k] - s1[k]))
            .sum();
        if side < 0 {
            hard[i].push([*a, *b]);
            hard[j].push([*a, *b]);
        }
    }
    level
        .tris
        .iter()
        .enumerate()
        .map(|(i, t)| TriInfo {
            n: unit_pm(normals[i]),
            mat: t.mat.0,
            tone: t.tone,
            hard: std::mem::take(&mut hard[i]),
        })
        .collect()
}

/// Where `p` lies against an edge `a`-`b` of its own triangle: the distance to the edge's line and the
/// distance along it from `a`, with the edge length (all millimetres); `None` for an empty edge.
pub(super) fn along_edge(p: P, a: P, b: P) -> Option<(i64, i64, i64)> {
    let d = [0, 1, 2].map(|k| i128::from(b[k] - a[k]));
    let len = isqrt(d.iter().map(|v| v * v).sum()) as i64;
    if len == 0 {
        return None;
    }
    let q = [0, 1, 2].map(|k| i128::from(p[k] - a[k]));
    let t = (0..3).map(|k| q[k] * d[k]).sum::<i128>() / i128::from(len);
    Some((line_distance(p, a, b), t as i64, len))
}

/// The vehicle layers on the colour `base` of the point `pos`: a row of rivets inset from every long
/// hard edge of the triangle, a weld bead on the edge, and on the track band the gaps between the links.
pub fn vehicle_marks(
    v: &super::config::VehicleLayers,
    pos: P,
    ti: &TriInfo,
    role: Role,
    base: [i32; 3],
) -> [i32; 3] {
    let mix = |a: [i32; 3], b: [u8; 3], t: i32| -> [i32; 3] {
        [0, 1, 2].map(|k| a[k] + (i32::from(b[k]) - a[k]) * t / 1000)
    };
    let mut out = base;
    let plate = matches!(
        role,
        Role::Paint | Role::Paint2 | Role::Paint3 | Role::Accent
    );
    if plate {
        let (r, w) = (&v.rivets, &v.weld);
        for e in &ti.hard {
            let Some((d, t, len)) = along_edge(pos, e[0], e[1]) else {
                continue;
            };
            if len >= i64::from(w.min_edge_mm) && d < i64::from(w.width_mm) {
                let ripple = if t.rem_euclid(i64::from(w.pitch_mm)) < i64::from(w.pitch_mm) / 2 {
                    1000
                } else {
                    600
                };
                out = mix(out, w.colour, w.strength * ripple / 1000);
            }
            let sp = i64::from(r.spacing_mm);
            if len >= i64::from(r.min_edge_mm) && t > sp && t < len - sp {
                let dx = t.rem_euclid(sp) - sp / 2;
                let dy = d - i64::from(r.inset_mm);
                let r2 = i64::from(r.radius_mm) * i64::from(r.radius_mm);
                let d2 = dx * dx + dy * dy;
                if d2 <= r2 {
                    // A light centre in a dark ring.
                    let c = if d2 * 4 <= r2 { r.light } else { r.dark };
                    out = mix(out, c, r.strength);
                }
            }
        }
    }
    let l = &v.links;
    if role == Role::Rubber && ti.tone == l.tone && ti.n[0].abs() < 700 {
        let u = i64::from(pos[0]).rem_euclid(i64::from(l.pitch_mm)) as i32;
        if u < l.gap_mm {
            out = mix(out, l.colour, l.strength);
        } else if (u - l.pitch_mm / 2).abs() < l.pin_mm / 2 {
            out = mix(out, l.pin_colour, l.pin_strength);
        }
    }
    out
}

/// Distance in millimetres from `p` to the line through `a` and `b`.
pub(super) fn line_distance(p: P, a: P, b: P) -> i64 {
    let d = [0, 1, 2].map(|k| i128::from(b[k] - a[k]));
    let q = [0, 1, 2].map(|k| i128::from(p[k] - a[k]));
    let c = [
        q[1] * d[2] - q[2] * d[1],
        q[2] * d[0] - q[0] * d[2],
        q[0] * d[1] - q[1] * d[0],
    ];
    let len = isqrt(d.iter().map(|v| v * v).sum());
    if len == 0 {
        return i64::MAX;
    }
    (isqrt(c.iter().map(|v| v * v).sum()) / len) as i64
}

fn distance(a: P, b: P) -> i32 {
    isqrt(
        [0, 1, 2]
            .map(|k| i128::from(a[k] - b[k]).pow(2))
            .iter()
            .sum(),
    ) as i32
}

// ---- Ambient occlusion -----------------------------------------------------------------

/// The ray set in the frame (tangent, bitangent, normal): the normal itself, a ring of 8 at 30 degrees
/// and a ring of 16 at 62 degrees. The azimuths are multiples of 22.5 degrees, so the set is the
/// same after a quarter turn about any axis of the frame: no direction is favoured.
fn ray_set() -> Vec<[f32; 3]> {
    let c = |k: i32| cos64(k) as f32 / 16384.0;
    let s = |k: i32| sin64(k) as f32 / 16384.0;
    let mut v = vec![[0.0, 0.0, 1.0]];
    for k in 0..8 {
        v.push([0.5 * c(k * 8), 0.5 * s(k * 8), 0.866_025_4]);
    }
    for k in 0..16 {
        v.push([0.882_947_6 * c(k * 4), 0.882_947_6 * s(k * 4), 0.469_471_56]);
    }
    v
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

/// How far above or below a mask triangle a point still counts as on the same surface when the mask
/// grows (an engine constant: a seam strip or a stripe board is a few tens of millimetres high).
const GROW_HEIGHT_MM: i32 = 60;

/// Everything the colour of a point depends on besides the point itself.
pub struct Ctx {
    pub cfg: Config,
    /// Per material index.
    pub roles: Vec<Role>,
    /// The palette colour of every role the model has.
    pub colours: BTreeMap<Role, [i32; 3]>,
    /// Soot sources: position and radius.
    pub soot: Vec<(P, i32)>,
    /// Hatch centres.
    pub hatches: Vec<P>,
    /// The LOD0 triangles of the team mask (a `team` face that points up): the mask grows round them.
    pub team_tris: Vec<[P; 3]>,
    pub bvh: Bvh,
    /// The occluders of everything but the load, when the model has one: the load comes and goes, so the bin is
    /// painted as if it were empty.
    bvh_unloaded: Option<Bvh>,
    rays: Vec<[f32; 3]>,
}

impl Ctx {
    /// The context of a model: materials, anchors, hatches and the occlusion hierarchy of LOD0.
    ///
    /// # Panics
    /// When a material has no known slot name.
    pub fn new(model: &Model, levels: &[FlatLevel], infos: &[Vec<TriInfo>], cfg: &Config) -> Self {
        let roles: Vec<Role> = model
            .materials
            .iter()
            .map(|m| Role::from_name(&m.name).unwrap_or_else(|| panic!("material {}", m.name)))
            .collect();
        let mut colours = BTreeMap::new();
        for (m, r) in model.materials.iter().zip(&roles) {
            colours.entry(*r).or_insert_with(|| m.srgb.map(i32::from));
        }
        let lod0 = &levels[0];
        let mut soot = Vec::new();
        for n in &lod0.nodes {
            for (prefix, r) in &cfg.soot.anchors {
                if n.name.starts_with(prefix.as_str()) {
                    soot.push((n.origin, *r));
                }
            }
        }
        // A hatch: an up-facing triangle of the recessed tone with an edge of at least `min_edge_mm`
        // (a bolt head is smaller); one centre per `group_mm` cell.
        let mut cells: BTreeMap<[i32; 3], P> = BTreeMap::new();
        for (t, info) in lod0.tris.iter().zip(&infos[0]) {
            let long = (0..3)
                .map(|k| distance(t.v[k], t.v[(k + 1) % 3]))
                .max()
                .unwrap_or(0);
            if t.tone == crate::kit::RECESS
                && info.n[1] > cfg.hatch_stain.lid_min_ny
                && long >= cfg.hatch_stain.min_edge_mm
            {
                let c = [0, 1, 2].map(|k| t.v.iter().map(|p| p[k]).sum::<i32>() / 3);
                cells
                    .entry(c.map(|v| v.div_euclid(cfg.hatch_stain.group_mm)))
                    .or_insert(c);
            }
        }
        let tris: Vec<[P; 3]> = lod0.tris.iter().map(|t| t.v).collect();
        let team_tris: Vec<[P; 3]> = lod0
            .tris
            .iter()
            .zip(&infos[0])
            .filter(|(_, i)| roles[usize::from(i.mat)] == Role::Team && i.n[1] >= cfg.team.min_ny)
            .map(|(t, _)| t.v)
            .collect();
        let hull: Vec<[P; 3]> = lod0
            .tris
            .iter()
            .filter(|t| !roles[usize::from(t.mat.0)].is_ore())
            .map(|t| t.v)
            .collect();
        Self {
            bvh_unloaded: (hull.len() < tris.len()).then(|| Bvh::build(&hull)),
            team_tris,
            cfg: cfg.clone(),
            roles,
            colours,
            soot,
            hatches: cells.into_values().collect(),
            bvh: Bvh::build(&tris),
            rays: ray_set(),
        }
    }

    fn colour(&self, r: Role) -> [i32; 3] {
        self.colours.get(&r).copied().unwrap_or([128, 128, 128])
    }

    /// Whether `pos` lies on the plane of a mask triangle (within 60 mm of its height) and at most
    /// `grow_mm` from it in the horizontal plane.
    pub(super) fn near_team(&self, pos: P) -> bool {
        let r = i128::from(self.cfg.team.grow_mm);
        if r == 0 {
            return false;
        }
        let xz = |p: P| [i128::from(p[0]), i128::from(p[2])];
        let q = xz(pos);
        self.team_tris.iter().any(|t| {
            let (lo, hi) = (
                t.iter().map(|p| p[1]).min().unwrap_or(0),
                t.iter().map(|p| p[1]).max().unwrap_or(0),
            );
            if pos[1] < lo - GROW_HEIGHT_MM || pos[1] > hi + GROW_HEIGHT_MM {
                return false;
            }
            let v = [xz(t[0]), xz(t[1]), xz(t[2])];
            let side = |a: [i128; 2], b: [i128; 2]| {
                (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])
            };
            let s = [side(v[0], v[1]), side(v[1], v[2]), side(v[2], v[0])];
            if s.iter().all(|&c| c >= 0) || s.iter().all(|&c| c <= 0) {
                return true;
            }
            (0..3).any(|k| {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let w = [q[0] - a[0], q[1] - a[1]];
                let len2 = d[0] * d[0] + d[1] * d[1];
                let dot = w[0] * d[0] + w[1] * d[1];
                if len2 == 0 || dot <= 0 {
                    w[0] * w[0] + w[1] * w[1] <= r * r
                } else if dot >= len2 {
                    let e = [q[0] - b[0], q[1] - b[1]];
                    e[0] * e[0] + e[1] * e[1] <= r * r
                } else {
                    let cross = d[0] * w[1] - d[1] * w[0];
                    cross * cross <= r * r * len2
                }
            })
        })
    }

    /// Ambient occlusion and cavity (per mille) at `pos` on a surface with unit normal `n`
    /// (per mille). The rays start `offset_mm` above the surface.
    pub fn occlusion(&self, pos: P, n: [i32; 3]) -> (i32, i32) {
        self.occlusion_in(&self.bvh, pos, n)
    }

    /// [`Ctx::occlusion`] for a point of the triangle `ti`: the load does not darken the bin round it.
    pub fn occlusion_on(&self, pos: P, ti: &TriInfo) -> (i32, i32) {
        let bvh = match &self.bvh_unloaded {
            Some(b) if !self.roles[usize::from(ti.mat)].is_ore() => b,
            _ => &self.bvh,
        };
        self.occlusion_in(bvh, pos, ti.n)
    }

    fn occlusion_in(&self, bvh: &Bvh, pos: P, n: [i32; 3]) -> (i32, i32) {
        let a = &self.cfg.ao;
        let nf = unit(n.map(|c| c as f32));
        let helper = if nf[1].abs() < 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let t = unit([
            nf[1] * helper[2] - nf[2] * helper[1],
            nf[2] * helper[0] - nf[0] * helper[2],
            nf[0] * helper[1] - nf[1] * helper[0],
        ]);
        let b = [
            nf[1] * t[2] - nf[2] * t[1],
            nf[2] * t[0] - nf[0] * t[2],
            nf[0] * t[1] - nf[1] * t[0],
        ];
        let off = a.offset_mm as f32;
        let o = [0, 1, 2].map(|k| pos[k] as f32 + nf[k] * off);
        let (reach, cav) = (a.reach_mm as f32, a.cavity_reach_mm as f32);
        let (mut far, mut near) = (0i64, 0i64);
        for r in &self.rays {
            let d = [0, 1, 2].map(|k| r[0] * t[k] + r[1] * b[k] + r[2] * nf[k]);
            if let Some(h) = bvh.nearest(o, d, 0.0, reach) {
                far += ((reach - h) * 1000.0 / reach) as i64;
                if h < cav {
                    near += ((cav - h) * 1000.0 / cav) as i64;
                }
            }
        }
        let count = self.rays.len() as i64;
        ((far / count) as i32, (near / count) as i32)
    }

    /// The RGBA colour (alpha 0 is the team mask) of the point `pos` on a triangle `ti`, with the
    /// occlusion and cavity measured there.
    pub fn paint(&self, pos: P, ti: &TriInfo, ao: (i32, i32)) -> [u8; 4] {
        let cfg = &self.cfg;
        if let Some(b) = &cfg.burnt {
            return self.paint_burnt(b, pos, ti, ao);
        }
        let role = self.roles[usize::from(ti.mat)];
        let ny = ti.n[1];
        let team = ny >= cfg.team.min_ny
            && ((role == Role::Team)
                || (!matches!(role, Role::Metal) && !role.is_ore() && self.near_team(pos)));
        // A team face on a side is plain paint of the config's side slot.
        let role = if role == Role::Team && !team {
            Role::from_name(&cfg.team.side_slot).unwrap_or(Role::Paint2)
        } else {
            role
        };
        let seed = cfg.seed;
        let n = |p: P, cell: [i32; 3], oct: u32, off: u32| -> i32 {
            if cfg.noise {
                fbm(p, cell, oct, seed.wrapping_add(off))
            } else {
                512
            }
        };
        let sq = |c: i32| [c, c, c];
        let mix = |a: [i32; 3], b: [i32; 3], t: i32| -> [i32; 3] {
            [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t / 1000)
        };
        let mul = |a: [i32; 3], f: i32| -> [i32; 3] { a.map(|c| c * f / 1000) };
        let mut base = if team {
            cfg.team.grey.map(i32::from)
        } else if cfg.camo.slots.iter().any(|s| s == role_name(role)) {
            cfg.camo.base.map(i32::from)
        } else {
            self.colour(role)
        };

        // Base colour and camouflage.
        if !team && cfg.camo.slots.iter().any(|s| s == role_name(role)) {
            let c = &cfg.camo;
            let cell = [c.cell_mm * c.stretch_x / 1000, c.cell_mm, c.cell_mm];
            let warp = |off: u32| -> i32 {
                if cfg.noise {
                    (value(pos, [c.warp_cell_mm; 3], seed.wrapping_add(off)) - 512) * c.warp_mm
                        / 512
                } else {
                    0
                }
            };
            let q = [pos[0] + warp(1), pos[1] + warp(2), pos[2] + warp(3)];
            let f = n(q, cell, 2, 4);
            let t1 = eased(f, c.split_low - c.blend, c.split_low + c.blend);
            let t2 = eased(f, c.split_high - c.blend, c.split_high + c.blend);
            for (k, b) in base.iter_mut().enumerate() {
                let off =
                    c.tones[0][k] * (1000 - t1) + c.tones[1][k] * (t1 - t2) + c.tones[2][k] * t2;
                *b += off / 1000;
            }
        } else if !team && matches!(role, Role::Paint2 | Role::Paint3) {
            // The second paint: taken down towards a dull olive, varying a little.
            let g = &cfg.grade;
            let l = (base[0] * 3 + base[1] * 6 + base[2]) / 10;
            base = base.map(|c| (l + (c - l) * g.saturation / 1000) * g.value / 1000);
            if role == Role::Paint2 {
                let f = n(pos, sq(cfg.paint2.cell_mm), 2, 5);
                base = mul(base, 1000 + (f - 512) * cfg.paint2.amount / 512);
            }
        }
        // Worn team colour (WP11.12j): a darker, dirty patch where a noise passes `from`.
        let mut chipped = false;
        if team && let Some(w) = cfg.vehicle.as_ref().and_then(|v| v.team_wear) {
            let nv = n(pos, sq(w.cell_mm), 3, 51);
            let a = ramp(nv, w.from, w.from + w.ramp) * w.strength / 1000;
            base = mix(base, w.dark.map(i32::from), a);
            if w.chip_mm > 0 && !ti.hard.is_empty() {
                let d = ti
                    .hard
                    .iter()
                    .map(|e| line_distance(pos, e[0], e[1]))
                    .min()
                    .unwrap_or(i64::MAX);
                let cv = n(pos, sq(w.chip_cell_mm), 2, 53);
                chipped = d < i64::from(w.chip_mm) && cv >= w.chip_from;
            }
        }
        // The kit's tone: panel lines and recesses.
        if !team {
            base = mul(base, i32::from(ti.tone));
        }
        // Drift and grain.
        let drift = n(pos, sq(cfg.drift.cell_mm), 2, 21);
        let grain = n(pos, sq(cfg.grain.cell_mm), 2, 7);
        let lum = (1000 + (drift - 512) * cfg.drift.amount / 512)
            * (1000 + (grain - 512) * cfg.grain.amount / 512)
            / 1000;
        base = mul(base, lum);

        let painted = matches!(
            role,
            Role::Paint | Role::Paint2 | Role::Accent | Role::Paint3
        );
        if !team && !role.is_ore() {
            // Rain streaks on steep faces.
            let s = &cfg.streak;
            if ny.abs() < s.max_ny {
                let sv = n(pos, [s.cell_xz_mm, s.cell_y_mm, s.cell_xz_mm], 2, 23);
                let a = ramp(sv, s.from, s.from + s.ramp) * s.strength / 1000;
                base = mul(base, 1000 - a);
            }
            // Dirt streaks below the hatches, on steep faces.
            let dr = &cfg.drip;
            if ny.abs() < s.max_ny {
                let mut a = 0;
                for c in &self.hatches {
                    let (dx, dz) = (i64::from(pos[0] - c[0]), i64::from(pos[2] - c[2]));
                    let dh = isqrt(i128::from(dx * dx + dz * dz)) as i32;
                    let below = c[1] - pos[1];
                    if dh < dr.radius_mm && (0..dr.length_mm).contains(&below) {
                        let w = ramp(dr.radius_mm - dh, 0, dr.radius_mm)
                            * ramp(dr.length_mm - below, 0, dr.length_mm)
                            / 1000;
                        a = a.max(w);
                    }
                }
                if a > 0 {
                    let sv = n(pos, [dr.cell_xz_mm, s.cell_y_mm, dr.cell_xz_mm], 2, 41);
                    let streak = eased(sv, dr.from, dr.from + 200);
                    base = mix(
                        base,
                        dr.colour.map(i32::from),
                        a * streak / 1000 * dr.strength / 1000,
                    );
                }
            }
            // Grime: warped multi-octave dirt, heavier on vertical faces, and a fine mottling.
            let g = &cfg.grime;
            let warp = |off: u32| -> i32 {
                if cfg.noise {
                    (value(pos, [g.warp_cell_mm; 3], seed.wrapping_add(off)) - 512) * g.warp_mm
                        / 512
                } else {
                    0
                }
            };
            let q = [pos[0] + warp(31), pos[1] + warp(32), pos[2] + warp(33)];
            let gv = n(q, sq(g.cell_mm), g.octaves, 35);
            let steep = 1000 - ny.abs();
            let a = (ramp(gv, g.from, g.from + g.ramp) * g.strength / 1000
                * (1000 + g.vertical_boost * steep / 1000)
                / 1000)
                .min(1000);
            base = mix(base, g.colour.map(i32::from), a);
            let fv = n(pos, sq(g.fine_cell_mm), 3, 37);
            base = mul(base, 1000 + (fv - 512) * g.fine_amount / 512);
            // Stains round the hatches, on faces that point up.
            let h = &cfg.hatch_stain;
            if ny > h.min_ny {
                let mut a = 0;
                for c in &self.hatches {
                    let d = distance(*c, pos);
                    a = a.max(ramp(h.radius_mm - d, 0, h.radius_mm));
                }
                base = mix(base, h.colour.map(i32::from), a * h.strength / 1000);
            }
            // Chipped paint on convex hard edges.
            if painted && !ti.hard.is_empty() {
                let c = &cfg.chip;
                let d = ti
                    .hard
                    .iter()
                    .map(|e| line_distance(pos, e[0], e[1]))
                    .min()
                    .unwrap_or(i64::MAX);
                if d < i64::from(c.width_mm) {
                    let near = ramp(c.width_mm - d as i32, 0, c.width_mm);
                    let nv = n(pos, sq(c.cell_mm), 2, 13);
                    let gate = eased(nv, c.from, c.from + c.gate);
                    let a = near * gate / 1000 * c.strength / 1000;
                    let col = if nv >= c.steel_from {
                        c.steel
                    } else {
                        c.colour
                    };
                    base = mix(base, col.map(i32::from), a);
                }
            }
            // The kit's vehicles: rivets, weld beads and track links (WP11.12h).
            if let Some(v) = &cfg.vehicle {
                base = vehicle_marks(v, pos, ti, role, base);
            }
            // Dust on faces that point up.
            let d = &cfg.dust;
            let up = ramp(ny, d.up_from, 1000);
            if up > 0 {
                let nv = n(pos, sq(d.cell_mm), 2, 17);
                let a = d.strength * up / 1000 * (d.floor + nv * (1000 - d.floor) / 1023) / 1000;
                base = mix(base, d.colour.map(i32::from), a);
            }
            // Dust and mud from the ground up.
            let m = &cfg.mud;
            let nv = n(pos, sq(m.cell_mm), 2, 9);
            let ragged = pos[1] + (nv - 512) * m.ragged_mm / 512;
            let mut a = ramp(m.height_mm - ragged, 0, m.height_mm) * m.strength / 1000;
            if role == Role::Rubber {
                a = (a * (1000 + m.rubber_boost) / 1000).min(1000);
            }
            base = mix(base, m.colour.map(i32::from), a);
            // Soot.
            for (c, r) in &self.soot {
                let d = distance(*c, pos);
                if d < *r {
                    let a = ramp(*r - d, 0, *r);
                    let a = a * a / 1000;
                    let nv = n(pos, sq((*r / 4).max(8)), 2, 29);
                    let a = a * (cfg.soot.floor + nv * (1000 - cfg.soot.floor) / 1023) / 1000
                        * cfg.soot.strength
                        / 1000;
                    base = mix(base, cfg.soot.colour.map(i32::from), a);
                }
            }
        }
        // Ambient occlusion and cavity (no light direction), and the underside.
        let a = &cfg.ao;
        let f_ao = (1000 - a.gain * ao.0 / 1000).max(a.floor);
        let f_cav = 1000 - a.cavity_strength * ao.1 / 1000;
        let f_under = 1000 - cfg.underside * (-ny).max(0) / 1000;
        let mut f = f_ao * f_cav / 1000 * f_under / 1000;
        if team {
            f = f.max(cfg.team.light_floor);
        }
        let rgb = mul(base, f).map(|c| c.clamp(0, 255) as u8);
        if chipped {
            // The paint has chipped off: steel shows (alpha 255), not the player colour.
            let steel = cfg.chip.steel;
            return [steel[0], steel[1], steel[2], 255];
        }
        [rgb[0], rgb[1], rgb[2], if team { 0 } else { 255 }]
    }
}
