//! The advanced defences (WP11.14t2): the defence tower's bastion and turret on a `2 x 2` footprint, with a heavier
//! door, a roof hatch, stowage boxes and muzzle brakes on the twin cannons. Meridian: sand concrete, olive turret,
//! sandbags. Veyran: blue-grey plate, sloped skirt plates, louvres, octagonal gun sleeves and antennas. Sizes are
//! `advanced_defences` of `assets/design/structures_v6.ron`.
//!
//! Anchors, turret and wear are the tower's ([`super::defence_tower`]).

use serde::Deserialize;

use crate::kit::{Mat, Mesh, P, PLAIN};
use crate::v6::props::geo::{block, tube};

use super::defence_tower::{Paint, Tower, build as tower};
use super::veyran_center::quad;
use super::{Built, Ctx, Faction, Structure};

/// The Meridian emplacement on the `advanced_defences` record.
pub const ADVANCED_DEFENCES: Structure = Structure {
    faction: Faction::Meridian,
    record: "advanced_defences",
    build: build_meridian,
};

/// The Veyran emplacement on the same record.
pub const VEYRAN_ADVANCED_DEFENCES: Structure = Structure {
    faction: Faction::Veyran,
    record: "advanced_defences",
    build: build_veyran,
};

/// The two emplacements' sizes.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AdvancedDefences {
    pub meridian: Emplacement,
    pub veyran: Emplacement,
}

/// One emplacement, millimetres, model space.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Emplacement {
    /// The bastion, turret and barrels, as the tower's.
    pub tower: Tower,
    /// The door in the `+x` wall: width and height.
    pub door_mm: (i32, i32),
    /// The radius of the roof hatch on the turret.
    pub hatch_mm: i32,
    /// The muzzle brake: length and radius.
    pub brake_mm: (i32, i32),
}

impl AdvancedDefences {
    pub fn check(&self) -> Vec<String> {
        let mut e = self.meridian.check("advanced_defences.meridian");
        e.extend(self.veyran.check("advanced_defences.veyran"));
        e
    }
}

impl Emplacement {
    fn check(&self, who: &str) -> Vec<String> {
        let mut e = self.tower.check(who, 4000);
        let (dw, dh) = self.door_mm;
        let (bl, br) = self.brake_mm;
        for (f, ok) in [
            (
                "door_mm",
                dw > 400 && dh > 600 && dh < self.tower.bastion_mm.3,
            ),
            (
                "hatch_mm",
                self.hatch_mm > 100 && self.hatch_mm < self.tower.turret_mm.1,
            ),
            (
                "brake_mm",
                bl > 0 && bl < self.tower.barrel_mm.0 / 2 && br > self.tower.barrel_mm.1,
            ),
        ] {
            if !ok {
                e.push(format!("{who}.{f}: out of range"));
            }
        }
        e
    }
}

fn build_meridian(cx: &Ctx) -> Built {
    let p = Paint {
        wall: cx.pal.mat("st_sand"),
        lip: cx.pal.mat("st_concrete"),
        armour: cx.pal.mat("st_olive"),
        dark: cx.pal.mat("st_olive_dark"),
        barrel: cx.k.mat("arch_steel"),
    };
    build(cx, &cx.c.advanced_defences.meridian, p, false)
}

fn build_veyran(cx: &Ctx) -> Built {
    let p = Paint {
        wall: cx.pal.mat("st_plate"),
        lip: cx.pal.mat("st_plate_dark"),
        armour: cx.pal.mat("st_plate"),
        dark: cx.pal.mat("st_plate_dark"),
        barrel: cx.k.mat("arch_steel"),
    };
    build(cx, &cx.c.advanced_defences.veyran, p, true)
}

fn build(cx: &Ctx, e: &Emplacement, paint: Paint, veyran: bool) -> Built {
    let (dark, lip, steel) = (paint.dark, paint.lip, cx.k.mat("arch_steel"));
    let mut built = tower(cx, &e.tower, paint, veyran, Some(1));
    let lod = cx.lod.0;
    if lod >= 2 {
        return built;
    }
    let p = &e.tower;
    let (_, ap) = p.apron_mm;
    let (foot, top, _, h) = p.bastion_mm;
    // The wall's half size at height `y`.
    let half = |y: i32| foot + (top - foot) * (y - ap) / (h - ap);
    if !cx.bare {
        door(&mut built.body, cx, e, ap, &half, dark, steel);
        if veyran {
            skirts(&mut built.body, p, ap, &half, paint.wall, dark);
            louvres(&mut built.body, p, &half, dark, cx.k.mat("arch_dark"));
        }
    }
    if let Some(m) = built.mount.as_mut() {
        turret_extras(&mut m.turret, cx, e, dark, lip, veyran);
        let droop = if cx.wear >= 2 { p.heavy_mm.1 } else { 0 };
        guns(&mut m.barrel, cx, e, droop, steel, dark, veyran);
    }
    built
}

/// The door in the `+x` wall: frame, leaf, handle and hinges, standing proud of the leaning wall.
fn door(
    body: &mut Mesh,
    cx: &Ctx,
    e: &Emplacement,
    ap: i32,
    half: &dyn Fn(i32) -> i32,
    dark: Mat,
    steel: Mat,
) {
    let (w, h) = e.door_mm;
    let x = half(ap) + 40;
    let w2 = w / 2;
    body.add(block(
        [half(ap + h) - 200, ap, -w2 - 120],
        [x + 80, ap + h + 120, w2 + 120],
        dark,
        PLAIN,
    ));
    body.add(block(
        [x, ap, -w2],
        [x + 130, ap + h, w2],
        cx.pal.mat("st_plate_dark"),
        880,
    ));
    if cx.lod.0 == 0 {
        body.add(block(
            [x + 130, ap + h / 2, w2 / 3],
            [x + 190, ap + h / 2 + 90, w2 * 2 / 3],
            steel,
            PLAIN,
        ));
        for y in [ap + h / 5, ap + h * 4 / 5] {
            body.add(block(
                [x + 130, y, -w2 - 40],
                [x + 180, y + 100, -w2 / 2],
                steel,
                PLAIN,
            ));
        }
    }
}

/// The sloped armour skirts of the Veyran emplacement, at the front, back and `-x` wall.
fn skirts(body: &mut Mesh, p: &Tower, ap: i32, half: &dyn Fn(i32) -> i32, wall: Mat, dark: Mat) {
    let (hi, out) = (ap + 850, 550);
    let w = p.bastion_mm.1 / 2;
    for turn in [0u8, 2, 3] {
        let (zi, zo) = (half(hi) - 30, half(ap) + out);
        let mut m = Mesh::new();
        m.add(quad(
            [
                [-w, ap + 250, zo],
                [w, ap + 250, zo],
                [w - 150, hi, zi],
                [-w + 150, hi, zi],
            ],
            wall,
            [0, 1, 1],
        ));
        m.add(quad(
            [
                [-w, ap, zo],
                [w, ap, zo],
                [w, ap + 250, zo],
                [-w, ap + 250, zo],
            ],
            dark,
            [0, 0, 1],
        ));
        for s in [-1, 1] {
            m.add(quad(
                [
                    [s * w, ap, half(ap)],
                    [s * w, ap, zo],
                    [s * w, ap + 250, zo],
                    [s * (w - 150), hi, zi],
                ],
                dark,
                [i64::from(s), 0, 0],
            ));
        }
        body.add(m.turned_y(turn));
    }
}

/// Two grilles on the front wall, beside the firing slit, and on the back.
fn louvres(body: &mut Mesh, p: &Tower, half: &dyn Fn(i32) -> i32, dark: Mat, void: Mat) {
    let (sw, _, sy) = p.slit_mm;
    let (x0, x1) = (sw / 2 + 180, sw / 2 + 850);
    for side in [-1, 1] {
        for turn in [0u8, 2] {
            let mut m = Mesh::new();
            let y0 = sy - 350;
            let z = half(y0) + 30;
            let (a, b) = ((side * x0).min(side * x1), (side * x0).max(side * x1));
            m.add(block([a, y0, z - 200], [b, y0 + 750, z], void, PLAIN));
            for k in 0..5 {
                let y = y0 + 60 + k * 140;
                m.add(block([a, y, z - 40], [b, y + 60, z + 60], dark, PLAIN));
            }
            body.add(m.turned_y(turn));
        }
    }
}

/// The roof hatch, the stowage boxes on the turret's sides and (Veyran) the antennas.
fn turret_extras(t: &mut Mesh, cx: &Ctx, e: &Emplacement, dark: Mat, lip: Mat, veyran: bool) {
    let (a, b, th) = e.tower.turret_mm;
    let y = 110 + th;
    let sides = if cx.lod.0 == 0 { 12 } else { 8 };
    let r = e.hatch_mm;
    let at = if veyran {
        [-a / 3, y, b / 3]
    } else {
        [-b / 3, y, b / 3]
    };
    t.add(tube(at, [at[0], y + 130, at[2]], r, r, sides, dark, PLAIN));
    t.add(tube(
        [at[0], y + 130, at[2]],
        [at[0], y + 190, at[2]],
        r * 3 / 4,
        r * 3 / 4,
        sides,
        lip,
        PLAIN,
    ));
    let side = if veyran { a * 3 / 4 } else { a * 7 / 8 };
    for s in [-1, 1] {
        let (z0, z1) = (s * (side - 100), s * (side + 160));
        t.add(block(
            [-a * 2 / 3, 260, z0.min(z1)],
            [a / 8, 110 + th * 3 / 5, z0.max(z1)],
            dark,
            PLAIN,
        ));
    }
    if veyran && cx.lod.0 == 0 && cx.wear < 2 {
        for (z, h) in [(-a / 2, 1100), (-a / 3, 800)] {
            t.add(tube(
                [-a + 100, y - th / 4, z],
                [-a + 60, y + h, z],
                28,
                12,
                4,
                dark,
                PLAIN,
            ));
        }
    }
}

/// The muzzle brakes and (Veyran) the faceted sleeves over the barrels; the mantlet's housing.
fn guns(
    barrel: &mut Mesh,
    cx: &Ctx,
    e: &Emplacement,
    droop: i32,
    steel: Mat,
    dark: Mat,
    veyran: bool,
) {
    let (len, r, gap) = e.tower.barrel_mm;
    let (bl, br) = e.brake_mm;
    let sides = if cx.lod.0 == 0 { 8 } else { 6 };
    let at = |x: i32, z: i32| -> P { [x, -droop * x / len, z] };
    barrel.add(block(
        [-350, -r - 220, -gap - 260],
        [220, r + 220, gap + 260],
        dark,
        PLAIN,
    ));
    for z in [-gap, gap] {
        barrel.add(tube(
            at(len - bl, z),
            at(len - 20, z),
            br,
            br,
            sides,
            steel,
            820,
        ));
        if cx.lod.0 == 0 {
            // The dark slots across the brake.
            for x in [len - bl * 3 / 4, len - bl * 3 / 8] {
                barrel.add(tube(
                    at(x, z),
                    at(x + bl / 8, z),
                    br + 12,
                    br + 12,
                    sides,
                    cx.k.mat("arch_dark"),
                    PLAIN,
                ));
            }
        }
        if veyran {
            barrel.add(tube(
                at(len / 6, z),
                at(len * 3 / 5, z),
                r * 3 / 2,
                r * 3 / 2,
                6,
                dark,
                PLAIN,
            ));
        }
    }
}
