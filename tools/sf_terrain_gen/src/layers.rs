//! The pattern of each layer kind: per texel a height, a colour weight between the layer's `low`
//! and `high` colour, and a roughness weight. All Q12 (0..=4096) and all from fields that repeat
//! once per tile, so the finished tile has no seam.

use sf_fx_gen::noise::{hash, isqrt, smoothstep};

use crate::config::{Kind, LayerCfg};
use crate::field::Grid;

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
    /// 0 = the colour runs from `low` to `high`; k = 1..=3 runs from `low` to the layer's tint k
    /// (a pebble's own stone colour).
    pub tint: u8,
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
    let grain = g.grain(l.seed, x, y);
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
        tint: 0,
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
    let grain = g.grain(l.seed, x, y);
    // Plates curl up a little toward their edge; each plate has a shade of its own.
    let curl = smoothstep(4096 - e * 4096 / 96);
    let plate = 2600 + curl / 6 + (fine - 2048) / 3;
    let shade = (((id >> 8) & 1023) as i32 - 512) / 2;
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
        tint: 0,
    }
}

fn mud(g: &Grid, l: &LayerCfg, x: u32, y: u32) -> Sample {
    let patch = patches(g, l, x, y);
    let base = g.fbm(l.seed, x, y, l.patch_mm, 3);
    let fine = g.fbm(l.seed ^ 0x21, x, y, l.feature2_mm / 3, 3);
    let grain = g.grain(l.seed, x, y);
    // Clods of 8 to 20 cm (cells of `feature2_mm`): low rounded lumps, drier and lighter on top.
    let c = g.voronoi(l.seed ^ 0x5C, x, y, l.feature2_mm, 80);
    let clod = if (c.id & 127) < 96 {
        let rr = 80 + ((c.id >> 8) & 255) as i32 * 48 / 255;
        smoothstep((rr - c.f1).max(0) * 4096 / rr)
    } else {
        0
    };
    // Puddles (cells of `feature_mm`, `density_pct` of them hold one): a flat water level with a
    // crisp, wobbly shore; the ground rises from the water over half a radius.
    let p = g.voronoi(l.seed ^ 0x7A, x, y, l.feature_mm, 90);
    let (water, shore) = if ((p.id >> 4) & 4095) as i32 <= q(l.density_pct) {
        let pr = 60 + ((p.id >> 8) & 255) as i32 * 30 / 255;
        let wob = (g.fbm(l.seed ^ 0x7B, x, y, l.feature_mm / 4, 3) - 2048) * pr / 3072;
        let d = p.f1 + wob;
        (
            d < pr,
            smoothstep(((d - pr) * 4096 / (pr / 2)).clamp(0, 4096)),
        )
    } else {
        (false, 4096)
    };
    let ground = 1500 + (base - 2048) / 4 + (fine - 2048) / 5 + mul(clod, 2200);
    if water {
        return Sample {
            height: 1100,
            tone: (1950 + (base - 2048) / 8 + (grain - 2048) / 24).clamp(0, 4096),
            patch,
            rough: 0,
            tint: 0,
        };
    }
    let height = 1100 + mul(shore, ground - 1100);
    // Wet at the shore (glossy and dark over a texel or two), dry and rough on the clods.
    let damp = 4096 - smoothstep((shore * 6).min(4096));
    let tone = 2300 + mul(clod, 1100) + (fine - 2048) / 2 + (grain - 2048) / 8 - mul(damp, 800);
    let rough = 2700 + mul(clod, 1396) + (fine - 2048) / 12 - mul(damp, 2400);
    Sample {
        height: height.clamp(0, 4096),
        tone: tone.clamp(0, 4096),
        patch,
        rough: rough.clamp(0, 4096),
        tint: 0,
    }
}

/// A round stone of radius `rr` (Q8 of a cell) at a Voronoi cell, with its top flattened: the
/// height profile (Q12, 0 at the rim) or None outside.
fn flat_dome(f1: i32, rr: i32) -> Option<i32> {
    if f1 >= rr {
        return None;
    }
    let r2 = i64::from(rr) * i64::from(rr);
    let d2 = i64::from(f1) * i64::from(f1);
    let dome = (isqrt((r2 - d2) as u64) as i64 * 4096 / i64::from(rr)) as i32;
    // Clip the dome at 70 %: worn stones have flat tops, not needles.
    Some(dome.min(2867) * 4096 / 2867)
}

/// The three pebble sizes of a stone layer: `feature_mm` and about 0.64 and 0.41 of it.
pub fn pebble_cells(l: &LayerCfg) -> [u32; 3] {
    [l.feature_mm, l.feature_mm * 7 / 11, l.feature_mm * 9 / 22]
}

fn pebbles(g: &Grid, l: &LayerCfg, x: u32, y: u32) -> Sample {
    let patch = patches(g, l, x, y);
    let bed = g.fbm(l.seed ^ 0x11, x, y, l.feature_mm / 4, 2);
    let grain = g.grain(l.seed, x, y);
    let mut height = bed / 6;
    let mut tone = 900 + (bed - 2048) / 3 + (grain - 2048) / 12;
    let mut rough = 3700;
    let mut tint = 0u8;
    // The dark contact shadow in the bed just outside a stone.
    let mut ring = 0;
    let mut stone = |c: crate::field::Cell, rr: i32, lift: i32, amp: i32, base: i32| {
        if let Some(top) = flat_dome(c.f1, rr) {
            let h = lift + mul(top, amp);
            if h > height {
                height = h;
                let own = ((c.id >> 14) & 1023) as i32 - 512;
                tone = base + own + mul(top, 900) + (grain - 2048) / 16;
                rough = 2500 - mul(top, 1500);
                tint = 1 + ((c.id >> 24) % 3) as u8;
            }
        } else {
            let w = (rr / 3).max(8);
            if c.f1 < rr + w {
                ring = ring.max(4096 - (c.f1 - rr) * 4096 / w);
            }
        }
    };
    // Three pebble layers of 110, 70 and 45 mm cells; most cells hold a pebble of 0.27 to 0.47 of
    // the cell in radius, so diameters run from about 2.5 to 10 cm.
    for (k, mm) in pebble_cells(l).into_iter().enumerate() {
        let c = g.voronoi(l.seed ^ ((k as u32 + 1) * 0x3131), x, y, mm, 85);
        if (c.id & 127) > 112 {
            continue;
        }
        let rr = 70 + ((c.id >> 8) & 255) as i32 * 50 / 255;
        let k = k as i32;
        stone(c, rr, 1000 - 200 * k, 2300 - 450 * k, 2300 - 150 * k);
    }
    // A few large stones of 12 to 20 cm in `density_pct` of the cells of two sizes, placed loosely
    // (jitter 90 %) so they show no rows.
    for (k, mm) in [l.feature2_mm, l.feature2_mm * 2 / 3]
        .into_iter()
        .enumerate()
    {
        let c = g.voronoi(l.seed ^ (0x2B + k as u32), x, y, mm, 90);
        if ((c.id >> 4) & 4095) as i32 > q(l.density_pct) {
            continue;
        }
        let rr = q8_of(60 + (c.id >> 24) * 40 / 255, mm);
        let wob = (g.fbm(l.seed ^ 0x2C, x, y, l.feature_mm / 2, 2) - 2048) * rr / 8192;
        let c2 = crate::field::Cell {
            f1: (c.f1 + wob).max(0),
            ..c
        };
        stone(c2, rr, 1500, 2300, 2500);
    }
    if tint == 0 {
        tone -= mul(ring, 700);
        height -= mul(ring, 250);
    }
    Sample {
        height: height.clamp(0, 4096),
        tone: tone.clamp(0, 4096),
        patch,
        rough: rough.clamp(0, 4096),
        tint,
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
