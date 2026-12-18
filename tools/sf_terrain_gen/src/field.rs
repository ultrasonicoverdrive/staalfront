//! Noise fields that repeat exactly once per tile: value noise and Voronoi cells on a lattice whose
//! period is a whole number of cells per tile. Integer only (the noise of `sf_fx_gen`).

use sf_fx_gen::noise::{Wrap, fbm3, hash, isqrt};

/// A square tile of `side` texels covering `tile_mm` millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub side: u32,
    pub tile_mm: u32,
}

impl Grid {
    /// Lattice cells per tile for a feature of about `mm` millimetres (at least 1, so the field
    /// always repeats after one tile).
    pub fn cells(&self, mm: u32) -> i32 {
        ((self.tile_mm + mm / 2) / mm).max(1) as i32
    }

    /// The Q8 lattice coordinate of the centre of texel `t` with `n` cells per tile.
    fn lattice(&self, t: u32, n: i32) -> i32 {
        ((2 * i64::from(t) + 1) * i64::from(n) * 128 / i64::from(self.side)) as i32
    }

    /// Fractal value noise with features of about `mm`, Q12, repeating once per tile.
    pub fn fbm(&self, seed: u32, x: u32, y: u32, mm: u32, octaves: u32) -> i32 {
        let n = self.cells(mm);
        fbm3(
            seed,
            self.lattice(x, n),
            self.lattice(y, n),
            0,
            octaves,
            Wrap { x: n, y: n },
        )
    }

    /// The per-texel grain hash of texel (x, y), Q12, repeating once per tile like every field (the
    /// texel is taken modulo the side, so the same texel of the next tile gets the same grain).
    pub fn grain(&self, seed: u32, x: u32, y: u32) -> i32 {
        texel_hash(seed, x % self.side, y % self.side)
    }

    /// The Voronoi cells of features of about `mm` around texel (x, y), repeating once per tile.
    /// `jitter_pct` is how far a cell's point may move from the cell centre (at most 90).
    pub fn voronoi(&self, seed: u32, x: u32, y: u32, mm: u32, jitter_pct: i32) -> Cell {
        let n = self.cells(mm);
        let (px, py) = (self.lattice(x, n), self.lattice(y, n));
        let (ix, fx) = (px >> 8, px & 255);
        let (iy, fy) = (py >> 8, py & 255);
        let mut best = Cell {
            f1: i32::MAX,
            f2: i32::MAX,
            id: 0,
            dx: 0,
            dy: 0,
        };
        for oy in -1..=1 {
            for ox in -1..=1 {
                let cx = (ix + ox).rem_euclid(n);
                let cy = (iy + oy).rem_euclid(n);
                let h = hash(seed, cx, cy, 0);
                let jx = 128 + (((h & 255) as i32 - 128) * jitter_pct) / 100;
                let jy = 128 + ((((h >> 8) & 255) as i32 - 128) * jitter_pct) / 100;
                // Texel minus the cell's point, Q8 of a cell.
                let dx = fx - (ox * 256 + jx);
                let dy = fy - (oy * 256 + jy);
                let d =
                    isqrt((i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy)) as u64)
                        as i32;
                if d < best.f1 {
                    best.f2 = best.f1;
                    best.f1 = d;
                    best.id = hash(seed, cx, cy, 1);
                    best.dx = dx;
                    best.dy = dy;
                } else if d < best.f2 {
                    best.f2 = d;
                }
            }
        }
        best
    }
}

/// The nearest Voronoi point of a texel: distances in Q8 of a cell (256 = one cell).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// Distance to the nearest and the second nearest point.
    pub f1: i32,
    pub f2: i32,
    /// A hash of the nearest cell, the same for every texel of the cell.
    pub id: u32,
    /// The texel's offset from the nearest point.
    pub dx: i32,
    pub dy: i32,
}

/// A per-texel hash value in Q12, for grain.
pub fn texel_hash(seed: u32, x: u32, y: u32) -> i32 {
    (hash(seed, x as i32, y as i32, 7) >> 20) as i32
}
