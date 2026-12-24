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

/// One figure: its file, the kit only it wears and its sRGB palette.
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

/// Folds in the cloth: a height field whose slopes toward the sky are light and whose undersides are dark, deeper round
/// the joints where cloth gathers.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folds {
    pub mats: Vec<String>,
    /// How long a fold is across the body and how wide up and down, mm.
    pub long_mm: i32,
    pub wide_mm: i32,
    /// How far a fold climbs per mille of its way across, and how far it wanders, mm.
    pub slant: i32,
    pub wander_mm: i32,
    /// The step the slope is measured over, mm.
    pub step_mm: i32,
    /// How strong the light and the dark are, per mille of the slope, and at most.
    pub depth: i32,
    pub most: i32,
    /// The depth away from the joints, per mille, and how far a joint gathers the cloth, mm.
    pub open: i32,
    pub reach_mm: i32,
    pub joints: Vec<String>,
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
    /// The joint the shot leaves the weapon at, from the role ([`Config::resolved`]).
    #[serde(skip)]
    pub muzzle: Option<String>,
    /// [`super::rig::Skeleton::base`] of the file this was resolved from.
    #[serde(skip)]
    pub base: Option<[P; 3]>,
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
            let own = c.resolved(f)?;
            for p in &own.parts {
                own.check_part(p, &c)
                    .map_err(|e| format!("parts.{}.{e} (on {})", p.name, f.stem))?;
            }
        }
        Ok(c)
    }

    fn check_roles(&self) -> Result<(), String> {
        for (name, r) in &self.roles {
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
        }
        Ok(())
    }

    /// The file as one figure needs it: the parts he wears, the joints of his role, and his arms bent to what he holds.
    /// Everything that lofts, paints or moves a man takes this, so a role is data and nothing else.
    ///
    /// # Errors
    /// A role that is none.
    pub fn resolved(&self, f: &Figure) -> Result<Config, String> {
        let role = self
            .roles
            .get(&f.role)
            .ok_or_else(|| format!("figures.{}.role: no role `{}`", f.stem, f.role))?;
        let mut c = self.clone();
        c.figures = vec![f.clone()];
        c.parts.retain(|p| {
            p.only.as_ref().is_none_or(|k| *k == f.kit)
                && (p.group.is_empty() || role.wears.contains(&p.group))
        });
        c.joints
            .extend(role.joints.iter().map(|(k, v)| (k.clone(), *v)));
        c.muzzle = role.muzzle.clone();
        super::rig::hold(&mut c, self, role);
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
        range("folds.long_mm", f.long_mm, 5, 2000)?;
        range("folds.wide_mm", f.wide_mm, 5, 2000)?;
        range("folds.slant", f.slant, -3000, 3000)?;
        range("folds.wander_mm", f.wander_mm, 0, 1000)?;
        range("folds.step_mm", f.step_mm, 1, 200)?;
        range("folds.depth", f.depth, 0, 5000)?;
        range("folds.most", f.most, 0, 900)?;
        range("folds.open", f.open, 0, 1000)?;
        range("folds.reach_mm", f.reach_mm, 1, 2000)?;
        let mat = |n: &String| self.materials.iter().any(|(m, _)| m == n);
        if let Some(m) = f.mats.iter().find(|m| !mat(m)) {
            return Err(format!("paint.folds.mats: no material `{m}`"));
        }
        if let Some(j) = f.joints.iter().find(|j| !self.joints.contains_key(*j)) {
            return Err(format!("paint.folds.joints: no joint `{j}`"));
        }
        for (i, m) in pt.marks.iter().enumerate() {
            let at = |field: &str| format!("marks[{i}].{field}");
            if !mat(&m.mat) {
                return Err(format!("paint.marks[{i}].mat: no material `{}`", m.mat));
            }
            if !self.joints.contains_key(&m.j) {
                return Err(format!("paint.marks[{i}].j: no joint `{}`", m.j));
            }
            for r in m.r {
                range(&at("r"), r, 1, 2000)?;
            }
            range(&at("gain"), m.gain, 0, 2000)?;
            range(&at("soft"), m.soft, 0, 999)?;
        }
        pt.team.check()
    }

    fn check_part(&self, p: &Part, all: &Config) -> Result<(), String> {
        if !NODES.contains(&p.node.as_str()) {
            return Err(format!("node: `{}` is no node of a figure", p.node));
        }
        if let Some(k) = &p.only
            && !all.figures.iter().any(|f| f.kit == *k)
        {
            return Err(format!("only: no figure has the kit `{k}`"));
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
