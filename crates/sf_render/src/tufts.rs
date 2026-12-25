//! Grass tufts on the grass family, the CPU side (WP11.11j2, `docs/rules/terrain.md` "Grass tufts"):
//! the atlas set with its mips, the scatter over a map, the structures that hide tufts, the choice of
//! the chunks drawn in a frame, and the CPU copy of the shader's fade. The GPU side is `tufts_gpu`,
//! the shader `assets/shaders/tufts.wgsl`, the numbers `terrain_look.ron` `tufts`.
//!
//! Presentation only: nothing here reaches `sf_sim`. The scatter is an integer hash of the seed and
//! the metre, so the same map always gets the same tufts.

use std::ops::Range;
use std::path::{Component, Path};

use glam::{Mat4, Vec3};
use serde::Deserialize;
use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;
use sf_data::terrain_weights::{Layer, WeightMask};
use sf_math::Rng;
use sf_math::hash::Fnv1a64;

use crate::frustum::{Aabb, Frustum};
use crate::ground::map_height;
use crate::terrain_look::TuftLook;
use crate::texture::{BaseTexture, MipLevel};

/// Pictures in the atlas; the three cell bits of an instance hold one of them.
pub const TUFT_CELLS: usize = 8;

/// Side of an atlas cell and of a layer of the texture array, texels.
pub const CELL_SIDE: u32 = 256;

/// Atlas cells in a row.
const COLUMNS: u32 = 4;

/// The names the manifest must have, in the order of the atlas cells.
pub const CELL_NAMES: [&str; TUFT_CELLS] = [
    "green_a", "green_b", "green_c", "dry_a", "dry_b", "mixed", "stones_a", "stones_b",
];

const GREEN: [u32; 3] = [0, 1, 2];
const DRY: [u32; 2] = [3, 4];
const MIXED: [u32; 1] = [5];
const STONES: [u32; 2] = [6, 7];

/// The smallest mip level the coverage guard works on: under 8 texels a card is a pixel or two on the
/// screen and one texel is more than a percent of the picture.
const GUARD_MIN_SIDE: u32 = 8;

/// What a cell of the atlas shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum TuftKind {
    Grass,
    Dry,
    Stones,
}

/// One cell of `tufts_manifest.ron`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestCell {
    pub name: String,
    pub kind: TuftKind,
    /// x, y, w, h of the picture in the atlas, texels.
    pub rect: (u32, u32, u32, u32),
    /// Width and height of the card on the ground.
    pub world_mm: (u32, u32),
    /// The atlas row of the ground line.
    pub root_v: u32,
    /// Weight of the card's top vertices in the sway, percent.
    pub sway_top_pct: u32,
    /// Texels of the rect with alpha >= 128, percent.
    pub coverage_pct: u32,
}

/// Parsed `assets/terrain/tufts/tufts_manifest.ron`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuftManifest {
    pub file: String,
    pub size: (u32, u32),
    pub cells: Vec<ManifestCell>,
}

impl TuftManifest {
    /// Parse and check: the eight named cells in order, each inside its own 256 texel square.
    pub fn from_ron(text: &str) -> Result<Self, String> {
        let m: Self = ron::from_str(text).map_err(|e| format!("tuft manifest: {e}"))?;
        check_rel_path(&m.file)?;
        let rows = TUFT_CELLS as u32 / COLUMNS;
        if m.size != (CELL_SIDE * COLUMNS, CELL_SIDE * rows) {
            return Err(format!("tuft manifest: unexpected size {:?}", m.size));
        }
        let names: Vec<&str> = m.cells.iter().map(|c| c.name.as_str()).collect();
        if names != CELL_NAMES {
            return Err(format!(
                "tuft manifest: cells {names:?}, want {CELL_NAMES:?}"
            ));
        }
        for (i, c) in m.cells.iter().enumerate() {
            let (x, y) = cell_origin(i as u32);
            let (rx, ry, rw, rh) = c.rect;
            let inside = rx >= x
                && ry >= y
                && rw > 0
                && rh > 0
                && rx.saturating_add(rw) <= x + CELL_SIDE
                && ry.saturating_add(rh) <= y + CELL_SIDE;
            if !inside || c.root_v < ry || c.root_v >= ry + rh {
                return Err(format!(
                    "tuft manifest: {}: the rect or the ground line is outside its cell",
                    c.name
                ));
            }
            if c.world_mm.0 == 0
                || c.world_mm.1 == 0
                || c.sway_top_pct > 100
                || !(1..=100).contains(&c.coverage_pct)
            {
                return Err(format!(
                    "tuft manifest: {}: size, sway or coverage out of range",
                    c.name
                ));
            }
        }
        Ok(m)
    }
}

fn check_rel_path(path: &str) -> Result<(), String> {
    if path.is_empty()
        || !Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(format!(
            "tuft manifest: path '{path}' must be relative with normal components only"
        ));
    }
    Ok(())
}

/// Top left texel of atlas cell `i`.
fn cell_origin(i: u32) -> (u32, u32) {
    (i % COLUMNS * CELL_SIDE, i / COLUMNS * CELL_SIDE)
}

/// One tuft picture, ready to draw.
#[derive(Clone, Debug)]
pub struct TuftCell {
    pub name: String,
    pub kind: TuftKind,
    /// Width and height of the card on the ground at scale 1, metres.
    pub size_m: [f32; 2],
    /// The picture in its layer: u0, v0 (top), u1, v1 (ground line), 0..1.
    pub uv: [f32; 4],
    /// Weight of the top vertices in the sway, 0..1.
    pub sway_top: f32,
    /// Share of the whole layer (border included) with alpha >= 128 that every mip must keep.
    pub coverage: f32,
    /// The cell cut out of the atlas, [`CELL_SIDE`] square, sRGB with straight alpha.
    pub picture: BaseTexture,
}

/// The loaded tuft atlas: one [`TuftCell`] per layer of the texture array.
#[derive(Clone, Debug)]
pub struct TuftSet {
    pub cells: Vec<TuftCell>,
}

impl TuftSet {
    /// Load `manifest_rel` (relative to `asset_root`) and the atlas beside it.
    pub fn load(asset_root: &Path, manifest_rel: &str) -> Result<Self, String> {
        check_rel_path(manifest_rel)?;
        let path = asset_root.join(manifest_rel);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{manifest_rel}: {e}"))?;
        let manifest = TuftManifest::from_ron(&text)?;
        let file = path.parent().unwrap_or(asset_root).join(&manifest.file);
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", manifest.file))?;
        let atlas = BaseTexture::decode(&bytes, Some("image/png"))
            .map_err(|e| format!("{}: {e}", manifest.file))?;
        Self::from_parts(&manifest, &atlas)
    }

    /// Cut the atlas into its cells.
    pub fn from_parts(manifest: &TuftManifest, atlas: &BaseTexture) -> Result<Self, String> {
        if (atlas.width(), atlas.height()) != manifest.size {
            return Err(format!(
                "{}: {}x{}, the manifest says {:?}",
                manifest.file,
                atlas.width(),
                atlas.height(),
                manifest.size
            ));
        }
        let mut cells = Vec::with_capacity(TUFT_CELLS);
        for (i, c) in manifest.cells.iter().enumerate() {
            let (x, y) = cell_origin(i as u32);
            let mut rgba = Vec::with_capacity((CELL_SIDE * CELL_SIDE * 4) as usize);
            for row in y..y + CELL_SIDE {
                let at = ((row * atlas.width() + x) * 4) as usize;
                rgba.extend_from_slice(&atlas.rgba()[at..at + (CELL_SIDE * 4) as usize]);
            }
            let side = CELL_SIDE as f32;
            let (rx, ry, rw, rh) = c.rect;
            let rect_share = (rw * rh) as f32 / (side * side);
            cells.push(TuftCell {
                name: c.name.clone(),
                kind: c.kind,
                size_m: [c.world_mm.0 as f32 / 1000.0, c.world_mm.1 as f32 / 1000.0],
                // The card's bottom edge is the lower edge of the ground line's row.
                uv: [
                    (rx - x) as f32 / side,
                    (ry - y) as f32 / side,
                    (rx - x + rw) as f32 / side,
                    (c.root_v + 1 - y) as f32 / side,
                ],
                sway_top: c.sway_top_pct as f32 / 100.0,
                // One point under the manifest's rounded percentage.
                coverage: (c.coverage_pct - 1) as f32 / 100.0 * rect_share,
                picture: BaseTexture::from_rgba(CELL_SIDE, CELL_SIDE, rgba)
                    .map_err(|e| format!("{}: {e}", c.name))?,
            });
        }
        Ok(Self { cells })
    }

    /// GPU bytes of the texture array with its mips.
    pub fn gpu_bytes(&self) -> u64 {
        self.cells.iter().map(|c| c.picture.gpu_bytes()).sum()
    }

    /// The tallest and the widest card at scale 1, metres.
    fn largest_card(&self) -> (f32, f32) {
        self.cells.iter().fold((0.0, 0.0), |(h, w), c| {
            (f32::max(h, c.size_m[1]), f32::max(w, c.size_m[0]))
        })
    }
}

/// Share of the texels of a level with alpha >= 128.
pub fn coverage_of(level: &MipLevel) -> f32 {
    let on = level.rgba.chunks_exact(4).filter(|p| p[3] >= 128).count();
    on as f32 / (level.width * level.height) as f32
}

/// The mips of a tuft picture: colour averaged in linear light, and the alpha of every level down to 8
/// texels raised where averaging left fewer than `coverage` of its texels at 128 or more (thin blades
/// would otherwise vanish with distance).
pub fn guarded_mips(picture: &BaseTexture, coverage: f32) -> Vec<MipLevel> {
    let mut levels = picture.mip_chain();
    for level in levels.iter_mut().skip(1) {
        if level.width < GUARD_MIN_SIDE || coverage_of(level) >= coverage {
            continue;
        }
        let texels = (level.width * level.height) as usize;
        let need = ((coverage * texels as f32).ceil() as usize).clamp(1, texels);
        let mut alphas: Vec<u8> = level.rgba.chunks_exact(4).map(|p| p[3]).collect();
        alphas.sort_unstable_by(|a, b| b.cmp(a));
        // The alpha of the last texel that has to count becomes 128.
        let last = u32::from(alphas[need - 1]);
        if last == 0 {
            continue;
        }
        for p in level.rgba.chunks_exact_mut(4) {
            p[3] = (u32::from(p[3]) * 128).div_ceil(last).min(255) as u8;
        }
    }
    levels
}

/// One tuft as the shader reads it (16 bytes, `tufts.wgsl`): the root on the ground and `packed`:
/// bits 0..3 the atlas cell, 3..11 the yaw (1/256 turn), 11..19 the size between `scale_min` and
/// `scale_max`, 19..27 the fade hash, 27 hidden, 28..31 the leading ground layer ([`Layer`] order).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct TuftInstance {
    pub root: [f32; 3],
    pub packed: u32,
}

const HIDDEN: u32 = 1 << 27;

impl TuftInstance {
    pub fn cell(&self) -> u32 {
        self.packed & 7
    }

    /// The fade hash, 0 to under 1: the tuft is gone where the fade passes it.
    pub fn fade_hash(&self) -> f32 {
        ((self.packed >> 19) & 255) as f32 / 256.0
    }

    pub fn hidden(&self) -> bool {
        self.packed & HIDDEN != 0
    }

    /// Index of the leading ground layer under the tuft.
    pub fn layer(&self) -> u32 {
        self.packed >> 28
    }
}

/// A rectangle on the ground without tufts, metres, `[x, z]`, or the ellipse in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TuftBlocker {
    pub min: [f32; 2],
    pub max: [f32; 2],
    /// Only the ellipse that fits the rectangle (a crater, WP11.20c).
    pub round: bool,
}

impl TuftBlocker {
    /// The disc of `radius` round `at`.
    pub fn disc(at: [f32; 2], radius: f32) -> Self {
        Self {
            min: at.map(|v| v - radius),
            max: at.map(|v| v + radius),
            round: true,
        }
    }

    fn contains(&self, x: f32, z: f32) -> bool {
        if self.round {
            let off = |v: f32, i: usize| {
                let half = (self.max[i] - self.min[i]) * 0.5;
                (v - self.min[i] - half) / half.max(1e-6)
            };
            let (dx, dz) = (off(x, 0), off(z, 1));
            return dx * dx + dz * dz <= 1.0;
        }
        (self.min[0]..=self.max[0]).contains(&x) && (self.min[1]..=self.max[1]).contains(&z)
    }

    fn touches(&self, a: &Aabb) -> bool {
        self.min[0] <= a.max.x
            && self.max[0] >= a.min.x
            && self.min[1] <= a.max.z
            && self.max[1] >= a.min.z
    }
}

/// The instances of one square of the map.
#[derive(Clone, Debug, PartialEq)]
pub struct TuftChunk {
    pub range: Range<u32>,
    /// Everything the chunk's cards can cover.
    pub bounds: Aabb,
}

/// The tufts of a map, by chunk.
#[derive(Clone, Debug)]
pub struct TuftField {
    instances: Vec<TuftInstance>,
    chunks: Vec<TuftChunk>,
    blockers: Vec<TuftBlocker>,
    fade_until_m: f32,
    max_drawn: u32,
    /// Distance and index of the chunks of the last selection (reused).
    near: Vec<(f32, u32)>,
}

/// The random words of metre `(x, z)`: made like the weight mask's patches. The candidates of the
/// metre are drawn from it one after the other.
fn words(seed: u32, x: u32, z: u32) -> Rng {
    let mut key = Fnv1a64::new();
    key.write_u32(seed);
    key.write_u32(x);
    key.write_u32(z);
    Rng::new(key.finish())
}

/// The cores of this machine, 1 when it does not say.
fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

/// `f(0)`, `f(1)`, ... `f(n - 1)` on at most `workers` threads, collected in order: the result does not
/// depend on `workers`. This thread is one of them, so a system that refuses more only makes it slower.
fn parallel_map<T: Send>(n: usize, workers: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    parallel_map_on(n, workers, std::thread::Builder::new, f)
}

/// [`parallel_map`] with the threads made by `builder` (the tests give one that is refused).
fn parallel_map_on<T: Send>(
    n: usize,
    workers: usize,
    builder: impl Fn() -> std::thread::Builder,
    f: impl Fn(usize) -> T + Sync,
) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if i >= n {
                return done;
            }
            done.push((i, f(i)));
        }
    };
    let mut out: Vec<Option<T>> = (0..n).map(|_| None).collect();
    std::thread::scope(|scope| {
        let jobs: Vec<_> = (1..workers.min(n))
            .map_while(|_| builder().spawn_scoped(scope, work).ok())
            .collect();
        let own = work();
        let others = jobs
            .into_iter()
            .flat_map(|j| j.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
        for (i, t) in own.into_iter().chain(others) {
            out[i] = Some(t);
        }
    });
    out.into_iter().flatten().collect()
}

/// A candidate's rank is dropped at once when it is at or over this share of the range (the early cut of
/// `TuftField::scatter`): the expected number kept is this much more than `max_total`, so the exact
/// `thin` still has the lowest ranks to choose from.
const EARLY_CUT_MARGIN: f64 = 1.1;

/// How a scatter is carried out. The threads never change which tufts a map gets; the early cut only where a
/// map has much border (`a_map_of_borders_ends_under_the_cap`).
#[derive(Clone, Copy)]
struct How {
    /// False keeps every candidate until `thin`: the reference the tests compare with.
    early_cut: bool,
    /// Threads.
    workers: usize,
}

/// Which pictures stand on the metre `texel` (`[dry, earth, mud, stone]` weights) whose leading layer is
/// `layer`, and how many per square metre: `None` = none at all. Grass thins out towards bare ground
/// (`bare_from` .. `bare_until`); stones keep their own density.
fn tufts_on(look: &TuftLook, layer: Layer, texel: [u8; 4]) -> Option<(&'static [u32], f32)> {
    let d = look.density;
    let (cells, share): (&[u32], f32) = match layer {
        Layer::GrassGreen if texel[0] >= look.mixed_from => (&MIXED, d.green),
        Layer::GrassGreen => (&GREEN, d.green),
        Layer::GrassDry => (&DRY, d.dry),
        Layer::EarthCracked => (&STONES, d.stones_on_earth),
        Layer::StonePebbles => (&STONES, d.stones_on_stone),
        Layer::Mud => return None,
    };
    let mut per_m2 = look.per_m2 * share;
    if matches!(layer, Layer::GrassGreen | Layer::GrassDry) {
        let bare = (u32::from(texel[1]) + u32::from(texel[2]) + u32::from(texel[3])) as f32 / 255.0;
        per_m2 *= 1.0 - smoothstep(look.bare_from, look.bare_until, bare);
    }
    (per_m2 > 0.0).then_some((cells, per_m2))
}

const CELL_M: u32 = sf_math::render_bridge::METRES_PER_CELL as u32;

/// The gameplay cells of a map that belong to the family, and how far a point is from the others.
struct Family {
    width: i64,
    height: i64,
    member: Vec<bool>,
    /// No cell of another type within reach of any point of the cell.
    deep: Vec<bool>,
    clear_m: f32,
}

impl Family {
    fn new(map: &Map, types: &TerrainTypes, family: &[String], clear_m: f32) -> Option<Self> {
        let terrain = map.terrain()?;
        let ids: Vec<u8> = family.iter().filter_map(|n| types.id_of(n)).collect();
        let member: Vec<bool> = terrain.ids().iter().map(|id| ids.contains(id)).collect();
        let mut out = Self {
            width: i64::from(terrain.width()),
            height: i64::from(terrain.height()),
            member,
            deep: Vec::new(),
            clear_m,
        };
        let mut deep = Vec::with_capacity(out.member.len());
        for z in 0..out.height {
            for x in 0..out.width {
                deep.push(!out.around(x, z).any(|(nx, nz)| out.foreign(nx, nz)));
            }
        }
        out.deep = deep;
        Some(out)
    }

    /// The cells within `clear_m` of cell `(x, z)`, itself included.
    fn around(&self, x: i64, z: i64) -> impl Iterator<Item = (i64, i64)> {
        let reach = (self.clear_m / CELL_M as f32).ceil() as i64;
        (z - reach..=z + reach).flat_map(move |nz| (x - reach..=x + reach).map(move |nx| (nx, nz)))
    }

    /// A cell of another type; past the map's edge there is none.
    fn foreign(&self, x: i64, z: i64) -> bool {
        (0..self.width).contains(&x)
            && (0..self.height).contains(&z)
            && !self.member[(z * self.width + x) as usize]
    }

    /// The cell of metre `(x, z)`.
    fn cell_of(&self, x: u32, z: u32) -> usize {
        (z / CELL_M) as usize * self.width as usize + (x / CELL_M) as usize
    }

    /// Whether a root at `(x, z)` in cell `cell` is at least `clear_m` from every foreign cell.
    fn clear(&self, cell: usize, x: f32, z: f32) -> bool {
        if self.deep[cell] {
            return true;
        }
        let side = CELL_M as f32;
        let (cx, cz) = (cell as i64 % self.width, cell as i64 / self.width);
        !self.around(cx, cz).any(|(nx, nz)| {
            let (x0, z0) = (nx as f32 * side, nz as f32 * side);
            let dx = (x0 - x).max(x - x0 - side).max(0.0);
            let dz = (z0 - z).max(z - z0 - side).max(0.0);
            self.foreign(nx, nz) && dx * dx + dz * dz < self.clear_m * self.clear_m
        })
    }
}

impl TuftField {
    /// Scatter the tufts of `map` (its weight mask `mask`, the terrain types named in `family`).
    /// Empty without a terrain layer.
    pub fn scatter(
        map: &Map,
        types: &TerrainTypes,
        family: &[String],
        mask: &WeightMask,
        look: &TuftLook,
        set: &TuftSet,
    ) -> Self {
        let how = How {
            early_cut: true,
            workers: cores(),
        };
        Self::scatter_with(map, types, family, mask, look, set, how)
    }

    /// [`TuftField::scatter`], carried out as `how` says.
    fn scatter_with(
        map: &Map,
        types: &TerrainTypes,
        family: &[String],
        mask: &WeightMask,
        look: &TuftLook,
        set: &TuftSet,
        how: How,
    ) -> Self {
        let mut field = Self {
            instances: Vec::new(),
            chunks: Vec::new(),
            blockers: Vec::new(),
            fade_until_m: look.fade_until_m,
            max_drawn: look.max_drawn,
            near: Vec::new(),
        };
        let Some(family) = Family::new(map, types, family, look.border_clear_m) else {
            return field;
        };
        let width = mask.width().min(map.width());
        let height = mask.height().min(map.height());
        // How many candidates the map is expected to have (no hashing), for the early cut and the room.
        // A row of metres a job; the sum runs over the rows in order, so the cores do not matter.
        let rows = parallel_map(height as usize, how.workers, |z| {
            (0..width)
                .filter(|&x| family.member[family.cell_of(x, z as u32)])
                .filter_map(|x| tufts_on(look, mask.leading(x, z as u32), mask.texel(x, z as u32)))
                .map(|(_, per_m2)| f64::from(per_m2))
                .sum::<f64>()
        });
        let expected: f64 = rows.iter().sum();
        let cap = f64::from(look.max_total);
        // The first rank that is dropped at once; the whole range when nothing needs cutting.
        let cut = if how.early_cut && expected > cap {
            (EARLY_CUT_MARGIN * cap / expected * 4_294_967_296.0) as u64
        } else {
            1 << 32
        };
        let room = expected.min(EARLY_CUT_MARGIN * cap) as usize;
        // One chunk a job, in index order: the same buffer whatever the number of cores.
        let columns = width.div_ceil(look.chunk_m);
        let jobs = (columns * height.div_ceil(look.chunk_m)) as usize;
        let made = parallel_map(jobs, how.workers, |i| {
            let (cx, cz) = (i as u32 % columns, i as u32 / columns);
            let (x0, z0) = (cx * look.chunk_m, cz * look.chunk_m);
            let mut out = (Vec::new(), Vec::new());
            for z in z0..(z0 + look.chunk_m).min(height) {
                for x in x0..(x0 + look.chunk_m).min(width) {
                    if family.member[family.cell_of(x, z)] {
                        Self::metre(&family, map, mask, look, (x, z), cut, &mut out);
                    }
                }
            }
            out
        });
        // One rank per instance, for the even thinning, and where each chunk ends.
        field.instances.reserve(room);
        let mut ranks: Vec<u32> = Vec::with_capacity(room);
        let mut ends: Vec<u32> = Vec::with_capacity(made.len());
        for (instances, chunk_ranks) in made {
            field.instances.extend_from_slice(&instances);
            ranks.extend_from_slice(&chunk_ranks);
            ends.push(field.instances.len() as u32);
        }
        thin(
            &mut field.instances,
            &mut ends,
            &ranks,
            look.max_total as usize,
        );
        // How far a card reaches past its root: half its width, and a tip that leans in the wind stays
        // within its own height.
        let (tall, wide) = set.largest_card();
        let tall = tall * look.scale_max;
        let side = wide * look.scale_max * 0.5 + tall;
        let mut start = 0;
        for end in ends {
            if end > start {
                let mut lo = Vec3::splat(f32::MAX);
                let mut hi = Vec3::splat(f32::MIN);
                for i in &field.instances[start as usize..end as usize] {
                    lo = lo.min(Vec3::from_array(i.root));
                    hi = hi.max(Vec3::from_array(i.root));
                }
                field.chunks.push(TuftChunk {
                    range: start..end,
                    bounds: Aabb::new(
                        lo - Vec3::new(side, tall, side),
                        hi + Vec3::new(side, tall, side),
                    ),
                });
            }
            start = end;
        }
        field
    }

    /// Set the tufts down on the banks of the water of `bed` (WP11.19c).
    pub fn lay_on(&mut self, map: &Map, bed: &crate::water_bed::WaterBed) {
        for c in &mut self.chunks {
            let (mut lo, mut hi) = (0.0f32, 0.0f32);
            for i in &mut self.instances[c.range.start as usize..c.range.end as usize] {
                let [x, y, z] = i.root;
                i.root[1] = map_height(map, Some(bed), f64::from(x), f64::from(z)) as f32;
                (lo, hi) = (lo.min(i.root[1] - y), hi.max(i.root[1] - y));
            }
            c.bounds.min.y += lo;
            c.bounds.max.y += hi;
        }
    }

    /// The tufts of metre `(x, z)`.
    fn metre(
        family: &Family,
        map: &Map,
        mask: &WeightMask,
        look: &TuftLook,
        (x, z): (u32, u32),
        cut: u64,
        (instances, ranks): &mut (Vec<TuftInstance>, Vec<u32>),
    ) {
        let layer = mask.leading(x, z);
        let Some((cells, per_m2)) = tufts_on(look, layer, mask.texel(x, z)) else {
            return;
        };
        let whole = per_m2 as u32;
        // The part of a tuft over the whole number, as the share of the hash range that gives one more.
        let part = f64::from(per_m2.fract()) * 4_294_967_296.0;
        let mut w = words(look.seed, x, z);
        for k in 0..=whole {
            // Only the last candidate is a chance: one word decides whether it exists at all.
            if k == whole && f64::from(w.next_u32()) >= part {
                break;
            }
            let rank = w.next_u32();
            // The early cut: a dropped candidate draws nothing more.
            if u64::from(rank) >= cut {
                continue;
            }
            let (at, bits) = (w.next_u32(), w.next_u32());
            let px = x as f32 + (at & 0xffff) as f32 / 65536.0;
            let pz = z as f32 + (at >> 16) as f32 / 65536.0;
            if !family.clear(family.cell_of(x, z), px, pz) {
                continue;
            }
            let picture = cells[(bits & 255) as usize % cells.len()];
            // Yaw, size and fade hash are the other three bytes.
            let packed = picture | ((bits >> 8) << 3) | ((layer as u32) << 28);
            instances.push(TuftInstance {
                root: [
                    px,
                    map_height(map, None, f64::from(px), f64::from(pz)) as f32,
                    pz,
                ],
                packed,
            });
            ranks.push(rank);
        }
    }

    pub fn instances(&self) -> &[TuftInstance] {
        &self.instances
    }

    pub fn chunks(&self) -> &[TuftChunk] {
        &self.chunks
    }

    /// Hide the tufts that stand in `blockers` and show those that no longer do. Returns the indices of
    /// the chunks whose instances changed; the same list again changes nothing and costs a compare.
    pub fn set_blockers(&mut self, blockers: &[TuftBlocker]) -> Vec<usize> {
        if self.blockers == blockers {
            return Vec::new();
        }
        let old = std::mem::replace(&mut self.blockers, blockers.to_vec());
        let changed: Vec<TuftBlocker> = old
            .iter()
            .filter(|b| !blockers.contains(b))
            .chain(blockers.iter().filter(|b| !old.contains(b)))
            .copied()
            .collect();
        let mut dirty = Vec::new();
        for (i, c) in self.chunks.iter().enumerate() {
            if !changed.iter().any(|b| b.touches(&c.bounds)) {
                continue;
            }
            let mut moved = false;
            // A shelled field has hundreds of blockers, a chunk a few.
            let near: Vec<&TuftBlocker> =
                blockers.iter().filter(|b| b.touches(&c.bounds)).collect();
            for t in &mut self.instances[c.range.start as usize..c.range.end as usize] {
                let hide = near.iter().any(|b| b.contains(t.root[0], t.root[2]));
                if hide != t.hidden() {
                    t.packed ^= HIDDEN;
                    moved = true;
                }
            }
            if moved {
                dirty.push(i);
            }
        }
        dirty
    }

    /// The instance ranges to draw: the chunks in the frustum with a point nearer to the eye than
    /// `fade_until_m`, neighbours in the buffer joined, and the farthest left out once more than
    /// `max_drawn` instances would be drawn. Without an eye (an orthographic view) distance does not
    /// count.
    pub fn select(&mut self, frustum: &Frustum, eye: Option<Vec3>, draws: &mut Vec<Range<u32>>) {
        draws.clear();
        self.near.clear();
        for (i, c) in self.chunks.iter().enumerate() {
            let d = eye.map_or(0.0, |e| e.distance(e.clamp(c.bounds.min, c.bounds.max)));
            if (eye.is_none() || d < self.fade_until_m) && frustum.intersects(&c.bounds) {
                self.near.push((d, i as u32));
            }
        }
        self.near
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut total = 0;
        let fit = self
            .near
            .iter()
            .take_while(|&&(_, i)| {
                total += self.chunks[i as usize].range.len();
                total <= self.max_drawn as usize
            })
            .count();
        self.near.truncate(fit);
        self.near.sort_unstable_by_key(|&(_, i)| i);
        for &(_, i) in &self.near {
            let r = self.chunks[i as usize].range.clone();
            match draws.last_mut() {
                Some(last) if last.end == r.start => last.end = r.end,
                _ => draws.push(r),
            }
        }
    }
}

/// Keep at most `cap` instances, those of the lowest rank: every tuft of the map has the same chance.
fn thin(instances: &mut Vec<TuftInstance>, ends: &mut [u32], ranks: &[u32], cap: usize) {
    if instances.len() <= cap {
        return;
    }
    // The first rank that is too many; ties with it go too, so the cap holds exactly.
    let limit = *ranks.to_vec().select_nth_unstable(cap).1;
    let mut kept = Vec::with_capacity(cap);
    let mut start = 0;
    for end in ends.iter_mut() {
        for i in start..*end as usize {
            if ranks[i] < limit {
                kept.push(instances[i]);
            }
        }
        start = *end as usize;
        *end = kept.len() as u32;
    }
    *instances = kept;
}

fn smoothstep(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far the tufts have faded at `distance_m` from the eye, 0 to 1 (`tufts.wgsl` `vs_main`).
pub fn fade(look: &TuftLook, distance_m: f32) -> f32 {
    smoothstep(look.fade_from_m, look.fade_until_m, distance_m)
}

/// The two axes of the card of the tuft `packed` in the view `view_proj`, unit vectors: `right` along the
/// card's bottom edge and `up` along its side (`tufts.wgsl` `vs_main`). They do not depend on where the tuft
/// stands: `right` is the camera's right axis on the ground, turned by the tuft's own yaw of at most
/// `yaw_jitter_deg` either way, and `up` leans back by `lean` times the camera's pitch. Without an eye (an
/// orthographic view) the card stands upright at the tuft's yaw.
pub fn card_axes(view_proj: Mat4, look: &TuftLook, packed: u32) -> (Vec3, Vec3) {
    let yaw = ((packed >> 3) & 255) as f32 / 256.0;
    let camera_right = view_proj.row(0).truncate().with_y(0.0);
    let forward = view_proj.row(3).truncate();
    if forward.length() <= 1e-6 || camera_right.length() <= 1e-4 {
        let (sin, cos) = (yaw * std::f32::consts::TAU).sin_cos();
        return (Vec3::new(cos, 0.0, sin), Vec3::Y);
    }
    let (sin, cos) = ((yaw * 2.0 - 1.0) * look.yaw_jitter_deg.to_radians()).sin_cos();
    let r = camera_right.normalize();
    let right = Vec3::new(r.x * cos - r.z * sin, 0.0, r.x * sin + r.z * cos);
    let tilt = look.lean * (-forward.y / forward.length()).clamp(0.0, 1.0).asin();
    let back = Vec3::new(right.z, 0.0, -right.x);
    (right, back * tilt.sin() + Vec3::Y * tilt.cos())
}

/// How far the colour of a tuft is pulled to its ground at `height` of the card (0 foot, 1 tip), without the
/// fade of distance: the CPU copy of `tufts.wgsl` `tuft_colour`.
pub fn ground_pull(look: &TuftLook, height: f32) -> f32 {
    let over = smoothstep(0.0, look.foot_until, height);
    look.foot_blend + (look.ground_blend - look.foot_blend) * over
}

/// The tone of the tuft `packed` for each linear colour channel, before its height: the CPU copy of
/// `tufts.wgsl` `tuft_tone`. The hidden bit, the picture and the ground do not count.
pub fn tone(look: &TuftLook, packed: u32) -> [f32; 3] {
    let h = ((packed >> 3) & 0xff_ffff).wrapping_mul(2_654_435_769);
    let light = (h >> 24) as f32 / 127.5 - 1.0;
    let hue = (((h >> 16) & 255) as f32 / 127.5 - 1.0) * look.vary_hue;
    let light = 1.0 + light * look.vary_light;
    [light * (1.0 + hue), light, light * (1.0 - hue)]
}

/// The height of a tuft as a share of its full height, 0 = not drawn: the CPU copy of `vs_main`.
pub fn height_share(look: &TuftLook, tuft: &TuftInstance, distance_m: f32, wear: f32) -> f32 {
    let t = fade(look, distance_m);
    if tuft.hidden() || tuft.fade_hash() < t {
        return 0.0;
    }
    (1.0 - t) * (1.0 - smoothstep(look.wear_from, look.wear_cut, wear))
}

#[cfg(test)]
mod tests;
