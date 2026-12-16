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
use sf_render::{Motion, Style, UnitId};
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

/// The player colour of the first colour of `assets/config/prop_looks.ron` (WP11.14e): the props' colours follow
/// the ghost colour in the order of that file, added by [`with_wreck_colour`].
pub const FIRST_PROP_COLOUR: u8 = 6;

/// `style` with the wreck colour added at index [`WRECK_COLOUR`] and the ghost colour (WP8.3) after it at [`GHOST_COLOUR`]. Every style the game draws units with goes
/// through it (the runner's placeholder style, the screenshot tests'). A palette that already has more than the
/// four player colours is left alone: the colour would not be at the index the wrecks use.
pub fn with_wreck_colour(style: Style) -> Style {
    if style.color_count() == usize::from(WRECK_COLOUR) {
        let (r, g, b) = crate::wreck_looks::WreckLooks::shipped().colour;
        let ghost = sf_data::fog_look::FogLook::embedded().ghost_colour;
        let style = style
            .with_colour("wreck", [r, g, b])
            .with_colour("ghost", [ghost.0, ghost.1, ghost.2]);
        // The props' colours (WP11.14e), from FIRST_PROP_COLOUR on.
        crate::prop_looks::PropLooks::shipped()
            .colours
            .iter()
            .fold(style, |s, c| {
                s.with_colour(&c.id, [c.srgb.0, c.srgb.1, c.srgb.2])
            })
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

/// The generation the picture gives the id of a prop (WP11.14e): like a wreck's, only to recognise it. Its slot is
/// past every live entity's, every wreck's and every ghost's (`runner::scene_motions`), so a pick names no entity.
const PROP_GENERATION: u32 = u32::MAX - 3;

/// Facing steps per fall step: 256 / `sf_sim::props::FALL_STEPS` (an engine constant, not a look: both counts are
/// fixed by the simulation).
const FALL_STEP_TO_FACING: u8 = 16;
const _: () = assert!(FALL_STEP_TO_FACING as u16 * sf_sim::props::FALL_STEPS as u16 == 256);

/// The first slot the picture gives a wreck: one past the highest slot of any live entity of `snap`. The
/// wrecks are numbered from here on, so a slot below it names an entity and a slot from it a wreck (or
/// nothing), never both. [`Looks::wreck_motion`] is given slots from this one.
pub fn first_wreck_slot(snap: &crate::sim_snapshot::SimSnapshot) -> u32 {
    snap.views().last().map_or(0, |v| v.id.index() + 1)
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
    pub fn shape_of(&self, v: &EntityView) -> u8 {
        self.shape_at(v, None)
    }

    /// The shape of an entity that is `building` thousandths built (WP6.3), `None` when it is
    /// complete or no structure. Which stage that is, and what it looks like, is data
    /// (`build_stages.ron`); a role without stage looks keeps its finished one.
    pub fn shape_at(&self, v: &EntityView, building: Option<u16>) -> u8 {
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
    pub fn shape_in_state(&self, v: &EntityView, building: Option<u16>, stage: DamageStage) -> u8 {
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
        Some(
            Motion::from_fixed(shape, WRECK_COLOUR, w.pos, w.pos, w.facing, w.facing)
                .with_id(UnitId::from_parts(slot, WRECK_GENERATION))
                // A wreck lies with the shadow class of the unit it was (WP11.7a); rubble is a structure
                // and gets none anyway.
                .with_shadow_class(roster.shadow_class(w.unit).unwrap_or_default())
                // The rubble of a structure is drawn at the structure scale.
                .with_structure(w.footprint.is_some()),
        )
    }

    /// How the prop `p` is drawn now (WP11.14e, `prop_looks.ron`), with the picture id of `slot`: the look of its
    /// kind standing on the middle of its footprint turned its facing, or, once it fell, the look it leaves turned
    /// the way it fell. `None` for a look of nothing (a fallen kind whose `down` is `None`) and in the crowd scene.
    pub fn prop_motion(&self, p: &sf_sim::props::PropView, slot: u32) -> Option<Motion> {
        let Looks::Roster { roster, .. } = self else {
            return None;
        };
        let (shape, colour) = roster.prop_look(p.kind, p.fell.is_some())?;
        let facing = match p.fell {
            // 16 fall steps to the 256 of a facing; step 0 is +x as facing 0.
            Some(step) => sf_math::Facing::new(step.wrapping_mul(FALL_STEP_TO_FACING)),
            None => p.facing,
        };
        let mid = |anchor: u32, side: u8| {
            sf_math::Fx::from_ratio(2 * i64::from(anchor) + i64::from(side), 2)
        };
        let pos = sf_math::Vec2::new(mid(p.cell.x, p.footprint.0), mid(p.cell.y, p.footprint.1));
        Some(
            Motion::from_fixed(shape, colour, pos, pos, facing, facing)
                .with_id(UnitId::from_parts(slot, PROP_GENERATION))
                // A prop is part of the map: drawn at the structure scale, as a structure and its rubble are.
                .with_structure(true)
                // Never picked, highlighted or drawn as an icon: a prop is no unit.
                .with_inert(true),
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

#[cfg(test)]
mod tests {
    use super::*;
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
