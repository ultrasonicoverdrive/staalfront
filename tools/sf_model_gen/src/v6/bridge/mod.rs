//! Set v6, category `bridge` (WP11.19b): the models of a wooden pontoon bridge, built by our own generator
//! (`docs/rules/bridge_kit.md`). The deck top itself is drawn by the ground shader; the kit is what stands beside and
//! under its edge: the `side` section (kerb beam, fascia of heavy planks, cross-beam ends, iron plates and bolts, two
//! posts and a sagging rope) in four variants, the heavy post that closes the end of a row of sections, the two corner
//! pieces, the visible end of a boxy float with a blunt bow and the cheek where the deck meets the bank.
//!
//! Frame (millimetres): x runs along the deck edge, +z is the outward normal (over the water, or onto the bank for the
//! cheek), +y is up, y = 0 is the deck top and z = 0 the cell edge. The sizes, places and colours are in
//! `assets/design/bridge_v6.ron` and read by name through the props' [`Config`]; the small steps of a recipe (the tone of
//! one face, a bolt's distance to its plate's edge, the seeds) stand in the recipe. The meshes are painted by [`paint`].

use crate::paint::noise::fbm;

use crate::kit::{Lod, Mat, Material, Mesh, Model, Node, P, Tone};

use super::props::geo::{Lump, jit, lump, stone, tri};
use super::props::{Config, compact};

pub mod paint;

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
pub const STEMS: [&str; 9] = [
    "neutral_bridge_float_end",
    "neutral_bridge_ramp_cheek",
    "neutral_bridge_side",
    "neutral_bridge_side_corner_inner",
    "neutral_bridge_side_corner_outer",
    "neutral_bridge_side_end",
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
    let far = cx.c.d("rope.r_far");
    match cx.lod.0 {
        0 => strand(a, b, cx.c.d("rope.r"), mat, tn),
        1 => strand(a, b, far, mat, tn),
        _ => ribbon(a, b, far, mat, tn),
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

/// Where the rope is tied on the outside of a post collar: `[x, y, z]` of the tie for the post at `sign * post.x`. The
/// float's mooring rope ends here.
pub fn tie_point(c: &Config, sign: i32) -> P {
    [
        sign * c.d("post.x"),
        c.d("rope.tie_y"),
        c.d("post.z") + c.d("collar.half"),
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

/// A square bolt head on a face that looks along `axis` (1 up, 2 outward), its foot at `p`.
fn bolt(c: &Config, p: P, axis: usize) -> Mesh {
    let (h, t) = (c.d("bolt.half"), c.d("bolt.t"));
    let (mut lo, mut hi) = (add(p, [-h; 3]), add(p, [h; 3]));
    (lo[axis], hi[axis]) = (p[axis], p[axis] + t);
    let faces = if axis == 1 { NX | PX } else { 0 };
    bx(lo, hi, c.mat("bolt"), 1000, faces | PY | PZ)
}

fn kerb(cx: &Ctx, m: &mut Mesh) {
    let c = cx.c;
    let h = c.d("section_half");
    let (top, zi, zo, zm, g) = (
        c.d("kerb.top"),
        c.d("kerb.z_in"),
        c.d("kerb.z_out"),
        c.d("kerb.seam_z"),
        c.d("kerb.gap"),
    );
    let wood = c.mat("wood");
    if cx.lod.0 > 0 {
        let faces = PY | NZ | PZ | if cx.lod.0 == 1 { NY } else { 0 };
        m.add(bx([-h, 0, zi], [h, top, zo], wood, 960, faces));
        return;
    }
    // Two heavy boards side by side, each in two lengths; what shows in the seams is dark.
    for (z0, z1, row) in [(zi, zm - g, 0), (zm + g, zo, 1)] {
        let r = &c.t("kerb.board")[row];
        let (jx, a, b) = (r[0], r[1] as Tone, r[2] as Tone);
        let side = PY | if row == 0 { NZ } else { PZ | NY };
        m.add(bx([-h, 0, z0], [jx - g, top, z1], wood, a, PX | side));
        m.add(bx([jx + g, 0, z0], [h, top, z1], wood, b, NX | side));
    }
    let dark = c.mat("wood_dark");
    m.add(bx([-h, 0, zm - g], [h, top - 8, zm + g], dark, 500, PY));
    // An iron strap over the joint of the outer board, and the half of a plate at each end of the section.
    let (t, pl, z0) = (
        c.d("kerb.iron_t"),
        c.d("kerb.plate_len"),
        c.d("kerb.plate_z"),
    );
    let jx = c.t("kerb.board")[1][0];
    let (sw, zs, iron) = (c.d("strap.half_w") + 15, zm + g + 20, c.mat("iron"));
    for (x0, x1, za, ends, tn) in [
        (jx - sw, jx + sw, zs, NX | PX, 960),
        (-h, -h + pl, z0, PX, 1000),
        (h - pl, h, z0, NX, 1000),
    ] {
        let hi = [x1, top + t, zo + t];
        m.add(bx([x0, top, za], hi, iron, tn, PY | NZ | ends));
        m.add(bx([x0, 50, zo], hi, iron, tn, PZ | NY | ends));
        let x = (x0 + x1) / 2;
        m.add(bolt(c, [x, top + t, za + 60], 1));
        m.add(bolt(c, [x, top + t, zo - 60], 1));
        m.add(bolt(c, [x, 110, zo + t], 2));
    }
}

/// The material of fascia row `i`: grey above the water, dark under it (the damp is the painter's).
fn row_mat(c: &Config, i: usize) -> Mat {
    let wr = c.d("fascia.water_row") as usize;
    c.mat(if i >= wr {
        "wood_dark"
    } else if i.is_multiple_of(2) {
        "wood_old"
    } else {
        "wood"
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
            m.add(bx([-h, y0, zi], [jx, y1, zo], mat, t(0), PZ | PX));
            if hole {
                assert!(jx < gx0 && gx0 + glen < h);
                m.add(bx([jx, y0, zi], [gx0, y1, zo], mat, t(1), PZ | PX));
                m.add(bx([gx0 + glen, y0, zi], [h, y1, zo], mat, t(2), PZ | NX));
                // What shows through the hole: the dark side of the float, not the sky.
                m.add(bx(
                    [gx0, y0, zi],
                    [gx0 + glen, y1, zi + 40],
                    c.mat("wood_dark"),
                    420,
                    PZ,
                ));
            } else {
                m.add(bx([jx, y0, zi], [h, y1, zo], mat, t(1), PZ | NX));
            }
        } else if hole {
            m.add(bx([-h, y0, zi], [gx0, y1, zo], mat, t(0), PZ));
            m.add(bx([gx0 + glen, y0, zi], [h, y1, zo], mat, t(1), PZ));
            m.add(bx(
                [gx0, y0, zi],
                [gx0 + glen, y1, zi + 40],
                c.mat("wood_dark"),
                420,
                PZ,
            ));
        } else {
            m.add(bx([-h, y0, zi], [h, y1, zo], mat, t(0), PZ));
        }
        // A plank that stands further out than the one above shows its top as a step.
        if i > 0 && zo > tab[i - 1][0] {
            m.add(bx([-h, y1, tab[i - 1][0]], [h, y1, zo], mat, t(3), PY));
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
            for x in [x0 + 110, x1 - 110] {
                for y in [y1 - 60, y0 + 60] {
                    m.add(bolt(c, [x, y, z1], 2));
                }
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
        let faces = if cx.lod.0 == 0 { PY | NX | PX } else { PY };
        let (lo, hi) = ([r[0] - hw, yb, 100], [r[0] + hw, yt, zmax + out]);
        let tn = tone(900, 7, k as u32, 60);
        m.add(bx(lo, hi, mat, tn, faces));
        m.add(bx(lo, hi, c.mat("wood_end"), tn, PZ));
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
    let rust = c.mat("iron");
    for s in [-1, 1] {
        let (x0, x1) = if s < 0 { (-h, -h + len) } else { (h - len, h) };
        let faces = if cx.lod.0 == 0 {
            PZ | PY | NY | if s < 0 { PX } else { NX }
        } else {
            PZ | PY
        };
        m.add(bx([x0, yb, z0], [x1, yt, z1], rust, 900, faces));
        if cx.lod.0 == 0 {
            for b in c.t("plate.bolts") {
                m.add(bolt(c, [s * (h - b[1]), (yt + yb) / 2 + b[0], z1], 2));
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
    let (wood, rust) = (c.mat("post"), c.mat("iron"));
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
            m.add(rope_turn(c, x, pz));
        }
    }
    let sag_in = if v == Variant::Slack {
        c.d("rope.sag_slack")
    } else {
        c.d("rope.sag")
    };
    let step = if l == 0 { 250 } else { 1000 };
    let z = rope_z(c);
    let mat = c.mat("rope");
    for k in 0..(2 * h / step) {
        let (x0, x1) = (-h + k * step, -h + (k + 1) * step);
        let a = [x0, rope_y(c, x0, sag_in), z];
        let b = [x1, rope_y(c, x1, sag_in), z];
        m.add(rope_part(cx, a, b, mat, 1000));
    }
}

/// The rope wound once round a post.
fn rope_turn(c: &Config, x: i32, z: i32) -> Mesh {
    let (r, half, y) = (c.d("rope.r"), c.d("post.half"), c.d("rope.top"));
    let o = half + r;
    bx(
        [x - o, y - 2 * r, z - o],
        [x + o, y + r, z + o],
        c.mat("rope"),
        940,
        PY | NX | PX | NZ | PZ,
    )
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

// ---- end of a row ----------------------------------------------------------------------------------------------

/// Where the rope of the last section arrives in the frame of the end post, whose origin is the end of that section
/// (x = +-`section_half` there, x = 0 here).
pub fn end_tie(c: &Config) -> P {
    let y = rope_y(c, c.d("section_half"), c.d("rope.sag"));
    [0, y, rope_z(c)]
}

/// An upright squared timber whose top edges are cut off by `cut`; `sides` are the side faces it has (as in [`bx`]),
/// `mats` the wood of its sides and of its sawn top.
fn timber(lo: P, hi: P, cut: i32, sides: u8, mats: [Mat; 2], tn: Tone) -> Mesh {
    let ([x0, _, z0], [x1, top, z1]) = (lo, hi);
    let y = top - cut;
    let mut m = bx(lo, [x1, y, z1], mats[0], tn, sides);
    let foot = [[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]];
    let head = [
        [x0 + cut, top, z0 + cut],
        [x1 - cut, top, z0 + cut],
        [x1 - cut, top, z1 - cut],
        [x0 + cut, top, z1 - cut],
    ];
    let outs = [[0, 1, -1], [1, 1, 0], [0, 1, 1], [-1, 1, 0]];
    let mut cap = Mesh::new();
    for (k, out) in outs.into_iter().enumerate() {
        let j = (k + 1) % 4;
        cap.face(&[foot[k], foot[j], head[j], head[k]], mats[0], out);
    }
    cap.face(&head, mats[1], [0, 1, 0]);
    m.add(cap.toned(tn));
    m
}

/// What ends a row of sections at the bank: two heavy squared timbers side by side, driven into the ground in line with
/// the kerb, iron straps round both, and the rope of the section wound round the taller, outer one. It is centred on the
/// section's end (x = 0) and the same toward both sides of it, so one model serves every end of a bridge, turned and
/// never mirrored. Its sides are closed over the whole end of the kerb and the fascia, which the section leaves open.
pub fn side_end(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let l = cx.lod.0;
    let (hx, y0) = (c.d("end.half_x"), c.d("end.y_bot"));
    let (zi, zs, zo) = (c.d("end.z_in"), c.d("end.z_seam"), c.d("end.z_out"));
    let (low, high) = (c.d("end.top_in"), c.d("end.top"));
    let cut = if l == 0 { c.d("end.cut") } else { 0 };
    let mats = [c.mat("post"), c.mat("wood_end")];
    let mut m = Mesh::new();
    for (z0, z1, top, side, tn) in [(zi, zs, low, NZ, 930), (zs, zo, high, PZ, 1000)] {
        let (lo, hi) = ([-hx, y0, z0], [hx, top, z1]);
        let sides = NX | PX | side;
        m.add(if cut > 0 {
            timber(lo, hi, cut, sides, mats, tn)
        } else {
            bx(lo, hi, mats[0], tn, sides | PY)
        });
    }
    // The taller timber shows its inner side over the lower one.
    m.add(bx(
        [-hx, low - cut, zs],
        [hx, high - cut, zo],
        mats[0],
        960,
        NZ,
    ));
    // Iron straps round both timbers: one over the kerb, one on the fascia (which has the deck behind it).
    let (t, iron) = (c.d("kerb.iron_t"), c.mat("iron"));
    let straps = [2, 1, 0][l as usize];
    for (k, s) in c.t("end.strap").iter().take(straps).enumerate() {
        let faces = NX | PX | PZ | PY | if k == 0 { NZ } else { 0 };
        let (lo, hi) = ([-hx - t, s[0], zi - t], [hx + t, s[1], zo + t]);
        m.add(bx(lo, hi, iron, 930, faces));
        if l == 0 {
            for x in [-c.d("end.bolt_x"), c.d("end.bolt_x")] {
                m.add(bolt(c, [x, (s[0] + s[1]) / 2, zo + t], 2));
            }
        }
    }
    // The rope, wound round the outer timber at the height where the section's rope arrives.
    let (tie, r, rope) = (end_tie(c), c.d("rope.r"), c.mat("rope"));
    let turns = c.t("end.turns");
    let turn = |ya: i32, yb: i32, out: i32, tn: Tone| {
        bx(
            [-hx - out, ya, zs - out],
            [hx + out, yb, zo + out],
            rope,
            tn,
            PY | NX | PX | NZ | PZ,
        )
    };
    match l {
        0 => {
            for (k, s) in turns.iter().enumerate() {
                let y = tie[1] + s[0];
                m.add(turn(y - r, y + r, s[1], tone(960, 97, k as u32, 60)));
            }
            // Its loose end hangs from the knot in the middle of the outer side.
            m.add(bx(
                [-r, c.d("end.tail_y"), zo],
                [r, tie[1] + r, zo + 2 * r],
                rope,
                1000,
                NX | PX | PZ | PY | NY,
            ));
        }
        1 => {
            let (a, b) = (&turns[0], &turns[turns.len() - 1]);
            m.add(turn(tie[1] + a[0] - r, tie[1] + b[0] + r, a[1], 960));
        }
        _ => {}
    }
    check_height(c, &m);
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
    if l == 0 {
        let (zm, g, dark) = (c.d("kerb.seam_z"), c.d("kerb.gap"), c.mat("wood_dark"));
        m.add(bx([0, 0, 0], [blk, top, zm - g], wood, 1010, PY | PX | NY));
        m.add(bx([0, 0, zm + g], [blk, top, blk], wood, 930, faces));
        m.add(bx([0, 0, zm - g], [blk, top - 8, zm + g], dark, 500, PY));
    } else {
        m.add(bx([0, 0, 0], [blk, top, blk], wood, 960, faces));
    }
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
    let (z, mat) = (rope_z(c), c.mat("rope"));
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
    let wood = c.mat("post");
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
            c.mat("iron"),
            900,
            PY | NX | PX | NZ | PZ,
        ));
        m.add(rope_turn(c, x, z));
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
    // An iron band round the root must not reach over the deck.
    [x, y, z.max(0)]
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
    let mat = c.mat("float_side");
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
        m.add(r.toned(tone(1080, 77, i as u32, 70)));
    }
}

/// An iron angle down each corner of the hull, over both sides.
fn corner_irons(c: &Config, m: &mut Mesh) {
    let o = c.t("float.outline");
    let (y1, y0, w, t) = (
        c.d("float.top") + c.d("float.rim_h") + 4,
        c.d("float.iron_y"),
        c.d("float.iron_w"),
        c.d("float.iron_t"),
    );
    for i in 2..o.len() {
        for j in [i - 1, (i + 1) % o.len()] {
            let len = f64::from(o[j][0] - o[i][0]).hypot(f64::from(o[j][1] - o[i][1]));
            let f = f64::from(w) / len;
            let q: Vec<i32> = (0..2)
                .map(|k| o[i][k] + (f64::from(o[j][k] - o[i][k]) * f).round() as i32)
                .collect();
            let (a1, a0) = (hull_pt(c, &o[i], y1, t), hull_pt(c, &o[i], y0, t));
            let (b1, b0) = (hull_pt(c, &q, y1, t), hull_pt(c, &q, y0, t));
            let out = [
                i64::from(a1[0] + b1[0]),
                0,
                i64::from(a1[2] + b1[2] - 2 * c.d("float.centre_z")),
            ];
            let mut p = Mesh::new();
            p.face(&[a1, b1, b0, a0], c.mat("iron"), out);
            // And its flat part over the gunwale.
            let lift = |v: P| [v[0], y1, v[2]];
            let inset = |v: P| {
                let (dx, dz) = (f64::from(v[0]), f64::from(v[2] - c.d("float.centre_z")));
                let k = 1.0 - f64::from(w) / dx.hypot(dz);
                let z = c.d("float.centre_z") + (dz * k).round() as i32;
                [(dx * k).round() as i32, y1, z]
            };
            let q = [lift(a1), lift(b1), inset(b1), inset(a1)];
            p.face(&q, c.mat("iron"), [0, 1, 0]);
            m.add(p.toned(tone(960, 91, i as u32, 40)));
        }
    }
}

/// How far the float reaches (z) at `x` from its middle.
fn bow_z(c: &Config, x: i32) -> i32 {
    let o = c.t("float.outline");
    let (p, q) = (&o[2], &o[3]);
    if x <= q[0] {
        return q[1];
    }
    q[1] + (p[1] - q[1]) * (x - q[0]) / (p[0] - q[0])
}

/// The visible 2.5 m of a heavy, boxy float beside the deck: a flat bow with cut corners.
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
    // The sides, by strakes (planks): brown above the water, dark under it; the wet band is the painter's.
    let strakes = c.t("float.strakes");
    let (dry, wet) = (c.mat("float_side"), c.mat("wood_dark"));
    assert!(
        strakes.iter().any(|s| s[0] == wl),
        "a strake ends at the waterline"
    );
    match l {
        0 => {
            let mut ya = top;
            for (k, s) in strakes.iter().enumerate() {
                let mat = if s[0] >= wl { dry } else { wet };
                hull_band(c, &mut m, ya, s[0], 0, mat, s[1], 5 + k as u32);
                ya = s[0];
            }
        }
        1 => {
            hull_band(c, &mut m, top, wl, 0, dry, 960, 5);
            hull_band(c, &mut m, wl, bot, 0, wet, 900, 6);
        }
        _ => hull_band(c, &mut m, top, bot, 0, dry, 900, 5),
    }
    // The top: heavy boards along the float over a dark bottom, cut to the bow.
    let deck = c.mat("float_deck");
    let floor = top - if l == 0 { 30 } else { 0 };
    let pts: Vec<P> = o.iter().map(|p| [p[0], floor, p[1]]).collect();
    if l == 0 {
        m.face(&pts, c.mat("wood_dark"), [0, 1, 0]);
        let (g, rw) = (c.d("float.deck_gap"), c.d("float.rim_w"));
        let end = |x: i32| bow_z(c, x.abs() + rw / 2) - rw / 2;
        for (k, w) in c.t("float.deck_x")[0].windows(2).enumerate() {
            let (x0, x1) = (w[0] + g, w[1] - g);
            let q = [
                [x0, top, 0],
                [x1, top, 0],
                [x1, top, end(x1)],
                [x0, top, end(x0)],
            ];
            let mut b = Mesh::new();
            b.face(&q, deck, [0, 1, 0]);
            m.add(b.toned(tone(980, 33, k as u32, 110)));
        }
    } else {
        m.face(&pts, deck, [0, 1, 0]);
    }
    if l <= 1 {
        rim(c, &mut m, l == 0);
    }
    let (cx0, cz0, ch) = (
        c.d("float.cleat_x"),
        c.d("float.cleat_z"),
        c.d("float.cleat_h"),
    );
    if l == 0 {
        corner_irons(c, &mut m);
        // Cross battens with a bolt at each end.
        let (bw, bh) = (c.d("float.batten_w"), c.d("float.batten_h"));
        for (k, r) in c.t("float.batten_z").iter().enumerate() {
            let hw = half_width(c, r[0] + bw) - c.d("float.rim_w") - 10;
            m.add(bx(
                [-hw, top, r[0] - bw],
                [hw, top + bh, r[0] + bw],
                c.mat("float_side"),
                tone(1060, 8, k as u32, 60),
                PY | PZ | NZ,
            ));
            for x in [-hw + 70, hw - 70] {
                m.add(bolt(c, [x, top + bh, r[0]], 1));
            }
        }
        // The bollard: a short iron post with a bar through it.
        let (iron, faces) = (c.mat("iron"), PY | NX | PX | NZ | PZ);
        let (lo, hi) = ([cx0 - 35, top, cz0 - 35], [cx0 + 35, top + ch, cz0 + 35]);
        m.add(bx(lo, hi, iron, 950, faces));
        let (lo, hi) = (
            [cx0 - 110, top + ch - 60, cz0 - 18],
            [cx0 + 110, top + ch - 25, cz0 + 18],
        );
        m.add(bx(lo, hi, iron, 1000, faces));
    }
    // The mooring rope to the post of the section, hanging a little.
    let (from, tie) = ([cx0, top + ch - 80, cz0], tie_point(c, cx0.signum()));
    let n = [8, 3, 1][l as usize];
    let at = |k: i32| -> P {
        let drop = 4 * c.d("rope.sag_mooring") * k * (n - k) / (n * n);
        let p = [0, 1, 2].map(|i| from[i] + (tie[i] - from[i]) * k / n);
        [p[0], p[1] - drop, p[2]]
    };
    for k in 0..n {
        m.add(rope_part(cx, at(k), at(k + 1), c.mat("rope"), 1000));
    }
    check_height(c, &m);
    m
}

// ---- ramp cheek ---------------------------------------------------------------------------------------------

/// The end at the bank: a sill beam across the end of the deck, an apron of earth that falls from the sill to the
/// ground, sleepers half buried in it and flat stones at its foot. Nothing of it lies at z < 0 (over the deck), and
/// nothing rises over `cheek.lane_max`: units drive over its whole width with their feet at y = 0.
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
            m.add(bx(
                [-h, 0, 0],
                [-100, sh, sz],
                old,
                960,
                PY | PZ | PX | NZ | NX,
            ));
            let faces = PY | PZ | NX | NZ | PX;
            m.add(bx([-100, 0, 0], [h, sh, sz], wood, 1000, faces));
        }
        1 => {
            m.add(bx([-h, 0, 0], [h, sh, sz], old, 980, PY | PZ | NZ));
        }
        _ => {
            m.add(bx([-h, 0, 0], [h, sh, sz], old, 980, PY | PZ));
        }
    }
    // The mud: a lumpy sheet that falls from the sill to a ragged foot on the ground. Its two ends are level across, so
    // that the next cheek joins it.
    let (cols, rows) = [(24, 5), (8, 3), (4, 1)][l as usize];
    let soil = c.mat("soil");
    let lane = c.d("cheek.lane_max");
    let (amp, amp_y) = if l == 0 {
        (c.d("cheek.lump"), c.d("cheek.lump_y"))
    } else {
        (0, 0)
    };
    let inner = |i: i32| i > 0 && i < cols;
    let vert = |i: i32, j: i32| -> P {
        let x = -h + i * 2 * h / cols;
        let out = (fbm([x, 0, 0], [700; 3], 3, 45) - 512) * c.d("cheek.ragged") / 300;
        let foot = az + if inner(i) { out } else { 0 };
        let t = j * 1000 / rows;
        let mut p = [x, mud_y(aj, t), sz + (foot - sz) * t / 1000];
        if inner(i) && j > 0 && j < rows {
            let k = (i * 16 + j) as u32;
            p = add(p, [jit(46, k, amp), jit(41, k, amp_y), jit(47, k, amp)]);
            p[1] = p[1].clamp(5, lane);
        }
        p
    };
    let mut mud = Mesh::new();
    for i in 0..cols {
        for j in 0..rows {
            let q = [
                vert(i, j),
                vert(i + 1, j),
                vert(i + 1, j + 1),
                vert(i, j + 1),
            ];
            tri(&mut mud, q[0], q[3], q[2], soil, 1000, [0, 1000, 0]);
            tri(&mut mud, q[0], q[2], q[1], soil, 1000, [0, 1000, 0]);
        }
    }
    m.add(mud.lathed());
    if l <= 1 {
        for (k, r) in c.t("cheek.sleepers").iter().enumerate() {
            let end = |x: i32, z: i32, up: i32| -> P {
                [x, mud_y(aj, (z - sz) * 1000 / (az - sz)) + up, z]
            };
            let tn = tone(940, 48, k as u32, 80);
            sleeper(cx, &mut m, end(r[0], r[1], r[4]), end(r[2], r[3], r[5]), tn);
        }
    }
    let stones = c.t("cheek.stones");
    let (rings, segs) = c.clump_detail[l as usize];
    let keep = [stones.len(), 4, 2][l as usize];
    for (k, s) in stones.iter().take(keep).enumerate() {
        assert!(s[3] <= c.d("cheek.stone_max"), "a stone is too tall");
        let mat = c.mat(if s[5] == 0 { "stone" } else { "stone_dark" });
        m.add(lump(&Lump {
            c: [s[0], 0, s[1]],
            r: [s[2], s[3], s[4]],
            seed: 11 + k as u32,
            rings,
            segs,
            jitter: 160,
            below: 0,
            mats: [mat; 3],
            tone: 1000,
        }));
    }
    let top = m
        .tris
        .iter()
        .flat_map(|t| t.v.iter().map(|v| v[1]))
        .max()
        .unwrap_or(0);
    assert!(top <= lane, "the cheek reaches {top} mm into the lane");
    m
}

/// The height of the mud at `t` per mille of the way from the sill to its foot: steeper toward the foot.
fn mud_y(high: i32, t: i32) -> i32 {
    high * (1000 - t) / 1000 * (1000 + t / 2) / 1000
}

/// A squared timber from `a` to `b` (the middle of its top at each end), down to the ground.
fn sleeper(cx: &Ctx, m: &mut Mesh, a: P, b: P, tn: Tone) {
    let c = cx.c;
    let hw = f64::from(c.d("cheek.sleeper_w"));
    let (dx, dz) = (f64::from(b[0] - a[0]), f64::from(b[2] - a[2]));
    let len = dx.hypot(dz);
    let s = [
        (-dz / len * hw).round() as i32,
        0,
        (dx / len * hw).round() as i32,
    ];
    let low = |p: P| [p[0], 0, p[2]];
    let n = s.map(|v| -v);
    let (a0, a1, b0, b1) = (add(a, n), add(a, s), add(b, n), add(b, s));
    let side = s.map(i64::from);
    let end = [i64::from(b[0] - a[0]), 0, i64::from(b[2] - a[2])];
    let (wood, sawn) = (c.mat("sleeper"), c.mat("wood_end"));
    let mut t = Mesh::new();
    t.face(&[a0, a1, b1, b0], wood, [0, 1, 0]);
    if cx.lod.0 == 0 {
        t.face(&[a1, b1, low(b1), low(a1)], wood, side);
        t.face(&[a0, b0, low(b0), low(a0)], wood, side.map(|v| -v));
        t.face(&[a0, a1, low(a1), low(a0)], sawn, end.map(|v| -v));
        t.face(&[b0, b1, low(b1), low(b0)], sawn, end);
    }
    m.add(t.toned(tn));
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
    // The painter's numbers are part of the file: a missing one fails here, not in the painting.
    let _ = paint::Nums::new(c);
    let out = vec![
        one(c, STEMS[0], float_end),
        one(c, STEMS[1], ramp_cheek),
        one(c, Variant::Plain.stem(), |x| side(x, Variant::Plain)),
        one(c, STEMS[3], corner_inner),
        one(c, STEMS[4], corner_outer),
        one(c, STEMS[5], side_end),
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
    all(&c)
        .iter()
        .map(|m| (format!("{}.glb", m.stem), paint::glb(m, &c)))
        .collect()
}
