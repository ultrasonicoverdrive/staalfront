//! Base-colour textures of glTF materials (WP11.7b): decoded once on the CPU
//! as sRGB-encoded RGBA8, with a full mip chain built here, and a content key
//! so the renderer uploads identical images once.
//!
//! # Colour space and orientation
//! glTF stores base-colour images in sRGB, the first row of the image at
//! texture coordinate `v = 0`. wgpu also puts the first row of the data at
//! `v = 0`, so the rows go up as they are decoded: no flip anywhere. The GPU
//! texture is `Rgba8UnormSrgb`, so sampling returns linear light, the same
//! space as the vertex colours. The mips are averaged in linear light (the
//! sRGB curve undone, four texels averaged, the curve applied again), which
//! keeps a black-and-white checker grey at the right brightness.
//!
//! # The team mask (WP11.7c)
//! The alpha channel of the base-colour image is the team mask: mask =
//! `1 - alpha`, so an opaque texel (alpha 255, every image without an alpha
//! channel, the white texel) is never team colour, and a fully transparent
//! texel is fully team colour (the shader takes the player colour times the
//! texel's brightness there, `assets/shaders/scene.wgsl`). The mask costs no
//! extra memory: it is the fourth byte the texture already has, and it has the
//! size of the image by construction. The alpha is stored linear (the sRGB
//! format applies the curve to the colour channels only) and the mips average
//! it as stored, so a soft edge stays soft.
//!
//! # The white texture
//! Every mesh without a texture is drawn with [`BaseTexture::white`], one
//! texel of sRGB 255, which samples to exactly 1.0: texture times vertex colour
//! is then the vertex colour, bit for bit, so every existing model renders as
//! before.

use std::fmt;
use std::sync::{Arc, LazyLock};

/// Largest side of a base-colour texture the loader accepts, in texels.
///
/// An engine limit, not art direction: wgpu's downlevel default guarantees
/// 2048 for a 2D texture, and the budgets per model class in
/// `sf_asset_check` stay below it (`docs/conventions.md` §12).
pub const MAX_TEXTURE_SIDE: u32 = 2048;

/// A texel with an alpha below this value counts as team colour when texels
/// are counted (mask above one half). The shader itself blends by the exact
/// mask value, not by this threshold.
pub const TEAM_ALPHA_BELOW: u8 = 128;

/// A decoded base-colour image: RGBA8, sRGB-encoded, rows top to bottom
/// (the first row at `v = 0`), with its content key.
#[derive(Clone, PartialEq, Eq)]
pub struct BaseTexture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    key: u64,
}

impl fmt::Debug for BaseTexture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "BaseTexture({}x{}, key {:016x})",
            self.width, self.height, self.key
        )
    }
}

/// Why an image could not become a texture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextureError {
    /// Not a PNG (JPEG and others: the workspace has no decoder for them).
    Format(String),
    /// The PNG decoder refused it.
    Decode(String),
    /// A side above [`MAX_TEXTURE_SIDE`].
    TooLarge { width: u32, height: u32 },
}

impl fmt::Display for TextureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(m) => write!(f, "{m}"),
            Self::Decode(m) => write!(f, "PNG decode: {m}"),
            Self::TooLarge { width, height } => write!(
                f,
                "texture {width}x{height} is larger than {MAX_TEXTURE_SIDE}x{MAX_TEXTURE_SIDE}"
            ),
        }
    }
}

/// FNV-1a over the size and the texels: the content key. The renderer's cache
/// compares the texels as well on a key hit, so a collision costs an upload,
/// never a wrong picture.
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

/// sRGB-encoded byte to linear light.
pub(crate) fn to_linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light to an sRGB-encoded byte (rounded).
fn to_srgb(l: f32) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let c = if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0).round() as u8
}

/// [`to_linear`] and [`to_srgb`] as tables, for the mip chains: the power function took four of the five seconds in which
/// the renderer took over the models of the game (WP11.11v). They give what the functions give, bit for bit.
struct Srgb {
    linear: [f32; 256],
    /// The least light that rounds to each byte.
    least: [f32; 256],
    /// The byte of the darkest light of each of [`BUCKETS`] equal parts of `0..1`.
    from: [u8; BUCKETS],
}

const BUCKETS: usize = 4096;

static SRGB: LazyLock<Srgb> = LazyLock::new(|| {
    let least = |byte: u8| {
        // Halves the bit patterns between 0 and 1, which are in the order of their numbers.
        let (mut below, mut at) = (0, 1.0f32.to_bits());
        while byte > 0 && at - below > 1 {
            let mid = below + (at - below) / 2;
            if to_srgb(f32::from_bits(mid)) >= byte {
                at = mid;
            } else {
                below = mid;
            }
        }
        if byte == 0 { 0.0 } else { f32::from_bits(at) }
    };
    Srgb {
        linear: std::array::from_fn(|i| to_linear(i as u8)),
        least: std::array::from_fn(|i| least(i as u8)),
        from: std::array::from_fn(|i| to_srgb(i as f32 / BUCKETS as f32)),
    }
});

impl Srgb {
    /// [`to_srgb`] of a light in `0..=1`.
    fn byte(&self, l: f32) -> u8 {
        let mut byte = self.from[((l * BUCKETS as f32) as usize).min(BUCKETS - 1)];
        while byte < 255 && l >= self.least[usize::from(byte) + 1] {
            byte += 1;
        }
        byte
    }
}

/// One mip level: its size and RGBA8 sRGB texels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MipLevel {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl BaseTexture {
    /// A texture from RGBA8 sRGB texels (`width * height * 4` bytes, rows top
    /// to bottom). An error for a wrong length, a zero side or a side above
    /// [`MAX_TEXTURE_SIDE`].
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

    /// The 1x1 white texture of every mesh without one.
    pub fn white() -> Arc<Self> {
        Arc::new(Self::from_rgba(1, 1, vec![255; 4]).expect("1x1 is valid"))
    }

    /// Decode an embedded image. Only PNG (8 or 16 bit, grey, grey-alpha,
    /// RGB, RGBA or palette); JPEG is refused with a message, the workspace
    /// has no decoder for it.
    pub fn decode(bytes: &[u8], mime: Option<&str>) -> Result<Self, TextureError> {
        const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
        if !bytes.starts_with(PNG) {
            let what = if bytes.starts_with(&[0xff, 0xd8]) || mime == Some("image/jpeg") {
                "a JPEG image (only PNG textures are supported)".to_owned()
            } else {
                format!(
                    "an image that is not a PNG ({})",
                    mime.unwrap_or("no mime type")
                )
            };
            return Err(TextureError::Format(what));
        }
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder
            .read_info()
            .map_err(|e| TextureError::Decode(e.to_string()))?;
        // A colour-key or palette transparency (tRNS) would become alpha after EXPAND and
        // silently turn into a team mask; the mask is an RGBA channel, written on purpose.
        if reader.info().trns.is_some() {
            return Err(TextureError::Format(
                "a PNG with tRNS transparency (colour key or palette alpha); \
                 save it as RGBA so the alpha channel is the team mask, or without alpha"
                    .to_owned(),
            ));
        }
        let (width, height) = {
            let info = reader.info();
            (info.width, info.height)
        };
        // Refuse a huge image before allocating its texels.
        if width > MAX_TEXTURE_SIDE || height > MAX_TEXTURE_SIDE {
            return Err(TextureError::TooLarge { width, height });
        }
        let size = reader
            .output_buffer_size()
            .ok_or_else(|| TextureError::Decode("image too large".into()))?;
        let mut buf = vec![0; size];
        let frame = reader
            .next_frame(&mut buf)
            .map_err(|e| TextureError::Decode(e.to_string()))?;
        let data = &buf[..frame.buffer_size()];
        let n = width as usize * height as usize;
        let rgba: Vec<u8> = match frame.color_type {
            png::ColorType::Rgba => data.to_vec(),
            png::ColorType::Rgb => data
                .chunks_exact(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            png::ColorType::GrayscaleAlpha => data
                .chunks_exact(2)
                .flat_map(|p| [p[0], p[0], p[0], p[1]])
                .collect(),
            png::ColorType::Indexed => {
                return Err(TextureError::Decode(
                    "palette not expanded by the decoder".into(),
                ));
            }
        };
        if rgba.len() != n * 4 {
            return Err(TextureError::Decode("unexpected texel count".into()));
        }
        Self::from_rgba(width, height, rgba)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The texels of the top level, RGBA8 sRGB, rows top to bottom.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// Whether any texel is not fully opaque (alpha below 255). The shader
    /// blends by the exact value, so such an image already shifts colours
    /// towards the player colour; the loader refuses it on a blending material.
    pub fn has_alpha(&self) -> bool {
        self.rgba.chunks_exact(4).any(|p| p[3] != 255)
    }

    /// Whether the image carries a team mask that counts: at least one texel is
    /// a team texel (alpha below [`TEAM_ALPHA_BELOW`], the same threshold the
    /// share count of `sf_asset_check` uses). An image whose alpha stays at or
    /// above it (say 200 everywhere) has faint blending but no team region.
    pub fn has_mask(&self) -> bool {
        self.rgba.chunks_exact(4).any(|p| p[3] < TEAM_ALPHA_BELOW)
    }

    /// Whether the texel at `(x, y)` counts as team colour: its mask value
    /// `1 - alpha` is above one half (alpha below [`TEAM_ALPHA_BELOW`]). The
    /// count `sf_asset_check` reports uses this.
    pub fn is_team_texel(&self, x: u32, y: u32) -> bool {
        self.rgba[(y as usize * self.width as usize + x as usize) * 4 + 3] < TEAM_ALPHA_BELOW
    }

    /// The same texture with another content key: a test hook to force two
    /// different images onto one key (the renderer's cache must still tell
    /// them apart by their texels). Not for game code.
    #[doc(hidden)]
    pub fn with_key(mut self, key: u64) -> Self {
        self.key = key;
        self
    }

    /// The content key (size and texels); equal images have equal keys.
    pub fn key(&self) -> u64 {
        self.key
    }

    /// Number of levels of the full chain down to 1x1.
    pub fn mip_count(&self) -> u32 {
        32 - self.width.max(self.height).leading_zeros()
    }

    /// The full mip chain, level 0 first, each level half the size of the one
    /// before (rounded down, at least 1), averaged in linear light.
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
}

/// Half size, a box of up to 2x2 texels per output texel; colour averaged in
/// linear light, alpha averaged as stored.
fn downsample(src: &MipLevel) -> MipLevel {
    let srgb = &*SRGB;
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
            let (mut sum, mut alpha, mut n) = ([0.0f32; 3], 0u32, 0u32);
            for &sy in ys {
                for &sx in xs {
                    let at = ((sy * src.width + sx) * 4) as usize;
                    for (c, s) in sum.iter_mut().enumerate() {
                        *s += srgb.linear[usize::from(src.rgba[at + c])];
                    }
                    alpha += u32::from(src.rgba[at + 3]);
                    n += 1;
                }
            }
            for s in sum {
                rgba.push(srgb.byte(s / n as f32));
            }
            rgba.push(((alpha + n / 2) / n) as u8);
        }
    }
    MipLevel {
        width: w,
        height: h,
        rgba,
    }
}

/// Bytes on the GPU for the distinct textures of `meshes` (equal content
/// counted once, as the renderer's cache uploads it once), full mip chains.
/// Meshes without a texture add nothing; the shared white texel is not
/// counted.
pub fn texture_bytes<'a, M: std::borrow::Borrow<crate::mesh::MeshData> + 'a>(
    meshes: impl IntoIterator<Item = &'a M>,
) -> u64 {
    let mut seen: Vec<&BaseTexture> = Vec::new();
    for t in meshes
        .into_iter()
        .filter_map(|m| m.borrow().texture.as_deref())
    {
        if !seen.contains(&t) {
            seen.push(t);
        }
    }
    seen.iter().map(|t| t.gpu_bytes()).sum()
}

/// Encode RGBA8 texels as a PNG (tests and fixtures: the test models and
/// `sf_asset_check`'s fixtures write their textures with it).
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().expect("png header");
        w.write_image_data(rgba).expect("png data");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables are the functions: every byte, both sides of every step between two bytes, and lights all over the range.
    #[test]
    fn the_srgb_tables_give_what_the_functions_give() {
        for byte in 0..=255u8 {
            assert_eq!(SRGB.linear[usize::from(byte)], to_linear(byte));
            let step = SRGB.least[usize::from(byte)].to_bits();
            for bits in step.saturating_sub(40)..=(step + 40).min(1.0f32.to_bits()) {
                let l = f32::from_bits(bits);
                assert_eq!(SRGB.byte(l), to_srgb(l), "{l}");
            }
        }
        for i in 0..=1_000_000u32 {
            let l = i as f32 / 1e6;
            assert_eq!(SRGB.byte(l), to_srgb(l), "{l}");
        }
    }

    #[test]
    fn white_is_one_opaque_white_texel() {
        let w = BaseTexture::white();
        assert_eq!((w.width(), w.height(), w.rgba()), (1, 1, &[255u8; 4][..]));
        assert_eq!(w.mip_count(), 1);
        assert_eq!(w.gpu_bytes(), 4);
    }

    #[test]
    fn png_round_trips_rows_top_first() {
        // Row 0 red, row 1 blue: decoding must keep row 0 first (no V flip).
        let rgba = [
            255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 255, 255, 0, 0, 255, 255,
        ];
        let t = BaseTexture::decode(&encode_png(2, 2, &rgba), Some("image/png")).unwrap();
        assert_eq!(t.rgba(), &rgba[..]);
    }

    #[test]
    fn the_mip_chain_goes_down_to_one_texel_averaged_in_linear_light() {
        let mut rgba = Vec::new();
        for y in 0..4u32 {
            for x in 0..8u32 {
                let v = if (x + y) % 2 == 0 { 255 } else { 0 };
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let t = BaseTexture::from_rgba(8, 4, rgba).unwrap();
        let chain = t.mip_chain();
        let sizes: Vec<(u32, u32)> = chain.iter().map(|l| (l.width, l.height)).collect();
        assert_eq!(sizes, [(8, 4), (4, 2), (2, 1), (1, 1)]);
        assert_eq!(t.mip_count(), 4);
        // Half black, half white in linear light is sRGB 188, not 128.
        assert_eq!(&chain[1].rgba[..4], &[188, 188, 188, 255]);
        assert_eq!(t.gpu_bytes(), (32 + 8 + 2 + 1) * 4);
    }

    #[test]
    fn jpeg_and_oversized_images_are_refused_with_a_message() {
        let e = BaseTexture::decode(&[0xff, 0xd8, 0xff, 0xe0], Some("image/jpeg")).unwrap_err();
        assert!(e.to_string().contains("JPEG"), "{e}");
        let big = MAX_TEXTURE_SIDE + 1;
        let e = BaseTexture::from_rgba(big, 1, vec![0; big as usize * 4]).unwrap_err();
        assert_eq!(e.to_string(), "texture 2049x1 is larger than 2048x2048");
    }

    #[test]
    fn the_alpha_channel_is_the_team_mask() {
        let opaque = BaseTexture::from_rgba(2, 1, vec![9, 9, 9, 255, 1, 1, 1, 255]).unwrap();
        assert!(!opaque.has_mask() && !opaque.has_alpha());
        assert!(!BaseTexture::white().has_mask() && !BaseTexture::white().has_alpha());
        // Alpha 128 is not team (mask 0.498), alpha 127 is.
        let t = BaseTexture::from_rgba(3, 1, vec![9, 9, 9, 0, 9, 9, 9, 127, 9, 9, 9, 128]).unwrap();
        assert!(t.has_mask() && t.has_alpha());
        // Faint alpha (200) is alpha but no team region.
        let faint = BaseTexture::from_rgba(1, 1, vec![9, 9, 9, 200]).unwrap();
        assert!(faint.has_alpha() && !faint.has_mask());
        let team: Vec<bool> = (0..3).map(|x| t.is_team_texel(x, 0)).collect();
        assert_eq!(team, [true, true, false]);
        // An RGB PNG decodes opaque, a grey-alpha PNG keeps its alpha.
        let ga = {
            let mut out = Vec::new();
            let mut enc = png::Encoder::new(&mut out, 2, 1);
            enc.set_color(png::ColorType::GrayscaleAlpha);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&[200, 0, 100, 255])
                .unwrap();
            out
        };
        let t = BaseTexture::decode(&ga, Some("image/png")).unwrap();
        assert_eq!(t.rgba(), &[200, 200, 200, 0, 100, 100, 100, 255]);
    }

    #[test]
    fn the_mips_keep_the_mask() {
        // 4x4: the left 2x2 block is masked (alpha 0), the rest opaque. Mip 1 is
        // 2x2: its left column is wholly masked, its right column opaque; mip 2 is
        // the average, (0 + 255) / 2 rounded = 128.
        let mut rgba = Vec::new();
        for _y in 0..4 {
            for x in 0..4 {
                rgba.extend_from_slice(&[200, 200, 200, if x < 2 { 0 } else { 255 }]);
            }
        }
        let chain = BaseTexture::from_rgba(4, 4, rgba).unwrap().mip_chain();
        let alpha = |l: usize| -> Vec<u8> { chain[l].rgba.chunks(4).map(|p| p[3]).collect() };
        assert_eq!(alpha(1), [0, 255, 0, 255]);
        assert_eq!(alpha(2), [128]);
        // A soft edge: one masked texel in four averages to 191 (255 * 3 / 4, rounded).
        let soft = BaseTexture::from_rgba(
            2,
            2,
            vec![1, 1, 1, 0, 1, 1, 1, 255, 1, 1, 1, 255, 1, 1, 1, 255],
        )
        .unwrap();
        assert_eq!(soft.mip_chain()[1].rgba[3], 191);
    }

    #[test]
    fn a_trns_png_is_refused() {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 1, 1);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_trns(vec![0, 0, 0, 0, 0, 0]);
            enc.write_header()
                .unwrap()
                .write_image_data(&[0, 0, 0])
                .unwrap();
        }
        let e = BaseTexture::decode(&out, Some("image/png")).unwrap_err();
        assert!(e.to_string().contains("tRNS"), "{e}");
    }

    #[test]
    fn the_key_follows_the_content() {
        let a = BaseTexture::from_rgba(1, 1, vec![1, 2, 3, 4]).unwrap();
        let b = BaseTexture::from_rgba(1, 1, vec![1, 2, 3, 4]).unwrap();
        let c = BaseTexture::from_rgba(1, 1, vec![1, 2, 3, 5]).unwrap();
        assert_eq!(a.key(), b.key());
        assert_ne!(a.key(), c.key());
    }
}
