//! One splat tile set: the albedo (sRGB colour, height in alpha) and the normal map (linear normal
//! x and y, roughness, metal), made from a layer's pattern.

use sf_fx_gen::image::Image;
use sf_fx_gen::noise::{isqrt, lerp};

use crate::config::{Config, Kind, LayerCfg};
use crate::field::Grid;
use crate::layers::{Sample, sample};

/// The finished files of one layer, plus the numbers the tests and the manifest read.
#[derive(Clone, Debug)]
pub struct Tile {
    pub name: String,
    /// RGBA8 sRGB: RGB = colour, A = height.
    pub albedo: Image,
    /// RGBA8 linear: R, G = normal x, y as `128 + 127 * n`; B = roughness; A = metal (0).
    pub nr: Image,
}

/// Luma of an sRGB colour, the Rec. 709 weights in 1/256 (54 + 183 + 19 = 256).
pub fn luma(c: [i32; 3]) -> i32 {
    (54 * c[0] + 183 * c[1] + 19 * c[2] + 128) >> 8
}

fn div_round(a: i64, b: i64) -> i64 {
    if (a >= 0) == (b >= 0) {
        (a + b / 2) / b
    } else {
        (a - b / 2) / b
    }
}

/// Grade colours onto a mean and a luma standard deviation: every colour's offset from the mean is
/// scaled by one factor, so the hue variation of the pattern stays. Values are clamped to 0..=255.
pub fn grade(cols: &mut [[i32; 3]], mean: [u8; 3], contrast: u32) {
    let n = cols.len().max(1) as i64;
    let mut sum = [0i64; 3];
    for c in cols.iter() {
        for k in 0..3 {
            sum[k] += i64::from(c[k]);
        }
    }
    let m = [
        div_round(sum[0], n),
        div_round(sum[1], n),
        div_round(sum[2], n),
    ];
    // Luma variance in 1/256 steps squared.
    let mut var = 0i64;
    for c in cols.iter() {
        let l = 54 * (i64::from(c[0]) - m[0])
            + 183 * (i64::from(c[1]) - m[1])
            + 19 * (i64::from(c[2]) - m[2]);
        var += l * l;
    }
    // Standard deviation in luma steps, Q8.
    let std_q8 = isqrt((var / n) as u64).max(1) as i64;
    // Scale in Q12: contrast / std.
    let k = i64::from(contrast) * 256 * 4096 / std_q8;
    for c in cols.iter_mut() {
        for ch in 0..3 {
            let off = i64::from(c[ch]) - m[ch];
            let v = i64::from(mean[ch]) + div_round(off * k, 4096);
            c[ch] = v.clamp(0, 255) as i32;
        }
    }
}

/// The pattern of a layer over the whole tile, row-major.
pub fn pattern(config: &Config, l: &LayerCfg) -> Vec<Sample> {
    let g = Grid {
        side: config.side,
        tile_mm: config.tile_mm,
    };
    let s = config.side;
    let mut out = Vec::with_capacity((s * s) as usize);
    for y in 0..s {
        for x in 0..s {
            out.push(sample(&g, l, x, y));
        }
    }
    out
}

fn mix(a: [u8; 3], b: [u8; 3], w: i32) -> [i32; 3] {
    [
        lerp(i32::from(a[0]), i32::from(b[0]), w),
        lerp(i32::from(a[1]), i32::from(b[1]), w),
        lerp(i32::from(a[2]), i32::from(b[2]), w),
    ]
}

/// The heights of a pattern in the albedo's alpha scale (0..=255).
fn alpha_of(l: &LayerCfg, h: i32) -> u8 {
    let (lo, hi) = (i32::from(l.height.0), i32::from(l.height.1));
    (lo + ((hi - lo) * h.clamp(0, 4096) + 2048) / 4096) as u8
}

/// The Sobel gradient of a square height field at (x, y): (gx, gy), the sum of 8 texel steps.
/// `wrap` repeats the field across the tile edge; without it the border texel repeats.
pub fn sobel(h: &[i32], side: u32, x: u32, y: u32, wrap: bool) -> (i64, i64) {
    let s = side as i32;
    let at = |dx: i32, dy: i32| -> i64 {
        let (mut sx, mut sy) = (x as i32 + dx, y as i32 + dy);
        if wrap {
            sx = sx.rem_euclid(s);
            sy = sy.rem_euclid(s);
        } else {
            sx = sx.clamp(0, s - 1);
            sy = sy.clamp(0, s - 1);
        }
        i64::from(h[(sy * s + sx) as usize])
    };
    let gx = (at(1, -1) + 2 * at(1, 0) + at(1, 1)) - (at(-1, -1) + 2 * at(-1, 0) + at(-1, 1));
    let gy = (at(-1, 1) + 2 * at(0, 1) + at(1, 1)) - (at(-1, -1) + 2 * at(0, -1) + at(1, -1));
    (gx, gy)
}

/// One normal component `c` of a vector of length `len`, as `128 + 127 * c / len`, rounded.
fn encode(c: i64, len: i64) -> u8 {
    (128 + div_round(c * 127, len.max(1))).clamp(1, 255) as u8
}

/// The two images of one layer.
pub fn build(config: &Config, l: &LayerCfg) -> Tile {
    if l.kind == Kind::Soil {
        return crate::ore::build_soil(config, l);
    }
    let s = config.side;
    let pat = pattern(config, l);
    let mut cols: Vec<[i32; 3]> = pat
        .iter()
        .map(|p| {
            let top = match p.tint {
                0 => l.high,
                k => l.tints[usize::from(k - 1)],
            };
            let base = mix(l.low, top, p.tone);
            let pw = p.patch * l.patch_pct as i32 / 100;
            let pc = [
                base[0].clamp(0, 255) as u8,
                base[1].clamp(0, 255) as u8,
                base[2].clamp(0, 255) as u8,
            ];
            mix(pc, l.patch, pw)
        })
        .collect();
    // Grain per texel before the grade, so it scales with the contrast.
    for (i, c) in cols.iter_mut().enumerate() {
        let (x, y) = (i as u32 % s, i as u32 / s);
        let g = crate::field::texel_hash(l.seed ^ 0xABCD, x, y);
        let amp = l.grain as i32;
        let d = (g * (2 * amp + 1)) / 4096 - amp;
        for v in c.iter_mut() {
            *v += d;
        }
    }
    grade(&mut cols, l.mean, l.contrast);
    let mut albedo = Image::new(s, s, [0; 4]);
    for (i, (c, p)) in cols.iter().zip(&pat).enumerate() {
        let (x, y) = (i as u32 % s, i as u32 / s);
        albedo.set(
            x,
            y,
            [c[0] as u8, c[1] as u8, c[2] as u8, alpha_of(l, p.height)],
        );
    }
    // Relief in tenths of a millimetre, for the normal.
    let relief: Vec<i32> = pat
        .iter()
        .map(|p| ((i64::from(p.height) * i64::from(l.relief_mm) * 10) >> 12) as i32)
        .collect();
    let t10 = config.texel_mm10().max(1);
    let (r0, r1) = (i32::from(l.roughness.0), i32::from(l.roughness.1));
    let mut nr = Image::new(s, s, [0; 4]);
    for y in 0..s {
        for x in 0..s {
            let (gx, gy) = sobel(&relief, s, x, y, true);
            // Slope = g / (8 texels); the normal is (-slope x, -slope y, 1), Q12.
            let nx = -gx * 4096 / (8 * t10);
            let ny = -gy * 4096 / (8 * t10);
            let len = isqrt((nx * nx + ny * ny + 4096 * 4096) as u64) as i64;
            let p = pat[(y * s + x) as usize];
            let rough = (r0 + ((r1 - r0) * p.rough.clamp(0, 4096) + 2048) / 4096) as u8;
            nr.set(x, y, [encode(nx, len), encode(ny, len), rough, 0]);
        }
    }
    Tile {
        name: l.name.clone(),
        albedo,
        nr,
    }
}
