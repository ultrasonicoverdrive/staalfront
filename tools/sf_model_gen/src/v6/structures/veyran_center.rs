//! The Veyran construction center (WP11.14v5, `docs/rules/structures_v6.md`): a stepped concrete keep with big sloped
//! buttresses, a control cab with a closed roof on top, a garage mouth with a bulldozer in front, a tower crane behind,
//! a red and white mast at the back left and a fenced stock yard on +x. Sizes and places are `veyran_center` of
//! `assets/design/structures_v6.ron`; the hall shell is [`super::veyran`].
//!
//! Anchors: `fx_chimney_0` over the exhaust stack, `fx_steam_0` over the vent of the hall roof, `light_door` over the
//! garage, `light_flood_0` and `_1` on their lamp posts. Wear: 1 holes the hall roof and breaks windows, the crane's load
//! is gone; 2 opens the roof, drops the crane jib and the mast and takes one lamp. Bare: walls only.

use crate::kit::{Mat, Mesh, P, PLAIN};
use crate::v6::kit::props::{barrel_pile, crate_pile};
use crate::v6::props::geo::{block, tube};

use super::veyran::{
    Skin, add_slits, chamfered, concrete_hall_slits, flat_roof, prism, stencil, vent,
};
use super::yard::{dirt, flat, stain};
use super::{Built, Ctx, Faction, Structure};

/// The Veyran construction center on the center's record.
pub const VEYRAN_CENTER: Structure = Structure {
    faction: Faction::Veyran,
    record: "construction_center",
    build,
};

/// The apron's top.
const APRON: i32 = 100;

/// The apron: its top in pieces that follow the hall and the garage. The damaged states cut a piece that lies over a
/// volume along that volume's break, which runs below the ground outside it: one slab would lose a whole corner.
fn apron(cx: &Ctx, s: Skin) -> Mesh {
    let p = &cx.c.veyran_center;
    let ((ax0, ax1), (az0, az1)) = p.apron_mm;
    let (x0, z0, x1, z1) = p.hall_mm;
    let (gx0, gx1, gz) = p.garage_mm;
    let mut m = Mesh::new();
    for r in [
        (ax0, az0, ax1, z0),
        (ax0, z0, x0, z1),
        (x0, z0, x1, z1),
        (x1, z0, ax1, z1),
        (ax0, z1, gx0, gz),
        (gx0, z1, gx1, gz),
        (gx1, z1, ax1, gz),
        (ax0, gz, ax1, az1),
    ] {
        m.add(flat(r, APRON, s.concrete, 740));
    }
    for (a, b, out) in [
        ((ax0, az0), (ax1, az0), (0, -1)),
        ((ax1, az0), (ax1, az1), (1, 0)),
        ((ax1, az1), (ax0, az1), (0, 1)),
        ((ax0, az1), (ax0, az0), (-1, 0)),
    ] {
        m.add(quad(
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
    m
}

/// A window: one flat quad just proud of a wall, `at` its foot centre on the wall face, `out` the face's normal.
pub(super) fn window([x, y, z]: P, (ox, oz): (i32, i32), (w, h): (i32, i32), glass: Mat) -> Mesh {
    let (ax, az) = (oz.abs(), ox.abs());
    let q = |u: i32, v: i32| -> P { [x + ax * u + ox * 35, y + v, z + az * u + oz * 35] };
    let mut m = Mesh::new();
    m.face(
        &[q(-w / 2, 0), q(w / 2, 0), q(w / 2, h), q(-w / 2, h)],
        glass,
        [i64::from(ox), 0, i64::from(oz)],
    );
    m
}

/// A flat quad from four corners facing `out`.
pub(super) fn quad(q: [P; 4], mat: Mat, out: [i64; 3]) -> Mesh {
    let mut m = Mesh::new();
    m.face(&q, mat, out);
    m
}

/// A sloped buttress on a wall that looks along `(ox, oz)`: centred `u` along the wall, the wall line at `wall`, from
/// `inner` mm behind the line (height `high`) to `outer` mm before it (height `low`). Returns the fin and the team
/// band on its sloped face.
#[allow(clippy::too_many_arguments)]
pub(super) fn buttress(
    s: Skin,
    (ox, oz): (i32, i32),
    u: i32,
    wall: i32,
    (w, inner, outer): (i32, i32, i32),
    (high, low): (i32, i32),
    band: (i32, i32),
    team: Mat,
) -> (Mesh, Mesh) {
    // (along, out of the wall) to the plan.
    let at = |a: i32, d: i32| -> (i32, i32) {
        if oz != 0 {
            (a, wall + oz * d)
        } else {
            (wall + ox * d, a)
        }
    };
    let h = w / 2;
    let pts = [
        at(u - h, -inner),
        at(u + h, -inner),
        at(u + h, outer),
        at(u - h, outer),
    ];
    let far = [pts[2], pts[3]];
    let m = prism(
        &pts,
        0,
        move |p| if far.contains(&p) { low } else { high },
        s.concrete,
        980,
    );
    // The band: across the slope between two shares of it, a hair above.
    let p = |a: i32, t: i32| -> P {
        let d = -inner + (inner + outer) * t / 100;
        let (x, z) = at(a, d);
        [x, high + (low - high) * t / 100 + 40, z]
    };
    let out = [
        i64::from(ox) * i64::from(high - low),
        i64::from(inner + outer),
        i64::from(oz) * i64::from(high - low),
    ];
    let b = quad(
        [
            p(u - h + 40, band.0),
            p(u + h - 40, band.0),
            p(u + h - 40, band.1),
            p(u - h + 40, band.1),
        ],
        team,
        out,
    );
    (m, b)
}

/// A flat strip facing up.
pub(super) fn strip((x0, x1): (i32, i32), (z0, z1): (i32, i32), y: i32, team: Mat) -> Mesh {
    quad(
        [[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]],
        team,
        [0, 1, 0],
    )
}

/// A lamp on a post: the post, an arm toward `(dx, dz)` and a housing with a pale lens under it. Returns it and the
/// lamp's place.
pub(super) fn lamp_post(
    cx: &Ctx,
    s: Skin,
    (x, z): (i32, i32),
    (dx, dz): (i32, i32),
    h: i32,
) -> (Mesh, P) {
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

/// A square lattice mast from `y0` to `y1` round `(x, z)`, half width `r`, in `n` bays, the two materials in turn.
pub(super) fn lattice(
    lod: u8,
    (x, z): (i32, i32),
    (y0, y1): (i32, i32),
    r: i32,
    n: i32,
    mats: [Mat; 2],
) -> Mesh {
    let mut m = Mesh::new();
    let corners = [(-r, -r), (r, -r), (r, r), (-r, r)];
    if lod >= 2 {
        for &(a, b) in &corners[2..] {
            m.add(tube(
                [x + a, y0, z + b],
                [x + a, y1, z + b],
                80,
                80,
                3,
                mats[0],
                PLAIN,
            ));
        }
        return m;
    }
    let bays = if lod == 0 { n } else { 2 };
    for i in 0..bays {
        let (a, b) = (y0 + (y1 - y0) * i / bays, y0 + (y1 - y0) * (i + 1) / bays);
        let mat = mats[(i % 2) as usize];
        for (k, &(cx, cz)) in corners.iter().enumerate() {
            let (nx, nz) = corners[(k + 1) % 4];
            m.add(tube(
                [x + cx, a, z + cz],
                [x + cx, b, z + cz],
                70,
                70,
                3,
                mat,
                PLAIN,
            ));
            // One brace a face (the front two faces only at the middle level).
            if lod == 0 || (1..=2).contains(&k) {
                m.add(tube(
                    [x + cx, a, z + cz],
                    [x + nx, b, z + nz],
                    40,
                    40,
                    3,
                    mat,
                    PLAIN,
                ));
            }
        }
    }
    m
}

/// The bulldozer in the garage mouth, facing +z, its middle at `(x, z)`.
fn dozer(cx: &Ctx, s: Skin, (x, z): (i32, i32), paint: Mat) -> Mesh {
    let mut m = Mesh::new();
    let lod = cx.lod.0;
    // Tracks.
    for side in [-1, 1] {
        let tx = x + side * 700;
        m.add(block(
            [tx - 200, APRON, z - 1100],
            [tx + 200, APRON + 500, z + 900],
            s.dark,
            PLAIN,
        ));
    }
    m.add(block(
        [x - 550, APRON + 350, z - 1000],
        [x + 550, APRON + 950, z + 800],
        paint,
        PLAIN,
    ));
    // Cab.
    m.add(block(
        [x - 450, APRON + 950, z - 900],
        [x + 450, APRON + 1850, z - 100],
        paint,
        820,
    ));
    // Blade.
    m.add(block(
        [x - 1050, APRON + 60, z + 1150],
        [x + 1050, APRON + 750, z + 1350],
        paint,
        900,
    ));
    if lod == 0 {
        m.add(block(
            [x - 500, APRON + 1850, z - 950],
            [x + 500, APRON + 1950, z - 50],
            s.dark,
            PLAIN,
        ));
        m.add(window(
            [x, APRON + 1150, z - 100],
            (0, 1),
            (700, 550),
            s.void,
        ));
        for side in [-1, 1] {
            m.add(tube(
                [x + side * 600, APRON + 600, z + 500],
                [x + side * 800, APRON + 400, z + 1180],
                70,
                70,
                4,
                s.dark,
                PLAIN,
            ));
        }
        m.add(tube(
            [x + 300, APRON + 950, z + 500],
            [x + 300, APRON + 1600, z + 500],
            70,
            70,
            5,
            s.dark,
            PLAIN,
        ));
    }
    m
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let s = Skin::new(cx, cx.pal);
    let (lod, p) = (cx.lod, &cx.c.veyran_center);
    let team = cx.pal.team();
    let (paint, glass) = (cx.pal.mat("st_ore"), cx.k.mat("arch_glass"));
    let rust = cx.pal.mat("st_plate_dark");
    let ((ax0, ax1), (az0, az1)) = p.apron_mm;
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    let mut cands: Vec<Mesh> = Vec::new();
    // ---- The apron: joints, earth along three edges, stains.
    let mut body = apron(cx, s);
    if lod.0 == 0 {
        let earth = cx.pal.mat("st_earth");
        for (a, b, o, seed) in [
            ((ax0, az1), (ax1, az1), (0, 1), 11),
            ((ax0, az0), (ax0, az1), (-1, 0), 17),
            ((ax1, az0), (ax1, az1), (1, 0), 23),
        ] {
            body.add(dirt(a, b, o, (300, 240), APRON, earth, seed));
        }
        let mut z = az0 + 2600;
        while z < az1 {
            body.add(flat((ax0, z, ax1, z + 45), APRON + 6, s.concrete, 560));
            z += 2600;
        }
        for i in 0..6u32 {
            let r = |k: u32| crate::stages::hash(i * 43 + k);
            let x = ax0 + 800 + (r(1) % (ax1 - ax0 - 1600) as u32) as i32;
            let z = 2600 + (r(2) % (az1 - 3400) as u32) as i32;
            body.add(stain(
                x,
                z,
                200 + (r(3) % 400) as i32,
                APRON + 8 + i as i32 % 3,
                (earth, 700),
                i,
            ));
        }
    }
    let mut sharp_c = cx.c.clone();
    sharp_c.veyran.chamfer_mm = p.chamfer_mm;
    sharp_c.veyran.parapet_mm = p.parapet_mm;
    sharp_c.veyran.lift_mm = p.lift_mm;
    if cx.wear >= 2 {
        sharp_c.veyran.lift_mm = p.broken_lift_mm;
    }
    let sharp = &Ctx {
        k: cx.k,
        c: &sharp_c,
        pal: cx.pal,
        lod: cx.lod,
        wear: cx.wear,
        bare: cx.bare,
    };
    // Heavily damaged, the hall takes the far level's plain shell from the middle level on (triangle budget).
    let shell = &Ctx {
        lod: if cx.wear >= 2 && lod.0 == 1 {
            crate::kit::Lod(2)
        } else {
            lod
        },
        k: sharp.k,
        c: sharp.c,
        pal: sharp.pal,
        wear: sharp.wear,
        bare: sharp.bare,
    };
    // ---- The first tier: the hall and its closed roof.
    let (x0, z0, x1, z1) = p.hall_mm;
    let h = p.hall_h_mm;
    let wall = cx.c.veyran.wall_mm;
    // A hall going up has no crimson trim yet.
    let hs = Skin {
        trim: if cx.bare { s.concrete } else { s.trim },
        ..s
    };
    if lod.0 < 2 {
        body.add(concrete_hall_slits(
            shell,
            hs,
            p.hall_mm,
            h,
            (1200, 2200),
            |_| None,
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
    let holes: &[i32] = match cx.wear {
        0 => &[],
        1 => &[5],
        _ => &[3, 5, 2],
    };
    if !cx.bare {
        // The holes are the same at every level (the damage anchors stand on them); far off the roof is one sheet.
        let (roof, sc) = flat_roof(
            sharp,
            s,
            (x0 + wall, z0 + wall, x1 - wall, z1 - wall),
            h + p.parapet_mm,
            (3, 2),
            holes,
        );
        scars.extend(sc);
        if lod.0 < 2 {
            body.add(roof);
        } else {
            body.add(flat(
                (x0 + 100, z0 + 100, x1 - 100, z1 - 100),
                h + p.parapet_mm + 140,
                s.plate,
                940,
            ));
        }
    }
    // ---- The upper tiers: the keep, the cab and its roof.
    let (u0, w0, u1, w1) = p.keep_mm;
    let kh = p.keep_h_mm;
    let (cx0, cz0, cx1, cz1) = p.cab_mm;
    let ch = p.cab_h_mm;
    let cab_top = ch + 300;
    if !cx.bare {
        body.add(prism(
            &chamfered(p.keep_mm, 800),
            h,
            |_| kh,
            s.concrete,
            920,
        ));
        if cx.wear < 2 {
            body.add(prism(&chamfered(p.cab_mm, 600), kh, |_| ch, s.plate, 860));
            // The closed roof with a low rim.
            body.add(prism(
                &chamfered((cx0 - 300, cz0 - 300, cx1 + 300, cz1 + 300), 700),
                ch,
                |_| cab_top,
                s.concrete,
                800,
            ));
            if lod.0 < 2 {
                body.add(block(
                    [cx0 + 500, cab_top, cz0 + 500],
                    [cx0 + 1500, cab_top + 300, cz0 + 1300],
                    s.plate,
                    900,
                ));
                // Dish and aerials.
                let (dx, dz) = (cx1 - 800, cz0 + 900);
                body.add(tube(
                    [dx, cab_top, dz],
                    [dx, cab_top + 500, dz],
                    80,
                    80,
                    4,
                    s.dark,
                    PLAIN,
                ));
                body.add(tube(
                    [dx, cab_top + 500, dz],
                    [dx, cab_top + 750, dz + 250],
                    150,
                    650,
                    if lod.0 == 0 { 10 } else { 6 },
                    s.concrete,
                    PLAIN,
                ));
                for (ax, az, top) in [(cx0 + 500, cz1 - 500, 1500), (cx0 + 1100, cz0 + 400, 1000)] {
                    body.add(tube(
                        [ax, cab_top, az],
                        [ax, cab_top + top, az],
                        35,
                        25,
                        3,
                        s.dark,
                        PLAIN,
                    ));
                }
            }
        }
    }
    // Windows: slits round the keep and a glazed band on the cab (front and +x).
    if !cx.bare && lod.0 < 2 {
        let size = |k: u32, w: i32, hh: i32| {
            let broken = cx.wear > 0 && crate::stages::hash(k * 7) % 3 < u32::from(cx.wear);
            (w, if broken { hh / 2 } else { hh })
        };
        let mut k = 0;
        // Every window stands between the buttresses, which run past the keep's faces.
        for x in [u0 + 1300, (u0 + u1) / 2] {
            k += 1;
            body.add(window([x, kh - 900, w1], (0, 1), size(k, 900, 450), glass));
        }
        // The front's third place is behind a buttress: no window, but the count goes on.
        k += 1;
        for z in [w0 + 1925, w1 - 1825] {
            k += 1;
            body.add(window([u1, kh - 900, z], (1, 0), size(k, 700, 450), glass));
        }
        if cx.wear < 2 {
            let n = 4;
            let step = (cx1 - cx0 - 1200) / n;
            for i in 0..n {
                k += 1;
                let x = cx0 + 600 + step * i + step / 2;
                body.add(window(
                    [x, ch - 700, cz1],
                    (0, 1),
                    size(k, step - 120, 500),
                    glass,
                ));
            }
            let step = (cz1 - cz0 - 1200) / 2;
            for i in 0..2 {
                k += 1;
                let z = cz0 + 600 + step * i + step / 2;
                body.add(window(
                    [cx1, ch - 700, z],
                    (1, 0),
                    size(k, step - 120, 500),
                    glass,
                ));
            }
        }
    }
    // ---- The big sloped buttresses, each with a broad crimson band.
    let (bw, inner, outer) = p.buttress_mm;
    let bh = p.buttress_h_mm;
    for (i, &(side, u)) in p.buttresses_mm.iter().enumerate() {
        let (dir, line) = match side {
            0 => ((0, 1), z1),
            1 => ((1, 0), x1),
            _ => ((-1, 0), x0),
        };
        let (m, b) = buttress(s, dir, u, line, (bw, inner, outer), bh, p.band_t, team);
        body.add(m);
        if !cx.bare && (cx.wear < 2 || i % 3 == 0) {
            cands.push(b);
        }
    }
    // ---- The garage mouth and the dozer.
    let (gx0, gx1, gz) = p.garage_mm;
    let gh = p.garage_h_mm;
    let t = 450;
    for x in [gx0, gx1 - t] {
        body.add(prism(
            &[(x, z1), (x + t, z1), (x + t, gz), (x, gz)],
            0,
            move |(_, z)| if z == gz { gh - 300 } else { gh },
            s.concrete,
            940,
        ));
    }
    if !cx.bare {
        body.add(block(
            [gx0, gh - 500, z1],
            [gx1, gh, gz - 700],
            s.concrete,
            860,
        ));
        body.add(block(
            [gx0 + t, APRON, z1 + 20],
            [gx1 - t, gh - 500, z1 + 80],
            s.void,
            PLAIN,
        ));
        body.add(flat(
            (gx0 + t, z1 + 80, gx1 - t, gz),
            APRON + 20,
            s.dark,
            900,
        ));
        if cx.wear < 2 {
            body.add(dozer(cx, s, ((gx0 + gx1) / 2, gz - 100), paint));
        }
    }
    // ---- The exhaust stack and roof vent.
    let (sx, sz, sr, sh) = p.stack_mm;
    let (vx, vz) = p.vent_mm;
    let roof_y = h + p.parapet_mm;
    if !cx.bare {
        let high = if cx.wear >= 2 { sh / 2 } else { sh };
        let sides = if lod.0 == 0 { 8 } else { 4 };
        body.add(tube(
            [sx, h, sz],
            [sx, h + high, sz],
            sr,
            sr * 85 / 100,
            sides,
            s.dark,
            PLAIN,
        ));
        if lod.0 < 2 {
            body.add(tube(
                [sx, h + high - 200, sz],
                [sx, h + high, sz],
                sr + 60,
                sr + 60,
                sides,
                s.plate,
                PLAIN,
            ));
        }
        anchors.push(("fx_chimney_0".into(), [sx, h + high + 300, sz]));
        if cx.wear < 2 {
            if lod.0 < 2 {
                body.add(vent(cx, s, [vx, roof_y, vz], 600, 500));
            }
            anchors.push(("fx_steam_0".into(), [vx, roof_y + 900, vz]));
        }
    }
    // ---- The tower crane behind: a yellow lattice tower, a long horizontal truss jib with its counterweight, a hook
    // and load.
    if !cx.bare {
        let (tx, tz, top) = p.crane_mm;
        let (reach, back) = p.jib_mm;
        body.add(block(
            [tx - 800, APRON, tz - 800],
            [tx + 800, 500, tz + 800],
            s.concrete,
            820,
        ));
        if cx.wear < 2 {
            body.add(lattice(lod.0, (tx, tz), (500, top), 420, 9, [paint, paint]));
            // The operator's cab and the mast head.
            body.add(block(
                [tx - 500, top, tz - 450],
                [tx + 500, top + 600, tz + 500],
                s.plate,
                PLAIN,
            ));
            let y = top + 600;
            let rise = 800;
            let head = [tx, top + 2200, tz];
            // The jib: two lower chords and one upper chord over them.
            for dz in [-330, 330] {
                body.add(tube(
                    [back, y, tz + dz],
                    [reach, y, tz + dz],
                    110,
                    110,
                    3,
                    paint,
                    PLAIN,
                ));
            }
            if lod.0 < 2 {
                body.add(tube(
                    [tx, y + rise, tz],
                    [reach - 300, y + rise, tz],
                    90,
                    90,
                    3,
                    paint,
                    PLAIN,
                ));
                let n = if lod.0 == 0 { 7 } else { 3 };
                for i in 0..n {
                    let a = tx + (reach - 300 - tx) * i / n;
                    let b = tx + (reach - 300 - tx) * (i + 1) / n;
                    let mid = (a + b) / 2;
                    for (from, to) in [(a, mid), (b, mid)] {
                        body.add(tube(
                            [from, y, tz + 330],
                            [to, y + rise, tz],
                            55,
                            55,
                            3,
                            paint,
                            PLAIN,
                        ));
                    }
                }
                body.add(tube([tx, y, tz], head, 110, 70, 4, paint, PLAIN));
                for end in [reach - 900, back + 300] {
                    body.add(tube(head, [end, y + 100, tz], 30, 30, 3, s.void, PLAIN));
                }
            }
            // The counterweight under the short arm.
            body.add(block(
                [back, y - 700, tz - 500],
                [back + 1200, y - 50, tz + 500],
                s.concrete,
                760,
            ));
            // The trolley, the cable, the hook and the load (gone once the crane is damaged).
            if cx.wear == 0 {
                let (lx, ly) = (reach - 700, top - 3000);
                body.add(block(
                    [lx - 300, y - 280, tz - 380],
                    [lx + 300, y - 80, tz + 380],
                    s.dark,
                    PLAIN,
                ));
                body.add(tube(
                    [lx, y - 200, tz],
                    [lx, ly + 1400, tz],
                    35,
                    35,
                    3,
                    s.void,
                    PLAIN,
                ));
                body.add(block(
                    [lx - 650, ly, tz - 500],
                    [lx + 650, ly + 650, tz + 500],
                    s.plate,
                    760,
                ));
                if lod.0 < 2 {
                    body.add(block(
                        [lx - 160, ly + 1200, tz - 120],
                        [lx + 160, ly + 1500, tz + 120],
                        paint,
                        PLAIN,
                    ));
                    for (dx, dz) in [(-600, -450), (600, -450), (600, 450), (-600, 450)] {
                        body.add(tube(
                            [lx, ly + 1200, tz],
                            [lx + dx, ly + 650, tz + dz],
                            25,
                            25,
                            3,
                            s.void,
                            PLAIN,
                        ));
                    }
                }
            }
        } else {
            body.add(lattice(
                lod.0,
                (tx, tz),
                (500, top / 2),
                420,
                4,
                [paint, paint],
            ));
            if lod.0 < 2 {
                for dz in [-300, 300] {
                    body.add(tube(
                        [tx, 3800, tz + dz],
                        [reach, APRON + 200, tz + 1500 + dz],
                        110,
                        110,
                        3,
                        paint,
                        PLAIN,
                    ));
                }
            }
        }
    }
    // ---- The red and white mast at the back left.
    if !cx.bare {
        let (mx, mz, top) = p.mast_mm;
        let top = if cx.wear >= 2 { top / 3 } else { top };
        body.add(lattice(
            lod.0,
            (mx, mz),
            (APRON, top),
            260,
            8,
            [s.trim, s.concrete],
        ));
        if lod.0 == 0 && cx.wear < 2 {
            for (dy, dx) in [(-300, -420), (-900, 420), (-1500, -420)] {
                body.add(block(
                    [mx + dx - 120, top + dy - 250, mz + 100],
                    [mx + dx + 120, top + dy + 250, mz + 300],
                    s.concrete,
                    PLAIN,
                ));
            }
            body.add(tube(
                [mx, top, mz],
                [mx, top + 900, mz],
                35,
                25,
                3,
                s.dark,
                PLAIN,
            ));
        }
    }
    // ---- The stock yard on +x: a low fence, pipes, slabs; the transformer at the front left.
    let (fx, fz0, fx0, fz) = p.fence_mm;
    let fh = 900;
    if lod.0 < 2 {
        body.add(block(
            [fx, APRON, fz0],
            [fx + 150, fh, fz + 150],
            s.plate,
            820,
        ));
        body.add(block([fx0, APRON, fz], [fx, fh, fz + 150], s.plate, 820));
        if lod.0 == 0 {
            let mut z = fz0;
            while z <= fz {
                body.add(block(
                    [fx - 40, APRON, z],
                    [fx + 190, fh + 150, z + 150],
                    s.dark,
                    PLAIN,
                ));
                z += 1400;
            }
        }
    }
    if !cx.bare {
        let (px, pz, len) = p.pipes_mm;
        let sides = [6, 4, 3][usize::from(lod.0.min(2))];
        let rows: &[(i32, i32)] = if lod.0 >= 2 {
            &[(0, 250), (900, 250)]
        } else {
            &[(0, 250), (500, 250), (1000, 250), (250, 680), (750, 680)]
        };
        for &(dx, y) in rows {
            body.add(tube(
                [px + dx, APRON + y - 50, pz],
                [px + dx, APRON + y - 50, pz + len],
                230,
                230,
                sides,
                rust,
                PLAIN,
            ));
        }
        let (qx, qz) = p.slabs_mm;
        for i in 0..if lod.0 >= 2 { 1 } else { 3 } {
            body.add(block(
                [qx + i * 90, APRON + i * 260, qz],
                [qx + 1700 - i * 60, APRON + i * 260 + 220, qz + 1100],
                s.concrete,
                940,
            ));
        }
        let (tx, tz) = p.transformer_mm;
        if lod.0 < 2 {
            body.add(block(
                [tx, APRON, tz],
                [tx + 1400, APRON + 1200, tz + 900],
                s.dark,
                900,
            ));
            for i in 0..3 {
                body.add(tube(
                    [tx + 250 + 450 * i, APRON + 1200, tz + 450],
                    [tx + 250 + 450 * i, APRON + 1600, tz + 450],
                    90,
                    60,
                    4,
                    s.concrete,
                    PLAIN,
                ));
            }
        }
        if lod.0 == 0 {
            let [a, b] = p.clutter_mm;
            body.add(crate_pile(cx.k, lod).moved([a.0, APRON, a.1]));
            body.add(barrel_pile(cx.k, lod).moved([b.0, APRON, b.1]));
        }
        // ---- Lamps.
        let lamps = if cx.wear >= 2 { 1 } else { p.lamps_mm.len() };
        for (i, &(x, z, dx, dz)) in p.lamps_mm.iter().enumerate().take(lamps) {
            let (m, at) = lamp_post(cx, s, (x, z), (dx, dz), p.lamp_h_mm);
            body.add(m);
            anchors.push((format!("light_flood_{i}"), at));
        }
        let mid = (gx0 + gx1) / 2;
        let face = gz - 700;
        if lod.0 < 2 {
            body.add(block(
                [mid - 300, gh - 420, face],
                [mid + 300, gh - 160, face + 280],
                s.dark,
                PLAIN,
            ));
            body.add(block(
                [mid - 220, gh - 460, face + 40],
                [mid + 220, gh - 420, face + 240],
                cx.k.mat("arch_lamp"),
                PLAIN,
            ));
        }
        anchors.push(("light_door".into(), [mid, gh - 500, face + 180]));
    }
    // ---- Team: after the buttress bands, broad strips on the roof rims of the tiers and the garage.
    if !cx.bare {
        let w = p.strip_mm;
        let rim = h + p.parapet_mm + 160;
        cands.push(strip((gx0, gx1), (gz - 700 - w, gz - 700), gh + 20, team));
        cands.push(strip(
            (x0 + p.chamfer_mm, x1 - p.chamfer_mm),
            (z1 - w, z1 + 40),
            rim,
            team,
        ));
        cands.push(strip(
            (x0 + p.chamfer_mm, x1 - p.chamfer_mm),
            (z0 - 40, z0 + w),
            rim,
            team,
        ));
        if cx.wear < 2 {
            cands.push(strip(
                (cx0 + 400, cx1 - 400),
                (cz1 + 300 - w, cz1 + 300),
                cab_top + 30,
                team,
            ));
        }
        cands.push(strip((u0 + 900, u1 - 900), (w1 - w, w1), kh + 30, team));
    }
    if cx.bare || cx.wear >= 2 {
        for &(x, z) in &p.marks_mm {
            cands.push(stencil(lod.0, x, z, 1100, 900, APRON + 20, team));
        }
    }
    // Last: the windows go where nothing built above stands in front of them.
    if lod.0 < 2 {
        add_slits(&mut body, shell, hs, p.hall_mm, h);
    }
    Built {
        fixtures: Vec::new(),
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![
            [(x0 + x1) / 2, 0, (z0 + z1) / 2],
            [(gx0 + gx1) / 2, 0, (z1 + gz) / 2],
        ],
        roof_level: Some(h),
        volumes: vec![([x0, 0, z0], [x1, h, z1]), ([gx0, 0, z1], [gx1, gh, gz])],
        ground: APRON,
        standing: Mesh::new(),
        rubble: vec![s.concrete, s.plate, s.concrete, s.dark],
        frames: Vec::new(),
        mount: None,
    }
}
