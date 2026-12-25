//! WP11.14l-1: the shape of the rubble heaps (`v6/structures/ruin.rs`), measured on the built meshes: the ragged outline,
//! the walls still standing, no player colour, the fires on the surface, the ground extent, the budget, and a bad block
//! refused.

use sf_model_gen::kit::{Lod, Model, P, Tri};
use sf_model_gen::v6::kit::arch_config::{ArchConfig, DECOR_BUDGET};
use sf_model_gen::v6::structures::Config;
use sf_model_gen::v6::structures::ruin::{self, Heap, STEMS, model, setup, surface_at};

const RON: &str = include_str!("../../../../assets/design/structures_v6.ron");

fn heaps() -> Vec<(Heap, Model)> {
    let (c, pal) = setup(&ArchConfig::shipped(), &Config::shipped());
    let build = |h: &Heap| (h.clone(), model(&c, &pal, h).0);
    c.ruin.heaps.iter().map(build).collect()
}

fn tris(m: &Model, lod: usize) -> Vec<Tri> {
    m.lods[lod].world_tris()
}

/// The triangles of the material `name`.
fn of(m: &Model, lod: usize, name: &str) -> Vec<Tri> {
    let slot = m.materials.iter().position(|x| x.name == name).unwrap();
    let all = tris(m, lod).into_iter();
    all.filter(|t| usize::from(t.mat.0) == slot).collect()
}

fn half(h: &Heap) -> (i32, i32) {
    (h.cells.0 * 2000, h.cells.1 * 2000)
}

/// How far the heap reaches along 32 rays from the middle, per mille of the way to the edge of the footprint.
fn reach(h: &Heap, t: &[Tri]) -> Vec<i32> {
    let (hx, hz) = half(h);
    let ray = |k: i32| {
        let [x, z] = sf_model_gen::kit::on_circle(10_000, k, 32);
        let far = |s: i32| {
            // On the edge of the footprint at 1000.
            let f = (x.abs() * 1000 / hx).max(z.abs() * 1000 / hz);
            [x * s / f, z * s / f]
        };
        (1..=100)
            .rev()
            .map(|s| s * 10)
            .find(|&s| surface_at(t, far(s)[0], far(s)[1]).is_some())
            .unwrap_or(0)
    };
    (0..32).map(ray).collect()
}

/// Catches: the mound replaced by a box or a plate (every ray then reaches equally far), and `ragged_permille` and
/// `bite_permille` set to 0 (a smooth oval). The far level is held too: a coarse level that is a plain square fails.
#[test]
fn the_outline_is_ragged_and_no_rectangle_at_any_level() {
    for (h, m) in heaps() {
        for lod in 0..3 {
            let r = reach(&h, &of(&m, lod, "ruin_rubble"));
            let (lo, hi) = (*r.iter().min().unwrap(), *r.iter().max().unwrap());
            // How much it jumps from one ray to the next: a smooth oval has next to none.
            let jumps: i32 = (0..32).map(|k| (r[k] - r[(k + 1) % 32]).abs()).sum();
            println!("{} LOD{lod}: reach {lo} to {hi}, jumps {jumps}", h.stem());
            assert!(lo >= 350 && hi <= 1000, "{} LOD{lod}: {r:?}", h.stem());
            assert!(hi - lo >= 200, "{} LOD{lod}: {r:?}", h.stem());
            // A large heap has a smooth outline of lobes on purpose (WP11.14l-2).
            let least = if h.cells.0 >= 3 {
                [800, 600, 250][lod]
            } else {
                [1500, 1200, 500][lod]
            };
            assert!(jumps >= least, "{} LOD{lod}: {jumps}", h.stem());
        }
    }
}

/// Catches: a plate under the heap. The mound itself has no upright side and no broad level face.
#[test]
fn no_plate_lies_under_the_heap() {
    for (h, m) in heaps() {
        for t in of(&m, 0, "ruin_rubble") {
            let n = t.normal();
            assert!(n[1] > 0, "{}: a side or an underside {t:?}", h.stem());
        }
        // At the rim it lies on the ground.
        let rim = of(&m, 0, "ruin_rubble")
            .iter()
            .flat_map(|t| t.v)
            .filter(|p| p[1] == 0)
            .count();
        assert!(rim >= 32, "{}: {rim}", h.stem());
    }
}

/// Catches: the heights of the walls set to 0, one wall only, and tops cut level (`jag_permille`, `slope_mm` 0).
#[test]
fn walls_of_the_building_still_stand_with_broken_tops() {
    for (h, m) in heaps() {
        let (hx, hz) = half(&h);
        for lod in 0..3 {
            let mut walls = of(&m, lod, "arch_brick");
            walls.extend(of(&m, lod, "ruin_concrete"));
            let high: Vec<i32> = h
                .walls
                .iter()
                .map(|w| {
                    // The highest point of a wall within half a metre of its corner.
                    let at = [w.0 * hx / 1000, w.1 * hz / 1000];
                    let near = |p: &P| (p[0] - at[0]).abs().max((p[2] - at[1]).abs()) <= 500;
                    let ys = walls.iter().flat_map(|t| t.v).filter(near).map(|p| p[1]);
                    ys.max().unwrap_or(0)
                })
                .collect();
            println!("{} LOD{lod}: walls {high:?}", h.stem());
            let tall = high.iter().filter(|&&y| y >= 1500).count();
            let want = if h.cells == (1, 1) { 1 } else { 2 };
            assert!(tall >= want, "{} LOD{lod}: {high:?}", h.stem());
            assert!(high.iter().all(|&y| y >= 600), "{} {high:?}", h.stem());
        }
        // The upper edges of the brick at the finest level lie at many heights.
        let mut tops: Vec<i32> = of(&m, 0, "arch_brick")
            .iter()
            .filter(|t| t.normal()[1] > 0)
            .flat_map(|t| t.v.map(|p| p[1]))
            .collect();
        tops.sort_unstable();
        tops.dedup();
        let arms = h.walls.iter().filter(|w| w.5).count() * 5;
        assert!(tops.len() >= arms, "{}: {tops:?}", h.stem());
    }
}

/// Catches: a piece given the material `team` (or a ruin material with the surface `team`, refused on load).
#[test]
fn a_heap_has_no_player_colour() {
    for (h, m) in heaps() {
        for lod in 0..3 {
            assert!(of(&m, lod, "team").is_empty(), "{} LOD{lod}", h.stem());
        }
    }
    let bad = RON.replacen(
        r#"srgb: (112, 98, 82), surface: "rubble""#,
        r#"srgb: (112, 98, 82), surface: "team""#,
        1,
    );
    assert_ne!(bad, RON);
    assert!(Config::parse(&bad).unwrap_err().contains("ruin_rubble"));
}

/// Catches: an anchor left at a fixed height (in the air or in the heap), one fire for the big heaps, and all fires in
/// one place.
#[test]
fn every_fire_stands_on_the_surface_and_big_heaps_have_more_than_one() {
    for (h, m) in heaps() {
        let body = &m.lods[0].children[0];
        let of_kind = |kind: &str| -> Vec<P> {
            let hit = |n: &&sf_model_gen::kit::Node| n.name.starts_with(kind);
            body.children.iter().filter(hit).map(|n| n.at).collect()
        };
        let (fires, smokes) = (of_kind("fx_fire"), of_kind("fx_smoke"));
        assert_eq!(
            fires.len(),
            if h.cells == (1, 1) {
                1
            } else {
                h.fires.len().max(2)
            }
        );
        assert_eq!(fires.len(), smokes.len());
        let t = tris(&m, 0);
        for p in fires.iter().chain(&smokes) {
            let y = surface_at(&t, p[0], p[2]).expect("over the heap");
            assert!((p[1] - y).abs() <= 200, "{}: {p:?} over {y}", h.stem());
            assert!(p[1] >= 100, "{}: {p:?} lies on the bare ground", h.stem());
        }
        for (i, a) in fires.iter().enumerate() {
            for b in &fires[..i] {
                let far = (a[0] - b[0]).abs().max((a[2] - b[2]).abs());
                assert!(far >= 1500, "{}: {a:?} {b:?}", h.stem());
            }
        }
        // Every level carries the same ones.
        for lod in 1..3 {
            let other = &m.lods[lod].children[0].children;
            assert_eq!(other, &body.children, "{} LOD{lod}", h.stem());
        }
    }
}

/// Catches: a rim that shoots out in long sharp points, a cut-out star (WP11.14l-2): on a large heap no corner of the
/// outline, seen along 16 rays at every level, is sharper than 110 degrees.
#[test]
fn the_outline_of_a_large_heap_has_no_sharp_corner_at_any_level() {
    for (h, m) in heaps().into_iter().filter(|(h, _)| h.cells.0 >= 3) {
        let (hx, hz) = half(&h);
        for lod in 0..3 {
            let r = reach(&h, &of(&m, lod, "ruin_rubble"));
            let pts: Vec<[i64; 2]> = (0..32)
                .step_by(2)
                .map(|k| {
                    let [x, z] = sf_model_gen::kit::on_circle(10_000, k as i32, 32);
                    let f = (x.abs() * 1000 / hx).max(z.abs() * 1000 / hz);
                    let s = i64::from(r[k]);
                    [
                        i64::from(x) * s / i64::from(f),
                        i64::from(z) * s / i64::from(f),
                    ]
                })
                .collect();
            let n = pts.len();
            for i in 0..n {
                let (p, a, b) = (pts[i], pts[(i + n - 1) % n], pts[(i + 1) % n]);
                let (u, v) = ([a[0] - p[0], a[1] - p[1]], [b[0] - p[0], b[1] - p[1]]);
                let dot = u[0] * v[0] + u[1] * v[1];
                let len = |w: [i64; 2]| ((w[0] * w[0] + w[1] * w[1]) as f64).sqrt();
                // cos 110 degrees = -0.342
                let cos = dot as f64 / (len(u) * len(v));
                assert!(
                    cos <= -0.342,
                    "{} LOD{lod}: point {i}, cos {cos:.2}",
                    h.stem()
                );
            }
        }
    }
}

/// Catches: a fire of a large heap on a thin beam, under or beside a wall, or on an edge it burns off (WP11.14l-2): in a
/// ring of 0.8 m round it the surface of the finest level drops by no more than 0.5 m, and it stands 1.2 m from a wall's
/// foot. The game lights only the first two fires, so those are as open as the rest.
#[test]
fn the_fires_of_the_large_heaps_stand_on_open_ground() {
    for (h, m) in heaps().into_iter().filter(|(h, _)| h.cells.0 >= 3) {
        let t = tris(&m, 0);
        let walls = of(&m, 0, "arch_brick");
        let body = &m.lods[0].children[0];
        for n in body
            .children
            .iter()
            .filter(|n| n.name.starts_with("fx_fire"))
        {
            let [x, y, z] = n.at;
            for k in 0..8 {
                let [dx, dz] = sf_model_gen::kit::on_circle(800, k, 8);
                let low = surface_at(&t, x + dx, z + dz).unwrap_or(0);
                assert!(
                    y - low <= 500,
                    "{} {}: drops to {low} from {y}",
                    h.stem(),
                    n.name
                );
            }
            let near_wall = walls
                .iter()
                .flat_map(|t| t.v)
                .any(|p| (p[0] - x).abs() < 1200 && (p[2] - z).abs() < 1200 && p[1] > y + 300);
            assert!(!near_wall, "{} {}: a wall at its side", h.stem(), n.name);
        }
    }
}

/// Catches: the corner stones left out (the game would then stretch the heap to the footprint), a lump thrown outside
/// the footprint, and anything under the ground.
#[test]
fn a_heap_reaches_exactly_as_far_as_its_footprint_at_every_level() {
    for (h, m) in heaps() {
        let (hx, hz) = half(&h);
        for lod in 0..3 {
            let pts: Vec<P> = tris(&m, lod).iter().flat_map(|t| t.v).collect();
            let span = |k: usize| {
                let v = pts.iter().map(|p| p[k]);
                (v.clone().min().unwrap(), v.max().unwrap())
            };
            assert_eq!(span(0), (-hx, hx), "{} LOD{lod}", h.stem());
            assert_eq!(span(2), (-hz, hz), "{} LOD{lod}", h.stem());
            assert_eq!(span(1).0, 0, "{} LOD{lod}", h.stem());
        }
    }
}

/// Catches: a count raised past the budget of decor, and a model left out or renamed.
#[test]
fn the_heaps_fit_the_budget_of_decor() {
    let heaps = heaps();
    let stems: Vec<&str> = heaps.iter().map(|(_, m)| m.stem.as_str()).collect();
    assert_eq!(stems, STEMS);
    for (h, m) in &heaps {
        let t = m.triangles();
        println!("{}: {t:?}", h.stem());
        for (n, most) in t.iter().zip(DECOR_BUDGET) {
            assert!(*n <= most && n * 2 >= most, "{}: {t:?}", h.stem());
        }
    }
}

/// Catches: a check of the block taken out.
#[test]
fn a_bad_block_is_refused() {
    for (from, to, says) in [
        ("points: (32, 16, 8)", "points: (32, 12, 8)", "mound.points"),
        (
            "rings: ([800, 560, 300]",
            "rings: ([800, 860, 300]",
            "rings",
        ),
        ("(-740, -740, 2600,", "(-740, -740, 3100,", "2x2"),
        ("fires: [(150, -80)]", "fires: []", "1x1"),
        ("fires: [(150, -80)]", "fires: [(1500, -80)]", "1x1"),
        ("thick_mm: 360", "thick_mm: 60", "ruin.wall"),
    ] {
        let bad = RON.replacen(from, to, 1);
        assert_ne!(bad, RON, "{from}");
        let e = Config::parse(&bad).unwrap_err();
        assert!(e.contains(says), "{to}: {e}");
    }
}

/// The mean height of a triangle's surface: the helper the fires are placed with.
#[test]
fn the_surface_under_a_point_is_the_highest_triangle_there() {
    let (h, m) = heaps().remove(1);
    let t = tris(&m, 0);
    assert_eq!(surface_at(&t, half(&h).0 + 10, 0), None);
    let y = surface_at(&t, 0, 0).unwrap();
    assert!(y > 200 && y < 2600, "{y}");
    let c = Config::shipped();
    let (c, pal) = setup(&ArchConfig::shipped(), &c);
    let again = ruin::rubble_heap(&c.ruin, &c.ruin.heaps[1], &pal, half(&h), Lod(0));
    assert_eq!(surface_at(&again.mesh.tris, 0, 0), Some(y));
}
