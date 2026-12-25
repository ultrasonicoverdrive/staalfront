//! WP11.19b: the wooden pontoon bridge kit (`src/v6/bridge/`, numbers in `assets/design/bridge_v6.ron`, rules in
//! `docs/rules/bridge_kit.md`). Geometry only (no painting): the numbers of the file as literals, the triangle budgets,
//! that sections of any look join at 4 m without a gap in beam, fascia, plates and rope height, that the float's plan is a
//! boat, that nothing reaches over 0.75 m or lies over the walkable deck except the kerb, and that the float's rope
//! ends at the tie of the post it belongs to.

use sf_model_gen::kit::{Model, P, Tri};
use sf_model_gen::v6::bridge::{self, STEMS, Variant};

fn model(stem: &str) -> Model {
    bridge::all(&bridge::config())
        .into_iter()
        .find(|m| m.stem == stem)
        .unwrap_or_else(|| panic!("no model {stem}"))
}

fn tris(m: &Model, lod: usize) -> Vec<Tri> {
    m.lods[lod].world_tris()
}

fn mat_name<'a>(m: &'a Model, t: &Tri) -> &'a str {
    &m.materials[usize::from(t.mat.0)].name
}

fn verts(m: &Model, lod: usize) -> Vec<P> {
    tris(m, lod).iter().flat_map(|t| t.v).collect()
}

#[test]
fn the_numbers_of_the_ron_file_are_pinned() {
    let c = bridge::config();
    let dims: &[(&str, i32)] = &[
        ("section_half", 2000),
        ("max_height", 750),
        ("kerb.top", 250),
        ("kerb.z_in", -120),
        ("kerb.z_out", 400),
        ("kerb.seam_z", 150),
        ("fascia.z_in", 20),
        ("fascia.rows", 5),
        ("fascia.row_h", 200),
        ("fascia.gap", 10),
        ("fascia.water_row", 3),
        ("beam.half_w", 90),
        ("beam.y_top", -220),
        ("beam.y_bot", -400),
        ("beam.out", 160),
        ("plate.t", 24),
        ("plate.len", 250),
        ("plate.y_top", -90),
        ("plate.y_bot", -420),
        ("bolt.half", 20),
        ("strap.x", 1000),
        ("post.x", 1000),
        ("post.z", 250),
        ("post.half", 68),
        ("post.top", 700),
        ("collar.y0", 380),
        ("collar.y1", 440),
        ("collar.half", 84),
        ("rope.r", 13),
        ("rope.r_far", 19),
        ("rope.sag_mooring", 170),
        ("rope.top", 640),
        ("rope.sag", 130),
        ("rope.sag_slack", 300),
        ("rope.tie_y", 420),
        ("gap.row", 2),
        ("gap.x0", 300),
        ("gap.len", 1000),
        ("patch.row", 1),
        ("patch.x0", -1500),
        ("patch.x1", -650),
        ("float.top", -400),
        ("float.bottom", -1150),
        ("float.waterline", -600),
        ("cheek.sill_z", 300),
        ("cheek.sill_h", 160),
    ];
    for &(k, v) in dims {
        assert_eq!(c.d(k), v, "dims.{k}");
    }
    assert_eq!(c.d("cheek.apron_z"), 1430);
    assert_eq!(c.d("cheek.stone_max"), 260);
    assert_eq!(c.d("corner.post"), 250);
    assert_eq!(c.d("corner.block"), 400);
    assert_eq!(
        c.t("float.outline"),
        [
            vec![-900, 0],
            vec![900, 0],
            vec![900, 2000],
            vec![520, 2500],
            vec![-520, 2500],
            vec![-900, 2000]
        ]
    );
    assert_eq!(
        c.t("float.strakes")
            .iter()
            .map(|r| r[0])
            .collect::<Vec<_>>(),
        [-495, -600, -800, -1150]
    );
    assert_eq!(
        c.t("fascia.row").iter().map(|r| r[0]).collect::<Vec<_>>(),
        [200, 185, 200, 190, 200]
    );
    assert_eq!(
        c.t("beam.x").iter().map(|r| r[0]).collect::<Vec<_>>(),
        [-1500, -500, 500, 1500]
    );
    let names: Vec<&str> = c.materials.iter().map(|m| m.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "wood",
            "wood_old",
            "wood_dark",
            "wood_pale",
            "wood_end",
            "post",
            "float_side",
            "float_deck",
            "sleeper",
            "rope",
            "iron",
            "bolt",
            "soil",
            "stone",
            "stone_dark"
        ]
    );
    assert_eq!(c.materials[0].1, [120, 109, 86]);
    assert_eq!(c.materials[10].1, [60, 55, 48]);
    // The posts stand half a section from the section ends (the rope's spans meet at the section end).
    assert_eq!(2 * c.d("post.x"), c.d("section_half"));
}

#[test]
fn a_broken_file_is_refused() {
    let twice = bridge::BRIDGE_RON.replacen("(\"wood_old\",", "(\"wood\",", 1);
    assert!(
        sf_model_gen::v6::props::Config::parse(&twice)
            .unwrap_err()
            .contains("twice")
    );
    let rising = bridge::BRIDGE_RON.replace("tris: (700, 220, 60)", "tris: (700, 800, 60)");
    assert!(
        sf_model_gen::v6::props::Config::parse(&rising)
            .unwrap_err()
            .contains("must fall")
    );
}

#[test]
fn the_generator_reads_every_number() {
    let c = bridge::config();
    let _ = bridge::all(&c);
    assert_eq!(c.unused(), Vec::<String>::new());
}

#[test]
fn the_models_are_the_eight_stems_in_three_levels() {
    let c = bridge::config();
    let models = bridge::all(&c);
    let stems: Vec<&str> = models.iter().map(|m| m.stem.as_str()).collect();
    assert_eq!(
        stems,
        [
            "neutral_bridge_float_end",
            "neutral_bridge_ramp_cheek",
            "neutral_bridge_side",
            "neutral_bridge_side_corner_inner",
            "neutral_bridge_side_corner_outer",
            "neutral_bridge_side_gap",
            "neutral_bridge_side_patched",
            "neutral_bridge_side_slack",
        ]
    );
    assert_eq!(stems, STEMS);
    assert!(models.iter().all(|m| m.lods.len() == 3));
    assert_eq!(
        Variant::ALL.map(Variant::stem),
        [
            "neutral_bridge_side",
            "neutral_bridge_side_gap",
            "neutral_bridge_side_patched",
            "neutral_bridge_side_slack"
        ]
    );
}

#[test]
fn triangles_are_inside_the_budgets_and_fall_per_level() {
    let c = bridge::config();
    for m in bridge::all(&c) {
        let want: [usize; 3] = if m.stem == "neutral_bridge_float_end" {
            [500, 150, 40]
        } else {
            [700, 220, 60]
        };
        assert_eq!(c.budget(&m.stem), Some(want), "{}", m.stem);
        let t = m.triangles();
        for l in 0..3 {
            assert!(
                t[l] > 0 && t[l] <= want[l],
                "{} level {l}: {} of {}",
                m.stem,
                t[l],
                want[l]
            );
        }
        assert!(t[0] > t[1] && t[1] > t[2], "{}: {t:?}", m.stem);
    }
}

/// `(y, z, material)` of every vertex at `x`, sorted and without repeats.
fn profile(m: &Model, lod: usize, x: i32) -> Vec<(i32, i32, String)> {
    let mut out: Vec<(i32, i32, String)> = tris(m, lod)
        .iter()
        .flat_map(|t| t.v.iter().map(move |v| (v, t)))
        .filter(|(v, _)| v[0] == x)
        .map(|(v, t)| (v[1], v[2], mat_name(m, t).to_owned()))
        .collect();
    out.sort();
    out.dedup();
    out
}

#[test]
fn sections_of_any_look_join_at_four_metres() {
    let c = bridge::config();
    let plain = model(Variant::Plain.stem());
    for lod in 0..3 {
        let reference = profile(&plain, lod, -2000);
        assert!(!reference.is_empty(), "level {lod}");
        for v in Variant::ALL {
            let m = model(v.stem());
            // The right end of one section is the left end of the next: beam, fascia, plates, rope all agree.
            assert_eq!(
                profile(&m, lod, 2000),
                reference,
                "{v:?} level {lod}, right end"
            );
            assert_eq!(
                profile(&m, lod, -2000),
                reference,
                "{v:?} level {lod}, left end"
            );
        }
    }
    // The kerb beam really runs to +-2000 at its profile (250 high, from 120 over the deck to 400 over the water).
    let kerb: Vec<_> = profile(&plain, 0, 2000)
        .into_iter()
        .filter(|p| p.2 == "wood")
        .collect();
    assert!(kerb.contains(&(0, -120, "wood".into())) && kerb.contains(&(250, 400, "wood".into())));
    // The rope has the same height at both ends, whatever the look: the level lowest point of a span.
    for v in Variant::ALL {
        let m = model(v.stem());
        for x in [-2000, 2000] {
            let ys: Vec<i32> = profile(&m, 0, x)
                .into_iter()
                .filter(|p| p.2 == "rope")
                .map(|p| p.0)
                .collect();
            assert_eq!(ys.iter().min(), Some(&(640 - 130 - 13)), "{v:?} x={x}");
            assert_eq!(ys.iter().max(), Some(&(640 - 130 + 13)), "{v:?} x={x}");
        }
    }
    assert_eq!(bridge::rope_y(&c, 2000, 130), 510);
    assert_eq!(bridge::rope_y(&c, -2000, 300), 510);
    assert_eq!(bridge::rope_y(&c, 1000, 300), 640);
    assert_eq!(bridge::rope_y(&c, 0, 300), 340);
}

#[test]
fn the_variants_differ_where_they_should() {
    let plain = model(Variant::Plain.stem());
    let rope_min = |m: &Model| verts_of(m, "rope").iter().map(|v| v[1]).min().unwrap();
    let slack = model(Variant::Slack.stem());
    assert_eq!(rope_min(&plain), 640 - 130 - 13);
    assert_eq!(rope_min(&slack), 640 - 300 - 13);
    // The slack and the plain section are the same everywhere else.
    assert_eq!(plain.triangles(), slack.triangles());
    // The gap: a plank of row 2 (outer face z = 200) spans x = 300 to 1300 on the plain section and not on the gap.
    let face_there = |m: &Model| {
        tris(m, 0).iter().any(|t| {
            t.v.iter()
                .all(|v| v[2] == 200 && (-590..=-400).contains(&v[1]))
                && t.v.iter().any(|v| v[0] <= 300)
                && t.v.iter().any(|v| v[0] >= 1300)
        })
    };
    assert!(face_there(&plain));
    assert!(!face_there(&model(Variant::Gap.stem())));
    // The patch is a lighter board over the seam of rows 0 and 1, with four bolts.
    let pale = |m: &Model| {
        tris(m, 0)
            .iter()
            .filter(|t| mat_name(m, t) == "wood_pale")
            .count()
    };
    assert_eq!(pale(&plain), 0);
    assert_eq!(pale(&model(Variant::Patched.stem())), 10);
    assert!(model(Variant::Gap.stem()).triangles()[0] != plain.triangles()[0]);
}

fn verts_of(m: &Model, mat: &str) -> Vec<P> {
    tris(m, 0)
        .iter()
        .filter(|t| mat_name(m, t) == mat)
        .flat_map(|t| t.v)
        .collect()
}

#[test]
fn the_float_end_is_a_pontoon_with_a_blunt_bow() {
    let m = model("neutral_bridge_float_end");
    for lod in 0..3 {
        // The plan outline: the hull from the gunwale down (everything at or under y = -400).
        let hull: Vec<P> = verts(&m, lod)
            .into_iter()
            .filter(|v| v[1] <= -400)
            .collect();
        let half = |z0: i32, z1: i32| -> i32 {
            hull.iter()
                .filter(|v| (z0..=z1).contains(&v[2]))
                .map(|v| v[0].abs())
                .max()
                .unwrap_or(0)
        };
        let (zmax, zmin) = (
            hull.iter().map(|v| v[2]).max().unwrap(),
            hull.iter().map(|v| v[2]).min().unwrap(),
        );
        assert_eq!(zmin, 0, "level {lod}: the root is at the fascia");
        // 2.5 m of float beside the deck, and up to 30 mm more for an iron band round the bow.
        assert!((2500..=2530).contains(&zmax), "level {lod}: {zmax}");
        // A box with a flat bow and cut corners (restated: a point made it a rowing boat): full width to z = 2000, then
        // narrowing to a front of 1.04 m.
        let shoulder = half(1950, 2050);
        let bow = half(2490, 2530);
        assert!(
            (880..=960).contains(&shoulder),
            "level {lod}: shoulder {shoulder}"
        );

        assert!((500..=560).contains(&bow), "level {lod}: bow {bow}");
        // Symmetric about the axis.
        let (xmin, xmax) = (
            hull.iter().map(|v| v[0]).min().unwrap(),
            hull.iter().map(|v| v[0]).max().unwrap(),
        );
        assert_eq!(xmin, -xmax, "level {lod}");
        // The widest place is not at the bow.
        assert!(
            hull.iter()
                .filter(|v| v[0].abs() >= xmax - 5)
                .all(|v| v[2] < 2100),
            "level {lod}"
        );
    }
    // The keel is narrower than the gunwale (a hull, not a box).
    let keel = verts(&m, 0)
        .into_iter()
        .filter(|v| v[1] == -1150)
        .map(|v| v[0].abs())
        .max()
        .unwrap();
    assert!(keel < 900 * 8 / 10, "keel {keel}");
    assert_eq!(verts(&m, 0).iter().map(|v| v[1]).min(), Some(-1150));
}

#[test]
fn nothing_reaches_over_075_m_or_far_under_the_water() {
    for m in bridge::all(&bridge::config()) {
        for lod in 0..3 {
            let v = verts(&m, lod);
            let (lo, hi) = (
                v.iter().map(|p| p[1]).min().unwrap(),
                v.iter().map(|p| p[1]).max().unwrap(),
            );
            assert!(hi <= 750, "{} level {lod}: {hi}", m.stem);
            assert!(lo >= -1200, "{} level {lod}: {lo}", m.stem);
        }
    }
}

#[test]
fn only_the_kerb_lies_over_the_walkable_deck() {
    for m in bridge::all(&bridge::config()) {
        let is_side = m.stem.starts_with("neutral_bridge_side") && !m.stem.contains("corner");
        for lod in 0..3 {
            for t in tris(&m, lod) {
                if t.v.iter().all(|v| v[2] >= 0) {
                    continue;
                }
                assert!(is_side, "{} level {lod}: a face over the deck", m.stem);
                // The kerb beam: 0 to 250 high, from 120 over the deck, along the section.
                assert_eq!(mat_name(&m, &t), "wood", "{}", m.stem);
                assert!(
                    t.v.iter()
                        .all(|v| (0..=250).contains(&v[1]) && v[2] >= -120 && v[0].abs() <= 2000),
                    "{} level {lod}: {:?}",
                    m.stem,
                    t.v
                );
            }
        }
    }
}

#[test]
fn the_float_rope_ends_at_the_tie_of_a_post() {
    let c = bridge::config();
    let float = model("neutral_bridge_float_end");
    let tie = bridge::tie_point(&c, -1);
    assert_eq!(tie, [-1000, 420, 334]);
    // The rope's end ring is centred on the tie point (its four corners at +-13 in x and y, at the tie's z).
    let rope = verts_of(&float, "rope");
    for (dx, dy) in [(13, 13), (-13, 13), (-13, -13), (13, -13)] {
        assert!(
            rope.contains(&[tie[0] + dx, tie[1] + dy, tie[2]]),
            "corner {dx},{dy}"
        );
    }
    // And that point is on the collar of the post of the section: the collar's outer face is at z = 334, 380 to 440 high.
    let side = model(Variant::Plain.stem());
    let iron = verts_of(&side, "iron");
    assert!(iron.contains(&[-1084, 380, 334]) && iron.contains(&[-916, 440, 334]));
    assert!((380..=440).contains(&tie[1]) && (-1084..=-916).contains(&tie[0]));
}

/// The corner post stands at (250, 250) (x from 182 to 316 mm, z from 183 to 319 mm) (what the rope ends alone do not show).
#[test]
fn the_outer_corner_post_stands_at_250_250() {
    let outer = model("neutral_bridge_side_corner_outer");
    let post = verts_of(&outer, "post");
    for (axis, lo, hi) in [(0, 182, 316), (2, 183, 319)] {
        assert_eq!(post.iter().map(|v| v[axis]).min(), Some(lo), "axis {axis}");
        assert_eq!(post.iter().map(|v| v[axis]).max(), Some(hi), "axis {axis}");
    }
}

#[test]
fn the_corner_ropes_meet_the_ends_of_the_sections() {
    let outer = model("neutral_bridge_side_corner_outer");
    let rope = verts_of(&outer, "rope");
    // The two rope ends at the section ends (x = 0 and z = 0) are at the height of the sections' ends, 510 +- 13; z = 250 + 68 + 13.
    for (dy, dz) in [(13, 13), (-13, 13), (-13, -13), (13, -13)] {
        assert!(rope.contains(&[0, 510 + dy, 331 + dz]), "A end {dy},{dz}");
        assert!(rope.contains(&[331 + dz, 510 + dy, 0]), "B end {dy},{dz}");
    }
    // The corner kerb fills the square outside the corner and nothing else.
    let kerb: Vec<P> = verts_of(&outer, "wood");
    assert_eq!(kerb.iter().map(|v| v[0]).min(), Some(0));
    assert_eq!(kerb.iter().map(|v| v[0]).max(), Some(400));
}

#[test]
fn the_kerb_is_a_little_darker_than_the_deck() {
    let c = bridge::config();
    let m = model(Variant::Plain.stem());
    let (mut sum, mut area) = ([0f64; 3], 0f64);
    for t in tris(&m, 0) {
        let n = t.normal();
        let len = ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) as f64).sqrt();
        if n[1] <= 0 || len == 0.0 || mat_name(&m, &t) != "wood" {
            continue;
        }
        let srgb = c
            .materials
            .iter()
            .find(|x| x.0 == mat_name(&m, &t))
            .unwrap()
            .1;
        for i in 0..3 {
            sum[i] += len * f64::from(srgb[i]) * f64::from(t.tone) / 1000.0;
        }
        area += len;
    }
    let mean = sum.map(|s| s / area);
    // The deck of terrain_look.ron has a mean near (131, 123, 96): a little darker than that, and no redder. (Restated: it
    // took the iron and the posts with it, which are dark on purpose now.)
    for (got, want) in mean.iter().zip([131.0, 123.0, 96.0]) {
        assert!(
            (5.0..=25.0).contains(&(want - got)),
            "mean of the kerb's top {mean:?}"
        );
    }
    assert!(mean[0] - mean[1] < 14.0, "too red: {mean:?}");
}

#[test]
fn the_ramp_cheek_stays_low_and_on_the_bank() {
    let m = model("neutral_bridge_ramp_cheek");
    for lod in 0..3 {
        let v = verts(&m, lod);
        assert!(
            v.iter()
                .all(|p| p[2] >= 0 && p[0].abs() <= 2000 && p[1] >= 0),
            "level {lod}"
        );
        assert!(v.iter().map(|p| p[1]).max().unwrap() <= 260, "level {lod}");
    }
    // The apron is the same at both ends of the cell, so two cheeks side by side join.
    for lod in 0..3 {
        let end = |x: i32| -> Vec<(i32, i32)> {
            let mut e: Vec<(i32, i32)> = tris(&m, lod)
                .iter()
                .filter(|t| mat_name(&m, t) == "soil")
                .flat_map(|t| t.v)
                .filter(|v| v[0] == x)
                .map(|v| (v[1], v[2]))
                .collect();
            e.sort();
            e.dedup();
            e
        };
        assert!(!end(-2000).is_empty(), "level {lod}");
        assert_eq!(end(-2000), end(2000), "level {lod}");
    }
}

/// The table of the rules page is what the generator makes.
#[test]
fn the_triangle_counts_are_the_ones_in_the_rules() {
    let doc = include_str!("../../../../docs/rules/bridge_kit.md");
    for m in bridge::all(&bridge::config()) {
        let t = m.triangles();
        let row = format!("| `{}` | {} | {} | {} |", m.stem, t[0], t[1], t[2]);
        assert!(doc.contains(&row), "docs/rules/bridge_kit.md lacks {row}");
    }
}

/// `(min, max)` of the vertices of level 0 on x, y, z, in millimetres.
fn extent(m: &Model) -> [(i32, i32); 3] {
    let v = verts(m, 0);
    let ax = |f: fn(&P) -> i32| {
        (
            v.iter().map(f).min().unwrap(),
            v.iter().map(f).max().unwrap(),
        )
    };
    [ax(|p| p[0]), ax(|p| p[1]), ax(|p| p[2])]
}

/// `(stem, extent, triangles)`.
type Pinned = (&'static str, [(i32, i32); 3], [usize; 3]);

/// The size (level 0, millimetres, x then y then z) and the triangles of every part, as literals: a change of a recipe
/// that moves a part or a count has to touch this table and the rules page.
#[test]
fn the_extents_and_triangles_are_pinned_as_literals() {
    #[rustfmt::skip]
    let want: [Pinned; 8] = [
        ("neutral_bridge_float_end", [(-1013, 925), (-1150, 433), (0, 2532)], [250, 68, 18]),
        ("neutral_bridge_ramp_cheek", [(-2000, 2000), (0, 168), (0, 1743)], [394, 80, 20]),
        ("neutral_bridge_side", [(-2000, 2000), (-990, 708), (-120, 430)], [458, 106, 42]),
        ("neutral_bridge_side_corner_inner", [(-415, -247), (241, 705), (247, 415)], [32, 12, 8]),
        ("neutral_bridge_side_corner_outer", [(0, 400), (-990, 705), (0, 400)], [84, 38, 26]),
        ("neutral_bridge_side_gap", [(-2000, 2000), (-990, 708), (-120, 430)], [464, 110, 42]),
        ("neutral_bridge_side_patched", [(-2000, 2000), (-990, 708), (-120, 430)], [484, 116, 42]),
        ("neutral_bridge_side_slack", [(-2000, 2000), (-990, 708), (-120, 430)], [458, 106, 42]),
    ];
    let all = bridge::all(&bridge::config());
    assert_eq!(all.len(), want.len());
    for (m, (stem, ext, tri)) in all.iter().zip(want) {
        assert_eq!(m.stem, stem);
        assert_eq!(extent(m), ext, "{stem}: extent");
        assert_eq!(m.triangles(), tri, "{stem}: triangles");
    }
}
