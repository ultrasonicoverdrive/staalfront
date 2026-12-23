//! The numbers of the v6 infantry, read from `assets/design/infantry_v6.ron` (compiled in): the joints of the stance,
//! the rings every part is lofted over, the materials and palettes, and the paint (WP11.13a; PLAN section 5 rule 6:
//! what tunes the look is data). A new figure or another stance is a change of that file, not of the recipe.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::kit::{P, TEAM};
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
    /// The value of [`Part::only`] this figure answers to.
    pub kit: String,
    pub palette: BTreeMap<String, [u8; 3]>,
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
    /// The material from this ring to the next one that is kept (and of the cap when it is the last).
    pub mat: String,
}

/// A part: a closed skin lofted over its rings.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    pub node: String,
    /// Only the figure with this kit wears it.
    #[serde(default)]
    pub only: Option<String>,
    /// Corners of a ring at level 0, 1 and 2; 0 leaves the part out at that level.
    pub sides: (u32, u32, u32),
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
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub figures: Vec<Figure>,
    /// Material name and its surface (a name of `PaintCfg::kinds`).
    pub materials: Vec<(String, String)>,
    pub joints: BTreeMap<String, P>,
    /// Where the shot leaves the barrel.
    pub muzzle: P,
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
        let c: Config = ron::from_str(text).map_err(|e| e.to_string())?;
        for (k, p) in &c.joints {
            if p.iter().any(|v| v.abs() > 2000) {
                return Err(format!("joints.{k}: {p:?} is over 2 m from the origin"));
            }
        }
        if c.muzzle.iter().any(|v| v.abs() > 2000) {
            return Err(format!("muzzle: {:?} is over 2 m away", c.muzzle));
        }
        for g in [c.grow.0, c.grow.1, c.grow.2] {
            if !(1000..=1400).contains(&g) {
                return Err(format!("grow: {g} must be 1000 to 1400"));
            }
        }
        if !c.materials.iter().any(|(n, _)| n == TEAM) {
            return Err("materials: no `team`".into());
        }
        for f in &c.figures {
            for (m, _) in &c.materials {
                if !f.palette.contains_key(m) {
                    return Err(format!("figures.{}.palette: no `{m}`", f.stem));
                }
            }
        }
        for p in &c.parts {
            c.check_part(p)
                .map_err(|e| format!("parts.{}.{e}", p.name))?;
        }
        let pt = &c.paint;
        if !(64..=1024).contains(&pt.side) {
            return Err(format!("paint.side = {}: must be 64 to 1024", pt.side));
        }
        if pt.mask_steps > 16 {
            return Err(format!("paint.mask_steps = {}: at most 16", pt.mask_steps));
        }
        if !(0..=1000).contains(&pt.ao_strength) || pt.ao_reach_mm <= 0 {
            return Err("paint.ao_strength 0 to 1000 and paint.ao_reach_mm above 0".into());
        }
        if !(0..=1000).contains(&pt.low.ground) || pt.low.to_mm <= 0 {
            return Err("paint.low: ground 0 to 1000 and to_mm above 0".into());
        }
        pt.team.check()?;
        for (m, k) in &c.materials {
            if !PaintCfg::is_surface(k) {
                return Err(format!("materials.{m}: `{k}` is no surface"));
            }
        }
        Ok(c)
    }

    fn check_part(&self, p: &Part) -> Result<(), String> {
        if !NODES.contains(&p.node.as_str()) {
            return Err(format!("node: `{}` is no node of a figure", p.node));
        }
        if let Some(k) = &p.only
            && !self.figures.iter().any(|f| f.kit == *k)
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
        Ok(())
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
