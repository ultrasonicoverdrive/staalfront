//! WP11.19b: the wooden pontoon bridge kit (`src/v6/bridge/`, numbers in `assets/design/bridge_v6.ron`, rules in
//! `docs/rules/bridge_kit.md`). Geometry only (no painting): the numbers of the file as literals, the triangle budgets,
//! that sections of any look join at 4 m without a gap in beam, fascia, plates and rope height, that the float's plan is a
//! box with a blunt bow, that the end post closes the open end of a section and carries its rope, that nothing reaches
//! over 0.75 m, that nothing but the kerb and the end post lies over the walkable deck and nothing in the lane rises over
//! 0.05 m, and that the float's rope ends at the tie of the post it belongs to.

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

/// The geometry of the file: every name that is not a `paint.*` one, and every material's colour. The `paint.*` numbers
/// are not here: they move no vertex, and the byte pins of the painted files (`tests/pins/bridge_kit.rs`) hold them.
#[test]
fn the_numbers_of_the_ron_file_are_pinned() {
    let c = bridge::config();
    #[rustfmt::skip]
    let dims: &[(&str, i32)] = &[
        ("section_half", 2000),
        ("max_height", 750),
        ("kerb.top", 250),
        ("kerb.z_in", -120),
        ("kerb.z_out", 400),
        ("kerb.seam_z", 150),
        ("kerb.gap", 5),
        ("kerb.iron_t", 14),
        ("kerb.plate_len", 170),
        ("kerb.plate_z", 60),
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
        ("bolt.t", 16),
        ("strap.t", 20),
        ("strap.half_w", 45),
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
        ("rope.top", 640),
        ("rope.sag", 130),
        ("rope.sag_slack", 300),
        ("rope.sag_mooring", 170),
        ("rope.tie_y", 420),
        ("gap.row", 2),
        ("gap.x0", 300),
        ("gap.len", 1000),
        ("patch.row", 1),
        ("patch.x0", -1500),
        ("patch.x1", -650),
        ("patch.t", 16),
        ("float.top", -400),
        ("float.bottom", -1150),
        ("float.waterline", -600),
        ("float.shrink_x", 780),
        ("float.shrink_z", 900),
        ("float.centre_z", 1000),
        ("float.rim_w", 120),
        ("float.rim_h", 60),
        ("float.deck_gap", 6),
        ("float.batten_w", 70),
        ("float.batten_h", 45),
        ("float.iron_y", -640),
        ("float.iron_w", 130),
        ("float.iron_t", 12),
        ("float.cleat_x", -420),
        ("float.cleat_z", 1750),
        ("float.cleat_h", 190),
        ("cheek.sill_z", 300),
        ("cheek.sill_h", 45),
        ("cheek.lane_max", 50),
        ("cheek.apron_z", 1430),
        ("cheek.apron_h", 36),
        ("cheek.stone_max", 42),
        ("cheek.lump", 28),
        ("cheek.lump_y", 8),
        ("cheek.ragged", 240),
        ("cheek.sleeper_w", 95),
        ("end.half_x", 215),
        ("end.y_bot", -1000),
        ("end.z_in", -140),
        ("end.z_seam", 150),
        ("end.z_out", 450),
        ("end.top_in", 420),
        ("end.top", 720),
        ("end.cut", 35),
        ("end.bolt_x", 120),
        ("end.tail_y", 375),
        ("corner.post", 250),
        ("corner.block", 400),
    ];
    for &(k, v) in dims {
        assert_eq!(c.d(k), v, "dims.{k}");
    }
    #[rustfmt::skip]
    let tables: &[(&str, &[&[i32]])] = &[
        ("kerb.board", &[&[-700, 1010, 940], &[300, 930, 1000]]),
        ("fascia.row", &[&[200, 1000, -700], &[185, 940, 500], &[200, 1040, -300], &[190, 880, 900], &[200, 820, -500]]),
        ("beam.x", &[&[-1500], &[-500], &[500], &[1500]]),
        ("plate.bolts", &[&[110, 60], &[110, 190], &[-110, 60], &[-110, 190]]),
        ("float.outline", &[&[-900, 0], &[900, 0], &[900, 2000], &[520, 2500], &[-520, 2500], &[-900, 2000]]),
        ("float.strakes", &[&[-495, 1000], &[-600, 900], &[-800, 1000], &[-1150, 900]]),
        ("end.strap", &[&[290, 350], &[-210, -140]]),
        ("end.turns", &[&[-28, 13], &[0, 17], &[28, 13]]),
        ("float.deck_x", &[&[-800, -600, -390, -200, 0, 200, 400, 610, 800]]),
        ("float.batten_z", &[&[560], &[1480]]),
        ("cheek.sleepers", &[&[-1500, 580, 1150, 530, 13, 1], &[-900, 840, 1580, 900, 0, 15], &[-1450, 1170, 760, 1110, 14, 3]]),
        ("cheek.stones", &[&[-1780, 1230, 150, 40, 130, 0], &[1680, 1290, 190, 42, 150, 1], &[1240, 1480, 110, 32, 95, 0], &[-1720, 700, 95, 40, 85, 1], &[-560, 1500, 90, 28, 75, 1], &[1800, 560, 100, 42, 90, 0]]),
    ];
    for &(k, rows) in tables {
        assert_eq!(c.t(k), rows, "tables.{k}");
    }
    // No name of the geometry is missing above.
    let paint = |k: &&String| !k.starts_with("paint.");
    assert_eq!(c.dims.keys().filter(paint).count(), dims.len());
    assert_eq!(c.tables.keys().filter(paint).count(), tables.len());
    #[rustfmt::skip]
    let colours: [(&str, [u8; 3]); 15] = [
        ("wood", [120, 109, 86]),
        ("wood_old", [104, 95, 77]),
        ("wood_dark", [58, 52, 43]),
        ("wood_pale", [138, 126, 100]),
        ("wood_end", [112, 98, 76]),
        ("post", [92, 82, 65]),
        ("float_side", [66, 56, 43]),
        ("float_deck", [80, 70, 54]),
        ("sleeper", [86, 74, 57]),
        ("rope", [84, 74, 55]),
        ("iron", [60, 55, 48]),
        ("bolt", [80, 76, 70]),
        ("soil", [68, 54, 41]),
        ("stone", [112, 106, 94]),
        ("stone_dark", [84, 79, 70]),
    ];
    assert_eq!(c.materials.len(), colours.len());
    for ((name, srgb), want) in c.materials.iter().zip(colours) {
        assert_eq!((name.as_str(), *srgb), want);
    }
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
fn the_models_are_the_nine_stems_in_three_levels() {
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
            "neutral_bridge_side_end",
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
fn only_the_kerb_and_the_end_post_lie_over_the_walkable_deck() {
    for m in bridge::all(&bridge::config()) {
        let is_end = m.stem == "neutral_bridge_side_end";
        let is_side =
            m.stem.starts_with("neutral_bridge_side") && !m.stem.contains("corner") && !is_end;
        for lod in 0..3 {
            for t in tris(&m, lod) {
                if t.v.iter().all(|v| v[2] >= 0) {
                    continue;
                }
                assert!(
                    is_side || is_end,
                    "{} level {lod}: a face over the deck",
                    m.stem
                );
                if is_end {
                    // The post: 140 over the deck, its iron strap 14 more.
                    assert!(t.v.iter().all(|v| v[2] >= -154), "level {lod}: {:?}", t.v);
                    continue;
                }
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

/// Units stand at y = 0 and drive over the whole width between the kerbs, on the deck and off it at the bank. The cheek
/// repeats in every cell of that width, so all of it, sill, mud, sleepers and stones, stays within 0.05 m at every level.
/// The one exception is the end post, which stands up to 0.034 m inside the kerb line on each side.
/// (That no other part comes into the lane is `only_the_kerb_and_the_end_post_lie_over_the_walkable_deck`.)
#[test]
fn nothing_in_the_lane_at_the_bank_rises_over_005_m() {
    let m = model("neutral_bridge_ramp_cheek");
    for lod in 0..3 {
        for t in tris(&m, lod) {
            assert!(
                t.v.iter().all(|v| (0..=50).contains(&v[1])),
                "level {lod}: {} {:?}",
                mat_name(&m, &t),
                t.v
            );
        }
    }
    // It is still a sill with mud against it, not a flat sheet.
    let top = |mat: &str| verts_of(&m, mat).iter().map(|v| v[1]).max().unwrap();
    assert_eq!(top("wood"), 45);
    assert!(top("soil") >= 30, "mud {}", top("soil"));
}

/// Whether some triangle of `m` in the plane x = `x` that looks along the sign of `x` covers the point `(y, z)`.
fn covered(m: &Model, lod: usize, x: i32, y: i32, z: i32) -> bool {
    tris(m, lod).iter().any(|t| {
        if t.v.iter().any(|v| v[0] != x) || t.normal()[0] * i64::from(x) <= 0 {
            return false;
        }
        let side = |a: P, b: P| {
            i64::from(b[1] - a[1]) * i64::from(z - a[2])
                - i64::from(b[2] - a[2]) * i64::from(y - a[1])
        };
        let s = [0, 1, 2].map(|k| side(t.v[k], t.v[(k + 1) % 3]));
        s.iter().all(|v| *v >= 0) || s.iter().all(|v| *v <= 0)
    })
}

/// A section leaves the ends of its kerb and fascia open. The end post is closed on both x sides over that whole profile.
#[test]
fn the_end_post_covers_the_open_end_of_a_section_from_both_sides() {
    let end = model("neutral_bridge_side_end");
    for lod in 0..3 {
        for x in [-215, 215] {
            // The kerb beam: 0 to 250 high, z from -120 to 400; the iron over it reaches 280 and 430.
            for y in (0..=280).step_by(20) {
                for z in (-120..=430).step_by(25) {
                    assert!(
                        covered(&end, lod, x, y, z),
                        "level {lod} x {x}: kerb {y} {z}"
                    );
                }
            }
            // The fascia: 0 down to -990, z from 20 to 200; its iron reaches 240.
            for y in (-990..=0).step_by(45) {
                for z in (20..=240).step_by(20) {
                    assert!(
                        covered(&end, lod, x, y, z),
                        "level {lod} x {x}: fascia {y} {z}"
                    );
                }
            }
        }
        // Whatever a section of any look has in its end plane lies inside the post.
        for v in Variant::ALL {
            for (y, z, mat) in profile(&model(v.stem()), lod, 2000) {
                let inside = (-1000..=385).contains(&y) && (-140..=450).contains(&z)
                    || (385..=685).contains(&y) && (150..=450).contains(&z);
                assert!(inside, "{v:?} level {lod}: {mat} at {y} {z}");
            }
        }
        // The same toward both sides: nothing has to be mirrored. (The pin table holds the sizes.)
        let mut there = verts(&end, lod);
        let mut mirrored: Vec<P> = there.iter().map(|p| [-p[0], p[1], p[2]]).collect();
        there.sort_unstable();
        there.dedup();
        mirrored.sort_unstable();
        mirrored.dedup();
        assert_eq!(there, mirrored, "level {lod}");
    }
}

/// The rope of a section ends at x = +-2000, 510 high, z = 331: inside the turns of rope round the end post, which it
/// enters at their height.
#[test]
fn the_rope_of_a_section_ends_in_the_turns_round_the_end_post() {
    let c = bridge::config();
    assert_eq!(bridge::end_tie(&c), [0, 510, 331]);
    let end = model("neutral_bridge_side_end");
    let turns = verts_of(&end, "rope");
    let (lo, hi) = (
        turns
            .iter()
            .filter(|v| v[0].abs() > 200)
            .map(|v| v[1])
            .min()
            .unwrap(),
        turns.iter().map(|v| v[1]).max().unwrap(),
    );
    assert_eq!((lo, hi), (469, 551));
    // Where the last span meets the turns (their face is 228 to 232 mm from the section's end) it is 517 high.
    let y = bridge::rope_y(&c, 2000 - 228, 130);
    assert_eq!(y, 517);
    assert!(lo <= y - 13 && y + 13 <= hi);
    // The turns lie round the outer timber, the one the rope runs into.
    let z = |f: fn(i32, i32) -> i32| turns.iter().map(|v| v[2]).reduce(f).unwrap();
    assert!(z(i32::min) < 331 - 13 && z(i32::max) > 331 + 13);
    // And the section's own rope does end there.
    let side = model(Variant::Plain.stem());
    for (dy, dz) in [(13, 13), (-13, 13), (-13, -13), (13, -13)] {
        assert!(verts_of(&side, "rope").contains(&[2000, 510 + dy, 331 + dz]));
        assert!(verts_of(&side, "rope").contains(&[-2000, 510 + dy, 331 + dz]));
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
    let want: [Pinned; 9] = [
        ("neutral_bridge_float_end", [(-1013, 925), (-1150, 433), (0, 2532)], [250, 68, 18]),
        ("neutral_bridge_ramp_cheek", [(-2000, 2000), (0, 45), (0, 1743)], [398, 80, 20]),
        ("neutral_bridge_side", [(-2000, 2000), (-990, 708), (-120, 430)], [458, 106, 42]),
        ("neutral_bridge_side_corner_inner", [(-415, -247), (241, 705), (247, 415)], [32, 12, 8]),
        ("neutral_bridge_side_corner_outer", [(0, 400), (-990, 705), (0, 400)], [84, 38, 26]),
        ("neutral_bridge_side_end", [(-232, 232), (-1000, 720), (-154, 480)], [108, 38, 18]),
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
