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
    /// The finished model lands in this band.
    pub band_permille: (i32, i32),
    /// Every other state keeps at least this much (a marker) and at most the band's top.
    pub floor_permille: i32,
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
    /// The break of the heavily damaged state: every volume is cut in `heavy_cells` (along x, along z), each cell at
    /// its own height between these shares of the roof level; the first cell of the first volume keeps its roof.
    pub heavy_cells: (i32, i32),
    pub heavy_jag_permille: (i32, i32),
    pub ruin_cut_permille: i32,
    pub cap_mm: i32,
    pub soot_permille: u16,
    pub char_permille: u16,
    pub scar_reach_permille: i32,
    pub break_band_mm: i32,
    /// The soot under a break, per mille (lighter than the char round a scar).
    pub break_soot_permille: u16,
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

/// A timber gantry crane ([`super::pieces::gantry`]): A-frame legs at the two ends of the span, a girder, a trolley with
/// a cable and a hook.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Gantry {
    pub span_mm: i32,
    pub height_mm: i32,
    /// The A-frame's width on the ground and at the top.
    pub base_mm: i32,
    pub top_mm: i32,
    pub post_mm: i32,
    pub rung_mm: i32,
    pub rungs: i32,
    /// The girder's width and height.
    pub girder_mm: (i32, i32),
    /// A sleeper under each leg: length along x, height, width along z.
    pub foot_mm: (i32, i32, i32),
    pub trolley_mm: (i32, i32, i32),
    pub cable_mm: i32,
    /// How far the hook hangs under the girder.
    pub drop_mm: i32,
}

/// A lattice radio mast with whip antennas ([`super::pieces::mast`]).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Mast {
    pub height_mm: i32,
    pub base_mm: i32,
    pub top_mm: i32,
    pub bays: i32,
    pub leg_mm: i32,
    pub bar_mm: i32,
    /// The three whips' heights above the top, and their radius.
    pub whips_mm: (i32, i32, i32),
    pub whip_mm: i32,
}

/// A satellite dish on an arm ([`super::pieces::dish`]); `turn` and `tilt` in sixty-fourths of a turn.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Dish {
    pub radius_mm: i32,
    pub depth_mm: i32,
    pub segs: u32,
    pub arm_mm: i32,
    pub turn: i32,
    pub tilt: i32,
}

/// A horizontal fuel tank on two cradles, along x ([`super::pieces::tank`]).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Tank {
    pub len_mm: i32,
    pub radius_mm: i32,
    pub cradle_mm: i32,
    pub cap_mm: i32,
    pub sides: u32,
}

/// A generator set on skids ([`super::pieces::machine`]).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    pub size_mm: (i32, i32, i32),
    pub skid_mm: i32,
    /// The exhaust pipe: height above the top, radius.
    pub pipe_mm: (i32, i32),
    pub vents: i32,
}

/// The faction pieces of the construction center (WP11.12l-2).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Pieces {
    pub gantry: Gantry,
    pub mast: Mast,
    pub dish: Dish,
    pub tank: Tank,
    pub machine: Machine,
}

/// The farmhouse of the construction center.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct House {
    pub len_mm: i32,
    pub depth_mm: i32,
    pub wall_mm: i32,
    pub at_mm: (i32, i32),
    pub dormers_mm: (i32, i32),
    pub chimney_x_mm: i32,
    pub door_x_mm: i32,
    pub roof_level_mm: i32,
}

/// The flat-roofed annex.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Annex {
    pub len_mm: i32,
    pub depth_mm: i32,
    pub wall_mm: i32,
    pub roof_mm: i32,
    pub courses: i32,
}

/// Where everything of the construction center stands (WP11.12l-2).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Center {
    pub house: House,
    pub annex: Annex,
    /// The yard apron: x range, z range, height.
    pub apron_mm: ((i32, i32), (i32, i32), i32),
    pub gantry_at_mm: (i32, i32),
    pub trolley_z_mm: i32,
    /// The mast shrinks to this share of its height when it is hit hard.
    pub mast_stub_permille: i32,
    pub stack_at_mm: (i32, i32),
    pub machine_at_mm: (i32, i32),
    pub tank_at_mm: (i32, i32),
    pub dish_at_mm: (i32, i32),
    pub mast_at_mm: (i32, i32),
    pub crates_mm: Vec<(i32, i32)>,
    pub floods_mm: Vec<(i32, i32)>,
    pub sandbags_mm: Vec<(i32, i32)>,
    pub tarp_mm: i32,
    /// The left edge of each roof tarp on the front slope, then on the back slope.
    pub tarps_x_mm: Vec<i32>,
    pub back_tarps_x_mm: Vec<i32>,
    /// A tarp lies this far over the slope, between these fractions (per mille from the ridge).
    pub tarp_lift_mm: i32,
    pub tarp_slope_permille: (i32, i32),
    /// Thin worn painted edge lines on the apron: x0, z0, x1, z1.
    pub stripes_mm: Vec<(i32, i32, i32, i32)>,
    /// The banner on the front wall: x of its left edge, width, top, drop.
    pub banner_mm: (i32, i32, i32, i32),
    pub awning: Awning,
    /// The porch roof over the door: width, depth, height at the wall, height at the front.
    pub porch_mm: (i32, i32, i32, i32),
    /// Patches of bare brick on the front plaster: x from the house middle, y, width, height.
    pub bricks_mm: Vec<(i32, i32, i32, i32)>,
    /// The table under the awning (x, z).
    pub table_at_mm: (i32, i32),
    /// The worn earth over the apron edge: how far it reaches in and out.
    pub dirt_mm: (i32, i32),
}

/// The awning against the annex: a canvas on poles sloping from the wall to the yard, in bays (one of them team).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Awning {
    pub x_mm: (i32, i32),
    pub bays: i32,
    pub team_bay: i32,
    /// z of the wall and of the front poles.
    pub z_mm: (i32, i32),
    /// Height at the wall and at the front.
    pub y_mm: (i32, i32),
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
    pub pieces: Pieces,
    pub construction_center: Center,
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
        within(
            "team.floor_permille",
            c.team.floor_permille.into(),
            1,
            i64::from(lo),
        );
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
        within("states.heavy_cells.0", s.heavy_cells.0.into(), 1, 8);
        within("states.heavy_cells.1", s.heavy_cells.1.into(), 1, 8);
        within(
            "states.heavy_jag_permille.0",
            s.heavy_jag_permille.0.into(),
            200,
            900,
        );
        within(
            "states.heavy_jag_permille.1",
            s.heavy_jag_permille.1.into(),
            i64::from(s.heavy_jag_permille.0) + 1,
            1000,
        );
        within(
            "states.ruin_cut_permille",
            s.ruin_cut_permille.into(),
            50,
            i64::from(s.heavy_jag_permille.0) - 1,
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
        within(
            "states.break_soot_permille",
            s.break_soot_permille.into(),
            s.char_permille.into(),
            1000,
        );
        let (pc, cc) = (&c.pieces, &c.construction_center);
        within(
            "pieces.gantry.span_mm",
            pc.gantry.span_mm.into(),
            3000,
            12_000,
        );
        within(
            "pieces.gantry.height_mm",
            pc.gantry.height_mm.into(),
            3000,
            9000,
        );
        within("pieces.gantry.base_mm", pc.gantry.base_mm.into(), 800, 4000);
        within(
            "pieces.gantry.top_mm",
            pc.gantry.top_mm.into(),
            300,
            pc.gantry.base_mm.into(),
        );
        within("pieces.gantry.post_mm", pc.gantry.post_mm.into(), 100, 600);
        within("pieces.gantry.rung_mm", pc.gantry.rung_mm.into(), 60, 400);
        within("pieces.gantry.rungs", pc.gantry.rungs.into(), 1, 6);
        within(
            "pieces.gantry.drop_mm",
            pc.gantry.drop_mm.into(),
            500,
            i64::from(pc.gantry.height_mm) - 500,
        );
        within(
            "pieces.mast.height_mm",
            pc.mast.height_mm.into(),
            4000,
            20_000,
        );
        within("pieces.mast.base_mm", pc.mast.base_mm.into(), 600, 3000);
        within(
            "pieces.mast.top_mm",
            pc.mast.top_mm.into(),
            200,
            pc.mast.base_mm.into(),
        );
        within("pieces.mast.bays", pc.mast.bays.into(), 2, 8);
        within("pieces.mast.leg_mm", pc.mast.leg_mm.into(), 20, 120);
        within("pieces.mast.bar_mm", pc.mast.bar_mm.into(), 10, 80);
        within("pieces.dish.radius_mm", pc.dish.radius_mm.into(), 300, 2500);
        within("pieces.dish.depth_mm", pc.dish.depth_mm.into(), 50, 900);
        within("pieces.dish.segs", pc.dish.segs.into(), 6, 24);
        within("pieces.tank.len_mm", pc.tank.len_mm.into(), 1500, 6000);
        within("pieces.tank.radius_mm", pc.tank.radius_mm.into(), 300, 1500);
        within("pieces.tank.sides", pc.tank.sides.into(), 6, 24);
        within(
            "pieces.machine.size_mm.0",
            pc.machine.size_mm.0.into(),
            800,
            4000,
        );
        within(
            "pieces.machine.size_mm.1",
            pc.machine.size_mm.1.into(),
            600,
            3000,
        );
        within(
            "pieces.machine.size_mm.2",
            pc.machine.size_mm.2.into(),
            600,
            3000,
        );
        within(
            "construction_center.house.len_mm",
            cc.house.len_mm.into(),
            4000,
            14_000,
        );
        within(
            "construction_center.house.depth_mm",
            cc.house.depth_mm.into(),
            3000,
            8000,
        );
        within(
            "construction_center.house.wall_mm",
            cc.house.wall_mm.into(),
            3000,
            7000,
        );
        within(
            "construction_center.house.roof_level_mm",
            cc.house.roof_level_mm.into(),
            2000,
            8000,
        );
        within(
            "construction_center.annex.len_mm",
            cc.annex.len_mm.into(),
            2000,
            6000,
        );
        within(
            "construction_center.annex.depth_mm",
            cc.annex.depth_mm.into(),
            2000,
            6000,
        );
        within(
            "construction_center.annex.wall_mm",
            cc.annex.wall_mm.into(),
            2000,
            5000,
        );
        within(
            "construction_center.tarp_mm",
            cc.tarp_mm.into(),
            300,
            c.team.panel_cap_mm.into(),
        );
        within(
            "construction_center.mast_stub_permille",
            cc.mast_stub_permille.into(),
            100,
            900,
        );
        within(
            "construction_center.tarp_lift_mm",
            cc.tarp_lift_mm.into(),
            20,
            300,
        );
        within(
            "construction_center.tarp_slope_permille.0",
            cc.tarp_slope_permille.0.into(),
            0,
            900,
        );
        within(
            "construction_center.tarp_slope_permille.1",
            cc.tarp_slope_permille.1.into(),
            i64::from(cc.tarp_slope_permille.0) + 100,
            1000,
        );
        let aw = &cc.awning;
        within("construction_center.awning.bays", aw.bays.into(), 1, 6);
        within(
            "construction_center.awning.team_bay",
            aw.team_bay.into(),
            0,
            i64::from(aw.bays) - 1,
        );
        within(
            "construction_center.awning bay width",
            ((aw.x_mm.1 - aw.x_mm.0) / aw.bays.max(1)).into(),
            300,
            c.team.panel_cap_mm.into(),
        );
        within(
            "construction_center.banner_mm width",
            cc.banner_mm.1.into(),
            300,
            c.team.panel_cap_mm.into(),
        );
        for (i, s) in cc.stripes_mm.iter().enumerate() {
            let (w, d) = ((s.2 - s.0).abs(), (s.3 - s.1).abs());
            within(
                &format!("construction_center.stripes_mm[{i}] narrower side"),
                w.min(d).into(),
                100,
                c.team.panel_cap_mm.into(),
            );
        }
        // Everything stands inside its record's footprint.
        let mut off: Vec<String> = Vec::new();
        if let Some(r) = c.records.iter().find(|r| r.id == "construction_center") {
            let (hx, hz) = (r.cells.0 * c.cell_mm / 2, r.cells.1 * c.cell_mm / 2);
            let mut inside = |name: &str, x: i32, z: i32| {
                if x.abs() > hx || z.abs() > hz {
                    off.push(format!(
                        "construction_center.{name} = ({x}, {z}) leaves the footprint"
                    ));
                }
            };
            let h = &cc.house;
            inside(
                "house",
                h.at_mm.0 - h.len_mm / 2,
                h.at_mm.1 - h.depth_mm / 2,
            );
            inside(
                "house",
                h.at_mm.0 + h.len_mm / 2 + cc.annex.len_mm,
                h.at_mm.1 + h.depth_mm / 2,
            );
            inside("apron", cc.apron_mm.0.0, cc.apron_mm.1.0);
            inside("apron", cc.apron_mm.0.1, cc.apron_mm.1.1);
            inside("mast_at_mm", cc.mast_at_mm.0, cc.mast_at_mm.1);
            inside("dish_at_mm", cc.dish_at_mm.0, cc.dish_at_mm.1);
            inside("tank_at_mm", cc.tank_at_mm.0, cc.tank_at_mm.1);
            inside("machine_at_mm", cc.machine_at_mm.0, cc.machine_at_mm.1);
            inside("stack_at_mm", cc.stack_at_mm.0, cc.stack_at_mm.1);
            inside(
                "gantry",
                cc.gantry_at_mm.0 + pc.gantry.foot_mm.0 / 2,
                cc.gantry_at_mm.1 + pc.gantry.span_mm / 2 + pc.gantry.foot_mm.2 / 2,
            );
            inside("awning", aw.x_mm.0, aw.z_mm.1);
            inside("awning", aw.x_mm.1, aw.z_mm.0);
            inside("table_at_mm", cc.table_at_mm.0, cc.table_at_mm.1);
            for &(x, z) in cc
                .crates_mm
                .iter()
                .chain(&cc.floods_mm)
                .chain(&cc.sandbags_mm)
            {
                inside("a placed piece", x, z);
            }
        }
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
        e.extend(off);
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
