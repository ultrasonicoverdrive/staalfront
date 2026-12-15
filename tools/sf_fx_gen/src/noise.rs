//! Own integer noise: a hash, value noise on a lattice and fractal sums of it. No floats, no
//! trigonometry, no `powf`, so the bytes are the same on every platform.
//!
//! Fixed point: lattice coordinates are Q8 (256 = one lattice cell), noise values are Q12
//! (0..=4095, 4096 = 1.0).

/// A 32-bit hash of a seed and three lattice coordinates.
pub fn hash(seed: u32, x: i32, y: i32, z: i32) -> u32 {
    let mut h = seed ^ 0x9E37_79B9;
    h = (h ^ x as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = (h ^ y as u32).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    h = (h ^ z as u32).wrapping_mul(0x27D4_EB2F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x1656_67B1);
    h ^ (h >> 13)
}

/// Integer square root (floor).
pub fn isqrt(n: u64) -> u64 {
    if n < 2 {
        return n;
    }
    let mut x = 1u64 << (64 - n.leading_zeros()).div_ceil(2);
    loop {
        let y = (x + n / x) >> 1;
        if y >= x {
            return x;
        }
        x = y;
    }
}

/// Smoothstep of a Q12 value (clamped to 0..=4096), result Q12.
pub fn smoothstep(t: i32) -> i32 {
    let t = i64::from(t.clamp(0, 4096));
    ((t * t * (3 * 4096 - 2 * t)) >> 24) as i32
}

/// Linear interpolation of two integers with a Q12 weight.
pub fn lerp(a: i32, b: i32, w: i32) -> i32 {
    a + ((i64::from(b - a) * i64::from(w)) >> 12) as i32
}

fn smooth8(t: i32) -> i32 {
    (t * t * (768 - 2 * t)) >> 16
}

fn lerp8(a: i32, b: i32, w: i32) -> i32 {
    a + (((b - a) * w) >> 8)
}

/// Lattice wrap periods in cells along x and y (0 = no wrap): a noise with a period repeats
/// seamlessly after that many cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Wrap {
    pub x: i32,
    pub y: i32,
}

fn wrapped(v: i32, period: i32) -> i32 {
    if period > 0 { v.rem_euclid(period) } else { v }
}

/// Value noise at a Q8 position, Q12 result (0..=4095).
pub fn value3(seed: u32, x: i32, y: i32, z: i32, wrap: Wrap) -> i32 {
    let (ix, fx) = (x >> 8, x & 255);
    let (iy, fy) = (y >> 8, y & 255);
    let (iz, fz) = (z >> 8, z & 255);
    let (wx, wy, wz) = (smooth8(fx), smooth8(fy), smooth8(fz));
    let corner = |dx: i32, dy: i32, dz: i32| -> i32 {
        let cx = wrapped(ix + dx, wrap.x);
        let cy = wrapped(iy + dy, wrap.y);
        (hash(seed, cx, cy, iz + dz) >> 20) as i32
    };
    let x00 = lerp8(corner(0, 0, 0), corner(1, 0, 0), wx);
    let x10 = lerp8(corner(0, 1, 0), corner(1, 1, 0), wx);
    let x01 = lerp8(corner(0, 0, 1), corner(1, 0, 1), wx);
    let x11 = lerp8(corner(0, 1, 1), corner(1, 1, 1), wx);
    let y0 = lerp8(x00, x10, wy);
    let y1 = lerp8(x01, x11, wy);
    lerp8(y0, y1, wz)
}

/// Fractal sum of `octaves` value noises (each twice the frequency and half the weight),
/// normalised back to Q12. `octaves` is 1..=6.
pub fn fbm3(seed: u32, x: i32, y: i32, z: i32, octaves: u32, wrap: Wrap) -> i32 {
    let mut acc = 0i64;
    let mut total = 0i64;
    for k in 0..octaves {
        let w = i64::from(256i32 >> k);
        let ow = Wrap {
            x: wrap.x << k,
            y: wrap.y << k,
        };
        let v = value3(
            seed.wrapping_add(k.wrapping_mul(0x0101)),
            x << k,
            y << k,
            z << k,
            ow,
        );
        acc += i64::from(v) * w;
        total += w;
    }
    (acc / total) as i32
}
