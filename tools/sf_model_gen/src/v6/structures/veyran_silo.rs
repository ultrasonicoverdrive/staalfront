//! The Veyran ore silo (WP11.14v7, `docs/rules/structures_v6.md`): three ribbed plate tanks on concrete plinths with
//! sloped fins, closed domed roofs with railings, a junction box on a lattice with fat pipes to the tank tops, a concrete
//! loading house with a mono-pitch plate roof, and a belt out of it into a trough of warm orange ore. Sizes and places
//! are `veyran_silo` of `assets/design/structures_v6.ron`.
//!
//! Anchors: `fx_steam_0` over the house vent, `light_door`, `light_flood_0` on the lamp post. Team: diagonal bands round
//! the tanks, the rim of their roofs and diagonal stripes on the house roof.
//! Wear: 1 holes two tanks, breaks a window and lets the belt hang; 2 tears one tank open (dark inside), takes its pipe,
//! drops the belt and half the house roof. Bare: plinths, staves and the house walls.

use crate::kit::{Mat, Mesh, P, PLAIN, Tone};
use crate::v6::props::geo::{block, tri, tube};

use super::veyran::{Skin, prism, stencil, vent};
use super::veyran_center::{lamp_post, lattice, quad, window};
use super::yard::{Belt, conveyor, dirt, flat, stain};
use super::{Built, Ctx, Faction, Structure};

/// The Veyran ore silo on the ore silo's record.
pub const VEYRAN_ORE_SILO: Structure = Structure {
    faction: Faction::Veyran,
    record: "ore_silo",
    build,
};

/// The apron's top.
const APRON: i32 = 100;

/// The ore: warm orange.
const ORE: &str = "st_ore";

/// A tank: its middle, radius and height of the shell over the plinth.
#[derive(Clone, Copy)]
struct Tank {
    x: i32,
    z: i32,
    r: i32,
    h: i32,
}

/// The sides of a tank per level.
fn sides(lod: u8) -> u32 {
    [16, 8, 8][usize::from(lod.min(2))]
}

/// The point on the circle of radius `r` round the tank at side `k` of `n`, at height `y`.
fn ring_at(t: Tank, r: i32, k: u32, n: u32, y: i32) -> P {
    let [a, b] = crate::kit::on_circle(r, (k * 64 / n) as i32, 64);
    [t.x + a, y, t.z + b]
}

/// The outline of a tank on the ground plan.
fn outline(t: Tank, r: i32, n: u32) -> Vec<(i32, i32)> {
    (0..n)
        .map(|k| {
            let p = ring_at(t, r, k, n, 0);
            (p[0], p[2])
        })
        .collect()
}

/// A drum of radius `r` from `y0` to `y1`, closed on top.
fn drum(t: Tank, r: i32, (y0, y1): (i32, i32), n: u32, mat: Mat, tone: Tone) -> Mesh {
    prism(&outline(t, r, n), y0, |_| y1, mat, tone)
}

/// The torn shell: jagged wall outside and inside, a dark floor well down.
fn torn(t: Tank, (y0, y1): (i32, i32), n: u32, s: Skin) -> Mesh {
    let mut m = Mesh::new();
    let top = |k: u32| y1 + (crate::stages::hash(k % n * 13 + 5) % 900) as i32 - 450;
    let inner = t.r - 90;
    for k in 0..n {
        let (a, b) = (ring_at(t, t.r, k, n, 0), ring_at(t, t.r, k + 1, n, 0));
        let out = [
            i64::from(a[0] + b[0] - 2 * t.x),
            0,
            i64::from(a[2] + b[2] - 2 * t.z),
        ];
        for (r, mat, out) in [(t.r, s.plate, out), (inner, s.dark, [-out[0], 0, -out[2]])] {
            let (a0, b0) = (ring_at(t, r, k, n, y0), ring_at(t, r, k + 1, n, y0));
            let (a1, b1) = (
                ring_at(t, r, k, n, top(k)),
                ring_at(t, r, k + 1, n, top(k + 1)),
            );
            tri(&mut m, a0, b0, b1, mat, 900, out);
            tri(&mut m, a0, b1, a1, mat, 900, out);
        }
        // The torn edge.
        let q = [
            ring_at(t, t.r, k, n, top(k)),
            ring_at(t, t.r, k + 1, n, top(k + 1)),
            ring_at(t, inner, k + 1, n, top(k + 1)),
            ring_at(t, inner, k, n, top(k)),
        ];
        m.face(&q, s.dark, [0, 1, 0]);
        let floor = y0 + 700;
        tri(
            &mut m,
            [t.x, floor, t.z],
            ring_at(t, inner, k, n, floor),
            ring_at(t, inner, k + 1, n, floor),
            s.void,
            PLAIN,
            [0, 1, 0],
        );
    }
    m
}

/// The diagonal red band round a tank between the heights: one slanted panel a side.
fn diagonal_band(t: Tank, (y0, y1): (i32, i32), n: u32, team: Mat) -> Mesh {
    let mut m = Mesh::new();
    let r = t.r + 45;
    for k in 0..n {
        let (a, b) = (ring_at(t, r, k, n, 0), ring_at(t, r, k + 1, n, 0));
        let out = [
            i64::from(a[0] + b[0] - 2 * t.x),
            0,
            i64::from(a[2] + b[2] - 2 * t.z),
        ];
        let at = |u: i32, y: i32| -> P {
            [
                a[0] + (b[0] - a[0]) * u / 100,
                y,
                a[2] + (b[2] - a[2]) * u / 100,
            ]
        };
        m.face(&[at(0, y0), at(62, y0), at(98, y1), at(36, y1)], team, out);
    }
    m
}

/// The team rim on a tank's roof: a flat ring just over the lid.
fn roof_rim(t: Tank, y: i32, w: i32, n: u32, team: Mat) -> Mesh {
    let mut m = Mesh::new();
    let short = |r: i32, k: u32| -> P {
        let (a, b) = (ring_at(t, r, k, n, y), ring_at(t, r, k + 1, n, y));
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * 85 / 100)
    };
    for k in 0..n {
        m.face(
            &[
                ring_at(t, t.r - 40, k, n, y),
                short(t.r - 40, k),
                short(t.r - w, k),
                ring_at(t, t.r - w, k, n, y),
            ],
            team,
            [0, 1, 0],
        );
    }
    m
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let s = Skin::new(cx, cx.pal);
    let (lod, p) = (cx.lod, &cx.c.veyran_silo);
    let team = cx.pal.team();
    let ore = cx.pal.mat(ORE);
    let ((ax0, ax1), (az0, az1)) = p.apron_mm;
    let n = sides(lod.0);
    let mut body = Mesh::new();
    let mut standing = Mesh::new();
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    let mut cands: Vec<Mesh> = Vec::new();
    let mut fixtures = Vec::new();
    // ---- The apron and the yard.
    let (hx0, hz0, hx1, hz1) = p.house_mm;
    for r in [
        (ax0, az0, ax1, hz0),
        (ax0, hz0, hx0, hz1),
        (hx0, hz0, hx1, hz1),
        (hx1, hz0, ax1, hz1),
        (ax0, hz1, ax1, az1),
    ] {
        body.add(flat(r, APRON, s.concrete, 740));
    }
    for (a, b, out) in [
        ((ax0, az0), (ax1, az0), (0, -1)),
        ((ax1, az0), (ax1, az1), (1, 0)),
        ((ax1, az1), (ax0, az1), (0, 1)),
        ((ax0, az1), (ax0, az0), (-1, 0)),
    ] {
        body.add(quad(
            [
                [a.0, 0, a.1],
                [b.0, 0, b.1],
                [b.0, APRON, b.1],
                [a.0, APRON, a.1],
            ],
            s.concrete,
            [out.0, 0, out.1],
        ));
    }
    if lod.0 == 0 {
        let earth = cx.pal.mat("st_earth");
        for (a, b, o, seed) in [
            ((ax0, az1), (ax1, az1), (0, 1), 51),
            ((ax0, az0), (ax0, az1), (-1, 0), 53),
            ((ax1, az0), (ax1, az1), (1, 0), 59),
        ] {
            body.add(dirt(a, b, o, (220, 180), APRON, earth, seed));
        }
        for (i, &(x, z, r)) in p.spills_mm.iter().enumerate() {
            body.add(stain(
                x,
                z,
                r,
                APRON + 8 + i as i32,
                (ore, 700),
                i as u32 + 3,
            ));
        }
    }
    // ---- The tanks.
    for (i, &(x, z, r, h)) in p.tanks_mm.iter().enumerate() {
        let t = Tank { x, z, r, h };
        let y0 = APRON + p.plinth_mm;
        let top = y0 + t.h;
        let ripped = cx.wear >= 2 && i == p.torn_tank;
        body.add(drum(t, r + 170, (APRON, y0), n, s.concrete, 900));
        if cx.bare {
            // Going up: the staves and two hoops.
            let staves = if lod.0 == 0 { 16 } else { 8 };
            for k in 0..staves {
                let a = ring_at(t, r, k, staves, y0);
                standing.add(block(
                    [a[0] - 40, y0, a[2] - 40],
                    [a[0] + 40, top - 900, a[2] + 40],
                    s.dark,
                    PLAIN,
                ));
            }
            if lod.0 < 2 {
                for y in [(y0 + top) / 2 - 500, top - 900] {
                    for k in 0..n {
                        standing.add(tube(
                            ring_at(t, r, k, n, y),
                            ring_at(t, r, k + 1, n, y),
                            45,
                            45,
                            3,
                            s.dark,
                            PLAIN,
                        ));
                    }
                }
            }
            continue;
        }
        // Sloped fins at the four diagonals.
        if lod.0 < 2 {
            for (dx, dz) in [(1, 1), (-1, 1), (-1, -1), (1, -1)] {
                let d = (r + 120) * 707 / 1000;
                let (cx0, cz0) = (x + dx * d, z + dz * d);
                let pts = [
                    (cx0 - 150, cz0 - 150),
                    (cx0 + 150, cz0 - 150),
                    (cx0 + 150, cz0 + 150),
                    (cx0 - 150, cz0 + 150),
                ];
                let inner = move |q: (i32, i32)| (q.0 - x) * dx + (q.1 - z) * dz < 2 * d;
                body.add(prism(
                    &pts,
                    APRON,
                    move |q| if inner(q) { y0 + 1100 } else { y0 + 300 },
                    s.concrete,
                    980,
                ));
            }
        }
        if ripped {
            let keep = y0 + t.h * p.torn_permille / 1000;
            body.add(torn(t, (y0, keep), n, s));
            scars.push(([x, keep, z], r));
        } else {
            body.add(drum(t, r, (y0, top), n, s.plate, 880));
            if lod.0 < 2 {
                for y in [y0 + t.h * 2 / 5, top - 130] {
                    body.add(drum(t, r + 60, (y, y + 130), n, s.dark, 1000));
                }
                // The lid: a low domed cap, closed, and its hatch.
                body.add(tube(
                    [x, top, z],
                    [x, top + 380, z],
                    r * 72 / 100,
                    r * 30 / 100,
                    n,
                    s.plate,
                    PLAIN,
                ));
                body.add(drum(
                    t,
                    r * 30 / 100,
                    (top + 300, top + 470),
                    n,
                    s.dark,
                    900,
                ));
            }
        }
        if lod.0 == 0 {
            // Ribs up the shell, and the railing round the roof.
            for k in (0..n).step_by(2) {
                let a = ring_at(t, r + 20, k, n, y0);
                let high = if ripped { y0 + t.h / 4 } else { top };
                body.add(tube(a, [a[0], high, a[2]], 50, 50, 3, s.dark, PLAIN));
                if !ripped {
                    let b = ring_at(t, r - 30, k, n, top);
                    body.add(tube(b, [b[0], top + 520, b[2]], 30, 30, 3, s.dark, PLAIN));
                }
            }
            if !ripped {
                for k in 0..n {
                    body.add(tube(
                        ring_at(t, r - 30, k, n, top + 520),
                        ring_at(t, r - 30, k + 1, n, top + 520),
                        30,
                        30,
                        3,
                        s.dark,
                        PLAIN,
                    ));
                }
            }
        }
        // Holes of a damaged tank, on the side the camera sees.
        if cx.wear >= 1 && !ripped && i != 2 {
            let c = [x + 250, y0 + t.h * 45 / 100 + 250 * i as i32, z + r + 60];
            if lod.0 < 2 {
                body.add(quad(
                    [
                        [c[0] - 340, c[1] - 260, c[2]],
                        [c[0] + 300, c[1] - 380, c[2]],
                        [c[0] + 420, c[1] + 300, c[2]],
                        [c[0] - 260, c[1] + 420, c[2]],
                    ],
                    s.void,
                    [0, 0, 1],
                ));
            }
            scars.push((c, 400));
        }
        let band_top = if ripped {
            y0 + t.h * p.torn_permille / 1000 - 550
        } else {
            top - p.band_drop_mm
        };
        cands.push(diagonal_band(t, (band_top - p.band_mm, band_top), n, team));
        if !ripped {
            cands.push(roof_rim(t, top + 25, p.rim_mm, n, team));
        }
    }
    // ---- A pressure gauge on the front of the first tank.
    if !cx.bare
        && lod.0 == 0
        && !(cx.wear >= 2 && p.torn_tank == 0)
        && let Some(&(x, z, r, _)) = p.tanks_mm.first()
    {
        let y = p.gauge_y_mm;
        body.add(tube(
            [x, y, z + r - 40],
            [x, y, z + r + 130],
            380,
            380,
            12,
            s.dark,
            PLAIN,
        ));
        body.add(tube(
            [x, y, z + r + 100],
            [x, y, z + r + 160],
            300,
            300,
            12,
            s.concrete,
            PLAIN,
        ));
        body.add(block(
            [x - 25, y, z + r + 160],
            [x + 200, y + 50, z + r + 180],
            s.void,
            PLAIN,
        ));
    }
    // ---- The junction box on its lattice, the fat pipes to the tank tops and down into the house.
    let (bx, bz, by, bh) = p.box_mm;
    if !cx.bare {
        let from = body.tris.len();
        let high = if cx.wear >= 2 { by - 900 } else { by };
        body.add(lattice(
            lod.0,
            (bx, bz),
            (APRON, high),
            bh - 60,
            4,
            [s.dark, s.dark],
        ));
        body.add(block(
            [bx - bh, high, bz - bh],
            [bx + bh, high + 2 * bh, bz + bh],
            s.plate,
            960,
        ));
        if lod.0 < 2 {
            body.add(block(
                [bx - bh / 2, high + 2 * bh, bz - bh / 2],
                [bx + bh / 2, high + 2 * bh + 130, bz + bh / 2],
                s.dark,
                PLAIN,
            ));
        }
        let segs = [8, 6, 3][usize::from(lod.0.min(2))];
        let (pr, ym) = (p.pipe_r_mm, high + bh);
        for (i, &(x, z, _, h)) in p.tanks_mm.iter().enumerate() {
            if cx.wear >= 2 && i == p.torn_tank {
                continue;
            }
            let lid = APRON + p.plinth_mm + h + 380;
            if lod.0 < 2 {
                body.add(tube([bx, ym, bz], [x, ym, z], pr, pr, segs, s.plate, PLAIN));
            }
            body.add(tube(
                [x, ym + pr, z],
                [x, lid, z],
                pr,
                pr,
                segs,
                s.plate,
                PLAIN,
            ));
            if lod.0 == 0 {
                body.add(tube(
                    [x, lid, z],
                    [x, lid + 150, z],
                    pr + 80,
                    pr + 80,
                    segs,
                    s.dark,
                    PLAIN,
                ));
            }
        }
        if lod.0 < 2 {
            let (dx, dz) = p.drop_mm;
            body.add(tube(
                [bx, ym, bz],
                [dx, ym, dz],
                pr,
                pr,
                segs,
                s.plate,
                PLAIN,
            ));
            body.add(tube(
                [dx, ym + pr, dz],
                [dx, p.house_h_mm.0, dz],
                pr,
                pr,
                segs,
                s.plate,
                PLAIN,
            ));
        }
        fixtures.push(([bx, APRON, bz], from..body.tris.len()));
    }
    // ---- The loading house: thick walls, a mono-pitch plate roof high at the back.
    let (hback, hfront) = p.house_h_mm;
    let w = 220;
    let roof_y = |z: i32| hback + (hfront - hback) * (z - hz0) / (hz1 - hz0);
    for (x0, z0, x1, z1) in [
        (hx0, hz1 - w, hx1, hz1),
        (hx0, hz0, hx1, hz0 + w),
        (hx0, hz0 + w, hx0 + w, hz1 - w),
        (hx1 - w, hz0 + w, hx1, hz1 - w),
    ]
    .into_iter()
    .take(if lod.0 < 2 { 4 } else { 0 })
    {
        body.add(prism(
            &[(x0, z0), (x1, z0), (x1, z1), (x0, z1)],
            APRON,
            |q| roof_y(q.1),
            s.concrete,
            900,
        ));
    }
    // Far off the house is one block.
    if lod.0 >= 2 {
        body.add(prism(
            &[(hx0, hz0), (hx1, hz0), (hx1, hz1), (hx0, hz1)],
            APRON,
            |q| roof_y(q.1),
            s.concrete,
            900,
        ));
    }
    let mid = (hx0 + hx1) / 2;
    if !cx.bare {
        let (ov, th) = (180, 140);
        // Heavily damaged: the front half of the roof is gone.
        let front = if cx.wear >= 2 {
            (hz0 + hz1) / 2
        } else {
            hz1 + ov
        };
        let pts = [
            (hx0 - ov, hz0 - ov),
            (hx1 + ov, hz0 - ov),
            (hx1 + ov, front),
            (hx0 - ov, front),
        ];
        // A closed slab: the top follows the pitch.
        let mut roof = prism(&pts, hfront - 100, |q| roof_y(q.1) + th, s.plate, 920);
        if cx.wear >= 2 {
            scars.push(([mid, roof_y(front), front], 600));
        }
        body.add(std::mem::replace(&mut roof, Mesh::new()));
        if lod.0 == 0 {
            // Standing seams down the pitch.
            let mut x = hx0 + 250;
            while x < hx1 {
                body.add(tube(
                    [x, roof_y(hz0) + th + 20, hz0],
                    [x, roof_y(front.min(hz1)) + th + 20, front.min(hz1)],
                    35,
                    35,
                    3,
                    s.dark,
                    PLAIN,
                ));
                x += 420;
            }
        }
        // Diagonal team stripes on the roof.
        for k in 0..2 {
            let x0 = hx0 + 100 + k * p.stripe_mm.1;
            let (w, skew) = (p.stripe_mm.0, p.stripe_mm.2);
            let (z0, z1) = (hz0 + 100, front.min(hz1) - 100);
            let y = |z: i32| roof_y(z) + th + 60;
            cands.push(quad(
                [
                    [x0 + skew, y(z0), z0],
                    [x0 + skew + w, y(z0), z0],
                    [x0 + w, y(z1), z1],
                    [x0, y(z1), z1],
                ],
                team,
                [0, 1, 0],
            ));
        }
        // The door, the windows and the lamp over the door.
        let (gw, gh) = p.gate_mm;
        body.add(quad(
            [
                [mid - gw / 2, APRON, hz1 + 20],
                [mid + gw / 2, APRON, hz1 + 20],
                [mid + gw / 2, gh, hz1 + 20],
                [mid - gw / 2, gh, hz1 + 20],
            ],
            s.void,
            [0, 0, 1],
        ));
        if cx.wear < 2 && lod.0 < 2 {
            let (ww, wh, wy) = p.window_mm;
            for (k, &z) in p.windows_mm.iter().enumerate() {
                let high = if cx.wear > k as u8 { wh / 2 } else { wh };
                body.add(window([hx0, wy, z], (-1, 0), (ww, high), s.glass));
            }
        }
        if lod.0 < 2 {
            body.add(block(
                [mid - 200, gh + 120, hz1],
                [mid + 200, gh + 300, hz1 + 300],
                s.dark,
                PLAIN,
            ));
            body.add(block(
                [mid - 150, gh + 80, hz1 + 80],
                [mid + 150, gh + 120, hz1 + 260],
                cx.k.mat("arch_lamp"),
                PLAIN,
            ));
        }
        anchors.push(("light_door".into(), [mid, gh + 40, hz1 + 200]));
        let (vx, vz) = p.vent_mm;
        if cx.wear < 2 {
            if lod.0 < 2 {
                body.add(vent(cx, s, [vx, roof_y(vz), vz], 560, 480));
            }
            anchors.push(("fx_steam_0".into(), [vx, roof_y(vz) + 800, vz]));
        }
        // ---- The belt out of the door into the trough, with ore on it.
        let (tx0, tz0, tx1, tz1) = p.trough_mm;
        let a = [mid, p.belt_y_mm.0, hz1];
        let b = [mid, p.belt_y_mm.1, tz0 + 150];
        let form = match cx.wear {
            0 => Belt::Whole,
            1 => Belt::Hanging,
            _ => Belt::Fallen(450),
        };
        body.add(conveyor(
            &cx.c.yard.conveyor,
            lod,
            a,
            b,
            form,
            (s.dark, s.plate),
        ));
        for r in [
            (tx0, tz0, tx1, tz0 + 100),
            (tx0, tz1 - 100, tx1, tz1),
            (tx0, tz0 + 100, tx0 + 100, tz1 - 100),
            (tx1 - 100, tz0 + 100, tx1, tz1 - 100),
        ]
        .into_iter()
        .filter(|_| lod.0 < 2)
        {
            body.add(block([r.0, APRON, r.1], [r.2, 520, r.3], s.plate, 800));
        }
        body.add(flat(
            (tx0 + 100, tz0 + 100, tx1 - 100, tz1 - 100),
            420,
            ore,
            800,
        ));
        let lumps = [14, 6, 2][usize::from(lod.0.min(2))];
        for k in 0..lumps {
            let h = |j: u32| crate::stages::hash(k * 31 + j);
            let x = tx0 + 260 + (h(1) % (tx1 - tx0 - 520) as u32) as i32;
            let z = tz0 + 220 + (h(2) % (tz1 - tz0 - 440) as u32) as i32;
            body.add(crate::stages::chunk(
                [x, 420, z],
                170 + (h(3) % 100) as i32,
                300,
                k + 7,
                ore,
                lod,
            ));
        }
        if cx.wear == 0 && lod.0 < 2 {
            for k in 1..6 {
                let at = |i: usize| a[i] + (b[i] - a[i]) * k / 6;
                body.add(crate::stages::chunk(
                    [at(0), at(1) + 30, at(2)],
                    170,
                    200,
                    k as u32 + 90,
                    ore,
                    lod,
                ));
            }
        }
        // Ore spilled beside the trough and between the tanks.
        for (i, &(x, z, r)) in p.spills_mm.iter().enumerate() {
            if lod.0 < 2 {
                body.add(crate::stages::chunk(
                    [x, APRON, z],
                    r * 2 / 3,
                    r / 2,
                    i as u32 + 40,
                    ore,
                    lod,
                ));
            }
        }
        // ---- The lamp post.
        let (lx, lz, ldx, ldz) = p.lamp_mm;
        if cx.wear < 2 {
            let (m, at) = lamp_post(cx, s, (lx, lz), (ldx, ldz), p.lamp_h_mm);
            body.add(m);
            anchors.push(("light_flood_0".into(), at));
        }
    }
    if cx.bare || cx.wear >= 2 {
        for &(x, z) in &p.marks_mm {
            cands.push(stencil(lod.0, x, z, 900, 700, APRON + 20, team));
        }
    }
    Built {
        fixtures,
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![[mid, 0, (hz0 + hz1) / 2]],
        roof_level: Some(hfront),
        volumes: vec![([hx0, 0, hz0], [hx1, hback, hz1])],
        ground: APRON,
        standing,
        rubble: vec![s.concrete, s.plate, s.concrete, s.dark],
        frames: Vec::new(),
        mount: None,
    }
}
