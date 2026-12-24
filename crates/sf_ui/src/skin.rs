//! The white texel in the atlas that every solid rectangle samples, and the hash the generated textures are
//! made from. Until WP11.17n the menus' plates were generated here too and drawn by nine-slice; they are
//! painted boxes now ([`crate::plate`]).

use crate::atlas::Atlas;

/// What the UI keeps in the atlas for itself.
#[derive(Clone, Copy, Debug)]
pub struct Skin {
    /// Texel `(x, y)` of a fully white, opaque area (solid fills sample here).
    pub white: (f32, f32),
}

impl Skin {
    /// Pack the white texel into `atlas`.
    pub fn build(atlas: &mut Atlas) -> Self {
        let white = atlas
            .add(2, 2, &[255; 16])
            .expect("a fresh atlas has room for the skin");
        Self {
            // The middle of the 2x2 block: bilinear sampling stays inside it.
            white: (white.x as f32 + 1.0, white.y as f32 + 1.0),
        }
    }
}

/// A deterministic hash of a texel and a seed (no float, no clock): the same seed gives the same
/// bytes on every machine.
pub(crate) fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h =
        x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_packs_into_a_fresh_atlas_with_a_white_texel() {
        let mut atlas = Atlas::default();
        let skin = Skin::build(&mut atlas);
        let (x, y) = (skin.white.0 as u32, skin.white.1 as u32);
        assert_eq!(atlas.texel(x, y), [255, 255, 255, 255]);
        assert_eq!(atlas.texel(x - 1, y - 1), [255, 255, 255, 255]);
    }
}
