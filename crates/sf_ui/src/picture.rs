//! The build pictures of the HUD (WP11.17m-1): a texture array of their own, one layer per picture,
//! with mips, so a picture is sharp in a small tile, in a large one and in a portrait without ever being
//! filtered on the processor. The layers are drawn in the one draw call of the UI (`ui.wgsl`, mode 3);
//! alpha is the team area, where the vertex colour (the player's colour) lies over the light.

use crate::layout::Rect;

/// The most layers the vertex can name and `wgpu` promises (`max_texture_array_layers`).
pub const MAX_LAYERS: usize = 256;

/// The pictures of a UI: layers of one size, RGBA8 (sRGB colour, team area in alpha).
#[derive(Clone, Debug, Default)]
pub struct PictureArray {
    size: (u32, u32),
    layers: Vec<Vec<u8>>,
    revision: u64,
}

impl PictureArray {
    /// Replaces the layers. Refused, with the old ones kept, when a layer is not `size` or there are more
    /// than [`MAX_LAYERS`].
    pub fn set(&mut self, size: (u32, u32), layers: Vec<Vec<u8>>) -> Result<(), String> {
        let want = (size.0 * size.1 * 4) as usize;
        if want == 0 || layers.iter().any(|l| l.len() != want) {
            return Err(format!("every picture must be {}x{} RGBA", size.0, size.1));
        }
        if layers.len() > MAX_LAYERS {
            return Err(format!("{} pictures, at most {MAX_LAYERS}", layers.len()));
        }
        self.size = size;
        self.layers = layers;
        self.revision += 1;
        Ok(())
    }

    /// No layers: the renderer lets go of the texture that held them.
    pub fn clear(&mut self) {
        self.layers.clear();
        self.revision += 1;
    }

    /// Width and height of every layer, pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn len(&self) -> usize {
        self.layers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// The texels of layer `i`.
    pub fn layer(&self, i: usize) -> Option<&[u8]> {
        self.layers.get(i).map(Vec::as_slice)
    }

    /// Changes whenever the layers do; the renderer uploads them then and only then.
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

/// How many mip levels a `w` x `h` layer has, down to one texel.
pub fn mip_levels((w, h): (u32, u32)) -> u32 {
    32 - w.max(h).max(1).leading_zeros()
}

/// The next mip level of an RGBA8 image: every texel the mean of the up to four under it, the colours in
/// linear light, alpha as it is.
pub fn halve(rgba: &[u8], (w, h): (u32, u32)) -> (Vec<u8>, (u32, u32)) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    // The curve once per level value: a set of pictures has some two million texels.
    let mut light = [0.0f32; 256];
    for (v, l) in (0..=255u8).zip(light.iter_mut()) {
        *l = crate::theme::srgb_to_linear(v);
    }
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    let at = |x: u32, y: u32| ((y.min(h - 1) * w + x.min(w - 1)) * 4) as usize;
    for y in 0..nh {
        for x in 0..nw {
            let from = [
                at(2 * x, 2 * y),
                at(2 * x + 1, 2 * y),
                at(2 * x, 2 * y + 1),
                at(2 * x + 1, 2 * y + 1),
            ];
            for c in 0..3 {
                let sum: f32 = from.iter().map(|i| light[usize::from(rgba[i + c])]).sum();
                out.push(crate::theme::linear_to_srgb(sum / 4.0));
            }
            let a: u32 = from.iter().map(|i| u32::from(rgba[i + 3])).sum();
            out.push(((a + 2) / 4) as u8);
        }
    }
    (out, (nw, nh))
}

/// The part of a picture of `size` that fills `rect` without distortion, `[u0, v0, u1, v1]` in texels:
/// `zoom` 1 shows as much as fits, more shows less; `at` is the middle of what is shown, in parts of the
/// picture, moved as far as needed to stay inside it.
pub fn cover(size: (u32, u32), rect: Rect, zoom: f32, at: (f32, f32)) -> [f32; 4] {
    let (w, h) = (size.0 as f32, size.1 as f32);
    if rect.w <= 0.0 || rect.h <= 0.0 || w <= 0.0 || h <= 0.0 {
        return [0.0; 4];
    }
    let k = (w / rect.w).min(h / rect.h) / zoom.max(1.0);
    // Never above the picture's side: the division may round up.
    let (pw, ph) = ((rect.w * k).min(w), (rect.h * k).min(h));
    let u = (at.0 * w - pw * 0.5).clamp(0.0, w - pw);
    let v = (at.1 * h - ph * 0.5).clamp(0.0, h - ph);
    [u, v, u + pw, v + ph]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_of_another_size_are_refused_and_the_old_ones_stay() {
        let mut a = PictureArray::default();
        assert_eq!((a.len(), a.revision()), (0, 0));
        a.set((2, 1), vec![vec![1; 8], vec![2; 8]]).unwrap();
        assert_eq!((a.len(), a.size(), a.revision()), (2, (2, 1), 1));
        assert!(a.set((2, 2), vec![vec![1; 8]]).is_err());
        assert!(a.set((1, 1), vec![vec![1; 4]; MAX_LAYERS + 1]).is_err());
        assert_eq!((a.len(), a.revision()), (2, 1));
        assert_eq!(a.layer(1), Some(&[2u8; 8][..]));
        assert_eq!(a.layer(2), None);
        a.clear();
        assert!(a.is_empty() && a.revision() == 2);
    }

    #[test]
    fn a_mip_is_the_mean_in_linear_light() {
        assert_eq!(mip_levels((240, 176)), 8);
        assert_eq!(mip_levels((1, 1)), 1);
        let px = [
            [0u8, 0, 0, 0],
            [255, 255, 255, 255],
            [0, 0, 0, 0],
            [255, 255, 255, 255],
        ];
        let (m, size) = halve(&px.concat(), (2, 2));
        assert_eq!(size, (1, 1));
        // Half the light is sRGB 188, not 128; alpha is a plain mean.
        assert_eq!(m, [188, 188, 188, 128]);
        assert_eq!(halve(&[9; 12], (3, 1)).1, (1, 1));
    }

    #[test]
    fn a_picture_covers_its_place_without_distortion() {
        let size = (240, 176);
        // A tile of 112 x 79 is a little wider than the picture: the whole width, less height.
        let uv = cover(size, Rect::new(5.0, 5.0, 112.0, 79.0), 1.0, (0.5, 0.5));
        assert_eq!((uv[0], uv[2]), (0.0, 240.0));
        let (w, h) = (uv[2] - uv[0], uv[3] - uv[1]);
        assert!((w / h - 112.0 / 79.0).abs() < 1.0e-3, "{uv:?}");
        assert!(((uv[1] + uv[3]) * 0.5 - 88.0).abs() < 1.0e-3);
        // A high portrait: the whole height, the middle of the width.
        let uv = cover(size, Rect::new(0.0, 0.0, 170.0, 200.0), 1.0, (0.5, 0.5));
        assert_eq!((uv[1], uv[3]), (0.0, 176.0));
        // Zoomed in and pushed to a corner it stays inside the picture.
        let uv = cover(size, Rect::new(0.0, 0.0, 100.0, 100.0), 2.0, (0.0, 1.0));
        assert_eq!((uv[0], uv[3]), (0.0, 176.0));
        assert!((uv[2] - uv[0] - 88.0).abs() < 1.0e-3);
    }
}
