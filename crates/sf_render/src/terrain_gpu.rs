//! Terrain on the GPU (WP1.7, WP1.8): one vertex buffer and one index buffer
//! for all chunks and levels, the material texture array, the per-cell
//! material index texture and the terrain pipeline. Used by
//! `Renderer::set_terrain`; the CPU side is [`crate::terrain`], the level
//! selection [`crate::lod`].

use wgpu::util::DeviceExt;

use crate::lod::{LodPlanner, TerrainConfig};
use crate::terrain::{self, MeshOptions, TEXTURE_SIZE, TILE_METERS, TerrainVertex};
use crate::terrain_look::{TerrainLooks, terrain_surface};

/// The terrain shader, embedded at build time (no hot-reload yet).
pub const EMBEDDED_TERRAIN_SHADER: &str = include_str!("../../../assets/shaders/terrain.wgsl");

pub(crate) const VERTEX_ATTRS: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Uint32];

/// Mirrors `TerrainParams` in `terrain.wgsl` (since WP11.10-0 two vec4 arrays at the end, 16-aligned; before that 96 bytes, no vector members, so
/// the WGSL layout is plain 4-byte packing plus the 8-byte `index_size`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct TerrainParams {
    /// Size of the cell index texture in texels.
    index_size: [i32; 2],
    tile_meters: f32,
    /// Debug flags, bit 0: tint chunks by their level of detail.
    flags: u32,
    /// Opacity of the gameplay cell grid; 0 = off.
    grid_alpha: f32,
    /// Metres between the grid lines: one gameplay cell (B12).
    cell_meters: f32,
    /// Metres per index texel (4 with terrain types, 1 without).
    index_meters: f32,
    /// Half the width of the blend ramp in texels.
    ramp: f32,
    /// Wobble of the borders in texels.
    wobble: f32,
    shore_amount: f32,
    shore_color: [f32; 3],
    _pad: f32,
    /// Fog of war (WP8.3): 0 = off (a world without vision rules; the shader then does exactly what it
    /// did before), 1 = the fog texture is read.
    fog_on: u32,
    /// How far fog pulls the terrain towards `fog_tint`.
    fog_dim: f32,
    /// The size of the fog texture in cells.
    fog_size: [f32; 2],
    /// Linear colours of the fog tint and of shroud.
    fog_tint: [f32; 3],
    shroud: [f32; 3],
    /// Photo tiles (WP11.10-0): 0 = off (the shader then does exactly what it did before), 1 = the
    /// layers named in `photo_layer` are drawn from the photo array.
    photo_on: u32,
    /// The repeat fix of `terrain_photo.ron`: step 1 (frequency factor and amount), step 2 (lattice
    /// points per metre and amount).
    far_scale: f32,
    far_amount: f32,
    vary_freq: f32,
    vary_amount: f32,
    /// Step 3: lattice points per metre of the patch noise; 0 = off.
    patch_freq: f32,
    _pad2: [f32; 2],
    /// Per terrain layer (four to a vector): the layer of the photo array, or -1 for the generated look.
    photo_layer: [[i32; 4]; 4],
    /// Per terrain layer: 1 / world size of one repeat of its photo tile in metres.
    photo_inv_tile: [[f32; 4]; 4],
}

/// What the terrain shader needs besides the fog texture (WP8.3): the look of `fog_look.ron` as linear
/// light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogShading {
    /// How far fog pulls the terrain towards the tint, `0..=1`.
    pub dim: f32,
    /// The fog tint, linear.
    pub tint: [f32; 3],
    /// The shroud colour, linear.
    pub shroud: [f32; 3],
}

/// `flags` bit: tint chunks by their level of detail.
const FLAG_LOD_TINT: u32 = 1;

/// Everything `Renderer::set_terrain` creates.
pub struct TerrainGpu {
    pub pipeline: wgpu::RenderPipeline,
    /// Kept so the pipeline can be made again for another sample count.
    pipeline_layout: wgpu::PipelineLayout,
    /// The layout of `bind_group` (group 1 of the terrain pipeline), which the decal pipeline (WP11.11e)
    /// shares for the fog texture and parameters.
    pub(crate) layout: wgpu::BindGroupLayout,
    pub bind_group: wgpu::BindGroup,
    /// All chunks at all levels (see [`terrain::PackedTerrain`]).
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    /// The `TerrainParams` uniform, rewritten by [`TerrainGpu::write_debug_view`].
    params: wgpu::Buffer,
    /// The params without the debug view (what the map decided).
    base_params: TerrainParams,
    pub config: TerrainConfig,
    pub planner: LodPlanner,
    /// Debug: fixed level per chunk instead of the automatic selection.
    pub level_override: Option<Vec<u8>>,
    /// The cell index texture and its CPU copy (two bytes per texel), kept so that single
    /// cells can be rewritten (the fill level of ore, WP7.1).
    cell_texture: wgpu::Texture,
    index: Vec<u8>,
    index_width: u32,
    resource: Option<crate::terrain_look::ResourceLayers>,
    /// The fog texture (WP8.3), one `Rg8` texel per gameplay cell, and whether the shader reads it.
    fog_texture: wgpu::Texture,
    fog_size: (u32, u32),
    fog: Option<FogShading>,
    /// The debug view last written, so a fog change rewrites the uniform with it.
    current_flags: crate::renderer::DebugView,
}

impl TerrainGpu {
    /// Make the pipeline again for a scene pass with `samples` samples a pixel.
    pub fn set_samples(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        samples: u32,
    ) {
        self.pipeline =
            build_pipeline(device, &self.pipeline_layout, format, depth_format, samples);
    }

    /// Shows `texels` (`2 * width * height` bytes, red explored, green visible; see [`crate::fog`]) as
    /// the fog of war with `shading`. Cheap enough to call when the picture of what is seen changed. A
    /// size other than the terrain's is refused (returns false) and leaves the fog as it was.
    pub fn set_fog(
        &mut self,
        queue: &wgpu::Queue,
        size: (u32, u32),
        texels: &[u8],
        shading: FogShading,
    ) -> bool {
        if size != self.fog_size || texels.len() != (size.0 * size.1 * 2) as usize {
            return false;
        }
        queue.write_texture(
            self.fog_texture.as_image_copy(),
            texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.0 * 2),
                rows_per_image: Some(size.1),
            },
            wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
        );
        if self.fog != Some(shading) {
            self.fog = Some(shading);
            self.write_params(queue, self.current_flags);
        }
        true
    }

    /// Turns the fog off: the terrain is drawn as it was before WP8.3.
    pub fn clear_fog(&mut self, queue: &wgpu::Queue) {
        if self.fog.take().is_some() {
            self.write_params(queue, self.current_flags);
        }
    }

    /// The fog texture's size in cells.
    pub fn fog_size(&self) -> (u32, u32) {
        self.fog_size
    }

    /// Whether the shader reads the fog texture.
    pub fn fog_on(&self) -> bool {
        self.fog.is_some()
    }

    fn write_params(&self, queue: &wgpu::Queue, view: crate::renderer::DebugView) {
        let mut params = TerrainParams {
            flags: if view.lod_tint { FLAG_LOD_TINT } else { 0 },
            grid_alpha: view.grid_alpha.clamp(0.0, 1.0),
            ..self.base_params
        };
        if let Some(f) = self.fog {
            params.fog_on = 1;
            params.fog_dim = f.dim;
            params.fog_tint = f.tint;
            params.shroud = f.shroud;
        }
        params.fog_size = [self.fog_size.0 as f32, self.fog_size.1 as f32];
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
    }

    /// Show the fill of resource cells (WP7.1): each `(x, y, level)` makes cell `(x, y)` use the
    /// texture of fill level `level` of the resource type. Only the rows that changed are
    /// uploaded, in one write. A change that leaves the cell as it was uploads nothing.
    /// Returns the number of rows uploaded; zero without resource looks.
    pub fn set_resource_levels(&mut self, queue: &wgpu::Queue, cells: &[(u32, u32, u8)]) -> u32 {
        let Some(res) = self.resource else {
            return 0;
        };
        let width = self.index_width as usize;
        let (mut first, mut last) = (u32::MAX, 0_u32);
        for &(x, y, level) in cells {
            let at = (y as usize * width + x as usize) * 2;
            if at + 1 >= self.index.len() || x >= self.index_width {
                continue;
            }
            let Some(texel) = res.texel(level) else {
                continue;
            };
            if self.index[at..at + 2] != texel {
                self.index[at..at + 2].copy_from_slice(&texel);
                first = first.min(y);
                last = last.max(y);
            }
        }
        if first == u32::MAX {
            return 0;
        }
        let rows = last - first + 1;
        let row_bytes = width * 2;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.cell_texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: first,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &self.index[first as usize * row_bytes..(last as usize + 1) * row_bytes],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row_bytes as u32),
                rows_per_image: Some(rows),
            },
            wgpu::Extent3d {
                width: self.index_width,
                height: rows,
                depth_or_array_layers: 1,
            },
        );
        rows
    }

    /// The layer and style bits the index holds for cell `(x, y)` (for tests).
    pub fn cell_texel(&self, x: u32, y: u32) -> Option<[u8; 2]> {
        let at = (y as usize * self.index_width as usize + x as usize) * 2;
        (x < self.index_width)
            .then(|| self.index.get(at..at + 2).map(|t| [t[0], t[1]]))
            .flatten()
    }

    /// Update the debug visualisation flags in the terrain uniform.
    pub fn write_debug_view(&mut self, queue: &wgpu::Queue, view: crate::renderer::DebugView) {
        self.current_flags = view;
        self.write_params(queue, view);
    }
}

/// What a terrain is built from: the map, the table of terrain types its layer
/// uses and the looks of those types.
pub struct TerrainSource<'a> {
    pub map: &'a sf_data::map::Map,
    pub types: &'a sf_data::terrain::TerrainTypes,
    pub looks: &'a TerrainLooks,
    /// Photo tiles for some types (WP11.10-0), or none.
    pub photo: Option<&'a crate::terrain_photo::PhotoSet>,
}

/// Which photo layer each terrain layer uses (`-1` = the generated look), 1 / the tile size of each, and
/// whether any layer uses one at all (`photo_on`). Only a map with a terrain layer maps types to tiles
/// (without one the layers are the map's materials). With no set, an empty set or no such map the result
/// is all `-1` and off: the shader then takes the path it had before WP11.10-0. With fill levels
/// known, a set whose level tiles do not match them (`check_levels`) is likewise not used.
fn photo_mapping(
    photo: Option<&crate::terrain_photo::PhotoSet>,
    has_terrain_layer: bool,
    types: &sf_data::terrain::TerrainTypes,
    resource: Option<&crate::terrain_look::ResourceLayers>,
) -> ([[i32; 4]; 4], [[f32; 4]; 4], bool) {
    let mut layer = [[-1_i32; 4]; 4];
    let mut inv_tile = [[0.0_f32; 4]; 4];
    // The levelled tiles are checked against the resource type here, where it is known
    // (`terrain_photo::check_levels`); a set that fails is not used at all (logged).
    let res_name = resource.and_then(|r| Some((types.get(r.type_id)?.name.as_str(), r.levels)));
    let photo = photo.filter(|p| match (resource, p.check_levels(res_name)) {
        (None, _) | (_, Ok(())) => true,
        (Some(_), Err(e)) => {
            eprintln!("sf_render terrain: photo tiles not used: {e}");
            false
        }
    });
    if let (Some(p), true) = (photo, has_terrain_layer) {
        let mut put = |i: usize, k: usize| {
            if i < crate::terrain_photo::MAX_LAYERS {
                layer[i / 4][i % 4] = k as i32;
                inv_tile[i / 4][i % 4] = 1.0 / p.tiles[k].tile_m;
            }
        };
        for (i, t) in types.iter().enumerate() {
            if let Some(k) = p.plain_tile_of(&t.name) {
                put(i, k);
            }
        }
        // The fill levels of the resource type are the layers after the types' (terrain_look).
        if let Some((r, t)) = resource.and_then(|r| Some((r, types.get(r.type_id)?))) {
            for n in 0..r.levels {
                if let Some(k) = p.tile_of_level(&t.name, Some(n)) {
                    put(usize::from(r.first_layer) + usize::from(n), k);
                }
            }
        }
    }
    let on = layer.iter().flatten().any(|&l| l >= 0);
    (layer, inv_tile, on)
}

/// The terrain pipeline for a scene pass with `samples` samples a pixel (see `Renderer::set_msaa`).
fn build_pipeline(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("terrain.wgsl"),
        source: wgpu::ShaderSource::Wgsl(EMBEDDED_TERRAIN_SHADER.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("terrain pipeline"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<TerrainVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &VERTEX_ATTRS,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            // Back faces are culled: the surface faces up and the skirts face
            // outward. A skirt that covers a gap is the higher chunk's, seen
            // from the lower side, which is its front (tested by rendering the
            // seams from both sides).
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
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
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                crate::haze_mask::untouched_target(),
            ],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[allow(clippy::too_many_arguments)] // the formats and the sample count of the scene pass travel together
pub fn build(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    globals_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
    source: &TerrainSource<'_>,
    config: &TerrainConfig,
) -> TerrainGpu {
    let TerrainSource {
        map,
        types,
        looks,
        photo,
    } = *source;
    // Chunk meshes of all levels in one vertex and one index buffer.
    let mesh = terrain::build_mesh_with(
        map,
        MeshOptions {
            skirts: config.seams,
        },
    );
    let packed = terrain::pack(&mesh);
    let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("terrain vertices"),
        contents: bytemuck::cast_slice(&packed.vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("terrain indices"),
        contents: bytemuck::cast_slice(&packed.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    let planner = LodPlanner::new(&mesh, packed.ranges);

    // Material texture array with a full mip chain: one layer per terrain
    // type (WP2.2), or per map material without a terrain layer.
    let surface = terrain_surface(map, types, looks);
    let layers = surface.layers.len() as u32;
    let mip_levels = TEXTURE_SIZE.ilog2() + 1;
    let array = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("terrain materials"),
        size: wgpu::Extent3d {
            width: TEXTURE_SIZE,
            height: TEXTURE_SIZE,
            depth_or_array_layers: layers,
        },
        mip_level_count: mip_levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, level0) in surface.layers.iter().enumerate() {
        let levels = terrain::mip_chain(level0.clone(), TEXTURE_SIZE);
        for (level, texels) in levels.iter().enumerate() {
            let size = (TEXTURE_SIZE >> level).max(1);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &array,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                texels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size * 4),
                    rows_per_image: Some(size),
                },
                wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
    let array_view = array.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("terrain material sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: 8,
        ..Default::default()
    });

    // The photo tile array (WP11.10-0): one layer per tile, full mips; a 1 x 1 dummy when there are none,
    // so that the bind group has the same shape either way. Only a map with a terrain layer maps types
    // to tiles (without one the layers are the map's materials).
    let photo = photo.filter(|p| !p.tiles.is_empty());
    let photo_side = photo.map_or(1, |p| p.side);
    let photo_layers = photo.map_or(1, |p| p.tiles.len() as u32);
    let photo_array = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("terrain photo tiles"),
        size: wgpu::Extent3d {
            width: photo_side,
            height: photo_side,
            depth_or_array_layers: photo_layers,
        },
        mip_level_count: photo_side.ilog2() + 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    if let Some(p) = photo {
        for (layer, tile) in p.tiles.iter().enumerate() {
            for (i, l) in tile.texture.mip_chain().iter().enumerate() {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &photo_array,
                        mip_level: i as u32,
                        origin: wgpu::Origin3d {
                            x: 0,
                            y: 0,
                            z: layer as u32,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &l.rgba,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(l.width * 4),
                        rows_per_image: Some(l.height),
                    },
                    wgpu::Extent3d {
                        width: l.width,
                        height: l.height,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
    }
    let (photo_layer, photo_inv_tile, photo_on) = photo_mapping(
        photo,
        map.terrain().is_some(),
        types,
        surface.resource.as_ref(),
    );
    let photo_view = photo_array.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let repeat = photo.map(|p| p.repeat);

    // Layer and style per cell: one texel per gameplay cell (per 1 m sample
    // without a terrain layer).
    let cell_extent = wgpu::Extent3d {
        width: surface.size.0,
        height: surface.size.1,
        depth_or_array_layers: 1,
    };
    let cell_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("terrain cell index"),
        size: cell_extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        cell_texture.as_image_copy(),
        &surface.index,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(surface.size.0 * 2),
            rows_per_image: Some(surface.size.1),
        },
        cell_extent,
    );
    let cell_view = cell_texture.create_view(&wgpu::TextureViewDescriptor::default());

    // The fog texture (WP8.3): one Rg8 texel per gameplay cell; wgpu zero-fills it, so it starts all
    // shroud until `set_fog` writes; the shader does not read it while `fog_on` is 0.
    let fog_size = map.size_in_cells();
    let fog_extent = wgpu::Extent3d {
        width: fog_size.0.max(1),
        height: fog_size.1.max(1),
        depth_or_array_layers: 1,
    };
    let fog_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("terrain fog"),
        size: fog_extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let fog_view = fog_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let fog_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("terrain fog sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });

    let base_params = TerrainParams {
        index_size: [surface.size.0 as i32, surface.size.1 as i32],
        tile_meters: TILE_METERS,
        flags: 0,
        grid_alpha: 0.0,
        cell_meters: sf_math::render_bridge::METRES_PER_CELL,
        index_meters: surface.index_meters,
        ramp: surface.ramp,
        wobble: surface.wobble,
        shore_amount: surface.shore_amount,
        shore_color: surface.shore,
        _pad: 0.0,
        fog_on: 0,
        fog_dim: 0.0,
        fog_size: [0.0, 0.0],
        fog_tint: [0.0; 3],
        shroud: [0.0; 3],
        photo_on: u32::from(photo_on),
        far_scale: repeat.map_or(1.0, |r| r.far_scale),
        far_amount: repeat.map_or(0.0, |r| r.far_amount),
        vary_freq: repeat.map_or(0.0, |r| 1.0 / r.vary_cell_m),
        vary_amount: repeat.map_or(0.0, |r| r.vary_amount),
        patch_freq: repeat.map_or(0.0, |r| {
            if r.patch_cell_m > 0.0 {
                1.0 / r.patch_cell_m
            } else {
                0.0
            }
        }),
        _pad2: [0.0; 2],
        photo_layer,
        photo_inv_tile,
    };
    let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("terrain params"),
        contents: bytemuck::bytes_of(&base_params),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("terrain layout"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(
                2,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Uint,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                3,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            entry(
                4,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                5,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(
                6,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
            ),
        ],
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("terrain bind group"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&array_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&cell_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&fog_view),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(&fog_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(&photo_view),
            },
        ],
    });

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("terrain pipeline layout"),
        bind_group_layouts: &[Some(globals_layout), Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = build_pipeline(device, &pipeline_layout, format, depth_format, samples);
    TerrainGpu {
        pipeline,
        pipeline_layout,
        layout,
        bind_group,
        vertices,
        indices,
        params,
        base_params,
        config: *config,
        planner,
        level_override: None,
        cell_texture,
        index: surface.index.clone(),
        index_width: surface.size.0,
        resource: surface.resource,
        fog_texture,
        fog_size: (fog_extent.width, fog_extent.height),
        fog: None,
        current_flags: crate::renderer::DebugView::default(),
    }
}

#[cfg(test)]
mod photo_tests {
    use super::*;

    fn shipped_set() -> crate::terrain_photo::PhotoSet {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        crate::terrain_photo::PhotoSet::load(&root).unwrap()
    }

    /// The committed guard of "switch off draws what it drew before": no set, or a map without a terrain
    /// layer, gives `photo_on = 0` and no layer mapped, so the shader's first test fails and it samples
    /// the generated array exactly as before. (That the picture is then bit-identical was measured once
    /// on the DX12 adapter against `origin/main`; for the picture itself, the existing golden screenshot
    /// tests, which CI runs on the software adapter with the switch off, show the off path within their
    /// tolerance (measured max channel 0).)
    #[test]
    fn without_a_set_or_a_terrain_layer_nothing_is_mapped_and_photo_is_off() {
        let types = sf_data::terrain::TerrainTypes::embedded();
        let none = ([[-1; 4]; 4], [[0.0; 4]; 4], false);
        assert_eq!(photo_mapping(None, true, &types, None), none);
        let set = shipped_set();
        assert_eq!(photo_mapping(Some(&set), false, &types, None), none);
    }

    fn shipped_resource() -> crate::terrain_look::ResourceLayers {
        let types = sf_data::terrain::TerrainTypes::embedded();
        let looks = crate::terrain_look::TerrainLooks::embedded();
        let map = sf_data::map::generate::generate_cells(64, 64, 1);
        terrain_surface(&map, &types, &looks).resource.unwrap()
    }

    /// With the set (config order: grass 0, road 1, rock 2, bridge 3, ore levels 4 to 7), the types
    /// (grass 0, road 1, water 2, rock 3, ore 4, bridge 5) and the four ore fill levels (layers 6 to 9)
    /// map to tiles; water stays -1 (generated). The plain ore layer 4 takes the tile of the full level (7).
    #[test]
    fn the_shipped_set_maps_every_type_but_water_and_the_four_ore_levels() {
        let types = sf_data::terrain::TerrainTypes::embedded();
        let set = shipped_set();
        let res = shipped_resource();
        assert_eq!((res.first_layer, res.levels), (6, 4));
        let (layer, inv, on) = photo_mapping(Some(&set), true, &types, Some(&res));
        assert!(on);
        assert_eq!(
            layer,
            [[0, 1, -1, 2], [7, 3, 4, 5], [6, 7, -1, -1], [-1; 4]]
        );
        assert_eq!(inv[0], [0.125, 0.125, 0.0, 0.125]);
        assert_eq!(inv[1], [0.125; 4]);
        assert_eq!(inv[2], [0.125, 0.125, 0.0, 0.0]);
        // Without the fill levels (a map drawn without ore state) the ore type still has its tile.
        let (plain, _, _) = photo_mapping(Some(&set), true, &types, None);
        assert_eq!(plain[1][0], 7);
        assert_eq!(plain[1][2], -1, "layer 6 is then not an ore level");
    }

    /// The uniform the shader reads: two vec4 arrays after 128 bytes of scalars (16-aligned). Both
    /// sides are pinned: the Rust offsets, and the last two members of the WGSL struct.
    #[test]
    fn the_params_struct_has_the_layout_of_the_shader() {
        assert_eq!(std::mem::size_of::<TerrainParams>(), 128 + 64 + 64);
        assert_eq!(std::mem::offset_of!(TerrainParams, photo_layer), 128);
        assert_eq!(std::mem::offset_of!(TerrainParams, photo_inv_tile), 192);
        let wgsl = include_str!("../../../assets/shaders/terrain.wgsl");
        let start = wgsl.find("struct TerrainParams").unwrap();
        let body = &wgsl[start..start + wgsl[start..].find("};").unwrap()];
        let members: Vec<&str> = body
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//") && l.contains(':'))
            .collect();
        let n = members.len();
        assert_eq!(members[n - 2], "photo_layer: array<vec4<i32>, 4>,");
        assert_eq!(members[n - 1], "photo_inv_tile: array<vec4<f32>, 4>,");
    }
}
