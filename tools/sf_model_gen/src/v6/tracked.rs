//! The light tanks, the siege artillery and the harvesters of set v6 (WP11.12j2), built from the vehicle kit
//! (`v6/kit`) after the concept art, for both factions: Meridian is a sand with light blotches under rounded
//! castings, Veyran a light steel under flat facets. Like the heavy tank (`v6/heavy_tank.rs`) every one has road
//! wheels that stand free under a fender lip with a short skirt, brown stowage, thin worn team stripes (no panel
//! over 1.2 m, G-C1) and the node tree of its set v5 twin (`hull` > `turret` > `barrel` > `muzzle`; the harvester's
//! `turret` and `barrel` are empty, and beside them hangs `load`, the ore in its bin, `v6/load.rs`).
//!
//! The recipes say where a piece sits; the barrel profiles, the stripe layouts and the size of the running gear are
//! in `assets/design/model_paint_vehicle.ron` (`units`, by stem). Written from `assets/design/sheets/<stem>.ron`,
//! which are read off the concept images; `tests/design_sheets.rs` holds each model to its sheet.

use super::heavy_tank::flank_stripes;
use super::kit::running_gear::{self as gear, TrackLayout};
use super::kit::{VehicleConfig, plain_box, plates, stowage};
use crate::kit::{
    Lod, Mesh, Model, Node, P, bevel_box, chamfer_rect, cuboid, extrude_z1, frame, hatch, lathe_x,
    lathe_z, loft, railing, shifted,
};
use crate::models::{both_sides, team_strip, wedge};
use crate::palette::{Palette, slot::*};
use crate::units::{Style, ring};

/// The three kinds this module builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    LightTank,
    SiegeArtillery,
    Harvester,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::LightTank, Kind::SiegeArtillery, Kind::Harvester];

    /// The role in the file stem (`<faction>_<role>`).
    pub fn role(self) -> &'static str {
        match self {
            Kind::LightTank => "light_tank",
            Kind::SiegeArtillery => "siege_artillery",
            Kind::Harvester => "harvester",
        }
    }
}

/// The six stems, Meridian first within each kind.
pub const STEMS: [&str; 6] = [
    "meridian_light_tank",
    "veyran_light_tank",
    "meridian_siege_artillery",
    "veyran_siege_artillery",
    "meridian_harvester",
    "veyran_harvester",
];

/// The kind and style of a stem of [`STEMS`], `None` for any other model.
pub fn parts_of(stem: &str) -> Option<(Kind, Style)> {
    let (faction, role) = stem.split_once('_')?;
    let style = match faction {
        "meridian" => Style::Round,
        "veyran" => Style::Angular,
        _ => return None,
    };
    Kind::ALL
        .into_iter()
        .find(|k| k.role() == role)
        .map(|k| (k, style))
}

/// The model of `kind` in `style`.
pub fn model(kind: Kind, style: Style) -> Model {
    let k = VehicleConfig::shipped();
    let pal = Palette::shipped();
    let stem = format!("{}_{}", style.faction(), kind.role());
    let look = k.unit(&stem).clone();
    let g = geared(&k, look.gear_permille);
    let mut materials = pal.materials_with_stowage(style.faction());
    if kind == Kind::Harvester {
        materials.extend(super::load::materials(&k.load, super::load::stone_color()));
    }
    Model::new(&stem, materials, |lod| match kind {
        Kind::LightTank => light_tank(&k, &g, &look, style, lod),
        Kind::SiegeArtillery => siege_artillery(&k, &g, &look, style, lod),
        Kind::Harvester => harvester(&k, &g, &look, style, lod),
    })
}

/// The painted vehicle: the model painted with the shipped painter config and the kit's vehicle layers.
pub fn vehicle(kind: Kind, style: Style) -> crate::Vehicle {
    let kit = VehicleConfig::shipped();
    let model = model(kind, style);
    let cfg = crate::paint::Config::shipped()
        .for_model(&model.stem)
        .with_vehicle_look(&model.stem, kit.paint);
    let painted = crate::paint::paint_named(&model, &cfg, &model.stem);
    crate::Vehicle { model, painted }
}

/// The kit with its running gear scaled to `permille` of its size (the track's thickness stays).
pub fn geared(k: &VehicleConfig, permille: i32) -> VehicleConfig {
    let s = |v: i32| (v * permille / 1000).max(1);
    let mut g = k.clone();
    let w = &mut g.gear.road_wheel;
    for v in [
        &mut w.radius_mm,
        &mut w.width_mm,
        &mut w.rim_mm,
        &mut w.hub_radius_mm,
        &mut w.hub_height_mm,
    ] {
        *v = s(*v);
    }
    let p = &mut g.gear.sprocket;
    for v in [
        &mut p.radius_mm,
        &mut p.width_mm,
        &mut p.dish_mm,
        &mut p.tooth_mm,
    ] {
        *v = s(*v);
    }
    for w in [&mut g.gear.idler, &mut g.gear.return_roller] {
        w.radius_mm = s(w.radius_mm);
        w.width_mm = s(w.width_mm);
    }
    g
}

/// Where the running gear of one side sits.
struct Chassis {
    sprocket_x: i32,
    idler_x: i32,
    wheel_x0: i32,
    wheel_step: i32,
    wheels: i32,
    /// The track band's span in `Z`; the wheels stand on its outer face.
    band: (i32, i32),
    /// The span of the top run a skirt covers (no shoes there).
    covered: (i32, i32),
}

/// Everything of one side (`+Z`) below the deck: the track and its wheels. `g` is the geared kit.
fn side(g: &VehicleConfig, lod: Lod, c: &Chassis) -> Mesh {
    let t = g.gear.track.thickness_mm;
    let (s, i) = (g.gear.sprocket.radius_mm, g.gear.idler.radius_mm);
    let l = TrackLayout {
        rear: (c.sprocket_x, t + s, s),
        front: (c.idler_x, t + i, i),
        z0: c.band.0,
        z1: c.band.1,
        covered: c.covered,
    };
    let mut m = gear::track_run(g, lod, &l);
    m.add(gear::track_shoes(g, lod, &l));
    let z = c.band.1;
    for n in 0..c.wheels {
        m.add(gear::road_wheel(g, lod).moved([
            c.wheel_x0 + n * c.wheel_step,
            t + g.gear.road_wheel.radius_mm,
            z,
        ]));
    }
    m.add(gear::sprocket(g, lod).moved([l.rear.0, l.rear.1, z]));
    m.add(gear::idler(g, lod).moved([l.front.0, l.front.1, z]));
    m
}

/// A row of skirt panels (one plain panel in the far levels) from `x.0` to `x.1`, `y` high, at `z`.
fn skirts(k: &VehicleConfig, lod: Lod, x: (i32, i32), y: (i32, i32), z: i32, panels: i32) -> Mesh {
    let t = k.plates.skirt_mm;
    let mut m = Mesh::new();
    if lod.has(0) {
        let gap = k.plates.skirt_gap_mm;
        let w = (x.1 - x.0 - (panels - 1) * gap) / panels;
        for i in 0..panels {
            let x0 = x.0 + i * (w + gap);
            m.add(plates::skirt_panel(
                k,
                lod,
                [x0, y.0, z],
                [x0 + w, y.1, z + t],
                PAINT,
            ));
        }
    } else {
        m.add(plates::skirt_panel(
            k,
            lod,
            [x.0, y.0, z],
            [x.1, y.1, z + t],
            PAINT,
        ));
    }
    m
}

/// The lower body of a tracked vehicle: a narrow body between the tracks, a fender lip that overhangs them and a
/// deck. Rounded for Meridian, a wedge for Veyran (`ring`).
struct Body {
    back: i32,
    front: i32,
    floor: i32,
    low_hz: i32,
    lip_hz: i32,
    lip_out: i32,
    lip_y: (i32, i32),
    deck: i32,
    deck_hz: i32,
    /// The deck ring's front for Meridian and for Veyran.
    deck_front: (i32, i32),
}

fn body(k: &VehicleConfig, style: Style, lod: Lod, b: &Body) -> Mesh {
    let c = |v: i32| lod.bevel(v);
    let glacis = if style == Style::Round {
        b.deck_front.0
    } else {
        b.deck_front.1
    };
    let mut rings = vec![
        (
            ring(style, b.back - 100, b.front - 100, b.low_hz, c(120)),
            b.floor,
        ),
        (
            ring(style, b.back - 50, b.front - 50, b.low_hz, c(120)),
            b.lip_y.0 - 40,
        ),
        (ring(style, b.back, b.front, b.lip_hz, c(200)), b.lip_y.0),
        (ring(style, b.back, b.front, b.lip_hz, c(200)), b.lip_y.1),
        (ring(style, b.back - 100, glacis, b.deck_hz, c(260)), b.deck),
    ];
    if !lod.has(1) {
        rings = vec![rings[0].clone(), rings[2].clone(), rings[4].clone()];
        rings[0].1 = 0;
    }
    let bands = vec![PAINT; rings.len() - 1];
    let mut m = loft(&rings, &bands, Some(PAINT), None);
    let nose = (b.back + b.front) / 6;
    let lip_x1 = if style == Style::Round {
        b.front - 150
    } else {
        b.front - nose
    };
    m.add(both_sides(plates::skirt_panel(
        k,
        lod,
        [-(b.back - 100), b.lip_y.0 - 25, b.lip_hz],
        [lip_x1, b.lip_y.1, b.lip_out],
        PAINT,
    )));
    m
}

/// Reverse every triangle's winding: a solid seen from inside (the inner walls of an open bin).
pub(super) fn flipped(mut m: Mesh) -> Mesh {
    for t in &mut m.tris {
        t.v.swap(1, 2);
    }
    m
}

/// A turret or casemate shell of rings: the rings and the wall `(height, half width)` points the flank stripes
/// follow, and the roof height.
pub(super) struct Shell {
    pub(super) rings: Vec<(Vec<[i32; 2]>, i32)>,
    wall: Vec<(i32, i32)>,
    pub(super) roof: i32,
}

/// The barrel of a look: the lathe of its profile, with the muzzle brake when it has one, in the barrel frame.
pub(super) fn barrel_mesh(
    k: &VehicleConfig,
    look: &super::kit::config::UnitLook,
    lod: Lod,
) -> Mesh {
    let end = look.barrel.last().map_or(0, |p| p.1);
    let mut m = if lod.has(0) {
        lathe_x(
            &look.barrel,
            lod.segs(look.barrel_segs),
            &[METAL],
            None,
            None,
        )
    } else {
        let r = look.barrel.iter().map(|p| p.0).max().unwrap_or(100);
        lathe_x(
            &[(r, 0), (r, end)],
            lod.segs(16),
            &[METAL],
            Some(METAL),
            None,
        )
    };
    if look.brake.1 > 0 {
        m.add(plates::muzzle_brake(k, lod, look.brake.0, look.brake.1).moved([end, 0, 0]));
    }
    m
}

// ---- Small parts -------------------------------------------------------------------------

/// A tinted glass pane: Meridian's accent slot is a dark blue-grey glass; Veyran's accent is crimson, so its panes
/// are the steel paint darkened to a blue-grey.
pub(super) fn pane(style: Style, lo: P, hi: P) -> Mesh {
    match style {
        Style::Round => plain_box(lo, hi, ACCENT),
        Style::Angular => plain_box(lo, hi, PAINT).toned(520),
    }
}

/// A window facing `+X` on a wall at `x`: a metal frame (level 0) round a glass pane (levels 0 and 1).
pub(super) fn window_x(style: Style, lod: Lod, x: i32, y: (i32, i32), z: (i32, i32)) -> Mesh {
    let mut m = Mesh::new();
    if lod.has(0) {
        m.add(plain_box(
            [x - 4, y.0 - 30, z.0 - 30],
            [x + 8, y.1 + 30, z.1 + 30],
            METAL,
        ));
    }
    if lod.has(1) {
        m.add(pane(style, [x + 8, y.0, z.0], [x + 20, y.1, z.1]));
    }
    m
}

/// A window facing `+Z` on a wall at `z` (the right side; mirror it for the left).
pub(super) fn window_z(style: Style, lod: Lod, z: i32, x: (i32, i32), y: (i32, i32)) -> Mesh {
    let mut m = Mesh::new();
    if lod.has(0) {
        m.add(plain_box(
            [x.0 - 30, y.0 - 30, z - 4],
            [x.1 + 30, y.1 + 30, z + 8],
            METAL,
        ));
    }
    if lod.has(1) {
        m.add(pane(style, [x.0, y.0, z + 8], [x.1, y.1, z + 20]));
    }
    m
}

/// A tow cable along `X` from `x0` to `x1` with a metal eye at each end. Level 0 only.
pub(super) fn cable(lod: Lod, x0: i32, x1: i32, y: i32, z: i32) -> Mesh {
    let mut m = Mesh::new();
    if !lod.has(0) {
        return m;
    }
    m.add(lathe_x(&[(24, 0), (24, x1 - x0)], 4, &[METAL], Some(METAL), None).moved([x0, y, z]));
    for x in [x0 - 40, x1] {
        m.add(plain_box(
            [x, y - 50, z - 50],
            [x + 40, y + 50, z + 50],
            METAL,
        ));
    }
    m
}

/// The side band of a look: one diagonal band on the outer face (`z`, 12 mm proud) of the skirt between `y.0` and
/// `y.1`, on the right side (mirror it). `(x0, width, slant)` are the look's numbers; width 0 draws none.
/// Levels 0 and 1.
pub(super) fn side_band(lod: Lod, band: (i32, i32, i32), y: (i32, i32), z: i32) -> Mesh {
    let (x0, w, slant) = band;
    if w == 0 || !lod.has(1) {
        return Mesh::new();
    }
    crate::kit::extrude_z1(
        &[
            [x0, y.0],
            [x0 + w, y.0],
            [x0 + w + slant, y.1],
            [x0 + slant, y.1],
        ],
        z,
        z + 12,
        TEAM,
    )
}

/// The glacis band: a strip across the sloped plate of `sloped_plate(lo, hi)` between `x.0` and `x.1`, following
/// its slope, 14 mm proud. Levels 0 and 1; `x == (0, 0)` draws none.
pub(super) fn glacis_band(k: &VehicleConfig, lod: Lod, lo: P, hi: P, x: (i32, i32)) -> Mesh {
    if x == (0, 0) || !lod.has(1) || !k.rule("sloped_plate").on(lod) {
        return Mesh::new();
    }
    let edge = k.plates.skirt_mm.min(hi[1] - lo[1]);
    // The plate's top runs from (lo.x, hi.y) down to (hi.x, lo.y + edge).
    let top = |px: i32| hi[1] + (lo[1] + edge - hi[1]) * (px - lo[0]) / (hi[0] - lo[0]);
    crate::kit::extrude_z1(
        &[
            [x.0, top(x.0)],
            [x.1, top(x.1)],
            [x.1, top(x.1) + 14],
            [x.0, top(x.0) + 14],
        ],
        lo[2] + 40,
        hi[2] - 40,
        TEAM,
    )
}

/// A radiator grille facing `+X` at `x`: a dark plate with `bars` upright bars across `z` +- `hz`. Level 0.
pub(super) fn front_grille(lod: Lod, x: i32, y: (i32, i32), hz: i32, bars: i32) -> Mesh {
    let mut m = Mesh::new();
    if !lod.has(0) {
        return m;
    }
    m.add(plain_box([x - 6, y.0, -hz], [x + 8, y.1, hz], METAL).toned(crate::kit::RECESS));
    for i in 0..bars {
        let z = -hz + hz * 2 * (2 * i + 1) / (2 * bars);
        m.add(plain_box(
            [x + 8, y.0 + 20, z - 22],
            [x + 28, y.1 - 20, z + 22],
            METAL,
        ));
    }
    m
}

/// A list of stripes as `(x0, x1)`.
type Stripes = Vec<(i32, i32)>;

/// The stripes of a layout as a level draws them: all in level 0, every other one in level 1 (a stripe costs a
/// box), and in level 2 runs of neighbours merged into bars of at most 1 m (one bar still reads as a mask).
pub(super) fn lod_stripes(stripes: &[(i32, i32)], lod: Lod) -> Stripes {
    if lod.has(0) {
        return stripes.to_vec();
    }
    if lod.has(1) {
        return stripes.iter().step_by(2).copied().collect();
    }
    let mut out: Vec<(i32, i32)> = Vec::new();
    for &(a, b) in stripes {
        match out.last_mut() {
            Some(last) if b - last.0 <= 1000 => last.1 = b,
            _ => out.push((a, b)),
        }
    }
    out
}

// ---- Light tank --------------------------------------------------------------------------

pub(super) const L_DECK: i32 = 1150;
/// Where its turret sits on the hull and its gun on the turret.
pub(super) const L_TURRET_AT: P = [-100, L_DECK, 0];
pub(super) const L_GUN_AT: P = [1250, 420, 0];

/// The hull's body of the light tank (its wreck is built on the same one, `v6::wreck`).
pub(super) fn light_body(k: &VehicleConfig, style: Style, lod: Lod) -> Mesh {
    let b = Body {
        back: 2550,
        front: 2600,
        floor: 260,
        low_hz: 850,
        lip_hz: 1400,
        lip_out: 1520,
        lip_y: (800, 860),
        deck: L_DECK,
        deck_hz: 1350,
        deck_front: (2150, 1900),
    };
    body(k, style, lod, &b)
}

/// The gun of the light tank with its mantlet, in the barrel frame (RON: `units.<stem>.barrel`).
pub(super) fn light_gun(k: &VehicleConfig, style: Style, lod: Lod) -> Mesh {
    let look = k.unit(&format!("{}_light_tank", style.faction()));
    let mut m = barrel_mesh(k, look, lod);
    if style == Style::Round {
        let b = lod.bevel(80);
        let (lo, hi) = ([-60, -230, -520], [300, 230, 520]);
        m.add(bevel_box(lo, hi, b, PAINT2, PAINT2));
    } else {
        m.add(plain_box([-60, -240, -540], [320, 260, 540], PAINT2));
        if lod.has(0) {
            m.add(cuboid([321, -50, -400], [340, 90, 400], PAINT2).toned(crate::kit::RECESS));
        }
    }
    m
}

fn light_tank(
    k: &VehicleConfig,
    g: &VehicleConfig,
    look: &super::kit::config::UnitLook,
    style: Style,
    lod: Lod,
) -> Vec<Node> {
    let round = style == Style::Round;
    let chassis = Chassis {
        sprocket_x: -2200,
        idler_x: 2200,
        wheel_x0: -1500,
        wheel_step: 750,
        wheels: 5,
        band: (1000, 1250),
        covered: (-1650, 1650),
    };
    let mut hull = both_sides(side(g, lod, &chassis));
    hull.add(light_body(k, style, lod));
    hull.add(both_sides(skirts(
        k,
        lod,
        (-2300, 2300),
        (830, 1110),
        1405,
        4,
    )));
    // Team: thin worn stripes across the deck (RON: `units.<stem>.deck_stripes`).
    for (i, (x0, x1)) in lod_stripes(&look.deck_stripes, lod).iter().enumerate() {
        hull.add(team_strip(
            [*x0, L_DECK, -look.deck_half_z],
            [*x1, L_DECK + 18 + (i as i32 % 2) * 6, look.deck_half_z],
            lod,
        ));
    }
    hull.add(both_sides(side_band(
        lod,
        look.side_band,
        (850, 1090),
        1429,
    )));
    // The front deck: a sloped glacis plate, two hatches, the headlights, tow eyes and a cable on each fender.
    let (plate_lo, plate_hi) = ([1650, L_DECK, -850], [2100, L_DECK + 150, 850]);
    hull.add(plates::sloped_plate(k, lod, plate_lo, plate_hi, PAINT));
    hull.add(glacis_band(k, lod, plate_lo, plate_hi, look.glacis_band));
    if lod.has(0) {
        hull.add(hatch([1150, L_DECK, -500], 200, 8, PAINT2));
        hull.add(hatch([1150, L_DECK, 500], 170, 8, PAINT));
        hull.add(both_sides(plain_box(
            [2590, 640, 450],
            [2690, 740, 560],
            METAL,
        )));
    }
    hull.add(both_sides(plates::headlight(k, lod, [1450, L_DECK, 900])));
    hull.add(both_sides(cable(lod, -1500, 1500, 890, 1470)));
    hull.add(stowage::exhaust(k, lod, [-2450, L_DECK, -650], 420));
    hull.add(stowage::exhaust(k, lod, [-2450, L_DECK, 650], 420));
    hull.add(plates::grille(
        k,
        lod,
        [-1800, L_DECK, -600],
        (1000, 1200),
        5,
    ));
    hull.add(both_sides(plates::headlight(k, lod, [2380, 860, 1230])));
    // Stowage: a drum at the rear right, a crate under a brown tarp and a bedroll on the right, crates and
    // jerrycans on the left.
    let dr = k.stowage.drum.0;
    for z in [950, -950] {
        hull.add(stowage::drum(k, lod, [-2350, L_DECK + dr, z]));
        if !lod.has(1) {
            hull.add(plain_box(
                [-2350, L_DECK, z - 300],
                [-1050, L_DECK + 2 * dr, z + 300],
                PAINT,
            ));
        }
    }
    hull.add(stowage::tool(k, lod, [-1150, L_DECK, -1130]));
    let (cx, cy, cz) = k.stowage.crate_box;
    hull.add(stowage::crate_box(k, lod, [200, L_DECK, 800]));
    hull.add(stowage::tarp(k, lod, [200, L_DECK + cy, 800], (cx, cz)));
    hull.add(stowage::bedroll(
        k,
        lod,
        [-900, L_DECK + k.stowage.bedroll.0, 1130],
    ));
    hull.add(stowage::crate_box(k, lod, [300, L_DECK, -1330]));
    for i in 0..2 {
        hull.add(stowage::jerrycan(k, lod, [-1750 + i * 210, L_DECK, -1300]));
    }
    // The turret: a cast dome (Meridian) or a faceted shell (Veyran).
    let shell = light_shell(round, lod);
    let mut t = loft(
        &shell.rings,
        &vec![PAINT; shell.rings.len() - 1],
        Some(PAINT),
        None,
    );
    let roof = shell.roof;
    for (x0, x1) in lod_stripes(&look.roof_stripes, lod) {
        t.add(team_strip(
            [x0, roof, -look.roof_half_z],
            [x1, roof + 14, look.roof_half_z],
            lod,
        ));
    }
    t.add(flank_stripes(&shell.wall, &look.flank_stripes, lod));
    t.add(stowage::cupola(k, lod, [-250, roof, 250]));
    t.add(stowage::pintle_mg(
        k,
        lod,
        [-250, roof + k.stowage.cupola_mm.1 + 20, 250],
    ));
    if lod.has(0) {
        t.add(hatch([-300, roof, -330], 170, 8, PAINT2));
    }
    t.add(stowage::smoke_dischargers(
        k,
        lod,
        [if round { 500 } else { 450 }, roof - 40, 330],
        2,
    ));
    // The bustle: two ammunition crates side by side, a brown tarp and a bedroll on them, a rear drum each
    // side, the antennas.
    let bx = if round { -1750 } else { -1700 };
    t.add(stowage::crate_box(k, lod, [bx, 0, 40]));
    t.add(stowage::crate_box(k, lod, [bx, 0, -40 - cz]));
    t.add(stowage::tarp(k, lod, [bx, cy, 40], (cx, cz)));
    t.add(stowage::bedroll(
        k,
        lod,
        [bx + 20, cy + k.stowage.bedroll.0, -300],
    ));
    t.add(stowage::antenna(k, lod, [bx + 100, cy, -520], 900));
    t.add(stowage::antenna(k, lod, [bx + 100, cy, 520], 520));
    t.add(stowage::dish(k, lod, [-700, roof, -150]));
    if !lod.has(1) {
        t.add(plain_box([bx, 0, -40 - cz], [bx + cx, cy, 40 + cz], PAINT2));
    }
    // Vision blocks on the turret's front flanks.
    let (fx, fz) = if round { (900, 790) } else { (780, 880) };
    t.add(both_sides(window_z(
        style,
        lod,
        fz,
        (fx - 150, fx + 150),
        (380, 500),
    )));
    let barrel = Node::part("barrel", L_GUN_AT, light_gun(k, style, lod))
        .child(Node::empty("muzzle", [look.muzzle_x, 0, 0]));
    let turret = Node::part("turret", L_TURRET_AT, t).child(barrel);
    vec![Node::part("hull", [0, 0, 0], hull).child(turret)]
}

pub(super) fn light_shell(round: bool, lod: Lod) -> Shell {
    use super::kit::plates::facets;
    let c = |v: i32| lod.bevel(v);
    let (rings, wall, roof) = if round {
        (
            vec![
                (shifted(&chamfer_rect(1300, 1000, c(420)), 100, 0), 0),
                (shifted(&chamfer_rect(1400, 1080, c(440)), 100, 0), 240),
                (shifted(&chamfer_rect(1320, 1030, c(440)), 100, 0), 480),
                (shifted(&chamfer_rect(1060, 840, c(380)), 100, 0), 660),
                (shifted(&chamfer_rect(720, 560, c(280)), 100, 0), 780),
            ],
            vec![(240, 1080), (480, 1030), (660, 840), (780, 560)],
            780,
        )
    } else {
        (
            vec![
                (facets(1400, 600, 760, 1050, 300), 0),
                (facets(1450, 540, 720, 1120, 320), 280),
                (facets(1350, 460, 640, 1040, 300), 560),
                (facets(1020, 340, 460, 780, 220), 780),
            ],
            vec![(280, 1120), (560, 1040), (780, 780)],
            780,
        )
    };
    let rings = if lod.has(1) {
        rings
    } else {
        vec![rings[0].clone(), rings[rings.len() - 1].clone()]
    };
    Shell { rings, wall, roof }
}

// ---- Siege artillery ---------------------------------------------------------------------

pub(super) const S_DECK: i32 = 1100;
/// The barrel's axis above the gun mount's base: the mount is high, so the gun clears the casemate.
pub(super) const S_AXIS: i32 = 1450;

fn siege_artillery(
    k: &VehicleConfig,
    g: &VehicleConfig,
    look: &super::kit::config::UnitLook,
    style: Style,
    lod: Lod,
) -> Vec<Node> {
    let round = style == Style::Round;
    let chassis = Chassis {
        sprocket_x: -2600,
        idler_x: 2600,
        wheel_x0: -1650,
        wheel_step: 660,
        wheels: 6,
        band: (1100, 1350),
        covered: (-2150, 2150),
    };
    let hull = both_sides(side(g, lod, &chassis));
    let hull = siege_hull(hull, k, look, style, lod, false);
    let mount = siege_mount(lod);
    // The barrel: breech block, cradle and tube (RON: `units.<stem>.barrel`).
    let mut barrel = barrel_mesh(k, look, lod);
    barrel.add(plain_box([-480, -230, -230], [0, 230, 230], PAINT2));
    if !round && lod.has(0) {
        barrel.add(plain_box([200, 250, -250], [900, 330, 250], PAINT2));
    }
    let barrel = Node::part("barrel", [300, S_AXIS, 0], barrel)
        .child(Node::empty("muzzle", [look.muzzle_x, 0, 0]));
    let turret = Node::part("turret", [-1000, S_DECK, 0], mount).child(barrel);
    vec![Node::part("hull", [0, 0, 0], hull).child(turret)]
}

/// The siege artillery's hull above its running gear. Its wreck (`v6::wreck_other`) takes it too, `dead`: without the
/// team colour, the stowage and everything thin, its windows black holes.
pub(super) fn siege_hull(
    mut hull: Mesh,
    k: &VehicleConfig,
    look: &super::kit::config::UnitLook,
    style: Style,
    lod: Lod,
    dead: bool,
) -> Mesh {
    let round = style == Style::Round;
    hull.add(body(
        k,
        style,
        lod,
        &Body {
            back: 2800,
            front: 2850,
            floor: 260,
            low_hz: 900,
            lip_hz: 1470,
            lip_out: 1600,
            lip_y: (850, 920),
            deck: S_DECK,
            deck_hz: 1450,
            deck_front: (2650, 2350),
        },
    ));
    if !dead {
        hull.add(both_sides(skirts(
            k,
            lod,
            (-2450, 2450),
            (880, 1180),
            1475,
            5,
        )));
        // Team: thin stripes across the rear deck behind the gun mount.
        for (i, (x0, x1)) in lod_stripes(&look.deck_stripes, lod).iter().enumerate() {
            hull.add(team_strip(
                [*x0, S_DECK, -look.deck_half_z],
                [*x1, S_DECK + 18 + (i as i32 % 2) * 6, look.deck_half_z],
                lod,
            ));
        }
        hull.add(both_sides(side_band(
            lod,
            look.side_band,
            (900, 1160),
            1499,
        )));
    }
    if dead {
        // One lamp left.
        hull.add(plates::headlight(k, lod, [2700, 920, 1330]));
    } else {
        hull.add(both_sides(plates::headlight(k, lod, [2700, 920, 1330])));
        hull.add(both_sides(cable(lod, -1800, 1800, 960, 1545)));
    }
    if lod.has(0) {
        hull.add(both_sides(plain_box(
            [2840, 640, 450],
            [2940, 740, 560],
            METAL,
        )));
    }
    // The casemate at the front: a low armoured box, rounded or faceted, with the commander's cupola.
    let cas = casemate(round, lod);
    hull.add(loft(
        &cas.rings,
        &vec![PAINT; cas.rings.len() - 1],
        Some(PAINT),
        None,
    ));
    let roof = cas.roof;
    for (x0, x1) in lod_stripes(&look.roof_stripes, lod)
        .into_iter()
        .filter(|_| !dead)
    {
        hull.add(team_strip(
            [x0, roof, -look.roof_half_z],
            [x1, roof + 14, look.roof_half_z],
            lod,
        ));
    }
    if !dead {
        hull.add(flank_stripes(&cas.wall, &look.flank_stripes, lod));
        hull.add(stowage::cupola(k, lod, [1950, roof, -480]));
        hull.add(stowage::pintle_mg(k, lod, [2450, roof - 450, 500]));
        if lod.has(0) {
            hull.add(hatch([1950, roof, 480], 210, 8, PAINT2));
            hull.add(hatch([1250, roof, 0], 170, 8, PAINT));
        }
    }
    let front = if round { 2800 } else { 2850 };
    let mut glass = window_x(style, lod, front, (1250, 1450), (-350, 350));
    glass.add(both_sides(window_z(
        style,
        lod,
        1250,
        (1000, 1600),
        (1250, 1450),
    )));
    glass.add(both_sides(window_z(
        style,
        lod,
        1250,
        (2000, 2400),
        (1250, 1450),
    )));
    if !dead {
        hull.add(glass);
        hull.add(stowage::tool(k, lod, [-1000, S_DECK, 1250]));
    } else if lod.has(0) {
        hull.add(glass.toned(GONE));
    }
    if !dead || lod.has(1) {
        hull.add(stowage::exhaust(k, lod, [-2450, S_DECK, 1050], 1100));
    }
    // Stowage on the rear deck: two shells, crates and a brown tarp, a drum.
    let (cx, cy, cz) = k.stowage.crate_box;
    if !dead {
        hull.add(stowage::crate_box(k, lod, [-1750, S_DECK, 920]));
        hull.add(stowage::tarp(k, lod, [-1750, S_DECK + cy, 920], (cx, cz)));
        hull.add(stowage::crate_box(k, lod, [-1750, S_DECK, -1440]));
    }
    if round && !dead {
        for z in [-950, 950] {
            hull.add(
                lathe_x(
                    &[(95, 0), (95, 520), (55, 700)],
                    lod.segs(8),
                    &[METAL],
                    Some(METAL),
                    Some(METAL),
                )
                .moved([-2000, S_DECK + 95, z]),
            );
        }
        // A railing round the rear platform and a spade: a blade on two arms.
        if lod.has(1) && !dead {
            hull.add(railing(
                [-2950, S_DECK, -1250],
                [-2950, S_DECK, 1250],
                650,
                4,
                METAL,
            ));
        }
    }
    if !round && !dead {
        hull.add(stowage::drum(
            k,
            lod,
            [-2150, S_DECK + k.stowage.drum.0, -950],
        ));
    }
    // The earth spade: a blade on two arms with teeth along its lower edge (Meridian down, Veyran back).
    hull.add(extrude_z1(
        &[[-3250, 150], [-3130, 150], [-3030, 900], [-3150, 900]],
        -1000,
        1000,
        PAINT2,
    ));
    hull.add(both_sides(plain_box(
        [-3100, 350, 650],
        [-2750, 500, 800],
        PAINT2,
    )));
    if lod.has(0) {
        for i in 0..7 {
            let z = -900 + i * 300;
            let tooth = if round {
                [[-3250, 150], [-3130, 150], [-3200, 0]]
            } else {
                [[-3250, 150], [-3400, 90], [-3250, 380]]
            };
            hull.add(extrude_z1(&tooth, z - 55, z + 55, METAL));
        }
    }
    if !dead {
        hull.add(stowage::antenna(k, lod, [-2700, S_DECK, -1300], 1700));
    }
    hull
}

/// The siege artillery's gun mount.
pub(super) fn siege_mount(lod: Lod) -> Mesh {
    // The gun mount (the `turret`): a base disc, a pedestal, two raked cheeks with sloped side shields, the
    // recoil cylinders under the barrel and recuperators over it; it carries the barrel.
    let mut mount = lathe_z_disc(lod);
    mount.add(plain_box([-550, 150, -520], [550, 650, 520], PAINT2));
    for (z0, z1) in [(560, 660), (-660, -560)] {
        mount.add(extrude_z1(
            &[[-650, 650], [750, 650], [560, 1750], [-420, 1750]],
            z0,
            z1,
            PAINT,
        ));
    }
    for (z0, z1) in [(660, 730), (-730, -660)] {
        mount.add(extrude_z1(
            &[[-300, 900], [900, 900], [760, 1850], [-120, 1600]],
            z0,
            z1,
            PAINT2,
        ));
    }
    mount.add(plain_box([-100, 1400, -700], [300, 1600, 700], PAINT2));
    mount.add(plain_box([-850, 1200, -400], [-550, 1800, 400], PAINT2));
    if lod.has(1) {
        for z in [-190, 190] {
            mount.add(
                lathe_x(
                    &[(85, 0), (85, 1500)],
                    lod.segs(8),
                    &[METAL],
                    Some(METAL),
                    None,
                )
                .moved([-300, S_AXIS - 360, z]),
            );
        }
        for z in [-420, 420] {
            mount.add(
                lathe_x(
                    &[(65, 0), (65, 1400)],
                    lod.segs(8),
                    &[METAL],
                    Some(METAL),
                    None,
                )
                .moved([-100, S_AXIS + 330, z]),
            );
        }
    }
    mount
}

/// The disc the gun mount turns on.
fn lathe_z_disc(lod: Lod) -> Mesh {
    crate::kit::lathe(
        &[(900, 0), (900, 120), (780, 150)],
        lod.segs(16),
        &[PAINT2],
        Some(PAINT2),
        None,
    )
}

pub(super) fn casemate(round: bool, lod: Lod) -> Shell {
    let c = |v: i32| lod.bevel(v);
    let (rings, wall, roof) = if round {
        (
            vec![
                (shifted(&chamfer_rect(1400, 1250, c(240)), 1400, 0), S_DECK),
                (shifted(&chamfer_rect(1400, 1250, c(240)), 1400, 0), 1500),
                (shifted(&chamfer_rect(1180, 1000, c(320)), 1500, 0), 1780),
            ],
            vec![(1500, 1250), (1780, 1000)],
            1780,
        )
    } else {
        (
            vec![
                (shifted(&wedge(1350, 900, 600, 1250), 1350, 0), S_DECK),
                (shifted(&wedge(1350, 900, 600, 1250), 1350, 0), 1450),
                (shifted(&wedge(1100, 600, 450, 1000), 1300, 0), 1760),
            ],
            vec![(1450, 1250), (1760, 1000)],
            1760,
        )
    };
    let rings = if lod.has(1) {
        rings
    } else {
        vec![rings[0].clone(), rings[rings.len() - 1].clone()]
    };
    Shell { rings, wall, roof }
}

// ---- Harvester ---------------------------------------------------------------------------

pub(super) const H_DECK: i32 = 900;
/// The tone of a window that is gone, and of the burnt-out inside of the bin.
const GONE: u16 = 90;
const BURNT_BIN: u16 = 800;
/// The bin's mouth and the cab's roof (the harvester's recipe and the stripes by `x` share them).
pub(super) const H_BIN_TOP: i32 = 2700;
pub(super) const H_CAB_ROOF: i32 = 2350;
/// The bonnet's top, and the `x` where it begins: a roof stripe from here on lies on the bonnet.
pub(super) const H_BONNET_TOP: i32 = 1450;
const H_BONNET_X: i32 = 1650;

/// The harvester. Meridian follows its concept as a half-track truck: rear tracks under the bin, a front axle
/// with two big tyres, a cab with tinted windows, a bonnet with a grille. Veyran is tracked all along, with a
/// sloped cab, tall exhaust stacks and a scoop with saw discs.
fn harvester(
    k: &VehicleConfig,
    g: &VehicleConfig,
    look: &super::kit::config::UnitLook,
    style: Style,
    lod: Lod,
) -> Vec<Node> {
    let hull = harvester_hull(k, g, look, style, lod, false);
    let turret = Node::empty("turret", [0, 1580, 0]).child(Node::empty("barrel", [0, 0, 0]));
    let load = super::load::node(&k.load, lod);
    vec![
        Node::part("hull", [0, 0, 0], hull)
            .child(turret)
            .child(load),
    ]
}

/// The harvester's hull with its scoop. Its wreck (`v6::wreck_other`) takes them too, `dead`: without
/// the running gear and the tyres, the team colour, the stowage and the antennas, its windows black holes and the scoop dropped on one arm, askew.
pub(super) fn harvester_hull(
    k: &VehicleConfig,
    g: &VehicleConfig,
    look: &super::kit::config::UnitLook,
    style: Style,
    lod: Lod,
    dead: bool,
) -> Mesh {
    let round = style == Style::Round;
    let c = |v: i32| lod.bevel(v);
    let mut hull;
    // Where the cab's back stands, its length, its front face and the bonnet's front.
    let (cb, cl) = if round { (600, 575) } else { (150, 750) };
    let cab_front = if round { cb + 2 * cl } else { 1650 };
    let bonnet_front = if round { 2900 } else { 2800 };
    if round {
        let chassis = Chassis {
            sprocket_x: -2400,
            idler_x: -100,
            wheel_x0: -1700,
            wheel_step: 600,
            wheels: 3,
            band: (1200, 1450),
            covered: (0, 0),
        };
        hull = if dead {
            Mesh::new()
        } else {
            both_sides(side(g, lod, &chassis))
        };
        // The rear body over the tracks and the front frame over the axle.
        let mut rings = vec![
            (shifted(&chamfer_rect(1550, 1100, c(120)), -1250, 0), 250),
            (shifted(&chamfer_rect(1550, 1150, c(150)), -1250, 0), 650),
            (shifted(&chamfer_rect(1550, 1150, c(150)), -1250, 0), H_DECK),
        ];
        let mut frame_rings = vec![
            (shifted(&chamfer_rect(1250, 1000, c(120)), 1550, 0), 350),
            (shifted(&chamfer_rect(1250, 1150, c(150)), 1550, 0), 650),
            (shifted(&chamfer_rect(1250, 1150, c(150)), 1550, 0), H_DECK),
        ];
        if !lod.has(1) {
            rings = vec![rings[0].clone(), rings[2].clone()];
            rings[0].1 = 0;
            frame_rings = vec![frame_rings[0].clone(), frame_rings[2].clone()];
            frame_rings[0].1 = 300;
        }
        hull.add(loft(
            &rings,
            &vec![PAINT2; rings.len() - 1],
            Some(PAINT2),
            None,
        ));
        hull.add(loft(
            &frame_rings,
            &vec![PAINT2; frame_rings.len() - 1],
            Some(PAINT2),
            None,
        ));
        // The front axle with a big tyre each side (rubber with tread ribs, a painted hub).
        if lod.has(1) {
            hull.add(
                lathe_z(
                    &[(60, -1500), (60, 1500)],
                    8,
                    &[METAL],
                    Some(METAL),
                    Some(METAL),
                )
                .moved([2100, 560, 0]),
            );
        }
        let tyre = |lod: Lod| -> Mesh {
            let mut m = lathe_z(
                &[(560, 0), (560, 380)],
                lod.segs(16),
                &[RUBBER],
                Some(RUBBER),
                Some(RUBBER),
            );
            m.add(gear::tyre_tread(k, lod, 560, 380));
            if lod.has(1) {
                m.add(lathe_z(
                    &[(300, 380), (300, 410)],
                    lod.segs(16),
                    &[PAINT2],
                    Some(PAINT2),
                    None,
                ));
            }
            m.moved([2100, 560, 1250])
        };
        if !dead {
            hull.add(both_sides(tyre(lod)));
        }
        // Fenders over the tyres.
        hull.add(both_sides(plain_box(
            [1400, 1150, 1180],
            [2800, 1215, 1700],
            PAINT,
        )));
        hull.add(both_sides(plain_box(
            [2750, 700, 1180],
            [2830, 1215, 1700],
            PAINT,
        )));
    } else {
        let chassis = Chassis {
            sprocket_x: -2300,
            idler_x: 2300,
            wheel_x0: -1250,
            wheel_step: 830,
            wheels: 4,
            band: (1200, 1450),
            covered: (0, 0),
        };
        hull = if dead {
            Mesh::new()
        } else {
            both_sides(side(g, lod, &chassis))
        };
        let mut rings = vec![
            (chamfer_rect(2600, 1100, c(120)), 250),
            (chamfer_rect(2700, 1150, c(150)), 650),
            (chamfer_rect(2700, 1150, c(150)), H_DECK),
        ];
        if !lod.has(1) {
            rings = vec![rings[0].clone(), rings[2].clone()];
            rings[0].1 = 0;
        }
        hull.add(loft(
            &rings,
            &vec![PAINT2; rings.len() - 1],
            Some(PAINT2),
            None,
        ));
        // Mudguards over the track's front end.
        hull.add(both_sides(plain_box(
            [1500, 1000, 1150],
            [2700, 1060, 1560],
            PAINT,
        )));
    }
    // The cab behind the bonnet.
    let cab = if round {
        vec![
            (shifted(&chamfer_rect(cl, 1000, c(220)), cb + cl, 0), H_DECK),
            (shifted(&chamfer_rect(cl, 1000, c(220)), cb + cl, 0), 1900),
            (
                shifted(&chamfer_rect(500, 920, c(280)), cb + cl + 25, 0),
                H_CAB_ROOF,
            ),
        ]
    } else {
        vec![
            (shifted(&wedge(750, 450, 300, 1000), 900, 0), H_DECK),
            (shifted(&wedge(750, 450, 300, 1000), 900, 0), 1900),
            (shifted(&wedge(650, 200, 300, 900), 920, 0), H_CAB_ROOF),
        ]
    };
    let cab = if lod.has(1) {
        cab
    } else {
        vec![cab[0].clone(), cab[2].clone()]
    };
    hull.add(loft(&cab, &vec![PAINT; cab.len() - 1], Some(PAINT), None));
    // Tinted windows: the windscreen (two panes) on the front face, a window and a door each side.
    let half = if round { 820 } else { 450 };
    let mut glass = window_x(style, lod, cab_front, (1300, 1850), (-half, -40));
    glass.add(window_x(style, lod, cab_front, (1300, 1850), (40, half)));
    glass.add(both_sides(window_z(
        style,
        lod,
        1000,
        (cb + 250, cb + 800),
        (1350, 1850),
    )));
    hull.add(if dead { glass.toned(GONE) } else { glass });
    if lod.has(0) {
        // The door: an outline on the cab's side below the window.
        hull.add(both_sides(plain_box(
            [cb + 150, H_DECK + 80, 1000],
            [cb + 900, H_DECK + 120, 1012],
            METAL,
        )));
    }
    // The bonnet, its grille and the headlights.
    if round {
        hull.add(bevel_box(
            [cab_front, H_DECK, -750],
            [bonnet_front, H_BONNET_TOP, 750],
            c(110),
            PAINT,
            PAINT,
        ));
        hull.add(front_grille(lod, bonnet_front, (1000, 1380), 650, 6));
        hull.add(both_sides(plates::headlight(k, lod, [2700, 1215, 1300])));
    } else {
        hull.add(extrude_z1(
            &[
                [cab_front, H_DECK],
                [bonnet_front, H_DECK],
                [bonnet_front, 1200],
                [2500, H_BONNET_TOP],
                [cab_front, H_BONNET_TOP],
            ],
            -850,
            850,
            PAINT,
        ));
        hull.add(front_grille(lod, bonnet_front, (950, 1180), 700, 6));
        hull.add(both_sides(plates::headlight(k, lod, [2780, 1000, 650])));
        hull.add(both_sides(plates::headlight(k, lod, [2650, 1060, 1000])));
    }
    hull.add(both_sides(plain_box(
        [bonnet_front, 380, 700],
        [bonnet_front + 80, 520, 800],
        METAL,
    )));
    // The bin (the hopper): flaring walls, a rim, a brown floor deep down; the ore is the node `load`.
    let bin = |inset: i32, y: i32| -> Vec<[i32; 2]> {
        let t = (y - 1000) * 1000 / (H_BIN_TOP - 1000);
        let hx = 1450 + 150 * t / 1000 - inset;
        let hz = 1150 + 400 * t / 1000 - inset;
        shifted(
            &chamfer_rect(hx, hz, c(if round { 200 } else { 60 })),
            -1450,
            0,
        )
    };
    let ys = if lod.has(1) {
        vec![1000, 1500, 2200, H_BIN_TOP]
    } else {
        vec![1000, H_BIN_TOP]
    };
    let rings: Vec<_> = ys.iter().map(|&y| (bin(0, y), y)).collect();
    hull.add(loft(
        &rings,
        &vec![PAINT; rings.len() - 1],
        None,
        Some(PAINT),
    ));
    hull.add(frame(
        &bin(0, H_BIN_TOP),
        &bin(130, H_BIN_TOP),
        H_BIN_TOP - 60,
        H_BIN_TOP,
        PAINT2,
    ));
    let floor_y = k.load.floor_y;
    // The lining runs up to the rim's top: `frame` has no inner face, and the ground showed through the slit.
    let inner: Vec<_> = [floor_y, H_BIN_TOP]
        .iter()
        .map(|&y| (bin(130, y), y))
        .collect();
    let lining = flipped(loft(&inner, &[STOWAGE], None, None));
    hull.add(if dead {
        lining.toned(BURNT_BIN)
    } else {
        lining
    });
    if lod.has(1) {
        // The tipping rams: two hydraulic cylinders from the frame up to the bin's belly.
        for z in [-420, 420] {
            hull.add(
                crate::kit::lathe(
                    &[(80, 0), (80, 700)],
                    lod.segs(8),
                    &[METAL],
                    Some(METAL),
                    None,
                )
                .moved([-100, H_DECK, z]),
            );
        }
    }
    let pts: Vec<[i32; 3]> = bin(130, floor_y)
        .iter()
        .map(|p| [p[0], floor_y, p[1]])
        .collect();
    let mut floor = Mesh::new();
    floor.face(&pts, STOWAGE, [0, 1, 0]);
    hull.add(if dead { floor.toned(BURNT_BIN) } else { floor });
    // Team: thin stripes across the bin's mouth, on the cab roof and the bonnet, down the bin's flanks.
    for (x0, x1) in lod_stripes(&look.deck_stripes, lod)
        .into_iter()
        .filter(|_| !dead)
    {
        hull.add(team_strip(
            [x0, H_BIN_TOP, -look.deck_half_z],
            [x1, H_BIN_TOP + 18, look.deck_half_z],
            lod,
        ));
    }
    // The cab roof's stripes and the bonnet's are merged apart in the far level.
    let (bonnet, cab_roof): (Stripes, Stripes) = look
        .roof_stripes
        .iter()
        .copied()
        .partition(|&(x0, _)| x0 >= H_BONNET_X);
    let roof_all: Stripes = lod_stripes(&cab_roof, lod)
        .into_iter()
        .chain(lod_stripes(&bonnet, lod))
        .collect();
    for (x0, x1) in roof_all.into_iter().filter(|_| !dead) {
        let y = if x0 >= H_BONNET_X {
            H_BONNET_TOP
        } else {
            H_CAB_ROOF
        };
        hull.add(team_strip(
            [x0, y, -look.roof_half_z],
            [x1, y + 14, look.roof_half_z],
            lod,
        ));
    }
    let wall = [(1000, 1150), (1500, 1268), (2200, 1432), (H_BIN_TOP, 1550)];
    if !dead {
        hull.add(flank_stripes(&wall, &look.flank_stripes, lod));
    }
    // The scoop at the front, after the concept: a toothed roller between side plates on two arms, with a thin
    // back plate behind it, rings of teeth round the drum and spikes along its lower front.
    let sx = bonnet_front + 200;
    let mut scoop = Mesh::new();
    scoop.add(both_sides(plain_box(
        [bonnet_front - 100, 300, 1000],
        [sx + 200, 480, 1160],
        PAINT2,
    )));
    scoop.add(extrude_z1(
        &[[sx, 300], [sx + 90, 300], [sx + 90, 1000], [sx, 1000]],
        -1300,
        1300,
        PAINT2,
    ));
    if lod.has(1) {
        scoop.add(both_sides(extrude_z1(
            &[[sx, 150], [sx + 750, 100], [sx + 850, 950], [sx, 1050]],
            1300,
            1350,
            PAINT,
        )));
    }
    let (rx, ry) = (sx + 420, 560);
    scoop.add(
        lathe_z(
            &[(330, -1250), (330, 1250)],
            lod.segs(8),
            &[PAINT2],
            Some(PAINT2),
            Some(PAINT2),
        )
        .moved([rx, ry, 0]),
    );
    if lod.has(0) {
        // Rings of teeth round the roller: a disc each with a toothed rim (a coarse lathe), and spikes below.
        for i in 0..5 {
            let z = -1000 + i * 500;
            scoop.add(
                lathe_z(
                    &[(450, z - 45), (450, z + 45)],
                    lod.segs(8),
                    &[PAINT2],
                    Some(PAINT2),
                    Some(PAINT2),
                )
                .moved([rx, ry, 0]),
            );
        }
        for i in 0..6 {
            let z = -1100 + i * 440;
            scoop.add(extrude_z1(
                &[[sx + 650, 120], [sx + 950, 80], [sx + 700, 320]],
                z - 70,
                z + 70,
                METAL,
            ));
        }
    }
    hull.add(if dead {
        // About the foot of the scoop: rolled onto one side, turned aside, its arms bent.
        let at = [2900, 390, 0];
        scoop
            .moved(at.map(|v: i32| -v))
            .turned(0, -1, 22)
            .turned(1, 1, 16)
            .moved([at[0] - 60, at[1] + 80, 0])
    } else {
        scoop
    });
    // Pipes and fittings: exhaust stacks beside the cab, a drum at the rear, a crate under a brown tarp, a
    // shovel, the antennas.
    let ex = cb - 150;
    hull.add(stowage::exhaust(k, lod, [ex, H_DECK, 1100], 1900));
    if lod.has(0) && !dead {
        hull.add(stowage::exhaust(k, lod, [ex, H_DECK, -1100], 1900));
        hull.add(hatch([cb + 400, H_CAB_ROOF, 0], 220, 8, PAINT2));
    }
    hull.add(stowage::drum(
        k,
        lod,
        [-2900, H_DECK + k.stowage.drum.0, 1350],
    ));
    if !dead {
        let (cx, cy, cz) = k.stowage.crate_box;
        let cx0 = if round { 1900 } else { 1850 };
        hull.add(stowage::crate_box(k, lod, [cx0, H_BONNET_TOP, -cz / 2]));
        hull.add(stowage::tarp(
            k,
            lod,
            [cx0, H_BONNET_TOP + cy, -cz / 2],
            (cx, cz),
        ));
        hull.add(stowage::tool(k, lod, [-2000, H_DECK, -1130]));
        hull.add(stowage::antenna(k, lod, [cb + 350, H_CAB_ROOF, 700], 900));
        hull.add(stowage::antenna(k, lod, [cb + 350, H_CAB_ROOF, -700], 600));
    }
    hull
}
