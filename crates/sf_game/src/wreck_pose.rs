//! How a wreck is broken, as a pose of its model (WP11.12n-4): each [`WreckWay`] becomes [`VARIANTS`] poses of the
//! turret and the guns, worked out once from the vertices of the model when the roster is built. Which one a wreck has
//! is an integer hash of where and when it was made ([`crate::wreck_looks::variant_of`]). Presentation only.

use std::f32::consts::FRAC_PI_2;

use serde::Deserialize;
use sf_render::WreckPose;
use sf_render::glam::{Quat, Vec3};
use sf_render::glb::LoadedModel;
use sf_render::model::Joint;

use crate::wreck_looks::WreckWay;

/// The poses of each way.
pub const VARIANTS: usize = 16;

/// The most the guns are raised to keep them out of the ground, degrees.
const MOST_RAISED: i32 = 30;

/// How far apart the points on the faces of the hull are, and the steps the turret is moved in by, metres.
const FACE_STEP: f32 = 0.1;
const STEP_IN: f32 = 0.02;

/// The turret never lies nearer to its ring than this, metres: half the width of the hull.
const NEAREST: f32 = 1.0;

/// A range of whole degrees, from and to.
type Range = (i32, i32);

/// `poses.turret_off` of `wrecks.ron`: the turret leans against the hull with its far edge on the ground.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TurretOffLook {
    /// Where it lies, from the hull's front (0) to its side (90) and on to its back (180).
    pub bearing: Range,
    /// How far it is tipped, away from the hull.
    pub lean: Range,
    /// How far the guns point away from the hull, else along it.
    pub splay: Range,
    /// How far the guns hang; less where they meet the ground.
    pub gun_drop: Range,
    /// Between the turret and the hull.
    pub gap_mm: i32,
}

/// `poses.turret_twisted`: the turret on its ring, turned to either side and tilted.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TurretTwistedLook {
    pub yaw: Range,
    pub tilt: Range,
}

/// `poses.barrel_droop`: the guns hang, the turret turned a little.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BarrelDroopLook {
    pub drop: Range,
    pub yaw: Range,
}

/// The table `poses` of `wrecks.ron`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PoseLooks {
    pub turret_off: TurretOffLook,
    pub turret_twisted: TurretTwistedLook,
    pub barrel_droop: BarrelDroopLook,
}

impl PoseLooks {
    /// Every range runs upwards within its bounds.
    pub fn check(&self) -> Result<(), String> {
        let (o, t, b) = (self.turret_off, self.turret_twisted, self.barrel_droop);
        for (name, (from, to), (least, most)) in [
            ("turret_off.bearing", o.bearing, (0, 180)),
            // Flatter and it would slide away for metres; steeper and its flat underside shows.
            ("turret_off.lean", o.lean, (15, 45)),
            ("turret_off.splay", o.splay, (-45, 90)),
            ("turret_off.gun_drop", o.gun_drop, (0, 30)),
            ("turret_off.gap_mm", (o.gap_mm, o.gap_mm), (0, 1000)),
            ("turret_twisted.yaw", t.yaw, (0, 180)),
            ("turret_twisted.tilt", t.tilt, (0, 15)),
            ("barrel_droop.drop", b.drop, (0, 45)),
            ("barrel_droop.yaw", b.yaw, (0, 90)),
        ] {
            if from > to || from < least || to > most {
                return Err(format!(
                    "{name}: {from} to {to}, want a range within {least} to {most}"
                ));
            }
        }
        Ok(())
    }
}

/// Where in `range` variant `v` lies, radians. `odd` is an odd number, another one for each number of a pose, so that
/// over the variants every one of them takes 16 even steps from end to end and they do not go up together.
fn pick(range: Range, v: usize, odd: usize) -> f32 {
    let step = (v * odd + odd / 2) % VARIANTS;
    let (from, to) = (range.0 as f32, range.1 as f32);
    (from + (to - from) * step as f32 / (VARIANTS - 1) as f32).to_radians()
}

/// The turn that takes the turret's front to `yaw` (positive from `+x` to `+z`, as the facings) and then tips its top
/// `tilt` toward `to`, a horizontal direction.
fn tipped(yaw: f32, tilt: f32, to: Vec3) -> Quat {
    Quat::from_axis_angle(Vec3::Y.cross(to), tilt) * Quat::from_rotation_y(-yaw)
}

/// The horizontal direction at `angle` from the front.
fn toward(angle: f32) -> Vec3 {
    Vec3::new(angle.cos(), 0.0, angle.sin())
}

/// The poses of every way of one model.
#[derive(Clone, Debug, PartialEq)]
pub struct WayPoses {
    off: [WreckPose; VARIANTS],
    twisted: [WreckPose; VARIANTS],
    droop: [WreckPose; VARIANTS],
}

impl WayPoses {
    /// The poses of `model`; all at rest for a model without a turret.
    pub fn of(model: &LoadedModel, looks: &PoseLooks) -> WayPoses {
        let shape = Shape::of(model);
        let rest = |_| WreckPose::REST;
        let side = |v: usize| if v.is_multiple_of(2) { 1.0 } else { -1.0 };
        WayPoses {
            off: shape.as_ref().map_or_else(
                || std::array::from_fn(rest),
                |s| std::array::from_fn(|v| s.off(&looks.turret_off, v)),
            ),
            twisted: std::array::from_fn(|v| {
                let l = &looks.turret_twisted;
                let yaw = side(v) * pick(l.yaw, v, 1);
                let to = toward(pick((0, 337), v, 7));
                WreckPose {
                    turn: tipped(yaw, pick(l.tilt, v, 5), to),
                    ..WreckPose::REST
                }
            }),
            droop: std::array::from_fn(|v| {
                let l = &looks.barrel_droop;
                WreckPose {
                    turn: Quat::from_rotation_y(-side(v) * pick(l.yaw, v, 3)),
                    barrel_pitch: -pick(l.drop, v, 5),
                    ..WreckPose::REST
                }
            }),
        }
    }

    /// Pose `variant` of `way`.
    pub fn get(&self, way: WreckWay, variant: usize) -> WreckPose {
        let v = variant % VARIANTS;
        match way {
            WreckWay::TurretOff => self.off[v],
            WreckWay::TurretTwisted => self.twisted[v],
            WreckWay::BarrelDroop => self.droop[v],
            WreckWay::SideTorn => WreckPose::REST,
        }
    }
}

/// Leaves out of `ways` those `model` has no part for; `side_torn` if nothing is left.
pub fn keep_fitting(ways: &mut Vec<WreckWay>, model: &LoadedModel) {
    let has = |j: Joint| {
        let level = model.levels.first();
        level.is_some_and(|l| l.parts.iter().any(|p| p.joint == j))
    };
    let (turret, guns) = (has(Joint::Yaw), has(Joint::Pitch));
    ways.retain(|w| match w {
        WreckWay::TurretOff | WreckWay::TurretTwisted => turret,
        WreckWay::BarrelDroop => guns,
        WreckWay::SideTorn => true,
    });
    if ways.is_empty() {
        ways.push(WreckWay::SideTorn);
    }
}

/// The vertices of the finest level that the turret's place beside the hull is worked out from.
struct Shape {
    /// Points all over the faces of everything that is not on the turret, in the unit's frame.
    hull: Vec<Vec3>,
    /// The turret without its guns, in its own frame.
    turret: Vec<Vec3>,
    /// The guns in their own frame, and their pivot in the turret's.
    guns: Vec<Vec3>,
    pivot: Vec3,
    /// The turret's origin in the unit's frame.
    ring: Vec3,
}

impl Shape {
    /// `None` for a model without a turret straight on its hull.
    fn of(model: &LoadedModel) -> Option<Shape> {
        let parts = &model.levels.first()?.parts;
        let t = parts.iter().position(|p| p.joint == Joint::Yaw)?;
        let mut s = Shape {
            hull: Vec::new(),
            turret: Vec::new(),
            guns: Vec::new(),
            pivot: Vec3::ZERO,
            ring: parts[t].rest.w_axis.truncate(),
        };
        let mut world: Vec<sf_render::glam::Mat4> = Vec::new();
        for (i, p) in parts.iter().enumerate() {
            let at = p.parent.map_or(p.rest, |q| world[q] * p.rest);
            world.push(at);
            let points = p.mesh.vertices.iter().map(|v| Vec3::from(v.position));
            if i == t {
                s.turret.extend(points);
            } else if p.parent == Some(t) && p.joint == Joint::Pitch {
                s.pivot = p.rest.w_axis.truncate();
                s.guns.extend(points);
            } else if p.parent == Some(t) {
                s.turret.extend(points.map(|v| p.rest.transform_point3(v)));
            } else {
                let v: Vec<Vec3> = points.map(|v| at.transform_point3(v)).collect();
                for t in p.mesh.indices.chunks_exact(3) {
                    s.hull
                        .extend(face_points([0, 1, 2].map(|k| v[t[k] as usize]), FACE_STEP));
                }
            }
        }
        (!s.turret.is_empty() && !s.hull.is_empty()).then_some(s)
    }

    /// The turret beside the hull, on its right (the thrown track and the torn plate are on the left): tipped away from
    /// it, its lowest point on the ground, and moved in until it leans on the hull.
    fn off(&self, l: &TurretOffLook, v: usize) -> WreckPose {
        let lean = pick(l.lean, v, 5);
        let bearing = pick(l.bearing, v, 7);
        let splay = pick(l.splay, v, 11);
        // The guns lie along the hull, forwards or backwards.
        let along = if v % 2 == 1 {
            bearing + FRAC_PI_2 - splay
        } else {
            bearing - FRAC_PI_2 + splay
        };
        let out = toward(bearing);
        let turn = tipped(along, lean, out);
        let lowest = |points: &mut dyn Iterator<Item = Vec3>| {
            points.map(|p| (turn * p).y).fold(f32::MAX, f32::min)
        };
        let ground = lowest(&mut self.turret.iter().copied());
        // The guns hang as far as they may, but not into the ground.
        let mut pitch = -pick(l.gun_drop, v, 3);
        for _ in 0..MOST_RAISED {
            let q = Quat::from_rotation_z(pitch);
            if lowest(&mut self.guns.iter().map(|p| self.pivot + q * *p)) >= ground {
                break;
            }
            pitch += 1.0_f32.to_radians();
        }
        let q = Quat::from_rotation_z(pitch);
        let guns = bounds(self.guns.iter().map(|p| self.pivot + q * *p));
        let boxes = [bounds(self.turret.iter().copied()), guns];
        let gap = l.gap_mm as f32 / 1000.0;
        let start = Vec3::new(self.ring.x, -ground, self.ring.z);
        // Far enough out for the whole hull to be under the plane of its underside, then in.
        let up = turn * Vec3::Y;
        let under = boxes[0].0.y.min(boxes[1].0.y);
        let high = self.hull.iter().map(|h| up.dot(*h - start));
        let above = high.fold(f32::MIN, f32::max) - under + gap;
        let mut far = (above / lean.sin()).max(0.0);
        let back = turn.inverse();
        // Only what is this high can be met on the way in.
        let least = NEAREST * lean.sin() + under - gap;
        let near = |h: &&Vec3| up.dot(**h - start) >= least;
        let hull: Vec<Vec3> = self.hull.iter().filter(near).copied().collect();
        while far > NEAREST {
            let place = start + out * (far - STEP_IN);
            let hits = |h: &Vec3| {
                let p = back * (*h - place);
                let within =
                    |(lo, hi): &(Vec3, Vec3)| p.cmpge(*lo - gap).all() && p.cmple(*hi + gap).all();
                boxes.iter().any(within)
            };
            if hull.iter().any(hits) {
                break;
            }
            far -= STEP_IN;
        }
        WreckPose {
            shift: start + out * far - self.ring,
            turn,
            barrel_pitch: pitch,
            grounded: true,
        }
    }
}

/// Points at most `step` apart all over the face `a`, `b`, `c`, its corners among them.
fn face_points([a, b, c]: [Vec3; 3], step: f32) -> impl Iterator<Item = Vec3> {
    let longest = (b - a).length().max((c - a).length()).max((c - b).length());
    let n = (longest / step).ceil().max(1.0) as usize;
    let at = move |i: usize, j: usize| {
        a + (b - a) * (i as f32 / n as f32) + (c - a) * (j as f32 / n as f32)
    };
    (0..=n).flat_map(move |i| (0..=n - i).map(move |j| at(i, j)))
}

/// The box around `points`.
fn bounds(points: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    points.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)))
}

#[cfg(test)]
mod tests;
