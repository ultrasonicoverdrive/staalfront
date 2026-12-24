//! Set v6, category `bridge` (WP11.19b): the models of a wooden pontoon bridge, built by our own generator
//! (`docs/rules/bridge_kit.md`). The deck top itself is drawn by the ground shader; the kit is what stands beside and
//! under its edge: the `side` section (kerb beam, fascia of heavy planks, cross-beam ends, iron plates and bolts, two
//! posts and a sagging rope) in four variants, the two corner pieces, the visible end of a boat-shaped float and the
//! cheek where the deck meets the bank.
//!
//! Frame (millimetres): x runs along the deck edge, +z is the outward normal (over the water, or onto the bank for the
//! cheek), +y is up, y = 0 is the deck top and z = 0 the cell edge. Every number is in `assets/design/bridge_v6.ron`
//! and read by name through the props' [`Config`]; the meshes are painted by the props' painter (`props/paint.rs`).

use crate::kit::{Lod, Mat, Material, Mesh, Model, Node, P, Tone};

use super::props::geo::{Lump, hm, jit, lump, stone, tri};
use super::props::paint;
use super::props::{Config, compact};

/// The shipped numbers.
pub const BRIDGE_RON: &str = include_str!("../../../../../assets/design/bridge_v6.ron");

const NX: u8 = 1;
const PX: u8 = 2;
const NY: u8 = 4;
const PY: u8 = 8;
const NZ: u8 = 16;
const PZ: u8 = 32;

/// The four looks of a section: plain, one plank missing, one plank patched, a slack rope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Plain,
    Gap,
    Patched,
    Slack,
}

impl Variant {
    pub const ALL: [Variant; 4] = [
        Variant::Plain,
        Variant::Gap,
        Variant::Patched,
        Variant::Slack,
    ];

    /// The file stem of the section in this look.
    pub fn stem(self) -> &'static str {
        match self {
            Variant::Plain => "neutral_bridge_side",
            Variant::Gap => "neutral_bridge_side_gap",
            Variant::Patched => "neutral_bridge_side_patched",
            Variant::Slack => "neutral_bridge_side_slack",
        }
    }
}

/// The stems of every model, sorted.
pub const STEMS: [&str; 8] = [
    "neutral_bridge_float_end",
    "neutral_bridge_ramp_cheek",
    "neutral_bridge_side",
    "neutral_bridge_side_corner_inner",
    "neutral_bridge_side_corner_outer",
    "neutral_bridge_side_gap",
    "neutral_bridge_side_patched",
    "neutral_bridge_side_slack",
];

/// What a recipe is given.
pub struct Ctx<'a> {
    pub c: &'a Config,
    pub lod: Lod,
}

/// The shipped numbers, parsed.
///
/// # Panics
/// When the file does not parse (a test pins it).
pub fn config() -> Config {
    Config::parse(BRIDGE_RON).unwrap_or_else(|e| panic!("assets/design/bridge_v6.ron: {e}"))
}

fn tone(base: i32, seed: u32, k: u32, amp: i32) -> Tone {
    (base + jit(seed, k, amp)).clamp(1, 1400) as Tone
}

/// A box of `lo` to `hi` with only the faces in `faces` (a mask of `NX`.. `PZ`), so no triangle is spent on a face
/// nobody sees.
pub fn bx(lo: P, hi: P, mat: Mat, tn: Tone, faces: u8) -> Mesh {
    let ([x0, y0, z0], [x1, y1, z1]) = (lo, hi);
    let quads: [(u8, [P; 4], [i64; 3]); 6] = [
        (
            NX,
            [[x0, y0, z0], [x0, y1, z0], [x0, y1, z1], [x0, y0, z1]],
            [-1, 0, 0],
        ),
        (
            PX,
            [[x1, y0, z0], [x1, y0, z1], [x1, y1, z1], [x1, y1, z0]],
            [1, 0, 0],
        ),
        (
            NY,
            [[x0, y0, z0], [x0, y0, z1], [x1, y0, z1], [x1, y0, z0]],
            [0, -1, 0],
        ),
        (
            PY,
            [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
            [0, 1, 0],
        ),
        (
            NZ,
            [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]],
            [0, 0, -1],
        ),
        (
            PZ,
            [[x0, y0, z1], [x0, y1, z1], [x1, y1, z1], [x1, y0, z1]],
            [0, 0, 1],
        ),
    ];
    let mut m = Mesh::new();
    for (bit, q, out) in quads {
        if faces & bit != 0 {
            m.face(&q, mat, out);
        }
    }
    m.toned(tn)
}

fn add(p: P, o: [i32; 3]) -> P {
    [p[0] + o[0], p[1] + o[1], p[2] + o[2]]
}

/// A square-section strand (rope) from `a` to `b` of half width `r`, open at both ends so that two strands that share
/// an end point share their end ring exactly. The ring lies in the plane of the two axes the strand runs least along.
pub fn strand(a: P, b: P, r: i32, mat: Mat, tn: Tone) -> Mesh {
    let along_x = (b[0] - a[0]).abs() >= (b[2] - a[2]).abs();
    let corners = [(r, r), (-r, r), (-r, -r), (r, -r)];
    let off = |k: usize| -> [i32; 3] {
        let (p, q) = corners[k];
        if along_x { [0, p, q] } else { [p, q, 0] }
    };
    let mut m = Mesh::new();
    for k in 0..4 {
        let (o0, o1) = (off(k), off((k + 1) % 4));
        let out = [0, 1, 2].map(|i| i64::from(o0[i] + o1[i]));
        m.face(&[add(a, o0), add(a, o1), add(b, o1), add(b, o0)], mat, out);
    }
    m.toned(tn)
}

/// A flat two-sided ribbon of half height `h` from `a` to `b`, for the far level of a rope.
fn ribbon(a: P, b: P, h: i32, mat: Mat, tn: Tone) -> Mesh {
    let along_x = (b[0] - a[0]).abs() >= (b[2] - a[2]).abs();
    let (q, out) = (
        [
            [a[0], a[1] - h, a[2]],
            [a[0], a[1] + h, a[2]],
            [b[0], b[1] + h, b[2]],
            [b[0], b[1] - h, b[2]],
        ],
        if along_x { [0, 0, 1] } else { [1, 0, 0] },
    );
    let mut m = Mesh::new();
    m.face(&q, mat, out);
    m.face(&q, mat, [-out[0], -out[1], -out[2]]);
    m.toned(tn)
}

fn rope_part(cx: &Ctx, a: P, b: P, mat: Mat, tn: Tone) -> Mesh {
    let r = cx.c.d("rope.r");
    match cx.lod.0 {
        0 | 1 => strand(a, b, r, mat, tn),
        _ => ribbon(a, b, r, mat, tn),
    }
}

/// The height of the rope at `x` along a section: parabolic spans between the posts (at +-`post.x`), the span between
/// a section's own two posts sagging by `sag_in`, the two half spans that reach into the neighbours always by
/// `rope.sag`, so a neighbour of any look meets this one at the same height (the lowest point of the span, level).
pub fn rope_y(c: &Config, x: i32, sag_in: i32) -> i32 {
    let (top, px) = (c.d("rope.top"), c.d("post.x"));
    let (centre, sag) = if x.abs() <= px {
        (0, sag_in)
    } else {
        (x.signum() * 2 * px, c.d("rope.sag"))
    };
    let u = x - centre;
    top - sag * (px * px - u * u) / (px * px)
}

/// Where the rope is tied on the outside of a post collar: `(x, z, y)` of the tie for the post at `sign * post.x`. The
/// float's mooring rope ends here.
pub fn tie_point(c: &Config, sign: i32) -> P {
    [
        sign * c.d("post.x"),
        c.d("post.z") + c.d("collar.half"),
        c.d("rope.tie_y"),
    ]
}

/// The z of the rope along the section: in front of the posts.
fn rope_z(c: &Config) -> i32 {
    c.d("post.z") + c.d("post.half") + c.d("rope.r")
}

fn check_height(c: &Config, m: &Mesh) {
    let top = m
        .tris
        .iter()
        .flat_map(|t| t.v.iter().map(|v| v[1]))
        .max()
        .unwrap_or(0);
    assert!(
        top <= c.d("max_height"),
        "the kit reaches {top} mm, over max_height"
    );
}

// ---- side ---------------------------------------------------------------------------------------------------

fn kerb(cx: &Ctx, m: &mut Mesh) {
    let c = cx.c;
    let h = c.d("section_half");
    let (top, zi, zo, jx) = (
        c.d("kerb.top"),
        c.d("kerb.z_in"),
        c.d("kerb.z_out"),
        c.d("kerb.joint_x"),
    );
    let (wood, rust) = (c.mat("wood"), c.mat("rust"));
    match cx.lod.0 {
        0 => {
            m.add(bx(
                [-h, 0, zi],
                [jx, top, zo],
                wood,
                1000,
                PX | PY | NY | NZ | PZ,
            ));
            m.add(bx(
                [jx, 0, zi],
                [h, top, zo],
                wood,
                960,
                NX | PY | NY | NZ | PZ,
            ));
            // An iron strap over the joint of the two lengths, down the outer face.
            m.add(bx(
                [jx - 60, top, 0],
                [jx + 60, top + 16, zo + 16],
                rust,
                900,
                PY | NX | PX | NZ | PZ,
            ));
            m.add(bx(
                [jx - 60, 40, zo],
                [jx + 60, top + 16, zo + 16],
                rust,
                900,
                PZ | NX | PX | NY,
            ));
        }
        1 => {
            m.add(bx([-h, 0, zi], [h, top, zo], wood, 980, PY | NZ | PZ | NY));
        }
        _ => {
            m.add(bx([-h, 0, zi], [h, top, zo], wood, 980, PY | NZ | PZ));
        }
    }
}

/// The material of fascia row `i`: grey above the water, dark and wet at the waterline, mud at the foot.
fn row_mat(c: &Config, i: usize) -> Mat {
    let (rows, wr) = (
        c.d("fascia.rows") as usize,
        c.d("fascia.water_row") as usize,
    );
    c.mat(if i < wr {
        if i % 2 == 0 { "wood_old" } else { "wood" }
    } else if i == rows - 1 {
        "soil"
    } else {
        "wood_dark"
    })
}

fn fascia(cx: &Ctx, v: Variant, m: &mut Mesh) {
    let c = cx.c;
    let l = cx.lod.0;
    let h = c.d("section_half");
    let (zi, rows, rh, gap) = (
        c.d("fascia.z_in"),
        c.d("fascia.rows"),
        c.d("fascia.row_h"),
        c.d("fascia.gap"),
    );
    let tab = c.t("fascia.row");
    assert_eq!(tab.len() as i32, rows);
    if l >= 2 {
        let wr = c.d("fascia.water_row");
        let zo = tab[0][0];
        let (dry, wet) = (c.mat("wood_old"), c.mat("wood_dark"));
        m.add(bx([-h, -wr * rh, zi], [h, 0, zo], dry, 1000, PZ));
        m.add(bx(
            [-h, -rows * rh + gap, zi],
            [h, -wr * rh, zo],
            wet,
            700,
            PZ,
        ));
        return;
    }
    let (gr, gx0, glen) = (c.d("gap.row"), c.d("gap.x0"), c.d("gap.len"));
    for (i, r) in tab.iter().enumerate() {
        let (zo, tn, jx) = (r[0], r[1], r[2]);
        let y1 = -(i as i32) * rh;
        let y0 = y1 - (rh - gap);
        let mat = row_mat(c, i);
        let t = |k: u32| tone(tn, 40 + i as u32, k, 40);
        let hole = v == Variant::Gap && i as i32 == gr;
        if l == 0 {
            m.add(bx([-h, y0, zi], [jx, y1, zo], mat, t(0), PZ | PY | NY | PX));
            if hole {
                assert!(jx < gx0 && gx0 + glen < h);
                m.add(bx(
                    [jx, y0, zi],
                    [gx0, y1, zo],
                    mat,
                    t(1),
                    PZ | PY | NY | PX,
                ));
                m.add(bx(
                    [gx0 + glen, y0, zi],
                    [h, y1, zo],
                    mat,
                    t(2),
                    PZ | PY | NY | NX,
                ));
                // What shows through the hole: the dark side of the float, not the sky.
                m.add(bx(
                    [gx0, y0, zi],
                    [gx0 + glen, y1, zi + 40],
                    c.mat("wood_dark"),
                    420,
                    PZ,
                ));
            } else {
                m.add(bx([jx, y0, zi], [h, y1, zo], mat, t(1), PZ | PY | NY | NX));
            }
        } else if hole {
            m.add(bx([-h, y0, zi], [gx0, y1, zo], mat, t(0), PZ | PY));
            m.add(bx([gx0 + glen, y0, zi], [h, y1, zo], mat, t(1), PZ | PY));
            m.add(bx(
                [gx0, y0, zi],
                [gx0 + glen, y1, zi + 40],
                c.mat("wood_dark"),
                420,
                PZ,
            ));
        } else {
            m.add(bx([-h, y0, zi], [h, y1, zo], mat, t(0), PZ | PY));
        }
    }
    if v == Variant::Patched {
        let (row, x0, x1, pt) = (
            c.d("patch.row"),
            c.d("patch.x0"),
            c.d("patch.x1"),
            c.d("patch.t"),
        );
        let zmax = tab.iter().map(|r| r[0]).max().unwrap_or(0);
        let y1 = -row * rh + rh / 2;
        let y0 = y1 - rh - 60;
        let (z0, z1) = (zmax - 50, zmax + pt);
        m.add(bx(
            [x0, y0, z0],
            [x1, y1, z1],
            c.mat("wood_pale"),
            1000,
            PZ | PY | NY | NX | PX,
        ));
        if l == 0 {
            let s = c.mat("steel");
            let hb = c.d("bolt.half");
            for (bxp, byp) in [
                (x0 + 110, y1 - 60),
                (x1 - 110, y1 - 60),
                (x0 + 110, y0 + 60),
                (x1 - 110, y0 + 60),
            ] {
                m.add(bx(
                    [bxp - hb, byp - hb, z1],
                    [bxp + hb, byp + hb, z1 + 14],
                    s,
                    1000,
                    PZ | PY,
                ));
            }
        }
    }
}

fn beams(cx: &Ctx, m: &mut Mesh) {
    if cx.lod.0 >= 2 {
        return;
    }
    let c = cx.c;
    let (hw, yt, yb, out) = (
        c.d("beam.half_w"),
        c.d("beam.y_top"),
        c.d("beam.y_bot"),
        c.d("beam.out"),
    );
    let zmax = c.t("fascia.row").iter().map(|r| r[0]).max().unwrap_or(0);
    let mat = c.mat("wood_old");
    for (k, r) in c.t("beam.x").iter().enumerate() {
        let faces = if cx.lod.0 == 0 {
            PZ | PY | NX | PX
        } else {
            PZ | PY
        };
        m.add(bx(
            [r[0] - hw, yb, 100],
            [r[0] + hw, yt, zmax + out],
            mat,
            tone(900, 7, k as u32, 60),
            faces,
        ));
    }
}

fn iron(cx: &Ctx, m: &mut Mesh) {
    if cx.lod.0 >= 2 {
        return;
    }
    let c = cx.c;
    let h = c.d("section_half");
    let (t, len, yt, yb) = (
        c.d("plate.t"),
        c.d("plate.len"),
        c.d("plate.y_top"),
        c.d("plate.y_bot"),
    );
    let zmax = c.t("fascia.row").iter().map(|r| r[0]).max().unwrap_or(0);
    let (z0, z1) = (150, zmax + t);
    let (rust, steel) = (c.mat("rust"), c.mat("steel"));
    for s in [-1, 1] {
        let (x0, x1) = if s < 0 { (-h, -h + len) } else { (h - len, h) };
        let faces = if cx.lod.0 == 0 {
            PZ | PY | NY | if s < 0 { PX } else { NX }
        } else {
            PZ | PY
        };
        m.add(bx([x0, yb, z0], [x1, yt, z1], rust, 900, faces));
        if cx.lod.0 == 0 {
            let hb = c.d("bolt.half");
            for b in c.t("plate.bolts") {
                let (bxp, byp) = (s * (h - b[1]), (yt + yb) / 2 + b[0]);
                m.add(bx(
                    [bxp - hb, byp - hb, z1],
                    [bxp + hb, byp + hb, z1 + 14],
                    steel,
                    1050,
                    PZ | PY,
                ));
            }
        }
    }
    // Vertical straps over the planks, under the posts.
    let (st, sw, sx) = (c.d("strap.t"), c.d("strap.half_w"), c.d("strap.x"));
    let (rows, rh, gap) = (c.d("fascia.rows"), c.d("fascia.row_h"), c.d("fascia.gap"));
    for s in [-1, 1] {
        let faces = if cx.lod.0 == 0 { PZ | NX | PX } else { PZ };
        m.add(bx(
            [s * sx - sw, -rows * rh + gap + 10, 150],
            [s * sx + sw, -rh / 5, zmax + st],
            rust,
            850,
            faces,
        ));
    }
}

fn posts_and_rope(cx: &Ctx, v: Variant, m: &mut Mesh) {
    let c = cx.c;
    let l = cx.lod.0;
    let h = c.d("section_half");
    let (px, pz, half, ptop, k0) = (
        c.d("post.x"),
        c.d("post.z"),
        c.d("post.half"),
        c.d("post.top"),
        c.d("kerb.top"),
    );
    let (wood, rust) = (c.mat("wood_old"), c.mat("rust"));
    assert_eq!(
        2 * px,
        h,
        "the posts stand half a section from the section ends"
    );
    for (i, sx) in [-1, 1].into_iter().enumerate() {
        let x = sx * px;
        if l <= 1 {
            let post = stone(
                [x, (k0 + ptop) / 2, pz],
                [half, (ptop - k0) / 2, half],
                21 + i as u32,
                wood,
                1000,
                90,
            );
            m.add(post);
        } else {
            m.add(bx(
                [x - half, k0, pz - half],
                [x + half, ptop, pz + half],
                wood,
                1000,
                NX | PX | PZ | PY,
            ));
        }
        if l == 0 {
            let (c0, c1, ch) = (c.d("collar.y0"), c.d("collar.y1"), c.d("collar.half"));
            m.add(bx(
                [x - ch, c0, pz - ch],
                [x + ch, c1, pz + ch],
                rust,
                900,
                PY | NX | PX | NZ | PZ,
            ));
        }
    }
    let sag_in = if v == Variant::Slack {
        c.d("rope.sag_slack")
    } else {
        c.d("rope.sag")
    };
    let step = if l == 0 { 500 } else { 1000 };
    let z = rope_z(c);
    let mat = c.mat("sandbag_dark");
    for k in 0..(2 * h / step) {
        let (x0, x1) = (-h + k * step, -h + (k + 1) * step);
        let a = [x0, rope_y(c, x0, sag_in), z];
        let b = [x1, rope_y(c, x1, sag_in), z];
        m.add(rope_part(cx, a, b, mat, 1000));
    }
}

/// One 4 m section of the deck edge.
pub fn side(cx: &Ctx, v: Variant) -> Mesh {
    let mut m = Mesh::new();
    kerb(cx, &mut m);
    fascia(cx, v, &mut m);
    beams(cx, &mut m);
    iron(cx, &mut m);
    posts_and_rope(cx, v, &mut m);
    check_height(cx.c, &m);
    m
}

// ---- corners ------------------------------------------------------------------------------------------------

/// The piece that fills the square outside an outer corner of the deck: the two sections that meet at the corner end
/// at the corner point (x = 0 for the one along x, z = 0 for the one along z, which is this frame turned a quarter
/// and mirrored), the piece holds the kerb and fascia of the missing square, a corner post and the two rope ends that
/// lead from the post down to the end heights of the sections.
pub fn corner_outer(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let l = cx.lod.0;
    let (top, blk, cp) = (c.d("kerb.top"), c.d("corner.block"), c.d("corner.post"));
    let mut m = Mesh::new();
    let wood = c.mat("wood");
    let faces = if l == 0 {
        PY | PX | PZ | NY
    } else {
        PY | PX | PZ
    };
    m.add(bx([0, 0, 0], [blk, top, blk], wood, 1000, faces));
    let (rows, rh, gap) = (c.d("fascia.rows"), c.d("fascia.row_h"), c.d("fascia.gap"));
    let tab = c.t("fascia.row");
    if l == 0 {
        for (i, r) in tab.iter().enumerate() {
            let (y1, zo) = (-(i as i32) * rh, r[0]);
            m.add(bx(
                [0, y1 - (rh - gap), 0],
                [zo, y1, zo],
                row_mat(c, i),
                tone(r[1], 60, i as u32, 30),
                PX | PZ,
            ));
        }
    } else {
        m.add(bx(
            [0, -rows * rh + gap, 0],
            [tab[0][0], 0, tab[0][0]],
            c.mat("wood_old"),
            900,
            PX | PZ,
        ));
    }
    corner_post(cx, cp, cp, &mut m);
    let (z, mat) = (rope_z(c), c.mat("sandbag_dark"));
    let ye = rope_y(c, c.d("section_half"), c.d("rope.sag"));
    m.add(rope_part(
        cx,
        [0, ye, z],
        [cp, c.d("rope.top"), z],
        mat,
        1000,
    ));
    m.add(rope_part(
        cx,
        [z, ye, 0],
        [z, c.d("rope.top"), cp],
        mat,
        1000,
    ));
    check_height(c, &m);
    m
}

/// The piece for an inner corner (the water on one side only, the deck on the other three): a post where the two ropes
/// cross. The two sections overlap there under the kerb (see `docs/rules/bridge_kit.md`).
pub fn corner_inner(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let z = rope_z(c);
    corner_post(cx, -z, z, &mut m);
    check_height(c, &m);
    m
}

fn corner_post(cx: &Ctx, x: i32, z: i32, m: &mut Mesh) {
    let c = cx.c;
    let l = cx.lod.0;
    let (k0, ptop, half) = (c.d("kerb.top"), c.d("post.top"), c.d("post.half"));
    let wood = c.mat("wood_old");
    if l <= 1 {
        m.add(stone(
            [x, (k0 + ptop) / 2, z],
            [half, (ptop - k0) / 2, half],
            31,
            wood,
            1000,
            90,
        ));
    } else {
        m.add(bx(
            [x - half, k0, z - half],
            [x + half, ptop, z + half],
            wood,
            1000,
            NX | PX | PZ | PY,
        ));
    }
    if l == 0 {
        let (c0, c1, ch) = (c.d("collar.y0"), c.d("collar.y1"), c.d("collar.half"));
        m.add(bx(
            [x - ch, c0, z - ch],
            [x + ch, c1, z + ch],
            c.mat("rust"),
            900,
            PY | NX | PX | NZ | PZ,
        ));
    }
}

// ---- float end ----------------------------------------------------------------------------------------------

fn hull_pt(c: &Config, o: &[i32], y: i32, off: i32) -> P {
    let (top, bot) = (c.d("float.top"), c.d("float.bottom"));
    let t = (top - y) * 1000 / (top - bot);
    let sx = 1000 - (1000 - c.d("float.shrink_x")) * t / 1000;
    let sz = 1000 - (1000 - c.d("float.shrink_z")) * t / 1000;
    let (mut x, mut z) = (o[0] * sx / 1000, o[1] * sz / 1000);
    if off != 0 {
        let (dx, dz) = (f64::from(x), f64::from(z - c.d("float.centre_z")));
        let len = dx.hypot(dz);
        if len > 0.0 {
            x += (dx / len * f64::from(off)).round() as i32;
            z += (dz / len * f64::from(off)).round() as i32;
        }
    }
    [x, y, z]
}

#[allow(clippy::too_many_arguments)]
/// The sides of the hull between two heights, the root edge (against the fascia) left out.
fn hull_band(c: &Config, m: &mut Mesh, ya: i32, yb: i32, off: i32, mat: Mat, tn: i32, seed: u32) {
    let o = c.t("float.outline");
    let cz = c.d("float.centre_z");
    for i in 1..o.len() {
        let j = (i + 1) % o.len();
        let (pa, pb) = (hull_pt(c, &o[i], ya, off), hull_pt(c, &o[j], ya, off));
        let (qb, qa) = (hull_pt(c, &o[j], yb, off), hull_pt(c, &o[i], yb, off));
        let out = [
            i64::from((pa[0] + pb[0]) / 2),
            0,
            i64::from((pa[2] + pb[2]) / 2 - cz),
        ];
        let mut band = Mesh::new();
        band.face(&[pa, pb, qb, qa], mat, out);
        m.add(band.toned(tone(tn, seed, i as u32, 40)));
    }
}

/// Half the width of the float's gunwale outline at `z` (the straight root part, the shoulders, the bow).
fn half_width(c: &Config, z: i32) -> i32 {
    let o = c.t("float.outline");
    for i in 1..o.len() - 2 {
        let (p, q) = (&o[i], &o[i + 1]);
        if z >= p[1] && z <= q[1] && q[1] > p[1] {
            return p[0] + (q[0] - p[0]) * (z - p[1]) / (q[1] - p[1]);
        }
    }
    0
}

fn rim(c: &Config, m: &mut Mesh, full: bool) {
    let o = c.t("float.outline");
    let (top, w, rh, cz) = (
        c.d("float.top"),
        c.d("float.rim_w"),
        c.d("float.rim_h"),
        c.d("float.centre_z"),
    );
    let mat = c.mat("wood_old");
    for i in 1..o.len() {
        let j = (i + 1) % o.len();
        let (a, b) = (&o[i], &o[j]);
        let (dx, dz) = (f64::from(b[0] - a[0]), f64::from(b[1] - a[1]));
        let len = dx.hypot(dz);
        let (mut nx, mut nz) = (dz / len, -dx / len);
        let mid = (
            f64::from(a[0] + b[0]) / 2.0,
            f64::from(a[1] + b[1]) / 2.0 - f64::from(cz),
        );
        if nx * mid.0 + nz * mid.1 < 0.0 {
            (nx, nz) = (-nx, -nz);
        }
        let inset = |p: &Vec<i32>, y: i32| -> P {
            [
                p[0] - (nx * f64::from(w)).round() as i32,
                y,
                p[1] - (nz * f64::from(w)).round() as i32,
            ]
        };
        let (y0, y1) = (top, top + rh);
        let at = |p: &Vec<i32>, y: i32| -> P { [p[0], y, p[1]] };
        let out = [(nx * 1000.0) as i64, 0, (nz * 1000.0) as i64];
        let mut r = Mesh::new();
        r.face(&[at(a, y0), at(b, y0), at(b, y1), at(a, y1)], mat, out);
        r.face(
            &[at(a, y1), at(b, y1), inset(b, y1), inset(a, y1)],
            mat,
            [0, 1, 0],
        );
        if full {
            r.face(
                &[inset(a, y1), inset(b, y1), inset(b, y0), inset(a, y0)],
                mat,
                [-out[0], 0, -out[2]],
            );
        }
        m.add(r.toned(tone(900, 77, i as u32, 60)));
    }
}

/// The visible 2.5 m of a boat-shaped float beside the deck.
pub fn float_end(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let l = cx.lod.0;
    let o = c.t("float.outline");
    let (top, bot, wl) = (
        c.d("float.top"),
        c.d("float.bottom"),
        c.d("float.waterline"),
    );
    let mut m = Mesh::new();
    // The sides, by strakes (planks): grey above the water, dark and wet at and under it, moss and mud at the keel.
    let strakes = c.t("float.strakes");
    assert_eq!(strakes[0][0], wl, "the first strake ends at the waterline");
    let names = ["wood_old", "wood_dark", "moss", "soil"];
    match l {
        0 => {
            let mut ya = top;
            for (k, s) in strakes.iter().enumerate() {
                hull_band(
                    c,
                    &mut m,
                    ya,
                    s[0],
                    0,
                    c.mat(names[s[1] as usize]),
                    s[2],
                    5 + k as u32,
                );
                ya = s[0];
            }
        }
        1 => {
            hull_band(c, &mut m, top, wl, 0, c.mat("wood_old"), 960, 5);
            hull_band(c, &mut m, wl, bot, 0, c.mat("wood_dark"), 700, 6);
        }
        _ => hull_band(c, &mut m, top, bot, 0, c.mat("wood_old"), 800, 5),
    }
    // The top: a planked deck.
    let pts: Vec<P> = o.iter().map(|p| [p[0], top, p[1]]).collect();
    m.face(&pts, c.mat("wood"), [0, 1, 0]);
    // Iron bands round the hull.
    let st = c.d("float.strap_t");
    for (k, b) in c.t("float.straps").iter().enumerate() {
        if l <= 1 && (k == 0 || l == 0) {
            hull_band(c, &mut m, b[0], b[1], st, c.mat("rust"), 900, 90 + k as u32);
        }
    }
    if l <= 1 {
        rim(c, &mut m, l == 0);
    }
    if l == 0 {
        let (rw, rm) = (c.d("float.rim_w"), c.mat("wood_old"));
        for (k, z) in [400, 800, 1200, 1600, 2000].into_iter().enumerate() {
            let hw = half_width(c, z) - rw - 20;
            m.add(bx(
                [-hw, top, z - 40],
                [hw, top + 20, z + 40],
                rm,
                tone(900, 8, k as u32, 50),
                PY | PZ | NZ,
            ));
        }
        // The stem post at the bow.
        m.add(bx(
            [-45, top, 2400],
            [45, top + 190, 2500],
            c.mat("wood_dark"),
            800,
            PY | PZ | NZ | NX | PX,
        ));
    }
    // The cleat and the mooring rope to the post of the section.
    let (cx0, cz0, ch) = (
        c.d("float.cleat_x"),
        c.d("float.cleat_z"),
        c.d("float.cleat_h"),
    );
    if l <= 1 {
        m.add(bx(
            [cx0 - 60, top, cz0 - 80],
            [cx0 + 60, top + ch, cz0 + 80],
            c.mat("rust"),
            900,
            PY | NX | PX | NZ | PZ,
        ));
    }
    let tie = tie_point(c, cx0.signum());
    let from = [cx0, top + ch - 20, cz0];
    m.add(strand(
        from,
        tie,
        c.d("rope.r"),
        c.mat("sandbag_dark"),
        1000,
    ));
    check_height(c, &m);
    m
}

// ---- ramp cheek ---------------------------------------------------------------------------------------------

/// The end at the bank: a sill beam across the end of the deck, an apron of earth that falls from the sill to the
/// ground, sleepers half buried in it and stones at its foot. Nothing of it lies at z < 0 (over the deck).
pub fn ramp_cheek(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let l = cx.lod.0;
    let h = c.d("section_half");
    let (sz, sh, az, aj) = (
        c.d("cheek.sill_z"),
        c.d("cheek.sill_h"),
        c.d("cheek.apron_z"),
        c.d("cheek.apron_h"),
    );
    let (wood, old) = (c.mat("wood"), c.mat("wood_old"));
    let mut m = Mesh::new();
    match l {
        0 => {
            m.add(bx([-h, 0, 0], [-100, sh, sz], old, 960, PY | PZ | PX | NZ));
            m.add(bx([-100, 0, 0], [h, sh, sz], wood, 1000, PY | PZ | NX | NZ));
        }
        1 => {
            m.add(bx([-h, 0, 0], [h, sh, sz], old, 980, PY | PZ | NZ));
        }
        _ => {
            m.add(bx([-h, 0, 0], [h, sh, sz], old, 980, PY | PZ));
        }
    }
    // The earth apron: a lumpy sheet that is level with the sill at its top and with the ground at its foot, and
    // flat at its two ends so that the next cheek joins it.
    let (cols, rows) = [(8, 3), (4, 2), (1, 1)][l as usize];
    let (soil, moss) = (c.mat("soil"), c.mat("moss"));
    let amp = aj / 6;
    let vert = |i: i32, j: i32| -> P {
        let (x, z) = (-h + i * 2 * h / cols, sz + j * (az - sz) / rows);
        let base = sh * (az - z) / (az - sz);
        let lump_y = if i > 0 && i < cols && j > 0 && j < rows {
            jit(41, (i * 16 + j) as u32, amp)
        } else {
            0
        };
        [x, base + lump_y, z]
    };
    for i in 0..cols {
        for j in 0..rows {
            let (a, b, cc, d) = (
                vert(i, j),
                vert(i + 1, j),
                vert(i + 1, j + 1),
                vert(i, j + 1),
            );
            let k = (i * 16 + j) as u32;
            let mat = if hm(43, k) > 780 { moss } else { soil };
            let tn = (880 + hm(44, k) * 220 / 1000) as Tone;
            tri(&mut m, a, d, cc, mat, tn, [0, 1000, 0]);
            tri(&mut m, a, cc, b, mat, tn, [0, 1000, 0]);
        }
    }
    if l <= 1 {
        let bh = c.d("cheek.beam_h");
        for s in [-1, 1] {
            m.add(bx(
                [s * 1100 - 80, 0, sz + 20],
                [s * 1100 + 80, bh, az - 200],
                old,
                880,
                PY | PX | NX | PZ,
            ));
        }
    }
    let stones = c.t("cheek.stones");
    let (rings, segs) = c.clump_detail[l as usize];
    let keep = [stones.len(), 4, 2][l as usize];
    for (k, s) in stones.iter().take(keep).enumerate() {
        assert!(s[3] <= c.d("cheek.stone_max"), "a stone is too tall");
        let mats = if s[5] == 0 {
            [c.mat("stone_dark"), c.mat("stone"), moss]
        } else {
            [c.mat("stone_dark"), c.mat("stone_dark"), c.mat("stone")]
        };
        m.add(lump(&Lump {
            c: [s[0], 0, s[1]],
            r: [s[2], s[3], s[4]],
            seed: 11 + k as u32,
            rings,
            segs,
            jitter: 100,
            below: 0,
            mats,
            tone: 1000,
        }));
    }
    check_height(c, &m);
    m
}

// ---- models -------------------------------------------------------------------------------------------------

fn materials(c: &Config) -> Vec<Material> {
    c.materials
        .iter()
        .map(|(n, srgb)| Material {
            name: n.clone(),
            srgb: *srgb,
        })
        .collect()
}

fn one(c: &Config, stem: &str, build: impl Fn(&Ctx) -> Mesh) -> Model {
    let mut m = Model::new(stem, materials(c), |lod| {
        vec![Node::part("body", [0, 0, 0], build(&Ctx { c, lod }))]
    });
    compact(&mut m);
    m
}

/// Every model of the category, sorted by stem (the order of [`STEMS`]).
pub fn all(c: &Config) -> Vec<Model> {
    let out = vec![
        one(c, STEMS[0], float_end),
        one(c, STEMS[1], ramp_cheek),
        one(c, Variant::Plain.stem(), |x| side(x, Variant::Plain)),
        one(c, STEMS[3], corner_inner),
        one(c, STEMS[4], corner_outer),
        one(c, Variant::Gap.stem(), |x| side(x, Variant::Gap)),
        one(c, Variant::Patched.stem(), |x| side(x, Variant::Patched)),
        one(c, Variant::Slack.stem(), |x| side(x, Variant::Slack)),
    ];
    debug_assert!(out.iter().zip(STEMS).all(|(m, s)| m.stem == s));
    out
}

/// The files of this category: `(file name, GLB bytes)`, every model painted.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let c = config();
    let p = paint::PaintCfg::shipped();
    all(&c)
        .iter()
        .map(|m| (format!("{}.glb", m.stem), paint::paint(m, &p).glb))
        .collect()
}
