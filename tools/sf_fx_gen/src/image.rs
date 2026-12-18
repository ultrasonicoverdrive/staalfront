//! A plain RGBA8 image and its PNG encoding.

/// RGBA8, straight (non-premultiplied) alpha, row-major, top row first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn new(w: u32, h: u32, fill: [u8; 4]) -> Self {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..w * h {
            rgba.extend_from_slice(&fill);
        }
        Self { w, h, rgba }
    }

    fn at(&self, x: u32, y: u32) -> usize {
        ((y * self.w + x) * 4) as usize
    }

    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        let i = self.at(x, y);
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }

    pub fn set(&mut self, x: u32, y: u32, p: [u8; 4]) {
        let i = self.at(x, y);
        self.rgba[i..i + 4].copy_from_slice(&p);
    }

    /// Copy `src` into this image with its top-left corner at (x, y).
    pub fn blit(&mut self, src: &Image, x: u32, y: u32) {
        for sy in 0..src.h {
            for sx in 0..src.w {
                self.set(x + sx, y + sy, src.get(sx, sy));
            }
        }
    }

    /// Straight-alpha "over": put `src` on this image (which is treated as opaque), with its
    /// top-left corner at (x, y); pixels outside this image are skipped.
    pub fn over(&mut self, src: &Image, x: i32, y: i32) {
        for sy in 0..src.h {
            for sx in 0..src.w {
                let (dx, dy) = (x + sx as i32, y + sy as i32);
                if dx < 0 || dy < 0 || dx >= self.w as i32 || dy >= self.h as i32 {
                    continue;
                }
                let s = src.get(sx, sy);
                let d = self.get(dx as u32, dy as u32);
                let a = u32::from(s[3]);
                let mut o = [0u8; 4];
                for c in 0..3 {
                    o[c] = ((u32::from(s[c]) * a + u32::from(d[c]) * (255 - a) + 127) / 255) as u8;
                }
                o[3] = 255;
                self.set(dx as u32, dy as u32, o);
            }
        }
    }

    /// A box-filter reduction by an integer factor (colours averaged, alpha averaged).
    pub fn downscale(&self, f: u32) -> Image {
        let (w, h) = (self.w / f, self.h / f);
        let mut out = Image::new(w, h, [0; 4]);
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; 4];
                for dy in 0..f {
                    for dx in 0..f {
                        let p = self.get(x * f + dx, y * f + dy);
                        for c in 0..4 {
                            sum[c] += u32::from(p[c]);
                        }
                    }
                }
                let n = f * f;
                out.set(
                    x,
                    y,
                    [
                        ((sum[0] + n / 2) / n) as u8,
                        ((sum[1] + n / 2) / n) as u8,
                        ((sum[2] + n / 2) / n) as u8,
                        ((sum[3] + n / 2) / n) as u8,
                    ],
                );
            }
        }
        out
    }

    /// The PNG file (8-bit RGBA, tagged sRGB). The `png` crate is pure Rust, so the bytes do not
    /// depend on the platform.
    ///
    /// # Panics
    /// Never in practice: it writes to a `Vec`.
    pub fn to_png(&self) -> Vec<u8> {
        self.encode(true)
    }

    /// The PNG file of a data image (normals, roughness, height): 8-bit RGBA without the sRGB tag,
    /// so a viewer and a loader read the bytes as linear values (WP11.12r).
    ///
    /// # Panics
    /// Never in practice: it writes to a `Vec`.
    pub fn to_png_linear(&self) -> Vec<u8> {
        self.encode(false)
    }

    fn encode(&self, srgb: bool) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.w, self.h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            if srgb {
                enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
            }
            let mut w = enc.write_header().expect("png header");
            w.write_image_data(&self.rgba).expect("png data");
        }
        out
    }
}
