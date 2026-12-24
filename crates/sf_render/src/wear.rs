//! Per-metre runtime wear map (`Rgba8Unorm`, 1 mip) for terrain splatting (WP11.11j1, WP11.18c2, WP11.18c4).
//!
//! Red is how trodden the ground is: zero at load, written by the game (`sf_game::wear_feed`) through
//! [`WearMap::write_rect`]. Green is the slow noise of the ground's colour, made once per map ([`slow_field`]) and never
//! written again: the shader reads it with the wear in one sample in place of working out two noises a pixel. Blue and alpha
//! are the ruts of vehicles in the open ground ([`WearMap::write_use`]): how far the middle of the track lies (0 to
//! [`RUT_REACH_M`]) and how deep the ruts are; the same sample brings them.

use sf_data::terrain::TerrainLayer;

/// Metres of one gameplay cell.
const CELL: u32 = sf_math::render_bridge::METRES_PER_CELL as u32;

/// The distance to the middle of a track that a full blue channel stands for, metres (`LANE_M` in `terrain.wgsl`).
pub const RUT_REACH_M: f32 = crate::road_map::LANE_M;

/// How far to its sides the game writes a track, metres: the ruts of a look must end within it.
pub const RUT_M: f32 = 2.4;

/// Bytes of a texel.
pub const TEXEL_BYTES: u32 = 4;
const TEXEL: usize = TEXEL_BYTES as usize;

/// Blue and alpha of ground without ruts.
pub const NO_RUT: [u8; 2] = [255, 0];

/// `hash_cell` of `terrain.wgsl`: 0 to 1.
pub fn hash_cell(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x85eb_ca6b) ^ (y as u32).wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 / 16_777_216.0
}

/// `value_noise` of `terrain.wgsl`, so that what is baked is what the shader would work out: 0..1, one lattice point per
/// unit.
pub fn value_noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let smooth = |f: f32| f * f * (3.0 - 2.0 * f);
    let (sx, sy) = (smooth(x - ix), smooth(y - iy));
    let (ix, iy) = (ix as i32, iy as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    mix(
        mix(hash_cell(ix, iy), hash_cell(ix + 1, iy), sx),
        mix(hash_cell(ix, iy + 1), hash_cell(ix + 1, iy + 1), sx),
        sy,
    )
}

/// Where the damp rim of a puddle ends, in half lengths of the puddle: `PUDDLE_RIM` of `terrain.wgsl`. A test keeps the two equal.
pub const PUDDLE_RIM: f32 = 2.01;

/// Whether `puddle` of `terrain.wgsl` can put water or its damp rim within `margin_m` of `p` on much-used ground: the same turned
/// grid, middles and lengths. Ground that is worn but dry (a ploughed field) keeps its wear under `wear_from` there.
pub fn puddle_near(p: [f32; 2], puddles: &crate::terrain_look::Puddles, margin_m: f32) -> bool {
    let q = [0.891 * p[0] + 0.454 * p[1], 0.891 * p[1] - 0.454 * p[0]].map(|v| v / puddles.cell_m);
    let [i, k] = q.map(|v| v.floor() as i32);
    if hash_cell(i + 101, k + 7) >= puddles.share {
        return false;
    }
    let (a, b) = (hash_cell(i + 13, k + 211), hash_cell(i + 57, k - 90));
    let long =
        puddles.half_min_m + (puddles.half_max_m - puddles.half_min_m) * hash_cell(i - 31, k + 44);
    let room = (0.5 - PUDDLE_RIM * puddles.half_max_m / puddles.cell_m).max(0.0);
    let at = [(q[0], a), (q[1], b)]
        .map(|(v, h)| (v - v.floor() - 0.5 - (h * 2.0 - 1.0) * room) * puddles.cell_m);
    let (sin, cos) = (std::f32::consts::TAU * (a * 7.0 + b * 3.0).fract()).sin_cos();
    let along = (at[0] * cos + at[1] * sin) / (PUDDLE_RIM * long + margin_m);
    let across = (at[1] * cos - at[0] * sin) / (PUDDLE_RIM * long * puddles.width + margin_m);
    along.hypot(across) < 1.0
}

/// The slow noise of the ground, one byte a metre: `fields` (the two lattice spacings in metres and the share of the finer
/// one) for the grass family, and in the cells of each type of `grounds` and the metre round them one noise of that type's own
/// spacing: the filter must not pass from one noise to the other inside the ground.
pub fn slow_field(layer: &TerrainLayer, fields: [f32; 3], grounds: &[(u8, f32)]) -> Vec<u8> {
    let (width, height) = (layer.width() * CELL, layer.height() * CELL);
    let mut out = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let of = |x: u32, y: u32| {
                let id = layer.get(x / CELL, y / CELL);
                grounds.iter().find(|(g, _)| Some(*g) == id)
            };
            let own = of(x, y).or_else(|| {
                (y.saturating_sub(1)..=y + 1)
                    .flat_map(|y| (x.saturating_sub(1)..=x + 1).map(move |x| (x, y)))
                    .find_map(|(x, y)| of(x, y))
            });
            let v = if let Some((_, cell_m)) = own {
                value_noise(p[0] / cell_m, p[1] / cell_m)
            } else {
                let [slow, fine, share] = fields;
                let a = value_noise(p[0] / slow, p[1] / slow);
                a + (value_noise(p[0] / fine + 41.0, p[1] / fine + 3.0) - a) * share
            };
            out.push((v * 255.0).round() as u8);
        }
    }
    out
}

/// GPU-backed `Rgba8Unorm` wear map with a CPU mirror for dirty-rect uploads.
pub struct WearMap {
    width: u32,
    height: u32,
    /// Wear, slow noise, distance to the track and depth of its ruts, four bytes a texel.
    data: Vec<u8>,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl WearMap {
    /// Allocate a `width x height` wear map without wear and with the slow noise `slow`, a byte a texel.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        slow: &[u8],
    ) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain wear map"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        assert_eq!(
            slow.len(),
            (w as usize) * (h as usize),
            "one byte of slow noise a texel"
        );
        let mut map = Self {
            width: w,
            height: h,
            data: slow
                .iter()
                .flat_map(|&s| [0, s, NO_RUT[0], NO_RUT[1]])
                .collect(),
            texture,
            view,
        };
        map.fill(queue, 0);
        map
    }

    /// 1x1 zero-filled dummy texture used when splatting is disabled.
    pub fn dummy(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self::new(device, queue, 1, 1, &[0])
    }

    /// Upload a rectangular patch of wear (`w * h` bytes, row-major) into the CPU mirror and GPU texture; the ruts there stay.
    pub fn write_rect(
        &mut self,
        queue: &wgpu::Queue,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        patch: &[u8],
    ) {
        self.write(queue, [x, y, w, h], patch, None);
    }

    /// The same with the ruts of the patch, two bytes a texel: the distance to the middle of the track and the depth.
    pub fn write_use(&mut self, queue: &wgpu::Queue, rect: [u32; 4], wear: &[u8], ruts: &[u8]) {
        self.write(queue, rect, wear, Some(ruts));
    }

    fn write(&mut self, queue: &wgpu::Queue, rect: [u32; 4], wear: &[u8], ruts: Option<&[u8]>) {
        let [x, y, w, h] = rect;
        if w == 0 || h == 0 {
            return;
        }
        let size = (self.width, self.height);
        let texels = write_rect_into(&mut self.data, size, (x, y), (w, h), wear, ruts);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * TEXEL_BYTES),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Wear the whole map by `value`, without a rut.
    pub fn fill(&mut self, queue: &wgpu::Queue, value: u8) {
        for texel in self.data.chunks_exact_mut(TEXEL) {
            (texel[0], texel[2], texel[3]) = (value, NO_RUT[0], NO_RUT[1]);
        }
        queue.write_texture(
            self.texture.as_image_copy(),
            &self.data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.width * TEXEL_BYTES),
                rows_per_image: Some(self.height),
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn gpu_bytes(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height) * u64::from(TEXEL_BYTES)
    }
}

/// Puts a patch of wear, a byte a texel, and of ruts, two bytes a texel, into the texels of `dst` and returns those of the
/// rectangle.
fn write_rect_into(
    dst: &mut [u8],
    size: (u32, u32),
    origin: (u32, u32),
    rect: (u32, u32),
    patch: &[u8],
    ruts: Option<&[u8]>,
) -> Vec<u8> {
    let (width, height) = size;
    let (x, y) = origin;
    let (w, h) = rect;
    assert!(
        x.saturating_add(w) <= width && y.saturating_add(h) <= height,
        "wear write_rect out of bounds: ({x}, {y}) + ({w}, {h}) > ({width}, {height})"
    );
    assert_eq!(
        patch.len(),
        (w as usize) * (h as usize),
        "wear write_rect byte length mismatch"
    );
    assert!(
        ruts.is_none_or(|r| r.len() == 2 * patch.len()),
        "wear write_rect byte length mismatch of the ruts"
    );
    let mut texels = Vec::with_capacity(patch.len() * TEXEL);
    let across = w as usize;
    for (row, wear) in patch.chunks_exact(across).enumerate() {
        let at = ((y as usize + row) * width as usize + x as usize) * TEXEL;
        let line = &mut dst[at..at + TEXEL * across];
        for (texel, &v) in line.chunks_exact_mut(TEXEL).zip(wear) {
            texel[0] = v;
        }
        if let Some(ruts) = ruts {
            let ruts = ruts[2 * row * across..].chunks_exact(2);
            for (texel, rut) in line.chunks_exact_mut(TEXEL).zip(ruts) {
                texel[2..4].copy_from_slice(rut);
            }
        }
        texels.extend_from_slice(line);
    }
    texels
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `puddle_near` looks for the water where the shader puts it: one number in two files.
    #[test]
    fn the_rim_of_a_puddle_is_the_one_of_the_shader() {
        let line = format!("const PUDDLE_RIM: f32 = {PUDDLE_RIM};");
        assert!(
            crate::terrain_gpu::EMBEDDED_TERRAIN_SHADER.contains(&line),
            "terrain.wgsl has no `{line}`"
        );
    }

    /// The wear goes to its own texels and the slow noise beside it stays; what is uploaded has both.
    #[test]
    fn write_rect_updates_exact_cells_at_row_stride() {
        let (width, height) = (6u32, 4u32);
        let slow = |i: usize| 100 + i as u8;
        let mut buf: Vec<u8> = (0..24).flat_map(|i| [0, slow(i), 255, 0]).collect();
        // Non-square 3x2 patch at (2, 1) with distinct row-major values.
        let patch = [11u8, 12, 13, 21, 22, 23];
        let sent = write_rect_into(&mut buf, (width, height), (2, 1), (3, 2), &patch, None);
        let expected = [
            0, 0, 0, 0, 0, 0, // row 0
            0, 0, 11, 12, 13, 0, // row 1
            0, 0, 21, 22, 23, 0, // row 2
            0, 0, 0, 0, 0, 0, // row 3
        ];
        for (i, want) in expected.into_iter().enumerate() {
            assert_eq!(buf[i * 4..][..4], [want, slow(i), 255, 0], "texel {i}");
        }
        assert_eq!(sent.len(), 6 * 4);
        assert_eq!(sent[..8], [11, 108, 255, 0, 12, 109, 255, 0]);
        // With ruts: they go to the same texels, and wear alone leaves them.
        let ruts: Vec<u8> = (0..12).map(|i| 50 + i).collect();
        write_rect_into(&mut buf, (6, 4), (2, 1), (3, 2), &patch, Some(&ruts));
        let sent = write_rect_into(&mut buf, (6, 4), (2, 2), (3, 1), &[1, 2, 3], None);
        assert_eq!(sent, [1, 114, 56, 57, 2, 115, 58, 59, 3, 116, 60, 61]);
        assert_eq!(buf[8 * 4..][..4], [11, 108, 50, 51]);
        assert_eq!(buf[7 * 4..][..4], [0, 107, 255, 0]);
    }

    /// Numbers worked out apart from this code by the formula in `terrain.wgsl`.
    const NOISE: [(f32, f32, f32); 5] = [
        (0.5, 0.5, 0.287183),
        (3.25, 7.75, 0.442271),
        (-2.5, 4.125, 0.242827),
        (100.25, 57.375, 0.474176),
        (12.0, 34.0, 0.595779),
    ];

    #[test]
    fn the_noise_is_the_one_of_the_shader() {
        for (x, y, want) in NOISE {
            let got = value_noise(x, y);
            assert!((got - want).abs() < 1e-4, "({x}, {y}): {got}, not {want}");
        }
    }

    /// Every ground has the noise of its own spacing in its own cells, the rest the fields.
    #[test]
    fn each_ground_has_its_own_slow_noise() {
        let ids = (0..64).map(|i| u8::from(i % 8 >= 4)).collect();
        let layer = TerrainLayer::new(8, 8, ids).unwrap();
        let v = slow_field(&layer, [61.0, 13.0, 0.4], &[(1, 5.0)]);
        assert_eq!(v.len(), 32 * 32);
        let near = |got: u8, want: f32| (f32::from(got) - want * 255.0).abs() <= 0.51;
        assert!(near(v[9 * 32 + 20], value_noise(20.5 / 5.0, 9.5 / 5.0)));
        let slow = value_noise(3.5 / 61.0, 9.5 / 61.0);
        let fine = value_noise(3.5 / 13.0 + 41.0, 9.5 / 13.0 + 3.0);
        assert!(near(v[9 * 32 + 3], slow * 0.6 + fine * 0.4));
        assert!(near(v[9 * 32 + 15], value_noise(15.5 / 5.0, 9.5 / 5.0)));
    }

    #[test]
    #[should_panic(expected = "out of bounds")]
    fn write_rect_rejects_out_of_bounds() {
        let mut buf = vec![0u8; 6 * 4];
        write_rect_into(&mut buf, (6, 4), (4, 1), (3, 2), &[1u8; 6], None);
    }

    #[test]
    #[should_panic(expected = "byte length mismatch")]
    fn write_rect_rejects_wrong_length() {
        let mut buf = vec![0u8; 6 * 4];
        write_rect_into(&mut buf, (6, 4), (1, 1), (3, 2), &[1u8; 5], None);
    }
}
