//! The skeleton of a figure and what each corner of its skin hangs on (WP11.13c, `docs/rules/infantry_v6.md`). The bones
//! and the bones a part rides on are data (`assets/design/infantry_v6.ron`: `bones`, `blend_mm`, [`Part::bones`]).
//!
//! In the stance every bone is unturned, so a bone is a point and its inverse bind matrix a plain shift. A corner has at
//! most two bones: all corners of a ring share the weights of the ring's centre, found along the chain of bones the part
//! bends over.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::config::Does;
use super::{Config, Part, V, dot, path, ring_corners, unit};
use crate::kit::{Lod, Mesh, P};
use crate::paint::out::Influence;

/// The bones the clips move ([`super::clips`]), in the order of the file: a skeleton is these, neither more nor less.
/// Names the code speaks to, not tuning; where a bone stands is data.
pub const BONES: [&str; 17] = [
    "root",
    "pelvis",
    "chest",
    "head",
    "shoulder_l",
    "elbow_l",
    "hand_l",
    "shoulder_r",
    "elbow_r",
    "hand_r",
    "hip_l",
    "knee_l",
    "ankle_l",
    "hip_r",
    "knee_r",
    "ankle_r",
    "rifle",
];

/// What each of [`BONES`] hangs on. The clips solve the pose from the root out, so the tree is fixed with the names.
const PARENTS: [Option<usize>; 17] = [
    None,
    Some(0),
    Some(1),
    Some(2),
    Some(2),
    Some(4),
    Some(5),
    Some(2),
    Some(7),
    Some(8),
    Some(1),
    Some(10),
    Some(11),
    Some(1),
    Some(13),
    Some(14),
    Some(0),
];

/// One bone in the file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bone {
    pub name: String,
    /// The joint it turns about.
    pub at: String,
    /// The bone it hangs on; empty for the root.
    #[serde(default)]
    pub on: String,
}

/// The number of a bone.
///
/// # Panics
/// For a name that is none of [`BONES`].
pub fn bone(name: &str) -> usize {
    BONES
        .iter()
        .position(|b| *b == name)
        .unwrap_or_else(|| panic!("no bone `{name}`"))
}

/// The bones of a man by number: [`BONES`], then those of his gear.
pub fn names(c: &Config) -> Vec<&str> {
    let gear = c.gear.iter().map(|g| g.name.as_str());
    BONES.into_iter().chain(gear).collect()
}

/// The skeleton in the stance.
#[derive(Clone, Debug)]
pub struct Skeleton {
    /// Where each bone of [`names`] stands in the stance, mm.
    pub at: Vec<P>,
    pub parent: Vec<Option<usize>>,
    /// Where the rifleman has the bone `rifle` and his hands ([`BASE`]): a man who lets go drops what he held to the
    /// same spot of the ground and lands on the same hands, whatever his role is.
    pub base: [P; 3],
    /// Where the man stands in his file.
    pub origin: P,
    /// What the bones after those of [`BONES`] do.
    pub gear: Vec<Does>,
}

/// The bones of [`Skeleton::base`].
const BASE: [&str; 3] = ["rifle", "hand_l", "hand_r"];

impl Skeleton {
    pub(super) fn point(&self, bone: usize) -> V {
        self.at[bone].map(f64::from)
    }
}

/// Check the bones of a file.
///
/// # Errors
/// What is wrong, naming the field.
pub(super) fn check(c: &Config) -> Result<(), String> {
    let found: Vec<&str> = c.bones.iter().map(|b| b.name.as_str()).collect();
    if found != BONES {
        return Err(format!("bones: {found:?}, want {BONES:?}"));
    }
    for (b, parent) in c.bones.iter().zip(PARENTS) {
        if !c.joints.contains_key(&b.at) {
            return Err(format!("bones.{}.at: no joint `{}`", b.name, b.at));
        }
        let want = parent.map_or("", |p| BONES[p]);
        if b.on != want {
            return Err(format!(
                "bones.{}.on: `{}`, it hangs on `{want}`",
                b.name, b.on
            ));
        }
    }
    let s = skeleton(c);
    for limb in super::clips::LIMBS {
        let [a, b, e] = limb.map(|n| s.at[bone(n)]);
        if a == b || b == e || a == e {
            return Err(format!(
                "bones.{}: two bones of the limb in one place",
                limb[0]
            ));
        }
    }
    if !(1..=200).contains(&c.blend_mm) {
        return Err(format!("blend_mm: {} must be 1 to 200", c.blend_mm));
    }
    Ok(())
}

/// Check the bones a part rides on.
///
/// # Errors
/// What is wrong, naming the field.
pub(super) fn check_part(c: &Config, p: &Part) -> Result<(), String> {
    if p.bones.is_empty() {
        return Err("bones: none".into());
    }
    let s = skeleton(c);
    let names = names(c);
    let mut before: Option<usize> = None;
    for b in &p.bones {
        let Some(at) = names.iter().position(|n| n == b) else {
            return Err(format!("bones: no bone `{b}`"));
        };
        if let Some(up) = before {
            if s.parent[at] != Some(up) {
                return Err(format!("bones: `{b}` does not hang on `{}`", names[up]));
            }
            if s.at[at] == s.at[up] {
                return Err(format!("bones: `{b}` stands on `{}`", names[up]));
            }
        }
        before = Some(at);
    }
    Ok(())
}

/// The skeleton of a checked file. The root stands on the ground under its joint.
pub fn skeleton(c: &Config) -> Skeleton {
    let mut at: Vec<P> = c.bones.iter().map(|b| c.joints[&b.at]).collect();
    at[0][1] = 0;
    at.extend(c.gear.iter().map(|g| c.joints[&g.at]));
    let on_rifle = c.gear.iter().map(|_| Some(bone("rifle")));
    Skeleton {
        base: c.base.unwrap_or_else(|| BASE.map(|b| at[bone(b)])),
        at,
        parent: PARENTS.into_iter().chain(on_rifle).collect(),
        origin: c.origin,
        gear: c.gear.iter().map(|g| g.does).collect(),
    }
}

/// Bend the arms of `c` (the parts and joints of one figure) from the stance of `base` to the hands of `role`: the limb
/// is solved as in a clip, every ring goes along with the bones it hangs on, and the skin is lofted anew over the new
/// path. A hand the role does not name stays where it is.
pub(super) fn hold(c: &mut Config, base: &Config, role: &super::config::Role) {
    let s = skeleton(base);
    c.base = Some(s.base);
    for (names, hand) in [
        (super::clips::LIMBS[0], &role.hand_l),
        (super::clips::LIMBS[1], &role.hand_r),
    ] {
        let Some(h) = hand else { continue };
        let limb = names.map(bone);
        let posed = super::clips::reach(&s, limb, h.at, h.elbow);
        for p in &mut c.parts {
            if !p.bones.iter().all(|b| names.contains(&b.as_str())) {
                continue;
            }
            for r in &mut p.rings {
                let j = base.joints[&r.j];
                let centre = [0, 1, 2].map(|k| j[k] + r.d[k]);
                let (on, w) = influence(base, &p.bones, centre);
                let (mut to, mut up) = ([0.0; 3], [0.0; 3]);
                for (b, w) in on.iter().zip(w).filter(|(_, w)| *w > 0.0) {
                    let at = posed.carry(&s, usize::from(*b), centre.map(f64::from));
                    let u = posed.turn_of(usize::from(*b), unit(p.up.map(f64::from)));
                    for k in 0..3 {
                        to[k] += at[k] * f64::from(w);
                        up[k] += u[k] * f64::from(w);
                    }
                }
                // Measured from the joint where it stands now.
                let at = names
                    .iter()
                    .position(|n| base.bones[bone(n)].at == r.j)
                    .map_or(j, |i| posed.at[limb[i]].map(|v| v.round() as i32));
                r.d = [0, 1, 2].map(|k| to[k].round() as i32 - at[k]);
                r.up = Some(up);
            }
        }
        for b in limb {
            let at = posed.at[b].map(|v| v.round() as i32);
            c.joints.insert(base.bones[b].at.clone(), at);
        }
    }
}

/// How far along the chain of points `centre` stands: the nearest point of the line through them, which runs on past
/// both ends. With it the lengths at which the points themselves stand.
fn along(points: &[V], centre: V) -> (f64, Vec<f64>) {
    let mut marks = vec![0.0];
    let mut best = (f64::MAX, 0.0);
    let stretches = points.len() - 1;
    for i in 0..stretches {
        let (a, b) = (points[i], points[i + 1]);
        let d: V = [0, 1, 2].map(|k| b[k] - a[k]);
        let len = dot(d, d).sqrt();
        let u = unit(d);
        let from_a: V = [0, 1, 2].map(|k| centre[k] - a[k]);
        let mut t = dot(from_a, u);
        if i > 0 {
            t = t.max(0.0);
        }
        if i + 1 < stretches {
            t = t.min(len);
        }
        let off: V = [0, 1, 2].map(|k| from_a[k] - u[k] * t);
        let far = dot(off, off);
        if far < best.0 {
            best = (far, marks[i] + t);
        }
        marks.push(marks[i] + len);
    }
    (best.1, marks)
}

/// What the ring with this centre hangs on: the bone whose stretch of the chain it stands on, and within `blend_mm` of a
/// joint that bone and its neighbour, half and half at the joint itself.
pub fn influence(c: &Config, bones: &[String], centre: P) -> Influence {
    let names = names(c);
    let number = |b: &String| names.iter().position(|n| n == b);
    let chain: Vec<usize> = bones
        .iter()
        .map(|b| number(b).unwrap_or_else(|| panic!("no bone `{b}`")))
        .collect();
    let one = |b: usize| -> Influence { ([b as u8, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]) };
    if chain.len() == 1 {
        return one(chain[0]);
    }
    let s = skeleton(c);
    let points: Vec<V> = chain.iter().map(|&b| s.point(b)).collect();
    let (at, marks) = along(&points, centre.map(f64::from));
    let reach = f64::from(c.blend_mm);
    for i in 1..chain.len() {
        let past = at - marks[i];
        if past.abs() < reach {
            let w = (0.5 + 0.5 * past / reach) as f32;
            return (
                [chain[i - 1] as u8, chain[i] as u8, 0, 0],
                [1.0 - w, w, 0.0, 0.0],
            );
        }
    }
    let passed = marks[1..].iter().filter(|m| at >= **m).count();
    one(chain[passed])
}

/// The influence of every corner of a part at a level, by where the corner is. Empty where the level leaves it out.
///
/// # Errors
/// Two rings with a corner in one place: a corner is found by its place, so one of them would get the weights of the
/// other.
pub fn corners(c: &Config, part: &Part, lod: Lod) -> Result<BTreeMap<P, Influence>, String> {
    let rings = ring_corners(c, part, lod);
    let mut of = BTreeMap::new();
    if rings.is_empty() {
        return Ok(of);
    }
    let path = path(c, part, lod.0)?;
    for (i, (ring, centre)) in rings.iter().zip(&path.centre).enumerate() {
        let w = influence(c, &part.bones, *centre);
        let own: BTreeSet<P> = ring.iter().copied().collect();
        for at in own {
            if of.insert(at, w).is_some() {
                return Err(format!(
                    "rings: kept ring {i} has a corner on one of a ring before it, {at:?}, at level {}",
                    lod.0
                ));
            }
        }
    }
    Ok(of)
}

/// The influence of the three corners of every triangle of a part's mesh, from those of its rings ([`corners`]).
///
/// # Errors
/// A corner that is on no ring.
pub fn hang(of: &BTreeMap<P, Influence>, mesh: &Mesh) -> Result<Vec<[Influence; 3]>, String> {
    let one = |at: &P| {
        of.get(at)
            .copied()
            .ok_or_else(|| format!("the corner {at:?} is on no ring, so it hangs on no bone"))
    };
    mesh.tris
        .iter()
        .map(|t| Ok([one(&t.v[0])?, one(&t.v[1])?, one(&t.v[2])?]))
        .collect()
}
