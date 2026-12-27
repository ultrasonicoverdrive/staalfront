//! The Veyran radar (WP11.14v6, `docs/rules/structures_v6.md`): a squat concrete blockhouse with big sloped buttresses
//! under a closed flat roof, a large ribbed dish on a lattice tower on the roof, a small mesh antenna beside it, a
//! diesel generator with its chimney on +x, a low fence and two lamps. Sizes and places are `veyran_radar` of
//! `assets/design/structures_v6.ron`; the shell is [`super::veyran`], the small pieces are the center's.
//!
//! The back has its own two buttresses: the build card looks at the building from behind.
//!
//! Anchors: `fx_chimney_0` over the generator's chimney, `light_door`, `light_flood_0` and `_1` on the lamp posts.
//! Wear: 1 holes the roof, breaks windows and takes the mesh antenna; 2 opens the roof, throws the dish onto its rim in
//! the front yard, leaves half the tower and one lamp. Bare: walls and the foot of the tower.

use crate::kit::{Mat, Mesh, P, PLAIN};
use crate::v6::kit::props::{barrel_pile, crate_pile};
use crate::v6::props::geo::{block, tri, tube};

use super::veyran::{Skin, chamfered, concrete_hall_slits, flat_roof, prism, stencil};
use super::veyran_center::{buttress, lamp_post, lattice, strip, window};
use super::yard::{dirt, flat, stain};
use super::{Built, Ctx, Faction, Structure};

/// The Veyran radar on the radar's record.
pub const VEYRAN_RADAR: Structure = Structure {
    faction: Faction::Veyran,
    record: "radar",
    build,
};

/// The apron's top.
const APRON: i32 = 100;

/// The unit circle in thousandths, in 16 and 12 steps.
const RING16: [(i64, i64); 16] = [
    (1000, 0),
    (924, 383),
    (707, 707),
    (383, 924),
    (0, 1000),
    (-383, 924),
    (-707, 707),
    (-924, 383),
    (-1000, 0),
    (-924, -383),
    (-707, -707),
    (-383, -924),
    (0, -1000),
    (383, -924),
    (707, -707),
    (924, -383),
];
const RING12: [(i64, i64); 12] = [
    (1000, 0),
    (866, 500),
    (500, 866),
    (0, 1000),
    (-500, 866),
    (-866, 500),
    (-1000, 0),
    (-866, -500),
    (-500, -866),
    (0, -1000),
    (500, -866),
    (866, -500),
];
const RING8: [(i64, i64); 8] = [
    (1000, 0),
    (707, 707),
    (0, 1000),
    (-707, 707),
    (-1000, 0),
    (-707, -707),
    (0, -1000),
    (707, -707),
];

/// A dish: a shallow bowl of radius `r` and depth `depth` round `c`, looking along `n` (thousandths, a unit, not
/// straight up), with the ribs and rings of an open reflector proud of it and the feed on three struts.
fn dish(lod: u8, s: Skin, c: P, r: i32, depth: i32, n: (i32, i32, i32)) -> Mesh {
    let n = [i64::from(n.0), i64::from(n.1), i64::from(n.2)];
    let flat_len = (n[0] * n[0] + n[2] * n[2]).isqrt().max(1);
    let u = [n[2] * 1000 / flat_len, 0, -n[0] * 1000 / flat_len];
    let v = [
        (n[1] * u[2] - n[2] * u[1]) / 1000,
        (n[2] * u[0] - n[0] * u[2]) / 1000,
        (n[0] * u[1] - n[1] * u[0]) / 1000,
    ];
    // The point at `f` thousandths of the radius towards `(cos, sin)`, `lift` mm before the bowl.
    let at = |(cos, sin): (i64, i64), f: i64, lift: i64| -> P {
        let (a, b) = (i64::from(r) * f * cos, i64::from(r) * f * sin);
        let d = i64::from(depth) * f * f / 1_000_000 + lift;
        let p = |k: usize, o: i32| {
            o + ((a / 1000 * u[k] + b / 1000 * v[k]) / 1_000_000 + d * n[k] / 1000) as i32
        };
        [p(0, c[0]), p(1, c[1]), p(2, c[2])]
    };
    let ring: &[(i64, i64)] = match lod {
        0 => &RING16,
        1 => &RING12,
        _ => &RING8,
    };
    let shells: &[i64] = match lod {
        0 => &[500, 1000],
        _ => &[1000],
    };
    let mut m = Mesh::new();
    let back = [-n[0], -n[1], -n[2]];
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let mut inner = 0;
        for &f in shells {
            for (lift, out, mat, tone) in [(0, n, s.plate, 900), (-70, back, s.dark, 1000)] {
                if inner == 0 {
                    tri(
                        &mut m,
                        at(a, 0, lift),
                        at(a, f, lift),
                        at(b, f, lift),
                        mat,
                        tone,
                        out,
                    );
                } else {
                    tri(
                        &mut m,
                        at(a, inner, lift),
                        at(a, f, lift),
                        at(b, f, lift),
                        mat,
                        tone,
                        out,
                    );
                    tri(
                        &mut m,
                        at(a, inner, lift),
                        at(b, f, lift),
                        at(b, inner, lift),
                        mat,
                        tone,
                        out,
                    );
                }
            }
            inner = f;
        }
        // The rim.
        m.add(tube(
            at(a, 1000, 0),
            at(b, 1000, 0),
            90,
            90,
            3,
            s.concrete,
            PLAIN,
        ));
        // Inner rings and spokes.
        if lod == 0 {
            for f in [400, 700] {
                m.add(tube(
                    at(a, f, 40),
                    at(b, f, 40),
                    35,
                    35,
                    3,
                    s.concrete,
                    PLAIN,
                ));
            }
        }
        if lod == 0 || (lod == 1 && i % 2 == 0) {
            m.add(tube(
                at(a, 0, 40),
                at(a, 1000, 40),
                40,
                40,
                3,
                s.concrete,
                PLAIN,
            ));
        }
    }
    // The feed.
    let focus = at((0, 0), 0, i64::from(r) * 3 / 5);
    if lod < 2 {
        for k in [1, 4, 7] {
            let a = RING8[k];
            m.add(tube(at(a, 800, 0), focus, 45, 45, 3, s.dark, PLAIN));
        }
        let [x, y, z] = focus;
        m.add(block(
            [x - 200, y - 200, z - 200],
            [x + 200, y + 200, z + 200],
            s.dark,
            PLAIN,
        ));
    }
    m
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let s = Skin::new(cx, cx.pal);
    let (lod, p) = (cx.lod, &cx.c.veyran_radar);
    let team = cx.pal.team();
    let ((ax0, ax1), (az0, az1)) = p.apron_mm;
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    let mut cands: Vec<Mesh> = Vec::new();
    let mut fixtures = Vec::new();
    let (x0, z0, x1, z1) = p.hall_mm;
    let h = p.hall_h_mm;
    let (gx0, gz0, gx1, gz1, gh) = p.generator_mm;
    // ---- The apron in pieces round the hall (a damaged state cuts the piece over a volume along its break).
    let mut body = Mesh::new();
    for r in [
        (ax0, az0, ax1, z0),
        (ax0, z0, x0, z1),
        (x0, z0, x1, z1),
        (x1, z0, ax1, z1),
        (ax0, z1, ax1, az1),
    ] {
        body.add(flat(r, APRON, s.concrete, 740));
    }
    for (a, b, out) in [
        ((ax0, az0), (ax1, az0), (0, -1)),
        ((ax1, az0), (ax1, az1), (1, 0)),
        ((ax1, az1), (ax0, az1), (0, 1)),
        ((ax0, az1), (ax0, az0), (-1, 0)),
    ] {
        body.add(super::veyran_center::quad(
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
            ((ax0, az1), (ax1, az1), (0, 1), 31),
            ((ax0, az0), (ax0, az1), (-1, 0), 37),
            ((ax1, az0), (ax1, az1), (1, 0), 41),
        ] {
            body.add(dirt(a, b, o, (220, 180), APRON, earth, seed));
        }
        let mut z = az0 + 1900;
        while z < az1 {
            body.add(flat((ax0, z, ax1, z + 40), APRON + 6, s.concrete, 560));
            z += 1900;
        }
        for i in 0..5u32 {
            let r = |k: u32| crate::stages::hash(i * 47 + k);
            let x = ax0 + 600 + (r(1) % (ax1 - ax0 - 1200) as u32) as i32;
            let z = 1500 + (r(2) % (az1 - 2000) as u32) as i32;
            body.add(stain(
                x,
                z,
                150 + (r(3) % 300) as i32,
                APRON + 8 + i as i32 % 3,
                (earth, 700),
                i,
            ));
        }
    }
    // ---- The blockhouse and its closed roof.
    let mut own = cx.c.clone();
    own.veyran.chamfer_mm = p.chamfer_mm;
    own.veyran.parapet_mm = p.parapet_mm;
    own.veyran.lift_mm = if cx.wear >= 2 {
        p.broken_lift_mm
    } else {
        p.lift_mm
    };
    own.veyran.buttress_mm = p.pilaster_mm;
    let shell = &Ctx {
        lod: if cx.wear >= 2 && lod.0 == 1 {
            crate::kit::Lod(2)
        } else {
            lod
        },
        k: cx.k,
        c: &own,
        pal: cx.pal,
        wear: cx.wear,
        bare: cx.bare,
    };
    let sharp = &Ctx {
        lod,
        k: cx.k,
        c: &own,
        pal: cx.pal,
        wear: cx.wear,
        bare: cx.bare,
    };
    // A blockhouse going up has no crimson trim yet.
    let hs = Skin {
        trim: if cx.bare { s.concrete } else { s.trim },
        ..s
    };
    if lod.0 < 2 {
        // No slit on +x: the generator stands before it.
        let slit = |i| {
            [(0, p.slits_mm.0), (6, p.slits_mm.1)]
                .into_iter()
                .find(|w| w.0 == i)
                .map(|w| w.1)
        };
        body.add(concrete_hall_slits(
            shell, hs, p.hall_mm, h, p.gate_mm, slit,
        ));
    } else {
        body.add(prism(
            &chamfered(p.hall_mm, p.chamfer_mm),
            0,
            |_| h,
            s.concrete,
            850,
        ));
    }
    let wall = cx.c.veyran.wall_mm;
    let roof_y = h + p.parapet_mm;
    let holes: &[i32] = match cx.wear {
        0 => &[],
        1 => &[5],
        _ => &[3, 5, 2],
    };
    if !cx.bare {
        let (roof, sc) = flat_roof(
            sharp,
            s,
            (x0 + wall, z0 + wall, x1 - wall, z1 - wall),
            roof_y,
            (3, 2),
            holes,
        );
        scars.extend(sc);
        if lod.0 < 2 {
            body.add(roof);
        } else {
            body.add(flat(
                (x0 + 100, z0 + 100, x1 - 100, z1 - 100),
                roof_y + 140,
                s.plate,
                940,
            ));
        }
    }
    // ---- Windows beside the door (heavily damaged: none, the fallen dish lies before them).
    if !cx.bare && cx.wear < 2 && lod.0 < 2 {
        let (w, wh, y) = p.window_mm;
        for (i, &x) in p.windows_mm.iter().enumerate() {
            let broken = cx.wear > i as u8;
            body.add(window(
                [x, y, z1],
                (0, 1),
                (w, if broken { wh / 2 } else { wh }),
                s.glass,
            ));
        }
    }
    // ---- The big sloped buttresses, each with a broad crimson band.
    for (i, &(side, u)) in p.buttresses_mm.iter().enumerate() {
        let (dir, line) = match side {
            0 => ((0, 1), z1),
            1 => ((1, 0), x1),
            3 => ((0, -1), z0),
            _ => ((-1, 0), x0),
        };
        let (m, b) = buttress(
            s,
            dir,
            u,
            line,
            p.buttress_mm,
            p.buttress_h_mm,
            p.band_t,
            team,
        );
        body.add(m);
        if !cx.bare && (cx.wear < 2 || i % 3 == 0) {
            cands.push(b);
        }
    }
    // ---- The tower and the dish.
    let (tx, tz, th, half) = p.tower_mm;
    let (dx, dy, dz, dr) = p.dish_mm;
    if cx.bare {
        body.add(lattice(
            lod.0,
            (tx, tz),
            (APRON, h),
            half,
            3,
            [s.dark, s.dark],
        ));
    } else {
        let from = body.tris.len();
        let top = if cx.wear >= 2 { (roof_y + th) / 2 } else { th };
        body.add(lattice(
            lod.0,
            (tx, tz),
            (roof_y, top),
            half,
            3,
            [s.dark, s.dark],
        ));
        if cx.wear < 2 {
            body.add(block(
                [tx - half - 150, top, tz - half - 150],
                [tx + half + 150, top + 250, tz + half + 150],
                s.plate,
                900,
            ));
            body.add(tube(
                [tx, top + 250, tz],
                [dx, dy, dz],
                260,
                200,
                if lod.0 < 2 { 6 } else { 3 },
                s.dark,
                PLAIN,
            ));
            body.add(dish(
                lod.0,
                s,
                [dx, dy, dz],
                dr,
                p.dish_depth_mm,
                p.dish_axis,
            ));
            fixtures.push(([tx, roof_y, tz], from..body.tris.len()));
        } else {
            scars.push(([tx, top, tz], half * 2));
        }
    }
    if cx.wear >= 2 && !cx.bare {
        // The dish on its rim in the front yard, clear of the blockhouse.
        let (fx, fy, fz, fr) = p.fallen_mm;
        let from = body.tris.len();
        body.add(dish(
            lod.0,
            s,
            [fx, fy, fz],
            fr,
            p.dish_depth_mm * fr / dr,
            p.fallen_axis,
        ));
        fixtures.push(([fx, APRON, fz], from..body.tris.len()));
    }
    // ---- The small mesh antenna on the back right of the roof.
    if !cx.bare && cx.wear == 0 {
        let (mx, mz, top, mw, mh) = p.mesh_mm;
        let from = body.tris.len();
        body.add(lattice(
            lod.0,
            (mx, mz),
            (roof_y, top),
            200,
            3,
            [s.dark, s.dark],
        ));
        if lod.0 < 2 {
            for k in 0..=2 {
                let y = top + mh * k / 2;
                body.add(tube(
                    [mx - mw / 2, y, mz],
                    [mx + mw / 2, y, mz],
                    50,
                    50,
                    3,
                    s.concrete,
                    PLAIN,
                ));
            }
            let n = if lod.0 == 0 { 8 } else { 2 };
            for k in 0..=n {
                let x = mx - mw / 2 + mw * k / n;
                body.add(tube(
                    [x, top, mz],
                    [x, top + mh, mz],
                    40,
                    40,
                    3,
                    s.concrete,
                    PLAIN,
                ));
            }
        } else {
            body.add(block(
                [mx - mw / 2, top, mz - 40],
                [mx + mw / 2, top + mh, mz + 40],
                s.concrete,
                800,
            ));
        }
        fixtures.push(([mx, roof_y, mz], from..body.tris.len()));
    }
    // ---- The generator, its chimney and the pipes into the blockhouse.
    let (sx, sz, sr, sh) = p.chimney_mm;
    if !cx.bare {
        body.add(block([gx0, APRON, gz0], [gx1, gh, gz1], s.plate, 800));
        body.add(block(
            [gx0 - 80, gh, gz0 - 80],
            [gx1 + 80, gh + 140, gz1 + 80],
            s.dark,
            900,
        ));
        let high = if cx.wear >= 2 { (gh + sh) / 2 } else { sh };
        let sides = [8, 4, 3][usize::from(lod.0.min(2))];
        body.add(tube(
            [sx, gh, sz],
            [sx, high, sz],
            sr,
            sr * 85 / 100,
            sides,
            s.dark,
            PLAIN,
        ));
        anchors.push(("fx_chimney_0".into(), [sx, high + 250, sz]));
        if lod.0 < 2 {
            body.add(tube(
                [sx, high - 180, sz],
                [sx, high, sz],
                sr + 60,
                sr + 60,
                sides,
                s.plate,
                PLAIN,
            ));
            for dz in [300, 800] {
                body.add(tube(
                    [x1, 500, gz0 + dz],
                    [gx0, 500, gz0 + dz],
                    110,
                    110,
                    4,
                    s.dark,
                    PLAIN,
                ));
            }
        }
        if lod.0 == 0 {
            // Louvres on the front of the generator.
            for k in 0..4 {
                let y = 450 + 200 * k;
                body.add(super::veyran_center::quad(
                    [
                        [gx0 + 150, y, gz1 + 12],
                        [gx1 - 150, y, gz1 + 12],
                        [gx1 - 150, y + 90, gz1 + 12],
                        [gx0 + 150, y + 90, gz1 + 12],
                    ],
                    s.void,
                    [0, 0, 1],
                ));
            }
            let [a, b] = p.clutter_mm;
            body.add(crate_pile(cx.k, lod).moved([a.0, APRON, a.1]));
            body.add(barrel_pile(cx.k, lod).moved([b.0, APRON, b.1]));
        }
    }
    // ---- A low fence at the front right.
    let (fx0, fx1, fz) = p.fence_mm;
    if lod.0 < 2 {
        body.add(block([fx0, APRON, fz], [fx1, 800, fz + 130], s.plate, 820));
        body.add(block(
            [fx1, APRON, gz1 + 300],
            [fx1 + 130, 800, fz + 130],
            s.plate,
            820,
        ));
        if lod.0 == 0 {
            let mut x = fx0;
            while x <= fx1 {
                body.add(block(
                    [x - 60, APRON, fz - 40],
                    [x + 60, 950, fz + 170],
                    s.dark,
                    PLAIN,
                ));
                x += 900;
            }
        }
    }
    // ---- Lamps.
    if !cx.bare {
        let lamps = if cx.wear >= 2 { 1 } else { p.lamps_mm.len() };
        for (i, &(x, z, ldx, ldz)) in p.lamps_mm.iter().enumerate().take(lamps) {
            let (m, at) = lamp_post(cx, s, (x, z), (ldx, ldz), p.lamp_h_mm);
            body.add(m);
            anchors.push((format!("light_flood_{i}"), at));
        }
        let mid = (x0 + x1) / 2;
        let y = p.gate_mm.1 + 320;
        if lod.0 < 2 {
            body.add(block(
                [mid - 260, y, z1],
                [mid + 260, y + 220, z1 + 420],
                s.dark,
                PLAIN,
            ));
            body.add(block(
                [mid - 190, y - 40, z1 + 140],
                [mid + 190, y, z1 + 380],
                cx.k.mat("arch_lamp"),
                PLAIN,
            ));
        }
        anchors.push(("light_door".into(), [mid, y - 80, z1 + 260]));
    }
    // ---- Team: after the buttress bands, broad strips on the roof rim and the generator.
    if !cx.bare {
        let w = p.strip_mm;
        let rim = roof_y + 160;
        cands.push(strip(
            (x0 + p.chamfer_mm, x1 - p.chamfer_mm),
            (z1 - w, z1 + 40),
            rim,
            team,
        ));
        cands.push(strip((gx0, gx1), (gz1 - w, gz1 + 80), gh + 170, team));
        cands.push(strip((gx0, gx1), (gz0 - 80, gz0 + w), gh + 170, team));
        cands.push(strip(
            (x0 + p.chamfer_mm, x1 - w - 100),
            (z0 - 40, z0 + w),
            rim,
            team,
        ));
        cands.push(strip(
            (x1 - w, x1 + 40),
            (z0 + p.chamfer_mm, z1 - w - 100),
            rim,
            team,
        ));
    }
    if cx.bare || cx.wear >= 2 {
        for &(x, z) in &p.marks_mm {
            cands.push(stencil(lod.0, x, z, 900, 700, APRON + 20, team));
        }
    }
    let mat: [Mat; 4] = [s.concrete, s.plate, s.concrete, s.dark];
    Built {
        fixtures,
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![[(x0 + x1) / 2, 0, (z0 + z1) / 2]],
        roof_level: Some(h),
        volumes: vec![([x0, 0, z0], [x1, h, z1])],
        ground: APRON,
        standing: Mesh::new(),
        rubble: mat.to_vec(),
        frames: Vec::new(),
        mount: None,
    }
}
