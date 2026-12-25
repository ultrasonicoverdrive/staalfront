//! Bloom (WP11.11l, `docs/rules/bloom_look.md`): the light that spills round what glows. Presentation only.
//!
//! What glows is drawn into an *emissive target* of its own, a quarter of the screen's size in each direction
//! (`Rgba16Float`), by [`BloomGpu::record`]: this is the shared service of the glow sources. It takes batches of
//! [`EmissiveBatch`] (a buffer of [`crate::EffectInstance`]s, a range of them and the [`Source`] they come from);
//! WP11.11l has one caller (the glow particles and the tracer dots of the effect buffer), the flames of 11.11q and
//! the lamps and cones of 11.11r add batches and are not a redesign: each source has its own share
//! (`bloom_look.ron`, `shares`). Only instances of the glow class enter (blend alpha 0; `effect.wgsl`'s
//! `vs_emissive` drops every instance with alpha above 0, so smoke never glows), and each pixel is tested against
//! the scene's depth by hand (`fs_emissive`), so a flash behind a wall does not bloom. Nothing else enters, in
//! particular no brightness threshold: a lit white wall adds nothing. The one exception is a light whose
//! `bloom.scene` has a share above 0 (WP11.18a): what of the scene lies over that light's threshold is written into
//! level 0 before the glow ([`bright`], `fs_bright`), and the chain then runs without a glow source too.
//!
//! The chain is `levels` textures, each half the size of the one before (level 0 is the emissive target): a
//! 13-tap downsample with a (knee-limited) Karis average on the first step, then back up with a tent filter, each level taking
//! `scatter` of the wider ones (`assets/shaders/bloom.wgsl`). The result is added to the picture in the grade pass
//! (`post.wgsl`), before the clamp and the LUT, after the haze: bloom is not hazed. While there is no glow source
//! the chain is not recorded and the grade pass adds nothing (bit for bit the picture without bloom).

use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use sf_data::bloom_look::BloomLook;
use sf_data::light_look::{BloomLight, SceneBloom};
use wgpu::util::DeviceExt;

use crate::ao::{depth_entry, entry, fullscreen_pipeline, shader_source, uniform_entry};

/// The bloom shader, embedded at build time.
pub const BLOOM_SHADER: &str = include_str!("../../../assets/shaders/bloom.wgsl");

/// The format of every level.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The emissive target is this many times smaller than the screen in each direction. `fs_emissive` in `effect.wgsl`
/// writes it out as a literal (the `* 4` of its base pixel and its tap offsets): a test compares.
pub const DOWNSCALE: u32 = 4;

/// The halo the readability limits are measured under (`terrain_readability.rs`): linear light per channel that every
/// shipped light still holds the three limits under; `bloom_gpu.rs` holds the bloom to it beyond 128 px of a glow.
pub const HALO_BUDGET: f32 = 0.0002;

/// What a batch of glow instances is, for its `share` in `bloom_look.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The glow particles of `effects.ron`.
    Particles,
    /// The tracer dots.
    Tracers,
    /// The flame and fireball sprites (WP11.11q; no caller yet).
    Flames,
    /// Emissive materials and lamps (WP11.11r; no caller yet).
    Lamps,
    /// Light cones (WP11.11r; no caller yet).
    Cones,
}

/// Every source, in the order of its slot in the parameter buffer.
pub const SOURCES: [Source; 5] = [
    Source::Particles,
    Source::Tracers,
    Source::Flames,
    Source::Lamps,
    Source::Cones,
];

impl Source {
    fn slot(self) -> usize {
        SOURCES.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// The share of this source in `look`.
    pub fn share(self, look: &BloomLook) -> f32 {
        match self {
            Source::Particles => look.shares.particles,
            Source::Tracers => look.shares.tracers,
            Source::Flames => look.shares.flames,
            Source::Lamps => look.shares.lamps,
            Source::Cones => look.shares.cones,
        }
    }
}

/// A run of glow instances to draw into the emissive target.
pub struct EmissiveBatch<'a> {
    /// A buffer of [`crate::EffectInstance`]s (32 bytes each).
    pub buffer: &'a wgpu::Buffer,
    /// Which of them.
    pub instances: Range<u32>,
    pub source: Source,
}

/// The uniform of `effect.wgsl`'s `Emissive`: gain, the least side of a quad in full-size pixels, the share, 0.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct EmissiveParams {
    pub gain: [f32; 4],
}

/// The bytes the emissive pass reads for `source` in the light `light`.
pub fn emissive_params(look: &BloomLook, light: &BloomLight, source: Source) -> EmissiveParams {
    EmissiveParams {
        gain: [
            light.gain,
            look.min_px * DOWNSCALE as f32,
            source.share(look),
            0.0,
        ],
    }
}

/// The uniform of `bloom.wgsl`'s `Step`: the source's texel size and the target's size, then the scatter and the
/// knee of the Karis average.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct StepParams {
    pub texel_dest: [f32; 4],
    pub scatter: [f32; 4],
}

/// What of the scene's linear light `c` blooms in this light: the CPU copy of `bright` in `bloom.wgsl`.
pub fn bright(scene: &SceneBloom, c: [f32; 3]) -> [f32; 3] {
    let top = c[0].max(c[1]).max(c[2]);
    let s = (top - scene.threshold + scene.knee).clamp(0.0, 2.0 * scene.knee);
    let over = (top - scene.threshold).max(s * s / (4.0 * scene.knee + 1.0e-4));
    c.map(|v| v * (over.max(0.0) / top.max(1.0e-4)) * scene.share)
}

/// The uniform of `fs_bright` for a screen of `size`: a texel of the scene, the size of level 0, then the light's
/// threshold, knee and share.
fn bright_params(size: (u32, u32), scene: &SceneBloom) -> StepParams {
    let d = level_size(size, 0);
    StepParams {
        texel_dest: [
            1.0 / size.0 as f32,
            1.0 / size.1 as f32,
            d.0 as f32,
            d.1 as f32,
        ],
        scatter: [scene.threshold, scene.knee, scene.share, 0.0],
    }
}

/// The size of level `level` for a screen of `full` pixels: a quarter of the screen (rounded up), then halved
/// each level (rounded down, as the GPU sizes a mip), at least one pixel.
pub fn level_size(full: (u32, u32), level: u32) -> (u32, u32) {
    let q = (
        full.0.div_ceil(DOWNSCALE).max(1),
        full.1.div_ceil(DOWNSCALE).max(1),
    );
    ((q.0 >> level).max(1), (q.1 >> level).max(1))
}

/// Video memory of the chain for a screen of `full` pixels and `levels` levels, in bytes: the down chain and the
/// up chain (one level fewer), 8 bytes a pixel.
pub fn vram_bytes(full: (u32, u32), levels: u32) -> u64 {
    let sum = |n: u32| -> u64 {
        (0..n)
            .map(|l| {
                let s = level_size(full, l);
                u64::from(s.0) * u64::from(s.1) * 8
            })
            .sum()
    };
    sum(levels) + sum(levels.saturating_sub(1))
}

/// The chain needs a down and an up level: fewer than 2 levels has no up chain to build. The loader already
/// refuses this (`sf_data` bloom_look), but a hand-built look must come back as an error, not a panic.
pub fn check_levels(levels: u32) -> Result<(), String> {
    if levels < 2 {
        return Err(format!("bloom levels {levels} below 2: no up chain"));
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Kind {
    DownFirst,
    Down,
    Up,
}

struct Step {
    kind: Kind,
    group: wgpu::BindGroup,
    target: wgpu::TextureView,
}

/// The bloom on the GPU: its levels, pipelines and passes. Made again when the screen's size, the sample count of
/// the scene or the look changes.
pub struct BloomGpu {
    look: BloomLook,
    size: (u32, u32),
    emissive: wgpu::RenderPipeline,
    emissive_group: wgpu::BindGroup,
    emissive_params: wgpu::Buffer,
    stride: u32,
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    down_levels: Vec<wgpu::Texture>,
    up_levels: Vec<wgpu::Texture>,
    steps: Vec<Step>,
    first_view: wgpu::TextureView,
    result: wgpu::TextureView,
    /// The scene's own light into level 0 (WP11.18a), drawn only while `bright_on`.
    bright: wgpu::RenderPipeline,
    bright_group: wgpu::BindGroup,
    bright_params: wgpu::Buffer,
}

impl BloomGpu {
    /// The bloom for a screen of `size` whose scene is drawn with `multisampled` depth or not. `globals` and `fx`
    /// are the layouts of the effect pipeline's groups 0 and 1, `hdr` the resolved scene before the grade. An invalid shader or pipeline comes back as the
    /// reason.
    pub fn new(
        device: &wgpu::Device,
        size: (u32, u32),
        multisampled: bool,
        [depth, hdr]: [&wgpu::TextureView; 2],
        layouts: [&wgpu::BindGroupLayout; 2],
        look: &BloomLook,
    ) -> Result<BloomGpu, String> {
        check_levels(look.levels)?;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let built = Self::build(device, size, multisampled, [depth, hdr], layouts, look);
        match pollster::block_on(scope.pop()) {
            Some(e) => Err(e.to_string()),
            None => Ok(built),
        }
    }

    fn build(
        device: &wgpu::Device,
        size: (u32, u32),
        multisampled: bool,
        [depth, hdr]: [&wgpu::TextureView; 2],
        layouts: [&wgpu::BindGroupLayout; 2],
        look: &BloomLook,
    ) -> BloomGpu {
        // The emissive draw: the effect shader's second entry points, the scene's depth and one slot of
        // parameters per source (a dynamic offset).
        let stride = device
            .limits()
            .min_uniform_buffer_offset_alignment
            .max(std::mem::size_of::<EmissiveParams>() as u32);
        let emissive_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom emissive layout"),
            entries: &[
                depth_entry(0, multisampled),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<EmissiveParams>() as u64,
                        ),
                    },
                    count: None,
                },
            ],
        });
        let emissive_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bloom emissive params"),
            size: u64::from(stride) * SOURCES.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let emissive_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bloom emissive group"),
            layout: &emissive_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &emissive_params,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<EmissiveParams>() as u64),
                    }),
                },
            ],
        });
        let effect_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("effect.wgsl (emissive)"),
            source: wgpu::ShaderSource::Wgsl(
                shader_source(crate::renderer::EFFECT_SHADER, multisampled).into(),
            ),
        });
        let emissive_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom emissive pipeline layout"),
            bind_group_layouts: &[Some(layouts[0]), Some(layouts[1]), Some(&emissive_layout)],
            immediate_size: 0,
        });
        let additive = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let lap = crate::gpu::Lap::new("bloom emissive pipeline");
        let emissive = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bloom emissive pipeline"),
            layout: Some(&emissive_pl),
            vertex: wgpu::VertexState {
                module: &effect_module,
                entry_point: Some("vs_emissive"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<crate::EffectInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &crate::renderer::EFFECT_ATTRS,
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &effect_module,
                entry_point: Some("fs_emissive"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: additive,
                        alpha: additive,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        drop(lap);

        // The chain.
        let levels = look.levels;
        let make = |label: &str, level: u32| {
            let (w, h) = level_size(size, level);
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let down_levels: Vec<wgpu::Texture> = (0..levels).map(|l| make("bloom down", l)).collect();
        let up_levels: Vec<wgpu::Texture> = (0..levels - 1).map(|l| make("bloom up", l)).collect();
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let down_views: Vec<wgpu::TextureView> = down_levels.iter().map(view).collect();
        let up_views: Vec<wgpu::TextureView> = up_levels.iter().map(view).collect();

        let step_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom step layout"),
            entries: &[
                tex_entry(0),
                tex_entry(1),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                uniform_entry(3),
            ],
        });
        let step_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom step pipeline layout"),
            bind_group_layouts: &[Some(&step_layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom.wgsl"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_SHADER.into()),
        });
        let pipeline = |label: &str, fragment: &str| {
            fullscreen_pipeline(device, label, &step_pl, &module, fragment, FORMAT, None)
        };
        let down_first = pipeline("bloom down first", "fs_down_first");
        let down = pipeline("bloom down", "fs_down");
        let up = pipeline("bloom up", "fs_up");
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("bloom sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = |src: &wgpu::TextureView,
                     base: &wgpu::TextureView,
                     texel_level: u32,
                     dest_level: u32,
                     scatter: f32,
                     karis_knee: f32| {
            let t = level_size(size, texel_level);
            let d = level_size(size, dest_level);
            let params = StepParams {
                texel_dest: [1.0 / t.0 as f32, 1.0 / t.1 as f32, d.0 as f32, d.1 as f32],
                scatter: [scatter, karis_knee, 0.0, 0.0],
            };
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("bloom step"),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom step group"),
                layout: &step_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(src),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(base),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: buffer.as_entire_binding(),
                    },
                ],
            })
        };
        let bright = pipeline("bloom bright", "fs_bright");
        let bright_params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("bloom bright params"),
            contents: bytemuck::bytes_of(&bright_params(size, &SceneBloom::OFF)),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bright_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bloom bright group"),
            layout: &step_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(hdr),
                },
                // Not read by fs_bright.
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(hdr),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: bright_params.as_entire_binding(),
                },
            ],
        });
        let top = levels as usize - 1;
        let mut steps = Vec::new();
        for k in 1..=top {
            steps.push(Step {
                kind: if k == 1 { Kind::DownFirst } else { Kind::Down },
                group: group(
                    &down_views[k - 1],
                    &down_views[k - 1],
                    k as u32 - 1,
                    k as u32,
                    0.0,
                    look.karis_knee,
                ),
                target: down_views[k].clone(),
            });
        }
        for k in (0..top).rev() {
            let (src, src_level) = if k == top - 1 {
                (&down_views[top], top as u32)
            } else {
                (&up_views[k + 1], k as u32 + 1)
            };
            steps.push(Step {
                kind: Kind::Up,
                group: group(
                    src,
                    &down_views[k],
                    src_level,
                    k as u32,
                    look.scatter,
                    look.karis_knee,
                ),
                target: up_views[k].clone(),
            });
        }
        BloomGpu {
            look: *look,
            size,
            emissive,
            emissive_group,
            emissive_params,
            stride,
            down_first,
            down,
            up,
            first_view: down_views[0].clone(),
            result: up_views[0].clone(),
            down_levels,
            up_levels,
            steps,
            bright,
            bright_group,
            bright_params,
        }
    }

    pub fn look(&self) -> &BloomLook {
        &self.look
    }

    /// The screen size this was made for.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The blurred glow: what the grade pass adds to the picture (before its strength).
    pub fn result(&self) -> &wgpu::TextureView {
        &self.result
    }

    /// Level `level` of the down chain (level 0 is the emissive target), for the tests that read it back.
    pub fn down_level(&self, level: usize) -> &wgpu::Texture {
        &self.down_levels[level]
    }

    /// Level `level` of the up chain.
    pub fn up_level(&self, level: usize) -> &wgpu::Texture {
        &self.up_levels[level]
    }

    /// Video memory of the chain in bytes.
    pub fn vram_bytes(&self) -> u64 {
        vram_bytes(self.size, self.look.levels)
    }

    /// Passes a recorded frame costs: the emissive pass and every step of the chain.
    pub fn passes(&self) -> u32 {
        1 + self.steps.len() as u32
    }

    /// Writes the parameters of this frame's light: one slot per source.
    pub fn write_params(&self, queue: &wgpu::Queue, light: &BloomLight) {
        let mut bytes = vec![0_u8; self.stride as usize * SOURCES.len()];
        for source in SOURCES {
            let p = emissive_params(&self.look, light, source);
            let at = self.stride as usize * source.slot();
            bytes[at..at + std::mem::size_of::<EmissiveParams>()]
                .copy_from_slice(bytemuck::bytes_of(&p));
        }
        queue.write_buffer(&self.emissive_params, 0, &bytes);
        queue.write_buffer(
            &self.bright_params,
            0,
            bytemuck::bytes_of(&bright_params(self.size, &light.scene)),
        );
    }

    /// Records the emissive pass (level 0 cleared, with `scene` the light of the scene over its threshold, then every
    /// batch drawn) and the chain. `globals` and `fx` are the
    /// bind groups of the effect pipeline's groups 0 and 1. Returns the passes recorded ([`BloomGpu::passes`]).
    pub fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        globals: &wgpu::BindGroup,
        fx: &wgpu::BindGroup,
        scene: bool,
        batches: &[EmissiveBatch<'_>],
    ) -> u32 {
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom emissive"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.first_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if scene {
                pass.set_pipeline(&self.bright);
                pass.set_bind_group(0, &self.bright_group, &[]);
                pass.draw(0..3, 0..1);
            }
            pass.set_pipeline(&self.emissive);
            pass.set_bind_group(0, globals, &[]);
            pass.set_bind_group(1, fx, &[]);
            for batch in batches {
                if batch.instances.is_empty() {
                    continue;
                }
                pass.set_bind_group(
                    2,
                    &self.emissive_group,
                    &[self.stride * batch.source.slot() as u32],
                );
                pass.set_vertex_buffer(0, batch.buffer.slice(..));
                pass.draw(0..6, batch.instances.clone());
            }
        }
        for step in &self.steps {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom step"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &step.target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(match step.kind {
                Kind::DownFirst => &self.down_first,
                Kind::Down => &self.down,
                Kind::Up => &self.up,
            });
            pass.set_bind_group(0, &step.group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.passes()
    }
}

fn tex_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    entry(
        binding,
        wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
    )
}

#[cfg(test)]
mod tests;
