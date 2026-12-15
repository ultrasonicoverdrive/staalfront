//! Integer value noise on millimetre positions: a hash of the lattice corner, a fixed-point
//! smoothstep and trilinear mixing, all in integers, so the same bytes come out on every platform.
//! A value is 0..=1023 (512 is the middle).

/// A hash of three lattice coordinates and a seed.
pub fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343)
        ^ (y as u32).wrapping_mul(0xD816_3841)
        ^ (z as u32).wrapping_mul(0xCB1A_B31F)
        ^ seed.wrapping_mul(0x9E37_79B1);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    h
}

fn corner(x: i32, y: i32, z: i32, seed: u32) -> i64 {
    i64::from(hash3(x, y, z, seed) >> 22)
}

/// `3 f^2 - 2 f^3` on 0..=1024.
fn smooth(f: i64) -> i64 {
    (f * f * (3072 - 2 * f)) >> 20
}

fn lerp(a: i64, b: i64, s: i64) -> i64 {
    a + (((b - a) * s) >> 10)
}

/// One octave of value noise at `p` (millimetres) with lattice cells of `cell` millimetres per axis.
pub fn value(p: [i32; 3], cell: [i32; 3], seed: u32) -> i32 {
    let mut i = [0i32; 3];
    let mut s = [0i64; 3];
    for a in 0..3 {
        let c = cell[a].max(1);
        i[a] = p[a].div_euclid(c);
        s[a] = smooth(i64::from(p[a].rem_euclid(c)) * 1024 / i64::from(c));
    }
    let at = |dx: i32, dy: i32, dz: i32| corner(i[0] + dx, i[1] + dy, i[2] + dz, seed);
    let x00 = lerp(at(0, 0, 0), at(1, 0, 0), s[0]);
    let x10 = lerp(at(0, 1, 0), at(1, 1, 0), s[0]);
    let x01 = lerp(at(0, 0, 1), at(1, 0, 1), s[0]);
    let x11 = lerp(at(0, 1, 1), at(1, 1, 1), s[0]);
    lerp(lerp(x00, x10, s[1]), lerp(x01, x11, s[1]), s[2]) as i32
}

/// Fractal noise: `octaves` of [`value`], each with half the cell size and half the weight.
pub fn fbm(p: [i32; 3], cell: [i32; 3], octaves: u32, seed: u32) -> i32 {
    let mut total = 0i64;
    let mut weights = 0i64;
    for o in 0..octaves {
        let w = 1i64 << (octaves - 1 - o);
        let c = cell.map(|c| (c >> o).max(8));
        total += w * i64::from(value(p, c, seed.wrapping_add(101 * o)));
        weights += w;
    }
    (total / weights) as i32
}

/// Clamp `v` from `lo..=hi` to 0..=1000.
pub fn ramp(v: i32, lo: i32, hi: i32) -> i32 {
    if hi <= lo {
        return if v >= hi { 1000 } else { 0 };
    }
    ((i64::from(v - lo) * 1000) / i64::from(hi - lo)).clamp(0, 1000) as i32
}

/// A 0..=1000 ramp eased with the smoothstep.
pub fn eased(v: i32, lo: i32, hi: i32) -> i32 {
    let r = i64::from(ramp(v, lo, hi));
    ((r * r * (3000 - 2 * r)) / 1_000_000) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    const PINNED_HASH: u32 = 0x4e85_3ac1;

    #[test]
    fn values_stay_in_range_and_are_smooth() {
        for i in 0..2000 {
            let p = [i * 37 - 5000, i * 11, i * 5 - 300];
            let v = fbm(p, [900, 900, 900], 3, 7);
            assert!((0..=1023).contains(&v), "{v}");
        }
        // Neighbouring millimetres differ by little.
        let a = value([1000, 0, 0], [400, 400, 400], 3);
        let b = value([1001, 0, 0], [400, 400, 400], 3);
        assert!((a - b).abs() <= 3);
    }

    #[test]
    fn the_hash_is_pinned() {
        assert_eq!(hash3(1, 2, 3, 4), PINNED_HASH);
    }
}
