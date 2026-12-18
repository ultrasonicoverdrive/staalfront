//! The procedural skin: the materials of the theme in the atlas (WP11.17a).
//!
//! Panels and buttons are plates of a generated material (painted steel, canvas, map-table paper,
//! instrument recess; `assets/config/ui_theme.ron`), stretched by nine-slice: the four corners keep
//! their size, the edges stretch along one axis and the middle along both. A white texel serves the
//! solid rectangles. Before WP11.17a the skin was a grey rounded square tinted by the vertex colour.

use crate::atlas::{Atlas, AtlasRect};
use crate::theme::{Material, MaterialKind, Theme, srgb_to_linear};

/// An image in the atlas that stretches by nine-slice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NineSlice {
    pub rect: AtlasRect,
    /// Width of the non-stretching border in texels (the same on all sides).
    pub border: f32,
}

/// The skin images and a white texel for solid rectangles.
#[derive(Clone, Copy, Debug)]
pub struct Skin {
    /// Texel `(x, y)` of a fully white, opaque area (solid fills sample here).
    pub white: (f32, f32),
    /// The four materials of the theme (WP11.17a), in [`MaterialKind::ALL`] order.
    pub materials: [NineSlice; 4],
}

impl Skin {
    /// Generate the images and pack them into `atlas`.
    pub fn build(atlas: &mut Atlas, theme: &Theme) -> Self {
        let white = atlas
            .add(2, 2, &[255; 16])
            .expect("a fresh atlas has room for the skin");
        let materials = MaterialKind::ALL.map(|kind| {
            let m = theme.materials.get(kind);
            let rect = atlas
                .add(m.size_texels, m.size_texels, &material(m))
                .expect("room for the materials");
            NineSlice {
                rect,
                border: m.border_texels as f32,
            }
        });
        Self {
            materials,
            // The middle of the 2x2 block: bilinear sampling stays inside it.
            white: (white.x as f32 + 1.0, white.y as f32 + 1.0),
        }
    }
}

impl Skin {
    /// The nine-slice of a material.
    pub fn material(&self, kind: MaterialKind) -> NineSlice {
        self.materials[kind as usize]
    }
}

/// A deterministic hash of a texel and a seed (no float, no clock): the same seed gives the same
/// bytes on every machine.
fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h =
        x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    h
}

/// Value noise in `-1..=1`: hashed lattice values every `cell` texels, blended in integers.
fn value_noise(x: u32, y: u32, cell: u32, seed: u32) -> i32 {
    let (cx, cy) = (x / cell, y / cell);
    let (fx, fy) = ((x % cell) as i32, (y % cell) as i32);
    let c = cell as i32;
    let v = |i: u32, j: u32| (hash(cx + i, cy + j, seed) % 2001) as i32 - 1000;
    let top = v(0, 0) * (c - fx) + v(1, 0) * fx;
    let bottom = v(0, 1) * (c - fx) + v(1, 1) * fx;
    (top * (c - fy) + bottom * fy) / (c * c)
}

fn shift(c: u8, by: i32) -> u8 {
    (i32::from(c) + by).clamp(0, 255) as u8
}

/// The image of a material (WP11.17a): `size_texels` square, RGBA8. The recipe: the `base` face
/// mottled by low-frequency noise (cells of 8 texels, two thirds of `noise`) and a fine grain (one
/// third); a `dark` seam of `seam_texels` round the edge; a bevel of `bevel_texels` inside it, lit
/// from above; wear of the `light` colour in patches of the edge band, most at the edge (`wear_pct`); a dashed `light` stitched line (`stitch_texels`);
/// a recess's darker top and `light` lower lip (`lip`); two fold lines through the middle of paper
/// (`folds`); and the top-right corner clipped off along a diagonal with its own seam (`clip_texels`).
///
/// The texels hold **linear light** (each sRGB level converted), because the UI shader multiplies
/// the vertex colour by the atlas texel as it is (glyphs and the old skin are coverage and shading):
/// a plate drawn with a white vertex colour then shows exactly its sRGB colours on the sRGB target
/// the game draws to, and a grey vertex colour darkens it for the idle, pressed and disabled states.
pub fn material(m: &Material) -> Vec<u8> {
    let lin = |v: u8| (srgb_to_linear(v) * 255.0).round() as u8;
    material_srgb(m)
        .chunks_exact(4)
        .flat_map(|p| [lin(p[0]), lin(p[1]), lin(p[2]), p[3]])
        .collect()
}

/// A recess lip overrides the bevel (no material has both today; this keeps the recipe defined).
fn worn_or_lip(m: &Material, _x: u32, y: u32, s: u32) -> bool {
    m.lip && (y >= s - 2 - m.seam_texels || y < m.seam_texels + 2)
}

/// The image of [`material`] in sRGB levels, before the conversion to linear light. Integer
/// arithmetic only, so the bytes are the same on every machine (the pin hashes these).
pub fn material_srgb(m: &Material) -> Vec<u8> {
    let s = m.size_texels;
    let mut out = Vec::with_capacity((s * s * 4) as usize);
    let border = m.border_texels.max(1);
    for y in 0..s {
        for x in 0..s {
            let edge = x.min(y).min(s - 1 - x).min(s - 1 - y);
            // Distance from the top-right corner along the diagonal of the clip.
            let corner = (s - 1 - x) + y;
            let mut alpha = m.base.3;
            let mut c = if m.clip_texels > 0 && corner < m.clip_texels {
                alpha = 0;
                m.dark
            } else if edge < m.seam_texels
                || (m.clip_texels > 0 && corner < m.clip_texels + m.seam_texels)
            {
                m.dark
            } else {
                let amp = i32::from(m.noise);
                let n = value_noise(x, y, 8, m.seed) * amp * 2 / 3000
                    + (hash(x, y, m.seed ^ 0x9e37) % 2001) as i32 * amp / 3000
                    - amp / 3;
                let mut c = m.base;
                let worn = m.wear_pct > 0 && edge < border && {
                    // Patches: noise of 4-texel cells above a threshold that falls away from the edge.
                    let depth = (edge - m.seam_texels.min(edge)) * 100 / border;
                    let want = i32::from(m.wear_pct) * (100 - depth as i32) / 100;
                    (value_noise(x, y, 4, m.seed ^ 0x51ed) + 1000) / 20 < want
                };
                let stitched =
                    m.stitch_texels > 0 && edge == m.stitch_texels && (x + y) / 3 % 2 == 0;
                if worn || stitched {
                    c = m.light;
                }
                if m.lip {
                    if y >= s - 1 - m.seam_texels - 1 && edge >= m.seam_texels {
                        c = m.light;
                    } else if y < m.seam_texels + 2 {
                        c = m.dark;
                    }
                }
                let mut d = n;
                if m.folds && (x == s / 2 || y == s / 2) {
                    d -= 22;
                }
                // The bevel: lit from above, so the top and left band is lighter and the bottom and
                // right band darker (the clipped corner's diagonal counts as the top).
                let bevel_edge = m.seam_texels + m.bevel_texels;
                if m.bevel_texels > 0 && edge < bevel_edge && !worn_or_lip(m, x, y, s) {
                    let lit = y.min(x) < (s - 1 - y).min(s - 1 - x)
                        || (m.clip_texels > 0 && corner < m.clip_texels + bevel_edge);
                    let up = i32::from(m.bevel_levels);
                    d += if lit { up } else { -up };
                }
                crate::color::Color(shift(c.0, d), shift(c.1, d), shift(c.2, d), c.3)
            };
            if alpha == 0 {
                c = crate::color::Color(0, 0, 0, 0);
            }
            out.extend_from_slice(&[c.0, c.1, c.2, alpha]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_packs_into_a_fresh_atlas_with_a_white_texel() {
        let mut atlas = Atlas::default();
        let skin = Skin::build(&mut atlas, &Theme::embedded());
        let (x, y) = (skin.white.0 as u32, skin.white.1 as u32);
        assert_eq!(atlas.texel(x, y), [255, 255, 255, 255]);
        assert_eq!(atlas.texel(x - 1, y - 1), [255, 255, 255, 255]);
    }
}
