//! What burns while it stands: damaged units and structures, wrecks and rubble, and the trail of a guided rocket
//! (WP11.11q1c-2, `flames` of `sprites.ron`, `docs/rules/effects.md` section 12).
//!
//! The clock is the tick of the picture with its part between two ticks. A flame, and the smoke of what lies, is worked
//! out from that clock and the object's own number, with no memory; the smoke of a thing that may move is let go at its
//! place and stays behind. So the same tick shows the same fire, and in a paused game it stands still.
//!
//! All of it has a share of the fill and one of the lights. Every piece has a worth, and over the budget the pieces of least worth shrink
//! away, so that a fire that is one of many has fewer pieces and none of them jumps.

use sf_data::sprite_table::{Emitter, Flames, Lamp, Stage};

use super::*;

/// The part of the worths over which a piece shrinks away, and of the score of the lights over which one goes dark.
const SOFT: f32 = 0.15;
const LIGHT_SOFT: f32 = 0.06;
/// Of the worths (0 = the last to go) the flames of a fire have those up to the first, smoke and embers those from the
/// second on.
const FLAMES_TO: f32 = 0.6;
const PIECES_FROM: f32 = 0.05;
/// The most pieces of what lies and of flames before the share is worked out. The first flame of each fire is not among
/// them: it has room of its own, so that none goes without because it came late in the list.
const MOST: usize = 2 * SPRITE_CAPACITY;
const MOST_FIRES: usize = SPRITE_CAPACITY / 2;
/// Steps of the worth in which the area is added up.
const BINS: usize = 64;

/// What a finished building gives off (WP11.12v).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::fx) enum Idle {
    Chimney,
    Steam,
    Door,
    Flood,
    /// A steam anchor near the ground.
    Vent,
}

/// Size, colour and opacity of the glow at a lamp's head.
type Head = (f32, [f32; 3], f32);

/// What is burning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::fx) enum On {
    Vehicle,
    Structure,
    Wreck,
    Rubble,
    /// A tree (WP11.12u), its flames in `tree_fire.ron`.
    Tree,
}

/// One thing that burns this frame.
#[derive(Clone, Copy, Debug)]
pub(in crate::fx) struct Burn {
    pub on: On,
    /// Its own number, the same in every frame.
    pub seed: u64,
    pub length_m: f32,
    /// The middle of it on the ground, and the way it faces (level, a unit vector).
    pub at: Vec3,
    pub facing: Vec3,
    /// Metres a second.
    pub vel: Vec3,
    /// The anchors of its model for flames and for smoke.
    pub fire_at: [Option<Vec3>; 2],
    pub smoke_at: Option<Vec3>,
    /// The most a flame may stand beside an anchor, whatever the table says: the thing is no wider.
    pub reach_m: f32,
    /// The share of the flames and of the smoke there is.
    pub fire: f32,
    pub smoke: f32,
    /// For what lies: since when, on the clock of the fires, and how long in all, seconds.
    pub life: Option<(f64, f64)>,
    /// A crown to burn all through: its radius and the lowest and highest height over `at`, metres. The flames
    /// stand through it and not on the anchors.
    pub crown: Option<(f32, f32, f32)>,
}

/// An [`Emitter`] resolved.
#[derive(Clone, Copy, Debug)]
struct Gives {
    entry: u8,
    /// It is smoke, else it goes with the fire.
    smoke: bool,
    per_s: f32,
    size: f32,
    grow: f32,
    time_s: f32,
    tint: Tint,
    spread_mps: f32,
    rise_mps: f32,
    gravity: f32,
    drag: f32,
    drift: f32,
}

#[derive(Clone, Debug)]
struct Fire {
    table: Flames,
    gives: Vec<Gives>,
    /// Linear, times the strength.
    light: [f32; 3],
    /// The share of its life from which on it gives off nothing, and how long its pieces are in the air, seconds.
    cold_from: f32,
    longest_s: f32,
}

/// One piece: when it was let go, its worth and how much of it there is.
#[derive(Clone, Copy, Debug)]
struct Piece {
    born: f64,
    live: Live,
    worth: f32,
    part: f32,
    thick: f32,
    tint: Tint,
}

/// Every fire of the picture.
pub(in crate::fx) struct Fires {
    /// By [`On`].
    fires: [Fire; 5],
    trail: Gives,
    flame: u8,
    /// One round of the looping flame, seconds.
    round_s: f32,
    share: f32,
    light_share: f32,
    wind_times: f32,
    max_lights: usize,
    /// The clock of this frame and of the one before.
    now: f64,
    before: f64,
    /// Let go by what may move: they stay until they are over.
    loose: Vec<Piece>,
    /// Of this frame only: the first flame of each fire, and the rest.
    firsts: Vec<Piece>,
    standing: Vec<Piece>,
    /// Of this frame only: what working buildings give off. It gets only the fill that all the above leaves.
    idle_pieces: Vec<Piece>,
    glows: Vec<FxLight>,
    /// Scores of the lights and their places in their list, nearest to the middle of the screen first.
    scored: Vec<(f32, u16)>,
    out: Vec<SpriteInstance>,
    /// Of `out`: worth and pixels.
    of: Vec<(f32, f32)>,
    px: f32,
    lit: Vec<FxLight>,
    lit_screens: f32,
    /// Working buildings: chimney and steam, then the lamps with their budget and lights of this frame.
    idle: [Gives; 3],
    /// Of the preset in force, on the lamps' light and glow.
    lamp_gain: f32,
    lamps: [FxLight; 2],
    max_lamps: usize,
    max_lamp_screens: f32,
    /// The glow at a lamp's head: its entry, and its size at a door and at a flood lamp.
    glow: (u8, [Head; 2]),
    lamp_glows: Vec<FxLight>,
    /// Of each of `lamp_glows`: its place, and whether it is a door (0) or a flood lamp (1).
    lamp_heads: Vec<(Vec3, usize)>,
    lamp_scored: Vec<(f32, u16)>,
    /// The glows of this frame's lit lamps: the `n`th belongs to the `n`th of `lamp_lit`.
    lamp_pieces: Vec<Piece>,
    /// The share of a glow that hides what is behind it; the rest of it only adds light.
    glow_cover: f32,
    /// How much nearer to the eye a glow is drawn and over how many metres it fades at a surface.
    glow_depth: [f32; 2],
    lamp_lit: Vec<FxLight>,
    /// Of each lamp glow at the end of `out`: its place in `out` (before the dropped pieces go) and in `lamp_lit`.
    glow_ranks: Vec<(usize, usize)>,
}

/// How much is left of a piece of this `worth` when the line is drawn at `line`.
fn kept(line: f32, worth: f32) -> f32 {
    ((line - worth) / SOFT).clamp(0.0, 1.0)
}

/// The same for a share from 0 (nothing) to 1 (everything, whatever its worth).
fn kept_of(share: f32, worth: f32) -> f32 {
    kept(share * (1.0 + SOFT), worth)
}

/// The row of `life` at the share `at`.
fn stage(life: &[Stage], at: f32) -> Stage {
    let whole = Stage {
        at,
        fire: 1.0,
        smoke: 1.0,
        thick: 1.0,
    };
    let Some(next) = life.iter().position(|s| s.at > at) else {
        return life.last().copied().unwrap_or(whole);
    };
    let (a, b) = (life[next.saturating_sub(1)], life[next]);
    let t = ((at - a.at) / (b.at - a.at).max(1e-6)).clamp(0.0, 1.0);
    let between = |a: f32, b: f32| a + (b - a) * t;
    Stage {
        at,
        fire: between(a.fire, b.fire),
        smoke: between(a.smoke, b.smoke),
        thick: between(a.thick, b.thick),
    }
}

/// The share of a life from which on there is neither fire nor smoke; infinite when it never is so.
fn cold_from(life: &[Stage]) -> f32 {
    let cold = life.iter().rev();
    let cold = cold.take_while(|s| s.fire <= 0.0 && s.smoke <= 0.0);
    cold.last().map_or(f32::INFINITY, |s| s.at)
}

impl Fires {
    pub(super) fn new(table: &SpriteTable, entries: &[SpriteEntry]) -> Result<Fires, String> {
        let gives = |e: &Emitter| {
            let i = entries.iter().position(|x| x.name == e.entry);
            let i = i.ok_or_else(|| format!("sprites.ron: the atlas has no \"{}\"", e.entry))?;
            Ok::<Gives, String>(Gives {
                entry: i as u8,
                smoke: entries[i].lit,
                per_s: e.per_s,
                size: e.size,
                grow: e.grow,
                time_s: e.time_ms as f32 * 0.001,
                tint: e.tint,
                spread_mps: e.motion.spread_mps,
                rise_mps: e.motion.rise_mps,
                gravity: e.motion.gravity_mps2,
                drag: e.motion.drag_per_s,
                drift: e.motion.drift,
            })
        };
        let fire = |f: &Flames| {
            let gives: Vec<Gives> = f.emitters.iter().map(gives).collect::<Result<_, _>>()?;
            Ok::<Fire, String>(Fire {
                cold_from: cold_from(&f.life),
                longest_s: gives.iter().map(|g| g.time_s).fold(0.0, f32::max),
                gives,
                light: f
                    .light
                    .map_or([0.0; 3], |l| linear(l.colour).map(|c| c * l.strength)),
                table: f.clone(),
            })
        };
        let f = &table.flames;
        let flame = entries
            .iter()
            .position(|e| e.loops)
            .ok_or("sprites.ron: the atlas has no flame that loops")?;
        let w = &table.working;
        let lamp = |l: &Lamp| {
            FxLight::new(
                Vec3::ZERO,
                l.radius_m,
                linear(l.colour).map(|c| c * l.strength),
            )
        };
        let head = |l: &Lamp| (l.glow_size, linear(l.colour), l.glow_opacity);
        let glow = entries.iter().position(|e| e.name == w.glow);
        let glow = glow.ok_or_else(|| format!("sprites.ron: the atlas has no \"{}\"", w.glow))?;
        Ok(Fires {
            glow: (glow as u8, [head(&w.door), head(&w.flood)]),
            idle: [
                gives(&w.chimney.emitter)?,
                gives(&w.steam.emitter)?,
                gives(&w.vent)?,
            ],
            lamp_gain: 1.0,
            lamps: [lamp(&w.door), lamp(&w.flood)],
            max_lamps: w.max_lamps as usize,
            max_lamp_screens: w.max_lamp_screens,
            lamp_glows: Vec::with_capacity(MOST_FIRES),
            lamp_heads: Vec::with_capacity(MOST_FIRES),
            lamp_scored: Vec::with_capacity(MOST_FIRES),
            lamp_pieces: Vec::with_capacity(LIVE_LIGHTS),
            glow_cover: w.glow_cover,
            glow_depth: [w.glow_pull_m, w.glow_fade_m],
            lamp_lit: Vec::with_capacity(LIVE_LIGHTS),
            glow_ranks: Vec::with_capacity(LIVE_LIGHTS),
            fires: [
                fire(&f.damage_vehicle)?,
                fire(&f.damage_structure)?,
                fire(&f.wreck)?,
                fire(&f.rubble)?,
                fire(&crate::tree_fire::TreeFireCfg::shipped().flames)?,
            ],
            trail: gives(&f.trail)?,
            flame: flame as u8,
            round_s: (entries[flame].frames * entries[flame].frame_ms) as f32 * 0.001,
            share: f.share,
            light_share: f.light_share,
            wind_times: f.wind_times,
            max_lights: table.lights.max_flame_lights as usize,
            // The first frame is one of another match.
            now: f64::INFINITY,
            before: 0.0,
            loose: Vec::with_capacity(SPRITE_CAPACITY),
            firsts: Vec::with_capacity(MOST_FIRES),
            standing: Vec::with_capacity(MOST),
            idle_pieces: Vec::with_capacity(MOST),
            glows: Vec::with_capacity(LIVE_LIGHTS),
            scored: Vec::with_capacity(LIVE_LIGHTS),
            out: Vec::with_capacity(MOST_FIRES + 2 * MOST + SPRITE_CAPACITY + LIVE_LIGHTS),
            of: Vec::with_capacity(MOST_FIRES + 2 * MOST + SPRITE_CAPACITY + LIVE_LIGHTS),
            px: 0.0,
            lit: Vec::with_capacity(LIVE_LIGHTS),
            lit_screens: 0.0,
        })
    }

    /// The part of the fill they may take.
    pub(super) fn share(&self) -> f32 {
        self.share
    }

    /// The room of every list that is kept from frame to frame, together.
    #[cfg(test)]
    pub(super) fn room(&self) -> usize {
        self.loose.capacity()
            + self.firsts.capacity()
            + self.standing.capacity()
            + self.idle_pieces.capacity()
            + self.lamp_heads.capacity()
            + self.glows.capacity()
            + self.scored.capacity()
            + self.out.capacity()
            + self.of.capacity()
            + self.lit.capacity()
            + self.lamp_glows.capacity()
            + self.lamp_scored.capacity()
            + self.lamp_lit.capacity()
            + self.lamp_pieces.capacity()
            + self.glow_ranks.capacity()
    }

    /// The `nth` thing (chimney, steam vent or lamp) of the building `seed`, at its anchor `at`.
    pub(in crate::fx) fn idle(&mut self, kind: Idle, seed: u64, nth: usize, at: Vec3) {
        let g = match kind {
            Idle::Chimney => self.idle[0],
            Idle::Steam => self.idle[1],
            Idle::Vent => self.idle[2],
            Idle::Door | Idle::Flood => {
                if self.lamp_glows.len() < MOST_FIRES {
                    let which = usize::from(kind == Idle::Flood);
                    let mut l = self.lamps[which];
                    l.pos_radius[..3].copy_from_slice(&at.to_array());
                    self.lamp_glows.push(l);
                    self.lamp_heads.push((at, which));
                }
                return;
            }
        };
        give(
            &g,
            (seed, 20 + 16 * kind as usize + nth),
            (at, 0.0, 1.0, Vec3::ZERO),
            (f64::NEG_INFINITY, self.now),
            &|_| (1.0, 1.0),
            &mut self.idle_pieces,
        );
    }

    /// The `flash` of the light preset in force.
    pub(in crate::fx) fn set_lamp_gain(&mut self, gain: f32) {
        self.lamp_gain = gain;
    }

    /// Begins a frame at `now` seconds of the match.
    pub(in crate::fx) fn begin(&mut self, now: f64) {
        // Another match: what was in the air is not here.
        let back = now < self.now;
        self.before = if back { now } else { self.now };
        self.now = now;
        self.loose
            .retain(|p| !back && now - p.born < f64::from(p.live.life));
        self.firsts.clear();
        self.standing.clear();
        self.idle_pieces.clear();
        self.lamp_heads.clear();
        self.glows.clear();
        self.lamp_glows.clear();
    }

    /// Whether a thing that lies since `born` and for `long` seconds has burnt out: it gives off nothing more, and what it
    /// gave off before is gone.
    pub(in crate::fx) fn cold(&self, on: On, (born, long): (f64, f64)) -> bool {
        let fire = &self.fires[on as usize];
        let then = self.now - born - f64::from(fire.longest_s);
        then / long.max(1e-3) >= f64::from(fire.cold_from)
    }

    /// Something burns in this frame.
    pub(in crate::fx) fn burn(&mut self, b: &Burn) {
        let fire = &self.fires[b.on as usize];
        let t = &fire.table;
        let big = (b.length_m / t.body_m).clamp(0.6, 2.0);
        let row = |at: f64| match b.life {
            Some((born, long)) => stage(&t.life, ((at - born) / long.max(1e-3)) as f32),
            None => stage(&[], 0.0),
        };
        let by_rule = b.at - b.facing * (t.back * b.length_m) + Vec3::Y * (t.height * b.length_m);
        let burning = b.fire * row(self.now).fire;
        let more = Dice::of(b.seed, 0, 0).next() * (t.flames_max - t.flames_min + 1) as f32;
        let count = (t.flames_min + more as u32).min(t.flames_max);
        // The lookup of anchors goes round: the second of a model with one is the first again.
        let [one, two] = b.fire_at;
        let places = [one, two.filter(|_| two != one)];
        let beside = t.anchor_spread_m.min(b.reach_m);
        for n in 0..count {
            let worth = n as f32 / count as f32;
            let part = kept_of(burning, worth);
            let (list, room) = if n == 0 {
                (&mut self.firsts, MOST_FIRES)
            } else {
                (&mut self.standing, MOST)
            };
            if part <= 0.0 || list.len() == room {
                continue;
            }
            let mut dice = Dice::of(b.seed, 1, n);
            // An anchor lies on the model, and what is a step beside it may be over nothing: the first flame of each
            // stands on it, the others close round it. Without anchors they are spread over the place of the table.
            let anchor = places[n as usize % 2].or(one);
            let first = places.get(n as usize).is_some_and(Option::is_some);
            let foot = anchor.unwrap_or(by_rule);
            let around = match anchor {
                Some(_) if first => 0.0,
                Some(_) => beside,
                None => t.spread_m * big,
            };
            // Round the place, evenly: no two stand in each other.
            let turn = (n as f32 + 0.6 * dice.next()) / count as f32 * std::f32::consts::TAU;
            let out = around * (0.4 + 0.6 * dice.next());
            let pace = f64::from(0.8 + 0.4 * dice.next());
            let phase = f64::from(dice.next());
            // The first is the largest; a fire that burns down has smaller ones.
            // Through a crown: by golden angle round it, the heights going through it in another order.
            let in_crown = b.crown.map(|(radius, low, high)| {
                let turn = n as f32 * 2.399_963 + dice.next();
                let out = radius * (n as f32 / count as f32).sqrt();
                let up = (n as f32 * 0.618_034 + 0.3).fract();
                b.at + Vec3::new(turn.cos() * out, low + (high - low) * up, turn.sin() * out)
            });
            let size = (1.0 - 0.45 * worth) * (0.55 + 0.65 * dice.next()) * (0.5 + 0.5 * burning);
            // It licks up and sinks, never in step with its neighbours.
            let hz = f64::from(1.7 + 1.9 * dice.next());
            let breath = (self.now * hz + phase * std::f64::consts::TAU).sin() as f32;
            let round = f64::from(self.round_s);
            list.push(Piece {
                born: self.now,
                live: Live {
                    entry: self.flame,
                    start: in_crown.unwrap_or(foot + Vec3::new(turn.cos(), 0.0, turn.sin()) * out),
                    vel: Vec3::ZERO,
                    gravity: 0.0,
                    drag: 0.0,
                    drift: 0.0,
                    floor: f32::MIN,
                    length_m: 0.0,
                    axis: Vec3::X,
                    // Its place in the round of the book.
                    age: ((self.now * pace + phase * round) % round) as f32,
                    life: f32::MAX,
                    scale: t.size * big * size * (1.0 + 0.12 * breath),
                    pull_m: t.nearer_m,
                    source: ([b.at.x, b.at.z], 0),
                    tint: [1.0; 3],
                    opacity: 1.0,
                    own: dice.next(),
                    grow: 1.0,
                    dead: false,
                },
                worth: FLAMES_TO * worth,
                part,
                thick: 1.0,
                tint: Tint::Plain,
            });
        }
        if let Some(l) = t
            .light
            .filter(|_| burning > 0.0 && self.glows.len() < LIVE_LIGHTS)
        {
            let mut dice = Dice::of(b.seed, 2, 0);
            let mut wave = |hz: f64| {
                let phase = f64::from(dice.next());
                ((self.now * hz + phase) * std::f64::consts::TAU).sin() as f32
            };
            let dip = 0.5 + 0.2 * wave(1.3) + 0.2 * wave(3.1) + 0.1 * wave(7.3);
            let flicker = 1.0 - l.flicker * dip;
            self.glows.push(FxLight::new(
                // A crown fire lights from just under the crown, so that trunk and ground take it.
                b.crown.map_or_else(
                    || b.fire_at[0].unwrap_or(by_rule) + Vec3::Y,
                    |(_, low, _)| b.at + Vec3::Y * (low * 0.6),
                ),
                l.radius_m * big.sqrt() * flicker,
                fire.light.map(|c| c * flicker * burning),
            ));
        }
        for (j, g) in fire.gives.iter().enumerate() {
            let anchor = if g.smoke { b.smoke_at } else { b.fire_at[0] };
            // Embers come out of the flames, wherever those stand.
            let around = match anchor {
                Some(_) if !g.smoke => beside,
                _ => 0.6 * t.spread_m * big,
            };
            // What lies has let go of everything that is still in the air; what may move only of what is new.
            let (list, from) = match b.life {
                Some((born, _)) => (&mut self.standing, born),
                None => (&mut self.loose, self.before),
            };
            give(
                g,
                (b.seed, 3 + j),
                (anchor.unwrap_or(by_rule), around, big, b.vel),
                (from, self.now),
                &|at| {
                    let row = row(at);
                    if g.smoke {
                        (b.smoke * row.smoke, row.thick)
                    } else {
                        (b.fire * row.fire, 1.0)
                    }
                },
                list,
            );
        }
    }

    /// The steady glow at the head of a lamp of kind `which` (door, flood) at `at`.
    fn glow_at(&self, at: Vec3, which: usize) -> Piece {
        Piece {
            born: self.now,
            live: Live {
                entry: self.glow.0,
                start: at,
                vel: Vec3::ZERO,
                gravity: 0.0,
                drag: 0.0,
                drift: 0.0,
                floor: f32::MIN,
                length_m: 0.0,
                axis: Vec3::Y,
                age: 0.0,
                life: f32::MAX,
                scale: self.glow.1[which].0,
                pull_m: self.glow_depth[0],
                source: ([at.x, at.z], 0),
                tint: self.glow.1[which].1,
                opacity: (self.glow.1[which].2 * self.lamp_gain).min(1.0),
                own: 0.0,
                grow: 1.0,
                dead: false,
            },
            worth: 0.0,
            part: 1.0,
            thick: 1.0,
            tint: Tint::Plain,
        }
    }

    /// A guided rocket at `head` that flies with `vel`.
    pub(in crate::fx) fn trail(&mut self, seed: u64, head: Vec3, vel: Vec3) {
        give(
            &self.trail,
            (seed, 9),
            (head, 0.0, 1.0, vel),
            (self.before, self.now),
            &|_| (1.0, 1.0),
            &mut self.loose,
        );
    }

    /// Writes the sprites and the lights of the frame within their shares of `[fill, light]` screens and of `most` sprites.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit(
        &mut self,
        entries: &[SpriteEntry],
        limits: &[[f32; 2]],
        smokes: &[([f32; 3], f32); 3],
        [fill, light]: [f32; 2],
        most: usize,
        eye: Option<Vec3>,
        v: &SpriteView,
    ) {
        // The lamps have a budget of their own. Those that get a light get a glow, and it fades with it.
        pick_lights(
            &self.lamp_glows,
            (&mut self.lamp_scored, &mut self.lamp_lit),
            (self.max_lamps, self.max_lamp_screens),
            v,
        );
        let next = self.lamp_scored.get(self.max_lamps).map_or(0.0, |s| s.0);
        // A list of their own: full smoke must not take the glow from a lamp that has its light.
        self.lamp_pieces.clear();
        for &(score, i) in self.lamp_scored.iter().take(self.max_lamps) {
            let (at, which) = self.lamp_heads[usize::from(i)];
            let mut glow = self.glow_at(at, which);
            glow.live.opacity *= ((score - next) / LIGHT_SOFT).clamp(0.0, 1.0);
            self.lamp_pieces.push(glow);
        }
        self.out.clear();
        self.of.clear();
        let wind = v.wind.map(|w| w * self.wind_times);
        let burning = self.firsts.iter().chain(&self.standing).chain(&self.loose);
        let mut fire_sprites = 0;
        // The glows come last, in the order of `lamp_lit`.
        let first_glow =
            self.firsts.len() + self.standing.len() + self.loose.len() + self.idle_pieces.len();
        self.glow_ranks.clear();
        for (n, (p, idle)) in burning
            .map(|p| (p, false))
            .chain(self.idle_pieces.iter().map(|p| (p, true)))
            .chain(self.lamp_pieces.iter().map(|p| (p, true)))
            .enumerate()
        {
            let mut live = p.live;
            let i = usize::from(live.entry);
            if !entries[i].loops {
                live.age = (self.now - p.born) as f32;
            }
            (live.tint, live.opacity) = match p.tint {
                Tint::GreySmoke => smokes[0],
                Tint::BlackSmoke => smokes[1],
                Tint::WhiteSteam => smokes[2],
                Tint::Plain => (live.tint, live.opacity),
                Tint::Ground => ([1.0; 3], 1.0),
            };
            let share = (p.part, p.thick);
            if let Some((mut sprite, px)) = live.drawn(&entries[i], limits[i], share, eye, wind, v)
            {
                let glow = n.checked_sub(first_glow);
                if glow.is_some() {
                    sprite.colour[3] *= self.glow_cover;
                    sprite = sprite.fade_m(self.glow_depth[1]);
                }
                self.out.push(sprite);
                self.of.push((p.worth, px));
                fire_sprites += usize::from(!idle);
                if let Some(rank) = glow {
                    self.glow_ranks.push((self.out.len() - 1, rank));
                }
            }
        }
        let screen = v.viewport[0] * v.viewport[1];
        let budget = self.share * fill * screen;
        let mut left = most.min((self.share * SPRITE_CAPACITY as f32) as usize);
        self.px = 0.0;
        // What burns first; what works gets what that leaves, by a line of its own.
        let glows = self.out.len() - self.glow_ranks.len();
        for part_of in [0..fire_sprites, fire_sprites..glows] {
            let line = self.line(&self.of[part_of.clone()], budget - self.px, left as f32);
            for i in part_of {
                let (worth, px) = self.of[i];
                let s = &mut self.out[i];
                let part = kept(line, worth);
                if part <= 0.0 || left == 0 {
                    s.anim[0] = -1.0;
                    continue;
                }
                left -= 1;
                s.pos_scale[3] *= part.sqrt();
                self.px += px * part;
            }
        }
        // The glows are not thinned by the fill: a lit lamp shows its glow. Only the sprite count can end them, and
        // then the lamps without one give up their light too.
        for (k, &(i, rank)) in self.glow_ranks.iter().enumerate() {
            if left == 0 {
                for &(j, _) in &self.glow_ranks[k..] {
                    self.out[j].anim[0] = -1.0;
                }
                self.lamp_lit.truncate(rank);
                break;
            }
            left -= 1;
            self.px += self.of[i].1;
        }
        let out = &self.out;
        self.glow_ranks.retain(|&(i, _)| out[i].anim[0] >= 0.0);
        self.out.retain(|s| s.anim[0] >= 0.0);
        self.lit_screens = pick_lights(
            &self.glows,
            (&mut self.scored, &mut self.lit),
            (self.max_lights, self.light_share * light),
            v,
        );
    }

    /// The line at which all that is kept covers `budget` pixels and is `most` pieces at most.
    fn line(&self, of: &[(f32, f32)], budget: f32, most: f32) -> f32 {
        let mut bins = [(0.0f32, 0.0f32); BINS];
        for &(worth, px) in of {
            let b = &mut bins[((worth * BINS as f32) as usize).min(BINS - 1)];
            *b = (b.0 + px, b.1 + 1.0);
        }
        let over = |line: f32| {
            let (mut px, mut n) = (0.0, 0.0);
            for (i, b) in bins.iter().enumerate() {
                // The lower edge of the step: never less than there is.
                let part = kept(line, i as f32 / BINS as f32);
                px += b.0 * part;
                n += if part > 0.0 { b.1 } else { 0.0 };
            }
            px > budget || n > most
        };
        let (mut low, mut high) = (0.0, 1.0 + SOFT);
        if !over(high) {
            return high;
        }
        for _ in 0..16 {
            let mid = 0.5 * (low + high);
            if over(mid) {
                high = mid;
            } else {
                low = mid;
            }
        }
        low
    }

    /// The sprites of the frame and the pixels they cover.
    pub(super) fn sprites(&self) -> (&[SpriteInstance], f32) {
        (&self.out, self.px)
    }

    pub(super) fn lights(&self) -> &[FxLight] {
        &self.lit
    }

    /// The lamps of working buildings, nearest to the middle of the screen first.
    pub(super) fn lamps(&self) -> &[FxLight] {
        &self.lamp_lit
    }

    /// How many sprites at the end of [`Fires::sprites`] are glows of lamps past the first `room` of [`Fires::lamps`].
    pub(super) fn glows_past(&self, room: usize) -> usize {
        self.glow_ranks.iter().filter(|g| g.1 >= room).count()
    }

    /// The screens the lights cover.
    pub(super) fn light_screens(&self) -> f32 {
        self.lit_screens
    }
}

/// The glows nearest to the middle of the screen, `most` of them within `screens`. One goes dark before another
/// takes its place, and when they cover too much all of them are smaller.
fn pick_lights(
    glows: &[FxLight],
    (scored, lit): (&mut Vec<(f32, u16)>, &mut Vec<FxLight>),
    (most, screens): (usize, f32),
    v: &SpriteView,
) -> f32 {
    lit.clear();
    scored.clear();
    let mut total = 0.0;
    for (i, l) in glows.iter().enumerate() {
        let c = v.view_proj * Vec3::from_slice(&l.pos_radius[..3]).extend(1.0);
        if c.w > 0.05 {
            let score = 1.0 - (c.x.abs().max(c.y.abs()) / c.w) / 1.4;
            if score > 0.0 {
                scored.push((score, i as u16));
            }
        }
    }
    scored.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let next = scored.get(most).map_or(0.0, |s| s.0);
    let size = (v.viewport[0] as u32, v.viewport[1] as u32);
    let screen = v.viewport[0] * v.viewport[1];
    for &(score, i) in scored.iter().take(most) {
        let bright = ((score - next) / LIGHT_SOFT).clamp(0.0, 1.0) * v.weight;
        let mut l = glows[usize::from(i)];
        for c in &mut l.light[..3] {
            *c *= bright;
        }
        total += l.fill_px(v.view_proj, size) / screen;
        lit.push(l);
    }
    // Again when that was not enough: of a light that reaches over the edge of the screen only the part beyond it goes
    // at first.
    for _ in 0..8 {
        if total <= screens {
            break;
        }
        let smaller = 0.995 * (screens / total).sqrt();
        total = 0.0;
        for l in &mut *lit {
            l.pos_radius[3] *= smaller;
            total += l.fill_px(v.view_proj, size) / screen;
        }
    }
    total.min(screens)
}

/// The pieces `g` lets go in `(from, now]` round `foot` (within `around`, `big` times the size, from what moves with
/// `vel`): the moments and the numbers of each are its own, whatever the frames are. `there` is how much there is of it
/// at a moment, and how thick.
fn give(
    g: &Gives,
    (seed, nth): (u64, usize),
    (foot, around, big, vel): (Vec3, f32, f32, Vec3),
    (from, now): (f64, f64),
    there: &dyn Fn(f64) -> (f32, f32),
    list: &mut Vec<Piece>,
) {
    if g.per_s <= 0.0 {
        return;
    }
    // After a long frame only what is still in the air.
    let from = from.max(now - f64::from(g.time_s));
    let each = 1.0 / f64::from(g.per_s);
    let phase = f64::from(Dice::of(seed, nth, 0).next());
    let first = (from / each - phase).floor() as i64 + 1;
    let last = (now / each - phase).floor() as i64;
    for k in first..=last {
        let born = (k as f64 + phase) * each;
        let mut dice = Dice::of(seed, nth, k as u32);
        let (share, thick) = there(born);
        let worth = dice.next();
        let part = kept_of(share, worth);
        if part <= 0.0 || list.len() == list.capacity() {
            continue;
        }
        let turn = dice.next() * std::f32::consts::TAU;
        let out = dice.next().sqrt() * around;
        let way = dice.next() * std::f32::consts::TAU;
        let speed = dice.next() * g.spread_mps;
        // Where it was when it let go.
        let start = foot - vel * (now - born) as f32;
        list.push(Piece {
            born,
            live: Live {
                entry: g.entry,
                start: start + Vec3::new(turn.cos(), 0.0, turn.sin()) * out,
                vel: Vec3::new(
                    way.cos() * speed,
                    g.rise_mps * (0.8 + 0.2 * dice.next()),
                    way.sin() * speed,
                ),
                gravity: g.gravity,
                drag: g.drag,
                drift: g.drift,
                floor: f32::MIN,
                length_m: 0.0,
                axis: Vec3::Y,
                age: 0.0,
                life: g.time_s,
                scale: g.size * big * (0.8 + 0.4 * dice.next()),
                pull_m: 0.0,
                source: ([foot.x, foot.z], 0),
                tint: [1.0; 3],
                opacity: 1.0,
                own: dice.next(),
                grow: g.grow,
                dead: false,
            },
            worth: PIECES_FROM + (1.0 - PIECES_FROM) * worth,
            part,
            thick,
            tint: g.tint,
        });
    }
}
