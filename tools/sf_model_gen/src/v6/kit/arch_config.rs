//! The numbers of the architecture and prop kit (WP11.12i), read from `assets/design/model_paint_arch.ron` (compiled in)
//! and range-checked when they load (PLAN section 5 rule 6: presentation data is data, not constants).
//!
//! * `materials`: the slots of every kit model: name, sRGB and the painter layer that paints the material.
//! * `layers`: the numbers of the painter layers (brick, plaster, planks, roof tile, corrugated metal, canvas,
//!   hessian, and from WP11.12l-1 concrete and plate), see `kit::arch_paint`.
//! * `pieces`: the level table: per piece the triangles it may have at level 0, 1, 2 (the decor budget, or the building
//!   budget for the assembled test house).
//! * `dims`: named whole numbers (millimetres unless the name says otherwise), the reference size of every piece.
//!
//! The *allowed ranges* are in code ([`DIMS`], [`Layers::check`]): a file that holds a number outside its range, a
//! missing name or an unknown one is refused with the name in the message.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::Deserialize;

use crate::kit::Mat;

/// The shipped file.
pub const ARCH_RON: &str = include_str!("../../../../../assets/design/model_paint_arch.ron");

/// The decor triangle budget per level (`tools/sf_asset_check/src/class.rs`, `Class::Decor`).
pub const DECOR_BUDGET: [usize; 3] = [1500, 500, 150];
/// The building triangle budget per level (`Class::Building`).
pub const BUILDING_BUDGET: [usize; 3] = [8000, 2400, 500];

type Rgb = [u8; 3];

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Brick {
    /// Height of one course including its mortar joint.
    pub course_mm: i32,
    /// Length of one brick including its joint.
    pub brick_mm: i32,
    pub mortar_mm: i32,
    pub mortar: Rgb,
    pub mortar_depth: i32,
    /// The soft edge of a brick next to a joint, and how dark it gets there.
    pub bevel_mm: i32,
    pub bevel_depth: i32,
    /// Per-brick tone and a second tint (some bricks burnt darker).
    pub tone_depth: i32,
    pub burnt_share: i32,
    pub burnt_depth: i32,
    pub stain_cell: i32,
    pub stain_depth: i32,
    pub dirt_mm: i32,
    pub dirt_depth: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Plaster {
    pub stain_cell: i32,
    pub stain_depth: i32,
    pub crack_cell: i32,
    pub crack_width: i32,
    pub crack_depth: i32,
    /// Where the plaster has fallen away and the brick shows: a noise over `patch_from` (per mille).
    pub patch_cell: i32,
    pub patch_from: i32,
    pub patch_colour: Rgb,
    pub patch_course_mm: i32,
    pub patch_brick_mm: i32,
    pub patch_edge_depth: i32,
    pub damp_mm: i32,
    pub damp_depth: i32,
    pub streak_cell: i32,
    pub streak_len: i32,
    pub streak_depth: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Planks {
    pub board_mm: i32,
    pub gap_mm: i32,
    pub gap_depth: i32,
    pub tone_depth: i32,
    pub grain_long: i32,
    pub grain_short: i32,
    pub grain_width: i32,
    pub grain_depth: i32,
    pub knot_cell: i32,
    pub knot_from: i32,
    pub knot_depth: i32,
    pub grey: Rgb,
    pub grey_cell: i32,
    pub grey_depth: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RoofTile {
    /// Distance between two rows of tiles measured down the slope, and the width of a tile.
    pub row_mm: i32,
    pub col_mm: i32,
    /// The dark lap under the lower edge of a row.
    pub lap_mm: i32,
    pub lap_depth: i32,
    pub joint_mm: i32,
    pub joint_depth: i32,
    pub tone_depth: i32,
    pub moss_cell: i32,
    pub moss_from: i32,
    pub moss_colour: Rgb,
    pub moss_depth: i32,
    pub stain_cell: i32,
    pub stain_depth: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Corrugated {
    /// Distance between two ribs, the width of one sheet, and how far two sheets lap.
    pub rib_mm: i32,
    pub rib_depth: i32,
    pub sheet_mm: i32,
    pub overlap_mm: i32,
    pub overlap_depth: i32,
    pub rust_cell: i32,
    pub rust_from: i32,
    pub rust_colour: Rgb,
    pub rust_depth: i32,
    pub streak_cell: i32,
    pub streak_len: i32,
    pub streak_depth: i32,
    pub bolt_mm: i32,
    /// Distance between two bolt heads down a rib.
    pub bolt_pitch_mm: i32,
    pub bolt_depth: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Canvas {
    pub weave_mm: i32,
    pub weave_depth: i32,
    pub panel_mm: i32,
    pub seam_mm: i32,
    pub seam_depth: i32,
    pub tone_cell: i32,
    pub tone_depth: i32,
    pub fade_depth: i32,
    pub dirt_mm: i32,
    pub dirt: Rgb,
    pub dirt_depth: i32,
    /// Folds and creases (WP11.12l-1): noise cells `fold_cell` across the cloth and `fold_len` down it; `fold_height`
    /// is how strongly a fold's flanks are lit and shaded (per mille), `fold_depth` how dark its creases get. Both 0:
    /// a flat cloth, as before.
    pub fold_cell: i32,
    pub fold_len: i32,
    pub fold_height: i32,
    pub fold_depth: i32,
}

/// Poured concrete in board-formed panels (WP11.12l-1): panel and lift joints, tie holes, tone, rain streaks, specks.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Concrete {
    /// A panel is `panel_mm` wide and a pour lift `lift_mm` high; the joint between two is `joint_mm` wide.
    pub panel_mm: i32,
    pub lift_mm: i32,
    pub joint_mm: i32,
    pub joint_depth: i32,
    /// Tone per panel, and the broad cloud over the whole wall.
    pub panel_depth: i32,
    pub tone_cell: i32,
    pub tone_depth: i32,
    /// Tie holes on a grid `tie_pitch_mm` apart, `tie_mm` across.
    pub tie_pitch_mm: i32,
    pub tie_mm: i32,
    pub tie_depth: i32,
    /// Rain streaks down the face: cells `streak_cell` wide and `streak_len` long.
    pub streak_cell: i32,
    pub streak_len: i32,
    pub streak_depth: i32,
    /// Aggregate specks above `speck_from` of a fine noise.
    pub speck_cell: i32,
    pub speck_from: i32,
    pub speck_depth: i32,
    pub damp_mm: i32,
    pub damp_depth: i32,
}

/// Riveted steel plate (WP11.12l-1): plates with seams, rivet rows, per-plate tone, rust, bright scuffs, rain streaks.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Plate {
    /// A plate is `plate_w` wide and `plate_h` high; the seam between two is `seam_mm` wide.
    pub plate_w: i32,
    pub plate_h: i32,
    pub seam_mm: i32,
    pub seam_depth: i32,
    pub tone_depth: i32,
    /// Rivets `rivet_mm` across, `rivet_pitch_mm` apart, in a row `rivet_off_mm` inside every seam.
    pub rivet_mm: i32,
    pub rivet_pitch_mm: i32,
    pub rivet_off_mm: i32,
    pub rivet_depth: i32,
    pub rust_cell: i32,
    pub rust_from: i32,
    pub rust_colour: Rgb,
    pub rust_depth: i32,
    /// Bright bare metal where the paint is scuffed.
    pub wear_cell: i32,
    pub wear_from: i32,
    pub wear_colour: Rgb,
    pub wear_depth: i32,
    pub streak_cell: i32,
    pub streak_len: i32,
    pub streak_depth: i32,
    pub dirt_mm: i32,
    pub dirt_depth: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Hessian {
    pub weave_mm: i32,
    pub weave_depth: i32,
    pub gap_depth: i32,
    pub blotch_cell: i32,
    pub blotch_from: i32,
    pub blotch_a: Rgb,
    pub blotch_b: Rgb,
    pub blotch_depth: i32,
    pub fray_cell: i32,
    pub fray_depth: i32,
    pub tone_cell: i32,
    pub tone_depth: i32,
}

/// The painter layers of the kit: the seven of WP11.12i and, from WP11.12l-1, concrete and plate.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Layers {
    pub brick: Brick,
    pub plaster: Plaster,
    pub planks: Planks,
    pub roof_tile: RoofTile,
    pub corrugated: Corrugated,
    pub canvas: Canvas,
    pub hessian: Hessian,
    pub concrete: Concrete,
    pub plate: Plate,
}

/// One range check: `name` of the field, the value, the inclusive range.
struct Chk<'a>(&'a mut Vec<String>, &'static str);

impl Chk<'_> {
    fn r(&mut self, name: &str, v: i32, lo: i32, hi: i32) {
        if !(lo..=hi).contains(&v) {
            self.0
                .push(format!("layers.{}.{name} = {v}: want {lo} to {hi}", self.1));
        }
    }
}

impl Layers {
    /// Every number inside its range, naming the ones that are not.
    pub fn check(&self) -> Vec<String> {
        let mut e = Vec::new();
        let b = &self.brick;
        let mut c = Chk(&mut e, "brick");
        c.r("course_mm", b.course_mm, 40, 120);
        c.r("brick_mm", b.brick_mm, 120, 320);
        c.r("mortar_mm", b.mortar_mm, 3, 20);
        c.r("mortar_depth", b.mortar_depth, 0, 1000);
        c.r("bevel_mm", b.bevel_mm, 0, 20);
        c.r("bevel_depth", b.bevel_depth, 0, 600);
        c.r("tone_depth", b.tone_depth, 0, 500);
        c.r("burnt_share", b.burnt_share, 0, 600);
        c.r("burnt_depth", b.burnt_depth, 0, 600);
        c.r("stain_cell", b.stain_cell, 100, 4000);
        c.r("stain_depth", b.stain_depth, 0, 500);
        c.r("dirt_mm", b.dirt_mm, 50, 2000);
        c.r("dirt_depth", b.dirt_depth, 0, 600);
        let p = &self.plaster;
        let mut c = Chk(&mut e, "plaster");
        c.r("stain_cell", p.stain_cell, 100, 4000);
        c.r("stain_depth", p.stain_depth, 0, 500);
        c.r("crack_cell", p.crack_cell, 50, 2000);
        c.r("crack_width", p.crack_width, 1, 60);
        c.r("crack_depth", p.crack_depth, 0, 800);
        c.r("patch_cell", p.patch_cell, 100, 3000);
        c.r("patch_from", p.patch_from, 400, 950);
        c.r("patch_course_mm", p.patch_course_mm, 40, 120);
        c.r("patch_brick_mm", p.patch_brick_mm, 120, 320);
        c.r("patch_edge_depth", p.patch_edge_depth, 0, 800);
        c.r("damp_mm", p.damp_mm, 50, 2000);
        c.r("damp_depth", p.damp_depth, 0, 600);
        c.r("streak_cell", p.streak_cell, 20, 1000);
        c.r("streak_len", p.streak_len, 200, 6000);
        c.r("streak_depth", p.streak_depth, 0, 500);
        let w = &self.planks;
        let mut c = Chk(&mut e, "planks");
        c.r("board_mm", w.board_mm, 60, 400);
        c.r("gap_mm", w.gap_mm, 1, 20);
        c.r("gap_depth", w.gap_depth, 0, 900);
        c.r("tone_depth", w.tone_depth, 0, 500);
        c.r("grain_long", w.grain_long, 100, 3000);
        c.r("grain_short", w.grain_short, 5, 200);
        c.r("grain_width", w.grain_width, 5, 200);
        c.r("grain_depth", w.grain_depth, 0, 600);
        c.r("knot_cell", w.knot_cell, 100, 2000);
        c.r("knot_from", w.knot_from, 600, 990);
        c.r("knot_depth", w.knot_depth, 0, 800);
        c.r("grey_cell", w.grey_cell, 100, 4000);
        c.r("grey_depth", w.grey_depth, 0, 900);
        let t = &self.roof_tile;
        let mut c = Chk(&mut e, "roof_tile");
        c.r("row_mm", t.row_mm, 100, 500);
        c.r("col_mm", t.col_mm, 100, 500);
        c.r("lap_mm", t.lap_mm, 5, 80);
        c.r("lap_depth", t.lap_depth, 0, 800);
        c.r("joint_mm", t.joint_mm, 2, 30);
        c.r("joint_depth", t.joint_depth, 0, 900);
        c.r("tone_depth", t.tone_depth, 0, 500);
        c.r("moss_cell", t.moss_cell, 100, 3000);
        c.r("moss_from", t.moss_from, 500, 990);
        c.r("moss_depth", t.moss_depth, 0, 800);
        c.r("stain_cell", t.stain_cell, 100, 4000);
        c.r("stain_depth", t.stain_depth, 0, 500);
        let m = &self.corrugated;
        let mut c = Chk(&mut e, "corrugated");
        c.r("rib_mm", m.rib_mm, 40, 200);
        c.r("rib_depth", m.rib_depth, 0, 700);
        c.r("sheet_mm", m.sheet_mm, 400, 1400);
        c.r("overlap_mm", m.overlap_mm, 20, 300);
        c.r("overlap_depth", m.overlap_depth, 0, 800);
        c.r("rust_cell", m.rust_cell, 50, 3000);
        c.r("rust_from", m.rust_from, 300, 950);
        c.r("rust_depth", m.rust_depth, 0, 1000);
        c.r("streak_cell", m.streak_cell, 10, 800);
        c.r("streak_len", m.streak_len, 200, 6000);
        c.r("streak_depth", m.streak_depth, 0, 800);
        c.r("bolt_mm", m.bolt_mm, 4, 40);
        c.r("bolt_pitch_mm", m.bolt_pitch_mm, 200, 1200);
        c.r("bolt_depth", m.bolt_depth, 0, 800);
        let v = &self.canvas;
        let mut c = Chk(&mut e, "canvas");
        c.r("weave_mm", v.weave_mm, 2, 30);
        c.r("weave_depth", v.weave_depth, 0, 400);
        c.r("panel_mm", v.panel_mm, 400, 2000);
        c.r("seam_mm", v.seam_mm, 2, 30);
        c.r("seam_depth", v.seam_depth, 0, 800);
        c.r("tone_cell", v.tone_cell, 50, 3000);
        c.r("tone_depth", v.tone_depth, 0, 500);
        c.r("fade_depth", v.fade_depth, 0, 600);
        c.r("dirt_mm", v.dirt_mm, 50, 2000);
        c.r("dirt_depth", v.dirt_depth, 0, 800);
        c.r("fold_cell", v.fold_cell, 40, 3000);
        c.r("fold_len", v.fold_len, 40, 4000);
        c.r("fold_height", v.fold_height, 0, 800);
        c.r("fold_depth", v.fold_depth, 0, 800);
        let h = &self.hessian;
        let mut c = Chk(&mut e, "hessian");
        c.r("weave_mm", h.weave_mm, 3, 40);
        c.r("weave_depth", h.weave_depth, 0, 600);
        c.r("gap_depth", h.gap_depth, 0, 800);
        c.r("blotch_cell", h.blotch_cell, 100, 3000);
        c.r("blotch_from", h.blotch_from, 300, 900);
        c.r("blotch_depth", h.blotch_depth, 0, 1000);
        c.r("fray_cell", h.fray_cell, 10, 500);
        c.r("fray_depth", h.fray_depth, 0, 600);
        c.r("tone_cell", h.tone_cell, 50, 3000);
        c.r("tone_depth", h.tone_depth, 0, 500);
        let n = &self.concrete;
        let mut c = Chk(&mut e, "concrete");
        c.r("panel_mm", n.panel_mm, 600, 6000);
        c.r("lift_mm", n.lift_mm, 400, 3000);
        c.r("joint_mm", n.joint_mm, 2, 30);
        c.r("joint_depth", n.joint_depth, 0, 900);
        c.r("panel_depth", n.panel_depth, 0, 400);
        c.r("tone_cell", n.tone_cell, 100, 4000);
        c.r("tone_depth", n.tone_depth, 0, 500);
        c.r("tie_pitch_mm", n.tie_pitch_mm, 200, 1500);
        c.r("tie_mm", n.tie_mm, 8, 80);
        c.r("tie_depth", n.tie_depth, 0, 800);
        c.r("streak_cell", n.streak_cell, 10, 800);
        c.r("streak_len", n.streak_len, 200, 6000);
        c.r("streak_depth", n.streak_depth, 0, 600);
        c.r("speck_cell", n.speck_cell, 8, 200);
        c.r("speck_from", n.speck_from, 500, 990);
        c.r("speck_depth", n.speck_depth, 0, 500);
        c.r("damp_mm", n.damp_mm, 50, 2000);
        c.r("damp_depth", n.damp_depth, 0, 600);
        let q = &self.plate;
        let mut c = Chk(&mut e, "plate");
        c.r("plate_w", q.plate_w, 400, 3000);
        c.r("plate_h", q.plate_h, 400, 3000);
        c.r("seam_mm", q.seam_mm, 2, 30);
        c.r("seam_depth", q.seam_depth, 0, 900);
        c.r("tone_depth", q.tone_depth, 0, 500);
        c.r("rivet_mm", q.rivet_mm, 6, 50);
        c.r("rivet_pitch_mm", q.rivet_pitch_mm, 40, 400);
        c.r("rivet_off_mm", q.rivet_off_mm, 10, 120);
        c.r("rivet_depth", q.rivet_depth, 0, 800);
        c.r("rust_cell", q.rust_cell, 50, 3000);
        c.r("rust_from", q.rust_from, 300, 950);
        c.r("rust_depth", q.rust_depth, 0, 1000);
        c.r("wear_cell", q.wear_cell, 20, 1000);
        c.r("wear_from", q.wear_from, 400, 950);
        c.r("wear_depth", q.wear_depth, 0, 800);
        c.r("streak_cell", q.streak_cell, 10, 800);
        c.r("streak_len", q.streak_len, 200, 6000);
        c.r("streak_depth", q.streak_depth, 0, 600);
        c.r("dirt_mm", q.dirt_mm, 50, 2000);
        c.r("dirt_depth", q.dirt_depth, 0, 800);
        e
    }
}

/// The painter layers a material can name.
pub const LAYER_NAMES: [&str; 11] = [
    "brick",
    "plaster",
    "planks",
    "roof_tile",
    "corrugated",
    "canvas",
    "hessian",
    "sacking",
    "concrete",
    "plate",
    "plain",
];

/// One material of the kit: name, colour, painter layer.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MaterialRow {
    pub name: String,
    pub srgb: Rgb,
    pub layer: String,
}

/// One row of the level table: a piece and the most triangles it may have at level 0, 1, 2.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PieceRow {
    pub name: String,
    /// `"decor"` or `"building"`: which budget of `class.rs` the piece has to fit (checked on load).
    pub class: String,
    pub tris: [usize; 3],
}

/// Every dimension of the file with the range it may be in (code, not data). `(name, low, high)`; the names say what
/// they are in `model_paint_arch.ron`.
pub const DIMS: &[(&str, i32, i32)] = &[
    // The pitched roof.
    ("roof.len", 2000, 12000),
    ("roof.span", 2000, 9000),
    ("roof.pitch", 250, 1000),
    ("roof.eave", 0, 800),
    ("roof.thick", 20, 200),
    ("roof.rows", 3, 14),
    ("roof.lap", 5, 80),
    ("roof.ridge_w", 60, 400),
    ("roof.ridge_h", 30, 250),
    ("roof.sheet_w", 500, 1400),
    ("roof.wave_segs", 2, 8),
    ("roof.wave_amp", 10, 80),
    ("roof.rafter", 40, 200),
    // The chimney.
    ("chimney.w", 300, 1400),
    ("chimney.d", 300, 1400),
    ("chimney.h", 600, 3000),
    ("chimney.corbel", 20, 150),
    ("chimney.cap_h", 40, 200),
    ("chimney.pot_r", 40, 200),
    ("chimney.pot_h", 100, 600),
    // The dormer.
    ("dormer.w", 700, 2000),
    ("dormer.h", 700, 2000),
    ("dormer.depth", 500, 2000),
    ("dormer.pitch", 300, 1000),
    ("dormer.eave", 0, 400),
    // A wall with openings.
    ("wall.len", 1500, 12000),
    ("wall.h", 1800, 6000),
    ("wall.thick", 150, 600),
    ("window.w", 500, 1600),
    ("window.h", 700, 2200),
    ("window.sill", 400, 1400),
    ("window.frame_w", 30, 160),
    ("window.proud", 10, 100),
    ("window.glass_set", 20, 200),
    ("window.bar", 10, 60),
    ("window.shutter_t", 15, 60),
    ("window.sill_h", 20, 100),
    ("door.w", 700, 1600),
    ("door.h", 1700, 2600),
    ("door.leaf_t", 30, 120),
    ("door.set", 20, 300),
    ("door.step_h", 20, 250),
    ("door.step_d", 150, 700),
    // The barn doors.
    ("barn.w", 2400, 6000),
    ("barn.h", 2200, 4500),
    ("barn.leaf_t", 40, 150),
    ("barn.post", 150, 400),
    ("barn.brace", 60, 200),
    ("barn.slide", 0, 2000),
    ("barn.rail", 80, 250),
    // The timber frame.
    ("frame.len", 1500, 12000),
    ("frame.h", 1800, 6000),
    ("frame.bays", 2, 10),
    ("frame.post", 80, 300),
    ("frame.infill_set", 10, 100),
    ("frame.thick", 120, 400),
    // Sandbags.
    ("sandbag.len", 400, 1200),
    ("sandbag.h", 150, 400),
    ("sandbag.w", 250, 600),
    ("sandbag.step", 120, 350),
    ("sandbag.run", 1200, 8000),
    ("sandbag.courses", 1, 6),
    ("sandbag.rings", 2, 5),
    ("sandbag.segs", 4, 10),
    ("sandbag.jitter", 20, 250),
    // The camo net.
    ("net.w", 2000, 10000),
    ("net.d", 2000, 10000),
    ("net.h", 1500, 4500),
    ("net.sag", 50, 900),
    ("net.nx", 2, 12),
    ("net.nz", 2, 12),
    ("net.thick", 5, 60),
    ("net.scallop", 0, 400),
    ("net.pole_r", 30, 150),
    // Tents and tarps.
    ("tent.len", 2000, 8000),
    ("tent.w", 1600, 6000),
    ("tent.h", 1200, 3500),
    ("tent.sag", 0, 300),
    ("tent.rope_r", 6, 30),
    ("tent.flap", 0, 800),
    ("tarp.w", 2000, 8000),
    ("tarp.d", 1500, 6000),
    ("tarp.hi", 1500, 3500),
    ("tarp.lo", 800, 2400),
    ("tarp.sag", 20, 500),
    ("tarp.pole_r", 20, 100),
    ("tarp.n", 2, 8),
    // Barbed wire.
    ("wire.posts", 2, 8),
    ("wire.span", 1200, 4000),
    ("wire.h", 700, 1800),
    ("wire.strands", 2, 5),
    ("wire.post_r", 30, 90),
    ("wire.strand_r", 5, 20),
    ("wire.sag", 0, 200),
    // Crates, pallets, barrels.
    ("crate.w", 400, 1200),
    ("crate.h", 300, 900),
    ("crate.d", 400, 900),
    ("crate.slat", 15, 60),
    ("pallet.w", 800, 1400),
    ("pallet.d", 800, 1400),
    ("pallet.h", 100, 200),
    ("pallet.board", 70, 160),
    ("pallet.stack", 1, 6),
    ("barrel.r", 200, 400),
    ("barrel.h", 600, 1100),
    ("barrel.hoop", 15, 60),
    // Poles and masts.
    ("flood.h", 4000, 10000),
    ("flood.r", 60, 200),
    ("flood.arm", 300, 1200),
    ("flood.lamp_w", 300, 700),
    ("flood.lamp_h", 250, 600),
    ("mast.h", 6000, 24000),
    ("mast.base", 800, 3000),
    ("mast.top", 300, 1200),
    ("mast.bays", 3, 10),
    ("mast.leg_r", 30, 120),
    ("mast.bar_r", 15, 60),
    ("pole.h", 4000, 9000),
    ("pole.r", 60, 200),
    ("pole.arms", 1, 3),
    ("pole.arm_len", 800, 2000),
    ("pole.insulator_h", 60, 200),
    // The demo sheets (`--kit-demo`): the side of their texture.
    ("demo.side", 256, 1024),
];

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchConfig {
    pub materials: Vec<MaterialRow>,
    pub layers: Layers,
    pub pieces: Vec<PieceRow>,
    pub dims: BTreeMap<String, i32>,
    #[serde(skip)]
    used: RefCell<BTreeSet<String>>,
}

impl ArchConfig {
    /// Parse and check a file.
    ///
    /// # Errors
    /// Text naming every field that is wrong.
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: ArchConfig = ron::from_str(text).map_err(|e| e.to_string())?;
        let mut e = c.layers.check();
        if c.materials.is_empty() || c.materials.len() > 40 {
            e.push(format!(
                "materials: {} slots, want 1 to 40",
                c.materials.len()
            ));
        }
        for (i, m) in c.materials.iter().enumerate() {
            if m.name.is_empty() || c.materials[..i].iter().any(|o| o.name == m.name) {
                e.push(format!("materials[{i}]: name `{}` empty or twice", m.name));
            }
            if !LAYER_NAMES.contains(&m.layer.as_str()) {
                e.push(format!(
                    "materials[{i}] `{}`: layer `{}` is none of {LAYER_NAMES:?}",
                    m.name, m.layer
                ));
            }
        }
        for (i, p) in c.pieces.iter().enumerate() {
            let cap = match p.class.as_str() {
                "decor" => DECOR_BUDGET,
                "building" => BUILDING_BUDGET,
                other => {
                    e.push(format!("pieces[{i}] `{}`: class `{other}`", p.name));
                    continue;
                }
            };
            if c.pieces[..i].iter().any(|o| o.name == p.name) {
                e.push(format!("pieces[{i}]: `{}` twice", p.name));
            }
            if p.tris[0] == 0 || p.tris[1] > p.tris[0] || p.tris[2] > p.tris[1] {
                e.push(format!(
                    "pieces[{i}] `{}`: {:?} must fall from level to level and not be 0",
                    p.name, p.tris
                ));
            }
            if (0..3).any(|l| p.tris[l] > cap[l]) {
                e.push(format!(
                    "pieces[{i}] `{}`: {:?} is over the {} budget {cap:?}",
                    p.name, p.tris, p.class
                ));
            }
        }
        for (name, lo, hi) in DIMS {
            match c.dims.get(*name) {
                None => e.push(format!("dims.{name} is missing")),
                Some(v) if !(*lo..=*hi).contains(v) => {
                    e.push(format!("dims.{name} = {v}: want {lo} to {hi}"));
                }
                Some(_) => {}
            }
        }
        for k in c.dims.keys() {
            if !DIMS.iter().any(|(n, ..)| n == k) {
                e.push(format!("dims.{k} is not a name of the kit"));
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
        Self::parse(ARCH_RON).unwrap_or_else(|e| panic!("assets/design/model_paint_arch.ron: {e}"))
    }

    /// The painter layers of the shipped file, parsed once (the painter reads them for every texel).
    pub fn shipped_layers() -> &'static Layers {
        static L: OnceLock<Layers> = OnceLock::new();
        L.get_or_init(|| Self::shipped().layers)
    }

    /// The material rows of the shipped file, parsed once (the painter looks a material up by name).
    pub fn shipped_layers_materials() -> &'static [MaterialRow] {
        static M: OnceLock<Vec<MaterialRow>> = OnceLock::new();
        M.get_or_init(|| Self::shipped().materials)
    }

    /// A dimension by name; remembered as used.
    ///
    /// # Panics
    /// When the file has no such name.
    pub fn d(&self, key: &str) -> i32 {
        self.used.borrow_mut().insert(key.to_owned());
        *self
            .dims
            .get(key)
            .unwrap_or_else(|| panic!("model_paint_arch.ron: dims.{key} is missing"))
    }

    /// The dimension names the file has and no piece asked for since the config was made.
    pub fn unused(&self) -> Vec<String> {
        let used = self.used.borrow();
        self.dims
            .keys()
            .filter(|k| !used.contains(*k))
            .cloned()
            .collect()
    }

    /// The slot of the material `name`.
    ///
    /// # Panics
    /// When there is none.
    pub fn mat(&self, name: &str) -> Mat {
        let i = self
            .materials
            .iter()
            .position(|m| m.name == name)
            .unwrap_or_else(|| panic!("model_paint_arch.ron: no material `{name}`"));
        Mat(i as u8)
    }

    /// The triangle row of a piece.
    pub fn piece(&self, name: &str) -> Option<&PieceRow> {
        self.pieces.iter().find(|p| p.name == name)
    }
}
