//! The numbers of the v6 player structures (WP11.12l-0): `assets/design/structures_v6.ron`, parsed and checked on load.

use serde::Deserialize;

use crate::v6::kit::arch_config::BUILDING_BUDGET;

/// The shipped file.
pub const STRUCTURES_RON: &str = include_str!("../../../../../assets/design/structures_v6.ron");

type Rgb = [u8; 3];

/// A material the structures add to the kit's: name, sRGB, the props painter's surface (`team` = the team mask).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ExtraMaterial {
    pub name: String,
    pub srgb: Rgb,
    pub surface: String,
}

/// The team colour rules.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TeamRules {
    pub band_permille: (i32, i32),
    pub panel_cap_mm: i32,
}

/// How a foundation is laid.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Foundation {
    /// A poured concrete slab with formwork and rebar.
    Slab,
    /// A graded earth pad with pegs and string lines.
    Earthwork,
}

/// One record of `unit_defs.ron` the concept structures replace.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub kind: u32,
    pub id: String,
    /// Footprint in cells (x, z).
    pub cells: (i32, i32),
    pub team_aim_permille: i32,
    pub foundation: Foundation,
    /// Triangle aim per level.
    pub tris: (usize, usize, usize),
}

/// The rules of the states.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct States {
    pub slab_mm: i32,
    pub earthwork_mm: i32,
    pub inset_mm: i32,
    pub scaffold_cut_permille: i32,
    pub heavy_cut_permille: i32,
    pub heavy_rise_permille: i32,
    pub ruin_cut_permille: i32,
    pub cap_mm: i32,
    pub soot_permille: u16,
    pub char_permille: u16,
    pub scar_reach_permille: i32,
    pub break_band_mm: i32,
    pub debris_damaged: (u32, u32, u32),
    pub debris_heavy: (u32, u32, u32),
}

/// The image.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Paint {
    pub side: u32,
}

/// A canvas sheet spanning bays between poles ([`super::cloth::spans`]).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Spans {
    /// Bays along x and z, and the size of one bay.
    pub bays: (i32, i32),
    pub bay_mm: (i32, i32),
    pub pole_h_mm: i32,
    pub pole_r_mm: i32,
    /// How far the middle of a bay hangs.
    pub sag_mm: i32,
    pub thick_mm: i32,
    /// Cells per bay at level 0 (halved per level).
    pub cells: (i32, i32),
}

/// Cloth thrown over a stack of crates ([`super::cloth::draped_stack`]).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Drape {
    /// The stack under the cloth: width along x, depth along z, height.
    pub stack_mm: (i32, i32, i32),
    /// The cloth stands this far off the stack, and hangs to this height above the ground.
    pub off_mm: i32,
    pub hem_mm: i32,
    /// The pleats of a skirt: how many across a side at most and how far they stand out at the hem.
    pub pleats: i32,
    pub pleat_mm: i32,
    pub sag_mm: i32,
    pub thick_mm: i32,
    /// Cells per side across the skirt and down it at level 0.
    pub cells: (i32, i32),
}

/// A plank hut under a canvas roof ([`super::cloth::canvas_hut`]); the door is in the +x gable.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Hut {
    pub len_mm: i32,
    pub width_mm: i32,
    pub wall_mm: i32,
    pub ridge_mm: i32,
    pub eave_mm: i32,
    pub sag_mm: i32,
    pub door_w_mm: i32,
    pub door_h_mm: i32,
}

/// A door flap ([`super::cloth::flap`]): a canvas sheet hung from a header and tied back to one side.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Flap {
    pub w_mm: i32,
    pub h_mm: i32,
    /// How far the lower inner corner is pulled up and sideways by the tie.
    pub tie_up_mm: i32,
    pub tie_in_mm: i32,
    pub sag_mm: i32,
    pub thick_mm: i32,
    pub cells: (i32, i32),
}

/// The cloth pieces (WP11.12l-1).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Cloth {
    pub spans: Spans,
    pub drape: Drape,
    pub hut: Hut,
    pub flap: Flap,
}

/// The whole file.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub cell_mm: i32,
    pub materials: Vec<ExtraMaterial>,
    pub team: TeamRules,
    pub records: Vec<Record>,
    pub states: States,
    pub paint: Paint,
    pub cloth: Cloth,
}

/// The surfaces an extra material may name (those of the props painter the structures use).
pub const SURFACES: [&str; 6] = ["team", "earth", "plain", "metal", "concrete", "plate"];

impl Config {
    /// Parse and check a file.
    ///
    /// # Errors
    /// Text naming every field that is wrong.
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: Config = ron::from_str(text).map_err(|e| e.to_string())?;
        let mut e = Vec::new();
        let mut within = |name: &str, v: i64, lo: i64, hi: i64| {
            if !(lo..=hi).contains(&v) {
                e.push(format!("{name} = {v}: want {lo} to {hi}"));
            }
        };
        within("cell_mm", c.cell_mm.into(), 1000, 10_000);
        let (lo, hi) = c.team.band_permille;
        within("team.band_permille.0", lo.into(), 50, 500);
        within("team.band_permille.1", hi.into(), i64::from(lo) + 1, 500);
        within("team.panel_cap_mm", c.team.panel_cap_mm.into(), 200, 4000);
        let s = &c.states;
        within("states.slab_mm", s.slab_mm.into(), 50, 1000);
        within("states.earthwork_mm", s.earthwork_mm.into(), 50, 1000);
        within("states.inset_mm", s.inset_mm.into(), 0, 1500);
        within(
            "states.scaffold_cut_permille",
            s.scaffold_cut_permille.into(),
            200,
            900,
        );
        within(
            "states.heavy_cut_permille",
            s.heavy_cut_permille.into(),
            200,
            900,
        );
        within(
            "states.heavy_rise_permille",
            s.heavy_rise_permille.into(),
            0,
            500,
        );
        within(
            "states.ruin_cut_permille",
            s.ruin_cut_permille.into(),
            50,
            i64::from(s.heavy_cut_permille) - 1,
        );
        within("states.cap_mm", s.cap_mm.into(), 50, 1000);
        within("states.soot_permille", s.soot_permille.into(), 100, 1000);
        within(
            "states.char_permille",
            s.char_permille.into(),
            50,
            s.soot_permille.into(),
        );
        within(
            "states.scar_reach_permille",
            s.scar_reach_permille.into(),
            1000,
            4000,
        );
        within("states.break_band_mm", s.break_band_mm.into(), 0, 3000);
        let cl = &c.cloth;
        let (sp, dr, hu, fl) = (&cl.spans, &cl.drape, &cl.hut, &cl.flap);
        within("cloth.spans.bays.0", sp.bays.0.into(), 1, 6);
        within("cloth.spans.bays.1", sp.bays.1.into(), 1, 6);
        within("cloth.spans.bay_mm.0", sp.bay_mm.0.into(), 1200, 5000);
        within("cloth.spans.bay_mm.1", sp.bay_mm.1.into(), 1200, 5000);
        within("cloth.spans.pole_h_mm", sp.pole_h_mm.into(), 1500, 5000);
        within("cloth.spans.pole_r_mm", sp.pole_r_mm.into(), 20, 150);
        within("cloth.spans.sag_mm", sp.sag_mm.into(), 0, 900);
        within("cloth.spans.thick_mm", sp.thick_mm.into(), 5, 60);
        within("cloth.spans.cells.0", sp.cells.0.into(), 2, 12);
        within("cloth.spans.cells.1", sp.cells.1.into(), 2, 12);
        within("cloth.drape.stack_mm.0", dr.stack_mm.0.into(), 600, 5000);
        within("cloth.drape.stack_mm.1", dr.stack_mm.1.into(), 600, 5000);
        within("cloth.drape.stack_mm.2", dr.stack_mm.2.into(), 400, 3000);
        within("cloth.drape.off_mm", dr.off_mm.into(), 0, 400);
        within("cloth.drape.hem_mm", dr.hem_mm.into(), 0, 600);
        within("cloth.drape.pleats", dr.pleats.into(), 1, 16);
        within("cloth.drape.pleat_mm", dr.pleat_mm.into(), 0, 400);
        within("cloth.drape.sag_mm", dr.sag_mm.into(), 0, 400);
        within("cloth.drape.thick_mm", dr.thick_mm.into(), 5, 60);
        within("cloth.drape.cells.0", dr.cells.0.into(), 2, 24);
        within("cloth.drape.cells.1", dr.cells.1.into(), 2, 12);
        within("cloth.hut.len_mm", hu.len_mm.into(), 2400, 10_000);
        within("cloth.hut.width_mm", hu.width_mm.into(), 2000, 6000);
        within("cloth.hut.wall_mm", hu.wall_mm.into(), 1800, 3000);
        within(
            "cloth.hut.ridge_mm",
            hu.ridge_mm.into(),
            i64::from(hu.wall_mm) + 400,
            6000,
        );
        within("cloth.hut.eave_mm", hu.eave_mm.into(), 0, 800);
        within("cloth.hut.sag_mm", hu.sag_mm.into(), 0, 400);
        within("cloth.hut.door_w_mm", hu.door_w_mm.into(), 700, 1600);
        within(
            "cloth.hut.door_h_mm",
            hu.door_h_mm.into(),
            1700,
            i64::from(hu.wall_mm) - 100,
        );
        within("cloth.flap.w_mm", fl.w_mm.into(), 400, 2000);
        within("cloth.flap.h_mm", fl.h_mm.into(), 1000, 3000);
        within(
            "cloth.flap.tie_up_mm",
            fl.tie_up_mm.into(),
            0,
            i64::from(fl.h_mm) * 3 / 4,
        );
        within(
            "cloth.flap.tie_in_mm",
            fl.tie_in_mm.into(),
            0,
            i64::from(fl.w_mm),
        );
        within("cloth.flap.sag_mm", fl.sag_mm.into(), 0, 300);
        within("cloth.flap.thick_mm", fl.thick_mm.into(), 5, 60);
        within("cloth.flap.cells.0", fl.cells.0.into(), 2, 12);
        within("cloth.flap.cells.1", fl.cells.1.into(), 2, 12);
        for (name, d) in [
            ("states.debris_damaged", s.debris_damaged),
            ("states.debris_heavy", s.debris_heavy),
        ] {
            if d.1 > d.0 || d.2 > d.1 || d.0 > 40 {
                e.push(format!(
                    "{name} = {d:?}: falls from level to level, at most 40"
                ));
            }
        }
        if !(256..=2048).contains(&c.paint.side) || !c.paint.side.is_power_of_two() {
            e.push(format!(
                "paint.side = {}: a power of two, 256 to 2048",
                c.paint.side
            ));
        }
        for (i, m) in c.materials.iter().enumerate() {
            if c.materials[..i].iter().any(|o| o.name == m.name) {
                e.push(format!("materials[{i}]: `{}` twice", m.name));
            }
            if !SURFACES.contains(&m.surface.as_str()) {
                e.push(format!(
                    "materials[{i}] `{}`: surface `{}` is none of {SURFACES:?}",
                    m.name, m.surface
                ));
            }
        }
        if !c
            .materials
            .iter()
            .any(|m| m.name == crate::kit::TEAM && m.surface == "team")
        {
            e.push("materials: no `team` with surface `team`".into());
        }
        for (i, r) in c.records.iter().enumerate() {
            if c.records[..i]
                .iter()
                .any(|o| o.id == r.id || o.kind == r.kind)
            {
                e.push(format!("records[{i}] `{}`: id or kind twice", r.id));
            }
            if !(1..=6).contains(&r.cells.0) || !(1..=6).contains(&r.cells.1) {
                e.push(format!(
                    "records[{i}] `{}`: cells {:?}, 1 to 6",
                    r.id, r.cells
                ));
            }
            if r.team_aim_permille < lo || r.team_aim_permille > hi {
                e.push(format!(
                    "records[{i}] `{}`: team_aim_permille {} outside the band {lo}..={hi}",
                    r.id, r.team_aim_permille
                ));
            }
            let t = [r.tris.0, r.tris.1, r.tris.2];
            if t[1] > t[0] || t[2] > t[1] || (0..3).any(|l| t[l] > BUILDING_BUDGET[l]) {
                e.push(format!(
                    "records[{i}] `{}`: tris {t:?} must fall and fit {BUILDING_BUDGET:?}",
                    r.id
                ));
            }
        }
        if e.is_empty() {
            Ok(c)
        } else {
            Err(e.join("; "))
        }
    }

    /// The shipped file.
    ///
    /// # Panics
    /// When it does not parse (a test pins it).
    pub fn shipped() -> Self {
        Self::parse(STRUCTURES_RON)
            .unwrap_or_else(|e| panic!("assets/design/structures_v6.ron: {e}"))
    }

    /// The record `id`.
    ///
    /// # Panics
    /// When there is none.
    pub fn record(&self, id: &str) -> &Record {
        self.records
            .iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("structures_v6.ron: no record `{id}`"))
    }
}
