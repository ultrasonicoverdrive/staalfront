//! The shared yard pieces of the vehicle factory and the barracks (WP11.12l-3), built once for every structure that
//! needs them: a corrugated barrel vault (whole with holes, or its bare steel ribs for the scaffolding), a roller door,
//! a round brick stack (whole, short, broken with its top lying), an upright tank on legs, a pipe run, a hoist beam, a
//! flag on a pole (the default team carrier), a ring of sandbags, a duckboard walk, a sagging wire, ruts and stains on
//! an apron and a worn earth edge. Same rules as [`super::pieces`]: a function of the config and a [`Lod`], kit
//! materials only, a coarser form at every level. Every number is the `yard` section of
//! `assets/design/structures_v6.ron` or an argument from a recipe's own block.

use crate::kit::{Lod, Mat, Mesh, P, PLAIN, Tone};
use crate::v6::kit::arch_config::ArchConfig;
use crate::v6::kit::props::sandbag_run;
use crate::v6::props::geo::{block, tri, tube, turned};

use super::config::{Duck, Flag, Hoist, Pipe, Ring, Roller, Stack, Upright, Vault, Wire};

fn per_level<T: Copy>(t: (T, T, T), lod: Lod) -> T {
    match lod.0 {
        0 => t.0,
        1 => t.1,
        _ => t.2,
    }
}

/// The height of a vault's arc at fraction `u` (per mille of the span) over its springing: a parabola, `rise` at the
/// crown.
pub fn arc_y(rise: i32, u: i32) -> i32 {
    (i64::from(rise) * 4 * i64::from(u) * i64::from(1000 - u) / 1_000_000) as i32
}

/// A barrel vault over `x0..x1` (the span), along `z0..z1`, springing at `y`, rising `rise`. `holes` are (z range,
/// arc range per mille) where the sheets are gone and the ribs show (level 0 and 1; level 2 drops them). The sheets'
/// top is `sheet`, their underside `under`; the gable infills (a fan under the arc at both ends) are `gable`, the ribs
/// `rib` (level 0 only, under the sheets; under a hole they are what the eye sees).
#[allow(clippy::too_many_arguments)]
pub fn vault_roof(
    v: &Vault,
    lod: Lod,
    (x0, x1): (i32, i32),
    (z0, z1): (i32, i32),
    (y, rise): (i32, i32),
    holes: &[(i32, i32, i32, i32)],
    (sheet, under, gable, rib): (Mat, Mat, Option<Mat>, Mat),
) -> Mesh {
    let mut m = Mesh::new();
    let n = per_level(v.segs, lod);
    let pt = |u: i32, z: i32| [x0 + (x1 - x0) * u / 1000, y + arc_y(rise, u), z];
    let us: Vec<i32> = (0..=n).map(|i| 1000 * i / n).collect();
    // Courses along z: sheets of `sheet_mm` at level 0, two at level 1, one at level 2.
    let courses = match lod.0 {
        0 => ((z1 - z0) / v.sheet_mm).max(1),
        1 => 2,
        _ => 1,
    };
    let zs: Vec<i32> = (0..=courses)
        .map(|i| z0 + (z1 - z0) * i / courses)
        .collect();
    let mid_x = (x0 + x1) / 2;
    for (ci, w) in zs.windows(2).enumerate() {
        let (za, zb) = (w[0], w[1]);
        let tone: Tone = if ci % 2 == 1 { v.lap_tone } else { PLAIN };
        for s in us.windows(2) {
            let (ua, ub) = (s[0], s[1]);
            let gone = lod.0 < 2
                && holes
                    .iter()
                    .any(|&(hz0, hz1, hu0, hu1)| za < hz1 && zb > hz0 && ua < hu1 && ub > hu0);
            if gone {
                continue;
            }
            let (a, b, c, d) = (pt(ua, za), pt(ub, za), pt(ub, zb), pt(ua, zb));
            let um = (ua + ub) / 2;
            let out = [
                i64::from(pt(um, za)[0] - mid_x),
                i64::from(rise).max(1) * 4,
                0,
            ];
            tri(&mut m, a, b, c, sheet, tone, out);
            tri(&mut m, a, c, d, sheet, tone, out);
            let dn = |p: P| [p[0], p[1] - v.thick_mm, p[2]];
            let inn = [-out[0], -out[1], 0];
            tri(&mut m, dn(a), dn(b), dn(c), under, PLAIN, inn);
            tri(&mut m, dn(a), dn(c), dn(d), under, PLAIN, inn);
        }
    }
    if let Some(g) = gable {
        for (z, o) in [(z0, -1i64), (z1, 1)] {
            let mut pts: Vec<P> = us.iter().map(|&u| pt(u, z)).collect();
            pts.push([x0, y, z]);
            m.face(&pts, g, [0, 0, o]);
        }
    }
    if lod.0 == 0 {
        let ribs = ((z1 - z0) / v.rib_mm).max(1);
        for i in 0..=ribs {
            let z = z0 + (z1 - z0) * i / ribs;
            for s in us.windows(2) {
                let lift = |p: P| [p[0], p[1] - v.thick_mm - v.rib_r_mm, p[2]];
                m.add(tube(
                    lift(pt(s[0], z)),
                    lift(pt(s[1], z)),
                    v.rib_r_mm,
                    v.rib_r_mm,
                    4,
                    rib,
                    PLAIN,
                ));
            }
        }
    }
    m
}

/// The bare steel portal frames of a vault going up (the scaffolding): `count` frames along `z0..z1`, each two columns
/// from the ground to the springing `y` and the arc over `x0..x1`.
pub fn vault_ribs(
    v: &Vault,
    lod: Lod,
    (x0, x1): (i32, i32),
    (z0, z1): (i32, i32),
    (y, rise): (i32, i32),
    count: i32,
    rib: Mat,
) -> Mesh {
    let mut m = Mesh::new();
    let n = per_level(v.segs, lod).min(6);
    let r = v.rib_r_mm * 2;
    let sides = if lod.0 == 0 { 4 } else { 3 };
    for i in 0..count {
        let z = z0 + (z1 - z0) * (2 * i + 1) / (2 * count);
        for x in [x0, x1] {
            m.add(tube([x, 0, z], [x, y, z], r, r, sides, rib, PLAIN));
        }
        for k in 0..n {
            let (ua, ub) = (1000 * k / n, 1000 * (k + 1) / n);
            let p = |u: i32| [x0 + (x1 - x0) * u / 1000, y + arc_y(rise, u), z];
            m.add(tube(p(ua), p(ub), r, r, sides, rib, PLAIN));
        }
    }
    m
}

/// A roller door `w` wide and `h` high, its face at z = 0 (out towards `+z`), centred on x = 0: guide rails at the
/// sides, the roll box over the opening, the curtain of slats from the box down to `open` per mille of the height left
/// clear (alternate slats toned), a dark void behind. `skew` drops one bottom corner of the curtain (a damaged door).
pub fn roller_door(
    r: &Roller,
    lod: Lod,
    (w, h): (i32, i32),
    open: i32,
    skew: i32,
    (steel, slat, dark): (Mat, Mat, Mat),
) -> Mesh {
    let mut m = Mesh::new();
    let hw = w / 2;
    m.add(block([-hw, 0, -300], [hw, h, -260], dark, PLAIN));
    if lod.0 < 2 {
        for s in [-1, 1] {
            m.add(block(
                [s * hw - r.rail_mm / 2, 0, -20],
                [s * hw + r.rail_mm / 2, h, 60],
                steel,
                PLAIN,
            ));
        }
    }
    m.add(block(
        [-hw - r.rail_mm / 2, h - r.box_mm / 2, -40],
        [hw + r.rail_mm / 2, h + r.box_mm / 2, r.box_mm / 2],
        steel,
        PLAIN,
    ));
    let bottom = h * open / 1000;
    let slats = if lod.0 == 0 {
        ((h - bottom) / r.slat_mm).max(1)
    } else {
        1
    };
    for i in 0..slats {
        let (ya, yb) = (
            h - (h - bottom) * i / slats,
            h - (h - bottom) * (i + 1) / slats,
        );
        // The skew drops the curtain's +x side progressively towards the bottom.
        let d = |y: i32| skew * (h - y) / h.max(1);
        let tone: Tone = if i % 2 == 1 { 880 } else { PLAIN };
        let (a, b, c, e) = (
            [-hw + 40, ya, 10],
            [hw - 40, ya - d(ya), 10],
            [hw - 40, yb - d(yb), 10],
            [-hw + 40, yb, 10],
        );
        tri(&mut m, a, b, c, slat, tone, [0, 0, 1]);
        tri(&mut m, a, c, e, slat, tone, [0, 0, 1]);
    }
    m
}

/// How a stack stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackForm {
    Whole,
    /// Its top `loss` mm gone (a damaged state).
    Short(i32),
    /// Broken off at `at` mm, the rest lying on the ground towards `+x` turned by `k` sixty-fourths.
    Broken(i32, i32),
}

/// A round brick stack of radius `r` and height `h` on a plinth, a sooty band at the top (`stack.cap_mm`). Broken: a
/// stump and its top section lying on the ground.
pub fn stack(
    s: &Stack,
    lod: Lod,
    (r, h): (i32, i32),
    form: StackForm,
    (brick, soot, stone): (Mat, Mat, Mat),
) -> Mesh {
    let mut m = Mesh::new();
    let sides = per_level(s.sides, lod);
    let pr = r + r / 4;
    if lod.0 < 2 {
        m.add(block([-pr, 0, -pr], [pr, s.plinth_mm, pr], stone, PLAIN));
    }
    let top = match form {
        StackForm::Whole => h,
        StackForm::Short(loss) => h - loss,
        StackForm::Broken(at, _) => at,
    };
    let cap = if lod.0 < 2 && (form == StackForm::Whole || matches!(form, StackForm::Short(_))) {
        (top - s.cap_mm).max(s.plinth_mm)
    } else {
        top
    };
    m.add(tube(
        [0, s.plinth_mm, 0],
        [0, cap, 0],
        r,
        r * 92 / 100,
        sides,
        brick,
        PLAIN,
    ));
    if cap < top {
        m.add(tube(
            [0, cap, 0],
            [0, top, 0],
            r * 92 / 100,
            r * 90 / 100,
            sides,
            soot,
            PLAIN,
        ));
    }
    if let StackForm::Broken(at, k) = form {
        // A jagged rim: two brick teeth over the break.
        if lod.0 < 2 {
            for (a, hh) in [(0, 500), (24, 300)] {
                let p = crate::kit::on_circle(r * 9 / 10, a, 64);
                m.add(block(
                    [p[0] - 120, at, p[1] - 120],
                    [p[0] + 120, at + hh, p[1] + 120],
                    brick,
                    PLAIN,
                ));
            }
        }
        // The fallen top: lying along +x from beside the stump, a little sunk, its sooty end outermost.
        let len = h - at;
        let lie = tube(
            [pr + 200, r * 8 / 10, 0],
            [pr + 200 + len - s.cap_mm, r * 8 / 10, 0],
            r * 92 / 100,
            r * 90 / 100,
            sides,
            brick,
            PLAIN,
        )
        .with(tube(
            [pr + 200 + len - s.cap_mm, r * 8 / 10, 0],
            [pr + 200 + len, r * 8 / 10, 0],
            r * 90 / 100,
            r * 90 / 100,
            sides,
            soot,
            PLAIN,
        ));
        m.add(turned(lie, [0, 0, 0], k, 0));
    }
    m
}

/// An upright tank of radius `r`, `h` high on `legs` mm of four steel legs with a ring beam, a domed top, a filler
/// cap and (level 0) a ladder on its `+x` side and a darker stencil band at mid height. `holed` opens a dark hole in
/// its side (the broken state).
pub fn upright_tank(
    u: &Upright,
    lod: Lod,
    (r, h, legs): (i32, i32, i32),
    holed: bool,
    (paint, band, steel, dark): (Mat, Mat, Mat, Mat),
) -> Mesh {
    let mut m = Mesh::new();
    let sides = per_level(u.sides, lod);
    let l = u.leg_mm / 2;
    if lod.0 >= 2 {
        // Seen from far the four legs are one dark block under the tank.
        m.add(block(
            [-r / 2, 0, -r / 2],
            [r / 2, legs, r / 2],
            steel,
            PLAIN,
        ));
    } else {
        for (sx, sz) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            let (x, z) = (sx * r * 6 / 10, sz * r * 6 / 10);
            m.add(block([x - l, 0, z - l], [x + l, legs, z + l], steel, PLAIN));
        }
    }
    if lod.0 < 2 {
        m.add(block(
            [-r * 7 / 10, legs - 120, -r * 7 / 10],
            [r * 7 / 10, legs, r * 7 / 10],
            steel,
            PLAIN,
        ));
    }
    let body_top = legs + h;
    if lod.0 == 0 {
        let (b0, b1) = (legs + h * 45 / 100, legs + h * 55 / 100);
        m.add(tube([0, legs, 0], [0, b0, 0], r, r, sides, paint, PLAIN));
        m.add(tube(
            [0, b0, 0],
            [0, b1, 0],
            r + 6,
            r + 6,
            sides,
            band,
            PLAIN,
        ));
        m.add(tube(
            [0, b1, 0],
            [0, body_top, 0],
            r,
            r,
            sides,
            paint,
            PLAIN,
        ));
    } else {
        m.add(tube(
            [0, legs, 0],
            [0, body_top, 0],
            r,
            r,
            sides,
            paint,
            PLAIN,
        ));
    }
    m.add(tube(
        [0, body_top, 0],
        [0, body_top + u.dome_mm, 0],
        r,
        r / 5,
        sides,
        paint,
        PLAIN,
    ));
    if lod.0 < 2 {
        m.add(block(
            [-90, body_top + u.dome_mm - 40, -90],
            [90, body_top + u.dome_mm + 120, 90],
            steel,
            PLAIN,
        ));
    }
    if lod.0 == 0 {
        // The ladder: two rails and rungs up the +x side.
        let lw = u.ladder_mm / 2;
        for s in [-1, 1] {
            m.add(block(
                [r + 60, 200, s * lw - 25],
                [r + 110, body_top + 200, s * lw + 25],
                steel,
                PLAIN,
            ));
        }
        let mut y = 500;
        while y < body_top {
            m.add(block([r + 60, y, -lw], [r + 110, y + 40, lw], steel, PLAIN));
            y += 400;
        }
    }
    if holed {
        let y = legs + h * 6 / 10;
        m.add(block(
            [-r * 3 / 10, y - 450, r - 40],
            [r * 3 / 10, y + 350, r + 20],
            dark,
            PLAIN,
        ));
    }
    m
}

/// A pipe run through `pts` (right-angle bends), flanges at the joints (level 0); none at level 2.
pub fn pipe_run(p: &Pipe, lod: Lod, pts: &[P], mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    if lod.0 >= 2 {
        return m;
    }
    let sides = if lod.0 == 0 { 8 } else { 4 };
    for w in pts.windows(2) {
        m.add(tube(w[0], w[1], p.r_mm, p.r_mm, sides, mat, PLAIN));
    }
    if lod.0 == 0 {
        for &q in &pts[1..pts.len().saturating_sub(1)] {
            let f = p.flange_mm;
            m.add(block(
                [q[0] - f, q[1] - f, q[2] - f],
                [q[0] + f, q[1] + f, q[2] + f],
                mat,
                PLAIN,
            ));
        }
    }
    m
}

/// A hoist beam sticking `out` mm from a wall face (z = 0) at height `y`: an I-beam (top and bottom flange and a web),
/// a trolley, a chain and a hook (level 0 and 1); level 2 the beam only.
pub fn hoist_beam(hb: &Hoist, lod: Lod, out: i32, y: i32, steel: Mat) -> Mesh {
    let mut m = Mesh::new();
    let (w, h) = hb.beam_mm;
    if lod.0 >= 2 {
        m.add(block([-w / 2, y - h, -200], [w / 2, y, out], steel, PLAIN));
        return m;
    }
    m.add(block([-w / 2, y - 30, -200], [w / 2, y, out], steel, PLAIN));
    m.add(block(
        [-w / 2, y - h, -200],
        [w / 2, y - h + 30, out],
        steel,
        PLAIN,
    ));
    m.add(block(
        [-20, y - h + 30, -200],
        [20, y - 30, out],
        steel,
        PLAIN,
    ));
    let tz = out - 500;
    m.add(block(
        [-w / 2 - 40, y - h - 160, tz - 150],
        [w / 2 + 40, y - h, tz + 150],
        steel,
        PLAIN,
    ));
    let bottom = y - h - 160 - hb.chain_mm;
    m.add(tube(
        [0, y - h - 160, tz],
        [0, bottom, tz],
        18,
        18,
        4,
        steel,
        PLAIN,
    ));
    let k = hb.hook_mm / 2;
    m.add(block(
        [-k, bottom - hb.hook_mm, tz - 40],
        [k, bottom, tz + 40],
        steel,
        PLAIN,
    ));
    m
}

/// A flag on a pole: the pole (timber, `pole_mm` high) and the cloth hanging from its top towards `+x` in `folds`
/// folds (each fold out and back by `fold_mm`), sagging at the fly end. Returns (pole, cloth): the cloth is the team
/// candidate. `burnt` keeps only the hoist half of the cloth (a torn flag).
pub fn flag_pole(f: &Flag, lod: Lod, torn: bool, (timber, cloth): (Mat, Mat)) -> (Mesh, Mesh) {
    let mut pole = Mesh::new();
    pole.add(tube(
        [0, 0, 0],
        [0, f.pole_mm, 0],
        f.pole_r_mm,
        f.pole_r_mm * 7 / 10,
        if lod.0 == 0 { 6 } else { 4 },
        timber,
        PLAIN,
    ));
    pole.add(block(
        [-f.pole_r_mm - 20, f.pole_mm, -f.pole_r_mm - 20],
        [f.pole_r_mm + 20, f.pole_mm + 60, f.pole_r_mm + 20],
        timber,
        PLAIN,
    ));
    let (w, drop) = f.cloth_mm;
    let w = if torn { w / 2 } else { w };
    let strips = if lod.0 == 0 { 2 * f.folds + 1 } else { 1 };
    let mut c = Mesh::new();
    let top = f.pole_mm - 40;
    for i in 0..strips {
        let (xa, xb) = (
            f.pole_r_mm + w * i / strips,
            f.pole_r_mm + w * (i + 1) / strips,
        );
        let z = |j: i32| if j % 2 == 1 { f.fold_mm } else { 0 };
        let sag = |x: i32| drop / 8 * (x - f.pole_r_mm) / w.max(1);
        let q = [
            [xa, top - sag(xa), z(i)],
            [xb, top - sag(xb), z(i + 1)],
            [xb, top - drop - sag(xb), z(i + 1)],
            [xa, top - drop - sag(xa), z(i)],
        ];
        tri(&mut c, q[0], q[1], q[2], cloth, PLAIN, [0, 0, 1]);
        tri(&mut c, q[0], q[2], q[3], cloth, PLAIN, [0, 0, 1]);
        tri(&mut c, q[0], q[2], q[1], cloth, PLAIN, [0, 0, -1]);
        tri(&mut c, q[0], q[3], q[2], cloth, PLAIN, [0, 0, -1]);
    }
    (pole, c)
}

/// A ring of sandbags of radius `r` round `(0, 0)`, `ring.runs` straight runs of `ring.courses` courses round the
/// circle with a gap of `gap` sixty-fourths facing `+z` (the gun's opening); level 2 half the runs.
pub fn sandbag_ring(k: &ArchConfig, rg: &Ring, lod: Lod, r: i32, gap: i32) -> Mesh {
    let mut m = Mesh::new();
    let runs = if lod.0 >= 2 {
        (rg.runs / 2).max(3)
    } else {
        rg.runs
    };
    // The arc goes from the gap's edge round the back to its other edge (angles in sixty-fourths, 16 = +z).
    let span = 64 - gap;
    let start = 16 + gap / 2;
    let chord = (i64::from(r) * 2 * 314 * i64::from(span) / 64 / 100 / i64::from(runs)) as i32;
    for i in 0..runs {
        let a = start + span * (2 * i + 1) / (2 * runs);
        let p = crate::kit::on_circle(r, a, 64);
        // A run lies along x; turned so it is tangent to the circle at angle a.
        let run = sandbag_run(k, lod, chord.max(400), rg.courses);
        m.add(turned(run, [0, 0, 0], -a + 16, 0).moved([p[0], 0, p[1]]));
    }
    m
}

/// A duckboard walk `len` long along x, centred: two runners and slats (level 0), one plank top (level 1), nothing at
/// level 2.
pub fn duckboard(d: &Duck, lod: Lod, len: i32, mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    let (hl, hw) = (len / 2, d.w_mm / 2);
    match lod.0 {
        0 => {
            for s in [-1, 1] {
                m.add(block(
                    [-hl, 0, s * hw * 7 / 10 - 40],
                    [hl, 70, s * hw * 7 / 10 + 40],
                    mat,
                    PLAIN,
                ));
            }
            let n = (len / d.slat_mm).max(1);
            for i in 0..n {
                let x = -hl + len * i / n + 30;
                m.add(block(
                    [x, 70, -hw],
                    [x + d.slat_mm - 70, 100, hw],
                    mat,
                    PLAIN,
                ));
            }
        }
        1 => {
            m.add(block([-hl, 0, -hw], [hl, 100, hw], mat, PLAIN));
        }
        _ => {}
    }
    m
}

/// A wire sagging `wire.sag_mm` from `a` to `b`: a flat ribbon `wire.w_mm` wide (both sides), level 0 only.
pub fn wire(w: &Wire, lod: Lod, a: P, b: P, mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    if lod.0 > 0 {
        return m;
    }
    let n = w.segs.max(1);
    let p = |i: i32| {
        let s = 4 * i * (n - i) * w.sag_mm / (n * n);
        [
            a[0] + (b[0] - a[0]) * i / n,
            a[1] + (b[1] - a[1]) * i / n - s,
            a[2] + (b[2] - a[2]) * i / n,
        ]
    };
    for i in 0..n {
        let (q0, q1) = (p(i), p(i + 1));
        let up = |q: P| [q[0], q[1] + w.w_mm, q[2]];
        let side = [i64::from(q1[2] - q0[2]), 0, -i64::from(q1[0] - q0[0])];
        tri(&mut m, q0, q1, up(q1), mat, PLAIN, side);
        tri(&mut m, q0, up(q1), up(q0), mat, PLAIN, side);
        let back = [-side[0], 0, -side[2]];
        tri(&mut m, q0, up(q1), q1, mat, PLAIN, back);
        tri(&mut m, q0, up(q0), up(q1), mat, PLAIN, back);
    }
    m
}

/// A flat quad `lift` mm over `y` from `(x0, z0)` to `(x1, z1)` in `mat` and `tone`: a rut, a joint, a stain, a mud
/// patch.
pub fn flat(r: (i32, i32, i32, i32), y: i32, mat: Mat, tone: Tone) -> Mesh {
    let mut m = Mesh::new();
    let (x0, z0, x1, z1) = (r.0.min(r.2), r.1.min(r.3), r.0.max(r.2), r.1.max(r.3));
    tri(
        &mut m,
        [x0, y, z0],
        [x1, y, z1],
        [x1, y, z0],
        mat,
        tone,
        [0, 1, 0],
    );
    tri(
        &mut m,
        [x0, y, z0],
        [x0, y, z1],
        [x1, y, z1],
        mat,
        tone,
        [0, 1, 0],
    );
    m
}

/// An irregular flat stain of radius `r` round `(x, z)` (eight hashed corners), `y` high.
pub fn stain(x: i32, z: i32, r: i32, y: i32, (mat, tone): (Mat, Tone), seed: u32) -> Mesh {
    let mut m = Mesh::new();
    let pts: Vec<P> = (0..8)
        .map(|i| {
            let rr = r * (600 + crate::stages::hash(seed.wrapping_add(i)) as i32 * 2 / 5) / 1000;
            let p = crate::kit::on_circle(rr, i as i32 * 8, 64);
            [x + p[0], y, z + p[1]]
        })
        .collect();
    for i in 0..8 {
        tri(
            &mut m,
            [x, y, z],
            pts[i],
            pts[(i + 1) % 8],
            mat,
            tone,
            [0, 1, 0],
        );
    }
    m
}

/// A worn earth edge over the apron border `a -> b` (along x or z): flat quads from `inward` mm onto the apron down
/// to the ground `outward` mm past it, every run a little different (hashed), gaps between (the construction
/// center's, shared since WP11.12l-3).
pub fn dirt(
    a: (i32, i32),
    b: (i32, i32),
    out: (i32, i32),
    (inward, outward): (i32, i32),
    y: i32,
    mat: Mat,
    seed: u32,
) -> Mesh {
    let mut m = Mesh::new();
    let len = (b.0 - a.0).abs() + (b.1 - a.1).abs();
    let (dx, dz) = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
    let mut at = 0;
    let mut i = 0u32;
    while at < len {
        let h = crate::stages::hash(seed.wrapping_add(i)) as i32;
        let run = (1400 + h * 2).min(len - at);
        let (i0, o0) = (
            inward * (500 + h / 2) / 1000,
            outward * (600 + h * 2 / 5) / 1000,
        );
        let p = |t: i32, d: i32, yy: i32| [a.0 + dx * t + out.0 * d, yy, a.1 + dz * t + out.1 * d];
        // Flat on the apron to just past its edge, then down to the ground.
        let (i1, o1) = (i0 * 7 / 10, o0 * 8 / 10);
        m.face(
            &[
                p(at, -i0, y + 8),
                p(at + run, -i1, y + 8),
                p(at + run, 60, y + 8),
                p(at, 60, y + 8),
            ],
            mat,
            [0, 1, 0],
        );
        m.face(
            &[
                p(at, 60, y + 8),
                p(at + run, 60, y + 8),
                p(at + run, o1, 6),
                p(at, o0, 6),
            ],
            mat,
            [0, 1, 0],
        );
        at += run + 60 + h / 8;
        i += 1;
    }
    m
}

/// A stack of `n` logs along x, `len` long (firewood), in two rows; level 2 one block.
pub fn log_stack(lod: Lod, len: i32, n: i32, mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    let r = 90;
    if lod.0 >= 2 {
        m.add(block(
            [-len / 2, 0, -2 * r],
            [len / 2, 3 * r, 2 * r],
            mat,
            PLAIN,
        ));
        return m;
    }
    let sides = if lod.0 == 0 { 6 } else { 4 };
    for i in 0..n {
        let row = i % 3;
        let lay = i / 3;
        let (y, z) = (r + lay * r * 17 / 10, (row - 1) * r * 2 + (lay % 2) * r);
        m.add(tube(
            [-len / 2, y, z],
            [len / 2, y, z],
            r,
            r,
            sides,
            mat,
            PLAIN,
        ));
    }
    m
}
