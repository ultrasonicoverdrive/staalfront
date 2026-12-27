//! The Veyran fortified bunker (WP11.14b1): a low, wide pillbox of sloped cast concrete and bolted blue-grey plate on a
//! slab apron, firing slits under angled blast shields, a heavy steel door with an amber bulkhead lamp, sloped cheek
//! plates with diagonal red team stripes, blast teeth, sandbag positions, roof hatch, periscope cupola, louvres,
//! antenna, ladder and yard clutter. Sizes are `veyran_bunker` of `assets/design/structures_v6.ron`.
//!
//! Anchors: `fx_smoke_0` and `fx_fire_0` at the roof, `light_door`.
//! Wear: 1 opens a hole in the roof and tears a blast shield; 2 takes the front half of the roof and the cupola.

use serde::Deserialize;

use crate::kit::{Mat, Mesh, P, PLAIN, Tone};
use crate::v6::kit::props::{crate_pile, sandbag_run};
use crate::v6::props::geo::{block, tube};

use super::veyran::{Skin, chamfered, ladder, prism, vent};
use super::veyran_center::{quad, strip};
use super::{Built, Ctx, Faction, Structure};

/// The Veyran bunker on the fortified bunker's record.
pub const VEYRAN_BUNKER: Structure = Structure {
    faction: Faction::Veyran,
    record: "fortified_bunker",
    build,
};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VeyranBunker {
    /// Half size of the slab apron and its height.
    pub apron_mm: (i32, i32),
    /// The hull: half x, half z, corner chamfer, how far the walls lean in, concrete band top, wall top (over the
    /// apron).
    pub hull_mm: (i32, i32, i32, i32, i32, i32),
    /// The roof slab: thickness and overhang past the wall top.
    pub roof_mm: (i32, i32),
    /// A firing slit: width, height, height of its middle over the apron; how far its blast shield juts out.
    pub slit_mm: (i32, i32, i32, i32),
    /// Slits of the front and back walls (x) and of the side walls (z).
    pub slits_x_mm: Vec<i32>,
    pub slits_z_mm: Vec<i32>,
    /// The door: width and height.
    pub door_mm: (i32, i32),
    /// The front cheek plates: middle x, width, how far out, height at the wall.
    pub cheek_mm: (i32, i32, i32, i32),
    /// A team stripe: width, lean and pitch.
    pub stripe_mm: (i32, i32, i32),
    /// Blast teeth: place, half size and height.
    pub teeth_mm: Vec<(i32, i32, i32, i32)>,
    /// Sandbag runs: x, z, length; their courses.
    pub sandbags_mm: Vec<(i32, i32, i32)>,
    pub sandbag_courses: i32,
    pub crates_mm: (i32, i32),
    pub drum_mm: (i32, i32),
    /// The periscope cupola: x, z, radius, height.
    pub cupola_mm: (i32, i32, i32, i32),
    /// The hatch: x, z, half size.
    pub hatch_mm: (i32, i32, i32),
    pub vents_mm: Vec<(i32, i32)>,
    /// The antenna: x, z, height over the roof.
    pub antenna_mm: (i32, i32, i32),
    /// The ladder's z on the +x wall.
    pub ladder_z_mm: i32,
}

impl VeyranBunker {
    pub fn check(&self) -> Vec<String> {
        let inside = |x: i32, z: i32| x.abs() <= 4000 && z.abs() <= 4000;
        let (hx, hz, c, lean, band, top) = self.hull_mm;
        [
            (
                "apron_mm",
                (2500..=4000).contains(&self.apron_mm.0) && (1..=400).contains(&self.apron_mm.1),
            ),
            (
                "hull_mm",
                inside(hx, hz) && c > 0 && lean >= 0 && lean < hx.min(hz) && 0 < band && band < top,
            ),
            ("roof_mm", self.roof_mm.0 > 0 && self.roof_mm.1 >= 0),
            (
                "slit_mm",
                self.slit_mm.0 > 100 && self.slit_mm.1 > 50 && self.slit_mm.2 < top,
            ),
            ("slits_x_mm", self.slits_x_mm.iter().all(|&x| x.abs() < hx)),
            ("slits_z_mm", self.slits_z_mm.iter().all(|&z| z.abs() < hz)),
            ("door_mm", self.door_mm.0 > 500 && self.door_mm.1 < top),
            ("cheek_mm", inside(self.cheek_mm.0, hz + self.cheek_mm.2)),
            (
                "stripe_mm",
                self.stripe_mm.0 > 0 && self.stripe_mm.2 > self.stripe_mm.0,
            ),
            (
                "teeth_mm",
                self.teeth_mm.iter().all(|t| inside(t.0, t.1) && t.2 > 0),
            ),
            (
                "sandbags_mm",
                self.sandbags_mm.iter().all(|p| inside(p.0, p.1) && p.2 > 0),
            ),
            ("sandbag_courses", (1..=6).contains(&self.sandbag_courses)),
            ("crates_mm", inside(self.crates_mm.0, self.crates_mm.1)),
            ("drum_mm", inside(self.drum_mm.0, self.drum_mm.1)),
            ("cupola_mm", inside(self.cupola_mm.0, self.cupola_mm.1)),
            ("hatch_mm", inside(self.hatch_mm.0, self.hatch_mm.1)),
            ("vents_mm", self.vents_mm.iter().all(|p| inside(p.0, p.1))),
            ("antenna_mm", inside(self.antenna_mm.0, self.antenna_mm.1)),
            ("ladder_z_mm", self.ladder_z_mm.abs() < hz),
        ]
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(f, _)| format!("veyran_bunker.{f}: out of range"))
        .collect()
    }
}

/// A band of the leaning wall between two heights, the outline inset `a` at the foot and `b` at the top.
fn band(
    (hx, hz, c): (i32, i32, i32),
    (y0, a): (i32, i32),
    (y1, b): (i32, i32),
    mat: Mat,
    tone: Tone,
) -> Mesh {
    let at = |i: i32| chamfered((-hx + i, -hz + i, hx - i, hz - i), c);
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
    for t in &mut m.tris {
        t.tone = tone;
    }
    m
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let s = Skin::new(cx, cx.pal);
    let (lod, p) = (cx.lod, &cx.c.veyran_bunker);
    let team = cx.pal.team();
    let lamp = cx.k.mat("arch_lamp");
    let (ahalf, ap) = p.apron_mm;
    let (hx, hz, c, lean, band_h, wall_h) = p.hull_mm;
    let (mid, top) = (ap + band_h, ap + wall_h);
    let (thick, over) = p.roof_mm;
    let roof = top + thick;
    let mut body = Mesh::new();
    let mut standing = Mesh::new();
    let mut cands = Vec::new();
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars = Vec::new();
    // ---- The slab apron.
    body.add(prism(
        &chamfered((-ahalf, -ahalf, ahalf, ahalf), 700),
        0,
        |_| ap,
        s.concrete,
        760,
    ));
    // ---- The hull: concrete foot, plate upper, leaning walls.
    let lean_at = |y: i32| lean * (y - ap) / wall_h;
    body.add(band(
        (hx, hz, c),
        (ap, 0),
        (mid, lean_at(mid)),
        s.concrete,
        900,
    ));
    let upper_top = if cx.bare { mid + 300 } else { top };
    body.add(band(
        (hx, hz, c),
        (mid, lean_at(mid)),
        (upper_top, lean_at(upper_top)),
        s.plate,
        900,
    ));
    if lod.0 < 2 && !cx.bare {
        // The lip between concrete and plate, and the bolts along it.
        body.add(band(
            (hx + 70, hz + 70, c),
            (mid - 90, lean_at(mid)),
            (mid + 60, lean_at(mid)),
            s.dark,
            PLAIN,
        ));
        if lod.0 == 0 {
            let zf = hz - lean_at(mid + 250);
            let mut x = -hx + c + 100;
            while x < hx - c {
                for side in [-1, 1] {
                    body.add(block(
                        [x - 40, mid + 200, side * zf - 40],
                        [x + 40, mid + 280, side * zf + 40],
                        s.dark,
                        PLAIN,
                    ));
                }
                x += 420;
            }
        }
    }
    // ---- Firing slits with blast shields, all sides.
    let (sw, sh, sy, jut) = p.slit_mm;
    let y = ap + sy;
    let mut slits: Vec<(i32, (i32, i32))> = Vec::new();
    for side in [-1, 1] {
        slits.extend(p.slits_x_mm.iter().map(|&x| (x, (0, side))));
        slits.extend(p.slits_z_mm.iter().map(|&z| (z, (side, 0))));
    }
    for (i, &(u, (ox, oz))) in slits.iter().enumerate() {
        if cx.bare {
            break;
        }
        let half = if ox == 0 { hz } else { hx };
        // A point `d` mm out of the wall at height `h`, `v` mm along it.
        let q = |v: i32, h: i32, d: i32| -> P {
            let r = half - lean_at(h) + d;
            if ox == 0 {
                [u + v, h, oz * r]
            } else {
                [ox * r, h, u + v]
            }
        };
        let out = [i64::from(ox), 0, i64::from(oz)];
        let (lo, hi) = (y - sh / 2, y + sh / 2);
        body.add(quad(
            [
                q(-sw / 2, lo, 25),
                q(sw / 2, lo, 25),
                q(sw / 2, hi, 25),
                q(-sw / 2, hi, 25),
            ],
            s.void,
            out,
        ));
        let torn = cx.wear >= 1 && i % 4 == 1;
        if lod.0 < 2 && !torn {
            let w = sw / 2 + 140;
            let up = [out[0], 2, out[2]];
            body.add(quad(
                [
                    q(-w, hi + 260, 20),
                    q(w, hi + 260, 20),
                    q(w - 60, hi + 30, jut),
                    q(-w + 60, hi + 30, jut),
                ],
                s.dark,
                up,
            ));
            body.add(quad(
                [
                    q(-w, lo - 170, 20),
                    q(w, lo - 170, 20),
                    q(w, lo - 20, jut / 2),
                    q(-w, lo - 20, jut / 2),
                ],
                s.concrete,
                out,
            ));
            if lod.0 == 0 {
                for v in [-w, w - 90] {
                    body.add(quad(
                        [
                            q(v, lo - 40, 30),
                            q(v + 90, lo - 40, jut * 2 / 3),
                            q(v + 90, hi + 40, jut * 2 / 3),
                            q(v, hi + 200, 30),
                        ],
                        s.plate,
                        out,
                    ));
                }
            }
        }
    }
    // ---- The roof slab: whole, holed, or the front half gone.
    let rim = chamfered(
        (
            -hx + lean - over,
            -hz + lean - over,
            hx - lean + over,
            hz - lean + over,
        ),
        c,
    );
    let (rx, rz) = (hx - lean + over, hz - lean + over);
    if !cx.bare {
        if cx.wear >= 2 {
            let back = [
                (-rx + c, -rz),
                (rx - c, -rz),
                (rx, -rz + c),
                (rx, -200),
                (300, 250),
                (-rx, -350),
                (-rx, -rz + c),
            ];
            body.add(prism(&back, top, |_| roof, s.dark, 920));
            body.add(strip(
                (-rx + 200, rx - 200),
                (-200, rz - 500),
                ap + 500,
                s.void,
            ));
            scars.push(([600, top, 600], 1100));
        } else {
            body.add(prism(&rim, top, |_| roof, s.dark, 920));
            if cx.wear == 1 {
                let (x, z) = (900, -200);
                body.add(quad(
                    [
                        [x - 500, roof + 15, z - 350],
                        [x + 350, roof + 15, z - 500],
                        [x + 550, roof + 15, z + 400],
                        [x - 300, roof + 15, z + 550],
                    ],
                    s.void,
                    [0, 1, 0],
                ));
                scars.push(([x, roof, z], 650));
            }
        }
        // A concrete cap plate in the middle of the roof.
        if lod.0 < 2 && cx.wear < 2 {
            body.add(block(
                [-rx + 500, roof, -rz + 450],
                [rx - 500, roof + 110, rz - 450],
                s.concrete,
                860,
            ));
        }
    } else {
        for x in [-rx + 400, -700, 700, rx - 400] {
            standing.add(tube(
                [x, mid, -rz + 500],
                [x, top + 500, -rz + 500],
                40,
                40,
                3,
                s.dark,
                PLAIN,
            ));
        }
    }
    // ---- The door in its porch, the lamp over it.
    let (dw, dh) = p.door_mm;
    let front = hz + 120;
    if !cx.bare {
        body.add(block(
            [-dw / 2 - 250, ap, hz - lean - 100],
            [dw / 2 + 250, ap + dh + 220, front],
            s.concrete,
            940,
        ));
        let skew = if cx.wear >= 1 { 110 } else { 0 };
        body.add(quad(
            [
                [-dw / 2 + skew, ap, front + 25],
                [dw / 2 + skew, ap, front + 25],
                [dw / 2, ap + dh, front + 25],
                [-dw / 2, ap + dh, front + 25],
            ],
            s.plate,
            [0, 0, 1],
        ));
        if lod.0 < 2 {
            for h in [ap + dh / 4, ap + dh * 3 / 4] {
                body.add(block(
                    [-dw / 2 + 60, h, front],
                    [dw / 2 - 60, h + 130, front + 70],
                    s.dark,
                    PLAIN,
                ));
            }
            body.add(block(
                [dw / 4, ap + dh / 2 - 130, front],
                [dw / 4 + 90, ap + dh / 2 + 130, front + 110],
                s.dark,
                PLAIN,
            ));
        }
        if cx.wear < 2 {
            body.add(block(
                [-230, ap + dh + 220, front - 200],
                [230, ap + dh + 330, front + 180],
                s.dark,
                PLAIN,
            ));
            body.add(block(
                [-140, ap + dh + 70, front],
                [140, ap + dh + 220, front + 150],
                lamp,
                PLAIN,
            ));
        }
        anchors.push(("light_door".into(), [0, ap + dh + 120, front + 250]));
    }
    // Diagonal stripes on the plate of the side and back walls, between the slits (what a card sees).
    let (sw2, skew, pitch) = p.stripe_mm;
    for (ox, oz) in [(1, 0), (-1, 0), (0, -1)] {
        if cx.bare {
            break;
        }
        let half = if ox == 0 { hz } else { hx };
        let q = |v: i32, h: i32| -> P {
            let r = half - lean_at(h) + 30;
            if ox == 0 {
                [v, h, oz * r]
            } else {
                [ox * r, h, v]
            }
        };
        let (lo, hi) = (mid + 90, top - 30);
        for k in -1..2 {
            let v = k * pitch - (sw2 + 2 * skew) / 2;
            cands.push(quad(
                [
                    q(v, lo),
                    q(v + sw2, lo),
                    q(v + sw2 + 2 * skew, hi),
                    q(v + 2 * skew, hi),
                ],
                team,
                [i64::from(ox), 0, i64::from(oz)],
            ));
        }
    }
    // ---- The sloped cheek plates either side of the door, their stripes.
    let (cxm, cw, cout, ch) = p.cheek_mm;
    for side in [-1, 1] {
        let (x0, x1) = (side * cxm - cw / 2, side * cxm + cw / 2);
        let (zi, zo) = (hz - lean - 100, hz + cout);
        let low = ap + 300;
        let high = ap + ch;
        let pts = [(x0, zi), (x1, zi), (x1, zo), (x0, zo)];
        body.add(prism(
            &pts,
            ap,
            move |q| if q.1 == zo { low } else { high },
            s.plate,
            960,
        ));
        let at = |x: i32, z: i32| -> P { [x, high - (high - low) * (z - zi) / (zo - zi) + 30, z] };
        let (z0, z1) = (zi + 80, zo - 60);
        let mut x = x0 + 40;
        while x + sw2 + skew <= x1 {
            cands.push(quad(
                [
                    at(x + skew, z0),
                    at(x + skew + sw2, z0),
                    at(x + sw2, z1),
                    at(x, z1),
                ],
                team,
                [0, 1, 1],
            ));
            x += pitch;
        }
    }
    // Team stripes on the back half of the roof, then on the front.
    let ry = roof + 130;
    for (x, z0, z1) in [
        (-rx + 600, -rz + 500, -500),
        (-rx + 1500, -rz + 500, -500),
        (-rx + 600, 500, rz - 500),
        (-rx + 1500, 500, rz - 500),
    ] {
        if !cx.bare && (cx.wear < 2 || z1 < 0) {
            cands.push(quad(
                [
                    [x + skew, ry, z0],
                    [x + skew + sw2, ry, z0],
                    [x + sw2, ry, z1],
                    [x, ry, z1],
                ],
                team,
                [0, 1, 0],
            ));
        }
    }
    // The blue-collar fallback while building or broken: bands on the apron.
    if cx.bare || cx.wear >= 2 {
        for side in [-1, 1] {
            cands.push(strip(
                (side * 2600 - 450, side * 2600 + 450),
                (ahalf - 750, ahalf - 350),
                ap + 20,
                team,
            ));
        }
    }
    // ---- Blast teeth, sandbag positions, clutter.
    for &(x, z, r, h) in &p.teeth_mm {
        body.add(tube(
            [x, ap, z],
            [x, ap + h, z],
            r,
            r / 3,
            4,
            s.concrete,
            920,
        ));
    }
    if lod.0 < 2 {
        for &(x, z, len) in &p.sandbags_mm {
            body.add(sandbag_run(cx.k, lod, len, p.sandbag_courses).moved([x, ap, z]));
        }
    }
    if !cx.bare && lod.0 == 0 {
        body.add(crate_pile(cx.k, lod).moved([p.crates_mm.0, ap, p.crates_mm.1]));
        // One oil drum with its two hoops.
        let (x, z) = p.drum_mm;
        body.add(tube(
            [x, ap, z],
            [x, ap + 900, z],
            300,
            300,
            10,
            s.plate,
            940,
        ));
        for h in [250, 650] {
            body.add(tube(
                [x, ap + h, z],
                [x, ap + h + 60, z],
                320,
                320,
                10,
                s.dark,
                PLAIN,
            ));
        }
    }
    // ---- On the roof: cupola with periscope, hatch, louvres, antenna; the ladder.
    let (ux, uz, ur, uh) = p.cupola_mm;
    if !cx.bare && cx.wear < 2 {
        let sides = [10, 6, 4][usize::from(lod.0.min(2))];
        body.add(tube(
            [ux, roof, uz],
            [ux, roof + uh, uz],
            ur,
            ur * 3 / 4,
            sides,
            s.plate,
            960,
        ));
        if lod.0 < 2 {
            body.add(tube(
                [ux, roof + uh, uz],
                [ux, roof + uh + 450, uz],
                90,
                90,
                4,
                s.dark,
                PLAIN,
            ));
            body.add(block(
                [ux - 130, roof + uh + 450, uz - 100],
                [ux + 130, roof + uh + 620, uz + 180],
                s.dark,
                PLAIN,
            ));
            let (x, z, r) = p.hatch_mm;
            body.add(prism(
                &chamfered((x - r, z - r, x + r, z + r), r / 3),
                roof,
                |_| roof + 220,
                s.plate,
                PLAIN,
            ));
            for &(x, z) in &p.vents_mm {
                body.add(vent(cx, s, [x, roof, z], 620, 320));
            }
        }
    }
    let (ax, az, ah) = p.antenna_mm;
    if !cx.bare && lod.0 < 2 {
        let tip = if cx.wear >= 2 {
            [ax + 900, roof + 250, az]
        } else {
            [ax, roof + ah, az]
        };
        body.add(tube([ax, roof, az], tip, 40, 22, 3, s.dark, PLAIN));
        body.add(ladder(cx, s, hx - lean / 3, p.ladder_z_mm, roof, 1));
    }
    anchors.push(("fx_smoke_0".into(), [900, roof + 200, -900]));
    anchors.push(("fx_fire_0".into(), [900, ap + 300, hz + 500]));
    Built {
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![[0, 0, 0]],
        roof_level: Some(roof),
        volumes: vec![([500 - hx, 0, 400 - hz], [hx - 500, roof, hz - 400])],
        ground: ap,
        standing,
        rubble: vec![s.concrete, s.plate, s.concrete, s.dark],
        frames: Vec::new(),
        fixtures: Vec::new(),
        mount: None,
    }
}
