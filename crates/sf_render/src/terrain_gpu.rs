//! Terrain on the GPU (WP1.7, WP1.8): one vertex buffer and one index buffer
//! for all chunks and levels, the material texture array, the per-cell
//! material index texture and the terrain pipeline. Used by
//! `Renderer::set_terrain`; the CPU side is [`crate::terrain`], the level
//! selection [`crate::lod`].

use wgpu::util::DeviceExt;

use crate::lod::{LodPlanner, TerrainConfig};
use crate::terrain::{self, MeshOptions, TEXTURE_SIZE, TILE_METERS, TerrainVertex};
use crate::terrain_look::{GroundLay, TerrainLooks, terrain_surface};
use crate::terrain_splat::GROUNDS;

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
    /// From how far out moving water hides the bed, 0 = nowhere ([`TerrainGpu::lies_under_moving_water`]).
    bed_hidden: f32,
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
    /// The grounds over the grass family (ore, road, rock): 0 = off (each is then drawn as any other type), 1 = on;
    /// how much lighter the dry road is drawn.
    ground_on: u32,
    lane_lift: f32,
    /// Per terrain layer (four to a vector): the layer of the photo array, or -1 for the generated look.
    photo_layer: [[i32; 4]; 4],
    /// Per terrain layer: 1 / world size of one repeat of its photo tile in metres.
    photo_inv_tile: [[f32; 4]; 4],
    /// Terrain splat (WP11.11j1): 0 = off (exact pre-j1 path), 1 = active. Offset 256.
    splat_on: u32,
    /// Bitmask over terrain-array layer indices belonging to `splat.family`.
    splat_family_mask: u32,
    /// `1.0 / splat.tile_m`.
    splat_inv_tile: f32,
    /// Mishkinis height-blend sharpness window.
    splat_height_sharpness: f32,
    /// Weight mask and wear map dimensions in metres (texels).
    splat_mask_w: f32,
    splat_mask_h: f32,
    splat_normal_strength: f32,
    splat_specular: f32,
    splat_ambient_specular: f32,
    splat_min_roughness: f32,
    splat_specular_aa: f32,
    splat_wear_mud_start: f32,
    splat_detail_from_m: f32,
    splat_detail_until_m: f32,
    splat_far_scale: f32,
    splat_far_amount: f32,
    /// The share of ore, road or rock in a pixel from which nothing of the fields is left.
    splat_field_end: f32,
    splat_vary_amount: f32,
    /// How much mud lies along the sides of a road, and the strength of the streaks along its lanes.
    lane_mud_amount: f32,
    lane_streak: f32,
    /// Per splat sublayer: linear `far_mean` in `.xyz` and `height_mean / 255.0` in `.w`. Offset 336.
    splat_far_mean: [[f32; 4]; 5],
    /// Per terrain layer, offset 416: -1 = no ground of its own, else twice its number (0 ore, 1 road, 2 rock) plus how
    /// full of stones it is drawn.
    ground_fill: [[f32; 4]; 4],
    /// The numbers of the grounds, offset 480: see [`lay_numbers`].
    grounds: [[[f32; 4]; 6]; GROUNDS],
    /// The fields of the splat, offset 768: colour factor of the cool end (w: the wear at which ground is mud) and
    /// of the warm end (w: the share of a puddle's shine that water on a road has) ...
    splat_cool: [f32; 4],
    splat_warm: [f32; 4],
    /// ... and the ragged border of its layers: lattice points per metre, coarse and fine, and how far it moves; w: how
    /// much of the water on a road its stones keep off.
    splat_fray: [f32; 4],
    /// What mud leaves of the light it reflects.
    splat_mud_sheen: [f32; 4],
    /// The wheel bands of a road: half the gauge, half the width, the rim and its slope; colour and roughness factor of
    /// a band; colour factor and half the width of the damp middle.
    lane_band: [f32; 4],
    lane_worn: [f32; 4],
    lane_damp: [f32; 4],
    /// Puddles on trodden ground, offset 880 (see [`puddle_numbers`]).
    wet: [[f32; 4]; 4],
    /// The soaked and muddy places of a road, offset 944 (see [`lane_wet_numbers`]).
    lane_wet: [[f32; 4]; 4],
    /// The seams of rock, offset 1008 (see [`seam_numbers`]).
    seams: [[f32; 4]; 3],
    /// The deck of a bridge, offset 1056 (see [`deck_numbers`]).
    deck: [[f32; 4]; 6],
    /// The two sides of a shore, offset 1152 (see [`shore_numbers`]).
    shore: [[f32; 4]; 4],
    /// The ruts of vehicles in the open ground, offset 1216 (see [`rut_numbers`]).
    ruts: [[f32; 4]; 2],
    /// The mud before the ends of a bridge, offset 1248 (see [`mud_numbers`]).
    mud: [[f32; 4]; 2],
    /// The one line of the shore under moving water, offset 1280: whether there is one, its fine tear, the width of the mud and its tear.
    shore_line: [f32; 4],
    /// Offset 1296: how much further out than `bed_hidden` the bed is left out for every metre the look goes aside while it goes a metre down,
    /// and that ratio where there is no eye ([`crate::water::BedCut`]).
    bed_view: [f32; 4],
    /// Standing water in a ditch, offset 1312 (see [`standing_numbers`]).
    standing: [[f32; 4]; 3],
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
    /// The map has a shore or a bridge, so some chunks need the code for them ([`waterside`]).
    pub has_waterside: bool,
    /// The layout of `bind_group` (group 1 of the terrain pipeline), which the decal pipeline (WP11.11e)
    /// shares for the fog texture and parameters.
    pub(crate) layout: wgpu::BindGroupLayout,
    pub bind_group: wgpu::BindGroup,
    /// All chunks at all levels (see [`terrain::PackedTerrain`]).
    pub vertices: wgpu::Buffer,
    /// The surface of the water where it lies lower than the land (WP11.19c): its vertices and its indices
    /// ([`LodPlanner::water_draws_of`]).
    pub water_mesh: Option<[wgpu::Buffer; 2]>,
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
    /// Per-metre runtime wear map (WP11.11j1, WP11.11j3); 1x1 dummy when splatting is off.
    wear_map: crate::wear::WearMap,
    /// The weight mask the splat was built from; `None` while splatting is off. The tufts are scattered
    /// from it (WP11.11j2).
    pub weights: Option<sf_data::terrain_weights::WeightMask>,
    /// Exact GPU bytes allocated for splat arrays, weight mask mips and wear map (16 B dummies when off).
    splat_bytes: u64,
    /// Where the dry land of each chunk begins, over a bed ([`LodPlanner::dry_from`]).
    dry_from: Option<Vec<Vec<u32>>>,
    /// The debug view last written, so a fog change rewrites the uniform with it.
    current_flags: crate::renderer::DebugView,
}

impl TerrainGpu {
    /// Whether the photo tiles of the dev switch are drawn: the pipelines have the code for them only then.
    pub fn photo_on(&self) -> bool {
        self.base_params.photo_on != 0
    }

    /// Draws every chunk with the code for shores and bridges (`all`), or only those that have one. The picture is the same.
    /// Needs a map with one of them.
    pub fn draw_all_as_waterside(&mut self, all: bool) {
        let own = self.waterside_chunks();
        assert!(own.contains(&true), "no shore or bridge on this map");
        self.planner
            .set_waterside(own.into_iter().map(|w| w || all).collect());
        // The dry land of a chunk at the waterside too.
        self.planner.dry_from = self.dry_from.clone().filter(|_| !all);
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
        let params = self.params_for(view);
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
    }

    fn params_for(&self, view: crate::renderer::DebugView) -> TerrainParams {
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
        // The debug views show the bed.
        if view.shows_the_bed() {
            params.bed_hidden = 0.0;
        }
        params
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

    /// Whether the splat ground is drawn, with its shore and its bridge decks.
    pub fn splat_on(&self) -> bool {
        self.base_params.splat_on != 0
    }

    /// Moving water lies over the bed (WP11.19a). It brings its own foam, so none lies still along the shores; and where it
    /// hides all of its bed from the eye (`cut`), the bed is not worked out.
    pub(crate) fn lies_under_moving_water(
        &mut self,
        queue: &wgpu::Queue,
        cut: crate::water::BedCut,
    ) {
        self.base_params.shore_amount = 0.0;
        self.base_params.bed_hidden = match self.has_waterside {
            true => cut.from_m,
            false => 0.0,
        };
        self.base_params.bed_view = [cut.aside_m, crate::water::ASIDE_PER_M, 0.0, 0.0];
        let chunks = self.waterside_chunks();
        self.planner.set_waterside(chunks);
        self.write_params(queue, self.current_flags);
    }

    /// A check for tests: work out all of the bed, also where the moving water hides it. The picture is the same.
    pub fn work_out_the_hidden_bed(&mut self, queue: &wgpu::Queue) {
        self.base_params.bed_hidden = 0.0;
        self.write_params(queue, self.current_flags);
    }

    /// Whether the bed is left out where the moving water hides it, in every chunk that has water.
    pub fn leaves_out_the_hidden_bed(&self) -> bool {
        let flag = self.params_for(self.current_flags).bed_hidden > 0.0;
        flag && self.planner.waterside() == self.waterside_chunks()
    }

    /// The chunks drawn with the code for shores and bridges: those that have one, and where the bed is hidden those with
    /// nothing but water, because only that code leaves it out.
    fn waterside_chunks(&self) -> Vec<bool> {
        let mut own = waterside(
            &self.index,
            self.index_width,
            self.base_params.index_meters,
            self.base_params.deck[0][0],
        );
        if self.base_params.bed_hidden > 0.0 {
            // A chunk that is not at the waterside is all water or all land: its first cell tells which.
            let side = (terrain::CHUNK_CELLS as f32 / self.base_params.index_meters) as u32;
            let across = self.index_width.div_ceil(side);
            for (id, own) in own.iter_mut().enumerate() {
                let (cx, cz) = (id as u32 % across, id as u32 / across);
                let first = 2 * (cz * side * self.index_width + cx * side) as usize;
                *own |= self.index[first + 1] & crate::terrain_look::STYLE_LIQUID != 0;
            }
        }
        own
    }

    /// Update the debug visualisation flags in the terrain uniform.
    pub fn write_debug_view(&mut self, queue: &wgpu::Queue, view: crate::renderer::DebugView) {
        self.current_flags = view;
        self.write_params(queue, view);
    }

    /// Exact GPU bytes allocated for splat textures, weight mask mips and wear map.
    pub fn splat_bytes(&self) -> u64 {
        self.splat_bytes
    }

    /// Upload a dirty rectangle into the terrain wear map.
    pub fn write_wear_rect(
        &mut self,
        queue: &wgpu::Queue,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        data: &[u8],
    ) {
        self.wear_map.write_rect(queue, x, y, w, h, data);
    }

    /// The same with the ruts of vehicles (see [`crate::wear::WearMap::write_use`]).
    pub fn write_use_rect(
        &mut self,
        queue: &wgpu::Queue,
        rect: [u32; 4],
        wear: &[u8],
        ruts: &[u8],
    ) {
        self.wear_map.write_use(queue, rect, wear, ruts);
    }

    /// Fill the terrain wear map with a uniform byte value (`0..=255`).
    pub fn fill_wear(&mut self, queue: &wgpu::Queue, value: u8) {
        self.wear_map.fill(queue, value);
    }
}

/// What a terrain is built from: the map, the table of terrain types its layer
/// uses and the looks of those types.
pub struct TerrainSource<'a> {
    pub map: &'a sf_data::map::Map,
    pub types: &'a sf_data::terrain::TerrainTypes,
    pub looks: &'a TerrainLooks,
    /// The water that lies lower than the land (WP11.19c), or none.
    pub bed: Option<&'a crate::water_bed::WaterBed>,
    /// The moving water over it and the texture of its map (WP11.19c), or none.
    pub water: Option<(&'a crate::water::WaterLook, &'a wgpu::TextureView)>,
    /// Photo tiles for some types (WP11.10-0), or none.
    pub photo: Option<&'a crate::terrain_photo::PhotoSet>,
    /// Grass-family splat tiles (WP11.11j1), or none.
    pub splat: Option<&'a crate::terrain_splat::SplatSet>,
    /// Optional override for `looks.splat()` (used by GPU tests).
    pub splat_look: Option<&'a crate::terrain_look::SplatLook>,
    /// Optional override for the `ground` of the looks' resource (used by GPU tests).
    pub ore_ground: Option<GroundLay>,
    /// Optional override for j0's generated weight mask (used by GPU tests).
    pub splat_weights: Option<&'a sf_data::terrain_weights::WeightMask>,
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

/// The fill a road and rock are drawn with: over 1, so that nothing of the earth shows inside their edge.
const COVERS_ALL: f32 = 1.15;

/// Which ground each terrain layer is and how full of stones (WP11.11j4a, WP11.18c3), four to a vector as the shader
/// reads it: the layers of the resource type's fill levels as the looks say, its plain layer (a map drawn without ore
/// state) as the full level, the types of the road and the rock covered; every other layer -1.
fn ground_fills(
    ore: Option<(
        &crate::terrain_look::ResourceLooks,
        crate::terrain_look::ResourceLayers,
    )>,
    road: Option<u8>,
    rock: Option<u8>,
) -> [[f32; 4]; 4] {
    let mut fill = [[-1.0_f32; 4]; 4];
    let mut put = |layer: u8, ground: usize, f: f32| {
        if let Some(v) = fill.get_mut(usize::from(layer) / 4) {
            v[usize::from(layer) % 4] = 2.0 * ground as f32 + f;
        }
    };
    if let Some((looks, layers)) = ore {
        let full = looks.levels.last().map(|l| (layers.plain_layer, l.fill));
        let levels = (layers.first_layer..).zip(looks.levels.iter().map(|l| l.fill));
        for (layer, f) in levels.chain(full) {
            put(layer, 0, f);
        }
    }
    for (ground, id) in [(1, road), (2, rock)] {
        if let Some(id) = id {
            put(id, ground, COVERS_ALL);
        }
    }
    fill
}

/// How a ground is laid, as the shader reads it: edge, softness, dust, specular colour, what the distance does, and the
/// noises with the layer of the texture arrays (`grounds` in `terrain.wgsl`).
fn lay_numbers(o: &GroundLay, texels_per_m: f32, layer: usize) -> [[f32; 4]; 6] {
    let [dr, dg, db] = o.dust_tint;
    let [sr, sg, sb] = o.specular;
    let patches = if o.patch_cell_m > 0.0 {
        1.0 / o.patch_cell_m
    } else {
        0.0
    };
    [
        [
            1.0 / o.edge_coarse_m,
            1.0 / o.edge_fine_m,
            o.edge_noise,
            o.edge_from,
        ],
        [o.soft_near, o.soft_far, o.height_pull, 1.0 / o.edge_width],
        [dr, dg, db, o.dust_amount],
        [sr, sg, sb, texels_per_m],
        [
            o.far_blur,
            o.far_relief,
            o.far_from_lod,
            1.0 / (o.far_until_lod - o.far_from_lod),
        ],
        [patches, o.min_roughness, o.vary_amount, layer as f32],
    ]
}

/// `standing_deep`, `standing_silt` and `standing_scum` of `terrain.wgsl`.
fn standing_numbers(w: &crate::terrain_look::StandingWater) -> [[f32; 4]; 3] {
    let [r, g, b] = w.deep;
    let [sr, sg, sb] = w.silt;
    let [cr, cg, cb] = w.scum;
    [
        [r, g, b, w.ripple],
        [sr, sg, sb, w.sheen],
        [cr, cg, cb, w.damp],
    ]
}

/// `wet_where`, `wet_shape`, `wet_look` and `wet_sheen` of `terrain.wgsl`.
fn puddle_numbers(w: &crate::terrain_look::Puddles) -> [[f32; 4]; 4] {
    let [r, g, b] = w.tint;
    let [sr, sg, sb] = w.sheen;
    [
        [1.0 / w.cell_m, w.share, w.wear_from, w.wear_full],
        [w.half_min_m, w.half_max_m, w.width, w.low_pull],
        [r, g, b, w.roughness],
        [sr, sg, sb, w.rim],
    ]
}

/// `lane_wet`, `lane_soak`, `lane_mud` and `lane_rut` of `terrain.wgsl`.
fn lane_wet_numbers(l: &crate::terrain_look::Lanes) -> [[f32; 4]; 4] {
    let [r, g, b] = l.wet_tint;
    let [mr, mg, mb] = l.mud_tint;
    [
        [r, g, b, l.wet_rough],
        [l.soaked_until, l.dry_from, l.water_from, l.water_full],
        [mr, mg, mb, 1.0 / l.mud_m],
        [l.rut_dark, l.rut_until, l.rut_gone, l.rut_rough],
    ]
}

/// The line the rock ends on (`rock_line` of `terrain.wgsl`, [`crate::rock_line`]); one empty texel without rock.
fn rock_line_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layer: Option<&sf_data::terrain::TerrainLayer>,
    rock: Option<(&crate::terrain_look::RockGround, u8)>,
) -> wgpu::TextureView {
    let _lap = crate::gpu::Lap::new("terrain_gpu: rock line");
    let line = layer
        .zip(rock)
        .and_then(|(layer, (look, id))| crate::rock_line::build(layer, id, &look.line));
    let (width, height, share) = line.map_or((1, 1, vec![0]), |l| (l.width, l.height, l.share));
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let desc = wgpu::TextureDescriptor {
        label: Some("terrain rock line"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    };
    let order = wgpu::util::TextureDataOrder::LayerMajor;
    device
        .create_texture_with_data(queue, &desc, order, &share)
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// `seam`, `seam_moss` and `seam_wet` of `terrain.wgsl`.
fn seam_numbers(s: &crate::terrain_look::Seams) -> [[f32; 4]; 3] {
    let [r, g, b] = s.moss_tint;
    [
        [s.half, s.soft, s.gone, s.lift],
        [r, g, b, s.moss_amount],
        [s.roughness, s.moss_reach, s.dark, 1.0 / s.piece_m],
    ]
}

/// `deck_tile`, `deck_beam`, `deck_post`, `deck_worn`, `deck_damp` and `deck_wear` of `terrain.wgsl`: `id` is the terrain layer
/// of the bridge, `layer` that of its tile in the texture arrays.
/// `kit`: the wooden kit stands on its sides (WP11.19c).
fn deck_numbers(
    d: &crate::terrain_look::DeckLook,
    id: u8,
    layer: usize,
    kit: bool,
) -> [[f32; 4]; 6] {
    let [br, bg, bb] = d.beam_tint;
    let [wr, wg, wb] = d.worn_tint;
    let (spill, beam) = if kit {
        (NO_SPILL, d.kit.beam_m)
    } else {
        (d.spill_m, d.beam_m)
    };
    [
        [f32::from(id), layer as f32, spill, d.min_roughness],
        [br, bg, bb, beam],
        [d.post_m, d.post_side_m / 2.0, d.shade, d.shade_m],
        [wr, wg, wb, d.worn_rough],
        [d.damp, d.damp_m, d.lift, d.relief],
        [d.plank_tone, d.foot, d.foot_m, d.dirt],
    ]
}

/// `shore_bank`, `shore_bed`, `shore_foam` and `shore_ramp` of `terrain.wgsl`; all 0 = no shore is drawn. `ramp_m` is half the
/// width of the blend between two cells.
fn shore_numbers(
    bank: Option<crate::terrain_look::Bank>,
    ramp_m: f32,
    low: bool,
    lit_level: f32,
) -> [[f32; 4]; 4] {
    let Some(b) = bank else {
        return [[0.0; 4]; 4];
    };
    let ([r, g, bl], [sr, sg, sb]) = (b.color, b.shallow);
    [
        [r, g, bl, b.amount],
        // Under low water the bed is seen past the edge from the side: mud, not a shine of water.
        [sr, sg, sb, if low { 0.0 } else { b.shallow_amount }],
        [b.foam_share, b.foam_m / 2.0, b.foam_off_m, b.ragged_m],
        [b.roughness, ramp_m, f32::from(u8::from(low)), lit_level],
    ]
}

/// The earth over the ends of the deck ends before it begins: the shader works none out.
const NO_SPILL: f32 = -1.0;

/// `deck_mud` and `deck_foot` of `terrain.wgsl`.
fn mud_numbers(k: &crate::terrain_look::DeckKit) -> [[f32; 4]; 2] {
    let [r, g, b] = k.mud;
    [
        [r, g, b, k.mud_amount],
        [k.mud_m, k.torn_m, k.soft_m, k.rut_dark],
    ]
}

/// `rut_band` and `rut_look` of `terrain.wgsl`.
fn rut_numbers(r: &crate::terrain_look::Ruts) -> [[f32; 4]; 2] {
    [
        [r.gauge_m / 2.0, r.band_m / 2.0, r.rim_m, r.slope],
        [r.dark, r.roughness, r.broken, r.water],
    ]
}

/// No terrain layer is a deck.
const NO_DECK: [[f32; 4]; 6] = [
    [-1.0, 0.0, 0.0, 1.0],
    [0.0; 4],
    [1.0, 0.0, 0.0, 0.0],
    [0.0; 4],
    [0.0; 4],
    [0.0; 4],
];

/// The style bit of a deck cell whose bridge runs along x (`DECK_ALONG_X` in `terrain.wgsl`).
const DECK_ALONG_X: u8 = 4;

/// Which chunks (row by row) need the code for shores and bridges (WP11.18c4): those with a bridge cell, or with both water and
/// land, among their cells and the ring of one cell round them, because a pixel blends the four nearest cells. `index` is the
/// layer and the style of every cell, `width` cells wide, `deck` the layer of the deck.
fn waterside(index: &[u8], width: u32, cell_m: f32, deck: f32) -> Vec<bool> {
    let side = (terrain::CHUNK_CELLS as f32 / cell_m) as i32;
    let width = width as i32;
    let height = index.len() as i32 / 2 / width;
    let chunks = |cells: i32| (cells + side - 1) / side;
    let needs = |cx: i32, cz: i32| {
        let ring = |c: i32, end: i32| (c * side - 1).max(0)..((c + 1) * side + 1).min(end);
        let (mut water, mut land) = (false, false);
        for z in ring(cz, height) {
            for x in ring(cx, width) {
                let at = 2 * (z * width + x) as usize;
                if f32::from(index[at]) == deck {
                    return true;
                }
                let liquid = index[at + 1] & crate::terrain_look::STYLE_LIQUID != 0;
                water |= liquid;
                land |= !liquid;
            }
        }
        water && land
    };
    (0..chunks(height))
        .flat_map(|cz| (0..chunks(width)).map(move |cx| (cx, cz)))
        .map(|(cx, cz)| needs(cx, cz))
        .collect()
}

/// Which parts of the shader a pipeline has: each costs in every pixel, also where it does not run.
#[derive(Clone, Copy)]
pub(crate) struct ShaderCode {
    /// The photo tiles of the dev switch.
    pub photo: bool,
    /// Shores and bridges.
    pub waterside: bool,
}

/// A terrain pipeline for a scene pass with `samples` samples a pixel: seconds of work for the driver
/// ([`crate::terrain_pipelines`]).
pub(crate) fn build_pipeline(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
    code: ShaderCode,
) -> wgpu::RenderPipeline {
    let _lap = crate::gpu::Lap::new(if code.waterside {
        "terrain pipeline (shores and bridges)"
    } else {
        "terrain pipeline (plain)"
    });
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
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[
                    ("PHOTO", f64::from(u8::from(code.photo))),
                    ("WATERSIDE", f64::from(u8::from(code.waterside))),
                ],
                ..Default::default()
            },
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

/// The layout of group 1 of the terrain pipelines.
pub(crate) fn ground_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
            entry(
                7,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
            ),
            entry(
                8,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
            ),
            entry(
                9,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            // The wear map: the tufts' vertex stage reads it too (WP11.11j2).
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ..entry(
                    10,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                )
            },
            entry(
                11,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(
                12,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            // The map of the water (WP11.19c).
            entry(
                13,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            // How much of the ground is rock by the line of the rock (WP11.20d-2).
            entry(
                14,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
        ],
    })
}

/// Everything of the ground but its pipelines ([`crate::terrain_pipelines`]); `layout` is [`ground_layout`].
pub fn build(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    source: &TerrainSource<'_>,
    config: &TerrainConfig,
) -> TerrainGpu {
    let _lap = crate::gpu::Lap::new("terrain_gpu::build");
    let TerrainSource {
        map,
        types,
        looks,
        bed,
        water,
        photo,
        splat,
        splat_look,
        ore_ground: ground_override,
        splat_weights,
    } = *source;
    // Chunk meshes of all levels in one vertex and one index buffer.
    let lap = |what: &str| crate::gpu::Lap::new(&format!("terrain_gpu: {what}"));
    let part = lap("mesh");
    let mesh = terrain::build_mesh_on(
        map,
        bed,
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
    let water_mesh = bed.map(|bed| {
        let buffer = |label, contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let vertices = terrain::water_surface(&mesh, bed);
        let vertices = bytemuck::cast_slice(&vertices);
        let indices = bytemuck::cast_slice(&packed.water);
        [
            buffer("water vertices", vertices, wgpu::BufferUsages::VERTEX),
            buffer("water indices", indices, wgpu::BufferUsages::INDEX),
        ]
    });
    let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("terrain indices"),
        contents: bytemuck::cast_slice(&packed.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    let mut planner = LodPlanner::new(&mesh, packed.ranges);
    let dry_from = bed.map(|_| packed.dry_from);
    if bed.is_some() {
        planner.water_ranges = Some(packed.water_ranges);
        planner.open_ranges = Some(packed.open_ranges);
        planner.dry_from = dry_from.clone();
    }
    drop(part);
    let part = lap("materials");

    // Material texture array with a full mip chain: one layer per terrain
    // type (WP2.2), or per map material without a terrain layer.
    let mut surface = terrain_surface(map, types, looks);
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
    drop(part);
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

    // Which way each bridge runs is a style bit of its cells.
    if let Some((deck, layer)) = looks.deck().zip(map.terrain())
        && let Some(id) = types.id_of(&deck.terrain)
    {
        let road = looks.road().and_then(|r| types.id_of(&r.terrain));
        let ways = crate::road_map::decks(layer, id, road.as_slice());
        for (texel, way) in surface.index.chunks_exact_mut(2).zip(ways) {
            texel[1] |= if way == Some(true) { DECK_ALONG_X } else { 0 };
        }
    }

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

    // Grass-family terrain splat (WP11.11j1). Photo mode takes precedence (`photo_on` disables splat).
    // Only generate j0 weights and allocate real GPU textures when splat is active.
    let eff_splat_look = splat_look.or_else(|| looks.splat());
    let grass_family_mask = if let Some(sl) = eff_splat_look {
        let mut mask = 0u32;
        for (i, t) in types.iter().enumerate() {
            if i < 32 && sl.family.iter().any(|name| name == &t.name) {
                mask |= 1u32 << i;
            }
        }
        mask
    } else {
        0
    };
    let splat_active = splat
        .filter(|_| !photo_on && map.terrain().is_some() && grass_family_mask != 0)
        .zip(eff_splat_look);
    // Ore (WP11.11j4a), road and rock (WP11.18c3) lie on the earth of the grass family, so with their tiles they join it.
    let ore_ground = splat_active
        .filter(|(set, _)| set.ore.is_some())
        .and_then(|_| Some((looks.resource()?, surface.resource?)));
    let road_ground = splat_active
        .filter(|(set, _)| set.road.is_some())
        .and_then(|_| Some((looks.road()?, types.id_of(&looks.road()?.terrain)?)));
    let rock_ground = splat_active
        .filter(|(set, _)| set.rock.is_some())
        .and_then(|_| Some((looks.rock()?, types.id_of(&looks.rock()?.terrain)?)));
    let deck = splat_active
        .and_then(|(set, _)| set.deck_layer())
        .and_then(|layer| {
            let look = looks.deck()?;
            Some(deck_numbers(
                look,
                types.id_of(&look.terrain)?,
                layer,
                bed.is_some(),
            ))
        });
    let ground_fill = ground_fills(
        ore_ground,
        road_ground.map(|(_, id)| id),
        rock_ground.map(|(_, id)| id),
    );
    let ground_mask = ground_fill
        .iter()
        .flatten()
        .enumerate()
        .filter(|&(_, &f)| f >= 0.0)
        .fold(0u32, |m, (i, _)| m | 1 << i);
    let mut grounds = [[[0.0f32; 4]; 6]; GROUNDS];
    if let Some((set, _)) = splat_active {
        let lays = [
            ore_ground.map(|(r, _)| ground_override.unwrap_or(r.ground)),
            road_ground.map(|(r, _)| r.ground),
            rock_ground.map(|(r, _)| r.ground),
        ];
        for (g, lay) in lays.iter().enumerate() {
            if let Some((lay, layer)) = lay.as_ref().zip(set.ground_layer(g)) {
                grounds[g] = lay_numbers(lay, set.side as f32 / set.tile_m, layer);
            }
        }
    }
    let lanes = road_ground.map(|(r, _)| r.lanes);
    let part = lap("road map");
    let road_map = road_ground.zip(map.terrain()).and_then(|((r, id), layer)| {
        let joins: Vec<u8> = r.joins.iter().filter_map(|n| types.id_of(n)).collect();
        crate::road_map::build(layer, id, &joins, &r.lanes)
    });
    // Without a road one texel far outside any edge and without a way stands in.
    let road_map = road_map.unwrap_or(crate::road_map::RoadMap {
        width: 1,
        height: 1,
        rgba: vec![0, 255, 128, 128],
    });
    let road_view = device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("terrain road map"),
                size: wgpu::Extent3d {
                    width: road_map.width,
                    height: road_map.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &road_map.rgba,
        )
        .create_view(&wgpu::TextureViewDescriptor::default());
    drop(part);
    let rock_line_view = rock_line_view(device, queue, map.terrain(), rock_ground);
    let splat_family_mask = grass_family_mask | ground_mask;

    let mut weights = None;
    let (splat_albedo_tex, splat_nr_tex, splat_weights_tex, wear_map, splat_bytes, splat_mask_size) =
        if let Some((set, sl)) = splat_active {
            let side = set.side;
            let mips = set.mip_count();
            let array_desc = |label, format| wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: set.array_layers().count() as u32,
                },
                mip_level_count: mips,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            };
            let albedo_tex = device.create_texture(&array_desc(
                "terrain splat albedo",
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ));
            let nr_tex = device.create_texture(&array_desc(
                "terrain splat nr",
                wgpu::TextureFormat::Rgba8Unorm,
            ));
            let part = lap("splat tiles");
            for (layer_idx, layer) in set.array_layers().enumerate() {
                for (mip_idx, level) in layer.albedo.mip_chain().iter().enumerate() {
                    queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &albedo_tex,
                            mip_level: mip_idx as u32,
                            origin: wgpu::Origin3d {
                                x: 0,
                                y: 0,
                                z: layer_idx as u32,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        &level.rgba,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(level.width * 4),
                            rows_per_image: Some(level.height),
                        },
                        wgpu::Extent3d {
                            width: level.width,
                            height: level.height,
                            depth_or_array_layers: 1,
                        },
                    );
                }
                for (mip_idx, level) in crate::terrain_splat::nr_mip_chain(&layer.nr)
                    .iter()
                    .enumerate()
                {
                    queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &nr_tex,
                            mip_level: mip_idx as u32,
                            origin: wgpu::Origin3d {
                                x: 0,
                                y: 0,
                                z: layer_idx as u32,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        &level.rgba,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(level.width * 4),
                            rows_per_image: Some(level.height),
                        },
                        wgpu::Extent3d {
                            width: level.width,
                            height: level.height,
                            depth_or_array_layers: 1,
                        },
                    );
                }
            }

            drop(part);
            let part = lap("splat weights");
            let mask = splat_weights.cloned().unwrap_or_else(|| {
                sf_data::terrain_weights::generate(
                    map,
                    types,
                    &sf_data::terrain_weights::TerrainWeights::embedded(),
                )
            });
            let mask_mips =
                crate::terrain_splat::rgba8_linear_mips(mask.width(), mask.height(), mask.bytes());
            let weights_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("terrain splat weights"),
                size: wgpu::Extent3d {
                    width: mask.width(),
                    height: mask.height(),
                    depth_or_array_layers: 1,
                },
                mip_level_count: mask_mips.len() as u32,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let mut weights_bytes = 0u64;
            for (mip_idx, level) in mask_mips.iter().enumerate() {
                weights_bytes += level.rgba.len() as u64;
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &weights_tex,
                        mip_level: mip_idx as u32,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &level.rgba,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(level.width * 4),
                        rows_per_image: Some(level.height),
                    },
                    wgpu::Extent3d {
                        width: level.width,
                        height: level.height,
                        depth_or_array_layers: 1,
                    },
                );
            }

            drop(part);
            let part = lap("slow field and wear map");
            // The slow light and dark of every ground, worked out once here instead of in every pixel.
            let own: Vec<(u8, f32)> = [
                ore_ground.map(|(r, l)| {
                    let lay = ground_override.unwrap_or(r.ground);
                    (l.type_id, lay.vary_cell_m)
                }),
                road_ground.map(|(r, id)| (id, r.ground.vary_cell_m)),
                rock_ground.map(|(r, id)| (id, r.ground.vary_cell_m)),
            ]
            .into_iter()
            .flatten()
            .collect();
            let v = sl.repeat;
            let slow = crate::wear::slow_field(
                map.terrain().expect("a splat needs a terrain layer"),
                [v.vary_cell_m, v.vary_fine_m, v.vary_fine_share],
                &own,
            );
            let wear = crate::wear::WearMap::new(device, queue, mask.width(), mask.height(), &slow);
            drop(part);
            let total = set.gpu_bytes() + weights_bytes + wear.gpu_bytes();
            let mask_size = (mask.width() as f32, mask.height() as f32);
            weights = Some(mask);
            (albedo_tex, nr_tex, weights_tex, wear, total, mask_size)
        } else {
            let dummy_array = |label, format| {
                device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                })
            };
            let albedo_tex = dummy_array(
                "terrain splat albedo dummy",
                wgpu::TextureFormat::Rgba8UnormSrgb,
            );
            let nr_tex = dummy_array("terrain splat nr dummy", wgpu::TextureFormat::Rgba8Unorm);
            let weights_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("terrain splat weights dummy"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let wear = crate::wear::WearMap::dummy(device, queue);
            // 4 B (albedo 1x1x1) + 4 B (nr 1x1x1) + 4 B (weights 1x1) + 4 B (wear 1x1) = 16 B.
            (albedo_tex, nr_tex, weights_tex, wear, 16, (1.0, 1.0))
        };

    let splat_albedo_view = splat_albedo_tex.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let splat_nr_view = splat_nr_tex.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let splat_weights_view = splat_weights_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let splat_mask_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("terrain splat mask sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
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
        bed_hidden: 0.0,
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
        ground_on: u32::from(ground_mask != 0),
        lane_lift: lanes.map_or(1.0, |l| l.lift),
        photo_layer,
        photo_inv_tile,
        splat_on: u32::from(splat_active.is_some()),
        splat_family_mask: if splat_active.is_some() {
            splat_family_mask
        } else {
            0
        },
        splat_inv_tile: splat_active.map_or(0.0, |(set, _)| 1.0 / set.tile_m),
        splat_height_sharpness: splat_active.map_or(0.15, |(_, sl)| sl.height_sharpness),
        splat_mask_w: splat_mask_size.0,
        splat_mask_h: splat_mask_size.1,
        splat_normal_strength: splat_active.map_or(0.0, |(_, sl)| sl.normal_strength),
        splat_specular: splat_active.map_or(0.0, |(_, sl)| sl.specular),
        splat_ambient_specular: splat_active.map_or(0.0, |(_, sl)| sl.ambient_specular),
        splat_min_roughness: splat_active.map_or(0.25, |(_, sl)| sl.min_roughness),
        splat_specular_aa: splat_active.map_or(0.0, |(_, sl)| sl.specular_aa),
        splat_wear_mud_start: splat_active.map_or(0.45, |(_, sl)| sl.wear_mud_start),
        splat_detail_from_m: splat_active.map_or(120.0, |(_, sl)| sl.detail_from_m),
        splat_detail_until_m: splat_active.map_or(320.0, |(_, sl)| sl.detail_until_m),
        splat_far_scale: splat_active.map_or(1.0, |(_, sl)| sl.repeat.far_scale),
        splat_far_amount: splat_active.map_or(0.0, |(_, sl)| sl.repeat.far_amount),
        splat_field_end: splat_active.map_or(1.0, |(_, sl)| sl.repeat.field_end),
        splat_vary_amount: splat_active.map_or(0.0, |(_, sl)| sl.repeat.vary_amount),
        lane_mud_amount: lanes.map_or(0.0, |l| l.mud_amount),
        lane_streak: lanes.map_or(0.0, |l| l.streak),
        splat_far_mean: splat_active.map_or([[0.0; 4]; 5], |(set, _)| set.far_mean_linear),
        ground_fill,
        grounds,
        splat_cool: splat_active.map_or([1.0; 4], |(_, sl)| {
            let [r, g, b] = sl.repeat.vary_cool;
            [r, g, b, sl.wear_mud_full]
        }),
        splat_warm: splat_active.map_or([1.0, 1.0, 1.0, 0.0], |(_, sl)| {
            let [r, g, b] = sl.repeat.vary_warm;
            [r, g, b, lanes.map_or(0.0, |l| l.wet_sheen)]
        }),
        splat_fray: splat_active.map_or([0.0; 4], |(_, sl)| {
            let f = sl.fray;
            [
                1.0 / f.coarse_m,
                1.0 / f.fine_m,
                f.amount,
                lanes.map_or(0.0, |l| l.wet_stones),
            ]
        }),
        splat_mud_sheen: splat_active.map_or([1.0; 4], |(_, sl)| {
            let [r, g, b] = sl.mud_sheen;
            [r, g, b, 0.0]
        }),
        lane_band: lanes.map_or([0.0, 0.0, 1.0, 0.0], |l| {
            [l.gauge_m / 2.0, l.band_m / 2.0, l.rim_m, l.depth]
        }),
        lane_worn: lanes.map_or([1.0; 4], |l| {
            let [r, g, b] = l.worn_tint;
            [r, g, b, l.worn_rough]
        }),
        lane_damp: lanes.map_or([1.0; 4], |l| {
            let [r, g, b] = l.damp_tint;
            [r, g, b, l.damp_m / 2.0]
        }),
        // Without a splat no ground is ever this worn.
        wet: splat_active.map_or([[2.0; 4]; 4], |(_, sl)| puddle_numbers(&sl.puddles)),
        lane_wet: lanes.map_or([[1.0; 4]; 4], |l| lane_wet_numbers(&l)),
        seams: rock_ground.map_or([[1.0; 4]; 3], |(r, _)| seam_numbers(&r.seams)),
        deck: deck.unwrap_or(NO_DECK),
        shore: shore_numbers(
            surface.bank,
            surface.ramp * surface.index_meters,
            bed.is_some(),
            water.map_or(0.0, |(w, _)| w.line.lit_level),
        ),
        ruts: splat_active.map_or([[0.0; 4]; 2], |(_, sl)| rut_numbers(&sl.ruts)),
        mud: looks
            .deck()
            .filter(|_| bed.is_some() && deck.is_some())
            .map_or([[0.0; 4]; 2], |d| mud_numbers(&d.kit)),
        shore_line: water.map_or([0.0; 4], |(w, _)| {
            [1.0, w.line.tear_m, w.line.mud_m, w.line.mud_torn_m]
        }),
        bed_view: [0.0; 4],
        standing: splat_active.map_or([[0.0; 4]; 3], |(_, sl)| standing_numbers(&sl.standing)),
    };
    let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("terrain params"),
        contents: bytemuck::bytes_of(&base_params),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("terrain bind group"),
        layout,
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
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(&splat_albedo_view),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: wgpu::BindingResource::TextureView(&splat_nr_view),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: wgpu::BindingResource::TextureView(&splat_weights_view),
            },
            wgpu::BindGroupEntry {
                binding: 10,
                resource: wgpu::BindingResource::TextureView(wear_map.view()),
            },
            wgpu::BindGroupEntry {
                binding: 11,
                resource: wgpu::BindingResource::Sampler(&splat_mask_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 12,
                resource: wgpu::BindingResource::TextureView(&road_view),
            },
            wgpu::BindGroupEntry {
                binding: 13,
                // Without moving water nothing reads it: any texture will do.
                resource: wgpu::BindingResource::TextureView(water.map_or(&road_view, |w| w.1)),
            },
            wgpu::BindGroupEntry {
                binding: 14,
                resource: wgpu::BindingResource::TextureView(&rock_line_view),
            },
        ],
    });

    let by_water = waterside(
        &surface.index,
        surface.size.0,
        surface.index_meters,
        base_params.deck[0][0],
    );
    let has_waterside = by_water.contains(&true);
    planner.set_waterside(by_water);
    TerrainGpu {
        has_waterside,
        layout: layout.clone(),
        bind_group,
        vertices,
        water_mesh,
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
        wear_map,
        weights,
        splat_bytes,
        dry_from,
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

    /// WP11.19c: the ground under a deck is left out only where the deck covers all of the pixel. At its torn ends and its sides, where it covers a
    /// part, the ground is seen between: too few pixels for the pictures to miss it, so the text is held.
    #[test]
    fn the_ground_is_left_out_only_under_the_whole_deck() {
        let shader = EMBEDDED_TERRAIN_SHADER;
        assert!(shader.contains("let closed = deck.cover >= 1.0;"));
        assert_eq!(shader.matches("closed =").count(), 1);
        // What lies on such a pixel is the deck alone.
        let lay_deck = shader.split("fn lay_deck(").nth(1).unwrap();
        let lay_deck = lay_deck.split("\n}").next().unwrap();
        assert!(lay_deck.contains("deck.cover"));
    }

    /// WP11.18c6: what made the ground dear (docs/rules/terrain.md, "What makes this shader dear"). A local array that is
    /// indexed at run time is kept in memory, and a function is copied to every place that calls it: both cost in every
    /// pixel of the ground, also where the code does not run. Measure `gpu::ground_cost` and the fight bench before
    /// a number here goes up.
    #[test]
    fn the_ground_shader_has_no_local_array_and_calls_its_large_parts_once() {
        let code: String = EMBEDDED_TERRAIN_SHADER
            .lines()
            .map(|l| l.split("//").next().unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        // The arrays of the uniform are members (`name: array<`), not variables.
        for line in code.lines().map(str::trim) {
            let local = line.starts_with("var") || line.starts_with("let ");
            let array = line.contains("array<") || line.contains("array(");
            assert!(!(local && array), "{line}");
        }
        let calls = |name: &str| code.matches(&format!("{name}(")).count() - 1;
        for (name, most) in [
            ("eval_splat", 1),
            ("puddle", 1),
            // One for each of ore, road and rock, each with only its own code.
            ("lay_ground", 3),
            ("eval_ground", 1),
            ("wear_lanes", 1),
            // One for each of the four cells, and one inside a uniform stretch.
            ("sample_layer", 5),
            ("ground_visibility", 1),
            ("deck_at", 1),
            ("bank_at", 1),
            ("press_ruts", 1),
            ("wash_shore", 1),
            ("lay_deck", 1),
        ] {
            assert_eq!(calls(name), most, "{name}");
        }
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

    /// Wherever the four cells a pixel blends have a bridge, or water and land, its chunk is drawn with the code for them; and a
    /// chunk where no pixel does, is not.
    #[test]
    fn no_pixel_of_a_shore_or_bridge_is_drawn_without_its_code() {
        const DECK: u8 = 5;
        let (w, h) = (44u32, 25u32);
        // Ponds, bridges and dry land by a fixed rule, some of them ending on the border of a chunk (8 cells).
        for seed in 0..40u32 {
            let index: Vec<u8> = (0..w * h)
                .flat_map(|i| {
                    let (x, z) = (i % w, i / w);
                    let lot = (x / 4 + 31 * (z / 4) + 97 * seed).wrapping_mul(2_654_435_761) >> 24;
                    match lot {
                        0..20 => [2, crate::terrain_look::STYLE_LIQUID],
                        20..26 => [DECK, 1],
                        _ => [(lot % 2) as u8, 0],
                    }
                })
                .collect();
            let chunks = waterside(&index, w, 4.0, f32::from(DECK));
            assert_eq!(chunks.len(), 6 * 4);
            let mut needed = vec![false; chunks.len()];
            // Every half metre, from a quarter.
            for i in 0..w * h * 64 {
                let (x, z) = (
                    (i % (w * 8)) as f32 / 2.0 + 0.25,
                    (i / (w * 8)) as f32 / 2.0 + 0.25,
                );
                let four = [0.0, 1.0].map(|dz| {
                    [0.0, 1.0].map(|dx| {
                        let at = |v: f32, d: f32, end: u32| {
                            ((v / 4.0 - 0.5).floor() + d).clamp(0.0, end as f32 - 1.0) as usize
                        };
                        let k = 2 * (at(z, dz, h) * w as usize + at(x, dx, w));
                        [index[k], index[k + 1]]
                    })
                });
                let four = four.concat();
                let wet = four
                    .iter()
                    .filter(|c| c[1] == crate::terrain_look::STYLE_LIQUID)
                    .count();
                if four.iter().any(|c| c[0] == DECK) || (wet > 0 && wet < 4) {
                    needed[(z / 32.0) as usize * 6 + (x / 32.0) as usize] = true;
                }
            }
            assert_eq!(chunks, needed, "seed {seed}");
        }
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
        use std::mem::offset_of;
        assert_eq!(std::mem::size_of::<TerrainParams>(), 1360);
        assert_eq!(offset_of!(TerrainParams, standing), 1312);
        assert_eq!(offset_of!(TerrainParams, bed_view), 1296);
        assert_eq!(offset_of!(TerrainParams, shore_line), 1280);
        assert_eq!(offset_of!(TerrainParams, photo_layer), 128);
        assert_eq!(offset_of!(TerrainParams, photo_inv_tile), 192);
        assert_eq!(offset_of!(TerrainParams, splat_on), 256);
        assert_eq!(offset_of!(TerrainParams, splat_far_mean), 336);
        // The grounds over the grass family (WP11.11j4a, WP11.18c3): four numbers sit where padding was, the vectors
        // behind everything else.
        assert_eq!(offset_of!(TerrainParams, ground_on), 120);
        assert_eq!(offset_of!(TerrainParams, lane_lift), 124);
        assert_eq!(offset_of!(TerrainParams, lane_mud_amount), 328);
        assert_eq!(offset_of!(TerrainParams, lane_streak), 332);
        assert_eq!(offset_of!(TerrainParams, ground_fill), 416);
        assert_eq!(offset_of!(TerrainParams, grounds), 480);
        assert_eq!(offset_of!(TerrainParams, splat_cool), 768);
        assert_eq!(offset_of!(TerrainParams, lane_band), 832);
        assert_eq!(offset_of!(TerrainParams, wet), 880);
        assert_eq!(offset_of!(TerrainParams, lane_wet), 944);
        assert_eq!(offset_of!(TerrainParams, seams), 1008);
        assert_eq!(offset_of!(TerrainParams, deck), 1056);
        assert_eq!(offset_of!(TerrainParams, shore), 1152);
        assert_eq!(offset_of!(TerrainParams, ruts), 1216);
        assert_eq!(offset_of!(TerrainParams, mud), 1248);
        // The style bits of a cell.
        for (name, bit) in [
            ("STYLE_LIQUID", crate::terrain_look::STYLE_LIQUID),
            ("DECK_ALONG_X", DECK_ALONG_X),
        ] {
            let line = format!("const {name}: u32 = {bit}u;");
            assert!(EMBEDDED_TERRAIN_SHADER.contains(&line), "{line}");
        }
        // The three shaders that bind the block say the same members in the same order.
        let members = |wgsl: &str| -> Vec<String> {
            let start = wgsl.find("struct TerrainParams").unwrap();
            let body = &wgsl[start..start + wgsl[start..].find("};").unwrap()];
            body.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with("//") && l.contains(':'))
                .map(str::to_owned)
                .collect()
        };
        let terrain = members(include_str!("../../../assets/shaders/terrain.wgsl"));
        let at = |name: &str| terrain.iter().position(|m| m.starts_with(name)).unwrap();
        assert_eq!(
            terrain[at("photo_layer") - 2..at("photo_layer")],
            ["ground_on: u32,", "lane_lift: f32,"]
        );
        assert_eq!(
            terrain[at("splat_far_mean") - 2..],
            [
                "lane_mud_amount: f32,",
                "lane_streak: f32,",
                "splat_far_mean: array<vec4<f32>, 5>,",
                "ground_fill: array<vec4<f32>, 4>,",
                "grounds: array<vec4<f32>, 18>,",
                "splat_cool: vec4<f32>,",
                "splat_warm: vec4<f32>,",
                "splat_fray: vec4<f32>,",
                "splat_mud_sheen: vec4<f32>,",
                "lane_band: vec4<f32>,",
                "lane_worn: vec4<f32>,",
                "lane_damp: vec4<f32>,",
                "wet_where: vec4<f32>,",
                "wet_shape: vec4<f32>,",
                "wet_look: vec4<f32>,",
                "wet_sheen: vec4<f32>,",
                "lane_wet: vec4<f32>,",
                "lane_soak: vec4<f32>,",
                "lane_mud: vec4<f32>,",
                "lane_rut: vec4<f32>,",
                "seam: vec4<f32>,",
                "seam_moss: vec4<f32>,",
                "seam_wet: vec4<f32>,",
                "deck_tile: vec4<f32>,",
                "deck_beam: vec4<f32>,",
                "deck_post: vec4<f32>,",
                "deck_worn: vec4<f32>,",
                "deck_damp: vec4<f32>,",
                "deck_wear: vec4<f32>,",
                "shore_bank: vec4<f32>,",
                "shore_bed: vec4<f32>,",
                "shore_foam: vec4<f32>,",
                "shore_ramp: vec4<f32>,",
                "rut_band: vec4<f32>,",
                "rut_look: vec4<f32>,",
                "deck_mud: vec4<f32>,",
                "deck_foot: vec4<f32>,",
                "shore_line: vec4<f32>,",
                "bed_view: vec4<f32>,",
                "standing_deep: vec4<f32>,",
                "standing_silt: vec4<f32>,",
                "standing_scum: vec4<f32>,",
            ]
        );
        let types = |wgsl: &str| -> Vec<String> {
            let of = |m: String| m.split_once(':').unwrap().1.trim().to_owned();
            members(wgsl).into_iter().map(of).collect()
        };
        let want = types(include_str!("../../../assets/shaders/terrain.wgsl"));
        assert_eq!(
            types(include_str!("../../../assets/shaders/decal.wgsl")),
            want
        );
        assert_eq!(
            types(include_str!("../../../assets/shaders/tufts.wgsl")),
            want
        );
    }

    /// Which terrain layers are ore and how full (WP11.11j4a): the levels, and the plain layer as the full one.
    #[test]
    fn the_ore_layers_carry_the_fill_of_their_level() {
        let types = sf_data::terrain::TerrainTypes::embedded();
        let looks = crate::terrain_look::TerrainLooks::embedded();
        let res = looks.resource().unwrap();
        let layers = crate::terrain_look::ResourceLayers {
            type_id: 4,
            first_layer: 6,
            levels: 4,
            style: 0,
            plain_layer: 4,
        };
        assert_eq!(types.len(), 6);
        let flat = |f: [[f32; 4]; 4]| f.into_iter().flatten().collect::<Vec<f32>>();
        let fill = flat(ground_fills(Some((res, layers)), None, None));
        let l: Vec<f32> = res.levels.iter().map(|l| l.fill).collect();
        let mut want = [-1.0_f32; 16];
        want[4] = l[3];
        want[6..10].copy_from_slice(&l);
        assert_eq!(fill, want);
        assert_eq!(ground_fills(None, None, None), [[-1.0; 4]; 4]);
        // The road and the rock (WP11.18c3): the whole part of the number, halved, is the ground; both lie full.
        let all = flat(ground_fills(Some((res, layers)), Some(1), Some(3)));
        assert_eq!(COVERS_ALL, 1.15);
        want[1] = 2.0 + COVERS_ALL;
        want[3] = 4.0 + COVERS_ALL;
        assert_eq!(all, want);
    }

    #[test]
    fn terrain_brdf_functions_match_scene_wgsl_verbatim() {
        let plain = |s: &str| s.replace("\r\n", "\n");
        let fn_text = |wgsl: &str, name: &str| {
            let at = wgsl.find(&format!("fn {name}(")).expect(name);
            let end = wgsl[at..].find("\n}").expect("fn end");
            wgsl[at..at + end + 2].to_owned()
        };
        let scene = plain(include_str!("../../../assets/shaders/scene.wgsl"));
        let terrain = plain(include_str!("../../../assets/shaders/terrain.wgsl"));
        assert_eq!(
            fn_text(&terrain, "sun_specular"),
            fn_text(&scene, "sun_specular")
        );
        assert_eq!(
            fn_text(&terrain, "env_specular"),
            fn_text(&scene, "env_specular")
        );
    }
}
