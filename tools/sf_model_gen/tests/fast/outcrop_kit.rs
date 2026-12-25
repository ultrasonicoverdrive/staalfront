//! WP11.20d-1: the rock outcrop kit (`src/v6/outcrop/`, numbers in `assets/design/outcrop_v6.ron`, rules in
//! `docs/rules/ground_dress.md`). Geometry only (no painting): the triangle budgets, that tops are flat and sides steep, that
//! no piece hangs or floats, how high each may be, and that `assets/config/outcrop_kit.ron`, which the placing reads, says
//! what the models really are. The colours are in `tests/pins/outcrop_kit.rs`, which paints the files.

use sf_model_gen::kit::{Model, Tri};
use sf_model_gen::v6::outcrop::{self, Reach, ReachFile, STEMS};

fn models() -> Vec<Model> {
    outcrop::all(&outcrop::config())
}

/// The up component of a triangle's unit normal, and its area in square metres.
fn up_and_area(t: &Tri) -> (f64, f64) {
    let n = t.normal().map(|v| v as f64);
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    (n[1] / len, len / 2e6)
}

#[test]
fn triangles_are_inside_the_budgets_and_fall_per_level() {
    let c = outcrop::config();
    assert_eq!(c.budgets.len(), 1);
    assert_eq!(c.budgets[0].tris, [600, 250, 80]);
    let models = models();
    let stems: Vec<&str> = models.iter().map(|m| m.stem.as_str()).collect();
    assert_eq!(stems, STEMS);
    for m in &models {
        let n = m.triangles();
        assert_eq!(n.len(), 3, "{}", m.stem);
        let most = c.budget(&m.stem).unwrap();
        assert!((0..3).all(|k| n[k] <= most[k]), "{}: {n:?}", m.stem);
        assert!(n[0] > n[1] && n[1] > n[2], "{}: {n:?}", m.stem);
    }
}

/// Ledges, corner and knoll are broken stone with a nearly flat cap: most of what looks up leans less than 12 degrees (the
/// rest is chipped rim and tilted blocks), and there is steep side enough to be seen.
#[test]
fn tops_are_flat_and_sides_are_steep() {
    for m in models().iter().filter(|m| !m.stem.ends_with("scree")) {
        let tris: Vec<(f64, f64)> = m.lods[0].world_tris().iter().map(up_and_area).collect();
        let area = |want: &dyn Fn(f64) -> bool| -> f64 {
            tris.iter().filter(|t| want(t.0)).map(|t| t.1).sum()
        };
        let (up, flat) = (
            area(&|n| n > 0.5),
            area(&|n| n > 12.0_f64.to_radians().cos()),
        );
        assert!(
            flat >= 0.6 * up,
            "{}: {flat:.1} of {up:.1} m2 is flat",
            m.stem
        );
        let steep = area(&|n| n.abs() < 0.35);
        assert!(
            steep >= 0.25 * up,
            "{}: {steep:.1} m2 of side to {up:.1}",
            m.stem
        );
    }
}

#[test]
fn every_piece_stands_on_the_ground_and_keeps_its_height() {
    // The most each may be: the rule for the placing counts on it. Scree lies where units walk.
    let most = [1600, 1600, 1200, 2500, 1150, 1850, 300];
    for (m, most) in models().iter().zip(most) {
        for lod in &m.lods {
            let tris = lod.world_tris();
            let ys = || tris.iter().flat_map(|t| t.v.map(|v| v[1]));
            let (low, high) = (ys().min().unwrap(), ys().max().unwrap());
            assert!((-50..=0).contains(&low), "{}: foot at {low}", m.stem);
            assert!(high <= most, "{}: {high} mm high", m.stem);
        }
    }
}

/// The two ledges make two steps, and the knoll stands over both.
#[test]
fn the_pieces_rise_inward() {
    let top = |s: &str| {
        let m = models().into_iter().find(|m| m.stem.ends_with(s)).unwrap();
        outcrop::reach(&m).height_mm
    };
    let (a, b, k) = (top("ledge_a"), top("ledge_b"), top("knoll"));
    assert!(b >= a + 400 && k >= b + 400, "{a} {b} {k}");
}

#[test]
fn the_file_for_the_placing_says_what_the_models_are() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = path.join("../../assets/config/outcrop_kit.ron");
    let file: ReachFile = ron::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let real: Vec<Reach> = models().iter().map(outcrop::reach).collect();
    let rows: Vec<String> = real.iter().map(row).collect();
    assert_eq!(
        file.pieces,
        real,
        "the rows should be:\n{}",
        rows.join("\n")
    );
}

fn list(v: [i32; 16]) -> String {
    v.map(|v| v.to_string()).join(", ")
}

fn row(r: &Reach) -> String {
    format!(
        "        (\n            file: {:?}, height_mm: {},\n            south_mm: ({}),\n            clear_north_mm: ({}),\n            hull_mm: [{}],\n        ),",
        r.file,
        r.height_mm,
        list(r.south_mm),
        list(r.clear_north_mm),
        r.hull_mm
            .iter()
            .map(|p| format!("({}, {}, {})", p[0], p[1], p[2]))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// The rule in numbers: seen at a pitch of 45 degrees, a piece that stands `clear_north` south of the border covers no
/// ground beyond it, and one that stands 10 cm nearer does.
#[test]
fn the_distances_say_what_a_piece_covers_and_hides() {
    for m in &models() {
        let tris = m.lods[0].world_tris();
        let reach = outcrop::reach(m).south_mm;
        for turn in 0..16u32 {
            // South of the piece turned four steps further is east of it now.
            let a = f64::from(turn) / 16.0 * std::f64::consts::TAU;
            let east = |v: [i32; 3]| f64::from(v[0]) * a.cos() - f64::from(v[2]) * a.sin();
            let far = tris
                .iter()
                .flat_map(|t| t.v)
                .map(east)
                .fold(f64::MIN, f64::max);
            let said = f64::from(reach[(turn as usize + 4) % 16]);
            assert!(
                (far - said).abs() < 5.0,
                "{} turn {turn}: east {far}, {said}",
                m.stem
            );
            let clear = f64::from(outcrop::clear_north(&tris, turn));
            // A point at height y hides the ground up to y further north.
            let north = |v: [i32; 3]| {
                let south = f64::from(v[0]) * a.sin() + f64::from(v[2]) * a.cos();
                f64::from(v[1]) - south
            };
            let far = tris
                .iter()
                .flat_map(|t| t.v)
                .map(north)
                .fold(f64::MIN, f64::max);
            assert!(
                far <= clear + 3.0,
                "{} turn {turn}: {far} over {clear}",
                m.stem
            );
            assert!(
                far > clear - 100.0,
                "{} turn {turn}: {far} of {clear}",
                m.stem
            );
        }
    }
}

/// The corners in the file throw as wide a shadow along a view ray as the whole piece, whatever way that ray slants.
#[test]
fn the_corners_of_a_piece_hide_what_the_piece_hides() {
    for m in &models() {
        let points: Vec<[i32; 3]> = m.lods[0].world_tris().iter().flat_map(|t| t.v).collect();
        let corners = outcrop::hull(&points);
        assert!(corners.len() < 160, "{}: {} corners", m.stem, corners.len());
        for i in 0..128 {
            let a = f64::from(i) / 128.0 * std::f64::consts::TAU;
            for slant in [0.0, 0.3, 0.8, 1.36, 1.73, 2.2, 2.4] {
                let far = |of: &[[i32; 3]]| {
                    let at = |v: &[i32; 3]| {
                        f64::from(v[0]) * a.sin()
                            + f64::from(v[2]) * a.cos()
                            + f64::from(v[1]) * slant
                    };
                    of.iter().map(at).fold(f64::MIN, f64::max)
                };
                let short = far(&points) - far(&corners);
                assert!(short < 90.0, "{} way {i} slant {slant}: {short} mm", m.stem);
            }
        }
    }
}

#[test]
fn the_generator_reads_every_number() {
    let c = outcrop::config();
    let _ = outcrop::all(&c);
    for name in ["rock_small", "rock_large"] {
        let _ = outcrop::boulder(&c, name, name);
    }
    assert_eq!(c.unused(), Vec::<String>::new());
}
