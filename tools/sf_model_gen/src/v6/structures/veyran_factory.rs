//! The Veyran vehicle factory (WP11.14v4, `docs/rules/structures_v6.md`): one long concrete assembly hall with a closed
//! mansard roof of plates, four heavy leaning concrete frames over it, a tall gate on +x, a second wide
//! open door in the south wall (the game camera looks from the south), a low parts annex with two
//! goose-neck exhausts behind it and a crane yard in front. Sizes and places are `veyran_factory` of
//! `assets/design/structures_v6.ron`; the shared pieces are [`super::veyran`].
//!
//! The game: kind 4, footprint 3 x 4, vehicles leave by the exit cell on `+x` at model z `+2000`, so the gate and the
//! lane to the `+x` edge are on that row and hold nothing solid. Anchors: `fx_chimney_0` and `_1` over the exhausts,
//! `fx_steam_0` over the ventilator of the hall roof, `light_door` over the south door, `light_flood_0` and `_1` on their
//! lamp posts. Wear: 1 opens one plate of the roof top and one of the slope, breaks windows; 2 opens the roof wide,
//! drops the crane girder, breaks an exhaust and takes one lamp. Bare: walls and frames, no roof.

use crate::kit::{Mat, Mesh, P, PLAIN, Tone};
use crate::v6::kit::props::{barrel_pile, crate_pile};
use crate::v6::props::geo::{block, tri, tube};

use super::veyran::Skin;
use super::veyran::{flat_roof, lattice_gantry, stencil, vent};
use super::yard::{dirt, flat, stain};
use super::{Built, Ctx, Faction, Structure};

/// The Veyran vehicle factory on the factory's record.
pub const VEYRAN_FACTORY: Structure = Structure {
    faction: Faction::Veyran,
    record: "vehicle_factory",
    build,
};

/// The apron's top.
const APRON: i32 = 100;

/// Window glass: its own material, lit in the dusk presets.
const GLASS: &str = "arch_glass";

/// A flat quad in the plane x = `x` facing `out` (+1 or -1), corners as (z, y).
fn face_x(x: i32, q: [(i32, i32); 4], out: i64, mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    m.face(&q.map(|(z, y)| [x, y, z]), mat, [out, 0, 0]);
    m
}

/// A flat quad in the plane z = `z` facing +z or -z.
fn face_z(z: i32, (x0, x1): (i32, i32), (y0, y1): (i32, i32), out: i64, mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    m.face(
        &[[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]],
        mat,
        [0, 0, out],
    );
    m
}

/// A flat quad facing up.
fn face_up((x0, x1): (i32, i32), (z0, z1): (i32, i32), y: i32, mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    m.face(
        &[[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]],
        mat,
        [0, 1, 0],
    );
    m
}

/// A convex polygon of the z-y plane pushed from `x0` to `x1`.
fn beam_x((x0, x1): (i32, i32), pts: &[(i32, i32)], mat: Mat, tone: Tone) -> Mesh {
    let n = pts.len();
    let cz = pts.iter().map(|p| i64::from(p.0)).sum::<i64>() / n as i64;
    let cy = pts.iter().map(|p| i64::from(p.1)).sum::<i64>() / n as i64;
    let at = |i: usize, x: i32| [x, pts[i].1, pts[i].0];
    let mut m = Mesh::new();
    for i in 0..n {
        let j = (i + 1) % n;
        let (dz, dy) = (
            i64::from(pts[j].0 - pts[i].0),
            i64::from(pts[j].1 - pts[i].1),
        );
        let mid = (
            i64::from(pts[i].0 + pts[j].0) / 2 - cz,
            i64::from(pts[i].1 + pts[j].1) / 2 - cy,
        );
        let s = if dy * mid.0 - dz * mid.1 >= 0 { 1 } else { -1 };
        let out = [0, -s * dz, s * dy];
        let (a, b, c, d) = (at(i, x0), at(j, x0), at(j, x1), at(i, x1));
        tri(&mut m, a, b, c, mat, tone, out);
        tri(&mut m, a, c, d, mat, tone, out);
    }
    for (x, out) in [(x0, -1), (x1, 1)] {
        for i in 1..n - 1 {
            tri(
                &mut m,
                at(0, x),
                at(i, x),
                at(i + 1, x),
                mat,
                tone,
                [out, 0, 0],
            );
        }
    }
    m
}

/// A lamp on a post with an arm toward `(dx, dz)` and a housing with a pale lens. Returns it and the lamp's place.
fn lamp_post(cx: &Ctx, s: Skin, (x, z): (i32, i32), (dx, dz): (i32, i32), h: i32) -> (Mesh, P) {
    let mut m = Mesh::new();
    let (hx, hz) = (x + dx, z + dz);
    if cx.lod.0 < 2 {
        m.add(tube([x, APRON, z], [x, h, z], 80, 60, 4, s.dark, PLAIN));
        m.add(tube([x, h, z], [hx, h, hz], 45, 45, 4, s.dark, PLAIN));
        m.add(block(
            [hx - 200, h - 160, hz - 200],
            [hx + 200, h + 60, hz + 200],
            s.dark,
            PLAIN,
        ));
        m.add(block(
            [hx - 130, h - 200, hz - 130],
            [hx + 130, h - 160, hz + 130],
            cx.k.mat("arch_lamp"),
            PLAIN,
        ));
    }
    (m, [hx, h - 220, hz])
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let s = Skin::new(cx, cx.pal);
    let (lod, p) = (cx.lod.0, &cx.c.veyran_factory);
    let team = cx.pal.team();
    let glass = cx.k.mat(GLASS);
    let ((ax0, ax1), (az0, az1)) = p.apron_mm;
    let (x0, z0, x1, z1) = p.hall_mm;
    let (yw, yt, inset) = p.roof_mm;
    let t = p.wall_mm;
    let (gz0, gz1, gh) = p.gate_mm;
    let zc = (gz0 + gz1) / 2;
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    let mut body = block([ax0, 0, az0], [ax1, APRON, az1], s.concrete, 760);
    // ---- The apron: joints, the worn lane out of the gate, oil, earth at the edges.
    if lod < 2 {
        let earth = cx.pal.mat("st_earth");
        if lod == 0 {
            for (a, b, o, seed) in [
                ((ax0, az1), (ax1, az1), (0, 1), 11),
                ((ax0, az0), (ax0, az1), (-1, 0), 17),
                ((ax0, az0), (ax1, az0), (0, -1), 23),
            ] {
                body.add(dirt(a, b, o, (350, 260), APRON, earth, seed));
            }
            let mut z = az0 + 2400;
            while z < az1 {
                body.add(flat((ax0, z, ax1, z + 45), APRON + 6, s.concrete, 560));
                z += 2400;
            }
        }
        for z in [zc - 800, zc + 800] {
            body.add(flat((x1, z - 220, ax1, z + 220), APRON + 9, earth, 640));
        }
        for i in 0..if lod == 0 { 6u32 } else { 2 } {
            let r = |k: u32| crate::stages::hash(i * 37 + k);
            let x = ax0 + 900 + (r(1) % (ax1 - ax0 - 1800) as u32) as i32;
            let z = z1 + 900 + (r(2) % (az1 - z1 - 1500) as u32) as i32;
            body.add(stain(
                x,
                z,
                220 + (r(3) % 420) as i32,
                APRON + 12 + i as i32 % 3,
                (earth, 620),
                i,
            ));
        }
    }
    // ---- The hall's walls: thick, so their inner faces look into the hall.
    body.add(block([x0, 0, z0], [x1, yw, z0 + t], s.concrete, PLAIN));
    // The south wall, open in its middle bay: the big vehicle door the game camera sees.
    let (dx0, dx1, dh) = p.door_south_mm;
    body.add(block([x0, 0, z1 - t], [dx0, yw, z1], s.concrete, PLAIN));
    body.add(block([dx1, 0, z1 - t], [x1, yw, z1], s.concrete, PLAIN));
    body.add(block([dx0, dh, z1 - t], [dx1, yw, z1], s.concrete, 880));
    // The dark backs stand only while the hall does.
    let shut = !cx.bare && cx.wear < 2;
    if shut {
        body.add(face_z(
            z1 - p.gate_deep_mm,
            (dx0, dx1),
            (APRON, dh),
            1,
            s.void,
        ));
    }
    if lod < 2 {
        for (a, b) in [(dx0 - 180, dx0), (dx1, dx1 + 180)] {
            body.add(block([a, 0, z1], [b, dh, z1 + 140], s.dark, PLAIN));
        }
        body.add(block(
            [dx0 - 180, dh, z1],
            [dx1 + 180, dh + 220, z1 + 200],
            s.dark,
            PLAIN,
        ));
    }
    if !cx.bare {
        // The curtain rolled up under the lintel.
        body.add(face_z(
            z1 - 100,
            (dx0, dx1),
            (dh - p.door_mm, dh),
            1,
            s.plate,
        ));
    }
    body.add(block(
        [x0, 0, z0 + t],
        [x0 + t, yw, z1 - t],
        s.concrete,
        PLAIN,
    ));
    // The gate end: wall beside and over the opening.
    body.add(block([x1 - t, 0, z0 + t], [x1, yw, gz0], s.concrete, PLAIN));
    body.add(block([x1 - t, 0, gz1], [x1, yw, z1 - t], s.concrete, PLAIN));
    body.add(block([x1 - t, gh, gz0], [x1, yw, gz1], s.concrete, 880));
    // The gable ends under the mansard (only once the roof is on).
    let gable = [(z0, yw), (z1, yw), (z1 - inset, yt), (z0 + inset, yt)];
    if !cx.bare {
        for x in [(x0, x0 + t), (x1 - t, x1)] {
            body.add(beam_x(x, &gable, s.concrete, 900));
        }
    }
    // The dark inside behind the gate and its floor.
    body.add(face_up((x0 + t, x1), (z0 + t, z1 - t), APRON + 20, s.void));
    if shut {
        body.add(face_x(
            x1 - p.gate_deep_mm,
            [(gz0, APRON), (gz1, APRON), (gz1, gh), (gz0, gh)],
            1,
            s.void,
        ));
    }
    // The roller door rolled most of the way up, its box and jambs.
    if !cx.bare {
        let low = if cx.wear >= 2 {
            gh * 4 / 10
        } else {
            gh - p.door_mm
        };
        body.add(face_x(
            x1 - 150,
            [(gz0, low), (gz1, low), (gz1, gh), (gz0, gh)],
            1,
            s.plate,
        ));
        if lod == 0 {
            let mut y = low + 120;
            while y < gh - 60 {
                body.add(face_x(
                    x1 - 135,
                    [(gz0, y), (gz1, y), (gz1, y + 50), (gz0, y + 50)],
                    1,
                    s.dark,
                ));
                y += 220;
            }
        }
    }
    if lod < 2 {
        for (a, b) in [(gz0 - 180, gz0), (gz1, gz1 + 180)] {
            body.add(block([x1, 0, a], [x1 + 140, gh, b], s.dark, PLAIN));
        }
        body.add(block(
            [x1, gh, gz0 - 180],
            [x1 + 200, gh + 260, gz1 + 180],
            s.dark,
            PLAIN,
        ));
    }
    // The canopy over the gate: cantilevered, nothing stands on the lane under it.
    if !cx.bare {
        body.add(block(
            [x1, gh + 300, gz0 - 250],
            [x1 + p.canopy_mm, gh + 450, gz1 + 250],
            s.plate,
            900,
        ));
    }
    // ---- The mansard: the sloped plates bay by bay, the closed flat top.
    let ribs = &p.ribs_mm;
    let slope_holes: &[usize] = match cx.wear {
        0 => &[],
        1 => &[1],
        _ => &[0, 1],
    };
    if !cx.bare {
        for bay in 0..ribs.len() - 1 {
            let (a, b) = (ribs[bay] + p.rib_mm, ribs[bay + 1]);
            for (z, dz) in [(z1, -inset), (z0, inset)] {
                if dz < 0 && slope_holes.contains(&bay) {
                    scars.push(([(a + b) / 2, (yw + yt) / 2, z + dz / 2], 700));
                    continue;
                }
                let q = [[a, yw, z], [b, yw, z], [b, yt, z + dz], [a, yt, z + dz]];
                let out = [
                    0,
                    i64::from(inset),
                    i64::from(-dz.signum()) * i64::from(yt - yw),
                ];
                body.face(&q, s.plate, out);
                if lod < 2 {
                    let inner = q.map(|[x, y, z]| [x, y - 60, z]);
                    body.face(&inner, s.dark, out.map(|v| -v));
                }
                if lod == 0 {
                    let mut x = a + 700;
                    while x < b - 200 {
                        let lift = 15;
                        body.face(
                            &[
                                [x, yw + lift, z],
                                [x + 60, yw + lift, z],
                                [x + 60, yt + lift, z + dz],
                                [x, yt + lift, z + dz],
                            ],
                            s.dark,
                            out,
                        );
                        x += 800;
                    }
                }
            }
        }
    }
    let mut sharp_c = cx.c.clone();
    sharp_c.veyran.chamfer_mm = p.chamfer_mm;
    let sharp = &Ctx {
        k: cx.k,
        c: &sharp_c,
        pal: cx.pal,
        lod: cx.lod,
        wear: cx.wear,
        bare: cx.bare,
    };
    let holes: &[i32] = match cx.wear {
        0 => &[],
        1 => &[1],
        _ => &[0, 1, 3],
    };
    if !cx.bare {
        let rect = (x0, z0 + inset, x1, z1 - inset);
        let (roof, sc) = flat_roof(sharp, s, rect, yt, (3, 2), holes);
        body.add(roof);
        scars.extend(sc);
    }
    // ---- The four leaning concrete frames over walls and roof.
    let (foot, shoulder) = p.lean_mm;
    let up = yt + p.proud_mm;
    for (i, &x) in ribs.iter().enumerate() {
        let xs = (x, x + p.rib_mm);
        // Far off the two end frames alone.
        if lod >= 2 && i != 0 && i != ribs.len() - 1 {
            continue;
        }
        for (z, o) in [(z1, 1), (z0, -1)] {
            body.add(beam_x(
                xs,
                &[
                    (z - o * 100, 0),
                    (z + o * foot, 0),
                    (z + o * shoulder, yw),
                    (z - o * 100, yw),
                ],
                s.concrete,
                960,
            ));
            body.add(beam_x(
                xs,
                &[
                    (z - o * 100, yw),
                    (z + o * shoulder, yw),
                    (z - o * (inset - 250), up),
                    (z - o * (inset + 150), up),
                ],
                s.concrete,
                940,
            ));
        }
        if !cx.bare && !(cx.wear >= 2 && i == 1) {
            body.add(block(
                [xs.0, yt, z0 + inset - 150],
                [xs.1, up, z1 - inset + 150],
                s.concrete,
                920,
            ));
        }
    }
    // ---- Windows: a clerestory on the south wall and over the gate, skylights on the roof.
    if !cx.bare && lod < 2 {
        let tall = |k: u32| {
            let broken = cx.wear > 0 && crate::stages::hash(k * 13) % 3 < u32::from(cx.wear);
            if broken { 280 } else { 520 }
        };
        let (wy, pitch) = p.window_mm;
        let mut k = 0;
        for bay in 0..ribs.len() - 1 {
            let mut x = ribs[bay] + p.rib_mm + 300;
            while x + 600 < ribs[bay + 1] - 100 {
                k += 1;
                // Not over the door or a band beside it.
                let free = |a: i32, b: i32| x + 700 < a || x > b + 100;
                if free(dx0 - 180, dx1 + 180)
                    && p.door_bands_mm
                        .iter()
                        .all(|&a| free(a, a + p.door_band_w_mm))
                {
                    body.add(face_z(z1 + 25, (x, x + 600), (wy, wy + tall(k)), 1, glass));
                }
                x += pitch;
            }
        }
        for z in [gz0 + 150, zc - 450, zc + 550] {
            k += 1;
            // The heavy break runs through the last window and would leave slivers of it: it is left out.
            if cx.wear >= 2 && z == zc + 550 {
                continue;
            }
            let y = gh + 380;
            body.add(face_x(
                x1 + 25,
                [
                    (z, y),
                    (z + 750, y),
                    (z + 750, y + tall(k)),
                    (z, y + tall(k)),
                ],
                1,
                glass,
            ));
        }
    }
    // ---- Roof fittings: two hooded intake boxes at the back, skylights, the ventilator, a duct.
    if !cx.bare {
        let (za, zb) = (z0 + inset + 300, z0 + inset + 1600);
        for (i, &x) in p.hoods_mm.iter().enumerate() {
            if cx.wear >= 2 && i == 0 {
                continue;
            }
            body.add(beam_x(
                (x, x + 1300),
                &[(za, yt), (zb, yt), (zb, yt + 1000), (za, yt + 600)],
                s.plate,
                900,
            ));
            if lod < 2 {
                body.add(face_z(
                    zb + 15,
                    (x + 150, x + 1150),
                    (yt + 250, yt + 800),
                    1,
                    s.void,
                ));
            }
        }
        if cx.wear < 2 && lod < 2 {
            let (sa, sb) = (z1 - inset - 1500, z1 - inset - 600);
            for &x in &p.skylights_mm {
                body.add(block(
                    [x - 80, yt, sa - 80],
                    [x + 1380, yt + 180, sb + 80],
                    s.dark,
                    PLAIN,
                ));
                body.add(face_up((x, x + 1300), (sa, sb), yt + 190, glass));
            }
        }
        if cx.wear < 2 {
            let (vx, vz) = p.vent_mm;
            if lod < 2 {
                body.add(tube(
                    [vx, yt, vz],
                    [vx, yt + 450, vz],
                    240,
                    240,
                    8,
                    s.dark,
                    PLAIN,
                ));
                body.add(tube(
                    [vx, yt + 450, vz],
                    [vx, yt + 800, vz],
                    420,
                    200,
                    8,
                    s.plate,
                    PLAIN,
                ));
            }
            anchors.push(("fx_steam_0".into(), [vx, yt + 1100, vz]));
        }
    }
    // ---- The parts annex behind the hall with its two goose-neck exhausts.
    let (bx0, bz0, bx1, bz1) = p.annex_mm;
    let bh = p.annex_h_mm;
    for (a, b) in [
        ((bx0, bz0), (bx1, bz0 + t)),
        ((bx0, bz0 + t), (bx0 + t, bz1)),
        ((bx1 - t, bz0 + t), (bx1, bz1)),
    ] {
        body.add(block([a.0, 0, a.1], [b.0, bh, b.1], s.concrete, 900));
    }
    if !cx.bare {
        let ah: &[i32] = match cx.wear {
            0 => &[],
            1 => &[2],
            _ => &[0, 2],
        };
        let (roof, sc) = flat_roof(sharp, s, (bx0, bz0, bx1, bz1), bh + 130, (3, 1), ah);
        body.add(roof);
        scars.extend(sc);
        if lod < 2 {
            body.add(face_x(
                bx1 + 20,
                [
                    (bz0 + 700, 1300),
                    (bz0 + 1600, 1300),
                    (bz0 + 1600, 2100),
                    (bz0 + 700, 2100),
                ],
                1,
                glass,
            ));
        }
        let (pr, ph) = p.exhaust_mm;
        for (i, &(x, z)) in p.exhausts_mm.iter().enumerate() {
            let broken = cx.wear >= 2 && i == 1;
            let top = bh + if broken { ph / 3 } else { ph };
            let n = if lod == 0 { 8 } else { 4 };
            body.add(tube([x, bh, z], [x, top, z], pr, pr, n, s.plate, PLAIN));
            if !broken && lod < 2 {
                body.add(tube(
                    [x, top, z],
                    [x, top + 250, z + 450],
                    pr,
                    pr,
                    n,
                    s.dark,
                    PLAIN,
                ));
            }
            anchors.push((format!("fx_chimney_{i}"), [x, top + 550, z + 450]));
        }
    }
    // ---- The crane yard in front: the gantry, an engine on its hook, chassis, wheels, fence.
    let (cx0, cx1) = p.gantry_x_mm;
    let (cz, ch, trolley) = p.gantry_mm;
    if !cx.bare {
        if lod < 2 {
            body.add(lattice_gantry(
                cx,
                s,
                (cx0, cx1),
                cz,
                ch,
                trolley,
                cx.wear >= 2,
            ));
            // The engine on the hook (on the ground once the girder is down).
            let ey = if cx.wear >= 2 { APRON } else { ch - 1900 - 650 };
            body.add(block(
                [trolley - 500, ey, cz - 350],
                [trolley + 500, ey + 650, cz + 350],
                s.dark,
                820,
            ));
            if lod == 0 {
                for k in 0..3 {
                    let x = trolley - 380 + 300 * k;
                    body.add(block(
                        [x, ey + 650, cz - 250],
                        [x + 170, ey + 820, cz + 250],
                        s.plate,
                        PLAIN,
                    ));
                }
                // A chassis frame.
                let (fx, fz) = p.chassis_mm;
                for dz in [0, 800] {
                    body.add(block(
                        [fx, APRON, fz + dz],
                        [fx + 2400, APRON + 260, fz + dz + 160],
                        s.dark,
                        PLAIN,
                    ));
                }
                for k in 0..4 {
                    let x = fx + 150 + 680 * k;
                    body.add(block(
                        [x, APRON + 80, fz],
                        [x + 120, APRON + 220, fz + 900],
                        s.plate,
                        800,
                    ));
                }
                for &(x, z, n) in &p.wheels_mm {
                    for k in 0..n {
                        let y = APRON + 280 * k;
                        body.add(tube([x, y, z], [x, y + 260, z], 420, 420, 8, s.void, PLAIN));
                        body.add(tube(
                            [x, y + 260, z],
                            [x, y + 275, z],
                            160,
                            160,
                            6,
                            s.dark,
                            PLAIN,
                        ));
                    }
                }
                let [a, b] = p.clutter_mm;
                body.add(crate_pile(cx.k, cx.lod).moved([a.0, APRON, a.1]));
                body.add(barrel_pile(cx.k, cx.lod).moved([b.0, APRON, b.1]));
            }
            // The yard fence along the south edge.
            let (fa, fb, fz) = p.fence_mm;
            body.add(block(
                [fa, APRON, fz],
                [fb, APRON + 650, fz + 90],
                s.plate,
                780,
            ));
            if lod == 0 {
                let mut x = fa;
                while x <= fb {
                    body.add(block(
                        [x, APRON, fz - 30],
                        [x + 100, APRON + 760, fz + 120],
                        s.dark,
                        PLAIN,
                    ));
                    x += 1100;
                }
                // A vent box and pipes on the annex's side.
                body.add(vent(cx, s, [bx1 + 500, APRON, bz0 + 900], 700, 650));
            }
        }
        // ---- Lamps.
        let lamps = if cx.wear >= 2 { 1 } else { p.lamps_mm.len() };
        for (i, &(x, z, dx, dz)) in p.lamps_mm.iter().enumerate().take(lamps) {
            let (m, at) = lamp_post(cx, s, (x, z), (dx, dz), p.lamp_h_mm);
            body.add(m);
            anchors.push((format!("light_flood_{i}"), at));
        }
        // The lamp of the exit gate on +x, and the two lamps on the lintel of the south door.
        let y = gh + 40;
        if lod < 2 {
            body.add(block(
                [x1 + 200, y, zc - 300],
                [x1 + 420, y + 180, zc + 300],
                s.dark,
                PLAIN,
            ));
            body.add(face_x(
                x1 + 430,
                [
                    (zc - 220, y + 30),
                    (zc + 220, y + 30),
                    (zc + 220, y + 130),
                    (zc - 220, y + 130),
                ],
                1,
                cx.k.mat("arch_lamp"),
            ));
            for x in [dx0 + 350, dx1 - 350] {
                body.add(block(
                    [x - 250, dh + 220, z1],
                    [x + 250, dh + 420, z1 + 320],
                    s.dark,
                    PLAIN,
                ));
                body.add(face_z(
                    z1 + 330,
                    (x - 190, x + 190),
                    (dh + 240, dh + 360),
                    1,
                    cx.k.mat("arch_lamp"),
                ));
            }
        }
        anchors.push(("light_door".into(), [(dx0 + dx1) / 2, dh, z1 + 450]));
    }
    // ---- Team: a few large bands. The slashes on the gate frame, a band along the south wall, two strips on the
    // roof top, one on the annex.
    let mut cands = Vec::new();
    if !cx.bare {
        let last = ribs[ribs.len() - 1] + p.rib_mm + 30;
        for (z, o) in [(z1, 1), (z0, -1)] {
            let out = |y: i32| z + o * (foot - (foot - shoulder) * y / yw);
            let (ya, yb) = p.slash_mm;
            cands.push(face_x(
                last,
                [
                    (z - o * 80, ya + 350),
                    (out(ya), ya),
                    (out(yb), yb),
                    (z - o * 80, yb + 350),
                ],
                1,
                team,
            ));
        }
        for &x in &p.door_bands_mm {
            let (ya, yb) = p.door_band_y_mm;
            cands.push(face_z(
                z1 + 40,
                (x, x + p.door_band_w_mm),
                (ya, yb),
                1,
                team,
            ));
        }
        let w = p.strip_mm;
        for (z, zz) in [
            (z1 - inset - w - 60, z1 - inset - 60),
            (z0 + inset + 60, z0 + inset + 60 + w),
        ] {
            cands.push(face_up(
                (ribs[1] + p.rib_mm + 100, x1 - 600),
                (z, zz),
                yt + 25,
                team,
            ));
        }
        // Broad bands low on the south slope of the roof (seen from the south and above).
        let (by0, by1) = p.band_mm;
        let at = |y: i32| z1 - inset * (y - yw) / (yt - yw) + 40;
        for bay in (0..ribs.len() - 1).rev() {
            let (a, b) = (ribs[bay] + p.rib_mm + 200, ribs[bay + 1] - 200);
            let mut m = Mesh::new();
            m.face(
                &[
                    [a, by0, at(by0)],
                    [b, by0, at(by0)],
                    [b, by1, at(by1)],
                    [a, by1, at(by1)],
                ],
                team,
                [0, i64::from(inset), i64::from(yt - yw)],
            );
            cands.push(m);
        }
        // The canopy's marks.
        for (za, zb) in [(gz0, gz0 + w), (gz1 - w, gz1)] {
            let x = (x1 + 150, x1 + p.canopy_mm - 150);
            cands.push(face_up(x, (za, zb), gh + 470, team));
        }
        cands.push(face_up(
            (bx0 + 300, bx1 - 300),
            (bz0 + 100, bz0 + 100 + w),
            bh + 150,
            team,
        ));
    }
    if cx.bare || cx.wear >= 2 {
        for &(x, z) in &p.marks_mm {
            cands.push(stencil(lod, x, z, 1100, 900, APRON + 20, team));
        }
    }
    Built {
        fixtures: Vec::new(),
        body,
        team: cands,
        anchors,
        scars,
        // The annex first, then the back of the hall: the gate stays.
        hearts: vec![
            [(bx0 + bx1) / 2, 0, (bz0 + bz1) / 2],
            [x0 + 1500, 0, (z0 + z1) / 2],
            [x1 - 1500, 0, (z0 + z1) / 2],
        ],
        roof_level: Some(yt),
        volumes: vec![([bx0, 0, bz0], [bx1, bh, bz1]), ([x0, 0, z0], [x1, yt, z1])],
        ground: APRON,
        standing: Mesh::new(),
        rubble: vec![s.concrete, s.plate, s.concrete, s.dark],
        frames: Vec::new(),
        mount: None,
    }
}
