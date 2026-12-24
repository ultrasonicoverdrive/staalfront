//! The clips of the infantry (WP11.13c): the poses of `assets/design/infantry_clips_v6.ron` solved into the turns of the
//! bones, one key per baked frame. `docs/rules/infantry_v6.md`.
//!
//! A pose says where the hips, the feet and the rifle are and how far the chest and the head are turned; the legs bend to
//! reach the feet and the arms to reach the rifle (two bones, the law of cosines), so a planted boot stays planted and the
//! hands stay on the rifle. `walk` is made from the numbers of a gait, the other clips from key poses.
//!
//! Only `+ - * /` and `sqrt` on `f64` (no `sin`, `cos`, `powi`, no fused multiply), so the bytes are the same on every
//! platform. A turn is written as twice the tangent of half its angle, which needs none of them.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::config::Does;
use super::rig::{Skeleton, bone};
use super::{V, cross, dot, unit};
use crate::kit::P;
use crate::paint::out::{SkinChannel, SkinClip, SkinKeys};

/// The shipped file.
pub const CLIPS_RON: &str = include_str!("../../../../../assets/design/infantry_clips_v6.ron");

/// Frames a second the engine bakes a clip at (`sf_render::skin::BAKE_FPS`, pinned by a test): a key per frame, so every
/// baked row is a solved pose.
pub const FPS: i32 = 30;

/// The names the engine plays (`sf_render::anim::CLIP_NAMES`, pinned by a test), in the order of the file.
pub const NAMES: [&str; 4] = ["idle", "walk", "fire", "die"];

/// The limbs: top, bend and end.
pub const LIMBS: [[&str; 3]; 4] = [
    ["shoulder_l", "elbow_l", "hand_l"],
    ["shoulder_r", "elbow_r", "hand_r"],
    ["hip_l", "knee_l", "ankle_l"],
    ["hip_r", "knee_r", "ankle_r"],
];

/// How hard the bend of a limb is held where the stance has it, against the push of a pose (`knee_l`): the scale of that
/// field, stated in the file.
const POLE: f64 = 300.0;

/// How the pose before a key goes over into it.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum Ease {
    #[default]
    Smooth,
    In,
    Out,
    Linear,
}

impl Ease {
    fn at(self, t: f64) -> f64 {
        match self {
            Ease::Smooth => smooth(t),
            Ease::In => t * t,
            Ease::Out => t * (2.0 - t),
            Ease::Linear => t,
        }
    }
}

macro_rules! pose {
    (places: $($p:ident),*; turns: $($t:ident),*; shares: $($s:ident),*; roll: $r:ident) => {
        /// A pose as the file writes it: differences from the stance. The fields are explained at the top of the file.
        #[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
        #[serde(deny_unknown_fields, default)]
        pub struct Pose {
            $(pub $p: P,)*
            $(pub $t: P,)*
            $(pub $s: i32,)*
            pub $r: i32,
        }

        /// A pose between two of the file: mm, thousandths of a turn, and shares of one.
        #[derive(Clone, Debug, Default)]
        struct Targets {
            $($p: V,)*
            $($t: V,)*
            $($s: f64,)*
            $r: f64,
        }

        impl Pose {
            fn targets(&self) -> Targets {
                Targets {
                    $($p: self.$p.map(f64::from),)*
                    $($t: self.$t.map(f64::from),)*
                    $($s: f64::from(self.$s) / 1000.0,)*
                    $r: f64::from(self.$r),
                }
            }

            fn check(&self) -> Result<(), String> {
                $(if self.$p.iter().any(|v| !(-2000..=2000).contains(v)) {
                    return Err(format!("{}: {:?} is over 2 m", stringify!($p), self.$p));
                })*
                $(if self.$t.iter().any(|v| !(-20_000..=20_000).contains(v)) {
                    return Err(format!("{}: {:?} must be within 20000", stringify!($t), self.$t));
                })*
                $(if !(0..=1000).contains(&self.$s) {
                    return Err(format!("{}: {} must be 0 to 1000", stringify!($s), self.$s));
                })*
                if !(-20_000..=20_000).contains(&self.$r) {
                    return Err(format!("{}: {} must be within 20000", stringify!($r), self.$r));
                }
                Ok(())
            }
        }

        impl Targets {
            fn mix(&self, to: &Self, t: f64) -> Self {
                Self {
                    $($p: mix(self.$p, to.$p, t),)*
                    $($t: mix(self.$t, to.$t, t),)*
                    $($s: self.$s + (to.$s - self.$s) * t,)*
                    $r: self.$r + (to.$r - self.$r) * t,
                }
            }
        }
    };
}

pose! {
    places: pelvis, foot_l, foot_r, knee_l, knee_r, rifle, rifle_aim, hand_l, hand_r, elbow_l, elbow_r, swing_l, slide;
    turns: pelvis_turn, chest_turn, head_turn, foot_l_turn, foot_r_turn;
    shares: dropped, free_l, free_r;
    roll: rifle_roll
}

/// A key pose.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub at: i32,
    #[serde(default)]
    pub ease: Ease,
    pub pose: Pose,
}

/// A clip of key poses.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keyed {
    pub ms: i32,
    pub keys: Vec<Key>,
}

/// The jog. The fields are explained in the file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Walk {
    pub ms: i32,
    pub stance: i32,
    pub travel_mm: i32,
    pub front_mm: i32,
    pub track_mm: i32,
    pub toe_mm: i32,
    pub heel_from: i32,
    pub heel_up: i32,
    pub lift_mm: i32,
    pub swing_pitch: i32,
    pub swing_peak: i32,
    pub hip_fwd_mm: i32,
    pub hip_drop_mm: i32,
    pub bob_mm: i32,
    pub sway_mm: i32,
    pub hip_yaw: i32,
    pub hip_lean: i32,
    pub lean: i32,
    pub head_lean: i32,
    pub nod: i32,
    pub chest_twist: i32,
    pub chest_yaw: i32,
    pub chest_roll: i32,
}

/// What the arms and the thing they hold do in the jog. The fields are explained in the file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Carry {
    pub rifle: P,
    pub rifle_aim: P,
    #[serde(default)]
    pub bob_mm: i32,
    #[serde(default)]
    pub rifle_swing: P,
    #[serde(default)]
    pub hand_l: P,
    #[serde(default)]
    pub swing_l: P,
    /// How far a gear that rolls turns in one cycle, thousandths of a turn: a whole number of eighths.
    #[serde(default)]
    pub roll: i32,
}

/// Where what he held comes to lie when he has let go, beside where the rifle does.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Lie {
    pub at: P,
    pub aim: P,
    pub roll: i32,
}

/// How a role moves what it carries. The fields are explained in the file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hold {
    /// The left hand holds nothing: it goes with the chest and swings in the jog.
    #[serde(default)]
    pub loose_l: bool,
    /// What he holds stands on the ground: it does not go with his chest and he does not drop it.
    #[serde(default)]
    pub stands: bool,
    pub carry: Carry,
    #[serde(default)]
    pub lie: Lie,
    /// How far from where the others fall he comes down, mm: two men of a file do not fall in one pile.
    #[serde(default)]
    pub thrown: P,
    /// Clips of his own in place of the shared ones.
    #[serde(default)]
    pub idle: Option<Keyed>,
    #[serde(default)]
    pub walk: Option<Walk>,
    #[serde(default)]
    pub fire: Option<Keyed>,
}

impl Walk {
    /// The speed the planted boot goes back at, m/s: the ground speed the clip fits at rate 1.
    pub fn speed(&self) -> f64 {
        f64::from(self.travel_mm) * 1000.0 / (f64::from(self.stance) * f64::from(self.ms))
    }
}

/// The clip file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clips {
    pub idle: Keyed,
    pub walk: Walk,
    pub fire: Keyed,
    pub die: Keyed,
    pub holds: BTreeMap<String, Hold>,
}

/// The clips of one hold ([`Clips::of`]).
#[derive(Clone, Debug)]
pub struct Moves {
    pub idle: Keyed,
    pub walk: Walk,
    pub fire: Keyed,
    pub die: Keyed,
    pub loose_l: bool,
    pub stands: bool,
    pub carry: Carry,
    pub lie: Lie,
    pub thrown: P,
}

impl Clips {
    /// The clips of a man with this hold.
    ///
    /// # Errors
    /// A hold that is none.
    pub fn of(&self, hold: &str) -> Result<Moves, String> {
        let h = self
            .holds
            .get(hold)
            .ok_or_else(|| format!("holds: no `{hold}`"))?;
        Ok(Moves {
            idle: h.idle.clone().unwrap_or_else(|| self.idle.clone()),
            walk: h.walk.clone().unwrap_or_else(|| self.walk.clone()),
            fire: h.fire.clone().unwrap_or_else(|| self.fire.clone()),
            die: self.die.clone(),
            loose_l: h.loose_l,
            stands: h.stands,
            carry: h.carry.clone(),
            lie: h.lie,
            thrown: h.thrown,
        })
    }

    /// Parse and check a file.
    ///
    /// # Errors
    /// What is wrong with it, naming the field.
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: Clips = ron::from_str(text).map_err(|e| e.to_string())?;
        for (name, k, loops) in [
            ("idle", &c.idle, true),
            ("fire", &c.fire, false),
            ("die", &c.die, false),
        ] {
            check_keyed(k, loops).map_err(|e| format!("{name}.{e}"))?;
        }
        check_walk(&c.walk).map_err(|e| format!("walk.{e}"))?;
        for (name, h) in &c.holds {
            check_hold(h).map_err(|e| format!("holds.{name}.{e}"))?;
        }
        Ok(c)
    }

    /// The shipped file.
    ///
    /// # Panics
    /// When it does not parse (a test pins it).
    pub fn shipped() -> Self {
        Self::parse(CLIPS_RON)
            .unwrap_or_else(|e| panic!("assets/design/infantry_clips_v6.ron: {e}"))
    }
}

impl Moves {
    /// The shared fall as this man has it: all of him goes `thrown` further while he lets go of what he holds. What
    /// stands on the ground stays there, from the blow on.
    fn fall(&self, mut t: Targets) -> Targets {
        let far = by(self.thrown.map(f64::from), t.dropped);
        let blow = t.pelvis[0];
        for at in [
            &mut t.pelvis,
            &mut t.foot_l,
            &mut t.foot_r,
            &mut t.hand_l,
            &mut t.hand_r,
        ] {
            *at = plus(*at, far);
        }
        if self.stands {
            // The blow opens his hands: they go back with him, twice as far as his hips.
            let back = 2.0 * blow * (1.0 - t.dropped);
            (t.free_l, t.free_r) = (1.0, 1.0);
            t.hand_l[0] += back;
            t.hand_r[0] += back;
            (t.rifle, t.rifle_aim, t.rifle_roll, t.dropped) = ([0.0; 3], [0.0; 3], 0.0, 0.0);
        }
        t
    }

    /// The frames of a clip of [`NAMES`]; it has one key more.
    pub fn frames(&self, clip: usize) -> i32 {
        [self.idle.ms, self.walk.ms, self.fire.ms, self.die.ms][clip] * FPS / 1000
    }

    /// The solved pose of a clip at a frame. `tip` is where the barrel ends in the stance.
    pub fn solve(&self, s: &Skeleton, tip: P, clip: usize, frame: i32) -> Solved {
        let ms = f64::from(frame) * 1000.0 / f64::from(FPS);
        let t = match clip {
            0 => keyed(&self.idle, ms),
            // The last frame of the loop is the first one, not nearly.
            1 => walk(
                self,
                s,
                f64::from(frame % self.frames(1)) / f64::from(self.frames(1)),
            ),
            2 => keyed(&self.fire, ms),
            _ => self.fall(keyed(&self.die, ms)),
        };
        let mut o = solve(s, tip, &t, self);
        if clip == 1 {
            let on = o.turn[bone("rifle")];
            // Not back to 0 at the end: there it has turned by a whole number of eighths, and looks the same.
            let share =
                f64::from(self.carry.roll) / 1000.0 * f64::from(frame) / f64::from(self.frames(1));
            for (i, _) in s.gear.iter().enumerate().filter(|g| *g.1 == Does::Rolls) {
                o.turn[super::rig::BONES.len() + i] = times(on, rolled(share));
            }
        }
        o
    }
}

/// A man of a file with all that moves him.
#[derive(Clone, Debug)]
pub struct Man {
    pub skeleton: Skeleton,
    /// Where what he holds ends in the stance.
    pub tip: P,
    pub moves: Moves,
    /// How far he is behind in each clip of [`NAMES`], ms.
    pub late: [i32; 4],
}

impl Man {
    fn late(&self, clip: usize) -> i32 {
        self.late[clip] * FPS / 1000
    }

    /// His pose at a frame of the clip of the file. In a loop he is as much further on in his own round; in a clip that
    /// ends he starts later, and stands or lies still when he is done.
    pub fn at(&self, clip: usize, frame: i32) -> Solved {
        let (late, frames) = (self.late(clip), self.moves.frames(clip));
        let own = if clip > 1 {
            (frame - late).clamp(0, frames)
        } else if late == 0 {
            frame
        } else {
            (frame + late) % frames
        };
        self.moves.solve(&self.skeleton, self.tip, clip, own)
    }
}

/// The frames of a clip of a file: the longest of its men.
///
/// # Errors
/// Two men whose loops are not equally long.
pub fn frames(men: &[Man], clip: usize) -> Result<i32, String> {
    let of = |m: &Man| m.moves.frames(clip) + if clip > 1 { m.late(clip) } else { 0 };
    let most = men.iter().map(of).max().unwrap_or(0);
    if clip < 2 && men.iter().any(|m| of(m) != most) {
        return Err(format!(
            "{}: the two men of a file need loops of one length",
            NAMES[clip]
        ));
    }
    Ok(most)
}

/// The four clips of a file as the writer wants them: a turn of every bone and the place of the roots, the rifles and the
/// gear that slides, each in the frame of the bone it hangs on. The second man's bones come after the first one's, and
/// his root hangs on the first one's (a skin has one root), which never turns. A file without a weapon has no `fire`.
///
/// # Errors
/// As [`frames`].
pub fn baked(men: &[Man], armed: bool) -> Result<Vec<SkinClip>, String> {
    let mut out = Vec::new();
    for (clip, name) in NAMES.iter().enumerate() {
        if !armed && *name == "fire" {
            continue;
        }
        let last = frames(men, clip)?;
        let poses: Vec<Vec<Solved>> = men
            .iter()
            .map(|m| (0..=last).map(|f| m.at(clip, f)).collect())
            .collect();
        let (mut turns, mut places, mut first) = (Vec::new(), Vec::new(), 0);
        for (man, own) in men.iter().zip(&poses) {
            let s = &man.skeleton;
            // The bone it hangs on at a frame: its place and turn.
            let on = |f: usize, b: usize| match s.parent[b] {
                Some(up) => Some((own[f].at[up], own[f].turn[up])),
                None if first > 0 => Some((poses[0][f].at[0], poses[0][f].turn[0])),
                None => None,
            };
            let own_turn = |f: usize, b: usize| -> [f32; 4] {
                let turn = own[f].turn[b];
                on(f, b)
                    .map_or(turn, |(_, t)| times(back(t), turn))
                    .map(|v| v as f32)
            };
            let own_place = |f: usize, b: usize| -> [f32; 3] {
                let at = own[f].at[b];
                on(f, b)
                    .map_or(at, |(from, t)| turned(back(t), minus(at, from)))
                    .map(|v| (v / 1000.0) as f32)
            };
            turns.extend((0..s.at.len()).map(|b| SkinChannel {
                joint: first + b,
                keys: SkinKeys::Turn((0..own.len()).map(|f| own_turn(f, b)).collect()),
            }));
            let slides = s
                .gear
                .iter()
                .enumerate()
                .filter(|g| *g.1 == Does::Slides)
                .map(|(i, _)| super::rig::BONES.len() + i);
            let placed = ["root", "rifle"].map(bone).into_iter().chain(slides);
            places.extend(placed.map(|b| SkinChannel {
                joint: first + b,
                keys: SkinKeys::Place((0..own.len()).map(|f| own_place(f, b)).collect()),
            }));
            first += s.at.len();
        }
        out.push(SkinClip {
            name: (*name).into(),
            // The engine asks for row `i` at `i as f32 / 30.0`: the same division, so a row falls on its key.
            times: (0..=last).map(|f| f as f32 / FPS as f32).collect(),
            channels: turns.into_iter().chain(places).collect(),
        });
    }
    Ok(out)
}

fn check_ms(ms: i32) -> Result<(), String> {
    if (100..=10_000).contains(&ms) && ms % 100 == 0 {
        Ok(())
    } else {
        Err(format!("ms: {ms} must be 100 to 10000 in steps of 100"))
    }
}

fn check_keyed(k: &Keyed, loops: bool) -> Result<(), String> {
    check_ms(k.ms)?;
    if k.keys.len() < 2 {
        return Err(format!("keys: {}, want 2 or more", k.keys.len()));
    }
    for (i, key) in k.keys.iter().enumerate() {
        key.pose
            .check()
            .map_err(|e| format!("keys[{i}].pose.{e}"))?;
        if i > 0 && key.at <= k.keys[i - 1].at {
            return Err(format!(
                "keys[{i}].at: {} does not come after {}",
                key.at,
                k.keys[i - 1].at
            ));
        }
    }
    let last = k.keys.len() - 1;
    if k.keys[0].at != 0 {
        return Err(format!("keys[0].at: {} must be 0", k.keys[0].at));
    }
    if k.keys[last].at != k.ms {
        return Err(format!(
            "keys[{last}].at: {} must be the end, {}",
            k.keys[last].at, k.ms
        ));
    }
    if loops && k.keys[last].pose != k.keys[0].pose {
        return Err(format!(
            "keys[{last}].pose: a loop ends on the pose it starts with"
        ));
    }
    Ok(())
}

fn check_walk(w: &Walk) -> Result<(), String> {
    check_ms(w.ms)?;
    for (name, v, lo, hi) in [
        ("stance", w.stance, 100, 900),
        ("travel_mm", w.travel_mm, 1, 2000),
        ("front_mm", w.front_mm, 0, 1000),
        ("track_mm", w.track_mm, 0, 400),
        ("toe_mm", w.toe_mm, 0, 400),
        ("heel_from", w.heel_from, 0, 999),
        ("heel_up", w.heel_up, 0, 4000),
        ("lift_mm", w.lift_mm, 0, 800),
        ("swing_pitch", w.swing_pitch, 0, 4000),
        ("swing_peak", w.swing_peak, 1, 999),
        ("hip_fwd_mm", w.hip_fwd_mm, -300, 300),
        ("hip_drop_mm", w.hip_drop_mm, 0, 500),
        ("bob_mm", w.bob_mm, 0, 200),
        ("sway_mm", w.sway_mm, 0, 200),
        ("hip_yaw", w.hip_yaw, -1000, 1000),
        ("hip_lean", w.hip_lean, -1000, 1000),
        ("lean", w.lean, -1000, 1000),
        ("head_lean", w.head_lean, -1000, 1000),
        ("nod", w.nod, -1000, 1000),
        ("chest_twist", w.chest_twist, -1000, 1000),
        ("chest_yaw", w.chest_yaw, -1000, 1000),
        ("chest_roll", w.chest_roll, -1000, 1000),
    ] {
        if !(lo..=hi).contains(&v) {
            return Err(format!("{name}: {v} must be {lo} to {hi}"));
        }
    }
    Ok(())
}

fn check_hold(h: &Hold) -> Result<(), String> {
    for (name, k, loops) in [("idle", &h.idle, true), ("fire", &h.fire, false)] {
        if let Some(k) = k {
            check_keyed(k, loops).map_err(|e| format!("{name}.{e}"))?;
        }
    }
    if let Some(w) = &h.walk {
        check_walk(w).map_err(|e| format!("walk.{e}"))?;
    }
    let c = &h.carry;
    if !(0..=200).contains(&c.bob_mm) {
        return Err(format!("carry.bob_mm: {} must be 0 to 200", c.bob_mm));
    }
    if !(0..=4000).contains(&c.roll) || c.roll % 125 != 0 {
        return Err(format!(
            "carry.roll: {} must be 0 to 4000 in eighths of a turn (125)",
            c.roll
        ));
    }
    if !(-20_000..=20_000).contains(&h.lie.roll) {
        return Err(format!("lie.roll: {} must be within 20000", h.lie.roll));
    }
    for (name, v) in [
        ("carry.rifle", c.rifle),
        ("carry.rifle_aim", c.rifle_aim),
        ("carry.rifle_swing", c.rifle_swing),
        ("carry.hand_l", c.hand_l),
        ("carry.swing_l", c.swing_l),
        ("lie.at", h.lie.at),
        ("lie.aim", h.lie.aim),
        ("thrown", h.thrown),
    ] {
        if v.iter().any(|v| !(-2000..=2000).contains(v)) {
            return Err(format!("{name}: {v:?} is over 2 m"));
        }
    }
    Ok(())
}

// ---- Turns and shapes ----------------------------------------------------------------------

/// A turn: a unit quaternion, x y z w.
type Turn = [f64; 4];

const STILL: Turn = [0.0, 0.0, 0.0, 1.0];

fn plus(a: V, b: V) -> V {
    [0, 1, 2].map(|k| a[k] + b[k])
}

fn minus(a: V, b: V) -> V {
    [0, 1, 2].map(|k| a[k] - b[k])
}

fn by(a: V, f: f64) -> V {
    a.map(|v| v * f)
}

fn mix(a: V, b: V, t: f64) -> V {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

fn whole(q: Turn) -> Turn {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    q.map(|v| v / l)
}

/// First `b`, then `a`.
fn times(a: Turn, b: Turn) -> Turn {
    let [x, y, z, w] = a;
    let [p, q, r, s] = b;
    [
        w * p + x * s + y * r - z * q,
        w * q - x * r + y * s + z * p,
        w * r + x * q - y * p + z * s,
        w * s - x * p - y * q - z * r,
    ]
}

fn back(q: Turn) -> Turn {
    [-q[0], -q[1], -q[2], q[3]]
}

fn turned(q: Turn, v: V) -> V {
    let u = [q[0], q[1], q[2]];
    let t = by(cross(u, v), 2.0);
    plus(plus(v, by(t, q[3])), cross(u, t))
}

/// The turn about `axis` (a unit vector) by `t` thousandths.
fn about(axis: V, t: f64) -> Turn {
    let [x, y, z] = by(axis, t / 2000.0);
    whole([x, y, z, 1.0])
}

/// A (roll, yaw, pitch) of the file: the pitch in the figure's frame, the yaw about the pitched body, then the roll.
fn turn(t: V) -> Turn {
    let (roll, yaw, pitch) = (
        about([1.0, 0.0, 0.0], t[0]),
        about([0.0, 1.0, 0.0], t[1]),
        about([0.0, 0.0, 1.0], t[2]),
    );
    times(times(pitch, yaw), roll)
}

/// The least turn that takes the direction of `a` to that of `b` (not opposite).
fn arc(a: V, b: V) -> Turn {
    let (a, b) = (unit(a), unit(b));
    let [x, y, z] = cross(a, b);
    whole([x, y, z, 1.0 + dot(a, b)])
}

/// The turn of a wheel that has rolled `share` of a turn towards +X: by whole eighths, and between two of them as a turn
/// is mixed anywhere here. An eighth has a sine and cosine that need only a root.
fn rolled(share: f64) -> Turn {
    let half = 0.5f64.sqrt();
    let eighth = [
        0.0,
        0.0,
        -((1.0 - half) / 2.0).sqrt(),
        ((1.0 + half) / 2.0).sqrt(),
    ];
    let whole_ones = (share * 8.0).floor();
    let mut q = STILL;
    for _ in 0..whole_ones as i32 {
        q = times(eighth, q);
    }
    times(between(STILL, eighth, share * 8.0 - whole_ones), q)
}

/// The turn a share `t` of the way from `a` to `b`, the short way round.
fn between(a: Turn, b: Turn, t: f64) -> Turn {
    let same = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let sign = if same < 0.0 { -1.0 } else { 1.0 };
    whole([0, 1, 2, 3].map(|k| a[k] + (b[k] * sign - a[k]) * t))
}

fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// 1 at 0, -1 at a half, 1 again at 1, and round again: a cosine made of two smooth steps.
fn wave(p: f64) -> f64 {
    let p = p - p.floor();
    let t = if p < 0.5 { 2.0 * p } else { 2.0 - 2.0 * p };
    1.0 - 2.0 * smooth(t)
}

// ---- Poses -----------------------------------------------------------------------------------

fn keyed(k: &Keyed, ms: f64) -> Targets {
    let next = k
        .keys
        .iter()
        .position(|key| f64::from(key.at) > ms)
        .unwrap_or(k.keys.len());
    let from = &k.keys[next.max(1) - 1];
    let Some(to) = k.keys.get(next) else {
        return from.pose.targets();
    };
    let t = (ms - f64::from(from.at)) / f64::from(to.at - from.at);
    from.pose.targets().mix(&to.pose.targets(), to.ease.at(t))
}

/// One foot at the phase `u` (0 to 1, 0 where it lands): how far the ankle is ahead of the origin and above where it
/// stands in the stance, and the pitch of the boot. `ankle` is the height of the ankle in the stance.
///
/// On the ground the boot stands flat and then rolls off over its tip, which goes back at the speed of the ground all
/// the while; in the air it leaves and lands with that same speed, so nothing skids.
fn foot(w: &Walk, ankle: f64, u: f64) -> (f64, f64, f64) {
    let share = |v: i32| f64::from(v) / 1000.0;
    let (stance, front, travel) = (
        share(w.stance),
        f64::from(w.front_mm),
        f64::from(w.travel_mm),
    );
    let (heel_up, swing) = (f64::from(w.heel_up), f64::from(w.swing_pitch));
    let (x, y, pitch) = if u < stance {
        let s = u / stance;
        let off = (s - share(w.heel_from)) / (1.0 - share(w.heel_from));
        (front - travel * s, 0.0, -heel_up * smooth(off.max(0.0)))
    } else {
        let v = (u - stance) / (1.0 - stance);
        let (v2, v3) = (v * v, v * v * v);
        // How far the ground goes in the time of the swing: the slope at both ends.
        let slope = -travel / stance * (1.0 - stance);
        let x = (2.0 * v3 - 3.0 * v2 + 1.0) * (front - travel)
            + (v3 - 2.0 * v2 + v) * slope
            + (3.0 * v2 - 2.0 * v3) * front
            + (v3 - v2) * slope;
        // Highest (1) a third into the swing, set down softly.
        let up = 6.75 * v * (1.0 - v) * (1.0 - v);
        let peak = share(w.swing_peak);
        let pitch = if v < peak {
            -heel_up + (heel_up - swing) * smooth(v / peak)
        } else {
            -swing * (1.0 - smooth((v - peak) / (1.0 - peak)))
        };
        (x, f64::from(w.lift_mm) * up, pitch)
    };
    let tip = [f64::from(w.toe_mm), -ankle, 0.0];
    let r = turned(turn([0.0, 0.0, pitch]), tip);
    (x + tip[0] - r[0], y + tip[1] - r[1], pitch)
}

/// The jog at the phase `p`: the right foot lands at 0, the left half a cycle later.
fn walk(m: &Moves, s: &Skeleton, p: f64) -> Targets {
    let (w, c) = (&m.walk, &m.carry);
    let n = |v: i32| f64::from(v);
    let middle = n(w.stance) / 2000.0;
    // 1 in the middle of a step, when the weight is on the bent leg; 1 over the right foot; 1 with the right foot ahead.
    let (low, side, ahead) = (wave(2.0 * (p - middle)), wave(p - middle), wave(p));
    let one = |ankle: &str, off: f64, track: f64| -> (V, V) {
        // Seen from where he stands in his file.
        let at = minus(s.point(bone(ankle)), s.origin.map(f64::from));
        let u = p + off;
        let (x, y, pitch) = foot(w, at[1], u - u.floor());
        ([x - at[0], y, track - at[2]], [0.0, 0.0, pitch])
    };
    let (foot_r, foot_r_turn) = one("ankle_r", 0.0, n(w.track_mm));
    let (foot_l, foot_l_turn) = one("ankle_l", 0.5, -n(w.track_mm));
    Targets {
        pelvis: [
            n(w.hip_fwd_mm),
            -n(w.hip_drop_mm) - n(w.bob_mm) * low,
            n(w.sway_mm) * side,
        ],
        pelvis_turn: [0.0, n(w.hip_yaw) * ahead, -n(w.hip_lean)],
        chest_turn: [
            n(w.chest_roll) * side,
            n(w.chest_twist) - n(w.chest_yaw) * ahead,
            -n(w.lean) - n(w.nod) * low,
        ],
        head_turn: [0.0, 0.0, -n(w.head_lean)],
        // What he carries in the right hand goes with the left foot, a loose left hand with the right one.
        rifle: plus(
            plus(c.rifle.map(f64::from), [0.0, -n(c.bob_mm) * low, 0.0]),
            by(c.rifle_swing.map(f64::from), -ahead),
        ),
        rifle_aim: c.rifle_aim.map(f64::from),
        swing_l: plus(c.hand_l.map(f64::from), by(c.swing_l.map(f64::from), ahead)),
        foot_l,
        foot_l_turn,
        foot_r,
        foot_r_turn,
        ..Targets::default()
    }
}

/// Where every bone is and how it is turned, in the figure's frame (mm).
#[derive(Clone, Debug)]
pub struct Solved {
    pub at: Vec<V>,
    pub turn: Vec<Turn>,
    /// How far the end of a limb of [`LIMBS`] misses the place the pose asks for, because the limb is too short (or
    /// folded up), mm.
    pub miss: [f64; 4],
}

impl Solved {
    /// Where the point `p` of the stance, fixed to `bone`, is in this pose.
    pub fn carry(&self, s: &Skeleton, bone: usize, p: V) -> V {
        plus(
            self.at[bone],
            turned(self.turn[bone], minus(p, s.point(bone))),
        )
    }

    /// A direction of the stance as this pose turns it on `bone`.
    pub(super) fn turn_of(&self, bone: usize, v: V) -> V {
        turned(self.turn[bone], v)
    }

    /// Place a limb: its top at `root` on a body turned by `body`, its end at `target`, the bend where the stance has it
    /// (carried along with the body) and pushed by `push`. Returns the miss.
    fn limb(
        &mut self,
        s: &Skeleton,
        [top, mid, end]: [usize; 3],
        (root, body): (V, Turn),
        target: V,
        push: V,
    ) -> f64 {
        let (a, b, c) = (s.point(top), s.point(mid), s.point(end));
        let (ab, bc, ac) = (minus(b, a), minus(c, b), minus(c, a));
        let (l1, l2) = (dot(ab, ab).sqrt(), dot(bc, bc).sqrt());
        let to = minus(target, root);
        let far = dot(to, to).sqrt();
        // A guard on both sides: a limb is never quite straight nor quite folded, so the bend keeps its side.
        let d = far.max((l1 - l2).abs() + 1.0).min(l1 + l2 - 0.5);
        let u = unit(to);
        let cos = (l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d);
        let sin = (1.0 - cos * cos).max(0.0).sqrt();
        let bend = minus(ab, by(ac, dot(ab, ac) / dot(ac, ac)));
        let pole = plus(by(unit(turned(body, bend)), POLE), push);
        let pole = unit(minus(pole, by(u, dot(pole, u))));
        let first = plus(by(u, cos), by(pole, sin));
        self.at[top] = root;
        self.at[mid] = plus(root, by(first, l1));
        self.at[end] = plus(root, by(u, d));
        self.turn[top] = times(arc(turned(body, ab), first), body);
        let second = minus(self.at[end], self.at[mid]);
        self.turn[mid] = times(arc(turned(self.turn[top], bc), second), self.turn[top]);
        (far - d).abs()
    }
}

fn still(s: &Skeleton) -> Solved {
    let n = s.at.len();
    Solved {
        at: (0..n).map(|b| s.point(b)).collect(),
        turn: vec![STILL; n],
        miss: [0.0; 4],
    }
}

/// The stance with one arm reaching for `hand` instead, the hand in line with the forearm.
pub(super) fn reach(s: &Skeleton, limb: [usize; 3], hand: P, elbow: P) -> Solved {
    let mut o = still(s);
    let from = (s.point(limb[0]), STILL);
    o.limb(s, limb, from, hand.map(f64::from), elbow.map(f64::from));
    o.turn[limb[2]] = o.turn[limb[1]];
    o
}

fn solve(s: &Skeleton, tip: P, t: &Targets, m: &Moves) -> Solved {
    let mut o = still(s);
    let [root, pelvis, chest, head, rifle] = ["root", "pelvis", "chest", "head", "rifle"].map(bone);
    o.at[root] = plus(s.point(root), t.pelvis);
    o.at[pelvis] = plus(s.point(pelvis), t.pelvis);
    o.turn[pelvis] = turn(t.pelvis_turn);
    o.at[chest] = o.carry(s, pelvis, s.point(chest));
    o.turn[chest] = turn(t.chest_turn);
    o.at[head] = o.carry(s, chest, s.point(head));
    o.turn[head] = turn(t.head_turn);

    // The rifle goes with the chest, or lies where the pose says.
    let grip = s.point(rifle);
    let barrel = minus(tip.map(f64::from), grip);
    let lie = |v: P| by(v.map(f64::from), t.dropped);
    let aim = times(
        arc(barrel, plus(barrel, plus(t.rifle_aim, lie(m.lie.aim)))),
        about(
            unit(barrel),
            t.rifle_roll + f64::from(m.lie.roll) * t.dropped,
        ),
    );
    let [base, base_l, base_r] = s.base.map(|p| p.map(f64::from));
    let there = plus(m.lie.at.map(f64::from), m.thrown.map(f64::from));
    let ground = plus(plus(base, t.rifle), there);
    let (held, turn_held) = if m.stands {
        (plus(grip, t.rifle), aim)
    } else {
        (
            o.carry(s, chest, plus(grip, t.rifle)),
            times(o.turn[chest], aim),
        )
    };
    o.at[rifle] = mix(held, ground, t.dropped);
    o.turn[rifle] = between(turn_held, aim, t.dropped);
    for (i, does) in s.gear.iter().enumerate() {
        let b = super::rig::BONES.len() + i;
        let slide = if *does == Does::Slides {
            t.slide
        } else {
            [0.0; 3]
        };
        o.at[b] = o.carry(s, rifle, plus(s.point(b), slide));
        o.turn[b] = o.turn[rifle];
    }

    let limbs = LIMBS.map(|l| l.map(bone));
    for (i, down, free, elbow, loose, swing) in [
        (
            0,
            plus(base_l, t.hand_l),
            t.free_l,
            t.elbow_l,
            m.loose_l,
            t.swing_l,
        ),
        (
            1,
            plus(base_r, t.hand_r),
            t.free_r,
            t.elbow_r,
            false,
            [0.0; 3],
        ),
    ] {
        let [top, mid, end] = limbs[i];
        // A loose hand goes with the chest, one that holds with what it holds.
        let on = if loose { chest } else { rifle };
        let held = o.carry(s, on, plus(s.point(end), swing));
        let target = mix(held, down, free);
        let from = (o.carry(s, chest, s.point(top)), o.turn[chest]);
        o.miss[i] = o.limb(s, limbs[i], from, target, elbow);
        let own = if loose { 1.0 } else { free };
        o.turn[end] = between(o.turn[rifle], o.turn[mid], own);
    }
    for (i, ankle, boot, knee) in [
        (2, t.foot_l, t.foot_l_turn, t.knee_l),
        (3, t.foot_r, t.foot_r_turn, t.knee_r),
    ] {
        let [top, _, end] = limbs[i];
        let from = (o.carry(s, pelvis, s.point(top)), o.turn[pelvis]);
        o.miss[i] = o.limb(s, limbs[i], from, plus(s.point(end), ankle), knee);
        o.turn[end] = turn(boot);
    }
    o
}
