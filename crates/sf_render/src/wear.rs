//! Per-metre runtime wear map (`R8Unorm`, 1 mip) for terrain splatting (WP11.11j1, WP11.11j3).
//!
//! Zero-filled at load in j1 so the terrain picture starts unchanged from j0's weight mask;
//! WP11.11j3 will stamp vehicle track wear via [`WearMap::write_rect`].

/// GPU-backed `R8Unorm` wear map with a CPU mirror for dirty-rect uploads.
pub struct WearMap {
    width: u32,
    height: u32,
    data: Vec<u8>,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl WearMap {
    /// Allocate a zero-filled `width x height` wear map (`R8Unorm`, 1 mip).
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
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
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            width: w,
            height: h,
            data: vec![0u8; (w as usize) * (h as usize)],
            texture,
            view,
        }
    }

    /// 1x1 zero-filled dummy texture used when splatting is disabled.
    pub fn dummy(device: &wgpu::Device) -> Self {
        Self::new(device, 1, 1)
    }

    /// Upload a rectangular patch (`w * h` bytes, row-major) into the CPU mirror and GPU texture.
    pub fn write_rect(
        &mut self,
        queue: &wgpu::Queue,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        patch: &[u8],
    ) {
        if w == 0 || h == 0 {
            return;
        }
        assert!(
            x.saturating_add(w) <= self.width && y.saturating_add(h) <= self.height,
            "wear write_rect out of bounds: ({x}, {y}) + ({w}, {h}) > ({}, {})",
            self.width,
            self.height
        );
        assert_eq!(
            patch.len(),
            (w as usize) * (h as usize),
            "wear write_rect byte length mismatch"
        );
        for row in 0..h {
            let dst_start = ((y + row) as usize) * (self.width as usize) + (x as usize);
            let src_start = (row as usize) * (w as usize);
            self.data[dst_start..dst_start + w as usize]
                .copy_from_slice(&patch[src_start..src_start + w as usize]);
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            patch,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Fill the entire wear map with `value`.
    pub fn fill(&mut self, queue: &wgpu::Queue, value: u8) {
        self.data.fill(value);
        queue.write_texture(
            self.texture.as_image_copy(),
            &self.data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.width),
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

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn gpu_bytes(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}
