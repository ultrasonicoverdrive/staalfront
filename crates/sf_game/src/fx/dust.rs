//! Dust behind moving vehicles (WP11.11p): presentation only, a sibling of the exhaust. Rules in
//! `docs/rules/dust.md`.
//!
//! The runner calls [`FxPlayer::dust_of_frame`] once a frame before [`FxPlayer::frame_with`]. With `--dust off`
//! it does nothing, so the particle pool's generator is not touched and the picture is the one without dust
//! bit for bit. The input is the render-side view of the snapshot only: the step each
//! unit made in the last tick (speed), its facing, its movement class and size (from the definitions), the
//! terrain type under each source (a lookup the runner gives), and whether the unit is shown to the local
//! player (`view_shown`: a unit in the fog or the shroud makes none).

use super::*;
use sf_math::TICKS_PER_SECOND;

/// What one role contributes: the factor of its movement class and the length of its model, metres.
#[derive(Clone, Copy, Debug)]
struct DustUnit {
    factor: f32,
    length_m: f32,
}

/// A vehicle that makes dust this frame, before the cap (`max_sources`) picks which do.
#[derive(Clone, Copy, Debug)]
pub(super) struct DustSource {
    /// Index of the view in the snapshot.
    index: usize,
    /// Squared distance in pixels from the middle of the screen: the cap keeps the nearest.
    from_middle: f32,
    unit: DustUnit,
    /// Where it stands this frame (interpolated), metres.
    at: [f32; 2],
    forward: [f32; 2],
    speed: f32,
    moving: bool,
}

/// `effects.ron`'s `dust` resolved against the definitions and the terrain types once.
pub(super) struct DustTables {
    /// By kind number; `None` for a role whose movement class throws no dust (infantry, vessels, structures).
    by_kind: Vec<Option<DustUnit>>,
    /// By terrain type id: the puff of that ground (colour, size and life of it) and its amount; `None` for an
    /// id that is no type.
    by_terrain: Vec<Option<(BurstDef, f32)>>,
}

impl DustTables {
    pub(super) fn new(effects: &Effects, defs: &UnitDefs) -> Result<DustTables, EffectsError> {
        let types = sf_data::terrain::TerrainTypes::embedded();
        effects.check_dust_terrain(&types)?;
        let d = &effects.dust;
        let classes = &defs.classes().movement_classes;
        let slots = defs
            .sim_units()
            .iter()
            .map(|u| usize::from(u.kind) + 1)
            .max()
            .unwrap_or(0);
        let mut by_kind = vec![None; slots];
        for u in defs.sim_units() {
            let Some(class) = u.movement_class else {
                continue;
            };
            let Some(factor) = classes
                .iter()
                .find(|c| c.kind == class)
                .and_then(|c| d.classes.get(&c.name))
            else {
                continue;
            };
            by_kind[usize::from(u.kind)] = Some(DustUnit {
                factor: *factor,
                length_m: sf_math::render_bridge::fx_to_f32(u.size) * METRES_PER_CELL,
            });
        }
        let base = BurstDef::from(&effects.effects[&d.effect]);
        let looks = sf_render::terrain_look::TerrainLooks::embedded();
        let mut by_terrain = vec![None; 256];
        for t in types.iter() {
            let g = d.by_terrain[&t.name];
            let ground = looks.look_for(&t.name).color;
            by_terrain[usize::from(t.id)] = Some((
                BurstDef {
                    life_s: g.life_s,
                    size_m: g.size_m,
                    colour: d
                        .puff_colour(&t.name, ground)
                        .expect("checked: every type has an entry"),
                    ..base
                },
                g.amount,
            ));
        }
        Ok(DustTables {
            by_kind,
            by_terrain,
        })
    }

    /// The puff and amount of a terrain type id.
    pub(super) fn ground(&self, id: u8) -> Option<(BurstDef, f32)> {
        self.by_terrain.get(usize::from(id)).copied().flatten()
    }

    fn unit(&self, kind: u16) -> Option<DustUnit> {
        self.by_kind.get(usize::from(kind)).copied().flatten()
    }
}

/// How fast a unit is moving, metres per second, from the step of the last tick.
pub fn speed_mps(a: [f32; 2], b: [f32; 2]) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1]) * TICKS_PER_SECOND as f32
}

/// What the runner hands the dust each frame: its two switches and the map's terrain layer.
pub struct DustInput<'a> {
    /// `--dust on|off`.
    pub on: bool,
    /// `--dust-crowd` (a benchmark switch): units without stats (the placeholders of the crowd scene) throw
    /// dust as `dust.bench_crowd` says, so a benchmark can measure the dust with thousands of moving units.
    pub crowd: bool,
    /// The terrain types of the map's gameplay cells; a map without the layer has no dust.
    pub terrain: Option<&'a sf_data::terrain::TerrainLayer>,
    /// The light a level ground gets in the light in force (`Lighting::lit` of straight up): the dust is drawn
    /// by the effects pipeline, which does not light, so its colour is multiplied by this.
    pub light: [f32; 3],
}

/// The terrain type id of the gameplay cell under a point in metres; `None` outside the map.
pub fn terrain_under(layer: Option<&sf_data::terrain::TerrainLayer>, x: f32, z: f32) -> Option<u8> {
    if x < 0.0 || z < 0.0 {
        return None;
    }
    layer?.get((x / METRES_PER_CELL) as u32, (z / METRES_PER_CELL) as u32)
}

impl FxPlayer {
    /// The dust of one frame, as the runner calls it, before [`FxPlayer::frame_with`]. With the switch off
    /// nothing is done: no puff, no draw from the pool's generator, so the picture is the one without dust
    /// bit for bit.
    pub fn dust_of_frame(
        &mut self,
        input: &DustInput<'_>,
        snap: &SimSnapshot,
        ground: &dyn Ground,
        f: &FxFrame,
    ) {
        if !input.on {
            return;
        }
        self.dust_crowd = input.crowd;
        self.dust_light = input.light;
        let terrain = input.terrain;
        self.dust_trails(snap, ground, &|x, z| terrain_under(terrain, x, z), f);
    }

    /// Dust of the moving vehicles of `snap` (WP11.11p). `terrain_at(x, z)` is the terrain type id of the
    /// gameplay cell under a point in metres (`None` outside the map: no dust). [`FxPlayer::dust_of_frame`]
    /// calls it with the map's layer.
    ///
    /// A unit makes dust when its movement class has a factor in `dust.classes`, it covered at least
    /// `min_speed_mps` in the last tick (or turned at least `turn_burst.min_steps_per_tick` facing steps: a pivot),
    /// the local player sees it, it is on the screen, and fewer than `max_sources` vehicles have made dust this
    /// frame. Two sources lie behind it; the ground under each decides the puff and the amount. Nothing at
    /// strategic zoom, the middle factor at middle zoom, nothing while the pool holds more than `pool_percent`.
    pub(super) fn dust_trails(
        &mut self,
        snap: &SimSnapshot,
        ground: &dyn Ground,
        terrain_at: &dyn Fn(f32, f32) -> Option<u8>,
        f: &FxFrame,
    ) {
        self.counters.dust_sources = 0;
        let tick = snap.tick().0;
        if self.dust_tick == Some(tick) {
            self.dust_still_s += f.dt.clamp(0.0, MAX_DT);
        } else {
            self.dust_tick = Some(tick);
            self.dust_still_s = 0.0;
        }
        let d = &self.tables.effects.dust;
        if !d.enabled {
            return;
        }
        let band = ZoomBand::of(f.model_weight, f.reference_px, &self.tables.effects.limits);
        if band == ZoomBand::Strategic || self.dust_still_s > d.still_after_s {
            return;
        }
        let density = if band == ZoomBand::Middle {
            self.tables.effects.limits.middle_factor
        } else {
            1.0
        };
        let dt = f.dt.clamp(0.0, MAX_DT);
        let pool_limit = self.pool.capacity() * d.pool_percent as usize / 100;
        let (w, h) = (f.viewport[0], f.viewport[1]);
        let turn_steps = d.turn_burst.min_steps_per_tick;
        let (rear, gauge) = (d.rear_share, d.gauge_share);
        // Ground with dust under one of the two sources of a vehicle at `at`, facing `forward`.
        let dusty = |tables: &DustTables, unit: &DustUnit, at: [f32; 2], forward: [f32; 2]| {
            let right = [-forward[1], forward[0]];
            [-1.0_f32, 1.0].into_iter().any(|side| {
                let sx = at[0] - forward[0] * rear * unit.length_m
                    + right[0] * side * gauge * unit.length_m;
                let sz = at[1] - forward[1] * rear * unit.length_m
                    + right[1] * side * gauge * unit.length_m;
                terrain_at(sx, sz)
                    .and_then(|id| tables.ground(id))
                    .is_some_and(|(_, amount)| amount > 0.0)
            })
        };
        let mut sources = std::mem::take(&mut self.dust_sources);
        sources.clear();
        for (i, v) in snap.views().iter().enumerate() {
            let unit = if v.has_stats {
                self.tables.dust.unit(v.kind.0)
            } else {
                // The crowd of the benchmark (`--dust-crowd`): placeholders count as `dust.bench_crowd` says, so
                // thousands of moving units run the same path.
                self.dust_crowd.then_some(DustUnit {
                    factor: d.classes[&d.bench_crowd.class],
                    length_m: d.bench_crowd.length_m,
                })
            };
            let Some(unit) = unit else {
                continue;
            };
            let [(ax, az), (bx, bz)] = [v.prev_pos, v.pos].map(|p| {
                let m = vec2_cells_to_metres(p);
                (m[0], m[1])
            });
            let speed = speed_mps([ax, az], [bx, bz]);
            let moving = speed >= d.min_speed_mps;
            let pivot = !moving && v.prev_facing.abs_diff(v.facing) >= turn_steps;
            if !moving && !pivot {
                continue;
            }
            if !snap.view_shown(i) {
                continue;
            }
            let k = f.alpha.clamp(0.0, 1.0);
            let (px, pz) = (ax + (bx - ax) * k, az + (bz - az) * k);
            let py = ground.height(f64::from(px), f64::from(pz)) as f32;
            let Some((p, _)) = sf_render::pick::project_px(
                &f.view_proj,
                sf_render::glam::Vec3::new(px, py, pz),
                f.viewport,
            ) else {
                continue;
            };
            let on_screen = p[0] >= -d.cull_margin * w
                && p[0] <= w * (1.0 + d.cull_margin)
                && p[1] >= -d.cull_margin * h
                && p[1] <= h * (1.0 + d.cull_margin);
            if !on_screen {
                continue;
            }
            let fv = v.facing.to_vec2();
            let forward = [
                sf_math::render_bridge::fx_to_f32(fv.x),
                sf_math::render_bridge::fx_to_f32(fv.y),
            ];
            // A vehicle on a bridge deck, on rock or on water makes no dust and takes no place under the cap.
            if !dusty(&self.tables.dust, &unit, [px, pz], forward) {
                continue;
            }
            let (dx, dy) = (p[0] - 0.5 * w, p[1] - 0.5 * h);
            sources.push(DustSource {
                index: i,
                from_middle: dx * dx + dy * dy,
                unit,
                at: [px, pz],
                forward,
                speed,
                moving,
            });
        }
        // The cap keeps the vehicles nearest the middle of the screen (ties by entity order: a total order, so
        // the same ones every frame while nothing moves); then they make their dust in entity order.
        let cap = d.max_sources as usize;
        if sources.len() > cap {
            sources.sort_by(|a, b| {
                a.from_middle
                    .total_cmp(&b.from_middle)
                    .then(a.index.cmp(&b.index))
            });
            self.counters.dust_sources_capped += (sources.len() - cap) as u64;
            sources.truncate(cap);
            sources.sort_by_key(|s| s.index);
        }
        for src in &sources {
            let DustSource {
                unit,
                at: [px, pz],
                forward,
                speed,
                moving,
                ..
            } = *src;
            self.counters.dust_sources += 1;
            let rate = if moving {
                d.per_second_at_full * (speed / d.full_speed_mps).min(1.0)
            } else {
                d.turn_burst.per_second
            };
            let right = [-forward[1], forward[0]];
            for side in [-1.0_f32, 1.0] {
                let sx = px - forward[0] * d.rear_share * unit.length_m
                    + right[0] * side * d.gauge_share * unit.length_m;
                let sz = pz - forward[1] * d.rear_share * unit.length_m
                    + right[1] * side * d.gauge_share * unit.length_m;
                let Some((def, amount)) =
                    terrain_at(sx, sz).and_then(|id| self.tables.dust.ground(id))
                else {
                    continue;
                };
                if amount <= 0.0 {
                    continue;
                }
                let expected = rate * amount * unit.factor * dt * density;
                let mut n = expected.floor() as u32;
                if self.pool.chance(expected.fract()) {
                    n += 1;
                }
                if n == 0 {
                    continue;
                }
                if self.pool.len() > pool_limit {
                    self.counters.dust_refused += u64::from(n);
                    continue;
                }
                let sy = ground.height(f64::from(sx), f64::from(sz)) as f32;
                self.counters.dust_puffs += u64::from(n);
                // The kick: back against the motion, or out from the middle of a pivoting unit; and the wind.
                let away = if moving {
                    [-forward[0], -forward[1]]
                } else {
                    [sx - px, sz - pz]
                };
                let len = away[0].hypot(away[1]).max(1e-4);
                self.pool.spawn_ground(
                    &Burst {
                        position: [sx, sy + d.lift_m, sz],
                        radius_m: d.radius_m,
                        count: n,
                        def,
                        flash: false,
                    },
                    [
                        away[0] / len * d.kick_mps + d.wind_mps.0,
                        0.0,
                        away[1] / len * d.kick_mps + d.wind_mps.1,
                    ],
                );
            }
        }
        self.dust_sources = sources;
    }
}

#[cfg(test)]
impl FxPlayer {
    /// The snapshot indices of the vehicles that made dust in the last frame, in entity order.
    pub(super) fn dust_kept(&self) -> Vec<usize> {
        self.dust_sources.iter().map(|s| s.index).collect()
    }
}
