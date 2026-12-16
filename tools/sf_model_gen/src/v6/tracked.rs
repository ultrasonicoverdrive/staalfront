//! The light tanks, the siege artillery and the harvesters of set v6 (WP11.12j2), built from the vehicle kit
//! (`v6/kit`) after the concept art, for both factions: Meridian is a sand with light blotches under rounded
//! castings, Veyran a light steel under flat facets. Like the heavy tank (`v6/heavy_tank.rs`) every one has road
//! wheels that stand free under a fender lip with a short skirt, brown stowage, thin worn team stripes (no panel
//! over 1.2 m, G-C1) and the node tree of its set v5 twin (`hull` > `turret` > `barrel` > `muzzle`; the harvester's
//! `turret` and `barrel` are empty).
//!
//! The recipes say where a piece sits; the barrel profiles, the stripe layouts and the size of the running gear are
//! in `assets/design/model_paint_vehicle.ron` (`units`, by stem). Written from `assets/design/sheets/<stem>.ron`,
//! which are read off the concept images; `tests/design_sheets.rs` holds each model to its sheet.

use super::heavy_tank::flank_stripes;
use super::kit::running_gear::{self as gear, TrackLayout};
use super::kit::{VehicleConfig, plain_box, plates, stowage};
use crate::kit::{
    Lod, Mesh, Model, Node, bevel_box, chamfer_rect, cuboid, extrude_z1, frame, hatch, lathe_x,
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
    Model::new(
        &stem,
        pal.materials_with_stowage(style.faction()),
        |lod| match kind {
            Kind::LightTank => light_tank(&k, &g, &look, style, lod),
            Kind::SiegeArtillery => siege_artillery(&k, &g, &look, style, lod),
            Kind::Harvester => harvester(&k, &g, &look, style, lod),
        },
    )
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
fn flipped(mut m: Mesh) -> Mesh {
    for t in &mut m.tris {
        t.v.swap(1, 2);
    }
    m
}

/// A turret or casemate shell of rings: the rings and the wall `(height, half width)` points the flank stripes
/// follow, and the roof height.
struct Shell {
    rings: Vec<(Vec<[i32; 2]>, i32)>,
    wall: Vec<(i32, i32)>,
    roof: i32,
}

/// The barrel of a look: the lathe of its profile, with the muzzle brake when it has one, in the barrel frame.
fn barrel_mesh(k: &VehicleConfig, look: &super::kit::config::UnitLook, lod: Lod) -> Mesh {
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

// ---- Light tank --------------------------------------------------------------------------

const L_DECK: i32 = 1150;

fn light_tank(
    k: &VehicleConfig,
    g: &VehicleConfig,
    look: &super::kit::config::UnitLook,
    style: Style,
    lod: Lod,
) -> Vec<Node> {
    let round = style == Style::Round;
    let c = |v: i32| lod.bevel(v);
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
    hull.add(body(
        k,
        style,
        lod,
        &Body {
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
        },
    ));
    hull.add(both_sides(skirts(
        k,
        lod,
        (-2300, 2300),
        (830, 1110),
        1405,
        4,
    )));
    // Team: thin worn stripes across the deck (RON: `units.<stem>.deck_stripes`).
    for (i, (x0, x1)) in look.deck_stripes.iter().enumerate() {
        if !lod.has(1) && i != 0 {
            continue;
        }
        hull.add(team_strip(
            [*x0, L_DECK, -look.deck_half_z],
            [*x1, L_DECK + 18 + (i as i32 % 2) * 6, look.deck_half_z],
            lod,
        ));
    }
    // The front deck: a raised plate, the driver's hatch and the headlights.
    hull.add(plates::sloped_plate(
        k,
        lod,
        [1600, L_DECK, -600],
        [1950, L_DECK + 90, 600],
        PAINT,
    ));
    if lod.has(0) {
        hull.add(hatch([1250, L_DECK, -500], 200, 8, PAINT2));
    }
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
    hull.add(stowage::drum(k, lod, [-2350, L_DECK + dr, 950]));
    if !lod.has(1) {
        hull.add(plain_box(
            [-2350, L_DECK, 650],
            [-1050, L_DECK + 2 * dr, 1250],
            PAINT,
        ));
    }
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
    for &(x0, x1) in look.roof_stripes.iter().filter(|_| lod.has(1)) {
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
    // The bustle: a crate and a brown tarp at the back, the antennas.
    let bx = if round { -1500 } else { -1450 };
    t.add(stowage::crate_box(k, lod, [bx, 0, -cz / 2]));
    t.add(stowage::tarp(k, lod, [bx, cy, -cz / 2], (cx, cz)));
    t.add(stowage::antenna(k, lod, [bx + 100, cy, -330], 900));
    t.add(stowage::antenna(k, lod, [bx + 100, cy, 330], 520));
    if !lod.has(1) {
        t.add(plain_box([bx, 0, -cz / 2], [bx + cx, cy, cz / 2], PAINT2));
    }
    // The gun: a mantlet and the barrel of the file (RON: `units.<stem>.barrel`).
    let mut barrel = barrel_mesh(k, look, lod);
    barrel.add(if round {
        bevel_box([-60, -230, -520], [300, 230, 520], c(80), PAINT2, PAINT2)
    } else {
        let mut m = plain_box([-60, -240, -540], [320, 260, 540], PAINT2);
        if lod.has(0) {
            m.add(cuboid([321, -50, -400], [340, 90, 400], PAINT2).toned(crate::kit::RECESS));
        }
        m
    });
    let barrel = Node::part("barrel", [1150, 380, 0], barrel)
        .child(Node::empty("muzzle", [look.muzzle_x, 0, 0]));
    let turret = Node::part("turret", [-100, L_DECK, 0], t).child(barrel);
    vec![Node::part("hull", [0, 0, 0], hull).child(turret)]
}

fn light_shell(round: bool, lod: Lod) -> Shell {
    use super::kit::plates::facets;
    let c = |v: i32| lod.bevel(v);
    let (rings, wall, roof) = if round {
        (
            vec![
                (shifted(&chamfer_rect(1150, 940, c(320)), 100, 0), 0),
                (shifted(&chamfer_rect(1230, 1000, c(340)), 100, 0), 240),
                (shifted(&chamfer_rect(1150, 960, c(350)), 100, 0), 480),
                (shifted(&chamfer_rect(920, 780, c(310)), 100, 0), 660),
                (shifted(&chamfer_rect(640, 520, c(230)), 100, 0), 760),
            ],
            vec![(240, 1000), (480, 960), (660, 780), (760, 520)],
            760,
        )
    } else {
        (
            vec![
                (facets(1250, 550, 700, 980, 280), 0),
                (facets(1300, 500, 660, 1040, 300), 260),
                (facets(1200, 420, 580, 960, 280), 520),
                (facets(900, 300, 420, 720, 200), 730),
            ],
            vec![(260, 1040), (520, 960), (730, 720)],
            730,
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

const S_DECK: i32 = 1100;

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
    let mut hull = both_sides(side(g, lod, &chassis));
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
    hull.add(both_sides(skirts(
        k,
        lod,
        (-2450, 2450),
        (880, 1180),
        1475,
        5,
    )));
    // Team: thin stripes across the rear deck behind the gun mount.
    for (i, (x0, x1)) in look.deck_stripes.iter().enumerate() {
        if !lod.has(1) && i != 0 {
            continue;
        }
        hull.add(team_strip(
            [*x0, S_DECK, -look.deck_half_z],
            [*x1, S_DECK + 18 + (i as i32 % 2) * 6, look.deck_half_z],
            lod,
        ));
    }
    hull.add(both_sides(plates::headlight(k, lod, [2700, 920, 1330])));
    // The casemate at the front: a low armoured box, rounded or faceted, with the commander's cupola.
    let cas = casemate(round, lod);
    hull.add(loft(
        &cas.rings,
        &vec![PAINT; cas.rings.len() - 1],
        Some(PAINT),
        None,
    ));
    let roof = cas.roof;
    for &(x0, x1) in look.roof_stripes.iter().filter(|_| lod.has(1)) {
        hull.add(team_strip(
            [x0, roof, -look.roof_half_z],
            [x1, roof + 14, look.roof_half_z],
            lod,
        ));
    }
    hull.add(flank_stripes(&cas.wall, &look.flank_stripes, lod));
    hull.add(stowage::cupola(k, lod, [1950, roof, -480]));
    hull.add(stowage::pintle_mg(k, lod, [2450, roof - 450, 500]));
    if lod.has(0) {
        hull.add(hatch([1950, roof, 480], 210, 8, PAINT2));
    }
    // Stowage on the rear deck: two shells, crates and a brown tarp, a drum.
    let (cx, cy, cz) = k.stowage.crate_box;
    hull.add(stowage::crate_box(k, lod, [-1750, S_DECK, 920]));
    hull.add(stowage::tarp(k, lod, [-1750, S_DECK + cy, 920], (cx, cz)));
    hull.add(stowage::crate_box(k, lod, [-1750, S_DECK, -1440]));
    if round {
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
        if lod.has(1) {
            hull.add(railing(
                [-2950, S_DECK, -1250],
                [-2950, S_DECK, 1250],
                650,
                4,
                METAL,
            ));
        }
        hull.add(extrude_z1(
            &[[-3250, 0], [-3130, 0], [-3030, 900], [-3150, 900]],
            -1000,
            1000,
            PAINT2,
        ));
        hull.add(both_sides(plain_box(
            [-3100, 350, 650],
            [-2750, 500, 800],
            PAINT2,
        )));
    } else {
        hull.add(stowage::exhaust(k, lod, [-2450, S_DECK, 1050], 1000));
        hull.add(stowage::drum(
            k,
            lod,
            [-2150, S_DECK + k.stowage.drum.0, -950],
        ));
        // The spade: a blade with spikes.
        hull.add(extrude_z1(
            &[[-3250, 100], [-3130, 100], [-3030, 900], [-3150, 900]],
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
            for i in 0..5 {
                let z = -800 + i * 400;
                hull.add(extrude_z1(
                    &[[-3250, 100], [-3400, 70], [-3250, 340]],
                    z - 70,
                    z + 70,
                    METAL,
                ));
            }
        }
    }
    hull.add(stowage::antenna(k, lod, [-2700, S_DECK, -1300], 1700));
    // The gun mount (the `turret`): a base ring, two cheeks, recoil tubes; it carries the barrel.
    let mut mount = lathe_z_disc(lod);
    for sz in [-1, 1] {
        mount.add(extrude_z1(
            &[[-650, 150], [700, 150], [520, 1450], [-350, 1450]],
            if sz > 0 { 560 } else { -660 },
            if sz > 0 { 660 } else { -560 },
            PAINT,
        ));
    }
    mount.add(plain_box([-700, 150, -560], [-200, 1100, 560], PAINT2));
    if lod.has(1) {
        for z in [-330, 330] {
            mount.add(
                lathe_x(
                    &[(70, 0), (70, 1500)],
                    lod.segs(8),
                    &[METAL],
                    Some(METAL),
                    None,
                )
                .moved([-100, 1150 + 260, z]),
            );
        }
    }
    // The barrel: breech block, cradle and tube (RON: `units.<stem>.barrel`).
    let mut barrel = barrel_mesh(k, look, lod);
    barrel.add(plain_box([-480, -230, -230], [0, 230, 230], PAINT2));
    if !round && lod.has(0) {
        barrel.add(plain_box([200, 250, -250], [900, 330, 250], PAINT2));
    }
    let barrel = Node::part("barrel", [300, 1150, 0], barrel)
        .child(Node::empty("muzzle", [look.muzzle_x, 0, 0]));
    let turret = Node::part("turret", [-1000, S_DECK, 0], mount).child(barrel);
    vec![Node::part("hull", [0, 0, 0], hull).child(turret)]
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

fn casemate(round: bool, lod: Lod) -> Shell {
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

const H_DECK: i32 = 900;
/// The bin's mouth and the cab's roof (the harvester's recipe and the stripes by `x` share them).
const H_BIN_TOP: i32 = 2700;
const H_CAB_ROOF: i32 = 2350;
/// The bonnet's top, and the `x` where it begins: a roof stripe from here on lies on the bonnet.
const H_BONNET_TOP: i32 = 1450;
const H_BONNET_X: i32 = 1650;

fn harvester(
    k: &VehicleConfig,
    g: &VehicleConfig,
    look: &super::kit::config::UnitLook,
    style: Style,
    lod: Lod,
) -> Vec<Node> {
    let round = style == Style::Round;
    let c = |v: i32| lod.bevel(v);
    let chassis = Chassis {
        sprocket_x: -2300,
        idler_x: 2300,
        wheel_x0: -1250,
        wheel_step: 830,
        wheels: 4,
        band: (1200, 1450),
        covered: (0, 0),
    };
    let mut hull = both_sides(side(g, lod, &chassis));
    // The chassis: a narrow body between the tracks, which stand free on both sides.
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
    // The cab behind the bonnet, the bin behind the cab.
    let cab = if round {
        vec![
            (shifted(&chamfer_rect(750, 1000, c(220)), 900, 0), H_DECK),
            (shifted(&chamfer_rect(750, 1000, c(220)), 900, 0), 1900),
            (shifted(&chamfer_rect(650, 920, c(280)), 920, 0), H_CAB_ROOF),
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
    // Windows (dark glass): the windscreen on the front face and a strip down each side.
    if lod.has(1) {
        let half = if round { 800 } else { 450 };
        hull.add(
            plain_box(
                [H_BONNET_X, 1400, -half],
                [H_BONNET_X + 18, 1850, half],
                METAL,
            )
            .toned(crate::kit::RECESS),
        );
        hull.add(both_sides(
            plain_box([400, 1450, 1000], [1200, 1850, 1018], METAL).toned(crate::kit::RECESS),
        ));
    }
    // The bonnet and the headlights.
    if round {
        hull.add(bevel_box(
            [H_BONNET_X, H_DECK, -850],
            [2800, H_BONNET_TOP, 850],
            c(110),
            PAINT,
            PAINT,
        ));
    } else {
        hull.add(extrude_z1(
            &[
                [H_BONNET_X, H_DECK],
                [2800, H_DECK],
                [2800, 1200],
                [2500, H_BONNET_TOP],
                [H_BONNET_X, H_BONNET_TOP],
            ],
            -850,
            850,
            PAINT,
        ));
    }
    hull.add(both_sides(plates::headlight(k, lod, [2780, 1000, 650])));
    // The bin (the hopper): flaring walls, a rim, brown ore inside.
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
    if lod.has(1) {
        let inner: Vec<_> = [1250, H_BIN_TOP - 60]
            .iter()
            .map(|&y| (bin(130, y), y))
            .collect();
        hull.add(flipped(loft(&inner, &[STOWAGE], None, None)));
    }
    let ore = 2200;
    let pts: Vec<[i32; 3]> = bin(130, ore).iter().map(|p| [p[0], ore, p[1]]).collect();
    let mut floor = Mesh::new();
    floor.face(&pts, STOWAGE, [0, 1, 0]);
    hull.add(floor);
    // Team: thin stripes across the bin's mouth, on the cab roof and the bonnet, down the bin's flanks.
    for (i, (x0, x1)) in look.deck_stripes.iter().enumerate() {
        if !lod.has(1) && i != 0 {
            continue;
        }
        hull.add(team_strip(
            [*x0, H_BIN_TOP, -look.deck_half_z],
            [*x1, H_BIN_TOP + 18, look.deck_half_z],
            lod,
        ));
    }
    for &(x0, x1) in &look.roof_stripes {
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
    hull.add(flank_stripes(&wall, &look.flank_stripes, lod));
    // The scoop at the front: a blade on two arms with side plates, a roller and teeth.
    hull.add(both_sides(plain_box(
        [2700, 300, 1000],
        [3300, 480, 1160],
        PAINT2,
    )));
    hull.add(extrude_z1(
        &[[3100, 200], [3750, 120], [3900, 900], [3100, 1000]],
        -1300,
        1300,
        PAINT2,
    ));
    if lod.has(1) {
        hull.add(both_sides(extrude_z1(
            &[[3100, 150], [3850, 100], [3950, 950], [3100, 1050]],
            1300,
            1350,
            PAINT,
        )));
        hull.add(
            lathe_z(
                &[(240, -1250), (240, 1250)],
                lod.segs(8),
                &[PAINT2],
                Some(PAINT2),
                Some(PAINT2),
            )
            .moved([3450, 600, 0]),
        );
    }
    if lod.has(0) {
        for i in 0..4 {
            let z = -1000 + i * 660;
            hull.add(extrude_z1(
                &[[3750, 120], [4050, 80], [3800, 320]],
                z - 80,
                z + 80,
                METAL,
            ));
        }
    }
    // Pipes and fittings: two exhausts beside the cab, a drum at the rear, a crate and a brown tarp on the
    // deck, the antennas.
    hull.add(stowage::exhaust(k, lod, [300, H_DECK, 1100], 1900));
    if lod.has(0) {
        hull.add(stowage::exhaust(k, lod, [300, H_DECK, -1100], 1900));
        hull.add(hatch([700, H_CAB_ROOF, 0], 220, 8, PAINT2));
    }
    hull.add(stowage::drum(
        k,
        lod,
        [-2900, H_DECK + k.stowage.drum.0, 1350],
    ));
    let (cx, cy, cz) = k.stowage.crate_box;
    hull.add(stowage::crate_box(k, lod, [1900, H_BONNET_TOP, -cz / 2]));
    hull.add(stowage::tarp(
        k,
        lod,
        [1900, H_BONNET_TOP + cy, -cz / 2],
        (cx, cz),
    ));
    hull.add(stowage::antenna(k, lod, [500, H_CAB_ROOF, 700], 900));
    hull.add(stowage::antenna(k, lod, [500, H_CAB_ROOF, -700], 600));
    let turret = Node::empty("turret", [0, 1580, 0]).child(Node::empty("barrel", [0, 0, 0]));
    vec![Node::part("hull", [0, 0, 0], hull).child(turret)]
}
