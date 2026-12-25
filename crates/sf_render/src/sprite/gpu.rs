//! The buffers, the atlas and the pipelines of the fx pass (see the module above).

use glam::Mat4;

use super::*;
use crate::ao::{depth_entry, entry, shader_source, uniform_entry};
use crate::bloom::{EmissiveBatch, Source};
use crate::haze::HazeFog;

/// The fx pass on the GPU, and what it draws this frame.
pub(crate) struct FxGpu {
    entries: Vec<SpriteEntry>,
    glows: Vec<Vec<FrameGlow>>,
    table: [TableEntry; TABLE_SIZE],
    params: wgpu::Buffer,
    sheet_layout: wgpu::BindGroupLayout,
    sheet_group: wgpu::BindGroup,
    scene: SceneSide,
    sprite_buffer: wgpu::Buffer,
    light_buffer: wgpu::Buffer,
    glow_buffer: wgpu::Buffer,
    /// As given, then as drawn; made once with room for the most a frame takes.
    given: Vec<SpriteInstance>,
    sorted: Vec<SpriteInstance>,
    keys: Vec<(f32, u32)>,
    glow: Vec<EffectInstance>,
    lights: Vec<FxLight>,
}

/// What the pass reads of the scene and of the haze.
pub(crate) struct SceneViews<'a> {
    pub depth: &'a wgpu::TextureView,
    pub multisampled: bool,
    pub haze: &'a wgpu::Buffer,
    pub fog: &'a HazeFog,
}

/// What follows the scene's depth: its bind group (with the haze) and the pipelines for its sample count.
struct SceneSide {
    group: wgpu::BindGroup,
    sprites: wgpu::RenderPipeline,
    lights: wgpu::RenderPipeline,
}

impl FxGpu {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        globals: &wgpu::BindGroupLayout,
        scene: &SceneViews<'_>,
        sheet: &SpriteSheet,
        format: wgpu::TextureFormat,
    ) -> Result<FxGpu, String> {
        sheet.check()?;
        let max = device.limits().max_texture_dimension_2d;
        if sheet.size.0 > max || sheet.size.1 > max {
            return Err(format!(
                "the sprites are {} x {} and the GPU takes {max}",
                sheet.size.0, sheet.size.1
            ));
        }
        let sheet_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite sheet layout"),
            entries: &[
                seen_by_both(uniform_entry(0)),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                seen_by_both(uniform_entry(3)),
            ],
        });
        let buffer = |label, size: usize, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let params = buffer(
            "sprite params",
            size_of::<FxParams>(),
            wgpu::BufferUsages::UNIFORM,
        );
        // Not a vertex buffer: a light's pixels read the lights before it.
        let light_buffer = buffer(
            "fx lights",
            LIGHT_CAPACITY * size_of::<FxLight>(),
            wgpu::BufferUsages::UNIFORM,
        );
        let atlas = upload(device, queue, sheet)?;
        // The levels end where the gutters do; the clamp says so as well.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sprite sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            lod_max_clamp: (MIP_LEVELS - 1) as f32,
            ..Default::default()
        });
        let sheet_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprite sheet"),
            layout: &sheet_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: light_buffer.as_entire_binding(),
                },
            ],
        });
        let mut table = [TableEntry::default(); TABLE_SIZE];
        for (t, e) in table.iter_mut().zip(&sheet.entries) {
            *t = TableEntry::of(sheet, e);
        }
        let list = |label, count: usize, one: usize| {
            buffer(label, count * one, wgpu::BufferUsages::VERTEX)
        };
        Ok(FxGpu {
            entries: sheet.entries.clone(),
            glows: sheet.glows(),
            table,
            params,
            sheet_group,
            scene: SceneSide::new(device, globals, &sheet_layout, scene, format)?,
            sheet_layout,
            sprite_buffer: list("sprites", SPRITE_CAPACITY, size_of::<SpriteInstance>()),
            light_buffer,
            glow_buffer: list("sprite glow", SPRITE_CAPACITY, size_of::<EffectInstance>()),
            given: Vec::with_capacity(SPRITE_CAPACITY),
            sorted: Vec::with_capacity(SPRITE_CAPACITY),
            keys: Vec::with_capacity(SPRITE_CAPACITY),
            glow: Vec::with_capacity(SPRITE_CAPACITY),
            lights: Vec::with_capacity(LIGHT_CAPACITY),
        })
    }

    /// The scene's depth, its sample count or the fog map was made again: read the new ones.
    pub(crate) fn rebind(
        &mut self,
        device: &wgpu::Device,
        globals: &wgpu::BindGroupLayout,
        scene: &SceneViews<'_>,
        format: wgpu::TextureFormat,
    ) {
        self.scene = SceneSide::new(device, globals, &self.sheet_layout, scene, format)
            .unwrap_or_else(|e| panic!("embedded shader sprite.wgsl is invalid: {e}"));
    }

    /// The sprites of the frame; returns how many over [`SPRITE_CAPACITY`] were cut off.
    pub(crate) fn set_sprites(&mut self, sprites: &[SpriteInstance]) -> usize {
        let taken = sprites.len().min(SPRITE_CAPACITY);
        self.given.clear();
        self.given.extend_from_slice(&sprites[..taken]);
        sprites.len() - taken
    }

    /// The lights of the frame, what is no light left out; returns how many over [`LIGHT_CAPACITY`] were cut off, the
    /// weakest.
    pub(crate) fn set_lights(&mut self, queue: &wgpu::Queue, lights: &[FxLight]) -> usize {
        strongest_first(lights, &mut self.lights);
        let cut = self.lights.len().saturating_sub(LIGHT_CAPACITY);
        self.lights.truncate(LIGHT_CAPACITY);
        if !self.lights.is_empty() {
            queue.write_buffer(&self.light_buffer, 0, bytemuck::cast_slice(&self.lights));
        }
        cut
    }

    /// Whether the frame has an fx pass.
    pub(crate) fn drawn(&self) -> bool {
        !self.given.is_empty() || !self.lights.is_empty()
    }

    /// Sorts and uploads the frame for the camera of `view_proj`; returns how many sprites glow.
    pub(crate) fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        view_proj: Mat4,
        size: (u32, u32),
        flash: f32,
    ) -> u32 {
        self.glow.clear();
        self.sorted.clear();
        if !self.drawn() {
            return 0;
        }
        let mut params = FxParams::new(view_proj, size, &self.table);
        params.forward[3] = flash;
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        sort_into(
            &self.given,
            self.entries.len(),
            view_proj,
            &mut self.keys,
            &mut self.sorted,
        );
        let view = GlowView::new(view_proj, size);
        self.glow.extend(
            self.sorted.iter().filter_map(|s| {
                glow_of(s, &self.entries[s.entry()], &self.glows[s.entry()], &view)
            }),
        );
        if !self.sorted.is_empty() {
            queue.write_buffer(&self.sprite_buffer, 0, bytemuck::cast_slice(&self.sorted));
        }
        if !self.glow.is_empty() {
            queue.write_buffer(&self.glow_buffer, 0, bytemuck::cast_slice(&self.glow));
        }
        self.glow.len() as u32
    }

    /// What the bloom draws of the sprites.
    pub(crate) fn emissive(&self) -> EmissiveBatch<'_> {
        EmissiveBatch {
            buffer: &self.glow_buffer,
            instances: 0..self.glow.len() as u32,
            source: Source::Flames,
        }
    }

    /// Records the pass: the lights, then the sprites. Returns how many of each were drawn.
    pub(crate) fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        globals: &wgpu::BindGroup,
    ) -> [u32; 2] {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("fx"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, globals, &[]);
        pass.set_bind_group(1, &self.sheet_group, &[]);
        pass.set_bind_group(2, &self.scene.group, &[]);
        let sprites = self.sorted.len() as u32;
        let lights = self.lights.len() as u32;
        if lights > 0 {
            pass.set_pipeline(&self.scene.lights);
            pass.draw(0..6, 0..lights);
        }
        if sprites > 0 {
            pass.set_pipeline(&self.scene.sprites);
            pass.set_vertex_buffer(0, self.sprite_buffer.slice(..));
            pass.draw(0..6, 0..sprites);
        }
        [lights, sprites]
    }
}

fn seen_by_both(mut e: wgpu::BindGroupLayoutEntry) -> wgpu::BindGroupLayoutEntry {
    e.visibility = wgpu::ShaderStages::VERTEX_FRAGMENT;
    e
}

/// The atlas with its levels, sRGB: a tap gives light.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    sheet: &SpriteSheet,
) -> Result<wgpu::TextureView, String> {
    let mips = sheet.mips()?;
    let extent = |m: &MipLevel| wgpu::Extent3d {
        width: m.width,
        height: m.height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sprite atlas"),
        size: extent(&mips[0]),
        mip_level_count: mips.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, m) in mips.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &m.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(m.width * 4),
                rows_per_image: Some(m.height),
            },
            extent(m),
        );
    }
    Ok(texture.create_view(&wgpu::TextureViewDescriptor::default()))
}

/// Four `vec4` for each sprite.
const ATTRS: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4];

/// The light on the scene: scene x L + scene. The target's alpha stays. `fs_light` makes the lights add up under it.
const TIMES: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Dst,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

impl SceneSide {
    fn new(
        device: &wgpu::Device,
        globals: &wgpu::BindGroupLayout,
        sheet_layout: &wgpu::BindGroupLayout,
        scene: &SceneViews<'_>,
        format: wgpu::TextureFormat,
    ) -> Result<SceneSide, String> {
        let _lap = crate::gpu::Lap::new("fx pipelines");
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        // The haze is worked out once a sprite, in the vertex stage.
        let [fog_map, fog_sampler] = crate::haze::fog_entries(2, 3).map(seen_by_both);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fx scene layout"),
            entries: &[
                depth_entry(0, scene.multisampled),
                seen_by_both(uniform_entry(1)),
                fog_map,
                fog_sampler,
            ],
        });
        let [haze, map, sampler] = crate::haze::haze_resources(scene.haze, scene.fog, (1, 2, 3));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fx scene"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(scene.depth),
                },
                haze,
                map,
                sampler,
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fx pipeline layout"),
            bind_group_layouts: &[Some(globals), Some(sheet_layout), Some(&layout)],
            immediate_size: 0,
        });
        let wgsl = shader_source(SPRITE_SHADER, scene.multisampled);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sprite.wgsl"),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        let make = |label, [vs, fs]: [&str; 2], buffers: &[_], blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let side = SceneSide {
            group,
            sprites: make(
                "sprite pipeline",
                ["vs_sprite", "fs_sprite"],
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<SpriteInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &ATTRS,
                })],
                wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            ),
            lights: make("fx light pipeline", ["vs_light", "fs_light"], &[], TIMES),
        };
        match pollster::block_on(scope.pop()) {
            Some(e) => Err(e.to_string()),
            None => Ok(side),
        }
    }
}
