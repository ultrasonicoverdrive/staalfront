//! Particles and tracers (WP5.6a): the pool, the zoom rules and the instance the GPU draws.
//!
//! Presentation only. The game turns its events into [`Burst`]s ([`ParticlePool::spawn`]) and its projectiles
//! into tracer dots ([`tracer_dots`]); every frame [`ParticlePool::update`] moves the particles and
//! [`ParticlePool::emit`] writes the ones in view as [`EffectInstance`]s into a vector that was made once, which
//! [`crate::Renderer::set_effects`] copies into a buffer that was made once: one instanced draw call
//! (`assets/shaders/effect.wgsl`), premultiplied alpha, no per-frame allocation. `docs/rules/effects.md` has the
//! rules; the numbers are `assets/config/effects.ron`.
//!
//! # The pool
//!
//! One ring of at most `limits.max_particles` particles in the order they were made. A burst into a full
//! pool pushes the oldest particles out ([`PoolStats::dropped`]). A smoke-class burst (not `glow`) is refused
//! while the pool is more than `limits.smoke_refuse_percent` full ([`PoolStats::smoke_refused`]), so that
//! flashes and explosions keep their room.
//!
//! # Ground dust
//!
//! The dust behind moving vehicles (WP11.11p, `docs/rules/dust.md`) lives in the same pool and counts in the same
//! budget, in a queue of its own ([`ParticlePool::spawn_ground`]). It is drawn as flat discs **before** the
//! models ([`ParticlePool::emit_ground`], [`crate::Renderer::set_ground_effects`]), so a unit is never under
//! it. When the pool is full the oldest dust goes before anything else does.
//!
//! # Zoom
//!
//! * Size: a particle is `size` metres across, drawn between `limits.min_px` and `limits.max_px` pixels
//!   ([`size_px`]), the same maths as the icons' reference size.
//! * Fade: the alpha of everything is multiplied by the effects weight (`1 - ` [`crate::Blend::icon`]), so
//!   effects fade out as the strategic icons fade in over the models and are gone where they are opaque.
//! * Density: a burst makes `limits.middle_factor` of its particles at middle zoom ([`ZoomBand`]).
//! * The exception: a death makes one *flash* at strategic zoom, which keeps `limits.strategic_flash_alpha`
//!   and is no bigger than an icon, so a battle stays visible from the overview.

use std::collections::VecDeque;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use sf_data::curve::Curve;
use sf_data::effects::{EffectDef, Limits, Tracer};
use sf_data::smoke_look::SmokeLook;

use crate::smoke::{SmokeInstance, angle_of, frame_of};
use crate::style::srgb_to_linear;

/// One instance on the GPU: 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct EffectInstance {
    /// World position of the centre, metres.
    pub position: [f32; 3],
    /// Side of the quad on the screen, physical pixels (already clamped, [`size_px`]). For the ground dust
    /// ([`ParticlePool::emit_ground`]) the disc's diameter on the ground in metres instead.
    pub size_px: f32,
    /// Premultiplied linear colour: rgb times alpha, and the blend alpha. A glowing particle has blend alpha 0
    /// (the pipeline adds its colour), smoke has its alpha.
    pub color: [f32; 4],
}

/// The ground dust's own bounds on what it fills (`effects.ron` `dust`): a disc at most `max_px` across, all
/// discs of a frame together at most `max_fill_screens` screens of area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundDustLimits {
    pub max_px: f32,
    pub max_fill_screens: f32,
}

/// How close the camera is, for the density and the fade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoomBand {
    /// Models up close: full bursts.
    Close,
    /// A smaller picture (or the zoom inside the icon band): fewer particles.
    Middle,
    /// The far end of the icon band: effects have faded out, a death keeps one flash.
    Strategic,
}

/// The weight the effects are drawn with for the frame's `blend`: `1 - ramp`, the
/// position in the icon band before the icon opacity cap, so the far end of the band
/// is still [`ZoomBand::Strategic`] when the icons are capped below full opacity.
pub fn effects_weight(blend: crate::icons::Blend) -> f32 {
    1.0 - blend.ramp()
}

impl ZoomBand {
    /// The band for an effects weight ([`effects_weight`]: `1` before the icon band, `0` at its far
    /// end) and the apparent size in pixels of the 2 m reference unit. Strategic at weight 0; middle
    /// inside the icon band and below `limits.middle_below_px`.
    pub fn of(model_weight: f32, reference_px: f32, limits: &Limits) -> ZoomBand {
        if model_weight <= 0.0 {
            ZoomBand::Strategic
        } else if model_weight < 1.0 || reference_px < limits.middle_below_px {
            ZoomBand::Middle
        } else {
            ZoomBand::Close
        }
    }

    /// How many of `count` particles a burst makes in this band: all, `middle_factor` of them rounded up
    /// (at least one), or none (the strategic flash is a burst of its own).
    pub fn count(self, count: u32, limits: &Limits) -> u32 {
        match self {
            ZoomBand::Close => count,
            ZoomBand::Middle => ((count as f32 * limits.middle_factor).ceil() as u32).max(1),
            ZoomBand::Strategic => 0,
        }
    }
}

/// The size on the screen, in physical pixels, of something `size_m` metres across at clip depth `depth`
/// (the `w` of its clip position) for a camera of focal length `focal_px`: clamped to the limits.
pub fn size_px(size_m: f32, depth: f32, focal_px: f32, limits: &Limits) -> f32 {
    (size_m * focal_px / depth.max(0.01)).clamp(limits.min_px, limits.max_px)
}

/// A request for a burst of particles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    /// Where, world metres (the middle of the burst).
    pub position: [f32; 3],
    /// The particles start within this radius of `position` (horizontally), metres.
    pub radius_m: f32,
    /// How many.
    pub count: u32,
    /// What each one is.
    pub def: BurstDef,
    /// A death flash: the one particle that stays at strategic zoom.
    pub flash: bool,
}

/// Optional life curves of an effect (WP11.11q0). Ignored by flash particles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LifeShape {
    /// Factor on `alpha` over normalised life `0..=1`, replacing the tent/fade.
    pub alpha: Option<Curve>,
    /// Factor on `size_m + growth_mps * age` over normalised life `0..=1`.
    pub size: Option<Curve>,
}

/// What a particle of a burst looks like and does (an [`EffectDef`] without its name).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BurstDef {
    /// Seconds.
    pub life_s: f32,
    /// Metres across at birth.
    pub size_m: f32,
    /// Metres per second.
    pub growth_mps: f32,
    /// sRGB.
    pub colour: (u8, u8, u8),
    /// Peak alpha.
    pub alpha: f32,
    /// Additive light.
    pub glow: bool,
    /// Metres per second up.
    pub rise_mps: f32,
    /// Metres per second sideways, up to.
    pub spread_mps: f32,
    /// Optional life curves (alpha and size).
    pub shape: LifeShape,
}

impl From<&EffectDef> for BurstDef {
    fn from(e: &EffectDef) -> BurstDef {
        BurstDef {
            life_s: e.life_s,
            size_m: e.size_m,
            growth_mps: e.growth_mps,
            colour: e.colour,
            alpha: e.alpha,
            glow: e.glow,
            rise_mps: e.rise_mps,
            spread_mps: e.spread_mps,
            shape: LifeShape {
                alpha: e.alpha_curve,
                size: e.size_curve,
            },
        }
    }
}

/// One particle: 52 bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Particle {
    pos: [f32; 3],
    vel: [f32; 3],
    size_m: f32,
    growth: f32,
    age: f32,
    life: f32,
    colour: [u8; 3],
    /// Bit 0: glow. Bit 1: death flash. Bits 2 to 7: a number `0..=63` from the particle's serial, for
    /// the soft smoke's turn (WP11.11f; [`Particle::seed`]). It does not come from the pool's generator,
    /// so the other particles' numbers are the ones they were.
    flags: u8,
    alpha: f32,
    /// Index into `ParticlePool::shapes` plus 1; `0` means no curves (`LifeShape::default()`).
    shape: u8,
}

impl Particle {
    /// The seed of the turn, `0..=1`.
    fn seed(&self) -> f32 {
        f32::from(self.flags >> 2) / 63.0
    }
}

const GLOW: u8 = 1;
const FLASH: u8 = 2;

/// What the pool counted since it was made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoolStats {
    /// Particles alive now.
    pub alive: u32,
    /// The most that were alive at once.
    pub peak: u32,
    /// Particles made.
    pub spawned: u64,
    /// Particles pushed out of a full pool before their time.
    pub dropped: u64,
    /// Smoke particles not made because the pool was too full.
    pub smoke_refused: u64,
}

/// The particle pool. See the module documentation.
pub struct ParticlePool {
    particles: VecDeque<Particle>,
    /// The ground dust (WP11.11p): the same budget, its own queue, drawn before the models.
    ground: VecDeque<Particle>,
    capacity: usize,
    smoke_limit: usize,
    rise_jitter: f32,
    rng: u64,
    stats: PoolStats,
    shapes: Vec<LifeShape>,
}

fn life_alpha(shape: Option<&LifeShape>, glow: bool, t: f32, fade_in: f32) -> f32 {
    if let Some(c) = shape.and_then(|s| s.alpha.as_ref()) {
        c.eval(t)
    } else if glow {
        1.0 - t
    } else {
        (t * fade_in).min(1.0) * (1.0 - t)
    }
}

fn life_size(shape: Option<&LifeShape>, p: &Particle, t: f32) -> f32 {
    let base = p.size_m + p.growth * p.age;
    match shape.and_then(|s| s.size.as_ref()) {
        Some(c) => base * c.eval(t),
        None => base,
    }
}

impl ParticlePool {
    /// A pool with the budget of `limits` (the buffer is allocated here, once).
    pub fn new(limits: &Limits) -> ParticlePool {
        let capacity = limits.max_particles as usize;
        ParticlePool {
            particles: VecDeque::with_capacity(capacity),
            ground: VecDeque::new(),
            capacity,
            smoke_limit: capacity * limits.smoke_refuse_percent as usize / 100,
            rise_jitter: limits.rise_jitter,
            rng: 0x9E37_79B9_7F4A_7C15,
            stats: PoolStats::default(),
            shapes: Vec::new(),
        }
    }

    fn intern_shape(&mut self, shape: LifeShape) -> u8 {
        if shape == LifeShape::default() {
            return 0;
        }
        if let Some(i) = self.shapes.iter().position(|s| *s == shape) {
            return (i + 1) as u8;
        }
        if self.shapes.len() >= 255 {
            return 0;
        }
        self.shapes.push(shape);
        self.shapes.len() as u8
    }

    fn shape_of(&self, index: u8) -> Option<&LifeShape> {
        if index == 0 {
            None
        } else {
            self.shapes.get((index - 1) as usize)
        }
    }

    /// The counters.
    pub fn stats(&self) -> PoolStats {
        PoolStats {
            alive: self.len() as u32,
            ..self.stats
        }
    }

    /// Particles alive, the ground dust included.
    pub fn len(&self) -> usize {
        self.particles.len() + self.ground.len()
    }

    /// Whether no particle is alive.
    pub fn is_empty(&self) -> bool {
        self.particles.is_empty() && self.ground.is_empty()
    }

    /// Particles of ground dust alive (WP11.11p).
    pub fn ground_len(&self) -> usize {
        self.ground.len()
    }

    /// Makes room for one particle: once the pool holds `limit` particles the oldest ground dust goes; a full
    /// pool without dust drops the oldest of the rest. Glow and dust pass the capacity as `limit`; smoke passes
    /// its own limit (`smoke_refuse_percent`), so dust never takes the room the smoke has below that limit.
    fn make_room(&mut self, limit: usize) {
        if self.len() >= limit.min(self.capacity) && self.ground.pop_front().is_some() {
            self.stats.dropped += 1;
        } else if self.len() >= self.capacity {
            self.particles.pop_front();
            self.stats.dropped += 1;
        }
    }

    /// The pool's size.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// A number in `[0, 1)` from the pool's own generator (presentation only: the same events give the same
    /// picture on one machine, nothing depends on it).
    fn next_unit(&mut self) -> f32 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        let bits = x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40;
        bits as f32 / (1u64 << 24) as f32
    }

    /// The world positions of the particles alive, oldest first (tests, and anything that wants to know
    /// where the effects are). The ground dust is not among them ([`ParticlePool::ground_positions`]).
    pub fn positions(&self) -> impl Iterator<Item = [f32; 3]> + '_ {
        self.particles.iter().map(|p| p.pos)
    }

    /// The world positions of the ground dust alive, oldest first.
    pub fn ground_positions(&self) -> impl Iterator<Item = [f32; 3]> + '_ {
        self.ground.iter().map(|p| p.pos)
    }

    /// Whether a thing that happens with probability `p` (per call) happens now: for rates per second
    /// (`p = rate * dt`). Presentation only, from the pool's own generator.
    pub fn chance(&mut self, p: f32) -> bool {
        self.next_unit() < p
    }

    /// Makes the particles of `burst`. A smoke-class burst is refused while the particles other than the ground
    /// dust are more than the smoke limit; below it, a smoke particle that would take the pool past the limit
    /// pushes the oldest ground dust out (WP11.11p fix round: dust never keeps smoke out). A full pool pushes
    /// its oldest particles out, dust first. Returns how many were made.
    pub fn spawn(&mut self, burst: &Burst) -> u32 {
        if burst.count == 0 {
            return 0;
        }
        let d = &burst.def;
        if !d.glow && self.particles.len() > self.smoke_limit {
            self.stats.smoke_refused += u64::from(burst.count);
            return 0;
        }
        let limit = if d.glow {
            self.capacity
        } else {
            self.smoke_limit
        };
        for _ in 0..burst.count {
            self.make_room(limit);
            let p = self.particle(burst);
            self.particles.push_back(p);
            self.stats.spawned += 1;
        }
        self.stats.peak = self.stats.peak.max(self.len() as u32);
        burst.count
    }

    /// Makes the particles of `burst` as ground dust (WP11.11p): the same particles in the same budget, drawn
    /// before the models by [`ParticlePool::emit_ground`]. Each gets `push` (metres per second) added to its
    /// velocity: the kick from its source and the wind. The caller decides whether the pool has room for dust
    /// (`effects.ron` `dust.pool_percent`); a full pool pushes the oldest dust out. Returns how many were made.
    pub fn spawn_ground(&mut self, burst: &Burst, push: [f32; 3]) -> u32 {
        for _ in 0..burst.count {
            self.make_room(self.capacity);
            let mut p = self.particle(burst);
            p.vel[0] += push[0];
            p.vel[1] += push[1];
            p.vel[2] += push[2];
            self.ground.push_back(p);
            self.stats.spawned += 1;
        }
        self.stats.peak = self.stats.peak.max(self.len() as u32);
        burst.count
    }

    /// One new particle of `burst`, from the pool's generator.
    fn particle(&mut self, burst: &Burst) -> Particle {
        let d = &burst.def;
        // A point in a disc and a direction from the same two numbers per axis.
        let angle = self.next_unit() * std::f32::consts::TAU;
        let r = self.next_unit().sqrt() * burst.radius_m;
        let (s, c) = angle.sin_cos();
        let speed = self.next_unit() * d.spread_mps;
        let angle2 = self.next_unit() * std::f32::consts::TAU;
        let (s2, c2) = angle2.sin_cos();
        let lift = 1.0 - 0.5 * self.rise_jitter + self.rise_jitter * self.next_unit();
        let shape = self.intern_shape(d.shape);
        Particle {
            pos: [
                burst.position[0] + c * r,
                burst.position[1],
                burst.position[2] + s * r,
            ],
            vel: [c2 * speed, d.rise_mps * lift, s2 * speed],
            size_m: d.size_m,
            growth: d.growth_mps,
            age: 0.0,
            life: d.life_s,
            colour: [d.colour.0, d.colour.1, d.colour.2],
            flags: (u8::from(d.glow) * GLOW)
                | (u8::from(burst.flash) * FLASH)
                | (((self.stats.spawned.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58) as u8) << 2),
            alpha: d.alpha,
            shape,
        }
    }

    /// Moves every particle on by `dt` seconds and removes the ones whose time is up.
    pub fn update(&mut self, dt: f32) {
        for queue in [&mut self.particles, &mut self.ground] {
            queue.retain_mut(|p| {
                p.age += dt;
                p.pos[0] += p.vel[0] * dt;
                p.pos[1] += p.vel[1] * dt;
                p.pos[2] += p.vel[2] * dt;
                p.age < p.life
            });
        }
    }

    /// Writes the flat discs of the ground dust in view into `out` (cleared first), oldest first: what
    /// [`crate::Renderer::set_ground_effects`] draws before the models, lying on the ground. The fourth number
    /// of `position_size` is the disc's diameter in metres (not pixels, as for the other effects). A disc is at
    /// most `max_px` across
    /// (`effects.ron` `dust.max_px`, the dust's own fill bound; the other particles keep `limits.max_px`); its
    /// colour is the particle's times `light`, the light a level ground gets
    /// ([`crate::scene::Lighting::lit`] of straight up), because the effects pipeline does not light. The alpha
    /// follows the smoke's curve and the zoom weight. The discs together cover at most
    /// `limits.max_fill_screens` screens (the area of each counted as a round disc of its width at its middle,
    /// an upper bound of its ellipse): taken from the newest back, so the oldest (the faintest) go first; the
    /// list is oldest first all the same. Returns how many.
    pub fn emit_ground(
        &self,
        view: &EmitView<'_>,
        limits: GroundDustLimits,
        light: [f32; 3],
        out: &mut Vec<EffectInstance>,
    ) -> usize {
        out.clear();
        let max_px = limits.max_px;
        let budget = limits.max_fill_screens * view.viewport[0] * view.viewport[1];
        let mut filled = 0.0_f32;
        for p in self.ground.iter().rev() {
            let t = (p.age / p.life).clamp(0.0, 1.0);
            let shape = self.shape_of(p.shape);
            let curve = life_alpha(shape, false, t, view.limits.smoke_fade_in);
            let alpha = p.alpha * curve * view.model_weight;
            if alpha <= 0.0 {
                continue;
            }
            let Some((metres, px)) = view.ground_metres(p.pos, life_size(shape, p, t), max_px)
            else {
                continue;
            };
            filled += std::f32::consts::FRAC_PI_4 * px * px;
            if filled > budget {
                break;
            }
            let mut i = instance(p.pos, metres, p.colour, alpha, false);
            i.color[0] *= light[0];
            i.color[1] *= light[1];
            i.color[2] *= light[2];
            out.push(i);
        }
        out.reverse();
        out.len()
    }

    /// Writes the instances of the particles in view into `out` (cleared first; no allocation if `out` has
    /// room). Returns how many.
    pub fn emit(&self, view: &EmitView<'_>, out: &mut Vec<EffectInstance>) -> usize {
        self.emit_with(view, None, out, &mut Vec::new())
    }

    /// Like [`ParticlePool::emit`], but the smoke-class particles (not `glow`, not a flash) are written
    /// as [`SmokeInstance`]s into `smoke` (cleared first) for the soft smoke of WP11.11f, drawn with the
    /// numbers of `soft` and a flipbook of `frames` frames; `out` gets the rest, the same as before.
    /// Returns how many puffs.
    pub fn emit_soft(
        &self,
        view: &EmitView<'_>,
        soft: &SmokeLook,
        frames: u32,
        out: &mut Vec<EffectInstance>,
        smoke: &mut Vec<SmokeInstance>,
    ) -> usize {
        self.emit_with(view, Some((soft, frames)), out, smoke);
        smoke.len()
    }

    fn emit_with(
        &self,
        view: &EmitView<'_>,
        soft: Option<(&SmokeLook, u32)>,
        out: &mut Vec<EffectInstance>,
        smoke: &mut Vec<SmokeInstance>,
    ) -> usize {
        out.clear();
        smoke.clear();
        for p in &self.particles {
            let t = (p.age / p.life).clamp(0.0, 1.0);
            let flash = p.flags & FLASH != 0;
            let shape = self.shape_of(p.shape);
            // The alpha over the particle's life: light fades out; smoke comes in fast and goes slowly.
            let curve = life_alpha(shape, p.flags & GLOW != 0, t, view.limits.smoke_fade_in);
            let (alpha, size_cap) = if flash {
                // Held at the strategic alpha for the first half, then it goes (so its peak is the number
                // in the file), and never bigger than an icon.
                let h = view.limits.flash_hold;
                let hold = if t < h { 1.0 } else { (1.0 - t) / (1.0 - h) };
                (
                    view.limits
                        .strategic_flash_alpha
                        .max(p.alpha * view.model_weight)
                        * hold,
                    view.icon_px,
                )
            } else {
                (p.alpha * curve * view.model_weight, view.limits.max_px)
            };
            if alpha <= 0.0 {
                continue;
            }
            if let (Some((look, frames)), false, false) = (soft, flash, p.flags & GLOW != 0) {
                let metres = life_size(shape, p, t) * look.size_scale;
                if let Some(diameter) = view.puff_size(p.pos, metres, look.max_px) {
                    let c = p.colour.map(srgb_to_linear);
                    let seed = p.seed();
                    smoke.push(SmokeInstance {
                        position_size: [p.pos[0], p.pos[1], p.pos[2], diameter],
                        tint: [c[0], c[1], c[2], alpha * look.density_gain],
                        anim: [
                            frame_of(t, frames),
                            angle_of(seed, p.age, look.motion.spin_rad_s),
                            seed,
                            0.0,
                        ],
                    });
                }
                continue;
            }
            let size = if flash {
                p.size_m + p.growth * p.age
            } else {
                life_size(shape, p, t)
            };
            let Some(mut px) = view.size_for(p.pos, size, size_cap) else {
                continue;
            };
            if flash {
                // Seen from the farthest zoom a flash at its true size is a dot: keep it at least this
                // big, never bigger than an icon.
                px.0 = px.0.max(view.limits.strategic_flash_min_px.min(size_cap));
            }
            out.push(instance(p.pos, px.0, p.colour, alpha, p.flags & GLOW != 0));
        }
        out.len()
    }
}

fn instance(
    pos: [f32; 3],
    size_px: f32,
    colour: [u8; 3],
    alpha: f32,
    glow: bool,
) -> EffectInstance {
    let c = colour.map(srgb_to_linear);
    EffectInstance {
        position: pos,
        size_px,
        color: [
            c[0] * alpha,
            c[1] * alpha,
            c[2] * alpha,
            if glow { 0.0 } else { alpha },
        ],
    }
}

/// What a frame knows about the camera and the zoom, for [`ParticlePool::emit`] and [`tracer_dots`].
pub struct EmitView<'a> {
    /// The frame's view-projection.
    pub view_proj: Mat4,
    /// Half the viewport height over `tan(fov_y / 2)` (`EyeView::focal_px`).
    pub focal_px: f32,
    /// The viewport, physical pixels.
    pub viewport: [f32; 2],
    /// The effects' weight from the zoom band (`effects_weight`): `1` full effects, `0` the strategic band.
    pub model_weight: f32,
    /// The side of an icon, physical pixels: what a strategic flash is clamped to.
    pub icon_px: f32,
    /// The budgets and zoom rules.
    pub limits: &'a Limits,
}

impl EmitView<'_> {
    /// The size in metres a soft puff of `size_m` across at `pos` is drawn with: its own size, or the one that
    /// is `max_px` pixels across when it would be bigger on the screen (a camera close to it, so the fill
    /// cost of smoke is bounded); `None` when it is behind the camera or entirely off the viewport.
    fn puff_size(&self, pos: [f32; 3], size_m: f32, max_px: f32) -> Option<f32> {
        let clip = self.view_proj * Vec3::from(pos).extend(1.0);
        if clip.w <= 0.01 {
            return None;
        }
        let px = size_m * self.focal_px / clip.w;
        let x = (clip.x / clip.w * 0.5 + 0.5) * self.viewport[0];
        let y = (0.5 - clip.y / clip.w * 0.5) * self.viewport[1];
        if x < -px || y < -px || x > self.viewport[0] + px || y > self.viewport[1] + px {
            return None;
        }
        Some(if px > max_px {
            size_m * max_px / px
        } else {
            size_m
        })
    }

    /// The diameter in metres (and in pixels at its middle) of a disc of ground dust `size_m` across at `pos`:
    /// its own size, but at least
    /// `limits.min_px` and at most `max_px` across on the screen (measured at its middle); `None` when it is
    /// behind the camera or entirely off the screen.
    fn ground_metres(&self, pos: [f32; 3], size_m: f32, max_px: f32) -> Option<(f32, f32)> {
        let clip = self.view_proj * Vec3::from(pos).extend(1.0);
        if clip.w <= 0.01 {
            return None;
        }
        let px = (size_m * self.focal_px / clip.w).clamp(self.limits.min_px, max_px);
        let x = (clip.x / clip.w * 0.5 + 0.5) * self.viewport[0];
        let y = (0.5 - clip.y / clip.w * 0.5) * self.viewport[1];
        if x < -px || y < -px || x > self.viewport[0] + px || y > self.viewport[1] + px {
            return None;
        }
        // Back to metres: the disc is laid on the ground by `vs_ground`, at the clamped size across.
        Some((px * clip.w / self.focal_px, px))
    }

    /// The size in pixels of something `size_m` across at `pos`, clamped to the limits and to `cap`; `None`
    /// when it is behind the camera or entirely off the screen.
    fn size_for(&self, pos: [f32; 3], size_m: f32, cap: f32) -> Option<(f32, [f32; 2])> {
        let clip = self.view_proj * Vec3::from(pos).extend(1.0);
        if clip.w <= 0.01 {
            return None;
        }
        let px = size_px(size_m, clip.w, self.focal_px, self.limits)
            .min(cap)
            .max(self.limits.min_px);
        let x = (clip.x / clip.w * 0.5 + 0.5) * self.viewport[0];
        let y = (0.5 - clip.y / clip.w * 0.5) * self.viewport[1];
        let margin = px;
        if x < -margin
            || y < -margin
            || x > self.viewport[0] + margin
            || y > self.viewport[1] + margin
        {
            return None;
        }
        Some((px, [x, y]))
    }
}

/// The dots of one projectile's tracer, head first, written into `out` (appended). `head` is the projectile's
/// world position and `dir` the unit direction it flies in. The dots taper in size and alpha behind the head.
/// Returns how many were written; dots beyond `budget` (the room left in the dot budget) are not.
pub fn tracer_dots(
    tracer: &Tracer,
    head: [f32; 3],
    dir: [f32; 3],
    view: &EmitView<'_>,
    budget: usize,
    out: &mut Vec<EffectInstance>,
) -> usize {
    let mut written = 0;
    for i in 0..tracer.dots as usize {
        if written >= budget {
            break;
        }
        let back = i as f32 * tracer.spacing_m;
        let pos = [
            head[0] - dir[0] * back,
            head[1] - dir[1] * back,
            head[2] - dir[2] * back,
        ];
        let taper = 1.0 - view.limits.tracer_taper * i as f32 / tracer.dots as f32;
        let alpha = tracer.alpha * taper * view.model_weight;
        if alpha <= 0.0 {
            break;
        }
        if let Some((px, _)) = view.size_for(pos, tracer.size_m * taper, view.limits.max_px) {
            out.push(instance(
                pos,
                px,
                [tracer.colour.0, tracer.colour.1, tracer.colour.2],
                alpha,
                true,
            ));
            written += 1;
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_data::effects::Effects;

    fn limits() -> Limits {
        Effects::embedded().limits
    }

    fn glow() -> BurstDef {
        BurstDef {
            life_s: 1.0,
            size_m: 1.0,
            growth_mps: 0.0,
            colour: (255, 255, 255),
            alpha: 1.0,
            glow: true,
            rise_mps: 0.0,
            spread_mps: 0.0,
            shape: LifeShape::default(),
        }
    }

    fn smoke() -> BurstDef {
        BurstDef {
            glow: false,
            alpha: 0.5,
            ..glow()
        }
    }

    /// The ground dust's limits with a disc cap of `max_px` and a fill budget that does not bind.
    fn ground(max_px: f32) -> GroundDustLimits {
        GroundDustLimits {
            max_px,
            max_fill_screens: 16.0,
        }
    }

    fn burst(count: u32, def: BurstDef) -> Burst {
        Burst {
            position: [0.0, 0.0, 10.0],
            radius_m: 0.0,
            count,
            def,
            flash: false,
        }
    }

    /// A camera at the origin looking down +z: a point at z = 10 is at depth 10.
    fn view(limits: &Limits, model_weight: f32) -> EmitView<'_> {
        let proj = glam::camera::rh::proj::directx::perspective(0.8, 16.0 / 9.0, 0.1, 1000.0)
            * glam::camera::rh::view::look_at_mat4(Vec3::ZERO, Vec3::Z, Vec3::Y);
        let focal = 0.5 * 540.0 / (0.4_f32).tan();
        EmitView {
            view_proj: proj,
            focal_px: focal,
            viewport: [960.0, 540.0],
            model_weight,
            icon_px: 18.0,
            limits,
        }
    }

    #[test]
    fn the_pool_keeps_its_budget_and_pushes_the_oldest_out() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        let cap = l.max_particles;
        assert_eq!(cap, 4096);
        // 4096 are made, none dropped.
        for _ in 0..cap {
            pool.spawn(&burst(1, glow()));
        }
        assert_eq!(pool.len(), 4096);
        assert_eq!(pool.stats().dropped, 0);
        // The 4097th pushes the oldest out.
        pool.spawn(&Burst {
            position: [7.0, 0.0, 7.0],
            ..burst(1, glow())
        });
        assert_eq!(pool.len(), 4096, "the count stays at the budget");
        assert_eq!(pool.stats().dropped, 1);
        assert_eq!(pool.stats().peak, 4096);
        assert_eq!(
            pool.particles.back().unwrap().pos[0],
            7.0,
            "the new one is in"
        );
        assert_eq!(pool.particles.front().unwrap().pos[0], 0.0);
        // Many more: still the budget, and one drop each.
        for _ in 0..100 {
            pool.spawn(&burst(1, glow()));
        }
        assert_eq!((pool.len(), pool.stats().dropped), (4096, 101));
    }

    /// The oldest goes: after one more than the budget, the first burst's marker is the first to leave.
    #[test]
    fn the_oldest_particle_is_the_one_that_goes() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        for i in 0..l.max_particles {
            pool.spawn(&Burst {
                position: [i as f32, 0.0, 0.0],
                ..burst(1, glow())
            });
        }
        pool.spawn(&Burst {
            position: [-1.0, 0.0, 0.0],
            ..burst(1, glow())
        });
        assert_eq!(
            pool.particles.front().unwrap().pos[0],
            1.0,
            "particle 0 went"
        );
    }

    /// The ground dust (WP11.11p) shares the budget, and in a full pool the oldest dust goes before anything
    /// else does: 100 discs of dust, the pool filled up with light, then 100 more particles push the 100 discs
    /// out, oldest first, and no light; only then does the oldest light go.
    #[test]
    fn ground_dust_shares_the_budget_and_is_the_first_to_go() {
        let l = limits();
        let cap = l.max_particles as usize;
        let mut pool = ParticlePool::new(&l);
        for i in 0..100 {
            pool.spawn_ground(
                &Burst {
                    position: [i as f32, 0.0, 10.0],
                    ..burst(1, smoke())
                },
                [0.0; 3],
            );
        }
        assert_eq!((pool.len(), pool.ground_len()), (100, 100));
        for i in 0..cap - 100 {
            pool.spawn(&Burst {
                position: [1000.0 + i as f32, 0.0, 10.0],
                ..burst(1, glow())
            });
        }
        assert_eq!((pool.len(), pool.stats().dropped), (cap, 0));
        assert_eq!(
            pool.stats().alive as usize,
            cap,
            "the dust counts in the budget"
        );
        // One more: the oldest dust goes, the light stays.
        pool.spawn(&burst(1, glow()));
        assert_eq!((pool.len(), pool.ground_len()), (cap, 99));
        assert_eq!(
            pool.ground_positions().next().unwrap()[0],
            1.0,
            "disc 0 went"
        );
        assert_eq!(pool.positions().next().unwrap()[0], 1000.0, "no light went");
        for _ in 0..99 {
            pool.spawn(&burst(1, glow()));
        }
        assert_eq!((pool.len(), pool.ground_len()), (cap, 0));
        assert_eq!(pool.positions().next().unwrap()[0], 1000.0);
        assert_eq!(pool.stats().dropped, 100);
        // No dust left: now the oldest of the rest goes.
        pool.spawn(&burst(1, glow()));
        assert_eq!(pool.positions().next().unwrap()[0], 1001.0);
        // Dust into a full pool takes the place of the oldest of the rest (there is no dust to drop).
        pool.spawn_ground(&burst(1, smoke()), [0.0; 3]);
        assert_eq!((pool.len(), pool.ground_len()), (cap, 1));
    }

    /// Dust holding its 40 % share does not keep smoke out (WP11.11p fix round): smoke is refused by the count
    /// of the particles that are not dust, and a smoke particle that would take the pool past the smoke limit
    /// pushes the oldest dust out. So smoke gets its full 75 %, the dust goes oldest first, and the glow still
    /// has the last 25 %.
    #[test]
    fn smoke_keeps_its_room_when_dust_is_in_the_pool() {
        let l = limits();
        let cap = l.max_particles as usize;
        let smoke_limit = cap * l.smoke_refuse_percent as usize / 100;
        let dust = cap * 40 / 100;
        let mut pool = ParticlePool::new(&l);
        for i in 0..dust {
            pool.spawn_ground(
                &Burst {
                    position: [i as f32, 0.0, 10.0],
                    ..burst(1, smoke())
                },
                [0.0; 3],
            );
        }
        assert_eq!(pool.ground_len(), dust);
        let mut made = 0;
        for i in 0..smoke_limit {
            made += pool.spawn(&Burst {
                position: [10_000.0 + i as f32, 0.0, 10.0],
                ..burst(1, smoke())
            });
            if pool.len() == smoke_limit && pool.ground_len() > 0 {
                // From here on each smoke particle takes the place of the oldest dust.
                let gone = dust - pool.ground_len();
                assert_eq!(
                    pool.ground_positions().next().unwrap()[0],
                    gone as f32,
                    "the oldest dust went first"
                );
            }
        }
        assert_eq!(made as usize, smoke_limit, "no smoke refused");
        assert_eq!(pool.stats().smoke_refused, 0);
        assert_eq!((pool.len(), pool.ground_len()), (smoke_limit, 0));
        // The glow still has its quarter: nothing is dropped until the pool is full.
        let dropped = pool.stats().dropped;
        for _ in 0..cap - smoke_limit {
            pool.spawn(&burst(1, glow()));
        }
        assert_eq!(pool.len(), cap);
        assert_eq!(
            pool.stats().dropped,
            dropped,
            "the glow took no smoke's place"
        );
        // Past its limit smoke is refused as before.
        assert_eq!(pool.spawn(&burst(1, smoke())), 0);
        // Dust at its 40 % and glow at 40 %: the pool is past the smoke limit, but the smoke is not; smoke is made
        // and takes the place of the oldest dust.
        let mut pool = ParticlePool::new(&l);
        for _ in 0..dust {
            pool.spawn_ground(&burst(1, smoke()), [0.0; 3]);
        }
        for _ in 0..dust {
            pool.spawn(&burst(1, glow()));
        }
        assert!(pool.len() > smoke_limit);
        assert_eq!(pool.spawn(&burst(1, smoke())), 1, "smoke beside dust");
        assert_eq!(pool.stats().smoke_refused, 0);
        assert_eq!((pool.len(), pool.ground_len()), (2 * dust, dust - 1));
    }

    /// The discs of a frame cover at most `max_fill_screens` screens together (WP11.11p fix round, the dust's
    /// bound on its GPU cost): the newest are kept, the oldest go, and the list stays oldest first.
    #[test]
    fn the_ground_dust_keeps_to_its_fill_budget_and_drops_the_oldest() {
        let l = limits();
        let v = view(&l, 1.0);
        let mut pool = ParticlePool::new(&l);
        // 40 discs of 2 m at depth 10, 0.25 m apart along x: each about 120 px across.
        for i in 0..40 {
            pool.spawn_ground(
                &Burst {
                    position: [-5.0 + 0.25 * i as f32, 0.0, 10.0],
                    ..burst(
                        1,
                        BurstDef {
                            size_m: 2.0,
                            ..smoke()
                        },
                    )
                },
                [0.0; 3],
            );
        }
        pool.update(0.25);
        let mut all = Vec::new();
        assert_eq!(pool.emit_ground(&v, ground(320.0), [1.0; 3], &mut all), 40);
        let px = 2.0 * v.focal_px / 10.0;
        let screens = 40.0 * std::f32::consts::FRAC_PI_4 * px * px / (960.0 * 540.0);
        assert!(screens > 0.5, "the unbounded discs fill {screens} screens");
        let budget = GroundDustLimits {
            max_px: 320.0,
            max_fill_screens: 0.25,
        };
        let mut kept = Vec::new();
        let n = pool.emit_ground(&v, budget, [1.0; 3], &mut kept);
        let expect = (0.25 * 960.0 * 540.0 / (std::f32::consts::FRAC_PI_4 * px * px)) as usize;
        assert!(
            n > 0 && n.abs_diff(expect) <= 1,
            "{n} discs kept, {expect} fit"
        );
        // The newest, oldest first: the last `n` of the full list.
        assert_eq!(kept.as_slice(), &all[40 - n..]);
    }

    /// The ground dust is in neither of the other draws, its discs carry the smoke's alpha curve and a blend
    /// alpha above 0, the light multiplies the colour, the push is added to the velocity, and a disc is at most
    /// the cap it is given across (not `limits.max_px`).
    #[test]
    fn ground_dust_is_emitted_only_by_its_own_draw() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        let def = BurstDef {
            size_m: 4.0,
            colour: (188, 188, 188),
            ..smoke()
        };
        pool.spawn_ground(&burst(1, def), [2.0, 0.0, 0.0]);
        pool.update(0.5);
        assert_eq!(pool.ground_positions().next().unwrap(), [1.0, 0.0, 10.0]);
        let v = view(&l, 1.0);
        let (mut out, mut smoke_out) = (Vec::new(), Vec::new());
        assert_eq!(pool.emit(&v, &mut out), 0);
        let look = SmokeLook::embedded();
        assert_eq!(pool.emit_soft(&v, &look, 16, &mut out, &mut smoke_out), 0);
        assert!(out.is_empty());
        let mut discs = Vec::new();
        assert_eq!(pool.emit_ground(&v, ground(500.0), [1.0; 3], &mut discs), 1);
        // Half its life: alpha 0.5 * min(0.5 * fade_in, 1) * 0.5.
        let alpha = 0.5 * (0.5 * l.smoke_fade_in).min(1.0) * 0.5;
        let c = srgb_to_linear(188);
        let d = discs[0];
        assert!((d.color[3] - alpha).abs() < 1e-6 && d.color[3] > 0.0);
        assert!((d.color[0] - c * alpha).abs() < 1e-6);
        // 4 m at depth 10: its true size, past `limits.max_px` on the screen. For the ground dust the instance's
        // size is the diameter in metres (`vs_ground` lays it on the ground).
        let px = 4.0 * v.focal_px / 10.0;
        assert!(px > l.max_px);
        assert!((d.size_px - 4.0).abs() < 1e-4, "{} m", d.size_px);
        pool.emit_ground(&v, ground(100.0), [0.5, 0.25, 1.0], &mut discs);
        assert!(
            (discs[0].size_px - 100.0 * 10.0 / v.focal_px).abs() < 1e-4,
            "the dust's own cap, 100 px at depth 10: {} m",
            discs[0].size_px
        );
        assert!((discs[0].color[0] - c * alpha * 0.5).abs() < 1e-6);
        assert!((discs[0].color[1] - c * alpha * 0.25).abs() < 1e-6);
        assert_eq!(
            discs[0].color[3], d.color[3],
            "the light leaves the alpha alone"
        );
        // The zoom weight fades it; strategic zoom (0) draws none.
        assert_eq!(
            pool.emit_ground(&view(&l, 0.0), ground(100.0), [1.0; 3], &mut discs),
            0
        );
        pool.update(1.0);
        assert_eq!(pool.ground_len(), 0, "past its life it is gone");
    }

    #[test]
    fn smoke_is_refused_above_three_quarters_and_light_is_not() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        let limit = (l.max_particles * 75 / 100) as usize;
        // Fill to exactly the limit with light: smoke is still taken (at the limit, not above it).
        for _ in 0..limit {
            pool.spawn(&burst(1, glow()));
        }
        assert_eq!(pool.len(), 3072);
        assert_eq!(
            pool.spawn(&burst(1, smoke())),
            1,
            "at 75 % smoke is still made"
        );
        assert_eq!(pool.len(), 3073);
        // Above it: refused, counted, and light still goes in.
        assert_eq!(pool.spawn(&burst(5, smoke())), 0);
        assert_eq!(pool.stats().smoke_refused, 5);
        assert_eq!(pool.len(), 3073);
        assert_eq!(pool.spawn(&burst(1, glow())), 1);
        assert_eq!(pool.len(), 3074);
    }

    #[test]
    fn particles_move_grow_and_die() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        let def = BurstDef {
            life_s: 1.0,
            rise_mps: 2.0,
            growth_mps: 3.0,
            ..glow()
        };
        pool.spawn(&burst(1, def));
        let y0 = pool.particles[0].pos[1];
        pool.update(0.5);
        assert_eq!(pool.len(), 1);
        let p = pool.particles[0];
        assert!(
            p.pos[1] > y0 + 0.7 && p.pos[1] < y0 + 1.3,
            "rose about 1 m: {}",
            p.pos[1]
        );
        pool.update(0.6);
        assert!(pool.is_empty(), "past its life it is gone");
    }

    #[test]
    fn the_screen_size_is_clamped_between_min_and_max() {
        let l = limits();
        let focal = 1000.0;
        // 1 m at 10 m: 100 px, inside.
        assert_eq!(size_px(1.0, 10.0, focal, &l), 100.0_f32.min(l.max_px));
        // Tiny and far: the least.
        assert_eq!(size_px(0.1, 1000.0, focal, &l), l.min_px);
        // Huge and near: the most.
        assert_eq!(size_px(50.0, 1.0, focal, &l), l.max_px);
        // In between it is the plain ratio.
        let mid = size_px(1.0, 50.0, focal, &l);
        assert!((mid - 20.0).abs() < 1e-4, "{mid}");
        // A zero depth cannot divide by zero.
        assert!(size_px(1.0, 0.0, focal, &l).is_finite());
        assert_eq!((l.min_px, l.max_px), (2.0, 64.0));
    }

    #[test]
    fn the_zoom_bands_and_the_density() {
        let l = limits();
        assert_eq!(ZoomBand::of(1.0, 200.0, &l), ZoomBand::Close);
        assert_eq!(ZoomBand::of(1.0, 59.0, &l), ZoomBand::Middle);
        assert_eq!(ZoomBand::of(1.0, 60.0, &l), ZoomBand::Close);
        assert_eq!(
            ZoomBand::of(0.4, 200.0, &l),
            ZoomBand::Middle,
            "in the cross-fade"
        );
        assert_eq!(ZoomBand::of(0.0, 5.0, &l), ZoomBand::Strategic);
        assert_eq!(ZoomBand::Close.count(8, &l), 8);
        assert_eq!(ZoomBand::Middle.count(8, &l), 4, "half");
        assert_eq!(ZoomBand::Middle.count(5, &l), 3, "rounded up");
        assert_eq!(ZoomBand::Middle.count(1, &l), 1, "never none");
        assert_eq!(ZoomBand::Strategic.count(8, &l), 0);
        // The far end of the zoom is strategic even with the icons capped at 60 %.
        let far = crate::CameraSettings::embedded().zoom.blend(1.0);
        assert!(far.icon() < 1.0);
        assert_eq!(effects_weight(far), 0.0);
        assert_eq!(
            ZoomBand::of(effects_weight(far), 5.0, &l),
            ZoomBand::Strategic
        );
        assert_eq!(effects_weight(crate::icons::Blend::MODELS), 1.0);
    }

    #[test]
    fn effects_fade_with_the_model_weight_and_are_gone_at_icons_only() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        pool.spawn(&burst(1, glow()));
        pool.spawn(&burst(1, smoke()));
        let mut out = Vec::with_capacity(16);
        // Models only: both drawn at full alpha (smoke at its 0.5 once it has come in).
        pool.update(0.2);
        assert_eq!(pool.emit(&view(&l, 1.0), &mut out), 2);
        let glow_a = out[0].color[0]; // white: rgb = alpha
        pool.emit(&view(&l, 0.5), &mut out);
        assert!(
            (out[0].color[0] - glow_a * 0.5).abs() < 1e-5,
            "half the weight, half the alpha"
        );
        // Icons only: nothing is drawn (alpha 0 at the icon weight).
        assert_eq!(pool.emit(&view(&l, 0.0), &mut out), 0);
    }

    #[test]
    fn a_glowing_particle_has_blend_alpha_zero_and_smoke_keeps_its_alpha() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        pool.spawn(&burst(1, glow()));
        pool.spawn(&burst(1, smoke()));
        pool.update(0.2);
        let mut out = Vec::new();
        pool.emit(&view(&l, 1.0), &mut out);
        assert_eq!(out[0].color[3], 0.0, "additive");
        assert!(out[1].color[3] > 0.0, "normal alpha");
        // Premultiplied: the colour is smaller than or equal to the alpha for white smoke.
        assert!((out[1].color[0] - out[1].color[3]).abs() < 1e-5);
    }

    #[test]
    fn a_death_flash_survives_at_strategic_zoom_clamped_to_the_icon() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        pool.spawn(&Burst {
            flash: true,
            def: BurstDef {
                size_m: 6.0,
                ..glow()
            },
            ..burst(1, glow())
        });
        pool.spawn(&burst(1, glow()));
        let mut out = Vec::new();
        // Strategic: the ordinary particle is gone, the flash is not.
        let n = pool.emit(&view(&l, 0.0), &mut out);
        assert_eq!(n, 1, "only the flash");
        // Its peak alpha: white glow, rgb = alpha * linear(1.0).
        assert!(
            out[0].color[0] >= 0.5,
            "alpha at least 0.5: {}",
            out[0].color[0]
        );
        assert!((out[0].color[0] - l.strategic_flash_alpha).abs() < 1e-5);
        assert!(
            out[0].size_px <= 18.0,
            "no bigger than an icon: {}",
            out[0].size_px
        );
        // A few frames later it has faded, and is gone at the end of its life.
        pool.update(0.9);
        let n = pool.emit(&view(&l, 0.0), &mut out);
        assert_eq!(n, 1);
        assert!(out[0].color[0] < l.strategic_flash_alpha);
        pool.update(0.2);
        assert_eq!(pool.emit(&view(&l, 0.0), &mut out), 0);
    }

    /// Far away a flash is at least `strategic_flash_min_px` (zoom fix round 2), an ordinary particle
    /// is not lifted.
    #[test]
    fn a_far_death_flash_keeps_its_least_size() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        let far = |flash: bool| Burst {
            position: [0.0, 0.0, 900.0],
            flash,
            def: BurstDef {
                size_m: 0.5,
                ..glow()
            },
            ..burst(1, glow())
        };
        pool.spawn(&far(true));
        let mut out = Vec::new();
        assert_eq!(pool.emit(&view(&l, 0.0), &mut out), 1);
        assert_eq!(out[0].size_px, l.strategic_flash_min_px);
        let mut plain = ParticlePool::new(&l);
        plain.spawn(&far(false));
        assert_eq!(plain.emit(&view(&l, 1.0), &mut out), 1);
        assert_eq!(out[0].size_px, l.min_px);
    }

    #[test]
    fn a_particle_behind_the_camera_or_off_screen_is_not_emitted() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        pool.spawn(&Burst {
            position: [0.0, 0.0, -5.0],
            ..burst(1, glow())
        });
        pool.spawn(&Burst {
            position: [500.0, 0.0, 10.0],
            ..burst(1, glow())
        });
        let mut out = Vec::new();
        assert_eq!(pool.emit(&view(&l, 1.0), &mut out), 0);
    }

    #[test]
    fn emitting_does_not_grow_the_vector() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        for _ in 0..l.max_particles {
            pool.spawn(&burst(1, glow()));
        }
        let mut out: Vec<EffectInstance> =
            Vec::with_capacity((l.max_particles + l.max_tracer_dots) as usize);
        let cap = out.capacity();
        for _ in 0..5 {
            pool.emit(&view(&l, 1.0), &mut out);
        }
        assert_eq!(out.capacity(), cap, "no reallocation");
        assert_eq!(out.len(), 4096);
        assert_eq!(std::mem::size_of::<EffectInstance>(), 32);
        assert_eq!(std::mem::size_of::<Particle>(), 52);
    }

    #[test]
    fn a_tracer_is_a_row_of_tapering_dots_behind_the_head() {
        let e = Effects::embedded();
        let l = &e.limits;
        let v = view(l, 1.0);
        let mut out = Vec::new();
        let n = tracer_dots(
            &e.tracers.straight,
            [0.0, 0.0, 10.0],
            [0.0, 0.0, 1.0],
            &v,
            100,
            &mut out,
        );
        assert_eq!(n, 4);
        assert_eq!(out.len(), 4);
        // Behind the head along -z, spaced 0.9 m, smaller and fainter further back.
        assert!((out[1].position[2] - (10.0 - 0.9)).abs() < 1e-5);
        assert!(out[3].size_px <= out[0].size_px);
        assert!(out[3].color[0] < out[0].color[0]);
        // A budget of two writes two; none, none.
        out.clear();
        assert_eq!(
            tracer_dots(
                &e.tracers.straight,
                [0.0, 0.0, 10.0],
                [0.0, 0.0, 1.0],
                &v,
                2,
                &mut out
            ),
            2
        );
        out.clear();
        assert_eq!(
            tracer_dots(
                &e.tracers.straight,
                [0.0, 0.0, 10.0],
                [0.0, 0.0, 1.0],
                &v,
                0,
                &mut out
            ),
            0
        );
        // Gone at icons only.
        out.clear();
        let strategic = view(l, 0.0);
        assert_eq!(
            tracer_dots(
                &e.tracers.straight,
                [0.0, 0.0, 10.0],
                [0.0, 0.0, 1.0],
                &strategic,
                100,
                &mut out
            ),
            0
        );
    }

    // WP11.11f: the soft smoke takes the smoke-class particles.

    fn soft() -> SmokeLook {
        SmokeLook::embedded()
    }

    #[test]
    fn emit_soft_sends_the_smoke_class_to_the_puffs_and_leaves_the_rest_as_before() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        pool.spawn(&burst(2, glow()));
        pool.spawn(&burst(3, smoke()));
        pool.spawn(&Burst {
            flash: true,
            ..burst(1, glow())
        });
        pool.update(0.2);
        let v = view(&l, 1.0);
        let (mut old, mut all) = (Vec::new(), Vec::new());
        pool.emit(&v, &mut old);
        let (mut rest, mut puffs) = (Vec::new(), Vec::new());
        let n = pool.emit_soft(&v, &soft(), 16, &mut rest, &mut puffs);
        assert_eq!(
            (n, puffs.len(), rest.len()),
            (3, 3, 3),
            "3 puffs, 2 glows and a flash"
        );
        assert_eq!(old.len(), 6);
        // What is not smoke is the same bytes as before, in the same order.
        all.extend(old.iter().filter(|i| i.color[3] == 0.0).copied());
        assert_eq!(all.len(), rest.len());
        assert_eq!(all, rest);
        // Without a soft look, `emit` is what it was and writes no puff.
        let mut again = Vec::new();
        pool.emit(&v, &mut again);
        assert_eq!(again, old);
    }

    #[test]
    fn a_puff_is_the_effects_numbers_times_the_look() {
        let l = limits();
        let look = soft();
        let mut pool = ParticlePool::new(&l);
        let def = BurstDef {
            life_s: 2.0,
            size_m: 1.5,
            growth_mps: 1.0,
            colour: (200, 100, 50),
            alpha: 0.5,
            ..smoke()
        };
        pool.spawn(&burst(1, def));
        pool.update(1.0);
        let (mut rest, mut puffs) = (Vec::new(), Vec::new());
        pool.emit_soft(&view(&l, 0.5), &look, 16, &mut rest, &mut puffs);
        assert!(rest.is_empty());
        let p = puffs[0];
        // Age 1 of 2: diameter (1.5 + 1.0 * 1.0) * size_scale; alpha 0.5 * curve * weight * density_gain,
        // the curve of smoke at t = 0.5 being min(0.5 * smoke_fade_in, 1) * 0.5.
        assert_eq!(p.position_size[3], 2.5 * look.size_scale);
        // (2.5 * 1.6 = 4 m at 10 m is 255 px: under the cap, so it is its own size.)
        let curve = (0.5 * l.smoke_fade_in).min(1.0) * 0.5;
        assert!((p.tint[3] - 0.5 * curve * 0.5 * look.density_gain).abs() < 1e-6);
        let lin = |c: u8| srgb_to_linear(c);
        assert_eq!(&p.tint[..3], &[lin(200), lin(100), lin(50)]);
        assert_eq!(p.anim[0], 7.5, "the frames run over the life");
        assert_eq!(p.anim[2], pool.particles[0].seed());
        assert_eq!(p.anim[1], angle_of(p.anim[2], 1.0, look.motion.spin_rad_s));
        // The seed comes from the serial: the same pool again gives the same puff, another serial another seed.
        let mut other = ParticlePool::new(&l);
        other.spawn(&burst(1, def));
        other.spawn(&burst(1, def));
        assert_eq!(other.particles[0].seed(), pool.particles[0].seed());
        assert_ne!(other.particles[1].seed(), other.particles[0].seed());
    }

    #[test]
    fn a_puff_keeps_its_size_in_metres_and_is_left_out_off_screen_or_behind_the_camera() {
        let l = limits();
        let look = soft();
        let mut pool = ParticlePool::new(&l);
        // 10 m ahead, 3.2 m across (204 px): the flat disc is clamped to 64 px, the puff is not.
        pool.spawn(&burst(
            1,
            BurstDef {
                size_m: 2.0,
                ..smoke()
            },
        ));
        // Behind the camera, and far to the side.
        pool.spawn(&Burst {
            position: [0.0, 0.0, -10.0],
            ..burst(1, smoke())
        });
        pool.spawn(&Burst {
            position: [500.0, 0.0, 10.0],
            ..burst(1, smoke())
        });
        pool.update(0.2);
        let (mut rest, mut puffs) = (Vec::new(), Vec::new());
        pool.emit_soft(&view(&l, 1.0), &look, 16, &mut rest, &mut puffs);
        assert_eq!(puffs.len(), 1);
        assert_eq!(puffs[0].position_size[3], 2.0 * look.size_scale);
        let mut flat = Vec::new();
        pool.emit(&view(&l, 1.0), &mut flat);
        assert!(flat[0].size_px <= l.max_px);
        // At the icons only (weight 0) nothing is smoke.
        pool.emit_soft(&view(&l, 0.0), &look, 16, &mut rest, &mut puffs);
        assert!(puffs.is_empty());
    }

    #[test]
    fn a_puff_that_would_fill_the_screen_is_drawn_no_bigger_than_the_cap() {
        let l = limits();
        let look = soft();
        let v = view(&l, 1.0);
        let mut pool = ParticlePool::new(&l);
        // 10 m ahead, 8 m x 1.6 = 12.8 m across: 817 px at this focal length, over the 320 px cap.
        pool.spawn(&burst(
            1,
            BurstDef {
                size_m: 8.0,
                ..smoke()
            },
        ));
        pool.update(0.2);
        let (mut rest, mut puffs) = (Vec::new(), Vec::new());
        pool.emit_soft(&v, &look, 16, &mut rest, &mut puffs);
        let metres = puffs[0].position_size[3];
        assert!(metres < 12.8, "{metres}");
        let px = metres * v.focal_px / 10.0;
        assert!(
            (px - look.max_px).abs() < 0.5,
            "{px} px against the cap {}",
            look.max_px
        );
        // The cap is the look's number.
        let tight = SmokeLook {
            max_px: 100.0,
            ..look
        };
        pool.emit_soft(&v, &tight, 16, &mut rest, &mut puffs);
        assert!((puffs[0].position_size[3] * v.focal_px / 10.0 - 100.0).abs() < 0.5);
    }

    #[test]
    fn effects_without_curves_keep_the_alpha_and_size_of_before() {
        let e = Effects::embedded();
        let l = &e.limits;
        let look = SmokeLook::embedded();
        let v = view(l, 0.8);
        let ground_limits = GroundDustLimits {
            max_px: 4096.0,
            max_fill_screens: 100.0,
        };
        for (name, def) in &e.effects {
            if name == "dust_trail" {
                continue;
            }
            let bdef = BurstDef {
                spread_mps: 0.0,
                rise_mps: 0.0,
                ..BurstDef::from(def)
            };
            for &t in &[0.03_f32, 0.125, 0.3, 0.5, 0.9] {
                let age = bdef.life_s * t;
                let t_clamped = (age / bdef.life_s).clamp(0.0, 1.0);
                let old_curve = if bdef.glow {
                    1.0 - t_clamped
                } else {
                    (t_clamped * l.smoke_fade_in).min(1.0) * (1.0 - t_clamped)
                };
                let old_alpha = bdef.alpha * old_curve * v.model_weight;
                let old_size = bdef.size_m + bdef.growth_mps * age;

                // emit
                let mut pool = ParticlePool::new(l);
                pool.spawn(&burst(1, bdef));
                pool.update(age);
                let mut out = Vec::new();
                pool.emit(&v, &mut out);
                if old_alpha > 0.0 {
                    let c = [bdef.colour.0, bdef.colour.1, bdef.colour.2].map(srgb_to_linear);
                    let want_color = [
                        c[0] * old_alpha,
                        c[1] * old_alpha,
                        c[2] * old_alpha,
                        if bdef.glow { 0.0 } else { old_alpha },
                    ];
                    assert_eq!(out[0].color, want_color, "{name} emit color at t={t}");
                    let want_px = v.size_for([0.0, 0.0, 10.0], old_size, l.max_px).unwrap().0;
                    assert_eq!(out[0].size_px, want_px, "{name} emit size at t={t}");
                }

                // emit_soft (smoke class only)
                if !bdef.glow {
                    let mut puffs = Vec::new();
                    pool.emit_soft(&v, &look, 16, &mut out, &mut puffs);
                    if old_alpha > 0.0 {
                        assert_eq!(
                            puffs[0].tint[3],
                            old_alpha * look.density_gain,
                            "{name} emit_soft alpha at t={t}"
                        );
                        let want_d = v
                            .puff_size([0.0, 0.0, 10.0], old_size * look.size_scale, look.max_px)
                            .unwrap();
                        assert_eq!(
                            puffs[0].position_size[3], want_d,
                            "{name} emit_soft size at t={t}"
                        );
                    }
                }

                // emit_ground
                let mut gpool = ParticlePool::new(l);
                gpool.spawn_ground(&burst(1, bdef), [0.0; 3]);
                gpool.update(age);
                let mut gout = Vec::new();
                gpool.emit_ground(&v, ground_limits, [1.0; 3], &mut gout);
                let old_g_alpha = bdef.alpha
                    * (t_clamped * l.smoke_fade_in).min(1.0)
                    * (1.0 - t_clamped)
                    * v.model_weight;
                if old_g_alpha > 0.0 {
                    assert_eq!(
                        gout[0].color[3], old_g_alpha,
                        "{name} emit_ground alpha at t={t}"
                    );
                    let want_m = v
                        .ground_metres([0.0, 0.0, 10.0], old_size, ground_limits.max_px)
                        .unwrap()
                        .0;
                    assert_eq!(gout[0].size_px, want_m, "{name} emit_ground size at t={t}");
                }
            }
        }
    }

    #[test]
    fn an_alpha_curve_replaces_the_tent() {
        let l = limits();
        let look = SmokeLook::embedded();
        let v = view(&l, 1.0);
        let curve = Curve::new(&[(0.0, 0.0), (0.08, 1.0), (0.6, 1.0), (1.0, 0.0)]).unwrap();
        let def = BurstDef {
            life_s: 1.0,
            alpha: 0.6,
            shape: LifeShape {
                alpha: Some(curve),
                size: None,
            },
            ..smoke()
        };
        let ground_limits = GroundDustLimits {
            max_px: 4096.0,
            max_fill_screens: 100.0,
        };
        for (t, factor) in [(0.04_f32, 0.5_f32), (0.3, 1.0), (0.8, 0.5)] {
            let mut pool = ParticlePool::new(&l);
            pool.spawn_ground(&burst(1, def), [0.0; 3]);
            pool.update(t);
            let mut gout = Vec::new();
            pool.emit_ground(&v, ground_limits, [1.0; 3], &mut gout);
            assert!(
                (gout[0].color[3] - def.alpha * factor).abs() < 1e-5,
                "ground t={t}: got {}",
                gout[0].color[3]
            );

            let mut spool = ParticlePool::new(&l);
            spool.spawn(&burst(1, def));
            spool.update(t);
            let (mut out, mut puffs) = (Vec::new(), Vec::new());
            spool.emit_soft(&v, &look, 16, &mut out, &mut puffs);
            assert!(
                (puffs[0].tint[3] - def.alpha * factor * look.density_gain).abs() < 1e-5,
                "soft t={t}: got {}",
                puffs[0].tint[3]
            );
        }
    }

    #[test]
    fn a_size_curve_scales_the_size() {
        let l = limits();
        let look = SmokeLook::embedded();
        let v = view(&l, 1.0);
        let size_curve = Curve::new(&[(0.0, 1.0), (1.0, 2.0)]).unwrap();
        let base_def = BurstDef {
            life_s: 1.0,
            size_m: 1.0,
            growth_mps: 2.0,
            ..smoke()
        };
        let curved_def = BurstDef {
            shape: LifeShape {
                alpha: None,
                size: Some(size_curve),
            },
            ..base_def
        };
        let mut p_base = ParticlePool::new(&l);
        p_base.spawn(&burst(1, base_def));
        p_base.update(0.5);
        let mut p_curved = ParticlePool::new(&l);
        p_curved.spawn(&burst(1, curved_def));
        p_curved.update(0.5);
        let (mut out, mut puffs_base, mut puffs_curved) = (Vec::new(), Vec::new(), Vec::new());
        p_base.emit_soft(&v, &look, 16, &mut out, &mut puffs_base);
        p_curved.emit_soft(&v, &look, 16, &mut out, &mut puffs_curved);
        let ratio = puffs_curved[0].position_size[3] / puffs_base[0].position_size[3];
        assert!((ratio - 1.5).abs() < 1e-5, "ratio={ratio}");
    }

    #[test]
    fn a_flash_ignores_the_curves() {
        let l = limits();
        let v = view(&l, 0.5);
        let base_def = BurstDef {
            life_s: 1.0,
            size_m: 1.0,
            growth_mps: 2.0,
            ..glow()
        };
        let curved_def = BurstDef {
            shape: LifeShape {
                alpha: Some(Curve::new(&[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]).unwrap()),
                size: Some(Curve::new(&[(0.0, 0.5), (1.0, 3.0)]).unwrap()),
            },
            ..base_def
        };
        let mut b1 = burst(1, base_def);
        b1.position = [0.0, 0.0, 100.0];
        b1.flash = true;
        let mut b2 = burst(1, curved_def);
        b2.position = [0.0, 0.0, 100.0];
        b2.flash = true;
        let mut p1 = ParticlePool::new(&l);
        p1.spawn(&b1);
        p1.update(0.25);
        let mut p2 = ParticlePool::new(&l);
        p2.spawn(&b2);
        p2.update(0.25);
        let (mut o1, mut o2) = (Vec::new(), Vec::new());
        p1.emit(&v, &mut o1);
        p2.emit(&v, &mut o2);
        assert_eq!(o1, o2);
    }

    #[test]
    fn equal_shapes_share_one_slot_and_a_full_table_falls_back() {
        let l = limits();
        let mut pool = ParticlePool::new(&l);
        let shape = LifeShape {
            alpha: Some(Curve::new(&[(0.0, 0.0), (0.95, 1.0), (1.0, 0.0)]).unwrap()),
            size: None,
        };
        let def = BurstDef { shape, ..smoke() };
        pool.spawn(&burst(1, def));
        pool.spawn(&burst(1, def));
        assert_eq!(pool.shapes.len(), 1);
        assert_eq!(pool.particles[0].shape, 1);
        assert_eq!(pool.particles[1].shape, 1);

        for i in 1..255 {
            let peak = 0.01 + (i as f32) / 300.0;
            let s = LifeShape {
                alpha: Some(Curve::new(&[(0.0, 0.0), (peak, 1.0), (1.0, 0.0)]).unwrap()),
                size: None,
            };
            let idx = pool.intern_shape(s);
            assert_eq!(idx, (i + 1) as u8);
        }
        assert_eq!(pool.shapes.len(), 255);
        let overflow = LifeShape {
            alpha: Some(Curve::new(&[(0.0, 0.0), (0.99, 1.0), (1.0, 0.0)]).unwrap()),
            size: None,
        };
        assert_eq!(pool.intern_shape(overflow), 0);

        // A 256th distinct curved burst spawned into the full table falls back to shape 0 (tent alpha).
        let overflow_def = BurstDef {
            life_s: 1.0,
            alpha: 0.6,
            shape: overflow,
            ..smoke()
        };
        let mut full_pool = ParticlePool::new(&l);
        for i in 0..255 {
            let peak = 0.01 + (i as f32) / 300.0;
            let s = LifeShape {
                alpha: Some(Curve::new(&[(0.0, 0.0), (peak, 1.0), (1.0, 0.0)]).unwrap()),
                size: None,
            };
            full_pool.intern_shape(s);
        }
        full_pool.spawn(&burst(1, overflow_def));
        assert_eq!(full_pool.particles[0].shape, 0);
        full_pool.update(0.5);
        let (mut out, mut puffs) = (Vec::new(), Vec::new());
        let look = SmokeLook::embedded();
        full_pool.emit_soft(&view(&l, 1.0), &look, 16, &mut out, &mut puffs);
        // Tent alpha at t=0.5 is 0.6 * (1.0 - 0.5) = 0.30, NOT the overflow curve (~0.505).
        let want = overflow_def.alpha * 0.5 * look.density_gain;
        assert!(
            (puffs[0].tint[3] - want).abs() < 1e-5,
            "expected fallback tent alpha {want}, got {}",
            puffs[0].tint[3]
        );
    }
}
