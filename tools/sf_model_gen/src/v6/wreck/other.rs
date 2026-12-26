//! The wrecks that are no tank (WP11.12n-5b): the siege artillery, torn open at the front with its barrel broken off, and
//! the harvester, its bin burnt and empty. Their bodies are the living recipes' own (`tracked::siege_hull`,
//! `tracked::harvester_hull`), their running gear the one of every wreck.

use super::*;
use crate::kit::{extrude_z1, lathe_x, lathe_z};

/// The soot of the fires, `(where, reach)`.
pub(super) fn spots(kind: Kind, style: Style, p: &Plan, s: SootReach) -> Vec<(P, i32)> {
    let mut spots = vec![(p.engine, s.engine), (p.tear_at, s.tear)];
    match kind {
        Kind::SiegeArtillery => {
            let roof = tracked::casemate(style == Style::Round, Lod(0)).roof;
            for (([x, z], _, _), r) in [(p.commander, s.commander), (p.loader, s.loader)] {
                spots.push(([x, roof, z], r));
            }
            // The breech and the gun mount.
            spots.push(([-1000, 2000, 0], s.commander));
        }
        _ => {
            spots.push((cab_roof(style), s.commander));
            // Deep in the bin.
            spots.push(([-1450, 1400, 0], s.loader));
        }
    }
    for (_, reach) in &mut spots {
        *reach = *reach * p.soot_permille / 1000;
    }
    spots
}

fn cab_roof(style: Style) -> P {
    let x = if style == Style::Round { 1150 } else { 850 };
    [x, tracked::H_CAB_ROOF, 0]
}

/// A tube along `+X` from the radius and length pairs, its ends dark.
fn tube(profile: &[(i32, i32)], lod: Lod) -> Mesh {
    // The far level has no ends.
    let dark = lod.has(1).then_some(METAL);
    lathe_x(profile, lod.segs(8), &[METAL], dark, dark)
}

impl Parts {
    pub(super) fn siege_body(&self, lod: Lod) -> Mesh {
        let (p, k) = (self.p, &self.k);
        let look = VehicleConfig::shipped();
        let look = look.unit(&format!("{}_siege_artillery", self.style.faction()));
        let mut m = tracked::siege_hull(Mesh::new(), k, look, self.style, lod, true);
        let roof = tracked::casemate(self.style == Style::Round, lod).roof;
        // The corner of the casemate blown away.
        let hole = [[1150, -1400], [2450, -1400], [2250, -450], [1500, -350]];
        if lod.has(1) {
            m = m
                .cut(&p.tear, p.tear_floor, p.deck + 100)
                .cut(&p.bay, p.bay_floor, p.deck + 100)
                .cut(&hole, p.deck - 20, roof + 200);
            m.add(lining(&hole, &[1, 2, 3], (p.deck, roof - 90), false));
            if lod.has(0) {
                for (rip, inner) in &p.rips {
                    m = m.cut(rip, p.tear_floor, p.deck + 100);
                    m.add(lining(rip, &[*inner], (p.lip_top, p.deck), false));
                }
            }
            m.add(lining(&p.tear, &[1, 4], (p.lip_top, p.deck), false));
            m.add(lining(&p.tear, &[2, 3], (p.tear_floor, p.deck), false));
            let floor = p.tear.map(|q| [q[0], q[1].max(p.floor_z)]);
            m.add(lining(&floor, &[], (p.tear_floor, p.deck), true));
            m.add(lining(
                &p.bay,
                &[0, 1, 2, 3, 4],
                (p.bay_floor, p.deck),
                true,
            ));
            m.add(self.torn_plate(lod));
            m.add(self.engine_bay(lod));
        } else {
            for o in [&p.tear, &p.bay] {
                let pts: Vec<P> = o
                    .iter()
                    .map(|q| [q[0], p.deck + 12, q[1].max(-1420)])
                    .collect();
                let mut dark = Mesh::new();
                dark.face(&pts, PAINT, [0, 1, 0]);
                m.add(dark.toned(DARK));
            }
        }
        // The far level keeps the commander's alone.
        let hatches = if lod.has(1) { 2 } else { 1 };
        for hatch in [p.commander, p.loader].into_iter().take(hatches) {
            open_hatch(&mut m, lod, hatch, roof, 60, false);
        }
        // The front of the barrel, broken off: its rear on the bow, the muzzle on the ground to the right.
        let end = look.muzzle_x - 1500;
        let r = look.barrel.last().map_or(200, |b| b.0);
        let mut piece = tube(
            &[(r - 30, 0), (r - 30, end - 700), (r, end - 640), (r, end)],
            lod,
        );
        if lod.has(0) {
            piece.add(plates::muzzle_brake(k, lod, look.brake.0, look.brake.1).moved([end, 0, 0]));
        }
        m.add(
            piece
                .turned(2, -2, 9)
                .turned(1, -4, 7)
                .moved([1900, 1330, 420]),
        );
        m
    }

    /// The gun mount with what is left of the barrel: the breech open, the tube broken and hanging.
    pub(super) fn mount(&self, lod: Lod) -> Node {
        let look = VehicleConfig::shipped();
        let look = look.unit(&format!("{}_siege_artillery", self.style.faction()));
        let (r0, r1) = (look.barrel[0].0, look.barrel[2].0);
        let mut gun = tube(&[(r0, 0), (r0, 1100), (r1, 1160), (r1, 1500)], lod);
        gun.add(plain_box([-480, -230, -230], [0, 230, 230], PAINT));
        let mut hole = Mesh::new();
        hole.face(
            &[
                [-484, -170, -170],
                [-484, -170, 170],
                [-484, 170, 170],
                [-484, 170, -170],
            ],
            PAINT,
            [-1, 0, 0],
        );
        gun.add(hole.toned(DARK));
        if lod.has(1) {
            // The split end of the tube.
            for (z, y, t) in [(-1, 1, 1), (1, 1, -1), (0, -1, 1)] {
                gun.add(
                    plain_box([0, -18, -45], [330, 18, 45], METAL)
                        .turned(2, y, 4)
                        .turned(1, t, 6)
                        .moved([1480, y * r1 * 3 / 4, z * r1 * 3 / 4])
                        .toned(TORN),
                );
            }
        }
        let (tp, tq) = self.w.turret_list;
        let barrel = Node::part(
            "barrel",
            self.p.gun_at,
            gun.turned(2, -1, 14).turned(0, -tp, tq),
        );
        Node::part(
            "turret",
            self.p.turret_at,
            tracked::siege_mount(lod).turned(0, -tp, tq),
        )
        .child(barrel)
        .child(Node::empty("fx_fire_turret", [0, 1900, 0]))
    }

    pub(super) fn cab_fire(&self) -> P {
        let [x, y, z] = cab_roof(self.style);
        [x, y + 60, z]
    }

    pub(super) fn harvester_body(&self, lod: Lod) -> Mesh {
        let (p, k) = (self.p, &self.k);
        let kit = VehicleConfig::shipped();
        let look = kit.unit(&format!("{}_harvester", self.style.faction()));
        let mut m = tracked::harvester_hull(&kit, k, look, self.style, lod, true);
        // The bin's left wall torn down from the rim, and the bonnet blown.
        let tear = [[-1150, -1900], [-150, -1900], [-300, -1050], [-950, -1000]];
        let roof = tracked::H_CAB_ROOF;
        if lod.has(1) {
            m = m
                .cut(&tear, 1800, tracked::H_BIN_TOP + 100)
                .cut(&p.bay, p.bay_floor, p.deck + 100);
            m.add(lining(
                &p.bay,
                &[0, 1, 2, 3, 4],
                (p.bay_floor, p.deck - 20),
                true,
            ));
            m.add(self.engine_bay(lod));
            for (pts, out) in p.bent {
                m.add(bent(*pts, *out, PAINT).toned(TORN));
            }
        } else {
            let pts: Vec<P> = p.bay.iter().map(|q| [q[0], p.deck + 12, q[1]]).collect();
            let mut dark = Mesh::new();
            dark.face(&pts, PAINT, [0, 1, 0]);
            m.add(dark.toned(DARK));
        }
        let [x, _, z] = cab_roof(self.style);
        open_hatch(&mut m, lod, ([x, z], 330, (5, 3)), roof, 40, false);
        if self.style == Style::Round {
            // The front axle: the left tyre burnt off its rim, the right one a flat ring of wire and char.
            let tyre = |r: i32, z: i32, w: i32| {
                lathe_z(
                    &[(r, 0), (r, w)],
                    lod.segs(8),
                    &[RUBBER],
                    Some(RUBBER),
                    Some(RUBBER),
                )
                .moved([2100, r, z])
            };
            m.add(tyre(470, 1200, 320).toned(500));
            m.add(tyre(280, -1450, 160).toned(700));
        }
        if lod.has(1) {
            // A bent rib of the bin across the mouth: it is empty.
            m.add(extrude_z1(
                &[[-1900, 2560], [-1780, 2560], [-1500, 2250], [-1620, 2250]],
                -1450,
                200,
                METAL,
            ));
        }
        m
    }
}
