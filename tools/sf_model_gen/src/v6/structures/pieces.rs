//! The faction pieces of the Meridian construction center (WP11.12l-2): a timber gantry crane on sleepers, a lattice radio
//! mast with whip antennas, a satellite dish on an arm, a fuel tank on cradles and a generator set. Same rules as the kit's
//! pieces ([`crate::v6::kit::architecture`]): a function of the config and a [`Lod`], a mesh in its own frame (y up,
//! standing on y = 0, centred on x = z = 0), a coarser form at every level, kit materials only. Every number is the
//! `pieces` section of `assets/design/structures_v6.ron`. 11.12l-3 and 11.12l-4 reuse them (silo and conveyor follow with
//! the refinery).

use crate::kit::{Lod, Mat, Mesh, P, PLAIN};
use crate::v6::kit::arch_config::ArchConfig;
use crate::v6::props::geo::{block, tri, tube, turned};

use super::config::{Dish, Gantry, Machine, Mast, Tank};

fn bx(k: &ArchConfig, name: &str, lo: P, hi: P) -> Mesh {
    block(lo, hi, k.mat(name), PLAIN)
}

/// Whether the crane stands or has come down (a heavily damaged structure).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crane {
    Whole,
    /// The -z leg gone, the girder leaning from the +z leg's top onto the ground, the hook on the ground.
    Fallen,
}

/// One A-frame leg at `z`: two posts, `rungs` rungs and a diagonal between every two rungs (level 0); level 1 two posts
/// and one rung; level 2 two block posts.
fn leg(k: &ArchConfig, g: &Gantry, lod: Lod, z: i32, h: i32) -> Mesh {
    let mut m = Mesh::new();
    let timber = k.mat("arch_timber");
    let (b, t) = (g.base_mm / 2, g.top_mm / 2);
    let at = |y: i32| b + (t - b) * y / g.height_mm;
    let r = g.post_mm / 2;
    for s in [-1, 1] {
        if lod.0 >= 2 {
            let mid = s * (b + t) / 2;
            m.add(block(
                [mid - r, 0, z - r],
                [mid + r, h, z + r],
                timber,
                PLAIN,
            ));
            continue;
        }
        m.add(tube(
            [s * b, 0, z],
            [s * t, h, z],
            r,
            r * 8 / 10,
            4,
            timber,
            PLAIN,
        ));
    }
    if lod.0 >= 2 {
        return m;
    }
    let n = if lod.0 == 0 { g.rungs } else { 1 };
    let ys: Vec<i32> = (1..=n).map(|i| h * i / (n + 1)).collect();
    for &y in &ys {
        let w = at(y);
        m.add(block(
            [-w, y - g.rung_mm / 2, z - g.rung_mm / 2],
            [w, y + g.rung_mm / 2, z + g.rung_mm / 2],
            timber,
            PLAIN,
        ));
    }
    if lod.0 == 0 {
        let mut y0 = 0;
        for (i, &y1) in ys.iter().chain([&h]).enumerate() {
            let (w0, w1) = (at(y0), at(y1));
            let sgn = if i % 2 == 0 { 1 } else { -1 };
            m.add(tube(
                [-sgn * w0, y0, z],
                [sgn * w1, y1, z],
                g.rung_mm / 2,
                g.rung_mm / 2,
                4,
                timber,
                PLAIN,
            ));
            y0 = y1;
        }
    }
    m
}

/// A gantry crane along z: A-frame legs at `z = -span/2` and `z = +span/2` standing on sleepers, a box girder on top of
/// the legs with top and bottom chords and a web of bars on both sides, a trolley at `trolley_z` with a winch drum, a
/// cable and a hook. Whole or [`Crane::Fallen`].
pub fn gantry(k: &ArchConfig, g: &Gantry, lod: Lod, trolley_z: i32, state: Crane) -> Mesh {
    let mut m = Mesh::new();
    let (steel, timber, old) = (
        k.mat("arch_steel"),
        k.mat("arch_timber"),
        k.mat("arch_planks_old"),
    );
    let (h, sp) = (g.height_mm, g.span_mm / 2);
    let (gx, gy) = (g.girder_mm.0 / 2, g.girder_mm.1);
    let foot = |z: i32| {
        let mut f = Mesh::new();
        f.add(bx(
            k,
            "arch_stone",
            [-g.foot_mm.0 / 2, 0, z - g.foot_mm.2 / 2],
            [g.foot_mm.0 / 2, g.foot_mm.1, z + g.foot_mm.2 / 2],
        ));
        f
    };
    m.add(foot(sp));
    m.add(leg(k, g, lod, sp, h));
    if state == Crane::Whole {
        m.add(foot(-sp));
        m.add(leg(k, g, lod, -sp, h));
        // The girder: a box of old planks with chords, a web of bars on both faces.
        let z0 = -sp - 400;
        let z1 = sp + 400;
        m.add(block([-gx, h, z0], [gx, h + gy - 160, z1], old, PLAIN));
        if lod.0 == 1 {
            for y in [h + gy - 160, h - 40] {
                m.add(bx(
                    k,
                    "arch_timber",
                    [-gx - 40, y, z0],
                    [gx + 40, y + 200, z1],
                ));
            }
        }
        if lod.0 == 0 {
            let bays = 6;
            for s in [-1, 1] {
                for i in 0..bays {
                    let (za, zb) = (z0 + (z1 - z0) * i / bays, z0 + (z1 - z0) * (i + 1) / bays);
                    let (ya, yb) = if i % 2 == 0 {
                        (h + 160, h + gy - 160)
                    } else {
                        (h + gy - 160, h + 160)
                    };
                    m.add(tube(
                        [s * (gx + 50), ya, za],
                        [s * (gx + 50), yb, zb],
                        45,
                        45,
                        4,
                        timber,
                        PLAIN,
                    ));
                }
            }
        }
        // The trolley on top with a winch drum, a cable to the hook.
        let (tx, ty, tz) = (g.trolley_mm.0 / 2, g.trolley_mm.1, g.trolley_mm.2 / 2);
        let top = h + gy;
        m.add(block(
            [-tx, top, trolley_z - tz],
            [tx, top + ty, trolley_z + tz],
            steel,
            PLAIN,
        ));
        if lod.0 <= 1 {
            m.add(tube(
                [-tx - 200, top + ty / 2, trolley_z],
                [tx + 200, top + ty / 2, trolley_z],
                g.trolley_mm.1 * 4 / 10,
                g.trolley_mm.1 * 4 / 10,
                if lod.0 == 0 { 8 } else { 4 },
                steel,
                PLAIN,
            ));
        }
        let hook_y = h - g.drop_mm;
        if lod.0 >= 2 {
            return m;
        }
        m.add(tube(
            [0, h + 80, trolley_z],
            [0, hook_y + 420, trolley_z],
            g.cable_mm,
            g.cable_mm,
            3,
            k.mat("arch_wire"),
            PLAIN,
        ));
        m.add(block(
            [-170, hook_y, trolley_z - 120],
            [170, hook_y + 420, trolley_z + 120],
            steel,
            PLAIN,
        ));
    } else {
        // Fallen: the girder leans from the standing leg's top down onto the ground, the hook lies beside it.
        m.add(tube(
            [0, h + gy / 2, sp],
            [0, 650, -sp + 1200],
            gx,
            gx * 9 / 10,
            4,
            old,
            PLAIN,
        ));
        m.add(bx(
            k,
            "arch_stone",
            [-gx, 0, -sp + 600],
            [gx, 500, -sp + 1400],
        ));
        m.add(block(
            [300, 0, trolley_z - 120],
            [640, 420, trolley_z + 120],
            steel,
            PLAIN,
        ));
        // The stub of the -z leg.
        for s in [-1, 1] {
            m.add(tube(
                [s * g.base_mm / 2, 0, -sp],
                [s * g.base_mm / 2 * 9 / 10, h / 4, -sp],
                g.post_mm / 2,
                g.post_mm * 4 / 10,
                4,
                timber,
                PLAIN,
            ));
        }
    }
    m
}

/// A lattice radio mast: four legs leaning in, `bays` rings of bars with one diagonal on each face (level 0), a platform
/// near the top and three whip antennas. Level 1 has no diagonals; level 2 the four legs and one whip.
pub fn mast(k: &ArchConfig, p: &Mast, lod: Lod) -> Mesh {
    let mut m = Mesh::new();
    let steel = k.mat("arch_steel");
    let (b, t, h) = (p.base_mm / 2, p.top_mm / 2, p.height_mm);
    let bays = if lod.0 == 0 {
        p.bays
    } else {
        (p.bays / 2).max(1)
    };
    let half = |y: i32| b + (t - b) * y / h;
    let signs = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
    for (sx, sz) in signs {
        m.add(tube(
            [sx * b, 0, sz * b],
            [sx * t, h, sz * t],
            p.leg_mm,
            p.leg_mm * 7 / 10,
            4,
            steel,
            PLAIN,
        ));
    }
    if lod.0 < 2 {
        for bay in 0..=bays {
            let y = h * bay / bays;
            let hv = half(y);
            for i in 0..4 {
                let (a, c) = (signs[i], signs[(i + 1) % 4]);
                m.add(tube(
                    [a.0 * hv, y, a.1 * hv],
                    [c.0 * hv, y, c.1 * hv],
                    p.bar_mm,
                    p.bar_mm,
                    3,
                    steel,
                    PLAIN,
                ));
                if lod.0 == 0 && bay < bays {
                    let y2 = h * (bay + 1) / bays;
                    let h2 = half(y2);
                    let (q, r) = if (bay + i as i32) % 2 == 0 {
                        ([a.0 * hv, y, a.1 * hv], [c.0 * h2, y2, c.1 * h2])
                    } else {
                        ([c.0 * hv, y, c.1 * hv], [a.0 * h2, y2, a.1 * h2])
                    };
                    m.add(tube(q, r, p.bar_mm, p.bar_mm, 3, steel, PLAIN));
                }
            }
        }
        // A platform a little under the top.
        let py = h * 85 / 100;
        let ph = half(py) + 160;
        m.add(block([-ph, py, -ph], [ph, py + 60, ph], steel, PLAIN));
    }
    let (w0, w1, w2) = p.whips_mm;
    let whips: &[(i32, i32, i32)] = &[
        (0, 0, w0),
        (t * 6 / 10, t * 6 / 10, w1),
        (-t * 6 / 10, t * 3 / 10, w2),
    ];
    for (i, &(x, z, wh)) in whips.iter().enumerate() {
        if lod.0 >= 2 && i > 0 {
            break;
        }
        m.add(tube(
            [x, h, z],
            [x, h + wh, z],
            p.whip_mm,
            p.whip_mm / 3,
            3,
            steel,
            PLAIN,
        ));
    }
    m
}

/// A satellite dish: a shallow paraboloid of rings, a rim, a feed horn on three struts, an arm to a post. The dish looks
/// up and out; its post stands on y = 0.
pub fn dish(k: &ArchConfig, d: &Dish, lod: Lod) -> Mesh {
    let (white, steel) = (k.mat("arch_canvas"), k.mat("arch_steel"));
    let segs = match lod.0 {
        0 => d.segs,
        1 => d.segs / 2,
        _ => 4,
    };
    // The bowl, axis along +y, apex at the origin: a ring at half the radius and one at the rim (level 2: one ring).
    let ring = |r: i32, y: i32, j: u32| -> P {
        let a = crate::kit::on_circle(r, j as i32, segs);
        [a[0], y, a[1]]
    };
    let mid = (d.radius_mm / 2, d.depth_mm / 4);
    let rim = (d.radius_mm, d.depth_mm);
    let mut bowl = Mesh::new();
    let apex = [0, 0, 0];
    let (up, down) = ([0, 1000, 0], [0, -1000, 0]);
    for j in 0..segs {
        let inner = if lod.0 >= 2 { rim } else { mid };
        let (a, b) = (ring(inner.0, inner.1, j), ring(inner.0, inner.1, j + 1));
        tri(&mut bowl, apex, b, a, white, PLAIN, up);
        tri(&mut bowl, apex, a, b, steel, PLAIN, down);
        if lod.0 <= 1 {
            let (c, e) = (ring(rim.0, rim.1, j), ring(rim.0, rim.1, j + 1));
            for (p, q, r) in [(a, c, e), (a, e, b)] {
                tri(&mut bowl, p, q, r, white, PLAIN, up);
                tri(&mut bowl, p, q, r, steel, PLAIN, down);
            }
        }
    }
    let mut m = Mesh::new();
    if lod.0 == 0 {
        // The feed horn on three struts.
        let tip = [0, d.depth_mm + d.radius_mm / 3, 0];
        for j in 0..3 {
            let a = crate::kit::on_circle(d.radius_mm * 9 / 10, j * 21, 64);
            m.add(tube([a[0], d.depth_mm, a[1]], tip, 14, 10, 3, steel, PLAIN));
        }
        m.add(tube(tip, [0, tip[1] + 140, 0], 50, 30, 4, steel, PLAIN));
    }
    // Turn the bowl to look up and out, set it on an arm on a post.
    let mut head = bowl;
    head.add(m);
    let head = turned(head, [0, 0, 0], d.turn, d.tilt);
    let mut m = Mesh::new();
    let h = d.arm_mm;
    m.add(tube([0, 0, 0], [0, h, 0], 60, 45, 4, steel, PLAIN));
    m.add(head.moved([0, h + d.radius_mm * 3 / 10, 0]));
    m
}

/// A horizontal fuel tank along x in `paint` on two cradles: a drum with domed ends (two tubes capped at their ends), a filler cap.
pub fn tank(k: &ArchConfig, t: &Tank, lod: Lod, paint: Mat) -> Mesh {
    let mut m = Mesh::new();
    let (drum, steel) = (paint, k.mat("arch_steel"));
    let sides = match lod.0 {
        0 => t.sides,
        1 => (t.sides / 2).max(6),
        _ => 6,
    };
    let y = t.cradle_mm + t.radius_mm;
    let half = t.len_mm / 2;
    for s in [-1, 1] {
        m.add(tube(
            [0, y, 0],
            [s * half, y, 0],
            t.radius_mm,
            t.radius_mm * 92 / 100,
            sides,
            drum,
            PLAIN,
        ));
        if lod.0 <= 1 {
            m.add(block(
                [s * half * 6 / 10 - 140, 0, -t.radius_mm * 7 / 10],
                [
                    s * half * 6 / 10 + 140,
                    t.cradle_mm + 80,
                    t.radius_mm * 7 / 10,
                ],
                steel,
                PLAIN,
            ));
        }
    }
    if lod.0 == 0 {
        // Two stiffening bands round the drum and a dark drain valve under it.
        for s in [-1, 1] {
            let x = s * half * 45 / 100;
            m.add(tube(
                [x - 50, y, 0],
                [x + 50, y, 0],
                t.radius_mm + 22,
                t.radius_mm + 22,
                sides,
                steel,
                PLAIN,
            ));
        }
        m.add(block(
            [half * 7 / 10 - 60, y - t.radius_mm - 120, -60],
            [half * 7 / 10 + 60, y - t.radius_mm + 20, 60],
            k.mat("arch_dark"),
            PLAIN,
        ));
        m.add(tube(
            [0, y + t.radius_mm - 30, 0],
            [0, y + t.radius_mm + t.cap_mm, 0],
            t.cap_mm,
            t.cap_mm * 8 / 10,
            6,
            steel,
            PLAIN,
        ));
    }
    m
}

/// A generator set: a housing in `paint` on two skids with dark vents on its front and an exhaust pipe. Its front is `+z`.
pub fn machine(k: &ArchConfig, p: &Machine, lod: Lod, paint: Mat) -> Mesh {
    let mut m = Mesh::new();
    let (w, h, d) = (p.size_mm.0 / 2, p.size_mm.1, p.size_mm.2 / 2);
    m.add(block(
        [-w, p.skid_mm, -d],
        [w, p.skid_mm + h, d],
        paint,
        PLAIN,
    ));
    if lod.0 >= 2 {
        return m;
    }
    for s in [-1, 1] {
        m.add(bx(
            k,
            "arch_steel",
            [-w - 60, 0, s * d * 6 / 10 - 90],
            [w + 60, p.skid_mm, s * d * 6 / 10 + 90],
        ));
    }
    m.add(tube(
        [-w * 6 / 10, p.skid_mm + h, -d / 3],
        [-w * 6 / 10, p.skid_mm + h + p.pipe_mm.0, -d / 3],
        p.pipe_mm.1,
        p.pipe_mm.1 * 8 / 10,
        if lod.0 == 0 { 6 } else { 4 },
        k.mat("arch_steel"),
        PLAIN,
    ));
    if lod.0 == 0 {
        // A muffler on the exhaust, a filler cap on the roof and plate ribs on both ends.
        let (ex, ez) = (-w * 6 / 10, -d / 3);
        let top = p.skid_mm + h;
        m.add(tube(
            [ex, top + p.pipe_mm.0 / 3, ez],
            [ex, top + p.pipe_mm.0 * 2 / 3, ez],
            p.pipe_mm.1 * 2,
            p.pipe_mm.1 * 2,
            6,
            k.mat("arch_dark"),
            PLAIN,
        ));
        m.add(tube(
            [w / 2, top, -d / 3],
            [w / 2, top + 90, -d / 3],
            90,
            70,
            6,
            k.mat("arch_steel"),
            PLAIN,
        ));
        for s in [-1, 1] {
            for zz in [-d / 2, d / 2] {
                m.add(block(
                    [s * w - 25 * (1 - s) / 2, p.skid_mm + 40, zz - 40],
                    [s * w + 25 * (1 + s) / 2, top - 40, zz + 40],
                    paint,
                    PLAIN,
                ));
            }
        }
    }
    let slots = if lod.0 == 0 { p.vents } else { 1 };
    for i in 0..slots {
        let x = -w + (2 * w) * (2 * i + 1) / (2 * slots);
        m.add(bx(
            k,
            "arch_dark",
            [x - w / (2 * slots) + 40, p.skid_mm + h / 5, d],
            [x + w / (2 * slots) - 40, p.skid_mm + h * 7 / 10, d + 30],
        ));
    }
    m
}
