//! The wgpu side of the UI: one pipeline, the atlas texture, and a pass
//! recorded on top of the finished scene with **one draw call** (WP11.17g):
//! the world layer and the panels in one index range, every quad reading the
//! one atlas either as coverage or as sRGB colour by its vertex mode.
//!
//! Usage per frame (see `sf_game`): build the UI with [`crate::Ui`], then
//! `renderer.render_with(|target| ui_renderer.render(target, &mut ui))`.

use bytemuck::{Pod, Zeroable};
use sf_render::FrameTarget;
use sf_render::wgpu::{self, util::DeviceExt};

use crate::atlas::{AtlasRect, WIDTH as ATLAS_WIDTH};
use crate::draw::Vertex;
use crate::picture::{PictureArray, halve, mip_levels};
use crate::plate::BoxParams;
use crate::ui::Ui;

/// The UI shader, embedded at build time.
pub const EMBEDDED_SHADER: &str = include_str!("../../../assets/shaders/ui.wgsl");

const VERTEX_ATTRS: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4, 3 => Uint8x4];

/// Mirrors `Screen` in `ui.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ScreenUniform {
    size: [f32; 2],
    srgb_target: f32,
    _pad: f32,
}

/// The atlas texture with its bind group: the plain view (binding 0, coverage) and the view the
/// colour pictures are read through (binding 2: sRGB on an sRGB target, so the hardware decodes
/// before filtering exactly as a texture of its own did; the plain view again on any other target).
struct Bound {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

/// Draws a [`Ui`] into a frame.
pub struct UiRenderer {
    pipeline: wgpu::RenderPipeline,
    screen_buffer: wgpu::Buffer,
    screen_group: wgpu::BindGroup,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    srgb: bool,
    /// Trilinear, for the picture array.
    mip_sampler: wgpu::Sampler,
    /// The picture array ([`crate::picture`]); one empty layer until the UI has pictures.
    pictures: wgpu::Texture,
    pictures_revision: u64,
    /// The one upright picture of what is selected ([`crate::Ui::set_portrait`]), a texture of its own.
    portrait: wgpu::Texture,
    portrait_revision: u64,
    /// The picture of a map that is not played ([`Ui::map_picture`]); one empty texel while there is none.
    map: wgpu::Texture,
    map_revision: u64,
    /// The boxes of the frame ([`crate::plate`]).
    boxes: wgpu::Buffer,
    box_capacity: u64,
    atlas: Option<Bound>,
    atlas_height: u32,
    atlas_revision: u64,
    /// Texels written to the atlas texture by the last [`UiRenderer::render`].
    uploaded_texels: u64,
    /// Rectangles to upload this frame (kept to spare the allocation).
    upload: Vec<AtlasRect>,
    /// The panels' indices moved past the world layer's vertices (kept to spare the allocation).
    merged: Vec<u32>,
    vertices: wgpu::Buffer,
    vertex_capacity: u64,
    indices: wgpu::Buffer,
    index_capacity: u64,
    draw_calls: u32,
}

fn buffer(device: &wgpu::Device, usage: wgpu::BufferUsages, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ui buffer"),
        size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Bytes the box buffer starts with: 64 boxes. An engine constant; the buffer grows when it must.
const BOX_START: u64 = 64 * std::mem::size_of::<BoxParams>() as u64;

/// The texture for `layers` pictures of `size` with every mip level; sRGB on an sRGB target, so the
/// hardware decodes before filtering.
fn picture_texture(
    device: &wgpu::Device,
    srgb: bool,
    size: (u32, u32),
    layers: u32,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ui pictures"),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: layers.max(1),
        },
        mip_level_count: mip_levels(size),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if srgb {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// Writes every layer of `pictures` with its mips into `texture`.
fn upload_pictures(queue: &wgpu::Queue, texture: &wgpu::Texture, pictures: &PictureArray) {
    for i in 0..pictures.len() {
        let Some(layer) = pictures.layer(i) else {
            continue;
        };
        let mut size = pictures.size();
        let mut texels = std::borrow::Cow::Borrowed(layer);
        for mip_level in 0..mip_levels(pictures.size()) {
            if mip_level > 0 {
                let (next, next_size) = halve(&texels, size);
                (texels, size) = (std::borrow::Cow::Owned(next), next_size);
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: i as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &texels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.0 * 4),
                    rows_per_image: Some(size.1),
                },
                wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
}

impl UiRenderer {
    /// Create the pipeline for a target of `format` (the renderer's colour
    /// format, [`sf_render::Renderer::color_format`]).
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui.wgsl"),
            source: wgpu::ShaderSource::Wgsl(EMBEDDED_SHADER.into()),
        });
        let screen_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui screen layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    // The vertex stage reads the texture size for the UVs.
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    // The vertex stage reads the layer's size for the UVs.
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    // The vertex stage reads its size for the UVs.
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    // The same of the portrait.
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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
            label: Some("ui pipeline layout"),
            bind_group_layouts: &[Some(&screen_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &VERTEX_ATTRS,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let srgb = format.is_srgb();
        let screen_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui screen"),
            contents: bytemuck::bytes_of(&ScreenUniform {
                size: [1.0, 1.0],
                srgb_target: f32::from(u8::from(srgb)),
                _pad: 0.0,
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let screen_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui screen group"),
            layout: &screen_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: screen_buffer.as_entire_binding(),
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mip_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui picture sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Self {
            mip_sampler,
            pictures: picture_texture(device, srgb, (1, 1), 1),
            pictures_revision: 0,
            portrait: picture_texture(device, srgb, (1, 1), 1),
            portrait_revision: 0,
            map: picture_texture(device, srgb, (1, 1), 1),
            map_revision: 0,
            boxes: buffer(device, wgpu::BufferUsages::STORAGE, BOX_START),
            box_capacity: BOX_START,
            pipeline,
            screen_buffer,
            screen_group,
            texture_layout,
            sampler,
            srgb,
            atlas: None,
            atlas_height: 0,
            atlas_revision: u64::MAX,
            uploaded_texels: 0,
            upload: Vec::new(),
            merged: Vec::new(),
            vertices: buffer(device, wgpu::BufferUsages::VERTEX, 4096),
            vertex_capacity: 4096,
            indices: buffer(device, wgpu::BufferUsages::INDEX, 4096),
            index_capacity: 4096,
            draw_calls: 0,
        }
    }

    /// Draw calls of the last [`UiRenderer::render`]: 1 when anything was drawn (WP11.17g), else 0.
    pub fn draw_calls(&self) -> u32 {
        self.draw_calls
    }

    /// Texels written to the atlas texture by the last [`UiRenderer::render`]: the rectangles that
    /// changed since the frame before, or the whole atlas when it grew or fell behind the log.
    pub fn uploaded_texels(&self) -> u64 {
        self.uploaded_texels
    }

    /// The atlas texture, `height` rows high.
    fn atlas_texture(device: &wgpu::Device, height: u32) -> wgpu::Texture {
        // The atlas is data in `Rgba8Unorm`; a second, sRGB view of it lets the colour pictures
        // (cursors, build pictures, the minimap image) be decoded by the hardware.
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ui atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_WIDTH,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
        })
    }

    /// Everything the quads read, bound; made again when the atlas, the pictures or the box buffer is
    /// another one.
    fn bound(&self, device: &wgpu::Device, texture: wgpu::Texture) -> Bound {
        let plain = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let colour = self.srgb.then(|| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(wgpu::TextureFormat::Rgba8UnormSrgb),
                ..Default::default()
            })
        });
        let pictures = self.pictures.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let portrait = self
            .portrait
            .create_view(&wgpu::TextureViewDescriptor::default());
        let map = self
            .map
            .create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui atlas"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&plain),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(colour.as_ref().unwrap_or(&plain)),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&pictures),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.mip_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: self.boxes.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&map),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&portrait),
                },
            ],
        });
        Bound {
            texture,
            bind_group,
        }
    }

    /// Record the UI pass on top of the frame's colour target.
    pub fn render(&mut self, target: &mut FrameTarget, ui: &mut Ui) {
        let (device, queue) = (target.device, target.queue);
        queue.write_buffer(
            &self.screen_buffer,
            0,
            bytemuck::bytes_of(&ScreenUniform {
                size: [target.size.0 as f32, target.size.1 as f32],
                srgb_target: f32::from(u8::from(self.srgb)),
                _pad: 0.0,
            }),
        );

        // Bring the atlas texture up to date: recreate it when the atlas grew, then upload what
        // changed since the revision this renderer holds: the logged rectangles, or the whole
        // image when the log does not reach back that far (WP11.17g).
        let atlas = ui.atlas();
        let atlas_height = atlas.height();
        // The boxes and the pictures first: a new buffer or texture needs a new bind group. The world
        // layer draws no boxes, so the panels' list is the whole buffer.
        debug_assert!(ui.underlay().boxes.is_empty());
        let box_bytes: &[u8] = bytemuck::cast_slice(&ui.draw_list().boxes);
        let mut rebind = false;
        if box_bytes.len() as u64 > self.box_capacity {
            self.box_capacity = (box_bytes.len() as u64).next_power_of_two();
            self.boxes = buffer(device, wgpu::BufferUsages::STORAGE, self.box_capacity);
            rebind = true;
        }
        if !box_bytes.is_empty() {
            queue.write_buffer(&self.boxes, 0, box_bytes);
        }
        for (pictures, texture, revision) in [
            (
                ui.pictures(),
                &mut self.pictures,
                &mut self.pictures_revision,
            ),
            (
                ui.portrait_texture(),
                &mut self.portrait,
                &mut self.portrait_revision,
            ),
            (ui.map_texels(), &mut self.map, &mut self.map_revision),
        ] {
            if *revision == pictures.revision() {
                continue;
            }
            *revision = pictures.revision();
            let (size, layers) = if pictures.is_empty() {
                ((1, 1), 1)
            } else {
                (pictures.size(), pictures.len() as u32)
            };
            // Another portrait goes into the texture of the last one.
            let now = texture.size();
            if (now.width, now.height, now.depth_or_array_layers) != (size.0, size.1, layers) {
                *texture = picture_texture(device, self.srgb, size, layers);
                rebind = true;
            }
            upload_pictures(queue, texture, pictures);
        }
        if self.atlas.is_none() || self.atlas_height != atlas_height {
            let texture = Self::atlas_texture(device, atlas_height);
            self.atlas = Some(self.bound(device, texture));
            self.atlas_height = atlas_height;
            self.atlas_revision = u64::MAX;
        } else if rebind && let Some(old) = self.atlas.take() {
            self.atlas = Some(self.bound(device, old.texture));
        }
        self.uploaded_texels = 0;
        if self.atlas_revision != atlas.revision()
            && let Some(bound) = &self.atlas
        {
            self.upload.clear();
            let whole = AtlasRect {
                x: 0,
                y: 0,
                w: ATLAS_WIDTH,
                h: atlas_height,
            };
            match atlas.changes_since(self.atlas_revision) {
                Some(changes) => {
                    for rect in changes {
                        if !self.upload.contains(&rect) {
                            self.upload.push(rect);
                        }
                    }
                }
                None => self.upload.push(whole),
            }
            for rect in &self.upload {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &bound.texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: rect.x,
                            y: rect.y,
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    atlas.pixels(),
                    wgpu::TexelCopyBufferLayout {
                        offset: u64::from((rect.y * ATLAS_WIDTH + rect.x) * 4),
                        bytes_per_row: Some(ATLAS_WIDTH * 4),
                        rows_per_image: Some(rect.h),
                    },
                    wgpu::Extent3d {
                        width: rect.w,
                        height: rect.h,
                        depth_or_array_layers: 1,
                    },
                );
                self.uploaded_texels += u64::from(rect.w) * u64::from(rect.h);
            }
            self.atlas_revision = atlas.revision();
        }

        self.draw_calls = 0;
        // The world layer (under the panels) and the panels are one range: the world layer's
        // vertices first, the panels' after them, and the panels' indices moved past the world
        // layer's vertices while they are copied. One draw call, painter's order kept.
        let (under, list) = (ui.underlay(), ui.draw_list());
        if list.is_empty() && under.is_empty() {
            return;
        }
        let shift = under.vertices.len() as u32;
        self.merged.clear();
        self.merged.extend_from_slice(&under.indices);
        self.merged.extend(list.indices.iter().map(|i| i + shift));
        let under_vbytes: &[u8] = bytemuck::cast_slice(&under.vertices);
        let list_vbytes: &[u8] = bytemuck::cast_slice(&list.vertices);
        let ibytes: &[u8] = bytemuck::cast_slice(&self.merged);
        let vlen = (under_vbytes.len() + list_vbytes.len()) as u64;
        let ilen = ibytes.len() as u64;
        if vlen > self.vertex_capacity {
            self.vertex_capacity = vlen.next_power_of_two();
            self.vertices = buffer(device, wgpu::BufferUsages::VERTEX, self.vertex_capacity);
        }
        if ilen > self.index_capacity {
            self.index_capacity = ilen.next_power_of_two();
            self.indices = buffer(device, wgpu::BufferUsages::INDEX, self.index_capacity);
        }
        queue.write_buffer(&self.vertices, 0, under_vbytes);
        queue.write_buffer(&self.vertices, under_vbytes.len() as u64, list_vbytes);
        queue.write_buffer(&self.indices, 0, ibytes);

        let mut pass = target
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target.view,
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.screen_group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..vlen));
        pass.set_index_buffer(self.indices.slice(..ilen), wgpu::IndexFormat::Uint32);
        let Some(bound) = &self.atlas else {
            return;
        };
        pass.set_bind_group(1, &bound.bind_group, &[]);
        pass.draw_indexed(0..self.merged.len() as u32, 0, 0..1);
        drop(pass);
        self.draw_calls = 1;
    }
}

#[cfg(test)]
mod tests {
    use super::EMBEDDED_SHADER;

    /// WP11.17m-6: a pixel samples the texture of its own mode alone. No sample takes its level by itself (those may
    /// not stand in a branch), and none stands before the first branch of the fragment shader.
    #[test]
    fn a_pixel_samples_only_the_texture_of_its_mode() {
        for own_level in ["textureSample(", "textureSampleBias("] {
            assert!(!EMBEDDED_SHADER.contains(own_level), "{own_level}");
        }
        let (_, main) = EMBEDDED_SHADER.split_once("fn fs_main(").unwrap();
        let (before, branches) = main.split_once("if (in.mode ==").unwrap();
        assert!(!before.contains("textureSample"), "{before}");
        // The map, the radar, the portrait, the build pictures, a colour picture, a letter.
        assert_eq!(branches.matches("textureSampleLevel(").count(), 6);
    }
}
