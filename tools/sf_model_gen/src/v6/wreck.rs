//! The burnt-out tanks of set v6: what is left of [`super::heavy_tank`] (WP11.12n-2) and of the light tank of
//! [`super::tracked`] (WP11.12n-5). The hull's body, the wheels, the turret shell and the guns are the living tank's own
//! pieces, so its shape stays; the recipe opens the hatches, tears one side, blows the engine deck out, throws one track
//! beside the hull and lets the other hang slack, and leaves the stowage, the aerials and the player's colour out. The
//! hull is open under its turret and the turret has an underside with the same ring in it, for a wreck whose turret lies
//! beside it. Nodes `hull` > `turret` > `barrel` like the living tank; `fx_fire_engine` and `fx_smoke_0` on the hull and
//! `fx_fire_turret` on the turret say where it burns.
//!
//! Where each tank is broken is in `v6/wreck_plan.rs`. How it is painted and how far it leans is in
//! `assets/design/wreck_v6.ron` ([`WreckConfig`]); see `docs/rules/wreck_models.md`.

use serde::Deserialize;

use super::kit::running_gear as gear;
use super::kit::{VehicleConfig, plain_box, plates, stowage};
use super::wreck_plan::{
    HARVESTER_ANGULAR, HARVESTER_ROUND, HEAVY, Hang, Hatch, LIGHT, Plan, SIEGE,
};
use super::{heavy_tank, tracked};
use crate::kit::{Lod, Mat, Mesh, Model, Node, P, extrude_z1, frame, lathe, loft, ngon, shifted};
use crate::paint::burnt::Burnt;
use crate::palette::{Palette, slot::*};
use crate::units::Style;

/// The shipped file.
pub const WRECK_RON: &str = include_str!("../../../../assets/design/wreck_v6.ron");

mod other;
pub mod wheeled;

/// The stems of the wrecks, Meridian first within each kind.
pub const STEMS: [&str; 14] = [
    "meridian_wreck_heavy_tank",
    "veyran_wreck_heavy_tank",
    "meridian_wreck_light_tank",
    "veyran_wreck_light_tank",
    "meridian_wreck_siege_artillery",
    "veyran_wreck_siege_artillery",
    "meridian_wreck_harvester",
    "veyran_wreck_harvester",
    // The wheeled wrecks (WP11.12n-6), [`wheeled::STEMS`].
    "meridian_wreck_light_transport",
    "meridian_wreck_amphibious_transport",
    "meridian_wreck_repair_truck",
    "veyran_wreck_repair_truck",
    "veyran_wreck_transport_truck",
    "neutral_wreck_supply_truck",
];

/// The tanks that have a burnt-out model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    HeavyTank,
    LightTank,
    SiegeArtillery,
    Harvester,
}

impl Kind {
    pub const ALL: [Kind; 4] = [
        Kind::HeavyTank,
        Kind::LightTank,
        Kind::SiegeArtillery,
        Kind::Harvester,
    ];

    fn plan(self, style: Style) -> &'static Plan {
        match (self, style) {
            (Kind::HeavyTank, _) => &HEAVY,
            (Kind::LightTank, _) => &LIGHT,
            (Kind::SiegeArtillery, _) => &SIEGE,
            (Kind::Harvester, Style::Round) => &HARVESTER_ROUND,
            (Kind::Harvester, Style::Angular) => &HARVESTER_ANGULAR,
        }
    }

    /// The file stem of its wreck in `style`.
    pub fn stem(self, style: Style) -> String {
        format!("{}_wreck_{}", style.faction(), self.plan(style).role)
    }

    /// The middle of the turret ring in the hull's deck, in model space, and its radius.
    pub fn ring(self) -> (P, i32) {
        let p = self.plan(Style::Round);
        (p.turret_at, p.ring_r)
    }
}

/// The paint left on one wreck.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub stem: String,
    pub paint: [u8; 3],
    /// Added to the painter's seed: another number lays the rust and the soot elsewhere.
    pub seed: u32,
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

/// The kind and style of a stem of [`STEMS`], `None` for any other model.
pub fn parts_of(stem: &str) -> Option<(Kind, Style)> {
    all().find(|(k, s)| k.stem(*s) == stem)
}

/// Every wreck, in the order of [`STEMS`].
pub fn all() -> impl Iterator<Item = (Kind, Style)> {
    Kind::ALL
        .into_iter()
        .flat_map(|k| [(k, Style::Round), (k, Style::Angular)])
}

/// Every painted wreck, in the order of [`STEMS`].
pub fn vehicles() -> Vec<crate::Vehicle> {
    all()
        .map(|(k, s)| vehicle(k, s))
        .chain(wheeled::STEMS.iter().map(|s| wheeled::vehicle(s)))
        .collect()
}

/// `<stem>.glb` of every wreck.
pub fn files() -> Vec<(String, Vec<u8>)> {
    vehicles()
        .into_iter()
        .map(|v| (format!("{}.glb", v.model.stem), v.painted.glb))
        .collect()
}

/// The wreck of `kind` in `style`, unpainted.
pub fn model(kind: Kind, style: Style) -> Model {
    let p = kind.plan(style);
    let parts = Parts {
        p,
        k: p.geared(&VehicleConfig::shipped()),
        w: WreckConfig::shipped(),
        kind,
        style,
    };
    let mut materials = Palette::shipped().materials_with_stowage(style.faction());
    // No player colour: the third slot is one more plain paint.
    materials[2].name = "paint3".to_owned();
    Model::new(&kind.stem(style), materials, |lod| {
        let mut hull = Node::part("hull", [0, 0, 0], parts.hull(lod));
        hull = match kind {
            Kind::HeavyTank | Kind::LightTank => hull.child(parts.turret(lod)),
            Kind::SiegeArtillery => hull.child(parts.mount(lod)),
            // No turret: its second fire is in the cab.
            Kind::Harvester => hull.child(Node::empty("fx_fire_turret", parts.cab_fire())),
        };
        vec![
            hull.child(Node::empty("fx_fire_engine", p.engine))
                .child(Node::empty("fx_smoke_0", [p.engine[0], p.smoke_y, 0])),
        ]
    })
}

/// The painter's numbers for a wreck: the shipped ones with the burnt paint and the track links of the kit.
pub fn paint_config(kind: Kind, style: Style) -> crate::paint::Config {
    let k = VehicleConfig::shipped();
    let w = WreckConfig::shipped();
    let p = kind.plan(style);
    let stem = kind.stem(style);
    let mut cfg = crate::paint::Config::shipped()
        .for_model(&stem)
        .with_vehicle(k.paint);
    cfg.side = w.side;
    cfg.hide_inner_node = "hull".to_owned();
    cfg.hide_inner_z_mm = p.hide.0;
    cfg.hide_inner_top_mm = Some(p.hide.1);
    let mut burnt = w.burnt;
    let look = w.looks.iter().find(|l| l.stem == stem);
    let look = look.expect("checked on load");
    burnt.paint = look.paint;
    cfg.seed = cfg.seed.wrapping_add(look.seed);
    let x = p.turret_at[0];
    if matches!(kind, Kind::SiegeArtillery | Kind::Harvester) {
        burnt.spots = other::spots(kind, style, p, w.soot_reach);
        cfg.burnt = Some(burnt);
        return cfg;
    }
    let roof = p.deck + roof_height(kind, style);
    let s = w.soot_reach;
    let hatch = |[hx, z]: [i32; 2]| [x + hx, roof, z];
    burnt.spots = vec![
        (p.engine, s.engine),
        (hatch(p.commander.0), s.commander),
        (hatch(p.loader.0), s.loader),
        (p.tear_at, s.tear),
    ];
    for ([x, z], _, _) in p.drivers {
        burnt.spots.push(([x, p.deck, z], s.driver));
    }
    // Flames came out all round under the turret.
    let ring = ngon(p.ring_r * 7 / 5, 16, false).into_iter();
    burnt
        .spots
        .extend(ring.map(|o| ([x + o[0], p.deck, o[1]], s.ring)));
    for (_, reach) in &mut burnt.spots {
        *reach = *reach * p.soot_permille / 1000;
    }
    // Under the turret all is black down to the floor.
    let floor = p.deck - p.ring_depth;
    burnt.spots.push(([x, floor, 0], p.ring_r * 13 / 10));
    // The turret's underside is seen when it lies tipped.
    burnt.under = Some(("turret".to_owned(), p.deck + p.ring_up + 60));
    cfg.burnt = Some(burnt);
    cfg
}

/// The painted wreck of `kind` in `style`.
pub fn vehicle(kind: Kind, style: Style) -> crate::Vehicle {
    let model = model(kind, style);
    let painted = crate::paint::paint_named(&model, &paint_config(kind, style), &model.stem);
    crate::Vehicle { model, painted }
}

/// The turret's roof over its ring.
fn roof_height(kind: Kind, style: Style) -> i32 {
    match kind {
        Kind::HeavyTank => plates::roof_height(style),
        Kind::LightTank => tracked::light_shell(style == Style::Round, Lod(0)).roof,
        Kind::SiegeArtillery | Kind::Harvester => unreachable!("no turret"),
    }
}

// ---- Holes, lids and bent plate -----------------------------------------------------------

/// The tone of the inside of a hole (`burnt.hole_tone` of the file or darker) and of what sticks out of the dark.
const DARK: u16 = 90;
const DIM: u16 = 420;
/// Torn plate: lighter than what stayed in its place, and with less soot on it (`burnt.torn_soot`).
const TORN: u16 = 1250;
/// The wall and the floor under the turret ring: sooty steel, lighter than the dark of a hole, so that it has a bottom.
const RING_TONE: u16 = 300;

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
/// at the back and thrown `lean` (a half-angle tangent) round it. Far levels draw the hole as a dark lid; `kept`
/// keeps the thrown one in the last level too.
fn open_hatch(shell: &mut Mesh, lod: Lod, at: Hatch, y: i32, h: i32, kept: bool) {
    let ([x, z], r, lean) = at;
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
    if lod.has(1) || kept {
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

/// A piece of plate bent out of its place: from the edge `a`-`b` to the torn edge `c`-`d`, both faces (the outer one alone
/// when it hangs flat over the ground).
fn bent([a, b, c, d]: [P; 4], out: [i64; 3], mat: Mat) -> Mesh {
    let flat = out[0] == 0 && out[1] > 0;
    let mut m = Mesh::new();
    for (pts, out, off) in [
        ([a, b, c], out, 0),
        ([a, c, d], out, 0),
        ([a, b, c], out.map(|v| -v), 1),
        ([a, c, d], out.map(|v| -v), 1),
    ] {
        if flat && off == 1 {
            continue;
        }
        // The inner face lies 14 mm behind the outer one, so the two do not share their edges' paint.
        let pts = pts.map(|p| [0, 1, 2].map(|k| p[k] + off * 14 * out[k].signum() as i32));
        m.face(&pts, mat, out);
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

// ---- The turret ring ----------------------------------------------------------------------

/// A flat plate between a convex `outline` and a convex `hole` inside it, at `y`, facing up or down.
fn annulus(outline: &[[i32; 2]], hole: &[[i32; 2]], y: i32, up: i64, mat: Mat) -> Mesh {
    let ccw = |o: &[[i32; 2]]| -> Vec<[i32; 2]> {
        let turn: i64 = (0..o.len())
            .map(|i| {
                let (a, b) = (o[i], o[(i + 1) % o.len()]);
                i64::from(a[0]) * i64::from(b[1]) - i64::from(b[0]) * i64::from(a[1])
            })
            .sum();
        let mut v = o.to_vec();
        if turn < 0 {
            v.reverse();
        }
        v
    };
    let (o, h) = (ccw(outline), ccw(hole));
    let edge = |v: &[[i32; 2]], i: usize| {
        let (a, b) = (v[i % v.len()], v[(i + 1) % v.len()]);
        [i64::from(b[0] - a[0]), i64::from(b[1] - a[1])]
    };
    let cross = |a: [i64; 2], b: [i64; 2]| a[0] * b[1] - a[1] * b[0];
    // The corner of the outline that lies furthest out over the hole's first edge.
    let first = edge(&h, 0);
    let far = |p: [i32; 2]| cross([i64::from(p[0]), i64::from(p[1])], first);
    let n = o.len();
    let start = (0..n)
        .find(|&i| far(o[i]) > far(o[(i + n - 1) % n]) && far(o[i]) >= far(o[(i + 1) % n]))
        .unwrap_or(0);
    // Round both at once, always along the edge whose direction comes first.
    let (mut i, mut j) = (0, 0);
    let mut m = Mesh::new();
    let at = |p: [i32; 2]| [p[0], y, p[1]];
    while i < h.len() || j < n {
        let (p, q) = (h[i % h.len()], o[(start + j) % n]);
        let hole_first = j == n || i < h.len() && cross(edge(&h, i), edge(&o, start + j)) >= 0;
        let r = if hole_first {
            i += 1;
            h[i % h.len()]
        } else {
            j += 1;
            o[(start + j) % n]
        };
        m.face(&[at(p), at(q), at(r)], mat, [0, up, 0]);
    }
    m
}

/// How high the collar of the turret ring stands and how far its edge is bent out, round the ring from the front.
const COLLAR: [(i32, i32); 16] = [
    (70, 0),
    (62, 8),
    (40, 45),
    (18, 70),
    (55, 20),
    (72, 0),
    (74, -6),
    (66, 0),
    (90, -30),
    (108, -55),
    (60, 10),
    (30, 60),
    (12, 80),
    (48, 30),
    (70, 0),
    (74, 0),
];

/// The open ring in the hull's deck, seen once the turret is off it: a sooty wall, a floor, and a thin collar that was
/// bent when the turret tore loose. The far level draws it as a dark disc.
fn open_ring(shell: &mut Mesh, lod: Lod, p: &Plan) {
    let (r, y, x) = (p.ring_r, p.deck, p.turret_at[0]);
    let segs = if lod.has(0) { 16 } else { 8 };
    let ring = |r: i32| shifted(&ngon(r, segs, true), x, 0);
    let hole = ring(r);
    if !lod.has(1) {
        let mut disc = Mesh::new();
        let pts: Vec<P> = hole.iter().map(|q| [q[0], y + 8, q[1]]).collect();
        disc.face(&pts, PAINT, [0, 1, 0]);
        shell.add(disc.toned(DARK));
        return;
    }
    *shell = std::mem::take(shell).cut(&hole, y - 30, y + 30);
    let all: Vec<usize> = (0..hole.len()).collect();
    let floor = y - p.ring_depth;
    if !lod.has(0) {
        shell.add(lining(&hole, &all, (floor, y), true).toned(RING_TONE));
        return;
    }
    shell.add(lining(&hole, &[], (floor, y), true).toned(RING_TONE));
    let foot = ring(r + 140);
    let top: Vec<P> = COLLAR
        .iter()
        .enumerate()
        .map(|(i, &(h, out))| {
            let q = ring(r + 18 + out)[i];
            [q[0], y + h, q[1]]
        })
        .collect();
    let mut m = Mesh::new();
    for i in 0..COLLAR.len() {
        let j = (i + 1) % COLLAR.len();
        let out = [
            i64::from(foot[i][0] + foot[j][0] - 2 * x),
            i64::from(foot[i][1] + foot[j][1]),
        ];
        let at = |o: &[[i32; 2]], k: usize, y: i32| [o[k][0], y, o[k][1]];
        // Outside the collar alone; inside one plate from its edge down to the floor.
        let (a, b) = (at(&foot, i, y), at(&foot, j, y));
        let mut collar = Mesh::new();
        collar.face(&[a, b, top[j], top[i]], METAL, [out[0], 0, out[1]]);
        m.add(collar.toned(TORN));
        let (a, b) = (at(&hole, i, floor), at(&hole, j, floor));
        let mut wall = Mesh::new();
        wall.face(&[a, b, top[j], top[i]], PAINT, [-out[0], 0, -out[1]]);
        m.add(wall.toned(RING_TONE));
    }
    shell.add(m);
    // What fell off the turret basket.
    shell.add(
        plain_box([-r / 4, 0, -r / 9], [r / 4, 60, r / 9], METAL)
            .turned(2, 1, 14)
            .turned(1, 1, 5)
            .moved([x - r / 3, floor, r / 4])
            .toned(DIM),
    );
}

/// The underside of a turret with the outline `base` at its ring: a plate with the same ring open in it, dark inside.
fn underside(lod: Lod, p: &Plan, base: &[[i32; 2]]) -> Mesh {
    let hole = ngon(p.ring_r - 60, if lod.has(0) { 16 } else { 8 }, true);
    let mut m = annulus(base, &hole, 0, -1, PAINT);
    let up = if lod.has(0) { p.ring_up } else { 0 };
    if lod.has(0) {
        let all: Vec<usize> = (0..hole.len()).collect();
        m.add(lining(&hole, &all, (0, up), false).toned(RING_TONE));
    }
    let mut roof = Mesh::new();
    let pts: Vec<P> = hole.iter().map(|q| [q[0], up, q[1]]).collect();
    roof.face(&pts, PAINT, [0, -1, 0]);
    m.add(roof.toned(DARK));
    m
}

// ---- The hull and the turret -----------------------------------------------------------------

/// What every piece of one wreck is built from.
struct Parts {
    p: &'static Plan,
    /// The kit with the wheels of this tank.
    k: VehicleConfig,
    w: WreckConfig,
    kind: Kind,
    style: Style,
}

impl Parts {
    fn hull(&self, lod: Lod) -> Mesh {
        let (p, q) = self.w.hull_list;
        // The body leans to the side that has no track any more; the wheels and what lies on the ground do not.
        let body = match self.kind {
            Kind::HeavyTank | Kind::LightTank => self.body(lod),
            Kind::SiegeArtillery => self.siege_body(lod),
            Kind::Harvester => self.harvester_body(lod),
        };
        body.turned(0, -p, q)
            .with(self.right_side(lod))
            .with(self.left_side(lod))
            .with(self.ground(lod))
    }

    /// The hull's body as the living tank has it, with the lips of its fenders.
    fn shell(&self, lod: Lod) -> Mesh {
        match self.kind {
            Kind::HeavyTank => {
                let rings = heavy_tank::body_rings(self.style, lod);
                let bands = vec![PAINT; rings.len() - 1];
                let mut m = loft(&rings, &bands, Some(PAINT), None);
                for z in [(1850, 1990), (-1990, -1850)] {
                    let (lo, hi) = ([-2900, 985, z.0], [2900, 1050, z.1]);
                    m.add(plates::skirt_panel(&self.k, lod, lo, hi, PAINT));
                }
                m
            }
            Kind::LightTank => tracked::light_body(&self.k, self.style, lod),
            Kind::SiegeArtillery | Kind::Harvester => unreachable!("their own bodies"),
        }
    }

    fn body(&self, lod: Lod) -> Mesh {
        let (p, k) = (self.p, &self.k);
        let deck = p.deck;
        let mut m = self.shell(lod);
        if lod.has(1) {
            m = m
                .cut(&p.tear, p.tear_floor, deck + 100)
                .cut(&p.bay, p.bay_floor, deck + 100);
            if lod.has(0) {
                for (rip, inner) in &p.rips {
                    m = m.cut(rip, p.tear_floor, deck + 100);
                    m.add(lining(rip, &[*inner], (p.lip_top, deck), false));
                }
            }
            m.add(lining(&p.tear, &[1, 4], (p.lip_top, deck), false));
            m.add(lining(&p.tear, &[2, 3], (p.tear_floor, deck), false));
            let floor = p.tear.map(|q| [q[0], q[1].max(p.floor_z)]);
            m.add(lining(&floor, &[], (p.tear_floor, deck), true));
            m.add(lining(&p.bay, &[0, 1, 2, 3, 4], (p.bay_floor, deck), true));
            m.add(self.torn_plate(lod));
            m.add(self.engine_bay(lod));
        } else {
            let edge = p.side.skirt_z - 55;
            for o in [&p.tear, &p.bay] {
                let pts: Vec<P> = o
                    .iter()
                    .map(|q| [q[0], deck + 12, q[1].max(-edge)])
                    .collect();
                let mut dark = Mesh::new();
                dark.face(&pts, PAINT, [0, 1, 0]);
                m.add(dark.toned(DARK));
            }
        }
        open_ring(&mut m, lod, p);
        let (lo, hi) = p.nose_plate;
        m.add(plates::sloped_plate(k, lod, lo, hi, PAINT));
        for hatch in p.drivers {
            open_hatch(&mut m, lod, hatch, deck, 45, false);
        }
        m.add(plates::headlight(k, lod, p.headlight));
        // One drum is still there, burst and knocked askew.
        let (at, turn) = p.drum;
        m.add(
            stowage::drum(k, lod, [0, k.stowage.drum.0, 0])
                .turned(1, turn.0, turn.1)
                .moved(at),
        );
        m
    }

    /// The plate the blast bent out round the tear, and the frames of the hull standing in the dark.
    fn torn_plate(&self, lod: Lod) -> Mesh {
        let p = self.p;
        let mut m = Mesh::new();
        for (pts, out) in p.bent {
            m.add(bent(*pts, *out, PAINT).toned(TORN));
        }
        if lod.has(0) {
            for x in p.frames.0 {
                m.add(
                    plain_box([0, 0, -40], [70, p.deck - p.tear_floor - 50, 40], PAINT)
                        .turned(0, -1, 9)
                        .moved([*x, p.tear_floor, p.frames.1])
                        .toned(DIM),
                );
            }
            m.add(
                plain_box(p.stringer.0, p.stringer.1, PAINT)
                    .toned(DIM + 200)
                    .turned(1, 1, 60),
            );
        }
        m
    }

    /// What is left in the engine bay: the block, three louvres that sagged into the hole and the cover, thrown back.
    fn engine_bay(&self, lod: Lod) -> Mesh {
        let p = self.p;
        let (lo, hi) = p.block;
        let mut m = plain_box(lo, hi, METAL).toned(DIM);
        m.add(bent(p.cover.0, p.cover.1, PAINT).toned(TORN));
        if lod.has(0) {
            let (xs, hz) = p.louvres;
            for (i, x) in xs.into_iter().enumerate() {
                m.add(
                    plain_box([-28, 0, -hz], [28, 40, hz], METAL)
                        .turned(1, i as i32 - 1, 12)
                        .turned(0, 1 - i as i32, 14)
                        .moved([x, p.deck - 60, 20]),
                );
            }
            for i in [-1, 0, 1] {
                let z = (lo[2] + hi[2]) / 2 + i * (hi[2] - lo[2]) * 2 / 7;
                let top = [hi[0] - 60, hi[1] + 70, z + 55];
                m.add(plain_box([lo[0] + 60, hi[1], z - 55], top, METAL).toned(700));
            }
        }
        m
    }

    /// The line of the slack track in the side view: along the ground, up round the idler, then back over the wheels,
    /// sagging between them, and round the sprocket.
    fn slack_track(&self) -> Vec<[i32; 2]> {
        let s = &self.p.side;
        let g = |v: i32| v * s.gear_permille / 1000;
        let (rear, front) = (s.sprocket_x, s.idler_x);
        let mut line = vec![[rear, 0], [front, 0]];
        line.extend([[320, 130], [440, 440], [290, 760]].map(|p| [front + g(p[0]), g(p[1])]));
        for i in (0..s.wheels).rev() {
            let x = s.wheel_x0 + i * s.wheel_step;
            let sag = if i == s.wheels - 1 { 860 } else { 690 };
            line.push([x + s.wheel_step / 2, g(sag)]);
            line.push([x, g(880)]);
        }
        line.push([(rear + s.wheel_x0) / 2, g(800)]);
        line.extend(
            [[0, 960], [-380, 780], [-470, 440], [-340, 130]].map(|p| [rear + g(p[0]), g(p[1])]),
        );
        line.push([rear, 0]);
        line
    }

    /// The right side: its track is still on but slack, lying on the wheels; one skirt is gone and one hangs.
    fn right_side(&self, lod: Lod) -> Mesh {
        let (k, s) = (&self.k, &self.p.side);
        let t = k.gear.track.thickness_mm;
        let (z0, z) = s.band;
        let (rear, front) = (k.gear.sprocket.radius_mm, k.gear.idler.radius_mm);
        let mut m = self.wheels(lod, t, None);
        m.add(self.sprocket(lod, 4).moved([s.sprocket_x, t + rear, z]));
        m.add(gear::idler(k, lod).moved([s.idler_x, t + front, z]));
        if lod.has(0) {
            m.add(band(&self.slack_track(), t, s.band, k.paint.links.tone));
            // What still hangs behind the fender, at both ends.
            for x in s.links_x {
                let (y0, y1) = s.links_y;
                m.add(plain_box([x, y0, z0 + 20], [x + 260, y1, z - 20], RUBBER).toned(600));
            }
        } else {
            let l = gear::TrackLayout {
                rear: (s.sprocket_x, t + rear, rear),
                front: (s.idler_x, t + front, front),
                z0,
                z1: z,
                covered: s.skirt_x,
            };
            m.add(gear::track_run(k, lod, &l));
        }
        for i in s.right_skirts {
            m.add(self.skirt(lod, *i, s.skirt_z));
        }
        if let Some(h) = &s.right_hang {
            m.add(self.hanging(lod, h));
        }
        m
    }

    /// Skirt panel `i` of the living tank with its inner face at `z` (one per panel in every level that has skirts).
    fn skirt(&self, lod: Lod, i: i32, z: i32) -> Mesh {
        let (k, s) = (&self.k, &self.p.side);
        let gap = k.plates.skirt_gap_mm;
        let (x, y) = (s.skirt_x, s.skirt_y);
        let panels = heavy_tank::SKIRTS;
        let width = (x.1 - x.0 - (panels - 1) * gap) / panels;
        let x0 = x.0 + i * (width + gap);
        let (lo, hi) = ([x0, y.0, z], [x0 + width, y.1, z + k.plates.skirt_mm]);
        plates::skirt_panel(k, lod, lo, hi, PAINT)
    }

    fn hanging(&self, lod: Lod, h: &Hang) -> Mesh {
        self.skirt(lod, h.panel, 0)
            .moved([-h.bolt[0], -h.bolt[1], 0])
            .turned(2, h.turn.0, h.turn.1)
            .turned(0, h.lean.0, h.lean.1)
            .moved(h.at)
    }

    /// The road wheels of a side standing at `stand`, without the one that is off.
    fn wheels(&self, lod: Lod, stand: i32, lost: Option<i32>) -> Mesh {
        let (k, s) = (&self.k, &self.p.side);
        let mut m = Mesh::new();
        for i in (0..s.wheels).filter(|i| Some(*i) != lost) {
            m.add(gear::road_wheel(k, lod).moved([
                s.wheel_x0 + i * s.wheel_step,
                stand + k.gear.road_wheel.radius_mm,
                s.band.1,
            ]));
        }
        m
    }

    /// The sprocket with the teeth it has left.
    fn sprocket(&self, lod: Lod, teeth: u32) -> Mesh {
        let mut k = self.k.clone();
        k.gear.sprocket.teeth = teeth;
        gear::sprocket(&k, lod)
    }

    /// The left side: no track, the wheels on the bare ground, some of the skirts left.
    fn left_side(&self, lod: Lod) -> Mesh {
        let (k, s) = (&self.k, &self.p.side);
        let z = s.band.1;
        // Lower than with a track under them.
        let low = k.gear.track.thickness_mm - 40;
        let mut m = self.wheels(lod, 0, Some(s.lost_wheel));
        let rear = low + k.gear.sprocket.radius_mm;
        m.add(self.sprocket(lod, 8).moved([s.sprocket_x, rear, z]));
        m.add(gear::idler(k, lod).moved([s.idler_x, low + k.gear.idler.radius_mm, z]));
        // The arms and axles behind the wheels, one dark beam.
        let (y0, y1, z0) = s.arms;
        let (lo, hi) = ([s.sprocket_x + 100, y0, z0], [s.idler_x - 100, y1, z]);
        m.add(plain_box(lo, hi, METAL).toned(DIM));
        for i in s.left_skirts {
            m.add(self.skirt(lod, *i, s.skirt_z).moved([0, -60, 0]));
        }
        if let Some(h) = &s.left_hang {
            m.add(self.hanging(lod, h));
        }
        m.mirrored_z()
    }

    /// What lies round the hull: the thrown track, a road wheel and three pieces of plate.
    fn ground(&self, lod: Lod) -> Mesh {
        let (k, plan) = (&self.k, self.p);
        let mut m = Mesh::new();
        let step = if lod.has(0) {
            1
        } else if lod.has(1) {
            2
        } else {
            7
        };
        let line: Vec<[i32; 3]> = plan.thrown.iter().step_by(step).copied().collect();
        let half = i64::from(plan.thrown_half);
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
                // The side towards the hull is not seen from far off.
                if s > 0 && !lod.has(0) {
                    continue;
                }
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
                // Its top and its two long sides.
                let up = o.map(|p| at(p, y + 45));
                let low = o.map(|p| at(p, y - 20));
                let d = [0, 1].map(|j| i64::from(o[1][j] - o[0][j]));
                let mut cleat = Mesh::new();
                cleat.face(&up, RUBBER, [0, 1, 0]);
                cleat.face(&[low[1], low[2], up[2], up[1]], RUBBER, [d[0], 0, d[1]]);
                cleat.face(&[low[3], low[0], up[0], up[3]], RUBBER, [-d[0], 0, -d[1]]);
                m.add(cleat.toned(k.gear.track.shoe_tone));
            }
        }
        if lod.has(1) {
            m.add(
                gear::road_wheel(k, lod)
                    .turned(0, -1, 1)
                    .turned(0, 1, 16)
                    .moved(plan.wheel_at),
            );
            for (at, half, turn, tilt) in plan.scrap {
                let o = vec![
                    [half.0, -half.1],
                    [half.0 * 2 / 3, half.1],
                    [-half.0, half.1 * 3 / 4],
                    [-half.0 * 3 / 4, -half.1 * 2 / 3],
                ];
                let piece = if lod.has(0) {
                    loft(&[(o.clone(), 0), (o, 28)], &[PAINT], Some(PAINT), None)
                } else {
                    let mut top = Mesh::new();
                    let pts: Vec<P> = o.iter().map(|q| [q[0], 28, q[1]]).collect();
                    top.face(&pts, PAINT, [0, 1, 0]);
                    top
                };
                m.add(piece.turned(2, 1, tilt).turned(1, turn.0, turn.1).moved(at));
            }
        } else {
            let mut disc = Mesh::new();
            let pts: Vec<P> = ngon(k.gear.road_wheel.radius_mm, 8, true)
                .iter()
                .map(|p| [plan.wheel_at[0] + p[0], 150, plan.wheel_at[2] + p[1]])
                .collect();
            disc.face(&pts, METAL, [0, 1, 0]);
            // The plate furthest out on the other side.
            disc.face(&plan.far_scrap, PAINT, [0, 1, 0]);
            m.add(disc);
        }
        m
    }

    /// The shell of the living turret, the outline of its ring and where its smoke dischargers sit.
    fn turret_shell(&self, lod: Lod) -> (Mesh, Vec<[i32; 2]>, P) {
        let (style, roof) = (self.style, roof_height(self.kind, self.style));
        let round = style == Style::Round;
        match self.kind {
            Kind::HeavyTank => {
                let (outer, inner, _) = plates::turret_roof(style);
                let t = plates::cast_turret(&self.k, lod, style).with(frame(
                    &outer,
                    &inner,
                    roof - 10,
                    roof + 40,
                    PAINT,
                ));
                let x = if round { 700 } else { 650 };
                (t, plates::turret_base(lod, style), [x, roof, 320])
            }
            Kind::LightTank => {
                let rings = tracked::light_shell(round, lod).rings;
                let t = loft(&rings, &vec![PAINT; rings.len() - 1], Some(PAINT), None);
                let x = if round { 500 } else { 450 };
                (t, rings[0].0.clone(), [x, roof - 40, 330])
            }
            Kind::SiegeArtillery | Kind::Harvester => unreachable!("no turret shell"),
        }
    }

    fn turret(&self, lod: Lod) -> Node {
        let (p, k) = (self.p, &self.k);
        let roof = roof_height(self.kind, self.style);
        let (mut t, base, smoke) = self.turret_shell(lod);
        open_hatch(&mut t, lod, p.commander, roof, k.stowage.cupola_mm.1, true);
        open_hatch(&mut t, lod, p.loader, roof, 50, false);
        t.add(underside(lod, p, &base));
        t.add(stowage::smoke_dischargers(k, lod, smoke, 2));
        // The rack at the back without what it carried: a bent rail on posts, a charred crate, the stump of an aerial.
        if lod.has(1) {
            let (x, x1, hz) = p.rack;
            t.add(plain_box([x, 40, -hz], [x1 - 50, 80, hz], METAL).toned(DIM));
            let mut rail = plain_box([x, 330, -hz], [x + 45, 375, hz], METAL);
            if lod.has(0) {
                for z in [-hz, hz - 45] {
                    rail.add(plain_box([x, 330, z], [x1 + 50, 375, z + 45], METAL));
                    rail.add(plain_box([x, 60, z], [x + 45, 330, z + 45], METAL));
                }
            }
            t.add(rail.turned(0, p.rack_turn.0, p.rack_turn.1));
            if p.rack_crate && lod.has(0) {
                t.add(
                    stowage::crate_box(k, lod, [-380, 0, -260])
                        .turned(1, 1, 6)
                        .moved([x + 420, 80, 330])
                        .toned(DIM + 100),
                );
            }
        }
        if lod.has(0) {
            let (at, turn) = p.aerial;
            t.add(
                stowage::antenna(k, lod, [0, 0, 0], 420)
                    .turned(2, turn.0, turn.1)
                    .moved(at),
            );
        }
        let (tp, tq) = self.w.turret_list;
        let (dp, dq) = self.w.gun_droop;
        let guns = match self.kind {
            Kind::HeavyTank => heavy_tank::guns(k, self.style, lod),
            Kind::LightTank => tracked::light_gun(k, self.style, lod),
            Kind::SiegeArtillery | Kind::Harvester => unreachable!("no turret"),
        };
        let guns = guns.turned(2, -dp, dq).turned(0, -tp, tq);
        let [x, z] = p.commander.0;
        Node::part("turret", p.turret_at, t.turned(0, -tp, tq))
            .child(Node::part("barrel", p.gun_at, guns))
            .child(Node::empty("fx_fire_turret", [x, roof + 60, z]))
    }
}
