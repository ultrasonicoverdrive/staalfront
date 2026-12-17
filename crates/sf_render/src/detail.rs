//! The detail image of a painted model (WP11.11h): tangent-space normal x and y, roughness and
//! metal in one `Rgba8Unorm` (linear) image of the size of the base-colour image.
//!
//! | Channel | Meaning | Encoding |
//! |---|---|---|
//! | R | normal x (to the right, `u` rising) | `x = r / 255 * 2 - 1` |
//! | G | normal y (**up in the picture**: towards the top row, `v` falling; the OpenGL convention) | `y = g / 255 * 2 - 1` |
//! | B | roughness | `b / 255`, 0 smooth, 1 rough |
//! | A | metal | `a / 255`, 0 paint, 1 bare metal |
//!
//! The normal's z is rebuilt (`sqrt(1 - x^2 - y^2)`). A flat normal is `(128, 128)`, which decodes to
//! `+0.004`, within one step of zero. Linear data: it is never sRGB-decoded and never touched by the
//! team mask. The conventions a model generator writes are in `docs/rules/surface_look.md`.
//!
//! # Mips (Toksvig)
//! Averaging normals loses length where they disagree (a rivet row, noise). The shortened vector is
//! the information that a pixel now covers a bumpy surface, so each mip level renormalises the
//! average normal and raises the roughness by that lost length ([`toksvig_roughness`]): the
//! highlight of a far, bumpy plate is wide and dim, not a flicker. Metal and roughness are averaged
//! linearly.

use std::sync::Arc;

use crate::texture::{MAX_TEXTURE_SIDE, MipLevel, TextureError};

/// The decoded detail image: RGBA8 linear, rows top to bottom (the first row at `v = 0`).
#[derive(Clone, PartialEq, Eq)]
pub struct DetailTexture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    key: u64,
}

impl std::fmt::Debug for DetailTexture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "DetailTexture({}x{}, key {:016x})",
            self.width, self.height, self.key
        )
    }
}

/// The normal of a texel, `(x, y, z)` with z rebuilt, unit length unless x and y overshoot (then
/// they are scaled down onto the unit disc).
pub fn decode_normal(r: u8, g: u8) -> [f32; 3] {
    let mut x = f32::from(r) / 255.0 * 2.0 - 1.0;
    let mut y = f32::from(g) / 255.0 * 2.0 - 1.0;
    let len2 = x * x + y * y;
    if len2 > 1.0 {
        let s = len2.sqrt().recip();
        x *= s;
        y *= s;
    }
    [x, y, (1.0 - x * x - y * y).max(0.0).sqrt()]
}

/// The byte of a normal component in -1..1.
pub fn encode_component(v: f32) -> u8 {
    ((v.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u8
}

/// The roughness a mip level gets from the average of `roughness` over the texels it covers whose
/// normals averaged to a vector of length `length` (1 = they agree). The lost length gives a
/// concentration (von Mises-Fisher: `kappa = l (3 - l^2) / (1 - l^2)`), whose variance `1 / kappa`
/// adds to the GGX `alpha^2` (`alpha = roughness^2`): Toksvig 2005 in the GGX form. Length 1 gives
/// `roughness` back, bit for bit.
pub fn toksvig_roughness(roughness: f32, length: f32) -> f32 {
    let l = length.clamp(0.0, 1.0);
    if l >= 1.0 {
        return roughness;
    }
    let l = l.max(0.01);
    let variance = (1.0 - l * l) / (l * (3.0 - l * l));
    let alpha = roughness * roughness;
    let a2 = (alpha * alpha + variance).min(1.0);
    a2.sqrt().sqrt()
}

impl DetailTexture {
    /// A detail image from RGBA8 texels (`width * height * 4` bytes, rows top to bottom).
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, TextureError> {
        if width > MAX_TEXTURE_SIDE || height > MAX_TEXTURE_SIDE {
            return Err(TextureError::TooLarge { width, height });
        }
        if width == 0 || height == 0 || rgba.len() != width as usize * height as usize * 4 {
            return Err(TextureError::Decode(format!(
                "{width}x{height} with {} bytes of texels",
                rgba.len()
            )));
        }
        let key = content_key(width, height, &rgba);
        Ok(Self {
            width,
            height,
            rgba,
            key,
        })
    }

    /// Decode an embedded PNG. The image must have an alpha channel (colour type RGBA): metal is
    /// the alpha, and an RGB image would read as metal 1 everywhere.
    pub fn decode(bytes: &[u8], mime: Option<&str>) -> Result<Self, TextureError> {
        // The IHDR colour type is the byte at offset 25 of a PNG (8 signature, 4 length, 4 name,
        // 4 width, 4 height, 1 depth, then the colour type).
        if bytes.get(25) != Some(&6) && bytes.starts_with(b"\x89PNG") {
            return Err(TextureError::Format(
                "a detail image that is not RGBA (metal is the alpha channel)".to_owned(),
            ));
        }
        let base = crate::texture::BaseTexture::decode(bytes, mime)?;
        Self::from_rgba(base.width(), base.height(), base.rgba().to_vec())
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// The content key (size and texels).
    pub fn key(&self) -> u64 {
        self.key
    }

    /// The full mip chain, level 0 first, with the Toksvig roughness (see the module docs).
    pub fn mip_chain(&self) -> Vec<MipLevel> {
        let mut levels = vec![MipLevel {
            width: self.width,
            height: self.height,
            rgba: self.rgba.clone(),
        }];
        while let Some(last) = levels.last()
            && (last.width > 1 || last.height > 1)
        {
            let next = downsample(last);
            levels.push(next);
        }
        levels
    }

    /// GPU bytes of the whole chain (4 bytes per texel of every level).
    pub fn gpu_bytes(&self) -> u64 {
        let (mut w, mut h, mut total) = (u64::from(self.width), u64::from(self.height), 0);
        loop {
            total += w * h * 4;
            if w == 1 && h == 1 {
                return total;
            }
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }
    }

    /// The 1x1 stand-in of every mesh without a detail image: a flat normal, rough, no metal. The
    /// shader tells it from a real image by its size (1x1) and never shades with it.
    pub fn none() -> Arc<Self> {
        Arc::new(Self::from_rgba(1, 1, vec![128, 128, 255, 0]).expect("1x1 is valid"))
    }
}

fn content_key(width: u32, height: u32, rgba: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in width
        .to_le_bytes()
        .iter()
        .chain(height.to_le_bytes().iter())
        .chain(rgba)
    {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn downsample(src: &MipLevel) -> MipLevel {
    let (w, h) = ((src.width / 2).max(1), (src.height / 2).max(1));
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let xs: &[u32] = if src.width > 1 {
                &[2 * x, 2 * x + 1]
            } else {
                &[0]
            };
            let ys: &[u32] = if src.height > 1 {
                &[2 * y, 2 * y + 1]
            } else {
                &[0]
            };
            let (mut n, mut rough, mut metal, mut count) = ([0.0f32; 3], 0.0f32, 0.0f32, 0.0f32);
            for &sy in ys {
                for &sx in xs {
                    let at = ((sy * src.width + sx) * 4) as usize;
                    let v = decode_normal(src.rgba[at], src.rgba[at + 1]);
                    for (s, c) in n.iter_mut().zip(v) {
                        *s += c;
                    }
                    rough += f32::from(src.rgba[at + 2]) / 255.0;
                    metal += f32::from(src.rgba[at + 3]) / 255.0;
                    count += 1.0;
                }
            }
            let mean = [n[0] / count, n[1] / count, n[2] / count];
            let length = (mean[0] * mean[0] + mean[1] * mean[1] + mean[2] * mean[2]).sqrt();
            let (x, y) = if length > 1e-6 {
                (mean[0] / length, mean[1] / length)
            } else {
                (0.0, 0.0)
            };
            let roughness = toksvig_roughness(rough / count, length);
            rgba.push(encode_component(x));
            rgba.push(encode_component(y));
            rgba.push((roughness.clamp(0.0, 1.0) * 255.0).round() as u8);
            rgba.push((metal / count * 255.0).round() as u8);
        }
    }
    MipLevel {
        width: w,
        height: h,
        rgba,
    }
}

/// Bytes on the GPU of the distinct detail images of `meshes` (equal content counted once).
pub fn detail_bytes<'a>(meshes: impl IntoIterator<Item = &'a crate::mesh::MeshData>) -> u64 {
    let mut seen: Vec<&DetailTexture> = Vec::new();
    for t in meshes.into_iter().filter_map(|m| m.detail.as_deref()) {
        if !seen.contains(&t) {
            seen.push(t);
        }
    }
    seen.iter().map(|t| t.gpu_bytes()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A texel of a flat, rough, non-metal surface.
    const FLAT: [u8; 4] = [128, 128, 204, 0];

    fn texture(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> DetailTexture {
        let mut rgba = Vec::new();
        for y in 0..h {
            for x in 0..w {
                rgba.extend_from_slice(&f(x, y));
            }
        }
        DetailTexture::from_rgba(w, h, rgba).unwrap()
    }

    #[test]
    fn the_channels_decode_as_documented() {
        // Pinned values: a renumbering of the channels or the range fails here.
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let right = decode_normal(255, 128);
        assert!(
            near(right[0], 1.0) && near(right[2], 0.0),
            "R = 255 is +x: {right:?}"
        );
        let left = decode_normal(0, 128);
        assert!(near(left[0], -1.0), "R = 0 is -x: {left:?}");
        let up = decode_normal(128, 255);
        assert!(
            near(up[1], 1.0) && near(up[0], 0.0),
            "G = 255 is +y (up): {up:?}"
        );
        // x and y that overshoot the disc are scaled onto it: the vector stays a unit one.
        let corner = decode_normal(255, 255);
        assert!(near(corner.iter().map(|c| c * c).sum::<f32>(), 1.0));
        let flat = decode_normal(128, 128);
        assert!(flat[0].abs() < 0.005 && flat[1].abs() < 0.005 && flat[2] > 0.999);
        assert_eq!(encode_component(0.0), 128);
        assert_eq!(encode_component(1.0), 255);
        assert_eq!(encode_component(-1.0), 0);
    }

    #[test]
    fn a_flat_surface_keeps_its_roughness_and_normal_down_the_chain() {
        let t = texture(8, 8, |_, _| FLAT);
        for level in t.mip_chain() {
            for texel in level.rgba.chunks_exact(4) {
                assert_eq!(texel[0], 128);
                assert_eq!(texel[1], 128);
                assert_eq!(texel[2], 204, "roughness of a flat plate must not grow");
                assert_eq!(texel[3], 0);
            }
        }
    }

    #[test]
    fn a_noisy_normal_is_rougher_in_the_mip() {
        // A checker of tilted normals (x = +0.8 and -0.8): the average is flat but short.
        let t = texture(8, 8, |x, y| {
            let tilt = if (x + y) % 2 == 0 { 230 } else { 25 };
            [tilt, 128, 100, 0]
        });
        let chain = t.mip_chain();
        let level0 = chain[0].rgba[2];
        let level1 = chain[1].rgba[2];
        assert_eq!(level0, 100);
        assert!(
            level1 > 140,
            "the mip of a bumpy surface must be rougher: {level1}"
        );
        // The average normal still points straight out.
        assert!((i32::from(chain[1].rgba[0]) - 128).abs() <= 2);
        // And more disagreement is rougher than less.
        let calm = texture(8, 8, |x, y| {
            let tilt = if (x + y) % 2 == 0 { 150 } else { 106 };
            [tilt, 128, 100, 0]
        });
        assert!(calm.mip_chain()[1].rgba[2] < level1);
    }

    #[test]
    fn toksvig_is_the_identity_for_agreeing_normals_and_grows_as_they_disagree() {
        assert_eq!(toksvig_roughness(0.4, 1.0), 0.4);
        let a = toksvig_roughness(0.4, 0.95);
        let b = toksvig_roughness(0.4, 0.7);
        let c = toksvig_roughness(0.4, 0.2);
        assert!(0.4 < a && a < b && b < c && c <= 1.0);
    }

    #[test]
    fn metal_averages_linearly() {
        let t = texture(2, 2, |x, _| [128, 128, 100, if x == 0 { 255 } else { 0 }]);
        let top = &t.mip_chain()[1];
        assert_eq!(top.rgba[3], 128);
    }

    #[test]
    fn the_chain_runs_to_one_texel_and_counts_its_bytes() {
        let t = texture(8, 4, |_, _| FLAT);
        let chain = t.mip_chain();
        assert_eq!(chain.len(), 4);
        assert_eq!((chain[3].width, chain[3].height), (1, 1));
        let total: usize = chain.iter().map(|l| l.rgba.len()).sum();
        assert_eq!(t.gpu_bytes(), total as u64);
        assert_eq!(DetailTexture::none().gpu_bytes(), 4);
    }

    #[test]
    fn an_image_without_alpha_is_refused() {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 2);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[128u8; 12]).unwrap();
        }
        assert!(DetailTexture::decode(&out, Some("image/png")).is_err());
        let rgba = crate::texture::encode_png(2, 2, &[128u8; 16]);
        assert!(DetailTexture::decode(&rgba, Some("image/png")).is_ok());
    }
}
