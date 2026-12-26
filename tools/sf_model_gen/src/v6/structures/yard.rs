//! The shared yard pieces of the vehicle factory and the barracks (WP11.12l-3), built once for every structure that
//! needs them: a corrugated barrel vault (whole with holes, or its bare steel ribs for the scaffolding), a roller door,
//! a round brick stack (whole, short, broken with its top lying), an upright tank on legs, a pipe run, a hoist beam, a
//! flag on a pole (the default team carrier), a ring of sandbags, a duckboard walk, a sagging wire, ruts and stains on
//! an apron and a worn earth edge; since WP11.12l-4 the refinery's silo, belt conveyor, crusher and dumping hopper with
//! its dock ramp (shared with the ore silo to come). Same rules as [`super::pieces`]: a function of the config and a [`Lod`], kit
//! materials only, a coarser form at every level. Every number is the `yard` section of
//! `assets/design/structures_v6.ron` or an argument from a recipe's own block.

use crate::kit::{Lod, Mat, Mesh, P, PLAIN, Tone};
use crate::v6::kit::arch_config::ArchConfig;
use crate::v6::kit::props::sandbag_run;
use crate::v6::props::geo::{block, tri, tube, turned};

use super::config::{
    Conveyor, Crusher, Duck, Flag, Hoist, Hopper, Pipe, Ring, Roller, Silo, Stack, Upright, Vault,
    Wire,
};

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

/// The inner faces of a vault's brick gables (`vault_roof` draws them from outside only): a building broken open shows
/// them.
pub fn gable_backs(
    v: &Vault,
    lod: Lod,
    (x0, x1): (i32, i32),
    (z0, z1): (i32, i32),
    (y, rise): (i32, i32),
    gable: Mat,
) -> Mesh {
    let mut m = Mesh::new();
    let n = per_level(v.segs, lod);
    for (z, o) in [(z0, 1i64), (z1, -1)] {
        let arc = |i: i32| {
            let u = 1000 * i / n;
            [x0 + (x1 - x0) * u / 1000, y + arc_y(rise, u), z]
        };
        let pts: Vec<P> = (0..=n).map(arc).collect();
        m.face(&pts, gable, [0, 0, o]);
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

/// How a silo stands (WP11.12l-4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiloForm {
    Whole,
    /// Torn open: only this share (per mille) of the cylinder stands, its rim jagged, no cone, dark inside.
    Torn(i32),
    /// Going up (the scaffolding): legs, the ring beam and bare staves with two hoops.
    Staves,
}

/// A silo of radius `r`, a cylinder `h` high on `legs` mm of legs with a ring beam, a cone roof `cone` high
/// overhanging by a tenth of the radius, a darker band at mid height and (level 0, `ladder`) a caged ladder up its `+z`
/// side. `holes` are dark tears in its side (angle in sixty-fourths from `+x`, height of the middle, width, height).
#[allow(clippy::too_many_arguments)]
pub fn silo(
    s: &Silo,
    lod: Lod,
    (r, h, legs, cone): (i32, i32, i32, i32),
    form: SiloForm,
    ladder: bool,
    holes: &[(i32, i32, i32, i32)],
    (paint, band, steel, dark): (Mat, Mat, Mat, Mat),
) -> Mesh {
    let mut m = Mesh::new();
    let sides = per_level(s.sides, lod);
    let l = s.leg_mm / 2;
    // Seen from far the legs are one dark block and the ring beam goes; at level 1 four legs.
    let n = match lod.0 {
        0 => s.legs.max(3),
        1 => 4,
        _ => 0,
    };
    if n == 0 {
        m.add(block(
            [-r / 2, 0, -r / 2],
            [r / 2, legs, r / 2],
            steel,
            PLAIN,
        ));
    }
    for i in 0..n {
        let p = crate::kit::on_circle(r * 8 / 10, i * 64 / n + 64 / (2 * n), 64);
        m.add(block(
            [p[0] - l, 0, p[1] - l],
            [p[0] + l, legs, p[1] + l],
            steel,
            PLAIN,
        ));
    }
    if lod.0 < 2 {
        m.add(tube(
            [0, legs - s.ring_mm, 0],
            [0, legs, 0],
            r + 40,
            r + 40,
            sides,
            steel,
            PLAIN,
        ));
    }
    if form == SiloForm::Staves {
        let top = legs + h * s.staves_permille / 1000;
        let staves = match lod.0 {
            0 => s.staves,
            1 => s.staves / 2,
            _ => 4,
        };
        for i in 0..staves.max(4) {
            let p = crate::kit::on_circle(r, i * 64 / staves.max(4), 64);
            m.add(block(
                [p[0] - 40, legs, p[1] - 40],
                [p[0] + 40, top, p[1] + 40],
                steel,
                PLAIN,
            ));
        }
        for y in [(legs + top) / 2, top].into_iter().filter(|_| lod.0 < 2) {
            // Down from the top: the open end up, so a hoop is a ring, not a lid.
            m.add(tube(
                [0, y, 0],
                [0, y - 80, 0],
                r + 30,
                r + 30,
                sides,
                steel,
                PLAIN,
            ));
        }
        return m;
    }
    let top = match form {
        SiloForm::Torn(keep) => legs + h * keep / 1000,
        _ => legs + h,
    };
    if lod.0 == 0 && form == SiloForm::Whole {
        let (b0, b1) = (legs + h * 45 / 100, legs + h * 52 / 100);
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
        m.add(tube([0, b1, 0], [0, top, 0], r, r, sides, paint, PLAIN));
    } else if let SiloForm::Torn(_) = form {
        m.add(torn_rim(s, lod, r, legs, top, (paint, dark)));
    } else {
        m.add(tube([0, legs, 0], [0, top, 0], r, r, sides, paint, PLAIN));
    }
    if form == SiloForm::Whole {
        m.add(tube(
            [0, top, 0],
            [0, top + cone, 0],
            r + r / 10,
            r / 6,
            sides,
            paint,
            PLAIN,
        ));
        if lod.0 < 2 {
            m.add(block(
                [-140, top + cone - 40, -140],
                [140, top + cone + 160, 140],
                steel,
                PLAIN,
            ));
        }
    }
    for &(a, y, w, hh) in holes.iter().filter(|_| lod.0 < 2) {
        let c = crate::kit::on_circle(r + 12, a, 64);
        let t = crate::kit::on_circle(w / 2, a + 16, 64);
        let q = [
            [c[0] - t[0], legs + y - hh / 2, c[1] - t[1]],
            [c[0] + t[0], legs + y - hh / 2, c[1] + t[1]],
            [c[0] + t[0], legs + y + hh / 2, c[1] + t[1]],
            [c[0] - t[0], legs + y + hh / 2, c[1] - t[1]],
        ];
        m.face(&q, dark, [i64::from(c[0]), 0, i64::from(c[1])]);
    }
    if ladder && lod.0 == 0 {
        let lw = s.ladder_mm / 2;
        // At +z, where the rim's line starts: a torn silo's ladder ends where its wall does.
        let end = if matches!(form, SiloForm::Torn(_)) {
            rim_line(s, lod, r, top, torn_depth(s, legs, top).0)[0].1
        } else {
            top + 300
        };
        for sx in [-1, 1] {
            m.add(block(
                [sx * lw - 25, 300, r + 60],
                [sx * lw + 25, end, r + 110],
                steel,
                PLAIN,
            ));
        }
        let mut y = 600;
        while y < top.min(end - 40) {
            m.add(block([-lw, y, r + 60], [lw, y + 40, r + 110], steel, PLAIN));
            y += 450;
        }
    }
    m
}

/// How deep the rim of a torn silo dips under its kept top, and how far under that its dark floor lies.
fn torn_depth(s: &Silo, legs: i32, top: i32) -> (i32, i32) {
    let dip = s.rim.dip_mm.min((top - legs) / 2);
    (dip, s.rim.inner_mm.min((top - dip - legs) / 2))
}

/// The height of the floor inside a silo of height `h` on legs of `legs` torn off at the share `keep` of its height.
pub fn torn_floor(s: &Silo, h: i32, legs: i32, keep: i32) -> i32 {
    let top = legs + h * keep / 1000;
    let (dip, inner) = torn_depth(s, legs, top);
    top - dip - inner
}

/// The rim of a torn silo from corner to corner round it: how far along (1000 a side of the cylinder) and how high.
/// `teeth` uneven teeth (half as many from far) stand up to `tooth_mm` over the kept `top`, and on one side the rim
/// falls by up to `dip`.
fn rim_line(s: &Silo, lod: Lod, r: i32, top: i32, dip: i32) -> Vec<(i32, i32)> {
    let rim = &s.rim;
    let sides = per_level(s.sides, lod) as i32;
    let round = 1000 * sides;
    let teeth = (if lod.0 == 0 { s.teeth } else { s.teeth / 2 }).max(3);
    let rnd = |i: i32, salt: u32| crate::stages::hash(r as u32 * 31 + i as u32 * 7 + salt) as i32;
    // Every tooth has its own width; its tip stands off its middle.
    let widths: Vec<i32> = (0..teeth)
        .map(|i| rim.narrow_permille + rnd(i, 1))
        .collect();
    let all: i32 = widths.iter().sum();
    let fall = |at: i32| {
        let far = (at * 64 / round + 16 - rim.dip_at).rem_euclid(64);
        let far = far.min(64 - far);
        // Its full depth over the inner half, up to nothing at the ends.
        dip * (2 * (rim.dip_half - far)).clamp(0, rim.dip_half) / rim.dip_half
    };
    let (lo, hi) = rim.tooth_permille;
    let mut line: Vec<(i32, i32)> = Vec::new();
    let mut from = 0;
    for (i, w) in (0..).zip(&widths) {
        let w = w * round / all;
        let tip = from + w * (200 + rnd(i, 2) * 6 / 10) / 1000;
        line.push((
            from,
            top - fall(from) + s.tooth_mm * rnd(i, 3) / 1000 * lo / 1000,
        ));
        let high = lo + (hi - lo) * rnd(i, 4) / 1000;
        line.push((tip, top - fall(tip) + s.tooth_mm * high / 1000));
        from += w;
    }
    // The corners of the cylinder lie on the line too, so the rim follows its sides.
    let teeth = line.clone();
    let height = |at: i32| {
        let next = teeth.iter().position(|p| p.0 > at).unwrap_or(teeth.len());
        let (a, b) = (teeth[next - 1], teeth[next % teeth.len()]);
        let to = if next == teeth.len() { round } else { b.0 };
        a.1 + (b.1 - a.1) * (at - a.0) / (to - a.0).max(1)
    };
    for corner in (0..round).step_by(1000) {
        if teeth.iter().all(|p| p.0 != corner) {
            line.push((corner, height(corner)));
        }
    }
    line.sort_unstable();
    line
}

/// What stands of a torn silo between `legs` and its rim: the wall outside and, over its dark floor, inside. From far
/// (level 2) it ends level.
fn torn_rim(s: &Silo, lod: Lod, r: i32, legs: i32, top: i32, (paint, dark): (Mat, Mat)) -> Mesh {
    let mut m = Mesh::new();
    let (dip, inner) = torn_depth(s, legs, top);
    let sides = per_level(s.sides, lod) as i32;
    let foot = if lod.0 < 2 { top - dip } else { top };
    // Open at the top (the tube's open end), closed below.
    m.add(tube(
        [0, foot, 0],
        [0, legs, 0],
        r,
        r,
        sides as u32,
        paint,
        PLAIN,
    ));
    let corner = |i: i32, r: i32| crate::kit::on_circle(r, (i % sides) * 64 / sides + 16, 64);
    let thin = s.rim.thick_mm;
    let floor = foot - inner;
    let ring: Vec<P> = (0..sides)
        .map(|i| {
            let p = corner(i, r - thin);
            [p[0], floor, p[1]]
        })
        .collect();
    m.face(&ring, dark, [0, 1, 0]);
    if lod.0 >= 2 {
        return m;
    }
    // A point of the wall, `at` along it.
    let on = |at: i32, r: i32, y: i32| {
        let (a, b) = (corner(at / 1000, r), corner(at / 1000 + 1, r));
        let t = at % 1000;
        let k = |i: usize| a[i] + (b[i] - a[i]) * t / 1000;
        [k(0), y, k(1)]
    };
    let line = rim_line(s, lod, r, top, dip);
    for (i, &(a, ya)) in line.iter().enumerate() {
        let (b, yb) = line
            .get(i + 1)
            .copied()
            .unwrap_or((1000 * sides, line[0].1));
        let (p, q) = (on(a, r, ya), on(b, r, yb));
        let out = [i64::from(p[0] + q[0]), 0, i64::from(p[2] + q[2])];
        m.face(&[p, q, on(b, r, foot), on(a, r, foot)], paint, out);
        let low = [on(b, r - thin, floor), on(a, r - thin, floor)];
        m.face(&[p, q, low[0], low[1]], paint, out.map(|v| -v));
    }
    m
}

/// The worn team ring at the foot of a silo's cone: `segs` pieces round it, every other one painted, `w` mm in from the
/// eave, lifted `lift` over the cone. Always drawn on the level-0 cone (`sides.0`), so a coarser cone lies under it and
/// the team charts are the same at every level. One team candidate (its pieces never touch).
pub fn cone_band(
    s: &Silo,
    (r, top, cone): (i32, i32, i32),
    (w, segs, lift): (i32, i32, i32),
    team: Mat,
) -> Mesh {
    let mut m = Mesh::new();
    let r0 = r + r / 10;
    let tip = r / 6;
    let y_at = |rho: i32| top + cone * (r0 - rho) / (r0 - tip).max(1) + lift;
    let sides = s.sides.0 as i32;
    let segs = segs.max(2);
    for i in (0..segs).step_by(2) {
        let (a0, a1) = (i * 64 / segs, (i + 1) * 64 / segs);
        // Corners on the cone's level-0 facets: the angles snap to its vertices.
        let snap = |a: i32| a * sides / 64 * 64 / sides;
        let (a0, a1) = (snap(a0), snap(a1).max(snap(a0) + 64 / sides));
        let p = |a: i32, rho: i32| {
            let c = crate::kit::on_circle(rho, a, 64);
            [c[0], y_at(rho), c[1]]
        };
        let ri = r0 - w;
        let mid = crate::kit::on_circle(1000, (a0 + a1) / 2, 64);
        let out = [
            i64::from(mid[0]) * i64::from(cone),
            i64::from(r0 - tip) * 1000,
            i64::from(mid[1]) * i64::from(cone),
        ];
        let mut a = a0;
        while a < a1 {
            let b = (a + 64 / sides).min(a1);
            m.face(&[p(a, r0), p(b, r0), p(b, ri), p(a, ri)], team, out);
            a = b;
        }
    }
    m
}

/// How a conveyor stands (WP11.12l-4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Belt {
    Whole,
    /// The belt torn loose and hanging under the truss.
    Hanging,
    /// Collapsed: the truss kept to this share of its run (per mille from the low end), the rest bent down to the
    /// ground.
    Fallen(i32),
}

/// One straight box truss from `a` to `b` (its top chords `w` apart across x, the bottom chords `depth` under them),
/// verticals and diagonals every `panel_mm` (level 0), the belt on top (sagging `sag` under the truss when torn).
fn truss(c: &Conveyor, lod: Lod, a: P, b: P, sag: i32, (steel, belt): (Mat, Mat)) -> Mesh {
    let mut m = Mesh::new();
    let hw = c.w_mm / 2;
    let off = |p: P, dx: i32, dy: i32| [p[0] + dx, p[1] + dy, p[2]];
    let sides = if lod.0 == 0 { 4 } else { 3 };
    let chords: &[(i32, i32)] = if lod.0 >= 2 {
        &[(-1, 0), (1, 0)]
    } else {
        &[(-1, 0), (1, 0), (-1, 1), (1, 1)]
    };
    for &(sx, low) in chords {
        let (dx, dy) = (sx * hw, -low * c.depth_mm);
        m.add(tube(
            off(a, dx, dy),
            off(b, dx, dy),
            c.chord_mm,
            c.chord_mm,
            sides,
            steel,
            PLAIN,
        ));
    }
    let len = {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let l2 = i64::from(d[0]).pow(2) + i64::from(d[1]).pow(2) + i64::from(d[2]).pow(2);
        l2.isqrt() as i32
    };
    let at = |t: i32| {
        [
            a[0] + (b[0] - a[0]) * t / 1000,
            a[1] + (b[1] - a[1]) * t / 1000,
            a[2] + (b[2] - a[2]) * t / 1000,
        ]
    };
    if lod.0 == 0 {
        let panels = (len / c.panel_mm).max(1);
        for i in 0..=panels {
            let p = at(1000 * i / panels);
            for sx in [-1, 1] {
                m.add(tube(
                    off(p, sx * hw, -c.depth_mm),
                    off(p, sx * hw, 0),
                    c.chord_mm * 6 / 10,
                    c.chord_mm * 6 / 10,
                    3,
                    steel,
                    PLAIN,
                ));
                if i < panels {
                    let q = at(1000 * (i + 1) / panels);
                    m.add(tube(
                        off(p, sx * hw, -c.depth_mm),
                        off(q, sx * hw, 0),
                        c.chord_mm * 6 / 10,
                        c.chord_mm * 6 / 10,
                        3,
                        steel,
                        PLAIN,
                    ));
                }
            }
        }
    }
    // The belt: strips between the top chords (or hanging under the truss), toned like rubber.
    let n = if lod.0 == 0 { 6 } else { 2 };
    let bw = hw * 8 / 10;
    for i in 0..n {
        let (ta, tb) = (1000 * i / n, 1000 * (i + 1) / n);
        let drop = |t: i32| sag * 4 * t / 1000 * (1000 - t) / 1000;
        let (pa, pb) = (at(ta), at(tb));
        let (ya, yb) = (pa[1] + 40 - drop(ta), pb[1] + 40 - drop(tb));
        let q = [
            [pa[0] - bw, ya, pa[2]],
            [pa[0] + bw, ya, pa[2]],
            [pb[0] + bw, yb, pb[2]],
            [pb[0] - bw, yb, pb[2]],
        ];
        let up = [
            0,
            i64::from((pb[2] - pa[2]).abs()),
            i64::from(ya - yb) * (pb[2] - pa[2]).signum() as i64,
        ];
        let up = if up == [0, 0, 0] { [0, 1, 0] } else { up };
        m.face(&q, belt, up);
        m.face(&q, belt, [-up[0], -up[1], -up[2]]);
    }
    m
}

/// A belt conveyor in a box truss from `a` (the low end, at the crusher) to `b` (the high end, at the silos), on a
/// trestle at its middle (level 0 and 1). The run lies in a plane of constant x.
pub fn conveyor(c: &Conveyor, lod: Lod, a: P, b: P, form: Belt, (steel, belt): (Mat, Mat)) -> Mesh {
    let mut m = Mesh::new();
    match form {
        Belt::Whole | Belt::Hanging => {
            let sag = if form == Belt::Hanging { c.sag_mm } else { 0 };
            m.add(truss(c, lod, a, b, sag, (steel, belt)));
            if lod.0 < 2 {
                let mid = [
                    (a[0] + b[0]) / 2,
                    (a[1] + b[1]) / 2 - c.depth_mm,
                    (a[2] + b[2]) / 2,
                ];
                let hw = c.w_mm / 2;
                for sx in [-1, 1] {
                    m.add(tube(
                        [mid[0] + sx * (hw + 500), 0, mid[2]],
                        [mid[0] + sx * hw, mid[1], mid[2]],
                        c.chord_mm * 3 / 2,
                        c.chord_mm * 3 / 2,
                        4,
                        steel,
                        PLAIN,
                    ));
                }
            }
        }
        Belt::Fallen(keep) => {
            let k = [
                a[0] + (b[0] - a[0]) * keep / 1000,
                a[1] + (b[1] - a[1]) * keep / 1000,
                a[2] + (b[2] - a[2]) * keep / 1000,
            ];
            let end = [b[0], c.depth_mm + c.chord_mm, b[2]];
            m.add(truss(c, lod, a, k, 0, (steel, belt)));
            m.add(truss(c, lod, k, end, c.sag_mm / 2, (steel, belt)));
        }
    }
    m
}

/// A crusher: a steel frame (`frame_mm` wide along x, deep along z, high) on `post_mm` posts, the drum across it along
/// z, the flywheel on its `+z` end, the motor beside it on `+x` and a feed chute on top (level 0). `bare`: the frame
/// only (going up).
pub fn crusher(c: &Crusher, lod: Lod, bare: bool, (steel, drum, dark): (Mat, Mat, Mat)) -> Mesh {
    let mut m = Mesh::new();
    let (w, d, h) = c.frame_mm;
    let (hw, hd, p) = (w / 2, d / 2, c.post_mm / 2);
    if lod.0 >= 2 {
        // Seen from far: the frame's two side beams on a low plinth and the drum.
        m.add(block([-hw, 0, -hd], [hw, h / 3, hd], steel, PLAIN));
        if !bare {
            let (r, len) = c.drum_mm;
            m.add(tube(
                [0, h * 55 / 100, -len / 2],
                [0, h * 55 / 100, len / 2],
                r,
                r,
                6,
                drum,
                PLAIN,
            ));
        }
        return m;
    }
    for (sx, sz) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let (x, z) = (sx * (hw - p), sz * (hd - p));
        m.add(block([x - p, 0, z - p], [x + p, h, z + p], steel, PLAIN));
    }
    for sx in [-1, 1] {
        let x = sx * (hw - p);
        m.add(block([x - p, h - 2 * p, -hd], [x + p, h, hd], steel, PLAIN));
    }
    if lod.0 < 2 {
        for sz in [-1, 1] {
            let z = sz * (hd - p);
            m.add(block([-hw, h - 2 * p, z - p], [hw, h, z + p], steel, PLAIN));
        }
    }
    if bare {
        return m;
    }
    let sides = match lod.0 {
        0 => 12,
        1 => 8,
        _ => 6,
    };
    let (r, len) = c.drum_mm;
    let y = h * 55 / 100;
    m.add(tube(
        [0, y, -len / 2],
        [0, y, len / 2],
        r,
        r,
        sides,
        drum,
        PLAIN,
    ));
    let (wr, wt) = c.wheel_mm;
    m.add(tube(
        [0, y, len / 2 + 60],
        [0, y, len / 2 + 60 + wt],
        wr,
        wr,
        sides,
        steel,
        PLAIN,
    ));
    let (mw, mh, md) = c.motor_mm;
    m.add(block(
        [hw + 100, 0, len / 2 - md],
        [hw + 100 + mw, mh, len / 2],
        drum,
        PLAIN,
    ));
    if lod.0 == 0 {
        // The feed chute: a box opening upward over the drum, dark inside.
        m.add(block(
            [-r * 6 / 10, h, -r * 6 / 10],
            [r * 6 / 10, h + 500, -r * 4 / 10],
            steel,
            PLAIN,
        ));
        m.add(block(
            [-r * 6 / 10, h, r * 4 / 10],
            [r * 6 / 10, h + 500, r * 6 / 10],
            steel,
            PLAIN,
        ));
        m.add(block(
            [-r * 4 / 10, h + 10, -r * 4 / 10],
            [r * 4 / 10, h + 30, r * 4 / 10],
            dark,
            PLAIN,
        ));
    }
    m
}

/// A dumping hopper over `x0..x1`, `z0..z1`, `h` high (concrete walls `wall_mm` thick, the `+x` wall low, `lip_mm` over the ramp: the lip the
/// harvester tips over), ore in it, a corrugated roof over the `-x` share `roof` per mille on two posts, and the steel
/// dock ramp from the lip (`top` high, `w` wide, centred on z) down to the ground at `end_x`, with side rails, cross
/// ribs (level 0) and ore spilt on it. Returns the hopper and the roof's front edge strip `band` deep (its team
/// candidate).
#[allow(clippy::too_many_arguments)]
pub fn hopper_ramp(
    hp: &Hopper,
    lod: Lod,
    ((x0, x1), (z0, z1), h): ((i32, i32), (i32, i32), i32),
    (top, w, end_x): (i32, i32, i32),
    (roof, band): (i32, i32),
    (concrete, dark, steel, corr, ore): (Mat, Mat, Mat, Mat, Mat),
    team: Mat,
) -> (Mesh, Mesh) {
    let mut m = Mesh::new();
    let t = hp.wall_mm;
    m.add(block([x0, 0, z0], [x0 + t, h, z1], concrete, PLAIN));
    m.add(block([x0, 0, z0], [x1, h, z0 + t], concrete, PLAIN));
    m.add(block([x0, 0, z1 - t], [x1, h, z1], concrete, PLAIN));
    m.add(block(
        [x1 - t, 0, z0],
        [x1, top + hp.lip_mm, z1],
        concrete,
        PLAIN,
    ));
    // The ore in the pit, heaped towards the lip, the pit dark round it.
    if lod.0 < 2 {
        m.add(block(
            [x0 + t, 0, z0 + t],
            [x1 - t, h * 4 / 10, z1 - t],
            dark,
            PLAIN,
        ));
    }
    let ore_y = h * 4 / 10;
    let (cx, cz) = ((x0 + x1) / 2, (z0 + z1) / 2);
    m.face(
        &[
            [x0 + t, ore_y + 20, z0 + t],
            [x1 - t, ore_y + 20, z0 + t],
            [x1 - t, ore_y + 20, z1 - t],
            [x0 + t, ore_y + 20, z1 - t],
        ],
        ore,
        [0, 1, 0],
    );
    if lod.0 < 2 {
        let n = if lod.0 == 0 { 7 } else { 3 };
        for i in 0..n {
            let hsh = crate::stages::hash(211 + i as u32) as i32;
            let x = x0 + t + 300 + (x1 - x0 - 2 * t - 600) * hsh / 1000;
            let z = z0
                + t
                + 300
                + (z1 - z0 - 2 * t - 600) * crate::stages::hash(307 + i as u32) as i32 / 1000;
            m.add(crate::stages::chunk(
                [x, ore_y, z],
                260 + hsh / 4,
                220,
                13 + i as u32,
                ore,
                lod,
            ));
        }
    }
    // The ramp: a plate from the lip down to the ground, its side rails and ribs.
    let (za, zb) = (cz - w / 2, cz + w / 2);
    let slope = |x: i32| top * (end_x - x) / (end_x - x1).max(1);
    let up = [i64::from(top), i64::from(end_x - x1), 0];
    let plate = |dy: i32| {
        [
            [x1, top + dy, za],
            [end_x, dy.max(10), za],
            [end_x, dy.max(10), zb],
            [x1, top + dy, zb],
        ]
    };
    m.face(&plate(0), steel, up);
    if lod.0 < 2 {
        for z in [za, zb] {
            m.add(tube(
                [x1, top + hp.rail_mm, z],
                [end_x - 60, hp.rail_mm, z],
                40,
                40,
                4,
                steel,
                PLAIN,
            ));
            m.face(
                &[[x1, top, z], [end_x, 0, z], [end_x, 10, z], [x1, 0, z]],
                steel,
                [0, 0, i64::from(z - cz)],
            );
        }
    }
    if lod.0 == 0 {
        let mut x = x1 + hp.rib_mm / 2;
        while x < end_x - 100 {
            m.add(block(
                [x - 30, slope(x), za + 60],
                [x + 30, slope(x) + 40, zb - 60],
                steel,
                PLAIN,
            ));
            x += hp.rib_mm;
        }
    }
    if lod.0 < 2 {
        for i in 0..hp.spill.max(0) {
            let hsh = crate::stages::hash(401 + i as u32) as i32;
            let x = x1 + 200 + (end_x - x1 - 400) * hsh / 1000;
            let z = za + 200 + (w - 400) * crate::stages::hash(503 + i as u32) as i32 / 1000;
            m.add(crate::stages::chunk(
                [x, slope(x), z],
                hp.chunk_mm,
                hp.chunk_mm * 6 / 10,
                31 + i as u32,
                ore,
                lod,
            ));
        }
    }
    // The roof over the -x share: corrugated, sloping to the front (+z), on two posts at the front corners.
    let rx1 = x0 + (x1 - x0) * roof / 1000;
    let (ry0, ry1) = (h + 1300, h + 900);
    m.add(super::construction_center::lean_to(
        (x0 - 150, rx1),
        (z0 - 150, ry0),
        (z1 + 150, ry1),
        80,
        corr,
    ));
    if lod.0 < 2 {
        for z in [z0 - 50, z1 + 50] {
            m.add(block(
                [rx1 - 160, h, z - 60],
                [rx1 - 40, h + 1100, z + 60],
                steel,
                PLAIN,
            ));
        }
    }
    let y_at = |z: i32| ry0 + (ry1 - ry0) * (z - (z0 - 150)) / (z1 - z0 + 300);
    let mut b = Mesh::new();
    let zf = z1 + 150;
    b.face(
        &[
            [x0 - 150, y_at(zf - band) + 25, zf - band],
            [rx1, y_at(zf - band) + 25, zf - band],
            [rx1, y_at(zf) + 25, zf],
            [x0 - 150, y_at(zf) + 25, zf],
        ],
        team,
        [0, i64::from(z1 - z0 + 300), i64::from(ry0 - ry1)],
    );
    let _ = cx;
    (m, b)
}

/// A worn painted ring round an upright cylinder of radius `r` (WP11.12l-5): `segs` pieces from `y0` to `y1`, every
/// other one painted, `lift` mm outside the cylinder. Drawn at sixty-fourths of a turn whatever the level, so it lies
/// outside every level's coarser cylinder and the team charts are the same at every level. One team candidate.
pub fn ring_band(r: i32, (y0, y1): (i32, i32), (segs, lift): (i32, i32), team: Mat) -> Mesh {
    let mut m = Mesh::new();
    let rr = r + lift;
    let segs = segs.max(2);
    for i in (0..segs).step_by(2) {
        let (a0, a1) = (i * 64 / segs, (i + 1) * 64 / segs);
        let mut a = a0;
        while a < a1 {
            let b = (a + 2).min(a1);
            let (p, q) = (
                crate::kit::on_circle(rr, a, 64),
                crate::kit::on_circle(rr, b, 64),
            );
            let mid = crate::kit::on_circle(1000, (a + b) / 2, 64);
            m.face(
                &[
                    [p[0], y0, p[1]],
                    [q[0], y0, q[1]],
                    [q[0], y1, q[1]],
                    [p[0], y1, p[1]],
                ],
                team,
                [i64::from(mid[0]), 0, i64::from(mid[1])],
            );
            a = b;
        }
    }
    m
}
