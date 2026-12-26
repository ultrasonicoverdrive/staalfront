//! The effects of map props (WP11.14j, `docs/rules/props_view.md`): the dust of a prop that lands, and the smoke and
//! fire of a house that stands damaged or lies in ruins. Called once per frame before [`FxPlayer::frame_with`]; the
//! particles then move and draw with all the others.
//!
//! What it uses: the landings and the smoking props the [`PropBook`] reports (only props the local player sees now),
//! the puffs and rates of a structure in `damage.ron`, the wreck smoke of `effects.ron` for rubble, and the dust effect
//! `prop_fx.ron` names. The zoom rules of the other effects hold: nothing at strategic zoom, the middle factor at middle
//! zoom, sources off the screen skipped, at most `damage.ron` `max_sources` smoking props in a frame.

use sf_math::render_bridge::{METRES_PER_CELL, vec2_cells_to_metres};

use super::*;
use crate::prop_fx::PropFx;
use crate::prop_view::{PropBook, Smoke};

impl FxPlayer {
    /// The dust of the landings since the last frame and the smoke of the smoking props, at `f`.
    pub fn prop_effects(&mut self, book: &mut PropBook, ground: &dyn Ground, f: &FxFrame) {
        self.counters.prop_smoke_sources = 0;
        // Taken whatever the zoom, so that a landing seen from afar does not come back as dust when the camera moves in.
        let impacts = book.take_impacts();
        let heats = std::mem::take(&mut self.heat);
        let splinters = book.heat(&heats);
        self.trees.clear();
        self.trees.extend(book.tree_flames());
        let limits = self.tables.effects.limits.clone();
        let band = ZoomBand::of(f.model_weight, f.reference_px, &limits);
        if band == ZoomBand::Strategic {
            return;
        }
        let density = if band == ZoomBand::Middle {
            limits.middle_factor
        } else {
            1.0
        };
        if let Some(sprites) = &mut self.sprites {
            let cfg = crate::tree_fire::TreeFireCfg::shipped();
            let wood = [cfg.wood.0, cfg.wood.1, cfg.wood.2].map(sf_render::style::srgb_to_linear);
            for (nth, (h, at)) in splinters.iter().enumerate() {
                let y = ground.height(f64::from(at[0]), f64::from(at[1])) as f32;
                sprites.splinters(
                    &sprites::Place {
                        at: [at[0], y + cfg.splinter_height_m, at[1]].into(),
                        ground: y,
                        axis: None,
                        tint: wood,
                        seed: sprites::event_seed(h.tick, 0x7ee + nth as u32),
                        delay: 0.0,
                        pull_m: 0.0,
                        source: (h.pos, 0),
                    },
                    &|n| band.count(n, &limits),
                );
            }
        }
        let place = &self.tables.effects.placement;
        let dust = self
            .tables
            .effects
            .effects
            .get(&PropFx::shipped().dust_effect)
            .map(BurstDef::from);
        if let Some(def) = dust {
            for i in &impacts {
                let [x, z] = vec2_cells_to_metres(i.at);
                let y = ground.height(f64::from(x), f64::from(z)) as f32 + place.hit_height_m;
                self.counters.prop_dust_puffs += u64::from(band.count(i.count, &limits));
                self.pool.spawn(&Burst {
                    position: [x, y, z],
                    radius_m: i.radius_m,
                    count: band.count(i.count, &limits),
                    def,
                    flash: false,
                });
            }
        }
        let dt = f.dt.clamp(0.0, MAX_DT);
        let d = &self.damage;
        let (w, h) = (f.viewport[0], f.viewport[1]);
        let margin = d.limits.cull_margin;
        let wreck = &self.tables.effects.wreck_smoke;
        let wreck_def = self.tables.bursts[self.tables.wreck_smoke].0;
        let hit_height = self.tables.effects.placement.hit_height_m;
        let fb = d.fallback;
        let max_sources = d.limits.max_sources;
        let mut sources = 0;
        for src in book.smoke_sources() {
            let length_m = f32::from(src.length_cells) * METRES_PER_CELL;
            let [x, z] = vec2_cells_to_metres(src.at);
            let y = ground.height(f64::from(x), f64::from(z)) as f32;
            let on_screen = sf_render::pick::project_px(
                &f.view_proj,
                sf_render::glam::Vec3::new(x, y, z),
                f.viewport,
            )
            .is_some_and(|(p, _)| {
                p[0] >= -margin * w
                    && p[0] <= w * (1.0 + margin)
                    && p[1] >= -margin * h
                    && p[1] <= h * (1.0 + margin)
            });
            if !on_screen {
                continue;
            }
            if sources >= max_sources {
                self.counters.prop_smoke_capped += 1;
                continue;
            }
            sources += 1;
            // (puffs a second, what a puff is, where, how wide) for each thing the source gives off.
            let mut emit = |per_second: f32, def: BurstDef, height: f32, radius: f32| {
                let expected = per_second * dt * density;
                let mut n = expected.floor() as u32;
                if self.pool.chance(expected.fract()) {
                    n += 1;
                }
                if n > 0 {
                    self.counters.prop_smoke_puffs += u64::from(n);
                    self.pool.spawn(&Burst {
                        position: [x, y + height, z],
                        radius_m: radius,
                        count: n,
                        def,
                        flash: false,
                    });
                }
            };
            match src.smoke {
                Smoke::Burning(stage) => {
                    let Some(rates) = d.rates_of(stage, true) else {
                        continue;
                    };
                    let (smoke, fire) = self.damage_puffs[1];
                    let height = (fb.height_fraction * length_m).max(fb.min_height_m);
                    let radius = (fb.radius_fraction * length_m).max(fb.min_radius_m);
                    emit(rates.smoke_per_s, smoke, height, radius);
                    emit(rates.fire_per_s, fire, height, radius);
                }
                Smoke::Rubble { per_second, fade } => {
                    emit(
                        per_second * fade,
                        wreck_def,
                        hit_height,
                        wreck.radius_fraction * length_m,
                    );
                }
            }
        }
        self.counters.prop_smoke_sources = sources;
    }
}
