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
use crate::kit::{Lod, Mesh, Model, Node, hatch, loft};
use crate::models::{both_sides, team_frame, team_strip};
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
const SPROCKET_X: i32 = -2800;
const IDLER_X: i32 = 2800;
const WHEEL_X0: i32 = -2000;
const WHEEL_STEP: i32 = 790;
const WHEELS: i32 = 6;
/// The track band's span in `Z`; the wheels stand on its outer face.
const BAND_Z: (i32, i32) = (1400, 1700);
/// Skirt panels: the `X` span and the height range, and the panels per side at level 0.
const SKIRT_X: (i32, i32) = (-2150, 1950);
const SKIRT_Y: (i32, i32) = (470, 1350);
const SKIRTS: i32 = 6;
/// The hull's deck height and the turret ring's.
const DECK: i32 = 1550;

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
        .with_vehicle(kit.paint);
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
        covered: SKIRT_X,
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
    let (z0, z1) = (BAND_Z.1 + 165, BAND_Z.1 + 165 + k.plates.skirt_mm);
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
                PAINT2,
            ));
        }
    } else {
        m.add(plates::skirt_panel(
            k,
            lod,
            [SKIRT_X.0, SKIRT_Y.0, z0],
            [SKIRT_X.1, SKIRT_Y.1, z1],
            PAINT2,
        ));
    }
    m
}

fn hull(k: &VehicleConfig, style: Style, lod: Lod) -> Mesh {
    let c = |v: i32| lod.bevel(v);
    let mut hull = both_sides(side(k, lod));
    // A tall hull: straight sides up to 1000, then a sloped glacis (steeper for Veyran) up to the deck.
    let glacis = if style == Style::Round { 2500 } else { 2200 };
    let mut rings = vec![
        (ring(style, 2950, 3000, 1300, c(150)), 300),
        (ring(style, 3100, 3250, 1850, c(260)), 750),
        (ring(style, 3100, 3250, 1850, c(260)), 1050),
        (ring(style, 3000, glacis, 1800, c(320)), DECK),
    ];
    if !lod.has(1) {
        rings.remove(0);
        rings[0].1 = 0;
    }
    let bands = vec![PAINT; rings.len() - 1];
    hull.add(loft(&rings, &bands, Some(PAINT), None));
    // Team: a stripe across the rear deck and one across the glacis (the concept's two bands).
    hull.add(team_strip(
        [-2850, DECK, -1300],
        [-2050, DECK + 24, 1300],
        lod,
    ));
    hull.add(team_strip([700, DECK, -1150], [1850, DECK + 18, 1150], lod));
    // The front deck: a raised sloped block and a cut plate on it, short of the glacis.
    hull.add(plates::sloped_plate(
        k,
        lod,
        [1950, DECK, -700],
        [2350, DECK + 110, 700],
        PAINT2,
    ));
    hull.add(plates::cut_plate(
        k,
        lod,
        [1850, DECK, -600],
        [1950, DECK + 40, 600],
        100,
        PAINT2,
    ));
    hull.add(plates::grille(k, lod, [-2350, DECK, -700], (1300, 1400), 5));
    hull.add(both_sides(plates::headlight(k, lod, [3075, 1040, 1380])));
    // Stowage: a drum at each rear corner, bedrolls on the right, crate and tarp and jerrycans on the left.
    let dr = k.stowage.drum.0;
    let drum = |z: i32| stowage::drum(k, lod, [-2850, DECK + dr, z]);
    hull.add(drum(1450));
    hull.add(drum(-1450));
    let r = k.stowage.bedroll.0;
    hull.add(stowage::bedroll(k, lod, [-1250, DECK + r, 1470]));
    hull.add(stowage::bedroll(k, lod, [-1250, DECK + r, 1690]));
    hull.add(stowage::crate_box(k, lod, [1300, DECK, -1830]));
    let (cx, cy, cz) = k.stowage.crate_box;
    hull.add(stowage::crate_box(k, lod, [1900, DECK, -1350]));
    hull.add(stowage::tarp(k, lod, [1900, DECK + cy, -1350], (cx, cz)));
    for i in 0..3 {
        hull.add(stowage::jerrycan(k, lod, [-1300 + i * 210, DECK, -1830]));
    }
    hull.add(stowage::spare_links(k, lod, [2000, DECK + 130, 1300], 4));
    hull.add(stowage::tool(k, lod, [-500, DECK, -1810]));
    hull
}

/// Team panels on both flanks of the turret (G-C1: a panel up to 1.2 m across, here 1.1 m): a flat quad per
/// step of the turret wall (`plates::turret_wall`), `OFF` mm proud of it, from `x0` to `x1`. Levels 0 and 1.
fn flank_panels(wall: &[(i32, i32)], x: (i32, i32), lod: Lod) -> Mesh {
    const OFF: i32 = 14;
    let mut m = Mesh::new();
    if !lod.has(1) {
        return m;
    }
    for side in [1, -1] {
        for w in wall.windows(2) {
            let (a, b) = (w[0], w[1]);
            let pts = [
                [x.0, a.0, side * (a.1 + OFF)],
                [x.1, a.0, side * (a.1 + OFF)],
                [x.1, b.0, side * (b.1 + OFF)],
                [x.0, b.0, side * (b.1 + OFF)],
            ];
            m.face(&pts, TEAM, [0, 0, i64::from(side)]);
        }
    }
    m
}

fn turret_node(k: &VehicleConfig, style: Style, lod: Lod) -> Node {
    let round = style == Style::Round;
    let (outer, inner, roof) = plates::turret_roof(style);
    let mut t = plates::cast_turret(k, lod, style);
    t.add(team_frame(&outer, &inner, roof - 10, roof + 40, lod, PAINT));
    let wall = plates::turret_wall(style);
    t.add(flank_panels(
        &wall,
        if round { (-600, 500) } else { (-500, 400) },
        lod,
    ));
    // Fittings on the roof.
    t.add(stowage::cupola(k, lod, [-350, roof, 480]));
    t.add(stowage::pintle_mg(
        k,
        lod,
        [-350, roof + k.stowage.cupola_mm.1 + 20, 480],
    ));
    if lod.has(0) {
        t.add(hatch([-350, roof, -420], 250, 8, PAINT2));
    }
    t.add(stowage::antenna(k, lod, [-900, roof, -600], 700));
    t.add(stowage::antenna(k, lod, [-780, roof, -780], 420));
    t.add(stowage::dish(k, lod, [-500, roof, -650]));
    let smoke_x = if round { 650 } else { -450 };
    t.add(stowage::smoke_dischargers(k, lod, [smoke_x, roof, 440], 2));
    t.add(stowage::smoke_dischargers(k, lod, [smoke_x, roof, -688], 2));
    t.add(stowage::exhaust(
        k,
        lod,
        [-700, roof, 700],
        if round { 260 } else { 520 },
    ));
    // The rear bin.
    t.add(plates::armour_plate(
        k,
        lod,
        [-1750, 100, -820],
        [-1280, 580, 820],
        PAINT2,
    ));
    // A brown tarp over the rear bin.
    t.add(stowage::tarp(k, lod, [-1750, 580, -820], (470, 1640)));
    // The twin cannon, a barrel of its own for each faction: Meridian a slim round tube that steps
    // up to a thicker front half, Veyran an eight-sided shroud that steps down to a thin tip.
    let one = |lod: Lod| -> Mesh {
        if lod.has(0) {
            if round {
                crate::kit::lathe_x(
                    &[(120, 0), (120, 1200), (150, 1260), (150, 2550)],
                    lod.segs(16),
                    &[METAL],
                    None,
                    None,
                )
            } else {
                crate::kit::lathe_x(
                    &[(195, 0), (195, 1450), (140, 1530), (140, 2550)],
                    8,
                    &[METAL],
                    None,
                    None,
                )
            }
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
    let (brake_r, brake_len) = if round { (120, 300) } else { (140, 300) };
    let brake = |z: i32| plates::muzzle_brake(k, lod, brake_r, brake_len).moved([2550, 0, z]);
    barrels.add(brake(456));
    barrels.add(brake(-456));
    barrels.add(plates::mantlet(k, lod, style));
    let muzzle = 2870;
    let barrel = Node::part("barrel", [1250, 400, 0], barrels)
        .child(Node::empty("muzzle_l", [muzzle, 0, -456]))
        .child(Node::empty("muzzle_r", [muzzle, 0, 456]));
    Node::part("turret", [-300, DECK, 0], t).child(barrel)
}
