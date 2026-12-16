//! Armour: plates with bevels, cut and sloped plates, skirt panels, the cast turret and its mantlet, the muzzle
//! brake, headlights and the engine grille. Plates are boxes from `lo` to `hi` in the frame of the part they
//! sit on.

use super::config::VehicleConfig;
use super::plain_box;
use crate::kit::{
    Lod, Mat, Mesh, P, RECESS, bevel_box, chamfer_rect, cuboid, extrude_z1, lathe_x, loft,
    seam_top, shifted,
};
use crate::palette::slot::{ACCENT, METAL, PAINT, PAINT2};
use crate::units::Style;

/// An armour plate from `lo` to `hi`, its vertical and top edges bevelled (the kit's bevel widened by the
/// level rule); a plain box at level 2.
pub fn armour_plate(k: &VehicleConfig, lod: Lod, lo: P, hi: P, mat: Mat) -> Mesh {
    if !k.rule("armour_plate").on(lod) {
        return Mesh::new();
    }
    if lod.has(1) {
        bevel_box(lo, hi, lod.bevel(k.plates.bevel_mm), mat, mat)
    } else {
        plain_box(lo, hi, mat)
    }
}

/// A flat plate whose front (`+X`) corners are cut off by `cut` (a plate that wraps a corner of the hull).
pub fn cut_plate(k: &VehicleConfig, lod: Lod, lo: P, hi: P, cut: i32, mat: Mat) -> Mesh {
    if !k.rule("cut_plate").on(lod) {
        return Mesh::new();
    }
    let (hx, hz) = ((hi[0] - lo[0]) / 2, (hi[2] - lo[2]) / 2);
    let c = cut.min(hz - 10).min(hx - 10);
    let outline = vec![
        [hx, -hz + c],
        [hx, hz - c],
        [hx - c, hz],
        [-hx, hz],
        [-hx, -hz],
        [hx - c, -hz],
    ];
    loft(
        &[(outline.clone(), lo[1]), (outline, hi[1])],
        &[mat],
        Some(mat),
        Some(mat),
    )
    .moved([lo[0] + hx, 0, lo[2] + hz])
}

/// A sloped plate: a wedge in side view, `hi[1] - lo[1]` high at the rear (`lo[0]`) falling to a thin edge
/// at the front (`hi[0]`), across `lo[2]` to `hi[2]`: the appliqué on a glacis.
pub fn sloped_plate(k: &VehicleConfig, lod: Lod, lo: P, hi: P, mat: Mat) -> Mesh {
    if !k.rule("sloped_plate").on(lod) {
        return Mesh::new();
    }
    let edge = k.plates.skirt_mm.min(hi[1] - lo[1]);
    let side = [
        [lo[0], lo[1]],
        [hi[0], lo[1]],
        [hi[0], lo[1] + edge],
        [lo[0], hi[1]],
    ];
    extrude_z1(&side, lo[2], hi[2], mat)
}

/// A skirt panel hanging along the track: a thin plain box.
pub fn skirt_panel(k: &VehicleConfig, lod: Lod, lo: P, hi: P, mat: Mat) -> Mesh {
    if !k.rule("skirt_panel").on(lod) {
        return Mesh::new();
    }
    plain_box(lo, hi, mat)
}

/// The height of the turret roof above the turret ring: Meridian's cast turret is the taller, Veyran's
/// faceted one sits lower (as in the concept art).
pub const fn roof_height(style: Style) -> i32 {
    match style {
        Style::Round => 950,
        Style::Angular => 880,
    }
}

/// The wall of the turret on the `+Z` side as `(height, half width)` points from the ring up to the roof (the
/// shell's rings; the recipe lays the team flank panels along it). The `Z` of a point is the wall's centre
/// line: for the faceted turret the flat side between its two corner cuts.
pub fn turret_wall(style: Style) -> Vec<(i32, i32)> {
    match style {
        Style::Round => vec![(330, 1200), (700, 1080), (roof_height(style), 840)],
        Style::Angular => vec![
            (380, 1180),
            (640, 1120),
            (780, 950),
            (roof_height(style), 780),
        ],
    }
}

/// An eight-sided faceted outline (Veyran's turret): back at `-hx` with its two corners cut by `cut`, the sides
/// run to `fx`, the nose to `fx + nose` (narrower by half). A wedge with more facets.
pub fn facets(hx: i32, fx: i32, nose: i32, hz: i32, cut: i32) -> Vec<[i32; 2]> {
    vec![
        [-hx, -hz + cut],
        [-hx + cut, -hz],
        [fx, -hz],
        [fx + nose, -hz / 2],
        [fx + nose, hz / 2],
        [fx, hz],
        [-hx + cut, hz],
        [-hx, hz - cut],
    ]
}

/// The outlines of the turret roof for a style: the outer edge of the team band, its inner edge and the roof
/// height, in the turret frame (the same shift as the shell).
pub fn turret_roof(style: Style) -> (Vec<[i32; 2]>, Vec<[i32; 2]>, i32) {
    match style {
        Style::Round => (
            shifted(&chamfer_rect(1090, 800, 320), 150, 0),
            shifted(&chamfer_rect(680, 400, 160), 150, 0),
            roof_height(style),
        ),
        Style::Angular => (
            facets(900, 260, 460, 720, 190),
            facets(400, 60, 150, 260, 50),
            roof_height(style),
        ),
    }
}

/// The cast turret shell: a rounded cast form for Meridian, a faceted wedge for Veyran, from `Y = 0` up to
/// the roof, centred on the turret ring and reaching forward; the roof is flat paint (the recipe lays the team
/// band on it). Level 2 keeps the bottom and top rings only.
pub fn cast_turret(k: &VehicleConfig, lod: Lod, style: Style) -> Mesh {
    if !k.rule("cast_turret").on(lod) {
        return Mesh::new();
    }
    let c = |v: i32| lod.bevel(v);
    let rings: Vec<(Vec<[i32; 2]>, i32)> = match style {
        Style::Round => vec![
            (shifted(&chamfer_rect(1450, 1100, c(420)), 150, 0), 0),
            (shifted(&chamfer_rect(1560, 1200, c(450)), 150, 0), 330),
            (shifted(&chamfer_rect(1440, 1080, c(430)), 150, 0), 700),
            (
                shifted(&chamfer_rect(1130, 840, c(330)), 150, 0),
                roof_height(style),
            ),
        ],
        Style::Angular => vec![
            (facets(1250, 650, 850, 1100, 300), 0),
            (facets(1300, 600, 800, 1180, 330), 380),
            (facets(1250, 520, 720, 1120, 300), 640),
            (facets(1100, 420, 600, 950, 250), 780),
            (facets(950, 300, 500, 780, 200), roof_height(style)),
        ],
    };
    let rings: Vec<_> = if lod.has(1) {
        rings
    } else {
        vec![rings[0].clone(), rings[rings.len() - 1].clone()]
    };
    let bands = vec![PAINT; rings.len() - 1];
    loft(&rings, &bands, Some(PAINT), None)
}

/// The gun mantlet in the barrel frame (the origin is the pivot, the barrel axis `Y = 0`): a rounded block for
/// Meridian, a flat-faced block with a dark slot for Veyran.
pub fn mantlet(k: &VehicleConfig, lod: Lod, style: Style) -> Mesh {
    if !k.rule("mantlet").on(lod) {
        return Mesh::new();
    }
    match style {
        Style::Round => bevel_box(
            [-60, -250, -780],
            [330, 250, 780],
            lod.bevel(k.plates.bevel_mm * 3),
            PAINT2,
            PAINT2,
        )
        .moved([0, 0, 0]),
        Style::Angular => {
            let mut m = plain_box([-60, -260, -820], [380, 300, 820], PAINT2);
            if lod.has(0) {
                m.add(cuboid([381, -60, -620], [400, 100, 620], PAINT2).toned(RECESS));
            }
            m
        }
    }
}

/// A muzzle brake of barrel radius `radius`, `len` long, along `+X` from the barrel's end: a baffle of two
/// rings. Level 0 only.
pub fn muzzle_brake(k: &VehicleConfig, lod: Lod, radius: i32, len: i32) -> Mesh {
    let rule = k.rule("muzzle_brake");
    if !rule.on(lod) {
        return Mesh::new();
    }
    lathe_x(
        &[
            (radius + 25, 0),
            (radius + 45, 30),
            (radius + 45, len),
            (radius + 20, len + 20),
        ],
        rule.segs_at(lod),
        &[METAL],
        Some(METAL),
        None,
    )
}

/// A headlight: a metal housing with a lens on its front face (`+X`), the housing's low corner at `at`.
pub fn headlight(k: &VehicleConfig, lod: Lod, at: P) -> Mesh {
    if !k.rule("headlight").on(lod) {
        return Mesh::new();
    }
    let (x, y, z) = k.plates.headlight_mm;
    let mut m = plain_box(at, [at[0] + x, at[1] + y, at[2] + z], METAL);
    m.add(plain_box(
        [at[0] + x, at[1] + y / 6, at[2] + z / 8],
        [at[0] + x + 14, at[1] + y * 5 / 6, at[2] + z * 7 / 8],
        ACCENT,
    ));
    m
}

/// The engine grille on the deck: a recessed plate of `size` (X, Z) with `bars` louvres across it (`Z`
/// direction), the plate's low corner at `at`.
pub fn grille(k: &VehicleConfig, lod: Lod, at: P, size: (i32, i32), bars: i32) -> Mesh {
    if !k.rule("grille").on(lod) {
        return Mesh::new();
    }
    let bar = k.plates.grille_bar_mm;
    let mut m = plain_box(at, [at[0] + size.0, at[1] + 16, at[2] + size.1], METAL).toned(RECESS);
    for i in 0..bars {
        let x = at[0] + size.0 * (2 * i + 1) / (2 * bars) - bar / 2;
        m.add(seam_top(
            [x + bar / 2, at[1] + 16, at[2] + 30],
            [x + bar / 2, at[1] + 16, at[2] + size.1 - 30],
            bar,
            26,
            METAL,
        ));
    }
    m
}
