//! The states of a v6 structure (WP11.12l-0), made from its recipe by fixed rules (`docs/rules/structures_v6.md`):
//!
//! - **finished:** the recipe at wear 0, team candidates switched on until the record's team aim;
//! - **foundation:** no building: a concrete slab with formwork and rebar ([`Foundation::Slab`]) or a graded earth pad
//!   with pegs and string lines ([`Foundation::Earthwork`]), survey stripes as team;
//! - **scaffolding:** the recipe at wear 0 cut level at `scaffold_cut_permille` of its roof level, the cut walls
//!   capped, a scaffold of poles, ledgers and planks round it (toe boards as team); no lamps yet;
//! - **damaged:** the recipe at wear 1 (it opens its roofs through `RoofSpec.holes`), a front corner blown out
//!   ([`breach_cells`]) with a heap of rubble under it, rafters in the open roof, soot painted round its scars and
//!   under the break;
//! - **heavily damaged:** the recipe at wear 2 broken off in slants ([`break_cells`]: every volume in cells, the first
//!   ones keeping their roof), the break capped and sooted, rafters or steel ribs, a bed of rubble that spills past the
//!   walls, the yard not cut, the `light_*` anchors dropped;
//! - **ruin** (API only): the recipe at wear 2 broken off level and low (`ruin_cut_permille`), with boulders, debris
//!   and fallen team boards; no rubble bed, rafters, ribs, teeth or roof sheets.
//!
//! Unlike the v5 `stages::derive` this never digs holes into finished geometry (a hole is the recipe's, so tile rows
//! stay whole), keeps `light_*` anchors where the state keeps power, closes every cut and knows the kit's materials by
//! name. Soot is painted per texel into the state's own charts; the tone of a debris or rubble chunk is written as
//! `COLOR_0` (tone / 1000).

use crate::kit::{Lod, Mat, Mesh, Model, Node, P, PLAIN, Tri};
use crate::stages::{chunk, hash};
use crate::v6::kit::arch_config::ArchConfig;
use crate::v6::props::geo::{block, tri, tube};

use super::config::{Foundation, Loose, Wreck};
use super::geom::{
    Plane, Spot, bounds, centroid, clip_capped, hull_centre, roof_level, team_share,
};
use super::yard::arc_y;
use super::{Built, Config, Ctx, Frame, Palette, Structure, ruin};

/// A state of a structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Finished,
    Foundation,
    Scaffolding,
    Damaged,
    Heavy,
    /// Not written by the set yet (11.14l draws it).
    Ruin,
}

impl State {
    /// The five states that share one image ([`super::paint::paint_set`]), in file order.
    pub const SHARED: [State; 5] = [
        State::Finished,
        State::Foundation,
        State::Scaffolding,
        State::Damaged,
        State::Heavy,
    ];

    /// The suffix of the file stem (`damage.ron` and the build stages of `art-style.md` §11).
    pub fn suffix(self) -> &'static str {
        match self {
            State::Finished => "",
            State::Foundation => "_foundation",
            State::Scaffolding => "_scaffolding",
            State::Damaged => "_damaged",
            State::Heavy => "_heavily_damaged",
            State::Ruin => "_ruin",
        }
    }

    /// Whether the state keeps the `light_*` anchors (power on).
    pub fn keeps_lights(self) -> bool {
        matches!(self, State::Finished | State::Damaged)
    }
}

/// Resolution of the team share raster while fitting.
pub const FIT_RES: i64 = 200;

/// Switch the candidates on (add them to `body`) one by one until the top-down share of `team` reaches `aim`
/// (thousandths); returns the share reached. The rest are left out.
pub fn fit(body: &mut Mesh, cands: Vec<Mesh>, team: Mat, aim: i32) -> i32 {
    let mut share = team_share(&body.tris, team, FIT_RES);
    for c in cands {
        if share >= aim {
            break;
        }
        body.add(c);
        share = team_share(&body.tris, team, FIT_RES);
    }
    share
}

/// A flat team stripe: its top only (two triangles), 18 mm over `y` (its sides are never seen).
fn stripe(lo: [i32; 2], hi: [i32; 2], y: i32, team: Mat) -> Mesh {
    let y = y + 18;
    let mut m = Mesh::new();
    m.face(
        &[
            [lo[0], y, lo[1]],
            [hi[0], y, lo[1]],
            [hi[0], y, hi[1]],
            [lo[0], y, hi[1]],
        ],
        team,
        [0, 1, 0],
    );
    m
}

/// Order from both ends towards the middle (markings spread over the footprint).
fn interleave(v: Vec<Mesh>) -> Vec<Mesh> {
    let mut out = Vec::with_capacity(v.len());
    let (mut i, mut j) = (0usize, v.len());
    while i < j {
        out.push(v[i].clone());
        i += 1;
        if i < j {
            j -= 1;
            out.push(v[j].clone());
        }
    }
    out
}

/// What every state of one structure needs to know.
pub struct Setup<'a> {
    pub k: &'a ArchConfig,
    pub c: &'a Config,
    pub pal: &'a Palette,
    pub s: &'a Structure,
}

impl Setup<'_> {
    fn build(&self, lod: Lod, wear: u8) -> Built {
        self.build_as(lod, wear, false)
    }

    fn build_as(&self, lod: Lod, wear: u8, bare: bool) -> Built {
        (self.s.build)(&Ctx {
            k: self.k,
            c: self.c,
            pal: self.pal,
            lod,
            wear,
            bare,
        })
    }

    /// Half sizes of the footprint (x, z) in millimetres.
    pub fn half(&self) -> (i32, i32) {
        let r = self.c.record(self.s.record);
        (
            r.cells.0 * self.c.cell_mm / 2,
            r.cells.1 * self.c.cell_mm / 2,
        )
    }

    /// The roof level the cuts are measured from: the recipe's own, else the median of the finished body.
    pub fn roof_level(&self) -> i32 {
        let b = self.build(Lod(0), 0);
        b.roof_level.unwrap_or_else(|| roof_level(&b.body.tris, 0))
    }

    fn aim(&self) -> i32 {
        self.c.record(self.s.record).team_aim_permille
    }

    fn seed(&self) -> u32 {
        self.s
            .stem()
            .bytes()
            .fold(7u32, |h, b| h.wrapping_mul(31) ^ u32::from(b))
            % 100_000
    }

    fn m(&self, name: &str) -> Mat {
        self.pal.mat(name)
    }
}

/// The model of `state`.
pub fn derive(set: &Setup, state: State) -> Model {
    let stem = format!("{}{}", set.s.stem(), state.suffix());
    Model::new(&stem, set.pal.materials.clone(), |lod| {
        let (body, anchors) = level(set, state, lod);
        let mut n = Node::part("body", [0, 0, 0], body);
        for (name, at) in anchors {
            n = n.child(Node::empty(&name, at));
        }
        vec![n]
    })
}

/// The five shared states of a structure, in [`State::SHARED`] order.
pub fn derive_all(set: &Setup) -> Vec<Model> {
    State::SHARED.iter().map(|&s| derive(set, s)).collect()
}

/// One level of one state: the body and the anchors.
pub fn level(set: &Setup, state: State, lod: Lod) -> (Mesh, Vec<(String, P)>) {
    let team = set.pal.team();
    let (mut body, cands, anchors) = match state {
        State::Finished => {
            let b = set.build(lod, 0);
            (b.body, b.team, b.anchors)
        }
        State::Foundation => foundation(set, lod),
        State::Scaffolding => scaffolding(set, lod),
        State::Damaged => damaged(set, lod),
        State::Heavy => broken(set, lod, false),
        State::Ruin => broken(set, lod, true),
    };
    // The finished and the damaged building carry the record's aim; a building going up or broken down only a quarter
    // of it (the yard's edge lines or a marker, not a field of boards).
    let aim = match state {
        State::Finished | State::Damaged => set.aim(),
        _ => set.aim() / set.c.states.build_aim_div,
    };
    // The smoke and fire of a hole stand on what the state leaves there, the same at every level.
    let anchors = match state {
        State::Damaged if lod.0 > 0 => seated(set, &damaged(set, Lod(0)).0, anchors),
        State::Heavy if lod.0 > 0 => seated(set, &broken(set, Lod(0), false).0, anchors),
        State::Damaged | State::Heavy => seated(set, &body, anchors),
        _ => anchors,
    };
    fit(&mut body, cands, team, aim);
    body.add(corner_marks(set));
    let anchors = anchors
        .into_iter()
        .filter(|(n, _)| state.keeps_lights() || !n.starts_with("light_"))
        .collect();
    (body, anchors)
}

/// Four small flat earth marks on the footprint's corners (every state, every level), so every state file has the
/// same ground extent and the game fits all of them to the footprint at the same scale.
pub fn corner_marks(set: &Setup) -> Mesh {
    let (hx, hz) = set.half();
    let (side, h) = set.c.states.site.corner_mark_mm;
    let mut m = Mesh::new();
    for (sx, sz) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let (x, z) = (sx * hx, sz * hz);
        let (x1, z1) = (x - sx * side, z - sz * side);
        m.face(
            &[[x, h, z], [x1, h, z], [x1, h, z1], [x, h, z1]],
            set.m("st_earth"),
            [0, 1, 0],
        );
    }
    m
}

type Parts = (Mesh, Vec<Mesh>, Vec<(String, P)>);

fn grounded(anchors: Vec<(String, P)>, y: i32) -> Vec<(String, P)> {
    anchors
        .into_iter()
        .map(|(n, p)| (n, [p[0], p[1].min(y), p[2]]))
        .collect()
}

fn foundation(set: &Setup, lod: Lod) -> Parts {
    let r = set.c.record(set.s.record);
    let st = &set.c.states;
    let si = &st.site;
    let (hx, hz) = set.half();
    let (hx, hz) = (hx - st.inset_mm, hz - st.inset_mm);
    let team = set.pal.team();
    let mut m = Mesh::new();
    let y = match r.foundation {
        Foundation::Slab => {
            let y = st.slab_mm;
            m.add(block(
                [-hx, 0, -hz],
                [hx, y, hz],
                set.m("arch_stone"),
                PLAIN,
            ));
            if lod.has(1) {
                // Formwork boards round the slab, standing a little proud.
                let (b, pl) = (si.formwork_mm.0, set.m("arch_planks"));
                for s in [-1, 1] {
                    m.add(block(
                        [-hx - b, 0, s * hz - b],
                        [hx + b, y + si.formwork_mm.1, s * hz + b],
                        pl,
                        PLAIN,
                    ));
                    m.add(block(
                        [s * hx - b, 0, -hz + b],
                        [s * hx + b, y + si.formwork_mm.1, hz - b],
                        pl,
                        PLAIN,
                    ));
                }
            }
            if lod.has(0) {
                // Rebar stubs on a grid.
                let steel = set.m("arch_steel");
                let (first, short, pitch, half, high) = si.rebar_mm;
                let mut x = -hx + first;
                while x < hx - short {
                    let mut z = -hz + first;
                    while z < hz - short {
                        m.add(block(
                            [x - half, y, z - half],
                            [x + half, y + high, z + half],
                            steel,
                            PLAIN,
                        ));
                        z += pitch;
                    }
                    x += pitch;
                }
            }
            y
        }
        Foundation::Earthwork => {
            let y = st.earthwork_mm;
            m.add(block([-hx, 0, -hz], [hx, y, hz], set.m("st_earth"), PLAIN));
            let (peg, rope) = (set.m("arch_timber"), set.m("arch_rope"));
            if lod.has(1) {
                // Pegs along the edges, a string line between them.
                let (ph, pt, pp) = si.pegs_mm;
                let (l0, l1, lt) = si.line_mm;
                for s in [-1, 1] {
                    let mut x = -hx;
                    while x <= hx {
                        m.add(block(
                            [x - ph, y, s * hz - ph],
                            [x + ph, y + pt, s * hz + ph],
                            peg,
                            PLAIN,
                        ));
                        x += pp;
                    }
                    if lod.has(0) {
                        m.add(block(
                            [-hx, y + l0, s * hz - lt],
                            [hx, y + l1, s * hz + lt],
                            rope,
                            PLAIN,
                        ));
                        m.add(block(
                            [s * hx - lt, y + l0, -hz],
                            [s * hx + lt, y + l1, hz],
                            rope,
                            PLAIN,
                        ));
                    }
                }
            }
            y
        }
    };
    // Survey stakes on the corners, every level.
    let (so, sw, sh) = si.stakes_mm;
    for (sx, sz) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let (x, z) = (sx * (hx + so), sz * (hz + so));
        m.add(block(
            [x - sw, 0, z - sw],
            [x + sw, y + sh, z + sw],
            set.m("arch_timber"),
            PLAIN,
        ));
    }
    // Setting-out strings across the pad on pegs (neutral: timber and rope), and one small team marker: a board on
    // a stake by the front left corner.
    if lod.has(1) {
        let (peg, rope) = (set.m("arch_timber"), set.m("arch_rope"));
        let (za, zb, zc) = si.strings_permille;
        let (inset, high, s0, s1) = si.strings_mm;
        let (ph, _, _) = si.pegs_mm;
        let lt = si.line_mm.2;
        for z in [hz * za / 1000, hz * zb / 1000, hz * zc / 1000] {
            for x in [-hx + inset, hx - inset] {
                m.add(block(
                    [x - ph, y, z - ph],
                    [x + ph, y + high, z + ph],
                    peg,
                    PLAIN,
                ));
            }
            if lod.has(0) {
                m.add(block(
                    [-hx + inset, y + s0, z - lt],
                    [hx - inset, y + s1, z + lt],
                    rope,
                    PLAIN,
                ));
            }
        }
    }
    let (mi, mw, mh, bw, bd) = si.marker_mm;
    let marker = (-hx + mi, hz - mi);
    m.add(block(
        [marker.0 - mw, 0, marker.1 - mw],
        [marker.0 + mw, y + mh, marker.1 + mw],
        set.m("arch_timber"),
        PLAIN,
    ));
    let cands = vec![stripe(
        [marker.0 - bw, marker.1 - bd],
        [marker.0 + bw, marker.1 + bd],
        y + mh,
        team,
    )];
    let b = set.build(lod, 0);
    (m, cands, grounded(b.anchors, y + 200))
}

/// The bounds of what stands above the ground (`y > 100`) of `tris`.
fn hull(tris: &[Tri]) -> (P, P) {
    let above: Vec<Tri> = tris
        .iter()
        .filter(|t| t.v.iter().all(|p| p[1] > 100))
        .copied()
        .collect();
    if above.is_empty() {
        bounds(tris)
    } else {
        bounds(&above)
    }
}

/// The middles a cut face looks away from: the recipe's own (`Built::hearts`, one per hut or wing) or, when it gives
/// none, the middle of the body's hull.
fn centres(b: &Built) -> Vec<P> {
    if b.hearts.is_empty() {
        vec![hull_centre(&b.body.tris)]
    } else {
        b.hearts.clone()
    }
}

/// The width of a cap: `cap_mm`, and never under the thickness of a kit wall, so no strip of the cut stays open.
pub fn cap_width(set: &Setup) -> i32 {
    set.c.states.cap_mm.max(set.k.d("wall.thick"))
}

/// The width of the top a break gives the walls of `b`: their thickness when the recipe says it.
fn broken_cap(set: &Setup, b: &Built) -> i32 {
    let thickest = b.frames.iter().map(|f| f.wall).max();
    thickest.unwrap_or_else(|| cap_width(set))
}

fn scaffolding(set: &Setup, lod: Lod) -> Parts {
    let st = &set.c.states;
    let team = set.pal.team();
    // The cut is measured on the finished building, the walls are the bare ones.
    let roof = set.roof_level();
    let b = set.build_as(lod, 0, true);
    let cut = roof * st.scaffold_cut_permille / 1000;
    let plane = Plane::level(cut);
    let mut m = clip_capped(&b.body, plane, &centres(&b), cap_width(set), PLAIN).mesh;
    let mut cands: Vec<Mesh> = b
        .team
        .iter()
        .map(|c| clip_capped(c, plane, &[], 0, PLAIN).mesh)
        .filter(|c| !c.is_empty())
        .collect();
    let (hx, hz) = set.half();
    let (lo, hi) = hull(&b.body.tris);
    let px0 = (lo[0] - 500).max(-hx + 150);
    let px1 = (hi[0] + 500).min(hx - 150);
    let pz0 = (lo[2] - 500).max(-hz + 150);
    let pz1 = (hi[2] + 500).min(hz - 150);
    let top = cut + 1100;
    let (steel, planks) = (set.m("arch_steel"), set.m("arch_planks"));
    {
        // Level 2 keeps the four corner poles (no spacing short of the whole side), so the scaffold keeps its height.
        let spacing = match lod.0 {
            0 => 3000,
            1 => 5000,
            _ => i32::MAX / 4,
        };
        let nx = ((px1 - px0) / spacing).max(1);
        let nz = ((pz1 - pz0) / spacing).max(1);
        let mut poles = Vec::new();
        for i in 0..=nx {
            let x = px0 + (px1 - px0) * i / nx;
            poles.push((x, pz0));
            poles.push((x, pz1));
        }
        for k in 1..nz {
            let z = pz0 + (pz1 - pz0) * k / nz;
            poles.push((px0, z));
            poles.push((px1, z));
        }
        for (x, z) in poles {
            if lod.has(1) {
                m.add(block(
                    [x - 30, 0, z - 30],
                    [x + 30, top, z + 30],
                    steel,
                    PLAIN,
                ));
            } else {
                m.add(pole_cross(x, z, top, steel));
            }
        }
    }
    let lifts: Vec<i32> = if lod.has(0) {
        vec![cut / 2, cut]
    } else {
        vec![cut]
    };
    let mut toes = Vec::new();
    for &ly in &lifts {
        for (z, out) in [(pz0, -1), (pz1, 1)] {
            let zi = z - out * 380;
            // One ledger under the top lift, near only (the planks of the lower lift rest on the poles' clamps).
            if lod.has(0) && ly == cut {
                m.add(block(
                    [px0, ly - 60, z - 30],
                    [px1, ly, z + 30],
                    steel,
                    PLAIN,
                ));
            }
            m.add(deck(
                lod,
                [px0 + 40, ly, z.min(zi)],
                [px1 - 40, ly + 50, z.max(zi)],
                planks,
            ));
            let (ta, tb) = (z - out * 260, z - out * 40);
            toes.push(stripe(
                [px0 + 40, ta.min(tb)],
                [px1 - 40, ta.max(tb)],
                ly + 50,
                team,
            ));
        }
        for (x, out) in [(px0, -1), (px1, 1)] {
            let xi = x - out * 380;
            if lod.has(0) && ly == cut {
                m.add(block(
                    [x - 30, ly - 60, pz0],
                    [x + 30, ly, pz1],
                    steel,
                    PLAIN,
                ));
            }
            m.add(deck(
                lod,
                [x.min(xi), ly, pz0 + 420],
                [x.max(xi), ly + 50, pz1 - 420],
                planks,
            ));
            let (ta, tb) = (x - out * 260, x - out * 40);
            toes.push(stripe(
                [ta.min(tb), pz0 + 420],
                [ta.max(tb), pz1 - 420],
                ly + 50,
                team,
            ));
        }
    }
    cands.extend(interleave(toes));
    // What the recipe stands up full height while the walls go up (ribs, studs, rafters): never cut.
    m.add(b.standing.clone());
    (m, cands, grounded(b.anchors, cut))
}

/// A run of scaffold planks: a box near, its top only from LOD1 on (seen from above).
/// A pole of the far level: two crossed upright strips 60 mm wide, both sides drawn (8 triangles, not a block's 12).
fn pole_cross(x: i32, z: i32, top: i32, mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    for (a, b) in [([x - 30, z], [x + 30, z]), ([x, z - 30], [x, z + 30])] {
        let (p, q) = ([a[0], 0, a[1]], [b[0], 0, b[1]]);
        let (r, s) = ([b[0], top, b[1]], [a[0], top, a[1]]);
        for out in [1, -1] {
            let o = if a[0] == b[0] {
                [out, 0, 0]
            } else {
                [0, 0, out]
            };
            tri(&mut m, p, q, r, mat, PLAIN, o);
            tri(&mut m, p, r, s, mat, PLAIN, o);
        }
    }
    m
}

fn deck(lod: Lod, lo: P, hi: P, mat: Mat) -> Mesh {
    if lod.has(0) {
        return block(lo, hi, mat, PLAIN);
    }
    let mut m = Mesh::new();
    let y = hi[1];
    m.face(
        &[
            [lo[0], y, lo[2]],
            [hi[0], y, lo[2]],
            [hi[0], y, hi[2]],
            [lo[0], y, hi[2]],
        ],
        mat,
        [0, 1, 0],
    );
    m
}

/// Team triangles a soot spot touches lose their paint (`burnt`); the darkening itself is painted per texel.
fn burn(m: &mut Mesh, spots: &[Spot], team: Mat, burnt: Mat) {
    for t in m.tris.iter_mut().filter(|t| t.mat == team) {
        if spots.iter().any(|s| s.touches(t)) {
            t.mat = burnt;
        }
    }
}

/// How far round a volume's box a triangle (by its centroid) still belongs to it: eaves, sills, a porch.
const REACH: i32 = 700;

/// One cell of a break: the part of a volume `lo..hi` (x, z) cut off by the slanted plane `cut`, `h` high in its middle;
/// `None` keeps its roof. The planes of neighbours meet on the cell line, so the break is one ragged line round the
/// walls without a step (a step would leave the end of a wall open).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub vol: usize,
    pub lo: [i32; 2],
    pub hi: [i32; 2],
    pub h: Option<i32>,
    pub cut: Option<Plane>,
}

impl Cell {
    /// The cell `lo..hi` cut level at `h`.
    fn level(vol: usize, lo: [i32; 2], hi: [i32; 2], h: i32) -> Self {
        Cell {
            vol,
            lo,
            hi,
            h: Some(h),
            cut: Some(Plane::level(h)),
        }
    }

    /// The cell whose break is `ends.0` high on its low line along `axis` (0 x, 1 z) and `ends.1` on its high one, both
    /// on the low line across, and `rise` higher on the high line across.
    fn slanted(
        vol: usize,
        lo: [i32; 2],
        hi: [i32; 2],
        axis: usize,
        ends: (i32, i32),
        rise: i32,
    ) -> Self {
        let per_m = |d: i32, k: usize| i64::from(d) * 1000 / i64::from((hi[k] - lo[k]).max(1));
        let mut n = [0i64; 2];
        n[axis] = per_m(ends.1 - ends.0, axis);
        n[1 - axis] = per_m(rise, 1 - axis);
        let d = i64::from(ends.0) * 1000 - n[0] * i64::from(lo[0]) - n[1] * i64::from(lo[1]);
        Cell {
            vol,
            lo,
            hi,
            h: Some((ends.0 + ends.1 + rise) / 2),
            cut: Some(Plane {
                n: [-n[0], 1000, -n[1]],
                d,
            }),
        }
    }
}

/// The highest point of volume `vi`'s roof: its frame's ridge, else the top of its walls.
fn volume_top(b: &Built, vols: &[(P, P)], vi: usize) -> i32 {
    let ridge = b.frames.iter().find(|f| f.vol == vi).map(|f| f.ridge);
    // The ridge cap lies a little over the ridge.
    ridge.map_or(vols[vi].1[1], |r| r + 300)
}

/// The break of the heavily damaged state: every volume in `heavy_cells`, the break running up and down between the
/// `heavy_jag_permille` shares of the roof level from cell line to cell line ([`Cell::slanted`]) and falling by
/// `lean_permille` towards the front; the first cells of the first volume keep their roof. Or of the ruin: every volume
/// level at `ruin_cut_permille`. The same at every level. A recipe without `volumes` breaks off level at the mean of its
/// cells.
pub fn break_cells(set: &Setup, ruin: bool) -> Vec<Cell> {
    let st = &set.c.states;
    let level = set.roof_level();
    let whole = set.build(Lod(0), 0);
    let (nx, nz) = st.heavy_cells;
    let (j0, j1) = st.heavy_jag_permille;
    // Nothing of the eaves is left hanging over the wall tops.
    let j1 = j1.min(950 - st.wreckage.lean_permille / 2).max(j0);
    let mut out = Vec::new();
    let vols = volumes(&whole);
    for (vi, (lo, hi)) in vols.iter().enumerate() {
        let (lo2, hi2) = ([lo[0], lo[2]], [hi[0], hi[2]]);
        if ruin {
            let h = level * st.ruin_cut_permille / 1000;
            out.push(Cell::level(vi, lo2, hi2, h));
            continue;
        }
        // Along a volume's longer side the cells follow `heavy_cells.0`.
        let axis = usize::from(hi2[0] - lo2[0] < hi2[1] - lo2[1]);
        let at = |k: usize, i: i32, n: i32| lo2[k] + (hi2[k] - lo2[k]) * i / n;
        let base = level.min(hi[1]);
        let fall = base * st.wreckage.lean_permille / 1000;
        // The height on the lines along the volume, teeth and gaps in turn; next to the kept roof as high as that.
        let line = |i: i32| {
            if vi == 0 && i == 1 {
                return volume_top(&whole, &vols, vi) + fall;
            }
            let r = hash(set.seed().wrapping_add((vi * 64) as u32 + i as u32 * 8)) as i32;
            let share = (r + if i % 2 == 0 { 1000 } else { 0 }) / 2;
            base * (j0 + (j1 - j0) * share / 1000) / 1000
        };
        // Across it: from the back (-z, or -x) half of the fall above the line to half below it.
        let lean = |j: i32| fall * (nz - 2 * j) / (2 * nz);
        for i in 0..nx {
            for j in 0..nz {
                let (mut clo, mut chi) = ([0; 2], [0; 2]);
                (clo[axis], chi[axis]) = (at(axis, i, nx), at(axis, i + 1, nx));
                (clo[1 - axis], chi[1 - axis]) = (at(1 - axis, j, nz), at(1 - axis, j + 1, nz));
                let ends = (line(i) + lean(j), line(i + 1) + lean(j));
                let mut c = Cell::slanted(vi, clo, chi, axis, ends, lean(j + 1) - lean(j));
                if vi == 0 && i == 0 {
                    (c.h, c.cut) = (None, None);
                }
                out.push(c);
            }
        }
    }
    // A recipe without volumes of its own (the probe) breaks off level at the mean: the jag needs the real shells.
    if whole.volumes.is_empty() {
        return coarse(&out);
    }
    out
}

/// The corner blown out of the damaged state: the front corner at the high end of the first volume (the side of -x for
/// a volume that lies along z), open from `breach_low_permille` of its height up to over the roof, the edge in teeth;
/// the rest of the volume is one whole cell. A coarser level has one slope without teeth. Empty for a recipe without volumes.
pub fn breach_cells(set: &Setup, lod: Lod) -> Vec<Cell> {
    let w = &set.c.states.wreckage;
    let whole = set.build(Lod(0), 0);
    let Some((lo, hi)) = whole.volumes.first() else {
        return Vec::new();
    };
    let (lo, hi, wall) = ([lo[0], lo[2]], [hi[0], hi[2]], hi[1]);
    let axis = usize::from(hi[0] - lo[0] < hi[1] - lo[1]);
    let top = volume_top(&whole, &whole.volumes, 0);
    let low = wall * w.breach_low_permille / 1000;
    let n = if lod.0 == 0 { w.breach_cells } else { 1 };
    let from = hi[axis] - (hi[axis] - lo[axis]) * w.breach_len_permille / 1000;
    // The height on the open side; the other side stands `rise` higher.
    let rise = top - low;
    // Along x the front (+z) is open, along z the side of -x.
    let cell = |clo: [i32; 2], chi: [i32; 2], (a, b): (i32, i32)| {
        if axis == 0 {
            Cell::slanted(0, clo, chi, axis, (a + rise, b + rise), -rise)
        } else {
            Cell::slanted(0, clo, chi, axis, (a, b), rise)
        }
    };
    if n == 1 {
        // The slope runs on over the whole roof: one cell, no split.
        let far = top + rise * (from - lo[axis]) / (hi[axis] - from);
        return vec![cell(lo, hi, (far, low))];
    }
    let mut keep = Cell::level(0, lo, hi, top);
    keep.hi[axis] = from;
    (keep.h, keep.cut) = (None, None);
    let mut out = vec![keep];
    let line = |i: i32| {
        let straight = top - rise * i / n;
        let tooth = hash(set.seed() ^ (i as u32 * 37 + 5)) as i32 * w.breach_jag_mm / 1000;
        match i {
            0 => top,
            i if i == n => low,
            i if i % 2 == 0 => straight + tooth,
            _ => straight - tooth,
        }
    };
    for i in 0..n {
        let (mut clo, mut chi) = (lo, hi);
        clo[axis] = from + (hi[axis] - from) * i / n;
        chi[axis] = from + (hi[axis] - from) * (i + 1) / n;
        out.push(cell(clo, chi, (line(i), line(i + 1))));
    }
    out
}

/// The break seen from far: one slanted plane per volume, as high in the middle as the mean of its cells and falling
/// along it. A recipe without volumes: level.
fn far_cells(set: &Setup, cells: &[Cell]) -> Vec<Cell> {
    let mut out = coarse(cells);
    if set.build(Lod(0), 0).volumes.is_empty() {
        return out;
    }
    let (j0, j1) = set.c.states.heavy_jag_permille;
    for c in &mut out {
        let h = c.h.unwrap_or(0);
        let axis = usize::from(c.hi[0] - c.lo[0] < c.hi[1] - c.lo[1]);
        let d = h * (j1 - j0) / (j0 + j1);
        *c = Cell::slanted(c.vol, c.lo, c.hi, axis, (h + d, h - d), 0);
    }
    out
}

/// One cell per volume over all of its cells, at the mean of their cut heights (a kept roof counts as cut too).
fn coarse(cells: &[Cell]) -> Vec<Cell> {
    let mut out: Vec<Cell> = Vec::new();
    for vol in 0..=cells.iter().map(|c| c.vol).max().unwrap_or(0) {
        let mine: Vec<&Cell> = cells.iter().filter(|c| c.vol == vol).collect();
        let hs: Vec<i32> = mine.iter().filter_map(|c| c.h).collect();
        if mine.is_empty() || hs.is_empty() {
            continue;
        }
        out.push(Cell::level(
            vol,
            [
                mine.iter().map(|c| c.lo[0]).min().unwrap_or(0),
                mine.iter().map(|c| c.lo[1]).min().unwrap_or(0),
            ],
            [
                mine.iter().map(|c| c.hi[0]).max().unwrap_or(0),
                mine.iter().map(|c| c.hi[1]).max().unwrap_or(0),
            ],
            hs.iter().sum::<i32>() / hs.len() as i32,
        ));
    }
    out
}

/// The volume a point belongs to: the first whose box holds it, else the first within [`REACH`].
fn owner(vols: &[(P, P)], p: P) -> Option<usize> {
    let within = |r: i32| {
        vols.iter().position(|(lo, hi)| {
            p[0] >= lo[0] - r && p[0] <= hi[0] + r && p[2] >= lo[2] - r && p[2] <= hi[2] + r
        })
    };
    within(0).or_else(|| within(REACH))
}

/// The cell over `(x, z)` of volume `vol` (the edge cells reach out without end).
fn cell_at(cells: &[Cell], vol: usize, x: i32, z: i32) -> Option<&Cell> {
    let mine: Vec<&Cell> = cells.iter().filter(|c| c.vol == vol).collect();
    let (xmin, zmin) = (
        mine.iter().map(|c| c.lo[0]).min()?,
        mine.iter().map(|c| c.lo[1]).min()?,
    );
    let (xmax, zmax) = (
        mine.iter().map(|c| c.hi[0]).max()?,
        mine.iter().map(|c| c.hi[1]).max()?,
    );
    let (x, z) = (x.clamp(xmin, xmax - 1), z.clamp(zmin, zmax - 1));
    mine.into_iter()
        .find(|c| x >= c.lo[0] && x < c.hi[0] && z >= c.lo[1] && z < c.hi[1])
}

/// The height the break leaves at `p` (`None`: nothing cut there: the yard, a cell keeping its roof).
pub fn break_height(cells: &[Cell], vols: &[(P, P)], p: P) -> Option<i32> {
    owner(vols, p)
        .and_then(|v| cell_at(cells, v, p[0], p[2]))
        .and_then(|c| c.cut)
        .map(|cut| cut.height_at(p[0], p[2]))
}

/// Cut `mesh` along the break: a triangle of a volume (by its centroid) is split along the volume's cell lines and
/// every piece is cut at its cell's height, capped (`cap` > 0) towards `centres`; the rest stays whole.
pub fn apply_break(mesh: &Mesh, cells: &[Cell], vols: &[(P, P)], centres: &[P], cap: i32) -> Mesh {
    let mut out = Mesh::new();
    let mut groups: Vec<Mesh> = vec![Mesh::new(); vols.len()];
    for t in &mesh.tris {
        match owner(vols, centroid(t)) {
            Some(v) if !under_break(t, cells, v) => groups[v].tris.push(*t),
            _ => out.tris.push(*t),
        }
    }
    for (vi, g) in groups.iter().enumerate() {
        let mine: Vec<&Cell> = cells.iter().filter(|c| c.vol == vi).collect();
        let (xs, zs) = lines(&mine);
        for c in &mine {
            let mut piece = g.clone();
            // Split off this cell's column: its inner edges only (the outer cells reach out).
            if c.lo[0] > xs[0] {
                piece = clip_capped(&piece, Plane::upright(0, c.lo[0], -1), &[], 0, PLAIN).mesh;
            }
            if c.hi[0] < xs[1] {
                piece = clip_capped(&piece, Plane::upright(0, c.hi[0], 1), &[], 0, PLAIN).mesh;
            }
            if c.lo[1] > zs[0] {
                piece = clip_capped(&piece, Plane::upright(2, c.lo[1], -1), &[], 0, PLAIN).mesh;
            }
            if c.hi[1] < zs[1] {
                piece = clip_capped(&piece, Plane::upright(2, c.hi[1], 1), &[], 0, PLAIN).mesh;
            }
            match c.cut {
                Some(plane) => {
                    // A cap that would reach over the cell line (a reveal's top strip) is dropped: it would float
                    // over a lower neighbour.
                    let mut cut = clip_capped(&piece, plane, centres, cap, PLAIN).mesh;
                    cut.tris.retain(|t| {
                        let p = centroid(t);
                        (c.lo[0] <= xs[0] || p[0] >= c.lo[0])
                            && (c.hi[0] >= xs[1] || p[0] <= c.hi[0])
                            && (c.lo[1] <= zs[0] || p[2] >= c.lo[1])
                            && (c.hi[1] >= zs[1] || p[2] <= c.hi[1])
                    });
                    out.add(cut);
                }
                None => {
                    out.add(piece);
                }
            };
        }
    }
    out
}

/// Whether all of `t` lies under the break of volume `vol` (or the volume does not break): it needs no split along the
/// cell lines then.
fn under_break(t: &Tri, cells: &[Cell], vol: usize) -> bool {
    let mine: Vec<&Cell> = cells.iter().filter(|c| c.vol == vol).collect();
    if mine.is_empty() {
        return true;
    }
    let (lo, hi) = bounds(std::slice::from_ref(t));
    let (xs, zs) = lines(&mine);
    mine.iter().all(|c| {
        let Some(plane) = c.cut else {
            return true;
        };
        // The part of the cell (the outer ones reach out) that `t` may lie over.
        let part = |k: usize, outer: [i32; 2]| {
            let from = if c.lo[k / 2] > outer[0] {
                c.lo[k / 2]
            } else {
                i32::MIN
            };
            let to = if c.hi[k / 2] < outer[1] {
                c.hi[k / 2]
            } else {
                i32::MAX
            };
            (lo[k].max(from), hi[k].min(to))
        };
        let (x, z) = (part(0, xs), part(2, zs));
        x.0 > x.1
            || z.0 > z.1
            || [(x.0, z.0), (x.0, z.1), (x.1, z.0), (x.1, z.1)]
                .iter()
                .all(|&(x, z)| plane.height_at(x, z) > hi[1])
    })
}

/// The outer x and z of a volume's cells.
fn lines(mine: &[&Cell]) -> ([i32; 2], [i32; 2]) {
    let f = |g: &dyn Fn(&Cell) -> i32, max: bool| {
        let it = mine.iter().map(|c| g(c));
        if max { it.max() } else { it.min() }.unwrap_or(0)
    };
    (
        [f(&|c| c.lo[0], false), f(&|c| c.hi[0], true)],
        [f(&|c| c.lo[1], false), f(&|c| c.hi[1], true)],
    )
}

/// Where soot darkens `state` (the same at every level): round every scar of its wear out to `scar_reach_permille` of
/// the scar's radius, char at the centre; and for a break, a band `break_band_mm` deep under it.
pub fn spots(set: &Setup, state: State) -> Vec<Spot> {
    let st = &set.c.states;
    let wear = match state {
        State::Damaged => 1,
        State::Heavy | State::Ruin => 2,
        _ => return Vec::new(),
    };
    let mut v: Vec<Spot> = set
        .build(Lod(0), wear)
        .scars
        .iter()
        .map(|(c, r)| Spot::Ball {
            c: *c,
            r: soot_reach(set, *r),
            tone: st.char_permille,
        })
        .collect();
    let cells = if wear == 2 {
        break_cells(set, state == State::Ruin)
    } else {
        breach_cells(set, Lod(0))
    };
    for c in cells {
        if let Some(plane) = c.cut {
            v.push(Spot::Band {
                plane,
                depth: st.break_band_mm,
                tone: st.break_soot_permille,
                area: (
                    c.lo[0] - REACH,
                    c.lo[1] - REACH,
                    c.hi[0] + REACH,
                    c.hi[1] + REACH,
                ),
            });
        }
    }
    v
}

/// How far the soot of a scar of radius `r` reaches.
fn soot_reach(set: &Setup, r: i32) -> i32 {
    let st = &set.c.states;
    (r * st.scar_reach_permille / 1000).min(st.wreckage.soot_max_mm)
}

/// Whether `t` lies in the soot of a scar or over the scar itself.
fn near_any(set: &Setup, t: &Mesh, scars: &[(P, i32)]) -> bool {
    t.tris.iter().any(|t| {
        let p = centroid(t);
        scars.iter().any(|(c, r)| {
            let rr = i64::from(soot_reach(set, *r).max(*r));
            (0..3).map(|k| i64::from(p[k] - c[k]).pow(2)).sum::<i64>() <= rr * rr
        })
    })
}

/// The volumes of a recipe's body: its own boxes, else the hull of what stands above the ground.
fn volumes(b: &Built) -> Vec<(P, P)> {
    if b.volumes.is_empty() {
        vec![hull(&b.body.tris)]
    } else {
        b.volumes.clone()
    }
}

/// Whether the point `(x, z)` lies within `r` of the ground box of any volume but `skip`.
fn in_other(vols: &[(P, P)], skip: usize, x: i32, z: i32, r: i32) -> bool {
    vols.iter().enumerate().any(|(i, (lo, hi))| {
        i != skip && x > lo[0] - r && x < hi[0] + r && z > lo[2] - r && z < hi[2] + r
    })
}

/// Debris chunks on the ground between each volume and the footprint edge (`n` in all, volume after volume, a side
/// of each in turn); a chunk is never put inside another volume.
fn debris(set: &Setup, lod: Lod, n: u32, vols: &[(P, P)], ground: i32, seed: u32) -> Mesh {
    let (hx, hz) = set.half();
    let mats = rubble_mats(set);
    let mut m = Mesh::new();
    for i in 0..n {
        let vi = i as usize % vols.len();
        let (lo, hi) = vols[vi];
        let h = hash(seed.wrapping_mul(7).wrapping_add(i)) as i32;
        let side = i as usize / vols.len() % 4;
        let along = |a: i32, b: i32| a + (b - a) * h / 1000;
        let (x, z) = match side {
            0 => (along(lo[0], hi[0]), (hi[2] + hz) / 2),
            1 => (along(lo[0], hi[0]), (lo[2] - hz) / 2),
            2 => ((hi[0] + hx) / 2, along(lo[2], hi[2])),
            _ => ((lo[0] - hx) / 2, along(lo[2], hi[2])),
        };
        let room = match side {
            0 => hz - hi[2],
            1 => lo[2] + hz,
            2 => hx - hi[0],
            _ => lo[0] + hx,
        };
        if room < 700 {
            continue;
        }
        let r = (room / 3).clamp(200, 600);
        if in_other(vols, vi, x, z, r) {
            continue;
        }
        m.add(
            chunk(
                [x, ground, z],
                r,
                r * 7 / 10,
                seed.wrapping_add(i),
                mats[i as usize % mats.len()],
                lod,
            )
            .toned(set.c.states.soot_permille),
        );
    }
    m
}

/// The materials of rubble and debris chunks: the recipe's own (`Built::rubble`), else plaster, stone and tile.
fn rubble_mats(set: &Setup) -> Vec<Mat> {
    let own = set.build(Lod(0), 0).rubble;
    if own.is_empty() {
        vec![
            set.m("arch_plaster_dark"),
            set.m("arch_stone"),
            set.m("arch_roof_tile_dark"),
        ]
    } else {
        own
    }
}

fn per_level(n: (u32, u32, u32), lod: Lod) -> u32 {
    match lod.0 {
        0 => n.0,
        1 => n.1,
        _ => n.2,
    }
}

/// Drop the dark sheet the kit lays under a hole in a roof: the frame and the floor show there instead.
fn open_roof(m: &mut Mesh, set: &Setup, frames: &[Frame], vols: &[(P, P)]) {
    let dark = set.m("arch_dark");
    m.tris.retain(|t| {
        let (p, n) = (centroid(t), t.normal());
        t.mat != dark
            // The dark sheet under a vault lies only where its sheets still do: that is their underside.
            || !frames.iter().filter(|f| !f.vault).any(|f| {
                let (lo, hi) = vols[f.vol];
                let over = |k: usize| p[k] > lo[k] - REACH && p[k] < hi[k] + REACH;
                // The stove pipe is dark too: it stands upright.
                n[1] != 0 && over(0) && over(2) && p[1] > f.eave - REACH && p[1] < f.ridge
            })
    });
}

/// A share of its least and up to so much more, by the hash `r` (0..1000).
fn share((least, more): (i32, i32), r: i32) -> i32 {
    least + more * r / 1000
}

/// The timber frame under the roofs: a pair of rafters every `rafter_pitch_mm` where the roof is open (a scar or the
/// break), broken off up to `rafter_proud_mm` over the break; where its wall is gone the rafter has fallen in, one end
/// on what is left of the wall.
fn frame(set: &Setup, b: &Built, vols: &[(P, P)], cells: &[Cell], lod: Lod, ground: i32) -> Mesh {
    let w = &set.c.states.wreckage;
    let mut m = Mesh::new();
    let p = w.rafter_pitch_mm;
    let pitch = [p.0, p.1, p.2][usize::from(lod.0)];
    if pitch == 0 {
        return m;
    }
    let (wood, char) = (set.m("arch_timber"), set.m("ruin_char"));
    let half = w.rafter_half_mm;
    for f in b.frames.iter().filter(|f| !f.vault) {
        let (lo, hi) = vols[f.vol];
        let across = f.axis ^ 2;
        let mid = (lo[across] + hi[across]) / 2;
        let long = hi[f.axis] - lo[f.axis] - 4 * half;
        let n = (long / pitch).max(1);
        for i in 0..=n {
            let a = lo[f.axis] + 2 * half + long * i / n;
            for (s, wall) in [(-1, lo[across]), (1, hi[across])] {
                let seed = set.seed() ^ (i as u32 * 131 + (s + 1) as u32 * 7 + f.vol as u32 * 977);
                let r = |salt: u32| hash(seed ^ salt) as i32;
                // Its foot just inside the wall's outer face, its head at the ridge, under the tiles.
                let foot = wall - s * 2 * half;
                let at = |t: i32| {
                    let mut p = [0; 3];
                    p[f.axis] = a;
                    p[across] = foot + (mid - foot) * t / 16;
                    p[1] = f.eave - 160 + (f.ridge - f.eave) * t / 16;
                    p
                };
                let p = at(4);
                let cut = break_height(cells, vols, p).is_some_and(|h| h < f.ridge);
                let holed = b.scars.iter().any(|(c, r)| {
                    (a - c[f.axis]).abs() < r + pitch
                        && (p[across] - mid).signum() == (c[across] - mid).signum()
                });
                if !cut && !holed {
                    continue;
                }
                let limit = |p: P| break_height(cells, vols, p).unwrap_or(i32::MAX);
                if limit(at(0)) >= f.eave - 160 {
                    let proud = w.rafter_proud_mm * r(3) / 1000;
                    let end = (0..=16)
                        .take_while(|&t| at(t)[1] <= limit(at(t)).saturating_add(proud))
                        .last()
                        .unwrap_or(0);
                    if end > 2 {
                        m.add(tube(at(0), at(end), half, half, 4, wood, PLAIN));
                    }
                } else if (i + s) % 3 != 0 {
                    // Fallen: from the top of the wall down into the shell.
                    let mut top = at(0);
                    top[1] = limit(top).min(f.eave) + half;
                    let mut low = top;
                    low[across] = mid + s * (hi[across] - lo[across]) * (r(5) - 650) / 2500;
                    low[f.axis] = (a + (r(9) - 500) * pitch / 400)
                        .clamp(lo[f.axis] + 4 * half, hi[f.axis] - 4 * half);
                    low[1] = ground + f.floor + 250;
                    let mat = if r(11) < 450 { char } else { wood };
                    m.add(tube(top, low, half, half, 4, mat, PLAIN));
                }
            }
        }
    }
    m
}

/// The steel ribs under the vaults: an arc every `rib_pitch_mm` where the vault is open, each arm from its wall up to
/// `rafter_proud_mm` over the break, joined by purlins where two neighbours stand; where the wall is gone some have
/// fallen in, bent.
fn ribs(set: &Setup, b: &Built, vols: &[(P, P)], cells: &[Cell], lod: Lod, ground: i32) -> Mesh {
    /// Pieces of an arc from wall to wall.
    const N: usize = 6;
    let w = &set.c.states.wreckage;
    let mut m = Mesh::new();
    let p = w.rib_pitch_mm;
    let pitch = [p.0, p.1, p.2][usize::from(lod.0)];
    if pitch == 0 {
        return m;
    }
    let (rust, half) = (set.m("ruin_rust"), w.rib_half_mm);
    for f in b.frames.iter().filter(|f| f.vault) {
        let (lo, hi) = vols[f.vol];
        let across = f.axis ^ 2;
        let long = hi[f.axis] - lo[f.axis] - 4 * half;
        let n = ((long + pitch / 2) / pitch).max(1);
        let mut before = [false; N + 1];
        for i in 0..=n {
            let a = lo[f.axis] + 2 * half + long * i / n;
            let span = hi[across] - lo[across] - f.wall;
            let at = |i: i32, j: usize| {
                let u = 1000 * j as i32 / N as i32;
                let mut p = [0; 3];
                p[f.axis] = lo[f.axis] + 2 * half + long * i / n;
                p[across] = lo[across] + f.wall / 2 + span * u / 1000;
                p[1] = f.eave - 2 * half + arc_y(f.ridge - f.eave, u);
                p
            };
            let limit = |p: P| break_height(cells, vols, p).unwrap_or(i32::MAX);
            let open = (0..=N).any(|j| limit(at(i, j)) < at(i, j)[1] + 4 * half)
                || b.scars.iter().any(|(c, r)| {
                    (a - c[f.axis]).abs() < r + long / n / 2
                        && c[across] > lo[across]
                        && c[across] < hi[across]
                });
            if !open {
                before = [false; N + 1];
                continue;
            }
            let r =
                |salt: u32| hash(set.seed() ^ (i as u32 * 131 + f.vol as u32 * 977) ^ salt) as i32;
            let proud = w.rafter_proud_mm * r(3) / 1000;
            let up = |j: usize| at(i, j)[1] <= limit(at(i, j)).saturating_add(proud);
            // Each arm stands as far as it is unbroken from its own wall.
            let (left, right) = (
                (0..=N).take_while(|&j| up(j)).count(),
                (0..=N).rev().take_while(|&j| up(j)).count(),
            );
            let stands: [bool; N + 1] = std::array::from_fn(|j| j < left || j + right > N);
            for j in 0..N {
                if stands[j] && stands[j + 1] {
                    m.add(tube(at(i, j), at(i, j + 1), half, half, 3, rust, PLAIN));
                }
            }
            let (j0, j1, j2, j3) = w.purlins_at;
            let thin = half * w.purlin_permille / 1000;
            for j in [j0, j1, j2, j3] {
                if stands[j] && before[j] {
                    m.add(tube(at(i - 1, j), at(i, j), thin, thin, 3, rust, PLAIN));
                }
            }
            before = stands;
            for (s, k, stood) in [(1, 0, left), (-1, N, right)] {
                if stood > 1 || (i + s) % 3 == 0 {
                    continue;
                }
                // Fallen: from the top of the wall, bent over, down into the shell.
                let mut top = at(i, k);
                top[1] = limit(top).min(f.eave) + half;
                let (mut knee, mut low) = (top, top);
                knee[across] += s * span * share(w.rib_knee_permille, r(5)) / 1000;
                knee[1] = (top[1] + w.rib_rise_mm.0).min(f.eave);
                low[across] += s * span * share(w.rib_end_permille, r(7)) / 1000;
                low[f.axis] = (a + (r(9) - 500) * pitch / 500)
                    .clamp(lo[f.axis] + 4 * half, hi[f.axis] - 4 * half);
                low[1] = ground + f.floor + w.rib_rise_mm.1;
                m.add(tube(top, knee, half, half, 3, rust, PLAIN));
                m.add(tube(knee, low, half, half, 3, rust, PLAIN));
            }
        }
    }
    m
}

/// The teeth of a broken wall: every `tooth_pitch_mm` along the walls a wedge of what the wall is made of stands on its
/// broken top. Only where the finished break `m` has a wall top there (not over a door, not under a roof).
fn teeth(set: &Setup, m: &Mesh, b: &Built, vols: &[(P, P)], cells: &[Cell]) -> Mesh {
    let w = &set.c.states.wreckage;
    let planks = ["arch_planks", "arch_planks_old"].map(|n| set.m(n));
    let stone = [
        "arch_brick",
        "arch_plaster",
        "arch_plaster_dark",
        "arch_stone",
        "st_concrete",
    ]
    .map(|n| set.m(n));
    let mut out = Mesh::new();
    // A recipe without volumes breaks off level: no teeth on that.
    let vols = if b.volumes.is_empty() { &[] } else { vols };
    for (vi, (lo, hi)) in vols.iter().enumerate() {
        let wall = b.frames.iter().find(|f| f.vol == vi).map(|f| f.wall);
        let thick = wall.unwrap_or_else(|| set.k.d("wall.thick"));
        for side in 0..4 {
            // The wall runs along `k`; `edge` is its middle across.
            let (k, o) = (if side < 2 { 0 } else { 2 }, if side < 2 { 2 } else { 0 });
            let edge = if side % 2 == 0 {
                lo[o] + thick / 2
            } else {
                hi[o] - thick / 2
            };
            let n = (hi[k] - lo[k]) / w.tooth_pitch_mm;
            for i in 0..n {
                let r = |salt: u32| {
                    hash(set.seed() ^ ((vi * 512 + side * 64) as u32 + i as u32) ^ (salt << 12))
                        as i32
                };
                let mut at = [0; 3];
                at[k] = lo[k]
                    + (hi[k] - lo[k]) * (2 * i + 1) / (2 * n)
                    + (r(1) - 500) * w.tooth_pitch_mm / 2000;
                at[o] = edge;
                let Some(h) = break_height(cells, vols, at) else {
                    continue;
                };
                let near = |t: &&Tri| {
                    t.normal()[1] > 0
                        && t.v.iter().all(|p| (p[1] - h).abs() < 1200)
                        && ruin::surface_at(std::slice::from_ref(*t), at[0], at[2])
                            .is_some_and(|y| (y - h).abs() < 40)
                };
                let Some(mat) = m.tris.iter().find(near).map(|t| t.mat) else {
                    continue;
                };
                let (wide, high) = if planks.contains(&mat) {
                    w.splinter_mm
                } else if stone.contains(&mat) {
                    w.tooth_mm
                } else {
                    continue;
                };
                let (hw, hh) = (
                    wide * share(w.tooth_wide_permille, r(2)) / 2000,
                    high * share(w.tooth_high_permille, r(3)) / 1000,
                );
                let (mut a, mut c) = (at, at);
                (a[k], a[o], a[1]) = (at[k] - hw, at[o] - thick / 2 + 8, h - w.tooth_sink_mm);
                (c[k], c[o], c[1]) = (at[k] + hw, at[o] + thick / 2 - 8, h + hh);
                let mut t = block(a, c, mat, PLAIN);
                t.tris.retain(|t| t.normal()[1] >= 0);
                // Its top falls to one side.
                let low = if r(4) < 500 { a[k] } else { c[k] };
                for v in t.tris.iter_mut().flat_map(|t| t.v.iter_mut()) {
                    if v[1] == c[1] && v[k] == low {
                        v[1] = h + hh * w.tooth_low_permille / 1000;
                    }
                }
                out.add(t);
            }
        }
    }
    out
}

/// The rusty roof sheets of a broken timber building: some lean from the top of a wall into the shell, every third
/// hangs down its outside (never into the space between two volumes).
fn sheets(set: &Setup, whole: &Built, vols: &[(P, P)], cells: &[Cell], lod: Lod) -> Mesh {
    let w = &set.c.states.wreckage;
    let mat = set.m("arch_corrugated");
    let foot = set.half();
    let (wide, long) = w.sheet_mm;
    let mut m = Mesh::new();
    for f in &whole.frames {
        let (lo, hi) = vols[f.vol];
        let across = f.axis ^ 2;
        for i in 0..per_level(w.sheets, lod) as i32 {
            let r = |salt: u32| {
                hash(set.seed() ^ (i as u32 * 61 + f.vol as u32 * 401) ^ (salt << 11)) as i32
            };
            // The outer wall: the one away from the other volumes.
            let outer = if in_other(vols, f.vol, hi[0] + 900, (lo[2] + hi[2]) / 2, 0) {
                -1
            } else {
                1
            };
            let hangs = i % 3 == 2;
            let s = if hangs || i % 2 == 0 { outer } else { -outer };
            let wall = if s > 0 { hi[across] } else { lo[across] };
            let n = w.sheets.0 as i32;
            let mid = lo[f.axis]
                + (hi[f.axis] - lo[f.axis]) * (2 * (i * 2 % n) + 1) / (2 * n)
                + (r(1) - 500) * wide / 1000;
            let mid = mid.clamp(lo[f.axis] + wide / 2, hi[f.axis] - wide / 2);
            let mut head = [0; 3];
            (head[f.axis], head[across]) = (mid, wall);
            let Some(h) = break_height(cells, vols, head) else {
                continue;
            };
            let h = h.min(f.eave) + 60;
            // Out over the wall and down, or in and down on the rubble.
            let (dir, floor) = if hangs {
                (s, 40)
            } else {
                (-s, whole.ground + f.floor + w.sheet_lift_mm)
            };
            let drop = (h - floor).min(long * w.sheet_drop_permille / 1000);
            let (out, inward) = w.sheet_run_permille;
            let run = long * if hangs { out } else { inward } / 1000;
            let skew = (r(2) - 500) * wide / 1200;
            let p = |side: i32, t: i32| {
                let mut p = [0; 3];
                p[f.axis] = mid + side * wide / 2 + skew * t / 2;
                p[across] = wall - dir * 120 + dir * (run + 120) * t / 2;
                // It sags between its ends, and one corner lies lower.
                p[1] = h
                    - drop * t / 2
                    - if t == 1 { w.sheet_sag_mm.0 } else { 0 }
                    - (side + 1) * w.sheet_sag_mm.1 * t;
                let lim = [foot.0, 0, foot.1];
                for k in [0, 2] {
                    p[k] = p[k].clamp(-lim[k], lim[k]);
                }
                p[1] = p[1].max(20);
                p
            };
            for t in 0..2 {
                let q = [p(-1, t), p(1, t), p(1, t + 1), p(-1, t + 1)];
                for up in [1, -1] {
                    m.face(&q, mat, [0, up, 0]);
                }
            }
        }
    }
    m
}

/// The concrete floor inside the halls, which only an open vault shows.
fn floors(set: &Setup, b: &Built, vols: &[(P, P)], ground: i32) -> Mesh {
    let mut m = Mesh::new();
    for f in b.frames.iter().filter(|f| f.vault) {
        let (lo, hi) = vols[f.vol];
        let (t, y) = (f.wall / 2, ground + f.floor + 20);
        let (x0, x1, z0, z1) = (lo[0] + t, hi[0] - t, lo[2] + t, hi[2] - t);
        let q = [[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]];
        m.face(&q, set.m("st_concrete"), [0, 1, 0]);
    }
    m
}

/// The floors a whole roof hides: planks on the wall tops under a loft.
fn lofts(set: &Setup, b: &Built, vols: &[(P, P)]) -> Mesh {
    let mut m = Mesh::new();
    let mat = set.m("arch_planks_old");
    for f in b.frames.iter().filter(|f| f.loft) {
        let (lo, hi) = vols[f.vol];
        let (y, t) = (f.eave - 60, 200);
        let (x0, x1, z0, z1) = (lo[0] + t, hi[0] - t, lo[2] + t, hi[2] - t);
        for (y, up) in [(y, 1), (y - 180, -1)] {
            let q = [[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]];
            m.face(&q, mat, [0, up, 0]);
        }
    }
    m
}

/// `m` in the recipe's own rubble materials: the brick and the concrete of the heaps become its first two.
fn in_own_materials(set: &Setup, mut m: Mesh, own: &[Mat]) -> Mesh {
    if let [a, b, ..] = own {
        let (brick, concrete) = (set.m("ruin_brick"), set.m("ruin_concrete"));
        for t in &mut m.tris {
            if t.mat == brick {
                t.mat = *a;
            } else if t.mat == concrete {
                t.mat = *b;
            }
        }
    }
    m
}

/// A heap as the ruins take it (`ruin.rs`): `walls` are where the lumps fell from.
fn heap(p: &Loose, seed: u32, peak_mm: i32, walls: Vec<ruin::Corner>) -> ruin::Heap {
    ruin::Heap {
        cells: (1, 1),
        seed,
        peak_mm,
        walls,
        shards: p.shards,
        lumps: p.lumps,
        steel: p.steel,
        timber: p.timber,
        fires: Vec::new(),
        grow_permille: 1000,
        humps: Vec::new(),
        rings: Vec::new(),
    }
}

/// Set a heap down at `at`: its rim stays on the earth, the rest stands on `ground`, and nothing of it leaves the
/// footprint of half sides `foot`.
fn set_down(mut m: Mesh, at: [i32; 2], ground: i32, foot: (i32, i32)) -> Mesh {
    for v in m.tris.iter_mut().flat_map(|t| t.v.iter_mut()) {
        let y = if v[1] > 0 { v[1] + ground } else { 0 };
        let (x, z) = (v[0] + at[0], v[2] + at[1]);
        *v = [x.clamp(-foot.0, foot.0), y, z.clamp(-foot.1, foot.1)];
    }
    m
}

/// The rubble of the heavily damaged state: a floor of it inside every volume, and a heap of the ruins' pieces
/// ([`ruin::rubble_bed`]) that spills `spill_mm` past the walls, inside the footprint.
fn rubble(set: &Setup, whole: &Built, vols: &[(P, P)], lod: Lod) -> Mesh {
    let w = &set.c.states.wreckage;
    let foot = set.half();
    let wreck = set.c.record(set.s.record).wreck;
    let kind = match wreck {
        Wreck::Masonry => &w.heavy,
        Wreck::Timber => &w.timber,
    };
    let mut m = Mesh::new();
    for (vi, (lo, hi)) in vols.iter().enumerate() {
        let frame = whole.frames.iter().find(|f| f.vol == vi);
        let floor = frame.map_or(0, |f| f.floor);
        // The ground it covers: `spill_mm` past every wall, inside the footprint; towards another volume a quarter of
        // the gap, so an alley between two huts stays open.
        let span = |k: usize, foot: i32| {
            let o = k ^ 2;
            let spill = |s: i32| {
                let gaps = vols
                    .iter()
                    .enumerate()
                    .filter(|(i, (l, h))| *i != vi && l[o] < hi[o] && h[o] > lo[o]);
                gaps.map(|(_, (l, h))| if s < 0 { lo[k] - h[k] } else { l[k] - hi[k] })
                    // A slit between two walls fills up.
                    .filter(|&g| g >= w.spill_gap_mm)
                    .map(|g| g * w.spill_gap_permille / 1000)
                    .min()
                    .unwrap_or(w.spill_mm)
                    .min(w.spill_mm)
            };
            let (a, b) = ((lo[k] - spill(-1)).max(-foot), (hi[k] + spill(1)).min(foot));
            ((a + b) / 2, (b - a) / 2)
        };
        let ((mx, hx), (mz, hz)) = (span(0, foot.0), span(2, foot.1));
        let (mid, half) = ([mx, mz], (hx, hz));
        // A lump lies up to a third further along an arm than it is long.
        let arms = ((hi[0] - lo[0]) * 3 / 4, (hi[2] - lo[2]) * 3 / 4);
        let walls = [(lo, lo), (hi, hi), (hi, lo), (lo, hi)].map(|(x, z)| {
            let at = ((x[0] - mx) * 1000 / hx, (z[2] - mz) * 1000 / hz);
            (at.0, at.1, 600, arms.0, arms.1, true)
        });
        // A smaller volume leaves less.
        let area = |(lo, hi): &(P, P)| i64::from(hi[0] - lo[0]) * i64::from(hi[2] - lo[2]);
        let share = area(&vols[vi]) * i64::from(w.share_permille)
            / vols.iter().map(area).sum::<i64>().max(1);
        let part = |n: (u32, u32, u32)| {
            let of = |n: u32| ((i64::from(n) * share.min(1000) + 999) / 1000) as u32;
            (of(n.0), of(n.1), of(n.2))
        };
        let loose = Loose {
            shards: part(kind.shards),
            lumps: part(kind.lumps),
            timber: part(kind.timber),
            steel: part(kind.steel),
            ..*kind
        };
        let h = heap(
            &loose,
            set.seed().wrapping_add(vi as u32 * 211),
            loose.peak_mm + floor,
            walls.to_vec(),
        );
        let pile = ruin::rubble_bed(&set.c.ruin, &h, set.pal, half, lod);
        m.add(set_down(pile, mid, whole.ground, foot));
        let y = whole.ground + floor + 40;
        let (x0, x1, z0, z1) = (lo[0] + 60, hi[0] - 60, lo[2] + 60, hi[2] - 60);
        m.face(
            &[[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]],
            set.m("ruin_rubble"),
            [0, 1, 0],
        );
    }
    if wreck == Wreck::Timber {
        // No brick dust under planks.
        let (dust, earth) = (set.m("ruin_rubble"), set.m("st_earth"));
        for t in m.tris.iter_mut().filter(|t| t.mat == dust) {
            (t.mat, t.tone) = (earth, w.dust_tone);
        }
    }
    in_own_materials(set, m, &whole.rubble)
}

/// The heap under the blown-out corner of the damaged state.
fn breach_heap(set: &Setup, whole: &Built, vols: &[(P, P)], lod: Lod) -> Mesh {
    let w = &set.c.states.wreckage;
    let foot = set.half();
    let (lo, hi) = vols[0];
    let along_x = hi[0] - lo[0] >= hi[2] - lo[2];
    let r = w.breach_heap_mm;
    let corner = [if along_x { hi[0] } else { lo[0] }, hi[2]];
    let half = (
        r.min(foot.0 - corner[0].abs()),
        r.min(foot.1 - corner[1].abs()),
    );
    let mut c = set.c.ruin.clone();
    c.lump.by_wall_permille = 0;
    let h = heap(&w.damaged, set.seed() ^ 0x99, w.damaged.peak_mm, Vec::new());
    let pile = ruin::rubble_bed(&c, &h, set.pal, half, lod);
    in_own_materials(
        set,
        set_down(pile, corner, whole.ground, foot),
        &whole.rubble,
    )
}

/// Whether all of `c` lies more than `under` below the break.
fn standing(c: &Mesh, cells: &[Cell], vols: &[(P, P)], under: i32) -> bool {
    let stands = |p: P| break_height(cells, vols, p).is_none_or(|h| p[1] < h - under);
    !c.is_empty()
        && c.tris
            .iter()
            .all(|t| stands(centroid(t)) && t.v.iter().all(|&p| stands(p)))
}

fn damaged(set: &Setup, lod: Lod) -> Parts {
    let team = set.pal.team();
    let b = set.build(lod, 1);
    let whole = set.build(Lod(0), 0);
    let vols = volumes(&whole);
    // From far (level 2) the corner stands: the cut costs more triangles than it shows.
    let cells = if lod.0 >= 2 {
        Vec::new()
    } else {
        breach_cells(set, lod)
    };
    let mut m = b.body.clone();
    if !cells.is_empty() {
        // What stands on the roof as one thing is not sliced: whole where its foot still stands, else gone.
        let mut whole_ones = Mesh::new();
        for (foot, part) in &b.fixtures {
            if break_height(&cells, &vols, *foot).is_none_or(|h| h >= foot[1]) {
                whole_ones
                    .tris
                    .extend_from_slice(&b.body.tris[part.clone()]);
            }
        }
        for (_, part) in b.fixtures.iter().rev() {
            m.tris.drain(part.clone());
        }
        if lod.0 == 0 {
            m.add(lofts(set, &b, &vols));
        }
        m.add(floors(set, &b, &vols, whole.ground));
        m = apply_break(&m, &cells, &vols, &centres(&b), broken_cap(set, &b));
        open_roof(&mut m, set, &b.frames, &vols);
        m.add(whole_ones);
    }
    let burnt = set.m("arch_dark");
    burn(&mut m, &spots(set, State::Damaged), team, burnt);
    if lod.0 == 0 {
        m.add(frame(set, &b, &vols, &cells, lod, whole.ground));
        m.add(ribs(set, &b, &vols, &cells, lod, whole.ground));
    }
    if !cells.is_empty() {
        // Level 1 takes the heap's coarsest form.
        let form = if lod.0 == 0 { lod } else { Lod(2) };
        m.add(breach_heap(set, &whole, &vols, form));
    }
    let cands = b
        .team
        .iter()
        .filter(|c| !near_any(set, c, &b.scars) && standing(c, &cells, &vols, 0))
        .cloned()
        .collect();
    let anchors = damage_anchors(b.anchors, &b.scars, &vols, false);
    (m, cands, anchors)
}

/// The game's damage smoke and fire take the first anchor whose name starts with `fx_smoke` / `fx_fire`
/// (`damage.ron`, `sf_game::fx`); chimneys are `fx_chimney_*` so they are never taken. A damaged state without its own
/// smoke anchor gets `fx_smoke_scar` at its first scar (else over the middle of its first volume at half height); a
/// heavily damaged one also `fx_fire_break` there when it has no fire anchor (WP11.12l-6).
fn damage_anchors(
    mut anchors: Vec<(String, P)>,
    scars: &[(P, i32)],
    vols: &[(P, P)],
    heavy: bool,
) -> Vec<(String, P)> {
    let at = scars.first().map(|s| s.0).unwrap_or_else(|| {
        let (lo, hi) = vols[0];
        [
            (lo[0] + hi[0]) / 2,
            (lo[1] + hi[1]) / 2,
            (lo[2] + hi[2]) / 2,
        ]
    });
    if !anchors.iter().any(|a| a.0.starts_with("fx_smoke")) {
        anchors.push(("fx_smoke_scar".into(), at));
    }
    if heavy && !anchors.iter().any(|a| a.0.starts_with("fx_fire")) {
        anchors.push(("fx_fire_break".into(), at));
    }
    anchors
}

/// `anchors` with the damage smoke and fire on what `body` leaves under them, `wreckage.anchor_mm` over it: those of a
/// hole in a volume or high over the ground (its own middle hangs in the air once the roof round it is gone, or lies
/// under the rubble), and every one that something covers from close by.
fn seated(set: &Setup, body: &Mesh, mut anchors: Vec<(String, P)>) -> Vec<(String, P)> {
    let w = &set.c.states.wreckage;
    let vols = volumes(&set.build(Lod(0), 0));
    for (n, p) in &mut anchors {
        if !n.starts_with("fx_smoke") && !n.starts_with("fx_fire") {
            continue;
        }
        let Some(y) = ruin::surface_at(&body.tris, p[0], p[2]) else {
            continue;
        };
        let hole = n == "fx_smoke_scar" || n == "fx_fire_break";
        let inside = |(lo, hi): &(P, P)| [0, 2].iter().all(|&k| p[k] > lo[k] && p[k] < hi[k]);
        let over = p[1] - y;
        if hole && (vols.iter().any(inside) || over > w.anchor_far_mm)
            || over < 0 && -over < w.anchor_far_mm
        {
            p[1] = y + w.anchor_mm;
        }
    }
    anchors
}

/// The rubble of [`State::Ruin`] (API only): chunks inside each shell up to under the break, debris round it, and the
/// team boards that lie on them.
fn boulders(set: &Setup, lod: Lod, whole: &Built, cut_cells: &[Cell]) -> (Mesh, Vec<Mesh>) {
    let st = &set.c.states;
    let team = set.pal.team();
    let vols = volumes(whole);
    let mut m = Mesh::new();
    let level = set.roof_level();
    let top = |x: i32, z: i32| break_height(cut_cells, &vols, [x, 0, z]).unwrap_or(level);
    // Rubble inside each shell, up to under the break.
    let grid = match lod.0 {
        0 => 3,
        1 => 2,
        _ => 1,
    };
    let seed = set.seed();
    let mats = rubble_mats(set);
    let mut planks = Vec::new();
    for (vi, (lo, hi)) in vols.iter().enumerate() {
        let mid = [(lo[0] + hi[0]) / 2, 0, (lo[2] + hi[2]) / 2];
        let (ix, iz) = ((hi[0] - lo[0]) * 35 / 100, (hi[2] - lo[2]) * 35 / 100);
        let sv = seed.wrapping_add(vi as u32 * 200);
        for i in 0..grid {
            for k in 0..grid {
                let x = mid[0] - ix + 2 * ix * (2 * i + 1) / (2 * grid);
                let z = mid[2] - iz + 2 * iz * (2 * k + 1) / (2 * grid);
                let rr = (ix.min(iz) * 3 / (2 * grid)).clamp(400, 2400);
                let cut = top(x, z);
                let hh = (cut * (30 + hash(sv.wrapping_add((i * 7 + k) as u32)) as i32 / 25) / 100)
                    .clamp(300, cut.max(301) - 100);
                m.add(
                    chunk(
                        [x, whole.ground, z],
                        rr,
                        hh,
                        sv.wrapping_add(50 + (i * grid + k) as u32),
                        mats[(i + k) as usize % mats.len()],
                        lod,
                    )
                    .toned(st.soot_permille),
                );
                // A fallen team board on the first and the last heap of each shell only (a candidate; WP11.12l-6: one
                // on every heap read as a row of dark blocks each carrying a team patch; one a shell left the
                // barracks' heavy state under the floor).
                if (i, k) != (0, 0) && (i, k) != (grid - 1, grid - 1) {
                    continue;
                }
                planks.push(stripe(
                    [x - rr * 4 / 10, z - 130],
                    [x + rr * 4 / 10, z + 130],
                    hh + whole.ground,
                    team,
                ));
            }
        }
    }
    m.add(debris(
        set,
        lod,
        per_level(st.debris_heavy, lod),
        &vols,
        whole.ground,
        seed ^ 0x99,
    ));
    (m, planks)
}

fn broken(set: &Setup, lod: Lod, ruin: bool) -> Parts {
    let st = &set.c.states;
    let team = set.pal.team();
    let burnt = set.m("arch_dark");
    let b = set.build(lod, 2);
    // The break is measured on the whole building, so it is the same at every level; the yard is not cut (its wear is
    // the recipe's: the crane down, the mast a stub).
    let whole = set.build(Lod(0), 0);
    let vols = volumes(&whole);
    let cells = break_cells(set, ruin);
    // Seen from far (level 2) every volume breaks off on one slope round the mean of its cells (the jag costs
    // triangles); the ruin breaks off level.
    let cut_cells = if lod.0 >= 2 {
        if ruin {
            coarse(&cells)
        } else {
            far_cells(set, &cells)
        }
    } else {
        cells.clone()
    };
    let cap = if ruin {
        cap_width(set)
    } else {
        broken_cap(set, &b)
    };
    let mut m = apply_break(&b.body, &cut_cells, &vols, &centres(&b), cap);
    let state = if ruin { State::Ruin } else { State::Heavy };
    burn(&mut m, &spots(set, state), team, burnt);
    let mut boards = Vec::new();
    if ruin {
        let (chunks, planks) = boulders(set, lod, &whole, &cut_cells);
        m.add(chunks);
        boards = planks;
    } else {
        open_roof(&mut m, set, &b.frames, &vols);
        if lod.0 == 0 {
            m.add(teeth(set, &m, &b, &vols, &cut_cells));
        }
        m.add(frame(set, &b, &vols, &cut_cells, lod, whole.ground));
        m.add(ribs(set, &b, &vols, &cut_cells, lod, whole.ground));
        if set.c.record(set.s.record).wreck == Wreck::Timber {
            m.add(sheets(set, &whole, &vols, &cut_cells, lod));
        }
        m.add(rubble(set, &whole, &vols, lod));
    }
    if lod.0 >= 2 {
        // The undersides on the ground are never seen.
        m.tris
            .retain(|t| t.normal()[1] >= 0 || t.v.iter().any(|p| p[1] != 0));
    }
    let mut cands: Vec<Mesh> = b
        .team
        .iter()
        .filter(|c| !near_any(set, c, &b.scars))
        // Cut as the body is at this level (WP11.12l-4: with the level-0 cells a team piece over the kept cell stood
        // on at level 2 over a body broken level, floating).
        .map(|c| apply_break(c, &cut_cells, &vols, &[], 0))
        .filter(|c| {
            !c.is_empty()
                && c.tris.iter().all(|t| {
                    let p = centroid(t);
                    break_height(&cut_cells, &vols, p).is_none_or(|h| p[1] < h - st.break_band_mm)
                })
        })
        .collect();
    cands.extend(boards);
    let anchors = damage_anchors(b.anchors, &b.scars, &vols, true)
        .into_iter()
        .map(|(n, p)| {
            let y = break_height(&cells, &vols, p).map_or(p[1], |h| p[1].min(h));
            (n, [p[0], y, p[2]])
        })
        .collect();
    (m, cands, anchors)
}
