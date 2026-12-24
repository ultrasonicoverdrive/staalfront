//! What the campaign maps are drawn with: fixed noise and shapes with natural outlines, all in integers.
//!
//! Distances are in sixteenths of a cell ([`UNIT`]). Every division is `div_euclid`, so a value left of or above
//! an origin rounds the same way as one right of it, on every machine. There is no canvas with a symmetry here
//! (`gen_skirmish_maps/draw.rs` has one): a campaign map has one start and no image of it.

/// A point in sixteenths of a cell.
pub type Point = (i64, i64);
/// A cell.
pub type Cell = (i32, i32);

/// Sixteenths in a cell.
pub const UNIT: i64 = 16;
/// One: the edge of an ellipse in [`ellipse`], and the number of values of [`lattice`].
pub const ONE: i64 = 1024;

/// The middle of a cell.
pub fn middle((x, y): Cell) -> Point {
    (
        i64::from(x) * UNIT + UNIT / 2,
        i64::from(y) * UNIT + UNIT / 2,
    )
}

/// The corner of a cell (its smallest x and y).
fn corner((x, y): Cell) -> Point {
    (i64::from(x) * UNIT, i64::from(y) * UNIT)
}

/// A fixed number from 0 to 1023 for a seed and two whole numbers.
pub fn lattice(seed: u32, x: i64, y: i64) -> i64 {
    // The low 32 bits are what counts; the callers pass small numbers.
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    i64::from(h & 1023)
}

/// Smooth noise from 0 to 1023: random numbers `period` cells apart, blended.
pub fn noise(seed: u32, p: Point, period: i64) -> i64 {
    let side = period * UNIT;
    // Shifted by 64 cells, so that a point a little off the map still has a positive lattice cell.
    let (x, y) = (p.0 + 64 * UNIT, p.1 + 64 * UNIT);
    let (ix, iy) = (x.div_euclid(side), y.div_euclid(side));
    let blend = |f: i64| (f * f * (3 * side - 2 * f)).div_euclid(side * side);
    let (sx, sy) = (blend(x.rem_euclid(side)), blend(y.rem_euclid(side)));
    let row = |iy: i64| lattice(seed, ix, iy) * (side - sx) + lattice(seed, ix + 1, iy) * sx;
    (row(iy) * (side - sy) + row(iy + 1) * sy).div_euclid(side * side)
}

/// [`noise`] from `-amount` to just under `amount`.
pub fn wobble(seed: u32, p: Point, period: i64, amount: i64) -> i64 {
    ((noise(seed, p, period) - 512) * amount).div_euclid(512)
}

/// The squared distance of a point to the middle of an ellipse, as a share of its edge: 0 in the middle,
/// [`ONE`] on the edge. `at` and `radius` are cells.
pub fn ellipse(p: Point, at: Cell, radius: (i64, i64)) -> i64 {
    let c = corner(at);
    let part = |d: i64, r: i64| (ONE * d * d).div_euclid((r * UNIT) * (r * UNIT));
    part(p.0 - c.0, radius.0) + part(p.1 - c.1, radius.1)
}

/// The squared distance (in sixteenths) of a point to a line of straight pieces between cell corners.
pub fn from_line(p: Point, line: &[Cell]) -> i64 {
    line.windows(2)
        .map(|ends| {
            let (a, b) = (corner(ends[0]), corner(ends[1]));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let length = dx * dx + dy * dy;
            let along = ((p.0 - a.0) * dx + (p.1 - a.1) * dy).clamp(0, length);
            let q = (
                a.0 + (dx * along).div_euclid(length),
                a.1 + (dy * along).div_euclid(length),
            );
            (p.0 - q.0) * (p.0 - q.0) + (p.1 - q.1) * (p.1 - q.1)
        })
        .min()
        .expect("a line has two ends")
}

/// A smooth step: 0 at 0 and below, [`ONE`] at `top` and above.
pub fn smooth(v: i64, top: i64) -> i64 {
    let v = v.clamp(0, top);
    (v * v * (3 * top - 2 * v) * ONE).div_euclid(top * top * top)
}
