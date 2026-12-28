//! The Veyran power plant (WP11.14v1, `docs/rules/structures_v6.md`): a board-formed concrete turbine hall with a
//! plate-clad boiler block and its steel stack behind it, two waisted concrete cooling towers at the back and a
//! transformer yard with blast walls under a steel portal on -x, joined by pipe runs. Sizes and places are
//! `veyran_power` of `assets/design/structures_v6.ron`; the shells are [`super::veyran`].
//!
//! The game: kind 1, footprint 2 x 3. Anchors: `fx_steam_<i>` over a whole tower, `fx_fire_tank_<i>` in a broken one,
//! `fx_chimney_0` over the stack, `light_door`, `light_flood_0`. Wear: 1 holes the roof and breaks one tower's lip
//! off; 2 opens the roof, breaks both towers low and tears the stack. Bare: walls and the towers' lower shells.

use crate::kit::{Mat, Mesh, P, PLAIN};
use crate::v6::kit::props::{barrel_pile, crate_pile};
use crate::v6::props::geo::{block, tri, tube};

use super::veyran::{Skin, add_slits, concrete_hall_slits, flat_roof, ladder, stencil, vent};
use super::yard::{dirt, flat, pipe_run, stain, wire};
use super::{Built, Ctx, Faction, Structure};

/// The Veyran power plant on the power plant's record.
pub const VEYRAN_POWER: Structure = Structure {
    faction: Faction::Veyran,
    record: "power_plant",
    build,
};

const APRON: i32 = 90;

/// A round hollow shell about `(x, z)`: `profile` is (height, radius) from the foot up, `tops` the height of each of
/// its sides (a whole tower: the last height of the profile). `inner` faces the inside.
pub fn shell(
    (x, z): (i32, i32),
    profile: &[(i32, i32)],
    tops: &[i32],
    (mat, inner): (Mat, Mat),
) -> Mesh {
    let n = tops.len();
    let radius = |y: i32| {
        let i = profile
            .windows(2)
            .position(|w| y <= w[1].0)
            .unwrap_or(profile.len() - 2);
        let ((y0, r0), (y1, r1)) = (profile[i], profile[i + 1]);
        r0 + (r1 - r0) * (y - y0) / (y1 - y0).max(1)
    };
    let at = |k: usize, y: i32, inset: i32| -> P {
        let [a, b] = crate::kit::on_circle(radius(y) - inset, (k % n) as i32 * 64 / n as i32, 64);
        [x + a, y, z + b]
    };
    let mut m = Mesh::new();
    for k in 0..n {
        // A corner takes the lower of its two sides, so the broken rim is a saw.
        let top = |k: usize| (tops[k % n] + tops[(k + n - 1) % n]) / 2;
        let (t0, t1) = (top(k), top(k + 1));
        let mid = at(k, t0, 0);
        let out = [
            i64::from(mid[0] + at(k + 1, t1, 0)[0] - 2 * x),
            0,
            i64::from(mid[2] + at(k + 1, t1, 0)[2] - 2 * z),
        ];
        let inward = [-out[0], 0, -out[2]];
        let mut ys: Vec<(i32, i32)> = vec![(0, 0)];
        for &(y, _) in profile.iter().skip(1) {
            ys.push((y.min(t0), y.min(t1)));
        }
        for (i, w) in ys.windows(2).enumerate() {
            let tone = 900 + (crate::stages::hash((i * 17 + k / 2) as u32) % 140) as u16;
            let ((a0, a1), (b0, b1)) = (w[0], w[1]);
            for (inset, face, to, tone) in [(0, mat, out, tone), (140, inner, inward, 600)] {
                let (p, q) = (at(k, a0, inset), at(k + 1, a1, inset));
                let (r, s) = (at(k + 1, b1, inset), at(k, b0, inset));
                tri(&mut m, p, q, r, face, tone, to);
                tri(&mut m, p, r, s, face, tone, to);
            }
        }
        let (a, b) = (at(k, t0, 0), at(k + 1, t1, 0));
        let (c, d) = (at(k + 1, t1, 140), at(k, t0, 140));
        tri(&mut m, a, b, c, mat, PLAIN, [0, 1, 0]);
        tri(&mut m, a, c, d, mat, PLAIN, [0, 1, 0]);
    }
    m
}

/// One cooling tower: ribbed footing, the waisted shell with a lip and a crimson band. Returns it and the height left.
fn tower(cx: &Ctx, s: Skin, i: usize, at: (i32, i32)) -> (Mesh, i32) {
    let p = &cx.c.veyran_power;
    let (foot, waist, lip) = p.tower_radius_mm;
    let h = p.tower_h_mm;
    let ((d0, d1), (e0, e1)) = p.tower_left_permille;
    let left = if cx.bare {
        450
    } else {
        match cx.wear {
            0 => 1000,
            1 => [d0, d1][i],
            _ => [e0, e1][i],
        }
    };
    let n = [20, 8, 6][usize::from(cx.lod.0.min(2))];
    let profile = [
        (0, foot),
        (h / 4, (foot + waist) / 2),
        (h * 5 / 8, waist),
        (h, lip),
    ];
    let profile: &[(i32, i32)] = if cx.lod.0 >= 2 {
        &[profile[0], profile[2], profile[3]]
    } else {
        &profile
    };
    let high = h * left / 1000;
    let tops: Vec<i32> = (0..n)
        .map(|k| {
            if left == 1000 || cx.bare {
                return high;
            }
            let r = crate::stages::hash(
                cx.wear as u32 * 977 + i as u32 * 131 + (k * 20 / n) as u32 / 2,
            );
            high * (680 + (r % 400) as i32) / 1000
        })
        .collect();
    // Far off only the outer face and the rim.
    let mut m = shell(at, profile, &tops, (s.concrete, s.void));
    if cx.lod.0 >= 2 {
        return (m, high);
    }
    let (x, z) = at;
    // The floor inside: dark water.
    m.add(flat(
        (
            x - foot * 2 / 3,
            z - foot * 2 / 3,
            x + foot * 2 / 3,
            z + foot * 2 / 3,
        ),
        160,
        s.void,
        900,
    ));
    if cx.lod.0 == 0 {
        // Footing ring.
        m.add(shell(
            at,
            &[(0, foot + 110), (420, foot + 90)],
            &vec![420; n],
            (s.dark, s.dark),
        ));
    }
    if left == 1000 && !cx.bare {
        // The lip; the team band under it is a candidate ([`tower_band`]).
        let (y0, y1, r) = (h - 180, h, lip + 90);
        let ring = shell(
            (x, z),
            &[(0, r), (y1 - y0, r)],
            &vec![y1 - y0; n],
            (s.concrete, s.concrete),
        );
        m.add(ring.moved([0, y0, 0]));
    }
    (m, high)
}

/// The slanted stencil band under a whole tower's lip: one leaning bar on every side of the shell.
fn tower_band(cx: &Ctx, (x, z): (i32, i32), team: Mat) -> Mesh {
    let p = &cx.c.veyran_power;
    let (_, waist, lip) = p.tower_radius_mm;
    let h = p.tower_h_mm;
    let n = [20, 8, 6][usize::from(cx.lod.0.min(2))];
    let (y0, y1) = (h - 950, h - 350);
    // The shell's radius between the waist (5/8 up) and the lip, a little proud of it.
    let radius = |y: i32| waist + (lip - waist) * (y - h * 5 / 8) / (h - h * 5 / 8) + 30;
    let at = |k: i32, y: i32| -> P {
        let [a, b] = crate::kit::on_circle(radius(y), k * 64 / n, 64);
        [x + a, y, z + b]
    };
    let mix = |a: P, b: P, t: i32| -> P { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t / 100) };
    let mut m = Mesh::new();
    for k in 0..n {
        let low = |t: i32| mix(at(k, y0), at(k + 1, y0), t);
        let high = |t: i32| mix(at(k, y1), at(k + 1, y1), t);
        let (a, b) = (at(k, y0), at(k + 1, y0));
        let out = [
            i64::from(a[0] + b[0] - 2 * x),
            0,
            i64::from(a[2] + b[2] - 2 * z),
        ];
        m.face(&[low(0), low(72), high(100), high(28)], team, out);
    }
    m
}

/// One upright window pane from `a` to `b` on the ground plan, between the heights `y`, facing `out`.
fn pane([a, b]: [(i32, i32); 2], (y0, y1): (i32, i32), out: (i64, i64), glass: Mat) -> Mesh {
    let mut m = Mesh::new();
    m.face(
        &[
            [a.0, y0, a.1],
            [b.0, y0, b.1],
            [b.0, y1, b.1],
            [a.0, y1, a.1],
        ],
        glass,
        [out.0, 0, out.1],
    );
    m
}

/// A slanted stencil band on an upright wall: from `a` to `b` on the ground plan, between the heights `y`, facing
/// `out`.
pub(super) fn wall_band(
    a: (i32, i32),
    b: (i32, i32),
    (y0, y1): (i32, i32),
    out: (i64, i64),
    team: Mat,
) -> Mesh {
    let len = (b.0 - a.0).abs() + (b.1 - a.1).abs();
    let n = (len / 620).max(1);
    let step = len / n;
    let at =
        |u: i32, y: i32| -> P { [a.0 + (b.0 - a.0) * u / len, y, a.1 + (b.1 - a.1) * u / len] };
    let mut m = Mesh::new();
    for i in 0..n {
        let u = i * step;
        let (bar, skew) = (step * 3 / 5, step * 3 / 10);
        m.face(
            &[
                at(u, y0),
                at(u + bar, y0),
                at(u + bar + skew, y1),
                at(u + skew, y1),
            ],
            team,
            [out.0, 0, out.1],
        );
    }
    m
}

fn transformer(cx: &Ctx, s: Skin) -> Mesh {
    let (w, h, d) = cx.c.veyran_power.transformer_mm;
    let mut m = block([-w / 2, 0, -d / 2], [w / 2, h, d / 2], s.dark, PLAIN);
    if cx.lod.0 >= 2 {
        return m;
    }
    for side in [-1, 1].into_iter().filter(|_| cx.lod.0 == 0) {
        for i in 0..5 {
            let x = -w / 2 + w * (2 * i + 1) / 10;
            let z = side * (d / 2 + 90);
            m.add(block(
                [x - 30, h / 8, z - 90],
                [x + 30, h * 7 / 8, z + 90],
                s.plate,
                900,
            ));
        }
    }
    for i in 0..3 {
        let x = -w / 2 + w * (2 * i + 1) / 6;
        m.add(tube(
            [x, h, 0],
            [x, h + 620, 0],
            110,
            60,
            6,
            s.concrete,
            700,
        ));
        for k in (0..3).filter(|_| cx.lod.0 == 0) {
            let y = h + 120 + k * 160;
            m.add(tube([x, y, 0], [x, y + 50, 0], 150, 140, 6, s.void, 1200));
        }
    }
    m
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let s = Skin::new(cx, cx.pal);
    let (lod, p) = (cx.lod, &cx.c.veyran_power);
    let team = cx.pal.team();
    let ((ax0, ax1), (az0, az1)) = p.apron_mm;
    let (x0, z0, x1, z1) = p.hall_mm;
    let h = p.hall_h_mm;
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    // Apron: joints, oil, worn earth, cable trench plates.
    let mut body = block([ax0, 0, az0], [ax1, APRON, az1], s.concrete, 760);
    if lod.0 < 2 {
        let earth = cx.pal.mat("st_earth");
        for (a, b, o, seed) in [
            ((ax0, az1), (ax1, az1), (0, 1), 3),
            ((ax0, az0), (ax0, az1), (-1, 0), 5),
            ((ax1, az0), (ax1, az1), (1, 0), 9),
        ] {
            body.add(dirt(a, b, o, (420, 250), APRON, earth, seed));
        }
        let mut z = az0 + 1800;
        while z < az1 {
            body.add(flat((ax0, z, ax1, z + 45), APRON + 6, s.concrete, 560));
            z += 1800;
        }
        for i in 0..if lod.0 == 0 { 18 } else { 4 } {
            let r = |k: u32| crate::stages::hash(i * 31 + k);
            let x = ax0 + 500 + (r(1) % (ax1 - ax0 - 1000) as u32) as i32;
            let z = az0 + 500 + (r(2) % (az1 - az0 - 1000) as u32) as i32;
            let (mat, tone) = if i % 3 == 0 {
                (earth, 720)
            } else {
                (s.void, 1350)
            };
            body.add(stain(
                x,
                z,
                200 + (r(3) % 420) as i32,
                APRON + 8 + i as i32 % 3,
                (mat, tone),
                i,
            ));
        }
        for i in 0..if lod.0 == 0 { 6 } else { 0 } {
            let z = 200 + i * 700;
            body.add(flat((-1150, z, -850, z + 620), APRON + 14, s.dark, 850));
        }
    }
    // The turbine hall.
    body.add(concrete_hall_slits(cx, s, p.hall_mm, h, p.gate_mm, |_| {
        None
    }));
    // The clerestory over the gate, to the south.
    if !cx.bare && lod.0 < 2 {
        let xm = (x0 + x1) / 2;
        // Pane size and height under the eave are the recipe's; the places are data.
        for dx in p.clerestory_mm {
            body.add(pane(
                [(xm + dx, z1 + 30), (xm + dx + 200, z1 + 30)],
                (h - 420, h - 160),
                (0, 1),
                s.glass,
            ));
        }
    }
    let holes: &[i32] = match cx.wear {
        0 => &[],
        1 => &[1, 4],
        _ => &[1, 2, 3, 4, 6],
    };
    let (roof, hole_scars) = flat_roof(
        cx,
        s,
        (x0 + 400, z0 + 400, x1 - 400, z1 - 400),
        h,
        (2, 4),
        holes,
    );
    if !cx.bare {
        body.add(roof);
        scars.extend(hole_scars);
    }
    let fit = !cx.bare && cx.wear < 2 && lod.0 < 2;
    let xm = (x0 + x1) / 2;
    if fit {
        // The turbine monitor along the roof with its glazing and two fans.
        body.add(block(
            [xm - 800, h, z0 + 700],
            [xm + 500, h + 750, z1 - 900],
            s.plate,
            900,
        ));
        body.add(block(
            [xm - 920, h + 750, z0 + 580],
            [xm + 620, h + 900, z1 - 780],
            s.dark,
            PLAIN,
        ));
        let mut z = z0 + 900;
        while z < z1 - 1300 {
            body.add(pane(
                [(xm + 510, z), (xm + 510, z + 420)],
                (h + 170, h + 600),
                (1, 0),
                s.glass,
            ));
            z += 620;
        }
        // The monitor's south end has two slits of its own.
        for x in p.monitor_slits_mm.map(|dx| xm + dx) {
            body.add(pane(
                [(x, z1 - 890), (x + 300, z1 - 890)],
                (h + 200, h + 600),
                (0, 1),
                s.glass,
            ));
        }
        for z in [z0 + 1000, z0 + 2700] {
            body.add(vent(cx, s, [x1 - 850, h, z], 700, 500));
        }
    }
    // The plate-clad boiler block with seams, louvres and the steel stack.
    let (bx0, bz0, bx1, bz1) = p.boiler_mm;
    let bh = if cx.wear >= 2 {
        p.boiler_h_mm - 900
    } else {
        p.boiler_h_mm
    };
    body.add(block([bx0, 0, bz0], [bx1, bh, bz1], s.plate, PLAIN));
    if lod.0 < 2 {
        let mut x = bx0;
        while x <= bx1 {
            body.add(block([x - 45, 0, bz1], [x + 45, bh, bz1 + 60], s.dark, 800));
            x += (bx1 - bx0) / 4;
        }
        for y in [bh / 3, bh * 2 / 3].into_iter().filter(|_| lod.0 == 0) {
            body.add(block(
                [bx0 - 50, y, bz0 - 50],
                [bx1 + 50, y + 70, bz1 + 50],
                s.dark,
                PLAIN,
            ));
        }
        body.add(block(
            [bx0 - 100, bh, bz0 - 100],
            [bx1 + 100, bh + 150, bz1 + 100],
            s.dark,
            PLAIN,
        ));
        for i in 0..if lod.0 == 0 { 4 } else { 0 } {
            let y = bh - 900 + i * 150;
            body.add(block(
                [bx0 + 500, y, bz1 + 60],
                [bx0 + 1500, y + 70, bz1 + 110],
                s.void,
                PLAIN,
            ));
        }
    }
    let (sx, sz, sr, sh) = p.stack_mm;
    let stack_h = if cx.bare {
        0
    } else if cx.wear >= 2 {
        sh / 3
    } else {
        sh
    };
    if stack_h > 0 && lod.0 >= 2 {
        body.add(tube(
            [sx, bh, sz],
            [sx, bh + stack_h, sz],
            sr,
            sr,
            4,
            s.dark,
            PLAIN,
        ));
        anchors.push(("fx_chimney_0".into(), [sx, bh + stack_h + 300, sz]));
    } else if stack_h > 0 {
        body.add(tube(
            [sx, bh, sz],
            [sx, bh + stack_h, sz],
            sr,
            sr * 8 / 10,
            10,
            s.dark,
            PLAIN,
        ));
        for k in [3, 6] {
            let y = bh + stack_h * k / 8;
            body.add(tube(
                [sx, y, sz],
                [sx, y + 100, sz],
                sr + 50,
                sr + 50,
                10,
                s.plate,
                PLAIN,
            ));
        }
        if cx.wear < 2 {
            body.add(tube(
                [sx, bh + stack_h - 500, sz],
                [sx, bh + stack_h - 340, sz],
                sr * 9 / 10,
                sr * 9 / 10,
                10,
                s.trim,
                PLAIN,
            ));
        }
        anchors.push(("fx_chimney_0".into(), [sx, bh + stack_h + 300, sz]));
    }
    // The cooling towers.
    let mut whole = [false; 2];
    for (i, &(x, z)) in p.towers_mm.iter().enumerate() {
        let (m, high) = tower(cx, s, i, (x, z));
        body.add(m);
        if cx.bare {
            continue;
        }
        whole[i] = high == p.tower_h_mm;
        if whole[i] {
            anchors.push((format!("fx_steam_{i}"), [x, high + 300, z]));
        } else {
            anchors.push((format!("fx_fire_tank_{i}"), [x, 300, z]));
            scars.push(([x, high * 3 / 4, z + p.tower_radius_mm.0 * 3 / 4], 900));
        }
    }
    let steel = cx.pal.mat("st_plate_dark");
    if !cx.bare && lod.0 < 2 {
        // Pipe runs: cooling water from the towers to the hall, steam from the boiler to the monitor.
        for (i, run) in [
            [
                [-1850, 900, -1950],
                [-1850, 900, -900],
                [-500, 900, -900],
                [-500, 900, 0],
            ],
            [
                [2700, 1500, -2300],
                [2700, 1500, -1900],
                [3350, 1500, -1900],
                [3350, 1500, 500],
            ],
            [
                [1000, bh, -1100],
                [1000, bh + 450, -1100],
                [1000, bh + 450, 600],
                [1000, h + 500, 600],
            ],
        ]
        .iter()
        .enumerate()
        {
            if cx.wear < 2 || i == 0 {
                body.add(pipe_run(
                    &cx.c.yard.pipe,
                    lod,
                    run,
                    if i == 2 { s.plate } else { steel },
                ));
            }
        }
        body.add(ladder(cx, s, bx1, -900, bh, 1));
    }
    // The transformer yard: blast walls, transformers, the portal and its wires.
    if !cx.bare {
        for &(x, z) in &p.transformers_mm {
            body.add(transformer(cx, s).moved([x, APRON, z]));
        }
    }
    for z in [-600, 1950, 4650] {
        body.add(block(
            [-3450, 0, z - 110],
            [-1650, 2000, z + 110],
            s.concrete,
            900,
        ));
        if lod.0 == 0 {
            body.add(block(
                [-3480, 2000, z - 140],
                [-1620, 2110, z + 140],
                s.concrete,
                760,
            ));
        }
    }
    let (px, pz0, pz1, ph) = p.portal_mm;
    let ph = if cx.wear >= 2 { ph / 2 } else { ph };
    for z in [pz0, (pz0 + pz1) / 2, pz1]
        .into_iter()
        .filter(|_| lod.0 < 2)
    {
        body.add(tube([px, 0, z], [px, ph, z], 90, 70, 4, s.dark, PLAIN));
        if lod.0 < 2 && cx.wear < 2 {
            body.add(tube(
                [px - 500, ph, z],
                [px + 100, ph, z],
                60,
                60,
                4,
                s.dark,
                PLAIN,
            ));
        }
    }
    if !cx.bare && cx.wear < 2 && lod.0 < 2 {
        body.add(tube([px, ph, pz0], [px, ph, pz1], 70, 70, 4, s.dark, PLAIN));
        for &(x, z) in &p.transformers_mm {
            for dx in [-400, 0, 400] {
                let top = p.transformer_mm.1 + 700;
                body.add(wire(
                    &cx.c.yard.wire,
                    lod,
                    [px - 450, ph, z + dx / 2],
                    [x + dx, top, z],
                    s.void,
                ));
            }
        }
    }
    // The yard's cabling: a conduit on the ground by the portal with a lead to each transformer, and jumpers
    // between the two.
    // Its radii and lead ends follow the portal and the transformers, so they stay in the recipe.
    if !cx.bare && lod.0 == 0 {
        let y = APRON + 70;
        body.add(tube(
            [px + 200, y, pz0],
            [px + 200, y, pz1],
            60,
            60,
            4,
            s.void,
            PLAIN,
        ));
        for &(x, z) in &p.transformers_mm {
            let edge = x + p.transformer_mm.0 / 2;
            for dz in [-200, 200] {
                body.add(tube(
                    [edge, y, z + dz],
                    [px + 200, y, z + dz],
                    40,
                    40,
                    3,
                    s.void,
                    PLAIN,
                ));
            }
        }
        if cx.wear < 2 {
            let top = p.transformer_mm.1 + 720;
            let [(ax, az), (bx, bz)] = p.transformers_mm;
            for dx in p.jumpers_mm {
                body.add(wire(
                    &cx.c.yard.wire,
                    lod,
                    [ax + dx, top, az],
                    [bx + dx, top, bz],
                    s.void,
                ));
            }
        }
    }
    // Yard dressing.
    if !cx.bare && lod.0 < 2 {
        body.add(crate_pile(cx.k, lod).moved([2300, APRON, 5100]));
        if lod.0 == 0 {
            body.add(barrel_pile(cx.k, lod).moved([-2900, APRON, -1400]));
            body.add(barrel_pile(cx.k, lod).moved([-1500, APRON, 5100]));
            // A cable drum and stacked plate.
            body.add(tube(
                [-300, APRON + 420, 5150],
                [300, APRON + 420, 5150],
                420,
                420,
                10,
                s.dark,
                900,
            ));
            for i in 0..4 {
                let y = APRON + i * 90;
                body.add(block(
                    [1300 + i * 40, y, 4950],
                    [2400 - i * 30, y + 70, 5400],
                    s.plate,
                    860 + i as u16 * 60,
                ));
            }
        }
    }
    if !cx.bare && cx.wear < 2 {
        anchors.push(("light_flood_0".into(), [px, ph + 250, pz1]));
        anchors.push(("light_flood_1".into(), [px, ph + 250, pz0]));
    }
    if !cx.bare {
        anchors.push(("light_door".into(), [xm, p.gate_mm.1 + 300, z1 + 400]));
    }
    // Team: worn stencil bands. First the upright ones (the build card looks at them; they add nothing to the
    // top-down share the roof bands are fitted to).
    let mut cands = Vec::new();
    if !cx.bare {
        let c = cx.c.veyran.chamfer_mm;
        let (y, o) = ((h - 900, h - 350), 30);
        for (a, b, out) in [
            ((x1 + o, z0 + c), (x1 + o, z1 - c), (1, 0)),
            ((x0 - o, z0 + c), (x0 - o, z1 - c), (-1, 0)),
        ] {
            cands.push(wall_band(a, b, y, out, team));
        }
        for (i, &at) in p.towers_mm.iter().enumerate() {
            if whole[i] {
                cands.push(tower_band(cx, at, team));
            }
        }
        cands.push(stencil(lod.0, x0 + 500, z0 + 700, 1100, 3600, h + 45, team));
        cands.push(stencil(
            lod.0,
            x1 - 1500,
            z0 + 700,
            1100,
            3600,
            h + 45,
            team,
        ));
        cands.push(stencil(
            lod.0,
            xm - 700,
            z0 + 900,
            1100,
            3000,
            h + 905,
            team,
        ));
        cands.push(stencil(
            lod.0,
            bx0 + 1700,
            bz0 + 200,
            1100,
            1100,
            bh + 165,
            team,
        ));
    }
    cands.push(stencil(lod.0, 1500, z1 + 120, 1900, 650, APRON + 20, team));
    cands.push(stencil(lod.0, -700, z1 + 120, 1100, 650, APRON + 20, team));
    cands.push(stencil(lod.0, -3300, -1900, 1100, 1100, APRON + 20, team));
    cands.push(stencil(lod.0, -3300, 700, 1100, 1100, APRON + 20, team));
    cands.push(stencil(lod.0, -3300, 3300, 1100, 1100, APRON + 20, team));
    if !cx.bare {
        for &z in &[-600, 1950, 4650] {
            // The band's slant reaches 1.6 x its depth: 130 stays on the 220 cap.
            // Far off the wall has no cap: the band lies on the wall's own top.
            let top = if lod.0 == 0 { 2115 } else { 2005 };
            cands.push(stencil(lod.0, -3300, z - 110, 1500, 130, top, team));
        }
        cands.push(stencil(
            lod.0,
            bx0 + 300,
            bz0 + 300,
            1100,
            900,
            bh + 165,
            team,
        ));
    }
    cands.push(stencil(lod.0, -300, -5450, 700, 700, APRON + 20, team));
    // Last: the slit windows go between the buttresses and clear of everything built above.
    add_slits(&mut body, cx, s, p.hall_mm, h);
    Built {
        fixtures: Vec::new(),
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![
            [xm, 0, (z0 + z1) / 2],
            [(bx0 + bx1) / 2, 0, (bz0 + bz1) / 2],
        ],
        roof_level: Some(h),
        volumes: vec![([x0, 0, z0], [x1, h, z1]), ([bx0, 0, bz0], [bx1, h, bz1])],
        ground: APRON,
        standing: Mesh::new(),
        rubble: vec![s.concrete, s.plate, s.concrete, s.dark],
        frames: Vec::new(),
        mount: None,
    }
}
