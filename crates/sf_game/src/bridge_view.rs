//! The wooden parts of the bridges as the picture draws them (WP11.19c, `docs/rules/bridge_kit.md`): the motions of what
//! [`sf_render::bridge`] places on the map.
//!
//! * A bridge is part of the ground: its parts are never picked, hovered or drawn as an icon, and they keep their true size at every zoom.
//! * **Fog of war.** A part is drawn when the local player has explored the cell of the bridge it belongs to (the mud before an end: the cell of land it lies on), and as dark as the ground
//!   when that cell is not in sight (`fog_dim` of `fog_look.ron`). The ground also takes a little of the fog's colour, the parts do not.
//! * **Ids.** A part has the id `(BRIDGE_SLOT_BASE + its place in the list, BRIDGE_GENERATION)`, with the first slot after every slot a prop
//!   can have ([`BRIDGE_SLOT_BASE`]).
//! * **One rule** ([`lay_water`]): the parts stand where the water lies low, or over a dry ditch of the map, and nowhere else.
//!   Over a ditch the deck is level with its lips ([`BridgeBook::level`]).
//!
//! Presentation only: nothing here reaches the simulation.

use std::path::Path;
use std::sync::Arc;

use sf_data::map::Map;
use sf_data::props::Patch;
use sf_data::terrain::TerrainTypes;
use sf_math::{Facing, Fx, Vec2};
use sf_render::bridge::{PARTS, Part, Placed};
use sf_render::glb::{self, LoadedPack};
use sf_render::model::ModelSet;
use sf_render::terrain_look::TerrainLooks;
use sf_render::water::WaterLook;
use sf_render::water_bed::WaterBed;
use sf_render::{FallPose, IconId, Instancer, Motion, UnitId};
use sf_sim::{Cell, Visibility};

use crate::looks::BRIDGE_SLOT_BASE;
use crate::sim_snapshot::SimSnapshot;

/// The generation the picture gives the id of a part of a bridge; no entity and no prop has it.
pub const BRIDGE_GENERATION: u32 = u32::MAX - 3;

/// The bridges of a scene and the motions of their parts.
#[derive(Debug, Default)]
pub struct BridgeBook {
    placed: Vec<Placed>,
    /// The shape of the first part of the kit; the others follow in the order of [`PARTS`].
    first_shape: Option<u16>,
    motions: Vec<Motion>,
    /// The fog version the motions were made with; `None` before the first time.
    fog: Option<Option<u64>>,
}

/// How the water of a scene lies: low, with its bed, its banks and the kit on every bridge, or at the height of the land with none of them and the
/// deck as the ground paints it (`terrain_gpu` makes room for the kit on the same condition: that there is a bed).
///
/// It lies low when `look` (the water that will be drawn, if any) has a drop, the map has water and the models of the kit load, which only a map
/// with a bridge needs. Without water the kit still stands on a bridge over one of the `ditches`, without a bed. What does not load is reported. The parts go after the shapes `instancer` has.
pub fn lay_water(
    map: &Map,
    look: Option<&WaterLook>,
    instancer: &mut Instancer,
    ditches: &[Patch],
    assets: &Path,
) -> (Option<Arc<WaterBed>>, BridgeBook) {
    let types = TerrainTypes::embedded();
    let Some(look) = look else {
        return Default::default();
    };
    let bed = WaterBed::new(map, &types, look);
    // A dry map has a kit only where a bridge crosses a ditch.
    if bed.is_none() && (look.bed.drop_m <= 0.0 || level_of(map, ditches).is_none()) {
        return Default::default();
    }
    let mut bridges = BridgeBook::new(map, look, ditches);
    if let Err(e) = bridges.add_kit(instancer, assets) {
        eprintln!("sf_game: the bridges are drawn without their sides, over level water: {e}");
        return Default::default();
    }
    (bed.map(Arc::new), bridges)
}

/// The map with the ground level under the bridges over `ditches`, if there is such a bridge.
fn level_of(map: &Map, ditches: &[Patch]) -> Option<Map> {
    let deck = TerrainLooks::embedded().deck()?.terrain.clone();
    let deck = TerrainTypes::embedded().id_of(&deck)?;
    sf_render::bridge::level_over_ditches(map, deck, ditches)
}

/// The nine models of the kit, in the order of [`PARTS`].
fn load_kit(assets: &Path) -> Result<LoadedPack, String> {
    let config = assets.join(glb::MODELS_CONFIG);
    let text =
        std::fs::read_to_string(&config).map_err(|e| format!("{}: {e}", config.display()))?;
    let file = glb::parse_pack_file(&text).map_err(|e| e.to_string())?;
    let mut models = Vec::new();
    for (_, path) in PARTS {
        // Never drawn as an icon: any will do.
        let icon = IconId::from(sf_render::IconShape::Square);
        models.push(
            glb::load_pack_model_in(&file, path, icon, assets, None).map_err(|e| e.to_string())?,
        );
    }
    let set = ModelSet::concat_all(models.iter().map(|m| &m.set)).ok_or("too many meshes")?;
    Ok(LoadedPack {
        set,
        icons: models.iter().flat_map(|m| m.icons.clone()).collect(),
        models: models.into_iter().flat_map(|m| m.models).collect(),
    })
}

impl BridgeBook {
    /// The bridges of `map` over the water of `look`. A map without one costs nothing; the models are loaded with
    /// [`BridgeBook::add_kit`].
    pub fn new(map: &Map, look: &WaterLook, ditches: &[Patch]) -> BridgeBook {
        let (types, looks) = (TerrainTypes::embedded(), TerrainLooks::embedded());
        BridgeBook {
            placed: sf_render::bridge::on(map, &types, &looks, look, ditches),
            ..BridgeBook::default()
        }
    }

    /// The map the picture and the camera use: `map`, level under the bridges over `ditches` when the kit stands.
    pub fn level(&self, map: Map, ditches: &[Patch]) -> Map {
        self.stands()
            .then(|| level_of(&map, ditches))
            .flatten()
            .unwrap_or(map)
    }

    /// Puts the models of the kit after the shapes `instancer` has, when the map has a bridge. Again after every change of
    /// its shapes. Without the models the bridges are drawn as the ground alone.
    ///
    /// # Errors
    /// What did not load or fit.
    pub fn add_kit(&mut self, instancer: &mut Instancer, assets: &Path) -> Result<(), String> {
        self.first_shape = None;
        self.fog = None;
        self.motions.clear();
        if self.placed.is_empty() {
            return Ok(());
        }
        let kit = load_kit(assets)?;
        let first = instancer.style().shape_count();
        let first_shape = u16::try_from(first)
            .ok()
            .filter(|_| first + PARTS.len() <= sf_render::MAX_SHAPES)
            .ok_or_else(|| format!("no room for the bridge after {first} shapes"))?;
        let style = kit
            .style_after(instancer.style())
            .map_err(|e| e.to_string())?;
        let set = instancer
            .models()
            .concat(&kit.set)
            .ok_or("no room for the meshes of the bridge")?;
        instancer.set_style_and_models(style, set);
        self.first_shape = Some(first_shape);
        Ok(())
    }

    /// Whether the parts are drawn: the map has a bridge and the kit is loaded.
    pub fn stands(&self) -> bool {
        self.first_shape.is_some()
    }

    pub fn placed(&self) -> &[Placed] {
        &self.placed
    }

    /// As if the fog had changed: the next [`BridgeBook::update`] makes the motions anew.
    #[cfg(test)]
    pub fn forget(&mut self) {
        self.motions.clear();
        self.fog = None;
    }

    /// Brings the motions up to what the local player knows in `snap`; it costs one comparison while that does not change.
    pub fn update(&mut self, snap: &SimSnapshot) {
        let fog = snap.fog_version();
        if self.fog == Some(fog) {
            return;
        }
        self.update_with(&|cell| snap.visibility(cell));
        self.fog = Some(fog);
    }

    /// [`BridgeBook::update`] with the visibility of the cells given.
    pub fn update_with(&mut self, seen: &dyn Fn(Cell) -> Visibility) {
        self.motions.clear();
        let Some(first_shape) = self.first_shape else {
            return;
        };
        let fogged = 1.0 - crate::fog_view::shipped_look().fog_dim;
        // At most as many as the slots before the next range (`looks::DRESS_SLOT_BASE`), so no two ranges meet.
        for (slot, p) in (BRIDGE_SLOT_BASE..)
            .zip(&self.placed)
            .take(sf_sim::props::MAX_PROPS)
        {
            let (x, y) = p.seen_with();
            let dim = match seen(Cell::new(x, y)) {
                Visibility::Visible => 1.0,
                Visibility::Fog => fogged,
                Visibility::Shroud => continue,
            };
            self.motions.push(
                motion(p, first_shape)
                    .with_dim(dim)
                    .with_id(UnitId::from_parts(slot, BRIDGE_GENERATION)),
            );
        }
    }

    /// What the instancer draws, in the order of the slots.
    pub fn motions(&self) -> &[Motion] {
        &self.motions
    }
}

fn motion(p: &Placed, first_shape: u16) -> Motion {
    let kind = PARTS.iter().position(|(part, _)| *part == p.part);
    let shape = first_shape + kind.expect("PARTS has every part") as u16;
    let half = |v: u32| Fx::from_int(v as i32) * Fx::HALF;
    let at = Vec2::new(half(p.at.0), half(p.at.1));
    let way = Facing::new(p.facing);
    let raised = FallPose {
        sink: -p.raised_m,
        ..FallPose::default()
    };
    Motion::from_fixed(shape, 0, at, at, way, way)
        .with_structure(true)
        .with_no_icon(true)
        .with_inert(true)
        .with_true_size(true)
        .with_fall(raised, raised)
}

#[cfg(test)]
mod tests;

const _: () = assert!(PARTS.len() == 9 && matches!(PARTS[0].0, Part::Side));
