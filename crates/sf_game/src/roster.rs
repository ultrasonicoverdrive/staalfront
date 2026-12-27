//! What every role of the unit definitions looks like (WP3.2).
//!
//! The simulation knows a unit kind only as a permanent number. This module is
//! the data mapping from that number to a *shape* of the instancer, built from
//! the definitions in `assets/config/unit_defs.ron` (`sf_data::units`): the
//! `model` field says which placeholder primitive or which glTF file the role
//! is drawn with, `icon` which picture of the icon set it gets at strategic zoom
//! (WP3.6; the base shape `strategic_icon` when it has none or the set does not
//! have it), and the role's `size` and `footprint` how big it is. It replaces the stand-in
//! `kind % shapes` of the first demo (follow-up 12 of `docs/progress.md`).
//!
//! # Where the shapes come from
//!
//! The instancer draws a unit as one *shape* of its style: a placeholder cube,
//! cylinder or cone, or a glTF model. A role gets
//!
//! * for `Model::Glb(path)`: the glTF file, loaded with the axes and switch
//!   sizes of the model pack in `assets/config/models.ron` whose directory the
//!   file lies in (`sf_render::glb::load_pack_model`). Roles that draw the same
//!   file with different icons share the loaded model: one shape each, one chain
//!   and one set of meshes (`ModelSet::with_chains`). A structure's model is scaled, the same in every direction, until it
//!   just fits its footprint of 4 m cells. A role whose file cannot be read, and every role when models are
//!   turned off (`--models none`), takes the fallback below;
//! * for `Model::Shape(s)`: that placeholder primitive;
//! * as a fallback, a primitive chosen by what the role is: infantry a
//!   cylinder, a vehicle or vessel a cone, a structure or an object a cube.
//!
//! A placeholder primitive is drawn **at the size of the role**, not at the
//! one-size shapes of `units.ron`: a structure is `4 m x footprint` on each
//! side (B12: a cell is 4 m), a unit or object as wide as its `size` in cells
//! times 4 m. Each distinct size and icon is one more shape of the style
//! ([`Style::with_variants`]) that keeps the level-of-detail chain of the
//! primitive it comes from, so a cone far away still gets fewer facets. A
//! vehicle's glTF model keeps the size it was authored in.
//!
//! # One role, a model per faction
//!
//! A role has one generic `model` and may have a `models` entry per faction
//! (the rifleman of set v6: `meridian_rifleman.glb` and `veyran_rifleman.glb` are one role).
//! Which one a unit is drawn with follows its **owner**: [`faction_of_owner`]
//! maps the owner number to a faction (the sandbox's seats), and
//! [`Roster::look_for`] picks the faction's entry if the role has one that
//! loaded, else the generic model, else (the generic model is a glTF file that
//! does not load, or models are off) the primitive of what the role is. This
//! is presentation only: the simulation never sees a model, so no checksum
//! depends on it.
//!
//! The shape numbers are: the style's own placeholder shapes first, then the
//! size variants in order of the role numbers (and, within a role, the generic
//! look before the factions'), then the glTF models in the same order. Roles
//! are visited by ascending kind number, so the numbers do not depend on the
//! order of the file.
//!
//! Entities the simulation did not make from the definitions (the placeholder
//! crowd of `--units`) have no role; they keep the first demo's mapping
//! ([`crate::population`]).

use std::collections::BTreeMap;
use std::path::Path;

use sf_data::build_stages::BuildStages;
use sf_data::damage::{Damage, Stage as DamageStage};
use sf_data::units::{Category, Faction, IconShape as DataIcon, Model, ModelShape, UnitDefs};
use sf_data::vehicle_look::VehicleLook;
use sf_math::render_bridge::{METRES_PER_CELL, cells_to_metres};
use sf_render::glb::{
    GlbError, LoadedPack, MODELS_CONFIG, PackFile, load_pack_model_in, parse_pack_file,
};
use sf_render::scene::MeshKind;
use sf_render::style::Shape;
use sf_render::{IconAtlas, IconId, IconShape, ModelSet, Style};
use sf_sim::{Kind, WreckKind, WreckView};

use crate::prop_looks::{Look, PropLooks, PropPiece};
use crate::sandbox;
use crate::wreck_looks::{WreckLooks, WreckWay, variant_of, way_of};
use crate::wreck_pose::WayPoses;

/// Height of a placeholder structure in metres: this plus one metre per cell
/// of its shorter side (so a 1 x 1 tower is 4 m, a 4 x 4 centre 7 m).
const STRUCTURE_BASE_HEIGHT: f32 = 3.0;

/// A glTF model as the roles ask for it: the file and the footprint it is
/// fitted to (a structure's model), each combination loaded once. Roles with
/// different icons that draw the same model share its meshes: one more shape
/// of the style, the same chain (so no more draw calls and no more GPU memory).
type ModelKey = (String, Option<(u8, u8)>);

/// Which look: a role, and the faction whose own model it is (`None` = the
/// role's generic `model`).
type LookKey = (u16, Option<Faction>);

/// What a role is drawn with, before the shape numbers are fixed.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    /// A placeholder primitive of this base shape, icon and size (in
    /// millimetres, so the key orders and compares exactly).
    Placeholder {
        base: u8,
        icon: IconId,
        size_mm: [i32; 3],
    },
    /// The glTF model with this icon: an index into the roster's model
    /// entries, each a loaded model and an icon.
    Model(usize),
}

/// One role: what the game calls it and how it is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleLook {
    /// The role's id in the definitions (`light_tank`).
    pub id: String,
    /// Index into the style's shapes.
    pub shape: u16,
    /// True if the role is drawn with a glTF model.
    pub model: bool,
}

/// The look of every role of a set of definitions, ready to be put on a
/// [`Style`] and a model set. See the module documentation.
pub struct Roster {
    /// The generic look of every role: its `model`.
    looks: BTreeMap<u16, RoleLook>,
    /// The class of contact shadow of every role (WP11.7a), from its category.
    shadow_classes: BTreeMap<u16, sf_render::ShadowClass>,
    /// The drawn pitch of the barrel of every role that has one (WP11.8b), radians, from the pitch of the
    /// role's first weapon in `vehicle_look.ron`; a role without an entry is level.
    barrel_pitches: BTreeMap<u16, f32>,
    /// The looks that a faction's `models` entry gives a role, where it has one
    /// that could be used.
    faction_looks: BTreeMap<(u16, Faction), RoleLook>,
    /// What destruction leaves (WP5.5): the looks of the wrecks of vehicles by their size and of rubble by
    /// footprint, under reserved kind numbers. Not roles: they are not in [`Roster::looks`].
    wreck_looks: BTreeMap<u16, RoleLook>,
    /// The wreck look kind of each unit kind that has a model of its own in `wrecks.ron` (WP11.12n-1).
    wreck_by_unit: BTreeMap<(u16, Option<Faction>), u16>,
    /// The ruin look kind of each structure and faction that has a ruin of its own in `wrecks.ron` (WP11.14l-5).
    ruin_by_unit: BTreeMap<(u16, Faction), u16>,
    /// The ways a wreck of that look kind may be broken.
    wreck_ways: BTreeMap<u16, Vec<WreckWay>>,
    /// The poses of those ways, worked out from the model when the roster is built (WP11.12n-4).
    wreck_poses: BTreeMap<u16, WayPoses>,
    /// How map props are drawn (WP11.14i): the look of every piece of every prop kind (`prop_looks.ron`),
    /// by the kind number of `prop_defs.ron` (which overlaps the role numbers, so they are kept apart).
    prop_looks: BTreeMap<(u16, PropPiece), RoleLook>,
    /// The size variants appended after the style's own shapes, with the shape
    /// whose level-of-detail chain each keeps.
    variants: Vec<(u8, Shape)>,
    /// The glTF models of the roles, after the variants.
    pack: Option<LoadedPack>,
    /// The model file each shape of `pack` is drawn from (WP11.13c), relative to `assets/`.
    model_files: BTreeMap<u16, String>,
    /// The looks of a structure under construction, stage by stage (WP6.3), for the roles that can
    /// be built: one per stage of `stages`, in order, for the generic look and each faction look.
    stage_looks: BTreeMap<LookKey, Vec<RoleLook>>,
    /// The stages (`assets/config/build_stages.ron`) the looks above follow.
    stages: BuildStages,
    /// The damaged and heavily damaged models of the roles that have them (WP6.8), by role, look and
    /// stage. Only models: a role without such a file has no entry and keeps its finished look (the
    /// smoke and fire still show). Never a placeholder, so it adds no shape but the model's own.
    damage_looks: BTreeMap<(u16, Option<Faction>, DamageStage), RoleLook>,
    /// The thresholds and file names (`assets/config/damage.ron`) the looks above follow.
    damage: Damage,
    /// Roles whose model could not be used and fell back to a primitive.
    pub warnings: Vec<String>,
}

/// The faction an owner number stands for: the seats of the sandbox
/// ([`sandbox::MERIDIAN`], [`sandbox::VEYRAN`], [`sandbox::NEUTRAL`]); `None`
/// for any other number, which is drawn with the generic model of its role.
pub fn faction_of_owner(owner: u8) -> Option<Faction> {
    sandbox::faction_of_owner(owner)
}

fn icon_of(icon: DataIcon) -> IconShape {
    match icon {
        DataIcon::Square => IconShape::Square,
        DataIcon::Circle => IconShape::Circle,
        DataIcon::Triangle => IconShape::Triangle,
        DataIcon::HalfCircle => IconShape::HalfCircle,
    }
}

fn mesh_of(shape: ModelShape) -> MeshKind {
    match shape {
        ModelShape::Cube => MeshKind::Cube,
        ModelShape::Cylinder => MeshKind::Cylinder,
        ModelShape::Cone => MeshKind::Cone,
    }
}

/// The primitive a role gets when it has no model to draw (yet): chosen by
/// what the role is.
pub fn fallback_shape(category: Category) -> ModelShape {
    match category {
        Category::Infantry => ModelShape::Cylinder,
        Category::Vehicle | Category::Vessel => ModelShape::Cone,
        Category::Structure | Category::Object => ModelShape::Cube,
    }
}

/// Millimetres of a size in metres, for exact keys.
fn mm(metres: f32) -> i32 {
    (metres * 1000.0).round() as i32
}

/// What `Roster::build` knows about the role whose models it is resolving.
struct RoleCtx<'a> {
    /// The role's id, for the warnings.
    id: &'a str,
    /// The role's `size`, for a primitive.
    size: sf_math::Fx,
    footprint: Option<(u8, u8)>,
    /// The base shape of the role's strategic icon.
    shape: IconShape,
    /// The role's strategic icon.
    icon: IconId,
}

/// The glTF files of a build: each loaded once, with the model entries (a
/// loaded model and an icon) that the roles' shapes will be.
struct Loader<'a> {
    assets: &'a Path,
    models_ron: &'a str,
    /// `models_ron` parsed, on the first model that needs it (WP0.114e: once per build, not per model);
    /// the error is the message of the parse.
    pack_file: std::cell::OnceCell<Result<PackFile, String>>,
    use_models: bool,
    /// glTF models in the order they are first needed, each file (at a
    /// footprint) once.
    models: Vec<LoadedPack>,
    model_index: BTreeMap<ModelKey, Option<usize>>,
    /// The (model, icon) pairs the roles draw: the model *entries*, which
    /// become shapes.
    entries: Vec<(usize, IconId)>,
    warnings: Vec<String>,
}

impl Loader<'_> {
    /// What `model` makes of the role: a primitive of the role's size, or its
    /// glTF model. `None` for a glTF model that cannot be used (models are
    /// off, or the file does not load: a warning in that case) and the caller
    /// picks the next fallback. `faction` is only for the warning.
    fn source(
        &mut self,
        role: &RoleCtx<'_>,
        faction: Option<Faction>,
        model: &Model,
        base: &Style,
    ) -> Option<Source> {
        let path = match model {
            Model::Shape(shape) => {
                return Some(placeholder(
                    role.size,
                    role.footprint,
                    mesh_of(*shape),
                    role.icon,
                    base,
                ));
            }
            Model::Glb(path) if self.use_models => path,
            Model::Glb(_) => return None,
        };
        // A structure's model is fitted to its footprint, so the same file
        // under two footprints is two models.
        let fit = role.footprint.map(|(w, h)| {
            (
                f32::from(w) * METRES_PER_CELL,
                f32::from(h) * METRES_PER_CELL,
            )
        });
        let key = (path.clone(), role.footprint);
        let found = match self.model_index.get(&key) {
            Some(found) => *found,
            None => {
                let loaded = match self.pack_file.get_or_init(|| {
                    parse_pack_file(self.models_ron).map_err(|e| match e {
                        GlbError::Invalid(m) => m,
                        other => other.to_string(),
                    })
                }) {
                    Ok(file) => load_pack_model_in(file, path, role.shape.into(), self.assets, fit),
                    Err(m) => Err(GlbError::Invalid(m.clone())),
                };
                let found = match loaded {
                    Ok(one) => {
                        self.models.push(one);
                        Some(self.models.len() - 1)
                    }
                    Err(e) => {
                        let who = match faction {
                            Some(f) => format!("{} ({f:?})", role.id),
                            None => role.id.to_owned(),
                        };
                        let then = if faction.is_some() {
                            "drawn with its generic model"
                        } else {
                            "drawn as a primitive"
                        };
                        self.warnings.push(format!("{who}: {e}; {then}"));
                        None
                    }
                };
                self.model_index.insert(key, found);
                found
            }
        }?;
        let entry = self
            .entries
            .iter()
            .position(|e| *e == (found, role.icon))
            .unwrap_or_else(|| {
                self.entries.push((found, role.icon));
                self.entries.len() - 1
            });
        Some(Source::Model(entry))
    }
}

impl Loader<'_> {
    /// The damaged or heavily damaged model of a role (WP6.8): the finished model's file with the
    /// stage's suffix when `model` is a glTF file and that file exists and loads. `None` otherwise,
    /// and the caller keeps the finished look; a missing file is no warning and no error.
    fn damage_source(
        &mut self,
        role: &RoleCtx<'_>,
        faction: Option<Faction>,
        model: &Model,
        base: &Style,
        damage: &Damage,
        stage: DamageStage,
    ) -> Option<Source> {
        let Model::Glb(path) = model else {
            return None;
        };
        if !self.use_models {
            return None;
        }
        let file = state_file(self.assets, &damage.model_of(path, stage)?)?;
        self.source(role, faction, &Model::Glb(file), base)
    }

    /// The source of every stage of a structure under construction (WP6.3), handed to `put` with
    /// the stage's index: the stage's glTF model when `model` is a glTF file whose staged file
    /// exists (the finished file name and the stage's suffix, `build_stages.ron`) and loads, else a
    /// box of the footprint, as high as the stage says.
    fn stage_sources(
        &mut self,
        role: &RoleCtx<'_>,
        faction: Option<Faction>,
        model: &Model,
        base: &Style,
        stages: &BuildStages,
        mut put: impl FnMut(usize, Source),
    ) {
        for (idx, stage) in stages.stages.iter().enumerate() {
            let staged = match model {
                Model::Glb(path) if self.use_models => stages
                    .model_of(path, idx)
                    .and_then(|file| state_file(self.assets, &file)),
                _ => None,
            };
            let from_model =
                staged.and_then(|file| self.source(role, faction, &Model::Glb(file), base));
            let source = from_model.unwrap_or_else(|| {
                let Source::Placeholder {
                    base: chain,
                    icon,
                    mut size_mm,
                } = placeholder(role.size, role.footprint, MeshKind::Cube, role.icon, base)
                else {
                    unreachable!("placeholder() makes a placeholder")
                };
                // As high as the stage says, but never a sliver.
                let height =
                    i64::from(size_mm[1]) * i64::from(stage.fallback_height_permille) / 1000;
                size_mm[1] = height.max(i64::from(stages.fallback_min_height_mm)) as i32;
                Source::Placeholder {
                    base: chain,
                    icon,
                    size_mm,
                }
            });
            put(idx, source);
        }
    }
}

/// The file of a structure state (a build stage or a damage stage) as it lies under `assets`: `file` if it
/// exists, else none. (WP11.6a took a set v5 structure's states from set v4 of the same name; WP11.6c
/// made every set v5 structure its own state files and removed that fallback.)
pub(crate) fn state_file(assets: &Path, file: &str) -> Option<String> {
    assets.join(file).is_file().then(|| file.to_owned())
}

/// The contact shadow a role gets (WP11.7a): infantry and vessels have their own look, an object with
/// hit points (the evidence crate) and everything else is drawn as a vehicle, and an object without any
/// (`hp: 0`, a terrain resource: the ore field) gets none, because it lies in the ground. A structure
/// gets none whatever the class: the instancer skips it.
pub fn shadow_class_of(category: Category, hp: u32) -> sf_render::ShadowClass {
    match category {
        Category::Infantry => sf_render::ShadowClass::Infantry,
        Category::Vessel => sf_render::ShadowClass::Vessel,
        Category::Object if hp == 0 => sf_render::ShadowClass::None,
        _ => sf_render::ShadowClass::Vehicle,
    }
}

/// The barrel pitch of every role of `defs` whose first weapon `look` raises, radians (WP11.8b).
fn barrel_pitches_of(defs: &UnitDefs, look: &VehicleLook) -> BTreeMap<u16, f32> {
    defs.units()
        .iter()
        .filter_map(|d| {
            let pitch = look.pitch_rad(d.weapons.first()?);
            (pitch != 0.0).then_some((d.kind, pitch))
        })
        .collect()
}

impl Roster {
    /// The looks of all roles of `defs` on `base`, the style of the
    /// placeholder shapes (cube, cylinder and cone at vehicle size).
    /// `assets` is the assets directory the model files lie under;
    /// `models_ron` the text of `assets/config/models.ron`. With `use_models`
    /// false no file is read and every role is a primitive. `icons` is the
    /// loaded icon set: a role's `icon` is looked up in it, and a role without
    /// one (or whose name the set does not have, which is a warning) gets the
    /// plain base shape of its `strategic_icon`.
    ///
    /// Fails if the roles and ruins need more than [`sf_render::MAX_SHAPES`] shapes in all, and, with `use_models`, when
    /// the `by_unit` table of `wrecks.ron` names a unit the definitions do not know (refused by name). A
    /// `by_unit` model that cannot be loaded is not a failure: it is a warning by name and the wreck of that
    /// unit takes its size class, while every other model stays. Without `use_models` the table is not read.
    pub fn build(
        defs: &UnitDefs,
        base: &Style,
        icons: &IconAtlas,
        assets: &Path,
        models_ron: &str,
        use_models: bool,
    ) -> Result<Roster, String> {
        Roster::build_with(
            defs,
            base,
            icons,
            assets,
            models_ron,
            use_models,
            &BuildStages::embedded(),
        )
    }

    /// [`Roster::build`] with the construction stages given (a test with a table of its own).
    pub fn build_with(
        defs: &UnitDefs,
        base: &Style,
        icons: &IconAtlas,
        assets: &Path,
        models_ron: &str,
        use_models: bool,
        stages: &BuildStages,
    ) -> Result<Roster, String> {
        Roster::build_full(
            defs,
            base,
            icons,
            assets,
            models_ron,
            use_models,
            stages,
            &Damage::embedded(),
        )
    }

    /// [`Roster::build_with`] with the damage table given too (a test with a table of its own).
    #[allow(clippy::too_many_arguments)]
    pub fn build_full(
        defs: &UnitDefs,
        base: &Style,
        icons: &IconAtlas,
        assets: &Path,
        models_ron: &str,
        use_models: bool,
        stages: &BuildStages,
        damage: &Damage,
    ) -> Result<Roster, String> {
        Roster::build_full_props(
            defs,
            base,
            icons,
            assets,
            models_ron,
            use_models,
            stages,
            damage,
            PropLooks::shipped(),
        )
    }

    /// [`Roster::build_full`] with the looks of the map props given too (a test with a table of its own).
    #[allow(clippy::too_many_arguments)]
    pub fn build_full_props(
        defs: &UnitDefs,
        base: &Style,
        icons: &IconAtlas,
        assets: &Path,
        models_ron: &str,
        use_models: bool,
        stages: &BuildStages,
        damage: &Damage,
        prop_data: &PropLooks,
    ) -> Result<Roster, String> {
        Roster::build_full_wrecks(
            defs,
            base,
            icons,
            assets,
            models_ron,
            use_models,
            stages,
            damage,
            prop_data,
            WreckLooks::shipped(),
        )
    }

    /// [`Roster::build_full_props`] with the looks of wrecks given too (a test with a `by_unit` table of its
    /// own; the vehicle classes must be the shipped ones, because a wreck's class is looked up in those).
    #[allow(clippy::too_many_arguments)]
    pub fn build_full_wrecks(
        defs: &UnitDefs,
        base: &Style,
        icons: &IconAtlas,
        assets: &Path,
        models_ron: &str,
        use_models: bool,
        stages: &BuildStages,
        damage: &Damage,
        prop_data: &PropLooks,
        wreck_data: &WreckLooks,
    ) -> Result<Roster, String> {
        let mut loader = Loader {
            assets,
            models_ron,
            pack_file: std::cell::OnceCell::new(),
            use_models,
            models: Vec::new(),
            model_index: BTreeMap::new(),
            entries: Vec::new(),
            warnings: Vec::new(),
        };
        // What every role (and every faction's entry of a role) is drawn with.
        let mut sources: BTreeMap<LookKey, Source> = BTreeMap::new();
        // What a structure that can be built is drawn with while it goes up: per look and stage.
        let mut stage_sources: BTreeMap<(u16, Option<Faction>, usize), Source> = BTreeMap::new();
        // The damaged models of the roles that have a file for them (WP6.8).
        let mut damage_sources: BTreeMap<(u16, Option<Faction>, DamageStage), Source> =
            BTreeMap::new();

        for def in defs.units() {
            let sim = defs
                .sim_unit(def.kind)
                .ok_or_else(|| format!("{}: no converted role", def.id))?;
            let shape = icon_of(def.strategic_icon);
            let icon = icons.resolve(def.icon.as_deref(), shape);
            if let Some(name) = &def.icon
                && icons.lookup(name).is_none()
            {
                loader.warnings.push(format!(
                    "{}: icon \"{name}\" is not in the icon set; drawn as its base shape",
                    def.id
                ));
            }
            let role = RoleCtx {
                id: &def.id,
                size: sim.size,
                footprint: sim.footprint,
                shape,
                icon,
            };
            // The generic model: always a look. What cannot be drawn as a
            // model is the primitive of what the role is.
            let generic = loader
                .source(&role, None, &def.model, base)
                .unwrap_or_else(|| {
                    let mesh = mesh_of(fallback_shape(def.category));
                    placeholder(sim.size, sim.footprint, mesh, icon, base)
                });
            sources.insert((def.kind, None), generic);
            for stage in DamageStage::DAMAGED {
                if let Some(source) =
                    loader.damage_source(&role, None, &def.model, base, damage, stage)
                {
                    damage_sources.insert((def.kind, None, stage), source);
                }
            }
            let buildable = def.category == Category::Structure && sim.build_ticks > 0;
            if buildable {
                loader.stage_sources(&role, None, &def.model, base, stages, |idx, source| {
                    stage_sources.insert((def.kind, None, idx), source);
                });
            }
            // A faction's own model: a look only if it can be used; otherwise
            // that faction's units are drawn with the generic one.
            for (faction, model) in &def.models {
                if let Some(source) = loader.source(&role, Some(*faction), model, base) {
                    sources.insert((def.kind, Some(*faction)), source);
                    for stage in DamageStage::DAMAGED {
                        if let Some(source) =
                            loader.damage_source(&role, Some(*faction), model, base, damage, stage)
                        {
                            damage_sources.insert((def.kind, Some(*faction), stage), source);
                        }
                    }
                    if buildable {
                        loader.stage_sources(
                            &role,
                            Some(*faction),
                            model,
                            base,
                            stages,
                            |idx, source| {
                                stage_sources.insert((def.kind, Some(*faction), idx), source);
                            },
                        );
                    }
                }
            }
        }
        // What destruction leaves (WP5.5): the wrecks of vehicles by their size, the rubble of structures
        // by their footprint. Presentation only, under kind numbers no role can have.
        let mut extra_names: BTreeMap<u16, String> = BTreeMap::new();
        let wreck_icon = icons.resolve(None, IconShape::Square);
        for (i, class) in wreck_data.vehicles.iter().enumerate() {
            let kind = vehicle_wreck_kind(i);
            let role = RoleCtx {
                id: &class.id,
                size: sf_math::Fx::from_ratio(class.size_tenths, 10),
                footprint: None,
                shape: IconShape::Triangle,
                icon: wreck_icon,
            };
            let source = loader
                .source(&role, None, &Model::Glb(class.model.clone()), base)
                .unwrap_or_else(|| {
                    placeholder(role.size, None, mesh_of(ModelShape::Cube), wreck_icon, base)
                });
            sources.insert((kind.0, None), source);
            extra_names.insert(kind.0, class.id.clone());
        }
        // A unit with a wreck model of its own (WP11.12n-1): refused by name when the unit is unknown; a model
        // that cannot be loaded is a warning and its wreck takes the size class. Without models the table is not
        // read at all: every wreck takes its size class, so the shapes-only roster never fails on it.
        let mut wreck_by_unit: BTreeMap<(u16, Option<Faction>), u16> = BTreeMap::new();
        let mut wreck_ways: BTreeMap<u16, Vec<WreckWay>> = BTreeMap::new();
        let by_unit = if use_models {
            wreck_data.by_unit.as_slice()
        } else {
            &[]
        };
        for (i, entry) in by_unit.iter().enumerate() {
            let unit_kind = defs.kind_of(&entry.unit).ok_or_else(|| {
                format!("wrecks.ron by_unit[{i}]: unknown unit \"{}\"", entry.unit)
            })?;
            let kind = by_unit_wreck_kind(i);
            let id = format!("wreck_{}", entry.unit);
            let role = RoleCtx {
                id: &id,
                size: defs
                    .sim_unit(unit_kind)
                    .map_or(sf_math::Fx::ONE, |u| u.size),
                footprint: None,
                shape: IconShape::Triangle,
                icon: wreck_icon,
            };
            // A model that cannot be loaded costs this entry only: the wreck of the unit takes its size class.
            let Some(source) = loader.source(&role, None, &Model::Glb(entry.model.clone()), base)
            else {
                loader.warnings.push(format!(
                    "wrecks.ron by_unit[{i}] ({}): model \"{}\" cannot be loaded; its wreck takes the size class",
                    entry.unit, entry.model
                ));
                continue;
            };
            sources.insert((kind.0, None), source);
            extra_names.insert(kind.0, id);
            wreck_by_unit.insert((unit_kind, entry.faction), kind.0);
            wreck_ways.insert(kind.0, entry.ways.clone());
        }
        let footprints: std::collections::BTreeSet<(u8, u8)> = defs
            .units()
            .iter()
            .filter(|d| d.category == Category::Structure)
            .filter_map(|d| defs.sim_unit(d.kind).and_then(|u| u.footprint))
            .collect();
        for (w, h) in footprints {
            let (kind, id) = (rubble_kind(w, h), format!("rubble_{w}x{h}"));
            let role = RoleCtx {
                id: &id,
                size: sf_math::Fx::ZERO,
                footprint: Some((w, h)),
                shape: IconShape::Square,
                icon: wreck_icon,
            };
            let source = loader
                .source(
                    &role,
                    None,
                    &Model::Glb(wreck_data.rubble_file(w, h).to_owned()),
                    base,
                )
                .unwrap_or_else(|| {
                    placeholder(
                        role.size,
                        role.footprint,
                        mesh_of(ModelShape::Cube),
                        wreck_icon,
                        base,
                    )
                });
            sources.insert((kind.0, None), source);
            extra_names.insert(kind.0, id);
        }
        // Map props (WP11.14i): each kind standing (and in the damage stages that have a model file) and fallen.
        let mut prop_sources: BTreeMap<(u16, PropPiece), (String, Source)> = BTreeMap::new();
        {
            let prop_defs = sf_data::props::PropDefs::embedded();
            for look in &prop_data.looks {
                let Some(def) = prop_defs.get(&look.id) else {
                    continue;
                };
                let one = |loader: &mut Loader<'_>, piece: &Look| -> Source {
                    let role = RoleCtx {
                        id: &look.id,
                        size: sf_math::Fx::ZERO,
                        // A model made in true metres is not scaled to the footprint (WP11.12o).
                        footprint: prop_fit(def.footprint, piece),
                        shape: IconShape::Square,
                        icon: wreck_icon,
                    };
                    piece
                        .model
                        .as_ref()
                        .and_then(|file| {
                            loader.source(&role, None, &Model::Glb(file.clone()), base)
                        })
                        .unwrap_or_else(|| prop_box(def.footprint, piece.height_tenths, base))
                };
                let standing = one(&mut loader, &look.standing);
                prop_sources.insert((def.kind, PropPiece::Standing), (look.id.clone(), standing));
                if let Some(file) = &look.standing.model {
                    for stage in DamageStage::DAMAGED {
                        let role = RoleCtx {
                            id: &look.id,
                            size: sf_math::Fx::ZERO,
                            footprint: prop_fit(def.footprint, &look.standing),
                            shape: IconShape::Square,
                            icon: wreck_icon,
                        };
                        let model = Model::Glb(file.clone());
                        if let Some(source) =
                            loader.damage_source(&role, None, &model, base, damage, stage)
                        {
                            prop_sources.insert(
                                (def.kind, PropPiece::of_stage(stage)),
                                (look.id.clone(), source),
                            );
                        }
                    }
                }
                if let Some(burnt) = &look.burnt {
                    let source = one(&mut loader, burnt);
                    prop_sources.insert((def.kind, PropPiece::Burnt), (look.id.clone(), source));
                }
                if let Some(fallen) = &look.fallen {
                    let source = one(&mut loader, fallen);
                    prop_sources.insert((def.kind, PropPiece::Fallen), (look.id.clone(), source));
                }
            }
        }
        // A structure with a ruin of its own (WP11.14l-5): refused by name when the structure is unknown; a model
        // that cannot be loaded is a warning and it leaves the rubble of its footprint. As `by_unit`, only with models.
        // Loaded last, so their shapes come after those of the roles.
        let mut ruin_by_unit: BTreeMap<(u16, Faction), u16> = BTreeMap::new();
        let ruins = if use_models {
            wreck_data.ruins.as_slice()
        } else {
            &[]
        };
        for (i, entry) in ruins.iter().enumerate() {
            let unknown = || {
                format!(
                    "wrecks.ron ruins[{i}]: unknown structure \"{}\"",
                    entry.unit
                )
            };
            let unit_kind = defs.kind_of(&entry.unit).ok_or_else(unknown)?;
            let footprint = defs
                .sim_unit(unit_kind)
                .and_then(|u| u.footprint)
                .ok_or_else(unknown)?;
            let kind = ruin_wreck_kind(i);
            let id = format!("ruin_{}", entry.unit);
            let role = RoleCtx {
                id: &id,
                size: sf_math::Fx::ZERO,
                footprint: Some(footprint),
                shape: IconShape::Square,
                icon: wreck_icon,
            };
            let Some(source) = loader.source(&role, None, &Model::Glb(entry.model.clone()), base)
            else {
                loader.warnings.push(format!(
                    "wrecks.ron ruins[{i}] ({}): model \"{}\" cannot be loaded; it leaves the rubble of its footprint",
                    entry.unit, entry.model
                ));
                continue;
            };
            sources.insert((kind.0, None), source);
            extra_names.insert(kind.0, id);
            ruin_by_unit.insert((unit_kind, entry.faction), kind.0);
        }
        let Loader {
            models,
            model_index,
            entries,
            warnings,
            ..
        } = loader;

        // The poses of the wrecks that have ways, from their models (WP11.12n-4); a way the model has no part for goes.
        let mut wreck_poses = BTreeMap::new();
        for (kind, ways) in &mut wreck_ways {
            let Some(Source::Model(i)) = sources.get(&(*kind, None)) else {
                continue;
            };
            if let Some(model) = models[entries[*i].0].models.first() {
                crate::wreck_pose::keep_fitting(ways, model);
                wreck_poses.insert(*kind, WayPoses::of(model, &wreck_data.poses));
            }
        }

        // Fix the numbers: the style's shapes, the variants, the models.
        let mut variants: Vec<(u8, Shape)> = Vec::new();
        let mut variant_at: BTreeMap<Source, usize> = BTreeMap::new();
        // Ascending by kind and then faction, so the numbers do not depend on
        // the order of the file.
        let kinds_by_source: Vec<(LookKey, Source)> = sources.into_iter().collect();
        for source in kinds_by_source
            .iter()
            .map(|(_, source)| source)
            .chain(stage_sources.values())
            .chain(prop_sources.values().map(|(_, source)| source))
        {
            if let Source::Placeholder {
                base: chain,
                icon,
                size_mm,
            } = source
                && !variant_at.contains_key(source)
            {
                variant_at.insert(source.clone(), variants.len());
                let mesh = base.shape(u16::from(*chain)).mesh;
                variants.push((
                    *chain,
                    Shape {
                        mesh,
                        size: size_mm.map(|v| v as f32 / 1000.0),
                        icon: *icon,
                    },
                ));
            }
        }
        let base_count = base.shape_count();
        let model_base = base_count + variants.len();
        if model_base + entries.len() > sf_render::MAX_SHAPES {
            return Err(format!(
                "the roles and ruins need {} shapes, a style takes {}",
                model_base + entries.len(),
                sf_render::MAX_SHAPES
            ));
        }
        let model_files: BTreeMap<u16, String> = entries
            .iter()
            .enumerate()
            .filter_map(|(i, (model, _))| {
                let ((path, _), _) = model_index.iter().find(|(_, f)| **f == Some(*model))?;
                Some(((model_base + i) as u16, path.clone()))
            })
            .collect();
        let mut looks = BTreeMap::new();
        let mut wreck_looks = BTreeMap::new();
        let mut faction_looks = BTreeMap::new();
        for ((kind, faction), source) in kinds_by_source {
            let name = match defs.unit_by_kind(kind) {
                Some(def) => def.id.clone(),
                None => extra_names
                    .get(&kind)
                    .cloned()
                    .ok_or_else(|| format!("kind {kind}: no definition"))?,
            };
            let (shape, model) = match &source {
                Source::Placeholder { .. } => (base_count + variant_at[&source], false),
                Source::Model(i) => (model_base + i, true),
            };
            let look = RoleLook {
                id: name,
                shape: shape as u16,
                model,
            };
            match faction {
                None if kind >= FIRST_WRECK_KIND => {
                    wreck_looks.insert(kind, look);
                }
                None => {
                    looks.insert(kind, look);
                }
                Some(faction) => {
                    faction_looks.insert((kind, faction), look);
                }
            }
        }

        // The looks of the map props.
        let mut prop_looks = BTreeMap::new();
        for ((kind, piece), (id, source)) in &prop_sources {
            let (shape, model) = match source {
                Source::Placeholder { .. } => (base_count + variant_at[source], false),
                Source::Model(i) => (model_base + i, true),
            };
            prop_looks.insert(
                (*kind, *piece),
                RoleLook {
                    id: id.clone(),
                    shape: shape as u16,
                    model,
                },
            );
        }

        // The stage looks, by role and look, in the order of the stages.
        let mut stage_looks: BTreeMap<LookKey, Vec<RoleLook>> = BTreeMap::new();
        for ((kind, faction, _), source) in &stage_sources {
            let def = defs
                .unit_by_kind(*kind)
                .ok_or_else(|| format!("kind {kind}: no definition"))?;
            let (shape, model) = match source {
                Source::Placeholder { .. } => (base_count + variant_at[source], false),
                Source::Model(i) => (model_base + i, true),
            };
            stage_looks
                .entry((*kind, *faction))
                .or_default()
                .push(RoleLook {
                    id: def.id.clone(),
                    shape: shape as u16,
                    model,
                });
        }

        // The damaged looks: models only, so each is its model entry's shape.
        let mut damage_looks = BTreeMap::new();
        for ((kind, faction, stage), source) in &damage_sources {
            let Source::Model(i) = source else {
                unreachable!("a damage source is a model")
            };
            let def = defs
                .unit_by_kind(*kind)
                .ok_or_else(|| format!("kind {kind}: no definition"))?;
            damage_looks.insert(
                (*kind, *faction, *stage),
                RoleLook {
                    id: def.id.clone(),
                    shape: (model_base + i) as u16,
                    model: true,
                },
            );
        }

        // The models as one pack: the loaded models in order, then one shape per
        // entry: its model's chain (the meshes are shared) and its icon.
        // Joined in one pass (`ModelSet::concat_all`); the meshes are shared with `models` and the cache.
        let pack = (!models.is_empty())
            .then(|| {
                ModelSet::concat_all(models.iter().map(|m| &m.set))
                    .expect("a few models fit in a mesh table")
            })
            .map(|set| LoadedPack {
                set,
                icons: Vec::new(),
                models: models.into_iter().flat_map(|m| m.models).collect(),
            })
            .map(|mut all| {
                let chains: Vec<usize> = entries.iter().map(|e| e.0).collect();
                all.set = all
                    .set
                    .with_chains(&chains)
                    .expect("every entry is a loaded model");
                all.icons = entries.iter().map(|e| e.1).collect();
                all
            });
        let shadow_classes = defs
            .units()
            .iter()
            .map(|d| (d.kind, shadow_class_of(d.category, d.hp)))
            .collect();
        let barrel_pitches = barrel_pitches_of(defs, &VehicleLook::embedded());
        Ok(Roster {
            looks,
            shadow_classes,
            barrel_pitches,
            wreck_looks,
            wreck_by_unit,
            ruin_by_unit,
            wreck_ways,
            wreck_poses,
            prop_looks,
            faction_looks,
            variants,
            pack,
            model_files,
            stage_looks,
            stages: stages.clone(),
            damage_looks,
            damage: damage.clone(),
            warnings,
        })
    }

    /// The model file the shape is drawn from, relative to `assets/`; `None` for a shape that is no glTF model.
    pub fn model_file_of(&self, shape: u16) -> Option<&str> {
        self.model_files.get(&shape).map(String::as_str)
    }

    /// Every shape drawn from a model file with that file, in shape order.
    pub fn model_files(&self) -> impl Iterator<Item = (u16, &str)> {
        self.model_files.iter().map(|(s, f)| (*s, f.as_str()))
    }

    /// The shape a piece of the prop kind `kind` (its number in `prop_defs.ron`) is drawn as (WP11.14i), if the
    /// kind has that piece: every kind has [`PropPiece::Standing`], a destructible one [`PropPiece::Fallen`], and a
    /// damaged piece exists only where the model file with the stage's suffix does.
    pub fn prop_shape(&self, kind: u16, piece: PropPiece) -> Option<u16> {
        self.prop_looks.get(&(kind, piece)).map(|l| l.shape)
    }

    /// Every prop look, in kind and piece order (the F1 panel and the tests).
    pub fn prop_looks(&self) -> impl Iterator<Item = ((u16, PropPiece), &RoleLook)> {
        self.prop_looks.iter().map(|(k, l)| (*k, l))
    }

    /// The pitch the barrel of the role `kind` is drawn at (WP11.8b), radians above level: 0 for a role whose
    /// first weapon has no pitch in `vehicle_look.ron`, and for a kind that is not a role.
    pub fn barrel_pitch(&self, kind: Kind) -> f32 {
        self.barrel_pitches.get(&kind.0).copied().unwrap_or(0.0)
    }

    /// The pitches again from another look (a test with a table of its own).
    pub fn set_vehicle_look(&mut self, defs: &UnitDefs, look: &VehicleLook) {
        self.barrel_pitches = barrel_pitches_of(defs, look);
    }

    /// The class of contact shadow of the role `kind` (WP11.7a); `None` for a kind that is not a role.
    pub fn shadow_class(&self, kind: Kind) -> Option<sf_render::ShadowClass> {
        self.shadow_classes.get(&kind.0).copied()
    }

    /// The stages the construction looks follow.
    pub fn stages(&self) -> &BuildStages {
        &self.stages
    }

    /// The damage table (`assets/config/damage.ron`) the damaged looks follow.
    pub fn damage(&self) -> &Damage {
        &self.damage
    }

    /// The shape of a damaged or heavily damaged object of this kind owned by `faction` (WP6.8): the
    /// stage's model of the look the object has (the faction's own model, or the role's generic one;
    /// a faction look never borrows the other look's damaged model). `None` for an intact object and
    /// for a role with no such model; the caller then draws the finished look.
    pub fn shape_damaged(
        &self,
        kind: Kind,
        faction: Option<Faction>,
        stage: DamageStage,
    ) -> Option<u16> {
        let own = faction.filter(|f| self.faction_looks.contains_key(&(kind.0, *f)));
        self.damage_looks
            .get(&(kind.0, own, stage))
            .map(|l| l.shape)
    }

    /// The damaged looks, ascending by kind, then look, then stage (a test, a tool).
    pub fn damage_looks(
        &self,
    ) -> impl Iterator<Item = (Kind, Option<Faction>, DamageStage, &RoleLook)> {
        self.damage_looks
            .iter()
            .map(|(&(k, f, s), l)| (Kind(k), f, s, l))
    }

    /// The shape of a structure of this kind owned by `faction` while it is `permille` thousandths
    /// built (WP6.3): the stage model, or the box that stands in for it. `None` for a role that
    /// cannot be built; the caller then draws the finished look.
    pub fn shape_under_construction(
        &self,
        kind: Kind,
        faction: Option<Faction>,
        permille: u16,
    ) -> Option<u16> {
        let stage = self.stages.stage_at(permille);
        let looks = faction
            .and_then(|f| self.stage_looks.get(&(kind.0, Some(f))))
            .or_else(|| self.stage_looks.get(&(kind.0, None)))?;
        looks.get(stage).map(|l| l.shape)
    }

    /// The look a structure has at stage `stage`, for a test or a tool: like
    /// [`Roster::shape_under_construction`] by stage index.
    pub fn stage_look(
        &self,
        kind: Kind,
        faction: Option<Faction>,
        stage: usize,
    ) -> Option<&RoleLook> {
        faction
            .and_then(|f| self.stage_looks.get(&(kind.0, Some(f))))
            .or_else(|| self.stage_looks.get(&(kind.0, None)))
            .and_then(|v| v.get(stage))
    }

    /// The generic look of the role with this kind number (its `model`).
    pub fn look(&self, kind: Kind) -> Option<&RoleLook> {
        self.looks.get(&kind.0)
    }

    /// The look of a unit of this role owned by `faction`: the faction's own
    /// model if the role has one that could be used, else the generic look.
    /// `None` (an owner that is no known side) gets the generic look.
    pub fn look_for(&self, kind: Kind, faction: Option<Faction>) -> Option<&RoleLook> {
        faction
            .and_then(|f| self.faction_looks.get(&(kind.0, f)))
            .or_else(|| self.look(kind))
    }

    /// The shape an entity of this kind is drawn as, whoever owns it; `None`
    /// for a number that is no role.
    pub fn shape_of(&self, kind: Kind) -> Option<u16> {
        self.look(kind).map(|l| l.shape)
    }

    /// The shape of a unit of this kind owned by `faction`
    /// ([`Roster::look_for`]).
    pub fn shape_for(&self, kind: Kind, faction: Option<Faction>) -> Option<u16> {
        self.look_for(kind, faction).map(|l| l.shape)
    }

    /// The looks that factions' own models give roles, ascending by kind and
    /// then faction.
    pub fn faction_looks(&self) -> impl Iterator<Item = (Kind, Faction, &RoleLook)> {
        self.faction_looks
            .iter()
            .map(|(&(k, f), l)| (Kind(k), f, l))
    }

    /// The shape a wreck or a pile of rubble is drawn as (WP5.5): the model of its class (a vehicle's
    /// by its size, rubble's by its footprint), or a dark primitive of its size if the model is not
    /// there. `None` for rubble of a footprint no structure of the definitions has.
    pub fn wreck_shape(&self, w: &WreckView) -> Option<u16> {
        self.wreck_looks.get(&self.wreck_kind(w).0).map(|l| l.shape)
    }

    /// The kind number of the look of this wreck: the model of its unit when `wrecks.ron` lists one, else
    /// its size class (rubble by footprint).
    pub fn wreck_kind(&self, w: &WreckView) -> Kind {
        wreck_kind_with(&self.wreck_by_unit, &self.ruin_by_unit, w)
    }

    /// The way this wreck is broken, when its unit has a model of its own (WP11.12n-1).
    pub fn wreck_way(&self, w: &WreckView) -> Option<WreckWay> {
        let ways = self.wreck_ways.get(&self.wreck_kind(w).0)?;
        way_of(w, ways)
    }

    /// How the turret and the guns of this wreck lie (WP11.12n-4): one of the poses of its way, the model as it is for
    /// a wreck without a way.
    pub fn wreck_pose(&self, w: &WreckView) -> sf_render::WreckPose {
        let poses = self.wreck_poses.get(&self.wreck_kind(w).0);
        match (poses, self.wreck_way(w)) {
            (Some(p), Some(way)) => p.get(way, variant_of(w)),
            _ => sf_render::WreckPose::REST,
        }
    }

    /// The looks of what destruction leaves, ascending by their reserved kind number (WP5.5).
    pub fn wreck_looks(&self) -> impl Iterator<Item = (Kind, &RoleLook)> {
        self.wreck_looks.iter().map(|(&k, l)| (Kind(k), l))
    }

    /// The id of the role (`light_tank`).
    pub fn name_of(&self, kind: Kind) -> Option<&str> {
        self.look(kind).map(|l| l.id.as_str())
    }

    /// Every role with its look, ascending by kind.
    pub fn looks(&self) -> impl Iterator<Item = (Kind, &RoleLook)> {
        self.looks.iter().map(|(&k, l)| (Kind(k), l))
    }

    /// `base` followed by the size variants: the style to put the glTF models
    /// after (`crate::runner::apply_pack`).
    pub fn style(&self, base: &Style) -> Style {
        base.with_variants(&self.variants)
            .expect("the shape count was checked when the roster was built")
    }

    /// The glTF models of the roles, drawn after the variants. `None` if no
    /// role uses a model.
    pub fn pack(&self) -> Option<&LoadedPack> {
        self.pack.as_ref()
    }

    /// The model set for [`Roster::style`] and the models: the placeholder
    /// chains of the style, then the glTF models.
    pub fn model_set(&self, style: &Style) -> Option<ModelSet> {
        let set = ModelSet::from_style(style);
        match &self.pack {
            Some(pack) => set.concat(&pack.set),
            None => Some(set),
        }
    }
}

/// A role drawn as a primitive of `mesh`, at the size of the role.
fn placeholder(
    size: sf_math::Fx,
    footprint: Option<(u8, u8)>,
    mesh: MeshKind,
    icon: IconId,
    base: &Style,
) -> Source {
    let chain = base
        .shapes()
        .iter()
        .position(|s| s.mesh == mesh)
        .unwrap_or(0);
    let own = base.shape(chain as u16).size;
    let size = match footprint {
        // A structure: 4 m per cell on each side.
        Some((w, h)) => [
            f32::from(w) * METRES_PER_CELL,
            STRUCTURE_BASE_HEIGHT + f32::from(w.min(h)),
            f32::from(h) * METRES_PER_CELL,
        ],
        // A unit or an object: as wide as it is, in the proportions of the
        // primitive. A role of size zero keeps the primitive's own size.
        None => {
            let wide = cells_to_metres(size);
            if wide > 0.0 && own[0] > 0.0 {
                own.map(|v| v * wide / own[0])
            } else {
                own
            }
        }
    };
    Source::Placeholder {
        base: chain as u8,
        icon,
        size_mm: size.map(mm),
    }
}

/// The footprint a prop's model is scaled to fit: its kind's, or none for a model made in true metres (`natural_size`
/// of `prop_looks.ron`, WP11.12o), which keeps its size.
pub(crate) fn prop_fit(footprint: (u8, u8), look: &Look) -> Option<(u8, u8)> {
    (!look.natural_size).then_some(footprint)
}

/// The box a prop is drawn as without a model (WP11.14i): its footprint, `height_tenths` tenths of a metre
/// high, on the cube's chain.
fn prop_box(footprint: (u8, u8), height_tenths: i64, base: &Style) -> Source {
    let chain = base
        .shapes()
        .iter()
        .position(|s| s.mesh == mesh_of(ModelShape::Cube))
        .unwrap_or(0);
    let size = [
        f32::from(footprint.0) * METRES_PER_CELL,
        height_tenths as f32 / 10.0,
        f32::from(footprint.1) * METRES_PER_CELL,
    ];
    Source::Placeholder {
        base: chain as u8,
        icon: IconId::default(),
        size_mm: size.map(mm),
    }
}

/// The kind numbers of the looks of what destruction leaves: above any role (the definitions keep
/// kind numbers well below `MAX_UNIT_KIND`).
const FIRST_WRECK_KIND: u16 = 0xFE00;

/// The kind number of the look of vehicle wreck class `i` of `wrecks.ron` (at most
/// [`crate::wreck_looks::MAX_VEHICLE_CLASSES`], checked when the file is parsed).
fn vehicle_wreck_kind(i: usize) -> Kind {
    Kind(0xFFF0 + i as u16)
}

/// The kind number of the look of the rubble of a `w` x `h` structure.
fn rubble_kind(w: u8, h: u8) -> Kind {
    Kind(0xFE00 + u16::from(w) * 16 + u16::from(h))
}

/// The kind number of the look of the wreck model of the `i`-th `by_unit` entry of `wrecks.ron`: in the
/// free range between the rubble kinds (`0xFE00..=0xFEFF`) and the vehicle classes (`0xFFF0..`).
fn by_unit_wreck_kind(i: usize) -> Kind {
    Kind(0xFF00 + i as u16)
}

/// The kind number of the look of the `i`-th entry of `ruins` of `wrecks.ron`: after the `by_unit` range.
fn ruin_wreck_kind(i: usize) -> Kind {
    Kind(0xFF40 + i as u16)
}

/// The kind number of the look of this wreck or pile of rubble; `by_unit` maps a unit kind to the look
/// kind of its own model, `ruins` a structure and its faction to the look kind of its ruin.
fn wreck_kind_with(
    by_unit: &BTreeMap<(u16, Option<Faction>), u16>,
    ruins: &BTreeMap<(u16, Faction), u16>,
    w: &WreckView,
) -> Kind {
    let own = faction_of_owner(w.owner.0).and_then(|f| by_unit.get(&(w.unit.0, Some(f))));
    match (w.kind, w.footprint) {
        (WreckKind::Rubble, Some(f)) => faction_of_owner(w.owner.0)
            .and_then(|fa| ruins.get(&(w.unit.0, fa)))
            .map_or_else(|| rubble_kind(f.width, f.height), |&k| Kind(k)),
        _ if own.is_some() || by_unit.contains_key(&(w.unit.0, None)) => {
            Kind(*own.unwrap_or_else(|| &by_unit[&(w.unit.0, None)]))
        }
        _ => {
            let tenths =
                (w.size.raw() * 10 + (1 << (sf_math::FRAC_BITS - 1))) >> sf_math::FRAC_BITS;
            vehicle_wreck_kind(WreckLooks::shipped().vehicle_class(tenths))
        }
    }
}

/// The path of `models.ron` under the assets root, for callers.
pub const MODELS_FILE: &str = MODELS_CONFIG;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::looks::Looks;
    use crate::sim_snapshot::SimSnapshot;

    fn assets() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    fn base() -> Style {
        Style::embedded().scaled(3.0)
    }

    fn models_ron() -> String {
        std::fs::read_to_string(assets().join(MODELS_CONFIG)).unwrap()
    }

    /// The whole style the instancer gets: the placeholders, the size
    /// variants and the models.
    fn full_style(roster: &Roster) -> Style {
        let style = roster.style(&base());
        match roster.pack() {
            Some(pack) => pack.style_after(&style).unwrap(),
            None => style,
        }
    }

    fn icons() -> IconAtlas {
        let atlas = IconAtlas::load(&assets().join("icons"));
        assert!(atlas.warnings().is_empty(), "{:?}", atlas.warnings());
        atlas
    }

    fn built(use_models: bool) -> (UnitDefs, Roster) {
        let defs = UnitDefs::embedded();
        let roster = Roster::build(
            &defs,
            &base(),
            &icons(),
            &assets(),
            &models_ron(),
            use_models,
        )
        .unwrap();
        (defs, roster)
    }

    /// WP13.1g: a ghost's shape is saved in two bytes, so only the style bounds the roster: it builds with more
    /// than 255 shapes and is refused past 1024.
    #[test]
    fn the_roster_builds_past_255_shapes_up_to_the_style_limit() {
        let padded = |n: usize| {
            let mut shapes = base().shapes().to_vec();
            shapes.resize(n, shapes[0]);
            let style = base().with_shapes(shapes).unwrap();
            let defs = UnitDefs::embedded();
            Roster::build(&defs, &style, &icons(), &assets(), "", false)
                .map(|roster| roster.style(&style).shape_count())
        };
        assert_eq!(sf_render::MAX_SHAPES, 1024);
        assert!(padded(300).unwrap() > 300);
        let e = padded(1024).unwrap_err();
        assert!(e.ends_with("shapes, a style takes 1024"), "{e}");
    }

    /// WP0.114e: a second roster of the same files decodes no model file; the first may (or may not,
    /// if a test beside it filled the cache), and the two rosters are the same.
    #[test]
    fn a_second_roster_decodes_no_model_file() {
        let (_, first) = built(true);
        let before = sf_render::glb::decode_stats();
        let (_, second) = built(true);
        let after = sf_render::glb::decode_stats();
        assert_eq!(
            after.files, before.files,
            "the second build read model files again"
        );
        assert!(
            second.pack().is_some(),
            "the roster has models, or the test proves nothing"
        );
        assert_eq!(
            first.pack().map(|p| p.models.len()),
            second.pack().map(|p| p.models.len())
        );
        assert_eq!(first.warnings, second.warnings);
    }

    /// WP0.114e: a roster holds each mesh once (its models and its model set name the same allocation), and
    /// a model that is not fitted to a footprint is the cache's own, the same in two rosters.
    #[test]
    fn a_roster_shares_its_meshes_instead_of_copying_them() {
        let ((_, first), (_, second)) = (built(true), built(true));
        let (first, second) = (first.pack().unwrap(), second.pack().unwrap());
        let of_models = |pack: &LoadedPack| -> Vec<_> {
            pack.models
                .iter()
                .flat_map(|m| &m.levels)
                .flat_map(|l| &l.parts)
                .map(|p| p.mesh.clone())
                .collect()
        };
        let meshes = of_models(second);
        assert_eq!(meshes.len(), second.set.extra_meshes().len());
        for (model, set) in meshes.iter().zip(second.set.extra_meshes()) {
            assert!(std::sync::Arc::ptr_eq(model, set));
        }
        let shared = of_models(first)
            .iter()
            .zip(&meshes)
            .filter(|(a, b)| std::sync::Arc::ptr_eq(a, b))
            .count();
        assert!(shared > 0, "the vehicles are not fitted, so not copied");
        let joined = ModelSet::from_style(&base()).concat(&second.set).unwrap();
        let ours = joined.extra_meshes().iter().rev();
        for (joined, set) in ours.zip(second.set.extra_meshes().iter().rev()) {
            assert!(std::sync::Arc::ptr_eq(joined, set));
        }
    }

    #[test]
    fn every_role_has_a_look_inside_the_style() {
        let (defs, roster) = built(true);
        let style = full_style(&roster);
        assert_eq!(roster.looks().count(), defs.units().len());
        assert!(roster.warnings.is_empty(), "{:?}", roster.warnings);
        for def in defs.units() {
            let look = roster.look(Kind(def.kind)).expect(&def.id);
            assert_eq!(look.id, def.id);
            assert!(usize::from(look.shape) < style.shape_count(), "{}", def.id);
        }
        assert_eq!(roster.shape_of(Kind(999)), None);
        assert_eq!(roster.name_of(Kind(999)), None);
        assert_eq!(roster.name_of(Kind(19)), Some("light_tank"));
        // The model set has a chain for every shape of the style.
        let set = roster.model_set(&roster.style(&base())).unwrap();
        assert_eq!(set.models().len(), style.shape_count());
    }

    /// The shipped definitions built into a roster after `edit` changed the
    /// text of `unit_defs.ron` (for what the shipped roles no longer do, such
    /// as two roles drawn with one file).
    fn built_with(edit: impl Fn(&str) -> String) -> (UnitDefs, Roster) {
        use sf_data::units::{
            DefFile, DefSources, EMBEDDED_CLASSES, EMBEDDED_UNITS, EMBEDDED_WEAPONS,
        };
        let units = edit(&EMBEDDED_UNITS.replace("\r\n", "\n"));
        let (classes, weapons) = (
            EMBEDDED_CLASSES.replace("\r\n", "\n"),
            EMBEDDED_WEAPONS.replace("\r\n", "\n"),
        );
        let sources = DefSources {
            classes: DefFile {
                name: "classes.ron",
                text: &classes,
            },
            weapons: DefFile {
                name: "weapons.ron",
                text: &weapons,
            },
            units: DefFile {
                name: "units.ron",
                text: &units,
            },
        };
        let defs = UnitDefs::from_sources(&sources, Some(&assets())).unwrap();
        let roster =
            Roster::build(&defs, &base(), &icons(), &assets(), &models_ron(), true).unwrap();
        (defs, roster)
    }

    #[test]
    fn the_roles_with_a_glb_use_it_and_the_rest_are_primitives() {
        let (defs, roster) = built(true);
        for def in defs.units() {
            let model = matches!(def.model, Model::Glb(_));
            assert_eq!(
                roster.look(Kind(def.kind)).unwrap().model,
                model,
                "{}",
                def.id
            );
        }
        // The shipped roles name a file of their own each. To see how roles
        // that name one file are drawn, give the decoy the tower's file and the
        // transport truck the repair truck's (the testpack ones they had).
        let (defs, roster) = built_with(|text| {
            text.replace(
                "set_v6/meridian_decoy_emplacement.glb",
                "testpack_v1/models/verdedigingstoren.glb",
            )
            .replace(
                "set_v6/veyran_transport_truck.glb",
                "testpack_v1/models/pantserwagen.glb",
            )
        });
        // Two roles with the same file and icon are one shape (the decoy has
        // the tower's icon on purpose); with different icons they are two
        // shapes that share one model: the same chain, so the same meshes.
        let shape = |id: &str| roster.look(Kind(defs.kind_of(id).unwrap())).unwrap().shape;
        assert_eq!(shape("defence_tower"), shape("decoy_emplacement"));
        assert_ne!(shape("repair_truck"), shape("transport_truck"));
        let set = roster.model_set(&roster.style(&base())).unwrap();
        let meshes = |id: &str| {
            set.model(shape(id))
                .meshes()
                .map(|m| m.index())
                .collect::<Vec<_>>()
        };
        assert_eq!(meshes("repair_truck"), meshes("transport_truck"));
        assert!(!meshes("repair_truck").is_empty());
        // More shapes than loaded models: the icons make shapes, the files
        // are loaded (and their meshes uploaded) once.
        let pack = roster.pack().unwrap();
        assert!(pack.models.len() < pack.set.models().len());
        assert_eq!(pack.icons.len(), pack.set.models().len());
        // Primitives of one size and icon are one shape; with another icon
        // they are another shape on the same primitive.
        let style = full_style(&roster);
        assert_ne!(shape("rifleman"), shape("engineer"));
        assert_eq!(
            style.shape(shape("rifleman")).mesh,
            style.shape(shape("engineer")).mesh
        );
        // The models come after the variants.
        let first_model = roster
            .looks()
            .filter(|(_, l)| l.model)
            .map(|(_, l)| l.shape)
            .min()
            .unwrap();
        let last_primitive = roster
            .looks()
            .filter(|(_, l)| !l.model)
            .map(|(_, l)| l.shape)
            .max()
            .unwrap();
        assert!(last_primitive < first_model);
    }

    #[test]
    fn without_models_every_role_is_a_primitive() {
        let (defs, roster) = built(false);
        assert!(roster.pack().is_none());
        assert!(roster.looks().all(|(_, l)| !l.model));
        let style = full_style(&roster);
        assert_eq!(
            style.shape_count(),
            base().shape_count() + roster.variants.len()
        );
        // A glb role takes the primitive its sort of thing gets: a vehicle a
        // cone, a structure a cube, infantry a cylinder.
        let mesh = |id: &str| {
            let kind = defs.kind_of(id).unwrap();
            style.shape(roster.shape_of(Kind(kind)).unwrap()).mesh
        };
        assert_eq!(mesh("light_tank"), MeshKind::Cone);
        assert_eq!(mesh("power_plant"), MeshKind::Cube);
        assert_eq!(
            mesh("sniper"),
            MeshKind::Cylinder,
            "infantry with a glb file"
        );
        assert_eq!(mesh("fuel_depot"), MeshKind::Cube, "an object's glb file");
        assert_eq!(mesh("gunboat"), MeshKind::Cone, "a vessel's glb file");
        // A role that names a primitive keeps it (the infantry's own is a cone,
        // not the cylinder its sort of thing gets).
        assert_eq!(mesh("rifleman"), MeshKind::Cone);
        // A role with a glb file and no primitive of its own: infantry get the cylinder.
        assert_eq!(mesh("heavy_gun_team"), MeshKind::Cylinder);
        assert_eq!(mesh("barracks"), MeshKind::Cube);
    }

    #[test]
    fn a_missing_model_file_falls_back_to_a_primitive_and_says_so() {
        let empty = std::env::temp_dir().join(format!("sf_roster_empty_{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let defs = UnitDefs::embedded();
        let roster = Roster::build(&defs, &base(), &icons(), &empty, &models_ron(), true);
        std::fs::remove_dir_all(&empty).ok();
        let roster = roster.unwrap();
        assert!(roster.pack().is_none());
        assert!(roster.looks().all(|(_, l)| !l.model));
        // One warning per file and footprint, naming the first role that wanted it.
        let glb_files = defs
            .units()
            .iter()
            .flat_map(|d| {
                d.all_models()
                    .filter(|m| matches!(m, Model::Glb(_)))
                    .map(|m| (format!("{m:?}"), d.footprint.map(|f| (f.width, f.height))))
            })
            .collect::<std::collections::BTreeSet<_>>();
        // Plus one for each look of what destruction leaves (WP5.5), whose models are missing too, and for each
        // model of a map prop (WP11.14i) at its footprint; a file asked for at one footprint twice warns once.
        let wrecks = WreckLooks::shipped();
        let wreck_keys = wrecks
            .vehicles
            .iter()
            .map(|v| (format!("{:?}", Model::Glb(v.model.clone())), None))
            .chain(
                wrecks
                    .by_unit
                    .iter()
                    .map(|b| (format!("{:?}", Model::Glb(b.model.clone())), None)),
            )
            .chain(
                defs.units()
                    .iter()
                    .filter(|d| d.category == Category::Structure)
                    .filter_map(|d| defs.sim_unit(d.kind).and_then(|u| u.footprint))
                    .map(|(w, h)| {
                        (
                            format!("{:?}", Model::Glb(wrecks.rubble_file(w, h).to_owned())),
                            Some((w, h)),
                        )
                    }),
            );
        // Each ruin (WP11.14l-5) is a model of its own, fitted to its structure's footprint.
        let ruin_keys = wrecks.ruins.iter().map(|r| {
            let footprint = defs
                .kind_of(&r.unit)
                .and_then(|k| defs.sim_unit(k))
                .and_then(|u| u.footprint);
            (format!("{:?}", Model::Glb(r.model.clone())), footprint)
        });
        let prop_defs = sf_data::props::PropDefs::embedded();
        let prop_keys = PropLooks::shipped().looks.iter().flat_map(|l| {
            let footprint = prop_defs.get(&l.id).map(|d| d.footprint);
            std::iter::once(&l.standing)
                .chain(l.fallen.as_ref())
                .chain(l.burnt.as_ref())
                .filter_map(move |p| {
                    p.model.clone().map(|m| {
                        (
                            format!("{:?}", Model::Glb(m)),
                            footprint.and_then(|f| prop_fit(f, p)),
                        )
                    })
                })
        });
        let all_keys: std::collections::BTreeSet<_> = glb_files
            .iter()
            .cloned()
            .chain(wreck_keys)
            .chain(prop_keys)
            .chain(ruin_keys)
            .collect();
        assert!(all_keys.len() > glb_files.len() + roster.wreck_looks().count());
        assert_eq!(
            roster.warnings.len(),
            // Each `by_unit` entry adds the warning by name that its wreck takes the size class (WP11.12n-3).
            all_keys.len() + wrecks.by_unit.len() + wrecks.ruins.len(),
            "{:?}",
            roster.warnings
        );
        assert!(
            roster
                .warnings
                .iter()
                .all(|w| w.contains("drawn as a primitive")
                    || w.contains("drawn with its generic model")
                    || w.contains("its wreck takes the size class")
                    || w.contains("it leaves the rubble of its footprint"))
        );
    }

    #[test]
    fn a_primitive_structure_is_drawn_at_its_footprint() {
        let (defs, roster) = built(true);
        let style = full_style(&roster);
        let mut seen = 0;
        for def in defs.units() {
            let (Some(fp), Model::Shape(_)) = (def.footprint, &def.model) else {
                continue;
            };
            let shape = style.shape(roster.shape_of(Kind(def.kind)).unwrap());
            let cell = METRES_PER_CELL;
            assert_eq!(shape.size[0], f32::from(fp.width) * cell, "{}", def.id);
            assert_eq!(shape.size[2], f32::from(fp.height) * cell, "{}", def.id);
            seen += 1;
        }
        // The generic look of the structures of both factions is still a
        // primitive (what an owner without a faction model gets): five of them.
        assert_eq!(seen, 6, "structures with a primitive");
    }

    #[test]
    fn a_glb_structure_is_scaled_to_fit_its_footprint() {
        let (defs, roster) = built(true);
        let style = full_style(&roster);
        let mut seen = 0;
        for def in defs.units() {
            let (Some(fp), Model::Glb(_)) = (def.footprint, &def.model) else {
                continue;
            };
            let shape = style.shape(roster.shape_of(Kind(def.kind)).unwrap());
            let (w, h) = (
                f32::from(fp.width) * METRES_PER_CELL,
                f32::from(fp.height) * METRES_PER_CELL,
            );
            assert!(
                shape.size[0] <= w + 0.01 && shape.size[2] <= h + 0.01,
                "{}",
                def.id
            );
            // It fills one side of the footprint (the uniform scale is set by
            // the tighter one).
            assert!(
                (shape.size[0] - w).abs() < 0.01 || (shape.size[2] - h).abs() < 0.01,
                "{}: {:?} in {w} x {h}",
                def.id,
                shape.size
            );
            seen += 1;
        }
        assert!(seen >= 4, "{seen} glb structures");
    }

    #[test]
    fn a_primitive_unit_is_as_wide_as_its_size() {
        let (defs, roster) = built(true);
        let style = full_style(&roster);
        // The generic looks of the infantry of both factions: primitives (the
        // factions' own looks are set v3 models).
        for id in ["rifleman", "rocket_trooper", "engineer", "scout"] {
            let def = defs.unit(id).unwrap();
            let sim = defs.sim_unit(def.kind).unwrap();
            let shape = style.shape(roster.shape_of(Kind(def.kind)).unwrap());
            let wide = cells_to_metres(sim.size);
            assert!(
                (shape.size[0] - wide).abs() < 0.002,
                "{id}: {} vs {wide}",
                shape.size[0]
            );
            assert!((shape.size[2] - wide).abs() < 0.002, "{id}");
        }
    }

    #[test]
    fn every_role_gets_the_icon_of_its_definition() {
        let atlas = icons();
        for use_models in [true, false] {
            let (defs, roster) = built(use_models);
            let style = full_style(&roster);
            for def in defs.units() {
                let shape = style.shape(roster.shape_of(Kind(def.kind)).unwrap());
                // The picture the name gives, else the base shape.
                let want = atlas.resolve(def.icon.as_deref(), icon_of(def.strategic_icon));
                assert_eq!(shape.icon, want, "{}", def.id);
                match &def.icon {
                    // A role with an icon of its own is not a plain shape...
                    Some(name) => {
                        assert!(atlas.lookup(name).is_some(), "{}: {name}", def.id);
                        if name != "civilian" {
                            assert!(shape.icon.0 >= 4, "{}: {name}", def.id);
                        }
                    }
                    // ...and one without gets the plain shape of its category.
                    None => assert_eq!(
                        shape.icon,
                        IconId::from(icon_of(DataIcon::of_category(def.category))),
                        "{}",
                        def.id
                    ),
                }
            }
        }
    }

    /// Every role of the art brief has a picture of its own in the shipped
    /// set, and the four roles that are not in it are drawn as base shapes.
    #[test]
    fn the_shipped_set_covers_every_role_of_the_art_brief() {
        let defs = UnitDefs::embedded();
        let atlas = icons();
        let without: Vec<&str> = defs
            .units()
            .iter()
            .filter(|d| d.icon.is_none())
            .map(|d| d.id.as_str())
            .collect();
        assert_eq!(
            without,
            [
                "evidence_crate",
                "bridge_segment",
                "rail_spur",
                "ore_field",
                "ore_silo"
            ]
        );
        assert_eq!(defs.units().len() - without.len(), 41);
        for d in defs.units() {
            if let Some(name) = &d.icon {
                assert!(atlas.lookup(name).is_some(), "{}: no icon {name}", d.id);
            }
        }
    }

    /// An icon name the set does not have is a warning, and the role is drawn
    /// as the base shape of its category, whatever else is wrong.
    #[test]
    fn an_unknown_icon_falls_back_to_the_base_shape_and_says_so() {
        let defs = UnitDefs::embedded();
        let atlas = IconAtlas::base();
        // The plain base atlas has no role pictures at all: every named icon
        // is missing, so each role is its base shape and each has a warning.
        let roster = Roster::build(&defs, &base(), &atlas, &assets(), "", false).unwrap();
        let style = full_style(&roster);
        let named = defs.units().iter().filter(|d| d.icon.is_some()).count();
        assert_eq!(roster.warnings.len(), named, "{:?}", roster.warnings);
        assert!(roster.warnings[0].contains("is not in the icon set"));
        for def in defs.units() {
            let shape = style.shape(roster.shape_of(Kind(def.kind)).unwrap());
            assert_eq!(
                shape.icon,
                IconId::from(icon_of(def.strategic_icon)),
                "{}",
                def.id
            );
            assert!(shape.icon.0 < 4, "{}", def.id);
        }
        // The vessel falls back to the half-circle.
        let gunboat = defs.kind_of("gunboat").unwrap();
        assert_eq!(
            style.shape(roster.shape_of(Kind(gunboat)).unwrap()).icon,
            IconId::from(IconShape::HalfCircle)
        );
    }

    #[test]
    fn a_variant_keeps_the_level_of_detail_chain_of_its_primitive() {
        let (_, roster) = built(false);
        let style = full_style(&roster);
        let set = ModelSet::from_style(&style);
        let cone = base()
            .shapes()
            .iter()
            .position(|s| s.mesh == MeshKind::Cone)
            .unwrap();
        let levels = |i: usize| set.models()[i].levels().len();
        assert!(levels(cone) > 1, "the cone has a chain");
        for (i, shape) in style.shapes().iter().enumerate() {
            if shape.mesh == MeshKind::Cone {
                assert_eq!(levels(i), levels(cone), "shape {i}");
            }
        }
    }

    #[test]
    fn the_numbers_do_not_depend_on_the_order_of_the_file() {
        // Built twice from the same definitions: the same numbers.
        let (_, a) = built(true);
        let (_, b) = built(true);
        let numbers = |r: &Roster| r.looks().map(|(k, l)| (k.0, l.shape)).collect::<Vec<_>>();
        assert_eq!(numbers(&a), numbers(&b));
    }

    fn shape_in(roster: &Roster, defs: &UnitDefs, id: &str, f: Option<Faction>) -> u16 {
        roster
            .shape_for(Kind(defs.kind_of(id).unwrap()), f)
            .unwrap_or_else(|| panic!("{id}"))
    }

    /// The meshes a shape is drawn with (what makes two models different).
    fn meshes_of(roster: &Roster, shape: u16) -> Vec<usize> {
        let set = roster.model_set(&roster.style(&base())).unwrap();
        set.model(shape).meshes().map(|m| m.index()).collect()
    }

    /// Art set v4 is wired in: a role with a model per faction is drawn with
    /// the model of its owner's faction, and the others with the one they have.
    #[test]
    fn a_unit_is_drawn_with_the_model_of_its_owners_faction() {
        let (defs, roster) = built(true);
        assert!(roster.warnings.is_empty(), "{:?}", roster.warnings);
        let (m, v, n) = (
            Some(Faction::Meridian),
            Some(Faction::Veyran),
            Some(Faction::Neutral),
        );
        // The roles of both factions: infantry, vehicles, structures.
        let dual: Vec<&str> = defs
            .units()
            .iter()
            .filter(|d| !d.models.is_empty())
            .map(|d| d.id.as_str())
            .collect();
        // WP11.6c: 19, the ore silo got a model per faction.
        assert_eq!(dual.len(), 19, "{dual:?}");
        for id in ["rifleman", "light_tank", "power_plant", "harvester"] {
            assert!(dual.contains(&id), "{id}");
        }
        for &id in &dual {
            let (sm, sv) = (
                shape_in(&roster, &defs, id, m),
                shape_in(&roster, &defs, id, v),
            );
            assert_ne!(sm, sv, "{id}: one model per faction");
            let kind = Kind(defs.kind_of(id).unwrap());
            assert!(roster.look_for(kind, m).unwrap().model, "{id}");
            assert!(roster.look_for(kind, v).unwrap().model, "{id}");
            assert_ne!(meshes_of(&roster, sm), meshes_of(&roster, sv), "{id}");
            // Neutral and an owner that is no side: the generic model (a
            // primitive or an older stand-in), which is neither faction's.
            let generic = roster.shape_of(kind).unwrap();
            assert_eq!(shape_in(&roster, &defs, id, n), generic, "{id}");
            assert_eq!(shape_in(&roster, &defs, id, None), generic, "{id}");
            assert_ne!(sm, generic, "{id}");
            assert_ne!(sv, generic, "{id}");
        }
        // A primitive generic look stays a primitive (the infantry's cone).
        for id in ["rifleman", "rocket_trooper", "engineer", "scout"] {
            let kind = Kind(defs.kind_of(id).unwrap());
            assert!(!roster.look(kind).unwrap().model, "{id}");
        }
        // A role of one faction has one model, whoever asks. Set v3's
        // demolition team is the one that is not from set v4.
        for id in [
            "sniper",
            "medic",
            "combat_engineer",
            "demolition_team",
            "civilian",
            "technician",
            "transport_truck",
            "light_transport",
            "amphibious_transport",
            "gunboat",
            "decoy_emplacement",
            "fortified_bunker",
            "ferry",
            "ore_field",
        ] {
            let kind = Kind(defs.kind_of(id).unwrap());
            let own = roster.shape_of(kind).unwrap();
            assert!(roster.look(kind).unwrap().model, "{id}: a glTF model");
            for f in [m, v, n, None] {
                assert_eq!(shape_in(&roster, &defs, id, f), own, "{id}");
            }
        }
        // The two roles that had no usable v4 model have set v5 models since WP11.6b: the
        // heavy gun team (once a primitive) and the neutral supply truck (once a testpack model).
        let kind = |id: &str| Kind(defs.kind_of(id).unwrap());
        assert!(roster.look(kind("heavy_gun_team")).unwrap().model);
        assert!(roster.look(kind("supply_truck")).unwrap().model);
        // Every faction look is a role of the definitions, in the style, with
        // the icon of the role.
        let style = full_style(&roster);
        let atlas = icons();
        let mut seen = 0;
        for (kind, faction, look) in roster.faction_looks() {
            let def = defs.unit_by_kind(kind.0).unwrap();
            assert!(def.factions.contains(&faction), "{}", def.id);
            assert!(usize::from(look.shape) < style.shape_count());
            let want = atlas.resolve(def.icon.as_deref(), icon_of(def.strategic_icon));
            assert_eq!(style.shape(look.shape).icon, want, "{}", def.id);
            seen += 1;
        }
        assert_eq!(
            seen, 38,
            "nineteen roles (WP11.6c: the ore silo), two factions"
        );
    }

    /// With models off, or a faction's file missing, its units get the generic
    /// look; a file that loads is still used by the other faction.
    #[test]
    fn a_faction_model_that_is_missing_falls_back_to_the_generic_one() {
        let (defs, off) = built(false);
        assert_eq!(off.faction_looks().count(), 0);
        let rifleman = Kind(defs.kind_of("rifleman").unwrap());
        for f in [Faction::Meridian, Faction::Veyran] {
            assert_eq!(
                off.shape_for(rifleman, Some(f)),
                off.shape_of(rifleman),
                "models off"
            );
        }

        let dir = std::env::temp_dir().join(format!("sf_roster_faction_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("set_v6")).unwrap();
        std::fs::copy(
            assets().join("set_v6/veyran_rifleman.glb"),
            dir.join("set_v6/veyran_rifleman.glb"),
        )
        .unwrap();
        let roster = Roster::build(&defs, &base(), &icons(), &dir, &models_ron(), true);
        std::fs::remove_dir_all(&dir).ok();
        let roster = roster.unwrap();
        let warning = roster
            .warnings
            .iter()
            .find(|w| w.starts_with("rifleman (Meridian)"))
            .unwrap_or_else(|| panic!("{:?}", roster.warnings));
        assert!(
            warning.contains("drawn with its generic model"),
            "{warning}"
        );
        let generic = roster.shape_of(rifleman).unwrap();
        assert_eq!(
            roster.shape_for(rifleman, Some(Faction::Meridian)),
            Some(generic)
        );
        let veyran = roster.look_for(rifleman, Some(Faction::Veyran)).unwrap();
        assert!(veyran.model);
        assert_ne!(veyran.shape, generic);
        // A role whose only model is missing is a primitive of what it is.
        let sniper = roster.look(Kind(defs.kind_of("sniper").unwrap())).unwrap();
        assert!(!sniper.model);
    }

    /// The owner numbers of the sandbox are the factions it gives them, so
    /// every unit it places is drawn with a model of a faction its role has.
    #[test]
    fn the_owners_of_the_sandbox_map_to_the_factions_it_gave_them() {
        use sf_data::map::generate::generate_cells;
        let defs = UnitDefs::embedded();
        let map = generate_cells(256, 256, 1);
        let config = sf_sim::WorldConfig::new(1).with_map_size(256, 256);
        let mut world = crate::playfield::make_world(config, &map)
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
        crate::sandbox::schedule(&mut world, &defs);
        world.step();
        let mut owners = std::collections::BTreeSet::new();
        for v in world.snapshot().iter() {
            let faction = faction_of_owner(v.owner.0).expect("a sandbox seat");
            let def = defs.unit_by_kind(v.kind.0).unwrap();
            assert!(def.factions.contains(&faction), "{} of {faction:?}", def.id);
            owners.insert(v.owner.0);
        }
        assert_eq!(owners.len(), 3);
        assert_eq!(faction_of_owner(3), None);
        assert_eq!(faction_of_owner(255), None);
    }

    /// The contact shadow's class (WP11.7a) comes from the role's category, as the motion the game
    /// draws carries it: infantry, vessel, and every other category as a vehicle. The literals pin the
    /// mapping; the check through `runner::motion_of` is the wiring the picture uses.
    /// WP11.11e: only the vehicles leave tracks, through the function the game hands the decal feed.
    #[test]
    fn only_vehicles_leave_tracks() {
        let (defs, roster) = built(false);
        let looks = crate::looks::Looks::Roster {
            roster: Box::new(roster),
            crowd: crate::population::Population::new(None),
        };
        let items: Vec<_> = [
            "harvester",
            "light_tank",
            "rifleman",
            "gunboat",
            "ore_field",
            "evidence_crate",
        ]
        .iter()
        .map(|r| (*r, 0, 10, 10, 100))
        .collect();
        let (views, _) = crate::sim_snapshot::SimSnapshot::test_views(&items);
        let leaves: Vec<bool> = views
            .iter()
            .map(|v| crate::decal_feed::leaves_tracks(&looks, v))
            .collect();
        assert_eq!(
            leaves,
            // The crate has hit points and so the class of a vehicle; it never moves.
            [true, true, false, false, false, true]
        );
        let _ = defs;
    }

    #[test]
    fn every_role_has_the_shadow_class_of_its_category() {
        use sf_render::ShadowClass as C;
        let (defs, roster) = built(false);
        let class = |role: &str| roster.shadow_class(Kind(defs.kind_of(role).unwrap()));
        assert_eq!(class("rifleman"), Some(C::Infantry));
        assert_eq!(class("scout"), Some(C::Infantry));
        assert_eq!(class("light_tank"), Some(C::Vehicle));
        assert_eq!(class("harvester"), Some(C::Vehicle));
        assert_eq!(class("gunboat"), Some(C::Vessel));
        assert_eq!(roster.shadow_class(Kind(999)), None);
        assert_eq!(shadow_class_of(Category::Structure, 800), C::Vehicle);
        // An object with hit points (the crate) is a vehicle; one without (the ore field) casts none.
        assert_eq!(shadow_class_of(Category::Object, 100), C::Vehicle);
        assert_eq!(shadow_class_of(Category::Object, 0), C::None);
        assert_eq!(class("evidence_crate"), Some(C::Vehicle));
        assert_eq!(class("ore_field"), Some(C::None));
        // The sandbox world: every entity's motion, as `motion_of` makes it, has its role's class.
        use sf_data::map::generate::generate_cells;
        let map = generate_cells(256, 256, 1);
        let config = sf_sim::WorldConfig::new(1).with_map_size(256, 256);
        let mut world = crate::playfield::make_world(config, &map)
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
        crate::sandbox::schedule(&mut world, &defs);
        world.step();
        let snap = crate::sim_snapshot::SimSnapshot::capture(&world);
        let looks = crate::looks::Looks::Roster {
            roster: Box::new(roster),
            crowd: crate::population::Population::new(None),
        };
        let mut seen = std::collections::BTreeSet::new();
        for (i, v) in snap.views().iter().enumerate() {
            let def = defs.unit_by_kind(v.kind.0).unwrap();
            let want = match def.category {
                Category::Infantry => C::Infantry,
                Category::Vessel => C::Vessel,
                Category::Object if def.hp == 0 => C::None,
                _ => C::Vehicle,
            };
            let got = crate::runner::view_motion(&looks, &snap, i).shadow_class();
            assert_eq!(got, want, "{}", def.id);
            seen.insert(format!("{got:?}"));
        }
        assert!(
            seen.contains("Infantry") && seen.contains("Vehicle"),
            "{seen:?}"
        );
    }

    /// The barrel pitch (WP11.8b) of every role comes from its first weapon in `vehicle_look.ron`, and the
    /// motion the game draws (`runner::view_motion`, the function the picture and the tests share) carries it:
    /// the siege artillery's howitzer is raised 28 degrees, every other role is level. The literal pins the
    /// shipped number; the look is also re-read with another number to show the wiring follows the file.
    #[test]
    fn the_drawn_motion_carries_the_pitch_of_the_roles_first_weapon() {
        use sf_data::map::generate::generate_cells;
        let (defs, mut roster) = built(false);
        let howitzer = Kind(defs.kind_of("siege_artillery").unwrap());
        assert_eq!(roster.barrel_pitch(howitzer), 28.0_f32.to_radians());
        assert_eq!(
            roster.barrel_pitch(Kind(defs.kind_of("heavy_tank").unwrap())),
            0.0
        );
        assert_eq!(roster.barrel_pitch(Kind(999)), 0.0);
        let map = generate_cells(256, 256, 1);
        let config = sf_sim::WorldConfig::new(1).with_map_size(256, 256);
        let mut world = crate::playfield::make_world(config, &map)
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
        crate::sandbox::schedule(&mut world, &defs);
        world.step();
        let snap = crate::sim_snapshot::SimSnapshot::capture(&world);
        let pitches = |roster: Roster| {
            let looks = crate::looks::Looks::Roster {
                roster: Box::new(roster),
                crowd: crate::population::Population::new(None),
            };
            let mut by_role = std::collections::BTreeMap::new();
            for (i, v) in snap.views().iter().enumerate() {
                let id = defs.unit_by_kind(v.kind.0).unwrap().id.clone();
                by_role.insert(
                    id,
                    crate::runner::view_motion(&looks, &snap, i).barrel_pitch(),
                );
            }
            by_role
        };
        let shipped = pitches(built(false).1);
        assert_eq!(shipped["siege_artillery"], 28.0_f32.to_radians());
        let level: Vec<_> = shipped
            .iter()
            .filter(|(role, p)| role.as_str() != "siege_artillery" && **p != 0.0)
            .collect();
        assert!(level.is_empty(), "only the howitzer is raised: {level:?}");
        // Another number in the file reaches the motion: the cannon of the light tank at 5 degrees.
        let mut look = VehicleLook::embedded();
        look.pitch_deg.insert("cannon".to_owned(), 5.0);
        roster.set_vehicle_look(&defs, &look);
        let changed = pitches(roster);
        assert_eq!(changed["light_tank"], 5.0_f32.to_radians());
        assert_eq!(changed["siege_artillery"], 28.0_f32.to_radians());
    }

    /// Every structure a player can build has a foundation and a scaffolding model for each of
    /// its looks, from the files of the art set (no stand-in box), and the three stages are three
    /// different shapes (WP6.3).
    #[test]
    fn every_buildable_structure_has_stage_models_from_the_art_set() {
        /// Buildable structures that have no art yet and are drawn as boxes (WP11.6c gave the ore
        /// silo its models, so none is left).
        const NO_ART_YET: [&str; 0] = [];
        let (defs, roster) = built(true);
        let mut checked = 0;
        for def in defs.units() {
            let buildable = def.category == Category::Structure && def.cost.is_some();
            let kind = Kind(def.kind);
            if buildable && NO_ART_YET.contains(&def.id.as_str()) {
                // The proposed ore silo (WP7.3b) has no model yet: a box, with stage boxes (the
                // fallback of `build_stages.ron`), until its art comes.
                assert!(!roster.look_for(kind, None).unwrap().model, "{}", def.id);
                for stage in 0..2 {
                    let look = roster.stage_look(kind, None, stage).unwrap();
                    assert!(!look.model, "{} stage {stage}", def.id);
                }
                continue;
            }
            if !buildable {
                assert!(
                    roster.shape_under_construction(kind, None, 0).is_none(),
                    "{} is not built, so it has no stages",
                    def.id
                );
                continue;
            }
            let factions: Vec<Option<Faction>> = if def.models.is_empty() {
                vec![None]
            } else {
                def.models.keys().map(|f| Some(*f)).collect()
            };
            for faction in factions {
                let finished = roster.look_for(kind, faction).unwrap();
                let foundation = roster.stage_look(kind, faction, 0).unwrap();
                let scaffolding = roster.stage_look(kind, faction, 1).unwrap();
                let who = format!("{} {faction:?}", def.id);
                assert!(foundation.model && scaffolding.model, "{who}: stage models");
                assert!(finished.model, "{who}: finished model");
                let mut shapes = [finished.shape, foundation.shape, scaffolding.shape];
                shapes.sort_unstable();
                assert!(shapes.windows(2).all(|w| w[0] != w[1]), "{who}: {shapes:?}");
                checked += 1;
            }
        }
        // Eight structures with a model per faction (the shared tree) and the decoy and the bunker with
        // one generic model each: 8 * 2 + 2; WP11.6c added the ore silo (a model per faction): 20.
        assert_eq!(checked, 20);
        assert!(roster.warnings.is_empty(), "{:?}", roster.warnings);
    }

    /// The stage follows the thousandths of the data: the last stage that has begun.
    #[test]
    fn the_stage_shown_follows_the_thresholds_of_the_data() {
        let (defs, roster) = built(true);
        let plant = Kind(defs.kind_of("power_plant").unwrap());
        let at = |p| roster.shape_under_construction(plant, Some(Faction::Meridian), p);
        let stage = |i| {
            roster
                .stage_look(plant, Some(Faction::Meridian), i)
                .map(|l| l.shape)
        };
        let from = roster.stages().stages[1].from_permille;
        assert_eq!((from, at(0)), (400, stage(0)));
        assert_eq!(at(from - 1), stage(0));
        assert_eq!(at(from), stage(1));
        assert_eq!(at(999), stage(1));
        assert_ne!(stage(0), stage(1));
        let rifleman = Kind(defs.kind_of("rifleman").unwrap());
        assert_eq!(roster.shape_under_construction(rifleman, None, 0), None);
    }

    /// A structure whose stage models do not exist is a box of its footprint, as high as the stage
    /// says: the simple fallback.
    #[test]
    fn a_structure_without_stage_models_is_a_box_as_high_as_the_stage_says() {
        let defs = UnitDefs::embedded();
        let mut stages = BuildStages::embedded();
        for stage in &mut stages.stages {
            stage.suffix = "_not_in_the_art_set".into();
        }
        let roster = Roster::build_with(
            &defs,
            &base(),
            &icons(),
            &assets(),
            &models_ron(),
            true,
            &stages,
        )
        .unwrap();
        let style = roster.style(&base());
        let plant = Kind(defs.kind_of("power_plant").unwrap());
        let finished = roster.look_for(plant, Some(Faction::Meridian)).unwrap();
        assert!(finished.model, "the finished model is still the art set's");
        let height = |i| {
            let look = roster
                .stage_look(plant, Some(Faction::Meridian), i)
                .unwrap();
            assert!(!look.model, "stage {i} is a box");
            style.shape(look.shape).size
        };
        let (foundation, scaffolding) = (height(0), height(1));
        // The footprint is the structure's (2 x 3 cells of 4 m), the height the data's share of
        // the box: 3 m + 2 m (the shorter side) = 5 m, 80 and 550 thousandths of it.
        assert_eq!([foundation[0], foundation[2]], [8.0, 12.0]);
        assert_eq!([scaffolding[0], scaffolding[2]], [8.0, 12.0]);
        assert!((foundation[1] - 0.4).abs() < 0.01, "{foundation:?}");
        assert!((scaffolding[1] - 2.75).abs() < 0.01, "{scaffolding:?}");
    }

    /// WP11.12o: a prop model made in true metres is not fitted to its footprint; a set v5 one still is. Every
    /// model the shipped `prop_looks.ron` names is of the first kind (a mutation of `prop_fit` fails this).
    #[test]
    fn a_natural_size_prop_model_is_not_fitted_to_the_footprint() {
        let look = |natural_size| Look {
            model: Some("set_v6/neutral_prop_pine.glb".into()),
            height_tenths: 80,
            colour: "foliage".into(),
            natural_size,
        };
        assert_eq!(prop_fit((3, 2), &look(false)), Some((3, 2)));
        assert_eq!(prop_fit((3, 2), &look(true)), None);
        for l in &crate::prop_looks::PropLooks::shipped().looks {
            assert!(l.standing.natural_size, "{}", l.id);
        }
    }

    /// WP11.6c removed the set v4 fallback of WP11.6a: a set v5 state file that does not exist is no state
    /// file, even when set v4 has one of the same name (restoring the fallback fails this).
    #[test]
    fn a_missing_set_v5_state_file_is_none_even_with_a_set_v4_one() {
        let dir = std::env::temp_dir().join(format!("sf_roster_state_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("set_v4")).unwrap();
        std::fs::create_dir_all(dir.join("set_v5")).unwrap();
        std::fs::write(dir.join("set_v5/meridian_barracks.glb"), b"x").unwrap();
        std::fs::write(dir.join("set_v4/meridian_barracks_damaged.glb"), b"x").unwrap();
        assert_eq!(
            super::state_file(&dir, "set_v5/meridian_barracks_damaged.glb"),
            None
        );
        assert_eq!(
            super::state_file(&dir, "set_v5/meridian_barracks.glb").as_deref(),
            Some("set_v5/meridian_barracks.glb")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The damaged and heavily damaged models of the art set are the roster's damaged looks: every role and
    /// look whose finished file has a `_damaged` / `_heavily_damaged` sibling on disk has that look, nothing
    /// else has one, and the list is pinned (WP6.8).
    #[test]
    fn the_damaged_looks_are_the_art_sets_damaged_files() {
        let (defs, roster) = built(true);
        let id = |kind: Kind| defs.unit_by_kind(kind.0).unwrap().id.clone();
        let got: Vec<(String, Option<Faction>, DamageStage)> = roster
            .damage_looks()
            .map(|(kind, faction, stage, look)| {
                assert!(look.model, "a damaged look is a model");
                (id(kind), faction, stage)
            })
            .collect();
        // The cross-check against the disk, from the role definitions' own model paths.
        let mut from_disk = Vec::new();
        for def in defs.units() {
            let mut looks: Vec<(Option<Faction>, &sf_data::units::Model)> =
                vec![(None, &def.model)];
            looks.extend(def.models.iter().map(|(f, m)| (Some(*f), m)));
            for (faction, model) in looks {
                let sf_data::units::Model::Glb(path) = model else {
                    continue;
                };
                for (stage, suffix) in [
                    (DamageStage::Damaged, "_damaged"),
                    (DamageStage::Heavy, "_heavily_damaged"),
                ] {
                    let file = path.replace(".glb", &format!("{suffix}.glb"));
                    if super::state_file(&assets(), &file).is_some() {
                        from_disk.push((def.id.clone(), faction, stage));
                    }
                }
            }
        }
        // A role with a faction model of its own is drawn with it, never with the generic `model`.
        let mut sorted = got.clone();
        sorted.sort();
        from_disk.sort();
        let generic_of_factioned: Vec<_> = from_disk
            .iter()
            .filter(|(id, f, _)| {
                f.is_none()
                    && !defs
                        .units()
                        .iter()
                        .find(|d| &d.id == id)
                        .unwrap()
                        .models
                        .is_empty()
            })
            .cloned()
            .collect();
        from_disk.retain(|e| !generic_of_factioned.contains(e));
        assert_eq!(sorted, from_disk);
        // And the pinned numbers: ten structures with a model per faction (damaged and heavy; WP11.6c
        // added the ore silo, 45 -> 49), the decoy and the bunker with one generic model (damaged and
        // heavy), and four mission objects (the archive both stages, the relay transmitter, the fuel
        // depot and the bridge segment damaged only). WP12.9-1: the guarded_transmitter, with the relay's
        // damaged file, is one more. WP12.9-10: both transmitters have a heavy file too, two more.
        assert_eq!(got.len(), 10 * 2 * 2 + 2 * 2 + 2 + 1 + 1 + 1 + 1 + 2);
        assert!(has_relay_heavy(&got));
        assert!(has_silo(&got));
        let has = |id: &str, f: Option<Faction>, s: DamageStage| {
            got.iter().any(|g| g.0 == id && g.1 == f && g.2 == s)
        };
        assert!(has(
            "power_plant",
            Some(Faction::Meridian),
            DamageStage::Heavy
        ));
        assert!(has(
            "power_plant",
            Some(Faction::Veyran),
            DamageStage::Damaged
        ));
        assert!(has("fortified_bunker", None, DamageStage::Heavy));
        assert!(has("bridge_segment", None, DamageStage::Damaged));
        assert!(
            !has("bridge_segment", None, DamageStage::Heavy),
            "no such file"
        );
        assert!(roster.warnings.is_empty(), "{:?}", roster.warnings);
    }

    /// WP12.9-10: a heavily damaged mast no longer draws as a whole one.
    fn has_relay_heavy(got: &[(String, Option<Faction>, DamageStage)]) -> bool {
        ["relay_transmitter", "guarded_transmitter"]
            .iter()
            .all(|u| got.iter().any(|g| g.0 == *u && g.2 == DamageStage::Heavy))
    }

    /// The ore silo of WP11.6c has its damaged looks for both factions.
    fn has_silo(got: &[(String, Option<Faction>, DamageStage)]) -> bool {
        [Faction::Meridian, Faction::Veyran].iter().all(|f| {
            DamageStage::DAMAGED.iter().all(|s| {
                got.iter()
                    .any(|g| g.0 == "ore_silo" && g.1 == Some(*f) && g.2 == *s)
            })
        })
    }

    /// The three looks of a structure are three different shapes, and a faction's damaged look is its own,
    /// never the other faction's (the finished models differ).
    #[test]
    fn a_damaged_look_is_its_own_shape_and_its_factions() {
        let (defs, roster) = built(true);
        let plant = Kind(defs.kind_of("power_plant").unwrap());
        let mut all = Vec::new();
        for f in [Faction::Meridian, Faction::Veyran] {
            all.push(roster.shape_for(plant, Some(f)).unwrap());
            for stage in DamageStage::DAMAGED {
                all.push(roster.shape_damaged(plant, Some(f), stage).unwrap());
            }
        }
        all.sort_unstable();
        assert!(all.windows(2).all(|w| w[0] != w[1]), "{all:?}");
        // No faction (an owner that is no seat) gets the generic role's, which the plant has none of.
        assert_eq!(roster.shape_damaged(plant, None, DamageStage::Heavy), None);
        // An intact object has no damaged shape.
        assert_eq!(
            roster.shape_damaged(plant, Some(Faction::Meridian), DamageStage::Intact),
            None
        );
    }

    /// A missing damaged model is never an error: the role keeps its finished look (a tank has no such
    /// files; the bridge has no heavily damaged one), and it builds without a warning.
    #[test]
    fn a_role_without_a_damaged_model_keeps_its_look() {
        let (defs, roster) = built(true);
        let tank = Kind(defs.kind_of("light_tank").unwrap());
        for stage in DamageStage::DAMAGED {
            assert_eq!(
                roster.shape_damaged(tank, Some(Faction::Veyran), stage),
                None
            );
        }
        let bridge = Kind(defs.kind_of("bridge_segment").unwrap());
        assert!(
            roster
                .shape_damaged(bridge, None, DamageStage::Damaged)
                .is_some()
        );
        assert_eq!(roster.shape_damaged(bridge, None, DamageStage::Heavy), None);
        // Models off: every role is a primitive and has no damaged look at all.
        let (_, plain) = built(false);
        assert_eq!(plain.damage_looks().count(), 0);
    }

    /// `Looks::shape_in_state` is what the game draws: the stage's model for a complete, damaged structure
    /// of the owner's faction, the finished one when intact, without such a model, under construction, or
    /// for a placeholder; and `runner::motion_of` (the function the game and the instancer use) carries it.
    #[test]
    fn the_game_draws_the_stage_model_of_a_damaged_structure() {
        use crate::runner::motion_of;
        let (defs, roster) = built(true);
        let looks = Looks::Roster {
            roster: Box::new(roster),
            crowd: crate::population::Population::new(None),
        };
        let roster = looks.roster().unwrap();
        let plant = Kind(defs.kind_of("power_plant").unwrap());
        let (m, v) = (sandbox::MERIDIAN, sandbox::VEYRAN);
        let (views, table) = SimSnapshot::test_views(&[
            // The plant has 600 hit points: 660 thousandths is 396, 330 thousandths 198.
            ("power_plant", m, 3, 3, 600),
            ("power_plant", m, 6, 3, 397),
            ("power_plant", m, 9, 3, 396),
            ("power_plant", v, 12, 3, 199),
            ("power_plant", v, 15, 3, 198),
            ("light_tank", v, 18, 3, 100),
        ]);
        let snap = SimSnapshot::of_views(views, table);
        let shape = |i: usize| motion_of(&looks, &snap, &snap.views()[i]).shape;
        let meridian = Some(Faction::Meridian);
        let veyran = Some(Faction::Veyran);
        let want = |f, s| roster.shape_damaged(plant, f, s).unwrap();
        assert_eq!(shape(0), roster.shape_for(plant, meridian).unwrap());
        assert_eq!(
            shape(1),
            roster.shape_for(plant, meridian).unwrap(),
            "661 thousandths"
        );
        assert_eq!(shape(2), want(meridian, DamageStage::Damaged), "660");
        assert_eq!(shape(3), want(veyran, DamageStage::Damaged), "331");
        assert_eq!(shape(4), want(veyran, DamageStage::Heavy), "330");
        // The tank has no damaged model: its own finished look.
        let tank = Kind(defs.kind_of("light_tank").unwrap());
        assert_eq!(shape(5), roster.shape_for(tank, veyran).unwrap());
        // Under construction the stage models rule, however hurt: the first stage of the plant.
        let hurt = snap.views()[4];
        assert_eq!(
            looks.shape_in_state(&hurt, Some(100), DamageStage::Heavy),
            roster.shape_under_construction(plant, veyran, 100).unwrap()
        );
        // A placeholder (made without the unit table) keeps the crowd's mapping.
        let mut placeholder = hurt;
        placeholder.has_stats = false;
        assert_eq!(
            looks.shape_in_state(&placeholder, None, DamageStage::Heavy),
            looks.shape_at(&placeholder, None)
        );
        // The crowd has no hit points to speak of.
        let crowd = Looks::Crowd(crate::population::Population::new(None));
        assert_eq!(crowd.damage_stage(&snap, &hurt), DamageStage::Intact);
    }

    #[test]
    fn what_a_role_falls_back_to_follows_its_kind_of_thing() {
        assert_eq!(fallback_shape(Category::Infantry), ModelShape::Cylinder);
        assert_eq!(fallback_shape(Category::Vehicle), ModelShape::Cone);
        assert_eq!(fallback_shape(Category::Vessel), ModelShape::Cone);
        assert_eq!(fallback_shape(Category::Structure), ModelShape::Cube);
        assert_eq!(fallback_shape(Category::Object), ModelShape::Cube);
    }

    fn wreck_view(defs: &UnitDefs, role: &str, rubble: bool) -> WreckView {
        WreckView {
            kind: if rubble {
                WreckKind::Rubble
            } else {
                WreckKind::Vehicle
            },
            unit: Kind(defs.kind_of(role).unwrap()),
            owner: sf_sim::PlayerId(sandbox::MERIDIAN),
            pos: sf_math::Vec2::new(sf_math::Fx::from_int(32), sf_math::Fx::from_int(32)),
            facing: sf_math::Facing::default(),
            size: if rubble {
                sf_math::Fx::ZERO
            } else {
                sf_math::Fx::ONE
            },
            footprint: rubble.then_some(sf_sim::units::Footprint {
                width: 2,
                height: 2,
            }),
            anchor: rubble.then_some(sf_sim::Cell::new(31, 31)),
            born: sf_sim::Tick(0),
            // Long enough that rubble lies there, and not at its end yet.
            ticks_left: 100,
            lifetime: 200,
        }
    }

    /// WP11.12n-1: without models `by_unit` is not read and every wreck takes its size class; a unit
    /// listed in the map takes its own look kind, others still fall back; rubble is never remapped.
    #[test]
    fn a_wreck_takes_the_look_of_its_unit_when_listed_else_its_size_class() {
        let (defs, roster) = built(false);
        let tank = wreck_view(&defs, "light_tank", false);
        let class_kind = wreck_kind_with(&BTreeMap::new(), &BTreeMap::new(), &tank);
        assert_eq!(roster.wreck_kind(&tank), class_kind);
        assert_eq!(roster.wreck_way(&tank), None);
        let listed = BTreeMap::from([((tank.unit.0, None), by_unit_wreck_kind(3).0)]);
        assert_eq!(
            wreck_kind_with(&listed, &BTreeMap::new(), &tank),
            by_unit_wreck_kind(3)
        );
        let other = wreck_view(&defs, "rifleman", false);
        assert_ne!(other.unit, tank.unit);
        assert_eq!(
            wreck_kind_with(&listed, &BTreeMap::new(), &other),
            wreck_kind_with(&BTreeMap::new(), &BTreeMap::new(), &other)
        );
        let rubble = wreck_view(&defs, "light_tank", true);
        assert_eq!(
            wreck_kind_with(&listed, &BTreeMap::new(), &rubble),
            wreck_kind_with(&BTreeMap::new(), &BTreeMap::new(), &rubble)
        );
        assert_eq!(by_unit_wreck_kind(0), Kind(0xFF00));
        assert_eq!(by_unit_wreck_kind(63), Kind(0xFF3F));
    }

    /// WP11.14l-5, on the shipped roster: each Meridian structure with a ruin leaves it, and the Veyran power plant
    /// (WP11.14v1) its own and its barracks (WP11.14v2) and refinery (WP11.14v3) and center (WP11.14v5) and vehicle factory (WP11.14v4) and radar (WP11.14v6); every other Veyran structure and a structure without a ruin the rubble of the footprint.
    #[test]
    fn a_destroyed_structure_leaves_its_own_ruin_else_the_rubble_of_its_footprint() {
        let (defs, roster) = built(true);
        assert!(
            !roster.warnings.iter().any(|w| w.contains("ruins")),
            "{:?}",
            roster.warnings
        );
        let of = |unit: &str, owner: u8| {
            let mut w = wreck_view(&defs, unit, true);
            let u = defs.sim_unit(w.unit.0).expect("unit");
            let (width, height) = u.footprint.expect("a structure");
            w.footprint = Some(sf_sim::units::Footprint { width, height });
            w.owner = sf_sim::PlayerId(owner);
            (roster.wreck_kind(&w), rubble_kind(width, height))
        };
        let meridian = (0..4)
            .find(|&o| faction_of_owner(o) == Some(Faction::Meridian))
            .expect("a Meridian seat");
        let veyran = (0..4)
            .find(|&o| faction_of_owner(o) == Some(Faction::Veyran))
            .expect("a Veyran seat");
        for (i, unit) in [
            "construction_center",
            "power_plant",
            "refinery",
            "barracks",
            "vehicle_factory",
            "radar",
            "ore_silo",
        ]
        .into_iter()
        .enumerate()
        {
            // The kinds are numbered in the order of `ruins`: the Veyran power plant sits third.
            let meridian_index = if i < 2 { i } else { i + 1 };
            assert_eq!(
                of(unit, meridian).0,
                ruin_wreck_kind(meridian_index),
                "{unit}"
            );
            let (kind, rubble) = of(unit, veyran);
            if unit == "power_plant" {
                assert_eq!(kind, ruin_wreck_kind(2), "{unit}");
            } else if unit == "barracks" {
                assert_eq!(kind, ruin_wreck_kind(8), "{unit}");
            } else if unit == "refinery" {
                assert_eq!(kind, ruin_wreck_kind(9), "{unit}");
            } else if unit == "construction_center" {
                assert_eq!(kind, ruin_wreck_kind(10), "{unit}");
            } else if unit == "vehicle_factory" {
                assert_eq!(kind, ruin_wreck_kind(11), "{unit}");
            } else if unit == "radar" {
                assert_eq!(kind, ruin_wreck_kind(12), "{unit}");
            } else if unit == "ore_silo" {
                assert_eq!(kind, ruin_wreck_kind(13), "{unit}");
            } else {
                assert_eq!(kind, rubble, "{unit}");
            }
        }
        // WP12.9-10: the relay mast, entries 14 to 17 of `ruins`.
        for (i, unit) in ["relay_transmitter", "guarded_transmitter"]
            .into_iter()
            .enumerate()
        {
            assert_eq!(of(unit, meridian).0, ruin_wreck_kind(14 + 2 * i), "{unit}");
            assert_eq!(of(unit, veyran).0, ruin_wreck_kind(15 + 2 * i), "{unit}");
        }
        let (kind, rubble) = of("advanced_defences", meridian);
        assert_eq!(kind, rubble);
        assert!(roster.wreck_looks().any(|(k, _)| k == ruin_wreck_kind(13)));
        assert_eq!(ruin_wreck_kind(0), Kind(0xFF40));
        assert_eq!(ruin_wreck_kind(63), Kind(0xFF7F));
    }

    /// WP11.14l-5: an unknown structure is refused by name; a ruin model that is not there is a warning and
    /// that structure leaves the rubble of its footprint.
    #[test]
    fn an_unknown_structure_is_refused_and_a_missing_ruin_model_leaves_the_rubble() {
        let build = |unit: &str, model: &str| {
            let mut wrecks = WreckLooks::shipped().clone();
            wrecks.ruins.truncate(1);
            wrecks.ruins[0].unit = unit.to_owned();
            wrecks.ruins[0].model = model.to_owned();
            Roster::build_full_wrecks(
                &UnitDefs::embedded(),
                &base(),
                &icons(),
                &assets(),
                &models_ron(),
                true,
                &BuildStages::embedded(),
                &Damage::embedded(),
                PropLooks::shipped(),
                &wrecks,
            )
        };
        let unknown = build("no_such_structure", "set_v6/no_such_ruin.glb")
            .err()
            .expect("an unknown structure is refused");
        assert!(
            unknown.contains("unknown structure \"no_such_structure\""),
            "{unknown}"
        );
        let roster = build("power_plant", "set_v6/no_such_ruin.glb")
            .expect("a missing model does not fail the build");
        assert!(
            roster
                .warnings
                .iter()
                .any(|w| w.contains("ruins[0] (power_plant)")),
            "{:?}",
            roster.warnings
        );
        assert!(!roster.wreck_looks().any(|(k, _)| k == ruin_wreck_kind(0)));
    }

    /// WP11.12n-3: the entry of the owner's own faction goes before the one for all; an owner without a faction
    /// takes only the one for all; without either the size class.
    #[test]
    fn the_wreck_of_the_own_faction_goes_before_the_one_for_all() {
        let defs = UnitDefs::embedded();
        let of = |owner: u8| {
            let mut w = wreck_view(&defs, "heavy_tank", false);
            w.owner = sf_sim::PlayerId(owner);
            w
        };
        let (meridian, veyran, nobody) = (of(sandbox::MERIDIAN), of(sandbox::VEYRAN), of(255));
        assert_eq!(faction_of_owner(255), None);
        let own = (
            (meridian.unit.0, Some(Faction::Meridian)),
            by_unit_wreck_kind(5).0,
        );
        let all = ((meridian.unit.0, None), by_unit_wreck_kind(6).0);
        let both = BTreeMap::from([own, all]);
        assert_eq!(
            wreck_kind_with(&both, &BTreeMap::new(), &meridian),
            by_unit_wreck_kind(5)
        );
        assert_eq!(
            wreck_kind_with(&both, &BTreeMap::new(), &veyran),
            by_unit_wreck_kind(6)
        );
        assert_eq!(
            wreck_kind_with(&both, &BTreeMap::new(), &nobody),
            by_unit_wreck_kind(6)
        );
        let one = BTreeMap::from([own]);
        for w in [&veyran, &nobody] {
            assert_eq!(
                wreck_kind_with(&one, &BTreeMap::new(), w),
                wreck_kind_with(&BTreeMap::new(), &BTreeMap::new(), w)
            );
        }
    }

    /// A roster built with these `(unit, model)` entries as the `by_unit` table of `wrecks.ron`.
    fn built_by_unit(entries: &[(&str, &str)], use_models: bool) -> Result<Roster, String> {
        let mut wrecks = WreckLooks::shipped().clone();
        wrecks.by_unit = entries
            .iter()
            .map(|(unit, model)| crate::wreck_looks::ByUnit {
                unit: (*unit).to_owned(),
                faction: None,
                model: (*model).to_owned(),
                ways: vec![WreckWay::SideTorn],
            })
            .collect();
        Roster::build_full_wrecks(
            &UnitDefs::embedded(),
            &base(),
            &icons(),
            &assets(),
            &models_ron(),
            use_models,
            &BuildStages::embedded(),
            &Damage::embedded(),
            PropLooks::shipped(),
            &wrecks,
        )
    }

    const HEAVY_WRECK: &str = "set_v5/neutral_wreck_heavy_vehicle.glb";

    /// WP11.12n-1: a listed unit's wreck is drawn with the model of its entry and has a way; a unit that is
    /// not listed keeps its size class and has none.
    #[test]
    fn a_listed_unit_leaves_the_wreck_model_of_its_entry() {
        let defs = UnitDefs::embedded();
        let roster = built_by_unit(&[("light_tank", HEAVY_WRECK)], true).expect("a valid table");
        let class_shape = |i: usize| roster.wreck_looks[&vehicle_wreck_kind(i).0].shape;
        // The view is one cell wide: the light class by its size, so the heavy model comes from the entry.
        let tank = wreck_view(&defs, "light_tank", false);
        assert_eq!(roster.wreck_kind(&tank), by_unit_wreck_kind(0));
        assert_eq!(roster.wreck_shape(&tank), Some(class_shape(2)));
        assert_ne!(class_shape(2), class_shape(0));
        assert_eq!(roster.wreck_way(&tank), Some(WreckWay::SideTorn));
        let other = wreck_view(&defs, "heavy_tank", false);
        assert_eq!(roster.wreck_shape(&other), Some(class_shape(0)));
        assert_eq!(roster.wreck_way(&other), None);
    }

    /// WP11.12n-1/3: with models on, an unknown unit is refused by name; a model that is not there is a warning
    /// by name, its unit's wreck takes the size class, and the models of the other entries stay.
    #[test]
    fn an_unknown_unit_is_refused_and_a_missing_model_falls_back_with_a_warning() {
        let unknown = built_by_unit(&[("no_such_tank", HEAVY_WRECK)], true)
            .err()
            .expect("an unknown unit is refused");
        assert!(
            unknown.contains("unknown unit \"no_such_tank\""),
            "{unknown}"
        );
        let defs = UnitDefs::embedded();
        let roster = built_by_unit(
            &[
                ("light_tank", "set_v5/no_such_wreck.glb"),
                ("heavy_tank", HEAVY_WRECK),
            ],
            true,
        )
        .expect("a missing model does not fail the build");
        assert!(
            roster
                .warnings
                .iter()
                .any(|w| w.contains("by_unit[0] (light_tank)")
                    && w.contains("set_v5/no_such_wreck.glb")),
            "{:?}",
            roster.warnings
        );
        let light = wreck_view(&defs, "light_tank", false);
        assert_eq!(roster.wreck_kind(&light), vehicle_wreck_kind(0));
        assert_eq!(roster.wreck_way(&light), None);
        let heavy = wreck_view(&defs, "heavy_tank", false);
        assert_eq!(roster.wreck_kind(&heavy), by_unit_wreck_kind(1));
        assert!(roster.wreck_way(&heavy).is_some());
    }

    /// WP11.12n-3, -5, -5b and -6: every entry of the shipped `by_unit` table loads without a warning, and every
    /// listed unit of each faction leaves its own model (fourteen different shapes, all apart from the size
    /// classes); an owner without a faction takes the size class, and rubble is as before.
    #[test]
    fn the_shipped_by_unit_entries_load_and_each_faction_has_its_own() {
        let (defs, roster) = built(true);
        assert!(roster.warnings.is_empty(), "{:?}", roster.warnings);
        let table = &WreckLooks::shipped().by_unit;
        assert_eq!(table.len(), 14);
        let at = |unit: &str, owner: u8| {
            let mut w = wreck_view(&defs, unit, false);
            w.owner = sf_sim::PlayerId(owner);
            w.size = sf_math::Fx::from_ratio(15, 10);
            w
        };
        let mut shapes = std::collections::BTreeSet::new();
        for (n, (unit, owner)) in [
            ("heavy_tank", sandbox::MERIDIAN),
            ("heavy_tank", sandbox::VEYRAN),
            ("light_tank", sandbox::MERIDIAN),
            ("light_tank", sandbox::VEYRAN),
            ("siege_artillery", sandbox::MERIDIAN),
            ("siege_artillery", sandbox::VEYRAN),
            ("harvester", sandbox::MERIDIAN),
            ("harvester", sandbox::VEYRAN),
            ("light_transport", sandbox::MERIDIAN),
            ("amphibious_transport", sandbox::MERIDIAN),
            ("repair_truck", sandbox::MERIDIAN),
            ("repair_truck", sandbox::VEYRAN),
            ("transport_truck", sandbox::VEYRAN),
            ("supply_truck", sandbox::NEUTRAL),
        ]
        .into_iter()
        .enumerate()
        {
            let w = at(unit, owner);
            assert_eq!(roster.wreck_kind(&w), by_unit_wreck_kind(n));
            let shape = roster.wreck_shape(&w).expect("a wreck model");
            for i in 0..3 {
                assert_ne!(shape, roster.wreck_looks[&vehicle_wreck_kind(i).0].shape);
            }
            shapes.insert(shape);
            assert!(roster.wreck_way(&w).is_some());
        }
        assert_eq!(shapes.len(), 14);
        // An owner without a faction has no entry: the wreck takes its size class.
        let truck = at("repair_truck", 7);
        assert_eq!(roster.wreck_kind(&truck), vehicle_wreck_kind(2));
        assert_eq!(roster.wreck_way(&truck), None);
        let rubble = wreck_view(&defs, "heavy_tank", true);
        assert_eq!(roster.wreck_kind(&rubble), rubble_kind(2, 2));
    }

    /// WP11.12n-1: without models no entry is an error, good or bad (the game falls back to this roster when
    /// the one with models is refused), and every wreck takes its size class.
    #[test]
    fn without_models_a_by_unit_table_falls_back_to_the_size_class() {
        let roster = built_by_unit(
            &[
                ("light_tank", HEAVY_WRECK),
                ("no_such_tank", HEAVY_WRECK),
                ("heavy_tank", "set_v5/no_such_wreck.glb"),
            ],
            false,
        )
        .expect("shapes alone fit");
        let (defs, plain) = built(false);
        for unit in ["light_tank", "heavy_tank"] {
            let w = wreck_view(&defs, unit, false);
            assert_eq!(roster.wreck_kind(&w), vehicle_wreck_kind(0));
            assert!(roster.wreck_shape(&w).is_some());
            assert_eq!(roster.wreck_shape(&w), plain.wreck_shape(&w));
            assert_eq!(roster.wreck_way(&w), None);
        }
    }

    /// WP11.12n-4: the wreck of a heavy tank is drawn in the pose of its way, the same one every time it is asked; over
    /// a few hundred wrecks every way and every variant of it comes up; what has no way lies as its model has it, and
    /// is a wreck all the same (it neither aims nor recoils). Caught: a pose that is not handed to the motion, one
    /// variant for all, a variant that goes with the way.
    #[test]
    fn a_wreck_is_drawn_in_the_pose_of_its_way() {
        use sf_render::WreckPose;
        let (defs, roster) = built(true);
        let looks = crate::looks::Looks::Roster {
            roster: Box::new(roster),
            crowd: crate::population::Population::new(None),
        };
        let roster = looks.roster().expect("a roster");
        let pose_of = |w: &WreckView| looks.wreck_motion(w, 1000).and_then(|m| m.wreck());
        let mut seen = std::collections::BTreeSet::new();
        for i in 0..1024 {
            let mut w = wreck_view(&defs, "heavy_tank", false);
            w.pos =
                sf_math::Vec2::new(sf_math::Fx::from_int(i % 32), sf_math::Fx::from_int(i / 32));
            let way = roster.wreck_way(&w).expect("a way");
            let pose = pose_of(&w).expect("a pose");
            assert_eq!(pose_of(&w), Some(pose), "stable");
            w.ticks_left -= 1;
            assert_eq!(pose_of(&w), Some(pose), "as long as it lies");
            assert_eq!(pose.grounded, way == WreckWay::TurretOff);
            assert_eq!(pose == WreckPose::REST, way == WreckWay::SideTorn);
            seen.insert((format!("{way:?}"), variant_of(&w)));
        }
        assert_eq!(seen.len(), 4 * crate::wreck_pose::VARIANTS);
        for rubble in [false, true] {
            let w = wreck_view(&defs, "repair_truck", rubble);
            assert_eq!(pose_of(&w).unwrap_or_default(), WreckPose::REST);
        }
        // Without an entry (an owner without a faction): no way.
        let mut truck = wreck_view(&defs, "repair_truck", false);
        truck.owner = sf_sim::PlayerId(7);
        assert_eq!(roster.wreck_way(&truck), None);
        assert_eq!(pose_of(&truck), Some(WreckPose::REST));
    }

    /// A wreck lies with the shadow class of the unit it was (WP11.7a): the wreck of a tank is a vehicle's,
    /// and a unit of another class leaves the class it had; rubble is a structure and has none.
    #[test]
    fn a_wreck_keeps_the_shadow_class_of_its_unit() {
        use sf_render::ShadowClass as C;
        let (defs, roster) = built(false);
        let looks = crate::looks::Looks::Roster {
            roster: Box::new(roster),
            crowd: crate::population::Population::new(None),
        };
        let tank = looks
            .wreck_motion(&wreck_view(&defs, "light_tank", false), 1000)
            .expect("a tank leaves a wreck");
        assert_eq!(tank.shadow_class(), C::Vehicle);
        // Whatever role leaves a wreck keeps its own class (the map is the one the living unit uses).
        for (role, want) in [("rifleman", C::Infantry), ("gunboat", C::Vessel)] {
            if let Some(m) = looks.wreck_motion(&wreck_view(&defs, role, false), 1000) {
                assert_eq!(m.shadow_class(), want, "{role}");
            }
        }
        if let Some(m) = looks.wreck_motion(&wreck_view(&defs, "light_tank", true), 1001) {
            assert!(
                m.is_structure(),
                "rubble is a structure: the instancer gives it no shadow"
            );
        }
    }

    /// Zoom fix round 4 (review): the rubble of a structure goes to the instancer marked as a structure
    /// (`Looks::wreck_motion`), so at the farthest zoom it is drawn at the structure scale (1.6) and a
    /// vehicle hulk at the unit scale (2.5). Through the production motion and the real instancer.
    #[test]
    fn structure_rubble_is_drawn_at_the_structure_scale_and_a_hulk_at_the_unit_scale() {
        let (defs, roster) = built(false);
        let style = roster.style(&base());
        let looks = Looks::Roster {
            roster: Box::new(roster),
            crowd: crate::population::Population::new(None),
        };
        let bands = sf_render::CameraSettings::embedded().zoom;
        let rubble = looks
            .wreck_motion(&wreck_view(&defs, "power_plant", true), 500)
            .expect("rubble has a look");
        let hulk = looks
            .wreck_motion(&wreck_view(&defs, "light_tank", false), 501)
            .expect("a hulk has a look");
        assert!(rubble.is_structure(), "rubble is a structure");
        assert!(!hulk.is_structure(), "a hulk is not");
        assert_eq!(
            crate::drawn_scale_at_zoom_one(&style, rubble, 256.0),
            bands.structure_scale(1.0)
        );
        assert_eq!(crate::drawn_scale_at_zoom_one(&style, rubble, 256.0), 1.6);
        assert_eq!(crate::drawn_scale_at_zoom_one(&style, hulk, 256.0), 2.5);
    }
}
