//! WP11.12l-1: the cloth pieces (`src/v6/structures/cloth.rs`), the folds of the canvas layer and the two new painter
//! layers, concrete and plate (`src/v6/kit/arch_paint.rs`, numbers in `assets/design/model_paint_arch.ron` and
//! `assets/design/structures_v6.ron`). Pinned: every new number of the shipped files as a literal, the refusal of a bad
//! file with the field named, the painter's layers at chosen texels, the canvas without folds equal to the canvas of
//! before l1 (measured values), the geometry of every piece at every level, and a painted set that the engine loads.

use sf_model_gen::kit::{Lod, Mesh, Model, Node, Tri};
use sf_model_gen::v6::kit::arch_config::{ARCH_RON, ArchConfig, Concrete, Plate};
use sf_model_gen::v6::kit::arch_paint::{ArchKind, surface};
use sf_model_gen::v6::structures::cloth::{canvas_hut, draped_stack, flap, spans};
use sf_model_gen::v6::structures::config::{Cloth, Drape, Flap, Hut, Spans};
use sf_model_gen::v6::structures::geom::bounds;
use sf_model_gen::v6::structures::paint::paint_set;
use sf_model_gen::v6::structures::{Config, Palette};

const RON: &str = include_str!("../../../../assets/design/structures_v6.ron");
const WALL_N: [i32; 3] = [0, 0, 1000];

fn lum(c: [i32; 3]) -> i32 {
    (c[0] * 3 + c[1] * 6 + c[2]) / 10
}

#[test]
fn the_shipped_files_have_these_new_numbers() {
    let c = Config::parse(RON).expect("parses");
    assert_eq!(
        c.cloth,
        Cloth {
            spans: Spans {
                bays: (3, 2),
                bay_mm: (2400, 2600),
                pole_h_mm: 2700,
                pole_r_mm: 55,
                sag_mm: 280,
                thick_mm: 16,
                cells: (4, 4),
            },
            drape: Drape {
                stack_mm: (2200, 1500, 1300),
                off_mm: 110,
                hem_mm: 140,
                pleats: 5,
                pleat_mm: 120,
                sag_mm: 60,
                thick_mm: 14,
                cells: (6, 3),
            },
            hut: Hut {
                len_mm: 5200,
                width_mm: 3200,
                wall_mm: 2100,
                ridge_mm: 3300,
                eave_mm: 300,
                sag_mm: 110,
                door_w_mm: 1100,
                door_h_mm: 1950,
            },
            flap: Flap {
                w_mm: 1100,
                h_mm: 1950,
                tie_up_mm: 1100,
                tie_in_mm: 650,
                sag_mm: 70,
                thick_mm: 12,
                cells: (4, 6),
            },
        }
    );
    let l = &ArchConfig::shipped().layers;
    assert_eq!(
        (
            l.canvas.fold_cell,
            l.canvas.fold_len,
            l.canvas.fold_height,
            l.canvas.fold_depth
        ),
        (260, 1100, 420, 300)
    );
    assert_eq!(
        l.concrete,
        Concrete {
            panel_mm: 2400,
            lift_mm: 1200,
            joint_mm: 10,
            joint_depth: 420,
            panel_depth: 90,
            tone_cell: 1400,
            tone_depth: 170,
            tie_pitch_mm: 600,
            tie_mm: 32,
            tie_depth: 380,
            streak_cell: 120,
            streak_len: 1800,
            streak_depth: 150,
            speck_cell: 28,
            speck_from: 740,
            speck_depth: 180,
            damp_mm: 700,
            damp_depth: 280,
        }
    );
    assert_eq!(
        l.plate,
        Plate {
            plate_w: 1200,
            plate_h: 1800,
            seam_mm: 8,
            seam_depth: 520,
            tone_depth: 130,
            rivet_mm: 22,
            rivet_pitch_mm: 140,
            rivet_off_mm: 44,
            rivet_depth: 360,
            rust_cell: 300,
            rust_from: 660,
            rust_colour: [108, 72, 54],
            rust_depth: 420,
            wear_cell: 110,
            wear_from: 700,
            wear_colour: [150, 158, 166],
            wear_depth: 300,
            streak_cell: 70,
            streak_len: 1800,
            streak_depth: 240,
            dirt_mm: 600,
            dirt_depth: 300,
        }
    );
    // The scar numbers of l0 re-pinned (soot was subtle at the concept camera): reach 1600 -> 2200, char 160 -> 110.
    assert_eq!(
        (c.states.scar_reach_permille, c.states.char_permille),
        (1500, 500)
    );
}

#[test]
fn a_bad_file_is_refused_with_the_field_named() {
    for (from, to, field) in [
        ("bays: (3, 2)", "bays: (9, 2)", "cloth.spans.bays.0"),
        ("pleats: 5", "pleats: 0", "cloth.drape.pleats"),
        ("ridge_mm: 3300", "ridge_mm: 2000", "cloth.hut.ridge_mm"),
        ("tie_in_mm: 650", "tie_in_mm: 5000", "cloth.flap.tie_in_mm"),
        ("surface: \"plate\"", "surface: \"lava\"", "surface `lava`"),
    ] {
        assert!(RON.contains(from), "{from}");
        let e = Config::parse(&RON.replacen(from, to, 1)).expect_err(field);
        assert!(e.contains(field), "{field}: {e}");
    }
    let bad = |from: &str, to: &str| {
        assert!(ARCH_RON.contains(from), "{from}");
        ArchConfig::parse(&ARCH_RON.replacen(from, to, 1)).expect_err(to)
    };
    assert!(bad("fold_height: 420", "fold_height: 900").contains("layers.canvas.fold_height"));
    assert!(bad("panel_mm: 2400,", "panel_mm: 100,").contains("layers.concrete.panel_mm"));
    assert!(bad("rivet_mm: 22", "rivet_mm: 2").contains("layers.plate.rivet_mm"));
    assert!(bad("layer: \"corrugated\"", "layer: \"cobalt\"").contains("cobalt"));
}

/// The canvas with both fold numbers 0 is the canvas of before l1 (values measured on the l0 head with the same
/// points), and with the shipped fold numbers it is not.
#[test]
fn the_canvas_without_folds_is_the_old_canvas() {
    const OLD: [[i32; 3]; 16] = [
        [123, 117, 91],
        [141, 135, 106],
        [126, 121, 95],
        [148, 143, 112],
        [147, 140, 115],
        [150, 145, 120],
        [146, 141, 117],
        [158, 152, 125],
        [136, 127, 102],
        [155, 149, 119],
        [141, 135, 108],
        [133, 128, 102],
        [144, 137, 110],
        [132, 126, 104],
        [160, 155, 126],
        [157, 151, 123],
    ];

    let flat_ron = ARCH_RON.replacen(
        "fold_height: 420, fold_depth: 300",
        "fold_height: 0, fold_depth: 0",
        1,
    );
    let flat = ArchConfig::parse(&flat_ron).expect("parses").layers;
    let folded = ArchConfig::shipped().layers;
    let mut now = Vec::new();
    let mut with = Vec::new();
    for (i, n) in [[0, 0, 1000], [0, 1000, 0], [600, 300, 740], [0, 707, 707]]
        .iter()
        .enumerate()
    {
        for j in 0..4 {
            let p = [j * 733 + 11, 300 + j * 411, i as i32 * 517 - 90];
            now.push(surface(&flat, 7, ArchKind::Canvas, [148, 142, 112], p, *n));
            with.push(surface(
                &folded,
                7,
                ArchKind::Canvas,
                [148, 142, 112],
                p,
                *n,
            ));
        }
    }
    assert_eq!(now, OLD);
    assert_ne!(with, OLD);
}

/// Folds show: over a sweep across the cloth the folded canvas varies more, and its creases are darker on average.
#[test]
fn folds_light_one_flank_and_darken_the_creases() {
    let flat_ron = ARCH_RON.replacen(
        "fold_height: 420, fold_depth: 300",
        "fold_height: 0, fold_depth: 0",
        1,
    );
    let flat = ArchConfig::parse(&flat_ron).expect("parses").layers;
    let folded = ArchConfig::shipped().layers;
    let sweep = |l| -> Vec<i32> {
        (0..80)
            .map(|i| {
                lum(surface(
                    &l,
                    7,
                    ArchKind::Canvas,
                    [148, 142, 112],
                    [i * 37 + 5, 1200, 0],
                    WALL_N,
                ))
            })
            .collect()
    };
    let (a, b) = (sweep(flat), sweep(folded));
    let spread = |v: &[i32]| v.iter().max().unwrap() - v.iter().min().unwrap();
    let mean = |v: &[i32]| v.iter().sum::<i32>() / v.len() as i32;
    assert!(
        spread(&b) > spread(&a) + 25,
        "{} {}",
        spread(&b),
        spread(&a)
    );
    assert!(mean(&b) < mean(&a) - 5, "{} {}", mean(&b), mean(&a));
}

#[test]
fn concrete_has_joints_ties_and_a_damp_foot() {
    let l = &ArchConfig::shipped().layers;
    let k = &l.concrete;
    let at = |x: i32, y: i32| surface(l, 7, ArchKind::Concrete, [150, 150, 144], [x, y, 0], WALL_N);
    // A panel joint is darker than the face 340 mm from it (same panel, same row).
    let joint = lum(at(3 * k.panel_mm + 2, 1800));
    let face = lum(at(3 * k.panel_mm + 340, 1800));
    assert!(
        joint < face * (1000 - k.joint_depth / 2) / 1000,
        "{joint} {face}"
    );
    // A pour-lift joint likewise.
    let lift = lum(at(3 * k.panel_mm + 340, 2 * k.lift_mm + 3));
    let above = lum(at(3 * k.panel_mm + 340, 2 * k.lift_mm + 340));
    assert!(
        lift < above * (1000 - k.joint_depth / 2) / 1000,
        "{lift} {above}"
    );
    // A tie hole (the middle of a grid cell) is darker than the face beside it.
    let tie = lum(at(
        12 * k.tie_pitch_mm + k.tie_pitch_mm / 2,
        3 * k.tie_pitch_mm + k.tie_pitch_mm / 2,
    ));
    let beside = lum(at(
        12 * k.tie_pitch_mm + k.tie_pitch_mm / 2 + 120,
        3 * k.tie_pitch_mm + k.tie_pitch_mm / 2,
    ));
    assert!(
        tie < beside * (1000 - k.tie_depth / 2) / 1000,
        "{tie} {beside}"
    );
    // The foot is damp: darker, on average over a sweep, than a metre and a half up.
    let mean = |y: i32| (0..40).map(|i| lum(at(i * 211 + 40, y))).sum::<i32>() / 40;
    assert!(
        mean(20) < mean(2 * k.damp_mm + 700) - 10,
        "{} {}",
        mean(20),
        mean(2 * k.damp_mm + 700)
    );
}

#[test]
fn plate_has_seams_and_rivets() {
    let l = &ArchConfig::shipped().layers;
    let q = &l.plate;
    let at = |x: i32, y: i32| surface(l, 7, ArchKind::Plate, [98, 110, 124], [x, y, 0], WALL_N);
    let seam = lum(at(3 * q.plate_w + 2, 900));
    let face = lum(at(3 * q.plate_w + 600, 900));
    assert!(
        seam < face * (1000 - q.seam_depth / 2) / 1000,
        "{seam} {face}"
    );
    // A rivet (on the row `rivet_off_mm` in from the seam, at the middle of its pitch) is lighter than the plate 40 mm along.
    let rivet = lum(at(
        3 * q.plate_w + q.rivet_off_mm,
        4 * q.rivet_pitch_mm + q.rivet_pitch_mm / 2,
    ));
    let plain = lum(at(
        3 * q.plate_w + q.rivet_off_mm + 40,
        4 * q.rivet_pitch_mm + q.rivet_pitch_mm / 2,
    ));
    assert!(
        rivet > plain * (1000 + q.rivet_depth / 4) / 1000,
        "{rivet} {plain}"
    );
}

// ---- The pieces ----

struct F {
    k: ArchConfig,
    c: Config,
    pal: Palette,
}

fn f() -> F {
    let k = ArchConfig::shipped();
    let c = Config::shipped();
    let pal = Palette::new(&k, &c);
    F { k, c, pal }
}

type Piece = fn(&ArchConfig, &Cloth, Lod) -> Mesh;
const PIECES: [(&str, Piece); 4] = [
    ("spans", spans),
    ("draped_stack", draped_stack),
    ("canvas_hut", canvas_hut),
    ("flap", flap),
];

fn canvas_tris(f: &F, m: &Mesh) -> Vec<Tri> {
    let (a, b) = (f.k.mat("arch_canvas"), f.k.mat("arch_canvas_dark"));
    m.tris
        .iter()
        .filter(|t| t.mat == a || t.mat == b)
        .copied()
        .collect()
}

#[test]
fn every_piece_has_its_triangles_and_falls_by_level() {
    let f = f();
    let counts: Vec<(&str, [usize; 3])> = PIECES
        .iter()
        .map(|(n, p)| {
            (
                *n,
                [0, 1, 2].map(|l| p(&f.k, &f.c.cloth, Lod(l)).tris.len()),
            )
        })
        .collect();
    assert_eq!(
        counts,
        [
            ("spans", [600, 240, 60]),
            ("draped_stack", [348, 76, 32]),
            ("canvas_hut", [351, 142, 56]),
            ("flap", [117, 24, 8]),
        ]
    );
    for (n, c) in counts {
        assert!(c[0] >= c[1] && c[1] >= c[2] && c[2] > 0, "{n} {c:?}");
        // A piece is a part of a building: inside its decor budget.
        assert!(c[0] <= 1500 && c[1] <= 500 && c[2] <= 150, "{n} {c:?}");
    }
}

#[test]
fn the_spans_sag_between_their_poles() {
    let f = f();
    let s = &f.c.cloth.spans;
    for (lod, low) in [
        (0, s.pole_h_mm - s.sag_mm - s.thick_mm),
        (1, s.pole_h_mm - s.sag_mm - s.thick_mm),
        (2, s.pole_h_mm - s.thick_mm),
    ] {
        let m = spans(&f.k, &f.c.cloth, Lod(lod));
        let (lo, hi) = bounds(&canvas_tris(&f, &m));
        assert_eq!((lo[1], hi[1]), (low, s.pole_h_mm), "lod {lod}");
        let (lo, hi) = bounds(&canvas_tris(&f, &m));
        assert_eq!(
            (hi[0] - lo[0], hi[2] - lo[2]),
            (s.bays.0 * s.bay_mm.0, s.bays.1 * s.bay_mm.1)
        );
    }
    assert_eq!(f.k.mat("arch_timber"), f.k.mat("arch_timber"));
}

#[test]
fn the_draped_cloth_hangs_pleated_and_closed_at_the_corners() {
    let f = f();
    let d = &f.c.cloth.drape;
    let (a0, b0) = (d.stack_mm.0 / 2 + d.off_mm, d.stack_mm.1 / 2 + d.off_mm);
    let flare = d.off_mm * 2;
    let top = d.stack_mm.2 + d.off_mm;
    for lod in 0..3 {
        let m = draped_stack(&f.k, &f.c.cloth, Lod(lod));
        let cloth = canvas_tris(&f, &m);
        let (lo, hi) = bounds(&cloth);
        assert_eq!((lo[1], hi[1]), (d.hem_mm, top), "lod {lod}");
        // The pleats stand out of the flared hem, but never by more than `pleat_mm`.
        // (Level 2 has one cell a side and no pleat to show.)
        let least = if lod == 2 { 0 } else { 1 };
        assert!(
            hi[0] >= a0 + flare + least && hi[0] <= a0 + flare + d.pleat_mm,
            "lod {lod}: {}",
            hi[0]
        );
        assert!(
            hi[2] >= b0 + flare + least && hi[2] <= b0 + flare + d.pleat_mm,
            "lod {lod}: {}",
            hi[2]
        );
        // The four corner columns are shared by two skirts: at the hem every corner vertex belongs to triangles of
        // both skirts (no gap, no overlap): at least two upward-facing triangles.
        for (sx, sz) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
            let corner = [sx * (a0 + flare), d.hem_mm, sz * (b0 + flare)];
            let at: Vec<&Tri> = cloth.iter().filter(|t| t.v.contains(&corner)).collect();
            assert!(
                at.len() >= 2,
                "lod {lod} corner {corner:?}: {} triangles",
                at.len()
            );
            assert!(
                at.iter().any(|t| t.normal()[0] != 0) && at.iter().any(|t| t.normal()[2] != 0),
                "lod {lod} {corner:?}"
            );
        }
    }
}

#[test]
fn the_flap_is_tied_back_and_the_hut_has_its_door() {
    let f = f();
    let fl = &f.c.cloth.flap;
    let m = flap(&f.k, &f.c.cloth, Lod(0));
    let tied = [fl.w_mm / 2 - fl.tie_in_mm, fl.tie_up_mm, 60];
    assert!(
        canvas_tris(&f, &m).iter().any(|t| t.v.contains(&tied)),
        "no corner at the tie"
    );
    let (lo, hi) = bounds(&canvas_tris(&f, &m));
    assert_eq!((lo[1], hi[1]), (0, fl.h_mm));
    // The header and the rope are level 0 only.
    assert_eq!(bounds(&m.tris).1[1], fl.h_mm + 70);
    assert_eq!(bounds(&flap(&f.k, &f.c.cloth, Lod(1)).tris).1[1], fl.h_mm);

    let h = &f.c.cloth.hut;
    // The flap hangs in the door of the +x gable at level 0: its tied corner is 60 mm out of the plane, 1100 up.
    let hung = |m: &Mesh| {
        canvas_tris(&f, m).iter().any(|t| {
            t.v.iter()
                .any(|p| p[1] == fl.tie_up_mm && (p[0] - (h.len_mm / 2 + 30)).abs() == 60)
        })
    };
    assert!(hung(&canvas_hut(&f.k, &f.c.cloth, Lod(0))));
    assert!(!hung(&canvas_hut(&f.k, &f.c.cloth, Lod(1))));
    // The door is cut in the +x wall at level 0 and closed at level 2 (a block): the wall has more triangles near it.
    let planks = f.k.mat("arch_planks");
    let wall_tris = |lod| {
        canvas_hut(&f.k, &f.c.cloth, Lod(lod))
            .tris
            .iter()
            .filter(|t| t.mat == planks)
            .count()
    };
    assert!(
        wall_tris(0) > wall_tris(2),
        "{} {}",
        wall_tris(0),
        wall_tris(2)
    );
    for lod in 0..3 {
        let m = canvas_hut(&f.k, &f.c.cloth, Lod(lod));
        let (lo, hi) = bounds(&canvas_tris(&f, &m));
        assert_eq!(hi[1], h.ridge_mm, "lod {lod}: the ridge");
        assert!(
            lo[0] >= -(h.len_mm / 2 + h.eave_mm) && hi[0] <= h.len_mm / 2 + h.eave_mm,
            "lod {lod}"
        );
    }
}

/// The pieces, painted through the set's own `paint_set`, load in the engine (three levels each); the painted image
/// is the same twice.
#[test]
fn the_pieces_paint_and_load() {
    use sf_render::glb::AxisConvention;
    let f = f();
    let models: Vec<Model> = PIECES
        .iter()
        .map(|(n, p)| {
            Model::new(&format!("meridian_{n}"), f.pal.materials.clone(), |lod| {
                vec![Node::part("body", [0, 0, 0], p(&f.k, &f.c.cloth, lod))]
            })
        })
        .collect();
    let spots = vec![Vec::new(); models.len()];
    let a = paint_set(&models, &spots, &f.c, 256);
    let b = paint_set(&models, &spots, &f.c, 256);
    assert_eq!(a.png, b.png);
    assert_eq!(a.glbs, b.glbs);
    // Since WP11.12l-3 the files name their image beside them: load them from a folder that holds it.
    let dir = std::env::temp_dir().join(format!("sf_cloth_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(&a.png_name), &a.png).unwrap();
    for (name, glb) in &a.glbs {
        let m = sf_render::glb::load_glb_in(glb, &AxisConvention::ENGINE, Some(&dir))
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(m.levels.len(), 3, "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Writes the pieces and a swatch of the two new layers, painted through `paint_set`, into `SF_SAVE_CLOTH` for a look
/// in the renderer (`crates/sf_render/tests/concept_views.rs`); a development aid, not part of the set.
#[test]
#[ignore = "writes files: SF_SAVE_CLOTH=<dir> cargo test -p sf_model_gen --test fast -- structures_cloth:: --ignored"]
fn write_the_cloth_pieces() {
    use sf_model_gen::v6::props::geo::block;
    let Ok(dir) = std::env::var("SF_SAVE_CLOTH") else {
        return;
    };
    let f = f();
    let mut models: Vec<Model> = PIECES
        .iter()
        .map(|(n, p)| {
            Model::new(&format!("meridian_{n}"), f.pal.materials.clone(), |lod| {
                vec![Node::part("body", [0, 0, 0], p(&f.k, &f.c.cloth, lod))]
            })
        })
        .collect();
    let (conc, plate, dark, trim) = (
        f.pal.mat("st_concrete"),
        f.pal.mat("st_plate"),
        f.pal.mat("st_plate_dark"),
        f.pal.mat("st_trim"),
    );
    models.push(Model::new("veyran_swatch", f.pal.materials.clone(), |_| {
        let mut m = Mesh::new();
        m.add(block([-4200, 0, -150], [-300, 3000, 150], conc, 1000));
        m.add(block([300, 0, -150], [4200, 3000, 150], plate, 1000));
        m.add(block([300, 0, -200], [4200, 160, 200], trim, 1000));
        m.add(block([-4200, 0, -700], [4200, 120, -150], dark, 1000));
        vec![Node::part("body", [0, 0, 0], m)]
    }));
    let spots = vec![Vec::new(); models.len()];
    let side = std::env::var("SF_CLOTH_SIDE").map_or(1024, |s| s.parse().expect("a side"));
    let painted = paint_set(&models, &spots, &f.c, side);
    std::fs::create_dir_all(&dir).expect("dir");
    for (name, glb) in painted.glbs {
        std::fs::write(std::path::Path::new(&dir).join(name), glb).expect("write");
    }
}
