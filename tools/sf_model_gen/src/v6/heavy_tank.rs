//! The heavy tanks of set v6 (WP11.12h), built from the vehicle kit (`v6/kit`) after the concept art: six road
//! wheels a side, sprocket and idler, skirt panels, a cast turret (Meridian rounded, Veyran faceted) with a
//! mantlet and a twin cannon, stowage on the deck. The node tree and the anchors are those of the set v5 heavy
//! tank (`hull`, `turret`, `barrel`, `muzzle_l`, `muzzle_r`), so the game and its tests treat it the same.
//!
//! The recipe is where a piece sits; what a piece looks like, its level table and the painter layers are in
//! `assets/design/model_paint_vehicle.ron`. Written from `assets/design/sheets/*_heavy_tank.ron`, which are
//! read off the concept image; `tests/design_sheets.rs` holds the model to them.

use super::kit::running_gear::{self as gear, TrackLayout};
use super::kit::{VehicleConfig, plates, stowage};
use super::tracked::{glacis_band, lod_stripes, side_band};
use crate::kit::{Lod, Mesh, Model, Node, frame, hatch, loft};
use crate::models::{both_sides, team_strip};
use crate::palette::{Palette, slot::*};
use crate::units::{Style, ring};

/// The stems of the heavy tanks, Meridian first.
pub const STEMS: [&str; 2] = ["meridian_heavy_tank", "veyran_heavy_tank"];

/// The style of a heavy tank stem, `None` for any other model.
pub fn style_of(stem: &str) -> Option<Style> {
    match stem {
        "meridian_heavy_tank" => Some(Style::Round),
        "veyran_heavy_tank" => Some(Style::Angular),
        _ => None,
    }
}

/// Rear (sprocket) and front (idler) wheel x, and the road wheels' first x and spacing.
pub(super) const SPROCKET_X: i32 = -2800;
pub(super) const IDLER_X: i32 = 2800;
pub(super) const WHEEL_X0: i32 = -2000;
pub(super) const WHEEL_STEP: i32 = 790;
pub(super) const WHEELS: i32 = 6;
/// The track band's span in `Z`; the wheels stand on its outer face.
pub(super) const BAND_Z: (i32, i32) = (1400, 1700);
/// Skirt panels: the `X` span and the height range, and the panels per side at level 0.
pub(super) const SKIRT_X: (i32, i32) = (-2850, 2850);
/// The span of the top track run that has no shoes drawn on it (the middle of the run).
const RUN_BARE: (i32, i32) = (-2150, 1950);
pub(super) const SKIRT_Y: (i32, i32) = (1010, 1350);
pub(super) const SKIRTS: i32 = 4;
/// The hull's deck height and the turret ring's.
pub(super) const DECK: i32 = 1550;

/// The model of a heavy tank of `style`.
pub fn model(style: Style) -> Model {
    let k = VehicleConfig::shipped();
    let pal = Palette::shipped();
    let stem = format!("{}_heavy_tank", style.faction());
    Model::new(&stem, pal.materials_with_stowage(style.faction()), |lod| {
        let turret = turret_node(&k, style, lod);
        vec![Node::part("hull", [0, 0, 0], hull(&k, style, lod)).child(turret)]
    })
}

/// The painted heavy tank of `style`: the model and its file, painted with the shipped painter config and the
/// kit's vehicle layers (rivets, welds, track links).
pub fn vehicle(style: Style) -> crate::Vehicle {
    let kit = VehicleConfig::shipped();
    let model = model(style);
    let cfg = crate::paint::Config::shipped()
        .for_model(&model.stem)
        .with_vehicle_look(&model.stem, kit.paint);
    let painted = crate::paint::paint_named(&model, &cfg, &model.stem);
    crate::Vehicle { model, painted }
}

/// The track layout: sprocket and idler on the ground, the top run covered by the skirt.
pub fn layout(k: &VehicleConfig) -> TrackLayout {
    let t = k.gear.track.thickness_mm;
    let (s, i) = (k.gear.sprocket.radius_mm, k.gear.idler.radius_mm);
    TrackLayout {
        rear: (SPROCKET_X, t + s, s),
        front: (IDLER_X, t + i, i),
        z0: BAND_Z.0,
        z1: BAND_Z.1,
        covered: RUN_BARE,
    }
}

/// Everything of one side (`+Z`) below the deck: the track, its wheels and the skirt.
fn side(k: &VehicleConfig, lod: Lod) -> Mesh {
    let l = layout(k);
    let mut m = gear::track_run(k, lod, &l);
    m.add(gear::track_shoes(k, lod, &l));
    let t = k.gear.track.thickness_mm;
    let z = BAND_Z.1;
    for i in 0..WHEELS {
        m.add(gear::road_wheel(k, lod).moved([
            WHEEL_X0 + i * WHEEL_STEP,
            t + k.gear.road_wheel.radius_mm,
            z,
        ]));
    }
    m.add(gear::sprocket(k, lod).moved([l.rear.0, l.rear.1, z]));
    m.add(gear::idler(k, lod).moved([l.front.0, l.front.1, z]));
    // One return roller behind the skirt, where the top run climbs to the sprocket.
    m.add(gear::return_roller(k, lod).moved([-2400, 780, z]));
    let (z0, z1) = (1855, 1855 + k.plates.skirt_mm);
    if lod.has(0) {
        let gap = k.plates.skirt_gap_mm;
        let w = (SKIRT_X.1 - SKIRT_X.0 - (SKIRTS - 1) * gap) / SKIRTS;
        for i in 0..SKIRTS {
            let x = SKIRT_X.0 + i * (w + gap);
            m.add(plates::skirt_panel(
                k,
                lod,
                [x, SKIRT_Y.0, z0],
                [x + w, SKIRT_Y.1, z1],
                PAINT,
            ));
        }
    } else {
        m.add(plates::skirt_panel(
            k,
            lod,
            [SKIRT_X.0, SKIRT_Y.0, z0],
            [SKIRT_X.1, SKIRT_Y.1, z1],
            PAINT,
        ));
    }
    m
}

/// The rings of the hull's body, bottom up (the wreck of the tank is built on the same ones, `v6::wreck`).
pub(super) fn body_rings(style: Style, lod: Lod) -> Vec<(Vec<[i32; 2]>, i32)> {
    let c = |v: i32| lod.bevel(v);
    // A tall hull on a narrow lower body (the wheels and the track stand free of it), a fender at 1010 mm
    // that overhangs the track (the sponson), straight sides up to 1050 mm, and a sloped glacis (steeper for
    // Veyran) up to the deck.
    let glacis = if style == Style::Round { 2500 } else { 2200 };
    let mut rings = vec![
        (ring(style, 2950, 3000, 1300, c(150)), 300),
        (ring(style, 3000, 3050, 1300, c(150)), 960),
        (ring(style, 3100, 3250, 1850, c(260)), 1010),
        (ring(style, 3100, 3250, 1850, c(260)), 1050),
        (ring(style, 3000, glacis, 1800, c(320)), DECK),
    ];
    if !lod.has(1) {
        // Level 2: the bottom and the top of the tall body, and the fender.
        rings = vec![rings[0].clone(), rings[2].clone(), rings[4].clone()];
        rings[0].1 = 0;
    }
    rings
}

fn hull(k: &VehicleConfig, style: Style, lod: Lod) -> Mesh {
    let look = k.tank(style == Style::Round);
    let mut hull = both_sides(side(k, lod));
    let rings = body_rings(style, lod);
    let bands = vec![PAINT; rings.len() - 1];
    hull.add(loft(&rings, &bands, Some(PAINT), None));
    // Team: thin worn stripes across the deck (RON: `tanks.<faction>.deck_stripes`).
    for (i, (x0, x1)) in lod_stripes(&look.deck_stripes, lod).into_iter().enumerate() {
        hull.add(team_strip(
            [x0, DECK, -look.deck_half_z],
            [x1, DECK + 18 + (i as i32 % 2) * 6, look.deck_half_z],
            lod,
        ));
    }
    // The front deck: a raised sloped block, short of the glacis.
    let (plate_lo, plate_hi) = ([2000, DECK, -700], [2300, DECK + 110, 700]);
    hull.add(plates::sloped_plate(k, lod, plate_lo, plate_hi, PAINT));
    hull.add(glacis_band(k, lod, plate_lo, plate_hi, look.glacis_band));
    // One diagonal team band on each hull side, on the skirt.
    hull.add(both_sides(side_band(
        lod,
        look.side_band,
        (SKIRT_Y.0, SKIRT_Y.1),
        1855 + k.plates.skirt_mm,
    )));
    // The fender lip over the tracks, both sides.
    hull.add(both_sides(plates::skirt_panel(
        k,
        lod,
        [-2900, 985, 1850],
        [2900, 1050, 1990],
        PAINT,
    )));
    hull.add(plates::grille(k, lod, [-2350, DECK, -700], (1300, 1400), 5));
    hull.add(both_sides(plates::headlight(k, lod, [3190, 1060, 1380])));
    // Stowage: the big drums at the rear corners, bedrolls and a crate on the right fender, crates, tarp and
    // jerrycans on the left.
    let dr = k.stowage.drum.0;
    let drum = |z: i32| stowage::drum(k, lod, [-2850, DECK + dr, z]);
    hull.add(drum(1350));
    hull.add(drum(-1350));
    if !lod.has(1) {
        // Level 2 has no drums: two plain blocks stand in for them, so the far view keeps the same cover
        // over the rear deck stripes (and the same team share) as the full model.
        for z in [1350, -1350] {
            hull.add(super::kit::plain_box(
                [-2850, DECK, z - dr],
                [-1550, DECK + 2 * dr, z + dr],
                PAINT,
            ));
        }
    }
    let r = k.stowage.bedroll.0;
    hull.add(stowage::bedroll(k, lod, [-1000, DECK + r, 1560]));
    hull.add(stowage::bedroll(k, lod, [-1000, DECK + r, 1330]));
    hull.add(stowage::crate_box(k, lod, [800, DECK, 1450]));
    let (cx, cy, cz) = k.stowage.crate_box;
    hull.add(stowage::crate_box(k, lod, [800, DECK, -1830]));
    hull.add(stowage::crate_box(k, lod, [1500, DECK, -1830]));
    hull.add(stowage::tarp(k, lod, [1500, DECK + cy, -1830], (cx, cz)));
    for i in 0..1 {
        hull.add(stowage::jerrycan(k, lod, [-1100 + i * 210, DECK, -1830]));
    }
    hull.add(stowage::tool(k, lod, [-500, DECK, -1810]));
    hull
}

/// Team stripes on both flanks of the turret (G-C1: at most 1.2 m across, here 0.3 m): per `(x0, x1)` a flat quad
/// per step of the turret wall (`plates::turret_wall`), `OFF` mm proud of it. Levels 0 and 1.
pub(super) fn flank_stripes(wall: &[(i32, i32)], stripes: &[(i32, i32)], lod: Lod) -> Mesh {
    const OFF: i32 = 14;
    let mut m = Mesh::new();
    if !lod.has(1) {
        return m;
    }
    for &(x0, x1) in stripes {
        for side in [1, -1] {
            for w in wall.windows(2) {
                let (a, b) = (w[0], w[1]);
                let pts = [
                    [x0, a.0, side * (a.1 + OFF)],
                    [x1, a.0, side * (a.1 + OFF)],
                    [x1, b.0, side * (b.1 + OFF)],
                    [x0, b.0, side * (b.1 + OFF)],
                ];
                m.face(&pts, TEAM, [0, 0, i64::from(side)]);
            }
        }
    }
    m
}

fn turret_node(k: &VehicleConfig, style: Style, lod: Lod) -> Node {
    let round = style == Style::Round;
    let look = k.tank(round);
    let (outer, inner, roof) = plates::turret_roof(style);
    let mut t = plates::cast_turret(k, lod, style);
    t.add(frame(&outer, &inner, roof - 10, roof + 40, PAINT));
    // Thin team stripes across the roof, and down the flanks.
    for (x0, x1) in lod_stripes(&look.roof_stripes, lod) {
        t.add(team_strip(
            [x0, roof + 2, -look.roof_half_z],
            [x1, roof + 14, look.roof_half_z],
            lod,
        ));
    }
    t.add(flank_stripes(
        &plates::turret_wall(style),
        &look.flank_stripes,
        lod,
    ));
    // Fittings on the roof: the commander's cupola with the machine gun, a hatch, the dish, the smoke
    // dischargers and the exhaust.
    t.add(stowage::cupola(k, lod, [-250, roof, 260]));
    t.add(stowage::pintle_mg(
        k,
        lod,
        [-250, roof + k.stowage.cupola_mm.1 + 20, 260],
    ));
    if lod.has(0) {
        t.add(hatch([-250, roof, -400], 220, 8, PAINT2));
    }
    t.add(stowage::dish(k, lod, [-560, roof, -300]));
    let smoke_x = if round { 700 } else { 650 };
    t.add(stowage::smoke_dischargers(k, lod, [smoke_x, roof, 320], 2));
    t.add(stowage::smoke_dischargers(k, lod, [smoke_x, roof, -570], 2));
    t.add(stowage::exhaust(
        k,
        lod,
        [-650, roof, 480],
        if round { 260 } else { 520 },
    ));
    // The bustle at the back: an ammunition crate each side, a brown tarp over the middle, and the antennas
    // at the rear.
    let (cx, cy, cz) = k.stowage.crate_box;
    let bx = if round { -2300 } else { -2250 };
    if !lod.has(1) {
        t.add(super::kit::plain_box(
            [bx, 0, -300 - cz],
            [bx + cx, cy, 300 + cz],
            PAINT2,
        ));
    }
    t.add(stowage::crate_box(k, lod, [bx, 0, 300]));
    t.add(stowage::crate_box(k, lod, [bx, 0, -300 - cz]));
    t.add(stowage::tarp(k, lod, [bx, cy, 300], (cx, cz)));
    t.add(stowage::antenna(k, lod, [bx + 80, cy, -420], 900));
    t.add(stowage::antenna(k, lod, [bx + 80, cy, -640], 520));
    let barrel = Node::part("barrel", GUN_AT, guns(k, style, lod))
        .child(Node::empty("muzzle_l", [MUZZLE_X, 0, -456]))
        .child(Node::empty("muzzle_r", [MUZZLE_X, 0, 456]));
    Node::part("turret", TURRET_AT, t).child(barrel)
}

/// Where the turret sits on the hull, the guns on the turret and the muzzles on the guns.
pub(super) const TURRET_AT: [i32; 3] = [-300, DECK, 0];
pub(super) const GUN_AT: [i32; 3] = [1700, 450, 0];
const MUZZLE_X: i32 = 2870;

/// The twin cannon with its mantlet, a barrel of its own for each faction (RON: `tanks.<faction>`).
pub(super) fn guns(k: &VehicleConfig, style: Style, lod: Lod) -> Mesh {
    let look = k.tank(style == Style::Round);
    let one = |lod: Lod| -> Mesh {
        if lod.has(0) {
            crate::kit::lathe_x(
                &look.barrel.iter().map(|&(r, x)| (r, x)).collect::<Vec<_>>(),
                lod.segs(look.barrel_segs),
                &[METAL],
                None,
                None,
            )
        } else {
            crate::kit::lathe_x(
                &[(165, 0), (165, 2600)],
                lod.segs(16),
                &[METAL],
                Some(METAL),
                None,
            )
        }
    };
    let mut barrels = one(lod)
        .moved([0, 0, 456])
        .with(one(lod).moved([0, 0, -456]));
    let (brake_r, brake_len) = look.brake;
    let brake = |z: i32| plates::muzzle_brake(k, lod, brake_r, brake_len).moved([2550, 0, z]);
    barrels.add(brake(456));
    barrels.add(brake(-456));
    barrels.add(plates::mantlet(k, lod, style));
    barrels
}
