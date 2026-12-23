//! The box filter of the build pictures (WP11.17h made it in `sf_icon_gen`; WP11.17i moved it here so
//! the game filters the 240 x 176 master down to the exact well size of a tile with the very code the
//! generator made the other sizes with). Integer arithmetic only: every source pixel counts, with
//! exact fractional edges, colour averaged premultiplied by alpha.
//!
//! ```
//! use sf_data::pictures::filter::box_filter;
//!
//! // Two white and two black pixels into one: the average.
//! let px = [255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255];
//! assert_eq!(box_filter(&px, 4, 1, 1, 1), vec![128, 128, 128, 255]);
//! ```

/// For each output pixel `0..out` along one axis, the source pixels (relative to the box's start)
/// it covers and by how much: the box of `len` source pixels is laid over `out` output pixels; in
/// units of `1 / out` of a source pixel, output pixel `o` spans `o len .. (o + 1) len` and source
/// pixel `i` spans `i out .. (i + 1) out`, and the weight is their overlap. The weights of one output
/// pixel add up to `len`.
pub fn area_weights(len: u32, out: u32) -> Vec<Vec<(u32, u64)>> {
    let (len, out) = (u64::from(len), u64::from(out));
    (0..out)
        .map(|o| {
            let (lo, hi) = (o * len, (o + 1) * len);
            (lo / out..hi.div_ceil(out))
                .filter_map(|i| {
                    let w = hi.min((i + 1) * out).saturating_sub(lo.max(i * out));
                    (w > 0).then_some((i as u32, w))
                })
                .collect()
        })
        .collect()
}

/// Filters the source box `src` of `img` into a `out_w x out_h` area placed at `(ox, oy)` of the
/// output (`width x height`): each output pixel is the area average of the source pixels it covers
/// (a box filter with exact fractional edges), colour averaged premultiplied by alpha. Integer
/// arithmetic only; every source pixel counts (a point-sampled filter read about 16 of the 200 under
/// each tile pixel and aliased fine patterns, WP11.17h fix round).
#[allow(clippy::too_many_arguments)]
pub fn resample(
    img: &[[u8; 4]],
    img_w: u32,
    src: (u32, u32, u32, u32),
    width: u32,
    height: u32,
    (ox, oy, out_w, out_h): (u32, u32, u32, u32),
) -> Vec<u8> {
    let (sx0, sy0, sx1, sy1) = src;
    let wx = area_weights(sx1 - sx0, out_w);
    let wy = area_weights(sy1 - sy0, out_h);
    let total = u64::from(sx1 - sx0) * u64::from(sy1 - sy0);
    let mut out = vec![0u8; (width * height * 4) as usize];
    for (y, row_w) in wy.iter().enumerate() {
        for (x, col_w) in wx.iter().enumerate() {
            let mut acc = [0u64; 4];
            for &(j, wj) in row_w {
                let row = (u64::from(sy0 + j)) * u64::from(img_w);
                for &(i, wi) in col_w {
                    let p = img[(row + u64::from(sx0 + i)) as usize];
                    let aw = u64::from(p[3]) * wi * wj;
                    acc[0] += u64::from(p[0]) * aw;
                    acc[1] += u64::from(p[1]) * aw;
                    acc[2] += u64::from(p[2]) * aw;
                    acc[3] += aw;
                }
            }
            let at = (((oy + y as u32) * width + ox + x as u32) * 4) as usize;
            let half = acc[3] / 2;
            for c in 0..3 {
                if let Some(v) = (acc[c] + half).checked_div(acc[3]) {
                    out[at + c] = v as u8;
                }
            }
            out[at + 3] = ((acc[3] + total / 2) / total) as u8;
        }
    }
    out
}

/// Filters the whole RGBA8 image `rgba` (`w x h`) into `out_w x out_h` with [`resample`]. The same
/// size returns the image unchanged.
pub fn box_filter(rgba: &[u8], w: u32, h: u32, out_w: u32, out_h: u32) -> Vec<u8> {
    assert_eq!(rgba.len(), (w * h * 4) as usize, "bitmap size mismatch");
    if (w, h) == (out_w, out_h) {
        return rgba.to_vec();
    }
    let img: Vec<[u8; 4]> = rgba
        .chunks_exact(4)
        .map(|p| [p[0], p[1], p[2], p[3]])
        .collect();
    resample(&img, w, (0, 0, w, h), out_w, out_h, (0, 0, out_w, out_h))
}
