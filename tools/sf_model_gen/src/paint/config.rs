//! The painter's numbers, read from `assets/config/model_paint.ron` (compiled in) and checked when
//! they load (PLAN section 5 rule 6: presentation data lives in RON, not in constants).

use serde::Deserialize;

/// The shipped file.
pub const PAINT_RON: &str = include_str!("../../../../assets/config/model_paint.ron");

type Rgb = [u8; 3];

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub pad_mm: i32,
    pub union_permille: i64,
    pub union_slack_mm2: i64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Team {
    pub min_ny: i32,
    pub grey: Rgb,
    pub side_slot: String,
    /// Faces that point up grow the mask this far (millimetres, in the horizontal plane) beyond a
    /// `team` face of the same height, so the stripes survive the mip levels at game size.
    pub grow_mm: i32,
    /// The mask grey is never shaded below this (per mille): the player colour is the colour times
    /// the brightness of the grey, so a mask in a recess would otherwise draw nearly black.
    pub light_floor: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Camo {
    pub slots: Vec<String>,
    /// The colour the three tones are added to, in place of the slot's palette colour.
    pub base: Rgb,
    pub cell_mm: i32,
    pub stretch_x: i32,
    pub warp_mm: i32,
    pub warp_cell_mm: i32,
    pub split_low: i32,
    pub split_high: i32,
    pub blend: i32,
    pub tones: [[i32; 3]; 3],
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Cell {
    pub cell_mm: i32,
    pub amount: i32,
}

/// The second paint (and a neutral third one) is taken down towards a dull olive: value and
/// saturation, per mille of the palette colour.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Grade {
    pub value: i32,
    pub saturation: i32,
}

/// Photo-like breakup without photographs: dirt as multi-octave value noise whose lookup position is
/// warped by a second noise, darkening towards `colour` (more on vertical faces), plus a fine mottling.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Grime {
    pub cell_mm: i32,
    pub octaves: u32,
    pub warp_mm: i32,
    pub warp_cell_mm: i32,
    pub from: i32,
    pub ramp: i32,
    pub strength: i32,
    pub colour: Rgb,
    pub vertical_boost: i32,
    pub fine_cell_mm: i32,
    pub fine_amount: i32,
}

/// Dirty streaks that run down the steep faces below a hatch.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Drip {
    pub radius_mm: i32,
    pub length_mm: i32,
    pub strength: i32,
    pub colour: Rgb,
    pub cell_xz_mm: i32,
    pub from: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Streak {
    pub cell_xz_mm: i32,
    pub cell_y_mm: i32,
    pub max_ny: i32,
    pub from: i32,
    pub ramp: i32,
    pub strength: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HatchStain {
    pub radius_mm: i32,
    pub strength: i32,
    pub colour: Rgb,
    pub min_ny: i32,
    pub lid_min_ny: i32,
    pub min_edge_mm: i32,
    pub group_mm: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Chip {
    pub width_mm: i32,
    pub hard_cos: i32,
    pub cell_mm: i32,
    pub from: i32,
    pub colour: Rgb,
    pub steel: Rgb,
    pub steel_from: i32,
    pub gate: i32,
    pub strength: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Dust {
    pub up_from: i32,
    pub floor: i32,
    pub strength: i32,
    pub colour: Rgb,
    pub cell_mm: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Mud {
    pub height_mm: i32,
    pub ragged_mm: i32,
    pub strength: i32,
    pub rubber_boost: i32,
    pub colour: Rgb,
    pub cell_mm: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Soot {
    pub floor: i32,
    pub anchors: Vec<(String, i32)>,
    pub strength: i32,
    pub colour: Rgb,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Ao {
    pub reach_mm: i32,
    pub offset_mm: i32,
    pub gain: i32,
    pub floor: i32,
    pub cavity_reach_mm: i32,
    pub cavity_strength: i32,
}

/// The look of one faction's vehicles (WP11.12b): the camouflage colour and the grade of the second
/// paint, in place of the config's own `camo.base`, `camo.tones` and `grade` for every model whose
/// stem starts with `<prefix>_`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FactionLook {
    pub prefix: String,
    pub camo_base: Rgb,
    pub camo_tones: [[i32; 3]; 3],
    pub grade: Grade,
}

/// What differs per vehicle kind (WP11.12b): the model whose stem is `<faction>_<role>` (or the stem
/// `<role>` itself). `side` is the image size; `hide_inner_z_mm` is where the inner faces of the
/// node `hide_inner_node` start to be hidden (the inner track faces of a tracked vehicle, `None`
/// for a wheeled vehicle or a vessel, whose inward faces are seen from above).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ModelRule {
    pub role: String,
    pub side: u32,
    pub hide_inner_z_mm: Option<i32>,
    /// Inner faces above this height are not hidden: the lining of an open bin is seen from above. `None` = no limit.
    #[serde(default)]
    pub hide_inner_top_mm: Option<i32>,
    /// `team.grow_mm` for this kind, `None` = the config's own.
    pub team_grow_mm: Option<i32>,
}

/// A row of rivets inset from every hard edge of a plate (WP11.12h).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Rivets {
    pub inset_mm: i32,
    pub spacing_mm: i32,
    pub radius_mm: i32,
    /// Edges shorter than this get no rivets (bolt heads, bevel ends).
    pub min_edge_mm: i32,
    pub strength: i32,
    pub light: Rgb,
    pub dark: Rgb,
}

/// A weld bead along a plate edge with a ripple (WP11.12h).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Weld {
    pub width_mm: i32,
    pub pitch_mm: i32,
    pub min_edge_mm: i32,
    pub strength: i32,
    pub colour: Rgb,
}

/// Track links on the triangles of the track band (the ones with the kit tone `tone`): dark gaps and a
/// lighter pin across the band, every `pitch_mm` along X (WP11.12h).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Links {
    pub tone: u16,
    pub pitch_mm: i32,
    pub gap_mm: i32,
    pub pin_mm: i32,
    pub strength: i32,
    pub pin_strength: i32,
    pub colour: Rgb,
    pub pin_colour: Rgb,
}

/// The painter layers only the kit's vehicles get (`assets/design/model_paint_vehicle.ron`, WP11.12h).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VehicleLayers {
    pub rivets: Rivets,
    pub weld: Weld,
    pub links: Links,
    /// The look of single models by file stem (WP11.12j): camouflage colours, which team faces become the mask
    /// and how worn the mask is. A stem not listed keeps the faction's look.
    #[serde(default)]
    pub looks: Vec<StemLook>,
    /// The wear of the team mask of the model being painted: set by [`Config::with_vehicle_look`] from its
    /// [`StemLook`], never read from a file.
    #[serde(skip)]
    pub team_wear: Option<TeamWear>,
}

/// The wear of the team colour (WP11.12j): the mask grey is darkened where a noise passes `from` (a worn,
/// dirty patch), and paint chips off along hard edges, showing the steel (alpha 255), so a stripe reads as
/// painted on and weathered instead of a solid slab. Per mille where it says so.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TeamWear {
    pub cell_mm: i32,
    pub from: i32,
    pub ramp: i32,
    /// How far towards `dark` the grey goes where the noise is at its worst.
    pub strength: i32,
    pub dark: Rgb,
    /// Chips: the mask is cut away (steel shows) within `chip_mm` of a hard edge where a second noise passes
    /// `chip_from`; `chip_mm` 0 = none.
    pub chip_mm: i32,
    pub chip_from: i32,
    pub chip_cell_mm: i32,
}

/// One model's look, see [`VehicleLayers::looks`].
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct StemLook {
    pub stem: String,
    pub camo_base: Rgb,
    pub camo_tones: [[i32; 3]; 3],
    /// `team.min_ny` for this model: -1000 lets team faces on the sides (flank panels, side plates) be the mask too.
    pub team_min_ny: i32,
    pub team_wear: TeamWear,
}

impl VehicleLayers {
    /// Range-check the layers.
    ///
    /// # Errors
    /// Text naming the field that is out of range.
    pub fn check(&self) -> Result<(), String> {
        let pm = |n: &str, v: i32| within(n, i64::from(v), 0, 1000);
        let r = &self.rivets;
        within("rivets.inset_mm", i64::from(r.inset_mm), 5, 500)?;
        within("rivets.spacing_mm", i64::from(r.spacing_mm), 20, 2000)?;
        within("rivets.radius_mm", i64::from(r.radius_mm), 2, 100)?;
        if 2 * r.radius_mm > r.spacing_mm {
            return Err("rivets: radius is more than half the spacing".into());
        }
        within("rivets.min_edge_mm", i64::from(r.min_edge_mm), 50, 20_000)?;
        pm("rivets.strength", r.strength)?;
        let w = &self.weld;
        within("weld.width_mm", i64::from(w.width_mm), 2, 200)?;
        within("weld.pitch_mm", i64::from(w.pitch_mm), 4, 500)?;
        within("weld.min_edge_mm", i64::from(w.min_edge_mm), 50, 20_000)?;
        pm("weld.strength", w.strength)?;
        let l = &self.links;
        within("links.tone", i64::from(l.tone), 1, 1000)?;
        within("links.pitch_mm", i64::from(l.pitch_mm), 20, 1000)?;
        within(
            "links.gap_mm",
            i64::from(l.gap_mm),
            1,
            i64::from(l.pitch_mm),
        )?;
        within(
            "links.pin_mm",
            i64::from(l.pin_mm),
            1,
            i64::from(l.pitch_mm),
        )?;
        pm("links.strength", l.strength)?;
        pm("links.pin_strength", l.pin_strength)?;
        let mut seen = std::collections::BTreeSet::new();
        for k in &self.looks {
            if !seen.insert(k.stem.as_str()) {
                return Err(format!("looks: `{}` twice", k.stem));
            }
            within("looks.team_min_ny", i64::from(k.team_min_ny), -1000, 1000)?;
            let w = &k.team_wear;
            within("team_wear.cell_mm", i64::from(w.cell_mm), 20, 5000)?;
            pm("team_wear.from", w.from)?;
            within("team_wear.ramp", i64::from(w.ramp), 1, 1000)?;
            pm("team_wear.strength", w.strength)?;
            within("team_wear.chip_mm", i64::from(w.chip_mm), 0, 200)?;
            pm("team_wear.chip_from", w.chip_from)?;
            within(
                "team_wear.chip_cell_mm",
                i64::from(w.chip_cell_mm),
                10,
                2000,
            )?;
        }
        Ok(())
    }
}

/// Every number of the painter.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub side: u32,
    pub gutter: u32,
    pub hidden_patch: u32,
    pub dilate_steps: u32,
    pub hidden_colour: Rgb,
    pub seed: u32,
    pub noise: bool,
    pub layer: Layer,
    pub hide_inner_z_mm: i32,
    /// The node whose inner faces `hide_inner_z_mm` hides (empty: none). [`Config::for_model`]
    /// sets it per model; the file's value is the proof tank's rule.
    pub hide_inner_node: String,
    /// [`ModelRule::hide_inner_top_mm`] of the model, set by [`Config::for_model`].
    #[serde(skip)]
    pub hide_inner_top_mm: Option<i32>,
    /// How many times coarser the texels of the node `load` are than the rest of the model: 1 to 4.
    pub load_texel: u32,
    /// Set by the infantry alone ([`Split`]); `None` charts as before, byte for byte.
    #[serde(skip)]
    pub split: Option<Split>,
    /// Per faction and per kind of vehicle, see [`Config::for_model`].
    pub factions: Vec<FactionLook>,
    pub models: Vec<ModelRule>,
    pub team: Team,
    pub camo: Camo,
    pub paint2: Cell,
    pub drift: Cell,
    pub grain: Cell,
    pub grade: Grade,
    pub grime: Grime,
    pub drip: Drip,
    pub streak: Streak,
    pub hatch_stain: HatchStain,
    pub chip: Chip,
    pub dust: Dust,
    pub mud: Mud,
    pub soot: Soot,
    pub ao: Ao,
    pub underside: i32,
    /// The extra layers of the kit's vehicles (WP11.12h); never in `model_paint.ron`, set by
    /// [`Config::with_vehicle`], so every other model paints as before.
    #[serde(skip)]
    pub vehicle: Option<VehicleLayers>,
    /// The paint of a burnt-out vehicle in place of every colour layer (WP11.12n-2); set by a wreck recipe alone.
    #[serde(skip)]
    pub burnt: Option<super::burnt::Burnt>,
}

/// Charts of one material each (WP11.13b-1): the border between two materials is then the edge of a triangle, as sharp as
/// the screen, and no longer a row of texels.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Split {
    /// The texel of a chart, in units of the atlas's texel.
    pub texel: i64,
    /// The materials with a texel of their own.
    pub of: Vec<(u8, i64)>,
}

fn within(name: &str, v: i64, lo: i64, hi: i64) -> Result<(), String> {
    if (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} = {v}: must be {lo} to {hi}"))
    }
}

const SLOTS: [&str; 6] = ["paint", "paint2", "metal", "rubber", "accent", "paint3"];

impl Config {
    /// Parse and range-check a config.
    ///
    /// # Errors
    /// Text naming the field when it does not parse or is out of range.
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: Config = ron::from_str(text).map_err(|e| e.to_string())?;
        c.check()?;
        Ok(c)
    }

    /// The shipped config.
    ///
    /// # Panics
    /// When the shipped file does not parse (a test pins it).
    pub fn shipped() -> Self {
        Self::parse(PAINT_RON).expect("assets/config/model_paint.ron")
    }

    /// The config for one model by its file stem (`meridian_heavy_tank`): the faction's camouflage
    /// and grade (`factions`, by the part before the first `_`) and the kind's image size, hidden
    /// inner faces and mask growth (`models`, by the rest of the stem). A stem no `models` entry
    /// names hides no inner faces and keeps the config's `side`; a faction no entry names keeps
    /// the config's own camouflage. The meridian entries repeat the config's numbers, so the proof tank
    /// of WP11.12a paints the same through here.
    pub fn for_model(&self, stem: &str) -> Self {
        let mut c = self.clone();
        let (faction, role) = stem.split_once('_').unwrap_or(("", stem));
        if let Some(f) = self.factions.iter().find(|f| f.prefix == faction) {
            c.camo.base = f.camo_base;
            c.camo.tones = f.camo_tones;
            c.grade = f.grade.clone();
        }
        match self.models.iter().find(|m| m.role == role) {
            Some(m) => {
                c.side = m.side;
                c.hide_inner_top_mm = m.hide_inner_top_mm;
                match m.hide_inner_z_mm {
                    Some(z) => c.hide_inner_z_mm = z,
                    None => c.hide_inner_node.clear(),
                }
                if let Some(g) = m.team_grow_mm {
                    c.team.grow_mm = g;
                }
            }
            None => c.hide_inner_node.clear(),
        }
        c
    }

    /// The same config with the vehicle layers (rivets, welds, track links) switched on.
    pub fn with_vehicle(&self, layers: VehicleLayers) -> Self {
        Self {
            vehicle: Some(layers),
            ..self.clone()
        }
    }

    /// [`Config::with_vehicle`] for the model `stem`: when `layers.looks` names the stem, its camouflage colours, its
    /// team mask rule and its team wear are used as well.
    pub fn with_vehicle_look(&self, stem: &str, layers: VehicleLayers) -> Self {
        let mut c = self.with_vehicle(layers);
        let look = c
            .vehicle
            .as_ref()
            .and_then(|v| v.looks.iter().find(|k| k.stem == stem).cloned());
        if let Some(k) = look {
            c.camo.base = k.camo_base;
            c.camo.tones = k.camo_tones;
            c.team.min_ny = k.team_min_ny;
            if let Some(v) = c.vehicle.as_mut() {
                v.team_wear = Some(k.team_wear);
            }
        }
        c
    }

    /// The same numbers with every noise switched off (the middle value everywhere): the painter is
    /// then a function of the geometry alone.
    pub fn without_noise(&self) -> Self {
        Self {
            noise: false,
            ..self.clone()
        }
    }

    fn check(&self) -> Result<(), String> {
        let pm = |n: &str, v: i32| within(n, i64::from(v), 0, 1000);
        within("side", i64::from(self.side), 64, 4096)?;
        if !self.side.is_power_of_two() {
            return Err(format!("side = {}: must be a power of two", self.side));
        }
        within("gutter", i64::from(self.gutter), 1, 8)?;
        within("hidden_patch", i64::from(self.hidden_patch), 2, 32)?;
        within("dilate_steps", i64::from(self.dilate_steps), 1, 16)?;
        within("layer.pad_mm", i64::from(self.layer.pad_mm), 0, 500)?;
        within(
            "layer.union_permille",
            self.layer.union_permille,
            1000,
            4000,
        )?;
        within(
            "layer.union_slack_mm2",
            self.layer.union_slack_mm2,
            0,
            4_000_000,
        )?;
        within(
            "hide_inner_z_mm",
            i64::from(self.hide_inner_z_mm),
            0,
            20_000,
        )?;
        within("load_texel", i64::from(self.load_texel), 1, 4)?;
        for f in &self.factions {
            if f.prefix.is_empty() {
                return Err("factions: empty prefix".into());
            }
            within("factions.grade.value", i64::from(f.grade.value), 200, 1200)?;
            within(
                "factions.grade.saturation",
                i64::from(f.grade.saturation),
                0,
                1500,
            )?;
            for t in f.camo_tones {
                for o in t {
                    within("factions.camo_tones", i64::from(o), -80, 80)?;
                }
            }
        }
        for m in &self.models {
            if m.role.is_empty() {
                return Err("models: empty role".into());
            }
            within("models.side", i64::from(m.side), 64, 4096)?;
            if !m.side.is_power_of_two() {
                return Err(format!("models.side = {}: must be a power of two", m.side));
            }
            if let Some(z) = m.hide_inner_z_mm {
                within("models.hide_inner_z_mm", i64::from(z), 0, 20_000)?;
            }
            if let Some(y) = m.hide_inner_top_mm {
                within("models.hide_inner_top_mm", i64::from(y), 0, 20_000)?;
            }
            if let Some(g) = m.team_grow_mm {
                within("models.team_grow_mm", i64::from(g), 0, 400)?;
            }
        }
        pm("team.min_ny", self.team.min_ny)?;
        within("team.grow_mm", i64::from(self.team.grow_mm), 0, 400)?;
        pm("team.light_floor", self.team.light_floor)?;
        if !SLOTS.contains(&self.team.side_slot.as_str()) {
            return Err(format!(
                "team.side_slot {:?}: not a slot",
                self.team.side_slot
            ));
        }
        for s in &self.camo.slots {
            if !SLOTS.contains(&s.as_str()) {
                return Err(format!("camo.slots {s:?}: not a slot"));
            }
        }
        within("grade.value", i64::from(self.grade.value), 200, 1200)?;
        within(
            "grade.saturation",
            i64::from(self.grade.saturation),
            0,
            1500,
        )?;
        let g = &self.grime;
        within("grime.cell_mm", i64::from(g.cell_mm), 50, 8000)?;
        within("grime.octaves", i64::from(g.octaves), 1, 6)?;
        within("grime.warp_mm", i64::from(g.warp_mm), 0, 4000)?;
        within("grime.warp_cell_mm", i64::from(g.warp_cell_mm), 50, 8000)?;
        within("grime.from", i64::from(g.from), 0, 1023)?;
        within("grime.ramp", i64::from(g.ramp), 1, 1023)?;
        pm("grime.strength", g.strength)?;
        within("grime.vertical_boost", i64::from(g.vertical_boost), 0, 3000)?;
        within("grime.fine_cell_mm", i64::from(g.fine_cell_mm), 20, 2000)?;
        pm("grime.fine_amount", g.fine_amount)?;
        let d = &self.drip;
        within("drip.radius_mm", i64::from(d.radius_mm), 50, 3000)?;
        within("drip.length_mm", i64::from(d.length_mm), 100, 6000)?;
        pm("drip.strength", d.strength)?;
        within("drip.cell_xz_mm", i64::from(d.cell_xz_mm), 20, 2000)?;
        within("drip.from", i64::from(d.from), 0, 1023)?;
        within("camo.cell_mm", i64::from(self.camo.cell_mm), 200, 8000)?;
        within("camo.stretch_x", i64::from(self.camo.stretch_x), 500, 4000)?;
        within("camo.warp_mm", i64::from(self.camo.warp_mm), 0, 4000)?;
        within(
            "camo.warp_cell_mm",
            i64::from(self.camo.warp_cell_mm),
            100,
            8000,
        )?;
        pm("camo.split_low", self.camo.split_low)?;
        pm("camo.split_high", self.camo.split_high)?;
        if self.camo.split_low >= self.camo.split_high {
            return Err("camo.split_low must be under camo.split_high".into());
        }
        within("camo.blend", i64::from(self.camo.blend), 1, 500)?;
        for t in self.camo.tones {
            for o in t {
                within("camo.tones", i64::from(o), -80, 80)?;
            }
        }
        for (n, c) in [
            ("paint2", &self.paint2),
            ("drift", &self.drift),
            ("grain", &self.grain),
        ] {
            within(&format!("{n}.cell_mm"), i64::from(c.cell_mm), 20, 8000)?;
            pm(&format!("{n}.amount"), c.amount)?;
        }
        let s = &self.streak;
        within("streak.cell_xz_mm", i64::from(s.cell_xz_mm), 20, 2000)?;
        within("streak.cell_y_mm", i64::from(s.cell_y_mm), 100, 8000)?;
        pm("streak.max_ny", s.max_ny)?;
        pm("streak.from", s.from)?;
        within("streak.ramp", i64::from(s.ramp), 1, 1000)?;
        pm("streak.strength", s.strength)?;
        let h = &self.hatch_stain;
        within("hatch_stain.radius_mm", i64::from(h.radius_mm), 50, 3000)?;
        pm("hatch_stain.strength", h.strength)?;
        pm("hatch_stain.min_ny", h.min_ny)?;
        pm("hatch_stain.lid_min_ny", h.lid_min_ny)?;
        within(
            "hatch_stain.min_edge_mm",
            i64::from(h.min_edge_mm),
            10,
            1000,
        )?;
        within("hatch_stain.group_mm", i64::from(h.group_mm), 10, 3000)?;
        let c = &self.chip;
        within("chip.width_mm", i64::from(c.width_mm), 5, 300)?;
        within("chip.hard_cos", i64::from(c.hard_cos), 0, 1000)?;
        within("chip.cell_mm", i64::from(c.cell_mm), 10, 2000)?;
        within("chip.from", i64::from(c.from), 0, 1023)?;
        within("chip.steel_from", i64::from(c.steel_from), 0, 1023)?;
        within("chip.gate", i64::from(c.gate), 1, 1023)?;
        pm("chip.strength", c.strength)?;
        pm("dust.up_from", self.dust.up_from)?;
        pm("dust.floor", self.dust.floor)?;
        pm("soot.floor", self.soot.floor)?;
        pm("dust.strength", self.dust.strength)?;
        within("dust.cell_mm", i64::from(self.dust.cell_mm), 20, 4000)?;
        let m = &self.mud;
        within("mud.height_mm", i64::from(m.height_mm), 50, 3000)?;
        within("mud.ragged_mm", i64::from(m.ragged_mm), 0, 2000)?;
        pm("mud.strength", m.strength)?;
        pm("mud.rubber_boost", m.rubber_boost)?;
        within("mud.cell_mm", i64::from(m.cell_mm), 20, 4000)?;
        pm("soot.strength", self.soot.strength)?;
        for (p, r) in &self.soot.anchors {
            if p.is_empty() {
                return Err("soot.anchors: empty prefix".into());
            }
            within("soot.anchors radius", i64::from(*r), 20, 4000)?;
        }
        let a = &self.ao;
        within("ao.reach_mm", i64::from(a.reach_mm), 100, 8000)?;
        within("ao.offset_mm", i64::from(a.offset_mm), 1, 100)?;
        within("ao.gain", i64::from(a.gain), 0, 4000)?;
        pm("ao.floor", a.floor)?;
        within("ao.cavity_reach_mm", i64::from(a.cavity_reach_mm), 10, 1000)?;
        if a.cavity_reach_mm > a.reach_mm {
            return Err("ao.cavity_reach_mm is longer than ao.reach_mm".into());
        }
        pm("ao.cavity_strength", a.cavity_strength)?;
        pm("underside", self.underside)?;
        Ok(())
    }
}
