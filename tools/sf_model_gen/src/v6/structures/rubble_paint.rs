//! The painted surface of a rubble mound (WP11.14l-1): bricks, broken bricks and lumps of concrete lying over one
//! another in dust and ash, each with a lit and a dark edge and a shadow, and bare earth where the heap runs out. Laid
//! out over the ground plan (x, z), so it runs on over the facets of the mound. Whole numbers only.

use serde::Deserialize;

use crate::kit::{ONE, P, cos64, scale, sin64};
use crate::paint::noise::{eased, fbm, hash3};
use crate::v6::props::paint::{mix, mul, rgb};

/// The numbers (`rubble` of `assets/design/props_paint_v6.ron`): millimetres and thousandths.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rubble {
    /// The layers of pieces from the bottom up: one piece per cell of this size, its half length (least, most) and the
    /// share of cells that have one.
    pub layers: Vec<Layer>,
    pub brick: Vec<[u8; 3]>,
    pub concrete: Vec<[u8; 3]>,
    /// Charred wood and iron.
    pub dark: Vec<[u8; 3]>,
    pub dark_share: i32,
    /// The share of brick swings between these over patches of `patch_mm`.
    pub patch_mm: i32,
    pub brick_share: (i32, i32),
    /// The lit and the dark edge: width and strength; the shadow a piece throws: length and strength.
    pub edge_mm: i32,
    pub edge_depth: i32,
    pub shadow_mm: i32,
    pub shadow_depth: i32,
    /// Ash and mortar dust over everything, in clouds.
    pub dust: [u8; 3],
    pub dust_cell: i32,
    pub dust_from: i32,
    pub dust_depth: i32,
    /// The heap turns to earth of this colour between these heights.
    pub earth: [u8; 3],
    pub earth_mm: (i32, i32),
}

impl Rubble {
    /// Range checks.
    ///
    /// # Errors
    /// Text naming the field.
    pub fn check(&self) -> Result<(), String> {
        for (name, list) in [
            ("brick", &self.brick),
            ("concrete", &self.concrete),
            ("dark", &self.dark),
        ] {
            if list.is_empty() {
                return Err(format!("rubble.{name}: at least one colour"));
            }
        }
        for (cell, (least, most), share) in &self.layers {
            // A piece is looked for in the cells next to its own only.
            if *cell < 20
                || *least < 1
                || most < least
                || most > cell
                || !(0..=1000).contains(share)
            {
                return Err(format!(
                    "rubble.layers {:?}: a cell of at least 20 mm, half lengths rising from 1 to the cell, a share 0 to 1000",
                    (cell, (least, most), share)
                ));
            }
        }
        for (name, v, lo, hi) in [
            ("dark_share", self.dark_share, 0, 1000),
            ("patch_mm", self.patch_mm, 20, 20_000),
            ("brick_share.0", self.brick_share.0, 0, 1000),
            ("brick_share.1", self.brick_share.1, 0, 1000),
            ("edge_mm", self.edge_mm, 0, 200),
            ("edge_depth", self.edge_depth, 0, 1000),
            ("shadow_mm", self.shadow_mm, 0, 200),
            ("shadow_depth", self.shadow_depth, 0, 1000),
            ("dust_cell", self.dust_cell, 20, 20_000),
            ("dust_from", self.dust_from, 0, 1000),
            ("dust_depth", self.dust_depth, 0, 1000),
            ("earth_mm.0", self.earth_mm.0, 0, 2000),
            ("earth_mm.1", self.earth_mm.1, self.earth_mm.0 + 1, 3000),
        ] {
            if !(lo..=hi).contains(&v) {
                return Err(format!("rubble.{name} = {v}: must be {lo} to {hi}"));
            }
        }
        Ok(())
    }
}

/// Cell, half length (least, most), share.
pub type Layer = (i32, (i32, i32), i32);

struct Piece {
    id: u32,
    /// The light on its edge: positive lit, negative dark, 0 on its face.
    edge: i32,
}

/// The piece of a layer that lies on top at `(x, z)`.
fn piece(r: &Rubble, (cell, half, share): Layer, x: i32, z: i32, seed: u32) -> Option<Piece> {
    let (ci, ck) = (x.div_euclid(cell), z.div_euclid(cell));
    let mut best: Option<Piece> = None;
    for i in ci - 1..=ci + 1 {
        for k in ck - 1..=ck + 1 {
            let id = hash3(i, 0, k, seed);
            if (id % 1000) as i32 >= share || best.as_ref().is_some_and(|b| b.id > id) {
                continue;
            }
            let h = |n: i32| ((hash3(i, n, k, seed) >> 8) % 1000) as i32;
            let (px, pz) = (cell * i + cell * h(1) / 1000, cell * k + cell * h(2) / 1000);
            let a = half.0 + (half.1 - half.0) * h(3) / 1000;
            let b = a * (420 + h(4) * 380 / 1000) / 1000;
            let turn = h(5) * 64 / 1000;
            let (s, c) = (sin64(turn), cos64(turn));
            let (dx, dz) = (x - px, z - pz);
            let (u, v) = (scale(dx, c) + scale(dz, s), scale(dz, c) - scale(dx, s));
            // Some have a corner knocked off.
            let bevel = a * b * (1500 + h(6) / 2) / 1000;
            if u.abs() > a || v.abs() > b || u.abs() * b + v.abs() * a > bevel {
                continue;
            }
            let (du, dv) = (a - u.abs(), b - v.abs());
            let edge = if du.min(dv) >= r.edge_mm {
                0
            } else {
                // The way the nearest edge looks, against light from the upper left (-x, -z).
                let (nx, nz) = if du < dv {
                    (c * u.signum(), s * u.signum())
                } else {
                    (-s * v.signum(), c * v.signum())
                };
                -(nx + nz) * 700 / ONE
            };
            best = Some(Piece { id, edge });
        }
    }
    best
}

/// The colour of one texel.
pub fn surface(r: &Rubble, seed: u32, base: [i32; 3], p: P) -> [i32; 3] {
    let n = |cell: i32, oct: u32, off: u32| fbm(p, [cell; 3], oct, seed.wrapping_add(off));
    let patch = eased(n(r.patch_mm, 2, 61), 330, 690);
    let bricks = r.brick_share.0 + (r.brick_share.1 - r.brick_share.0) * patch / 1000;
    let mut c = mul(base, 640 + n(90, 3, 62) * 500 / 1000);
    let mut lit = 1000;
    for (i, &layer) in r.layers.iter().enumerate() {
        let s = seed.wrapping_add(700 + i as u32 * 13);
        if let Some(q) = piece(r, layer, p[0], p[2], s) {
            let pick = |list: &[[u8; 3]]| rgb(list[(q.id >> 12) as usize % list.len()]);
            let kind = ((q.id >> 4) % 1000) as i32;
            c = if kind < r.dark_share {
                pick(&r.dark)
            } else if kind < r.dark_share + bricks * (1000 - r.dark_share) / 1000 {
                pick(&r.brick)
            } else {
                pick(&r.concrete)
            };
            c = mul(c, 860 + n(60, 2, 63 + i as u32) * 280 / 1000);
            lit = 1000 + q.edge * r.edge_depth / 1000;
        } else if piece(r, layer, p[0] - r.shadow_mm, p[2] - r.shadow_mm, s).is_some() {
            lit = lit * (1000 - r.shadow_depth) / 1000;
        }
    }
    c = mul(c, lit);
    let dust = eased(n(r.dust_cell, 3, 71), r.dust_from, r.dust_from + 220);
    c = mix(
        c,
        mul(rgb(r.dust), 800 + n(70, 2, 72) * 400 / 1000),
        dust * r.dust_depth / 1000,
    );
    let low = p[1] + (n(420, 3, 73) - 512) * r.earth_mm.1 / 700;
    let earth = mul(rgb(r.earth), 700 + n(140, 3, 74) * 600 / 1000);
    mix(earth, c, eased(low, r.earth_mm.0, r.earth_mm.1))
}
