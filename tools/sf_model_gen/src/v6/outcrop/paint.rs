//! The painter of the outcrop kit (WP11.20d-1): layered stone. The colour of a texel goes by where it lies and which way
//! its face looks: beds, chips and a dark damp foot on the sides; fracture lines, pale worn rims, dust and moss on what
//! looks up. The charts, the packing and the ambient occlusion are the props' painter's ([`props::bake`] over a white
//! model); the colour is multiplied in afterwards, as in the bridge kit.
//!
//! The numbers one turns to change the look are the `paint.*` entries of `assets/design/outcrop_v6.ron`.

use std::collections::BTreeMap;

use crate::kit::{Material, Model, P};
use crate::paint::charts::{FlatLevel, normal, rasterise, unit_pm};
use crate::paint::noise::{eased, fbm, hash3, ramp};
use crate::paint::{self, out};

use super::super::props::Config;
use super::super::props::paint::{self as props, mix, mul};

type C3 = [i32; 3];

/// The numbers of the paint, read once.
pub struct Nums {
    side: u32,
    side_small: u32,
    ao: i32,
    /// `[cell mm, depth per mille]` of the clouds, the blotches and the grain of the stone.
    cloud: [i32; 2],
    blotch: [i32; 2],
    grain: [i32; 2],
    /// The albedo of a side against that of a top, per mille.
    side_dark: i32,
    /// `[thickness mm, depth]` of the beds and `[from, depth]` of the dark lines between them.
    bed: [i32; 2],
    bed_line: [i32; 2],
    /// `[cell mm, depth]` of the chips on a side.
    chip: [i32; 2],
    /// `[cell mm, half width mm, depth, from]` of the fracture lines.
    crack: [i32; 4],
    /// `[cell mm, noise steps a bed, tone per bed, noise steps of its lip, depth of the lip]` of the worn top beds.
    flake: [i32; 5],
    /// `[cell mm, tilt, depth of the seams, mm from the rim]` of the facets of a top.
    facet: [i32; 4],
    /// `[mm from the rim, share, depth]` of the facets that have broken off.
    bite: C3,
    /// `[width mm, lift]` of the worn rim, `[width mm, depth]` of the dirt in a fold.
    rim: [i32; 2],
    fold: [i32; 2],
    /// `[full below mm, gone above mm, depth]` of the dark foot.
    foot: [i32; 3],
    /// The same for the low stones of the scree.
    foot_scree: [i32; 3],
    /// `[cell mm, from, depth]`.
    moss: C3,
    /// `[mm from the rim where the moss is at its best, what the lee of a step adds]`.
    shelter: [i32; 2],
    dust: C3,
    lichen: C3,
    foot_colour: C3,
    moss_dark: C3,
    moss_light: C3,
    moss_dry: C3,
    dust_colour: C3,
    lichen_colour: C3,
    warm: C3,
    side_warm: C3,
}

impl Nums {
    pub fn new(c: &Config) -> Self {
        fn row<const N: usize>(c: &Config, k: &str) -> [i32; N] {
            let r = &c.t(k)[0];
            r.as_slice()
                .try_into()
                .unwrap_or_else(|_| panic!("outcrop_v6.ron: tables.{k}: want {N} numbers"))
        }
        Self {
            side: c.d("paint.side") as u32,
            side_small: c.d("paint.side_small") as u32,
            ao: c.d("paint.ao"),
            cloud: row(c, "paint.cloud"),
            blotch: row(c, "paint.blotch"),
            grain: row(c, "paint.grain"),
            side_dark: c.d("paint.side_dark"),
            bed: row(c, "paint.bed"),
            bed_line: row(c, "paint.bed_line"),
            chip: row(c, "paint.chip"),
            crack: row(c, "paint.crack"),
            flake: row(c, "paint.flake"),
            facet: row(c, "paint.facet"),
            bite: row(c, "paint.bite"),
            rim: row(c, "paint.rim"),
            fold: row(c, "paint.fold"),
            foot: row(c, "paint.foot"),
            foot_scree: row(c, "paint.foot_scree"),
            moss: row(c, "paint.moss"),
            shelter: row(c, "paint.shelter"),
            dust: row(c, "paint.dust"),
            lichen: row(c, "paint.lichen"),
            foot_colour: row(c, "paint.foot_colour"),
            moss_dark: row(c, "paint.moss_dark"),
            moss_light: row(c, "paint.moss_light"),
            moss_dry: row(c, "paint.moss_dry"),
            dust_colour: row(c, "paint.dust_colour"),
            lichen_colour: row(c, "paint.lichen_colour"),
            warm: row(c, "paint.warm"),
            side_warm: row(c, "paint.side_warm"),
        }
    }
}

/// What the painter knows of a triangle.
struct Face {
    base: C3,
    tone: i32,
    n: C3,
    /// Edges where the surface breaks outward (a rim) and inward (a fold).
    rims: Vec<[P; 2]>,
    folds: Vec<[P; 2]>,
}

fn sub(a: P, b: P) -> [f64; 3] {
    [0, 1, 2].map(|k| f64::from(a[k] - b[k]))
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn faces(level: &FlatLevel, materials: &[Material]) -> Vec<Face> {
    let key = |a: P, b: P| if a <= b { (a, b) } else { (b, a) };
    let mut at: BTreeMap<(P, P), Vec<usize>> = BTreeMap::new();
    for (i, t) in level.tris.iter().enumerate() {
        for k in 0..3 {
            at.entry(key(t.v[k], t.v[(k + 1) % 3])).or_default().push(i);
        }
    }
    let normals: Vec<C3> = level.tris.iter().map(|t| unit_pm(normal(&t.v))).collect();
    let middle = |i: usize| -> [f64; 3] {
        let v = &level.tris[i].v;
        [0, 1, 2].map(|k| f64::from(v[0][k] + v[1][k] + v[2][k]) / 3.0)
    };
    let one = |(i, t): (usize, &crate::paint::charts::FlatTri)| {
        let n = normals[i].map(f64::from);
        let (mut rims, mut folds) = (Vec::new(), Vec::new());
        for k in 0..3 {
            let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
            for &j in at[&key(a, b)].iter().filter(|&&j| j != i) {
                let cos = dot(n, normals[j].map(f64::from));
                if cos > 900_000.0 {
                    continue;
                }
                let (p, q) = (middle(i), middle(j));
                let over = dot(n, [q[0] - p[0], q[1] - p[1], q[2] - p[2]]);
                if over < 0.0 { &mut rims } else { &mut folds }.push([a, b]);
            }
        }
        let m = &materials[usize::from(t.mat.0)];
        Face {
            base: m.srgb.map(i32::from),
            tone: i32::from(t.tone),
            n: normals[i],
            rims,
            folds,
        }
    };
    level.tris.iter().enumerate().map(one).collect()
}

fn edge_mm(p: P, edges: &[[P; 2]]) -> i32 {
    let far = |[a, b]: &[P; 2]| {
        let (d, w) = (sub(*b, *a), sub(p, *a));
        let t = (dot(w, d) / dot(d, d).max(1.0)).clamp(0.0, 1.0);
        let r = [0, 1, 2].map(|k| w[k] - t * d[k]);
        dot(r, r).sqrt() as i32
    };
    edges.iter().map(far).min().unwrap_or(10_000)
}

/// `1000 +- depth` for a noise value.
fn sway(noise: i32, depth: i32) -> i32 {
    1000 + (noise - 512) * depth / 512
}

/// The cells round scattered points of a lattice of `cell` mm: how far `p` is from the border between its cell and the
/// next (mm), a hash of its cell, and how high `p` lies on that cell were it tilted some way of its own (-1000 to 1000).
fn shards(p: P, cell: i32, seed: u32) -> (i32, u32, i32) {
    let base = p.map(|v| v.div_euclid(cell));
    let mut near = [(f64::MAX, [0.0; 3], 0u32); 2];
    for i in 0..27 {
        let g = [
            base[0] + i % 3 - 1,
            base[1] + i / 3 % 3 - 1,
            base[2] + i / 9 - 1,
        ];
        let h = hash3(g[0], g[1], g[2], seed);
        let q = [0, 1, 2].map(|k| {
            let part = (h >> (10 * k as u32)) & 1023;
            f64::from(g[k] * cell) + f64::from(part) / 1023.0 * f64::from(cell)
        });
        let d = [0, 1, 2].map(|k| f64::from(p[k]) - q[k]);
        let far = dot(d, d);
        if far < near[0].0 {
            near[1] = near[0];
            near[0] = (far, q, h);
        } else if far < near[1].0 {
            near[1] = (far, q, h);
        }
    }
    let d = [0, 1, 2].map(|k| near[1].1[k] - near[0].1[k]);
    let border = (near[1].0 - near[0].0) / (2.0 * dot(d, d).sqrt().max(1.0));
    let h = near[0].2;
    let way = [0, 1, 2].map(|k| f64::from((h >> (9 * k as u32 + 3)) & 511) - 255.5);
    let off = [0, 1, 2].map(|k| f64::from(p[k]) - near[0].1[k]);
    let tilt = dot(off, way) / dot(way, way).sqrt().max(1.0) * 1600.0 / f64::from(cell);
    (border as i32, h, (tilt as i32).clamp(-1000, 1000))
}

/// `rim_mm` is how far the nearest edge of any top is, `open` how much of the sky the point sees (255: all).
fn colour(s: &Nums, f: &Face, p: P, rim_mm: i32, open: i32) -> C3 {
    let cube = |c: i32| [c, c, c];
    let wobble = fbm(p, cube(150), 3, 61) - 512;
    // A point pushed about, so fracture lines and beds are not ruled.
    let bent = [
        p[0] + wobble / 5,
        p[1],
        p[2] + (fbm(p, cube(170), 2, 62) - 512) / 5,
    ];
    let up = ramp(f.n[1], 450, 850);
    let flank = 1000 - up;
    let mut c = mul(f.base, f.tone);
    c = mix(
        c,
        s.warm,
        eased(fbm(p, cube(s.cloud[0] * 2), 2, 64), 430, 760) * 500 / 1000,
    );
    c = mul(c, sway(fbm(p, cube(s.cloud[0]), 3, 51), s.cloud[1]));
    c = mul(c, sway(fbm(p, cube(s.blotch[0]), 3, 52), s.blotch[1]));
    c = mul(c, sway(fbm(p, cube(s.grain[0]), 2, 53), s.grain[1]));
    // The side: beds that swell, thin out and end, dark lines between them that break off, chipped facets.
    let sag = (fbm([p[0], 0, p[2]], cube(700), 3, 54) - 512) / 3;
    let bed = [bent[0] / 5, p[1] + sag, bent[2] / 5];
    let layer = (fbm(bed, cube(s.bed[0]), 2, 55) + fbm(bed, cube(s.bed[0] * 3), 1, 77)) / 2;
    c = mul(c, 1000 + (layer - 512) * s.bed[1] / 512 * flank / 1000);
    let line = 1000
        - ramp(
            (fbm(bed, cube(s.bed[0] * 2), 1, 56) - 512).abs(),
            0,
            s.bed_line[0],
        );
    let runs = eased(fbm(p, cube(420), 2, 78), 440, 600);
    c = mul(
        c,
        1000 - line * s.bed_line[1] / 1000 * flank / 1000 * runs / 1000,
    );
    let (_, chip, _) = shards([bent[0], bent[1] * 2, bent[2]], s.chip[0], 57);
    let chip = (((chip >> 7) % 1000) as i32 - 500) * s.chip[1] / 500;
    c = mul(c, 1000 + chip * (300 + flank * 7 / 10) / 1000);
    c = mul(c, 1000 - flank * (1000 - s.side_dark) / 1000);
    c = mix(c, s.side_warm, flank * 350 / 1000);
    // On a top the uppermost bed is worn through in places: flat steps with a dark lip.
    let worn_bed = fbm([bent[0], 0, bent[2]], cube(s.flake[0]), 4, 72);
    let step = worn_bed.div_euclid(s.flake[1]);
    let tone = (hash3(step, 0, 0, 73) % 1000) as i32 - 500;
    c = mul(c, 1000 + tone * s.flake[2] / 500 * up / 1000);
    let lip = 1000 - ramp(worn_bed.rem_euclid(s.flake[1]), 0, s.flake[3]);
    c = mul(c, 1000 - lip * s.flake[4] / 1000 * up / 1000);
    // A weathered top is broken into shallow facets, each tilted its own way, worst along the rim, where pieces are off.
    let rim = edge_mm(p, &f.rims) + wobble / 8;
    let (seam, facet, tilt) = shards(bent, s.facet[0], 74);
    let rough = 1000 - ramp(rim, s.facet[3] / 3, s.facet[3]);
    let rough = eased(fbm(p, cube(s.facet[0] * 3), 2, 75), 380, 620).max(rough) * up / 1000;
    c = mul(c, 1000 + tilt * s.facet[1] / 1000 * rough / 1000);
    c = mul(
        c,
        1000 - (1000 - ramp(seam, 2, 12)) * s.facet[2] / 1000 * rough / 1000,
    );
    let off = (1000 - ramp(rim, s.bite[0] - 12, s.bite[0]))
        * i32::from((facet >> 5) % 1000 < s.bite[1] as u32);
    c = mul(c, 1000 - off * s.bite[2] / 1000 * up / 1000);
    // Fracture lines, straight between their corners, here and there.
    let (border, _, _) = shards(bent, s.crack[0], 58);
    let here = eased(fbm(p, cube(s.crack[0]), 2, 59), s.crack[3], s.crack[3] + 90);
    let crack = (1000 - ramp(border, s.crack[1] / 3, s.crack[1])) * here / 1000;
    c = mul(c, 1000 - crack * s.crack[2] / 1000);
    // The rim is worn pale, with gaps; a fold holds dirt.
    let worn = (1000 - ramp(rim, 0, s.rim[0])) * eased(fbm(p, cube(260), 2, 65), 380, 560) / 1000;
    c = mul(c, 1000 + worn * s.rim[1] / 1000);
    let fold = 1000 - ramp(edge_mm(p, &f.folds) + wobble / 8, 0, s.fold[0]);
    c = mix(c, s.dust_colour, fold * s.fold[1] / 2000);
    c = mul(c, 1000 - fold * s.fold[1] / 1000);
    // What lies on a top: dust, moss (in a torn outline, thick in the folds and along fractures), lichen.
    let dust = eased(fbm(p, cube(s.dust[0]), 4, 66), s.dust[1], s.dust[1] + 160);
    c = mix(c, s.dust_colour, up * dust / 1000 * s.dust[2] / 1000);
    // A carpet: it lies where the rim is far or a higher step gives shelter, and leaves worn, high edges bare.
    let lee = (255 - open).clamp(0, 120) * s.shelter[1] / 120;
    let grow = fbm(p, cube(s.moss[0]), 2, 67) * 5 / 10
        + fbm(p, cube(330), 4, 68) * 4 / 10
        + (rim_mm.min(s.shelter[0]) - s.shelter[0]) * 200 / s.shelter[0]
        + lee
        + crack / 14;
    let moss = eased(grow, s.moss[1], s.moss[1] + 60) * ramp(f.n[1], 600, 900) / 1000;
    let tuft = fbm(p, cube(75), 3, 69);
    let green = mul(
        mix(s.moss_dark, s.moss_light, eased(tuft, 380, 700)),
        sway(fbm(p, cube(24), 1, 70), 300),
    );
    let dry = eased(fbm(p, cube(900), 3, 76), 430, 620);
    let green = mix(
        green,
        mul(
            mul(s.moss_dry, sway(tuft, 420)),
            sway(fbm(p, cube(24), 1, 70), 260),
        ),
        dry * 800 / 1000,
    );
    c = mix(c, green, moss * s.moss[2] / 1000);
    let spot = eased(
        fbm(p, cube(s.lichen[0]), 2, 71),
        s.lichen[1],
        s.lichen[1] + 50,
    );
    c = mix(
        c,
        s.lichen_colour,
        spot * s.lichen[2] / 1000 * (1000 - moss) / 1000,
    );
    // The foot stands in the earth: dark and damp, its upper limit uneven.
    let foot = 1000 - eased(p[1] + wobble / 5, s.foot[0], s.foot[1]);
    mix(c, s.foot_colour, foot * s.foot[2] / 1000)
}

/// A texel that some triangle of the finest level covers.
pub struct Sample {
    /// The unit normal of its face, per mille.
    pub n: C3,
    pub y: i32,
    pub rgb: [u8; 3],
    /// Its area on the model, in texels.
    pub area: f64,
}

struct Painted {
    rgba: Vec<u8>,
    side: u32,
    atlas: paint::charts::Atlas,
    levels: Vec<FlatLevel>,
    samples: Vec<Sample>,
    crease_cos: f32,
}

/// The painted texels of the finest level of `model`, for the tests of its colour.
pub fn samples(model: &Model, c: &Config) -> Vec<Sample> {
    painted(model, c).samples
}

/// Paint `model` into a GLB with one base-colour image shared by its levels.
pub fn glb(model: &Model, c: &Config) -> Vec<u8> {
    let p = painted(model, c);
    let png = out::png_bytes(p.side, &p.rgba);
    out::glb_bytes_crease(&model.stem, &p.levels, &p.atlas, &png, p.crease_cos)
}

fn painted(model: &Model, c: &Config) -> Painted {
    let mut s = Nums::new(c);
    if model.stem.ends_with("scree") {
        s.foot = s.foot_scree;
    }
    let mut cfg = props::PaintCfg::shipped();
    // A white model without a surface of its own: what comes back is the ambient occlusion.
    let plain = |m: &Material| (m.name.clone(), "plain".to_owned());
    cfg.kinds = model.materials.iter().map(plain).collect();
    cfg.surfaces.plain.depth = 0;
    cfg.ao.strength = s.ao;
    let steps = std::mem::take(&mut cfg.sides.dilate_steps);
    let blank = |m: &Material| Material {
        name: m.name.clone(),
        srgb: [255; 3],
    };
    let white: Vec<Material> = model.materials.iter().map(blank).collect();
    let small = ["corner", "scree", "rock_small"]
        .iter()
        .any(|s| model.stem.contains(s));
    let px = if small { s.side_small } else { s.side };
    let mut pc = paint::Config::shipped();
    pc.side = px;
    pc.gutter = cfg.sides.gutter;
    pc.hidden_patch = cfg.sides.hidden_patch;
    pc.dilate_steps = 0;
    pc.hidden_colour = cfg.sides.hidden_colour;
    pc.hide_inner_node = String::new();
    pc.hide_inner_z_mm = 0;
    let levels: Vec<FlatLevel> = model.lods.iter().map(FlatLevel::new).collect();
    let props::Baked {
        atlas,
        mut rgba,
        levels,
    } = props::bake(&white, levels, &cfg, &pc, 0, None, None);
    let look: Vec<Vec<Face>> = levels.iter().map(|l| faces(l, &model.materials)).collect();
    // The edges of the tops of every level: where the stone falls away from a face that looks up.
    let edges: Vec<Vec<[P; 2]>> = look
        .iter()
        .map(|l| {
            l.iter()
                .filter(|f| f.n[1] > 850)
                .flat_map(|f| f.rims.clone())
                .collect()
        })
        .collect();
    let texels = rasterise(&levels, &atlas);
    let side = px as usize;
    let mut rows: Vec<_> = rgba.chunks_mut(side * 4).zip(texels.chunks(side)).collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let share = rows.len().div_ceil(threads).max(1);
    std::thread::scope(|sc| {
        for part in rows.chunks_mut(share) {
            let (s, look, edges) = (&s, &look, &edges);
            sc.spawn(move || {
                for (px, row) in part {
                    for (x, t) in row.iter().enumerate() {
                        let Some(t) = t else { continue };
                        let lod = usize::from(t.lod);
                        let f = &look[lod][t.tri as usize];
                        let rim = if f.n[1] > 600 {
                            edge_mm(t.pos, &edges[lod])
                        } else {
                            0
                        };
                        let c = colour(s, f, t.pos, rim, i32::from(px[x * 4]));
                        for k in 0..3 {
                            let open = i32::from(px[x * 4 + k]);
                            px[x * 4 + k] = (c[k] * open / 255).clamp(0, 255) as u8;
                        }
                    }
                }
            });
        }
    });
    let mut samples = Vec::new();
    for (i, t) in texels.iter().enumerate() {
        let Some(t) = t.as_ref().filter(|t| t.lod == 0) else {
            continue;
        };
        let f = &look[0][t.tri as usize];
        let steep = f.n.iter().map(|v| v.abs()).max().unwrap_or(1000).max(1);
        samples.push(Sample {
            n: f.n,
            y: t.pos[1],
            rgb: [0, 1, 2].map(|k| rgba[i * 4 + k]),
            area: 1000.0 / f64::from(steep),
        });
    }
    let covered: Vec<bool> = texels.iter().map(Option::is_some).collect();
    let patch = cfg.sides.hidden_patch as usize;
    dilate(&mut rgba, covered, side, steps, patch);
    Painted {
        rgba,
        side: px,
        atlas,
        levels,
        samples,
        crease_cos: cfg.crease_cos_permille as f32 / 1000.0,
    }
}

/// Spread the painted texels `steps` outward and fill the rest with their mean, so no filter reads an unpainted one.
/// The hidden patch in the last corner stays.
fn dilate(rgba: &mut [u8], mut done: Vec<bool>, side: usize, steps: u32, patch: usize) {
    let n = done.iter().filter(|d| **d).count().max(1);
    let mean: [u8; 3] = [0, 1, 2].map(|k| {
        let sum: usize = (0..done.len())
            .filter(|&i| done[i])
            .map(|i| usize::from(rgba[i * 4 + k]))
            .sum();
        (sum / n) as u8
    });
    for _ in 0..steps {
        let (from, was) = (rgba.to_vec(), done.clone());
        for i in (0..was.len()).filter(|&i| !was[i]) {
            let (x, y) = (i % side, i / side);
            let near: Vec<usize> = (y.saturating_sub(1)..=(y + 1).min(side - 1))
                .flat_map(|b| {
                    (x.saturating_sub(1)..=(x + 1).min(side - 1)).map(move |a| b * side + a)
                })
                .filter(|&j| was[j])
                .collect();
            if near.is_empty() {
                continue;
            }
            for k in 0..3 {
                let sum: usize = near.iter().map(|&j| usize::from(from[j * 4 + k])).sum();
                rgba[i * 4 + k] = (sum / near.len()) as u8;
            }
            done[i] = true;
        }
    }
    for i in (0..done.len()).filter(|&i| !done[i]) {
        if i % side < side - patch || i / side < side - patch {
            rgba[i * 4..i * 4 + 3].copy_from_slice(&mean);
        }
    }
}
