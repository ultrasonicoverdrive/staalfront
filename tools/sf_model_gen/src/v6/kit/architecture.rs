//! The architecture pieces of the v6 kit (WP11.12i): pitched roofs with tile rows or corrugated sheets and holes for
//! damage, chimneys, dormers, walls with window and door frames and shutters, barn doors, timber frames. Every piece is
//! a function of the [`ArchConfig`] (the numbers of `assets/design/model_paint_arch.ron`) and a [`Lod`], returns a
//! [`Mesh`] in its own frame and is thinner at every level (LOD2 is plain blocks). Frames: x along the length, y up,
//! the front of a wall or a dormer towards `+z`; a roof has its ridge along x, its wall plate at y = 0.
//!
//! What a surface looks like (brick, plaster, planks, tile, corrugated rust) is the painter's business
//! (`arch_paint`): a piece names its materials, no more. Boxes are the 12-triangle plain boxes of `props::geo::block`.

use crate::kit::{Lod, Mesh, P};
use crate::v6::props::built::prism;
use crate::v6::props::geo::{block, tri, tube};

use super::arch_config::ArchConfig;

/// A box of 12 triangles in the material `name`.
fn bx(k: &ArchConfig, lo: P, hi: P, name: &str) -> Mesh {
    block(lo, hi, k.mat(name), 1000)
}

/// What a roof is covered with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Covering {
    /// Rows of clay tiles, each row a slab that laps over the one below.
    Tile,
    /// Corrugated sheets down the slope.
    Corrugated,
}

/// A hole in a roof: the tiles (or sheets) are gone and the rafters show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hole {
    /// `1` the slope towards `+z`, `-1` the one towards `-z`.
    pub side: i32,
    /// From x0 to x1 along the ridge.
    pub x0: i32,
    pub x1: i32,
    /// Rows `r0..r1` counted from the ridge (of the `roof.rows` of a tile roof; a corrugated roof has two courses of
    /// sheets, and a hole takes the course that holds its first row).
    pub r0: i32,
    pub r1: i32,
}

/// Which roof to build.
#[derive(Clone, Debug)]
pub struct RoofSpec {
    pub len: i32,
    pub span: i32,
    pub pitch: i32,
    pub eave: i32,
    pub covering: Covering,
    pub holes: Vec<Hole>,
    /// Gable ends closed with a triangle of plaster.
    pub gables: bool,
}

impl RoofSpec {
    /// The reference roof of the file's `roof.*` numbers, no holes.
    pub fn reference(k: &ArchConfig, covering: Covering) -> Self {
        Self {
            len: k.d("roof.len"),
            span: k.d("roof.span"),
            pitch: k.d("roof.pitch"),
            eave: k.d("roof.eave"),
            covering,
            holes: Vec::new(),
            gables: true,
        }
    }

    /// Height of the ridge above the wall plate.
    pub fn ridge(&self) -> i32 {
        self.span / 2 * self.pitch / 1000
    }

    /// Height of the eave's tip (below the wall plate).
    pub fn eave_y(&self) -> i32 {
        -self.eave * self.pitch / 1000
    }

    /// Horizontal run from the ridge to the eave's tip.
    pub fn half(&self) -> i32 {
        self.span / 2 + self.eave
    }

    /// The point of the slope surface at fraction `t` per mille from the ridge (z, y), for the side `+z`.
    pub fn at(&self, t: i32) -> (i32, i32) {
        (
            self.half() * t / 1000,
            self.ridge() + (self.eave_y() - self.ridge()) * t / 1000,
        )
    }
}

fn hole_hits(h: &Hole, side: i32, x0: i32, x1: i32, r: i32) -> bool {
    h.side == side && r >= h.r0 && r < h.r1 && x0 < h.x1 && x1 > h.x0
}

/// A pitched gable roof. Tiles: `roof.rows` slabs a side, each lapping `roof.lap` over the next one down. Corrugated:
/// sheets `roof.sheet_w` wide in two courses, each a zigzag of `roof.wave_segs` steps `roof.wave_amp` high. Holes show
/// a dark underlay and one rafter. LOD1 is two rows (or one course) a side, LOD2 one slab a side.
pub fn pitched_roof(k: &ArchConfig, lod: Lod, s: &RoofSpec) -> Mesh {
    let mut m = Mesh::new();
    let (hl, thick) = (s.len / 2, k.d("roof.thick"));
    let (ridge, half) = (s.ridge(), s.half());
    let tile = k.mat(match s.covering {
        Covering::Tile => "arch_roof_tile",
        Covering::Corrugated => "arch_corrugated",
    });
    let slab = |m: &mut Mesh, side: i32, x0: i32, x1: i32, t0: i32, t1: i32, lap: i32, mat| {
        let (z0, y0) = s.at(t0);
        let (z1, y1) = s.at(t1);
        let top = [
            [x0, y0, side * z0],
            [x1, y0, side * z0],
            [x1, y1 + lap, side * z1],
            [x0, y1 + lap, side * z1],
        ];
        m.add(prism(top, [0, thick, 0], mat, 1000));
    };
    let rows = match lod.0 {
        0 => k.d("roof.rows"),
        1 => 2,
        _ => 1,
    };
    match s.covering {
        Covering::Tile => {
            let lap = if lod.0 == 0 { k.d("roof.lap") } else { 0 };
            for side in [1, -1] {
                for r in 0..rows {
                    let (t0, t1) = (r * 1000 / rows, (r + 1) * 1000 / rows);
                    // The row, cut where a hole takes part of it.
                    let mut cuts: Vec<(i32, i32)> = vec![(-hl, hl)];
                    if lod.0 == 0 {
                        for h in s.holes.iter().filter(|h| hole_hits(h, side, -hl, hl, r)) {
                            cuts = cuts
                                .into_iter()
                                .flat_map(|(a, b)| {
                                    if h.x1 <= a || h.x0 >= b {
                                        vec![(a, b)]
                                    } else {
                                        let mut v = Vec::new();
                                        if h.x0 > a {
                                            v.push((a, h.x0));
                                        }
                                        if h.x1 < b {
                                            v.push((h.x1, b));
                                        }
                                        v
                                    }
                                })
                                .collect();
                        }
                    }
                    for (a, b) in cuts {
                        slab(&mut m, side, a, b, t0, t1, lap, tile);
                    }
                }
            }
        }
        Covering::Corrugated => {
            let courses = if lod.0 == 0 { 2 } else { 1 };
            let segs = match lod.0 {
                0 => k.d("roof.wave_segs"),
                1 => 2,
                _ => 0,
            };
            let amp = k.d("roof.wave_amp");
            let sheet_w = k.d("roof.sheet_w");
            for side in [1, -1] {
                for c in 0..courses {
                    let (t0, t1) = (c * 1000 / courses, (c + 1) * 1000 / courses);
                    let rows_per = (k.d("roof.rows") / courses).max(1);
                    let n = if lod.0 >= 2 {
                        1
                    } else {
                        (s.len + sheet_w - 1) / sheet_w
                    };
                    for i in 0..n {
                        let (xa, xb) = (-hl + i * s.len / n, -hl + (i + 1) * s.len / n);
                        let gone = lod.0 == 0
                            && s.holes
                                .iter()
                                .any(|h| hole_hits(h, side, xa, xb, c * rows_per));
                        if gone {
                            continue;
                        }
                        if segs == 0 {
                            slab(&mut m, side, xa, xb, t0, t1, 0, tile);
                            continue;
                        }
                        let (za, ya) = s.at(t0);
                        let (zb, yb) = s.at(t1);
                        let out = [0, i64::from(half), i64::from(-side * (yb - ya))];
                        for j in 0..segs {
                            let xs = |q: i32| xa + (xb - xa) * q / segs;
                            let up = |q: i32| if q % 2 == 1 { amp } else { 0 };
                            let (x0, x1) = (xs(j), xs(j + 1));
                            let q = [
                                [x0, ya + up(j), side * za],
                                [x1, ya + up(j + 1), side * za],
                                [x1, yb + up(j + 1), side * zb],
                                [x0, yb + up(j), side * zb],
                            ];
                            m.face(&q, tile, out);
                        }
                    }
                }
            }
        }
    }
    // The ridge cap.
    let (rw, rh) = (k.d("roof.ridge_w"), k.d("roof.ridge_h"));
    m.add(bx(
        k,
        [-hl, ridge - rh / 3, -rw / 2],
        [hl, ridge + rh, rw / 2],
        if s.covering == Covering::Tile {
            "arch_roof_tile_dark"
        } else {
            "arch_steel"
        },
    ));
    if lod.0 == 0 {
        // Under a hole: a dark underlay and one rafter down the slope.
        let rafter = k.d("roof.rafter");
        for h in &s.holes {
            let rows_n = k.d("roof.rows");
            let (t0, t1) = (h.r0 * 1000 / rows_n, h.r1 * 1000 / rows_n);
            let (z0, y0) = s.at(t0);
            let (z1, y1) = s.at(t1);
            let sd = h.side;
            let under = [
                [h.x0, y0 - thick, sd * z0],
                [h.x1, y0 - thick, sd * z0],
                [h.x1, y1 - thick, sd * z1],
                [h.x0, y1 - thick, sd * z1],
            ];
            m.add(prism(under, [0, thick / 2, 0], k.mat("arch_dark"), 1000));
            let xm = (h.x0 + h.x1) / 2;
            let beam = [
                [xm - rafter / 2, y0 - thick, sd * z0],
                [xm + rafter / 2, y0 - thick, sd * z0],
                [xm + rafter / 2, y1 - thick, sd * z1],
                [xm - rafter / 2, y1 - thick, sd * z1],
            ];
            m.add(prism(beam, [0, -rafter, 0], k.mat("arch_timber"), 1000));
        }
    }
    if s.gables && lod.0 <= 1 {
        for sx in [-1, 1] {
            let x = sx * hl;
            let o = [i64::from(sx), 0, 0];
            tri(
                &mut m,
                [x, 0, -s.span / 2],
                [x, 0, s.span / 2],
                [x, ridge, 0],
                k.mat("arch_plaster"),
                1000,
                o,
            );
        }
    }
    m
}

/// A chimney: a brick stack, two corbel courses, a cap slab and (level 0) two pots, from y = 0 up.
pub fn chimney(k: &ArchConfig, lod: Lod, w: i32, d: i32, h: i32) -> Mesh {
    let mut m = Mesh::new();
    let (cor, cap_h) = (k.d("chimney.corbel"), k.d("chimney.cap_h"));
    let top = h - cap_h - cor * 2;
    m.add(bx(
        k,
        [-w / 2, 0, -d / 2],
        [w / 2, top, d / 2],
        "arch_brick",
    ));
    if lod.0 >= 2 {
        return m;
    }
    m.add(bx(
        k,
        [-w / 2 - cor / 2, top, -d / 2 - cor / 2],
        [w / 2 + cor / 2, top + cor, d / 2 + cor / 2],
        "arch_brick",
    ));
    m.add(bx(
        k,
        [-w / 2 - cor, top + cor, -d / 2 - cor],
        [w / 2 + cor, h - cap_h, d / 2 + cor],
        "arch_brick",
    ));
    m.add(bx(
        k,
        [-w / 2 - cor, h - cap_h, -d / 2 - cor],
        [w / 2 + cor, h, d / 2 + cor],
        "arch_plaster_dark",
    ));
    if lod.0 == 0 {
        let (pr, ph) = (k.d("chimney.pot_r"), k.d("chimney.pot_h"));
        for sx in [-1, 1] {
            let x = sx * w / 4;
            m.add(tube(
                [x, h, 0],
                [x, h + ph, 0],
                pr,
                pr * 9 / 10,
                6,
                k.mat("arch_roof_tile_dark"),
                1000,
            ));
        }
    }
    m
}

/// What an opening of a wall holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpeningKind {
    Window,
    Door,
    /// A wide opening closed by [`barn_doors`].
    Barn,
}

/// An opening of a wall: centre `x`, width `w`, from `y` to `y + h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    pub kind: OpeningKind,
    pub x: i32,
    pub w: i32,
    pub y: i32,
    pub h: i32,
    pub shutters: bool,
}

/// A wall: length along x, centred on z = 0, `thick` deep, `h` high, in the material `finish` (`arch_plaster`,
/// `arch_brick`, `arch_planks`), with its openings.
#[derive(Clone, Debug)]
pub struct WallSpec {
    pub len: i32,
    pub h: i32,
    pub thick: i32,
    pub finish: &'static str,
    pub openings: Vec<Opening>,
}

/// A window with its frame, sill, glass, bars and (when asked) two open shutters, in its own frame: centred on x = 0,
/// from y = 0 up, the wall's front plane at z = 0, the frame standing out towards `+z`.
pub fn window(k: &ArchConfig, lod: Lod, w: i32, h: i32, shutters: bool) -> Mesh {
    let mut m = Mesh::new();
    let (fw, proud, set) = (
        k.d("window.frame_w"),
        k.d("window.proud"),
        k.d("window.glass_set"),
    );
    let glass = ([-w / 2 + fw, fw, -set - 12], [w / 2 - fw, h - fw, -set]);
    m.add(bx(k, glass.0, glass.1, "arch_glass"));
    if lod.0 >= 2 {
        return m;
    }
    let sh = k.d("window.shutter_t");
    if shutters {
        // Two leaves hinged open flat against the wall, each with a batten across.
        for sx in [-1, 1] {
            let (a, b) = if sx < 0 {
                (-w / 2 - 40 - w / 2, -w / 2 - 40)
            } else {
                (w / 2 + 40, w / 2 + 40 + w / 2)
            };
            m.add(bx(k, [a, 0, 0], [b, h, sh], "arch_planks_old"));
            if lod.0 == 0 {
                m.add(bx(
                    k,
                    [a, h / 5, sh],
                    [b, h / 5 + 50, sh + 12],
                    "arch_timber",
                ));
                m.add(bx(
                    k,
                    [a, h * 4 / 5 - 50, sh],
                    [b, h * 4 / 5, sh + 12],
                    "arch_timber",
                ));
            }
        }
    }
    if lod.0 == 1 {
        m.add(bx(k, [-w / 2, h - fw, 0], [w / 2, h, proud], "arch_timber"));
        return m;
    }
    // Frame: two jambs, the head, the sill board under it.
    m.add(bx(
        k,
        [-w / 2, 0, 0],
        [-w / 2 + fw, h, proud],
        "arch_timber",
    ));
    m.add(bx(k, [w / 2 - fw, 0, 0], [w / 2, h, proud], "arch_timber"));
    m.add(bx(
        k,
        [-w / 2 + fw, h - fw, 0],
        [w / 2 - fw, h, proud],
        "arch_timber",
    ));
    let bar = k.d("window.bar");
    m.add(bx(
        k,
        [-bar / 2, fw, -set],
        [bar / 2, h - fw, -set + bar],
        "arch_timber",
    ));
    m.add(bx(
        k,
        [-w / 2 + fw, h / 2 - bar / 2, -set],
        [w / 2 - fw, h / 2 + bar / 2, -set + bar],
        "arch_timber",
    ));
    let sill = k.d("window.sill_h");
    m.add(bx(
        k,
        [-w / 2 - 25, -sill, 0],
        [w / 2 + 25, 0, proud + 45],
        "arch_stone",
    ));
    m
}

/// A door: frame, a leaf of planks set back, two ledges and a stone step, in the frame of [`window`] (y = 0 the floor).
pub fn door(k: &ArchConfig, lod: Lod, w: i32, h: i32) -> Mesh {
    let mut m = Mesh::new();
    let (fw, proud) = (k.d("window.frame_w"), k.d("window.proud"));
    let (lt, set) = (k.d("door.leaf_t"), k.d("door.set"));
    m.add(bx(
        k,
        [-w / 2 + fw, 0, -set - lt],
        [w / 2 - fw, h - fw, -set],
        "arch_planks",
    ));
    if lod.0 >= 2 {
        return m;
    }
    m.add(bx(k, [-w / 2, h - fw, 0], [w / 2, h, proud], "arch_timber"));
    let (sh, sd) = (k.d("door.step_h"), k.d("door.step_d"));
    m.add(bx(
        k,
        [-w / 2 - 80, -sh, 0],
        [w / 2 + 80, 0, sd],
        "arch_stone",
    ));
    if lod.0 == 0 {
        m.add(bx(
            k,
            [-w / 2, 0, 0],
            [-w / 2 + fw, h, proud],
            "arch_timber",
        ));
        m.add(bx(k, [w / 2 - fw, 0, 0], [w / 2, h, proud], "arch_timber"));
        for y in [h / 5, h * 3 / 5] {
            m.add(bx(
                k,
                [-w / 2 + fw, y, -set],
                [w / 2 - fw, y + 90, -set + 14],
                "arch_timber",
            ));
        }
    }
    m
}

/// A wall of blocks round its openings (sill and lintel blocks, columns between), fitted with a [`window`], [`door`] or
/// [`barn_doors`] in every opening, standing on y = 0, its front towards `+z`.
///
/// # Panics
/// When two openings overlap or one leaves the wall.
pub fn wall(k: &ArchConfig, lod: Lod, s: &WallSpec) -> Mesh {
    let mut m = Mesh::new();
    let t = s.thick;
    if lod.0 >= 2 {
        // The far level: one block, no openings (they are a few pixels).
        return bx(
            k,
            [-s.len / 2, 0, -t / 2],
            [s.len / 2, s.h, t / 2],
            s.finish,
        );
    }
    let mut ops = s.openings.clone();
    ops.sort_by_key(|o| (o.x, o.y));
    for (i, o) in ops.iter().enumerate() {
        let inside = o.x - o.w / 2 >= -s.len / 2
            && o.x + o.w / 2 <= s.len / 2
            && o.y >= 0
            && o.y + o.h <= s.h;
        let clash = ops[..i].iter().any(|q| {
            (q.x - o.x).abs() * 2 < q.w / 2 * 2 + o.w / 2 * 2 && q.y < o.y + o.h && o.y < q.y + q.h
        });
        assert!(
            inside && !clash,
            "wall: opening at x {} overlaps or leaves the wall",
            o.x
        );
    }
    // Columns between the openings' edges; in each column, solid blocks between the openings that cover it.
    let mut xs = vec![-s.len / 2, s.len / 2];
    for o in &ops {
        xs.push(o.x - o.w / 2);
        xs.push(o.x + o.w / 2);
    }
    xs.sort_unstable();
    xs.dedup();
    for col in xs.windows(2) {
        let (a, b) = (col[0], col[1]);
        let mut cover: Vec<(i32, i32)> = ops
            .iter()
            .filter(|o| o.x - o.w / 2 <= a && o.x + o.w / 2 >= b)
            .map(|o| (o.y, o.y + o.h))
            .collect();
        cover.sort_unstable();
        let mut y = 0;
        for (y0, y1) in cover {
            if y0 > y {
                m.add(bx(k, [a, y, -t / 2], [b, y0, t / 2], s.finish));
            }
            y = y1;
        }
        if y < s.h {
            m.add(bx(k, [a, y, -t / 2], [b, s.h, t / 2], s.finish));
        }
    }
    for o in &ops {
        let fit = match o.kind {
            OpeningKind::Window => window(k, lod, o.w, o.h, o.shutters),
            OpeningKind::Door => door(k, lod, o.w, o.h),
            OpeningKind::Barn => barn_doors(k, lod, o.w, o.h),
        };
        m.add(fit.moved([o.x, o.y, t / 2]));
    }
    m
}

/// Barn doors: two sliding leaves of vertical planks with ledges and a diagonal brace, hung from a rail under a header,
/// between two posts, with a dark panel behind. One leaf is slid `barn.slide` aside. Centred on x = 0, y = 0 the floor,
/// the wall's front plane at z = 0.
pub fn barn_doors(k: &ArchConfig, lod: Lod, w: i32, h: i32) -> Mesh {
    let mut m = Mesh::new();
    let (lt, post, brace, rail) = (
        k.d("barn.leaf_t"),
        k.d("barn.post"),
        k.d("barn.brace"),
        k.d("barn.rail"),
    );
    let slide = k.d("barn.slide");
    m.add(bx(k, [-w / 2, 0, -140], [w / 2, h, -100], "arch_dark"));
    let zf = 40;
    let leaf = |m: &mut Mesh, a: i32, b: i32, rising: bool| {
        m.add(bx(k, [a, 0, zf], [b, h, zf + lt], "arch_planks"));
        if lod.0 >= 1 {
            return;
        }
        for y in [h / 6, h * 5 / 6 - brace] {
            m.add(bx(
                k,
                [a, y, zf + lt],
                [b, y + brace, zf + lt + 25],
                "arch_timber",
            ));
        }
        let (y0, y1) = (h / 6 + brace, h * 5 / 6 - brace);
        let (ya, yb) = if rising { (y0, y1) } else { (y1, y0) };
        let q = [
            [a, ya, zf + lt + 25],
            [a, ya + brace, zf + lt + 25],
            [b, yb + brace, zf + lt + 25],
            [b, yb, zf + lt + 25],
        ];
        m.add(prism(q, [0, 0, -25], k.mat("arch_timber"), 1000));
    };
    leaf(&mut m, -w / 2 - 20 - slide, 40 - slide, true);
    leaf(&mut m, -40, w / 2 + 20, false);
    if lod.0 >= 2 {
        return m;
    }
    m.add(bx(
        k,
        [-w / 2 - post, 0, 0],
        [-w / 2, h + post, lt + 90],
        "arch_timber",
    ));
    m.add(bx(
        k,
        [w / 2, 0, 0],
        [w / 2 + post, h + post, lt + 90],
        "arch_timber",
    ));
    m.add(bx(
        k,
        [-w / 2 - post, h, 0],
        [w / 2 + post, h + post, lt + 90],
        "arch_timber",
    ));
    if lod.0 == 0 {
        m.add(bx(
            k,
            [-w / 2 - slide - 200, h + post / 2 - rail / 2, lt + 90],
            [w / 2 + 200, h + post / 2 + rail / 2, lt + 90 + 40],
            "arch_steel",
        ));
    }
    m
}

/// A half-timbered panel: plaster infill between a sill plate, a top plate, posts, a mid rail and a diagonal brace in
/// every bay. Frame of [`wall`]: from y = 0, centred on x = 0 and z = 0, front towards `+z`.
pub fn timber_frame(k: &ArchConfig, lod: Lod, len: i32, h: i32, bays: i32) -> Mesh {
    let mut m = Mesh::new();
    let (post, t, set) = (
        k.d("frame.post"),
        k.d("frame.thick"),
        k.d("frame.infill_set"),
    );
    m.add(bx(
        k,
        [-len / 2, post, -t / 2 + set],
        [len / 2, h - post, t / 2 - set],
        "arch_plaster",
    ));
    if lod.0 >= 2 {
        return m;
    }
    m.add(bx(
        k,
        [-len / 2, 0, -t / 2],
        [len / 2, post, t / 2],
        "arch_timber",
    ));
    m.add(bx(
        k,
        [-len / 2, h - post, -t / 2],
        [len / 2, h, t / 2],
        "arch_timber",
    ));
    let bay = (len - post) / bays;
    for i in 0..=bays {
        let x = -len / 2 + post / 2 + i * bay;
        m.add(bx(
            k,
            [x - post / 2, post, -t / 2],
            [x + post / 2, h - post, t / 2],
            "arch_timber",
        ));
    }
    if lod.0 == 0 {
        m.add(bx(
            k,
            [-len / 2 + post, h / 2 - post / 2, -t / 2],
            [len / 2 - post, h / 2 + post / 2, t / 2],
            "arch_timber",
        ));
        for i in 0..bays {
            let (xa, xb) = (
                -len / 2 + post + i * bay,
                -len / 2 + post / 2 + (i + 1) * bay - post / 2,
            );
            let (y0, y1) = (post, h / 2 - post / 2);
            let (ya, yb) = if i % 2 == 0 { (y0, y1) } else { (y1, y0) };
            let q = [
                [xa, ya, t / 2],
                [xa, ya + post / 2, t / 2],
                [xb, yb + post / 2, t / 2],
                [xb, yb, t / 2],
            ];
            m.add(prism(q, [0, 0, t - 2 * set], k.mat("arch_timber"), 1000));
        }
    }
    m
}

/// A dormer: a front wall with a window, two cheeks and a small gable roof, standing on y = 0 (the roof's slope),
/// running `depth` back into the roof (`-z`), front towards `+z`.
pub fn dormer(k: &ArchConfig, lod: Lod, w: i32, h: i32, depth: i32) -> Mesh {
    let mut m = Mesh::new();
    let t = k.d("wall.thick") * 6 / 10;
    let ww = w * 55 / 100;
    let wall_spec = WallSpec {
        len: w,
        h,
        thick: t,
        finish: "arch_plaster",
        openings: vec![Opening {
            kind: OpeningKind::Window,
            x: 0,
            w: ww,
            y: h / 6,
            h: h * 2 / 3,
            shutters: false,
        }],
    };
    m.add(wall(k, lod, &wall_spec).moved([0, 0, -t / 2]));
    let pitch = k.d("dormer.pitch");
    let eave = k.d("dormer.eave");
    let rise = w / 2 * pitch / 1000;
    let thick = k.d("roof.thick");
    // The cheeks.
    for sx in [-1, 1] {
        m.add(bx(
            k,
            [sx * w / 2 - if sx > 0 { t } else { 0 }, 0, -depth],
            [sx * w / 2 + if sx > 0 { 0 } else { t }, h, -t],
            "arch_plaster",
        ));
    }
    // The two slopes of the little roof, ridge along z.
    let xe = w / 2 + eave;
    let ye = h - eave * pitch / 1000;
    let (zf, zb) = (eave, -depth);
    for sx in [-1, 1] {
        let top = [
            [0, h + rise, zf],
            [0, h + rise, zb],
            [sx * xe, ye, zb],
            [sx * xe, ye, zf],
        ];
        m.add(prism(top, [0, thick, 0], k.mat("arch_roof_tile"), 1000));
    }
    if lod.0 <= 1 {
        let o = [0, 0, 1];
        tri(
            &mut m,
            [-w / 2, h, 0],
            [w / 2, h, 0],
            [0, h + rise, 0],
            k.mat("arch_plaster"),
            1000,
            o,
        );
    }
    m
}
