//! The ground decals of the game (WP11.11e, `docs/rules/decal_look.md`): what the snapshot and the effect
//! events say becomes aprons, scorch marks, craters and track pieces in a [`DecalBook`], and the book's
//! live decals go to the renderer. Presentation only: nothing here reads or changes the simulation, and
//! the numbers are in `assets/config/decal_look.ron`.
//!
//! | What | From | Rule |
//! |---|---|---|
//! | Apron | a structure's footprint (`SimSnapshot::plinths`) | only a footprint of `apron.min_cells` cells or more, only while the structure is seen; the pad is the footprint grown by `apron.margin_m` |
//! | Scorch | a `Death` event | a body of `scorch.min_body_m` or more; a structure leaves a crater of `crater.structure_m` too |
//! | Crater | an `Impact` event | a splash radius of `crater.min_splash_m` or more |
//! | Track | a moving vehicle (a view the `is_vehicle` test accepts) | a piece for every `tracks.segment_m` it drives |
//!
//! The grass tufts (WP11.11j2) stay out of the same footprints: [`DecalFeed::tuft_blockers`].
//!
//! Events and vehicles on cells the local player does not see make nothing (the same test as the
//! effects: `SimSnapshot::shown_at_metres`, `view_shown`).

use sf_math::render_bridge::{METRES_PER_CELL, vec2_cells_to_metres};
use sf_render::Ground;
use sf_render::decal::{
    DecalAtlas, DecalBook, DecalInstance, crater_size, scorch_size, wreck_scorch_size,
};
use sf_render::frustum::Frustum;
use sf_render::tufts::TuftBlocker;
use sf_sim::{EntityView, PlayerId};

use crate::fx_events::{FxEvent, FxKind};
use crate::sim_snapshot::SimSnapshot;

/// What an event leaves on the ground: `(is a crater, metres across)`.
pub fn marks_of(look: &sf_data::decal_look::DecalLook, ev: &FxEvent) -> [Option<(bool, f32)>; 2] {
    match ev.kind {
        FxKind::Death {
            structure: true, ..
        } => [
            Some((true, look.crater.structure_m)),
            scorch_size(look, ev.size).map(|s| (false, s)),
        ],
        FxKind::Death { wreck: true, .. } => {
            [wreck_scorch_size(look, ev.size).map(|s| (false, s)), None]
        }
        FxKind::Death { .. } => [scorch_size(look, ev.size).map(|s| (false, s)), None],
        FxKind::Impact { .. } => [crater_size(look, ev.size).map(|s| (true, s)), None],
        FxKind::Fire { .. } => [None, None],
    }
}

/// Whether a unit leaves tracks: the roles drawn with the shadow class of a vehicle (a harvester, a tank), not
/// infantry, a vessel on the water or an object without hit points. (The structures, which have that
/// class too, are left out by [`DecalFeed::frame`] before it asks.)
pub fn leaves_tracks(looks: &crate::looks::Looks, v: &EntityView) -> bool {
    looks.shadow_class(v) == sf_render::ShadowClass::Vehicle
}

/// The ground decals of one game.
pub struct DecalFeed {
    book: DecalBook,
    atlas: DecalAtlas,
    /// The list of [`DecalFeed::tuft_blockers`] (reused).
    blockers: Vec<TuftBlocker>,
}

impl DecalFeed {
    pub fn new(look: &sf_data::decal_look::DecalLook, atlas: &DecalAtlas) -> DecalFeed {
        DecalFeed {
            book: DecalBook::new(look, atlas),
            atlas: atlas.clone(),
            blockers: Vec::new(),
        }
    }

    /// The atlas the renderer is given.
    pub fn atlas(&self) -> &DecalAtlas {
        &self.atlas
    }

    pub fn book(&self) -> &DecalBook {
        &self.book
    }

    pub fn book_mut(&mut self) -> &mut DecalBook {
        &mut self.book
    }

    /// Where no grass tuft may stand: in the craters (WP11.20c), and the footprint of every structure the player sees, whatever its size,
    /// grown by the margin of the aprons. One that is not seen is left out: a bare patch would give it away.
    pub fn tuft_blockers(&mut self, snap: &SimSnapshot) -> &[TuftBlocker] {
        let grow = self.book.look().apron.margin_m;
        self.blockers.clear();
        for &(i, at, w, h) in snap.plinths() {
            if snap.view_shown(i as usize) {
                let (x, z) = (at.x as f32 * METRES_PER_CELL, at.y as f32 * METRES_PER_CELL);
                self.blockers.push(TuftBlocker {
                    min: [x - grow, z - grow],
                    max: [
                        x + f32::from(w) * METRES_PER_CELL + grow,
                        z + f32::from(h) * METRES_PER_CELL + grow,
                    ],
                    round: false,
                });
            }
        }
        // Only marks of what the player saw are in the book, so a bare disc gives nothing away.
        let discs = self.book.bare_discs();
        self.blockers
            .extend(discs.map(|(at, radius)| TuftBlocker::disc(at, radius)));
        &self.blockers
    }

    /// Scorches the ground under the trees that caught (WP11.12u), at game time `now`.
    pub fn burns(&mut self, burns: Vec<([f32; 2], f32)>, now: f64, ground: &dyn Ground) {
        for (pos, size) in burns {
            self.book.add_scorch(pos, size, now, ground);
        }
    }

    /// Forgets everything (a new scene).
    pub fn clear(&mut self) {
        self.book.clear();
    }

    /// One frame at game time `now` (seconds): the events shown this frame, the structures and the
    /// vehicles of `snap` (`alpha` of the way between its last two ticks), and the live decals out. With
    /// `cull`, those outside the view are left out.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        snap: &SimSnapshot,
        ground: &dyn Ground,
        events: &[FxEvent],
        alpha: f32,
        now: f64,
        is_vehicle: &dyn Fn(&EntityView) -> bool,
        cull: Option<&Frustum>,
    ) -> &[DecalInstance] {
        if !self.book.look().enabled {
            return &[];
        }
        let look = self.book.look().clone();
        for ev in events {
            if !snap.shown_at_metres(ev.pos, PlayerId(ev.player)) {
                continue;
            }
            for (crater, size) in marks_of(&look, ev).into_iter().flatten() {
                if crater {
                    self.book.add_crater(ev.pos, size, now, ground);
                } else {
                    self.book.add_scorch(ev.pos, size, now, ground);
                }
            }
        }
        self.book.begin_aprons();
        for &(i, at, w, h) in snap.plinths() {
            let i = i as usize;
            if u32::from(w) * u32::from(h) < look.apron.min_cells || !snap.view_shown(i) {
                continue;
            }
            let id = snap.views()[i].id;
            let key = u64::from(id.index()) | u64::from(id.generation()) << 32;
            let half = [
                f32::from(w) * METRES_PER_CELL * 0.5 + look.apron.margin_m,
                f32::from(h) * METRES_PER_CELL * 0.5 + look.apron.margin_m,
            ];
            let centre = [
                (at.x as f32 + f32::from(w) * 0.5) * METRES_PER_CELL,
                (at.y as f32 + f32::from(h) * 0.5) * METRES_PER_CELL,
            ];
            self.book.apron(key, centre, half, ground);
        }
        self.book.end_aprons();
        for (i, v) in snap.views().iter().enumerate() {
            if snap.is_structure_at(i) || !is_vehicle(v) {
                continue;
            }
            if !snap.view_shown(i) {
                self.book.forget(v.id.index());
                continue;
            }
            let (a, b) = (
                vec2_cells_to_metres(v.prev_pos),
                vec2_cells_to_metres(v.pos),
            );
            let k = alpha.clamp(0.0, 1.0);
            let at = [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
            self.book.follow(v.id.index(), at, now, ground);
        }
        self.book.build(now, cull)
    }
}

#[cfg(test)]
mod tests;
