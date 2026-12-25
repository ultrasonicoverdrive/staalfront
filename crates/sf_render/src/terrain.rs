//! Terrain (WP1.7, WP1.8): the CPU side. Chunk meshes with levels of detail
//! built from an `sf_data` map, and the procedural material textures. The GPU
//! side lives in [`crate::renderer`] (`Renderer::set_terrain`), the per-frame
//! level selection and culling in [`crate::lod`], ray picking in
//! [`crate::ground`].
//!
//! * **Chunks:** the map is cut into chunks of [`CHUNK_CELLS`] x
//!   [`CHUNK_CELLS`] cells (smaller at the east/south edge when the map size
//!   is not a multiple). Positions and normals come from the global
//!   heightmap, so vertices on a shared chunk edge are bit-identical in both
//!   chunks at the same level. The cell diagonal alternates by the *global*
//!   cell parity ([`diagonal_nw_se`]), so triangles agree across chunk
//!   borders too. Every chunk carries its [`Aabb`] for culling.
//! * **Levels of detail (WP1.8):** every chunk has up to [`LOD_LEVELS`] meshes,
//!   level `l` using every `2^l`-th vertex of the full-detail grid (steps of 1,
//!   2, 4, 8, 16 and 32 cells; a smaller edge chunk only has the levels whose
//!   step divides its size). Each level stores its **geometric error**: the
//!   largest vertical distance, in metres, between its surface and the
//!   full-detail surface. It is exact, not sampled: both surfaces are
//!   piecewise linear, so the difference peaks at a vertex of their common
//!   refinement, which is a lattice point or the centre of a cell that the
//!   coarse cell's diagonal crosses ([`LodMesh::error`]). Errors never
//!   decrease with the level, so "the coarsest level within a pixel budget"
//!   is well defined. A coarse cell takes the diagonal with the smaller error.
//!   Normals are computed over the level's own step (central differences of
//!   +-step cells), like a mip chain, so far shading is band-limited instead
//!   of aliased.
//! * **Seams: skirts.** Two neighbouring chunks at different levels meet along
//!   polylines that differ by up to the sum of their errors, which would leave a
//!   crack. Each chunk-level therefore hangs a vertical *skirt* below every
//!   edge that has a neighbour, down to the lowest full-detail height on that
//!   edge (minus [`SKIRT_MARGIN`]). A level's surface along an edge is a
//!   polyline between full-detail heights of *that edge*, so it can never dip
//!   below that minimum: whatever the neighbour's level is, the higher of the
//!   two skirts reaches below the lower surface and the gap is closed exactly
//!   (tested for every pair of levels). The skirts face outward, so the one
//!   that hides a gap (the higher chunk's, seen from the lower side) is a front
//!   face and back-face culling stays on. Stitching was the alternative; skirts
//!   win because a chunk's mesh then depends on nothing but itself: level
//!   selection, hysteresis and culling stay per chunk, the index data is built
//!   once, and chunks of equal level can be drawn in one call (see
//!   [`PackedTerrain`]). The price is a few triangles per edge.
//! * **Materials:** one material per *cell*, not per vertex. A map with a
//!   terrain layer (WP2.2) is drawn from the gameplay terrain type of every 4 m
//!   cell ([`crate::terrain_look`]); a map without one from the material of
//!   every 1 m sample (WP1.7). Either way the index map is uploaded as a small
//!   texture and the fragment shader blends the four nearest cell centres, so
//!   the mesh stays one shared vertex grid. Each material is a small procedural
//!   tileable texture in a `texture_2d_array`, sampled with world-space UVs
//!   (one repeat per [`TILE_METERS`]).

use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use sf_data::map::Map;

pub use crate::frustum::Aabb;
use crate::water_bed::WaterBed;

/// Cells per chunk side.
pub const CHUNK_CELLS: u32 = 32;
/// Number of levels of detail (steps of 1, 2, 4, 8, 16 and 32 cells).
pub const LOD_LEVELS: usize = 6;
/// The coarsest level: one quad per 32x32-cell chunk.
pub const MAX_LEVEL: u8 = LOD_LEVELS as u8 - 1;
/// How far a skirt reaches below the lowest height of its edge, metres. It
/// also covers sub-pixel rasterisation cracks where two surfaces touch at the
/// same height.
pub const SKIRT_MARGIN: f32 = 0.5;
/// Edge length of a material texture layer in texels.
pub const TEXTURE_SIZE: u32 = 128;
/// World size of one texture repeat in metres.
pub const TILE_METERS: f32 = 4.0;

/// One terrain vertex: position, unit normal and the level of detail of the
/// mesh it belongs to (for the debug tint).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct TerrainVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub lod: u32,
}

/// A side of a chunk. North is `-z`, east is `+x`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    North,
    East,
    South,
    West,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::North, Side::East, Side::South, Side::West];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn opposite(self) -> Side {
        match self {
            Side::North => Side::South,
            Side::East => Side::West,
            Side::South => Side::North,
            Side::West => Side::East,
        }
    }
}

/// How the mesh is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshOptions {
    /// Build skirts under the chunk edges that have a neighbour. Switching
    /// them off is a debug aid: it shows the cracks between chunks of
    /// different levels.
    pub skirts: bool,
}

impl Default for MeshOptions {
    fn default() -> Self {
        Self { skirts: true }
    }
}

/// One level of detail of one chunk.
#[derive(Clone, Debug)]
pub struct LodMesh {
    pub level: u8,
    /// Cells per quad: `1 << level`.
    pub step: u32,
    /// Vertices per side of the surface grid, `(x, z)`.
    pub grid: (u32, u32),
    /// The surface grid (row-major, `z` rows), then the skirt's lower vertices, then the corners
    /// of the deck pieces.
    pub vertices: Vec<TerrainVertex>,
    /// Surface triangle list, counter-clockwise seen from above; indices
    /// into `vertices`.
    pub surface: Vec<u32>,
    /// From where on the triangles of `surface` are land on which nothing of a shore or a bridge is drawn; all of `surface` without a bed.
    pub dry_from: usize,
    /// Skirt triangle list (outward facing), indices into `vertices`.
    pub skirt: Vec<u32>,
    /// The tops of the bridges over a bed (WP11.19c), triangles like `surface`; empty without water that lies lower.
    pub deck: Vec<u32>,
    /// The surface of the water over a bed, drawn with the heights of [`water_surface`]; empty without a bed. First
    /// the triangles that are open water ([`WaterBed::is_open`]), then the others and the skirts.
    pub water: Vec<u32>,
    pub open_water: usize,
    /// Height of the skirt's lower edge per [`Side`], `None` without skirt.
    pub skirt_bottom: [Option<f32>; 4],
    /// Largest vertical distance to the full-detail surface in metres (an
    /// upper bound, never decreasing with the level).
    pub error: f32,
}

impl LodMesh {
    pub fn surface_triangles(&self) -> u32 {
        self.surface.len() as u32 / 3
    }

    /// Surface, skirt and deck.
    pub fn triangles(&self) -> u32 {
        (self.surface.len() + self.skirt.len() + self.deck.len()) as u32 / 3
    }

    /// The surface grid vertex at grid position `(i, j)`.
    pub fn grid_vertex(&self, i: u32, j: u32) -> &TerrainVertex {
        &self.vertices[(j * self.grid.0 + i) as usize]
    }
}

/// One 32x32-cell piece of the terrain.
#[derive(Clone, Debug)]
pub struct TerrainChunk {
    /// Chunk coordinates (`x` east, `z` south).
    pub chunk: (u32, u32),
    /// First cell of the chunk.
    pub origin: (u32, u32),
    /// Size in cells (32, or less at the east/south map edge).
    pub cells: (u32, u32),
    /// Box around the full-detail surface and the water over it (every level lies inside it).
    pub aabb: Aabb,
    /// Level 0 (full detail) first; as many as the chunk's size allows.
    pub levels: Vec<LodMesh>,
}

impl TerrainChunk {
    /// The coarsest level this chunk has.
    pub fn max_level(&self) -> u8 {
        self.levels.len() as u8 - 1
    }

    pub fn level(&self, level: u8) -> &LodMesh {
        &self.levels[usize::from(level)]
    }
}

/// All chunks of a map.
#[derive(Clone, Debug)]
pub struct TerrainMesh {
    pub chunks: Vec<TerrainChunk>,
    /// Chunk grid size.
    pub chunks_x: u32,
    pub chunks_z: u32,
}

impl TerrainMesh {
    /// Index of the chunk at chunk coordinates `(cx, cz)`.
    pub fn chunk_index(&self, cx: u32, cz: u32) -> usize {
        (cz * self.chunks_x + cx) as usize
    }

    /// Triangles (surface plus skirt) of the whole map at one level, counting
    /// a chunk that lacks the level at its own coarsest.
    pub fn triangles_at(&self, level: u8) -> u64 {
        self.chunks
            .iter()
            .map(|c| u64::from(c.level(level.min(c.max_level())).triangles()))
            .sum()
    }
}

/// How a cell is split into triangles. Corner order: `[nw, ne, sw, se]`.
/// `true` = the diagonal runs north-west to south-east.
pub fn diagonal_nw_se(cell_x: u32, cell_z: u32) -> bool {
    (cell_x + cell_z).is_multiple_of(2)
}

/// The two triangles of a cell as indices into `[nw, ne, sw, se]`,
/// counter-clockwise seen from above. The one source of the triangulation:
/// the mesh, the surface height and the ray picking all use it.
pub fn cell_triangles(nw_se: bool) -> [[usize; 3]; 2] {
    if nw_se {
        [[0, 2, 3], [0, 3, 1]]
    } else {
        [[0, 2, 1], [1, 2, 3]]
    }
}

/// Height on the mesh surface inside one cell: `c = [nw, ne, sw, se]` are the
/// corner heights, `(fx, fz)` the position in the cell (`0..=1`, east and
/// south).
pub fn cell_surface(c: [f64; 4], fx: f64, fz: f64, nw_se: bool) -> f64 {
    let [nw, ne, sw, se] = c;
    if nw_se {
        if fx >= fz {
            // triangle (nw, se, ne)
            nw + (ne - nw) * (fx - fz) + (se - nw) * fz
        } else {
            // triangle (nw, sw, se)
            nw + (sw - nw) * (fz - fx) + (se - nw) * fx
        }
    } else if fx + fz <= 1.0 {
        // triangle (nw, sw, ne)
        nw + (ne - nw) * fx + (sw - nw) * fz
    } else {
        // triangle (ne, sw, se)
        ne + (se - ne) * (fx + fz - 1.0) + (sw - ne) * (1.0 - fx)
    }
}

/// Height of the full-detail mesh surface at a world position (clamped to the
/// map). This is the surface the picking sees and units stand on; coarser
/// levels deviate from it by at most their [`LodMesh::error`].
pub fn surface_height(map: &Map, x: f64, z: f64) -> f64 {
    let x = x.clamp(0.0, f64::from(map.width()));
    let z = z.clamp(0.0, f64::from(map.height()));
    let cx = (x.floor() as i64).min(i64::from(map.width()) - 1);
    let cz = (z.floor() as i64).min(i64::from(map.height()) - 1);
    let h = |dx, dz| f64::from(map.vertex_height(cx + dx, cz + dz));
    cell_surface(
        [h(0, 0), h(1, 0), h(0, 1), h(1, 1)],
        x - cx as f64,
        z - cz as f64,
        diagonal_nw_se(cx as u32, cz as u32),
    )
}

/// Unit surface normal at vertex `(vx, vz)` by central differences of the
/// heightmap (one-sided at the map border).
pub fn vertex_normal(map: &Map, vx: i64, vz: i64) -> [f32; 3] {
    vertex_normal_step(map, vx, vz, 1)
}

/// Like [`vertex_normal`], but differences over `+-step` cells: the normal of
/// a level of detail whose vertices are `step` cells apart.
pub fn vertex_normal_step(map: &Map, vx: i64, vz: i64, step: i64) -> [f32; 3] {
    normal_of(map, &|x, z| map.vertex_height(x, z), vx, vz, step)
}

fn normal_of(map: &Map, height: &dyn Fn(i64, i64) -> f32, vx: i64, vz: i64, step: i64) -> [f32; 3] {
    let (w, h) = (i64::from(map.width()), i64::from(map.height()));
    let slope = |a: (i64, i64), b: (i64, i64)| {
        let span = ((b.0 - a.0) + (b.1 - a.1)) as f32;
        (height(b.0, b.1) - height(a.0, a.1)) / span
    };
    let dx = slope(((vx - step).max(0), vz), ((vx + step).min(w), vz));
    let dz = slope((vx, (vz - step).max(0)), (vx, (vz + step).min(h)));
    Vec3::new(-dx, 1.0, -dz).normalize().to_array()
}

/// Build the chunk meshes of a map with skirts.
pub fn build_mesh(map: &Map) -> TerrainMesh {
    build_mesh_with(map, MeshOptions::default())
}

/// Build the chunk meshes of a map.
pub fn build_mesh_with(map: &Map, options: MeshOptions) -> TerrainMesh {
    build_mesh_on(map, None, options)
}

/// The heights the ground is drawn with: the map's, or those of the bed where water lies in it (WP11.19c).
#[derive(Clone, Copy)]
struct Relief<'a> {
    map: &'a Map,
    bed: Option<&'a WaterBed>,
}

impl Relief<'_> {
    fn height(&self, x: i64, z: i64) -> f32 {
        match self.bed {
            Some(bed) => bed.bed_height(x, z),
            None => self.map.vertex_height(x, z),
        }
    }

    fn normal(&self, x: i64, z: i64, step: i64) -> [f32; 3] {
        match self.bed {
            Some(bed) if !bed.is_level(x, z) => {
                normal_of(self.map, &|x, z| bed.bed_height(x, z), x, z, step)
            }
            _ => vertex_normal_step(self.map, x, z, step),
        }
    }
}

/// [`build_mesh_with`] with the water of `bed` in the land (WP11.19c): the surface is the bed, which runs on under a bridge, and the
/// top of every bridge cell is a piece of its own at the height of the land ([`LodMesh::deck`]).
pub fn build_mesh_on(map: &Map, bed: Option<&WaterBed>, options: MeshOptions) -> TerrainMesh {
    let map = Relief { map, bed };
    let chunks_x = map.map.width().div_ceil(CHUNK_CELLS);
    let chunks_z = map.map.height().div_ceil(CHUNK_CELLS);
    let mut chunks = Vec::with_capacity((chunks_x * chunks_z) as usize);
    for cz in 0..chunks_z {
        for cx in 0..chunks_x {
            chunks.push(build_chunk(map, (cx, cz), (chunks_x, chunks_z), options));
        }
    }
    TerrainMesh {
        chunks,
        chunks_x,
        chunks_z,
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn build_chunk(
    relief: Relief<'_>,
    chunk: (u32, u32),
    grid: (u32, u32),
    options: MeshOptions,
) -> TerrainChunk {
    let origin = (chunk.0 * CHUNK_CELLS, chunk.1 * CHUNK_CELLS);
    let cells = (
        CHUNK_CELLS.min(relief.map.width() - origin.0),
        CHUNK_CELLS.min(relief.map.height() - origin.1),
    );
    let height = |x: u32, z: u32| relief.height(i64::from(x), i64::from(z));
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for z in origin.1..=origin.1 + cells.1 {
        for x in origin.0..=origin.0 + cells.0 {
            let y = height(x, z);
            lo = lo.min(y);
            hi = hi.max(y);
            // The water lies over its bed, and is culled with it.
            if let Some(bed) = relief.bed {
                let top = bed.top_height(x.into(), z.into());
                (lo, hi) = (lo.min(top - WATER_SKIRT_M), hi.max(top));
            }
        }
    }
    let decks = deck_quads(relief, origin, cells);
    for c in decks.iter().flatten() {
        lo = lo.min(c.position[1]);
        hi = hi.max(c.position[1]);
    }
    // Which sides touch another chunk, and the lowest height along each side.
    let neighbour = [
        chunk.1 > 0,
        chunk.0 + 1 < grid.0,
        chunk.1 + 1 < grid.1,
        chunk.0 > 0,
    ];
    let along = |a: u32, b: u32, f: &dyn Fn(u32) -> f32| (a..=b).map(f).fold(f32::MAX, f32::min);
    let (x1, z1) = (origin.0 + cells.0, origin.1 + cells.1);
    let side_min = [
        along(origin.0, x1, &|x| height(x, origin.1)),
        along(origin.1, z1, &|z| height(x1, z)),
        along(origin.0, x1, &|x| height(x, z1)),
        along(origin.1, z1, &|z| height(origin.0, z)),
    ];
    let max_level = gcd(cells.0, cells.1)
        .trailing_zeros()
        .min(u32::from(MAX_LEVEL)) as u8;
    let mut levels: Vec<LodMesh> = (0..=max_level)
        .map(|level| {
            build_level(
                relief,
                origin,
                cells,
                level,
                &SkirtPlan {
                    enabled: options.skirts,
                    neighbour,
                    side_min,
                },
                &decks,
            )
        })
        .collect();
    // A coarser level never claims a smaller error than a finer one.
    for l in 1..levels.len() {
        levels[l].error = levels[l].error.max(levels[l - 1].error);
    }
    TerrainChunk {
        chunk,
        origin,
        cells,
        aabb: Aabb::new(
            Vec3::new(origin.0 as f32, lo, origin.1 as f32),
            Vec3::new(x1 as f32, hi, z1 as f32),
        ),
        levels,
    }
}

/// The tops of the bridge cells of a chunk as quads (nw, ne, sw, se): one a cell, or one a square metre where the land under it is not
/// flat. None without a bed: there the surface itself is the deck.
fn deck_quads(
    relief: Relief<'_>,
    origin: (u32, u32),
    cells: (u32, u32),
) -> Vec<[TerrainVertex; 4]> {
    let Some(bed) = relief.bed else {
        return Vec::new();
    };
    let map = relief.map;
    let corner = |x: u32, z: u32| TerrainVertex {
        position: [
            x as f32,
            map.vertex_height(i64::from(x), i64::from(z)),
            z as f32,
        ],
        normal: vertex_normal(map, i64::from(x), i64::from(z)),
        lod: 0,
    };
    let side = sf_math::render_bridge::METRES_PER_CELL as u32;
    let mut out = Vec::new();
    for z in (origin.1..origin.1 + cells.1).step_by(side as usize) {
        for x in (origin.0..origin.0 + cells.0).step_by(side as usize) {
            if !bed.is_deck(x as usize, z as usize) {
                continue;
            }
            let here = corner(x, z).position[1];
            let flat = (0..=side)
                .flat_map(|dz| (0..=side).map(move |dx| (dx, dz)))
                .all(|(dx, dz)| corner(x + dx, z + dz).position[1] == here);
            let step = if flat { side } else { 1 };
            for (dx, dz) in (0..side)
                .step_by(step as usize)
                .flat_map(|dz| (0..side).step_by(step as usize).map(move |dx| (dx, dz)))
            {
                let (x, z) = (x + dx, z + dz);
                out.push([
                    corner(x, z),
                    corner(x + step, z),
                    corner(x, z + step),
                    corner(x + step, z + step),
                ]);
            }
        }
    }
    out
}

/// A grid of a level cut into squares of 1 to 32 steps (WP11.19c): low water keeps every chunk that has a shore at the finest level, but most of
/// such a chunk is level land or level water, and small triangles are dear to draw. A square of more than one step is a fan round its
/// middle that goes through every corner of its neighbours, so no crack opens inside a chunk; between chunks there are skirts.
struct Squares {
    size: (u32, u32),
    /// Per step of the grid the side of the square it lies in.
    side: Vec<u8>,
    /// The squares of more than one step: corner, side and whether it is a plane.
    large: Vec<(u32, u32, u32, bool)>,
    /// The heights of the vertices.
    heights: Vec<f32>,
}

/// How far under its vertices the ground of the finest level may be drawn, metres.
const FLAT_ENOUGH_M: f32 = 0.07;
/// And how far over them: less than what lies on the ground is lifted (0.04 m for a contact shadow), or the ground would hide it.
const OVER_GROUND_M: f32 = 0.03;
/// How far a normal may lie from the one that is drawn.
const LIT_ENOUGH: f32 = 0.25;
/// So far out from the shore the water hides the bed, as long as it lies so far under it: there its shape is free.
pub(crate) const HIDDEN_FROM_M: f32 = 0.5;
pub(crate) const UNDER_M: f32 = 0.1;
/// Less than this is nothing.
const FLAT_M: f32 = 1e-4;

/// The sides of a square (west, east, north, south) as the places of their ends among its corners (nw, ne, sw, se).
const RIMS: [[usize; 2]; 4] = [[0, 2], [1, 3], [0, 1], [2, 3]];

/// Where the ray from the middle of a square of `s` steps through `(a, b)` meets its rim: how far out the point lies on it (1 on the rim), the side
/// ([`RIMS`]) and the place along that side, 0 to 1. `None` for the middle itself.
fn rim_place(s: f32, a: f32, b: f32) -> Option<(f32, usize, f32)> {
    let (u, v) = (2.0 * a / s - 1.0, 2.0 * b / s - 1.0);
    let out = u.abs().max(v.abs());
    if out == 0.0 {
        return None;
    }
    let (side, along) = match (u.abs() >= v.abs(), u > 0.0, v > 0.0) {
        (true, false, _) => (0, v),
        (true, true, _) => (1, v),
        (false, _, false) => (2, u),
        (false, _, true) => (3, u),
    };
    Some((out, side, 0.5 * (along / out + 1.0)))
}

/// The value at `(a, b)` steps in a square of `s` of a fan through its corners (nw, ne, sw, se) and its middle.
fn fan_value(corners: [Vec3; 4], middle: Vec3, s: f32, a: f32, b: f32) -> Vec3 {
    let Some((out, side, along)) = rim_place(s, a, b) else {
        return middle;
    };
    let [from, to] = RIMS[side].map(|c| corners[c]);
    middle.lerp(from.lerp(to, along), out)
}

/// The lowest and the highest the rim of a square of `s` steps can come to be drawn at every step of its sides ([`RIMS`]). The squares beside it add
/// vertices of their own to it, any of them, and each keeps to `off` (under, over) itself, but for the vertices that are `free`.
fn rim_range(
    s: u32,
    off: [f32; 2],
    height: impl Fn(u32, u32) -> f32,
    free: impl Fn(u32, u32) -> bool,
) -> [Vec<[f32; 2]>; 4] {
    std::array::from_fn(|side| {
        let place = |t: u32| match side {
            0 => (0, t),
            1 => (s, t),
            2 => (t, 0),
            _ => (t, s),
        };
        let h: Vec<f32> = (0..=s).map(|t| height(place(t).0, place(t).1)).collect();
        let chord =
            |i: usize, j: usize, t: usize| h[i] + (h[j] - h[i]) * (t - i) as f32 / (j - i) as f32;
        let last = h.len() - 1;
        if (0..=last).all(|t| (h[t] - chord(0, last, t)).abs() < FLAT_M) {
            return h.iter().map(|&h| [h, h]).collect();
        }
        (0..=last)
            .map(|t| {
                let (mut lo, mut hi) = (h[t], h[t]);
                for (i, j) in (0..t).flat_map(|i| (t + 1..=last).map(move |j| (i, j))) {
                    let on = chord(i, j, t);
                    (lo, hi) = (lo.min(on), hi.max(on));
                }
                let (x, z) = place(t as u32);
                match free(x, z) {
                    true => [lo, hi],
                    false => [lo.max(h[t] - off[0]), hi.min(h[t] + off[1])],
                }
            })
            .collect()
    })
}

impl Squares {
    /// `value` is the height (x) and what else must lie on the fan (the normal's x and z) at a vertex of the grid; `under` the height a
    /// vertex need only stay below, because water hides it. `off_m`: how far under and over the heights it may be drawn.
    fn cut(
        size: (u32, u32),
        off_m: [f32; 2],
        value: impl Fn(u32, u32) -> Vec3,
        under: impl Fn(u32, u32) -> Option<f32>,
    ) -> Squares {
        let mut side = vec![1_u8; (size.0 * size.1) as usize];
        let mut large = Vec::new();
        for s in [32, 16, 8, 4, 2] {
            for (x, z) in (0..size.1 / s).flat_map(|z| (0..size.0 / s).map(move |x| (x * s, z * s)))
            {
                if side[(z * size.0 + x) as usize] > 1 {
                    continue;
                }
                let corners = [(0, 0), (s, 0), (0, s), (s, s)].map(|(a, b)| value(x + a, z + b));
                let middle = value(x + s / 2, z + s / 2);
                let fits = |a: u32, b: u32| {
                    let drawn = fan_value(corners, middle, s as f32, a as f32, b as f32);
                    if let Some(top) = under(x + a, z + b) {
                        return drawn.x < top;
                    }
                    let d = drawn - value(x + a, z + b);
                    let lit = d.y.abs().max(d.z.abs()) <= LIT_ENOUGH;
                    -d.x <= off_m[0] && d.x <= off_m[1] && lit
                };
                if !(0..=s).all(|b| (0..=s).all(|a| fits(a, b))) {
                    continue;
                }
                // And with a rim that is not straight, because a square beside it has vertices there.
                if off_m[1] > FLAT_M {
                    let height = |a: u32, b: u32| value(x + a, z + b).x;
                    let rims = rim_range(s, off_m, height, |a, b| under(x + a, z + b).is_some());
                    let fits = |a: u32, b: u32| {
                        let Some((out, side, along)) = rim_place(s as f32, a as f32, b as f32)
                        else {
                            return true;
                        };
                        let (t, rim) = (along * s as f32, &rims[side]);
                        let next = rim[(t.ceil() as usize).min(rim.len() - 1)];
                        let of = |k: usize| {
                            let rim = rim[t as usize][k];
                            let rim = rim + (next[k] - rim) * t.fract();
                            middle.x + (rim - middle.x) * out
                        };
                        match under(x + a, z + b) {
                            Some(top) => of(1) < top,
                            None => {
                                let h = height(a, b);
                                h - of(0) <= off_m[0] && of(1) - h <= off_m[1]
                            }
                        }
                    };
                    if !(1..s).all(|b| (1..s).all(|a| fits(a, b))) {
                        continue;
                    }
                }
                for row in 0..s {
                    let at = ((z + row) * size.0 + x) as usize;
                    side[at..at + s as usize].fill(s as u8);
                }
                let same = |c: &Vec3| (*c - middle).abs().max_element() < FLAT_M;
                large.push((x, z, s, corners.iter().all(same)));
            }
        }
        let row = size.0 + 1;
        let vertices = 0..row * (size.1 + 1);
        Squares {
            size,
            side,
            large,
            heights: vertices.map(|i| value(i % row, i / row).x).collect(),
        }
    }

    /// The side of the square the step `(x, z)` lies in.
    fn side_at(&self, x: i64, z: i64) -> Option<i64> {
        let (w, h) = (i64::from(self.size.0), i64::from(self.size.1));
        let inside = (0..w).contains(&x) && (0..h).contains(&z);
        inside.then(|| i64::from(self.side[(z * w + x) as usize]))
    }

    /// The triangles of the squares of more than one step that `keep` (corner, side) says yes to.
    fn fans(&self, keep: &dyn Fn(u32, u32, u32) -> bool, out: &mut Vec<u32>) {
        let row = i64::from(self.size.0) + 1;
        let mut rim: Vec<u32> = Vec::new();
        for &(x, z, s, plane) in self.large.iter().filter(|q| keep(q.0, q.1, q.2)) {
            let (x, z, s) = (i64::from(x), i64::from(z), i64::from(s));
            // Round the square from its north-west corner, counter-clockwise from above: a corner, or a vertex between two at which a
            // square of the neighbour begins. The neighbour in the next chunk is not known here: there every vertex that is not on the
            // straight line between the corners counts, so both chunks have the same border.
            rim.clear();
            let height = |x: i64, z: i64| self.heights[(z * row + x) as usize];
            let bends = |at: [i64; 2], from: [i64; 2], to: [i64; 2], t: i64| {
                let (a, b) = (height(from[0], from[1]), height(to[0], to[1]));
                (height(at[0], at[1]) - (a + (b - a) * t as f32 / s as f32)).abs() > FLAT_M
            };
            let begins = |x: i64, z: i64, v: i64| self.side_at(x, z).map(|n| v % n == 0);
            let mut go = |t: i64, vx: i64, vz: i64, beside: bool| {
                if t == 0 || beside {
                    rim.push((vz * row + vx) as u32);
                }
            };
            let (e, n) = (x + s, z + s);
            for t in 0..s {
                let bent = || bends([x, z + t], [x, z], [x, n], t);
                go(
                    t,
                    x,
                    z + t,
                    begins(x - 1, z + t, z + t).unwrap_or_else(bent),
                );
            }
            for t in 0..s {
                let bent = || bends([x + t, n], [x, n], [e, n], t);
                go(t, x + t, n, begins(x + t, n, x + t).unwrap_or_else(bent));
            }
            for t in 0..s {
                let bent = || bends([e, n - t], [e, n], [e, z], t);
                go(t, e, n - t, begins(e, n - t, n - t).unwrap_or_else(bent));
            }
            for t in 0..s {
                let bent = || bends([e - t, z], [e, z], [x, z], t);
                go(
                    t,
                    e - t,
                    z,
                    begins(e - t, z - 1, e - t).unwrap_or_else(bent),
                );
            }
            if plane && rim.len() == 4 {
                out.extend_from_slice(&[rim[0], rim[1], rim[2], rim[0], rim[2], rim[3]]);
                continue;
            }
            let middle = ((z + s / 2) * row + x + s / 2) as u32;
            for k in 0..rim.len() {
                out.extend_from_slice(&[middle, rim[k], rim[(k + 1) % rim.len()]]);
            }
        }
    }
}

/// The triangles of the surface of the water of a level (WP11.19c): over every step that may hold some of it and is no deck. Those that are open
/// water come first; how many indices they are.
fn water_triangles(
    bed: &WaterBed,
    origin: (u32, u32),
    step: u32,
    size: (u32, u32),
) -> (Vec<u32>, usize) {
    let holds = |x: u32, z: u32, s: u32| {
        let (x0, z0) = (origin.0 + x * step, origin.1 + z * step);
        let end = s * step;
        let mut wet = (0..=end).flat_map(|b| (0..=end).map(move |a| (x0 + a, z0 + b)));
        let mut under = (0..end).flat_map(|b| (0..end).map(move |a| (x0 + a, z0 + b)));
        wet.any(|(x, z)| bed.line().at(x as f32, z as f32) > -WATER_OVER_M)
            && !under.all(|(x, z)| bed.is_deck(x as usize, z as usize))
    };
    let row = size.0 + 1;
    // Per vertex whether all round it, as far as the next ones, is open water.
    let open: Vec<bool> = (0..row * (size.1 + 1))
        .map(|k| {
            let at = [origin.0 + k % row * step, origin.1 + k / row * step].map(i64::from);
            let s = i64::from(step);
            bed.is_open(at.map(|v| v - s), at.map(|v| v + s))
        })
        .collect();
    let top = |i: u32, j: u32| {
        let (x, z) = (origin.0 + i * step, origin.1 + j * step);
        // A square is not merged over the border of the open water.
        let class = f32::from(u8::from(open[(j * row + i) as usize]));
        Vec3::new(bed.top_height(i64::from(x), i64::from(z)), class, 0.0)
    };
    let squares = Squares::cut(size, [FLAT_M; 2], top, |_, _| None);
    let is_open = |x: u32, z: u32, s: u32| {
        (z..=z + s).all(|j| (x..=x + s).all(|i| open[(j * row + i) as usize]))
    };
    let mut out = Vec::new();
    let mut open_water = 0;
    for of_open in [true, false] {
        let keep = |x: u32, z: u32, s: u32| is_open(x, z, s) == of_open && holds(x, z, s);
        squares.fans(&keep, &mut out);
        for (i, j) in (0..size.1).flat_map(|j| (0..size.0).map(move |i| (i, j))) {
            if squares.side_at(i.into(), j.into()) == Some(1) && keep(i, j, 1) {
                let a = j * row + i;
                let corner = [a, a + 1, a + row, a + row + 1];
                let nw_se = diagonal_nw_se(origin.0 + i * step, origin.1 + j * step);
                out.extend(cell_triangles(nw_se).iter().flatten().map(|&c| corner[c]));
            }
        }
        if of_open {
            open_water = out.len();
        }
    }
    (out, open_water)
}

/// The edges of `triangles` that lie along a side of the grid, `tops` its vertices in order: each as a pair of places in `tops`, the lower first.
fn edges_along(tops: &[u32], triangles: &[u32]) -> Vec<(usize, usize)> {
    let place = |v: u32| tops.binary_search(&v).ok();
    let mut out = Vec::new();
    for t in triangles.chunks_exact(3) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if let (Some(a), Some(b)) = (place(a), place(b)) {
                out.push((a.min(b), a.max(b)));
            }
        }
    }
    out
}

/// How far over the line of the shore the water of the shader may reach, with the softness of its edge in a pixel of a metre.
const WATER_OVER_M: f32 = 1.5;

struct SkirtPlan {
    enabled: bool,
    neighbour: [bool; 4],
    side_min: [f32; 4],
}

/// Largest `|full - lod|` over one coarse cell. `full` is the `(s+1)^2` grid
/// of full-detail corner heights of the cell (row-major), `nw_se` the coarse
/// diagonal and `origin_even` the parity of the cell's first full-detail cell
/// (which fixes the diagonal of every full-detail cell inside).
fn coarse_cell_error(full: &[f64], s: usize, nw_se: bool, origin_even: bool) -> f64 {
    let w = s + 1;
    let corners = [full[0], full[s], full[s * w], full[s * w + s]];
    let sf = s as f64;
    let mut error = 0.0_f64;
    for b in 0..=s {
        for a in 0..=s {
            let lod = cell_surface(corners, a as f64 / sf, b as f64 / sf, nw_se);
            error = error.max((full[b * w + a] - lod).abs());
        }
    }
    // The difference of two piecewise linear surfaces peaks at a vertex of
    // their common refinement. Besides the lattice points that is where the
    // coarse diagonal crosses a full-detail diagonal: the cell centre.
    for k in 0..s {
        let (a, b) = if nw_se { (k, k) } else { (k, s - 1 - k) };
        let c = [
            full[b * w + a],
            full[b * w + a + 1],
            full[(b + 1) * w + a],
            full[(b + 1) * w + a + 1],
        ];
        let fine_nw_se = origin_even == (a + b).is_multiple_of(2);
        let fine = cell_surface(c, 0.5, 0.5, fine_nw_se);
        let lod = cell_surface(corners, (a as f64 + 0.5) / sf, (b as f64 + 0.5) / sf, nw_se);
        error = error.max((fine - lod).abs());
    }
    error
}

fn build_level(
    map: Relief<'_>,
    origin: (u32, u32),
    cells: (u32, u32),
    level: u8,
    skirts: &SkirtPlan,
    decks: &[[TerrainVertex; 4]],
) -> LodMesh {
    let step = 1_u32 << level;
    let (cw, ch) = (cells.0 / step, cells.1 / step);
    let (gw, gh) = (cw + 1, ch + 1);
    let mut vertices = Vec::with_capacity((gw * gh) as usize);
    for j in 0..gh {
        for i in 0..gw {
            let (gx, gz) = (origin.0 + i * step, origin.1 + j * step);
            vertices.push(TerrainVertex {
                position: [
                    gx as f32,
                    map.height(i64::from(gx), i64::from(gz)),
                    gz as f32,
                ],
                normal: map.normal(i64::from(gx), i64::from(gz), i64::from(step)),
                lod: u32::from(level),
            });
        }
    }

    let s = step as usize;
    let mut full = vec![0.0_f64; (s + 1) * (s + 1)];
    let mut surface = Vec::with_capacity((cw * ch * 6) as usize);
    let mut error = 0.0_f64;
    let squares = map.bed.map(|bed| {
        let off = match level {
            0 => [FLAT_ENOUGH_M, OVER_GROUND_M],
            _ => [FLAT_M; 2],
        };
        let value = |i: u32, j: u32| {
            let v = &vertices[(j * gw + i) as usize];
            Vec3::new(v.position[1], v.normal[0], v.normal[2])
        };
        let under = |i: u32, j: u32| {
            let (x, z) = (origin.0 + i * step, origin.1 + j * step);
            let hidden = bed.line().at(x as f32, z as f32) > HIDDEN_FROM_M;
            hidden.then(|| bed.top_height(i64::from(x), i64::from(z)) - UNDER_M)
        };
        Squares::cut((cw, ch), off, value, under)
    });
    if let Some(squares) = &squares {
        squares.fans(&|_, _, _| true, &mut surface);
    }
    for j in 0..ch {
        for i in 0..cw {
            let (gx0, gz0) = (origin.0 + i * step, origin.1 + j * step);
            let parity = diagonal_nw_se(gx0, gz0);
            let nw_se = if level == 0 {
                parity
            } else {
                for b in 0..=s {
                    for a in 0..=s {
                        full[b * (s + 1) + a] = f64::from(
                            map.height(i64::from(gx0) + a as i64, i64::from(gz0) + b as i64),
                        );
                    }
                }
                let e_nw_se = coarse_cell_error(&full, s, true, parity);
                let e_ne_sw = coarse_cell_error(&full, s, false, parity);
                let pick = if (e_nw_se - e_ne_sw).abs() < 1e-12 {
                    parity
                } else {
                    e_nw_se < e_ne_sw
                };
                error = error.max(if pick { e_nw_se } else { e_ne_sw });
                pick
            };
            // In a square of more than one step it is drawn already.
            let square = squares.as_ref().and_then(|s| s.side_at(i.into(), j.into()));
            if square.is_some_and(|side| side > 1) {
                continue;
            }
            let a = j * gw + i;
            let corner = [a, a + 1, a + gw, a + gw + 1];
            for tri in cell_triangles(nw_se) {
                surface.extend(tri.iter().map(|&c| corner[c]));
            }
        }
    }

    // The dry land last: it is drawn without the code for shores and bridges.
    let mut dry_from = surface.len();
    if let Some(bed) = map.bed {
        let corners = &vertices;
        let dry = |t: &&[u32]| {
            let of = |k: usize| {
                t.iter()
                    .map(move |&i| corners[i as usize].position[k] as i64)
            };
            let ends = |k: usize| (of(k).fold(i64::MAX, i64::min), of(k).fold(0, i64::max));
            let ((x0, x1), (z0, z1)) = (ends(0), ends(2));
            bed.is_dry([x0, z0], [x1, z1])
        };
        let (land, mut ordered): (Vec<&[u32]>, Vec<&[u32]>) =
            surface.chunks_exact(3).partition(dry);
        dry_from = ordered.len() * 3;
        ordered.extend(land);
        surface = ordered.concat();
    }
    let (mut water, open_water) = map.bed.map_or((Vec::new(), 0), |b| {
        water_triangles(b, origin, step, (cw, ch))
    });
    let water_surface = water.len();
    let mut skirt = Vec::new();
    let mut skirt_bottom = [None; 4];
    if skirts.enabled {
        for side in Side::ALL {
            if !skirts.neighbour[side.index()] {
                continue;
            }
            let bottom = skirts.side_min[side.index()] - SKIRT_MARGIN;
            skirt_bottom[side.index()] = Some(bottom);
            // Upper vertices along the side, in increasing x (north, south)
            // or increasing z (west, east).
            let tops: Vec<u32> = match side {
                Side::North => (0..gw).collect(),
                Side::South => (0..gw).map(|i| (gh - 1) * gw + i).collect(),
                Side::West => (0..gh).map(|j| j * gw).collect(),
                Side::East => (0..gh).map(|j| j * gw + gw - 1).collect(),
            };
            let base = vertices.len() as u32;
            for &t in &tops {
                let v = vertices[t as usize];
                vertices.push(TerrainVertex {
                    position: [v.position[0], bottom, v.position[2]],
                    ..v
                });
            }
            let hang = |from: usize, to: usize, out: &mut Vec<u32>| {
                let (t0, t1) = (tops[from], tops[to]);
                let (b0, b1) = (base + from as u32, base + to as u32);
                // Outward facing: north and east are the mirror of south and west.
                if matches!(side, Side::North | Side::East) {
                    out.extend_from_slice(&[t0, b1, b0, t0, t1, b1]);
                } else {
                    out.extend_from_slice(&[t0, b0, b1, t0, b1, t1]);
                }
            };
            if map.bed.is_none() {
                (1..tops.len()).for_each(|k| hang(k - 1, k, &mut skirt));
                continue;
            }
            // Merged squares leave corners out, and the next chunk others than this one. From edge to edge of its own surface the skirt leaves no
            // sample between the two, whatever the edge of the next chunk is rounded to. Bed and water have skirts of their own.
            for (a, b) in edges_along(&tops, &surface) {
                hang(a, b, &mut skirt);
            }
            for (a, b) in edges_along(&tops, &water[..water_surface]) {
                hang(a, b, &mut water);
            }
        }
    }

    let mut deck = Vec::with_capacity(decks.len() * 6);
    for quad in decks {
        let [x, _, z] = quad[0].position;
        let base = vertices.len() as u32;
        vertices.extend(quad.map(|v| TerrainVertex {
            lod: u32::from(level),
            ..v
        }));
        for tri in cell_triangles(diagonal_nw_se(x as u32, z as u32)) {
            deck.extend(tri.iter().map(|&c| base + c as u32));
        }
    }

    LodMesh {
        level,
        step,
        grid: (gw, gh),
        vertices,
        surface,
        dry_from,
        skirt,
        deck,
        water,
        open_water,
        skirt_bottom,
        // Round up, so the f32 stays an upper bound.
        error: if level == 0 {
            0.0
        } else {
            (error as f32).next_up()
        },
    }
}

/// All chunk meshes of a map packed for one vertex buffer and one index
/// buffer. Indices are absolute (`u32`, no base vertex), and the index
/// ranges are laid out level by level, chunk by chunk (`ranges[level][chunk]`
/// are consecutive), so a row of chunks drawn at the same level is one
/// contiguous range: one draw call.
#[derive(Clone, Debug)]
pub struct PackedTerrain {
    pub vertices: Vec<TerrainVertex>,
    pub indices: Vec<u32>,
    /// `ranges[level][chunk]`: the index range (deck, surface and skirt, the dry land last) of a
    /// chunk at a level; empty if the chunk does not have that level.
    pub ranges: Vec<Vec<Range<u32>>>,
    /// Where in each of those the dry land begins ([`LodMesh::dry_from`]).
    pub dry_from: Vec<Vec<u32>>,
    /// The same for the surface of the water over a bed, which has indices of its own; empty without a bed. The open water apart
    /// ([`LodMesh::open_water`]).
    pub water: Vec<u32>,
    pub open_ranges: Vec<Vec<Range<u32>>>,
    pub water_ranges: Vec<Vec<Range<u32>>>,
}

/// Pack a [`TerrainMesh`] (see [`PackedTerrain`]).
pub fn pack(mesh: &TerrainMesh) -> PackedTerrain {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut ranges = Vec::with_capacity(LOD_LEVELS);
    let mut dry_from = Vec::with_capacity(LOD_LEVELS);
    let (mut water, mut open_ranges, mut water_ranges) = (Vec::new(), Vec::new(), Vec::new());
    for level in 0..LOD_LEVELS {
        let mut per_chunk = Vec::with_capacity(mesh.chunks.len());
        let mut dry = Vec::with_capacity(mesh.chunks.len());
        let mut bases = Vec::with_capacity(mesh.chunks.len());
        for chunk in &mesh.chunks {
            let start = indices.len() as u32;
            let base = vertices.len() as u32;
            bases.push(base);
            let mut land = start;
            if let Some(lod) = chunk.levels.get(level) {
                vertices.extend_from_slice(&lod.vertices);
                // The decks first: the bed under them is then never worked out.
                let (shore, dry) = lod.surface.split_at(lod.dry_from);
                let wet = lod.deck.iter().chain(shore).chain(&lod.skirt);
                indices.extend(wet.map(|&i| base + i));
                land = indices.len() as u32;
                indices.extend(dry.iter().map(|&i| base + i));
            }
            per_chunk.push(start..indices.len() as u32);
            dry.push(land);
        }
        ranges.push(per_chunk);
        dry_from.push(dry);
        for (open, ranges) in [(true, &mut open_ranges), (false, &mut water_ranges)] {
            let of_level = mesh.chunks.iter().zip(&bases).map(|(chunk, base)| {
                let start = water.len() as u32;
                if let Some(lod) = chunk.levels.get(level) {
                    let (first, rest) = lod.water.split_at(lod.open_water);
                    let part = if open { first } else { rest };
                    water.extend(part.iter().map(|i| base + i));
                }
                start..water.len() as u32
            });
            ranges.push(of_level.collect());
        }
    }
    PackedTerrain {
        vertices,
        indices,
        ranges,
        dry_from,
        water,
        open_ranges,
        water_ranges,
    }
}

/// The surface of the water for every vertex of [`pack`] of a mesh made on `bed`, drawn with [`PackedTerrain::water`]: on the water where there
/// is any, on the bank where the bed comes out of it, on the top of a deck. The skirts reach no further down than closes the seams:
/// water laid over water would show.
pub fn water_surface(mesh: &TerrainMesh, bed: &WaterBed) -> Vec<TerrainVertex> {
    let mut out: Vec<TerrainVertex> = Vec::new();
    for level in 0..LOD_LEVELS {
        for lod in mesh.chunks.iter().filter_map(|c| c.levels.get(level)) {
            let surface = (lod.grid.0 * lod.grid.1) as usize;
            let decks = lod
                .deck
                .iter()
                .min()
                .map_or(lod.vertices.len(), |&i| i as usize);
            out.extend(lod.vertices.iter().enumerate().map(|(i, v)| {
                let [x, y, z] = v.position;
                let top = bed.top_height(x as i64, z as i64);
                let y = match i {
                    _ if i < surface => top,
                    _ if i < decks => top - WATER_SKIRT_M,
                    _ => y,
                };
                TerrainVertex {
                    position: [x, y, z],
                    ..*v
                }
            }));
        }
    }
    out
}

/// How far the skirts of the water reach down, metres.
const WATER_SKIRT_M: f32 = 0.02;

// ---------------------------------------------------------------------------
// Procedural material textures
// ---------------------------------------------------------------------------

pub(crate) fn hash(seed: u32, x: u32, y: u32) -> u32 {
    let mut h = seed ^ x.wrapping_mul(0x85eb_ca6b) ^ y.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

/// Tileable value noise in `0..1`: `period` lattice points across the
/// texture, wrapping so opposite edges match.
pub(crate) fn tile_noise(seed: u32, u: f32, v: f32, period: u32) -> f32 {
    let (x, y) = (u * period as f32, v * period as f32);
    let (x0, y0) = (x.floor(), y.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (s(x - x0), s(y - y0));
    let at = |ix: i64, iy: i64| {
        let p = i64::from(period);
        (hash(seed, ix.rem_euclid(p) as u32, iy.rem_euclid(p) as u32) >> 8) as f32 / 16_777_216.0
    };
    let (ix, iy) = (x0 as i64, y0 as i64);
    let (a, b, c, d) = (
        at(ix, iy),
        at(ix + 1, iy),
        at(ix, iy + 1),
        at(ix + 1, iy + 1),
    );
    (a + (b - a) * fx) * (1.0 - fy) + (c + (d - c) * fx) * fy
}

pub(crate) fn name_hash(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// Base color (sRGB), contrast of the pattern and whether the pattern is
/// ridged (cracks) for a material name. Names that are not known get a
/// color derived from the name, so any map renders.
fn material_style(name: &str) -> ([u8; 3], f32, bool) {
    match name {
        "grass" => ([74, 128, 52], 0.30, false),
        "dirt" => ([128, 94, 62], 0.28, false),
        "rock" => ([122, 120, 116], 0.34, true),
        "sand" => ([204, 182, 128], 0.14, false),
        "dark_ground" => ([62, 54, 48], 0.26, false),
        other => {
            let h = name_hash(other);
            (
                [
                    64 + (h & 0x7f) as u8,
                    64 + ((h >> 8) & 0x7f) as u8,
                    64 + ((h >> 16) & 0x7f) as u8,
                ],
                0.25,
                false,
            )
        }
    }
}

/// RGBA8 sRGB pixels of one tileable material texture,
/// [`TEXTURE_SIZE`] x [`TEXTURE_SIZE`], mip level 0.
pub fn material_texture(name: &str) -> Vec<u8> {
    let (base, contrast, ridged) = material_style(name);
    let seed = name_hash(name);
    let n = TEXTURE_SIZE;
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let coarse = tile_noise(seed, u, v, 4);
            let medium = tile_noise(seed ^ 1, u, v, 16);
            let fine = tile_noise(seed ^ 2, u, v, 64);
            let mut t = 0.45 * coarse + 0.35 * medium + 0.20 * fine;
            if ridged {
                let r = 1.0 - (2.0 * tile_noise(seed ^ 3, u, v, 8) - 1.0).abs();
                t = 0.6 * t + 0.4 * r * r;
            }
            let k = 1.0 + (t - 0.5) * 2.0 * contrast;
            for c in base {
                out.push((f32::from(c) * k).clamp(0.0, 255.0).round() as u8);
            }
            out.push(255);
        }
    }
    out
}

/// Box-filtered mip chain of an RGBA8 square texture, level 0 first, down to
/// 1x1.
pub fn mip_chain(level0: Vec<u8>, size: u32) -> Vec<Vec<u8>> {
    let mut levels = vec![level0];
    let mut s = size;
    while s > 1 {
        let prev = levels.last().expect("non-empty");
        let half = s / 2;
        let mut next = Vec::with_capacity((half * half * 4) as usize);
        for y in 0..half {
            for x in 0..half {
                for ch in 0..4 {
                    let at = |dx: u32, dy: u32| {
                        u32::from(prev[(((2 * y + dy) * s + 2 * x + dx) * 4 + ch) as usize])
                    };
                    next.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
                }
            }
        }
        levels.push(next);
        s = half;
    }
    levels
}

#[cfg(test)]
pub(crate) mod tests;
