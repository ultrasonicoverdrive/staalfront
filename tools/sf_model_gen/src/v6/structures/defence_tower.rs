//! The defence towers and the Meridian decoy (WP11.14t1): a `1 x 1` octagonal bastion on a slab with buttresses,
//! sandbags, a ladder and a firing slit, topped by a turning turret with twin cannons and a searchlight. Meridian is
//! warm sand and olive, Veyran sloped blue-grey plate with louvres and red diagonal stripes. The decoy has the
//! Meridian tower's shape and node tree; only its barrels are wood-coloured. Sizes are `defence_tower` of
//! `assets/design/structures_v6.ron`.
//!
//! Anchors: `fx_smoke_0` and `fx_fire_0` at the roof. The turret is [`Mount`]: `turret > barrel > muzzle`.
//! Wear: 1 holes the roof; 2 drops the turret into the broken bastion, its barrels drooping.

use serde::Deserialize;

use crate::kit::{Mat, Mesh, P, PLAIN, Tone};
use crate::v6::kit::props::sandbag_run;
use crate::v6::props::geo::{block, tube};

use super::veyran::{Skin, chamfered, ladder, prism};
use super::veyran_center::{quad, strip};
use super::{Built, Ctx, Faction, Mount, Structure};

/// The Meridian tower on the `defence_tower` record.
pub const DEFENCE_TOWER: Structure = Structure {
    faction: Faction::Meridian,
    record: "defence_tower",
    build: build_meridian,
};

/// The Veyran tower on the same record.
pub const VEYRAN_DEFENCE_TOWER: Structure = Structure {
    faction: Faction::Veyran,
    record: "defence_tower",
    build: build_veyran,
};

/// The Meridian decoy emplacement, dressed as the tower.
pub const DECOY_EMPLACEMENT: Structure = Structure {
    faction: Faction::Meridian,
    record: "decoy_emplacement",
    build: build_decoy,
};

/// The two towers' sizes.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DefenceTowers {
    pub meridian: Tower,
    pub veyran: Tower,
}

/// One tower, millimetres, model space; the barrels rest along `+x`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Tower {
    /// Half size and height of the slab apron.
    pub apron_mm: (i32, i32),
    /// The bastion: half size at the foot, half size at the top, corner chamfer, top over the ground.
    pub bastion_mm: (i32, i32, i32, i32),
    /// The roof lip: overhang past the bastion top and thickness.
    pub lip_mm: (i32, i32),
    /// The team ring's width: on the roof lip, and round the turret's roof.
    pub team_ring_mm: (i32, i32),
    /// A buttress: width, how far it juts from the wall at the foot, height.
    pub buttress_mm: (i32, i32, i32),
    /// The firing slit: width, height, height of its middle.
    pub slit_mm: (i32, i32, i32),
    /// The turret: half size at its foot, half size at its roof, height.
    pub turret_mm: (i32, i32, i32),
    /// The barrel joint from the turret's foot: x and y.
    pub joint_mm: (i32, i32),
    /// The twin barrels: length from the joint, radius, half the distance between them.
    pub barrel_mm: (i32, i32, i32),
    /// The searchlight from the turret's foot: x, y, z, and its radius.
    pub light_mm: (i32, i32, i32, i32),
    /// A sandbag run along each of these sides: its length and distance from the middle.
    pub sandbag_mm: (i32, i32),
    pub sandbag_courses: i32,
    /// The turret's height when the tower is broken open, and how far its muzzles droop.
    pub heavy_mm: (i32, i32),
}

impl DefenceTowers {
    pub fn check(&self) -> Vec<String> {
        let mut e = self.meridian.check("defence_tower.meridian", 2000);
        e.extend(self.veyran.check("defence_tower.veyran", 2000));
        e
    }
}

impl Tower {
    /// `half` is half the footprint's side, millimetres.
    pub(super) fn check(&self, who: &str, half: i32) -> Vec<String> {
        let (foot, top, c, h) = self.bastion_mm;
        let (len, r, gap) = self.barrel_mm;
        [
            (
                "apron_mm",
                (half / 2..=half).contains(&self.apron_mm.0)
                    && (1..=400).contains(&self.apron_mm.1),
            ),
            (
                "bastion_mm",
                top > 0 && top <= foot && foot <= self.apron_mm.0 && c > 0 && c < top && h > 500,
            ),
            ("lip_mm", self.lip_mm.0 >= 0 && self.lip_mm.1 > 0),
            (
                "team_ring_mm",
                (100..=400).contains(&self.team_ring_mm.0)
                    && self.team_ring_mm.1 > 0
                    && self.team_ring_mm.1 < self.turret_mm.1,
            ),
            (
                "buttress_mm",
                self.buttress_mm.0 > 0 && self.buttress_mm.1 > 0 && self.buttress_mm.2 < h,
            ),
            (
                "slit_mm",
                self.slit_mm.0 > 0 && self.slit_mm.1 > 0 && self.slit_mm.2 < h,
            ),
            (
                "turret_mm",
                self.turret_mm.1 > 0
                    && self.turret_mm.1 <= self.turret_mm.0
                    && self.turret_mm.2 > 0,
            ),
            // The muzzles stay inside the footprint at every turn of the turret.
            (
                "joint_mm",
                self.joint_mm.0 > 0 && self.joint_mm.0 + len <= half - 20 && self.joint_mm.1 > 0,
            ),
            ("barrel_mm", len > 0 && r > 0 && gap > r),
            ("light_mm", self.light_mm.3 > 0),
            (
                "sandbag_mm",
                self.sandbag_mm.0 > 0 && self.sandbag_mm.1 <= half - 200,
            ),
            ("sandbag_courses", (1..=6).contains(&self.sandbag_courses)),
            ("heavy_mm", 0 < self.heavy_mm.0 && self.heavy_mm.0 < h),
        ]
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(f, _)| format!("{who}.{f}: out of range"))
        .collect()
    }
}

/// The materials of one tower.
#[derive(Clone, Copy)]
pub(super) struct Paint {
    pub(super) wall: Mat,
    pub(super) lip: Mat,
    pub(super) armour: Mat,
    pub(super) dark: Mat,
    pub(super) barrel: Mat,
}

fn build_meridian(cx: &Ctx) -> Built {
    let p = Paint {
        wall: cx.pal.mat("st_sand"),
        lip: cx.pal.mat("st_concrete"),
        armour: cx.pal.mat("st_olive"),
        dark: cx.pal.mat("st_olive_dark"),
        barrel: cx.k.mat("arch_steel"),
    };
    build(cx, &cx.c.defence_tower.meridian, p, false, None)
}

fn build_decoy(cx: &Ctx) -> Built {
    let p = Paint {
        wall: cx.pal.mat("st_sand"),
        lip: cx.pal.mat("st_concrete"),
        armour: cx.pal.mat("st_olive"),
        dark: cx.pal.mat("st_olive_dark"),
        barrel: cx.k.mat("arch_planks"),
    };
    build(cx, &cx.c.defence_tower.meridian, p, false, None)
}

fn build_veyran(cx: &Ctx) -> Built {
    let p = Paint {
        wall: cx.pal.mat("st_plate"),
        lip: cx.pal.mat("st_plate_dark"),
        armour: cx.pal.mat("st_plate"),
        dark: cx.pal.mat("st_plate_dark"),
        barrel: cx.k.mat("arch_steel"),
    };
    build(cx, &cx.c.defence_tower.veyran, p, true, None)
}

fn toned(mut m: Mesh, tone: Tone) -> Mesh {
    for t in &mut m.tris {
        t.tone = tone;
    }
    m
}

/// The eight walls between the octagon of half size `a` at `y0` and the one of half size `b` at `y1`, open.
fn band((a, y0): (i32, i32), (b, y1): (i32, i32), c: i32, mat: Mat, tone: Tone) -> Mesh {
    let at = |h: i32| chamfered((-h, -h, h, h), c);
    let (lo, hi) = (at(a), at(b));
    let mut m = Mesh::new();
    for i in 0..8 {
        let j = (i + 1) % 8;
        let out = [
            i64::from(lo[i].0 + lo[j].0),
            0,
            i64::from(lo[i].1 + lo[j].1),
        ];
        m.face(
            &[
                [lo[i].0, y0, lo[i].1],
                [lo[j].0, y0, lo[j].1],
                [hi[j].0, y1, hi[j].1],
                [hi[i].0, y1, hi[i].1],
            ],
            mat,
            out,
        );
    }
    toned(m, tone)
}

/// A flat ring facing up at height `y`: the octagon of half size `a` and chamfer `c`, `width` wide inwards.
fn ring(a: i32, c: i32, width: i32, y: i32, mat: Mat) -> Mesh {
    let at = |h: i32| chamfered((-h, -h, h, h), c * h / a);
    let (out, inn) = (at(a), at(a - width));
    let mut m = Mesh::new();
    for i in 0..8 {
        let j = (i + 1) % 8;
        m.face(
            &[
                [out[i].0, y, out[i].1],
                [out[j].0, y, out[j].1],
                [inn[j].0, y, inn[j].1],
                [inn[i].0, y, inn[i].1],
            ],
            mat,
            [0, 1, 0],
        );
    }
    m
}

/// `open` is the side (quarter turns from the front) left without sandbags besides the back-left one.
pub(super) fn build(cx: &Ctx, p: &Tower, paint: Paint, veyran: bool, open: Option<u8>) -> Built {
    let lod = cx.lod;
    let team = cx.pal.team();
    let void = cx.k.mat("arch_dark");
    let (ahalf, ap) = p.apron_mm;
    let (foot, top, c, h) = p.bastion_mm;
    let (over, thick) = p.lip_mm;
    let roof = h + thick;
    // The wall's half size at height `y`.
    let half = |y: i32| foot + (top - foot) * (y - ap) / (h - ap);
    let mut body = Mesh::new();
    let mut standing = Mesh::new();
    let mut cands = Vec::new();
    let mut scars = Vec::new();
    body.add(prism(
        &chamfered((-ahalf, -ahalf, ahalf, ahalf), 420),
        0,
        |_| ap,
        paint.lip,
        760,
    ));
    // ---- The bastion, its darker foot course and the lip.
    let wall_top = if cx.bare { h - 200 } else { h };
    body.add(band(
        (foot, ap),
        (half(wall_top), wall_top),
        c,
        paint.wall,
        940,
    ));
    if lod.0 < 2 {
        body.add(band(
            (foot + 70, ap),
            (half(ap + 320) + 60, ap + 320),
            c,
            paint.lip,
            800,
        ));
    }
    if cx.bare {
        for (x, z) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
            let (x, z) = (x * (top - 250), z * (top - 250));
            standing.add(tube(
                [x, h - 600, z],
                [x, roof + 200, z],
                35,
                35,
                3,
                paint.dark,
                PLAIN,
            ));
        }
    } else {
        let lip = top + over;
        body.add(prism(
            &chamfered((-lip, -lip, lip, lip), c),
            h,
            |_| roof,
            paint.lip,
            900,
        ));
        // The owner's ring round the roof, seen from above at any turn of the turret.
        body.add(ring(lip, c, p.team_ring_mm.0, roof + 12, team));
    }
    // ---- Buttresses on the four diagonal faces (and, on a Veyran one, their bolts).
    let (bw, jut, bh) = p.buttress_mm;
    for (sx, sz) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
        if lod.0 >= 2 {
            break;
        }
        // The middle of the diagonal face at the foot and at the buttress top.
        let mid = |y: i32| half(y) - c / 2;
        let q = |v: i32, y: i32, d: i32| -> P {
            let r = mid(y) + d;
            [sx * (r + v), y, sz * (r - v)]
        };
        let out = [i64::from(sx), 0, i64::from(sz)];
        let w = bw / 2;
        body.add(toned(
            quad(
                [
                    q(-w, ap, jut),
                    q(w, ap, jut),
                    q(w, ap + bh, 40),
                    q(-w, ap + bh, 40),
                ],
                paint.dark,
                [out[0], 1, out[2]],
            ),
            960,
        ));
        for s in [-1, 1] {
            let v = s * w;
            body.add(toned(
                quad(
                    [
                        q(v, ap, 0),
                        q(v, ap, jut),
                        q(v, ap + bh, 40),
                        q(v, ap + bh, 0),
                    ],
                    paint.dark,
                    [i64::from(s * sx), 0, i64::from(-s * sz)],
                ),
                820,
            ));
        }
        if veyran && lod.0 == 0 {
            for k in 1..4 {
                let y = ap + bh * k / 4;
                let d = jut - (jut - 40) * k / 4;
                body.add(tube(
                    q(0, y, d - 20),
                    q(0, y + 10, d + 50),
                    45,
                    35,
                    5,
                    paint.lip,
                    PLAIN,
                ));
            }
        }
    }
    // ---- The firing slit and its hood on the front; louvres on a Veyran back.
    let (sw, sh, sy) = p.slit_mm;
    if !cx.bare {
        let z = |y: i32, d: i32| half(y) + d;
        let (lo, hi) = (sy - sh / 2, sy + sh / 2);
        body.add(quad(
            [
                [-sw / 2, lo, z(lo, 25)],
                [sw / 2, lo, z(lo, 25)],
                [sw / 2, hi, z(hi, 25)],
                [-sw / 2, hi, z(hi, 25)],
            ],
            void,
            [0, 0, 1],
        ));
        if lod.0 < 2 {
            body.add(block(
                [-sw / 2 - 90, hi + 20, z(hi, -40)],
                [sw / 2 + 90, hi + 100, z(hi, 170)],
                paint.dark,
                PLAIN,
            ));
        }
        if veyran && lod.0 == 0 {
            for k in 0..5 {
                let y = ap + 450 + k * 150;
                body.add(block(
                    [-420, y, -z(y, 60)],
                    [420, y + 60, -z(y, -20)],
                    paint.dark,
                    PLAIN,
                ));
            }
        }
    }
    if !cx.bare && lod.0 == 0 {
        // The ladder up the back-left, on the -x wall.
        let s = Skin::new(cx, cx.pal);
        body.add(ladder(cx, s, -(half(ap + 400) + 40), -450, roof, -1));
    }
    // ---- Sandbags round the foot: front, back and the sides.
    if lod.0 < 2 && !veyran {
        let (len, r) = p.sandbag_mm;
        for (turn, keep) in [(0u8, true), (1, true), (2, true), (3, false)] {
            if keep && !cx.bare && open != Some(turn) {
                body.add(
                    sandbag_run(cx.k, lod, len, p.sandbag_courses)
                        .moved([0, ap, r])
                        .turned_y(turn),
                );
            }
        }
    }
    // ---- Stripes on the walls: fixed red diagonals on a Veyran one, team panels on both.
    let face = |turn: i32, v: i32, y: i32, d: i32| -> P {
        let r = half(y) + d;
        match turn {
            0 => [v, y, r],
            1 => [r, y, -v],
            2 => [-v, y, -r],
            _ => [-r, y, v],
        }
    };
    let normal = |turn: i32| -> [i64; 3] {
        match turn {
            0 => [0, 0, 1],
            1 => [1, 0, 0],
            2 => [0, 0, -1],
            _ => [-1, 0, 0],
        }
    };
    if !cx.bare && lod.0 < 2 && veyran {
        for turn in [1, 2, 3] {
            for k in [-1, 1] {
                let v = k * 260 - 100;
                body.add(quad(
                    [
                        face(turn, v, ap + 380, 30),
                        face(turn, v + 120, ap + 380, 30),
                        face(turn, v + 320, h - 120, 30),
                        face(turn, v + 200, h - 120, 30),
                    ],
                    cx.pal.mat("st_trim"),
                    normal(turn),
                ));
            }
        }
    }
    if !cx.bare {
        let reach = top - c - 30;
        for turn in [1, 3, 2, 0] {
            // A band under the lip.
            cands.push(quad(
                [
                    face(turn, -reach, h - 270, 45),
                    face(turn, reach, h - 270, 45),
                    face(turn, reach, h - 60, 45),
                    face(turn, -reach, h - 60, 45),
                ],
                team,
                normal(turn),
            ));
        }
    }
    // The apron's corners: what a building going up or broken down shows, and the last of the finished one.
    for (sx, sz) in [(-1, 1), (1, -1), (1, 1), (-1, -1)] {
        let (a, b) = (ahalf - 620, ahalf - 260);
        cands.push(strip(
            ((sx * a).min(sx * b), (sx * a).max(sx * b)),
            ((sz * a).min(sz * b), (sz * a).max(sz * b)),
            ap + 20,
            team,
        ));
    }
    if cx.wear >= 1 && !cx.bare {
        let (x, z) = (-top / 2, top / 2);
        scars.push(([x, roof, z], 450));
        scars.push(([top, h / 2, -200], 550));
    }
    let mount = (!cx.bare).then(|| mount(cx, p, paint, veyran, roof));
    let anchors = vec![
        // Broken open, the smoke starts low and is set on the rubble by the states' rule.
        (
            "fx_smoke_0".into(),
            [-500, if cx.wear >= 2 { ap + 900 } else { roof + 200 }, -500],
        ),
        ("fx_fire_0".into(), [500, ap + 300, foot + 200]),
    ];
    Built {
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![[0, 0, 0]],
        roof_level: Some(roof),
        volumes: vec![([-top, 0, -top], [top, roof, top])],
        ground: ap,
        standing,
        rubble: vec![paint.wall, paint.lip, paint.dark, paint.wall],
        frames: Vec::new(),
        fixtures: Vec::new(),
        mount,
    }
}

/// The turret, its twin barrels and their muzzle.
fn mount(cx: &Ctx, p: &Tower, paint: Paint, veyran: bool, roof: i32) -> Mount {
    let lod = cx.lod;
    let team = cx.pal.team();
    let (a, b, th) = p.turret_mm;
    let heavy = cx.wear >= 2;
    let sides = [12, 8, 6][usize::from(lod.0.min(2))];
    let mut t = Mesh::new();
    // The ring it turns on.
    t.add(tube(
        [0, 0, 0],
        [0, 110, 0],
        a * 9 / 10,
        a * 9 / 10,
        sides,
        paint.dark,
        PLAIN,
    ));
    let y0 = 110;
    if veyran {
        // A flat-faced wedge: long sloped front.
        let low = [
            (-a, -a * 3 / 4),
            (a * 2 / 3, -a * 3 / 4),
            (a, -a / 4),
            (a, a / 4),
            (a * 2 / 3, a * 3 / 4),
            (-a, a * 3 / 4),
        ];
        t.add(prism(
            &low,
            y0,
            |q| if q.0 > 0 { y0 + th / 2 } else { y0 + th },
            paint.armour,
            960,
        ));
        if lod.0 < 2 {
            t.add(block(
                [-a - 120, y0 + 60, -b / 2],
                [-a, y0 + th - 80, b / 2],
                paint.dark,
                PLAIN,
            ));
        }
    } else {
        // A low rounded dome in two courses.
        t.add(band((a, y0), (a, y0 + th / 2), a / 2, paint.armour, 960));
        t.add(band(
            (a, y0 + th / 2),
            (b, y0 + th),
            b / 2,
            paint.armour,
            1000,
        ));
        t.add(prism(
            &chamfered((-b, -b, b, b), b / 2),
            y0 + th - 10,
            |_| y0 + th,
            paint.armour,
            1000,
        ));
    }
    // The team mark on the turret's roof: a ring round the Meridian dome, a broad band across the back of the wedge.
    let ry = y0 + th + 15;
    let wide = p.team_ring_mm.1;
    if veyran {
        t.add(strip(
            (-a, -a + wide * 2),
            (-a * 3 / 4, a * 3 / 4),
            ry,
            team,
        ));
    } else {
        t.add(ring(b, b / 2, wide, ry, team));
    }
    if lod.0 == 0 {
        t.add(prism(
            &chamfered((-260, 120, 140, 460), 90),
            y0 + th,
            |_| y0 + th + 90,
            paint.dark,
            PLAIN,
        ));
    }
    // The searchlight on its bracket.
    let (lx, ly, lz, lr) = p.light_mm;
    if lod.0 < 2 && !heavy {
        t.add(tube(
            [lx - 60, y0 + th / 2, lz],
            [lx - 60, ly, lz],
            40,
            40,
            4,
            paint.dark,
            PLAIN,
        ));
        t.add(tube(
            [lx - 140, ly, lz],
            [lx + 100, ly, lz],
            lr * 3 / 4,
            lr,
            sides,
            paint.dark,
            PLAIN,
        ));
        t.add(tube(
            [lx + 100, ly, lz],
            [lx + 125, ly, lz],
            lr * 3 / 4,
            lr * 3 / 4,
            sides,
            cx.k.mat("arch_lamp"),
            PLAIN,
        ));
    }
    let (jx, jy) = p.joint_mm;
    let (len, r, gap) = p.barrel_mm;
    let droop = if heavy { p.heavy_mm.1 } else { 0 };
    let mut barrel = Mesh::new();
    // The mantlet.
    barrel.add(block(
        [-260, -r - 90, -gap - 140],
        [60, r + 90, gap + 140],
        paint.dark,
        PLAIN,
    ));
    let bs = [8, 6, 4][usize::from(lod.0.min(2))];
    for z in [-gap, gap] {
        barrel.add(tube(
            [0, 0, z],
            [len, -droop, z],
            r,
            r,
            bs,
            paint.barrel,
            PLAIN,
        ));
        if lod.0 < 2 {
            barrel.add(tube(
                [len - 220, -droop * (len - 220) / len, z],
                [len, -droop, z],
                r * 3 / 2,
                r * 3 / 2,
                bs,
                paint.barrel,
                850,
            ));
        }
    }
    Mount {
        at: [0, if heavy { p.heavy_mm.0 } else { roof }, 0],
        turret: t,
        barrel_at: [jx, jy, 0],
        barrel,
        muzzle_at: [len, -droop, 0],
    }
}
