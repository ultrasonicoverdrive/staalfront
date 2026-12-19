//! WP11.12i: the architecture and prop kit of art set v6 (`src/v6/kit/{architecture,props,arch_config,arch_paint,
//! arch_demo}.rs`, numbers in `assets/design/model_paint_arch.ron`, rules in `docs/rules/arch_kit.md`). Pinned: every
//! number of the file (literals), the refusal of a bad file with the field named, the triangles of every piece per level
//! against the budgets, the facts a piece's shape has to keep (holes in a roof, openings in a wall, a net that sags), the
//! painter layers through the same function the painter uses, and that the demo models paint to the same bytes twice.

use std::collections::BTreeMap;

use sf_model_gen::kit::{Lod, Mesh};
use sf_model_gen::v6::kit::arch_config::{
    ArchConfig, BUILDING_BUDGET, Brick, Canvas, Corrugated, DECOR_BUDGET, Hessian, Layers, Planks,
    Plaster, RoofTile,
};
use sf_model_gen::v6::kit::arch_demo::{self, demo_models, piece, piece_names, table, test_house};
use sf_model_gen::v6::kit::arch_paint::{ArchKind, frame, surface};
use sf_model_gen::v6::kit::architecture::{
    Covering, Hole, Opening, OpeningKind, RoofSpec, WallSpec, wall, window,
};
use sf_model_gen::v6::kit::props::{camo_net, sagging_sheet, sandbag_run, wire_posts};
use sf_model_gen::v6::props::paint::{self, PaintCfg};

const RON: &str = include_str!("../../../../assets/design/model_paint_arch.ron");

fn k() -> ArchConfig {
    ArchConfig::shipped()
}

/// Triangles per level of every piece with its reference size, in the order of the file's `pieces`, measured by
/// `table`. A piece that grows or shrinks fails here first.
const TABLE: [(&str, [usize; 3]); 21] = [
    ("roof_tile", [374, 62, 36]),
    ("roof_corrugated", [438, 102, 36]),
    ("chimney", [84, 48, 12]),
    ("dormer", [181, 121, 60]),
    ("window", [156, 48, 12]),
    ("door", [84, 36, 12]),
    ("wall", [960, 420, 12]),
    ("barn_doors", [156, 72, 36]),
    ("timber_frame", [156, 96, 12]),
    ("sandbag_run", [336, 36, 24]),
    ("camo_net", [264, 96, 64]),
    ("tent", [95, 10, 8]),
    ("tarp", [188, 80, 64]),
    ("wire_posts", [396, 102, 75]),
    ("crate_pile", [240, 48, 36]),
    ("pallet_stack", [396, 72, 36]),
    ("barrel_pile", [780, 140, 60]),
    ("floodlight_pole", [120, 48, 24]),
    ("lattice_mast", [525, 300, 48]),
    ("telegraph_pole", [186, 36, 36]),
    ("test_house", [5394, 1790, 364]),
];

#[test]
fn every_piece_has_this_many_triangles_per_level_and_fits_its_budget() {
    let k = k();
    let got = table(&k);
    assert_eq!(got.len(), TABLE.len());
    for ((name, tris), (want_name, want)) in got.iter().zip(TABLE) {
        assert_eq!(*name, want_name);
        assert_eq!(*tris, want, "{name}");
        let row = k
            .piece(name)
            .unwrap_or_else(|| panic!("{name}: no row in the file"));
        let cap = if row.class == "building" {
            BUILDING_BUDGET
        } else {
            DECOR_BUDGET
        };
        for l in 0..3 {
            assert!(
                tris[l] <= row.tris[l],
                "{name} level {l}: {} over its cap {}",
                tris[l],
                row.tris[l]
            );
            assert!(
                tris[l] <= cap[l],
                "{name} level {l} over the {} budget",
                row.class
            );
        }
        // Every level is thinner than the one before.
        assert!(tris[1] < tris[0] && tris[2] <= tris[1], "{name}: {tris:?}");
    }
    // The file's table lists exactly the pieces (and the house), in the same order.
    let names: Vec<&str> = k.pieces.iter().map(|p| p.name.as_str()).collect();
    let mut want = piece_names(&k);
    want.push("test_house");
    assert_eq!(names, want);
}

#[test]
fn the_budgets_are_the_checkers() {
    assert_eq!(DECOR_BUDGET, [1500, 500, 150]);
    assert_eq!(BUILDING_BUDGET, [8000, 2400, 500]);
}

#[test]
fn every_dimension_of_the_file_is_used_by_a_piece() {
    let k = k();
    for name in piece_names(&k) {
        for l in Lod::ALL {
            let _ = piece(&k, name, l);
        }
    }
    let _ = test_house(&k, Lod(0));
    // The demo's texture side is read by the demo only.
    let _ = k.d("demo.side");
    assert_eq!(k.unused(), Vec::<String>::new());
}

fn bbox(m: &Mesh) -> ([i32; 3], [i32; 3]) {
    let mut lo = [i32::MAX; 3];
    let mut hi = [i32::MIN; 3];
    for t in &m.tris {
        for v in t.v {
            for a in 0..3 {
                lo[a] = lo[a].min(v[a]);
                hi[a] = hi[a].max(v[a]);
            }
        }
    }
    (lo, hi)
}

#[test]
fn the_pieces_stand_on_the_ground_or_on_their_plate() {
    let k = k();
    // Poles, masts, props and the dormer stand on y = 0 (a lathe's rim may sit a hair under); a roof's lowest point is its
    // eave, below the wall plate by `eave * pitch`.
    for name in [
        "chimney",
        "sandbag_run",
        "camo_net",
        "tent",
        "tarp",
        "wire_posts",
        "crate_pile",
        "pallet_stack",
        "barrel_pile",
        "floodlight_pole",
        "lattice_mast",
        "telegraph_pole",
        "wall",
        "barn_doors",
    ] {
        for l in Lod::ALL {
            let (lo, _) = bbox(&piece(&k, name, l));
            assert!(
                lo[1] >= -150 && lo[1] <= 60,
                "{name} level {}: lowest point {}",
                l.0,
                lo[1]
            );
        }
    }
    let (lo, hi) = bbox(&piece(&k, "roof_tile", Lod(0)));
    let spec = RoofSpec::reference(&k, Covering::Tile);
    assert!(lo[1] < spec.eave_y() && lo[1] >= spec.eave_y() - 2 * k.d("roof.thick"));
    assert!(hi[1] >= spec.ridge() && hi[1] <= spec.ridge() + k.d("roof.ridge_h"));
}

fn centroid(t: &sf_model_gen::kit::Tri) -> [i32; 3] {
    [0, 1, 2].map(|a| (t.v[0][a] + t.v[1][a] + t.v[2][a]) / 3)
}

#[test]
fn a_hole_takes_the_tiles_out_of_a_roof_and_shows_the_rafters() {
    let k = k();
    let tile = k.mat("arch_roof_tile");
    let mut s = RoofSpec::reference(&k, Covering::Tile);
    let whole = pitched(&k, &s);
    s.holes = vec![Hole {
        side: 1,
        x0: 200,
        x1: 1600,
        r0: 2,
        r1: 4,
    }];
    let holed = pitched(&k, &s);
    let in_hole = |m: &Mesh| {
        m.tris
            .iter()
            .filter(|t| t.mat == tile)
            .filter(|t| {
                let c = centroid(t);
                let (xmin, xmax) = (
                    t.v.iter().map(|v| v[0]).min().unwrap(),
                    t.v.iter().map(|v| v[0]).max().unwrap(),
                );
                // A tile slab that spans the hole (the whole roof) is in it; the cut ones end at its edges.
                if !(xmin <= 250 && xmax >= 1550) {
                    return false;
                }
                // Rows 2 and 3 of 9 on the +z slope: from t = 2/9 to 4/9 of the run.
                let (z0, _) = s.at(2000 / 9 + 20);
                let (z1, _) = s.at(4000 / 9 - 20);
                c[2] >= z0 && c[2] <= z1
            })
            .count()
    };
    assert!(in_hole(&whole) >= 2, "the whole roof has tiles there");
    assert_eq!(in_hole(&holed), 0, "the hole has none");
    let dark = k.mat("arch_dark");
    let beam = k.mat("arch_timber");
    assert_eq!(
        whole
            .tris
            .iter()
            .filter(|t| t.mat == dark || t.mat == beam)
            .count(),
        0
    );
    assert!(
        holed.tris.iter().any(|t| t.mat == dark),
        "an underlay shows"
    );
    assert!(holed.tris.iter().any(|t| t.mat == beam), "a rafter shows");
    // A corrugated roof loses whole sheets.
    let mut c = RoofSpec::reference(&k, Covering::Corrugated);
    let sheet_tris = |m: &Mesh| {
        m.tris
            .iter()
            .filter(|t| t.mat == k.mat("arch_corrugated"))
            .count()
    };
    let sheets = sheet_tris(&pitched(&k, &c));
    c.holes = vec![Hole {
        side: 1,
        x0: 200,
        x1: 1600,
        r0: 0,
        r1: 2,
    }];
    assert!(
        sheet_tris(&pitched(&k, &c)) < sheets,
        "a hole takes a sheet out"
    );
    // The far levels have no holes: they are the same with and without.
    let a = sf_model_gen::kit::at_level(Lod(1), || {
        sf_model_gen::v6::kit::architecture::pitched_roof(&k, Lod(1), &s)
    });
    s.holes.clear();
    let b = sf_model_gen::kit::at_level(Lod(1), || {
        sf_model_gen::v6::kit::architecture::pitched_roof(&k, Lod(1), &s)
    });
    assert_eq!(a, b);
}

fn pitched(k: &ArchConfig, s: &RoofSpec) -> Mesh {
    sf_model_gen::kit::at_level(Lod(0), || {
        sf_model_gen::v6::kit::architecture::pitched_roof(k, Lod(0), s)
    })
}

#[test]
fn a_wall_is_open_where_its_window_is_and_shutters_add_leaves() {
    let k = k();
    let spec = |shutters: bool| WallSpec {
        len: 4000,
        h: 3000,
        thick: 400,
        finish: "arch_plaster",
        openings: vec![Opening {
            kind: OpeningKind::Window,
            x: 0,
            w: 900,
            y: 1000,
            h: 1400,
            shutters,
        }],
    };
    let plain = wall(&k, Lod(0), &spec(false));
    let shut = wall(&k, Lod(0), &spec(true));
    assert!(
        shut.len() > plain.len() + 20,
        "two leaves and four battens: {} vs {}",
        shut.len(),
        plain.len()
    );
    // No plaster triangle has its centre inside the opening on the front plane.
    let plaster = k.mat("arch_plaster");
    for t in plain.tris.iter().filter(|t| t.mat == plaster) {
        let c = centroid(t);
        let inside = c[0].abs() < 450 && c[1] > 1000 && c[1] < 2400 && c[2].abs() < 199;
        assert!(!inside, "wall material inside the opening: {c:?}");
    }
    // The glass sits behind the wall's front plane (z = 200 here), inside the opening.
    let glass = k.mat("arch_glass");
    assert!(
        plain
            .tris
            .iter()
            .filter(|t| t.mat == glass)
            .all(|t| centroid(t)[2] < 200)
    );
}

#[test]
#[should_panic(expected = "overlaps or leaves the wall")]
fn two_openings_that_overlap_are_refused() {
    let k = k();
    let o = |x| Opening {
        kind: OpeningKind::Window,
        x,
        w: 900,
        y: 900,
        h: 1200,
        shutters: false,
    };
    let _ = wall(
        &k,
        Lod(0),
        &WallSpec {
            len: 4000,
            h: 3000,
            thick: 400,
            finish: "arch_plaster",
            openings: vec![o(0), o(500)],
        },
    );
}

#[test]
fn a_window_has_a_frame_at_level_0_and_only_its_glass_at_level_2() {
    let k = k();
    let n =
        |l: u8| sf_model_gen::kit::at_level(Lod(l), || window(&k, Lod(l), 900, 1400, false)).len();
    assert!(n(0) > n(1) && n(1) > n(2));
    assert_eq!(n(2), 12);
}

#[test]
fn bags_at_level_0_and_a_lumpy_strip_at_the_far_levels() {
    let k = k();
    let n = |l: u8| sf_model_gen::kit::at_level(Lod(l), || sandbag_run(&k, Lod(l), 3200, 3)).len();
    // Level 0: a lump per bag (5 bags a course, 3 courses, the shifted ones one fewer); levels 1 and 2: one lump a course.
    assert!(n(0) > 300, "{}", n(0));
    assert!(n(1) <= 3 * 24 && n(2) <= 3 * 12, "{} {}", n(1), n(2));
    let (lo, hi) = bbox(&sandbag_run(&k, Lod(0), 3200, 3));
    assert!(
        lo[0] >= -1700 && hi[0] <= 1700,
        "inside the run: {lo:?} {hi:?}"
    );
}

#[test]
fn the_camo_net_is_opaque_and_sags_in_the_middle() {
    let k = k();
    let (w, d, h) = (6000, 5000, 2600);
    let m = camo_net(&k, Lod(0), w, d, h);
    let net = [k.mat("arch_hessian"), k.mat("arch_hessian_dark")];
    let sag = k.d("net.sag");
    let top: Vec<_> = m.tris.iter().filter(|t| t.mat == net[0]).collect();
    // The corners are at the poles' height, the middle vertex `sag` lower.
    let has = |p: [i32; 3]| top.iter().any(|t| t.v.contains(&p));
    assert!(has([-w / 2, h, -d / 2]) && has([w / 2, h, d / 2]));
    assert!(has([0, h - sag, 0]), "the middle sags by {sag}");
    // The lowest point of the sheet is the sag (or a scalloped hem), never the ground.
    let low = top
        .iter()
        .flat_map(|t| t.v.iter().map(|v| v[1]))
        .min()
        .unwrap();
    assert!(low >= h - sag - k.d("net.scallop") && low < h - sag + 1);
    // Both faces are cloth: a top and an underside, and nothing in an alpha material (the net is opaque).
    assert!(m.tris.iter().any(|t| t.mat == net[1]));
    assert!(m.tris.iter().all(|t| {
        let name = &k.materials[usize::from(t.mat.0)].name;
        ["arch_hessian", "arch_hessian_dark", "arch_timber"].contains(&name.as_str())
    }));
}

#[test]
fn a_sheet_with_no_sag_is_flat() {
    let k = k();
    let m = sagging_sheet(
        [
            [-1000, 500, -1000],
            [1000, 500, -1000],
            [1000, 500, 1000],
            [-1000, 500, 1000],
        ],
        (4, 4),
        (0, 0),
        10,
        (k.mat("arch_canvas"), k.mat("arch_canvas_dark")),
    );
    assert!(
        m.tris
            .iter()
            .filter(|t| t.mat == k.mat("arch_canvas"))
            .all(|t| t.v.iter().all(|v| v[1] == 500))
    );
    assert_eq!(m.len(), 4 * 4 * 2 * 2);
}

#[test]
fn barbed_wire_sags_between_its_posts() {
    let k = k();
    let m = wire_posts(&k, Lod(0), 4, 2400, 1100);
    let wire = k.mat("arch_wire");
    let ys: Vec<i32> = m
        .tris
        .iter()
        .filter(|t| t.mat == wire)
        .flat_map(|t| t.v.iter().map(|v| v[1]))
        .collect();
    let (lo, hi) = (*ys.iter().min().unwrap(), *ys.iter().max().unwrap());
    // Three strands; the lowest strand dips `wire.sag` below where it is fixed.
    assert!(hi < 1100 && hi > 500, "{hi}");
    assert!(lo > 100 && lo < hi - k.d("wire.sag") / 2, "{lo}");
    let at_post = |x: i32| {
        m.tris
            .iter()
            .filter(|t| t.mat == wire)
            .any(|t| t.v.iter().any(|v| (v[0] - x).abs() < 20))
    };
    assert!(at_post(-3600) && at_post(-1200) && at_post(1200) && at_post(3600));
}

// ---- The file -------------------------------------------------------------------------------------------------------

#[test]
fn the_shipped_file_holds_these_materials() {
    let k = k();
    let got: Vec<(&str, [u8; 3], &str)> = k
        .materials
        .iter()
        .map(|m| (m.name.as_str(), m.srgb, m.layer.as_str()))
        .collect();
    let want: Vec<(&str, [u8; 3], &str)> = vec![
        ("arch_brick", [142, 92, 74], "brick"),
        ("arch_plaster", [190, 176, 148], "plaster"),
        ("arch_plaster_dark", [150, 136, 112], "plaster"),
        ("arch_planks", [126, 100, 70], "planks"),
        ("arch_planks_old", [100, 84, 66], "planks"),
        ("arch_timber", [78, 62, 48], "planks"),
        ("arch_roof_tile", [150, 84, 62], "roof_tile"),
        ("arch_roof_tile_dark", [104, 66, 54], "roof_tile"),
        ("arch_corrugated", [118, 110, 98], "corrugated"),
        ("arch_steel", [88, 90, 94], "plain"),
        ("arch_dark", [34, 30, 28], "plain"),
        ("arch_glass", [52, 60, 68], "plain"),
        ("arch_stone", [132, 124, 110], "plain"),
        ("arch_sandbag_dark", [122, 108, 80], "sacking"),
        ("arch_sandbag", [154, 138, 102], "sacking"),
        ("arch_sandbag_light", [178, 162, 124], "sacking"),
        ("arch_hessian", [98, 100, 66], "hessian"),
        ("arch_hessian_dark", [62, 64, 44], "hessian"),
        ("arch_canvas", [148, 142, 112], "canvas"),
        ("arch_canvas_dark", [100, 96, 76], "canvas"),
        ("arch_rope", [110, 92, 66], "plain"),
        ("arch_wire", [60, 60, 62], "plain"),
        ("arch_drum", [84, 92, 72], "corrugated"),
        ("arch_drum_rib", [66, 72, 58], "plain"),
        ("arch_lamp", [214, 208, 170], "plain"),
        ("arch_insulator", [96, 112, 104], "plain"),
    ];
    assert_eq!(got, want);
}

#[test]
fn the_shipped_file_holds_these_layer_numbers() {
    let l = &k().layers;
    assert_eq!(
        l.brick,
        Brick {
            course_mm: 75,
            brick_mm: 225,
            mortar_mm: 9,
            mortar: [164, 154, 138],
            mortar_depth: 720,
            bevel_mm: 6,
            bevel_depth: 260,
            tone_depth: 170,
            burnt_share: 140,
            burnt_depth: 260,
            stain_cell: 900,
            stain_depth: 200,
            dirt_mm: 700,
            dirt_depth: 280,
        }
    );
    assert_eq!(
        l.plaster,
        Plaster {
            stain_cell: 1100,
            stain_depth: 170,
            crack_cell: 420,
            crack_width: 14,
            crack_depth: 520,
            patch_cell: 800,
            patch_from: 640,
            patch_colour: [150, 96, 78],
            patch_course_mm: 75,
            patch_brick_mm: 225,
            patch_edge_depth: 420,
            damp_mm: 900,
            damp_depth: 260,
            streak_cell: 90,
            streak_len: 1800,
            streak_depth: 200,
        }
    );
    assert_eq!(
        l.planks,
        Planks {
            board_mm: 180,
            gap_mm: 6,
            gap_depth: 640,
            tone_depth: 150,
            grain_long: 900,
            grain_short: 14,
            grain_width: 40,
            grain_depth: 240,
            knot_cell: 320,
            knot_from: 820,
            knot_depth: 420,
            grey: [150, 142, 128],
            grey_cell: 900,
            grey_depth: 520,
        }
    );
    assert_eq!(
        l.roof_tile,
        RoofTile {
            row_mm: 190,
            col_mm: 190,
            lap_mm: 34,
            lap_depth: 520,
            joint_mm: 6,
            joint_depth: 420,
            tone_depth: 190,
            moss_cell: 700,
            moss_from: 740,
            moss_colour: [92, 102, 60],
            moss_depth: 480,
            stain_cell: 1200,
            stain_depth: 200,
        }
    );
    assert_eq!(
        l.corrugated,
        Corrugated {
            rib_mm: 76,
            rib_depth: 300,
            sheet_mm: 760,
            overlap_mm: 90,
            overlap_depth: 420,
            rust_cell: 360,
            rust_from: 560,
            rust_colour: [132, 78, 48],
            rust_depth: 760,
            streak_cell: 50,
            streak_len: 1400,
            streak_depth: 300,
            bolt_mm: 14,
            bolt_pitch_mm: 520,
            bolt_depth: 340,
        }
    );
    assert_eq!(
        l.canvas,
        Canvas {
            weave_mm: 6,
            weave_depth: 120,
            panel_mm: 900,
            seam_mm: 8,
            seam_depth: 340,
            tone_cell: 700,
            tone_depth: 140,
            fade_depth: 160,
            dirt_mm: 500,
            dirt: [96, 82, 60],
            dirt_depth: 420,
            fold_cell: 260,
            fold_len: 1100,
            fold_height: 420,
            fold_depth: 300,
        }
    );
    assert_eq!(
        l.hessian,
        Hessian {
            weave_mm: 8,
            weave_depth: 200,
            gap_depth: 260,
            blotch_cell: 900,
            blotch_from: 520,
            blotch_a: [70, 78, 46],
            blotch_b: [96, 80, 52],
            blotch_depth: 820,
            fray_cell: 60,
            fray_depth: 240,
            tone_cell: 500,
            tone_depth: 150,
        }
    );
}

#[test]
fn the_shipped_file_holds_these_dimensions() {
    let want: BTreeMap<&str, i32> = [
        ("roof.len", 9400),
        ("roof.span", 6400),
        ("roof.pitch", 700),
        ("roof.eave", 350),
        ("roof.thick", 60),
        ("roof.rows", 9),
        ("roof.lap", 22),
        ("roof.ridge_w", 220),
        ("roof.ridge_h", 110),
        ("roof.sheet_w", 900),
        ("roof.wave_segs", 4),
        ("roof.wave_amp", 35),
        ("roof.rafter", 100),
        ("chimney.w", 800),
        ("chimney.d", 700),
        ("chimney.h", 1900),
        ("chimney.corbel", 60),
        ("chimney.cap_h", 90),
        ("chimney.pot_r", 90),
        ("chimney.pot_h", 260),
        ("dormer.w", 1300),
        ("dormer.h", 1250),
        ("dormer.depth", 1400),
        ("dormer.pitch", 800),
        ("dormer.eave", 120),
        ("wall.len", 9000),
        ("wall.h", 4800),
        ("wall.thick", 400),
        ("window.w", 900),
        ("window.h", 1400),
        ("window.sill", 1000),
        ("window.frame_w", 70),
        ("window.proud", 40),
        ("window.glass_set", 80),
        ("window.bar", 25),
        ("window.shutter_t", 30),
        ("window.sill_h", 55),
        ("door.w", 1100),
        ("door.h", 2100),
        ("door.leaf_t", 60),
        ("door.set", 100),
        ("door.step_h", 120),
        ("door.step_d", 450),
        ("barn.w", 3600),
        ("barn.h", 3000),
        ("barn.leaf_t", 70),
        ("barn.post", 220),
        ("barn.brace", 110),
        ("barn.slide", 700),
        ("barn.rail", 140),
        ("frame.len", 4800),
        ("frame.h", 3000),
        ("frame.bays", 4),
        ("frame.post", 150),
        ("frame.infill_set", 40),
        ("frame.thick", 260),
        ("sandbag.len", 600),
        ("sandbag.h", 220),
        ("sandbag.w", 380),
        ("sandbag.step", 190),
        ("sandbag.run", 3200),
        ("sandbag.courses", 3),
        ("sandbag.rings", 3),
        ("sandbag.segs", 6),
        ("sandbag.jitter", 90),
        ("net.w", 6000),
        ("net.d", 5000),
        ("net.h", 2600),
        ("net.sag", 450),
        ("net.nx", 8),
        ("net.nz", 6),
        ("net.thick", 12),
        ("net.scallop", 160),
        ("net.pole_r", 70),
        ("tent.len", 4600),
        ("tent.w", 3200),
        ("tent.h", 2100),
        ("tent.sag", 90),
        ("tent.rope_r", 12),
        ("tent.flap", 400),
        ("tarp.w", 5000),
        ("tarp.d", 3200),
        ("tarp.hi", 2800),
        ("tarp.lo", 1700),
        ("tarp.sag", 220),
        ("tarp.pole_r", 45),
        ("tarp.n", 8),
        ("wire.posts", 4),
        ("wire.span", 2400),
        ("wire.h", 1100),
        ("wire.strands", 3),
        ("wire.post_r", 55),
        ("wire.strand_r", 7),
        ("wire.sag", 90),
        ("crate.w", 700),
        ("crate.h", 520),
        ("crate.d", 520),
        ("crate.slat", 40),
        ("pallet.w", 1200),
        ("pallet.d", 1000),
        ("pallet.h", 150),
        ("pallet.board", 100),
        ("pallet.stack", 3),
        ("barrel.r", 280),
        ("barrel.h", 880),
        ("barrel.hoop", 30),
        ("flood.h", 7000),
        ("flood.r", 90),
        ("flood.arm", 700),
        ("flood.lamp_w", 420),
        ("flood.lamp_h", 340),
        ("mast.h", 14000),
        ("mast.base", 1800),
        ("mast.top", 500),
        ("mast.bays", 6),
        ("mast.leg_r", 55),
        ("mast.bar_r", 28),
        ("pole.h", 6500),
        ("pole.r", 110),
        ("pole.arms", 2),
        ("pole.arm_len", 1400),
        ("pole.insulator_h", 110),
        ("demo.side", 1024),
    ]
    .into_iter()
    .collect();
    let cfg = k();
    let got: BTreeMap<&str, i32> = cfg
        .dims
        .iter()
        .map(|(n, v)| (n.as_str(), *v))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(got, want);
}

#[test]
fn a_bad_file_is_refused_with_the_field_named() {
    let bad = |from: &str, to: &str| -> String {
        assert!(RON.contains(from), "the file has no `{from}`");
        ArchConfig::parse(&RON.replacen(from, to, 1)).expect_err(to)
    };
    assert!(ArchConfig::parse(RON).is_ok());
    // A layer number out of its range.
    assert!(
        bad(
            "course_mm: 75, brick_mm: 225",
            "course_mm: 10, brick_mm: 225"
        )
        .contains("layers.brick.course_mm")
    );
    assert!(bad("rib_mm: 76", "rib_mm: 500").contains("layers.corrugated.rib_mm"));
    assert!(bad("weave_mm: 6,", "weave_mm: 0,").contains("layers.canvas.weave_mm"));
    // A dimension out of its range, missing, or not one of the kit's.
    assert!(
        bad(r#""roof.pitch": 700"#, r#""roof.pitch": 5000"#).contains("dims.roof.pitch = 5000")
    );
    assert!(bad(r#""roof.pitch": 700,"#, "").contains("dims.roof.pitch is missing"));
    assert!(
        bad(
            r#""demo.side": 1024,"#,
            r#""demo.side": 1024, "roof.colour": 3,"#
        )
        .contains("dims.roof.colour is not a name")
    );
    // A material with a layer that is none of ours, twice, or a piece over its budget.
    assert!(bad(r#"layer: "brick")"#, r#"layer: "marble")"#).contains("layer `marble`"));
    assert!(
        bad(r#"name: "arch_plaster_dark""#, r#"name: "arch_plaster""#).contains("empty or twice")
    );
    assert!(
        bad(
            r#"name: "roof_tile", class: "decor", tris: (420, 80, 40)"#,
            r#"name: "roof_tile", class: "decor", tris: (1600, 200, 60)"#
        )
        .contains("over the decor budget")
    );
    assert!(bad(r#"class: "building""#, r#"class: "castle""#).contains("class `castle`"));
    assert!(
        bad("tris: (420, 80, 40)", "tris: (420, 80, 300)")
            .contains("must fall from level to level")
    );
    // A field the loader does not know.
    assert!(
        ArchConfig::parse(&RON.replacen("    materials: [", "    colour: 1,\n    materials: [", 1))
            .is_err()
    );
    let _ = Layers::check;
}

// ---- The painter layers ---------------------------------------------------------------------------------------------

fn lum(c: [i32; 3]) -> i32 {
    c[0] + c[1] + c[2]
}

const WALL_N: [i32; 3] = [0, 0, 1000];

#[test]
fn the_surface_frame_follows_the_face_and_stays_right_when_a_piece_is_turned() {
    // A wall facing +z: u = x, s = y.
    assert_eq!(frame([1234, 567, 89], WALL_N), (1234, 567));
    // The same wall turned a quarter (facing +x): the height is the same, u runs along the wall.
    let (u, s) = frame([89, 567, -1234], [1000, 0, 0]);
    assert_eq!(s, 567);
    assert_eq!(u.abs(), 1234);
    // A roof sloping 45 degrees: one metre up the slope is a metre of s.
    let n = [0, 707, 707];
    let (_, s0) = frame([0, 0, 0], n);
    let (_, s1) = frame([0, 707, -707], n);
    assert!((s1 - s0 - 1000).abs() <= 3, "{}", s1 - s0);
    // The same roof turned a quarter: still a metre.
    let n = [707, 707, 0];
    let (_, s0) = frame([0, 0, 0], n);
    let (_, s1) = frame([-707, 707, 0], n);
    assert!((s1 - s0 - 1000).abs() <= 3, "{}", s1 - s0);
    // A flat face has no steepest line: plan coordinates.
    assert_eq!(frame([10, 20, 30], [0, 1000, 0]), (10, 30));
}

#[test]
fn every_layer_paints_its_pattern_with_the_numbers_of_the_file() {
    let l = ArchConfig::shipped_layers();
    let seed = 7;
    let base = [150, 130, 100];
    let at = |kind, x: i32, y: i32| surface(l, seed, kind, base, [x, y, 0], WALL_N);
    // Brick: a mortar joint is lighter and bluer than the brick next to it; the courses repeat every `course_mm`.
    let b = &l.brick;
    let joint = at(
        ArchKind::Brick,
        2 * b.brick_mm + 100,
        4000 + b.mortar_mm / 2,
    );
    let brick = at(
        ArchKind::Brick,
        2 * b.brick_mm + 100,
        4000 + b.course_mm / 2,
    );
    assert_ne!(joint, brick);
    let again = at(
        ArchKind::Brick,
        2 * b.brick_mm + 100,
        4000 + b.course_mm / 2 + 20 * b.course_mm,
    );
    // Twenty courses up is the same brick pattern: only the (slow) stain differs a little.
    assert!((lum(again) - lum(brick)).abs() < 120, "{again:?} {brick:?}");
    // Running bond: the vertical joint of the next course is half a brick along.
    let v0 = at(
        ArchKind::Brick,
        5 * b.brick_mm + b.mortar_mm / 2,
        4000 + b.course_mm / 2,
    );
    let v1 = at(
        ArchKind::Brick,
        5 * b.brick_mm + b.mortar_mm / 2,
        4000 + b.course_mm + b.course_mm / 2,
    );
    assert!(lum(v0) > lum(v1) + 30 || lum(v0) != lum(v1));
    // Planks: the gap between two boards is darker than the board, by `gap_depth`.
    let w = &l.planks;
    let gap = at(ArchKind::Planks, 7 * w.board_mm + w.gap_mm / 2, 1000);
    let board = at(ArchKind::Planks, 7 * w.board_mm + w.board_mm / 2, 1000);
    assert!(
        lum(gap) < lum(board) * (1000 - w.gap_depth / 2) / 1000,
        "{gap:?} {board:?}"
    );
    // Roof tile: the lap under the lower edge of a row is dark; the middle of the row is not.
    let t = &l.roof_tile;
    let slope = [0, 707, 707];
    let on_slope = |s_mm: i32| {
        // A point on the slope with s = s_mm (u fixed): walk up the slope from the origin.
        surface(
            l,
            seed,
            ArchKind::RoofTile,
            base,
            [300, s_mm * 707 / 1000, -s_mm * 707 / 1000],
            slope,
        )
    };
    let lap = on_slope(5 * t.row_mm + t.lap_mm / 4);
    let mid = on_slope(5 * t.row_mm + t.row_mm * 2 / 3);
    assert!(lum(lap) < lum(mid) - 30, "{lap:?} {mid:?}");
    // Corrugated: rib crest and trough differ; the rust colour reaches the texel where the noise is above its threshold.
    let m = &l.corrugated;
    let crest = at(ArchKind::Corrugated, 3 * m.rib_mm + 2, 1000);
    let trough = at(ArchKind::Corrugated, 3 * m.rib_mm + m.rib_mm / 2, 1000);
    assert_ne!(crest, trough);
    // Canvas: a sewn seam is dark.
    let c = &l.canvas;
    let seam = at(ArchKind::Canvas, 3 * c.panel_mm + 1, 1500);
    let cloth = at(ArchKind::Canvas, 3 * c.panel_mm + c.panel_mm / 2 + 1, 1500);
    assert!(lum(seam) < lum(cloth), "{seam:?} {cloth:?}");
    // Hessian camouflage has blotches, sacking (sandbags) has none: over a sweep the camo varies in hue more.
    let spread = |k: ArchKind| {
        let v: Vec<i32> = (0..60)
            .map(|i| {
                let c = surface(l, seed, k, [100, 100, 100], [i * 120, 900, 0], WALL_N);
                c[0] - c[2]
            })
            .collect();
        v.iter().max().unwrap() - v.iter().min().unwrap()
    };
    assert!(
        spread(ArchKind::Hessian) > spread(ArchKind::Sacking) + 10,
        "{} {}",
        spread(ArchKind::Hessian),
        spread(ArchKind::Sacking)
    );
    // Plaster at the foot is damper (darker) than higher up.
    let foot = (0..40)
        .map(|i| {
            lum(surface(
                l,
                seed,
                ArchKind::Plaster,
                base,
                [i * 150, 20, 0],
                WALL_N,
            ))
        })
        .sum::<i32>();
    let high = (0..40)
        .map(|i| {
            lum(surface(
                l,
                seed,
                ArchKind::Plaster,
                base,
                [i * 150, 2900, 0],
                WALL_N,
            ))
        })
        .sum::<i32>();
    assert!(foot < high, "{foot} {high}");
}

#[test]
fn the_painter_knows_every_kit_material_and_two_runs_agree() {
    let k = k();
    let mut cfg = PaintCfg::shipped();
    cfg.sides.side = 512;
    cfg.sides.rows.clear();
    // Painting a model of every material panics on a material without a surface.
    let models = demo_models(&k);
    let used: std::collections::BTreeSet<&str> = models
        .iter()
        .flat_map(|m| {
            m.lods[0]
                .world_tris()
                .into_iter()
                .map(|t| k.materials[usize::from(t.mat.0)].name.as_str())
                .collect::<Vec<_>>()
        })
        .collect();
    for m in &k.materials {
        assert!(
            used.contains(m.name.as_str()) || m.name == "arch_brick",
            "{} is used by no piece",
            m.name
        );
    }
    let one = demo_models(&k).into_iter().last().unwrap();
    let a = paint::paint(&one, &cfg);
    let b = paint::paint(&one, &cfg);
    assert_eq!(a.glb, b.glb);
    let text = String::from_utf8_lossy(&a.glb);
    assert!(text.contains("TEXCOORD_0") && text.contains("image/png"));
    assert!(text.contains("\"alphaMode\":\"OPAQUE\""));
    let _ = arch_demo::files;
}

#[test]
fn the_test_house_is_a_building_with_its_pieces_in_place() {
    let k = k();
    let h = test_house(&k, Lod(0));
    let (lo, hi) = bbox(&h);
    // Roof ridge above 4400 + 2240; walls end at x = +-4500, the yard reaches beyond.
    assert!(hi[1] > 4400 + 2000 && hi[1] < 9000, "{hi:?}");
    assert!(lo[0] < -4500 && hi[0] > 4500);
    // It carries every family of material: brick, plaster, tile, planks, canvas, hessian-free (the net is another piece).
    let names: std::collections::BTreeSet<&str> = h
        .tris
        .iter()
        .map(|t| k.materials[usize::from(t.mat.0)].name.as_str())
        .collect();
    for want in [
        "arch_plaster",
        "arch_roof_tile",
        "arch_brick",
        "arch_planks",
        "arch_canvas",
        "arch_sandbag",
        "arch_drum",
        "arch_wire",
    ] {
        assert!(names.contains(want), "{want}");
    }
}
