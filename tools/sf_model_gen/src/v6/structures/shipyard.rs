//! The Meridian shipyard (WP11.14s1): a sand concrete drydock, open to `+x` (the exit side), a gantry truss crane
//! over the basin, floodlight masts, a workshop shed on the far quay, stepped quay walls with blue team stripes, rails,
//! bollards, barrels, crates and rope coils. Sizes are `shipyard` of `assets/design/structures_v6.ron`.
//!
//! Anchors: `fx_smoke_0` and `fx_fire_0` at the shed, `fx_steam_0` over its vent, `light_door`, `light_flood_<i>`.
//! Wear: 1 hangs the hook askew and holes the shed roof; 2 drops the crane jib into the basin and takes the roof.

use serde::Deserialize;

use crate::kit::{Mat, Mesh, P, PLAIN};
use crate::v6::kit::props::{barrel_pile, crate_pile};
use crate::v6::props::geo::{block, tube};

use super::construction_center::lean_to;
use super::veyran_center::{lattice, quad, strip};
use super::{Built, Ctx, Faction, Structure};

/// The Meridian shipyard on the shipyard's record.
pub const SHIPYARD: Structure = Structure {
    faction: Faction::Meridian,
    record: "shipyard",
    build,
};

/// The drydock both shipyards share: millimetres, model space, the basin open to `+x`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Dock {
    /// Outer half sizes (x, z) of the quays.
    pub quay_mm: (i32, i32),
    /// Half width of the basin and where its back wall stands (x).
    pub basin_mm: (i32, i32),
    /// Quay height, the height of the step in the basin wall and its width; the floor's height.
    pub heights_mm: (i32, i32, i32, i32),
    /// Sleeper pitch and half gauge of the rails.
    pub rail_mm: (i32, i32),
    /// The bollards along each quay: first x, pitch, count; radius and height.
    pub bollards_mm: (i32, i32, i32, i32, i32),
    /// The painted stripe: height over the floor, width, the coping strip's width and its segment length.
    pub stripe_mm: (i32, i32, i32, i32),
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Shipyard {
    pub dock: Dock,
    /// Crane: x of the two towers, their height, half width, jib top; how far the jib overhangs `-z` and `+z`.
    pub crane_mm: (i32, i32, i32, i32),
    pub overhang_mm: (i32, i32),
    /// The counterweight box (length, height), the hook's drop.
    pub weight_mm: (i32, i32),
    pub hook_mm: i32,
    /// Shed: x0, z0, x1, z1, eave and ridge height.
    pub shed_mm: (i32, i32, i32, i32),
    pub shed_h_mm: (i32, i32),
    /// Floodlight masts (x, z) and their height.
    pub floods_mm: Vec<(i32, i32)>,
    pub flood_h_mm: i32,
    pub barrels_mm: Vec<(i32, i32)>,
    pub crates_mm: Vec<(i32, i32)>,
    pub coils_mm: Vec<(i32, i32, i32)>,
}

impl Dock {
    /// What is wrong (empty: nothing). Everything stays on the 4 x 5 footprint.
    pub fn check(&self) -> Vec<&'static str> {
        let (hx, hz) = self.quay_mm;
        let (bw, back) = self.basin_mm;
        let (top, step, sw, floor) = self.heights_mm;
        [
            ("dock.quay_mm", hx <= 8000 && hz <= 10_000 && hx >= 5000),
            (
                "dock.basin_mm",
                bw >= 1500 && bw + 1500 < hz && back > -hx && back < 0,
            ),
            (
                "dock.heights_mm",
                floor > 0 && floor < step && step < top && top <= 3000 && sw < bw,
            ),
            (
                "dock.rail_mm",
                self.rail_mm.0 >= 500 && self.rail_mm.1 >= 300,
            ),
            (
                "dock.bollards_mm",
                (0..=12).contains(&self.bollards_mm.2) && self.bollards_mm.3 > 0,
            ),
            (
                "dock.stripe_mm",
                self.stripe_mm.2 > 0 && self.stripe_mm.2 <= 1200 && self.stripe_mm.3 >= 800,
            ),
        ]
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(f, _)| f)
        .collect()
    }
}

impl Shipyard {
    pub fn check(&self) -> Vec<String> {
        let inside = |x: i32, z: i32| x.abs() <= 8000 && z.abs() <= 10_000;
        let (x0, z0, x1, z1) = self.shed_mm;
        let mut e: Vec<&str> = self.dock.check();
        e.extend(
            [
                (
                    "shed_mm",
                    inside(x0, z0) && inside(x1, z1) && x0 < x1 && z0 < z1,
                ),
                ("shed_h_mm", self.shed_h_mm.0 < self.shed_h_mm.1),
                ("crane_mm", self.crane_mm.2 < self.crane_mm.3),
                (
                    "overhang_mm",
                    self.overhang_mm.0 <= 10_000 && self.overhang_mm.1 <= 10_000,
                ),
                ("floods_mm", self.floods_mm.iter().all(|p| inside(p.0, p.1))),
            ]
            .into_iter()
            .filter(|(_, ok)| !ok)
            .map(|(f, _)| f),
        );
        e.into_iter()
            .map(|f| format!("shipyard.{f}: out of range"))
            .collect()
    }
}

/// The materials of a dock.
#[derive(Clone, Copy)]
pub(super) struct DockMats {
    pub wall: Mat,
    pub deck: Mat,
    pub floor: Mat,
    pub rail: Mat,
    pub dark: Mat,
}

/// The two quays, the basin floor, the back wall, rails and bollards. `chamfer` cuts the outer corners at `+x`.
/// The team stripes (on the walls and along the coping) go into `cands`.
pub(super) fn drydock(
    cx: &Ctx,
    d: &Dock,
    m: DockMats,
    chamfer: i32,
    cands: &mut Vec<Mesh>,
) -> Mesh {
    let lod = cx.lod.0;
    let team = cx.pal.team();
    let (hx, hz) = d.quay_mm;
    let (bw, back) = d.basin_mm;
    let (top, step, sw, floor) = d.heights_mm;
    let mut b = Mesh::new();
    // The floor of the basin and its wet slip at the mouth.
    b.add(block([back, 0, -bw], [hx, floor, bw], m.floor, 800));
    for s in [-1, 1] {
        let z = |v: i32| s * v;
        let bx = |x0: i32, x1: i32, z0: i32, z1: i32, y1: i32, mat: Mat, t: u16| {
            block([x0, 0, z0.min(z1)], [x1, y1, z0.max(z1)], mat, t)
        };
        // Quay mass, its chamfered mouth end, and the step inside the basin.
        b.add(bx(-hx, hx - chamfer, z(bw + sw), z(hz), top, m.wall, PLAIN));
        b.add(bx(
            hx - chamfer,
            hx,
            z(bw + sw),
            z(hz - chamfer),
            top,
            m.wall,
            900,
        ));
        b.add(bx(back, hx, z(bw), z(bw + sw), step, m.wall, 880));
        if lod < 2 {
            // Coping.
            b.add(block(
                [-hx, top, z(bw + sw).min(z(bw + sw + 300))],
                [hx, top + 90, z(bw + sw).max(z(bw + sw + 300))],
                m.deck,
                PLAIN,
            ));
        }
        // Bollards.
        let (x0, pitch, n, r, h) = d.bollards_mm;
        if lod < 2 {
            for k in 0..n {
                let (x, zz) = (x0 + pitch * k, z(bw + sw + 700));
                let sides = if lod == 0 { 6 } else { 4 };
                b.add(tube(
                    [x, top, zz],
                    [x, top + h, zz],
                    r,
                    r,
                    sides,
                    m.dark,
                    PLAIN,
                ));
                if lod == 0 {
                    b.add(tube(
                        [x, top + h - 90, zz],
                        [x, top + h + 40, zz],
                        r + 70,
                        r + 50,
                        sides,
                        m.dark,
                        PLAIN,
                    ));
                }
            }
        }
        // Stripes on the outer long face and the basin face.
        let (sy, width, cw, seg) = d.stripe_mm;
        let y0 = floor + sy;
        for (zz, out, x0, x1) in [(z(hz), s, -hx, hx - chamfer), (z(bw), -s, back, hx)] {
            let mut x = x0;
            while x < x1 {
                let e = (x + seg).min(x1);
                let zf = zz + out * 25;
                cands.push(quad(
                    [
                        [x, y0, zf],
                        [e - 120, y0, zf],
                        [e - 120, y0 + width, zf],
                        [x, y0 + width, zf],
                    ],
                    team,
                    [0, 0, i64::from(out)],
                ));
                x = e;
            }
        }
        // Painted coping strips on the deck, along the outer edge.
        let mut x = -hx + 200;
        while x + seg <= hx - chamfer {
            let (a, c) = (z(hz - 150), z(hz - 150 - cw));
            cands.push(strip(
                (x, x + seg - 500),
                (a.min(c), a.max(c)),
                top + 20,
                team,
            ));
            x += seg;
        }
        // Quay rails.
        if lod == 0 {
            for off in [1500, 2100] {
                let zz = z(bw + sw + off);
                b.add(block(
                    [-hx + 600, top, zz - 45],
                    [hx - 600, top + 90, zz + 45],
                    m.rail,
                    PLAIN,
                ));
            }
        }
    }
    // The back wall with its gate and the ramp of the floor.
    b.add(block([-hx, 0, -bw - sw], [back, top, bw + sw], m.wall, 860));
    // Basin rails and sleepers.
    if lod < 2 {
        let (pitch, gauge) = d.rail_mm;
        for s in [-1, 1] {
            b.add(block(
                [back, floor, s * gauge - 55],
                [hx, floor + 110, s * gauge + 55],
                m.rail,
                PLAIN,
            ));
        }
        let pitch = if lod == 0 { pitch } else { pitch * 3 };
        let mut x = back + pitch / 2;
        while x < hx - 200 {
            b.add(block(
                [x - 130, floor, -gauge - 350],
                [x + 130, floor + 60, gauge + 350],
                m.dark,
                800,
            ));
            x += pitch;
        }
    }
    b
}

/// A coil of rope: a ring of thick segments lying flat.
fn coil((x, z): (i32, i32), r: i32, y: i32, mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    for ring in [r] {
        for k in 0..10 {
            let at = |k: i32| -> P {
                let [a, b] = crate::kit::on_circle(ring, k * 64 / 10, 64);
                [x + a, y + 70, z + b]
            };
            m.add(tube(at(k), at(k + 1), 70, 70, 3, mat, PLAIN));
        }
    }
    m
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let (k, lod) = (cx.k, cx.lod);
    let p = &cx.c.shipyard;
    let d = &p.dock;
    let pal = cx.pal;
    let team = pal.team();
    let (steel, dark) = (k.mat("arch_steel"), k.mat("arch_dark"));
    let (sand, stone) = (pal.mat("st_sand"), k.mat("arch_stone"));
    let (olive, olive_dark) = (pal.mat("st_olive"), pal.mat("st_olive_dark"));
    let corr = k.mat("arch_corrugated");
    let concrete = pal.mat("st_concrete");
    let (top, ..) = d.heights_mm;
    let (hx, _) = d.quay_mm;
    let (bw, _) = d.basin_mm;
    let mut body = Mesh::new();
    let mut standing = Mesh::new();
    let mut cands = Vec::new();
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars = Vec::new();
    let mats = DockMats {
        wall: sand,
        deck: stone,
        floor: concrete,
        rail: steel,
        dark,
    };
    body.add(drydock(cx, d, mats, 800, &mut cands));
    // ---- Stairs down into the basin and ladders on the mouth ends.
    if lod.0 == 0 {
        for i in 0..6 {
            let x = -hx + 3200 + i * 300;
            body.add(block(
                [x, 0, -bw - 100],
                [x + 300, top - i * 260, -bw + 500],
                stone,
                950,
            ));
        }
        for z in [-bw - 900, bw + 900] {
            for off in [-160, 160] {
                body.add(tube(
                    [hx + 60, 200, z + off],
                    [hx + 60, top + 250, z + off],
                    40,
                    40,
                    4,
                    dark,
                    PLAIN,
                ));
            }
            for r in 0..6 {
                body.add(tube(
                    [hx + 60, 300 + r * 280, z - 160],
                    [hx + 60, 300 + r * 280, z + 160],
                    25,
                    25,
                    3,
                    dark,
                    PLAIN,
                ));
            }
        }
    }
    // ---- The gantry crane over the basin.
    let (cxm, h, r, _) = p.crane_mm;
    let jib_top = p.crane_mm.3;
    let legs_z = bw + d.heights_mm.2 + 1800;
    let broken = cx.wear >= 2;
    let crane = if cx.bare { &mut standing } else { &mut body };
    for s in [-1, 1] {
        let x = cxm;
        for dx in [-r - 500, r + 500] {
            crane.add(lattice(
                lod.0,
                (x + dx / 2, s * legs_z),
                (top, h),
                r / 2,
                3,
                [steel, olive],
            ));
        }
        crane.add(block(
            [x - r - 900, top, s * legs_z - 450],
            [x + r + 900, top + 250, s * legs_z + 450],
            olive_dark,
            PLAIN,
        ));
    }
    let (o0, o1) = p.overhang_mm;
    // The jib: two chords and braces; broken at wear 2 it sags from the far tower into the basin.
    let zs = -o0;
    let ze = if broken { -bw + 400 } else { o1 };
    let bay = [2600, 3600, 30_000][usize::from(lod.0.min(2))];
    let sag = |z: i32| -> i32 {
        if broken && z > -legs_z {
            (z + legs_z) * (h - top) / (ze + legs_z).max(1)
        } else {
            0
        }
    };
    if !cx.bare {
        for x in [cxm - 450, cxm + 450] {
            let mut z = zs;
            while z < ze {
                let e = (z + bay).min(ze);
                for y in [h, jib_top] {
                    crane.add(tube(
                        [x, y - sag(z), z],
                        [x, y - sag(e), e],
                        90,
                        90,
                        4,
                        steel,
                        PLAIN,
                    ));
                }
                if lod.0 < 2 {
                    crane.add(tube(
                        [x, h - sag(z), z],
                        [x, jib_top - sag(e), e],
                        50,
                        50,
                        3,
                        olive,
                        PLAIN,
                    ));
                    crane.add(tube(
                        [x, h - sag(z), z],
                        [x, jib_top - sag(z), z],
                        50,
                        50,
                        3,
                        olive,
                        PLAIN,
                    ));
                }
                z = e;
            }
        }
        // Counterweight with a blue band, cab and hook.
        let (wl, wh) = p.weight_mm;
        crane.add(block(
            [cxm - 750, h - wh / 2, zs - wl],
            [cxm + 750, h + wh, zs],
            concrete,
            PLAIN,
        ));
        cands.push(strip(
            (cxm - 700, cxm + 500),
            (zs - wl + 80, zs - 80),
            h + wh + 20,
            team,
        ));
        if !broken {
            // The apex and the stays.
            let apex = [cxm, jib_top + 1100, -legs_z];
            if lod.0 < 2 {
                for z in [zs, o1] {
                    crane.add(tube(apex, [cxm, jib_top, z], 35, 35, 3, dark, PLAIN));
                }
            }
            crane.add(tube(
                [cxm, jib_top, -legs_z],
                apex,
                110,
                80,
                4,
                steel,
                PLAIN,
            ));
            crane.add(block(
                [cxm + 500, h - 1100, -legs_z + 500],
                [cxm + 1500, h - 100, -legs_z + 1500],
                olive,
                PLAIN,
            ));
            let off = if cx.wear >= 1 { 700 } else { 0 };
            let hz = 600;
            if lod.0 < 2 {
                crane.add(tube(
                    [cxm, h, hz],
                    [cxm + off, h - p.hook_mm, hz],
                    25,
                    25,
                    3,
                    dark,
                    PLAIN,
                ));
            }
            crane.add(block(
                [cxm + off - 200, h - p.hook_mm - 350, hz - 200],
                [cxm + off + 200, h - p.hook_mm, hz + 200],
                olive_dark,
                PLAIN,
            ));
        }
    }
    // ---- The workshop shed on the far quay.
    let (sx0, sz0, sx1, sz1) = p.shed_mm;
    let (eave, ridge) = p.shed_h_mm;
    let mid = (sz0 + sz1) / 2;
    let (ey, ry) = (top + eave, top + ridge);
    body.add(block([sx0, top, sz0], [sx1, ey, sz1], corr, 900));
    // Gable ends.
    for (x, o) in [(sx0, -1), (sx1, 1)] {
        body.face(&[[x, ey, sz0], [x, ry, mid], [x, ey, sz1]], corr, [o, 0, 0]);
    }
    let holed = cx.wear >= 1;
    if cx.wear < 2 && !cx.bare {
        body.add(lean_to(
            (sx0 - 200, sx1 + 200),
            (mid, ry + 40),
            (sz1 + 200, ey),
            120,
            corr,
        ));
        let (x0, x1) = if holed {
            (sx0 - 200, (sx0 + sx1) / 2)
        } else {
            (sx0 - 200, sx1 + 200)
        };
        body.add(lean_to(
            (x0, x1),
            (sz0 - 200, ey),
            (mid, ry + 40),
            120,
            corr,
        ));
        if holed {
            scars.push(([sx1 - 700, ey, mid - 500], 900));
        }
        // A blue patch on the roof.
        for z in [mid + 300, sz1 - 300] {
            let y = ry - (ry - ey) * (z - mid) / (sz1 - mid);
            let _ = y;
        }
        let at = |z: i32| ry + 60 - (ry - ey) * (z - mid) / (sz1 + 200 - mid);
        cands.push(quad(
            [
                [sx0 + 300, at(mid + 300), mid + 300],
                [sx0 + 1400, at(mid + 300), mid + 300],
                [sx0 + 1400, at(mid + 1400), mid + 1400],
                [sx0 + 300, at(mid + 1400), mid + 1400],
            ],
            team,
            [0, 1, 0],
        ));
    } else {
        scars.push(([(sx0 + sx1) / 2, ey, mid], 1400));
    }
    if lod.0 < 2 && !cx.bare {
        // The door and windows towards the basin.
        body.add(quad(
            [
                [sx0 + 600, top, sz1 + 30],
                [sx0 + 1900, top, sz1 + 30],
                [sx0 + 1900, top + 1900, sz1 + 30],
                [sx0 + 600, top + 1900, sz1 + 30],
            ],
            olive_dark,
            [0, 0, 1],
        ));
        for i in 0..2 {
            let x = sx0 + 2400 + i * 800;
            body.add(quad(
                [
                    [x, top + 1100, sz1 + 30],
                    [x + 500, top + 1100, sz1 + 30],
                    [x + 500, top + 1600, sz1 + 30],
                    [x, top + 1600, sz1 + 30],
                ],
                dark,
                [0, 0, 1],
            ));
        }
        body.add(tube(
            [sx0 + 800, ry - 400, mid],
            [sx0 + 800, ry + 500, mid],
            160,
            160,
            6,
            dark,
            PLAIN,
        ));
    }
    anchors.push(("fx_smoke_0".into(), [sx0 + 800, ry + 600, mid]));
    anchors.push(("fx_fire_0".into(), [sx0 - 800, top + 300, mid]));
    anchors.push(("fx_steam_0".into(), [sx0 + 800, ry + 500, mid]));
    anchors.push(("light_door".into(), [sx0 + 1250, top + 2200, sz1 + 200]));
    // ---- Floodlight masts and the yard.
    for (i, &(x, z)) in p.floods_mm.iter().enumerate() {
        if (broken && i == 0) || lod.0 >= 2 {
            continue;
        }
        let fh = top + p.flood_h_mm;
        body.add(lattice(
            lod.0,
            (x, z),
            (top, fh),
            220,
            3,
            [steel, olive_dark],
        ));
        body.add(block(
            [x - 420, fh, z - 120],
            [x + 420, fh + 380, z + 120],
            dark,
            PLAIN,
        ));
        if lod.0 == 0 {
            for dx in [-280, 0, 280] {
                body.add(block(
                    [x + dx - 100, fh + 80, z + 120],
                    [x + dx + 100, fh + 300, z + 150],
                    k.mat("arch_lamp"),
                    PLAIN,
                ));
            }
        }
        anchors.push((format!("light_flood_{i}"), [x, fh + 190, z + 200]));
    }
    if lod.0 < 2 && !cx.bare {
        for &(x, z) in &p.barrels_mm {
            body.add(barrel_pile(k, lod).moved([x, top, z]));
        }
        for &(x, z) in &p.crates_mm {
            body.add(crate_pile(k, lod).moved([x, top, z]));
        }
        if lod.0 == 0 {
            for &(x, z, r) in &p.coils_mm {
                body.add(coil((x, z), r, top, k.mat("arch_rope")));
            }
        }
    }
    Built {
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![[(sx0 + sx1) / 2, 0, mid]],
        roof_level: Some(ry),
        volumes: vec![([sx0, 0, sz0], [sx1, ry, sz1])],
        ground: top,
        standing,
        rubble: vec![sand, concrete, steel],
        frames: Vec::new(),
        fixtures: Vec::new(),
    }
}
