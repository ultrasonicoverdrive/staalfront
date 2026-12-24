//! The numbers of the v6 infantry, read from `assets/design/infantry_v6.ron` (compiled in): the joints of the stance, the skeleton,
//! the rings every part is lofted over, the materials and palettes, and the paint (WP11.13a; PLAN section 5 rule 6:
//! what tunes the look is data). A new figure or another stance is a change of that file, not of the recipe.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::kit::{Lod, P, TEAM};
use crate::v6::props::paint::{Metal, PaintCfg, Plain, Sandbag, TeamPaint, Wood};

/// The shipped file.
pub const INFANTRY_RON: &str = include_str!("../../../../../assets/design/infantry_v6.ron");

/// The nodes of a figure (`sf_asset_check::check::FIGURE_NODES`): every part hangs in one of them.
pub const NODES: [&str; 6] = ["leg_l", "leg_r", "torso", "head", "arm_l", "arm_r"];

/// The nodes of the second man of a file, in the same order.
pub const NODES_2: [&str; 6] = [
    "leg_l_2", "leg_r_2", "torso_2", "head_2", "arm_l_2", "arm_r_2",
];

/// One figure: its file, the kit only it wears and its sRGB palette. A file has one man or two.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Figure {
    pub stem: String,
    /// The value of [`Part::only`] this figure answers to, and its palette in [`Config::palettes`].
    pub kit: String,
    /// What he does, a key of [`Config::roles`].
    pub role: String,
    /// The palette of the kit with what this figure has otherwise; filled up when the file is read.
    #[serde(default)]
    pub palette: BTreeMap<String, [u8; 3]>,
    /// The joint his shot leaves from, when his weapon ends elsewhere than that of his role ([`Role::muzzle`]).
    #[serde(default)]
    pub muzzle: Option<String>,
    /// The colour of the faces that look at the ground, which have no paint of their own; none: that of the props.
    #[serde(default)]
    pub under: Option<[u8; 3]>,
    /// Where he stands in the file, mm.
    #[serde(default)]
    pub at: P,
    /// The second man of the file.
    #[serde(default)]
    pub mate: Option<Mate>,
}

/// The second man of a file, on a skeleton of his own in the same skin.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mate {
    pub role: String,
    pub at: P,
    /// How far he is behind the first man in `idle`, `walk`, `fire` and `die`, ms.
    pub late: (i32, i32, i32, i32),
}

/// What a bone does that hangs on the bone `rifle` beside the seventeen of a man ([`Role::gear`]).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Does {
    /// Goes along with `slide` of a pose: the barrel of a gun that recoils.
    Slides,
    /// Turns about +Z with the walk, by `roll` of the hold: the wheels.
    Rolls,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gear {
    pub name: String,
    /// The joint it stands on.
    pub at: String,
    pub does: Does,
}

/// Where a role holds a hand: the place of the hand, mm, and the push that turns the elbow (as `elbow_l` of a clip).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hand {
    pub at: P,
    #[serde(default)]
    pub elbow: P,
}

/// What makes a rocket trooper of the man every figure shares: what he wears and carries, and how he holds it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    /// The groups of parts he wears ([`Part::group`]), beside the parts of no group.
    pub wears: Vec<String>,
    /// Joints that stand elsewhere than in [`Config::joints`], or only for this role.
    #[serde(default)]
    pub joints: BTreeMap<String, P>,
    /// A hand that is not where the rifleman has it. The arm bends to it, with the lengths it has.
    #[serde(default)]
    pub hand_l: Option<Hand>,
    #[serde(default)]
    pub hand_r: Option<Hand>,
    /// The joint a shot leaves from; none for a man without a weapon.
    #[serde(default)]
    pub muzzle: Option<String>,
    /// How he moves what he carries: a hold of `infantry_clips_v6.ron`.
    pub hold: String,
    /// Materials of the shared parts that are another one on him: a man of no side has `team` as cloth.
    #[serde(default)]
    pub swap: BTreeMap<String, String>,
    /// More bones, on the bone `rifle`.
    #[serde(default)]
    pub gear: Vec<Gear>,
}

/// A painted mark: an ellipsoid of half sizes `r` round the joint `j` plus `d` in which the paint of the material `mat`
/// is multiplied by `gain` per mille, wholly up to `soft` per mille of the radius and less and less to the edge. This is
/// how a face, a pocket or a buckle is there without a triangle.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub mat: String,
    pub j: String,
    pub d: P,
    pub r: P,
    pub gain: i32,
    #[serde(default)]
    pub soft: i32,
    /// The same mark on his other side.
    #[serde(default)]
    pub both: bool,
}

/// Folds in the cloth, painted along its pull: few and soft, and only where cloth gathers.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folds {
    pub mats: Vec<String>,
    /// How strong the light and the dark are, per mille of the slope, and at most.
    pub depth: i32,
    pub most: i32,
    /// The step the slope is measured over, mm.
    pub step_mm: i32,
    pub gathers: Vec<Gather>,
    pub belt: Belt,
}

/// The folds at a bend, on the parts of the node `node`: they run across the limb `from` - `at` - `to`, close together
/// on the inside of the bend and fanned out on the outside.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gather {
    pub node: String,
    pub from: String,
    pub at: String,
    pub to: String,
    /// How far along the limb they reach, mm, and how wide and how long one is.
    pub reach_mm: i32,
    pub wide_mm: i32,
    pub long_mm: i32,
    /// How far from the inside of the bend they are as wide as `wide_mm`, mm: small is a sharp fan.
    pub fan_mm: i32,
}

/// The folds that hang from the belt and are pulled up to it, on the parts of the node `node`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Belt {
    pub node: String,
    pub at: String,
    pub reach_mm: i32,
    pub wide_mm: i32,
    pub long_mm: i32,
}

/// The lines between the fingers of a closed hand: across what he holds, from the knuckles on.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fingers {
    pub mat: String,
    /// Hand and elbow.
    pub hands: Vec<(String, String)>,
    /// How far round the joint of the hand they are drawn, mm.
    pub reach_mm: i32,
    /// From one line to the next, and the width of a line.
    pub pitch_mm: i32,
    pub line_mm: i32,
    /// Where the knuckles are along the hand, from its joint, and how long they are.
    pub from_mm: i32,
    pub knuckle_mm: i32,
    /// The gains of a line and of a knuckle, per mille.
    pub line: i32,
    pub knuckle: i32,
}

/// The size of a texel: every material has a chart of its own, so a border between two is as sharp as the screen.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Texel {
    /// In the common unit the packer finds.
    pub body: i64,
    pub of: Vec<(String, i64)>,
}

/// One cross-section of a part.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ring {
    /// The joint the centre is measured from.
    pub j: String,
    /// The offset of the centre from that joint.
    pub d: P,
    /// Half sizes: along the part's `up`, and across it.
    pub r: (i32, i32),
    /// The last level that keeps this ring (0, 1 or 2).
    pub lod: u8,
    /// The material from this ring to the next one that is kept. The first and the last ring of a part in the file
    /// also give their material to the cap of that end, at every level: a level that drops the end ring closes the
    /// part on the first ring it keeps, with the material of the end.
    pub mat: String,
    /// The `up` of this ring where a role has turned the limb ([`Config::resolved`]).
    #[serde(skip)]
    pub up: Option<[f64; 3]>,
}

/// A part: a closed skin lofted over its rings.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    pub node: String,
    /// The piece of kit it belongs to, worn by the roles that name it; empty: every man has it.
    #[serde(default)]
    pub group: String,
    /// Only the figure with this kit wears it.
    #[serde(default)]
    pub only: Option<String>,
    /// Corners of a ring at level 0, 1 and 2; 0 leaves the part out at that level.
    pub sides: (u32, u32, u32),
    /// The bones it rides on ([`super::rig`]): one, or a chain it bends over, from the body out.
    pub bones: Vec<String>,
    /// The direction the first half size of a ring is measured along (straightened to be square to the part).
    pub up: P,
    /// How square a ring is, per mille: 0 a circle, 1000 a box.
    #[serde(default)]
    pub boxy: i32,
    /// Lit as one round surface instead of flat facets.
    #[serde(default)]
    pub smooth: bool,
    /// Whether the first and the last ring are closed at level 0.
    #[serde(default)]
    pub caps: (bool, bool),
    /// The same at levels 1 and 2 (a foot of a pack nobody sees from there costs triangles).
    #[serde(default)]
    pub far_caps: (bool, bool),
    /// Ends closed at level 1 beside those of `far_caps` (level 2 has no triangle to spare for them).
    #[serde(default)]
    pub mid_caps: (bool, bool),
    /// Pleats of cloth that hangs, at level 0 alone: every other corner of a ring stands this much further in, per mille.
    #[serde(default)]
    pub pleats: i32,
    /// A ragged hem, at level 0 alone: every other corner of the first ring stands this far up the part, mm.
    #[serde(default)]
    pub ragged_mm: i32,
    pub rings: Vec<Ring>,
}

/// The painted light: texels low on the figure are darker (per mille at the ground, none from `to_mm` up).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Low {
    pub ground: i32,
    pub to_mm: i32,
}

/// What differs from the paint of the props (`props_paint_v6.ron`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paint {
    pub side: u32,
    /// How many texels the team mask is carried into the gaps between the charts ([`super::spread_mask`]).
    pub mask_steps: u32,
    pub crease_cos_permille: i32,
    pub ao_reach_mm: i32,
    pub ao_offset_mm: i32,
    pub ao_strength: i32,
    pub low: Low,
    pub team: TeamPaint,
    pub cloth: Sandbag,
    pub plain: Plain,
    pub metal: Metal,
    pub wood: Wood,
    pub folds: Folds,
    pub marks: Vec<Mark>,
    pub fingers: Fingers,
    pub texel: Texel,
    /// The materials the tone of a man works on (`tones` of `anim_look.ron`): his cloth and pack, not his face or gun.
    pub toned: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub figures: Vec<Figure>,
    /// Per kit the sRGB colour of every material.
    pub palettes: BTreeMap<String, BTreeMap<String, [u8; 3]>>,
    pub roles: BTreeMap<String, Role>,
    /// Material name and its surface (a name of `PaintCfg::kinds`).
    pub materials: Vec<(String, String)>,
    pub joints: BTreeMap<String, P>,
    /// The skeleton ([`super::rig::BONES`]).
    pub bones: Vec<super::rig::Bone>,
    /// How far on either side of a joint the skin is shared by the two bones that meet there.
    pub blend_mm: i32,
    /// The joint the shot leaves the weapon at, from the figure or its role ([`Config::resolved`]).
    #[serde(skip)]
    pub muzzle: Option<String>,
    /// [`super::rig::Skeleton::base`] of the file this was resolved from.
    #[serde(skip)]
    pub base: Option<[P; 3]>,
    /// Where the man stands in his file ([`Figure::at`], [`Mate::at`]).
    #[serde(skip)]
    pub origin: P,
    /// The bones beside those of [`Config::bones`], from the role.
    #[serde(skip)]
    pub gear: Vec<Gear>,
    /// Half sizes of the round parts per level, per mille: a ring of few corners is drawn wider to keep its outline.
    pub grow: (i32, i32, i32),
    pub parts: Vec<Part>,
    pub paint: Paint,
}

impl Config {
    /// Parse and check a file.
    ///
    /// # Errors
    /// What is wrong with it, naming the field.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut c: Config = ron::from_str(text).map_err(|e| e.to_string())?;
        for f in &mut c.figures {
            let base = c
                .palettes
                .get(&f.kit)
                .ok_or_else(|| format!("figures.{}.kit: no palette `{}`", f.stem, f.kit))?;
            for (m, rgb) in base {
                f.palette.entry(m.clone()).or_insert(*rgb);
            }
        }
        c.check_materials()?;
        c.check_figures()?;
        for (k, p) in &c.joints {
            if p.iter()
                .any(|v| !(-super::REACH_MM..=super::REACH_MM).contains(v))
            {
                return Err(format!("joints.{k}: {p:?} is over 2 m from the origin"));
            }
        }
        super::rig::check(&c)?;
        for g in [c.grow.0, c.grow.1, c.grow.2] {
            if !(1000..=1400).contains(&g) {
                return Err(format!("grow: {g} must be 1000 to 1400"));
            }
        }
        for (i, p) in c.parts.iter().enumerate() {
            if c.parts[..i].iter().any(|o| o.name == p.name) {
                return Err(format!("parts: `{}` twice", p.name));
            }
            // A part nobody wears would never be checked.
            if let Some(k) = &p.only
                && !c.figures.iter().any(|f| f.kit == *k)
            {
                return Err(format!(
                    "parts.{}.only: no figure has the kit `{k}`",
                    p.name
                ));
            }
            if !p.group.is_empty() && !c.roles.values().any(|r| r.wears.contains(&p.group)) {
                return Err(format!(
                    "parts.{}.group: no role wears `{}`",
                    p.name, p.group
                ));
            }
        }
        c.check_paint()?;
        c.check_roles()?;
        // A part is checked on every man that wears it, where his role has it.
        for f in &c.figures {
            for own in c.crew(f)? {
                for p in &own.parts {
                    own.check_part(p)
                        .map_err(|e| format!("parts.{}.{e} (on {})", p.name, f.stem))?;
                }
            }
        }
        Ok(c)
    }

    fn check_roles(&self) -> Result<(), String> {
        for (name, r) in &self.roles {
            let of =
                |f: &Figure| f.role == *name || f.mate.as_ref().is_some_and(|m| m.role == *name);
            if !self.figures.iter().any(of) {
                return Err(format!("roles.{name}: no figure has it"));
            }
            for g in &r.wears {
                if !self.parts.iter().any(|p| p.group == *g) {
                    return Err(format!("roles.{name}.wears: no part is of `{g}`"));
                }
            }
            let far = |p: &P| {
                p.iter()
                    .any(|v| !(-super::REACH_MM..=super::REACH_MM).contains(v))
            };
            if let Some((k, _)) = r.joints.iter().find(|(_, p)| far(p)) {
                return Err(format!("roles.{name}.joints.{k}: over 2 m from the origin"));
            }
            for (k, h) in [("hand_l", &r.hand_l), ("hand_r", &r.hand_r)] {
                if h.as_ref().is_some_and(|h| far(&h.at) || far(&h.elbow)) {
                    return Err(format!("roles.{name}.{k}: over 2 m from the origin"));
                }
            }
            if let Some(m) = &r.muzzle
                && !r.joints.contains_key(m)
                && !self.joints.contains_key(m)
            {
                return Err(format!("roles.{name}.muzzle: no joint `{m}`"));
            }
            for m in r.swap.iter().flat_map(|(from, to)| [from, to]) {
                if !self.materials.iter().any(|(n, _)| n == m) {
                    return Err(format!("roles.{name}.swap: no material `{m}`"));
                }
            }
            for (i, g) in r.gear.iter().enumerate() {
                let taken = super::rig::BONES.contains(&g.name.as_str())
                    || r.gear[..i].iter().any(|o| o.name == g.name);
                if taken {
                    return Err(format!("roles.{name}.gear: the bone `{}` twice", g.name));
                }
                if !r.joints.contains_key(&g.at) && !self.joints.contains_key(&g.at) {
                    return Err(format!(
                        "roles.{name}.gear.{}.at: no joint `{}`",
                        g.name, g.at
                    ));
                }
            }
        }
        for f in &self.figures {
            let (Some(m), Some(r)) = (&f.muzzle, self.roles.get(&f.role)) else {
                continue;
            };
            if r.muzzle.is_none() {
                return Err(format!(
                    "figures.{}.muzzle: the role `{}` has no weapon",
                    f.stem, f.role
                ));
            }
            if !r.joints.contains_key(m) && !self.joints.contains_key(m) {
                return Err(format!("figures.{}.muzzle: no joint `{m}`", f.stem));
            }
        }
        Ok(())
    }

    /// The file as the first man of a figure needs it ([`Config::crew`]).
    ///
    /// # Errors
    /// A role that is none.
    pub fn resolved(&self, f: &Figure) -> Result<Config, String> {
        self.man(f, &f.role, f.at)
    }

    /// The file as every man of a figure needs it, the second one after the first.
    ///
    /// # Errors
    /// A role that is none.
    pub fn crew(&self, f: &Figure) -> Result<Vec<Config>, String> {
        let mut men = vec![self.resolved(f)?];
        if let Some(m) = &f.mate {
            men.push(self.man(f, &m.role, m.at)?);
        }
        Ok(men)
    }

    /// The file as one man needs it: the parts he wears in the materials he has them in, the joints of his role, his
    /// arms bent to what he holds, and all of it where he stands. Everything that lofts, paints or moves a man takes
    /// this, so a role is data and nothing else.
    fn man(&self, f: &Figure, role: &str, origin: P) -> Result<Config, String> {
        let role = self
            .roles
            .get(role)
            .ok_or_else(|| format!("figures.{}.role: no role `{role}`", f.stem))?;
        let mut c = self.clone();
        c.figures = vec![f.clone()];
        c.parts.retain(|p| {
            p.only.as_ref().is_none_or(|k| *k == f.kit)
                && (p.group.is_empty() || role.wears.contains(&p.group))
        });
        for r in c.parts.iter_mut().flat_map(|p| &mut p.rings) {
            if let Some(to) = role.swap.get(&r.mat) {
                r.mat.clone_from(to);
            }
        }
        c.joints
            .extend(role.joints.iter().map(|(k, v)| (k.clone(), *v)));
        // The figure's own is that of his weapon: a mate without one has none.
        c.muzzle = role
            .muzzle
            .as_ref()
            .map(|own| f.muzzle.as_ref().unwrap_or(own).clone());
        c.gear.clone_from(&role.gear);
        super::rig::hold(&mut c, self, role);
        let there = |p: P| [0, 1, 2].map(|k| p[k] + origin[k]);
        for p in c.joints.values_mut() {
            *p = there(*p);
        }
        c.base = c.base.map(|b| b.map(there));
        c.origin = origin;
        Ok(c)
    }

    /// The material list: a mesh numbers its materials in a byte, the painter finds them by name, and the team mask
    /// is the material `team` on the surface `team` and nothing else.
    fn check_materials(&self) -> Result<(), String> {
        if self.materials.len() > 255 {
            return Err(format!("materials: {}, at most 255", self.materials.len()));
        }
        for (i, (m, k)) in self.materials.iter().enumerate() {
            if self.materials[..i].iter().any(|(o, _)| o == m) {
                return Err(format!("materials: `{m}` twice"));
            }
            if !PaintCfg::is_surface(k) {
                return Err(format!("materials.{m}: `{k}` is no surface"));
            }
            if (m == TEAM) != (k == TEAM) {
                return Err(format!(
                    "materials.{m}: the material `team` and the surface `team` go together, found `{k}`"
                ));
            }
        }
        if !self.materials.iter().any(|(n, _)| n == TEAM) {
            return Err("materials: no `team`".into());
        }
        Ok(())
    }

    fn check_figures(&self) -> Result<(), String> {
        if self.figures.is_empty() {
            return Err("figures: none".into());
        }
        for (i, f) in self.figures.iter().enumerate() {
            let before = &self.figures[..i];
            if before.iter().any(|o| o.stem == f.stem) {
                return Err(format!("figures: the stem `{}` twice", f.stem));
            }
            let mate = f.mate.iter().map(|m| ("mate.at", m.at));
            for (field, at) in std::iter::once(("at", f.at)).chain(mate) {
                if at[1] != 0 || at.iter().any(|v| !(-1000..=1000).contains(v)) {
                    return Err(format!(
                        "figures.{}.{field}: {at:?} must be on the ground and within 1 m",
                        f.stem
                    ));
                }
            }
            if let Some(m) = &f.mate {
                let (idle, walk, fire, die) = m.late;
                for ms in [idle, walk, fire, die] {
                    // A whole number of frames.
                    if !(0..=4000).contains(&ms) || ms % 100 != 0 {
                        return Err(format!(
                            "figures.{}.mate.late: {ms} must be 0 to 4000 in steps of 100",
                            f.stem
                        ));
                    }
                }
            }
            if before.iter().any(|o| o.kit == f.kit && o.role == f.role) {
                return Err(format!("figures: the {} of `{}` twice", f.role, f.kit));
            }
            for (m, _) in &self.materials {
                if !f.palette.contains_key(m) {
                    return Err(format!("figures.{}.palette: no `{m}`", f.stem));
                }
            }
            for k in f.palette.keys() {
                if !self.materials.iter().any(|(m, _)| m == k) {
                    return Err(format!("figures.{}.palette: `{k}` is no material", f.stem));
                }
            }
        }
        Ok(())
    }

    /// The ranges of [`Paint`]: those of `PaintCfg::parse` for the fields [`Config::paint_cfg`] overwrites, and its own.
    fn check_paint(&self) -> Result<(), String> {
        let pt = &self.paint;
        let range = |name: &str, v: i32, lo: i32, hi: i32| {
            if (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("paint.{name} = {v}: must be {lo} to {hi}"))
            }
        };
        if !(64..=1024).contains(&pt.side) {
            return Err(format!("paint.side = {}: must be 64 to 1024", pt.side));
        }
        if pt.mask_steps > 16 {
            return Err(format!("paint.mask_steps = {}: at most 16", pt.mask_steps));
        }
        range("crease_cos_permille", pt.crease_cos_permille, -1000, 1000)?;
        range("ao_reach_mm", pt.ao_reach_mm, 1, 2000)?;
        // The rays start this far above the surface: below it they hit the surface itself, past the reach nothing.
        range(
            "ao_offset_mm",
            pt.ao_offset_mm,
            0,
            pt.ao_reach_mm.max(1) - 1,
        )?;
        range("ao_strength", pt.ao_strength, 0, 1000)?;
        range("low.ground", pt.low.ground, 0, 1000)?;
        range("low.to_mm", pt.low.to_mm, 1, 4000)?;
        let f = &pt.folds;
        range("folds.step_mm", f.step_mm, 1, 200)?;
        range("folds.depth", f.depth, 0, 5000)?;
        range("folds.most", f.most, 0, 900)?;
        let mat = |n: &String| self.materials.iter().any(|(m, _)| m == n);
        let known = |field: &str, n: &String| {
            if mat(n) {
                Ok(())
            } else {
                Err(format!("paint.{field}: no material `{n}`"))
            }
        };
        let joint = |field: &str, n: &String| {
            if self.joints.contains_key(n) {
                Ok(())
            } else {
                Err(format!("paint.{field}: no joint `{n}`"))
            }
        };
        let node = |field: &str, n: &String| {
            if NODES.contains(&n.as_str()) {
                Ok(())
            } else {
                Err(format!("paint.{field}: `{n}` is no node of a figure"))
            }
        };
        for m in &f.mats {
            known("folds.mats", m)?;
        }
        for (i, g) in f.gathers.iter().enumerate() {
            let at = |field: &str| format!("folds.gathers[{i}].{field}");
            node(&at("node"), &g.node)?;
            for j in [&g.from, &g.at, &g.to] {
                joint(&at("at"), j)?;
            }
            if self.joints[&g.from] == self.joints[&g.to] {
                return Err(format!("paint.{}: `{}` twice", at("to"), g.to));
            }
            for (n, v) in [
                ("reach_mm", g.reach_mm),
                ("wide_mm", g.wide_mm),
                ("long_mm", g.long_mm),
                ("fan_mm", g.fan_mm),
            ] {
                range(&at(n), v, 5, 2000)?;
            }
        }
        node("folds.belt.node", &f.belt.node)?;
        joint("folds.belt.at", &f.belt.at)?;
        range("folds.belt.reach_mm", f.belt.reach_mm, 5, 2000)?;
        range("folds.belt.wide_mm", f.belt.wide_mm, 5, 2000)?;
        range("folds.belt.long_mm", f.belt.long_mm, 5, 2000)?;
        let h = &pt.fingers;
        known("fingers.mat", &h.mat)?;
        for (hand, elbow) in &h.hands {
            joint("fingers.hands", hand)?;
            joint("fingers.hands", elbow)?;
        }
        range("fingers.reach_mm", h.reach_mm, 1, 400)?;
        range("fingers.pitch_mm", h.pitch_mm, 4, 200)?;
        range("fingers.line_mm", h.line_mm, 1, h.pitch_mm)?;
        range("fingers.from_mm", h.from_mm, -200, 200)?;
        range("fingers.knuckle_mm", h.knuckle_mm, 1, 200)?;
        range("fingers.line", h.line, 0, 2000)?;
        range("fingers.knuckle", h.knuckle, 0, 2000)?;
        for (field, n) in std::iter::once(("texel.body", pt.texel.body))
            .chain(pt.texel.of.iter().map(|(_, n)| ("texel.of", *n)))
        {
            range(field, i32::try_from(n).unwrap_or(0), 1, 8)?;
        }
        for (m, _) in &pt.texel.of {
            known("texel.of", m)?;
        }
        for m in &pt.toned {
            known("toned", m)?;
            if m == TEAM {
                return Err("paint.toned: the team colour has no tone".into());
            }
        }
        for (i, m) in pt.marks.iter().enumerate() {
            let at = |field: &str| format!("marks[{i}].{field}");
            known(&at("mat"), &m.mat)?;
            joint(&at("j"), &m.j)?;
            for r in m.r {
                range(&at("r"), r, 1, 2000)?;
            }
            range(&at("gain"), m.gain, 0, 2000)?;
            range(&at("soft"), m.soft, 0, 999)?;
        }
        pt.team.check()
    }

    fn check_part(&self, p: &Part) -> Result<(), String> {
        if !NODES.contains(&p.node.as_str()) {
            return Err(format!("node: `{}` is no node of a figure", p.node));
        }
        for (lod, s) in [p.sides.0, p.sides.1, p.sides.2].into_iter().enumerate() {
            if s != 0 && !(3..=24).contains(&s) {
                return Err(format!("sides: {s} must be 0 or 3 to 24"));
            }
            let kept = p.rings.iter().filter(|r| usize::from(r.lod) >= lod).count();
            if s != 0 && kept < 2 {
                return Err(format!("rings: {kept} at level {lod}, want 2 or more"));
            }
        }
        if !(0..=1000).contains(&p.boxy) {
            return Err(format!("boxy: {} must be 0 to 1000", p.boxy));
        }
        for (name, v, most) in [("pleats", p.pleats, 400), ("ragged_mm", p.ragged_mm, 200)] {
            if !(0..=most).contains(&v) {
                return Err(format!("{name}: {v} must be 0 to {most}"));
            }
            if v > 0 && p.sides.0 % 2 == 1 {
                return Err(format!(
                    "{name}: every other corner, so `sides` must be even"
                ));
            }
        }
        if p.up == [0, 0, 0] {
            return Err("up: no direction".into());
        }
        for (i, r) in p.rings.iter().enumerate() {
            if !self.joints.contains_key(&r.j) {
                return Err(format!("rings[{i}].j: no joint `{}`", r.j));
            }
            if r.r.0 <= 0 || r.r.1 <= 0 || r.r.0 > 600 || r.r.1 > 600 {
                return Err(format!("rings[{i}].r: {:?} must be 1 to 600", r.r));
            }
            if r.lod > 2 {
                return Err(format!("rings[{i}].lod: {} must be 0 to 2", r.lod));
            }
            if !self.materials.iter().any(|(n, _)| *n == r.mat) {
                return Err(format!("rings[{i}].mat: no material `{}`", r.mat));
            }
        }
        super::rig::check_part(self, p)?;
        for (lod, s) in [p.sides.0, p.sides.1, p.sides.2].into_iter().enumerate() {
            if s != 0 {
                super::path(self, p, lod as u8)?;
                super::rig::corners(self, p, Lod(lod as u8))?;
            }
        }
        Ok(())
    }

    /// Where the shot leaves the weapon: the joint [`Config::muzzle`] names, on a man that has one.
    pub fn muzzle_at(&self) -> Option<P> {
        self.muzzle.as_ref().map(|m| self.joints[m])
    }

    /// Where what he carries points: the joint `tip`, which with the bone `rifle` gives its direction.
    pub fn tip(&self) -> P {
        self.joints["tip"]
    }

    /// The shipped file.
    ///
    /// # Panics
    /// When it does not parse (a test pins it).
    pub fn shipped() -> Self {
        Self::parse(INFANTRY_RON).unwrap_or_else(|e| panic!("assets/design/infantry_v6.ron: {e}"))
    }

    /// The painter's settings: the props' with the differences of [`Paint`].
    pub fn paint_cfg(&self) -> PaintCfg {
        let mut p = PaintCfg::shipped();
        p.sides.side = self.paint.side;
        p.sides.rows.clear();
        p.crease_cos_permille = self.paint.crease_cos_permille;
        p.ao.reach_mm = self.paint.ao_reach_mm;
        p.ao.offset_mm = self.paint.ao_offset_mm;
        p.ao.strength = self.paint.ao_strength;
        p.team_paint = Some(self.paint.team);
        p.kinds = self.materials.clone();
        p.surfaces.sandbag = self.paint.cloth.clone();
        p.surfaces.plain = self.paint.plain.clone();
        p.surfaces.metal = self.paint.metal.clone();
        p.surfaces.wood = self.paint.wood.clone();
        p
    }
}
