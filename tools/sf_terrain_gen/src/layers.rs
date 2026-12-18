//! The pattern of each layer kind: per texel a height, a colour weight between the layer's `low`
//! and `high` colour, and a roughness weight. All Q12 (0..=4096) and all from fields that repeat
//! once per tile, so the finished tile has no seam.

use sf_fx_gen::noise::{hash, isqrt, smoothstep};

use crate::config::{Kind, LayerCfg};
use crate::field::{Grid, texel_hash};

/// One texel of a layer's pattern, Q12.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sample {
    /// 0 = lowest ground, 4096 = highest feature.
    pub height: i32,
    /// 0 = the `low` colour, 4096 = the `high` colour.
    pub tone: i32,
    /// How far the texel leans to the `patch` colour.
    pub patch: i32,
    /// 0 = the low end of the roughness range, 4096 = the high end.
    pub rough: i32,
}

/// Directions of grass clumps over a half turn, Q12 (cos, sin).
const DIRS: [(i32, i32); 8] = [
    (4096, 0),
    (3784, 1567),
    (2896, 2896),
    (1567, 3784),
    (0, 4096),
    (-1567, 3784),
    (-2896, 2896),
    (-3784, 1567),
];

fn q(pct: u32) -> i32 {
    pct as i32 * 4096 / 100
}

fn mul(a: i32, b: i32) -> i32 {
    ((i64::from(a) * i64::from(b)) >> 12) as i32
}

/// Q12 of `mm` against a lattice cell of `cell_mm`, in Q8 of the cell.
fn q8_of(mm: u32, cell_mm: u32) -> i32 {
    (mm as i32 * 256 / cell_mm.max(1) as i32).max(1)
}

/// The patches: slow noise that shifts the colour and the density, Q12.
fn patches(g: &Grid, l: &LayerCfg, x: u32, y: u32) -> i32 {
    g.fbm(l.seed ^ 0x5A5A, x, y, l.patch_mm, 3)
}

/// A clump of blades: the dome of the clump times streaks across a direction of its own.
/// Returns (height, brightness of the blade), Q12; (0, 0) outside every clump.
fn clump(g: &Grid, l: &LayerCfg, seed: u32, mm: u32, density: i32, x: u32, y: u32) -> (i32, i32) {
    let c = g.voronoi(seed, x, y, mm, 80);
    if ((c.id >> 4) & 4095) as i32 > density {
        return (0, 0);
    }
    // Clump radius 0.55 to 0.9 of a cell.
    let rr = 140 + ((c.id >> 16) & 255) as i32 * 90 / 255;
    if c.f1 >= rr {
        return (0, 0);
    }
    let dome = smoothstep((rr - c.f1) * 4096 / rr);
    let (cs, sn) = DIRS[(c.id >> 24) as usize & 7];
    // Across the blades and along them, Q8 of a cell.
    let across = (c.dx * sn - c.dy * cs) >> 12;
    let along = (c.dx * cs + c.dy * sn) >> 12;
    let bw = q8_of(l.line_mm, mm);
    let idx = across.div_euclid(bw);
    let frac = across.rem_euclid(bw);
    let blade = (hash(seed, idx, (c.id & 0xFFFF) as i32, 3) >> 20) as i32;
    // A blade is a ridge across its width, and its tip thins out along its length.
    let ridge = 4096 - ((2 * frac - bw).abs() * 4096 / bw);
    let tip = 4096 - smoothstep(along.abs() * 4096 / rr);
    let h = mul(dome, 1600 + mul(blade, 2496));
    let h = mul(h, 2400 + mul(ridge, 1696));
    let h = mul(h, 2048 + tip / 2);
    (h, blade)
}

fn grass(g: &Grid, l: &LayerCfg, x: u32, y: u32) -> Sample {
    let patch = patches(g, l, x, y);
    // Denser where the patch noise is high: patches of 0.4 to 0.8 m of thicker grass.
    let density = (q(l.density_pct) + (patch - 2048) / 3).clamp(0, 4096);
    let (h1, b1) = clump(g, l, l.seed, l.feature_mm, density, x, y);
    let (h2, b2) = clump(g, l, l.seed ^ 0x77, l.feature2_mm, density, x, y);
    let (h, b) = if h1 >= h2 { (h1, b1) } else { (h2, b2) };
    // The soil between the clumps: low and dark, with a little fine relief.
    let soil = g.fbm(l.seed ^ 0x33, x, y, l.feature2_mm / 2, 2) / 6;
    let height = (soil + h).clamp(0, 4096);
    let grain = texel_hash(l.seed, x, y);
    let tone = if h > 0 {
        (mul(h, 2600) + mul(b, 1100) + 400 + (grain - 2048) / 8).clamp(0, 4096)
    } else {
        (soil / 2 + (grain - 2048) / 10).clamp(0, 4096)
    };
    Sample {
        height,
        tone,
        patch,
        rough: (4096 - h / 2).clamp(0, 4096),
    }
}

/// Distance of a texel from the nearest crack of a Voronoi plate pattern, Q8 of a cell, with the
/// crack line wobbled by noise.
fn crack_distance(g: &Grid, l: &LayerCfg, seed: u32, mm: u32, x: u32, y: u32) -> (i32, u32) {
    let c = g.voronoi(seed, x, y, mm, 75);
    let wobble = (g.fbm(seed ^ 0x99, x, y, mm / 6, 2) - 2048) * q8_of(l.line_mm, mm) / 2048;
    (((c.f2 - c.f1) / 2 + wobble).max(0), c.id)
}

fn cracked(g: &Grid, l: &LayerCfg, x: u32, y: u32) -> Sample {
    let patch = patches(g, l, x, y);
    let half = q8_of(l.line_mm, l.feature_mm) / 2;
    let (e, id) = crack_distance(g, l, l.seed, l.feature_mm, x, y);
    // 1 in the crack, 0 on the plate, over a soft edge of one crack half-width.
    let crack = 4096 - smoothstep((e - half) * 4096 / half.max(1));
    let half2 = q8_of(l.line_mm, l.feature2_mm) * 3 / 10;
    let (e2, _) = crack_distance(g, l, l.seed ^ 0x1F, l.feature2_mm, x, y);
    let sub = (4096 - smoothstep((e2 - half2) * 4096 / half2.max(1))) / 2;
    let fine = g.fbm(l.seed ^ 0x44, x, y, l.feature2_mm / 4, 3);
    let grain = texel_hash(l.seed, x, y);
    // Plates curl up a little toward their edge; each plate has a shade of its own.
    let curl = smoothstep(4096 - e * 4096 / 96);
    let plate = 2600 + curl / 6 + (fine - 2048) / 3;
    let shade = ((id >> 8) & 1023) as i32 - 512;
    let cut = crack.max(sub);
    let height = mul(plate, 4096 - cut).clamp(0, 4096);
    let tone = (mul(
        2600 + shade + (fine - 2048) / 2 + (grain - 2048) / 6,
        4096 - cut,
    ) + mul(300, cut))
    .clamp(0, 4096);
    Sample {
        height,
        tone,
        patch,
        rough: (fine + (grain - 2048) / 4).clamp(0, 4096),
    }
}

fn mud(g: &Grid, l: &LayerCfg, x: u32, y: u32) -> Sample {
    let patch = patches(g, l, x, y);
    let base = g.fbm(l.seed, x, y, l.feature_mm, 4);
    let fine = g.fbm(l.seed ^ 0x21, x, y, l.feature2_mm, 3);
    // A soft rut: a band along y whose centre wanders with a noise of y alone.
    let wander = g.fbm(l.seed ^ 0x65, 0, y, l.patch_mm, 2);
    let side = i64::from(g.side);
    let centre = side / 3 + (i64::from(wander) - 2048) * side / 4 / 2048;
    let off = (i64::from(x) - centre).rem_euclid(side);
    let dist = off.min(side - off) as i32;
    let rut_px = (l.line_mm as i64 * side / i64::from(g.tile_mm)).max(2) as i32;
    let rut = 4096 - smoothstep(dist * 4096 / rut_px);
    let ground = (base - mul(rut, 350) + (fine - 2048) / 3).clamp(0, 4096);
    // Puddles: about the lowest `density_pct` of the ground is wet (the noise is centred on 2048
    // with a spread of roughly 500).
    let wet_line = 2048 + (q(l.density_pct) - 2048) / 5;
    let wet = 4096 - smoothstep((ground - wet_line + 250) * 4096 / 500);
    let grain = texel_hash(l.seed, x, y);
    // The colour follows the fine texture most: the tile-sized puddle shapes would repeat visibly
    // every 4 m, so they show mostly in the roughness (wet = glossy) and only a little in colour.
    let tone = (2048 + (base - 2048) / 8 + (fine - 2048) * 3 / 4 - wet / 25 + (grain - 2048) / 10)
        .clamp(0, 4096);
    Sample {
        height: ground,
        tone,
        patch,
        rough: (4096 - wet + (fine - 2048) / 6).clamp(0, 4096),
    }
}

/// A round stone of radius `rr` (Q8) at a Voronoi cell: (dome height, cell id), or None.
fn stone(c: crate::field::Cell, rr: i32) -> Option<(i32, u32)> {
    if c.f1 >= rr {
        return None;
    }
    let r2 = i64::from(rr) * i64::from(rr);
    let d2 = i64::from(c.f1) * i64::from(c.f1);
    let dome = (isqrt((r2 - d2) as u64) as i64 * 4096 / i64::from(rr)) as i32;
    Some((dome, c.id))
}

fn pebbles(g: &Grid, l: &LayerCfg, x: u32, y: u32) -> Sample {
    let patch = patches(g, l, x, y);
    let bed = g.fbm(l.seed ^ 0x11, x, y, l.feature_mm / 3, 2);
    let grain = texel_hash(l.seed, x, y);
    let mut height = bed / 5;
    let mut tone = 700 + (bed - 2048) / 2 + (grain - 2048) / 8;
    let mut rough = 3600;
    // Small pebbles: two staggered layers, most cells hold one, 0.5 to 0.9 of a half cell.
    for (k, mm) in [l.feature_mm, l.feature_mm * 3 / 4].into_iter().enumerate() {
        let c = g.voronoi(l.seed ^ (k as u32 * 0x3131), x, y, mm, 70);
        if (c.id & 127) > 108 {
            continue;
        }
        let rr = 64 + ((c.id >> 8) & 255) as i32 * 52 / 255;
        if let Some((dome, id)) = stone(c, rr) {
            let h = 900 + mul(dome, 2000 + ((id >> 20) & 511) as i32);
            if h > height {
                height = h;
                let own = ((id >> 12) & 1023) as i32 * 2;
                // A darker rim where the pebble meets the bed, lighter and varied on top.
                tone = 1200 + own + mul(dome, 1300) + (grain - 2048) / 8;
                rough = 2600 - mul(dome, 1600);
            }
        }
    }
    // A few large stones, 12 to 20 cm, in `density_pct` of the large cells.
    let c = g.voronoi(l.seed ^ 0x2B, x, y, l.feature2_mm, 60);
    if ((c.id >> 4) & 4095) as i32 <= q(l.density_pct) {
        let rr = q8_of(60 + (c.id >> 24) * 40 / 255, l.feature2_mm);
        let wob = (g.fbm(l.seed ^ 0x2C, x, y, l.feature_mm, 2) - 2048) * rr / 8192;
        let c2 = crate::field::Cell {
            f1: (c.f1 + wob).max(0),
            ..c
        };
        if let Some((dome, id)) = stone(c2, rr) {
            let h = 1800 + mul(dome, 2296);
            if h > height {
                height = h;
                tone = 1800 + ((id >> 12) & 1023) as i32 + mul(dome, 600) + (grain - 2048) / 8;
                rough = 2000 - mul(dome, 1200);
            }
        }
    }
    Sample {
        height: height.clamp(0, 4096),
        tone: tone.clamp(0, 4096),
        patch,
        rough: rough.clamp(0, 4096),
    }
}

/// The pattern of one layer at one texel.
pub fn sample(g: &Grid, l: &LayerCfg, x: u32, y: u32) -> Sample {
    match l.kind {
        Kind::Grass => grass(g, l, x, y),
        Kind::Cracked => cracked(g, l, x, y),
        Kind::Mud => mud(g, l, x, y),
        Kind::Pebbles => pebbles(g, l, x, y),
    }
}
