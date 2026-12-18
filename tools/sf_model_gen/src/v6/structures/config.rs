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
    /// The building going up or broken down carries the record's aim divided by this (WP11.12l-4: was `/ 4` in code).
    pub build_aim_div: i32,
    /// The foundation's site furniture and the corner marks (WP11.12l-4: moved out of `states.rs`, files unchanged).
    pub site: Site,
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
    pub vehicle_factory: Factory,
    pub barracks: Barracks,
    pub refinery: Refinery,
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
        e.extend(check_l3(&c));
        e.extend(check_l4(&c));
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
    within("yard.silo.teeth", y.silo.teeth.into(), 0, 16);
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
