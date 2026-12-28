//! The shared shells of the Veyran structures (WP11.14v0): a board-formed concrete hall with chamfered corners and
//! buttresses, a riveted grey-blue plate shed with a saw-tooth plate roof, a flat plate roof with a parapet and a steel
//! lattice gantry. Same rules as [`super::pieces`]: a function of the config, the palette and a [`Lod`], a coarser form
//! at every level (the vent has one form for levels 1 and 2). The measures that shape the shells are `veyran` of `assets/design/structures_v6.ron` (small
//! detail offsets stay in the code, as in `pieces.rs`); a recipe gives the place and size of its house.

use crate::kit::{Mat, Mesh, P, PLAIN, RECESS, SEAM, Tone};
use crate::v6::props::geo::{block, tri, tube};

use super::{Ctx, Palette};

/// A point on the ground plan (x, z).
type Xz = (i32, i32);

/// The materials of the shells.
#[derive(Clone, Copy)]
pub struct Skin {
    pub concrete: Mat,
    pub plate: Mat,
    pub dark: Mat,
    pub trim: Mat,
    pub void: Mat,
    /// The material of the window faces: `void` in the models; `arch_glass` while the window panes are listed
    /// ([`super::window_panes`]), so the same faces can be found.
    pub glass: Mat,
}

impl Skin {
    /// From the structures' palette (and the kit's near-black for openings and glazing).
    pub fn new(cx: &Ctx, pal: &Palette) -> Self {
        Self {
            concrete: pal.mat("st_concrete"),
            plate: pal.mat("st_plate"),
            dark: pal.mat("st_plate_dark"),
            trim: pal.mat("st_trim"),
            void: cx.k.mat("arch_dark"),
            glass: cx.k.mat(super::window_mat_name()),
        }
    }
}

/// A convex prism over the plan polygon `pts` (counter-clockwise or not) from `y0` to the height `top(x, z)`.
pub fn prism(pts: &[Xz], y0: i32, top: impl Fn(Xz) -> i32, mat: Mat, tone: Tone) -> Mesh {
    let n = pts.len();
    let cx = pts.iter().map(|p| i64::from(p.0)).sum::<i64>() / n as i64;
    let cz = pts.iter().map(|p| i64::from(p.1)).sum::<i64>() / n as i64;
    let at = |i: usize, y: i32| [pts[i].0, y, pts[i].1];
    let mut m = Mesh::new();
    for i in 0..n {
        let j = (i + 1) % n;
        let mid = (
            i64::from(pts[i].0 + pts[j].0) / 2 - cx,
            i64::from(pts[i].1 + pts[j].1) / 2 - cz,
        );
        // The edge's normal, turned away from the middle.
        let (dx, dz) = (
            i64::from(pts[j].0 - pts[i].0),
            i64::from(pts[j].1 - pts[i].1),
        );
        let s = if dz * mid.0 - dx * mid.1 >= 0 { 1 } else { -1 };
        let out = [s * dz, 0, -s * dx];
        let (a, b) = (at(i, y0), at(j, y0));
        let (c, d) = (at(j, top(pts[j])), at(i, top(pts[i])));
        tri(&mut m, a, b, c, mat, tone, out);
        tri(&mut m, a, c, d, mat, tone, out);
    }
    for i in 1..n - 1 {
        tri(
            &mut m,
            at(0, top(pts[0])),
            at(i, top(pts[i])),
            at(i + 1, top(pts[i + 1])),
            mat,
            tone,
            [0, 1, 0],
        );
    }
    m
}

/// One face of a wall from `a` to `b` on the plan: `out` is the outward unit normal in thousandths.
#[derive(Clone, Copy)]
struct Run {
    a: Xz,
    len: i32,
    dir: (i64, i64),
    out: (i64, i64),
}

impl Run {
    /// The run from `a` to `b` of a loop whose middle is `mid`.
    fn new(a: Xz, b: Xz, mid: Xz) -> Self {
        let (dx, dz) = (i64::from(b.0 - a.0), i64::from(b.1 - a.1));
        let len = (dx * dx + dz * dz).isqrt().max(1);
        let dir = (dx * 1000 / len, dz * 1000 / len);
        let mut out = (dir.1, -dir.0);
        if out.0 * i64::from(a.0 - mid.0) + out.1 * i64::from(a.1 - mid.1) < 0 {
            out = (-out.0, -out.1);
        }
        Self {
            a,
            len: len as i32,
            dir,
            out,
        }
    }

    /// The plan point `u` along the run and `d` outwards of its face.
    fn at(&self, u: i32, d: i32) -> Xz {
        let (u, d) = (i64::from(u), i64::from(d));
        (
            self.a.0 + ((self.dir.0 * u + self.out.0 * d) / 1000) as i32,
            self.a.1 + ((self.dir.1 * u + self.out.1 * d) / 1000) as i32,
        )
    }

    /// A box on the face: `u0..u1` along, `d0..d1` outwards, `y0..y1`.
    fn slab(&self, u: (i32, i32), d: (i32, i32), y: (i32, i32), mat: Mat, tone: Tone) -> Mesh {
        let pts = [
            self.at(u.0, d.0),
            self.at(u.1, d.0),
            self.at(u.1, d.1),
            self.at(u.0, d.1),
        ];
        prism(&pts, y.0, |_| y.1, mat, tone)
    }

    /// A flat mark `d` mm before the face.
    fn mark(&self, u: (i32, i32), d: i32, y: (i32, i32), mat: Mat, tone: Tone) -> Mesh {
        let p = |u: i32, y: i32| {
            let q = self.at(u, d);
            [q.0, y, q.1]
        };
        let out = [self.out.0, 0, self.out.1];
        let mut m = Mesh::new();
        tri(
            &mut m,
            p(u.0, y.0),
            p(u.1, y.0),
            p(u.1, y.1),
            mat,
            tone,
            out,
        );
        tri(
            &mut m,
            p(u.0, y.0),
            p(u.1, y.1),
            p(u.0, y.1),
            mat,
            tone,
            out,
        );
        m
    }
}

/// The octagon of a house `(x0, z0, x1, z1)` with its corners chamfered.
pub fn chamfered((x0, z0, x1, z1): (i32, i32, i32, i32), c: i32) -> [Xz; 8] {
    [
        (x0 + c, z0),
        (x1 - c, z0),
        (x1, z0 + c),
        (x1, z1 - c),
        (x1 - c, z1),
        (x0 + c, z1),
        (x0, z1 - c),
        (x0, z0 + c),
    ]
}

/// The concrete hall: walls of height `h` round `rect`, board-form lift lines and tie holes, a plinth, buttresses on
/// the sides and back, slit windows, a gate `gate` (width, height) in the +z wall with two riveted leaves, a parapet
/// and the crimson trim under it.
pub fn concrete_hall(
    cx: &Ctx,
    s: Skin,
    rect: (i32, i32, i32, i32),
    h: i32,
    gate: (i32, i32),
) -> Mesh {
    concrete_hall_slits(cx, s, rect, h, gate, |_| Some(SLIT_OFFSET))
}

/// A window to be seated on a wall once the building stands: `at` its foot centre on the wall face, `out` the face's
/// outward normal, `half` half its width, `height` from foot to the top of the glass or hood.
#[derive(Clone, Copy, Debug)]
pub(super) struct Seat {
    pub at: P,
    pub out: (i32, i32),
    pub half: i32,
    pub height: i32,
}

/// How far a window slides along its wall, at most, and in what steps (mm).
const SEAT_REACH: i32 = 1800;
const SEAT_STEP: i32 = 50;

/// Where the window of `seat` goes: the nearest place along its wall at which nothing of `body` stands in front of it
/// and the wall is still behind both its sides. `None`: there is no such place, the window is left out. A window
/// that a buttress, pier or neighbouring wall ran through showed them cutting across its lit pane.
pub(super) fn seat(body: &Mesh, seat: Seat) -> Option<P> {
    let Seat {
        at: [x, y, z],
        out: (ox, oz),
        half,
        height,
    } = seat;
    let (ax, az) = (oz.abs(), ox.abs());
    // The box from `u0` to `u1` along the wall and `d0` to `d1` out of it.
    let zone = |shift: i32, (u0, u1): (i32, i32), (d0, d1): (i32, i32), (y0, y1): (i32, i32)| {
        let p = |u: i32, d: i32, v: i32| {
            [
                x + ax * (shift + u) + ox * d,
                v,
                z + az * (shift + u) + oz * d,
            ]
        };
        let (a, b) = (p(u0, d0, y0), p(u1, d1, y1));
        (
            std::array::from_fn(|i| a[i].min(b[i])),
            std::array::from_fn(|i| a[i].max(b[i])),
        )
    };
    let hit = |(lo, hi): (P, P)| body.tris.iter().any(|t| crosses(t.v, lo, hi));
    (0..=SEAT_REACH / SEAT_STEP)
        .flat_map(|k| [k * SEAT_STEP, -k * SEAT_STEP])
        .find(|&s| {
            !hit(zone(s, (-half, half), (30, 400), (y + 20, y + height)))
                && [-half, half - 40]
                    .iter()
                    .all(|&u| hit(zone(s, (u, u + 40), (-60, 5), (y + 20, y + height))))
        })
        .map(|s| [x + ax * s, y, z + az * s])
}

/// Whether the triangle has area inside the box (clipped against its six faces).
fn crosses(tri: [P; 3], lo: P, hi: P) -> bool {
    if (0..3).any(|a| tri.iter().all(|v| v[a] <= lo[a]) || tri.iter().all(|v| v[a] >= hi[a])) {
        return false;
    }
    let mut poly: Vec<[f64; 3]> = tri.iter().map(|v| v.map(f64::from)).collect();
    for a in 0..3 {
        for (bound, sign) in [(f64::from(lo[a]), 1.0), (f64::from(hi[a]), -1.0)] {
            let inside = |p: &[f64; 3]| (p[a] - bound) * sign;
            let mut next = Vec::new();
            for i in 0..poly.len() {
                let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
                let (dp, dq) = (inside(&p), inside(&q));
                if dp >= 0.0 {
                    next.push(p);
                }
                if dp * dq < 0.0 {
                    let t = dp / (dp - dq);
                    next.push(std::array::from_fn(|k| p[k] + (q[k] - p[k]) * t));
                }
            }
            poly = next;
            if poly.len() < 3 {
                return false;
            }
        }
    }
    true
}

/// The slit windows of a [`concrete_hall_slits`] wall set with `|_| None`, added after everything that could stand in
/// front of them, each in a free place of its wall ([`seat`]).
pub(super) fn add_slits(body: &mut Mesh, cx: &Ctx, s: Skin, rect: (i32, i32, i32, i32), h: i32) {
    if cx.lod.0 > 1 {
        return;
    }
    let pts = chamfered(rect, cx.c.veyran.chamfer_mm);
    let mid = ((rect.0 + rect.2) / 2, (rect.1 + rect.3) / 2);
    for i in [0, 2, 6] {
        let r = Run::new(pts[i], pts[(i + 1) % 8], mid);
        let n = (r.len / 2600).max(1);
        for j in 0..n {
            let u = r.len * (2 * j + 1) / (2 * n) + SLIT_OFFSET;
            if u + 500 > r.len {
                continue;
            }
            let y = h - 1700;
            let p = r.at(u, 0);
            let wish = Seat {
                at: [p.0, y, p.1],
                out: (r.out.0.signum() as i32, r.out.1.signum() as i32),
                half: 500,
                height: 520,
            };
            let Some([x, _, z]) = seat(body, wish) else {
                continue;
            };
            // Back to the distance along the wall.
            let start = r.at(0, 0);
            let u = if wish.out.0 == 0 {
                (x - start.0).abs()
            } else {
                (z - start.1).abs()
            };
            slit_window(body, s, &r, u, y);
        }
    }
}

/// One slit window at `u` along the wall with its steel hood.
fn slit_window(m: &mut Mesh, s: Skin, r: &Run, u: i32, y: i32) {
    m.add(r.mark((u - 420, u + 420), 25, (y, y + 420), s.glass, PLAIN));
    m.add(r.slab(
        (u - 500, u + 500),
        (0, 160),
        (y + 440, y + 520),
        s.dark,
        PLAIN,
    ));
}

/// Where a slit window wants to be, past the middle of its share of the wall.
const SLIT_OFFSET: i32 = 650;

/// [`concrete_hall`] with its own slit windows: `slit` gives, for a wall of the chamfered outline (0, 2 and 6), how far
/// from the wall's middle its window stands, or nothing for a blind wall.
pub fn concrete_hall_slits(
    cx: &Ctx,
    s: Skin,
    rect: (i32, i32, i32, i32),
    h: i32,
    gate: (i32, i32),
    slit: impl Fn(usize) -> Option<i32>,
) -> Mesh {
    let v = &cx.c.veyran;
    let lod = cx.lod.0;
    let pts = chamfered(rect, v.chamfer_mm);
    let mid = ((rect.0 + rect.2) / 2, (rect.1 + rect.3) / 2);
    let t = v.wall_mm;
    let top = h + v.parapet_mm;
    let mut m = Mesh::new();
    if lod >= 2 {
        for i in 0..8 {
            let r = Run::new(pts[i], pts[(i + 1) % 8], mid);
            m.add(r.mark((0, r.len), 0, (0, top), s.concrete, PLAIN));
            // The inner face looks into the hall, seen over the open top.
            let inner = |u: i32, y: i32| {
                let p = r.at(u, -t);
                [p.0, y, p.1]
            };
            let back = [-r.out.0, 0, -r.out.1];
            let (a, b) = (inner(0, 0), inner(r.len, 0));
            let (c, d) = (inner(r.len, top), inner(0, top));
            tri(&mut m, a, b, c, s.concrete, 800, back);
            tri(&mut m, a, c, d, s.concrete, 800, back);
            let q = [r.at(0, -t), r.at(r.len, -t), r.at(r.len, 0), r.at(0, 0)];
            let p = |i: usize| [q[i].0, top, q[i].1];
            tri(&mut m, p(0), p(1), p(2), s.concrete, 850, [0, 1, 0]);
            tri(&mut m, p(0), p(2), p(3), s.concrete, 850, [0, 1, 0]);
            m.add(r.mark((0, r.len), 20, (h - v.trim_mm.0, h), s.trim, PLAIN));
            if i == 4 && !cx.bare {
                let (g0, g1) = ((r.len - gate.0) / 2, (r.len + gate.0) / 2);
                m.add(r.mark((g0, g1), 25, (0, gate.1), s.plate, PLAIN));
            }
        }
        return m;
    }
    for i in 0..8 {
        let r = Run::new(pts[i], pts[(i + 1) % 8], mid);
        let front = i == 4;
        let (g0, g1) = ((r.len - gate.0) / 2, (r.len + gate.0) / 2);
        let parts: Vec<((i32, i32), (i32, i32))> = if front {
            vec![
                ((0, g0), (0, top)),
                ((g1, r.len), (0, top)),
                ((g0, g1), (gate.1, top)),
            ]
        } else {
            vec![((0, r.len), (0, top))]
        };
        for &(u, y) in &parts {
            m.add(r.slab(u, (-t, 0), y, s.concrete, PLAIN));
        }
        // The plinth and the lift lines, broken by the gate.
        for &(u, y) in parts.iter().filter(|p| p.1.0 == 0) {
            m.add(r.slab(u, (0, v.plinth_mm.1), (0, v.plinth_mm.0), s.concrete, 820));
            if lod == 0 {
                let mut ly = y.0 + v.lift_mm * 2;
                while ly < h {
                    m.add(r.mark(u, 12, (ly, ly + 45), s.concrete, RECESS));
                    let mut tx = u.0 + 500;
                    while tx < u.1 - 300 {
                        m.add(r.mark((tx, tx + 80), 14, (ly - 330, ly - 250), s.void, PLAIN));
                        tx += 1300;
                    }
                    ly += v.lift_mm;
                }
                // Water stains running down from the parapet.
                let mut sx = u.0 + 700;
                let mut k = i as u32;
                while sx < u.1 - 400 {
                    let drop = 900 + (crate::stages::hash(k * 31 + 7) % 2200) as i32;
                    m.add(r.mark((sx, sx + 160), 16, (h - drop, h - 160), s.concrete, 700));
                    sx += 1700;
                    k += 1;
                }
            }
        }
        // Crimson trim under the parapet, a dark cap on it.
        let (th, td) = v.trim_mm;
        m.add(r.slab((0, r.len), (0, td), (h - th, h), s.trim, PLAIN));
        m.add(r.slab(
            (0, r.len),
            (-t - 60, td + 40),
            (top, top + 140),
            s.concrete,
            850,
        ));
        // Buttresses (sides and back).
        let (bw, foot, head, pitch) = v.buttress_mm;
        if (0..=2).contains(&i) || i == 6 {
            let n = if i % 2 == 0 {
                (r.len / pitch).max(1)
            } else {
                0
            };
            for j in 0..=n {
                if n == 0 {
                    break;
                }
                let u = 300 + (r.len - 600) * j / n;
                let (u0, u1) = (u - bw / 2, u + bw / 2);
                let q = [r.at(u0, 0), r.at(u1, 0), r.at(u1, foot), r.at(u0, foot)];
                // The sloped head: high at the wall, lower at the outer edge.
                let high = h - 500;
                let low = high - (foot - head) * 3;
                let inner = [q[0], q[1]];
                m.add(prism(
                    &q,
                    0,
                    |p| if inner.contains(&p) { high } else { low },
                    s.concrete,
                    920,
                ));
            }
        }
        // Slit windows with a steel hood.
        if lod <= 1
            && i % 2 == 0
            && i != 4
            && let Some(off) = slit(i)
        {
            let n = (r.len / 2600).max(1);
            for j in 0..n {
                let u = r.len * (2 * j + 1) / (2 * n) + off;
                if u + 500 > r.len {
                    continue;
                }
                let y = h - 1700;
                slit_window(&mut m, s, &r, u, y);
            }
        }
        if front {
            // Steel frame, leaves with seams, rivets and a crimson lintel line.
            for u in [(g0 - 220, g0), (g1, g1 + 220)] {
                m.add(r.slab(u, (-t, 220), (0, gate.1), s.dark, PLAIN));
            }
            m.add(r.slab(
                (g0 - 220, g1 + 220),
                (-t, 260),
                (gate.1, gate.1 + 320),
                s.dark,
                PLAIN,
            ));
            let open = if cx.bare { 0 } else { gate.0 };
            if open > 0 {
                let mu = (g0 + g1) / 2;
                for (u0, u1) in [(g0, mu - 25), (mu + 25, g1)] {
                    m.add(r.slab((u0, u1), (-220, -120), (60, gate.1 - 40), s.plate, PLAIN));
                    if lod == 0 {
                        let mut y = 500;
                        while y < gate.1 - 200 {
                            m.add(r.mark((u0, u1), -110, (y, y + 60), s.plate, SEAM));
                            let mut u = u0 + 150;
                            while u < u1 - 100 {
                                m.add(r.mark((u, u + 70), -105, (y + 130, y + 200), s.dark, PLAIN));
                                u += 380;
                            }
                            y += 850;
                        }
                    }
                }
                m.add(r.slab((g0, g1), (-120, -100), (0, 60), s.void, PLAIN));
            }
        }
    }
    m
}

/// A plate deck over `rect` (chamfered like the hall) at height `y`, in `nx` x `nz` plates with dark seams, on steel
/// purlins that show where a plate of `holes` (index x + nx * z) is gone. Returns the deck and the scar of every hole.
pub fn flat_roof(
    cx: &Ctx,
    s: Skin,
    rect: (i32, i32, i32, i32),
    y: i32,
    (nx, nz): (i32, i32),
    holes: &[i32],
) -> (Mesh, Vec<(P, i32)>) {
    let (x0, z0, x1, z1) = rect;
    let c = cx.c.veyran.chamfer_mm;
    let mut m = Mesh::new();
    let mut scars = Vec::new();
    let seam = cx.c.veyran.plate_mm.1;
    if cx.lod.0 >= 2 && holes.is_empty() {
        m.add(prism(&chamfered(rect, c), y - 130, |_| y, s.plate, 940));
        return (m, scars);
    }
    // Purlins across x, under the plate edges.
    for j in (0..=nz).filter(|_| cx.lod.0 < 2) {
        let z = z0 + (z1 - z0) * j / nz;
        let z = z.clamp(z0 + 200, z1 - 200);
        let inset = if j == 0 || j == nz { c } else { 0 };
        m.add(block(
            [x0 + inset, y - 420, z - 90],
            [x1 - inset, y - 130, z + 90],
            s.dark,
            PLAIN,
        ));
    }
    for i in 0..nx {
        for j in 0..nz {
            let (ax, bx) = (x0 + (x1 - x0) * i / nx, x0 + (x1 - x0) * (i + 1) / nx);
            let (az, bz) = (z0 + (z1 - z0) * j / nz, z0 + (z1 - z0) * (j + 1) / nz);
            if holes.contains(&(i + nx * j)) {
                scars.push((
                    [(ax + bx) / 2, y, (az + bz) / 2],
                    (bx - ax).min(bz - az) / 2,
                ));
                continue;
            }
            let (ax, bx, az, bz) = (ax + seam / 2, bx - seam / 2, az + seam / 2, bz - seam / 2);
            let mut q = Vec::new();
            for (px, pz, first, last) in [
                (ax, az, (0, c), (c, 0)),
                (bx, az, (-c, 0), (0, c)),
                (bx, bz, (0, -c), (-c, 0)),
                (ax, bz, (c, 0), (0, -c)),
            ] {
                let outer = (px - x0).abs() < seam && (pz - z0).abs() < seam
                    || (x1 - px).abs() < seam && (pz - z0).abs() < seam
                    || (x1 - px).abs() < seam && (z1 - pz).abs() < seam
                    || (px - x0).abs() < seam && (z1 - pz).abs() < seam;
                if outer {
                    q.push((px + first.0, pz + first.1));
                    q.push((px + last.0, pz + last.1));
                } else {
                    q.push((px, pz));
                }
            }
            let tone = 880 + (crate::stages::hash((i + 7 * j) as u32) % 200) as u16;
            m.add(prism(&q, y - 130, |_| y, s.plate, tone));
            if cx.lod.0 == 0 {
                for k in 1..5 {
                    let rx = ax + (bx - ax) * k / 5;
                    for rz in [az + 160, bz - 160] {
                        m.add(block(
                            [rx - 40, y, rz - 40],
                            [rx + 40, y + 35, rz + 40],
                            s.dark,
                            PLAIN,
                        ));
                    }
                }
            }
        }
    }
    (m, scars)
}

/// The height of the saw-tooth roof at `z`: each tooth climbs towards -z to its glazed face, so the plates face the
/// game camera (+z).
pub fn tooth_y(
    rect: (i32, i32, i32, i32),
    teeth: i32,
    eave: i32,
    rise: i32,
    tooth: i32,
    z: i32,
) -> i32 {
    let len = (rect.3 - rect.1) / teeth;
    eave + rise * (rect.1 + len * (tooth + 1) - z) / len
}

/// The riveted plate shed: a concrete plinth, plate walls with seams, rivet rows and corner angles round `rect` up to
/// `eave`, a door in +z, the crimson trim, a saw-tooth plate roof of `teeth` teeth with glazed faces looking -z (away from the
/// game camera), gable parapets following the teeth and rafters that show where a plate of `holes` (tooth, third across)
/// is gone.
pub fn plate_shed(
    cx: &Ctx,
    s: Skin,
    rect: (i32, i32, i32, i32),
    eave: i32,
    teeth: i32,
    holes: &[(i32, i32)],
) -> (Mesh, Vec<(P, i32)>) {
    let v = &cx.c.veyran;
    let lod = cx.lod.0;
    let (x0, z0, x1, z1) = rect;
    let mid = ((x0 + x1) / 2, (z0 + z1) / 2);
    let rise = v.tooth_rise_mm;
    let (pitch, seam, rivet, rpitch) = v.plate_mm;
    let t = 200;
    let mut m = Mesh::new();
    let corners = [(x0, z0), (x1, z0), (x1, z1), (x0, z1)];
    for i in 0..4 {
        let r = Run::new(corners[i], corners[(i + 1) % 4], mid);
        let front = i == 2;
        let (dw, dh) = (1500, 2500);
        let (d0, d1) = ((r.len - dw) / 2, (r.len + dw) / 2);
        let parts: Vec<((i32, i32), (i32, i32))> = if front {
            vec![
                ((0, d0), (0, eave)),
                ((d1, r.len), (0, eave)),
                ((d0, d1), (dh, eave)),
            ]
        } else {
            vec![((0, r.len), (0, eave))]
        };
        for &(u, y) in &parts {
            m.add(r.slab(u, (-t, 0), y, s.plate, PLAIN));
            if y.0 == 0 {
                m.add(r.slab(u, (0, v.plinth_mm.1), (0, v.plinth_mm.0), s.concrete, 850));
            }
            if lod == 0 {
                for yy in [v.plinth_mm.0 + 150, (eave + v.plinth_mm.0) / 2, eave - 330] {
                    if yy < y.0 {
                        continue;
                    }
                    let mut p = u.0 + rpitch / 2;
                    while p < u.1 - rivet {
                        m.add(r.mark((p, p + rivet), 22, (yy, yy + rivet), s.dark, PLAIN));
                        p += rpitch;
                    }
                }
                m.add(r.mark(
                    u,
                    8,
                    (
                        (eave + v.plinth_mm.0) / 2 + 100,
                        (eave + v.plinth_mm.0) / 2 + 160,
                    ),
                    s.plate,
                    SEAM,
                ));
            }
        }
        if lod <= 1 {
            let n = (r.len / pitch).max(1);
            for j in 0..=n {
                let u = (r.len * j / n).clamp(0, r.len - seam);
                if front && u + seam > d0 && u < d1 {
                    continue;
                }
                let tone = if j == 0 || j == n { 700 } else { 900 };
                m.add(r.slab((u, u + seam), (0, 40), (v.plinth_mm.0, eave), s.dark, tone));
                if lod == 0 && j < n && j % 2 == 1 {
                    // Rust and soot streaks under the eave.
                    let drop =
                        700 + (crate::stages::hash((i as u32) * 41 + j as u32) % 1500) as i32;
                    m.add(r.mark(
                        (u + 300, u + 440),
                        12,
                        (eave - drop, eave - 200),
                        s.plate,
                        640,
                    ));
                }
            }
        }
        let (th, td) = v.trim_mm;
        m.add(r.slab((0, r.len), (0, td), (eave - th, eave), s.trim, PLAIN));
        if front {
            for u in [(d0 - 140, d0), (d1, d1 + 140)] {
                m.add(r.slab(u, (-t, 120), (0, dh), s.dark, PLAIN));
            }
            m.add(r.slab(
                (d0 - 140, d1 + 140),
                (-t, 420),
                (dh, dh + 160),
                s.dark,
                PLAIN,
            ));
            if !cx.bare {
                m.add(r.slab((d0, d1), (-150, -90), (0, dh), s.dark, 850));
                m.add(r.mark((d0 + 250, d1 - 250), -80, (1500, 1800), s.glass, PLAIN));
            }
        }
    }
    let len = (z1 - z0) / teeth;
    let mut scars = Vec::new();
    for k in 0..teeth {
        let (az, bz) = (z0 + len * k, z0 + len * (k + 1));
        let y = |z: i32| tooth_y(rect, teeth, eave, rise, k, z);
        // Gable parapets: a sloped plate fin on both sides, a dark coping (level 2: the fin's two faces only).
        for (gx0, gx1) in [(x0 - 60, x0 + t), (x1 - t, x1 + 60)] {
            let q = [(gx0, az), (gx1, az), (gx1, bz), (gx0, bz)];
            if lod >= 2 {
                let x = (gx0 + gx1) / 2;
                for side in [-1, 1] {
                    let (a, b, c) = ([x, eave, az], [x, y(az) + 220, az], [x, eave + 220, bz]);
                    tri(&mut m, a, b, c, s.plate, 940, [side, 0, 0]);
                }
                continue;
            }
            m.add(prism(&q, eave, |p| y(p.1) + 220, s.plate, 940));
            m.add(prism(&q, eave + 200, |p| y(p.1) + 300, s.dark, PLAIN));
        }
        // Rafters along the slope.
        for i in (0..=3).filter(|_| lod <= 1) {
            let x = (x0 + (x1 - x0) * i / 3).clamp(x0 + t, x1 - t - 120);
            m.add(tube(
                [x + 60, y(az) - 140, az],
                [x + 60, eave - 60, bz],
                70,
                70,
                4,
                s.dark,
                PLAIN,
            ));
            m.add(block(
                [x, eave, az + 20],
                [x + 120, y(az), az + 140],
                s.dark,
                PLAIN,
            ));
        }
        // The slope: three plates across.
        for i in 0..3 {
            let (ax, bx) = (
                x0 + t + (x1 - x0 - 2 * t) * i / 3 + seam / 2,
                x0 + t + (x1 - x0 - 2 * t) * (i + 1) / 3 - seam / 2,
            );
            if holes.contains(&(k, i)) {
                scars.push(([(ax + bx) / 2, y(az + len / 2), az + len / 2], len / 2));
                continue;
            }
            let tone = 850 + (crate::stages::hash((i + 3 * k) as u32 + 11) % 230) as u16;
            let p = |x: i32, z: i32, d: i32| [x, y(z) + d, z];
            let up = [0, i64::from(len), i64::from(rise)];
            let down = [0, -i64::from(len), -i64::from(rise)];
            for (d, out) in [(0, up), (-90, down)] {
                tri(
                    &mut m,
                    p(ax, az, d),
                    p(bx, az, d),
                    p(bx, bz, d),
                    s.plate,
                    tone,
                    out,
                );
                tri(
                    &mut m,
                    p(ax, az, d),
                    p(bx, bz, d),
                    p(ax, bz, d),
                    s.plate,
                    tone,
                    out,
                );
            }
            if lod == 0 {
                for j in 1..4 {
                    let rx = ax + (bx - ax) * j / 4;
                    m.add(tube(p(rx, az, 20), p(rx, bz, 20), 30, 30, 3, s.dark, PLAIN));
                }
            }
        }
        // The glazed face at the high end, its mullions, the ridge cap, and a vent on the slope.
        if !cx.bare {
            let top = y(az) - 90;
            // One pane per bay, none under a fallen plate.
            if cx.wear < 2 && lod <= 1 {
                for i in (0..3).filter(|&i| !holes.contains(&(k, i))) {
                    let w = x1 - x0 - 2 * t;
                    m.add(block(
                        [x0 + t + w * i / 3 + 60, eave, az + 70],
                        [x0 + t + w * (i + 1) / 3 - 60, top, az + 120],
                        s.glass,
                        PLAIN,
                    ));
                }
            }
            if lod <= 1 {
                for i in 0..=8 {
                    let x = x0 + t + (x1 - x0 - 2 * t - 80) * i / 8;
                    m.add(block(
                        [x, eave, az + 20],
                        [x + 80, top, az + 70],
                        s.dark,
                        PLAIN,
                    ));
                }
            }
            m.add(block(
                [x0, top, az - 30],
                [x1, top + 130, az + 160],
                s.dark,
                PLAIN,
            ));
            let vx = x1 - 1100 - 500 * k;
            if cx.wear == 0 {
                m.add(vent(
                    cx,
                    s,
                    [vx, y(az + len / 2) - 150, az + len / 2],
                    560,
                    520,
                ));
            }
        }
    }
    // Louvres and a junction box on the side walls.
    if lod == 0 && !cx.bare {
        for (x, o) in [(x0, -1), (x1, 1)] {
            for z in [z0 + 1300, z1 - 1900] {
                m.add(block(
                    [x.min(x + o * 90), 1500, z],
                    [x.max(x + o * 90), 2400, z + 900],
                    s.dark,
                    PLAIN,
                ));
                for i in 0..5 {
                    let y = 1580 + 160 * i;
                    m.add(block(
                        [x.min(x + o * 120), y, z + 60],
                        [x.max(x + o * 120), y + 70, z + 840],
                        s.void,
                        PLAIN,
                    ));
                }
            }
        }
    }
    (m, scars)
}

/// One lattice tower of the gantry at `(x, z)`: four chords leaning in, a ring every bay, zigzag braces.
fn tower(cx: &Ctx, mat: Mat, (x, z): Xz, h: i32) -> Mesh {
    let (foot, head, r, bay, _) = cx.c.veyran.lattice_mm;
    let mut m = Mesh::new();
    let signs = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
    let at = |(sx, sz): (i32, i32), y: i32| {
        let w = (foot + (head - foot) * y / h) / 2;
        [x + sx * w, y, z + sz * w]
    };
    for sg in signs {
        m.add(tube(at(sg, 0), at(sg, h), r, r, 4, mat, PLAIN));
    }
    if cx.lod.0 >= 2 {
        return m;
    }
    let n = if cx.lod.0 == 0 { (h / bay).max(1) } else { 2 };
    for i in 0..n {
        let (y0, y1) = (h * i / n, h * (i + 1) / n);
        for f in 0..4 {
            let (a, b) = (signs[f], signs[(f + 1) % 4]);
            let (p, q) = if (i + f as i32) % 2 == 0 {
                (a, b)
            } else {
                (b, a)
            };
            m.add(tube(
                at(p, y0),
                at(q, y1),
                r * 6 / 10,
                r * 6 / 10,
                3,
                mat,
                PLAIN,
            ));
            if cx.lod.0 == 0 {
                m.add(tube(
                    at(a, y1),
                    at(b, y1),
                    r * 6 / 10,
                    r * 6 / 10,
                    3,
                    mat,
                    PLAIN,
                ));
            }
        }
    }
    m
}

/// The lattice gantry along x from `x0` to `x1` at depth `z`, `h` high: two towers on concrete feet, a lattice box
/// girder, a trolley with cable and hook at `trolley`, a crimson rail line. `fallen`: the -x tower is a stump and the
/// girder leans from the other one down to the ground.
pub fn lattice_gantry(
    cx: &Ctx,
    s: Skin,
    (x0, x1): (i32, i32),
    z: i32,
    h: i32,
    trolley: i32,
    fallen: bool,
) -> Mesh {
    let (foot, _, r, bay, depth) = cx.c.veyran.lattice_mm;
    let mut m = Mesh::new();
    for x in [x0, x1] {
        m.add(block(
            [x - foot / 2 - 150, 0, z - foot / 2 - 150],
            [x + foot / 2 + 150, 320, z + foot / 2 + 150],
            s.concrete,
            PLAIN,
        ));
    }
    m.add(tower(cx, s.dark, (x1, z), h));
    let w = depth / 2;
    let (a, b) = if fallen {
        m.add(tower(cx, s.dark, (x0, z), h / 4));
        ((x0 + 900, 100), (x1, h))
    } else {
        m.add(tower(cx, s.dark, (x0, z), h));
        ((x0 - 500, h), (x1 + 500, h))
    };
    let n = if cx.lod.0 == 0 {
        ((b.0 - a.0) / bay).max(2)
    } else {
        3
    };
    let at = |i: i32, dy: i32, sz: i32| {
        [
            a.0 + (b.0 - a.0) * i / n,
            a.1 + (b.1 - a.1) * i / n + dy,
            z + sz * w,
        ]
    };
    for sz in [-1, 1] {
        for dy in [0, depth] {
            m.add(tube(at(0, dy, sz), at(n, dy, sz), r, r, 4, s.dark, PLAIN));
        }
        if cx.lod.0 < 2 {
            for i in 0..n {
                let (p, q) = if i % 2 == 0 { (0, depth) } else { (depth, 0) };
                m.add(tube(
                    at(i, p, sz),
                    at(i + 1, q, sz),
                    r * 6 / 10,
                    r * 6 / 10,
                    3,
                    s.dark,
                    PLAIN,
                ));
                m.add(tube(
                    at(i, 0, sz),
                    at(i, depth, sz),
                    r * 6 / 10,
                    r * 6 / 10,
                    3,
                    s.dark,
                    PLAIN,
                ));
            }
        }
    }
    if !fallen {
        m.add(block(
            [x0 - 500, h - 80, z - w - 90],
            [x1 + 500, h, z + w + 90],
            s.dark,
            800,
        ));
        m.add(block(
            [x0 - 500, h - 60, z + w + 90],
            [x1 + 500, h - 10, z + w + 110],
            s.trim,
            PLAIN,
        ));
        m.add(block(
            [trolley - 450, h + depth, z - w - 60],
            [trolley + 450, h + depth + 350, z + w + 60],
            s.plate,
            PLAIN,
        ));
        if cx.lod.0 < 2 {
            m.add(tube(
                [trolley, h, z],
                [trolley, h - 1600, z],
                25,
                25,
                3,
                s.void,
                PLAIN,
            ));
            m.add(block(
                [trolley - 180, h - 1950, z - 130],
                [trolley + 180, h - 1600, z + 130],
                s.dark,
                PLAIN,
            ));
        }
    }
    m
}

/// A roof or wall vent: a plate trunk with a louvred hood, `w` wide and `h` high, its foot at `at`.
pub fn vent(cx: &Ctx, s: Skin, at: P, w: i32, h: i32) -> Mesh {
    let [x, y, z] = at;
    let r = w / 2;
    let mut m = block(
        [x - r * 7 / 10, y, z - r * 7 / 10],
        [x + r * 7 / 10, y + h, z + r * 7 / 10],
        s.plate,
        880,
    );
    m.add(block(
        [x - r, y + h, z - r],
        [x + r, y + h + h / 4, z + r],
        s.dark,
        PLAIN,
    ));
    if cx.lod.0 == 0 {
        for k in 1..4 {
            let yy = y + h * k / 4;
            m.add(block(
                [x - r * 8 / 10, yy, z + r * 7 / 10],
                [x + r * 8 / 10, yy + 50, z + r * 7 / 10 + 40],
                s.void,
                PLAIN,
            ));
        }
    }
    m
}

/// A steel ladder up a wall face that looks along +x (`out` 1) or -x (-1), its rails at `z`.
pub fn ladder(cx: &Ctx, s: Skin, x: i32, z: i32, h: i32, out: i32) -> Mesh {
    let mut m = Mesh::new();
    if cx.lod.0 >= 2 {
        return m;
    }
    let lx = x + out * 160;
    for zz in [z - 220, z + 220] {
        m.add(tube(
            [lx, 0, zz],
            [lx, h + 600, zz],
            35,
            35,
            4,
            s.dark,
            PLAIN,
        ));
    }
    if cx.lod.0 == 0 {
        let mut y = 300;
        while y < h + 400 {
            m.add(tube(
                [lx, y, z - 220],
                [lx, y, z + 220],
                22,
                22,
                3,
                s.dark,
                PLAIN,
            ));
            y += 320;
        }
    }
    m
}

/// A worn stencil band on the ground or a flat roof at `y`, `w` by `d`: slanted bars with gaps, each broken once at
/// its own place (WP11.14v1: a painted mark, not a blue rectangle).
pub fn stencil(lod: u8, x: i32, z: i32, w: i32, d: i32, y: i32, team: Mat) -> Mesh {
    // Far off a band is one patch.
    if lod >= 2 {
        let q = [
            [x, y, z],
            [x + w, y, z],
            [x + w, y, z + d * 3 / 4],
            [x, y, z + d * 3 / 4],
        ];
        let mut m = Mesh::new();
        m.face(&q, team, [0, 1, 0]);
        return m;
    }
    let mut m = Mesh::new();
    let n = (d / if lod == 0 { 420 } else { 800 }).max(1);
    let (step, skew) = (d / n, (w / 6).min(d / n));
    let bar = step * 6 / 10;
    for i in 0..n {
        let z0 = z + i * step;
        let h = crate::stages::hash((x as u32) ^ (z0 as u32).wrapping_mul(31));
        let cut = w * (350 + (h % 350) as i32) / 1000;
        for (a, b) in [(0, cut - 60), (cut + 60, w - (h >> 7) as i32 % (w / 8))] {
            let at = |u: i32, v: i32| [x + u, y, z0 + v + skew * u / w];
            m.face(
                &[at(a, 0), at(b, 0), at(b, bar), at(a, bar)],
                team,
                [0, 1, 0],
            );
        }
    }
    m
}
