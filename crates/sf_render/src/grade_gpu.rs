//! The war grade on the GPU (WP11.11a): the 3D LUT baked from [`crate::grade::grade`], the uniform
//! of `assets/shaders/post.wgsl`, and the pass that runs it. Presentation only; the simulation never
//! sees any of it.
//!
//! Where each step lives (also in `docs/rules/grade_look.md`): everything [`crate::grade::grade`]
//! does to a single colour (exposure, white balance, curve, saturation, greens band, bleach bypass,
//! split tone) is baked into the LUT, indexed by the sRGB-encoded scene colour clamped to `0..=1`.
//! The vignette (a factor on linear light) and the grain (added to the encoded value) are per pixel
//! and are done in the shader with the same formulas as [`crate::grade::vignette`] and
//! [`crate::grade::grain`].

use wgpu::util::DeviceExt;

use sf_data::grade_look::GradeParams;

use crate::grade::{grade, srgb_decode, srgb_encode};

/// Nodes per axis of the LUT. 33 is the usual size for a grade of this kind: 36 k nodes, 288 KB.
pub const LUT_SIZE: u32 = 33;

/// The format of the target the scene is drawn into (linear light, headroom above 1).
pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The post shader, embedded at build time.
pub const POST_SHADER: &str = include_str!("../../../assets/shaders/post.wgsl");

/// What node `(i, j, k)` of the LUT holds: the sRGB-encoded result of the grade for the
/// sRGB-encoded input `(i, j, k) / (LUT_SIZE - 1)`.
pub fn lut_node(look: &GradeParams, i: u32, j: u32, k: u32) -> [f32; 3] {
    let last = (LUT_SIZE - 1) as f32;
    let input = [i, j, k].map(|n| srgb_decode(n as f32 / last));
    grade(look, input).map(srgb_encode)
}

/// The LUT as the texels of an `Rgba16Float` 3D texture: red fastest, then green, then blue, four
/// half floats per node (alpha 1).
pub fn bake_lut(look: &GradeParams) -> Vec<u16> {
    let one = f32_to_f16_bits(1.0);
    let mut texels = Vec::with_capacity((LUT_SIZE * LUT_SIZE * LUT_SIZE) as usize * 4);
    for k in 0..LUT_SIZE {
        for j in 0..LUT_SIZE {
            for i in 0..LUT_SIZE {
                let c = lut_node(look, i, j, k);
                texels.extend([
                    f32_to_f16_bits(c[0]),
                    f32_to_f16_bits(c[1]),
                    f32_to_f16_bits(c[2]),
                    one,
                ]);
            }
        }
    }
    texels
}

/// An `f32` as IEEE half-float bits, rounded to nearest even (no dependency for 20 lines).
pub fn f32_to_f16_bits(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let man = bits & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        // A subnormal half, or zero.
        if e < -10 {
            return sign;
        }
        let m = man | 0x80_0000;
        let shift = (14 - e) as u32;
        let mut half = m >> shift;
        let rem = m & ((1 << shift) - 1);
        let halfway = 1 << (shift - 1);
        if rem > halfway || (rem == halfway && half & 1 == 1) {
            half += 1;
        }
        return sign | half as u16;
    }
    let mut h = ((e as u32) << 10) | (man >> 13);
    let rem = man & 0x1fff;
    if rem > 0x1000 || (rem == 0x1000 && h & 1 == 1) {
        h += 1;
    }
    sign | h as u16
}

/// The uniform of `post.wgsl` (64 bytes, the same field order as the WGSL struct).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PostUniform {
    pub vignette: f32,
    pub vignette_start: f32,
    pub grain: f32,
    pub seed: u32,
    pub size: [f32; 2],
    /// 0 = copy the scene as it is (the neutral look), 1 = graded, 2 = tone curve and graded (WP11.18a).
    pub mode: u32,
    pub lut_size: f32,
    /// The bloom's strength in the first lane (WP11.11l), 0 in the rest: 0 adds nothing and reads nothing.
    pub bloom: [f32; 4],
    /// The tone curve of mode 2: the gain of the pre-exposure, the knee, the desaturation, 0. All 0 without one.
    pub tone: [f32; 4],
}

impl PostUniform {
    /// The uniform for a look, a frame size in pixels and the grain seed of the frame.
    pub fn new(look: &GradeParams, size: (u32, u32), seed: u32) -> Self {
        Self {
            vignette: look.vignette,
            vignette_start: look.vignette_start,
            grain: look.grain,
            seed,
            size: [size.0 as f32, size.1 as f32],
            mode: match (look.is_neutral(), &look.tone) {
                (true, _) => 0,
                (false, None) => 1,
                (false, Some(_)) => 2,
            },
            lut_size: LUT_SIZE as f32,
            bloom: [0.0; 4],
            tone: look
                .tone
                .map_or([0.0; 4], |t| [t.pre_exposure.exp2(), t.knee, t.desat, 0.0]),
        }
    }
}

/// The HDR target the scene is drawn into, the LUT and the pass that grades one into the frame.
pub struct PostPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    lut: wgpu::Texture,
    lut_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    hdr: wgpu::Texture,
    hdr_view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    size: (u32, u32),
    /// How many HDR targets were made (1 at the start, one more per resize).
    generation: u32,
    /// The look the LUT holds (`None` = nothing baked yet).
    baked: Option<GradeParams>,
    /// The blurred glow the pass adds (WP11.11l): the bloom's result, or a 1 x 1 black texel before there is one.
    bloom_view: wgpu::TextureView,
    /// The black texel for the time without a bloom.
    no_bloom: wgpu::TextureView,
    /// The strength it is added with; 0 = the pass does not read it.
    bloom_strength: f32,
}

impl PostPass {
    /// The pass writing to targets of `target_format`, with an HDR target of `size`.
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        size: (u32, u32),
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post.wgsl"),
            source: wgpu::ShaderSource::Wgsl(POST_SHADER.into()),
        });
        let lap = crate::gpu::Lap::new("post pipeline");
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("post pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        drop(lap);
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("post uniform"),
            contents: bytemuck::bytes_of(&PostUniform::new(&GradeParams::NEUTRAL, size, 0)),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let lut = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("grade lut"),
            size: wgpu::Extent3d {
                width: LUT_SIZE,
                height: LUT_SIZE,
                depth_or_array_layers: LUT_SIZE,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let lut_view = lut.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("grade lut sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let (hdr, hdr_view) = hdr_texture(device, size);
        // Textures start zeroed: one black texel.
        let no_bloom = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("no bloom"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: crate::bloom::FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = bind_group(
            device, &layout, &uniform, &hdr_view, &lut_view, &sampler, &no_bloom,
        );
        Self {
            pipeline,
            layout,
            uniform,
            lut,
            lut_view,
            sampler,
            hdr,
            hdr_view,
            bind_group,
            size,
            generation: 1,
            baked: None,
            bloom_view: no_bloom.clone(),
            no_bloom,
            bloom_strength: 0.0,
        }
    }

    /// Make the HDR target again for a new frame size (the swap chain or the offscreen texture was
    /// resized). The same size does nothing.
    pub fn resize(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if size == self.size {
            return;
        }
        self.size = size;
        (self.hdr, self.hdr_view) = hdr_texture(device, size);
        self.bind_group = bind_group(
            device,
            &self.layout,
            &self.uniform,
            &self.hdr_view,
            &self.lut_view,
            &self.sampler,
            &self.bloom_view,
        );
        self.generation += 1;
    }

    /// Add `view` (the bloom's result) with `strength` from the next frame on, or nothing (`None`: the black texel
    /// again, strength 0). Binds the view, so call it again whenever the bloom made new targets.
    pub fn set_bloom(
        &mut self,
        device: &wgpu::Device,
        view: Option<&wgpu::TextureView>,
        strength: f32,
    ) {
        self.bloom_view = view.unwrap_or(&self.no_bloom).clone();
        self.bind_group = bind_group(
            device,
            &self.layout,
            &self.uniform,
            &self.hdr_view,
            &self.lut_view,
            &self.sampler,
            &self.bloom_view,
        );
        self.bloom_strength = strength;
    }

    /// The strength of this frame's bloom: 0 for a frame without glow (the pass then reads nothing of it).
    pub fn set_bloom_strength(&mut self, strength: f32) {
        self.bloom_strength = strength;
    }

    /// Size of the HDR target in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// 1 for the first HDR target, plus one for every resize that made a new one.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Write linear light into the HDR target, as `Rgba16Float` texels (four half floats a pixel,
    /// `size.0 * size.1` pixels): what the scene pass would have drawn. For the tests of the grade
    /// pass and the dev tools, which grade a picture they have rather than a scene.
    pub fn upload(&self, queue: &wgpu::Queue, texels: &[u16]) {
        assert_eq!(
            texels.len(),
            self.size.0 as usize * self.size.1 as usize * 4
        );
        queue.write_texture(
            self.hdr.as_image_copy(),
            bytemuck::cast_slice(texels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.size.0 * 8),
                rows_per_image: Some(self.size.1),
            },
            wgpu::Extent3d {
                width: self.size.0,
                height: self.size.1,
                depth_or_array_layers: 1,
            },
        );
    }

    /// The view the scene pass draws into.
    pub fn hdr_view(&self) -> &wgpu::TextureView {
        &self.hdr_view
    }

    /// Bake the LUT for `look` if it is not the one in it (a neutral look needs none: the shader
    /// copies). Call when the look changes, not every frame. Returns whether it baked.
    pub fn set_look(&mut self, queue: &wgpu::Queue, look: &GradeParams) -> bool {
        if look.is_neutral() || self.baked.as_ref() == Some(look) {
            return false;
        }
        let texels = bake_lut(look);
        let side = LUT_SIZE;
        queue.write_texture(
            self.lut.as_image_copy(),
            bytemuck::cast_slice(&texels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(side * 8),
                rows_per_image: Some(side),
            },
            wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: side,
            },
        );
        self.baked = Some(*look);
        true
    }

    /// The uniform of this frame: the look's per-pixel numbers and the grain seed.
    pub fn write_uniform(&self, queue: &wgpu::Queue, look: &GradeParams, seed: u32) {
        let mut uniform = PostUniform::new(look, self.size, seed);
        uniform.bloom[0] = self.bloom_strength;
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    /// Record the pass: the HDR target graded into `color` (every pixel is written).
    pub fn record(&self, encoder: &mut wgpu::CommandEncoder, color: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("post"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn hdr_texture(
    device: &wgpu::Device,
    (width, height): (u32, u32),
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene hdr"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    hdr: &wgpu::TextureView,
    lut: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    bloom: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("post bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(hdr),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(lut),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(bloom),
            },
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_data::grade_look::GradeLook;

    fn f16_to_f32(h: u16) -> f32 {
        let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
        let exp = i32::from((h >> 10) & 0x1f);
        let man = f32::from(h & 0x3ff);
        match exp {
            0 => sign * man * 2f32.powi(-24),
            31 => sign * f32::INFINITY,
            _ => sign * (1.0 + man / 1024.0) * 2f32.powi(exp - 15),
        }
    }

    #[test]
    fn half_float_conversion_has_the_known_bit_patterns() {
        assert_eq!(f32_to_f16_bits(0.0), 0x0000);
        assert_eq!(f32_to_f16_bits(1.0), 0x3c00);
        assert_eq!(f32_to_f16_bits(0.5), 0x3800);
        assert_eq!(f32_to_f16_bits(2.0), 0x4000);
        assert_eq!(f32_to_f16_bits(-2.0), 0xc000);
        assert_eq!(f32_to_f16_bits(65504.0), 0x7bff);
        assert_eq!(f32_to_f16_bits(1e9), 0x7c00);
        // The smallest subnormal, and something below half of it.
        assert_eq!(f32_to_f16_bits(2f32.powi(-24)), 0x0001);
        assert_eq!(f32_to_f16_bits(2f32.powi(-26)), 0x0000);
    }

    #[test]
    fn half_float_round_trip_error_is_under_half_a_unit_in_the_last_place() {
        for i in 0..=2000 {
            let v = i as f32 / 2000.0;
            let back = f16_to_f32(f32_to_f16_bits(v));
            // 2^-11 relative for normal numbers, 2^-25 absolute below 2^-14.
            let bound = (v * 2f32.powi(-11)).max(2f32.powi(-25));
            assert!((back - v).abs() <= bound, "{v} became {back}");
        }
    }

    #[test]
    fn the_lut_has_the_size_and_corner_values_of_its_look() {
        let look = *GradeLook::embedded().preset("bleach").unwrap();
        let texels = bake_lut(&look);
        assert_eq!(texels.len(), 33 * 33 * 33 * 4);
        // Node (0, 0, 0) is the grade of black, the last node the grade of white; alpha is 1.
        let first = f16_to_f32(texels[0]);
        assert!((first - lut_node(&look, 0, 0, 0)[0]).abs() < 1e-3);
        let last = texels.len() - 4;
        let white = lut_node(&look, 32, 32, 32);
        for c in 0..3 {
            assert!((f16_to_f32(texels[last + c]) - white[c]).abs() < 1e-3);
        }
        assert_eq!(texels[3], 0x3c00);
        // Red runs fastest: the second node is (1, 0, 0).
        assert!((f16_to_f32(texels[4]) - lut_node(&look, 1, 0, 0)[0]).abs() < 1e-3);
    }

    #[test]
    fn the_uniform_is_64_bytes_and_only_a_look_with_a_tone_curve_draws_mode_2() {
        assert_eq!(std::mem::size_of::<PostUniform>(), 64);
        let looks = GradeLook::embedded();
        assert_eq!(
            PostUniform::new(looks.preset("neutral").unwrap(), (64, 32), 7).mode,
            0
        );
        let u = PostUniform::new(looks.preset("bleach").unwrap(), (64, 32), 7);
        assert_eq!((u.mode, u.seed, u.size), (1, 7, [64.0, 32.0]));
        assert_eq!((u.vignette, u.vignette_start, u.grain), (0.15, 0.5, 0.025));
        assert_eq!(u.lut_size, 33.0);
        // No bloom unless the renderer says so (WP11.11l).
        assert_eq!(u.bloom, [0.0; 4]);
        // The looks of before WP11.18a stay in mode 1, whose code has no tone curve.
        assert_eq!(u.tone, [0.0; 4]);
        for (name, mode) in [
            ("neutral", 0),
            ("bleach", 1),
            ("overcast", 1),
            ("dusk", 1),
            ("clear_day", 2),
            ("low_dusk", 2),
            ("grey_day", 2),
        ] {
            let u = PostUniform::new(looks.preset(name).unwrap(), (64, 32), 7);
            assert_eq!(u.mode, mode, "{name}");
        }
        let u = PostUniform::new(looks.preset("clear_day").unwrap(), (64, 32), 7);
        assert_eq!(u.tone, [1.0, 0.76, 0.15, 0.0]);
    }
}
