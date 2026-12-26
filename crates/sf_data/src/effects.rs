//! Visual effects (`assets/config/effects.ron`, WP5.6a): which particles a shot, a hit, a death and a
//! projectile in flight make.
//!
//! Presentation data: nothing here reaches the simulation, so numbers are plain `f32`s (the `Decimal` of the
//! unit definitions exists for the sim's fixed point). The file is checked when it is parsed
//! ([`Effects::from_ron`]) and once more against the unit definitions ([`Effects::check_against`]): every
//! effect named exists, every damage type has an entry, every `by_weapon` key is a weapon id, unknown fields are
//! refused, and the numbers are in the ranges below. `docs/rules/effects.md` says what each field does.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;

use crate::curve::Curve;
use crate::units::UnitDefs;

/// The shipped file, compiled in.
pub const EMBEDDED_EFFECTS: &str = include_str!("../../../assets/config/effects.ron");

/// Most particles one burst may make.
pub const MAX_COUNT: u32 = 64;
/// Most instances (pool particles and tracer dots together) one frame may draw: the size of the GPU buffer
/// of `sf_render::Renderer` (a test there keeps the two equal).
pub const MAX_INSTANCES: u32 = 8192;

/// Why an effects file was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectsError(pub String);

impl fmt::Display for EffectsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "effects.ron: {}", self.0)
    }
}

impl std::error::Error for EffectsError {}

fn err<T>(message: impl Into<String>) -> Result<T, EffectsError> {
    Err(EffectsError(message.into()))
}

/// The budgets and the zoom rules.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Size of the particle pool.
    pub max_particles: u32,
    /// Most tracer dots drawn at once (the buffer holds both).
    pub max_tracer_dots: u32,
    /// Smallest size on the screen, physical pixels.
    pub min_px: f32,
    /// Largest size on the screen, physical pixels.
    pub max_px: f32,
    /// Below this apparent size of the reference unit the zoom counts as middle.
    pub middle_below_px: f32,
    /// The share of a burst made at middle zoom.
    pub middle_factor: f32,
    /// Smoke is refused above this share (percent) of the pool.
    pub smoke_refuse_percent: u32,
    /// The alpha a death flash keeps at strategic zoom.
    pub strategic_flash_alpha: f32,
    /// The least size of a death flash on the screen, physical pixels (still at most an icon).
    pub strategic_flash_min_px: f32,
    /// Events older than this many ticks are dropped when the picture takes them.
    pub max_event_age_ticks: u32,
    /// A particle rises at `rise_mps` times a factor spread evenly over `1 ± rise_jitter / 2`.
    pub rise_jitter: f32,
    /// Smoke's alpha comes in over the first `1 / smoke_fade_in` of its life.
    pub smoke_fade_in: f32,
    /// A death flash holds its alpha over this share of its life, then fades out.
    pub flash_hold: f32,
    /// The last tracer dot is `1 - tracer_taper` of the head's size and alpha.
    pub tracer_taper: f32,
}

/// Where a burst starts and how wide it is, without the model.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    /// Height above the ground of a hit, a death and wreck smoke, metres.
    pub hit_height_m: f32,
    /// A death bursts this much higher than a hit, metres (the blast of a body starts above its wreck).
    pub death_lift_m: f32,
    /// Height above the ground a projectile that flies on the ground is drawn at, metres.
    pub projectile_lift_m: f32,
    /// Hit burst radius as a fraction of the size the event carries.
    pub impact_radius_fraction: f32,
    /// Death burst radius as a fraction of the body length.
    pub death_radius_fraction: f32,
    /// Least burst radius of a hit or a death, metres.
    pub min_burst_radius_m: f32,
}

/// Where a flash starts without a muzzle anchor in the model.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Muzzle {
    /// Fraction of the body length out along the mount's facing.
    pub reach_fraction: f32,
    /// Fraction of the body length above the ground.
    pub height_fraction: f32,
    /// Least reach in metres.
    pub min_reach_m: f32,
}

/// One kind of particle burst.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectDef {
    /// Particles in the burst.
    pub count: u32,
    /// How long a particle lives, seconds.
    pub life_s: f32,
    /// Size at birth, metres across.
    pub size_m: f32,
    /// Growth of the size, metres per second.
    pub growth_mps: f32,
    /// sRGB colour.
    pub colour: (u8, u8, u8),
    /// Peak alpha.
    pub alpha: f32,
    /// Additive light (true) or smoke class (false).
    pub glow: bool,
    /// Upward speed, metres per second.
    pub rise_mps: f32,
    /// Sideways speed at birth, up to this, metres per second.
    pub spread_mps: f32,
    /// The audio event name; empty = silent.
    pub sound: String,
    /// Optional factor on `alpha` over normalised life `0..=1` (replaces the tent/fade; ignored by flashes).
    #[serde(default)]
    pub alpha_curve: Option<Curve>,
    /// Optional factor on `size_m + growth_mps * age` over normalised life `0..=1` (ignored by flashes).
    #[serde(default)]
    pub size_curve: Option<Curve>,
}

/// The effects of a damage type.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DamageEffects {
    /// At the muzzle.
    pub fire: Vec<String>,
    /// Where it lands.
    pub impact: Vec<String>,
}

/// A weapon that differs from its damage type; an empty list keeps the damage type's.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaponEffects {
    /// At the muzzle.
    #[serde(default)]
    pub fire: Vec<String>,
    /// Where it lands.
    #[serde(default)]
    pub impact: Vec<String>,
}

/// What a destroyed unit or structure makes.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeathEffects {
    /// A mobile body smaller than this (cells) is infantry.
    pub infantry_below_cells: f32,
    /// A mobile body smaller than this (cells) is a small vehicle.
    pub small_below_cells: f32,
    /// Infantry.
    pub infantry: Vec<String>,
    /// Small vehicles.
    pub small: Vec<String>,
    /// Vehicles.
    pub vehicle: Vec<String>,
    /// Structures.
    pub structure: Vec<String>,
}

/// What a wreck gives off.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WreckSmoke {
    /// The puff.
    pub effect: String,
    /// Puffs per second.
    pub per_second: f32,
    /// The last share of the wreck's life over which it stops.
    pub fade_fraction: f32,
    /// The puffs start in a disc of this fraction of the wreck's length.
    pub radius_fraction: f32,
}

/// What a moving vehicle gives off at its `fx_exhaust` anchor (WP11.8b).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exhaust {
    /// The puff.
    pub effect: String,
    /// The node-name prefix of the anchor the puffs start at. A model without one gives off nothing.
    pub anchor: String,
    /// Puffs per second and exhaust while the unit moves.
    pub per_second: f32,
    /// A unit that covers less than this many metres per second counts as standing.
    pub min_speed_mps: f32,
    /// Puffs start this far above the anchor, metres.
    pub lift_m: f32,
    /// Puffs start in a disc of this radius around the anchor, metres.
    pub radius_m: f32,
    /// At most this many vehicles give off exhaust in one frame; the rest are skipped.
    pub max_sources: u32,
    /// A vehicle outside the screen by more than this share of its width or height is skipped
    /// without an anchor lookup.
    pub cull_margin: f32,
    /// A snapshot that has stood on one tick for longer than this many seconds of frames (a paused
    /// game) gives no exhaust: its vehicles still show the last tick's step.
    pub still_after_s: f32,
}

/// What a pivot turn throws up (WP11.11p): a tracked vehicle that turns on the spot has no speed, so the
/// turn itself makes the dust.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DustTurn {
    /// A unit that turns at least this many facing steps (of 256) in the last tick throws dust, 1 to 64.
    pub min_steps_per_tick: u8,
    /// Puffs per second and source while it does, 0 to 60 (times the ground's amount and the class factor).
    pub per_second: f32,
}

/// What a placeholder of the benchmark's crowd counts as (`sf_game --dust-crowd`, WP11.11p): the crowd's units
/// have no role, so the benchmark gives them a movement class and a length.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DustCrowd {
    /// The movement class whose factor of `dust.classes` they take.
    pub class: String,
    /// The length of the model they count as, metres, 1 to 20.
    pub length_m: f32,
}

/// How much dust one terrain type gives and what it looks like (WP11.11p).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DustGround {
    /// The share of the full rate this ground gives, 0 (none: water) to 2.
    pub amount: f32,
    /// How far the colour of the ground (`terrain_look.ron`) is taken towards `dust.pale`, 0 to 1: dust is the
    /// same earth, paler.
    pub lighten: f32,
    /// How long a puff lives here, seconds, 0.3 to 6.
    pub life_s: f32,
    /// A puff's size at birth, metres across, 0.2 to 4.
    pub size_m: f32,
}

/// Dust behind moving vehicles (WP11.11p, `docs/rules/dust.md`): presentation only, from the render-side view
/// of the snapshot (speed, the ground under the unit, the movement class). Nothing here reaches the
/// simulation. `--dust on|off` and `enabled` switch it; off is the picture without it, bit for bit.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dust {
    /// The file's own switch.
    pub enabled: bool,
    /// The puff (smoke class, alpha at most 0.6), drawn as a flat disc on the ground before the models. Its
    /// colour, size and life are replaced per ground.
    pub effect: String,
    /// Puffs per second and source (two per vehicle) at `full_speed_mps` on ground of amount 1, 0 to 30.
    pub per_second_at_full: f32,
    /// The speed at which the rate is full, metres per second, 1 to 30; it grows linearly up to it.
    pub full_speed_mps: f32,
    /// A unit that covers less than this many metres per second counts as standing, 0.1 to 10.
    pub min_speed_mps: f32,
    /// A puff is pushed this fast opposite to the motion, metres per second, 0 to 5.
    pub kick_mps: f32,
    /// The wind that drifts the puffs, metres per second on x and z, each -3 to 3.
    pub wind_mps: (f32, f32),
    /// A puff starts this far above the ground, metres, 0 to 2.
    pub lift_m: f32,
    /// A puff starts in a disc of this radius around its source, metres, 0 to 2.
    pub radius_m: f32,
    /// A source lies this share of the model's length behind the middle of the unit, 0 to 1.
    pub rear_share: f32,
    /// A source lies this share of the model's length to each side of the middle line, 0 to 1.
    pub gauge_share: f32,
    /// The pivot turn.
    pub turn_burst: DustTurn,
    /// At most this many vehicles throw dust in one frame, 1 to 4096; the rest are skipped.
    pub max_sources: u32,
    /// Dust is not made while the shared particle pool holds more than this share, 1 to 100 percent. Keep it
    /// below `limits.smoke_refuse_percent`: dust is the first thing dropped under load.
    pub pool_percent: u32,
    /// A disc of dust is drawn at most this many pixels across, 16 to 512: the dust's own bound on the pixels
    /// it fills at a close zoom (the other particles keep `limits.max_px`).
    pub max_px: f32,
    /// The discs of one frame cover at most this many screens (summed disc area over the viewport's), 0.1 to
    /// 16: the dust's bound on what it costs the GPU (WP11.11p fix round). The newest discs are kept, the
    /// oldest (the faintest) go first.
    pub max_fill_screens: f32,
    /// A vehicle outside the screen by more than this share of its width or height is skipped, 0 to 2.
    pub cull_margin: f32,
    /// A snapshot that has stood on one tick for longer than this many seconds of frames (a paused game)
    /// gives no dust, 0.05 to 5.
    pub still_after_s: f32,
    /// The factor of each movement class that throws dust (`unit_classes.ron` names), 0 to 2. A class not
    /// listed (foot, water) throws none.
    pub classes: BTreeMap<String, f32>,
    /// The benchmark's crowd (`--dust-crowd`); the game itself never reads it.
    pub bench_crowd: DustCrowd,
    /// The colour dust is paled towards, sRGB.
    pub pale: (u8, u8, u8),
    /// By terrain type name (`terrain_types.ron`): every type has an entry.
    pub by_terrain: BTreeMap<String, DustGround>,
}

/// How one kind of projectile is drawn.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tracer {
    /// Glowing dots behind the head.
    pub dots: u32,
    /// Distance between dots, metres.
    pub spacing_m: f32,
    /// Size of the head, metres across (the dots taper).
    pub size_m: f32,
    /// sRGB colour.
    pub colour: (u8, u8, u8),
    /// Peak alpha.
    pub alpha: f32,
    /// Puffs left behind.
    pub trail: Vec<String>,
    /// Puffs per second.
    pub trail_per_s: f32,
}

/// The four tracers.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tracers {
    /// A straight flight.
    pub straight: Tracer,
    /// An arc.
    pub arc: Tracer,
    /// A guided flight.
    pub guided: Tracer,
    /// A falling shell.
    pub falling: Tracer,
}

/// The file as written.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effects {
    /// Budgets and zoom rules.
    pub limits: Limits,
    /// The muzzle fallback.
    pub muzzle: Muzzle,
    /// Where hits, deaths and projectiles are drawn.
    pub placement: Placement,
    /// The named bursts.
    pub effects: BTreeMap<String, EffectDef>,
    /// By damage type name.
    pub by_damage_type: BTreeMap<String, DamageEffects>,
    /// By weapon id.
    #[serde(default)]
    pub by_weapon: BTreeMap<String, WeaponEffects>,
    /// Where nothing was hit.
    pub miss: Vec<String>,
    /// Deaths.
    pub death: DeathEffects,
    /// Wrecks.
    pub wreck_smoke: WreckSmoke,
    /// Exhaust of moving vehicles (WP11.8b).
    pub exhaust: Exhaust,
    /// Dust behind moving vehicles (WP11.11p).
    pub dust: Dust,
    /// Projectiles in flight.
    pub tracers: Tracers,
}

/// Whether `name` is a dotted event name: two or more parts of `[a-z0-9_]`, separated by dots.
pub fn is_event_name(name: &str) -> bool {
    let mut parts = 0;
    for part in name.split('.') {
        parts += 1;
        if part.is_empty()
            || !part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return false;
        }
    }
    parts >= 2
}

fn in_range(what: &str, v: f32, lo: f32, hi: f32) -> Result<(), EffectsError> {
    if v.is_finite() && v >= lo && v <= hi {
        Ok(())
    } else {
        err(format!("{what} is {v}, must be between {lo} and {hi}"))
    }
}

impl Effects {
    /// The shipped file.
    ///
    /// # Panics
    ///
    /// If the compiled-in file is invalid, which a test rules out.
    pub fn embedded() -> Effects {
        Effects::from_ron(EMBEDDED_EFFECTS)
            .unwrap_or_else(|e| panic!("the embedded effects.ron is valid: {e}"))
    }

    /// Parses and checks the text of an `effects.ron` (everything that does not need the unit definitions).
    pub fn from_ron(text: &str) -> Result<Effects, EffectsError> {
        let effects: Effects = ron::from_str(text).map_err(|e| EffectsError(e.to_string()))?;
        effects.check()?;
        Ok(effects)
    }

    fn check(&self) -> Result<(), EffectsError> {
        let l = &self.limits;
        if l.max_particles < 1 || l.max_particles.saturating_add(l.max_tracer_dots) > MAX_INSTANCES
        {
            return err(format!(
                "limits.max_particles (at least 1) and limits.max_tracer_dots together must be at most \
                 {MAX_INSTANCES}, the size of the GPU buffer"
            ));
        }
        in_range("limits.min_px", l.min_px, 0.5, 64.0)?;
        in_range("limits.max_px", l.max_px, 1.0, 512.0)?;
        if l.min_px >= l.max_px {
            return err("limits.min_px must be below limits.max_px");
        }
        in_range("limits.middle_below_px", l.middle_below_px, 1.0, 1000.0)?;
        in_range("limits.middle_factor", l.middle_factor, 0.05, 1.0)?;
        if !(1..=100).contains(&l.smoke_refuse_percent) {
            return err("limits.smoke_refuse_percent must be 1 to 100");
        }
        in_range(
            "limits.strategic_flash_alpha",
            l.strategic_flash_alpha,
            0.5,
            1.0,
        )?;
        in_range(
            "limits.strategic_flash_min_px",
            l.strategic_flash_min_px,
            1.0,
            64.0,
        )?;
        if !(1..=1000).contains(&l.max_event_age_ticks) {
            return err("limits.max_event_age_ticks must be 1 to 1000");
        }
        in_range("limits.rise_jitter", l.rise_jitter, 0.0, 2.0)?;
        in_range("limits.smoke_fade_in", l.smoke_fade_in, 1.0, 100.0)?;
        in_range("limits.flash_hold", l.flash_hold, 0.0, 0.95)?;
        in_range("limits.tracer_taper", l.tracer_taper, 0.0, 1.0)?;
        let p = &self.placement;
        in_range("placement.hit_height_m", p.hit_height_m, 0.0, 10.0)?;
        in_range("placement.death_lift_m", p.death_lift_m, 0.0, 10.0)?;
        in_range(
            "placement.projectile_lift_m",
            p.projectile_lift_m,
            0.0,
            10.0,
        )?;
        in_range(
            "placement.impact_radius_fraction",
            p.impact_radius_fraction,
            0.0,
            2.0,
        )?;
        in_range(
            "placement.death_radius_fraction",
            p.death_radius_fraction,
            0.0,
            2.0,
        )?;
        in_range(
            "placement.min_burst_radius_m",
            p.min_burst_radius_m,
            0.0,
            10.0,
        )?;
        let m = &self.muzzle;
        in_range("muzzle.reach_fraction", m.reach_fraction, 0.0, 2.0)?;
        in_range("muzzle.height_fraction", m.height_fraction, 0.0, 2.0)?;
        in_range("muzzle.min_reach_m", m.min_reach_m, 0.0, 10.0)?;

        let mut sounds: BTreeMap<&str, &str> = BTreeMap::new();
        for (name, e) in &self.effects {
            let at = |field: &str| format!("effects.{name}.{field}");
            if !(1..=MAX_COUNT).contains(&e.count) {
                return err(format!(
                    "{} is {}, must be 1 to {MAX_COUNT}",
                    at("count"),
                    e.count
                ));
            }
            in_range(&at("life_s"), e.life_s, 0.01, 10.0)?;
            in_range(&at("size_m"), e.size_m, 0.05, 50.0)?;
            in_range(&at("growth_mps"), e.growth_mps, -50.0, 50.0)?;
            in_range(&at("alpha"), e.alpha, 0.01, 1.0)?;
            in_range(&at("rise_mps"), e.rise_mps, -50.0, 50.0)?;
            in_range(&at("spread_mps"), e.spread_mps, 0.0, 50.0)?;
            if let Some(c) = e.alpha_curve {
                c.check_values(&at("alpha_curve"), 0.0, 1.0)
                    .map_err(EffectsError)?;
                if c.max() != 1.0 {
                    return err(format!(
                        "{} largest value is {}, must be 1.0",
                        at("alpha_curve"),
                        c.max()
                    ));
                }
                if c.keys()[c.keys().len() - 1].1 != 0.0 {
                    return err(format!(
                        "{} last value is {}, must be 0.0",
                        at("alpha_curve"),
                        c.keys()[c.keys().len() - 1].1
                    ));
                }
            }
            if let Some(c) = e.size_curve {
                c.check_values(&at("size_curve"), 0.1, 4.0)
                    .map_err(EffectsError)?;
            }
            if !e.sound.is_empty() {
                if !is_event_name(&e.sound) {
                    return err(format!(
                        "{} is \"{}\", not a dotted lower-case event name",
                        at("sound"),
                        e.sound
                    ));
                }
                if let Some(other) = sounds.insert(&e.sound, name) {
                    return err(format!(
                        "effects \"{other}\" and \"{name}\" share the sound \"{}\"",
                        e.sound
                    ));
                }
            }
        }
        let known = |list: &[String], what: &str, required: bool| -> Result<(), EffectsError> {
            if required && list.is_empty() {
                return err(format!("{what} names no effect"));
            }
            for name in list {
                if !self.effects.contains_key(name) {
                    return err(format!("{what} names the unknown effect \"{name}\""));
                }
            }
            Ok(())
        };
        for (damage, d) in &self.by_damage_type {
            known(&d.fire, &format!("by_damage_type.{damage}.fire"), true)?;
            known(&d.impact, &format!("by_damage_type.{damage}.impact"), true)?;
        }
        for (weapon, w) in &self.by_weapon {
            known(&w.fire, &format!("by_weapon.{weapon}.fire"), false)?;
            known(&w.impact, &format!("by_weapon.{weapon}.impact"), false)?;
            if w.fire.is_empty() && w.impact.is_empty() {
                return err(format!("by_weapon.{weapon} overrides nothing"));
            }
        }
        known(&self.miss, "miss", true)?;
        let d = &self.death;
        in_range(
            "death.infantry_below_cells",
            d.infantry_below_cells,
            0.1,
            10.0,
        )?;
        in_range("death.small_below_cells", d.small_below_cells, 0.1, 10.0)?;
        if d.infantry_below_cells > d.small_below_cells {
            return err("death.infantry_below_cells must not exceed death.small_below_cells");
        }
        known(&d.infantry, "death.infantry", true)?;
        known(&d.small, "death.small", true)?;
        known(&d.vehicle, "death.vehicle", true)?;
        known(&d.structure, "death.structure", true)?;
        known(
            std::slice::from_ref(&self.wreck_smoke.effect),
            "wreck_smoke.effect",
            true,
        )?;
        in_range(
            "wreck_smoke.per_second",
            self.wreck_smoke.per_second,
            0.0,
            60.0,
        )?;
        in_range(
            "wreck_smoke.radius_fraction",
            self.wreck_smoke.radius_fraction,
            0.0,
            2.0,
        )?;
        in_range(
            "wreck_smoke.fade_fraction",
            self.wreck_smoke.fade_fraction,
            0.0,
            1.0,
        )?;
        let x = &self.exhaust;
        known(std::slice::from_ref(&x.effect), "exhaust.effect", true)?;
        if x.anchor.is_empty() {
            return err("exhaust.anchor is empty");
        }
        in_range("exhaust.per_second", x.per_second, 0.0, 60.0)?;
        in_range("exhaust.min_speed_mps", x.min_speed_mps, 0.0, 10.0)?;
        in_range("exhaust.lift_m", x.lift_m, 0.0, 3.0)?;
        in_range("exhaust.radius_m", x.radius_m, 0.0, 2.0)?;
        in_range("exhaust.cull_margin", x.cull_margin, 0.0, 2.0)?;
        in_range("exhaust.still_after_s", x.still_after_s, 0.05, 5.0)?;
        if !(1..=4096).contains(&x.max_sources) {
            return err("exhaust.max_sources must be 1 to 4096");
        }
        self.check_dust()?;
        for (name, t) in self.tracers.all() {
            let at = |field: &str| format!("tracers.{name}.{field}");
            if !(1..=16).contains(&t.dots) {
                return err(format!("{} must be 1 to 16", at("dots")));
            }
            in_range(&at("spacing_m"), t.spacing_m, 0.0, 20.0)?;
            in_range(&at("size_m"), t.size_m, 0.05, 20.0)?;
            in_range(&at("alpha"), t.alpha, 0.01, 1.0)?;
            known(&t.trail, &at("trail"), false)?;
            in_range(&at("trail_per_s"), t.trail_per_s, 0.0, 120.0)?;
            if t.trail.is_empty() != (t.trail_per_s == 0.0) {
                return err(format!(
                    "{} and {} go together",
                    at("trail"),
                    at("trail_per_s")
                ));
            }
        }
        Ok(())
    }

    /// Checks the file against the unit definitions: every damage type has an entry (and every entry is
    /// a damage type), every `by_weapon` key is a weapon id.
    fn check_dust(&self) -> Result<(), EffectsError> {
        let d = &self.dust;
        let Some(e) = self.effects.get(&d.effect) else {
            return err(format!(
                "dust.effect names the unknown effect \"{}\"",
                d.effect
            ));
        };
        if e.glow {
            return err("dust.effect must be smoke class (glow: false)");
        }
        in_range("dust.effect alpha", e.alpha, 0.05, 0.6)?;
        if let Some(c) = e.alpha_curve {
            let mean_alpha = e.alpha * c.mean();
            if mean_alpha > 0.5 {
                return err(format!(
                    "dust.effect mean alpha is {mean_alpha:.4}, must be at most 0.5"
                ));
            }
        }
        in_range("dust.per_second_at_full", d.per_second_at_full, 0.0, 30.0)?;
        in_range("dust.full_speed_mps", d.full_speed_mps, 1.0, 30.0)?;
        in_range("dust.min_speed_mps", d.min_speed_mps, 0.1, 10.0)?;
        if d.min_speed_mps >= d.full_speed_mps {
            return err("dust.min_speed_mps must be below dust.full_speed_mps");
        }
        in_range("dust.kick_mps", d.kick_mps, 0.0, 5.0)?;
        in_range("dust.wind_mps x", d.wind_mps.0, -3.0, 3.0)?;
        in_range("dust.wind_mps z", d.wind_mps.1, -3.0, 3.0)?;
        in_range("dust.lift_m", d.lift_m, 0.0, 2.0)?;
        in_range("dust.radius_m", d.radius_m, 0.0, 2.0)?;
        in_range("dust.rear_share", d.rear_share, 0.0, 1.0)?;
        in_range("dust.gauge_share", d.gauge_share, 0.0, 1.0)?;
        if !(1..=64).contains(&d.turn_burst.min_steps_per_tick) {
            return err("dust.turn_burst.min_steps_per_tick must be 1 to 64");
        }
        in_range(
            "dust.turn_burst.per_second",
            d.turn_burst.per_second,
            0.0,
            60.0,
        )?;
        if !(1..=4096).contains(&d.max_sources) {
            return err("dust.max_sources must be 1 to 4096");
        }
        if !(1..=100).contains(&d.pool_percent) {
            return err("dust.pool_percent must be 1 to 100");
        }
        if d.pool_percent >= self.limits.smoke_refuse_percent {
            return err(
                "dust.pool_percent must be below limits.smoke_refuse_percent: dust goes first",
            );
        }
        in_range("dust.max_px", d.max_px, 16.0, 512.0)?;
        in_range("dust.max_fill_screens", d.max_fill_screens, 0.1, 16.0)?;
        in_range("dust.cull_margin", d.cull_margin, 0.0, 2.0)?;
        in_range("dust.still_after_s", d.still_after_s, 0.05, 5.0)?;
        for (class, f) in &d.classes {
            in_range(&format!("dust.classes.{class}"), *f, 0.0, 2.0)?;
        }
        if !d.classes.contains_key(&d.bench_crowd.class) {
            return err(format!(
                "dust.bench_crowd.class \"{}\" is not in dust.classes",
                d.bench_crowd.class
            ));
        }
        in_range(
            "dust.bench_crowd.length_m",
            d.bench_crowd.length_m,
            1.0,
            20.0,
        )?;
        for (name, g) in &d.by_terrain {
            let at = |field: &str| format!("dust.by_terrain.{name}.{field}");
            in_range(&at("amount"), g.amount, 0.0, 2.0)?;
            in_range(&at("lighten"), g.lighten, 0.0, 1.0)?;
            in_range(&at("life_s"), g.life_s, 0.3, 6.0)?;
            in_range(&at("size_m"), g.size_m, 0.2, 4.0)?;
        }
        Ok(())
    }

    /// The dust table against the terrain types: every type has an entry and every entry is a type
    /// (WP11.11p).
    pub fn check_dust_terrain(
        &self,
        types: &crate::terrain::TerrainTypes,
    ) -> Result<(), EffectsError> {
        for t in types.iter() {
            if !self.dust.by_terrain.contains_key(&t.name) {
                return err(format!(
                    "terrain type \"{}\" has no dust.by_terrain entry",
                    t.name
                ));
            }
        }
        for name in self.dust.by_terrain.keys() {
            if types.id_of(name).is_none() {
                return err(format!(
                    "dust.by_terrain has \"{name}\", not a terrain type"
                ));
            }
        }
        Ok(())
    }

    pub fn check_against(&self, defs: &UnitDefs) -> Result<(), EffectsError> {
        for name in self.dust.classes.keys() {
            if !defs
                .classes()
                .movement_classes
                .iter()
                .any(|c| &c.name == name)
            {
                return err(format!("dust.classes has \"{name}\", not a movement class"));
            }
        }
        for t in &defs.classes().damage_types {
            if !self.by_damage_type.contains_key(&t.name) {
                return err(format!(
                    "damage type \"{}\" has no by_damage_type entry",
                    t.name
                ));
            }
        }
        for name in self.by_damage_type.keys() {
            if defs.classes().damage_kind(name).is_none() {
                return err(format!("by_damage_type has \"{name}\", not a damage type"));
            }
        }
        for id in self.by_weapon.keys() {
            if defs.weapon(id).is_none() {
                return err(format!("by_weapon has \"{id}\", not a weapon id"));
            }
        }
        Ok(())
    }

    /// The fire effects of a weapon: its own if `by_weapon` has any, else its damage type's.
    pub fn fire_of(&self, weapon_id: &str, damage_type: &str) -> &[String] {
        match self.by_weapon.get(weapon_id) {
            Some(w) if !w.fire.is_empty() => &w.fire,
            _ => self
                .by_damage_type
                .get(damage_type)
                .map_or(&[], |d| &d.fire),
        }
    }

    /// The impact effects of a weapon: its own if `by_weapon` has any, else its damage type's.
    pub fn impact_of(&self, weapon_id: &str, damage_type: &str) -> &[String] {
        match self.by_weapon.get(weapon_id) {
            Some(w) if !w.impact.is_empty() => &w.impact,
            _ => self
                .by_damage_type
                .get(damage_type)
                .map_or(&[], |d| &d.impact),
        }
    }
}

impl Dust {
    /// The colour of a puff over ground of sRGB colour `ground` and terrain type `terrain`: the ground's own
    /// colour taken `lighten` of the way towards `pale`. The one place the number is made (the game's tables
    /// and the readability test both call it). `None` for a type with no entry.
    pub fn puff_colour(&self, terrain: &str, ground: [u8; 3]) -> Option<(u8, u8, u8)> {
        let g = self.by_terrain.get(terrain)?;
        let mix = |a: u8, b: u8| {
            (f32::from(a) + (f32::from(b) - f32::from(a)) * g.lighten)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Some((
            mix(ground[0], self.pale.0),
            mix(ground[1], self.pale.1),
            mix(ground[2], self.pale.2),
        ))
    }
}

impl Tracers {
    /// The four tracers by name.
    pub fn all(&self) -> [(&'static str, &Tracer); 4] {
        [
            ("straight", &self.straight),
            ("arc", &self.arc),
            ("guided", &self.guided),
            ("falling", &self.falling),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> Effects {
        Effects::embedded()
    }

    /// The shipped limits, number by number: a change to the file must change this test too.
    #[test]
    fn the_shipped_limits_are_these_numbers() {
        let l = shipped().limits;
        assert_eq!(l.max_particles, 4096);
        assert_eq!(l.max_tracer_dots, 2048);
        assert_eq!(l.min_px, 2.0);
        assert_eq!(l.max_px, 64.0);
        assert_eq!(l.middle_below_px, 60.0);
        assert_eq!(l.middle_factor, 0.5);
        assert_eq!(l.smoke_refuse_percent, 75);
        assert_eq!(l.strategic_flash_alpha, 0.6);
        assert_eq!(l.strategic_flash_min_px, 6.0);
        assert_eq!(l.max_event_age_ticks, 40);
        assert_eq!(
            (l.rise_jitter, l.smoke_fade_in, l.flash_hold, l.tracer_taper),
            (0.4, 8.0, 0.5, 0.6)
        );
        let p = shipped().placement;
        assert_eq!(
            (
                p.hit_height_m,
                p.death_lift_m,
                p.projectile_lift_m,
                p.impact_radius_fraction,
                p.death_radius_fraction,
                p.min_burst_radius_m
            ),
            (0.6, 0.5, 1.0, 0.5, 0.4, 0.3)
        );
        assert_eq!(shipped().wreck_smoke.radius_fraction, 0.25);
        let x = shipped().exhaust;
        assert_eq!(
            (x.effect.as_str(), x.anchor.as_str(), x.per_second),
            ("smoke_exhaust", "fx_exhaust", 6.0)
        );
        assert_eq!(
            (
                x.min_speed_mps,
                x.lift_m,
                x.radius_m,
                x.max_sources,
                x.cull_margin,
                x.still_after_s
            ),
            (0.3, 0.1, 0.1, 128, 0.3, 0.3)
        );
        let m = shipped().muzzle;
        assert_eq!(
            (m.reach_fraction, m.height_fraction, m.min_reach_m),
            (0.5, 0.22, 0.8)
        );
    }

    /// Every effect, every number: `(name, count, life_s, size_m, growth, colour, alpha, glow, rise, spread, sound)`.
    #[test]
    #[allow(clippy::type_complexity)]
    fn every_shipped_effect_is_these_numbers() {
        #[rustfmt::skip]
        let want: &[(&str, u32, f32, f32, f32, (u8, u8, u8), f32, bool, f32, f32, &str)] = &[
            ("blast_cannon",     4,  0.32, 2.0, 7.0,  (255, 170, 80),  1.0,  true,  1.0, 4.0, "impact.cannon"),
            ("blast_demolition", 10, 0.60, 5.0, 10.0, (255, 150, 60),  1.0,  true,  1.0, 8.0, "impact.demolition"),
            ("blast_rocket",     5,  0.40, 2.4, 8.0,  (255, 150, 70),  1.0,  true,  1.0, 4.0, "impact.rocket"),
            ("blast_shell",      8,  0.50, 3.6, 9.0,  (255, 160, 70),  1.0,  true,  1.0, 6.0, "impact.shell"),
            ("damage_fire",      1,  0.80, 2.8, 0.8,  (255, 150, 50),  1.0,  true,  2.0, 0.5, ""),
            ("damage_fire_structure", 1, 0.90, 5.6, 1.6, (255, 150, 50),  1.0,  true,  3.0, 0.8, ""),
            ("damage_smoke",     1,  3.00, 3.2, 1.8,  (40, 38, 36),    0.70, false, 2.6, 0.5, ""),
            ("damage_smoke_structure", 1, 3.50, 6.4, 3.2, (40, 38, 36), 0.70, false, 3.2, 0.8, ""),
            ("dust_puff",        3,  0.80, 1.4, 2.5,  (165, 140, 105), 0.45, false, 0.8, 2.5, "impact.miss"),
            ("dust_trail",      1,  1.80, 0.9, 1.3,  (150, 130, 100), 0.60, false, 0.0,  0.45, ""),
            ("explosion_large",  14, 0.90, 6.0, 10.0, (255, 140, 50),  1.0,  true,  2.0, 9.0, "explosion.large"),
            ("explosion_medium", 9,  0.60, 3.0, 8.0,  (255, 150, 60),  1.0,  true,  1.5, 5.0, "explosion.medium"),
            ("explosion_small",  6,  0.45, 2.2, 7.0,  (255, 160, 70),  1.0,  true,  1.5, 4.0, "explosion.small"),
            ("flash_bullet",     1,  0.08, 0.5, 1.5,  (255, 226, 150), 1.0,  true,  0.0, 0.0, "weapon.fire.bullet"),
            ("flash_cannon",     3,  0.14, 1.8, 6.0,  (255, 200, 110), 1.0,  true,  0.0, 2.0, "weapon.fire.cannon"),
            ("flash_demolition", 1,  0.10, 1.0, 3.0,  (255, 240, 200), 1.0,  true,  0.0, 0.0, "weapon.fire.demolition"),
            ("flash_howitzer",   7,  0.35, 4.0, 10.0, (255, 210, 130), 1.0,  true,  0.0, 5.0, "weapon.fire.howitzer"),
            ("flash_precision",  1,  0.06, 0.7, 2.0,  (255, 250, 220), 1.0,  true,  0.0, 0.0, "weapon.fire.precision"),
            ("flash_rocket",     3,  0.22, 1.4, 5.0,  (255, 170, 90),  1.0,  true,  0.0, 3.0, "weapon.fire.rocket"),
            ("flash_shell",      5,  0.28, 2.8, 8.0,  (255, 190, 100), 1.0,  true,  0.0, 4.0, "weapon.fire.shell"),
            ("pop_infantry",     3,  0.35, 1.0, 3.0,  (255, 200, 120), 1.0,  true,  1.0, 3.0, "unit.destroyed.infantry"),
            ("smoke_blast",      4,  1.20, 2.2, 3.0,  (110, 105, 100), 0.50, false, 2.0, 2.0, ""),
            ("smoke_death",      5,  1.80, 3.0, 3.5,  (80, 78, 75),    0.55, false, 2.5, 3.0, ""),
            ("smoke_exhaust",   1,  0.90, 0.7, 0.9,  (95, 92, 88),    0.30, false, 0.9, 0.3, ""),
            ("smoke_muzzle",     2,  0.70, 1.2, 2.0,  (150, 150, 150), 0.40, false, 1.0, 1.0, ""),
            ("smoke_wreck",     1,  2.00, 2.0, 2.0,  (70, 68, 66),    0.35, false, 2.0, 0.5, ""),
            ("spark_bullet",     2,  0.16, 0.25, 1.0, (255, 220, 150), 0.5,  true,  1.5, 4.0, "impact.bullet"),
            ("spark_precision",  2,  0.18, 0.25, 1.0, (255, 245, 210), 0.5,  true,  1.5, 3.0, "impact.precision"),
            ("trail_smoke",      1,  0.80, 0.6, 1.5,  (190, 190, 190), 0.35, false, 0.3, 0.3, ""),
        ];
        let e = shipped();
        assert_eq!(
            e.effects.len(),
            want.len(),
            "an effect was added or removed"
        );
        for (row, (name, def)) in want.iter().zip(&e.effects) {
            assert_eq!(row.0, name, "the effects are sorted by name");
            let got = (
                def.count,
                def.life_s,
                def.size_m,
                def.growth_mps,
                def.colour,
                def.alpha,
                def.glow,
                def.rise_mps,
                def.spread_mps,
            );
            let exp = (
                row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8, row.9,
            );
            assert_eq!(got, exp, "{name}");
            assert_eq!(def.sound, row.10, "{name} sound");
        }
    }

    /// WP11.11l2: a rifle hit or shot is a brief small spark, not a lamp round the feet of a man. A glow's alpha
    /// scales its colour (`sf_render::effects::instance`), so `size_m * alpha` is the measure of how much light a
    /// spark puts into the picture and the bloom. The small-arms effects stay below these bounds, and well
    /// below the cannon's and the shell's, which keep their strong flash.
    #[test]
    fn small_arms_glow_stays_small() {
        let e = shipped();
        for name in ["spark_bullet", "spark_precision"] {
            let d = &e.effects[name];
            assert!(d.glow, "{name}");
            assert!(d.count <= 2, "{name}: {} discs", d.count);
            assert!(d.size_m <= 0.3, "{name}: {} m", d.size_m);
            assert!(d.alpha <= 0.5, "{name}: alpha {}", d.alpha);
            assert!(d.size_m * d.alpha <= 0.15, "{name}: size times alpha");
            // The largest a disc gets over its life, at most a body's width.
            let peak = d.size_m + d.growth_mps * d.life_s;
            assert!(peak <= 0.45, "{name}: peak {peak} m");
        }
        let flash = &e.effects["flash_bullet"];
        assert!(flash.size_m <= 0.5 && flash.count == 1, "flash_bullet");
        assert!(flash.size_m + flash.growth_mps * flash.life_s <= 0.65);
        // The tank's, the shell's and the blast's stay strong: at least four times the light of a spark
        // (count times size times alpha), at least three times the rifle flash in size.
        let light = |n: &str| {
            let d = &e.effects[n];
            d.count as f32 * d.size_m * d.alpha
        };
        for strong in ["flash_cannon", "flash_shell", "blast_cannon", "blast_shell"] {
            assert!(
                light(strong) >= 4.0 * light("spark_bullet"),
                "{strong} keeps its glow"
            );
        }
        assert!(e.effects["flash_cannon"].size_m >= 3.0 * flash.size_m);
    }

    /// Which effects each damage type, the one weapon override, the miss, the deaths, the wreck smoke and the
    /// tracers use.
    #[test]
    fn the_links_and_the_rest_are_these_numbers() {
        let e = shipped();
        let pairs: Vec<(&str, Vec<&str>, Vec<&str>)> = e
            .by_damage_type
            .iter()
            .map(|(k, d)| {
                (
                    k.as_str(),
                    d.fire.iter().map(String::as_str).collect(),
                    d.impact.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("bullet", vec!["flash_bullet"], vec!["spark_bullet"]),
                (
                    "cannon",
                    vec!["flash_cannon", "smoke_muzzle"],
                    vec!["blast_cannon"]
                ),
                (
                    "charge",
                    vec!["flash_demolition"],
                    vec!["blast_demolition", "smoke_blast"]
                ),
                (
                    "demolition",
                    vec!["flash_demolition"],
                    vec!["blast_demolition", "smoke_blast"]
                ),
                (
                    "precision",
                    vec!["flash_precision"],
                    vec!["spark_precision"]
                ),
                (
                    "rocket",
                    vec!["flash_rocket", "smoke_muzzle"],
                    vec!["blast_rocket", "smoke_blast"]
                ),
                (
                    "shell",
                    vec!["flash_shell", "smoke_muzzle"],
                    vec!["blast_shell", "smoke_blast"]
                ),
            ]
        );
        assert_eq!(e.by_weapon.len(), 1);
        assert_eq!(
            e.by_weapon["howitzer"].fire,
            ["flash_howitzer", "smoke_muzzle"]
        );
        assert!(e.by_weapon["howitzer"].impact.is_empty());
        assert_eq!(e.miss, ["dust_puff"]);
        let d = &e.death;
        assert_eq!((d.infantry_below_cells, d.small_below_cells), (1.0, 1.3));
        assert_eq!(d.infantry, ["pop_infantry"]);
        assert_eq!(d.small, ["explosion_small", "smoke_death"]);
        assert_eq!(d.vehicle, ["explosion_medium", "smoke_death"]);
        assert_eq!(d.structure, ["explosion_large", "smoke_death"]);
        let w = &e.wreck_smoke;
        assert_eq!(
            (w.effect.as_str(), w.per_second, w.fade_fraction),
            ("smoke_wreck", 3.0, 0.2)
        );
        let t: Vec<_> = e
            .tracers
            .all()
            .iter()
            .map(|(n, t)| {
                (
                    *n,
                    t.dots,
                    t.spacing_m,
                    t.size_m,
                    t.colour,
                    t.alpha,
                    t.trail.len(),
                    t.trail_per_s,
                )
            })
            .collect();
        assert_eq!(
            t,
            vec![
                ("straight", 4, 0.9, 0.45, (255, 235, 160), 1.0, 0, 0.0),
                ("arc", 2, 0.7, 0.9, (255, 200, 120), 1.0, 0, 0.0),
                ("guided", 5, 0.8, 0.55, (255, 190, 120), 1.0, 1, 30.0),
                ("falling", 3, 1.2, 0.8, (255, 230, 170), 1.0, 0, 0.0),
            ]
        );
        assert_eq!(e.tracers.guided.trail, ["trail_smoke"]);
    }

    /// Every weapon of the shipped definitions resolves to a fire and an impact effect.
    #[test]
    fn every_shipped_weapon_resolves_to_a_fire_and_an_impact_effect() {
        let defs = UnitDefs::embedded();
        let e = shipped();
        e.check_against(&defs)
            .expect("the shipped file matches the definitions");
        assert!(!defs.weapons().is_empty());
        for w in defs.weapons() {
            let fire = e.fire_of(&w.id, &w.damage_type);
            let impact = e.impact_of(&w.id, &w.damage_type);
            assert!(!fire.is_empty(), "{} has a fire effect", w.id);
            assert!(!impact.is_empty(), "{} has an impact effect", w.id);
        }
        // The one override wins; the others take their damage type's.
        assert_eq!(
            e.fire_of("howitzer", "shell"),
            ["flash_howitzer", "smoke_muzzle"]
        );
        assert_eq!(
            e.impact_of("howitzer", "shell"),
            ["blast_shell", "smoke_blast"]
        );
        assert_eq!(
            e.fire_of("cannon", "cannon"),
            ["flash_cannon", "smoke_muzzle"]
        );
    }

    /// The event names are well formed and no two effects share one.
    #[test]
    fn the_sound_names_are_well_formed_and_unique() {
        let e = shipped();
        let mut seen = std::collections::BTreeSet::new();
        for (name, d) in &e.effects {
            if d.sound.is_empty() {
                continue;
            }
            assert!(is_event_name(&d.sound), "{name}: {}", d.sound);
            assert!(seen.insert(d.sound.clone()), "{name}: {} twice", d.sound);
        }
        for good in ["a.b", "weapon.fire.bullet", "explosion.small", "x_1.y2"] {
            assert!(is_event_name(good), "{good}");
        }
        for bad in ["", "a", "a.", ".a", "a..b", "A.b", "a b.c", "a-b.c"] {
            assert!(!is_event_name(bad), "{bad:?}");
        }
    }

    /// Edits the shipped text in one place and says what the loader answers.
    fn refused(find: &str, replace: &str) -> String {
        assert!(EMBEDDED_EFFECTS.contains(find), "{find} is in the file");
        Effects::from_ron(&EMBEDDED_EFFECTS.replacen(find, replace, 1))
            .expect_err("the loader refuses it")
            .0
    }

    /// The exhaust section (WP11.8b) is checked when the file is read.
    #[test]
    fn the_loader_refuses_a_broken_exhaust_section() {
        assert!(
            refused("effect: \"smoke_exhaust\"", "effect: \"smoke_nope\"")
                .contains("unknown effect \"smoke_nope\"")
        );
        assert!(refused("anchor: \"fx_exhaust\"", "anchor: \"\"").contains("exhaust.anchor"));
        assert!(refused("per_second: 6.0,", "per_second: 600.0,").contains("exhaust.per_second"));
        assert!(
            refused("min_speed_mps: 0.3", "min_speed_mps: -1.0").contains("exhaust.min_speed_mps")
        );
        assert!(refused("lift_m: 0.1", "lift_m: 9.0").contains("exhaust.lift_m"));
        assert!(refused("radius_m: 0.1", "radius_m: 9.0").contains("exhaust.radius_m"));
        assert!(refused("max_sources: 128", "max_sources: 0").contains("exhaust.max_sources"));
        assert!(refused("cull_margin: 0.3", "cull_margin: 5.0").contains("exhaust.cull_margin"));
        assert!(
            refused("still_after_s: 0.3", "still_after_s: 0.0").contains("exhaust.still_after_s")
        );
        assert!(refused("exhaust: (", "exhaust: (extra: 1, ").contains("extra"));
    }

    /// The dust section (WP11.11p) of the shipped file, number by number.
    #[test]
    fn the_shipped_dust_is_these_numbers() {
        let d = shipped().dust;
        assert!(d.enabled);
        assert_eq!(d.effect, "dust_trail");
        let dust_def = &shipped().effects[&d.effect];
        assert_eq!(
            dust_def.alpha_curve.unwrap().keys(),
            &[(0.0, 0.0), (0.08, 1.0), (0.6, 1.0), (1.0, 0.0)]
        );
        assert_eq!(dust_def.size_curve, None);
        assert_eq!(
            (
                d.per_second_at_full,
                d.full_speed_mps,
                d.min_speed_mps,
                d.kick_mps
            ),
            (14.0, 8.0, 0.8, 0.7)
        );
        assert_eq!(d.wind_mps, (0.35, 0.15));
        assert_eq!(
            (d.lift_m, d.radius_m, d.rear_share, d.gauge_share),
            (0.15, 0.25, 0.45, 0.2)
        );
        assert_eq!(
            (d.turn_burst.min_steps_per_tick, d.turn_burst.per_second),
            (3, 14.0)
        );
        assert_eq!(
            (
                d.max_sources,
                d.pool_percent,
                d.cull_margin,
                d.still_after_s
            ),
            (96, 40, 0.3, 0.3)
        );
        assert_eq!(d.max_px, 320.0);
        assert_eq!(d.max_fill_screens, 1.0);
        assert_eq!(
            (d.bench_crowd.class.as_str(), d.bench_crowd.length_m),
            ("tracked", 4.8)
        );
        assert_eq!(d.pale, (218, 204, 176));
        assert_eq!(
            d.classes
                .iter()
                .map(|(k, v)| (k.as_str(), *v))
                .collect::<Vec<_>>(),
            [("hover", 0.4), ("tracked", 1.0), ("wheeled", 0.9)]
        );
        let want = [
            ("bridge", 0.00, 0.00, 1.0, 0.5),
            ("grass", 0.35, 0.55, 1.6, 1.4),
            ("ore", 1.00, 0.60, 2.8, 2.0),
            ("road", 0.70, 0.85, 3.6, 2.2),
            ("rock", 0.00, 0.00, 1.0, 0.5),
            ("water", 0.00, 0.00, 1.0, 0.5),
        ];
        assert_eq!(d.by_terrain.len(), want.len());
        for ((name, g), (n, amount, lighten, life, size)) in d.by_terrain.iter().zip(want) {
            assert_eq!(name, n);
            assert_eq!(
                (g.amount, g.lighten, g.life_s, g.size_m),
                (amount, lighten, life, size),
                "{name}"
            );
        }
        // Less on the road than on loose earth, little on grass, none on water or rock.
        let amount = |name: &str| d.by_terrain[name].amount;
        assert!(amount("road") < amount("ore") && amount("grass") < amount("road"));
        assert_eq!((amount("water"), amount("rock")), (0.0, 0.0));
        // Dust goes first: its share of the pool is below the smoke's.
        assert!(d.pool_percent < shipped().limits.smoke_refuse_percent);
    }

    /// The dust section is checked when the file is read: ranges, names, and a table that covers every terrain
    /// type.
    #[test]
    fn the_loader_refuses_a_broken_dust_section() {
        assert!(
            refused("effect: \"dust_trail\",", "effect: \"smoke_nope\",")
                .contains("unknown effect")
        );
        assert!(
            refused("effect: \"dust_trail\",", "effect: \"flash_bullet\",").contains("smoke class")
        );
        assert!(
            refused("per_second_at_full: 14.0", "per_second_at_full: 60.0")
                .contains("dust.per_second_at_full")
        );
        assert!(refused("min_speed_mps: 0.8", "min_speed_mps: 9.0").contains("dust.min_speed_mps"));
        assert!(refused("kick_mps: 0.7", "kick_mps: 9.0").contains("dust.kick_mps"));
        assert!(
            refused("wind_mps: (0.35, 0.15)", "wind_mps: (9.0, 0.0)").contains("dust.wind_mps")
        );
        assert!(refused("rear_share: 0.45", "rear_share: 1.5").contains("dust.rear_share"));
        assert!(refused("max_sources: 96", "max_sources: 0").contains("dust.max_sources"));
        assert!(refused("pool_percent: 40", "pool_percent: 80").contains("dust.pool_percent"));
        assert!(refused("max_px: 320.0", "max_px: 4.0").contains("dust.max_px"));
        assert!(
            refused("max_fill_screens: 1.0", "max_fill_screens: 0.05")
                .contains("dust.max_fill_screens")
        );
        assert!(
            refused("max_fill_screens: 1.0", "max_fill_screens: 17.0")
                .contains("dust.max_fill_screens")
        );
        assert!(
            refused("\"road\":   (amount: 0.70", "\"road\":   (amount: 3.00")
                .contains("dust.by_terrain.road.amount")
        );
        assert!(
            refused(
                "alpha: 0.60, glow: false, rise_mps: 0.0, ",
                "alpha: 0.80, glow: false, rise_mps: 0.0, "
            )
            .contains("dust.effect alpha"),
            "the puff stays faint"
        );
        assert!(
            refused("class: \"tracked\", length_m", "class: \"foot\", length_m")
                .contains("dust.bench_crowd.class")
        );
        assert!(refused("length_m: 4.8", "length_m: 40.0").contains("dust.bench_crowd.length_m"));
        assert!(refused("dust: (", "dust: (extra: 1, ").contains("extra"));
    }

    /// Every terrain type has a dust entry and every entry is a type; a class must be a movement class.
    #[test]
    fn the_dust_table_covers_the_terrain_types_and_names_movement_classes() {
        let types = crate::terrain::TerrainTypes::embedded();
        shipped().check_dust_terrain(&types).unwrap();
        let mut e = shipped();
        e.dust.by_terrain.remove("rock");
        assert!(
            e.check_dust_terrain(&types)
                .unwrap_err()
                .0
                .contains("\"rock\"")
        );
        let mut e = shipped();
        e.dust
            .by_terrain
            .insert("mud".into(), e.dust.by_terrain["grass"]);
        assert!(
            e.check_dust_terrain(&types)
                .unwrap_err()
                .0
                .contains("\"mud\"")
        );
        let defs = UnitDefs::embedded();
        shipped().check_against(&defs).unwrap();
        let mut e = shipped();
        e.dust.classes.insert("foot_soldier".into(), 1.0);
        assert!(
            e.check_against(&defs)
                .unwrap_err()
                .0
                .contains("foot_soldier")
        );
    }

    /// The colour of a puff: the ground's, taken `lighten` of the way to the pale.
    #[test]
    fn a_puff_is_the_grounds_colour_paled() {
        let d = shipped().dust;
        assert_eq!(d.puff_colour("grass", [81, 84, 27]), Some((156, 150, 109)));
        assert_eq!(d.puff_colour("road", [180, 146, 92]), Some((212, 195, 163)));
        assert_eq!(d.puff_colour("water", [48, 92, 90]), Some((48, 92, 90)));
        assert_eq!(d.puff_colour("mud", [1, 2, 3]), None);
    }

    #[test]
    fn the_loader_refuses_what_it_should() {
        assert!(refused("max_particles: 4096", "max_particles: 0").contains("max_particles"));
        assert!(refused("min_px: 2.0", "min_px: 80.0").contains("min_px"));
        assert!(refused("middle_factor: 0.5", "middle_factor: 0.0").contains("middle_factor"));
        assert!(
            refused("strategic_flash_alpha: 0.6", "strategic_flash_alpha: 0.2")
                .contains("strategic_flash_alpha")
        );
        assert!(
            refused("fire: [\"flash_bullet\"]", "fire: [\"flash_nope\"]")
                .contains("unknown effect \"flash_nope\"")
        );
        assert!(refused("miss: [\"dust_puff\"]", "miss: []").contains("miss"));
        assert!(
            refused("sound: \"impact.bullet\"", "sound: \"Impact Bullet\"").contains("event name")
        );
        assert!(
            refused("sound: \"impact.bullet\"", "sound: \"impact.cannon\"")
                .contains("share the sound")
        );
        assert!(refused("count: 14,", "count: 0,").contains("count"));
        assert!(refused("life_s: 0.08", "life_s: -1.0").contains("life_s"));
        assert!(refused("trail_per_s: 30.0", "trail_per_s: 0.0").contains("go together"));
        assert!(refused("limits: (", "extra: 1, limits: (").contains("extra"));
        assert!(
            refused(
                "size_m: 0.5, growth_mps: 1.5,",
                "size_m: 0.5, growth_mps: 1.5, wobble: 1,"
            )
            .contains("wobble")
        );
        assert!(
            refused("small_below_cells: 1.3", "small_below_cells: 0.5").contains("must not exceed")
        );
    }

    #[test]
    fn a_file_that_does_not_match_the_definitions_is_refused() {
        let defs = UnitDefs::embedded();
        let drop_bullet = EMBEDDED_EFFECTS.replacen(
            "\"bullet\":     (fire: [\"flash_bullet\"],                       impact: [\"spark_bullet\"]),",
            "",
            1,
        );
        let e = Effects::from_ron(&drop_bullet).expect("valid on its own");
        let msg = e.check_against(&defs).expect_err("bullet has no entry").0;
        assert!(msg.contains("\"bullet\""), "{msg}");
        let wrong = EMBEDDED_EFFECTS.replacen("\"howitzer\": (fire", "\"mortar\": (fire", 1);
        let e = Effects::from_ron(&wrong).expect("valid on its own");
        let msg = e.check_against(&defs).expect_err("mortar is no weapon").0;
        assert!(msg.contains("\"mortar\""), "{msg}");
    }

    #[test]
    fn only_the_dust_trail_carries_a_curve() {
        let e = shipped();
        for (name, def) in &e.effects {
            if name == "dust_trail" {
                continue;
            }
            assert_eq!(def.alpha_curve, None, "{name} should have no alpha_curve");
            assert_eq!(def.size_curve, None, "{name} should have no size_curve");
        }
    }

    #[test]
    fn the_shipped_dust_curve_is_these_keys() {
        let e = shipped();
        let def = &e.effects["dust_trail"];
        let c = def.alpha_curve.expect("dust_trail has alpha_curve");
        assert_eq!(c.keys(), &[(0.0, 0.0), (0.08, 1.0), (0.6, 1.0), (1.0, 0.0)]);
        assert_eq!(def.size_curve, None);
        assert!((def.alpha * c.mean() - 0.456).abs() < 1e-3);
    }

    #[test]
    fn the_loader_refuses_a_broken_effect_curve() {
        let bad = |from: &str, to: &str| {
            assert!(EMBEDDED_EFFECTS.contains(from), "{from}");
            Effects::from_ron(&EMBEDDED_EFFECTS.replacen(from, to, 1))
                .expect_err("should be refused")
                .0
        };
        let dust_curve = "alpha_curve: Some([(0.0, 0.0), (0.08, 1.0), (0.6, 1.0), (1.0, 0.0)])";
        assert!(
            bad(
                dust_curve,
                "alpha_curve: Some([(0.0, 0.0), (0.5, 1.2), (1.0, 0.0)])"
            )
            .contains("alpha_curve")
        );
        assert!(
            bad(
                dust_curve,
                "alpha_curve: Some([(0.0, 0.0), (0.5, 0.9), (1.0, 0.0)])"
            )
            .contains("largest value")
        );
        assert!(
            bad(
                dust_curve,
                "alpha_curve: Some([(0.0, 0.0), (0.5, 1.0), (1.0, 0.2)])"
            )
            .contains("last value")
        );
        assert!(
            bad(dust_curve, "size_curve: Some([(0.0, 0.05), (1.0, 1.0)])").contains("size_curve")
        );
        assert!(
            bad(dust_curve, "size_curve: Some([(0.0, 1.0), (1.0, 5.0)])").contains("size_curve")
        );
        assert!(
            bad(dust_curve, "unknown_curve: Some([(0.0, 1.0), (1.0, 0.0)])")
                .contains("unknown_curve")
        );
    }

    #[test]
    fn the_dust_mean_alpha_is_bounded() {
        let dust_curve = "alpha_curve: Some([(0.0, 0.0), (0.08, 1.0), (0.6, 1.0), (1.0, 0.0)])";
        let text = EMBEDDED_EFFECTS.replacen(
            dust_curve,
            "alpha_curve: Some([(0.0, 0.0), (0.02, 1.0), (0.98, 1.0), (1.0, 0.0)])",
            1,
        );
        let msg = Effects::from_ron(&text)
            .expect_err("mean alpha > 0.5 should be refused")
            .0;
        assert!(msg.contains("mean alpha"), "{msg}");
    }
}
