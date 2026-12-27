//! The events of the fight as animated sprites and short lights (WP11.11q1c, `docs/rules/effects.md` section 12).
//!
//! [`SpriteBook`] is `sprites.ron` resolved against the atlas and the weapon definitions, and the sprites that are alive.
//! [`FxPlayer`](super::FxPlayer) gives it the events it would have made puffs and discs of, at the same moment and only
//! those the player may see; once a frame [`SpriteBook::frame`] moves them on, keeps the budgets and writes what
//! `Renderer::set_sprites` and `Renderer::set_fx_lights` take.
//!
//! Every number of a sprite comes from its event ([`event_seed`]), not from the pool's generator, and its place is worked
//! out from its age, so the same fight gives the same picture at any frame rate. Presentation only.

use sf_data::sprite_table::{Light, Piece, SpriteTable, Tint};
use sf_data::units::Projectile;
use sf_render::glam::{Mat4, Vec3, Vec4};
use sf_render::sprite::{
    FxLight, SPRITE_CAPACITY, SpriteEntry, SpriteInstance, Turn, lights_in_budget_into,
};
use sf_render::style::srgb_to_linear;
use sf_sim::ProjectileId;

use super::*;

mod fires;
use fires::Fires;
pub(super) use fires::{Burn, Idle, On};
mod collapse;
use collapse::Clouds;
pub(super) use collapse::Falling;

/// The most lights that are alive before the budget chooses.
const LIVE_LIGHTS: usize = 256;
/// The part of its life at the end over which a flash fades out, and a book, whose last frames are thin already.
const FLASH_TAIL: f32 = 0.6;
const TAIL: f32 = 0.15;
/// Smoke that grows thins out over this part of its life.
const THINS_OVER: f32 = 0.3;
/// A tracer burns this much brighter than the spark of a hit: it is a line of a few pixels.
const TRACER_LIGHT: f32 = 4.0;
/// The part at the start over which a cloud comes up.
const CLOUD_RISE: f32 = 0.08;
/// Powder smoke is blown out within this angle to each side of the barrel, radians.
const BLOWN_WITHIN: f32 = 0.9;
/// A hit on a vehicle or a structure shows its sparks and fire this high: on the hull and not inside it, metres.
const ARMOUR_HIT_M: f32 = 1.8;
/// `nearer_m` brings nothing nearer than this share of the way to the eye.
const MOST_NEARER: f32 = 0.5;
/// Where a man is hit: his chest, metres. The end of a streak.
pub(super) const BODY_HIT_M: f32 = 1.0;

/// The colour the earth of the atlas is drawn in, linear: what a ground of this colour leaves as it is.
const DRAWN_EARTH: [f32; 3] = [0.15, 0.11, 0.07];
/// How far the thrown earth goes from the drawn colour towards the ground's: what a shell throws up under grass is soil with
/// some green in it, not grass.
const TOWARDS_GROUND: f32 = 0.35;
/// The clods of the atlas are drawn this much darker than its earth.
const CLOD_LIGHT: f32 = 2.5;

/// What a sprite is drawn with, for the row of a table and the weather of its cloud.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PieceDef {
    entry: u8,
    count: u32,
    size: f32,
    time_s: f32,
    spread_m: f32,
    tint: Tint,
    spread_mps: f32,
    rise_mps: f32,
    gravity: f32,
    drag: f32,
    drift: f32,
    delay_s: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LightDef {
    radius_m: f32,
    /// Linear, times the strength.
    light: [f32; 3],
    time_s: f32,
}

#[derive(Clone, Debug, Default)]
struct Row {
    pieces: Vec<PieceDef>,
    /// Added when the target is armoured (a hit).
    armour: Vec<PieceDef>,
    light: Option<LightDef>,
    /// `nearer_m` of the table.
    pull_m: f32,
}

#[derive(Clone, Copy, Debug)]
struct StreakDef {
    one_in: u32,
    size: f32,
    time_s: f32,
    length_m: f32,
}

#[derive(Clone, Debug, Default)]
struct WeaponRows {
    fire: Row,
    impact: Row,
    /// Only for an instant weapon.
    streak: Option<StreakDef>,
}

/// One sprite that is alive. Its place follows from `age`.
#[derive(Clone, Copy, Debug)]
struct Live {
    entry: u8,
    start: Vec3,
    vel: Vec3,
    gravity: f32,
    drag: f32,
    drift: f32,
    /// It lies still here once it has fallen this low.
    floor: f32,
    /// A tracer is this long along its way, once it has flown so far; 0 = as long as its picture.
    length_m: f32,
    /// The barrel, for what does not move.
    axis: Vec3,
    /// Below 0 it has not begun (a hit waits for its streak).
    age: f32,
    life: f32,
    scale: f32,
    /// Metres towards the eye.
    pull_m: f32,
    source: Source,
    tint: [f32; 3],
    opacity: f32,
    /// A number of its own, `0..1`: its variant, its turn or its mirror.
    own: f32,
    /// How many times its scale at the start it is at the end of its life.
    grow: f32,
    dead: bool,
}

#[derive(Clone, Copy, Debug)]
struct LiveLight {
    at: Vec3,
    source: Source,
    def: LightDef,
    age: f32,
}

/// Where an event was, metres, and whose it is: what the fog asks about it.
pub(super) type Source = ([f32; 2], u8);

/// A projectile in flight this frame.
#[derive(Clone, Copy, Debug)]
struct Flying {
    head: Vec3,
    way: Vec3,
    own: u64,
    /// How far it has come since it was first seen, metres.
    flown_m: f32,
}

/// Where a projectile was first seen: its tail does not reach behind that.
#[derive(Clone, Copy, Debug)]
struct Launch {
    id: ProjectileId,
    from: Vec3,
    /// It was there this frame.
    still: bool,
}

/// Where and how an event happens.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    /// The muzzle, the hit, the middle of the blast.
    pub at: Vec3,
    /// The height of the ground under it.
    pub ground: f32,
    /// The barrel of a shot.
    pub axis: Option<Vec3>,
    /// What the ground there makes of the colour of earth.
    pub tint: [f32; 3],
    pub seed: u64,
    /// Seconds until it begins.
    pub delay: f32,
    /// Its fireballs are drawn this much nearer to the eye, metres.
    pub pull_m: f32,
    pub source: Source,
}

/// The camera of the frame and what the clouds take from the scene.
pub(super) struct SpriteView {
    pub view_proj: Mat4,
    pub focal_px: f32,
    pub viewport: [f32; 2],
    /// The share the effects have left on the way into the icon band.
    pub weight: f32,
    /// Sun and sky on level ground, linear.
    pub light: [f32; 3],
    /// Metres a second.
    pub wind: [f32; 2],
}

/// `sprites.ron` against the atlas and the weapons, and what is alive of it. See the module documentation.
pub struct SpriteBook {
    /// What flies off a tree that is hit (`tree_fire.ron`).
    splinters: Vec<PieceDef>,
    entries: Vec<SpriteEntry>,
    /// Smallest and largest on the screen, by entry.
    px: Vec<[f32; 2]>,
    /// Entries that are drawn smaller when the fill is over its budget, first to last, with the least share of their side.
    shrink: Vec<(u8, f32)>,
    /// Of `shrink`: the share of the last frame.
    side: Vec<f32>,
    grow_back_per_s: f32,
    /// The seconds the last [`SpriteBook::update`] moved on.
    dt: f32,
    /// Entries in the order they go when that is not enough.
    drop_order: Vec<u8>,
    max_fill_screens: f32,
    max_lights: usize,
    max_light_screens: f32,
    /// Grey, black: linear colour and opacity.
    smokes: [([f32; 3], f32); 3],
    weapons: Vec<WeaponRows>,
    miss: Row,
    /// Infantry, small, vehicle, structure.
    deaths: [Row; 4],
    spark: u8,
    /// The entry, its size and its length.
    projectile: (u8, f32, f32),
    /// What earth is multiplied by, by the terrain type id of the ground it comes from; the last is for a map without types.
    ground: Vec<[f32; 3]>,
    live: Vec<Live>,
    lights: Vec<LiveLight>,
    flying: Vec<Flying>,
    /// By id.
    launches: Vec<Launch>,
    out: Vec<SpriteInstance>,
    /// Of `out`: which one of `live` it is (`u32::MAX` for a projectile), its entry and the pixels it covers.
    of: Vec<(u32, u8, f32)>,
    newest: Vec<FxLight>,
    lit: Vec<FxLight>,
    dropped: u64,
    /// What burns while it stands.
    pub(super) fires: Fires,
    /// What working buildings give off, and from which anchors.
    pub(super) working: sf_data::sprite_table::Working,
    /// The dust of structures that come down.
    clouds: Clouds,
}

/// A number from an event: its tick and its place in the tick, which a replay repeats.
pub(super) fn event_seed(tick: u64, nth: u32) -> u64 {
    mix(tick.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (u64::from(nth) << 32 | 0x5F))
}

/// The own number of a thing from two of its own, which a replay repeats.
pub(super) fn own_seed(a: u64, b: u64) -> u64 {
    mix(mix(a ^ 0xF1AE).wrapping_add(b))
}

fn mix(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// The numbers of one sprite, `0..1`, from the seed of its event.
struct Dice(u64);

impl Dice {
    fn of(seed: u64, piece: usize, nth: u32) -> Dice {
        Dice(mix(seed ^ ((piece as u64) << 40) ^ (u64::from(nth) << 8)))
    }

    fn next(&mut self) -> f32 {
        self.0 = mix(self.0.wrapping_add(0x9E37_79B9_7F4A_7C15));
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

fn linear(c: (u8, u8, u8)) -> [f32; 3] {
    [c.0, c.1, c.2].map(srgb_to_linear)
}

impl SpriteBook {
    /// `table` resolved: every name against `entries` (the atlas) and `defs`. The reason when something is missing.
    pub fn new(
        table: &SpriteTable,
        entries: &[SpriteEntry],
        defs: &UnitDefs,
    ) -> Result<SpriteBook, String> {
        table.check_defs(defs)?;
        let index = |name: &str| {
            let i = entries.iter().position(|e| e.name == name);
            i.map(|i| i as u8)
                .ok_or_else(|| format!("sprites.ron: the atlas has no \"{name}\""))
        };
        let pieces = |list: &[Piece]| -> Result<Vec<PieceDef>, String> {
            list.iter()
                .map(|p| {
                    let (m, time_s) = (&p.motion, p.time_ms as f32 * 0.001);
                    Ok(PieceDef {
                        entry: index(&p.entry)?,
                        count: p.count,
                        size: p.size,
                        time_s,
                        spread_m: p.spread_m,
                        tint: p.tint,
                        spread_mps: m.spread_mps,
                        rise_mps: m.rise_mps,
                        gravity: m.gravity_mps2,
                        drag: m.drag_per_s,
                        drift: m.drift,
                        delay_s: p.delay_ms as f32 * 0.001,
                    })
                })
                .collect()
        };
        let light = |l: &Option<Light>| {
            l.as_ref().map(|l| LightDef {
                radius_m: l.radius_m,
                light: linear(l.colour).map(|c| c * l.strength),
                time_s: l.time_ms as f32 * 0.001,
            })
        };
        let burst = |b: &sf_data::sprite_table::Burst| {
            Ok::<Row, String>(Row {
                pieces: pieces(&b.pieces)?,
                armour: Vec::new(),
                light: light(&b.light),
                pull_m: b.nearer_m,
            })
        };
        let slots = defs.weapons().iter().map(|w| usize::from(w.kind) + 1);
        let mut weapons = vec![WeaponRows::default(); slots.max().unwrap_or(0)];
        for w in defs.weapons() {
            let missing = || format!("sprites.ron: weapon \"{}\" shows nothing", w.id);
            let hit = table.impact_of(&w.damage_type).ok_or_else(missing)?;
            weapons[usize::from(w.kind)] = WeaponRows {
                fire: burst(table.fire_of(&w.id, &w.damage_type).ok_or_else(missing)?)?,
                impact: Row {
                    pieces: pieces(&hit.pieces)?,
                    armour: pieces(&hit.armour)?,
                    light: light(&hit.light),
                    pull_m: 0.0,
                },
                streak: (w.projectile == Projectile::Instant)
                    .then(|| table.streak_of(&w.id, &w.damage_type))
                    .flatten()
                    .map(|s| StreakDef {
                        one_in: s.one_in,
                        size: s.size,
                        time_s: s.time_ms as f32 * 0.001,
                        length_m: s.length_m,
                    }),
            };
        }
        let px = entries
            .iter()
            .map(|e| {
                table
                    .limits_of(&e.name)
                    .map_or([1.0, 256.0], |l| [l.min_px, l.max_px])
            })
            .collect();
        let types = sf_data::terrain::TerrainTypes::embedded();
        let looks = sf_render::terrain_look::TerrainLooks::embedded();
        let colour = |name: &str| {
            let g = looks.look_for(name).color.map(srgb_to_linear);
            [0, 1, 2].map(|k| 1.0 + TOWARDS_GROUND * (g[k] / DRAWN_EARTH[k] - 1.0))
        };
        let mut ground = vec![colour("grass"); 257];
        for t in types.iter() {
            ground[usize::from(t.id)] = colour(&t.name);
        }
        let d = &table.death;
        let shrink = table.fill.shrink.iter();
        let shrink = shrink
            .map(|(n, least)| Ok((index(n)?, *least)))
            .collect::<Result<Vec<_>, String>>()?;
        Ok(SpriteBook {
            px,
            side: vec![1.0; shrink.len()],
            shrink,
            grow_back_per_s: table.fill.grow_back_per_s,
            dt: 0.0,
            drop_order: table
                .fill
                .drop_order
                .iter()
                .map(|n| index(n))
                .collect::<Result<_, _>>()?,
            max_fill_screens: table.fill.max_fill_screens,
            max_lights: table.lights.max_lights as usize,
            max_light_screens: table.lights.max_light_screens,
            smokes: [&table.smoke.grey, &table.smoke.black, &table.smoke.white]
                .map(|s| (linear(s.colour), s.opacity)),
            weapons,
            miss: burst(&table.miss)?,
            deaths: [
                burst(&d.infantry)?,
                burst(&d.small)?,
                burst(&d.vehicle)?,
                burst(&d.structure)?,
            ],
            spark: index("spark")?,
            projectile: (
                index(&table.projectile.entry)?,
                table.projectile.size,
                table.projectile.length_m,
            ),
            ground,
            live: Vec::with_capacity(SPRITE_CAPACITY),
            lights: Vec::with_capacity(LIVE_LIGHTS),
            flying: Vec::with_capacity(SPRITE_CAPACITY),
            launches: Vec::with_capacity(SPRITE_CAPACITY),
            out: Vec::with_capacity(2 * SPRITE_CAPACITY),
            of: Vec::with_capacity(2 * SPRITE_CAPACITY),
            newest: Vec::with_capacity(LIVE_LIGHTS),
            lit: Vec::with_capacity(LIVE_LIGHTS),
            dropped: 0,
            fires: Fires::new(table, entries)?,
            working: table.working.clone(),
            splinters: pieces(&crate::tree_fire::TreeFireCfg::shipped().splinters)?,
            clouds: Clouds::new(&crate::wreck_looks::WreckLooks::shipped().collapse, entries)?,
            entries: entries.to_vec(),
        })
    }

    /// The sprites and the lights of the last frame.
    pub fn sprites(&self) -> &[SpriteInstance] {
        &self.out
    }

    /// See [`SpriteBook::sprites`].
    pub fn lights(&self) -> &[FxLight] {
        &self.lit
    }

    /// Sprites that went before their time because the fill was over its budget or there were too many, in all.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// The room of every list that is kept from frame to frame.
    #[cfg(test)]
    pub(super) fn rooms(&self) -> [usize; 10] {
        [
            self.live.capacity(),
            self.lights.capacity(),
            self.flying.capacity(),
            self.launches.capacity(),
            self.out.capacity(),
            self.of.capacity(),
            self.newest.capacity(),
            self.lit.capacity(),
            self.fires.room(),
            self.clouds.room(),
        ]
    }

    /// What earth and dust from the ground of a terrain type are multiplied by.
    pub(super) fn ground_colour(&self, terrain: Option<u8>) -> [f32; 3] {
        self.ground[terrain.map_or(256, usize::from)]
    }

    /// Begins the dust of the collapses of a frame.
    pub(super) fn begin_clouds(&mut self) {
        self.clouds.begin();
    }

    /// Whether a structure that died `age` seconds ago still has dust in the air.
    pub(super) fn has_cloud(&self, age: f32) -> bool {
        self.clouds.lasts(age)
    }

    /// Counts the dust of a structure that comes down; all of them before the first [`SpriteBook::cloud`].
    pub(super) fn want_cloud(&mut self, half: [f32; 2]) {
        self.clouds.want(half);
    }

    /// Where each piece of the dust of collapses belongs and started.
    #[cfg(test)]
    pub(super) fn cloud_places(&self) -> Vec<([f32; 2], Vec3)> {
        self.clouds.places()
    }

    /// The pixels of the standing fires and of the dust of collapses.
    #[cfg(test)]
    pub(super) fn standing_and_dust_px(&self) -> [f32; 2] {
        [self.fires.sprites().1, self.clouds.sprites().1]
    }

    /// The pixels the sprites of the frame cover on the screen, at the size they are drawn.
    #[cfg(test)]
    pub(super) fn drawn_px(&self, f: &FxFrame) -> f32 {
        let v = SpriteView {
            view_proj: f.view_proj,
            focal_px: f.focal_px,
            viewport: f.viewport,
            weight: 1.0,
            light: [1.0; 3],
            wind: [0.0; 2],
        };
        let size = (f.viewport[0] as u32, f.viewport[1] as u32);
        let px = |s: &SpriteInstance| {
            let e = &self.entries[s.anim[0] as usize];
            s.fill_px(e, v.view_proj, size) * on_screen(e, s, &v)
        };
        self.out.iter().map(px).sum()
    }

    /// The dust of a structure that comes down.
    pub(super) fn cloud(&mut self, f: &Falling<'_>) {
        self.clouds.add(f, &self.entries);
    }

    /// A shot: the row of its weapon at the muzzle.
    pub(super) fn fire(&mut self, weapon: u16, place: &Place, share: &dyn Fn(u32) -> u32) {
        let Some(rows) = self.weapons.get(usize::from(weapon)) else {
            return;
        };
        spawn(
            &rows.fire.pieces,
            0,
            place,
            &self.smokes,
            &self.entries,
            share,
            (&mut self.live, &mut self.dropped),
        );
        light(&mut self.lights, rows.fire.light, place);
    }

    /// The streak of an instant shot from the muzzle to `to`, for one shot in `one_in`; returns how long it flies, which
    /// the hit waits for.
    pub(super) fn streak(&mut self, weapon: u16, from: &Place, to: Vec3) -> f32 {
        let Some(s) = self
            .weapons
            .get(usize::from(weapon))
            .and_then(|w| w.streak)
            .filter(|s| (from.seed >> 7).is_multiple_of(u64::from(s.one_in)))
        else {
            return 0.0;
        };
        let way = to - from.at;
        if way.length() < 0.5 {
            return 0.0;
        }
        push(
            (&mut self.live, &mut self.dropped),
            Live {
                entry: self.spark,
                start: from.at,
                vel: way / s.time_s,
                gravity: 0.0,
                drag: 0.0,
                drift: 0.0,
                floor: f32::MIN,
                length_m: s.length_m,
                axis: way.normalize_or(Vec3::X),
                age: 0.0,
                life: s.time_s,
                scale: s.size,
                pull_m: 0.0,
                source: from.source,
                tint: [TRACER_LIGHT; 3],
                opacity: 1.0,
                own: Dice::of(from.seed, 99, 0).next(),
                grow: 1.0,
                dead: false,
            },
        );
        s.time_s
    }

    /// A hit of `weapon`, with what armour adds, or the miss of a fuse that ran out.
    pub(super) fn impact(
        &mut self,
        weapon: u16,
        miss: bool,
        armour: bool,
        place: &Place,
        share: &dyn Fn(u32) -> u32,
    ) {
        let row = if miss {
            &self.miss
        } else if let Some(w) = self.weapons.get(usize::from(weapon)) {
            &w.impact
        } else {
            return;
        };
        let mut place = *place;
        if armour {
            place.at.y = place.ground + ARMOUR_HIT_M;
        }
        let place = &place;
        let more: &[PieceDef] = if armour { &row.armour } else { &[] };
        for (list, first) in [(row.pieces.as_slice(), 0), (more, 50)] {
            spawn(
                list,
                first,
                place,
                &self.smokes,
                &self.entries,
                share,
                (&mut self.live, &mut self.dropped),
            );
        }
        light(&mut self.lights, row.light, place);
    }

    /// The death of class `class` (infantry, small, vehicle, structure).
    pub(super) fn death(&mut self, class: usize, place: &Place, share: &dyn Fn(u32) -> u32) {
        let row = &self.deaths[class];
        let place = &Place {
            pull_m: row.pull_m,
            ..*place
        };
        spawn(
            &row.pieces,
            0,
            place,
            &self.smokes,
            &self.entries,
            share,
            (&mut self.live, &mut self.dropped),
        );
        light(&mut self.lights, row.light, place);
    }

    /// Branches and splinters off a tree at `place`, in the colour of `place.tint`.
    pub(super) fn splinters(&mut self, place: &Place, share: &dyn Fn(u32) -> u32) {
        spawn(
            &self.splinters,
            80,
            place,
            &self.smokes,
            &self.entries,
            share,
            (&mut self.live, &mut self.dropped),
        );
    }

    /// A projectile in flight this frame, seen by the player. Without a `way` (in the tick it leaves the barrel) it is not
    /// drawn, only where it began is kept.
    pub(super) fn flying(&mut self, id: ProjectileId, head: [f32; 3], way: Option<[f32; 3]>) {
        let head = Vec3::from_array(head);
        let from = match self.launches.binary_search_by_key(&id, |l| l.id) {
            Ok(i) => {
                self.launches[i].still = true;
                self.launches[i].from
            }
            Err(_) if self.launches.len() == SPRITE_CAPACITY => return,
            Err(i) => {
                let still = true;
                let from = head;
                self.launches.insert(i, Launch { id, from, still });
                from
            }
        };
        if let Some(way) = way.filter(|_| self.flying.len() < SPRITE_CAPACITY) {
            self.flying.push(Flying {
                head,
                way: Vec3::from_array(way),
                own: u64::from(id.index()),
                flown_m: head.distance(from),
            });
        }
    }

    /// Moves what is alive on by `dt` seconds. What has not begun yet goes when `shown` no longer shows its event.
    pub(super) fn update(&mut self, dt: f32, shown: &dyn Fn(Source) -> bool) {
        self.dt = dt;
        self.live.retain_mut(|s| {
            let hidden = s.age < 0.0 && !shown(s.source);
            s.age += dt;
            s.age < s.life && !s.dead && !hidden
        });
        self.lights.retain_mut(|l| {
            let hidden = l.age < 0.0 && !shown(l.source);
            l.age += dt;
            l.age < l.def.time_s && !hidden
        });
        self.flying.clear();
        self.launches
            .retain_mut(|l| std::mem::replace(&mut l.still, false));
    }

    /// Writes the sprites and lights of the frame, within their budgets.
    pub(super) fn emit(&mut self, v: &SpriteView) {
        self.out.clear();
        self.of.clear();
        self.lit.clear();
        if v.weight <= 0.0 {
            // Icons only: nothing of it would be seen.
            return;
        }
        let size = (v.viewport[0] as u32, v.viewport[1] as u32);
        let eye = eye_of(v.view_proj);
        self.clouds.emit(&self.entries, eye, v);
        let (clouds, clouds_px) = self.clouds.sprites();
        // The dust of a collapse comes out of the share of the standing fires, so that shots and hits keep theirs.
        let screens = clouds_px / (v.viewport[0] * v.viewport[1]);
        let fires_fill = (self.max_fill_screens - screens / self.fires.share()).max(0.0);
        // The standing fires have a share of their own and take nothing beyond it.
        self.fires.emit(
            &self.entries,
            &self.px,
            &self.smokes,
            [fires_fill, self.max_light_screens],
            SPRITE_CAPACITY.saturating_sub(self.flying.len() + clouds.len()),
            eye,
            v,
        );
        let (standing, standing_px) = self.fires.sprites();
        for (i, s) in self.live.iter().enumerate() {
            if s.age < 0.0 {
                continue;
            }
            let e = &self.entries[usize::from(s.entry)];
            let limits = self.px[usize::from(s.entry)];
            let Some((sprite, px)) = s.drawn(e, limits, (1.0, 1.0), eye, v.wind, v) else {
                continue;
            };
            self.out.push(sprite);
            self.of.push((i as u32, s.entry, px));
        }
        let (entry, projectile_size, length_m) = self.projectile;
        let e = &self.entries[usize::from(entry)];
        // The renderer takes so many and no more: the oldest of the rest make room for the projectiles.
        let over = (self.out.len() + self.flying.len() + standing.len() + clouds.len())
            .saturating_sub(SPRITE_CAPACITY)
            .min(self.out.len());
        self.out.drain(..over);
        self.of.drain(..over);
        for f in &self.flying {
            if let Some(scale) = fit(e, f.head, projectile_size, self.px[usize::from(entry)], v) {
                let sprite = SpriteInstance::along(usize::from(entry), f.head, scale, f.way, false)
                    .stretched(stretch(e, scale, length_m.min(f.flown_m)))
                    .frame((f.own % u64::from(e.frames)) as f32)
                    .fade_m(0.05)
                    .colour(e.colour([TRACER_LIGHT; 3], v.weight, v.light));
                let px = sprite.fill_px(e, v.view_proj, size) * on_screen(e, &sprite, v);
                self.out.push(sprite);
                self.of.push((u32::MAX, entry, px));
            }
        }
        let budget =
            self.max_fill_screens * v.viewport[0] * v.viewport[1] - standing_px - clouds_px;
        let mut fill: f32 = self.of.iter().map(|o| o.2).sum();
        // Over the budget: first some are drawn smaller, as much as is needed, and grow back later.
        // A hair under it, so that rounding drops nothing.
        let mut over = fill - 0.999 * budget;
        for (&(entry, least), side) in self.shrink.iter().zip(&mut self.side) {
            let grown = (*side + self.grow_back_per_s * self.dt).min(1.0);
            if over <= 0.0 && grown >= 1.0 {
                *side = 1.0;
                continue;
            }
            let all: f32 = self.of.iter().filter(|o| o.1 == entry).map(|o| o.2).sum();
            let need = if all > 0.0 {
                (1.0 - over / all).clamp(least * least, 1.0).sqrt()
            } else {
                1.0
            };
            *side = need.min(grown);
            let area = *side * *side;
            for (sprite, of) in self.out.iter_mut().zip(&mut self.of) {
                if of.1 == entry {
                    sprite.pos_scale[3] *= *side;
                    of.2 *= area;
                }
            }
            over -= all * (1.0 - area);
            fill -= all * (1.0 - area);
        }
        // Then, from the first of the drop order to the last, the oldest of an entry first. What goes is gone for good, so
        // nothing comes back a frame later.
        for &entry in &self.drop_order {
            for (sprite, (i, of, px)) in self.out.iter_mut().zip(&mut self.of) {
                if fill <= budget {
                    break;
                }
                if *of == entry && *i != u32::MAX && *px > 0.0 {
                    fill -= *px;
                    *px = -1.0;
                    sprite.anim[0] = -1.0;
                    self.live[*i as usize].dead = true;
                    self.dropped += 1;
                }
            }
        }
        self.out.retain(|s| s.anim[0] >= 0.0);
        // The dust of a collapse lies behind what flies and burns in it.
        self.out.splice(..0, clouds.iter().copied());
        self.out.extend_from_slice(standing);
        self.newest.clear();
        self.newest.extend(
            self.lights
                .iter()
                .rev()
                .filter(|l| l.age >= 0.0)
                .map(|l| l.light(v)),
        );
        lights_in_budget_into(
            &self.newest,
            v.view_proj,
            size,
            self.max_light_screens - self.fires.light_screens(),
            &mut self.lit,
        );
        let steady = self.fires.lights();
        self.lit.truncate(self.max_lights - steady.len());
        self.lit.extend_from_slice(steady);
        // Lamps last, into what is left: they push nothing out.
        let room = self.max_lights.saturating_sub(self.lit.len());
        let lamps = self.fires.lamps();
        self.lit.extend_from_slice(&lamps[..lamps.len().min(room)]);
        // A lamp that got no light has no glow either: the glows are the last of the standing sprites, so of `out`.
        self.out
            .truncate(self.out.len() - self.fires.glows_past(room));
    }
}

/// Where the camera is; `None` for one without a place (all rays parallel).
fn eye_of(view_proj: Mat4) -> Option<Vec3> {
    let e = view_proj.inverse() * Vec4::Z;
    let at = e.truncate() / e.w;
    at.is_finite().then_some(at)
}

/// The scale at which `e` is no smaller and no larger on the screen than its limits; `None` when it is not in view.
fn fit(e: &SpriteEntry, at: Vec3, scale: f32, [min, max]: [f32; 2], v: &SpriteView) -> Option<f32> {
    let c = v.view_proj * at.extend(1.0);
    if c.w <= 0.05 {
        return None;
    }
    let side = e.world_m[0].max(e.world_m[1]) * v.focal_px / c.w;
    let scale = (side * scale).clamp(min, max) / side;
    // Twice its side past the edge there is nothing left of it.
    let past = |clip: f32, px: f32| clip.abs() > c.w * (1.0 + 4.0 * side * scale / px);
    (!past(c.x, v.viewport[0]) && !past(c.y, v.viewport[1])).then_some(scale)
}

/// The share of a sprite that lies on the screen: the rest costs nothing, so a blast beyond the edge takes no smoke away
/// here. One along its way is taken as the square of its longer side round its pivot.
fn on_screen(e: &SpriteEntry, s: &SpriteInstance, v: &SpriteView) -> f32 {
    let c = v.view_proj * Vec3::from_slice(&s.pos_scale[..3]).extend(1.0);
    if c.w <= 0.05 {
        return 0.0;
    }
    let metre = s.pos_scale[3] * v.focal_px / c.w;
    let middle_y = if e.turn == Turn::Along {
        0.0
    } else {
        (e.pivot[1] - 0.5) * e.world_m[1]
    };
    let share = |clip: f32, middle_m: f32, px: f32| {
        let side = e.world_m[0].max(e.world_m[1]) * metre;
        let at = 0.5 * px * clip / c.w + middle_m * metre;
        let (from, to) = (at - 0.5 * side, at + 0.5 * side);
        ((to.min(0.5 * px) - from.max(-0.5 * px)) / side).clamp(0.0, 1.0)
    };
    share(c.x, 0.0, v.viewport[0]) * share(c.y, middle_y, v.viewport[1])
}

/// How many times its own length a sprite of `scale` is drawn along its way to be `length_m` long; never shorter than it is.
fn stretch(e: &SpriteEntry, scale: f32, length_m: f32) -> f32 {
    (length_m / (e.world_m[0] * scale)).max(1.0)
}

fn light(lights: &mut Vec<LiveLight>, def: Option<LightDef>, place: &Place) {
    let Some(def) = def else {
        return;
    };
    if lights.len() == LIVE_LIGHTS {
        lights.remove(0);
    }
    lights.push(LiveLight {
        // Over the ground, so that it lies in a pool round the event.
        at: Vec3::new(place.at.x, place.at.y.max(place.ground + 1.0), place.at.z),
        def,
        source: place.source,
        age: -place.delay,
    });
}

impl LiveLight {
    fn light(&self, v: &SpriteView) -> FxLight {
        let left = (1.0 - self.age / self.def.time_s).max(0.0) * v.weight;
        FxLight::new(self.at, self.def.radius_m, self.def.light.map(|c| c * left))
    }
}

/// Puts `sprite` with the live ones; when there are too many the oldest goes that is no flash.
fn push((live, dropped): (&mut Vec<Live>, &mut u64), sprite: Live) {
    if live.len() == SPRITE_CAPACITY {
        let old = live.iter().position(|s| s.life > 0.25).unwrap_or(0);
        live.remove(old);
        *dropped += 1;
    }
    live.push(sprite);
}

/// The sprites of the rows `list` at `place`; `first` tells the lists of one event apart, `share` how many of a number
/// this zoom shows.
fn spawn(
    list: &[PieceDef],
    first: usize,
    place: &Place,
    smokes: &[([f32; 3], f32); 3],
    entries: &[SpriteEntry],
    share: &dyn Fn(u32) -> u32,
    (live, dropped): (&mut Vec<Live>, &mut u64),
) {
    for (k, p) in list.iter().enumerate() {
        let e = &entries[usize::from(p.entry)];
        let (tint, opacity) = match p.tint {
            Tint::Plain => ([1.0; 3], 1.0),
            Tint::Ground if e.name == "chunk" => (place.tint.map(|c| c * CLOD_LIGHT), 1.0),
            Tint::Ground => (place.tint, 1.0),
            Tint::GreySmoke => smokes[0],
            Tint::BlackSmoke => smokes[1],
            Tint::WhiteSteam => smokes[2],
        };
        // What stands has its foot just in the ground when it starts there, and never lower: the ground would cut it off.
        let foot = if e.turn == Turn::Upright {
            0.8 * (1.0 - e.pivot[1]) * e.world_m[1] * p.size
        } else {
            0.1
        };
        let height = if p.tint == Tint::Ground {
            place.ground + foot
        } else if e.turn == Turn::Upright {
            place.at.y.max(place.ground + foot)
        } else {
            place.at.y
        };
        for n in 0..share(p.count) {
            let mut dice = Dice::of(place.seed, first + k, n);
            let turn = dice.next() * std::f32::consts::TAU;
            let (out, along) = (dice.next().sqrt() * p.spread_m, dice.next());
            let (start, way) = match place.axis {
                // Out of a barrel: along it, and blown away before it.
                Some(axis) => {
                    let level = axis.z.atan2(axis.x) + (2.0 * dice.next() - 1.0) * BLOWN_WITHIN;
                    (axis * out, level)
                }
                None => (
                    Vec3::new(turn.cos() * out, 0.0, turn.sin() * out),
                    dice.next() * std::f32::consts::TAU,
                ),
            };
            let speed = along * p.spread_mps;
            // None goes higher than its row says, and no two go alike.
            let rise = p.rise_mps * (0.75 + 0.25 * dice.next());
            push(
                (&mut *live, &mut *dropped),
                Live {
                    entry: p.entry,
                    start: Vec3::new(
                        place.at.x + start.x,
                        height + if p.tint == Tint::Ground { 0.0 } else { start.y },
                        place.at.z + start.z,
                    ),
                    vel: Vec3::new(way.cos() * speed, rise, way.sin() * speed),
                    gravity: p.gravity,
                    drag: p.drag,
                    drift: p.drift,
                    floor: if p.gravity > 0.0 {
                        place.ground + 0.05
                    } else {
                        f32::MIN
                    },
                    length_m: 0.0,
                    axis: place.axis.unwrap_or(Vec3::X),
                    age: -place.delay - p.delay_s,
                    life: p.time_s,
                    scale: p.size,
                    // Only fire: smoke before the hull would hide the men in front of the wreck as well.
                    pull_m: if e.is_book() && !e.lit {
                        place.pull_m
                    } else {
                        0.0
                    },
                    source: place.source,
                    tint,
                    opacity,
                    own: dice.next(),
                    grow: 1.0,
                    dead: false,
                },
            );
        }
    }
}

impl Live {
    /// Where it is now.
    fn at(&self, wind: [f32; 2]) -> Vec3 {
        let t = self.age;
        // How far the outward speed has brought it: it dies out as e^(-drag t).
        let run = if self.drag > 0.0 {
            (1.0 - (-self.drag * t).exp()) / self.drag
        } else {
            t
        };
        let blown = self.drift * t;
        Vec3::new(
            self.start.x + self.vel.x * run + wind[0] * blown,
            (self.start.y + self.vel.y * t - 0.5 * self.gravity * t * t)
                .max(self.floor.min(self.start.y)),
            self.start.z + self.vel.z * run + wind[1] * blown,
        )
    }

    /// The sprite of now and the pixels it covers on the screen; `None` when it is not in view. `(part, thick)`: its area
    /// and its cover as shares of what the table says.
    fn drawn(
        &self,
        e: &SpriteEntry,
        limits: [f32; 2],
        (part, thick): (f32, f32),
        eye: Option<Vec3>,
        wind: [f32; 2],
        v: &SpriteView,
    ) -> Option<(SpriteInstance, f32)> {
        let at = self.at(wind);
        let grown = 1.0 + (self.grow - 1.0) * (self.age / self.life).clamp(0.0, 1.0);
        let scale = fit(e, at, self.scale * grown, limits, v)? * part.sqrt();
        // Nearer to the eye along the ray to it, and smaller by as much: it covers the same pixels.
        let near = eye.map_or(0.0, |eye| {
            (self.pull_m / eye.distance(at).max(0.01)).min(MOST_NEARER)
        });
        let at = at.lerp(eye.unwrap_or(at), near);
        let mut sprite = self.sprite(e, at, scale * (1.0 - near), v);
        sprite.colour = sprite.colour.map(|c| c * thick);
        let size = (v.viewport[0] as u32, v.viewport[1] as u32);
        let px = sprite.fill_px(e, v.view_proj, size) * on_screen(e, &sprite, v);
        Some((sprite, px))
    }

    fn sprite(&self, e: &SpriteEntry, at: Vec3, scale: f32, v: &SpriteView) -> SpriteInstance {
        let i = usize::from(self.entry);
        let t = (self.age / self.life).clamp(0.0, 1.0);
        let mirrored = self.own < 0.5;
        let sprite = match e.turn {
            Turn::Along => {
                let now = Vec3::new(self.vel.x, self.vel.y - self.gravity * self.age, self.vel.z);
                let way = if now.length_squared() > 0.01 {
                    now
                } else {
                    self.axis
                };
                let flown = (self.length_m > 0.0).then(|| self.vel.length() * self.age);
                SpriteInstance::along(i, at, scale, way, mirrored).stretched(stretch(
                    e,
                    scale,
                    flown.map_or(0.0, |f| f.min(self.length_m)),
                ))
            }
            Turn::Upright => SpriteInstance::upright(i, at, scale, mirrored, 0.6 * self.drift),
            Turn::Free => SpriteInstance::free(i, at, scale, self.own * std::f32::consts::TAU),
        };
        let (tail, soft) = if self.grow > 1.0 {
            (THINS_OVER, 0.4)
        } else if e.is_book() {
            (TAIL, 0.4)
        } else {
            (FLASH_TAIL, 0.1)
        };
        let up = if e.is_book() && e.lit {
            (t / CLOUD_RISE).min(1.0)
        } else {
            1.0
        };
        let fade = up * ((1.0 - t) / tail).min(1.0) * self.opacity * v.weight;
        // A book is played whole in the time the row gives; of the others one variant is shown.
        let frame = if e.loops {
            e.frame_at(self.age)
        } else if e.is_book() {
            t * (e.frames - 1) as f32
        } else {
            (self.own * 8191.0) as u32 as f32 % e.frames as f32
        };
        sprite
            .frame(frame)
            .fade_m(soft)
            .colour(e.colour(self.tint, fade, v.light))
    }
}
