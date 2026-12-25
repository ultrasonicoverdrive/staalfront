//! Making the ground of a map: the meshes, the textures, the grass tufts and the moving water (WP11.11v). It takes a second or more, nearly
//! all of it on the processor, and needs nothing of the renderer but its device, so the start of the game does it on a thread
//! ([`crate::Renderer::ground_job`]) and gives the renderer what came out ([`crate::Renderer::take_ground`]);
//! [`crate::Renderer::set_terrain`] does the same two steps in one call.

use std::sync::Arc;

use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;
use sf_data::terrain_weights::WeightMask;

use crate::lod::TerrainConfig;
use crate::terrain_gpu::{TerrainGpu, TerrainSource};
use crate::terrain_look::{GroundLay, SplatLook, TerrainLooks, TuftLook};
use crate::tufts::{TuftBlocker, TuftField};
use crate::tufts_gpu::TuftsGpu;
use crate::water::WaterLook;
use crate::water_bed::WaterBed;
use crate::water_gpu::WaterGpu;
use crate::water_map::{ShoreLine, WaterMap};

/// What a ground is made from beside its map. The default is the generated look without splat, tufts and moving water.
#[derive(Clone, Default)]
pub struct GroundSources {
    /// Photo tiles (WP11.10-0, a dev switch).
    pub photo: Option<crate::terrain_photo::PhotoSet>,
    /// Grass-family splat tiles (WP11.11j1).
    pub splat: Option<crate::terrain_splat::SplatSet>,
    /// The grass tuft atlas (WP11.11j2).
    pub tufts: Option<crate::tufts::TuftSet>,
    /// The moving water (WP11.19a); it needs the splat.
    pub water: Option<WaterLook>,
    /// The bed of that water in the map of the next ground, when the caller worked it out already ([`WaterBed`] takes a while on a large
    /// map); made here otherwise. For one ground only: it does not come back with it.
    pub bed: Option<Arc<WaterBed>>,
    /// The rest stands in for the shipped looks, for GPU tests: `TerrainLooks::splat()`,
    pub(crate) splat_look: Option<SplatLook>,
    /// how the ore ground is laid,
    pub(crate) ore_ground: Option<GroundLay>,
    /// all looks of the terrain,
    pub(crate) looks: Option<TerrainLooks>,
    /// j0's weight mask,
    pub(crate) splat_weights: Option<WeightMask>,
    /// and `TerrainLooks::tufts()`.
    pub(crate) tuft_look: Option<TuftLook>,
}

impl GroundSources {
    /// Whether the ground is drawn with the splat, its shore and its bridge decks: the one condition for the moving water and the bed it
    /// lies in as well.
    fn splat_lies(&self, map: &Map, types: &TerrainTypes, looks: &TerrainLooks) -> bool {
        let look = self.splat_look.as_ref().or_else(|| looks.splat());
        self.splat.is_some()
            && self.photo.is_none()
            && map.terrain().is_some()
            && look.is_some_and(|l| types.iter().take(32).any(|t| l.family.contains(&t.name)))
    }
}

/// All that making a ground needs of a renderer, for any thread.
pub struct GroundJob {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) layout: wgpu::BindGroupLayout,
    pub(crate) water_layout: wgpu::BindGroupLayout,
    pub(crate) blockers: Vec<TuftBlocker>,
    /// What the renderer was given so far; the tiles may be put in later, on the thread.
    pub sources: GroundSources,
}

/// A ground that is made, for [`crate::Renderer::take_ground`] of the renderer the job came from.
pub struct MadeGround {
    pub(crate) terrain: TerrainGpu,
    pub(crate) tufts: Option<TuftsGpu>,
    pub(crate) water: Option<WaterGpu>,
    pub(crate) size_in_cells: (u32, u32),
    pub(crate) range: (f32, f32),
    pub(crate) lowest: f32,
    pub sources: GroundSources,
}

impl GroundJob {
    pub fn make(mut self, map: &Map, config: &TerrainConfig) -> MadeGround {
        let _lap = crate::gpu::Lap::new("GroundJob::make");
        // The map was checked against the shipped table when it was loaded
        // (an unknown id is refused there), and a test checks the shipped
        // looks against the same table.
        let types = TerrainTypes::embedded();
        let given = self.sources.bed.take();
        let s = &self.sources;
        let shipped = s.looks.is_none().then(TerrainLooks::embedded);
        let looks = s
            .looks
            .as_ref()
            .or(shipped.as_ref())
            .expect("one of the two");
        debug_assert!(looks.check_names(&types).is_ok());
        // One condition for all of it: the splat, the water that moves over it and the bed that water lies in.
        let lies = s.splat_lies(map, &types, looks);
        let splat = s.splat.as_ref().filter(|_| lies);
        let look = s.water.as_ref().filter(|_| lies);
        let bed = look.and_then(|look| {
            given
                .filter(|bed| bed.is_of(map, look))
                .or_else(|| WaterBed::new(map, &types, look).map(Arc::new))
        });
        let bed = bed.as_deref();
        let wet = look.and_then(|look| wet(map, &types, looks, look, bed));
        let wet_view = wet
            .as_ref()
            .map(|m| crate::water_gpu::map_texture(&self.device, &self.queue, m));
        let source = TerrainSource {
            map,
            types: &types,
            looks,
            bed,
            water: look.zip(wet_view.as_ref()),
            photo: s.photo.as_ref(),
            splat,
            splat_look: s.splat_look.as_ref(),
            ore_ground: s.ore_ground,
            splat_weights: s.splat_weights.as_ref(),
        };
        let mut terrain =
            crate::terrain_gpu::build(&self.device, &self.queue, &self.layout, &source, config);
        debug_assert_eq!(terrain.splat_on(), lies);
        let tufts = self.tufts(map, bed, &types, looks, terrain.weights.as_ref());
        let water = look
            .zip(wet.zip(wet_view))
            .map(|(look, (map, view))| self.water(look, &map, &view, &mut terrain));
        let range = crate::renderer::ground_range(map);
        let lowest = crate::renderer::lowest_ground(map);
        MadeGround {
            terrain,
            tufts,
            water,
            size_in_cells: map.size_in_cells(),
            range: match bed {
                Some(bed) => (range.0.min(bed.lowest()), range.1),
                None => range,
            },
            lowest: bed.map_or(lowest, |b| lowest.min(b.lowest())),
            sources: self.sources,
        }
    }

    /// The moving water over `terrain`, which then leaves its own out. Its pipeline is the renderer's.
    fn water(
        &self,
        look: &WaterLook,
        wet: &WaterMap,
        view: &wgpu::TextureView,
        terrain: &mut TerrainGpu,
    ) -> WaterGpu {
        let _lap = crate::gpu::Lap::new("water made");
        // The foam that lies still in the picture of the bed makes way for the one that moves.
        terrain.lies_under_moving_water(&self.queue, look.leaves_bed_out_from_m());
        WaterGpu::new(
            &self.device,
            &self.queue,
            &self.water_layout,
            &terrain.planner,
            look,
            wet,
            view,
        )
    }

    /// The tufts scattered from the weight mask of the terrain; `None` without a set, without the splat, or with no tuft.
    fn tufts(
        &self,
        map: &Map,
        bed: Option<&WaterBed>,
        types: &TerrainTypes,
        looks: &TerrainLooks,
        mask: Option<&WeightMask>,
    ) -> Option<TuftsGpu> {
        let _lap = crate::gpu::Lap::new("tufts scattered");
        let s = &self.sources;
        let (set, mask) = (s.tufts.as_ref()?, mask?);
        let look = s.tuft_look.as_ref().or_else(|| looks.tufts())?;
        let splat = s.splat_look.as_ref().or_else(|| looks.splat())?;
        let mut field = TuftField::scatter(map, types, &splat.family, mask, look, set);
        if field.instances().is_empty() {
            return None;
        }
        if let Some(bed) = bed {
            field.lay_on(map, bed);
        }
        field.set_blockers(&self.blockers);
        Some(TuftsGpu::new(&self.device, &self.queue, field, look, set))
    }
}

/// Where the water of the map is; `None` with no water on the map.
fn wet(
    map: &Map,
    types: &TerrainTypes,
    looks: &TerrainLooks,
    look: &WaterLook,
    bed: Option<&WaterBed>,
) -> Option<WaterMap> {
    let layer = map.terrain()?;
    let id = types
        .id_of(&look.terrain)
        .filter(|id| layer.ids().contains(id))?;
    let _lap = crate::gpu::Lap::new("water map");
    let joins: Vec<u8> = look.joins.iter().filter_map(|n| types.id_of(n)).collect();
    let own = bed
        .is_none()
        .then(|| ShoreLine::new(layer, id, &joins, &look.line));
    let line = bed.map(WaterBed::line).or(own.as_ref())?;
    let mut water = crate::water_map::build(layer, id, &joins, line)?;
    // The floats of the bridges, which stand where the water lies low.
    if bed.is_some() {
        let parts = crate::bridge::on(map, types, looks, look);
        let hulls: Vec<_> = parts.iter().filter_map(|p| p.hull()).collect();
        water.stand_in(&hulls);
    }
    Some(water)
}
