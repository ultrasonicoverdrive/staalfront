//! Running gear: road wheels, sprocket, idler, return rollers, the track run with its shoes, tyre tread.
//! Wheels turn about `Z` and stand on the plane `Z = 0` with their face towards `+Z`; a wheel's centre is the
//! origin of its own frame.

use super::config::VehicleConfig;
use super::plain_box;
use crate::kit::{Lod, Mesh, RECESS, cos64, extrude_z1, lathe_z, on_circle, scale, sin64};
use crate::palette::slot::{METAL, PAINT2, RUBBER};

/// A road wheel: a tyre with a flat metal face and a hub boss (level 0: the tyre's side wall as a ring and
/// the boss; level 1: tyre and face only).
pub fn road_wheel(k: &VehicleConfig, lod: Lod) -> Mesh {
    let rule = k.rule("road_wheel");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let g = &k.gear.road_wheel;
    let segs = rule.segs_at(lod);
    let mut m = if lod.has(0) {
        lathe_z(
            &[
                (g.radius_mm, 0),
                (g.radius_mm, g.width_mm),
                (g.radius_mm - g.rim_mm, g.width_mm),
            ],
            segs,
            &[RUBBER, RUBBER],
            Some(METAL),
            None,
        )
    } else {
        lathe_z(
            &[(g.radius_mm, 0), (g.radius_mm, g.width_mm)],
            segs,
            &[RUBBER],
            Some(METAL),
            None,
        )
    };
    if lod.has(0) {
        m.add(
            lathe_z(
                &[(g.hub_radius_mm, 0), (g.hub_radius_mm, g.hub_height_mm)],
                8,
                &[METAL],
                Some(METAL),
                None,
            )
            .toned(RECESS)
            .moved([0, 0, g.width_mm]),
        );
    }
    m
}

/// The drive sprocket: a dished disc (its face is paint, not a flat metal face, so the sheet test does not
/// count it as a road wheel) with triangular teeth round the rim at level 0.
pub fn sprocket(k: &VehicleConfig, lod: Lod) -> Mesh {
    let rule = k.rule("sprocket");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let g = &k.gear.sprocket;
    let body = g.radius_mm - g.tooth_mm / 2;
    let mut m = lathe_z(
        &[
            (body, 0),
            (body, g.width_mm),
            (body * 55 / 100, g.width_mm + g.dish_mm),
        ],
        rule.segs_at(lod),
        &[METAL, PAINT2],
        Some(PAINT2),
        None,
    );
    if lod.has(0) {
        let step = 64 / g.teeth as i32;
        for t in 0..g.teeth as i32 {
            let a = t * step;
            let tri = [
                on_circle(body - 10, a - 1, 64),
                on_circle(body - 10, a + 1, 64),
                on_circle(body + g.tooth_mm, a, 64),
            ];
            m.add(extrude_z1(&tri, g.width_mm / 6, g.width_mm * 5 / 6, METAL));
        }
    }
    m
}

/// The idler: a tyre with a flat ring of paint on its face.
pub fn idler(k: &VehicleConfig, lod: Lod) -> Mesh {
    let rule = k.rule("idler");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let g = &k.gear.idler;
    if lod.has(0) {
        lathe_z(
            &[
                (g.radius_mm, 0),
                (g.radius_mm, g.width_mm),
                (g.radius_mm * 6 / 10, g.width_mm),
            ],
            rule.segs_at(lod),
            &[RUBBER, PAINT2],
            Some(PAINT2),
            None,
        )
    } else {
        lathe_z(
            &[(g.radius_mm, 0), (g.radius_mm, g.width_mm)],
            rule.segs_at(lod),
            &[RUBBER],
            Some(PAINT2),
            None,
        )
    }
}

/// A small return roller carrying the top run.
pub fn return_roller(k: &VehicleConfig, lod: Lod) -> Mesh {
    let rule = k.rule("return_roller");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let g = &k.gear.return_roller;
    lathe_z(
        &[(g.radius_mm, 0), (g.radius_mm, g.width_mm)],
        rule.segs_at(lod),
        &[RUBBER],
        Some(METAL),
        None,
    )
}

/// Where a track run is: its two end circles (centre x, centre y, wheel radius) and its `Z` span, and the
/// `X` range of the top run a skirt covers (no shoes are built there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackLayout {
    pub rear: (i32, i32, i32),
    pub front: (i32, i32, i32),
    pub z0: i32,
    pub z1: i32,
    pub covered: (i32, i32),
}

impl TrackLayout {
    /// A layout from the kit's own sprocket and idler on the ground, for the level table.
    pub fn reference(k: &VehicleConfig) -> Self {
        let t = k.gear.track.thickness_mm;
        let (s, i) = (k.gear.sprocket.radius_mm, k.gear.idler.radius_mm);
        Self {
            rear: (-2800, t + s, s),
            front: (2800, t + i, i),
            z0: 1560,
            z1: 1900,
            covered: (-2000, 2000),
        }
    }
}

fn on(c: (i32, i32), r: i32, a: i32) -> [i32; 2] {
    [c.0 + scale(r, cos64(a)), c.1 + scale(r, sin64(a))]
}

/// The track band on one side (`+Z`): a convex outline round the sprocket and the idler (the bottom run on
/// the ground, the top run a little lower than the wheel tops by the sag), a block at level 2. The band's
/// triangles carry the tone the painter lays the links on.
pub fn track_run(k: &VehicleConfig, lod: Lod, l: &TrackLayout) -> Mesh {
    let rule = k.rule("track_run");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let t = &k.gear.track;
    let (rr, rf) = (l.rear.2 + t.thickness_mm, l.front.2 + t.thickness_mm);
    let (rc, fc) = ((l.rear.0, l.rear.1), (l.front.0, l.front.1));
    let outline: Vec<[i32; 2]> = if lod.has(0) {
        let mut o = Vec::new();
        for a in [48, 56, 0, 8] {
            o.push(on(fc, rf, a));
        }
        o.push(on(fc, rf - t.sag_mm, 16));
        o.push(on(rc, rr - t.sag_mm, 16));
        for a in [24, 32, 40, 48] {
            o.push(on(rc, rr, a));
        }
        o
    } else if lod.has(1) {
        vec![
            on(fc, rf, 48),
            on(fc, rf, 0),
            on(fc, rf - t.sag_mm, 16),
            on(rc, rr - t.sag_mm, 16),
            on(rc, rr, 32),
            on(rc, rr, 48),
        ]
    } else {
        let top = (rc.1 + rr).max(fc.1 + rf) - t.sag_mm;
        vec![
            [l.rear.0 - rr, 0],
            [l.front.0 + rf, 0],
            [l.front.0 + rf, top],
            [l.rear.0 - rr, top],
        ]
    };
    extrude_z1(&outline, l.z0, l.z1, RUBBER).toned(k.paint.links.tone)
}

/// A shoe on an end arc: a rectangle standing on the band at angle `a` (steps of 1/64 turn) of the circle.
fn arc_shoe(k: &VehicleConfig, centre: (i32, i32), r_out: i32, a: i32, z: (i32, i32)) -> Mesh {
    let t = &k.gear.track;
    let (c, s) = (cos64(a), sin64(a));
    let base = on(centre, r_out - 20, a);
    let half = t.shoe_len_mm / 2;
    // Tangent (-s, c), normal (c, s).
    let along = |p: [i32; 2], d: i32| [p[0] - scale(d, s), p[1] + scale(d, c)];
    let up = |p: [i32; 2], h: i32| [p[0] + scale(h, c), p[1] + scale(h, s)];
    let (p0, p1) = (along(base, -half), along(base, half));
    let h = t.shoe_mm + 20;
    let quad = [p0, p1, up(p1, h), up(p0, h)];
    extrude_z1(&quad, z.0, z.1, RUBBER).toned(t.shoe_tone)
}

/// The shoes of a track (every second link): `arc_shoes` on each end arc and, on the top run outside the
/// covered span, a row at `shoe_pitch_mm` that dips by the sag in the middle. Level 0 only.
pub fn track_shoes(k: &VehicleConfig, lod: Lod, l: &TrackLayout) -> Mesh {
    let rule = k.rule("track_shoe");
    let mut m = Mesh::new();
    if !rule.on(lod) {
        return m;
    }
    let t = &k.gear.track;
    let z = (l.z0 + 20, l.z1 - 20);
    let (rr, rf) = (l.rear.2 + t.thickness_mm, l.front.2 + t.thickness_mm);
    let (rc, fc) = ((l.rear.0, l.rear.1), (l.front.0, l.front.1));
    let n = t.arc_shoes as i32;
    for i in 0..n {
        // The arcs run from the top (16) round the end to the bottom (48): front clockwise, rear counter.
        let step = 32 / (n + 1);
        m.add(arc_shoe(k, fc, rf, 16 - step * (i + 1), z));
        m.add(arc_shoe(k, rc, rr, 16 + step * (i + 1), z));
    }
    // The top run: the line from the rear top to the front top, shoes outside the covered span.
    let (x0, y0) = (rc.0, rc.1 + rr);
    let (x1, y1) = (fc.0, fc.1 + rf);
    let span = i64::from(x1 - x0);
    let mut x = x0 + t.shoe_pitch_mm;
    while x < x1 - t.shoe_pitch_mm / 2 {
        if x < l.covered.0 || x > l.covered.1 {
            let u = i64::from(x - x0);
            let line = i64::from(y0) + i64::from(y1 - y0) * u / span;
            let sag = i64::from(t.sag_mm) * 4 * u * (span - u) / (span * span);
            let lo = (line - i64::from(t.sag_mm)) as i32;
            let hi = (line - sag) as i32 + t.shoe_mm;
            m.add(
                plain_box(
                    [x - t.shoe_len_mm / 2, lo, z.0],
                    [x + t.shoe_len_mm / 2, hi, z.1],
                    RUBBER,
                )
                .toned(t.shoe_tone),
            );
        }
        x += t.shoe_pitch_mm;
    }
    m
}

/// Tread ribs on a tyre of the given radius and width (a wheeled vehicle's wheel): `ribs` blocks round the
/// rim, standing `rib_mm` proud. Level 0 only; the wheel's axis is `Z` from 0 to `width`.
pub fn tyre_tread(k: &VehicleConfig, lod: Lod, radius: i32, width: i32) -> Mesh {
    let rule = k.rule("tyre_tread");
    let mut m = Mesh::new();
    if !rule.on(lod) {
        return m;
    }
    let g = &k.gear.tyre_tread;
    let step = 64 / g.ribs as i32;
    for i in 0..g.ribs as i32 {
        let a = i * step;
        let q = [
            on_circle(radius - 10, a - step / 4, 64),
            on_circle(radius - 10, a + step / 4, 64),
            on_circle(radius + g.rib_mm, a + step / 4, 64),
            on_circle(radius + g.rib_mm, a - step / 4, 64),
        ];
        m.add(extrude_z1(&q, 0, width, RUBBER));
    }
    m
}
