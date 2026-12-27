//! The Veyran shipyard (WP11.14s1): a dark plate drydock open to `+x`, a covered hall over the basin under a heavy
//! gantry portal, an armoured control tower with lit windows on the far quay, sloped buttresses with diagonal red team
//! stripes, vents and pipes. Sizes are `veyran_shipyard` of `assets/design/structures_v6.ron`.
//!
//! Anchors: `fx_smoke_0` and `fx_fire_0` at the hall, `fx_steam_0` over the vent, `light_door`, `light_flood_<i>`.
//! Wear: 1 opens a hole in the hall roof; 2 takes the far half of the roof and the portal beam.

use serde::Deserialize;

use crate::kit::{Mesh, P, PLAIN};
use crate::v6::props::geo::{block, tube};

use super::shipyard::{Dock, DockMats, drydock};
use super::veyran::{Skin, prism, vent};
use super::veyran_center::{lamp_post, quad, strip, window};
use super::{Built, Ctx, Faction, Structure};

/// The Veyran shipyard on the shipyard's record.
pub const VEYRAN_SHIPYARD: Structure = Structure {
    faction: Faction::Veyran,
    record: "shipyard",
    build,
};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VeyranShipyard {
    pub dock: Dock,
    /// The hall: x0, x1, half width z, eave and ridge height over the quay.
    pub hall_mm: (i32, i32, i32),
    pub hall_h_mm: (i32, i32),
    /// The portal: x, column half size, height over the quay, beam depth, half span.
    pub portal_mm: (i32, i32, i32, i32, i32),
    /// The tower: x, z, half size, stem height, cab height.
    pub tower_mm: (i32, i32, i32, i32, i32),
    /// Buttresses: x places, width, how far out; the stripe.
    pub buttress_x_mm: Vec<i32>,
    pub buttress_mm: (i32, i32),
    /// Lamp posts (x, z) and their height.
    pub lamps_mm: Vec<(i32, i32)>,
    pub lamp_h_mm: i32,
    /// Drums and vent boxes on the quays (x, z).
    pub vents_mm: Vec<(i32, i32)>,
}

impl VeyranShipyard {
    pub fn check(&self) -> Vec<String> {
        let inside = |x: i32, z: i32| x.abs() <= 8000 && z.abs() <= 10_000;
        let (x0, x1, hw) = self.hall_mm;
        let mut e: Vec<&str> = self.dock.check();
        e.extend(
            [
                ("hall_mm", x0 < x1 && inside(x0, hw) && inside(x1, hw)),
                ("hall_h_mm", self.hall_h_mm.0 < self.hall_h_mm.1),
                ("portal_mm", inside(self.portal_mm.0, self.portal_mm.4)),
                (
                    "tower_mm",
                    inside(self.tower_mm.0, self.tower_mm.1) && self.tower_mm.2 > 500,
                ),
                (
                    "buttress_x_mm",
                    self.buttress_x_mm.iter().all(|&x| inside(x, 0)),
                ),
                ("lamps_mm", self.lamps_mm.iter().all(|p| inside(p.0, p.1))),
                ("vents_mm", self.vents_mm.iter().all(|p| inside(p.0, p.1))),
            ]
            .into_iter()
            .filter(|(_, ok)| !ok)
            .map(|(f, _)| f),
        );
        e.into_iter()
            .map(|f| format!("veyran_shipyard.{f}: out of range"))
            .collect()
    }
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let s = Skin::new(cx, cx.pal);
    let lod = cx.lod;
    let p = &cx.c.veyran_shipyard;
    let d = &p.dock;
    let team = cx.pal.team();
    let (top, ..) = d.heights_mm;
    let (hx, hz) = d.quay_mm;
    let (bw, _) = d.basin_mm;
    let mut body = Mesh::new();
    let mut standing = Mesh::new();
    let mut cands = Vec::new();
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars = Vec::new();
    let mats = DockMats {
        wall: s.plate,
        deck: s.dark,
        floor: s.dark,
        rail: s.concrete,
        dark: s.void,
    };
    let mut plain_stripes = Vec::new();
    body.add(drydock(cx, d, mats, 1500, &mut plain_stripes));
    // ---- Buttresses with diagonal red stripes down both long faces.
    let (bwid, bout) = p.buttress_mm;
    for side in [-1, 1] {
        for &x in p.buttress_x_mm.iter().filter(|_| lod.0 < 2) {
            let (inner, outer) = (side * (hz - bout), side * hz);
            let pts = [
                (x - bwid / 2, inner),
                (x + bwid / 2, inner),
                (x + bwid / 2, outer),
                (x - bwid / 2, outer),
            ];
            body.add(prism(
                &pts,
                0,
                move |q| if q.1 == outer { top / 2 } else { top + 500 },
                s.dark,
                950,
            ));
        }
        // Stripes on the long face between the buttresses, slanted.
        let mut x = -hx + 300;
        while x + 1400 < hx - 1500 {
            let z = side * (hz + 30);
            cands.push(quad(
                [
                    [x, 250, z],
                    [x + 500, 250, z],
                    [x + 1300, top - 100, z],
                    [x + 800, top - 100, z],
                ],
                team,
                [0, 0, i64::from(side)],
            ));
            x += 1900;
        }
    }
    cands.extend(plain_stripes);
    // ---- The covered hall over the basin.
    let (x0, x1, hw) = p.hall_mm;
    let (eave, ridge) = p.hall_h_mm;
    let (ey, ry) = (top + eave, top + ridge);
    let wear = cx.wear;
    // Posts and side walls.
    for side in [-1, 1] {
        let z = side * hw;
        let mut x = x0;
        // LOD2 drops the posts, the buttresses and the lamp posts (budget of 500 triangles).
        while x <= x1 && lod.0 < 2 {
            let m = if cx.bare { &mut standing } else { &mut body };
            m.add(block(
                [x - 150, top, z - 150],
                [x + 150, ey, z + 150],
                s.dark,
                PLAIN,
            ));
            x += (x1 - x0) / 4;
        }
        body.add(block(
            [x0, top, z - 90],
            [x1, if cx.bare { top + 600 } else { ey - 700 }, z + 90],
            s.plate,
            850,
        ));
        if !cx.bare {
            body.add(block(
                [x0, ey - 250, z - 170],
                [x1, ey, z + 170],
                s.dark,
                PLAIN,
            ));
        }
    }
    // Back wall.
    body.add(block(
        [x0 - 100, top, -hw],
        [x0 + 100, if cx.bare { top + 600 } else { ey }, hw],
        s.plate,
        800,
    ));
    // The front truss and gable.
    for (a, b) in [
        ([x1, ey, -hw], [x1, ry, 0]),
        ([x1, ry, 0], [x1, ey, hw]),
        ([x1, ey, -hw], [x1, ey, hw]),
        ([x1, ey, -hw / 2], [x1, (ey + ry) / 2, -hw / 2]),
        ([x1, ey, hw / 2], [x1, (ey + ry) / 2, hw / 2]),
        ([x1, ey, 0], [x1, ry, 0]),
    ] {
        // LOD2 keeps the gable only, not the three struts under it.
        if lod.0 < 2 || a[1] != ey || b[1] == ey && a[2] != b[2] {
            body.add(tube(a, b, 110, 110, 4, s.dark, PLAIN));
        }
    }
    // Roof: plates on the two slopes, seams.
    if !cx.bare {
        for side in [-1, 1] {
            let z = side * (hw + 250);
            let xs = if wear >= 2 && side < 0 {
                (x0, (x0 + x1) / 2 - 500)
            } else {
                (x0 - 200, x1 + 200)
            };
            let q = |a: i32, b: i32| {
                quad(
                    [[a, ry, 0], [b, ry, 0], [b, ey, z], [a, ey, z]],
                    s.plate,
                    [0, 1, side.into()],
                )
            };
            if wear == 1 && side > 0 {
                body.add(q(xs.0, x0 + (x1 - x0) * 55 / 100));
                body.add(q(x0 + (x1 - x0) * 80 / 100, xs.1));
                scars.push(([x0 + (x1 - x0) * 68 / 100, ey + 500, hw / 2], 900));
            } else {
                body.add(q(xs.0, xs.1));
            }
            if lod.0 == 0 {
                let mut x = xs.0 + 200;
                while x < xs.1 {
                    body.add(tube(
                        [x, ry + 40, 0],
                        [x, ey + 40, z],
                        45,
                        45,
                        3,
                        s.dark,
                        PLAIN,
                    ));
                    x += 1100;
                }
            }
        }
        body.add(block(
            [x0, ry - 60, -140],
            [x1 + 200, ry + 120, 140],
            s.dark,
            PLAIN,
        ));
        // Red marks on the roof.
        for i in 0..4 {
            let x = x0 + 700 + i * 2100;
            let at = |z: i32| ry + 30 - (ry - ey) * z / (hw + 250);
            cands.push(quad(
                [
                    [x, at(1800), 1800],
                    [x + 500, at(1800), 1800],
                    [x + 1100, at(hw), hw],
                    [x + 600, at(hw), hw],
                ],
                team,
                [0, 1, 1],
            ));
        }
    } else {
        for k in 0..5 {
            let x = x0 + (x1 - x0) * k / 4;
            for side in [-1, 1] {
                standing.add(tube(
                    [x, ry, 0],
                    [x, ey, side * hw],
                    80,
                    80,
                    4,
                    s.dark,
                    PLAIN,
                ));
            }
        }
    }
    // ---- The gantry portal over the roof.
    let (px, ph, high, deep, span) = p.portal_mm;
    let gy = top + high;
    let m = if cx.bare { &mut standing } else { &mut body };
    for side in [-1, 1] {
        let z = side * span;
        m.add(block(
            [px - ph, top, z - ph],
            [px + ph, gy, z + ph],
            s.dark,
            PLAIN,
        ));
        m.add(block(
            [px - ph * 3, top, z - ph - 200],
            [px + ph * 3, top + 300, z + ph + 200],
            s.concrete,
            900,
        ));
        if lod.0 < 2 {
            m.add(tube(
                [px - ph * 3, top + 250, z],
                [px - ph, gy - 1500, z],
                110,
                110,
                4,
                s.plate,
                PLAIN,
            ));
            m.add(tube(
                [px + ph * 3, top + 250, z],
                [px + ph, gy - 1500, z],
                110,
                110,
                4,
                s.plate,
                PLAIN,
            ));
        }
    }
    if cx.wear < 2 {
        m.add(block(
            [px - ph - 100, gy - deep, -span - 500],
            [px + ph + 100, gy, span + 500],
            s.plate,
            950,
        ));
        m.add(block(
            [px - 700, gy, -span + 1200],
            [px + 700, gy + 700, -span + 2600],
            s.dark,
            PLAIN,
        ));
        if lod.0 < 2 {
            cands.push(strip(
                (px - ph, px + ph),
                (-span + 2900, -span + 4000),
                gy + 20,
                team,
            ));
            cands.push(strip(
                (px - ph, px + ph),
                (span - 1600, span - 500),
                gy + 20,
                team,
            ));
        }
    } else {
        // The beam fallen, one end on the roof.
        body.add(tube(
            [px, gy - 400, span],
            [px, ey - 200, -hw / 2],
            350,
            350,
            4,
            s.plate,
            PLAIN,
        ));
        scars.push(([px, ey, -hw / 2], 1200));
    }
    // ---- The armoured control tower on the far quay.
    let (tx, tz, r, stem, cab) = p.tower_mm;
    let oct = |r: i32| {
        let c = r / 3;
        [
            (tx - r + c, tz - r),
            (tx + r - c, tz - r),
            (tx + r, tz - r + c),
            (tx + r, tz + r - c),
            (tx + r - c, tz + r),
            (tx - r + c, tz + r),
            (tx - r, tz + r - c),
            (tx - r, tz - r + c),
        ]
    };
    let cy = top + stem;
    body.add(prism(&oct(r - 250), top, move |_| cy, s.plate, 820));
    body.add(prism(&oct(r + 100), cy, move |_| cy + cab, s.plate, PLAIN));
    if !cx.bare {
        body.add(prism(
            &oct(r - 150),
            cy + cab,
            move |_| cy + cab + 320,
            s.dark,
            PLAIN,
        ));
        if lod.0 < 2 {
            for dx in [-(r - 450), 0, r - 450] {
                body.add(window(
                    [tx + dx / 2, cy + 500, tz + r + 100],
                    (0, 1),
                    (420, 420),
                    s.glass,
                ));
            }
            body.add(window(
                [tx + r + 100, cy + 500, tz],
                (1, 0),
                (900, 420),
                s.glass,
            ));
            for dx in [-300, 500] {
                body.add(tube(
                    [tx + dx, cy + cab + 300, tz],
                    [tx + dx, cy + cab + 1700, tz],
                    35,
                    20,
                    3,
                    s.dark,
                    PLAIN,
                ));
            }
        }
    }
    // ---- Vents, drums, pipes and lamps.
    if lod.0 < 2 && !cx.bare {
        for &(x, z) in &p.vents_mm {
            body.add(vent(cx, s, [x, top, z], 900, 650));
            body.add(tube(
                [x + 700, top + 350, z - 600],
                [x + 700, top + 350, z + 600],
                300,
                300,
                if lod.0 == 0 { 8 } else { 4 },
                s.plate,
                900,
            ));
        }
        for side in [-1, 1] {
            let z = side * (bw + d.heights_mm.2 + 500);
            body.add(tube(
                [-hx + 500, top + 180, z],
                [hx - 1800, top + 180, z],
                120,
                120,
                4,
                s.concrete,
                800,
            ));
        }
    }
    for (i, &(x, z)) in p.lamps_mm.iter().enumerate() {
        let (m, at) = lamp_post(
            cx,
            s,
            (x, z),
            (0, if z < 0 { 500 } else { -500 }),
            top + p.lamp_h_mm,
        );
        if lod.0 < 2 {
            body.add(m);
        }
        anchors.push((format!("light_flood_{i}"), at));
    }
    anchors.push(("fx_smoke_0".into(), [x0 + 1500, ry + 300, 0]));
    anchors.push(("fx_fire_0".into(), [x0 + 1500, top + 300, hw + 1500]));
    anchors.push(("fx_steam_0".into(), [tx, cy + cab + 600, tz]));
    anchors.push(("light_door".into(), [tx, top + 1800, tz + r + 300]));
    Built {
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![[tx, 0, tz], [(x0 + x1) / 2, 0, 0]],
        roof_level: Some(ry),
        volumes: vec![
            ([tx - r, 0, tz - r], [tx + r, cy + cab, tz + r]),
            ([x0, 0, -hw], [x1, ry, hw]),
        ],
        ground: top,
        standing,
        rubble: vec![s.concrete, s.plate, s.dark],
        frames: Vec::new(),
        fixtures: Vec::new(),
        mount: None,
    }
}
