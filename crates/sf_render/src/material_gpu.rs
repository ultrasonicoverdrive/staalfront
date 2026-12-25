//! The GPU side of base-colour textures (WP11.7b): one material bind group
//! (texture and sampler, group 1 of the scene pipeline) per distinct texture,
//! a cache by content so identical images upload once, and the shared
//! zero-UV buffer of the meshes without texture coordinates.
//!
//! Material 0 is the 1x1 white texel ([`BaseTexture::white`]) that every
//! untextured mesh draws with: it samples to exactly 1.0, so the vertex
//! colour path renders bit for bit as before textures existed.

use std::collections::BTreeMap;
use std::sync::Arc;

use wgpu::util::DeviceExt;

use crate::detail::DetailTexture;
use crate::texture::{BaseTexture, MipLevel};

/// Format of every base-colour texture: sRGB, so sampling returns linear light.
pub const BASE_COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Format of every detail image (WP11.11h): linear, so the normal, roughness and metal sample as stored.
pub const DETAIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// What the renderer holds in base-colour textures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextureStats {
    /// Distinct textures on the GPU, the white texel included.
    pub textures: u32,
    /// Textures created and filled (each distinct image once).
    pub uploads: u32,
    /// Times a mesh asked for an image that was already on the GPU.
    pub cache_hits: u32,
    /// Bytes of all textures with their full mip chains, the white texel included.
    pub bytes: u64,
    /// Mip levels of the most recently uploaded texture (1 for the white texel).
    pub last_mip_levels: u32,
    /// Bytes of the detail images (WP11.11h) with their full mip chains, on top of `bytes`; the 1x1
    /// stand-in of the meshes without one is not counted.
    pub detail_bytes: u64,
}

/// A material of the cache: its base-colour image, its detail image (if any) and its index.
type CachedMaterial = (Arc<BaseTexture>, Option<Arc<DetailTexture>>, usize);

pub(crate) struct Materials {
    pub layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// Bind group per material; index 0 is white.
    pub groups: Vec<wgpu::BindGroup>,
    /// Content key -> the images with that key and their material index.
    cache: BTreeMap<u64, Vec<CachedMaterial>>,
    /// The 1x1 stand-in detail image every material without one binds (its size is how the shader
    /// tells), made once.
    none_view: wgpu::TextureView,
    /// Chains made ahead for the meshes that come next ([`crate::Renderer::set_model_mips`]).
    pub ahead: ModelMips,
    /// Whether detail images are uploaded (`SurfaceLook::enabled` when the models load); off, every
    /// material binds the stand-in and the VRAM is not spent.
    detail_enabled: bool,
    stats: TextureStats,
    /// The stats with only the white texel (what [`Materials::reset`] goes back to).
    white_stats: TextureStats,
    /// (0, 0) for every vertex of a mesh without UVs; grown as meshes need.
    pub zero_uvs: wgpu::Buffer,
    zero_uv_vertices: usize,
}

impl Materials {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
                // The detail image (WP11.11h): normal x y, roughness, metal.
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
            ],
        });
        let sampler = device.create_sampler(&base_color_sampler());
        let (none_view, _) = upload_detail(device, queue, &DetailTexture::none());
        let mut materials = Self {
            layout,
            sampler,
            groups: Vec::new(),
            cache: BTreeMap::new(),
            none_view,
            detail_enabled: true,
            ahead: ModelMips::default(),
            stats: TextureStats::default(),
            white_stats: TextureStats::default(),
            zero_uvs: zero_buffer(device, 1),
            zero_uv_vertices: 1,
        };
        let white = materials.material_for(device, queue, Some(&BaseTexture::white()), None);
        debug_assert_eq!(white, 0);
        materials.white_stats = materials.stats;
        materials
    }

    /// Drop every texture but the white texel (a new model set replaces the
    /// old one, so its textures, bind groups and CPU copies go): the stats
    /// then describe the set loaded after this.
    pub fn reset(&mut self) {
        self.groups.truncate(1);
        let white = BaseTexture::white();
        self.cache.retain(|key, _| *key == white.key());
        for list in self.cache.values_mut() {
            list.retain(|(_, _, at)| *at == 0);
        }
        self.stats = self.white_stats;
    }

    /// Whether the detail images of the next meshes are uploaded (`SurfaceLook::enabled`); off, a
    /// mesh's detail image is dropped and it binds the stand-in. Call before the models load.
    pub fn set_detail_enabled(&mut self, enabled: bool) {
        self.detail_enabled = enabled;
    }

    /// The material index of `texture` (`None` = white) with its `detail` image, uploading it the
    /// first time its content is seen.
    pub fn material_for(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture: Option<&Arc<BaseTexture>>,
        detail: Option<&Arc<DetailTexture>>,
    ) -> usize {
        let Some(texture) = texture else {
            return 0;
        };
        let detail = detail.filter(|_| self.detail_enabled);
        let same = self.cache.entry(texture.key()).or_default();
        // The texels are compared too: equal keys with other content are a new upload.
        if let Some((_, _, at)) = same
            .iter()
            .find(|(t, d, _)| **t == **texture && d.as_ref() == detail)
        {
            self.stats.cache_hits += 1;
            return *at;
        }
        let uploaded = detail.map(|d| upload_detail(device, queue, d));
        let view = uploaded.as_ref().map_or(&self.none_view, |(v, _)| v);
        let chain = self.ahead.take(texture);
        let chain = chain.unwrap_or_else(|| texture.mip_chain());
        let (group, levels) = upload(device, queue, &self.layout, &self.sampler, &chain, view);
        let at = self.groups.len();
        self.groups.push(group);
        same.push((texture.clone(), detail.cloned(), at));
        self.stats.textures += 1;
        self.stats.uploads += 1;
        self.stats.bytes += texture.gpu_bytes();
        self.stats.detail_bytes += detail.map_or(0, |d| d.gpu_bytes());
        self.stats.last_mip_levels = levels;
        at
    }

    /// Make the zero-UV buffer long enough for `vertices`.
    pub fn reserve_zero_uvs(&mut self, device: &wgpu::Device, vertices: usize) {
        if vertices > self.zero_uv_vertices {
            self.zero_uvs = zero_buffer(device, vertices);
            self.zero_uv_vertices = vertices;
        }
    }

    pub fn stats(&self) -> TextureStats {
        self.stats
    }
}

/// The mip chains of the base textures of a model set, made ahead on any thread (WP11.11v): the ones of the game take a
/// second. A texture that is not among them gets its chain when it is uploaded.
#[derive(Default)]
pub struct ModelMips(Vec<(Arc<BaseTexture>, Vec<MipLevel>)>);

impl ModelMips {
    /// The chain of every texture of `meshes`, once each.
    pub fn of(meshes: &[Arc<crate::mesh::MeshData>]) -> Self {
        let _lap = crate::gpu::Lap::new("mips of the models");
        let mut mips = Self::default();
        for texture in meshes.iter().filter_map(|m| m.texture.as_ref()) {
            if mips.find(texture).is_none() {
                mips.0.push((texture.clone(), texture.mip_chain()));
            }
        }
        mips
    }

    fn find(&self, texture: &Arc<BaseTexture>) -> Option<usize> {
        self.0.iter().position(|(t, _)| t == texture)
    }

    fn take(&mut self, texture: &Arc<BaseTexture>) -> Option<Vec<MipLevel>> {
        self.find(texture).map(|at| self.0.swap_remove(at).1)
    }
}

/// Anisotropy of the base-colour sampler. wgpu-core itself sets it to 1 on a
/// device without `DownlevelFlags::ANISOTROPIC_FILTERING`, so no check here
/// (the terrain sampler, `terrain_gpu.rs`, relies on the same and keeps its 8:
/// it was tuned for the terrain in its own WP; models are seen as steeply).
pub const BASE_COLOR_ANISOTROPY: u16 = 16;

/// The base-colour sampler: glTF's default repeat wrap, trilinear, anisotropic.
/// The glTF file's own sampler (wrap, filter) is not read (docs/conventions.md §12).
pub fn base_color_sampler() -> wgpu::SamplerDescriptor<'static> {
    wgpu::SamplerDescriptor {
        label: Some("base colour sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: BASE_COLOR_ANISOTROPY,
        ..Default::default()
    }
}

fn zero_buffer(device: &wgpu::Device, vertices: usize) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("zero uvs"),
        contents: &vec![0u8; vertices.max(1) * 8],
        usage: wgpu::BufferUsages::VERTEX,
    })
}

/// Create the texture with its full mip chain (built on the CPU in linear
/// light, [`BaseTexture::mip_chain`], level 0 first) and its bind group.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    chain: &[MipLevel],
    detail: &wgpu::TextureView,
) -> (wgpu::BindGroup, u32) {
    let gpu = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("base colour"),
        size: wgpu::Extent3d {
            width: chain[0].width,
            height: chain[0].height,
            depth_or_array_layers: 1,
        },
        mip_level_count: chain.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: BASE_COLOR_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, mip) in chain.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &gpu,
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
    let view = gpu.create_view(&wgpu::TextureViewDescriptor::default());
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("material bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(detail),
            },
        ],
    });
    (group, chain.len() as u32)
}

/// Create the detail texture with its full mip chain ([`DetailTexture::mip_chain`], Toksvig).
fn upload_detail(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    detail: &DetailTexture,
) -> (wgpu::TextureView, u32) {
    let chain = detail.mip_chain();
    let gpu = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("detail"),
        size: wgpu::Extent3d {
            width: detail.width(),
            height: detail.height(),
            depth_or_array_layers: 1,
        },
        mip_level_count: chain.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DETAIL_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, mip) in chain.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &gpu,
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
    (
        gpu.create_view(&wgpu::TextureViewDescriptor::default()),
        chain.len() as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each image once, its own chain, given out once.
    #[test]
    fn the_chains_made_ahead_are_those_of_the_textures() {
        let image = |v: u8| Arc::new(BaseTexture::from_rgba(4, 2, vec![v; 32]).unwrap());
        let mesh = |texture: Option<Arc<BaseTexture>>| {
            Arc::new(crate::mesh::MeshData {
                texture,
                ..Default::default()
            })
        };
        let (a, b) = (image(10), image(200));
        let meshes = [
            mesh(Some(a.clone())),
            mesh(None),
            mesh(Some(b.clone())),
            mesh(Some(a.clone())),
        ];
        let mut mips = ModelMips::of(&meshes);
        assert_eq!(mips.0.len(), 2);
        assert_eq!(mips.take(&b), Some(b.mip_chain()));
        assert_eq!(mips.take(&a), Some(a.mip_chain()));
        assert_eq!(mips.take(&a), None);
    }

    #[test]
    fn the_sampler_repeats_filters_trilinearly_and_anisotropically() {
        let d = base_color_sampler();
        assert_eq!(d.anisotropy_clamp, 16);
        assert_eq!(
            (d.address_mode_u, d.address_mode_v),
            (wgpu::AddressMode::Repeat, wgpu::AddressMode::Repeat)
        );
        assert_eq!(
            (d.mag_filter, d.min_filter, d.mipmap_filter),
            (
                wgpu::FilterMode::Linear,
                wgpu::FilterMode::Linear,
                wgpu::MipmapFilterMode::Linear
            )
        );
    }
}
