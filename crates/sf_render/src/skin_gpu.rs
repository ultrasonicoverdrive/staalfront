//! The GPU side of skinned meshes (WP11.7e-1): the baked animation texture of each skinned model
//! (group 2 of the skinned pipeline, read with `textureLoad` in the vertex stage), uploaded once
//! per model, and the vertex layouts of the joint/weight buffer (slot 3) and the per-instance
//! animation (slot 4). The rigid pipeline knows none of this.

use std::sync::Arc;

use wgpu::util::DeviceExt;

use crate::skin::{AnimInstance, BakedAnimation, SkinVertex};

/// Format of the baked texture: one 3x4 matrix row per texel, full float (a joint translation in
/// metres needs more than half floats near the origin of a big model).
pub const ANIMATION_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// What the renderer holds in baked animation textures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnimationStats {
    /// Distinct baked textures (one per skinned model).
    pub textures: u32,
    /// Their bytes on the GPU.
    pub bytes: u64,
}

pub(crate) struct Animations {
    pub layout: wgpu::BindGroupLayout,
    /// The baked animation (compared by pointer: every mesh of a model shares one `Arc`) and its
    /// bind group.
    groups: Vec<(Arc<BakedAnimation>, wgpu::BindGroup)>,
    stats: AnimationStats,
}

impl Animations {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("animation layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        Self {
            layout,
            groups: Vec::new(),
            stats: AnimationStats::default(),
        }
    }

    /// Drop every texture (a new model set replaces the old one).
    pub fn reset(&mut self) {
        self.groups.clear();
        self.stats = AnimationStats::default();
    }

    pub fn group(&self, index: usize) -> &wgpu::BindGroup {
        &self.groups[index].1
    }

    /// The index of `baked`'s bind group, uploading it the first time.
    pub fn group_for(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        baked: &Arc<BakedAnimation>,
    ) -> usize {
        if let Some(at) = self.groups.iter().position(|(a, _)| Arc::ptr_eq(a, baked)) {
            return at;
        }
        let texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("baked animation"),
                size: wgpu::Extent3d {
                    width: baked.width(),
                    height: baked.height(),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: ANIMATION_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&baked.texels),
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("animation bind group"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        self.groups.push((baked.clone(), group));
        self.stats.textures += 1;
        self.stats.bytes += baked.gpu_bytes();
        self.groups.len() - 1
    }

    pub fn stats(&self) -> AnimationStats {
        self.stats
    }
}

/// Joints (`vec4<u32>`, location 9) and weights (`vec4<f32>` from unorm8, location 10).
const SKIN_ATTRS: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![9 => Uint8x4, 10 => Unorm8x4];
pub(crate) const SKIN_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<SkinVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &SKIN_ATTRS,
};

/// Start row and frame count (`vec2<u32>`, location 11) and position in frames (location 12), the man's tone (location 13).
const ANIM_ATTRS: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![11 => Uint32x2, 12 => Float32, 13 => Float32];
pub(crate) const ANIM_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<AnimInstance>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &ANIM_ATTRS,
};

/// The joint/weight buffer of a skinned mesh.
pub(crate) fn skin_buffer(device: &wgpu::Device, skin: &[SkinVertex]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("mesh skin"),
        contents: bytemuck::cast_slice(skin),
        usage: wgpu::BufferUsages::VERTEX,
    })
}
