//! Moving water on the GPU (WP11.19a): the wave tile, the map of the shore and the current, the uniform and the pipeline of
//! `water.wgsl`. Made by `Renderer::set_terrain` from [`crate::water`] and [`crate::water_map`]; it draws chunks of the
//! terrain's own mesh, chosen from the terrain's selection, so the water lies on the bed at every level of detail.

use std::ops::Range;

use wgpu::util::DeviceExt;

use crate::lod::LodPlanner;
use crate::terrain::TerrainVertex;
use crate::terrain_splat::rgba8_linear_mips;
use crate::texture::MipLevel;
use crate::water::{SLOPE_SPAN, TILE_SIDE, WaterFrame, WaterLook, wave_tile};
use crate::water_map::WaterMap;

/// The shader.
pub(crate) const WATER_SHADER: &str = include_str!("../../../assets/shaders/water.wgsl");

/// Mirrors `WaterParams` of `water.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct WaterParams {
    deep: [f32; 4],
    shallow: [f32; 4],
    body: [f32; 4],
    waves: [f32; 4],
    sky: [f32; 4],
    glint: [f32; 4],
    foam: [f32; 4],
    fronts: [f32; 4],
    frame: WaterFrame,
    edge: [f32; 4],
    wet: [f32; 4],
}

impl WaterParams {
    fn new(look: &WaterLook, map: &WaterMap, frame: WaterFrame) -> Self {
        let linear = |c: [u8; 3], w: f32| {
            let [r, g, b] = c.map(crate::grade::srgb8_to_linear);
            [r, g, b, w]
        };
        let [fr, fg, fb] = look.fronts.color;
        Self {
            deep: linear(look.deep, 1.0 / look.deep_m),
            shallow: linear(look.shallow, look.edge_cover),
            body: [
                1.0 / look.cover_m,
                look.murk,
                1.0 / look.murk_m,
                1.0 / look.full_sun,
            ],
            waves: [
                1.0 / look.ripple.tile_m,
                look.ripple.slope * SLOPE_SPAN,
                1.0 / look.swell.tile_m,
                look.swell.slope * SLOPE_SPAN,
            ],
            sky: [
                look.sky.base,
                look.sky.gain,
                1.0 / map.width as f32,
                1.0 / map.height as f32,
            ],
            glint: [
                look.glint.roughness.powi(4),
                look.glint.strength,
                look.glint.max,
                1.0 / look.glint.gone_px_m,
            ],
            foam: [fr, fg, fb, look.fronts.amount],
            fronts: [
                1.0 / look.fronts.spacing_m,
                look.fronts.width_m / 2.0,
                look.fronts.reach_m,
                look.fronts.share,
            ],
            frame,
            edge: [
                look.edge.soft_m,
                look.edge.light,
                1.0 / look.edge.light_m,
                look.sky.grey,
            ],
            wet: [look.edge.wet_m, look.edge.wet, 0.0, 0.0],
        }
    }
}

/// The water of the terrain in force.
pub(crate) struct WaterGpu {
    look: WaterLook,
    /// Per chunk of the terrain whether it holds water.
    chunks: Vec<bool>,
    draws: Vec<Range<u32>>,
    base: WaterParams,
    params: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    pipeline: Option<wgpu::RenderPipeline>,
    bytes: u64,
}

impl WaterGpu {
    /// Upload the water of a map. The pipeline comes with [`WaterGpu::rebuild_pipeline`].
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        planner: &LodPlanner,
        look: &WaterLook,
        map: &WaterMap,
    ) -> Self {
        let chunks = (0..planner.chunk_count())
            .map(|i| {
                let b = planner.chunk_aabb(i);
                map.wet_in([b.min.x, b.min.z], [b.max.x, b.max.z])
            })
            .collect();
        let base = WaterParams::new(look, map, WaterFrame::new(look, 0.0));
        let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("water params"),
            contents: bytemuck::bytes_of(&base),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let tile = rgba8_linear_mips(TILE_SIDE as u32, TILE_SIDE as u32, &wave_tile());
        let waves = texture(device, queue, "wave tile", &tile);
        let shore = texture(
            device,
            queue,
            "water map",
            &[MipLevel {
                width: map.width,
                height: map.height,
                rgba: map.rgba.clone(),
            }],
        );
        let bytes = tile.iter().map(|m| m.rgba.len() as u64).sum::<u64>() + map.rgba.len() as u64;
        let layout = bind_layout(device);
        let sampler = |label, address, anisotropy_clamp| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: address,
                address_mode_v: address,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp,
                ..Default::default()
            })
        };
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water bind group"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&waves),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler(
                        "wave sampler",
                        wgpu::AddressMode::Repeat,
                        4,
                    )),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&shore),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&sampler(
                        "water map sampler",
                        wgpu::AddressMode::ClampToEdge,
                        1,
                    )),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: params.as_entire_binding(),
                },
            ],
        });
        Self {
            look: look.clone(),
            chunks,
            draws: Vec::new(),
            base,
            params,
            layout,
            bind_group,
            pipeline: None,
            bytes,
        }
    }

    /// Choose this frame's draws from what the terrain draws, and write where the water is at `time_s` seconds.
    pub fn prepare(&mut self, queue: &wgpu::Queue, planner: &LodPlanner, time_s: f64) {
        planner.draws_of(&self.chunks, &mut self.draws);
        let frame = WaterFrame::new(&self.look, time_s);
        if !self.draws.is_empty() && frame != self.base.frame {
            self.base.frame = frame;
            queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&self.base));
        }
    }

    /// Make the pipeline for a scene pass of `samples` samples; `shared` are the layouts of the globals and of the terrain.
    pub fn rebuild_pipeline(
        &mut self,
        device: &wgpu::Device,
        shared: [&wgpu::BindGroupLayout; 2],
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        samples: u32,
    ) {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water pipeline layout"),
            bind_group_layouts: &[Some(shared[0]), Some(shared[1]), Some(&self.layout)],
            immediate_size: 0,
        });
        self.pipeline = Some(
            build_pipeline(device, &layout, format, depth_format, samples)
                .unwrap_or_else(|e| panic!("embedded shader water.wgsl is invalid: {e}")),
        );
    }

    pub fn draws(&self) -> &[Range<u32>] {
        &self.draws
    }

    pub fn pipeline(&self) -> Option<&wgpu::RenderPipeline> {
        self.pipeline.as_ref()
    }

    pub fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    pub fn gpu_bytes(&self) -> u64 {
        self.bytes
    }
}

/// An RGBA8 texture of plain numbers with the mips given.
fn texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    mips: &[MipLevel],
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: mips[0].width,
            height: mips[0].height,
            depth_or_array_layers: 1,
        },
        mip_level_count: mips.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, mip) in mips.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &mip.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(mip.width * 4),
                rows_per_image: Some(mip.height),
            },
            wgpu::Extent3d {
                width: mip.width,
                height: mip.height,
                depth_or_array_layers: 1,
            },
        );
    }
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Group 2: the wave tile, the map of the water, their samplers and the parameters.
fn bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let picture = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("water layout"),
        entries: &[
            entry(0, picture),
            entry(1, sampler),
            entry(2, picture),
            entry(3, sampler),
            entry(
                4,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
        ],
    })
}

/// The surface the terrain draws, once more: straight alpha over it, depth tested but not written (what reads the depth later sees
/// the bed, which lies in the same place), a little nearer than the terrain so that rounding never hides it. The haze mask is
/// left alone: water is ground.
fn build_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
) -> Result<wgpu::RenderPipeline, String> {
    let _lap = crate::gpu::Lap::new("water build_pipeline");
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("water.wgsl"),
        source: wgpu::ShaderSource::Wgsl(WATER_SHADER.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("water pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<TerrainVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &crate::terrain_gpu::VERTEX_ATTRS,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState {
                constant: -2,
                slope_scale: -1.0,
                clamp: 0.0,
            },
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[
                Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                crate::haze_mask::untouched_target(),
            ],
        }),
        multiview_mask: None,
        cache: None,
    });
    match pollster::block_on(scope.pop()) {
        Some(e) => Err(e.to_string()),
        None => Ok(pipeline),
    }
}

#[cfg(test)]
mod tests;
