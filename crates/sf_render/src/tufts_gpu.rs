//! Grass tufts on the GPU (WP11.11j2, WP11.11j2b): the picture array, the instance buffer of the whole map, the
//! parameters and the pipeline of `tufts.wgsl`. Made by `Renderer::set_terrain` from the CPU side
//! ([`crate::tufts`]).

use std::ops::Range;

use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::frustum::Frustum;
use crate::terrain_look::TuftLook;
use crate::tufts::{
    CELL_SIDE, TUFT_CELLS, TuftBlocker, TuftField, TuftInstance, TuftSet, guarded_mips,
};

/// The shader.
pub(crate) const TUFT_SHADER: &str = include_str!("../../../assets/shaders/tufts.wgsl");

/// The one card of a tuft: four vertices, made in the vertex stage.
pub(crate) const INDICES: [u16; 6] = [0, 1, 2, 0, 2, 3];

const ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32];

/// Mirrors `TuftParams` of `tufts.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct TuftParams {
    card: [[f32; 4]; TUFT_CELLS],
    uv: [[f32; 4]; TUFT_CELLS],
    fade: [f32; 4],
    look: [f32; 4],
    lean: [f32; 4],
    tone: [f32; 4],
}

impl TuftParams {
    fn new(look: &TuftLook, set: &TuftSet) -> Self {
        Self {
            card: std::array::from_fn(|i| {
                let c = &set.cells[i];
                [c.size_m[0], c.size_m[1], c.sway_top, 0.0]
            }),
            uv: std::array::from_fn(|i| set.cells[i].uv),
            fade: [
                look.fade_from_m,
                look.fade_until_m,
                look.wear_from,
                look.wear_cut,
            ],
            look: [
                look.cutoff,
                look.ground_blend,
                look.scale_min,
                look.scale_max - look.scale_min,
            ],
            lean: [
                look.lean,
                look.yaw_jitter_deg.to_radians(),
                look.foot_blend,
                look.foot_until,
            ],
            tone: [
                look.vary_light,
                look.vary_hue,
                look.height_light,
                look.mip_bias,
            ],
        }
    }
}

/// The tufts of the terrain in force.
pub(crate) struct TuftsGpu {
    field: TuftField,
    draws: Vec<Range<u32>>,
    instances: wgpu::Buffer,
    indices: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    pipeline: Option<wgpu::RenderPipeline>,
    bytes: u64,
}

impl TuftsGpu {
    /// Upload a field that has at least one instance. The pipeline comes with
    /// [`TuftsGpu::rebuild_pipeline`].
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        field: TuftField,
        look: &TuftLook,
        set: &TuftSet,
    ) -> Self {
        let instances = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tuft instances"),
            contents: bytemuck::cast_slice(field.instances()),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tuft indices"),
            contents: bytemuck::cast_slice(&INDICES),
            usage: wgpu::BufferUsages::INDEX,
        });
        let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tuft params"),
            contents: bytemuck::bytes_of(&TuftParams::new(look, set)),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let layout = bind_layout(device);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tuft bind group"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&upload(device, queue, set)),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&device.create_sampler(
                        &wgpu::SamplerDescriptor {
                            label: Some("tuft sampler"),
                            address_mode_u: wgpu::AddressMode::ClampToEdge,
                            address_mode_v: wgpu::AddressMode::ClampToEdge,
                            mag_filter: wgpu::FilterMode::Linear,
                            min_filter: wgpu::FilterMode::Linear,
                            mipmap_filter: wgpu::MipmapFilterMode::Linear,
                            ..Default::default()
                        },
                    )),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: params.as_entire_binding(),
                },
            ],
        });
        let bytes = set.gpu_bytes() + instances.size();
        Self {
            field,
            draws: Vec::new(),
            instances,
            indices,
            layout,
            bind_group,
            pipeline: None,
            bytes,
        }
    }

    /// Choose this frame's draws.
    pub fn select(&mut self, frustum: &Frustum, eye: Option<Vec3>) {
        self.field.select(frustum, eye, &mut self.draws);
    }

    /// Hide the tufts in `blockers` and upload the chunks that changed.
    pub fn set_blockers(&mut self, queue: &wgpu::Queue, blockers: &[TuftBlocker]) {
        let stride = std::mem::size_of::<TuftInstance>() as u64;
        for i in self.field.set_blockers(blockers) {
            let r = self.field.chunks()[i].range.clone();
            queue.write_buffer(
                &self.instances,
                u64::from(r.start) * stride,
                bytemuck::cast_slice(&self.field.instances()[r.start as usize..r.end as usize]),
            );
        }
    }

    /// Make the pipeline for a scene pass of `samples` samples; `shared` are the layouts of the globals
    /// and of the terrain.
    pub fn rebuild_pipeline(
        &mut self,
        device: &wgpu::Device,
        shared: [&wgpu::BindGroupLayout; 2],
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        samples: u32,
        alpha_to_coverage: bool,
    ) {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tuft pipeline layout"),
            bind_group_layouts: &[Some(shared[0]), Some(shared[1]), Some(&self.layout)],
            immediate_size: 0,
        });
        let coverage = alpha_to_coverage && samples > 1;
        self.pipeline = Some(
            build_pipeline(device, &layout, format, depth_format, samples, coverage)
                .unwrap_or_else(|e| panic!("embedded shader tufts.wgsl is invalid: {e}")),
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

    pub fn instances(&self) -> &wgpu::Buffer {
        &self.instances
    }

    pub fn indices(&self) -> &wgpu::Buffer {
        &self.indices
    }

    pub fn count(&self) -> usize {
        self.field.instances().len()
    }

    pub fn gpu_bytes(&self) -> u64 {
        self.bytes
    }
}

/// Group 2: the picture array, its sampler and the parameters.
fn bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("tuft layout"),
        entries: &[
            entry(
                0,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
            ),
            entry(
                1,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(
                2,
                wgpu::ShaderStages::VERTEX_FRAGMENT,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
        ],
    })
}

/// The pictures as a texture array: a layer each, so that no mip mixes two of them.
fn upload(device: &wgpu::Device, queue: &wgpu::Queue, set: &TuftSet) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tuft pictures"),
        size: wgpu::Extent3d {
            width: CELL_SIDE,
            height: CELL_SIDE,
            depth_or_array_layers: set.cells.len() as u32,
        },
        mip_level_count: CELL_SIDE.ilog2() + 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, cell) in set.cells.iter().enumerate() {
        for (level, mip) in guarded_mips(&cell.picture, cell.coverage)
            .iter()
            .enumerate()
        {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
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
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

/// Both faces, depth tested against the ground but not written (tufts are not sorted, and the occlusion,
/// the haze and the smoke must see the ground under a tuft, not the card), the haze mask left alone: a
/// tuft is ground. With `coverage` the alpha becomes sample coverage, else the fragment cuts at the cutoff.
fn build_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
    coverage: bool,
) -> Result<wgpu::RenderPipeline, String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("tufts.wgsl"),
        source: wgpu::ShaderSource::Wgsl(TUFT_SHADER.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("tuft pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<TuftInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &ATTRS,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            alpha_to_coverage_enabled: coverage,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(if coverage { "fs_a2c" } else { "fs_main" }),
            compilation_options: Default::default(),
            targets: &[
                Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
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
mod tests {
    use super::*;

    fn plain(text: &str) -> String {
        text.replace("\r\n", "\n")
    }

    /// The text from `head` to the first `tail` after it.
    fn part<'a>(wgsl: &'a str, head: &str, tail: &str) -> &'a str {
        let at = wgsl.find(head).unwrap_or_else(|| panic!("{head}"));
        &wgsl[at..at + wgsl[at..].find(tail).expect(tail)]
    }

    #[test]
    fn the_copies_in_the_tuft_shader_are_the_ones_of_the_terrain_and_the_scene() {
        let tufts = &plain(TUFT_SHADER);
        let terrain = &plain(include_str!("../../../assets/shaders/terrain.wgsl"));
        let scene = &plain(include_str!("../../../assets/shaders/scene.wgsl"));
        let params = "struct TerrainParams {";
        assert_eq!(part(tufts, params, "\n};"), part(terrain, params, "\n};"));
        let wind = "fn wind_offset(";
        assert_eq!(part(tufts, wind, "\n}"), part(scene, wind, "\n}"));
        let wear = "@group(1) @binding(10) var wear_map: texture_2d<f32>;";
        assert!(tufts.contains(wear) && terrain.contains(wear));
    }

    #[test]
    fn the_params_have_the_layout_of_the_shader() {
        assert_eq!(std::mem::size_of::<TuftInstance>(), 16);
        assert_eq!(std::mem::size_of::<TuftParams>(), 320);
        assert_eq!(std::mem::offset_of!(TuftParams, uv), 128);
        assert_eq!(std::mem::offset_of!(TuftParams, fade), 256);
        assert_eq!(std::mem::offset_of!(TuftParams, look), 272);
        assert_eq!(std::mem::offset_of!(TuftParams, lean), 288);
        assert_eq!(std::mem::offset_of!(TuftParams, tone), 304);
        assert_eq!(INDICES.len(), 6);
    }
}
