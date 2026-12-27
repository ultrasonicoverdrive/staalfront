//! How an entity of the simulation is drawn: which shape of the instancer, and
//! what the F1 panel calls it.
//!
//! The two scenes of the game shell have two ways to tell (WP3.2):
//!
//! * the **crowd** (the engine demo and its benchmark, `sf_game --crowd`) is
//!   made of placeholder wanderers whose kind is an opaque number;
//!   [`Population`] maps it to a shape, as the demo always did;
//! * the **sandbox** is made from the unit definitions: an entity the
//!   simulation made from its unit table (`EntityView::has_stats`) is a role,
//!   and the [`Roster`] maps its kind number to the model or primitive and the
//!   strategic icon the definitions give it (the model of the owner's faction
//!   when the role has one per faction). Placeholder wanderers added with
//!   `--units` have no role and keep the population's mapping.

use sf_data::damage::Stage as DamageStage;
use sf_render::{FallPose, Motion, Style, UnitId};
use sf_sim::{EntityView, WreckView};

use crate::population::Population;
use crate::roster::{Roster, faction_of_owner};

/// The player colour wrecks and rubble are drawn in: an entry after the four of the palette of
/// `assets/config/units.ron`, its sRGB the `colour` of `assets/config/wrecks.ron`, put there by [`with_wreck_colour`] (a model keeps its own materials; the team
/// parts and the primitives take it).
pub const WRECK_COLOUR: u8 = 4;

/// The player colour the ghost of a structure last seen is drawn in (WP8.3): the entry after the wreck
/// colour, its sRGB the `ghost_colour` of `assets/config/fog_look.ron`, added by [`with_wreck_colour`].
pub const GHOST_COLOUR: u8 = 5;

/// The palette entry of the first colour of `assets/config/prop_looks.ron` (WP11.14i): the entry after the
/// ghost colour. The colour of a prop box is this plus its place in the file's palette.
pub const PROP_COLOUR_BASE: u8 = 6;

/// The slot of the id of the first prop (WP11.14i): [`sf_sim::MAX_ENTITIES`], so a slot from here names no
/// entity, whatever the world holds. A prop's slot is this plus its index in the props file, which is stable for
/// the whole game (the instancer keeps one level of detail per slot).
pub const PROP_SLOT_BASE: u32 = sf_sim::MAX_ENTITIES;

/// The slot of the id of the first part of a bridge (WP11.19c): past every slot a prop can have, so the parts keep theirs whatever table of
/// props the sim hands over, and when.
pub const BRIDGE_SLOT_BASE: u32 = PROP_SLOT_BASE + sf_sim::props::MAX_PROPS as u32;

/// The slot of the id of the first piece of a rock outcrop (WP11.20d-2): past every slot a prop can have and past as many
/// again for the parts of bridges (WP11.19c), so no slot of a prop, a bridge part and a piece is the same.
pub const DRESS_SLOT_BASE: u32 = PROP_SLOT_BASE + 2 * sf_sim::props::MAX_PROPS as u32;

/// The generation the picture gives the id of a prop; the slot keeps it apart from every entity.
pub const PROP_GENERATION: u32 = u32::MAX - 2;

/// `style` with the wreck colour added at index [`WRECK_COLOUR`], the ghost colour (WP8.3) after it at [`GHOST_COLOUR`]
/// and the box colours of the props (WP11.14i) from [`PROP_COLOUR_BASE`] on. Every style the game draws units with goes
/// through it (the runner's placeholder style, the screenshot tests'). A palette that already has more than the
/// four player colours is left alone: the colour would not be at the index the wrecks use.
pub fn with_wreck_colour(style: Style) -> Style {
    if style.color_count() == usize::from(WRECK_COLOUR) {
        let (r, g, b) = crate::wreck_looks::WreckLooks::shipped().colour;
        let ghost = sf_data::fog_look::FogLook::embedded().ghost_colour;
        let mut style = style
            .with_colour("wreck", [r, g, b])
            .with_colour("ghost", [ghost.0, ghost.1, ghost.2]);
        for (name, (r, g, b)) in &crate::prop_looks::PropLooks::shipped().palette {
            style = style.with_colour(name, [*r, *g, *b]);
        }
        style
    } else {
        style
    }
}

/// The generation the picture gives the id of a wreck. It does not keep the wreck apart from the
/// entities: a live entity can have it too (`despawn` raises a slot to `u32::MAX` and still reuses it;
/// only the bump after that retires the slot). What does is the slot: [`Looks::wreck_motion`] is given
/// one past every live entity's, so a pick of a wreck names no entity. The value only makes a wreck's
/// id easy to recognise.
const WRECK_GENERATION: u32 = u32::MAX;

/// The first slot the picture gives a wreck: one past the highest slot of any live entity of `snap`. The
/// wrecks are numbered from here on, so a slot below it names an entity and a slot from it a wreck (or
/// nothing), never both. [`Looks::wreck_motion`] is given slots from this one.
pub fn first_wreck_slot(snap: &crate::sim_snapshot::SimSnapshot) -> u32 {
    snap.views().last().map_or(0, |v| v.id.index() + 1)
}

/// How a structure comes down (`wrecks.ron`).
fn collapse() -> &'static crate::collapse::CollapseLooks {
    &crate::wreck_looks::WreckLooks::shipped().collapse
}

/// The mapping from entities to shapes of the scene being shown.
pub enum Looks {
    /// Opaque kinds, mapped by the demo's population.
    Crowd(Population),
    /// Roles of the unit definitions, with the crowd's mapping for entities
    /// that are not roles.
    Roster {
        /// The looks of the roles.
        roster: Box<Roster>,
        /// The mapping of the placeholder wanderers.
        crowd: Population,
    },
}

impl Looks {
    /// The shape (an index into the instancer's style) of an entity.
    pub fn shape_of(&self, v: &EntityView) -> u16 {
        self.shape_at(v, None)
    }

    /// The shape of an entity that is `building` thousandths built (WP6.3), `None` when it is
    /// complete or no structure. Which stage that is, and what it looks like, is data
    /// (`build_stages.ron`); a role without stage looks keeps its finished one.
    pub fn shape_at(&self, v: &EntityView, building: Option<u16>) -> u16 {
        if let (Looks::Roster { roster, .. }, Some(permille), true) = (self, building, v.has_stats)
            && let Some(shape) =
                roster.shape_under_construction(v.kind, faction_of_owner(v.owner.0), permille)
        {
            return shape;
        }
        match self {
            Looks::Crowd(population) => population.shape_of(v.kind),
            Looks::Roster { roster, crowd } => {
                if v.has_stats {
                    // The model of the owner's faction, if the role has one.
                    roster
                        .shape_for(v.kind, faction_of_owner(v.owner.0))
                        .unwrap_or(0)
                } else {
                    crowd.shape_of(v.kind)
                }
            }
        }
    }

    /// How damaged an entity looks (WP6.8), by the thresholds of the roster's `damage.ron`. Always
    /// intact in the crowd, whose placeholders have no hit points.
    pub fn damage_stage(
        &self,
        snap: &crate::sim_snapshot::SimSnapshot,
        v: &EntityView,
    ) -> DamageStage {
        match self {
            Looks::Roster { roster, .. } => snap.damage_stage(roster.damage(), v),
            Looks::Crowd(_) => DamageStage::Intact,
        }
    }

    /// [`Looks::shape_at`] with the damage stage (WP6.8): a complete structure that is damaged or
    /// heavily damaged is drawn with that stage's model where its role has one; without one (or
    /// intact, or still under construction, which has its own stage models) it keeps the shape
    /// `shape_at` gives. A missing damaged model is never an error.
    pub fn shape_in_state(&self, v: &EntityView, building: Option<u16>, stage: DamageStage) -> u16 {
        if let (Looks::Roster { roster, .. }, None, true) = (self, building, v.has_stats)
            && stage != DamageStage::Intact
            && let Some(shape) = roster.shape_damaged(v.kind, faction_of_owner(v.owner.0), stage)
        {
            return shape;
        }
        self.shape_at(v, building)
    }

    /// The pitch an entity's barrel is drawn at (WP11.8b), radians above level, from the first weapon of its
    /// role (`vehicle_look.ron`); level for anything that is not a role.
    pub fn barrel_pitch(&self, v: &EntityView) -> f32 {
        match self {
            Looks::Roster { roster, .. } if v.has_stats => roster.barrel_pitch(v.kind),
            _ => 0.0,
        }
    }

    /// The class of contact shadow of an entity (WP11.7a): from the role's category; a vehicle for
    /// anything that is not a role (the crowd's placeholders).
    pub fn shadow_class(&self, v: &EntityView) -> sf_render::ShadowClass {
        match self {
            Looks::Roster { roster, .. } if v.has_stats => {
                roster.shadow_class(v.kind).unwrap_or_default()
            }
            _ => sf_render::ShadowClass::default(),
        }
    }

    /// What an entity is called: the role id (`light_tank`), or
    /// `placeholder <kind>` for an entity that is not a role.
    pub fn name_of(&self, v: &EntityView) -> String {
        if let Looks::Roster { roster, .. } = self
            && v.has_stats
            && let Some(name) = roster.name_of(v.kind)
        {
            return name.to_owned();
        }
        format!("placeholder {}", v.kind.0)
    }

    /// What a wreck or a pile of rubble is drawn as (WP5.5): the model or primitive of its class, in the
    /// wreck colour, where it lies. `slot` is an index no live entity has (the picture numbers its units
    /// by their slots): the wreck is not an entity, and a pick of it names none. `None` in the crowd,
    /// which has no wrecks, and for rubble of a footprint the roster has no look for.
    pub fn wreck_motion(&self, w: &WreckView, slot: u32) -> Option<Motion> {
        let Looks::Roster { roster, .. } = self else {
            return None;
        };
        let shape = roster.wreck_shape(w)?;
        // Rubble comes up under the falling structure and sinks away at the end (WP11.14l-3).
        let [before, now] = collapse().rubble(w)?.map(|sink| FallPose {
            sink,
            ..FallPose::default()
        });
        // A vehicle wreck shows less of its light the fresher it is, and its rust as it goes cold (WP11.12n-7); rubble
        // has the fall of `collapse` and keeps its light.
        let dim = if w.footprint.is_none() {
            crate::wreck_looks::WreckLooks::shipped()
                .stages
                .dim_of(crate::wreck_looks::stage_of(w))
        } else {
            1.0
        };
        Some(
            Motion::from_fixed(shape, WRECK_COLOUR, w.pos, w.pos, w.facing, w.facing)
                .with_id(UnitId::from_parts(slot, WRECK_GENERATION))
                .with_dim(dim)
                // How its turret and guns lie (WP11.12n-4); at rest too it neither aims nor recoils.
                .with_wreck(roster.wreck_pose(w))
                // A wreck lies with the shadow class of the unit it was (WP11.7a); rubble is a structure
                // and gets none anyway.
                .with_shadow_class(roster.shadow_class(w.unit).unwrap_or_default())
                // The rubble of a structure is drawn at the structure scale.
                .with_structure(w.footprint.is_some())
                .with_fall(before, now),
        )
    }

    /// The structure that rubble was, on its way down (WP11.14l-3): its heavily damaged model, or the one it has without
    /// it, in its owner's look, where it stood. `None` for a vehicle and once it is down. It is no entity: `slot` is as in
    /// [`Looks::wreck_motion`], and it is neither picked nor drawn as an icon.
    pub fn shell_motion(&self, w: &WreckView, slot: u32) -> Option<Motion> {
        let Looks::Roster { roster, .. } = self else {
            return None;
        };
        let [before, now] = collapse().shell(w)?;
        let faction = faction_of_owner(w.owner.0);
        let shape = roster
            .shape_damaged(w.unit, faction, DamageStage::Heavy)
            .or_else(|| roster.shape_for(w.unit, faction))?;
        Some(
            Motion::from_fixed(shape, w.owner.0, w.pos, w.pos, w.facing, w.facing)
                .with_id(UnitId::from_parts(slot, WRECK_GENERATION))
                .with_structure(true)
                .with_inert(true)
                // The record does not say where its gun pointed: straight ahead, not to the demo's aim.
                .with_turret(w.facing, w.facing)
                .with_dim(now.dim)
                // Dark from the first tick of the fall.
                .with_dark_windows()
                .with_shift(before.shift, now.shift)
                .with_fall(before.fall, now.fall),
        )
    }

    /// The roster, in the sandbox.
    pub fn roster(&self) -> Option<&Roster> {
        match self {
            Looks::Roster { roster, .. } => Some(roster),
            Looks::Crowd(_) => None,
        }
    }
}

// The ranges of slots of props, bridge parts and rock pieces follow each other and each holds `MAX_PROPS` (WP11.20d-2).
const _: () = {
    assert!(PROP_SLOT_BASE + sf_sim::props::MAX_PROPS as u32 <= BRIDGE_SLOT_BASE);
    assert!(BRIDGE_SLOT_BASE + sf_sim::props::MAX_PROPS as u32 <= DRESS_SLOT_BASE);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_ranges_are_stated_literally_and_do_not_meet() {
        let n = sf_sim::props::MAX_PROPS as u32;
        assert_eq!(BRIDGE_SLOT_BASE, PROP_SLOT_BASE + n);
        assert_eq!(DRESS_SLOT_BASE, PROP_SLOT_BASE + 2 * n);
        assert_eq!(n, 20_000);
    }
    use sf_math::{Facing, Vec2};
    use sf_sim::{EntityId, Kind, PlayerId};

    fn view(kind: u16, has_stats: bool) -> EntityView {
        EntityView {
            id: EntityId::new(0, 0),
            kind: Kind(kind),
            owner: PlayerId(0),
            prev_pos: Vec2::ZERO,
            pos: Vec2::ZERO,
            prev_facing: Facing::default(),
            facing: Facing::default(),
            has_stats,
            hp: 0,
            turret: None,
        }
    }

    #[test]
    fn the_crowd_maps_kinds_through_the_population() {
        let looks = Looks::Crowd(Population::new(None));
        assert_eq!(looks.shape_of(&view(2, false)), 2);
        assert_eq!(looks.name_of(&view(2, false)), "placeholder 2");
        assert!(looks.roster().is_none());
    }
}
