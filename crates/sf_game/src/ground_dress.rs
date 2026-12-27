//! The rock outcrops as the picture draws them (WP11.20d-2, `docs/rules/ground_dress.md`): the motions of what
//! [`sf_render::ground_dress`] places on the rock of the map.
//!
//! * An outcrop is part of the ground: its pieces are never picked, hovered or drawn as an icon, and keep their true size at
//!   every zoom.
//! * **Fog of war.** A piece is drawn when the local player has explored every cell it stands on, and as dark as the ground
//!   (`fog_dim` of `fog_look.ron`) while none of them is in sight.
//! * **Ids.** A piece has the id `(DRESS_SLOT_BASE + its place in the list, DRESS_GENERATION)`, a slot no entity, prop or part
//!   of a bridge has.
//! * The list is made on a thread of its own from the start of a scene, and waited for when it is first needed.
//!
//! Presentation only: nothing here reaches the simulation.

use std::path::Path;
use std::sync::Arc;
use std::thread::JoinHandle;

use sf_data::map::Map;
use sf_data::props::Patch;
use sf_math::{Facing, Fx, Vec2};
use sf_render::glb::{self, LoadedPack};
use sf_render::ground_dress::{Dress, Kit, PIECES, Put, place};
use sf_render::model::ModelSet;
use sf_render::{FallPose, IconId, Instancer, Motion, UnitId};
use sf_sim::{Cell, PlayerId, Visibility};

use crate::looks::DRESS_SLOT_BASE;
use crate::sim_snapshot::SimSnapshot;

/// The generation the picture gives the id of a piece; no entity, prop or part of a bridge has it.
pub const DRESS_GENERATION: u32 = u32::MAX - 4;

/// The level of the models that casts their sun shadow, the coarsest: hundreds of pieces stand in one picture.
const SHADOW_LEVEL: u8 = 2;

/// A piece and the cells it stands on, as a stretch of [`Placed::cells`].
#[derive(Debug, Default)]
struct Placed {
    puts: Vec<Put>,
    cells: Vec<Cell>,
    /// Where the cells of each piece end.
    ends: Vec<u32>,
}

impl Placed {
    fn on(map: &Map, dress: &Dress) -> Placed {
        let kit = Kit::new(dress);
        let mut out = Placed::default();
        for p in place(map, dress, &kit) {
            let (w, h) = map.size_in_cells();
            let inside =
                |c: &(i32, i32)| (0..w as i32).contains(&c.0) && (0..h as i32).contains(&c.1);
            let cells = kit.cells(&p).into_iter().filter(inside);
            out.cells
                .extend(cells.map(|(x, y)| Cell::new(x as u32, y as u32)));
            out.ends.push(out.cells.len() as u32);
            out.puts.push(p);
        }
        out
    }
}

/// The version of the fog and whose it is.
type Fog = (Option<u64>, Option<PlayerId>);

/// The outcrops of a scene and the motions of their pieces.
#[derive(Debug, Default)]
pub struct DressBook {
    /// The growth along the ditches, each with its cell.
    reeds: Vec<(Motion, Cell)>,
    map: Option<Arc<Map>>,
    making: Option<JoinHandle<Placed>>,
    placed: Placed,
    /// The shape of the first piece; the others follow in the order of [`PIECES`].
    first_shape: Option<u16>,
    motions: Vec<Motion>,
    /// The fog version the motions were made with; `None` before the first time.
    fog: Option<Fog>,
}

/// The models of the kit, in the order of [`PIECES`].
fn load_kit(assets: &Path) -> Result<LoadedPack, String> {
    let config = assets.join(glb::MODELS_CONFIG);
    let text =
        std::fs::read_to_string(&config).map_err(|e| format!("{}: {e}", config.display()))?;
    let file = glb::parse_pack_file(&text).map_err(|e| e.to_string())?;
    let mut models = Vec::new();
    for path in PIECES {
        // Never drawn as an icon: any will do.
        let icon = IconId::from(sf_render::IconShape::Square);
        models.push(
            glb::load_pack_model_in(&file, path, icon, assets, None).map_err(|e| e.to_string())?,
        );
    }
    let set = ModelSet::concat_all(models.iter().map(|m| &m.set)).ok_or("too many meshes")?;
    let set = set
        .with_shadow_level(SHADOW_LEVEL)
        .ok_or("too many meshes")?;
    Ok(LoadedPack {
        set,
        icons: models.iter().flat_map(|m| m.icons.clone()).collect(),
        models: models.into_iter().flat_map(|m| m.models).collect(),
    })
}

impl DressBook {
    /// The outcrops on `map`; without rock on it there are none and nothing is loaded ([`DressBook::add_kit`]).
    pub fn new(map: &Map, dress: Dress) -> DressBook {
        let types = sf_data::terrain::TerrainTypes::embedded();
        let rock = types.id_of(&dress.rock);
        let any = map
            .terrain()
            .is_some_and(|l| rock.is_some_and(|r| l.ids().contains(&r)));
        let mut book = DressBook::default();
        if any && dress.enabled {
            book.map = Some(Arc::new(map.clone()));
            book.make(dress);
        }
        book
    }

    fn make(&mut self, dress: Dress) {
        let Some(map) = self.map.clone() else { return };
        self.making = Some(std::thread::spawn(move || Placed::on(&map, &dress)));
        self.fog = None;
    }

    /// The same map by other rules, for a file that was changed while the game runs.
    pub fn replace(&mut self, dress: Dress) {
        self.placed = Placed::default();
        self.making = None;
        if dress.enabled {
            self.make(dress);
        }
        self.fog = None;
    }

    /// Puts the models of the kit after the shapes `instancer` has, when the map has rock. Again after every change of its
    /// shapes. Without the models the rock is drawn as the ground alone.
    ///
    /// # Errors
    /// What did not load or fit.
    pub fn add_kit(&mut self, instancer: &mut Instancer, assets: &Path) -> Result<(), String> {
        self.first_shape = None;
        self.fog = None;
        self.motions.clear();
        if self.map.is_none() {
            return Ok(());
        }
        let kit = load_kit(assets)?;
        let first = instancer.style().shape_count();
        let first_shape = u16::try_from(first)
            .ok()
            .filter(|_| first + PIECES.len() <= sf_render::MAX_SHAPES)
            .ok_or_else(|| format!("no room for the outcrops after {first} shapes"))?;
        let style = kit
            .style_after(instancer.style())
            .map_err(|e| e.to_string())?;
        let set = instancer
            .models()
            .concat(&kit.set)
            .ok_or("no room for the meshes of the outcrops")?;
        instancer.set_style_and_models(style, set);
        self.first_shape = Some(first_shape);
        Ok(())
    }

    /// The pieces on the map.
    pub fn puts(&mut self) -> &[Put] {
        if let Some(job) = self.making.take() {
            match job.join() {
                Ok(placed) => self.placed = placed,
                Err(_) => eprintln!("sf_game: the outcrops could not be placed"),
            }
        }
        &self.placed.puts
    }

    /// Brings the motions up to what the local player knows in `snap`; it costs one comparison while that does not change.
    pub fn update(&mut self, snap: &SimSnapshot) {
        let fog = (snap.fog_version(), snap.watching());
        if self.fog == Some(fog) {
            return;
        }
        self.update_with(&|cell| snap.visibility(cell));
        self.fog = Some(fog);
    }

    /// [`DressBook::update`] with the visibility of the cells given.
    pub fn update_with(&mut self, seen: &dyn Fn(Cell) -> Visibility) {
        self.motions.clear();
        let fogged = 1.0 - crate::fog_view::shipped_look().fog_dim;
        // The reeds take the slots from the far end of the range.
        for (i, (motion, cell)) in (0u32..).zip(&self.reeds) {
            let v = seen(*cell);
            if v != Visibility::Shroud {
                let slot = DRESS_SLOT_BASE + sf_sim::props::MAX_PROPS as u32 - 1 - i;
                let dim = if v == Visibility::Visible {
                    1.0
                } else {
                    fogged
                };
                self.motions.push(
                    (*motion)
                        .with_dim(dim)
                        .with_id(UnitId::from_parts(slot, DRESS_GENERATION)),
                );
            }
        }
        let Some(first_shape) = self.first_shape else {
            return;
        };
        self.puts();
        let placed = &self.placed;
        let mut from = 0;
        // At most as many pieces as the slots a range has (`looks::DRESS_SLOT_BASE` and the ranges before it).
        for ((slot, p), &end) in (DRESS_SLOT_BASE..)
            .zip(&placed.puts)
            .zip(&placed.ends)
            .take(sf_sim::props::MAX_PROPS)
        {
            let cells = &placed.cells[from as usize..end as usize];
            from = end;
            let mut dim = fogged;
            let known = cells.iter().all(|c| {
                let v = seen(*c);
                if v == Visibility::Visible {
                    dim = 1.0;
                }
                v != Visibility::Shroud
            });
            if known {
                self.motions.push(
                    motion(p, first_shape)
                        .with_dim(dim)
                        .with_id(UnitId::from_parts(slot, DRESS_GENERATION)),
                );
            }
        }
    }

    /// The growth along the ditches of the map (WP12.9-8, `reeds` in `prop_looks.ron`): none on a bridge or off the map.
    /// It is known where its cell is, as a piece of rock is; it needs no kit of the outcrops, so a map without rock has it too.
    pub fn set_reeds(&mut self, roster: &crate::roster::Roster, map: &Map, ditches: &[Patch]) {
        let looks = crate::prop_looks::PropLooks::shipped();
        let types = sf_data::terrain::TerrainTypes::embedded();
        let bridge = types.id_of("bridge");
        let kind = sf_data::props::PropDefs::embedded()
            .get(&looks.reeds.of)
            .map(|d| d.kind);
        let shape = kind.and_then(|k| roster.prop_shape(k, crate::prop_looks::PropPiece::Standing));
        self.reeds.clear();
        self.fog = None;
        let (Some(shape), Some(layer)) = (shape, map.terrain()) else {
            return;
        };
        for clump in ditches.iter().flat_map(|d| looks.reeds.clumps_of(d)) {
            let (x, z) = (clump.at.0.div_euclid(1000), clump.at.1.div_euclid(1000));
            let (Ok(x), Ok(z)) = (u32::try_from(x), u32::try_from(z)) else {
                continue;
            };
            // Clear of the bridge by the cell to either side of the clump.
            let decked = [x.saturating_sub(1), x, x + 1].into_iter().any(|x| {
                [z.saturating_sub(1), z, z + 1]
                    .into_iter()
                    .any(|z| x < layer.width() && z < layer.height() && layer.get(x, z) == bridge)
            });
            if decked || x >= layer.width() || z >= layer.height() {
                continue;
            }
            let along = |v: i64| Fx::from_ratio(v, 1000);
            let at = Vec2::new(along(clump.at.0), along(clump.at.1));
            let facing = Facing::new(clump.facing);
            let motion = Motion::from_fixed(shape, 0, at, at, facing, facing)
                .with_size(clump.size as f32 / 1000.0)
                .with_structure(true)
                .with_no_icon(true)
                .with_inert(true);
            self.reeds.push((motion, Cell::new(x, z)));
        }
    }

    /// What the instancer draws, in the order of the slots.
    pub fn motions(&self) -> &[Motion] {
        &self.motions
    }
}

/// How a piece is drawn, with the shape of the first piece of the kit.
fn motion(p: &Put, first_shape: u16) -> Motion {
    let cells = |mm: i32| Fx::from_int(mm) / Fx::from_int(4000);
    let at = Vec2::new(cells(p.x), cells(p.z));
    let way = Facing::new(p.turn * 16);
    let sunk = FallPose {
        sink: f32::from(p.sunk) / 1000.0,
        ..FallPose::default()
    };
    Motion::from_fixed(first_shape + u16::from(p.piece), 0, at, at, way, way)
        .with_structure(true)
        .with_no_icon(true)
        .with_inert(true)
        .with_true_size(true)
        .with_size(f32::from(p.size) / 1000.0)
        .with_fall(sunk, sunk)
}

#[cfg(test)]
mod tests;
