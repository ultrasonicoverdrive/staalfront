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

/// The measures of the shared Veyran shells (WP11.14v0, `veyran.rs`): concrete hall, plate shed, lattice gantry.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VeyranShell {
    /// Concrete wall thickness, board-form lift height, chamfer of the corners, parapet height.
    pub wall_mm: i32,
    pub lift_mm: i32,
    pub chamfer_mm: i32,
    pub parapet_mm: i32,
    /// Buttress width, depth at the foot, slope of its head (the head falls three times the foot depth less this), pitch
    /// along a wall.
    pub buttress_mm: (i32, i32, i32, i32),
    /// Plinth height and how far it stands out.
    pub plinth_mm: (i32, i32),
    /// Crimson trim: height and how far it stands out.
    pub trim_mm: (i32, i32),
    /// Plate seam pitch and width, rivet size and pitch.
    pub plate_mm: (i32, i32, i32, i32),
    /// Rise of one saw tooth.
    pub tooth_rise_mm: i32,
    /// Lattice gantry: leg width at the foot and top, chord radius, bay height, girder depth.
    pub lattice_mm: (i32, i32, i32, i32, i32),
}

impl VeyranShell {
    /// The faults of the measures, each naming its field.
    pub fn check(&self) -> Vec<String> {
        let b = self.buttress_mm;
        let l = self.lattice_mm;
        let p = self.plate_mm;
        [
            ("wall_mm", self.wall_mm > 0),
            ("lift_mm", self.lift_mm >= 200),
            ("chamfer_mm", self.chamfer_mm > self.wall_mm),
            ("parapet_mm", self.parapet_mm > 0),
            ("buttress_mm", b.0 > 0 && b.2 > 0 && b.1 >= b.2 && b.3 > b.0),
            ("plinth_mm", self.plinth_mm.0 > 0 && self.plinth_mm.1 > 0),
            ("trim_mm", self.trim_mm.0 > 0 && self.trim_mm.1 > 0),
            ("plate_mm", p.0 > p.1 && p.1 > 0 && p.2 > 0 && p.3 > p.2),
            ("tooth_rise_mm", self.tooth_rise_mm > 0),
            (
                "lattice_mm",
                l.0 >= l.1 && l.1 > 0 && l.2 > 0 && l.3 > 0 && l.4 > 0,
            ),
        ]
        .into_iter()
        .filter(|&(_, ok)| !ok)
        .map(|(f, _)| format!("veyran.{f}: out of range"))
        .collect()
    }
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
    /// How the team colour is painted: worn, partial, soft-edged (WP11.12l-6, the props painter's [`TeamPaint`]).
    pub paint: crate::v6::props::paint::TeamPaint,
}

/// What a broken building leaves inside its walls.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum Wreck {
    /// Brick, plaster and concrete: `Wreckage::heavy`.
    #[default]
    Masonry,
    /// Planks, beams and roof sheets: `Wreckage::timber`.
    Timber,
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
    /// What it falls to when it is heavily damaged (WP11.14l-4).
    #[serde(default)]
    pub wreck: Wreck,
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
    pub cap_mm: i32,
    pub char_permille: u16,
    pub scar_reach_permille: i32,
    pub break_band_mm: i32,
    /// The soot under a break, per mille (lighter than the char round a scar).
    pub break_soot_permille: u16,
    /// How the damaged and the heavily damaged state break and what lies round them (WP11.14l-4).
    pub wreckage: Wreckage,
    /// The building going up or broken down carries the record's aim divided by this (WP11.12l-4: was `/ 4` in code).
    pub build_aim_div: i32,
    /// The foundation's site furniture and the corner marks (WP11.12l-4: moved out of `states.rs`, files unchanged).
    pub site: Site,
}

/// The break of the two damaged states and the rubble in and round them (WP11.14l-4). Shares are per mille.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Wreckage {
    /// The heavy break falls this share of the wall's height from the back to the front (from -x to +x for a volume
    /// that lies along z), half of it either side of the middle.
    pub lean_permille: i32,
    /// The corner blown out of the damaged state: the height left at the corner (share of the volume's height), how far
    /// it runs along the volume (share of its length) in how many cells, how far a tooth stands out or is bitten in.
    pub breach_low_permille: i32,
    pub breach_len_permille: i32,
    pub breach_cells: i32,
    pub breach_jag_mm: i32,
    /// No soot of a scar reaches further than this.
    pub soot_max_mm: i32,
    /// Rafters: pitch per level (0: none), half thickness, how far they stand out over the break at most.
    pub rafter_pitch_mm: (i32, i32, i32),
    pub rafter_half_mm: i32,
    pub rafter_proud_mm: i32,
    /// How far the rubble of the heavily damaged state spills past the walls, and its heap in every volume.
    pub spill_mm: i32,
    /// Towards another volume at least so far away it spills only this share of the gap.
    pub spill_gap_mm: i32,
    pub spill_gap_permille: i32,
    /// A volume's part of the pieces: its share of the ground times this, 1000 at most.
    pub share_permille: i32,
    /// How far over the surface under it the smoke or fire of a hole in a building stands.
    /// An anchor covered from nearer than `anchor_far_mm`, or a hole's so far over the ground, is set down that way.
    pub anchor_mm: i32,
    pub anchor_far_mm: i32,
    pub heavy: Loose,
    /// The same of a timber building, and the roof sheets hanging from or leaning on the walls of each of its volumes
    /// (per level), their size (width, length).
    pub timber: Loose,
    pub sheets: (u32, u32, u32),
    pub sheet_mm: (i32, i32),
    /// How a sheet lies: how far over the floor a leaning one ends, how much of its length it falls at most, how far it
    /// runs out over the wall (hanging) and into the shell (leaning), how far it sags in its middle and one side of it
    /// lies lower.
    pub sheet_lift_mm: i32,
    pub sheet_drop_permille: i32,
    pub sheet_run_permille: (i32, i32),
    pub sheet_sag_mm: (i32, i32),
    /// The tone (per mille) of the earth its rubble lies in.
    pub dust_tone: u16,
    /// The steel ribs of a vault: pitch per level (0: none), half thickness.
    pub rib_pitch_mm: (i32, i32, i32),
    pub rib_half_mm: i32,
    /// The purlins between two ribs: at these sixths of the arc, their thickness against a rib's.
    pub purlins_at: (usize, usize, usize, usize),
    pub purlin_permille: i32,
    /// A fallen rib: how far over the span its knee and its end lie (at least, up to so much more), how far the knee
    /// stands over the wall and the end over the floor.
    pub rib_knee_permille: (i32, i32),
    pub rib_end_permille: (i32, i32),
    pub rib_rise_mm: (i32, i32),
    /// The teeth on the broken wall tops (level 0): pitch, and width and height at most, of masonry and of planks.
    pub tooth_pitch_mm: i32,
    pub tooth_mm: (i32, i32),
    pub splinter_mm: (i32, i32),
    /// A tooth's share of that width and height (at least, up to so much more), the share its low side stands at, how
    /// deep it sits in the wall.
    pub tooth_wide_permille: (i32, i32),
    pub tooth_high_permille: (i32, i32),
    pub tooth_low_permille: i32,
    pub tooth_sink_mm: i32,
    /// The half side of the heap under the blown-out corner, and its pieces.
    pub breach_heap_mm: i32,
    pub damaged: Loose,
}

/// A heap's height and its pieces per level.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Loose {
    pub peak_mm: i32,
    pub shards: (u32, u32, u32),
    pub lumps: (u32, u32, u32),
    pub steel: (u32, u32, u32),
    pub timber: (u32, u32, u32),
}

/// The foundation's site furniture and the corner marks. Millimetres.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Site {
    /// Every state's corner marks: side, height over the ground.
    pub corner_mark_mm: (i32, i32),
    /// A slab's formwork boards: half thickness, how far over the slab.
    pub formwork_mm: (i32, i32),
    /// A slab's rebar stubs: first from the edge, last short of it, pitch, half size, height.
    pub rebar_mm: (i32, i32, i32, i32, i32),
    /// An earth pad's edge pegs (half size, height, pitch) and string line (bottom, top, half thickness).
    pub pegs_mm: (i32, i32, i32),
    pub line_mm: (i32, i32, i32),
    /// The corner survey stakes: out from the pad, half size, height over it.
    pub stakes_mm: (i32, i32, i32),
    /// The setting-out strings across the pad: at these shares of the half depth (per mille), inset from the sides,
    /// peg height, string bottom and top.
    pub strings_permille: (i32, i32, i32),
    pub strings_mm: (i32, i32, i32, i32),
    /// The team marker board by the front left corner: inset, stake half size, stake height, board half width and
    /// half depth.
    pub marker_mm: (i32, i32, i32, i32, i32),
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
    /// The rest of the recipe's numbers (WP11.12l-4: moved out of `construction_center.rs`, the files unchanged).
    pub detail: CenterDetail,
}

/// A roof hole of the center: slope (1 front, -1 back), x range from the house middle, tile rows.
pub type RoofHole = (i32, i32, i32, i32, i32);

/// The construction center's detail numbers (WP11.12l-4). Millimetres from the house middle unless said.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CenterDetail {
    /// The roof holes at wear 0 (level 0 only), 1 and 2.
    pub holes_mm: (Vec<RoofHole>, Vec<RoofHole>, Vec<RoofHole>),
    /// The first floor's sills over the ground floor's.
    pub upper_mm: i32,
    /// Front windows (x, floor 0 or 1, shutters 0 or 1); back windows (x, first floor); the annex front window and
    /// door (x from the annex middle).
    pub front_windows: Vec<(i32, i32, i32)>,
    pub back_windows_x_mm: Vec<i32>,
    pub annex_window_x_mm: i32,
    pub annex_door_x_mm: i32,
    /// The roof runs this much longer than the house; the chimney sits this far under the ridge; the dormers stand at
    /// this share of the slope from the ridge, this far down.
    pub roof_over_mm: i32,
    pub chimney_drop_mm: i32,
    pub dormer_permille: i32,
    pub dormer_drop_mm: i32,
    /// The porch roof's thickness; its posts (inset, half width, from the front, to the front).
    pub porch_thick_mm: i32,
    pub porch_post_mm: (i32, i32, i32, i32),
    /// The annex roof's overhang; its sandbag parapet (shorter than the annex by, set back by).
    pub annex_over_mm: i32,
    pub parapet_mm: (i32, i32),
    /// Apron stripes lie this far over the apron.
    pub stripe_lift_mm: i32,
    /// The banner's hang (out at the top, mid and hem) and its pole (overhang, half thickness, depth).
    pub banner_out_mm: (i32, i32, i32),
    pub banner_pole_mm: (i32, i32, i32),
    /// The awning's sag (level 0 and 1 rows lift, level-0 extra), sheet thickness, team lift, pole half width.
    pub awning_sag_mm: (i32, i32),
    pub awning_thick_mm: i32,
    pub awning_team_lift_mm: i32,
    pub awning_pole_mm: i32,
    /// The table: half length, top under and over, half depth, the legs (x, z from the middle, half size).
    pub table_mm: (i32, i32, i32, i32),
    pub table_legs_mm: (i32, i32, i32),
    /// Anchors: the door light (height, out), the chimney smoke over the ridge, the gantry light under its top, the
    /// steam (share of the machine width: numerator, denominator; divisor of its depth; over the pipe).
    pub door_light_mm: (i32, i32),
    pub smoke_mm: i32,
    pub gantry_light_mm: i32,
    pub steam_mm: (i32, i32, i32, i32),
    /// The soot of wear 2 round the front's ground-floor windows (x) and the door (height: share of the door).
    pub soot_windows_x_mm: Vec<i32>,
    pub soot_door: (i32, i32),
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

/// The shared yard pieces of the factory and the barracks (WP11.12l-3, [`super::yard`]). Millimetres; a triple is per
/// level.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Yard {
    pub vault: Vault,
    pub roller: Roller,
    pub stack: Stack,
    pub upright: Upright,
    pub pipe: Pipe,
    pub hoist: Hoist,
    pub flag: Flag,
    pub ring: Ring,
    pub duck: Duck,
    pub wire: Wire,
    /// The refinery's pieces (WP11.12l-4), shared with the ore silo to come.
    pub silo: Silo,
    pub conveyor: Conveyor,
    pub crusher: Crusher,
    pub hopper: Hopper,
    /// The cloth thrown over a crate pile (WP11.12l-5: the shared numbers of every recipe's crate cloth).
    pub sheet: Sheet,
}

/// A sagging cloth sheet over a pile ([`crate::v6::kit::props::sagging_sheet`]): its grid, sag and hem, thickness.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    pub grid: (i32, i32),
    pub sag_mm: (i32, i32),
    pub thick_mm: i32,
}

/// A silo (WP11.12l-4): sides per level, legs per silo, leg size, ring beam depth, the ladder's width, the walkway's
/// width, the staves of a silo going up (count, how far up its height, per mille), the jagged rim of a torn one (teeth,
/// tooth height).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Silo {
    pub sides: (u32, u32, u32),
    pub legs: i32,
    pub leg_mm: i32,
    pub ring_mm: i32,
    pub ladder_mm: i32,
    pub walkway_mm: i32,
    pub staves: i32,
    pub staves_permille: i32,
    pub teeth: i32,
    pub tooth_mm: i32,
    pub rim: Rim,
}

/// The torn rim of a silo (WP11.14l-4): the shares of `tooth_mm` a gap (at most) and a tip (between) stand at, the least
/// width of a tooth against the up to 1000 it varies by, the side torn deepest (0..64 round from +x to +z), how far to
/// either side the tear runs (half of that at its full depth) and how deep it is, how thick the wall is and how far under the tear the dark floor lies.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Rim {
    pub tooth_permille: (i32, i32),
    pub narrow_permille: i32,
    pub dip_at: i32,
    pub dip_half: i32,
    pub dip_mm: i32,
    pub thick_mm: i32,
    pub inner_mm: i32,
}

/// An inclined belt conveyor in a box truss (WP11.12l-4): truss width and depth, chord radius, panel length (a
/// vertical and a diagonal each), roller pitch, how far a hanging belt sags.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Conveyor {
    pub w_mm: i32,
    pub depth_mm: i32,
    pub chord_mm: i32,
    pub panel_mm: i32,
    pub roller_mm: i32,
    pub sag_mm: i32,
}

/// A crusher (WP11.12l-4): its frame (width along x, depth along z, height), post size, the drum (radius, length along
/// z), the flywheel (radius, thickness), the motor (width, height, depth).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Crusher {
    pub frame_mm: (i32, i32, i32),
    pub post_mm: i32,
    pub drum_mm: (i32, i32),
    pub wheel_mm: (i32, i32),
    pub motor_mm: (i32, i32, i32),
}

/// A dumping hopper with its dock ramp (WP11.12l-4): wall thickness, the low wall on the ramp side, the ramp's side
/// rails (height), the ramp's cross ribs (pitch), the ore spill on the ramp (chunks, chunk size).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Hopper {
    pub wall_mm: i32,
    pub lip_mm: i32,
    pub rail_mm: i32,
    pub rib_mm: i32,
    pub spill: i32,
    pub chunk_mm: i32,
}

/// A corrugated barrel vault: arc segments per level, sheet length along the vault, rib spacing and radius, sheet
/// thickness, the steps of the corrugation shading (every other sheet row toned).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Vault {
    pub segs: (i32, i32, i32),
    pub sheet_mm: i32,
    pub rib_mm: i32,
    pub rib_r_mm: i32,
    pub thick_mm: i32,
    /// Tone of every other sheet course (the laps read as bands), per mille.
    pub lap_tone: u16,
}

/// A roller door: slat height, guide rail width, roll box height.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Roller {
    pub slat_mm: i32,
    pub rail_mm: i32,
    pub box_mm: i32,
}

/// A round brick stack: sides per level, the dark cap band, the plinth height.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Stack {
    pub sides: (u32, u32, u32),
    pub cap_mm: i32,
    pub plinth_mm: i32,
}

/// An upright tank on legs: sides per level, leg size, dome height, ladder width.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Upright {
    pub sides: (u32, u32, u32),
    pub leg_mm: i32,
    pub dome_mm: i32,
    pub ladder_mm: i32,
}

/// A pipe run: radius and flange radius.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Pipe {
    pub r_mm: i32,
    pub flange_mm: i32,
}

/// A hoist beam over a door: beam width and height, chain length, hook size.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Hoist {
    pub beam_mm: (i32, i32),
    pub chain_mm: i32,
    pub hook_mm: i32,
}

/// A flag on a pole: pole height and radius, the cloth (width, drop), its folds and how far they stand out.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Flag {
    pub pole_mm: i32,
    pub pole_r_mm: i32,
    pub cloth_mm: (i32, i32),
    pub folds: i32,
    pub fold_mm: i32,
}

/// A ring of sandbags: courses and runs round the circle (at level 0).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Ring {
    pub courses: i32,
    pub runs: i32,
}

/// A duckboard walk: slat pitch and width.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Duck {
    pub slat_mm: i32,
    pub w_mm: i32,
}

/// A sagging wire: sag, ribbon width, segments.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Wire {
    pub sag_mm: i32,
    pub w_mm: i32,
    pub segs: i32,
}

/// A hole in a vault (hall, z range, arc range per mille of the span from the -x side).
pub type VaultHole = (usize, i32, i32, i32, i32);

/// The Meridian vehicle factory (WP11.12l-3, [`super::vehicle_factory`]). Model space, millimetres, front `+z`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Factory {
    /// The x range of each hall, their shared z range, wall thickness, eave height, vault rise, vault overhang, the
    /// valley gutter's height.
    pub halls_x_mm: Vec<(i32, i32)>,
    pub hall_z_mm: (i32, i32),
    pub wall_mm: i32,
    pub eave_mm: i32,
    pub rise_mm: i32,
    pub overhang_mm: i32,
    pub gutter_mm: i32,
    pub roof_level_mm: i32,
    /// The roller door in each front gable (width, height) and how far each is open (per mille).
    pub door_mm: (i32, i32),
    pub door_open_permille: Vec<i32>,
    /// How far the damaged state's door hangs skewed at one end.
    pub door_skew_mm: i32,
    /// Windows of the outer side walls: z from the hall middle, size, sill.
    pub windows_z_mm: Vec<i32>,
    pub window_mm: (i32, i32),
    pub sill_mm: i32,
    /// Pilasters at the gable corners (width, how far proud), the plaster band under the vault edge (height).
    pub pilaster_mm: (i32, i32),
    pub band_mm: i32,
    /// The hoist beam over each door: how far out, its height.
    pub hoist_mm: (i32, i32),
    /// The ridge vent box on each vault: width, height, length.
    pub vent_mm: (i32, i32, i32),
    /// The stacks behind hall A: positions, radius and height; wear 1 takes this much off the second, wear 2 breaks
    /// the first at this height and lays its top across the yard behind.
    pub stacks_mm: Vec<(i32, i32)>,
    pub stack_mm: (i32, i32),
    pub stack_loss_mm: i32,
    pub stack_break_mm: i32,
    /// Which way the broken top lies (sixty-fourths of a turn from `+x`).
    pub stack_fall: i32,
    /// The upright tanks: positions, radius, height, leg height; wear 2 tilts the first (sixty-fourths of a turn).
    pub tanks_mm: Vec<(i32, i32)>,
    pub tank_mm: (i32, i32, i32),
    pub tank_tilt: i32,
    /// Pipe runs (points x, y, z).
    pub pipes_mm: Vec<Vec<(i32, i32, i32)>>,
    /// The lying tank (along z), the generator (along z), crate piles, barrel piles, the loose track run (x, z, length
    /// along z), floodlight poles, the flag.
    pub lying_tank_mm: (i32, i32),
    pub machine_mm: (i32, i32),
    pub crates_mm: Vec<(i32, i32)>,
    pub barrels_mm: Vec<(i32, i32)>,
    pub track_mm: (i32, i32, i32),
    pub floods_mm: Vec<(i32, i32)>,
    pub flag_mm: (i32, i32),
    /// The apron (x range, z range, height), the tyre ruts out of each door (gap between the two, width, tone), the
    /// oil stain (x, z, radius, tone), the panel joints (pitch, width, tone), the worn earth over its edge.
    pub apron_mm: ((i32, i32), (i32, i32), i32),
    pub ruts_mm: (i32, i32, u16),
    pub oil_mm: (i32, i32, i32, u16),
    pub joints_mm: (i32, i32, u16),
    pub dirt_mm: (i32, i32),
    /// The team, in this order until the aim: the flag, tarps on the vaults (hall, z of the near edge, arc range per
    /// mille; `tarp_mm` long along z, lifted `tarp_lift_mm`), the worn band along each vault's front edge (`team_band_mm`
    /// deep), the cloth over the first crate pile (width, depth).
    pub tarps: Vec<(usize, i32, i32, i32)>,
    pub tarp_mm: i32,
    pub tarp_lift_mm: i32,
    pub team_band_mm: i32,
    pub cloth_mm: (i32, i32),
    /// The holes of wear 1 and wear 2 and the sheets that fell into the halls at wear 2 (x0, y0, x1, y1, z, width).
    pub holes_1: Vec<VaultHole>,
    pub holes_2: Vec<VaultHole>,
    pub fallen_mm: Vec<(i32, i32, i32, i32, i32, i32)>,
    /// The small numbers of the recipe (WP11.12l-5, sweep #252 D4: out of the Rust).
    pub detail: FactoryDetail,
}

/// The small numbers of the vehicle factory's recipe (WP11.12l-5): the hull inside an open door (half width, back and
/// front from the gable, height), how far the pilasters sit in the gable, the plaster band (drop under the vault edge,
/// how far proud), how far the vent box sinks into the crown, the worn team band's patches along the front edge (arc
/// ranges per mille), the valley gutter (overhang, depth), the bare vault frames per level, the bare stacks' height
/// (per mille), the anchors (door light up and out, smoke over a stack, steam over the generator, a floodlight's lamp),
/// the lifts of ruts, stain and joints, the stain's and the worn edges' seeds, the loose track's links (half width,
/// height, length, pitch), the crate cloth's height.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FactoryDetail {
    /// The cloth over the generator at wear 2: width, length, how far back from its middle (WP11.14l-4).
    pub machine_cloth_mm: (i32, i32, i32),
    pub hull_mm: (i32, i32, i32, i32),
    pub pilaster_in_mm: i32,
    pub band_mm: (i32, i32),
    pub vent_sink_mm: i32,
    pub band_patches: Vec<(i32, i32)>,
    pub gutter_mm: (i32, i32),
    pub ribs: (i32, i32, i32),
    pub bare_stack_permille: i32,
    pub light_mm: (i32, i32),
    pub smoke_mm: i32,
    pub steam_mm: i32,
    pub flood_light_mm: i32,
    pub lifts_mm: (i32, i32, i32),
    pub oil_seed: u32,
    pub dirt_seeds: (u32, u32, u32),
    pub link_mm: (i32, i32, i32, i32),
    pub cloth_h_mm: i32,
}

/// The Meridian refinery (WP11.12l-4, [`super::refinery`]). Model space, millimetres, front `+z`, the harvester's dock
/// on `+x` (the sim's exit side `PosX`: the dock point is the cell next to the middle of the `+x` side, z `+2000`).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Refinery {
    /// The silos (x, z), radius, cylinder height, leg height, cone height; which carries the ladder; the walkway's
    /// height over the cylinders' top.
    pub silos_mm: Vec<(i32, i32)>,
    pub silo_mm: (i32, i32, i32, i32),
    pub ladder_silo: usize,
    /// The plant house: x range, z range, eave (two storeys of `storey_mm`), brick plinth, parapet, flat roof slab,
    /// windows (x from the house middle, both storeys of the front), the door (x from the middle), roof level.
    pub house_x_mm: (i32, i32),
    pub house_z_mm: (i32, i32),
    pub eave_mm: i32,
    pub storey_mm: i32,
    pub plinth_mm: i32,
    pub parapet_mm: i32,
    pub roof_mm: i32,
    pub windows_x_mm: Vec<i32>,
    pub door_x_mm: i32,
    pub roof_level_mm: i32,
    /// The steel stacks on the roof (x, z), radius and height over the roof; the fan box (x, z, side, height).
    pub stacks_mm: Vec<(i32, i32)>,
    pub stack_mm: (i32, i32),
    pub fan_mm: (i32, i32, i32, i32),
    /// The roof furniture of the plant house (WP11.12l-6): eave skirt (overhang, drop), hatches (x, z, width, depth,
    /// height), the aerial (x, z, height, foot radius; the tip is 4/10 of it).
    pub cornice_mm: (i32, i32),
    pub hatches_mm: Vec<(i32, i32, i32, i32, i32)>,
    pub antenna_mm: (i32, i32, i32, i32),
    /// The lean-to on the house front: x range, z range (from the wall), height at the wall and at the front.
    pub lean_to_mm: ((i32, i32), (i32, i32), (i32, i32)),
    /// The crusher (x, z); the conveyor from (x, y, z) low at the crusher to (x, y, z) high at the silos.
    pub crusher_mm: (i32, i32),
    pub conveyor_mm: ((i32, i32, i32), (i32, i32, i32)),
    /// The hopper: x range, z range (centred on the dock row), height; the ramp from its `+x` wall down to the
    /// footprint edge: top height, width; the share of the hopper under a roof (from `-x`, per mille).
    pub hopper_x_mm: (i32, i32),
    pub hopper_z_mm: (i32, i32),
    pub hopper_h_mm: i32,
    pub ramp_mm: (i32, i32),
    pub hopper_roof_permille: i32,
    /// The ore heap (x, z, radius, height), lying tanks (x, z, along z: 1), pipe runs (points x, y, z), crate piles,
    /// barrel piles, the camo net (x, z, width, depth, height), floodlight poles, the flag (x, z on the house roof).
    pub heap_mm: (i32, i32, i32, i32),
    pub tanks_mm: Vec<(i32, i32, u8)>,
    pub pipes_mm: Vec<Vec<(i32, i32, i32)>>,
    pub crates_mm: Vec<(i32, i32)>,
    pub barrels_mm: Vec<(i32, i32)>,
    pub net_mm: (i32, i32, i32, i32, i32),
    pub floods_mm: Vec<(i32, i32)>,
    pub flag_mm: (i32, i32),
    /// The apron (x range, z range, height), the tyre ruts up to the ramp (gap, width, tone), ore dust (x, z, radius),
    /// its tone, the panel joints (pitch, width, tone), the worn earth over its edge.
    pub apron_mm: ((i32, i32), (i32, i32), i32),
    pub ruts_mm: (i32, i32, u16),
    pub dust_mm: Vec<(i32, i32, i32)>,
    pub dust_tone: u16,
    pub joints_mm: (i32, i32, u16),
    pub dirt_mm: (i32, i32),
    /// The team, in this order until the aim: the flag, tarps on the flat roof (x0, z0, x1, z1), the worn ring band at
    /// the foot of each silo cone (width along the slope, segments of the ring, of which every other is painted), the
    /// band on the hopper roof's edge (depth), the cloth over the first crate pile (width, depth).
    pub roof_tarps_mm: Vec<(i32, i32, i32, i32)>,
    pub tarp_lift_mm: i32,
    pub cone_band_mm: i32,
    pub cone_band_segs: i32,
    pub hopper_band_mm: i32,
    pub cloth_mm: (i32, i32),
    /// Wear: the holes in the silos at wear 1 (silo, angle in sixty-fourths from `+x`, height of the middle, width,
    /// height), the share of silo 2 left standing at wear 2, the stack lost at wear 1, the hole in the lean-to roof
    /// (x range), how far the collapsed conveyor's high end comes down to (the ground), the bend (per mille of the
    /// run from the low end).
    pub silo_holes: Vec<(usize, i32, i32, i32, i32)>,
    pub torn_permille: i32,
    pub lost_stack: usize,
    pub lean_hole_mm: (i32, i32),
    pub bend_permille: i32,
    /// The small numbers of the recipe (WP11.12l-5, sweep #255: out of the Rust).
    pub detail: RefineryDetail,
}

/// The ore heap's chunks: (count at level 0, at level 1), ring per mille of the heap radius, (chunk radius, height)
/// per mille, (first seed of the ring, the core's seed).
pub type Heap = ((i32, i32), i32, (i32, i32), (u32, u32));

/// A wire between two points (mm).
pub type WireRun = ((i32, i32, i32), (i32, i32, i32));

/// The small numbers of the refinery's recipe (WP11.12l-5): how far the brick plinth stands proud, the parapet's width,
/// the smoke over a roof stack and over a torn silo, the lean-to (roof thickness, post inset, post half side, post z back
/// and front from its edge, post top under the roof), the door light (up, out), the ore run out of a tear (radius and
/// how far out, height, first seed), the walkway (inset per mille of the silo radius, deck under and over the top, rail
/// half thickness and height), the ore heap (chunks at level 0 and 1, ring per mille of its radius, chunk radius and
/// height per mille, first seed of the ring and the core's seed), the lifts of ruts, dust and joints, the dust's first
/// seed, the worn edges' seeds, a floodlight's lamp, the crate cloth's height.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RefineryDetail {
    pub plinth_proud_mm: i32,
    pub parapet_w_mm: i32,
    pub smoke_mm: (i32, i32),
    pub lean_mm: (i32, i32, i32, (i32, i32), i32),
    pub light_mm: (i32, i32),
    pub spill_mm: (i32, i32, u32),
    pub walkway: (i32, (i32, i32), (i32, i32)),
    pub heap: Heap,
    pub lifts_mm: (i32, i32, i32),
    pub dust_seed: u32,
    pub dirt_seeds: (u32, u32, u32),
    pub flood_light_mm: i32,
    pub cloth_h_mm: i32,
}

/// The Meridian power plant (WP11.12l-5, [`super::power_plant`]). Model space, millimetres, front `+z`. A brick boiler
/// hall under a corrugated barrel vault, two upright cooling tanks and two brick stacks behind it, two transformers in a
/// yard of concrete barriers, a lattice pylon wired to them.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PowerPlant {
    /// The hall: x range (the vault's span), z range, wall thickness, eave, vault rise and overhang, roof level.
    pub hall_x_mm: (i32, i32),
    pub hall_z_mm: (i32, i32),
    pub wall_mm: i32,
    pub eave_mm: i32,
    pub rise_mm: i32,
    pub overhang_mm: i32,
    pub roof_level_mm: i32,
    /// The roller door in the front gable (width, height), how far open (per mille), how far it hangs skewed at wear 1.
    pub door_mm: (i32, i32),
    pub door_open_permille: i32,
    pub door_skew_mm: i32,
    /// Windows of the `+x` side wall (z from the hall middle), size, sill.
    pub windows_z_mm: Vec<i32>,
    pub window_mm: (i32, i32),
    pub sill_mm: i32,
    /// The upright cooling tanks (x, z), radius, height, leg height; the tanks holed at wear 1.
    pub tanks_mm: Vec<(i32, i32)>,
    pub tank_mm: (i32, i32, i32),
    pub holed_1: Vec<usize>,
    /// Wear 2 tears this tank open (WP11.12l-6): only `torn_tank.1` per mille of its cylinder stands, rim jagged; the
    /// other is holed.
    pub torn_tank: (usize, i32),
    /// The brick stacks (x, z), radius and height; wear 1 takes `stack_loss_mm` off the second; wear 2 breaks the first
    /// at `stack_break_mm`, its top lying `stack_fall` sixty-fourths of a turn from `+x`.
    pub stacks_mm: Vec<(i32, i32)>,
    pub stack_mm: (i32, i32),
    pub stack_loss_mm: i32,
    pub stack_break_mm: i32,
    pub stack_fall: i32,
    /// The lattice pylon (x, z, height), its cross arms (height under the top, half length, depth); wear 2 bends it at
    /// `bend_permille` of its height, the top leaning `bend_tilt` sixty-fourths of a turn towards `+x` (turned
    /// `bend_turn` round the pylon).
    pub pylon_mm: (i32, i32, i32),
    pub arms_mm: (i32, i32, i32),
    pub bend_permille: i32,
    pub bend_tilt: i32,
    pub bend_turn: i32,
    /// The transformers (x, z), their tank (width along x, height, depth), cooling fins (count a side, how far out,
    /// thickness), the insulators on top (radius, height, count), the conservator drum (radius, length).
    pub transformers_mm: Vec<(i32, i32)>,
    pub transformer_mm: (i32, i32, i32),
    pub fins: i32,
    pub fin_mm: (i32, i32),
    pub insulator_mm: (i32, i32, i32),
    /// WP11.12l-6 (literals to RON): the insulator's tip radius per mille of its foot, the fins' span over the tank
    /// height (from, to per mille), and a holed tank's hole height (per mille of the tank), its fire anchor's distance
    /// out of the wall and a whole tank's steam anchor over its dome (mm).
    pub insulator_tip_permille: i32,
    pub fin_span_permille: (i32, i32),
    pub tank_anchor_mm: (i32, i32, i32),
    pub drum_mm: (i32, i32),
    /// Concrete barrier runs (x0, z0, x1, z1) and their height; the wires (from, to; x, y, z) from the pylon's arms.
    pub barriers_mm: Vec<(i32, i32, i32, i32)>,
    pub barrier_h_mm: i32,
    pub wires_mm: Vec<WireRun>,
    /// Pipe runs (points), crate and barrel piles, floodlights, the flag.
    pub pipes_mm: Vec<Vec<(i32, i32, i32)>>,
    pub crates_mm: Vec<(i32, i32)>,
    pub barrels_mm: Vec<(i32, i32)>,
    pub floods_mm: Vec<(i32, i32)>,
    pub flag_mm: (i32, i32),
    /// The apron (x range, z range, height), ruts out of the door (gap, width, tone), an oil stain (x, z, radius, tone)
    /// and its seed, the panel joints (pitch, width, tone), the worn earth over its edges (depth, step) and the seeds of
    /// the three edges (front, `-x`, back), the lifts of ruts, stain and joints over the apron.
    pub apron_mm: ((i32, i32), (i32, i32), i32),
    pub ruts_mm: (i32, i32, u16),
    pub oil_mm: (i32, i32, i32, u16),
    pub oil_seed: u32,
    pub joints_mm: (i32, i32, u16),
    pub dirt_mm: (i32, i32),
    pub dirt_seeds: (u32, u32, u32),
    pub lifts_mm: (i32, i32, i32),
    /// The team, in this order until the aim: the flag, tarps on the vault (z of the near edge, arc range per mille;
    /// `tarp_mm` long along z, lifted `tarp_lift_mm`), the worn band along the vault's front edge in patches (arc
    /// ranges, `team_band_mm` deep), the ring bands round the tanks (centre height per mille of the tank, height,
    /// segments of which every other is painted), stripes on the barriers' faces (height, centre height, segment,
    /// gap), the cloth over the first crate pile (width, depth, height).
    pub tarps: Vec<(i32, i32, i32)>,
    pub tarp_mm: i32,
    pub tarp_lift_mm: i32,
    pub band_patches: Vec<(i32, i32)>,
    pub team_band_mm: i32,
    pub tank_band: (i32, i32, i32),
    /// The cloth over the first barrier at wear 2: how far from its front end, how long (WP11.14l-4).
    pub barrier_cloth_mm: (i32, i32),
    pub stripes_mm: (i32, i32, i32, i32),
    pub cloth_mm: (i32, i32, i32),
    /// The vault holes of wear 1 and 2 (hall 0, z range, arc range per mille).
    pub holes_1: Vec<VaultHole>,
    pub holes_2: Vec<VaultHole>,
}

/// The Meridian radar (WP11.12l-5, [`super::radar`]). Model space, millimetres, front `+z`. A concrete bunker with a
/// chamfered roof edge carrying the big dish on a pedestal and a radome, a lattice mast at the back corner, a small
/// corrugated hut with stove pipes and a radiator, sandbag runs.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Radar {
    /// WP11.12l-6 (literals to RON): sides of the round parts (pedestal, radome) per level, the radome's tip and the
    /// pedestal's top radius per mille of their foot.
    pub round_sides: [u32; 3],
    /// Where the torn flag lies at wear 2 (x0, z0, x1, z1 on the apron; WP11.12l-6: the flag falls with the roof).
    pub fallen_flag_mm: (i32, i32, i32, i32),
    /// Its height over the apron: it hangs over a sandbag wall (WP11.14l-4).
    pub fallen_flag_up_mm: i32,
    /// The fire anchor behind the fallen dish: height over the apron, offset along z.
    pub fire_dish_mm: (i32, i32),
    pub radome_tip_permille: i32,
    pub pedestal_tip_permille: i32,
    /// The bunker: x range, z range, height, the chamfer of its roof edge, the buttresses at its corners (side, height),
    /// the firing slits (x from the middle of the front, width; y range), the slit hoods (depth, height).
    pub bunker_x_mm: (i32, i32),
    pub bunker_z_mm: (i32, i32),
    pub bunker_h_mm: i32,
    pub chamfer_mm: i32,
    pub buttress_mm: (i32, i32),
    pub slits_mm: Vec<(i32, i32)>,
    pub slit_y_mm: (i32, i32),
    pub hood_mm: (i32, i32),
    /// The door (x from the front middle, width, height), its awning (depth, lift over the door, drop at the front).
    pub door_mm: (i32, i32, i32),
    pub awning_mm: (i32, i32, i32),
    /// The roof hatch (x, z, side, height); the ladder up the `+x` wall (z, width, rung pitch).
    pub hatch_mm: (i32, i32, i32, i32),
    pub ladder_mm: (i32, i32, i32),
    /// The dish (x, z on the roof), its pedestal (radius, height), the dish itself; the radome (x, z, radius, drum
    /// height, dome height).
    pub dish_at_mm: (i32, i32),
    pub pedestal_mm: (i32, i32),
    pub dish: Dish,
    pub radome_mm: (i32, i32, i32, i32, i32),
    /// The mast (x, z) and its numbers; wear 2 folds it at `fold_permille` of its height, the top hanging `fold_tilt`
    /// sixty-fourths of a turn from up, turned `fold_turn` round the mast.
    pub mast_at_mm: (i32, i32),
    pub mast: Mast,
    pub fold_permille: i32,
    pub fold_tilt: i32,
    pub fold_turn: i32,
    /// Wear 2: the dish fallen on its rim in the front yard: where its lowest point lands (x, z of the middle), how far
    /// it leans (sixty-fourths of a turn), turned round y.
    pub fallen_dish_mm: (i32, i32),
    pub fallen_tilt: i32,
    pub fallen_turn: i32,
    /// The hut: x range (the vault's span), z range, wall height, vault rise, overhang, its door (width, height), the
    /// stove pipes (x, z), their radius and height over the crown, the radiator on its `+x` side (z, length, height,
    /// fins).
    pub hut_x_mm: (i32, i32),
    pub hut_z_mm: (i32, i32),
    pub hut_wall_mm: i32,
    pub hut_rise_mm: i32,
    pub hut_overhang_mm: i32,
    pub hut_door_mm: (i32, i32),
    pub pipes_at_mm: Vec<(i32, i32)>,
    pub pipe_mm: (i32, i32),
    pub radiator_mm: (i32, i32, i32, i32),
    /// The cable from the hut to the bunker (points), sandbag runs (x, z, length, quarter turns), courses; crate and
    /// barrel piles, the floodlight, the flag (x, z on the bunker roof).
    pub cable_mm: Vec<(i32, i32, i32)>,
    pub sandbags_mm: Vec<(i32, i32, i32, u8)>,
    pub sandbag_courses: i32,
    pub crates_mm: Vec<(i32, i32)>,
    pub barrels_mm: Vec<(i32, i32)>,
    pub floods_mm: Vec<(i32, i32)>,
    pub flag_mm: (i32, i32),
    pub roof_level_mm: i32,
    /// The apron (x range, z range, height), ruts to the door (gap, width, tone), mud (x, z, radius, tone) and its seed,
    /// joints (pitch, width, tone), worn earth (depth, step) with the seeds of the front, `-x` and back edges, lifts.
    pub apron_mm: ((i32, i32), (i32, i32), i32),
    pub ruts_mm: (i32, i32, u16),
    pub mud_mm: (i32, i32, i32, u16),
    pub mud_seed: u32,
    pub joints_mm: (i32, i32, u16),
    pub dirt_mm: (i32, i32),
    pub dirt_seeds: (u32, u32, u32),
    pub lifts_mm: (i32, i32, i32),
    /// The team, in this order until the aim: the flag, tarps on the bunker roof (x0, z0, x1, z1), the awning, the
    /// worn band patches along the hut vault's front edge (arc ranges, `team_band_mm` deep), stripes on the bunker's
    /// front under the chamfer (x ranges, height); tarps on the hut vault (z of the near edge, arc range per mille;
    /// `tarp_mm` long along z); lifted `tarp_lift_mm`.
    pub roof_tarps_mm: Vec<(i32, i32, i32, i32)>,
    pub hut_tarps: Vec<(i32, i32, i32)>,
    pub tarp_mm: i32,
    pub tarp_lift_mm: i32,
    pub band_patches: Vec<(i32, i32)>,
    pub team_band_mm: i32,
    pub stripes_mm: Vec<(i32, i32)>,
    pub stripe_h_mm: i32,
    /// The hut vault's holes at wear 1 and 2 (0, z range, arc range per mille).
    pub holes_1: Vec<VaultHole>,
    pub holes_2: Vec<VaultHole>,
}

/// The Meridian ore silo (WP11.12l-5, [`super::ore_silo`]). Model space, millimetres, front `+z`. Two of the refinery's
/// silos on a concrete pad, a walkway and a pipe between their tops, a loading shed with a chute, a lying tank.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OreSilo {
    /// The silos (x, z), radius, cylinder height, leg height, cone height; which carries the ladder.
    pub silos_mm: Vec<(i32, i32)>,
    pub silo_mm: (i32, i32, i32, i32),
    pub ladder_silo: usize,
    /// The walkway between the tops (width, rail height); the pipe over them (points).
    pub walkway_mm: (i32, i32),
    pub top_pipe_mm: Vec<(i32, i32, i32)>,
    /// The loading shed: x range, z range, height, wall thickness, roof slab, its opening on `+z` (width, height), roof
    /// level; the chute out of it (from low, to high; x, y, z).
    pub shed_x_mm: (i32, i32),
    pub shed_z_mm: (i32, i32),
    pub shed_h_mm: i32,
    pub wall_mm: i32,
    pub roof_mm: i32,
    /// The shed's mono-pitch corrugated roof (WP11.12l-6): overhang all round, rise from the front to the back.
    pub shed_roof_mm: (i32, i32),
    /// WP11.12l-6 (literals to RON): anchor offsets: smoke over a torn silo's rim, the shed lamp over the opening and
    /// out of the wall, dust over the chute's foot, the floodlight lamp over its pole.
    pub anchor_mm: (i32, i32, i32, i32, i32),
    pub opening_mm: (i32, i32),
    pub roof_level_mm: i32,
    pub chute_mm: ((i32, i32, i32), (i32, i32, i32)),
    /// Pipes at the silo feet (points), the lying tank (x, z, along z: 1), crate and barrel piles, floodlights, the flag.
    pub pipes_mm: Vec<Vec<(i32, i32, i32)>>,
    pub tank_mm: (i32, i32, u8),
    pub crates_mm: Vec<(i32, i32)>,
    pub barrels_mm: Vec<(i32, i32)>,
    pub floods_mm: Vec<(i32, i32)>,
    pub flag_mm: (i32, i32),
    /// The pad (x range, z range, height), ruts to the shed (gap, width, tone), ore dust (x, z, radius) and its tone and
    /// first seed, joints (pitch, width, tone), worn earth (depth, step) and the seeds of front, `-x`, back, lifts.
    pub apron_mm: ((i32, i32), (i32, i32), i32),
    pub ruts_mm: (i32, i32, u16),
    pub dust_mm: Vec<(i32, i32, i32)>,
    pub dust_tone: u16,
    pub dust_seed: u32,
    pub joints_mm: (i32, i32, u16),
    pub dirt_mm: (i32, i32),
    pub dirt_seeds: (u32, u32, u32),
    pub lifts_mm: (i32, i32, i32),
    /// The team, in this order until the aim: the flag, tarps on the shed roof (x0, z0, x1, z1), the worn ring at the
    /// foot of each cone (width, segments), the cloth over the first crate pile (width, depth, height); lifted
    /// `tarp_lift_mm`.
    pub roof_tarps_mm: Vec<(i32, i32, i32, i32)>,
    pub tarp_lift_mm: i32,
    pub cone_band_mm: i32,
    pub cone_band_segs: i32,
    pub cloth_mm: (i32, i32, i32),
    /// Wear: holes at wear 1 (silo, angle in sixty-fourths, height of the middle, width, height), the share of the
    /// torn silo left at wear 2 and which one, the ore run out under a tear (radius, height, seed), the chute's bend at
    /// wear 2 (per mille).
    pub silo_holes: Vec<(usize, i32, i32, i32, i32)>,
    pub torn_silo: usize,
    pub torn_permille: i32,
    pub spill_mm: (i32, i32, u32),
    pub bend_permille: i32,
}

/// One plank hut of the barracks: x range, z range (door in the `+z` gable).
pub type HutBox = (i32, i32, i32, i32);

/// The Meridian barracks (WP11.12l-3, [`super::barracks`]): two plank huts offset along z, a tarp between them.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Barracks {
    pub huts_mm: Vec<HutBox>,
    /// The plank material of each hut.
    pub planks: Vec<String>,
    /// Plank wall thickness, wall height over the sill, the stone sill's height, roof pitch (rise per mille of the
    /// run), eave overhang, roof overhang at the gables, the roof level the cuts use.
    pub wall_mm: i32,
    pub eave_mm: i32,
    pub sill_mm: i32,
    pub pitch: i32,
    pub overhang_mm: i32,
    pub gable_mm: i32,
    pub roof_level_mm: i32,
    /// The door (width, height), the porch over it (width, depth, height at the wall, at the front), the steps
    /// (count, tread, rise, width).
    pub door_mm: (i32, i32),
    pub porch_mm: (i32, i32, i32, i32),
    pub steps_mm: (i32, i32, i32, i32),
    /// Windows a side (along z from the hut middle), size, sill over the floor.
    pub windows_z_mm: Vec<i32>,
    pub window_mm: (i32, i32),
    pub window_sill_mm: i32,
    /// The stove pipe of each hut (x, z from its middle), radius, height over the ridge.
    pub stoves_mm: Vec<(i32, i32)>,
    pub stove_mm: (i32, i32),
    /// Roof holes per wear: (hut, side, from, to along the ridge from the hut middle, first row, last row).
    pub holes_0: Vec<(usize, i32, i32, i32, i32, i32)>,
    pub holes_1: Vec<(usize, i32, i32, i32, i32, i32)>,
    pub holes_2: Vec<(usize, i32, i32, i32, i32, i32)>,
    /// The tarp between the huts: x range, z range, height at both edges, bays along z, the team bays.
    pub tarp_x_mm: (i32, i32),
    pub tarp_z_mm: (i32, i32),
    pub tarp_y_mm: i32,
    pub tarp_bays: i32,
    pub tarp_team_bays: Vec<i32>,
    /// Sandbag runs (x, z, length, quarter turns) and the MG nest (x, z, radius, gap in sixty-fourths), with the team
    /// cloth over it (width, depth).
    pub sandbags_mm: Vec<(i32, i32, i32, u8)>,
    pub nest_mm: (i32, i32, i32, i32),
    pub nest_cloth_mm: (i32, i32),
    /// The roof antenna on the second hut (x, z), its whip height, the dish radius.
    pub antenna_mm: (i32, i32),
    pub whip_mm: i32,
    pub dish_mm: i32,
    /// The telegraph pole (x, z, height) and the points its wires run to (x, y, z); wear 2 tilts it (sixty-fourths).
    pub pole_mm: (i32, i32, i32),
    pub wires_mm: Vec<(i32, i32, i32)>,
    pub pole_tilt: i32,
    /// Duckboard walks (x, z, length, quarter turns), the log stack (x, z, length, logs), crate and barrel piles, a
    /// floodlight, the flag, mud patches (x, z, half sizes).
    pub ducks_mm: Vec<(i32, i32, i32, u8)>,
    pub logs_mm: (i32, i32, i32, i32),
    pub crates_mm: Vec<(i32, i32)>,
    pub barrels_mm: Vec<(i32, i32)>,
    pub floods_mm: Vec<(i32, i32)>,
    pub flag_mm: (i32, i32),
    pub mud_mm: Vec<(i32, i32, i32, i32)>,
    /// Team boards over the doors (width, height) and roof tarps (hut, side, x along the ridge, slope range per mille;
    /// `roof_tarp_mm` wide).
    pub board_mm: (i32, i32),
    pub roof_tarps: Vec<(usize, i32, i32, i32, i32)>,
    pub roof_tarp_mm: i32,
    /// The small numbers of the recipe (WP11.12l-5, sweep #252 D4: out of the Rust).
    pub detail: BarracksDetail,
}

/// The small numbers of the barracks' recipe (WP11.12l-5): the studs going up (half side, top plate height and half
/// depth), their pitch at levels 0 and 1, the bare rafters' radius, the porch (roof thickness, post inset, post half
/// side, post z back and front from the porch edge, post top under the roof), the stove pipe's sides at level 0 and
/// further, the anchors (smoke over a pipe; door light up and out; a floodlight's lamp), the roof tarps' lift, the door
/// board (over the door, off the face), the canvas between the huts (hem at level 0, the team bays' lift), the mud
/// (lift, tone), the nest's gun (half side, under the ring's top, barrel radius) and cloth (lift, sag and hem), the
/// antenna (height on the roof per mille of the ridge, whip radii, the dish's offset), the wires under the pole's top,
/// the broken pole's turn.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BarracksDetail {
    pub stud_mm: (i32, i32, i32),
    pub stud_pitch_mm: (i32, i32),
    pub rafter_mm: i32,
    pub porch_mm: (i32, i32, i32, (i32, i32), i32),
    pub stove_sides: (u32, u32),
    pub smoke_mm: i32,
    pub light_mm: (i32, i32),
    pub flood_light_mm: i32,
    pub tarp_lift_mm: i32,
    pub board_mm: (i32, i32),
    pub tarp_hem_mm: i32,
    pub sheet_lift_mm: i32,
    pub mud: (i32, u16),
    pub gun_mm: (i32, i32, i32),
    pub nest_cloth_lift_mm: i32,
    pub nest_cloth_sag_mm: (i32, i32),
    pub antenna_mm: (i32, i32, i32, i32),
    pub wire_drop_mm: i32,
    pub pole_turn: i32,
}

/// The Veyran power plant (WP11.14v1, `veyran_power.rs`): x, z pairs and sizes in mm.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VeyranPower {
    /// x range and z range of the apron.
    pub apron_mm: ((i32, i32), (i32, i32)),
    /// The turbine hall (x0, z0, x1, z1), its wall height and gate.
    pub hall_mm: (i32, i32, i32, i32),
    pub hall_h_mm: i32,
    pub gate_mm: (i32, i32),
    /// The plate-clad boiler block behind the hall (x0, z0, x1, z1) and its height.
    pub boiler_mm: (i32, i32, i32, i32),
    pub boiler_h_mm: i32,
    /// The two cooling towers: centres, height, radius at the foot, the waist and the lip.
    pub towers_mm: [(i32, i32); 2],
    pub tower_h_mm: i32,
    pub tower_radius_mm: (i32, i32, i32),
    /// How much of each tower stands damaged and heavily damaged (per mille of its height).
    pub tower_left_permille: ((i32, i32), (i32, i32)),
    /// The transformers, the dividers between them and the steel portal over them (x, z0, z1, height).
    pub transformers_mm: [(i32, i32); 2],
    pub transformer_mm: (i32, i32, i32),
    pub portal_mm: (i32, i32, i32, i32),
    /// The stack on the boiler block: x, z, radius, height over the block.
    pub stack_mm: (i32, i32, i32, i32),
    /// The left edges of the clerestory panes over the gate, from the middle of the hall.
    pub clerestory_mm: [i32; 3],
    /// The left edges of the two slits in the monitor's south end, from the middle of the hall.
    pub monitor_slits_mm: [i32; 2],
    /// The two jumper wires between the transformers, x from their centre.
    pub jumpers_mm: [i32; 2],
}

impl VeyranPower {
    /// What is wrong (empty: nothing).
    pub fn check(&self) -> Vec<String> {
        let (foot, waist, lip) = self.tower_radius_mm;
        let ((a, b), (c, d)) = self.tower_left_permille;
        [
            // Panes of 200 and slits of 300 wide do not touch each other.
            (
                "clerestory_mm",
                self.clerestory_mm.windows(2).all(|w| w[1] - w[0] > 200),
            ),
            (
                "monitor_slits_mm",
                self.monitor_slits_mm[1] - self.monitor_slits_mm[0] > 300,
            ),
            (
                "jumpers_mm",
                self.jumpers_mm
                    .iter()
                    .all(|&x| x.abs() <= self.transformer_mm.0 / 2),
            ),
            ("hall_h_mm", (2000..=6000).contains(&self.hall_h_mm)),
            ("boiler_h_mm", self.boiler_h_mm > self.hall_h_mm),
            ("tower_h_mm", (3000..=9000).contains(&self.tower_h_mm)),
            ("tower_radius_mm", 300 < waist && waist < lip && lip < foot),
            (
                "tower_left_permille",
                [a, b, c, d].iter().all(|v| (100..=1000).contains(v)) && c <= a && d <= b,
            ),
        ]
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(f, _)| format!("veyran_power.{f}: out of range"))
        .collect()
    }
}

/// The Veyran barracks (WP11.14v2, `veyran_barracks.rs`): x, z pairs and sizes in mm.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VeyranBarracks {
    /// x range and z range of the apron.
    pub apron_mm: ((i32, i32), (i32, i32)),
    /// The dormitory block (x0, z0, x1, z1), its wall height and door.
    pub hall_mm: (i32, i32, i32, i32),
    pub hall_h_mm: i32,
    pub gate_mm: (i32, i32),
    /// The lower window row's foot, the step to the upper one, and the spacing along the sides.
    pub window_rows_mm: (i32, i32),
    pub side_windows_mm: [i32; 4],
    /// The saw-tooth mess wing (x0, z0, x1, z1) and its eave.
    pub mess_mm: (i32, i32, i32, i32),
    pub mess_eave_mm: i32,
    /// The watch tower: centre and the cabin floor's height.
    pub tower_at_mm: (i32, i32),
    pub tower_h_mm: i32,
    /// The yard lamp: x, z and height of its pole.
    pub yard_lamp_mm: (i32, i32, i32),
    /// The drums at the tower's foot and the stacked crates.
    pub barrels_at_mm: (i32, i32),
    pub crates_at_mm: (i32, i32),
    /// Where the cable tray along the dormitory starts and ends.
    pub cable_tray_z_mm: (i32, i32),
}

impl VeyranBarracks {
    /// What is wrong (empty: nothing).
    pub fn check(&self) -> Vec<String> {
        let (first, row) = self.window_rows_mm;
        let ((ax0, ax1), (az0, az1)) = self.apron_mm;
        let on_apron = |x: i32, z: i32| (ax0..=ax1).contains(&x) && (az0..=az1).contains(&z);
        let (lx, lz, lh) = self.yard_lamp_mm;
        let (tray0, tray1) = self.cable_tray_z_mm;
        [
            (
                "yard_lamp_mm",
                on_apron(lx, lz) && (2000..=self.hall_h_mm).contains(&lh),
            ),
            (
                "barrels_at_mm",
                on_apron(self.barrels_at_mm.0, self.barrels_at_mm.1),
            ),
            (
                "crates_at_mm",
                on_apron(self.crates_at_mm.0, self.crates_at_mm.1),
            ),
            (
                "cable_tray_z_mm",
                tray0 < tray1 && on_apron(0, tray0) && on_apron(0, tray1),
            ),
            ("hall_h_mm", (3000..=6000).contains(&self.hall_h_mm)),
            (
                "window_rows_mm",
                first > 0 && first + row + 650 < self.hall_h_mm,
            ),
            (
                "side_windows_mm",
                self.side_windows_mm.windows(2).all(|w| w[1] - w[0] >= 700),
            ),
            ("mess_eave_mm", self.mess_eave_mm < self.hall_h_mm),
            ("tower_h_mm", self.tower_h_mm > self.hall_h_mm),
        ]
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(f, _)| format!("veyran_barracks.{f}: out of range"))
        .collect()
    }
}

/// The Veyran refinery (WP11.14v3, `veyran_refinery.rs`): x, z pairs and sizes in mm.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VeyranRefinery {
    /// x range and z range of the apron.
    pub apron_mm: ((i32, i32), (i32, i32)),
    /// The crusher hall (x0, z0, x1, z1) with the open bay on +x, its height, wall and lintel.
    pub bay_mm: (i32, i32, i32, i32),
    pub bay_h_mm: i32,
    pub bay_wall_mm: i32,
    pub lintel_mm: i32,
    /// The ramp: its end on +x, its top at the sill, its width.
    pub ramp_mm: (i32, i32, i32),
    /// The ore heaps in the bay: x, z, radius, height.
    pub ore_mm: Vec<(i32, i32, i32, i32)>,
    /// The plant block, its wall height and door.
    pub plant_mm: (i32, i32, i32, i32),
    pub plant_h_mm: i32,
    pub plant_gate_mm: (i32, i32),
    /// The stack: x, z, radius, height over the plant roof.
    pub stack_mm: (i32, i32, i32, i32),
    /// The vent on the plant roof (x, z).
    pub vent_mm: (i32, i32),
    /// The service wing, its wall height and door.
    pub wing_mm: (i32, i32, i32, i32),
    pub wing_h_mm: i32,
    pub wing_gate_mm: (i32, i32),
    /// The two silos: centres; radius, cylinder, legs, cone; the share of the torn one that stands.
    pub silos_mm: [(i32, i32); 2],
    pub silo_mm: (i32, i32, i32, i32),
    pub torn_permille: i32,
    /// The conveyor from the low end to the high end.
    pub conveyor_mm: ((i32, i32, i32), (i32, i32, i32)),
    /// Lamp posts: x, z and the arm (dx, dz); their height.
    pub lamps_mm: Vec<(i32, i32, i32, i32)>,
    pub lamp_h_mm: i32,
    /// The corner chamfer of the plant and the wing (sharper than the other Veyran halls: they read as long blocks).
    pub chamfer_mm: i32,
    /// The casing over the conveyor: width and height.
    pub casing_mm: (i32, i32),
    /// The low parapet of the halls.
    pub parapet_mm: i32,
    /// The team strip along a parapet (width) and the team band on a wall or silo (height).
    pub strip_mm: i32,
    pub band_mm: i32,
    /// The spacing of the lift lines once a hall is heavily damaged (wide: none, for the building budget).
    pub broken_lift_mm: i32,
    /// Where the crates and the two barrel piles stand.
    pub clutter_mm: [(i32, i32); 3],
    /// Team markers on the apron of a building going up or broken down.
    pub marks_mm: [(i32, i32); 2],
}

impl VeyranRefinery {
    /// What is wrong (empty: nothing).
    pub fn check(&self) -> Vec<String> {
        [
            (
                "bay_h_mm",
                self.lintel_mm > 0 && self.lintel_mm < self.bay_h_mm,
            ),
            (
                "ramp_mm",
                self.ramp_mm.0 > self.bay_mm.2 && self.ramp_mm.1 > 0,
            ),
            (
                "ramp_mm.2",
                self.ramp_mm.2 + 2 * self.bay_wall_mm <= self.bay_mm.3 - self.bay_mm.1,
            ),
            ("plant_h_mm", self.plant_h_mm > self.bay_h_mm),
            ("wing_h_mm", self.wing_h_mm < self.plant_h_mm),
            ("torn_permille", (1..1000).contains(&self.torn_permille)),
            ("lamps_mm", self.lamps_mm.len() == 2),
            ("chamfer_mm", (100..=1100).contains(&self.chamfer_mm)),
            ("casing_mm", self.casing_mm.0 > 0 && self.casing_mm.1 > 0),
            ("parapet_mm", (50..=600).contains(&self.parapet_mm)),
            ("strip_mm", (100..=1200).contains(&self.strip_mm)),
            ("band_mm", (100..=1200).contains(&self.band_mm)),
            (
                "broken_lift_mm",
                (500..=4000).contains(&self.broken_lift_mm),
            ),
        ]
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(f, _)| format!("veyran_refinery.{f}: out of range"))
        .collect()
    }
}

/// The Veyran ore silo (WP11.14v7, `veyran_silo.rs`): x, z pairs and sizes in mm.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VeyranSilo {
    /// x range and z range of the apron.
    pub apron_mm: ((i32, i32), (i32, i32)),
    /// The tanks: x, z, radius and height of the shell over the plinth; the plinth's height.
    pub tanks_mm: Vec<(i32, i32, i32, i32)>,
    pub plinth_mm: i32,
    /// The diagonal team band (height, its top under the lid) and the width of the team rim on a lid.
    pub band_mm: i32,
    pub band_drop_mm: i32,
    pub rim_mm: i32,
    /// The height of the pressure gauge on the first tank.
    pub gauge_y_mm: i32,
    /// The tank torn open at heavy damage and the share of its shell left.
    pub torn_tank: usize,
    pub torn_permille: i32,
    /// The junction box: x, z, foot height, half size; the pipes' radius; where the pipe drops into the house.
    pub box_mm: (i32, i32, i32, i32),
    pub pipe_r_mm: i32,
    pub drop_mm: (i32, i32),
    /// The loading house (x0, z0, x1, z1), its wall height at the back and the front.
    pub house_mm: (i32, i32, i32, i32),
    pub house_h_mm: (i32, i32),
    /// The door (width, height); the windows on -x (width, height, sill) and their middles along z.
    pub gate_mm: (i32, i32),
    pub window_mm: (i32, i32, i32),
    pub windows_mm: [i32; 2],
    /// The team stripes on the house roof: width, pitch, slant.
    pub stripe_mm: (i32, i32, i32),
    pub vent_mm: (i32, i32),
    /// The belt's height at the door and at the trough; the trough (x0, z0, x1, z1).
    pub belt_y_mm: (i32, i32),
    pub trough_mm: (i32, i32, i32, i32),
    /// Ore lying about: x, z, radius.
    pub spills_mm: Vec<(i32, i32, i32)>,
    /// The lamp post (x, z, arm dx, dz) and its height.
    pub lamp_mm: (i32, i32, i32, i32),
    pub lamp_h_mm: i32,
    /// Team markers on the apron of a building going up or broken down.
    pub marks_mm: [(i32, i32); 2],
}

impl VeyranSilo {
    /// What is wrong (empty: nothing). Everything stays on the 2 x 2 footprint.
    pub fn check(&self) -> Vec<String> {
        let inside = |x: i32, z: i32| x.abs() <= 4000 && z.abs() <= 4000;
        let tanks = self.tanks_mm.iter().all(|&(x, z, r, h)| {
            r >= 500 && h >= 2000 && inside(x.abs() + r + 200, z.abs() + r + 200)
        });
        let ((ax0, ax1), (az0, az1)) = self.apron_mm;
        let (hx0, hz0, hx1, hz1) = self.house_mm;
        let (tx0, tz0, tx1, tz1) = self.trough_mm;
        [
            ("apron_mm", inside(ax0, az0) && inside(ax1, az1)),
            ("tanks_mm", self.tanks_mm.len() == 3 && tanks),
            ("torn_tank", self.torn_tank < self.tanks_mm.len()),
            ("torn_permille", (200..=900).contains(&self.torn_permille)),
            ("band_mm", (100..=1500).contains(&self.band_mm)),
            ("rim_mm", (60..=600).contains(&self.rim_mm)),
            (
                "house_mm",
                inside(hx0, hz0) && inside(hx1, hz1) && hx0 < hx1 && hz0 < hz1,
            ),
            ("house_h_mm", self.house_h_mm.0 >= self.house_h_mm.1),
            (
                "trough_mm",
                inside(tx0, tz0) && inside(tx1, tz1) && tx1 - tx0 > 600 && tz1 - tz0 > 500,
            ),
            (
                "spills_mm",
                self.spills_mm
                    .iter()
                    .all(|&(x, z, r)| inside(x.abs() + r, z.abs() + r)),
            ),
            ("lamp_mm", inside(self.lamp_mm.0, self.lamp_mm.1)),
        ]
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(f, _)| format!("veyran_silo.{f}: out of range"))
        .collect()
    }
}

/// The Veyran radar (WP11.14v6, `veyran_radar.rs`): x, z pairs and sizes in mm.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VeyranRadar {
    /// x range and z range of the apron.
    pub apron_mm: ((i32, i32), (i32, i32)),
    /// The blockhouse (x0, z0, x1, z1), its wall height, corner chamfer and parapet.
    pub hall_mm: (i32, i32, i32, i32),
    pub hall_h_mm: i32,
    pub chamfer_mm: i32,
    pub parapet_mm: i32,
    /// The spacing of the lift lines, whole and heavily damaged.
    pub lift_mm: i32,
    pub broken_lift_mm: i32,
    /// The shell's own small buttresses (width, foot, head, pitch).
    pub pilaster_mm: (i32, i32, i32, i32),
    /// The door (width, height); the windows beside it (width, height, sill) and their middles along x.
    pub gate_mm: (i32, i32),
    pub window_mm: (i32, i32, i32),
    pub windows_mm: [i32; 2],
    /// The shell's slit windows on the back and -x walls, from the wall's middle: between the big buttresses.
    pub slits_mm: (i32, i32),
    /// The big buttresses: side (0 front, 1 +x, 2 -x) and place; width, reach in and out; height in and out; the band's shares.
    pub buttresses_mm: Vec<(i32, i32)>,
    pub buttress_mm: (i32, i32, i32),
    pub buttress_h_mm: (i32, i32),
    pub band_t: (i32, i32),
    /// The dish tower: x, z, top, half width.
    pub tower_mm: (i32, i32, i32, i32),
    /// The dish: its centre and radius; its depth and the way it looks (thousandths).
    pub dish_mm: (i32, i32, i32, i32),
    pub dish_depth_mm: i32,
    pub dish_axis: (i32, i32, i32),
    /// The dish thrown down: centre, radius and axis.
    pub fallen_mm: (i32, i32, i32, i32),
    pub fallen_axis: (i32, i32, i32),
    /// The small antenna: x, z, mast top, width and height of the mesh.
    pub mesh_mm: (i32, i32, i32, i32, i32),
    /// The generator (x0, z0, x1, z1, height); its chimney (x, z, radius, top).
    pub generator_mm: (i32, i32, i32, i32, i32),
    pub chimney_mm: (i32, i32, i32, i32),
    /// The fence: start x, end x, z.
    pub fence_mm: (i32, i32, i32),
    /// Lamp posts: x, z and the arm (dx, dz); their height.
    pub lamps_mm: Vec<(i32, i32, i32, i32)>,
    pub lamp_h_mm: i32,
    /// Width of the team strips.
    pub strip_mm: i32,
    /// Where the crates and barrels stand.
    pub clutter_mm: [(i32, i32); 2],
    /// Team markers on the apron of a building going up or broken down.
    pub marks_mm: [(i32, i32); 2],
}

impl VeyranRadar {
    /// What is wrong (empty: nothing).
    pub fn check(&self) -> Vec<String> {
        // A unit vector in thousandths that is not straight up (the dish's sideways axis comes from it).
        let unit = |(x, y, z): (i32, i32, i32)| {
            let n = i64::from(x).pow(2) + i64::from(y).pow(2) + i64::from(z).pow(2);
            (960_000..=1_040_000).contains(&n) && (x, z) != (0, 0)
        };
        [
            ("hall_h_mm", (1000..=4000).contains(&self.hall_h_mm)),
            ("chamfer_mm", (100..=1100).contains(&self.chamfer_mm)),
            ("parapet_mm", (50..=600).contains(&self.parapet_mm)),
            ("lift_mm", (500..=4000).contains(&self.lift_mm)),
            (
                "broken_lift_mm",
                (500..=4000).contains(&self.broken_lift_mm),
            ),
            (
                "buttress_h_mm",
                self.buttress_h_mm.1 > 0 && self.buttress_h_mm.0 > self.buttress_h_mm.1,
            ),
            (
                "band_t",
                0 <= self.band_t.0 && self.band_t.0 < self.band_t.1 && self.band_t.1 <= 100,
            ),
            (
                "tower_mm",
                self.tower_mm.2 > self.hall_h_mm + self.parapet_mm,
            ),
            ("dish_mm", self.dish_mm.3 > 0 && self.fallen_mm.3 > 0),
            ("dish_axis", unit(self.dish_axis) && unit(self.fallen_axis)),
            ("generator_mm", self.generator_mm.0 < self.generator_mm.2),
            ("chimney_mm", self.chimney_mm.3 > self.generator_mm.4),
            ("lamps_mm", self.lamps_mm.len() == 2),
            ("strip_mm", (100..=1200).contains(&self.strip_mm)),
        ]
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(f, _)| format!("veyran_radar.{f}: out of range"))
        .collect()
    }
}

/// The Veyran construction center (WP11.14v5, `veyran_center.rs`): x, z pairs and sizes in mm.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VeyranCenter {
    /// x range and z range of the apron.
    pub apron_mm: ((i32, i32), (i32, i32)),
    /// The first tier (x0, z0, x1, z1) and its wall height.
    pub hall_mm: (i32, i32, i32, i32),
    pub hall_h_mm: i32,
    /// The keep on it and its top.
    pub keep_mm: (i32, i32, i32, i32),
    pub keep_h_mm: i32,
    /// The control cab on the keep and its top.
    pub cab_mm: (i32, i32, i32, i32),
    pub cab_h_mm: i32,
    /// The buttresses: side (0 front, 1 +x, 2 -x) and place along it; width, reach in and out; height in and out; the
    /// team band's shares of the slope in percent.
    pub buttresses_mm: Vec<(i32, i32)>,
    pub buttress_mm: (i32, i32, i32),
    pub buttress_h_mm: (i32, i32),
    pub band_t: (i32, i32),
    /// The garage before the hall: x0, x1, front z; its height.
    pub garage_mm: (i32, i32, i32),
    pub garage_h_mm: i32,
    /// The exhaust stack: x, z, radius, height over the hall walls; the vent (x, z).
    pub stack_mm: (i32, i32, i32, i32),
    pub vent_mm: (i32, i32),
    /// The tower crane: x, z, mast height; the jib's end and the counter jib's end along x.
    pub crane_mm: (i32, i32, i32),
    pub jib_mm: (i32, i32),
    /// The red and white mast: x, z, height.
    pub mast_mm: (i32, i32, i32),
    /// The yard fence: its x, its back z, the front run's start x and front z.
    pub fence_mm: (i32, i32, i32, i32),
    /// The pipe stack: x, z, length; the slab stack and the transformer (x, z).
    pub pipes_mm: (i32, i32, i32),
    pub slabs_mm: (i32, i32),
    pub transformer_mm: (i32, i32),
    /// Lamp posts: x, z and the arm (dx, dz); their height.
    pub lamps_mm: Vec<(i32, i32, i32, i32)>,
    pub lamp_h_mm: i32,
    pub chamfer_mm: i32,
    pub parapet_mm: i32,
    /// The team strip along a roof rim (width).
    pub strip_mm: i32,
    /// The spacing of the hall's lift lines, whole and heavily damaged.
    pub lift_mm: i32,
    pub broken_lift_mm: i32,
    /// Where the crates and the barrels stand.
    pub clutter_mm: [(i32, i32); 2],
    /// Team markers on the apron of a building going up or broken down.
    pub marks_mm: [(i32, i32); 2],
}

impl VeyranCenter {
    /// What is wrong (empty: nothing).
    pub fn check(&self) -> Vec<String> {
        [
            (
                "keep_h_mm",
                self.hall_h_mm > 0 && self.keep_h_mm > self.hall_h_mm,
            ),
            ("cab_h_mm", self.cab_h_mm > self.keep_h_mm),
            ("garage_mm", self.garage_mm.0 < self.garage_mm.1),
            (
                "garage_h_mm",
                (1000..=self.hall_h_mm).contains(&self.garage_h_mm),
            ),
            (
                "buttress_h_mm",
                self.buttress_h_mm.1 > 0 && self.buttress_h_mm.0 > self.buttress_h_mm.1,
            ),
            (
                "band_t",
                0 <= self.band_t.0 && self.band_t.0 < self.band_t.1 && self.band_t.1 <= 100,
            ),
            ("lamps_mm", self.lamps_mm.len() == 2),
            ("chamfer_mm", (100..=1100).contains(&self.chamfer_mm)),
            ("parapet_mm", (50..=600).contains(&self.parapet_mm)),
            ("strip_mm", (100..=1200).contains(&self.strip_mm)),
            ("lift_mm", (500..=4000).contains(&self.lift_mm)),
            (
                "broken_lift_mm",
                (500..=4000).contains(&self.broken_lift_mm),
            ),
        ]
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(f, _)| format!("veyran_center.{f}: out of range"))
        .collect()
    }
}

/// The Veyran vehicle factory (WP11.14v4, `veyran_factory.rs`): x, z pairs and sizes in mm.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VeyranFactory {
    /// x range and z range of the apron.
    pub apron_mm: ((i32, i32), (i32, i32)),
    /// The assembly hall (x0, z0, x1, z1), the gate on +x.
    pub hall_mm: (i32, i32, i32, i32),
    /// Wall height, roof top, the mansard's inset.
    pub roof_mm: (i32, i32, i32),
    pub wall_mm: i32,
    /// The gate: z0, z1, height; the dark back's depth; how much of the rolled door hangs.
    pub gate_mm: (i32, i32, i32),
    pub gate_deep_mm: i32,
    pub door_mm: i32,
    /// How far the canopy over the gate reaches past the hall.
    pub canopy_mm: i32,
    /// The open door in the south wall: x0, x1, height; the team bands beside it: their x, width and heights.
    pub door_south_mm: (i32, i32, i32),
    pub door_bands_mm: [i32; 2],
    pub door_band_w_mm: i32,
    pub door_band_y_mm: (i32, i32),
    /// The frames: the x of each, their thickness, how far foot and shoulder lean out, how far proud of the roof.
    pub ribs_mm: Vec<i32>,
    pub rib_mm: i32,
    pub lean_mm: (i32, i32),
    pub proud_mm: i32,
    /// Corner chamfer of the flat roofs.
    pub chamfer_mm: i32,
    /// South windows: their sill height and pitch.
    pub window_mm: (i32, i32),
    /// The x of the two intake hoods and of the skylights.
    pub hoods_mm: [i32; 2],
    pub skylights_mm: [i32; 2],
    /// The roof ventilator (x, z).
    pub vent_mm: (i32, i32),
    /// The parts annex (x0, z0, x1, z1), its height; the exhausts' radius and height and their places.
    pub annex_mm: (i32, i32, i32, i32),
    pub annex_h_mm: i32,
    pub exhaust_mm: (i32, i32),
    pub exhausts_mm: [(i32, i32); 2],
    /// The gantry's towers (x), its depth z, height and trolley x.
    pub gantry_x_mm: (i32, i32),
    pub gantry_mm: (i32, i32, i32),
    /// The chassis frame (x, z), the wheel stacks (x, z, count), crates and barrels, the fence (x0, x1, z).
    pub chassis_mm: (i32, i32),
    pub wheels_mm: Vec<(i32, i32, i32)>,
    pub clutter_mm: [(i32, i32); 2],
    pub fence_mm: (i32, i32, i32),
    /// Lamp posts: x, z and the arm (dx, dz); their height.
    pub lamps_mm: Vec<(i32, i32, i32, i32)>,
    pub lamp_h_mm: i32,
    /// Team: the slash on the gate frame (heights), the strip width, the band on the south slope (heights), apron markers.
    pub slash_mm: (i32, i32),
    pub strip_mm: i32,
    pub band_mm: (i32, i32),
    pub marks_mm: [(i32, i32); 2],
}

impl VeyranFactory {
    /// What is wrong (empty: nothing).
    pub fn check(&self) -> Vec<String> {
        let (x0, z0, x1, z1) = self.hall_mm;
        let (yw, yt, inset) = self.roof_mm;
        let (gz0, gz1, gh) = self.gate_mm;
        [
            (
                "roof_mm",
                0 < yw && yw < yt && inset > 0 && 2 * inset < z1 - z0,
            ),
            (
                "gate_mm",
                z0 + self.wall_mm <= gz0 && gz0 < gz1 && gz1 <= z1 - self.wall_mm && gh < yw,
            ),
            (
                "gate_deep_mm",
                self.gate_deep_mm > 0 && self.gate_deep_mm < x1 - x0,
            ),
            ("door_mm", self.door_mm > 0 && self.door_mm < gh),
            (
                "door_south_mm",
                x0 < self.door_south_mm.0
                    && self.door_south_mm.0 < self.door_south_mm.1
                    && self.door_south_mm.1 < x1
                    && self.door_south_mm.2 < yw,
            ),
            (
                "door_band_w_mm",
                (100..=1200).contains(&self.door_band_w_mm)
                    && self.door_band_y_mm.0 < self.door_band_y_mm.1,
            ),
            (
                "canopy_mm",
                self.canopy_mm > 300 && x1 + self.canopy_mm <= self.apron_mm.0.1,
            ),
            (
                "ribs_mm",
                self.ribs_mm.len() >= 3 && self.ribs_mm.windows(2).all(|w| w[0] < w[1]),
            ),
            ("lamps_mm", self.lamps_mm.len() == 2),
            ("chamfer_mm", (50..=1100).contains(&self.chamfer_mm)),
            ("strip_mm", (100..=1200).contains(&self.strip_mm)),
            ("band_mm", self.band_mm.0 < self.band_mm.1),
            ("slash_mm", self.slash_mm.0 < self.slash_mm.1),
        ]
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(f, _)| format!("veyran_factory.{f}: out of range"))
        .collect()
    }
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
    pub yard: Yard,
    pub veyran: VeyranShell,
    pub veyran_power: VeyranPower,
    pub veyran_barracks: VeyranBarracks,
    pub veyran_refinery: VeyranRefinery,
    pub veyran_center: VeyranCenter,
    pub veyran_factory: VeyranFactory,
    pub veyran_radar: VeyranRadar,
    pub veyran_silo: VeyranSilo,
    pub vehicle_factory: Factory,
    pub barracks: Barracks,
    pub refinery: Refinery,
    pub power_plant: PowerPlant,
    pub radar: Radar,
    pub ore_silo: OreSilo,
    pub shipyard: super::shipyard::Shipyard,
    pub veyran_shipyard: super::veyran_shipyard::VeyranShipyard,
    pub veyran_bunker: super::veyran_bunker::VeyranBunker,
    pub defence_tower: super::defence_tower::DefenceTowers,
    pub advanced_defences: super::advanced_defences::AdvancedDefences,
    /// What a destroyed building leaves (WP11.14l-1).
    pub ruin: super::ruin::Ruin,
    /// What stands of a player's structure when it is destroyed (WP11.14l-5).
    pub remains: super::remains::Remains,
}

/// The surfaces an extra material may name (those of the props painter the structures use).
pub const SURFACES: [&str; 10] = [
    "team",
    "earth",
    "plain",
    "metal",
    "concrete",
    "plate",
    "rubble",
    "ash",
    "rubble_veyran",
    "ash_veyran",
];

impl Config {
    /// Parse and check a file.
    ///
    /// # Errors
    /// Text naming every field that is wrong.
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: Config = ron::from_str(text).map_err(|e| e.to_string())?;
        let mut e = Vec::new();
        if let Err(m) = c.team.paint.check() {
            e.push(m);
        }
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
        within("states.build_aim_div", s.build_aim_div.into(), 1, 10);
        within(
            "states.site.corner_mark_mm.0",
            s.site.corner_mark_mm.0.into(),
            50,
            2000,
        );
        within(
            "states.site.rebar_mm.2",
            s.site.rebar_mm.2.into(),
            300,
            10_000,
        );
        within(
            "states.site.pegs_mm.2",
            s.site.pegs_mm.2.into(),
            300,
            10_000,
        );
        let dt = &c.construction_center.detail;
        within(
            "construction_center.detail.soot_door.1",
            dt.soot_door.1.into(),
            1,
            100,
        );
        within(
            "construction_center.detail.steam_mm.1",
            dt.steam_mm.1.into(),
            1,
            100,
        );
        within(
            "construction_center.detail.steam_mm.2",
            dt.steam_mm.2.into(),
            1,
            100,
        );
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
        within("states.cap_mm", s.cap_mm.into(), 50, 1000);
        within("states.char_permille", s.char_permille.into(), 350, 900);
        within(
            "states.scar_reach_permille",
            s.scar_reach_permille.into(),
            1000,
            4000,
        );
        let w = &s.wreckage;
        for (name, v, lo, hi) in [
            ("lean_permille", w.lean_permille, 0, 600),
            ("breach_low_permille", w.breach_low_permille, 50, 900),
            ("breach_len_permille", w.breach_len_permille, 100, 900),
            ("breach_cells", w.breach_cells, 1, 6),
            ("breach_jag_mm", w.breach_jag_mm, 0, 1500),
            ("soot_max_mm", w.soot_max_mm, 100, 10_000),
            ("rafter_pitch_mm.0", w.rafter_pitch_mm.0, 0, 5000),
            ("rafter_pitch_mm.1", w.rafter_pitch_mm.1, 0, 5000),
            ("rafter_pitch_mm.2", w.rafter_pitch_mm.2, 0, 5000),
            ("rafter_half_mm", w.rafter_half_mm, 20, 200),
            ("rafter_proud_mm", w.rafter_proud_mm, 0, 2000),
            ("spill_mm", w.spill_mm, 0, 2000),
            ("spill_gap_mm", w.spill_gap_mm, 100, 5000),
            ("spill_gap_permille", w.spill_gap_permille, 0, 500),
            ("share_permille", w.share_permille, 1000, 5000),
            ("anchor_mm", w.anchor_mm, 50, 600),
            ("anchor_far_mm", w.anchor_far_mm, 600, 1900),
            ("sheet_lift_mm", w.sheet_lift_mm, 0, 2000),
            ("sheet_drop_permille", w.sheet_drop_permille, 100, 1000),
            ("sheet_run_permille.0", w.sheet_run_permille.0, 0, 1000),
            ("sheet_run_permille.1", w.sheet_run_permille.1, 0, 1000),
            ("sheet_sag_mm.0", w.sheet_sag_mm.0, 0, 500),
            ("sheet_sag_mm.1", w.sheet_sag_mm.1, 0, 200),
            ("purlins_at.0", w.purlins_at.0 as i32, 0, 6),
            ("purlins_at.1", w.purlins_at.1 as i32, 0, 6),
            ("purlins_at.2", w.purlins_at.2 as i32, 0, 6),
            ("purlins_at.3", w.purlins_at.3 as i32, 0, 6),
            ("purlin_permille", w.purlin_permille, 200, 1000),
            ("rib_knee_permille.0", w.rib_knee_permille.0, 0, 500),
            ("rib_knee_permille.1", w.rib_knee_permille.1, 0, 500),
            ("rib_end_permille.0", w.rib_end_permille.0, 0, 500),
            ("rib_end_permille.1", w.rib_end_permille.1, 0, 500),
            ("rib_rise_mm.0", w.rib_rise_mm.0, 0, 2000),
            ("rib_rise_mm.1", w.rib_rise_mm.1, 0, 2000),
            ("tooth_wide_permille.0", w.tooth_wide_permille.0, 100, 1000),
            ("tooth_wide_permille.1", w.tooth_wide_permille.1, 0, 1000),
            ("tooth_high_permille.0", w.tooth_high_permille.0, 100, 1000),
            ("tooth_high_permille.1", w.tooth_high_permille.1, 0, 1000),
            ("tooth_low_permille", w.tooth_low_permille, 0, 1000),
            ("tooth_sink_mm", w.tooth_sink_mm, 20, 1000),
            ("heavy.peak_mm", w.heavy.peak_mm, 100, 3000),
            ("timber.peak_mm", w.timber.peak_mm, 100, 3000),
            ("dust_tone", w.dust_tone.into(), 600, 1000),
            ("sheet_mm.0", w.sheet_mm.0, 200, 3000),
            ("sheet_mm.1", w.sheet_mm.1, 200, 4000),
            ("rib_pitch_mm.0", w.rib_pitch_mm.0, 0, 5000),
            ("rib_pitch_mm.1", w.rib_pitch_mm.1, 0, 5000),
            ("rib_pitch_mm.2", w.rib_pitch_mm.2, 0, 5000),
            ("rib_half_mm", w.rib_half_mm, 20, 200),
            ("tooth_pitch_mm", w.tooth_pitch_mm, 300, 10_000),
            ("tooth_mm.0", w.tooth_mm.0, 50, 1000),
            ("tooth_mm.1", w.tooth_mm.1, 50, 1000),
            ("splinter_mm.0", w.splinter_mm.0, 50, 1000),
            ("splinter_mm.1", w.splinter_mm.1, 50, 1500),
            ("breach_heap_mm", w.breach_heap_mm, 600, 4000),
            ("damaged.peak_mm", w.damaged.peak_mm, 100, 3000),
        ] {
            within(&format!("states.wreckage.{name}"), v.into(), lo, hi);
        }
        within("states.break_band_mm", s.break_band_mm.into(), 0, 3000);
        within(
            "states.break_soot_permille",
            s.break_soot_permille.into(),
            500,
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
        e.extend(check_l3(&c));
        e.extend(check_l4(&c));
        e.extend(check_l5(&c));
        e.extend(c.veyran.check());
        e.extend(c.veyran_power.check());
        e.extend(c.veyran_barracks.check());
        e.extend(c.veyran_refinery.check());
        e.extend(c.veyran_center.check());
        e.extend(c.veyran_factory.check());
        e.extend(c.veyran_radar.check());
        e.extend(c.veyran_silo.check());
        e.extend(c.shipyard.check());
        e.extend(c.veyran_shipyard.check());
        e.extend(c.veyran_bunker.check());
        e.extend(c.defence_tower.check());
        e.extend(c.advanced_defences.check());
        e.extend(super::ruin::check(&c.ruin, c.cell_mm));
        e.extend(super::remains::check(&c.remains, |id| {
            // A Veyran yard `veyran_<record>` stands on the record's footprint.
            let id = id.strip_prefix("veyran_").unwrap_or(id);
            let r = c.records.iter().find(|r| r.id == id)?;
            Some((r.cells.0 * c.cell_mm / 2, r.cells.1 * c.cell_mm / 2))
        }));
        if !c.ruin.materials.iter().any(|m| m.name == "ruin_ash") {
            e.push("ruin.materials: `ruin_ash` must be there".into());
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

/// The checks of the yard pieces, the vehicle factory and the barracks (WP11.12l-3): ranges, list lengths, every team
/// piece under the panel cap, everything placed inside its record's footprint.
fn check_l3(c: &Config) -> Vec<String> {
    let mut e = Vec::new();
    let mut within = |name: &str, v: i64, lo: i64, hi: i64| {
        if !(lo..=hi).contains(&v) {
            e.push(format!("{name} = {v}: want {lo} to {hi}"));
        }
    };
    let cap = i64::from(c.team.panel_cap_mm);
    let y = &c.yard;
    within("yard.vault.segs.0", y.vault.segs.0.into(), 4, 16);
    within(
        "yard.vault.segs.1",
        y.vault.segs.1.into(),
        2,
        y.vault.segs.0.into(),
    );
    within(
        "yard.vault.segs.2",
        y.vault.segs.2.into(),
        2,
        y.vault.segs.1.into(),
    );
    within("yard.vault.sheet_mm", y.vault.sheet_mm.into(), 600, 4000);
    within("yard.vault.rib_mm", y.vault.rib_mm.into(), 600, 6000);
    within("yard.vault.thick_mm", y.vault.thick_mm.into(), 10, 200);
    within("yard.vault.lap_tone", y.vault.lap_tone.into(), 500, 1000);
    within("yard.roller.slat_mm", y.roller.slat_mm.into(), 80, 600);
    within("yard.stack.cap_mm", y.stack.cap_mm.into(), 100, 3000);
    within("yard.stack.plinth_mm", y.stack.plinth_mm.into(), 0, 2000);
    within("yard.upright.dome_mm", y.upright.dome_mm.into(), 0, 2000);
    within("yard.pipe.r_mm", y.pipe.r_mm.into(), 20, 400);
    within("yard.hoist.chain_mm", y.hoist.chain_mm.into(), 200, 3000);
    within("yard.flag.pole_mm", y.flag.pole_mm.into(), 2000, 9000);
    within(
        "yard.flag.cloth_mm narrower side",
        y.flag.cloth_mm.0.min(y.flag.cloth_mm.1).into(),
        200,
        cap,
    );
    within("yard.flag.folds", y.flag.folds.into(), 0, 6);
    within("yard.ring.courses", y.ring.courses.into(), 1, 5);
    within("yard.ring.runs", y.ring.runs.into(), 3, 12);
    within("yard.duck.slat_mm", y.duck.slat_mm.into(), 120, 600);
    within("yard.wire.segs", y.wire.segs.into(), 1, 16);
    let f = &c.vehicle_factory;
    within(
        "vehicle_factory.halls_x_mm count",
        f.halls_x_mm.len() as i64,
        2,
        2,
    );
    within(
        "vehicle_factory.door_open_permille count",
        f.door_open_permille.len() as i64,
        f.halls_x_mm.len() as i64,
        f.halls_x_mm.len() as i64,
    );
    for (i, o) in f.door_open_permille.iter().enumerate() {
        within(
            &format!("vehicle_factory.door_open_permille[{i}]"),
            (*o).into(),
            0,
            900,
        );
    }
    within("vehicle_factory.eave_mm", f.eave_mm.into(), 2500, 7000);
    within("vehicle_factory.rise_mm", f.rise_mm.into(), 500, 4000);
    within(
        "vehicle_factory.roof_level_mm",
        f.roof_level_mm.into(),
        2000,
        8000,
    );
    within(
        "vehicle_factory.door_mm.1",
        f.door_mm.1.into(),
        2000,
        i64::from(f.eave_mm) - 300,
    );
    within("vehicle_factory.tarp_mm", f.tarp_mm.into(), 300, cap);
    within(
        "vehicle_factory.team_band_mm",
        f.team_band_mm.into(),
        50,
        400,
    );
    within(
        "vehicle_factory.cloth_mm narrower side",
        f.cloth_mm.0.min(f.cloth_mm.1).into(),
        300,
        cap,
    );
    for (i, t) in f.tarps.iter().enumerate() {
        within(
            &format!("vehicle_factory.tarps[{i}] hall"),
            t.0 as i64,
            0,
            f.halls_x_mm.len() as i64 - 1,
        );
        within(
            &format!("vehicle_factory.tarps[{i}] arc"),
            (t.3 - t.2).into(),
            100,
            600,
        );
    }
    for (i, h) in f.holes_1.iter().chain(&f.holes_2).enumerate() {
        within(
            &format!("vehicle_factory.holes[{i}] hall"),
            h.0 as i64,
            0,
            f.halls_x_mm.len() as i64 - 1,
        );
    }
    let b = &c.barracks;
    let n = b.huts_mm.len() as i64;
    within("barracks.huts_mm count", n, 2, 2);
    within("barracks.planks count", b.planks.len() as i64, n, n);
    within("barracks.stoves_mm count", b.stoves_mm.len() as i64, n, n);
    for (i, p) in b.planks.iter().enumerate() {
        if p != "arch_planks" && p != "arch_planks_old" {
            e.push(format!(
                "barracks.planks[{i}] = `{p}`: arch_planks or arch_planks_old"
            ));
        }
    }
    let mut within = |name: &str, v: i64, lo: i64, hi: i64| {
        if !(lo..=hi).contains(&v) {
            e.push(format!("{name} = {v}: want {lo} to {hi}"));
        }
    };
    within("barracks.pitch", b.pitch.into(), 200, 1200);
    within("barracks.eave_mm", b.eave_mm.into(), 1800, 4000);
    within("barracks.roof_level_mm", b.roof_level_mm.into(), 1500, 6000);
    within(
        "barracks.door_mm.1",
        b.door_mm.1.into(),
        1600,
        i64::from(b.eave_mm) - 200,
    );
    within("barracks.tarp_bays", b.tarp_bays.into(), 1, 6);
    for (i, t) in b.tarp_team_bays.iter().enumerate() {
        within(
            &format!("barracks.tarp_team_bays[{i}]"),
            (*t).into(),
            0,
            i64::from(b.tarp_bays) - 1,
        );
    }
    within(
        "barracks tarp width",
        (b.tarp_x_mm.1 - b.tarp_x_mm.0).into(),
        300,
        cap,
    );
    within("barracks.roof_tarp_mm", b.roof_tarp_mm.into(), 300, cap);
    within(
        "barracks.nest_cloth_mm narrower side",
        b.nest_cloth_mm.0.min(b.nest_cloth_mm.1).into(),
        300,
        cap,
    );
    within("barracks.board_mm.1", b.board_mm.1.into(), 100, cap);
    for (i, t) in b.roof_tarps.iter().enumerate() {
        within(
            &format!("barracks.roof_tarps[{i}] hut"),
            t.0 as i64,
            0,
            n - 1,
        );
        within(
            &format!("barracks.roof_tarps[{i}] slope"),
            (t.4 - t.3).into(),
            100,
            1000,
        );
    }
    for (i, h) in b
        .holes_0
        .iter()
        .chain(&b.holes_1)
        .chain(&b.holes_2)
        .enumerate()
    {
        within(&format!("barracks.holes[{i}] hut"), h.0 as i64, 0, n - 1);
    }
    // Everything stands inside its record's footprint.
    let mut inside = |rec: &str, name: &str, x: i32, z: i32| {
        if let Some(r) = c.records.iter().find(|r| r.id == rec) {
            let (hx, hz) = (r.cells.0 * c.cell_mm / 2, r.cells.1 * c.cell_mm / 2);
            if x.abs() > hx || z.abs() > hz {
                e.push(format!("{rec}.{name} = ({x}, {z}) leaves the footprint"));
            }
        }
    };
    let vf = "vehicle_factory";
    for &(x0, x1) in &f.halls_x_mm {
        inside(
            vf,
            "halls_x_mm",
            x0 - f.overhang_mm,
            f.hall_z_mm.0 - f.overhang_mm,
        );
        inside(
            vf,
            "halls_x_mm",
            x1 + f.overhang_mm,
            f.hall_z_mm.1 + f.overhang_mm,
        );
    }
    inside(vf, "apron_mm", f.apron_mm.0.0, f.apron_mm.1.0);
    inside(vf, "apron_mm", f.apron_mm.0.1, f.apron_mm.1.1);
    for &(x, z) in f
        .stacks_mm
        .iter()
        .chain(&f.tanks_mm)
        .chain(&f.crates_mm)
        .chain(&f.barrels_mm)
        .chain(&f.floods_mm)
        .chain([&f.lying_tank_mm, &f.machine_mm, &f.flag_mm])
    {
        inside(vf, "a placed piece", x, z);
    }
    for &(x0, x1, z0, z1) in &b.huts_mm {
        inside("barracks", "huts_mm", x0 - b.overhang_mm, z0 - b.gable_mm);
        inside("barracks", "huts_mm", x1 + b.overhang_mm, z1 + b.gable_mm);
    }
    for &(x, z) in b
        .crates_mm
        .iter()
        .chain(&b.barrels_mm)
        .chain(&b.floods_mm)
        .chain([
            &b.flag_mm,
            &b.antenna_mm,
            &(b.pole_mm.0, b.pole_mm.1),
            &(b.nest_mm.0, b.nest_mm.1),
        ])
    {
        inside("barracks", "a placed piece", x, z);
    }
    e
}

/// The checks of the refinery and its pieces (WP11.12l-4): ranges, list lengths, every team piece under the panel cap,
/// the hopper on the dock row, everything placed inside the footprint.
fn check_l4(c: &Config) -> Vec<String> {
    let mut e = Vec::new();
    let mut extra: Vec<String> = Vec::new();
    let mut within = |name: &str, v: i64, lo: i64, hi: i64| {
        if !(lo..=hi).contains(&v) {
            e.push(format!("{name} = {v}: want {lo} to {hi}"));
        }
    };
    let cap = i64::from(c.team.panel_cap_mm);
    let y = &c.yard;
    for (n, v) in [
        ("0", y.silo.sides.0),
        ("1", y.silo.sides.1),
        ("2", y.silo.sides.2),
    ] {
        within(&format!("yard.silo.sides.{n}"), v.into(), 4, 32);
        // The cone band snaps to the level-0 facets in sixty-fourths of a turn.
        if n == "0" && 64 % v != 0 {
            within(&format!("yard.silo.sides.{n} divides 64"), v.into(), 0, -1);
        }
    }
    within("yard.silo.legs", y.silo.legs.into(), 3, 12);
    within("yard.silo.staves", y.silo.staves.into(), 4, 32);
    within(
        "yard.silo.staves_permille",
        y.silo.staves_permille.into(),
        200,
        900,
    );
    let rim = &y.silo.rim;
    for (name, v, lo, hi) in [
        ("teeth", y.silo.teeth, 3, 24),
        ("tooth_mm", y.silo.tooth_mm, 50, 2000),
        ("rim.tooth_permille.0", rim.tooth_permille.0, 0, 900),
        (
            "rim.tooth_permille.1",
            rim.tooth_permille.1,
            rim.tooth_permille.0,
            1000,
        ),
        ("rim.narrow_permille", rim.narrow_permille, 50, 5000),
        ("rim.dip_at", rim.dip_at, 0, 63),
        ("rim.dip_half", rim.dip_half, 1, 32),
        ("rim.dip_mm", rim.dip_mm, 0, 3000),
        ("rim.thick_mm", rim.thick_mm, 10, 200),
        ("rim.inner_mm", rim.inner_mm, 100, 2000),
    ] {
        within(&format!("yard.silo.{name}"), v.into(), lo.into(), hi.into());
    }
    within("yard.conveyor.w_mm", y.conveyor.w_mm.into(), 300, 3000);
    within(
        "yard.conveyor.panel_mm",
        y.conveyor.panel_mm.into(),
        300,
        5000,
    );
    within(
        "yard.crusher.drum_mm.0",
        y.crusher.drum_mm.0.into(),
        200,
        3000,
    );
    within("yard.hopper.wall_mm", y.hopper.wall_mm.into(), 100, 1000);
    within("yard.hopper.rib_mm", y.hopper.rib_mm.into(), 150, 2000);
    within("yard.hopper.spill", y.hopper.spill.into(), 0, 20);
    let r = &c.refinery;
    within("refinery.silos_mm count", r.silos_mm.len() as i64, 2, 2);
    within(
        "refinery.ladder_silo",
        r.ladder_silo as i64,
        0,
        r.silos_mm.len() as i64 - 1,
    );
    within(
        "refinery.lost_stack",
        r.lost_stack as i64,
        0,
        r.stacks_mm.len() as i64 - 1,
    );
    within("refinery.eave_mm", r.eave_mm.into(), 3000, 9000);
    within(
        "refinery.storey_mm",
        r.storey_mm.into(),
        2400,
        i64::from(r.eave_mm) - 1500,
    );
    within("refinery.roof_level_mm", r.roof_level_mm.into(), 2000, 9000);
    within("refinery.torn_permille", r.torn_permille.into(), 200, 900);
    within("refinery.bend_permille", r.bend_permille.into(), 100, 900);
    // WP11.12l-6: the plant house roof furniture.
    within("refinery.cornice_mm.0", r.cornice_mm.0.into(), 0, 800);
    within(
        "refinery.cornice_mm.1",
        r.cornice_mm.1.into(),
        0,
        i64::from(r.eave_mm) / 4,
    );
    within("refinery.hatches_mm count", r.hatches_mm.len() as i64, 0, 4);
    within("refinery.antenna_mm.2", r.antenna_mm.2.into(), 0, 5000);
    within("refinery.antenna_mm.3", r.antenna_mm.3.into(), 10, 200);
    within(
        "refinery.hopper_roof_permille",
        r.hopper_roof_permille.into(),
        0,
        1000,
    );
    within(
        "refinery.ramp_mm.0",
        r.ramp_mm.0.into(),
        300,
        i64::from(r.hopper_h_mm),
    );
    within("refinery.tarp_lift_mm", r.tarp_lift_mm.into(), 5, 200);
    within("refinery.hopper_band_mm", r.hopper_band_mm.into(), 50, 400);
    within("refinery.cone_band_mm", r.cone_band_mm.into(), 100, cap);
    within(
        "refinery.cone_band_segs",
        r.cone_band_segs.into(),
        4,
        i64::from(y.silo.sides.0),
    );
    within(
        "refinery.cloth_mm narrower side",
        r.cloth_mm.0.min(r.cloth_mm.1).into(),
        300,
        cap,
    );
    for (i, t) in r.roof_tarps_mm.iter().enumerate() {
        within(
            &format!("refinery.roof_tarps_mm[{i}] narrower side"),
            (t.2 - t.0).min(t.3 - t.1).into(),
            200,
            cap,
        );
        let on = t.0 >= r.house_x_mm.0
            && t.2 <= r.house_x_mm.1
            && t.1 >= r.house_z_mm.0
            && t.3 <= r.house_z_mm.1;
        if !on {
            extra.push(format!("refinery.roof_tarps_mm[{i}] leaves the roof"));
        }
    }
    for (i, h) in r.silo_holes.iter().enumerate() {
        if h.0 >= r.silos_mm.len() {
            extra.push(format!(
                "refinery.silo_holes[{i}] silo = {}: no such silo",
                h.0
            ));
        }
    }
    // The hopper sits on the dock row: the sim docks at the cell next to the middle of the +x side (exit side PosX),
    // whose middle is half a cell past the footprint's middle along z for an even height.
    if let Some(rec) = c.records.iter().find(|x| x.id == "refinery") {
        let dock_z = if rec.cells.1 % 2 == 0 {
            c.cell_mm / 2
        } else {
            0
        };
        let (z0, z1) = r.hopper_z_mm;
        if (z0 + z1) / 2 != dock_z || z1 - z0 < r.ramp_mm.1 {
            extra.push(format!(
                "refinery.hopper_z_mm = ({z0}, {z1}): must be centred on the dock row z {dock_z} and hold the ramp"
            ));
        }
        let (hx, hz) = (rec.cells.0 * c.cell_mm / 2, rec.cells.1 * c.cell_mm / 2);
        let mut inside = |name: &str, x: i32, z: i32| {
            if x.abs() > hx || z.abs() > hz {
                extra.push(format!("refinery.{name} = ({x}, {z}) leaves the footprint"));
            }
        };
        let (sr, ..) = r.silo_mm;
        for &(x, z) in &r.silos_mm {
            inside("silos_mm", x - sr, z - sr);
            inside("silos_mm", x + sr, z + sr);
        }
        inside("house", r.house_x_mm.0, r.house_z_mm.0);
        inside("house", r.house_x_mm.1, r.house_z_mm.1);
        inside("apron_mm", r.apron_mm.0.0, r.apron_mm.1.0);
        inside("apron_mm", r.apron_mm.0.1, r.apron_mm.1.1);
        inside("hopper", r.hopper_x_mm.1, r.hopper_z_mm.1);
        for &(x, z) in r
            .crates_mm
            .iter()
            .chain(&r.barrels_mm)
            .chain(&r.floods_mm)
            .chain(&r.stacks_mm)
            .chain([&r.flag_mm, &r.crusher_mm, &(r.heap_mm.0, r.heap_mm.1)])
        {
            inside("a placed piece", x, z);
        }
        for &(x, z, _) in &r.tanks_mm {
            inside("tanks_mm", x, z);
        }
    }
    e.extend(extra);
    e
}

/// The checks of the power plant, the radar and the ore silo (WP11.12l-5): ranges, list lengths and indices, every team
/// piece under the panel cap, everything placed inside its record's footprint.
fn check_l5(c: &Config) -> Vec<String> {
    let mut e = Vec::new();
    let mut extra: Vec<String> = Vec::new();
    let mut within = |name: &str, v: i64, lo: i64, hi: i64| {
        if !(lo..=hi).contains(&v) {
            e.push(format!("{name} = {v}: want {lo} to {hi}"));
        }
    };
    let cap = i64::from(c.team.panel_cap_mm);
    let half = |id: &str| {
        c.records
            .iter()
            .find(|r| r.id == id)
            .map(|r| (r.cells.0 * c.cell_mm / 2, r.cells.1 * c.cell_mm / 2))
    };
    let mut outside: Vec<String> = Vec::new();
    let mut inside = |rec: &str, name: &str, x: i32, z: i32| {
        if let Some((hx, hz)) = half(rec)
            && (x.abs() > hx || z.abs() > hz)
        {
            outside.push(format!("{rec}.{name} = ({x}, {z}) leaves the footprint"));
        }
    };
    // ---- The power plant.
    let p = &c.power_plant;
    within("power_plant.tanks_mm count", p.tanks_mm.len() as i64, 1, 4);
    within(
        "power_plant.stacks_mm count",
        p.stacks_mm.len() as i64,
        1,
        4,
    );
    within("power_plant.eave_mm", p.eave_mm.into(), 2400, 8000);
    within("power_plant.rise_mm", p.rise_mm.into(), 300, 4000);
    within(
        "power_plant.roof_level_mm",
        p.roof_level_mm.into(),
        2000,
        9000,
    );
    within(
        "power_plant.door_open_permille",
        p.door_open_permille.into(),
        0,
        1000,
    );
    within(
        "power_plant.bend_permille",
        p.bend_permille.into(),
        200,
        800,
    );
    within("power_plant.bend_tilt", p.bend_tilt.into(), 1, 31);
    within("power_plant.fins", p.fins.into(), 0, 12);
    within("power_plant.tarp_lift_mm", p.tarp_lift_mm.into(), 5, 200);
    within("power_plant.team_band_mm", p.team_band_mm.into(), 50, cap);
    within("power_plant.tarp_mm", p.tarp_mm.into(), 200, cap);
    within("power_plant.tank_band.0", p.tank_band.0.into(), 100, 900);
    within("power_plant.tank_band.1", p.tank_band.1.into(), 50, cap);
    within("power_plant.tank_band.2", p.tank_band.2.into(), 4, 32);
    within("power_plant.stripes_mm.0", p.stripes_mm.0.into(), 50, 400);
    within("power_plant.stripes_mm.2", p.stripes_mm.2.into(), 200, cap);
    within(
        "power_plant.cloth_mm narrower side",
        p.cloth_mm.0.min(p.cloth_mm.1).into(),
        300,
        cap,
    );
    within(
        "power_plant.insulator_tip_permille",
        p.insulator_tip_permille.into(),
        100,
        1000,
    );
    within(
        "power_plant.fin_span_permille.0",
        p.fin_span_permille.0.into(),
        0,
        500,
    );
    within(
        "power_plant.fin_span_permille.1",
        p.fin_span_permille.1.into(),
        i64::from(p.fin_span_permille.0) + 100,
        1000,
    );
    within(
        "power_plant.tank_anchor_mm.0",
        p.tank_anchor_mm.0.into(),
        100,
        900,
    );
    within(
        "power_plant.tank_anchor_mm.1",
        p.tank_anchor_mm.1.into(),
        0,
        1000,
    );
    within(
        "power_plant.tank_anchor_mm.2",
        p.tank_anchor_mm.2.into(),
        0,
        2000,
    );
    within(
        "power_plant.torn_tank.0",
        p.torn_tank.0 as i64,
        0,
        p.tanks_mm.len() as i64 - 1,
    );
    within("power_plant.torn_tank.1", p.torn_tank.1.into(), 200, 900);
    for (i, h) in p.holed_1.iter().enumerate() {
        within(
            &format!("power_plant.holed_1[{i}]"),
            *h as i64,
            0,
            p.tanks_mm.len() as i64 - 1,
        );
    }
    let span = i64::from(p.hall_x_mm.1 - p.hall_x_mm.0 + p.overhang_mm);
    for (i, t) in p.tarps.iter().enumerate() {
        within(
            &format!("power_plant.tarps[{i}] arc"),
            (t.2 - t.1).into(),
            50,
            (cap * 1000 / span.max(1)).min(1000),
        );
    }
    for (i, b) in p.band_patches.iter().enumerate() {
        within(
            &format!("power_plant.band_patches[{i}] arc"),
            (b.1 - b.0).into(),
            20,
            (cap * 1000 / span.max(1)).min(1000),
        );
    }
    for (name, holes) in [("holes_1", &p.holes_1), ("holes_2", &p.holes_2)] {
        for (i, h) in holes.iter().enumerate() {
            within(&format!("power_plant.{name}[{i}] hall"), h.0 as i64, 0, 0);
        }
    }
    inside("power_plant", "hall", p.hall_x_mm.0, p.hall_z_mm.0);
    inside("power_plant", "hall", p.hall_x_mm.1, p.hall_z_mm.1);
    inside("power_plant", "apron_mm", p.apron_mm.0.0, p.apron_mm.1.0);
    inside("power_plant", "apron_mm", p.apron_mm.0.1, p.apron_mm.1.1);
    let (tr, ..) = p.tank_mm;
    for &(x, z) in &p.tanks_mm {
        inside("power_plant", "tanks_mm", x - tr, z - tr);
        inside("power_plant", "tanks_mm", x + tr, z + tr);
    }
    for &(x0, z0, x1, z1) in &p.barriers_mm {
        inside("power_plant", "barriers_mm", x0, z0);
        inside("power_plant", "barriers_mm", x1, z1);
    }
    for &(x, z) in p
        .crates_mm
        .iter()
        .chain(&p.barrels_mm)
        .chain(&p.floods_mm)
        .chain(&p.stacks_mm)
        .chain(&p.transformers_mm)
        .chain([&p.flag_mm, &(p.pylon_mm.0, p.pylon_mm.1)])
    {
        inside("power_plant", "a placed piece", x, z);
    }
    // ---- The radar.
    let r = &c.radar;
    within("radar.bunker_h_mm", r.bunker_h_mm.into(), 1800, 5000);
    within(
        "radar.chamfer_mm",
        r.chamfer_mm.into(),
        100,
        i64::from(r.bunker_h_mm) / 2,
    );
    within("radar.roof_level_mm", r.roof_level_mm.into(), 1500, 6000);
    within("radar.fold_permille", r.fold_permille.into(), 200, 800);
    within("radar.fold_tilt", r.fold_tilt.into(), 1, 31);
    within("radar.fallen_tilt", r.fallen_tilt.into(), 1, 31);
    within("radar.dish.radius_mm", r.dish.radius_mm.into(), 500, 3000);
    within("radar.sandbag_courses", r.sandbag_courses.into(), 1, 6);
    within("radar.tarp_lift_mm", r.tarp_lift_mm.into(), 5, 200);
    within("radar.team_band_mm", r.team_band_mm.into(), 50, cap);
    within("radar.tarp_mm", r.tarp_mm.into(), 200, cap);
    // WP11.12l-6: the hut tarps are team pieces: on the vault (arc range inside it, z inside the hut).
    for (i, &(tz, u0, u1)) in r.hut_tarps.iter().enumerate() {
        within(&format!("radar.hut_tarps[{i}].1"), u0.into(), 0, 999);
        within(
            &format!("radar.hut_tarps[{i}].2"),
            u1.into(),
            i64::from(u0) + 1,
            1000,
        );
        within(
            &format!("radar.hut_tarps[{i}].0"),
            tz.into(),
            r.hut_z_mm.0.into(),
            i64::from(r.hut_z_mm.1 - r.tarp_mm),
        );
    }
    for (i, &n) in r.round_sides.iter().enumerate() {
        within(&format!("radar.round_sides[{i}]"), n.into(), 3, 32);
    }
    let (cw, cl, cb) = c.vehicle_factory.detail.machine_cloth_mm;
    within(
        "vehicle_factory.detail.machine_cloth_mm.0",
        cw.into(),
        100,
        cap,
    );
    within(
        "vehicle_factory.detail.machine_cloth_mm.1",
        cl.into(),
        100,
        1900,
    );
    within(
        "vehicle_factory.detail.machine_cloth_mm.2",
        cb.into(),
        0,
        1000,
    );
    let (pb, pl) = c.power_plant.barrier_cloth_mm;
    within("power_plant.barrier_cloth_mm.0", pb.into(), 0, 5000);
    within("power_plant.barrier_cloth_mm.1", pl.into(), 100, 5000);
    let (fx0, fz0, fx1, fz1) = r.fallen_flag_mm;
    within(
        "radar.fallen_flag_mm.2",
        fx1.into(),
        i64::from(fx0) + 100,
        i64::from(fx0) + cap,
    );
    within(
        "radar.fallen_flag_mm.3",
        fz1.into(),
        i64::from(fz0) + 100,
        i64::from(fz0) + cap,
    );
    within("radar.fire_dish_mm.0", r.fire_dish_mm.0.into(), 0, 3000);
    within("radar.fire_dish_mm.1", r.fire_dish_mm.1.into(), -3000, 3000);
    within(
        "radar.radome_tip_permille",
        r.radome_tip_permille.into(),
        0,
        1000,
    );
    within(
        "radar.pedestal_tip_permille",
        r.pedestal_tip_permille.into(),
        100,
        1000,
    );
    within("radar.stripe_h_mm", r.stripe_h_mm.into(), 50, 400);
    within("radar.awning_mm.0", r.awning_mm.0.into(), 200, cap);
    for (i, t) in r.roof_tarps_mm.iter().enumerate() {
        within(
            &format!("radar.roof_tarps_mm[{i}] narrower side"),
            (t.2 - t.0).min(t.3 - t.1).into(),
            200,
            cap,
        );
        let on = t.0 >= r.bunker_x_mm.0 + r.chamfer_mm
            && t.2 <= r.bunker_x_mm.1 - r.chamfer_mm
            && t.1 >= r.bunker_z_mm.0 + r.chamfer_mm
            && t.3 <= r.bunker_z_mm.1 - r.chamfer_mm;
        if !on {
            extra.push(format!("radar.roof_tarps_mm[{i}] leaves the roof"));
        }
    }
    for (i, s) in r.stripes_mm.iter().enumerate() {
        within(
            &format!("radar.stripes_mm[{i}] length"),
            (s.1 - s.0).into(),
            200,
            cap,
        );
    }
    let hspan = i64::from(r.hut_x_mm.1 - r.hut_x_mm.0 + r.hut_overhang_mm);
    for (i, b) in r.band_patches.iter().enumerate() {
        within(
            &format!("radar.band_patches[{i}] arc"),
            (b.1 - b.0).into(),
            20,
            (cap * 1000 / hspan.max(1)).min(1000),
        );
    }
    inside("radar", "bunker", r.bunker_x_mm.0, r.bunker_z_mm.0);
    inside("radar", "bunker", r.bunker_x_mm.1, r.bunker_z_mm.1);
    inside("radar", "hut", r.hut_x_mm.0, r.hut_z_mm.0);
    inside("radar", "hut", r.hut_x_mm.1, r.hut_z_mm.1);
    inside("radar", "apron_mm", r.apron_mm.0.0, r.apron_mm.1.0);
    inside("radar", "apron_mm", r.apron_mm.0.1, r.apron_mm.1.1);
    let dr = r.dish.radius_mm;
    inside("radar", "dish", r.dish_at_mm.0 - dr, r.dish_at_mm.1 - dr);
    inside("radar", "dish", r.dish_at_mm.0 + dr, r.dish_at_mm.1 + dr);
    for &(x, z) in r
        .crates_mm
        .iter()
        .chain(&r.barrels_mm)
        .chain(&r.floods_mm)
        .chain(&r.pipes_at_mm)
        .chain([&r.flag_mm, &r.mast_at_mm, &r.fallen_dish_mm])
    {
        inside("radar", "a placed piece", x, z);
    }
    for &(x, z, _, _) in &r.sandbags_mm {
        inside("radar", "sandbags_mm", x, z);
    }
    // ---- The ore silo.
    let o = &c.ore_silo;
    within("ore_silo.silos_mm count", o.silos_mm.len() as i64, 2, 2);
    within(
        "ore_silo.ladder_silo",
        o.ladder_silo as i64,
        0,
        o.silos_mm.len() as i64 - 1,
    );
    within(
        "ore_silo.torn_silo",
        o.torn_silo as i64,
        0,
        o.silos_mm.len() as i64 - 1,
    );
    within("ore_silo.torn_permille", o.torn_permille.into(), 200, 900);
    within("ore_silo.bend_permille", o.bend_permille.into(), 100, 900);
    within("ore_silo.shed_h_mm", o.shed_h_mm.into(), 1800, 5000);
    within("ore_silo.roof_level_mm", o.roof_level_mm.into(), 1500, 6000);
    for (i, v) in [
        o.anchor_mm.0,
        o.anchor_mm.1,
        o.anchor_mm.2,
        o.anchor_mm.3,
        o.anchor_mm.4,
    ]
    .into_iter()
    .enumerate()
    {
        within(&format!("ore_silo.anchor_mm.{i}"), v.into(), 0, 2000);
    }
    within("ore_silo.shed_roof_mm.0", o.shed_roof_mm.0.into(), 0, 800);
    within("ore_silo.shed_roof_mm.1", o.shed_roof_mm.1.into(), 0, 2000);
    within("ore_silo.tarp_lift_mm", o.tarp_lift_mm.into(), 5, 200);
    within("ore_silo.cone_band_mm", o.cone_band_mm.into(), 100, cap);
    within(
        "ore_silo.cone_band_segs",
        o.cone_band_segs.into(),
        4,
        i64::from(c.yard.silo.sides.0),
    );
    within(
        "ore_silo.cloth_mm narrower side",
        o.cloth_mm.0.min(o.cloth_mm.1).into(),
        300,
        cap,
    );
    for (i, t) in o.roof_tarps_mm.iter().enumerate() {
        within(
            &format!("ore_silo.roof_tarps_mm[{i}] narrower side"),
            (t.2 - t.0).min(t.3 - t.1).into(),
            200,
            cap,
        );
        let on = t.0 >= o.shed_x_mm.0
            && t.2 <= o.shed_x_mm.1
            && t.1 >= o.shed_z_mm.0
            && t.3 <= o.shed_z_mm.1;
        if !on {
            extra.push(format!("ore_silo.roof_tarps_mm[{i}] leaves the roof"));
        }
    }
    for (i, h) in o.silo_holes.iter().enumerate() {
        if h.0 >= o.silos_mm.len() {
            extra.push(format!(
                "ore_silo.silo_holes[{i}] silo = {}: no such silo",
                h.0
            ));
        }
    }
    let (sr, ..) = o.silo_mm;
    let over = sr / 10;
    for &(x, z) in &o.silos_mm {
        inside("ore_silo", "silos_mm", x - sr - over, z - sr - over);
        inside("ore_silo", "silos_mm", x + sr + over, z + sr + over);
    }
    inside("ore_silo", "shed", o.shed_x_mm.0, o.shed_z_mm.0);
    inside("ore_silo", "shed", o.shed_x_mm.1, o.shed_z_mm.1);
    inside("ore_silo", "apron_mm", o.apron_mm.0.0, o.apron_mm.1.0);
    inside("ore_silo", "apron_mm", o.apron_mm.0.1, o.apron_mm.1.1);
    for &(x, z) in o
        .crates_mm
        .iter()
        .chain(&o.barrels_mm)
        .chain(&o.floods_mm)
        .chain([&o.flag_mm, &(o.tank_mm.0, o.tank_mm.1)])
    {
        inside("ore_silo", "a placed piece", x, z);
    }
    e.extend(extra);
    e.extend(outside);
    e
}
