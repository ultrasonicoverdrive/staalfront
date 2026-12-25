//! The burnt-out heavy tanks of set v6 (WP11.12n-2): what is left of [`super::heavy_tank`]. The hull's body, the wheels,
//! the turret shell and the guns are the living tank's own pieces, so its shape stays; the recipe opens the hatches,
//! tears one side, blows the engine deck out, throws one track beside the hull and lets the other hang slack, and
//! leaves the stowage, the aerials and the player's colour out. Nodes `hull` > `turret` > `barrel` like the living tank;
//! `fx_fire_engine` and `fx_smoke_0` on the hull and `fx_fire_turret` on the turret say where it burns.
//!
//! How it is painted and how far it leans is in `assets/design/wreck_v6.ron` ([`WreckConfig`]); see
//! `docs/rules/wreck_models.md`.

use serde::Deserialize;

use super::heavy_tank::{self as living, BAND_Z, DECK, GUN_AT, TURRET_AT};
use super::kit::running_gear as gear;
use super::kit::{VehicleConfig, plain_box, plates, stowage};
use crate::kit::{Lod, Mat, Mesh, Model, Node, P, extrude_z1, frame, lathe, loft, ngon, shifted};
use crate::paint::burnt::Burnt;
use crate::palette::{Palette, slot::*};
use crate::units::Style;

/// The shipped file.
pub const WRECK_RON: &str = include_str!("../../../../assets/design/wreck_v6.ron");

/// The stems of the wrecks, Meridian first.
pub const STEMS: [&str; 2] = ["meridian_wreck_heavy_tank", "veyran_wreck_heavy_tank"];

/// The paint left on one wreck.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub stem: String,
    pub paint: [u8; 3],
}

/// How far the soot of each fire reaches, in millimetres.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SootReach {
    pub engine: i32,
    pub commander: i32,
    pub loader: i32,
    pub tear: i32,
    pub driver: i32,
    pub ring: i32,
}

/// The numbers of the wrecks.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WreckConfig {
    pub side: u32,
    /// Half-angle tangents `(p, q)`, see [`Mesh::turned`].
    pub hull_list: (i32, i32),
    pub turret_list: (i32, i32),
    pub gun_droop: (i32, i32),
    pub soot_reach: SootReach,
    pub burnt: Burnt,
    pub looks: Vec<Look>,
}

impl WreckConfig {
    /// Parse and check the file.
    ///
    /// # Errors
    /// Text naming the field when it does not parse or is out of range.
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: Self = ron::from_str(text).map_err(|e| e.to_string())?;
        if !c.side.is_power_of_two() || !(64..=1024).contains(&c.side) {
            return Err(format!("side = {}: a power of two up to 1024", c.side));
        }
        for (n, (p, q)) in [
            ("hull_list", c.hull_list),
            ("turret_list", c.turret_list),
            ("gun_droop", c.gun_droop),
        ] {
            // Up to 11 degrees: more and the hull's edge goes through the wheels.
            if p < 0 || q <= 0 || q > 1000 || p * 10 > q {
                return Err(format!("{n} = ({p}, {q}): 0 to 1/10"));
            }
        }
        let s = c.soot_reach;
        for v in [s.engine, s.commander, s.loader, s.tear, s.driver, s.ring] {
            if !(100..=6000).contains(&v) {
                return Err(format!("soot_reach = {v}: 100 to 6000"));
            }
        }
        c.burnt.check()?;
        for s in STEMS {
            if c.looks.iter().filter(|l| l.stem == s).count() != 1 {
                return Err(format!("looks: `{s}` must be there once"));
            }
        }
        Ok(c)
    }

    /// The shipped file.
    ///
    /// # Panics
    /// When it does not parse (a test pins it).
    pub fn shipped() -> Self {
        Self::parse(WRECK_RON).expect("assets/design/wreck_v6.ron")
    }
}

/// The style of a stem of [`STEMS`], `None` for any other model.
pub fn style_of(stem: &str) -> Option<Style> {
    match stem {
        "meridian_wreck_heavy_tank" => Some(Style::Round),
        "veyran_wreck_heavy_tank" => Some(Style::Angular),
        _ => None,
    }
}

/// `<stem>.glb` of every wreck.
pub fn files() -> Vec<(String, Vec<u8>)> {
    [Style::Round, Style::Angular]
        .into_iter()
        .map(|s| {
            let v = vehicle(s);
            (format!("{}.glb", v.model.stem), v.painted.glb)
        })
        .collect()
}

/// The wreck of the heavy tank of `style`, unpainted.
pub fn model(style: Style) -> Model {
    let k = VehicleConfig::shipped();
    let w = WreckConfig::shipped();
    let stem = format!("{}_wreck_heavy_tank", style.faction());
    let mut materials = Palette::shipped().materials_with_stowage(style.faction());
    // No player colour: the third slot is one more plain paint.
    materials[2].name = "paint3".to_owned();
    Model::new(&stem, materials, |lod| {
        vec![
            Node::part("hull", [0, 0, 0], hull(&k, &w, style, lod))
                .child(turret(&k, &w, style, lod))
                .child(Node::empty("fx_fire_engine", ENGINE))
                .child(Node::empty("fx_smoke_0", [ENGINE[0], 1750, 0])),
        ]
    })
}

/// The painter's numbers for a wreck: the shipped ones with the burnt paint and the track links of the kit.
pub fn paint_config(style: Style) -> crate::paint::Config {
    let k = VehicleConfig::shipped();
    let w = WreckConfig::shipped();
    let stem = format!("{}_wreck_heavy_tank", style.faction());
    let mut cfg = crate::paint::Config::shipped()
        .for_model(&stem)
        .with_vehicle(k.paint);
    cfg.side = w.side;
    cfg.hide_inner_node = "hull".to_owned();
    cfg.hide_inner_z_mm = 900;
    cfg.hide_inner_top_mm = Some(960);
    let mut burnt = w.burnt;
    let look = w.looks.iter().find(|l| l.stem == stem);
    burnt.paint = look.expect("checked on load").paint;
    let roof = TURRET_AT[1] + plates::roof_height(style);
    let s = w.soot_reach;
    burnt.spots = vec![
        (ENGINE, s.engine),
        ([TURRET_AT[0] + CUPOLA.0[0], roof, CUPOLA.0[1]], s.commander),
        ([TURRET_AT[0] + LOADER.0[0], roof, LOADER.0[1]], s.loader),
        ([950, 1350, -1500], s.tear),
        ([DRIVER.0[0], DECK, DRIVER.0[1]], s.driver),
        ([DRIVER.0[0], DECK, -DRIVER.0[1]], s.driver),
    ];
    // Flames came out all round under the turret.
    let ring = ngon(1400, 16, false).into_iter();
    burnt
        .spots
        .extend(ring.map(|p| ([TURRET_AT[0] + p[0], DECK, p[1]], s.ring)));
    cfg.burnt = Some(burnt);
    cfg
}

/// The painted wreck of the heavy tank of `style`.
pub fn vehicle(style: Style) -> crate::Vehicle {
    let model = model(style);
    let painted = crate::paint::paint_named(&model, &paint_config(style), &model.stem);
    crate::Vehicle { model, painted }
}

// ---- Holes, lids and bent plate -----------------------------------------------------------

/// The middle of the blown engine deck.
const ENGINE: P = [-2420, 1400, 0];
/// The holes of the hatches, `(x, z)` and radius: the two in the turret roof (turret frame) and the drivers' in the front
/// deck (one each side).
const CUPOLA: ([i32; 2], i32) = ([-250, 260], 260);
const LOADER: ([i32; 2], i32) = ([-250, -400], 200);
const DRIVER: ([i32; 2], i32) = ([1830, 900], 210);

/// The tone of the inside of a hole (`burnt.hole_tone` of the file or darker) and of what sticks out of the dark.
const DARK: u16 = 90;
const DIM: u16 = 420;

/// The lining of a hole: the walls over the `edges` of a convex `outline`, seen from inside, and the floor.
fn lining(outline: &[[i32; 2]], edges: &[usize], y: (i32, i32), floor: bool) -> Mesh {
    let n = outline.len() as i64;
    let mid = [0, 1].map(|k| outline.iter().map(|p| i64::from(p[k])).sum::<i64>());
    let mut m = Mesh::new();
    for &e in edges {
        let (a, b) = (outline[e], outline[(e + 1) % outline.len()]);
        let inwards = |k: usize| mid[k] * 2 - i64::from(a[k] + b[k]) * n;
        m.face(
            &[
                [a[0], y.0, a[1]],
                [b[0], y.0, b[1]],
                [b[0], y.1, b[1]],
                [a[0], y.1, a[1]],
            ],
            PAINT,
            [inwards(0), 0, inwards(1)],
        );
    }
    if floor {
        let pts: Vec<P> = outline.iter().map(|p| [p[0], y.0, p[1]]).collect();
        m.face(&pts, PAINT, [0, 1, 0]);
    }
    m.toned(DARK)
}

/// A hatch blown open on the plane `y` of `shell`: the hole with its dark lining, a collar `h` high and the lid, hinged
/// at the back and thrown `lean` (a half-angle tangent) round it. Far levels draw the hole as a dark lid.
fn open_hatch(shell: &mut Mesh, lod: Lod, at: ([i32; 2], i32), y: i32, h: i32, lean: (i32, i32)) {
    let ([x, z], r) = at;
    let ring = |r: i32| shifted(&ngon(r, 8, true), x, z);
    let hole = ring(r);
    if lod.has(0) {
        *shell = std::mem::take(shell).cut(&hole, y - 420, y + 60);
        let all: Vec<usize> = (0..8).collect();
        shell.add(lining(&hole, &all, (y - 420, y + h), true));
        shell.add(frame(&ring(r + 50), &hole, y - 5, y + h, PAINT));
    } else {
        let pts: Vec<P> = hole.iter().map(|p| [p[0], y + 12, p[1]]).collect();
        let mut m = Mesh::new();
        m.face(&pts, PAINT, [0, 1, 0]);
        shell.add(m.toned(DARK));
    }
    // The far level keeps the commander's lid, the highest thing on the wreck.
    if lod.has(1) || at == CUPOLA {
        let r = r + 45;
        let t = 55;
        let lid = if lod.has(0) {
            lathe(&[(r, 0), (r, t)], 8, &[PAINT], Some(PAINT), None)
                .with(lathe(&[(r, 0), (r - 30, -20)], 8, &[METAL], None, Some(PAINT)).toned(700))
        } else {
            // Two faces without a rim, which is under a pixel here.
            let mut m = Mesh::new();
            for (y, up) in [(t, 1), (0, -1)] {
                let pts: Vec<P> = ngon(r, 8, true).iter().map(|p| [p[0], y, p[1]]).collect();
                m.face(&pts, PAINT, [0, up, 0]);
            }
            m
        };
        shell.add(
            lid.moved([r, 0, 0])
                .turned(2, lean.0, lean.1)
                .moved([x - r - 20, y + h, z]),
        );
    }
}

/// A piece of plate bent out of its place: from the edge `a`-`b` to the torn edge `c`-`d`, both faces.
fn bent(a: P, b: P, c: P, d: P, out: [i64; 3], mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    for (pts, out, off) in [
        ([a, b, c], out, 0),
        ([a, c, d], out, 0),
        ([a, b, c], out.map(|v| -v), 1),
        ([a, c, d], out.map(|v| -v), 1),
    ] {
        // The inner face lies 14 mm behind the outer one, so the two do not share their edges' paint.
        let pts = pts.map(|p| [0, 1, 2].map(|k| p[k] + off * 14 * out[k].signum() as i32));
        m.face(&pts, mat, out);
    }
    m
}

// ---- The hull -----------------------------------------------------------------------------

/// The tear in the left side (`-Z`): the great hole and a rip at each end of it, seen from above. It goes through the
/// deck's edge, the side and the fender.
const TEAR: [[i32; 2]; 5] = [
    [330, -2100],
    [1560, -2100],
    [1430, -1330],
    [960, -1010],
    [420, -1240],
];
const RIP_FRONT: [[i32; 2]; 3] = [[1540, -2100], [2130, -2100], [1300, -1500]];
const RIP_REAR: [[i32; 2]; 3] = [[-160, -2100], [340, -2100], [430, -1420]];
/// The blown engine deck.
const BAY: [[i32; 2]; 5] = [
    [-2840, -560],
    [-2060, -720],
    [-1960, 120],
    [-2090, 690],
    [-2790, 640],
];

fn hull(k: &VehicleConfig, w: &WreckConfig, style: Style, lod: Lod) -> Mesh {
    let (p, q) = w.hull_list;
    // The body leans to the side that has no track any more; the wheels and what lies on the ground do not.
    body(k, style, lod)
        .turned(0, -p, q)
        .with(right_side(k, lod))
        .with(left_side(k, lod))
        .with(ground(k, lod))
}

fn body(k: &VehicleConfig, style: Style, lod: Lod) -> Mesh {
    let rings = living::body_rings(style, lod);
    let bands = vec![PAINT; rings.len() - 1];
    let mut m = loft(&rings, &bands, Some(PAINT), None);
    for z in [(1850, 1990), (-1990, -1850)] {
        m.add(plates::skirt_panel(
            k,
            lod,
            [-2900, 985, z.0],
            [2900, 1050, z.1],
            PAINT,
        ));
    }
    if lod.has(1) {
        m = m.cut(&TEAR, 700, DECK + 100).cut(&BAY, 950, DECK + 100);
        if lod.has(0) {
            for (rip, inner) in [(&RIP_FRONT, 1), (&RIP_REAR, 2)] {
                m = m.cut(rip, 700, DECK + 100);
                m.add(lining(rip, &[inner], (1005, DECK), false));
            }
        }
        m.add(lining(&TEAR, &[1, 4], (1005, DECK), false));
        m.add(lining(&TEAR, &[2, 3], (700, DECK), false));
        m.add(lining(
            &[[450, -1290], [1400, -1290], [960, -1010]],
            &[],
            (700, DECK),
            true,
        ));
        m.add(lining(&BAY, &[0, 1, 2, 3, 4], (950, DECK), true));
        m.add(torn_plate(lod));
        m.add(engine_bay(lod));
    } else {
        for (o, y) in [(&TEAR[..], DECK + 12), (&BAY[..], DECK + 12)] {
            let pts: Vec<P> = o.iter().map(|p| [p[0], y, p[1].max(-1800)]).collect();
            let mut dark = Mesh::new();
            dark.face(&pts, PAINT, [0, 1, 0]);
            m.add(dark.toned(DARK));
        }
    }
    m.add(plates::sloped_plate(
        k,
        lod,
        [2090, DECK, -640],
        [2330, DECK + 110, 640],
        PAINT,
    ));
    for (side, lean) in [(1, (3, 2)), (-1, (12, 5))] {
        let ([x, z], r) = DRIVER;
        open_hatch(&mut m, lod, ([x, z * side], r), DECK, 45, lean);
    }
    m.add(plates::headlight(k, lod, [3190, 1060, 1380]));
    // One drum is still there, burst and knocked askew.
    let r = k.stowage.drum.0;
    m.add(
        stowage::drum(k, lod, [0, r, 0])
            .turned(1, 1, 14)
            .moved([-2800, DECK - 10, 1300]),
    );
    m
}

/// The plate the blast bent out round the tear, and two frames of the hull standing in the dark.
fn torn_plate(lod: Lod) -> Mesh {
    let mut m = Mesh::new();
    let y = DECK;
    m.add(bent(
        [1430, y, -1330],
        [1530, y, -1790],
        [1880, y + 330, -1900],
        [1700, y + 420, -1480],
        [-1, 2, 0],
        PAINT,
    ));
    m.add(bent(
        [420, y, -1300],
        [360, y, -1790],
        [20, y + 260, -1960],
        [130, y + 380, -1420],
        [1, 2, 0],
        PAINT,
    ));
    m.add(bent(
        [1500, 1060, -1850],
        [1490, 1480, -1800],
        [1790, 1420, -2330],
        [1840, 1120, -2290],
        [1, 0, -1],
        PAINT,
    ));
    m.add(bent(
        [380, 1060, -1850],
        [390, 1490, -1800],
        [60, 1380, -2290],
        [90, 1000, -2380],
        [-1, 0, -1],
        PAINT,
    ));
    if lod.has(0) {
        m.add(bent(
            [560, 1020, -1860],
            [1120, 1010, -1860],
            [1010, 790, -2300],
            [700, 700, -2240],
            [0, 2, -1],
            PAINT,
        ));
        for x in [660, 1130] {
            m.add(
                plain_box([0, 0, -40], [70, 800, 40], PAINT)
                    .turned(0, -1, 9)
                    .moved([x, 700, -1270])
                    .toned(DIM),
            );
        }
        m.add(
            plain_box([330, 1330, -1700], [1150, 1390, -1640], PAINT)
                .toned(DIM + 200)
                .turned(1, 1, 60),
        );
    }
    m
}

/// What is left in the engine bay: the block, three louvres that sagged into the hole and the cover, thrown back.
fn engine_bay(lod: Lod) -> Mesh {
    let mut m = plain_box([-2680, 950, -330], [-2180, 1340, 330], METAL).toned(DIM);
    m.add(bent(
        [-2790, DECK, 620],
        [-2100, DECK, 680],
        [-2040, DECK + 420, 960],
        [-2720, DECK + 340, 980],
        [0, 2, -1],
        PAINT,
    ));
    if lod.has(0) {
        for (i, x) in [-2690, -2430, -2200].into_iter().enumerate() {
            m.add(
                plain_box([-28, 0, -640], [28, 40, 640], METAL)
                    .turned(1, i as i32 - 1, 12)
                    .turned(0, 1 - i as i32, 14)
                    .moved([x, DECK - 60, 20]),
            );
        }
        for z in [-190, 0, 190] {
            m.add(plain_box([-2620, 1340, z - 55], [-2240, 1410, z + 55], METAL).toned(700));
        }
    }
    m
}

/// A band along the points of `line` (side view), `t` thick on its right-hand side, between two depths.
fn band(line: &[[i32; 2]], t: i32, z: (i32, i32), tone: u16) -> Mesh {
    let mut m = Mesh::new();
    for s in line.windows(2) {
        let (a, b) = (s[0], s[1]);
        let d = [i64::from(b[0] - a[0]), i64::from(b[1] - a[1])];
        let len = (d[0] * d[0] + d[1] * d[1]).isqrt().max(1);
        let n = [
            (-d[1] * i64::from(t) / len) as i32,
            (d[0] * i64::from(t) / len) as i32,
        ];
        let quad = [a, b, [b[0] + n[0], b[1] + n[1]], [a[0] + n[0], a[1] + n[1]]];
        // Without the two ends, which lie against the next pieces, and the face towards the hull.
        let mut piece = extrude_z1(&quad, z.0, z.1, RUBBER);
        piece.tris.retain(|t| {
            let along =
                i128::from(d[0]) * t.normal()[0] as i128 + i128::from(d[1]) * t.normal()[1] as i128;
            let across =
                i128::from(n[0]) * t.normal()[0] as i128 + i128::from(n[1]) * t.normal()[1] as i128;
            across != 0 && across.abs() > along.abs() || t.normal()[2] > 0
        });
        m.add(piece);
    }
    m.toned(tone)
}

/// The right side: its track is still on but slack, lying on the wheels; one skirt is gone and one hangs.
fn right_side(k: &VehicleConfig, lod: Lod) -> Mesh {
    let l = living::layout(k);
    let t = k.gear.track.thickness_mm;
    let z = BAND_Z.1;
    let mut m = wheels(k, lod, t, WheelSet::All);
    m.add(gear::sprocket(k, lod).moved([l.rear.0, l.rear.1, z]));
    m.add(gear::idler(k, lod).moved([l.front.0, l.front.1, z]));
    if lod.has(0) {
        // Along the ground, up round the idler, then back over the wheels, sagging between them.
        let mut line = vec![[-2800, 0], [2800, 0], [3120, 130], [3240, 440], [3090, 760]];
        for i in (0..living::WHEELS).rev() {
            let x = living::WHEEL_X0 + i * living::WHEEL_STEP;
            line.push([x + 395, if i == living::WHEELS - 1 { 860 } else { 690 }]);
            line.push([x, 880]);
        }
        line.extend([
            [-2430, 800],
            [-2800, 960],
            [-3180, 780],
            [-3270, 440],
            [-3140, 130],
            [-2800, 0],
        ]);
        m.add(band(&line, t, (BAND_Z.0, BAND_Z.1), k.paint.links.tone));
        for x in [-2650, -1900, 2350, 2900] {
            m.add(plain_box([x, 850, BAND_Z.0 + 20], [x + 260, 985, z - 20], RUBBER).toned(600));
        }
    } else {
        m.add(gear::track_run(k, lod, &l));
    }
    m.add(skirt(k, lod, 0, 1855));
    m.add(skirt(k, lod, 2, 1855));
    // The last one hangs from its rear bolt.
    m.add(
        skirt(k, lod, 3, 0)
            .moved([-1430, -1330, 0])
            .turned(2, -1, 9)
            .turned(0, 1, 16)
            .moved([1430, 1330, 1880]),
    );
    m
}

/// Skirt panel `i` of the living tank with its inner face at `z` (one per panel in every level that has skirts).
fn skirt(k: &VehicleConfig, lod: Lod, i: i32, z: i32) -> Mesh {
    let gap = k.plates.skirt_gap_mm;
    let (x, y) = (living::SKIRT_X, living::SKIRT_Y);
    let width = (x.1 - x.0 - (living::SKIRTS - 1) * gap) / living::SKIRTS;
    let x0 = x.0 + i * (width + gap);
    plates::skirt_panel(
        k,
        lod,
        [x0, y.0, z],
        [x0 + width, y.1, z + k.plates.skirt_mm],
        PAINT,
    )
}

/// Which of a side's road wheels are still on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WheelSet {
    All,
    /// The left side: the wheel under the tear is off.
    Left,
}

const LOST_WHEEL: i32 = 3;

fn wheels(k: &VehicleConfig, lod: Lod, stand: i32, set: WheelSet) -> Mesh {
    let mut m = Mesh::new();
    for i in 0..living::WHEELS {
        if set == WheelSet::Left && i == LOST_WHEEL {
            continue;
        }
        m.add(gear::road_wheel(k, lod).moved([
            living::WHEEL_X0 + i * living::WHEEL_STEP,
            stand + k.gear.road_wheel.radius_mm,
            BAND_Z.1,
        ]));
    }
    m
}

/// The left side: no track, the wheels on the bare ground, the skirt panels behind the tear left.
fn left_side(k: &VehicleConfig, lod: Lod) -> Mesh {
    let l = living::layout(k);
    let z = BAND_Z.1;
    let mut m = wheels(k, lod, 0, WheelSet::Left);
    m.add(gear::sprocket(k, lod).moved([l.rear.0, l.rear.1 - 40, z]));
    m.add(gear::idler(k, lod).moved([l.front.0, l.front.1 - 40, z]));
    // The arms and axles behind the wheels, one dark beam.
    m.add(plain_box([-2700, 250, 1300], [2700, 520, z], METAL).toned(DIM));
    m.add(skirt(k, lod, 0, 1855).moved([0, -60, 0]));
    m.add(
        skirt(k, lod, 1, 0)
            .moved([1415, -1330, 0])
            .turned(2, 1, 22)
            .turned(0, 1, 7)
            .moved([-1415, 1270, 1870]),
    );
    m.mirrored_z()
}

/// The path of the thrown track, `(x, z)` of its middle and the height it lies at.
const THROWN: [[i32; 3]; 15] = [
    [-3050, -1980, 0],
    [-2700, -2230, 0],
    [-2270, -2330, 0],
    [-1820, -2310, 30],
    [-1370, -2370, 0],
    [-920, -2480, 0],
    [-470, -2530, 0],
    [-20, -2500, 60],
    [430, -2560, 110],
    [880, -2650, 50],
    [1330, -2640, 0],
    [1780, -2540, 0],
    [2210, -2380, 0],
    [2560, -2130, 90],
    [2740, -1790, 160],
];

/// What lies round the hull: the thrown track, a road wheel and three pieces of plate.
fn ground(k: &VehicleConfig, lod: Lod) -> Mesh {
    let mut m = Mesh::new();
    let step = if lod.has(0) {
        1
    } else if lod.has(1) {
        2
    } else {
        7
    };
    let line: Vec<[i32; 3]> = THROWN.iter().step_by(step).copied().collect();
    let half = 165;
    // The two edges of the track at a point: across the way it runs there.
    let across = |i: usize| -> [[i32; 2]; 2] {
        let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
        let d = [i64::from(b[0] - a[0]), i64::from(b[1] - a[1])];
        let len = (d[0] * d[0] + d[1] * d[1]).isqrt().max(1);
        let n = [(-d[1] * half / len) as i32, (d[0] * half / len) as i32];
        let p = line[i];
        [[p[0] + n[0], p[1] + n[1]], [p[0] - n[0], p[1] - n[1]]]
    };
    for i in 0..line.len() - 1 {
        let ([a, b], [d, c]) = (across(i), across(i + 1));
        let (ya, yb) = (line[i][2] + 75, line[i + 1][2] + 75);
        let mut link = Mesh::new();
        let at = |p: [i32; 2], y: i32| [p[0], y, p[1]];
        link.face(
            &[at(a, ya), at(d, yb), at(c, yb), at(b, ya)],
            RUBBER,
            [0, 1, 0],
        );
        for (p, q, s) in [(a, d, 1), (b, c, -1)] {
            link.face(
                &[at(p, 0), at(q, 0), at(q, yb), at(p, ya)],
                RUBBER,
                [0, 0, i64::from(s)],
            );
        }
        m.add(link.toned(k.paint.links.tone));
        if lod.has(0) {
            // A cleat across the middle of the link.
            let mid =
                |p: [i32; 2], q: [i32; 2], f: i32| [0, 1].map(|j| p[j] + (q[j] - p[j]) * f / 8);
            let o = [mid(a, d, 3), mid(a, d, 5), mid(b, c, 5), mid(b, c, 3)];
            let y = (ya + yb) / 2;
            m.add(
                loft(
                    &[(o.to_vec(), y - 20), (o.to_vec(), y + 45)],
                    &[RUBBER],
                    Some(RUBBER),
                    None,
                )
                .toned(k.gear.track.shoe_tone),
            );
        }
    }
    if lod.has(1) {
        m.add(
            gear::road_wheel(k, lod)
                .turned(0, -1, 1)
                .turned(0, 1, 16)
                .moved([1250, 60, -3130]),
        );
        for (at, half, turn, tilt) in [
            ([-3420, 40, -900], (270, 190), (1, 4), 12),
            ([330, 50, -3050], (240, 330), (1, 7), 10),
            ([-650, 30, 2420], (330, 170), (-1, 5), 18),
        ] {
            let o = vec![
                [half.0, -half.1],
                [half.0 * 2 / 3, half.1],
                [-half.0, half.1 * 3 / 4],
                [-half.0 * 3 / 4, -half.1 * 2 / 3],
            ];
            m.add(
                loft(&[(o.clone(), 0), (o, 28)], &[PAINT], Some(PAINT), None)
                    .turned(2, 1, tilt)
                    .turned(1, turn.0, turn.1)
                    .moved(at),
            );
        }
    } else {
        let mut disc = Mesh::new();
        let pts: Vec<P> = ngon(k.gear.road_wheel.radius_mm, 8, true)
            .iter()
            .map(|p| [1250 + p[0], 150, p[1] - 3130])
            .collect();
        disc.face(&pts, METAL, [0, 1, 0]);
        // The plate furthest out on the other side.
        let plate = [
            [-980, 50, 2270],
            [-900, 50, 2620],
            [-430, 50, 2600],
            [-330, 50, 2230],
        ];
        disc.face(&plate, PAINT, [0, 1, 0]);
        m.add(disc);
    }
    m
}

// ---- The turret ---------------------------------------------------------------------------

fn turret(k: &VehicleConfig, w: &WreckConfig, style: Style, lod: Lod) -> Node {
    let (outer, inner, roof) = plates::turret_roof(style);
    let mut t = plates::cast_turret(k, lod, style);
    t.add(frame(&outer, &inner, roof - 10, roof + 40, PAINT));
    open_hatch(&mut t, lod, CUPOLA, roof, k.stowage.cupola_mm.1, (6, 5));
    open_hatch(&mut t, lod, LOADER, roof, 50, (4, 1));
    let smoke_x = if style == Style::Round { 700 } else { 650 };
    t.add(stowage::smoke_dischargers(k, lod, [smoke_x, roof, 320], 2));
    // The rack at the back without what it carried: a bent rail on posts, one charred crate, the stump of an aerial.
    if lod.has(1) {
        let x = if style == Style::Round { -2250 } else { -2200 };
        t.add(plain_box([x, 40, -760], [-1400, 80, 760], METAL).toned(DIM));
        let mut rail = plain_box([x, 330, -760], [x + 45, 375, 760], METAL);
        for z in [-760, 715] {
            rail.add(plain_box([x, 330, z], [-1300, 375, z + 45], METAL));
            rail.add(plain_box([x, 60, z], [x + 45, 330, z + 45], METAL));
        }
        t.add(rail.turned(0, 1, 40));
        t.add(
            stowage::crate_box(k, lod, [-380, 0, -260])
                .turned(1, 1, 6)
                .moved([x + 420, 80, 330])
                .toned(DIM + 100),
        );
    }
    if lod.has(0) {
        t.add(
            stowage::antenna(k, lod, [0, 0, 0], 420)
                .turned(2, 1, 4)
                .moved([-1350, 700, -560]),
        );
    }
    let (p, q) = w.turret_list;
    let (dp, dq) = w.gun_droop;
    let guns = living::guns(k, style, lod).turned(2, -dp, dq);
    Node::part("turret", TURRET_AT, t.turned(0, -p, q))
        .child(Node::part("barrel", GUN_AT, guns.turned(0, -p, q)))
        .child(Node::empty(
            "fx_fire_turret",
            [CUPOLA.0[0], roof + 60, CUPOLA.0[1]],
        ))
}
