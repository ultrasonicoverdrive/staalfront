//! WP11.14l-1: the shape of the rubble heaps (`v6/structures/ruin.rs`), measured on the built meshes: the ragged outline,
//! the walls still standing, no player colour, the fires on the surface, the ground extent, the budget, and a bad block
//! refused.

use std::collections::BTreeMap;

use sf_model_gen::kit::{Lod, Model, P, Tri};
use sf_model_gen::v6::kit::arch_config::{ArchConfig, DECOR_BUDGET};
use sf_model_gen::v6::props::paint::PaintCfg;
use sf_model_gen::v6::structures::Config;
use sf_model_gen::v6::structures::ruin::{
    self, Corner, Heap, Pile, STEMS, model, setup, surface_at,
};

const RON: &str = include_str!("../../../../assets/design/structures_v6.ron");
const PAINT_RON: &str = include_str!("../../../../assets/design/props_paint_v6.ron");

fn heaps() -> Vec<(Heap, Model)> {
    heaps_of(&Config::shipped())
}

fn heaps_of(c: &Config) -> Vec<(Heap, Model)> {
    let (c, pal) = setup(&ArchConfig::shipped(), c);
    let build = |h: &Heap| (h.clone(), model(&c, &pal, h).0);
    c.ruin.heaps.iter().map(build).collect()
}

/// Every heap at its three levels, by its pieces.
fn piles() -> Vec<(Heap, [Pile; 3])> {
    let (c, pal) = setup(&ArchConfig::shipped(), &Config::shipped());
    let build = |h: &Heap| {
        let at = |n| ruin::rubble_heap(&c.ruin, h, &pal, half(h), Lod(n));
        (h.clone(), [0, 1, 2].map(at))
    };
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

/// The ground a triangle covers, square millimetres.
fn level_area(t: &Tri) -> i64 {
    let [a, b, c] = t.v.map(|p| p.map(i64::from));
    ((b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2])).abs() / 2
}

/// Catches: a plate of any material under the heap. The mound itself has no upright side, and at no level is more than a
/// twentieth of the footprint level and near the ground.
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
        let (hx, hz) = half(&h);
        for lod in 0..3 {
            let flat = |t: &Tri| {
                let ys = t.v.map(|p| p[1]);
                let (lo, hi) = (*ys.iter().min().unwrap(), *ys.iter().max().unwrap());
                t.normal()[1] > 0 && hi <= 200 && hi - lo <= 20
            };
            let all = tris(&m, lod);
            let area: i64 = all.iter().filter(|t| flat(t)).map(level_area).sum();
            let share = area * 1000 / (4 * i64::from(hx) * i64::from(hz));
            println!("{} LOD{lod}: {share} per mille level", h.stem());
            assert!(share <= 50, "{} LOD{lod}: {share}", h.stem());
        }
    }
}

/// The tops of the pieces a brick arm of `w` is broken into, along it: the height at the start and at the end of each.
fn tops(m: &Model, h: &Heap, w: &Corner, axis: usize) -> Vec<(i32, i32)> {
    let thick = Config::shipped().ruin.wall.thick_mm;
    let at = [w.0 * half(h).0 / 1000, w.1 * half(h).1 / 1000];
    let len = [w.3, w.4][axis];
    // Along the arm from its corner, and across it from the outer face.
    let place = |p: &P| {
        let q = [p[0], p[2]].map(i64::from);
        let d = |k: usize| ((i64::from(at[k]) - q[k]) * i64::from(at[k].signum())) as i32;
        (d(axis), d(1 - axis))
    };
    let start = if axis == 0 { 0 } else { thick };
    let mut out: BTreeMap<i32, (i32, i32)> = BTreeMap::new();
    for t in of(m, 0, "arch_brick") {
        let on = |p: &P| {
            let (along, across) = place(p);
            (start..=len + 100).contains(&along) && (0..=thick).contains(&across)
        };
        if t.normal()[1] <= 0 || !t.v.iter().all(on) {
            continue;
        }
        let first = t.v.iter().map(|p| place(p).0).min().unwrap();
        let piece = out.entry(first).or_default();
        for p in &t.v {
            if place(p).0 == first {
                piece.0 = p[1];
            } else {
                piece.1 = p[1];
            }
        }
    }
    out.into_values().collect()
}

/// Of every brick arm of the heap: how far the step from one piece to the next differs from the step before it (per
/// mille of the wall's height), and the slope of the steepest top, both at most.
fn broken(m: &Model, h: &Heap) -> Vec<(i32, i32)> {
    let teeth = Config::shipped().ruin.wall.teeth.0 as usize;
    let mut out = Vec::new();
    for w in h.walls.iter().filter(|w| w.5) {
        for axis in [0, 1].into_iter().filter(|&a| [w.3, w.4][a] > 0) {
            let t = tops(m, h, w, axis);
            assert_eq!(t.len(), teeth, "{} {w:?} {axis}: {t:?}", h.stem());
            let bend = |k: usize| (t[k].0 - 2 * t[k + 1].0 + t[k + 2].0).abs();
            let jag = (0..teeth - 2).map(bend).max().unwrap();
            // Per mille of the height of the wall.
            let jag = jag * 1000 / w.2;
            out.push((jag, t.iter().map(|y| (y.0 - y.1).abs()).max().unwrap()));
        }
    }
    out
}

/// Catches: tops cut level or in even steps (`jag_permille`, `slope_mm` 0), on any size.
#[test]
fn the_tops_of_the_walls_are_broken_unevenly() {
    let shipped = Config::shipped();
    let mut even = shipped.clone();
    (even.ruin.wall.jag_permille, even.ruin.wall.slope_mm) = (0, 0);
    for (h, m) in heaps_of(&shipped) {
        let b = broken(&m, &h);
        println!("{}: {b:?}", h.stem());
        assert!(
            b.iter().all(|b| b.0 >= 50 && b.1 >= 100),
            "{} {b:?}",
            h.stem()
        );
    }
    // The measure tells them apart: without the two numbers every step is as the one before and every top level.
    for (h, m) in heaps_of(&even) {
        let b = broken(&m, &h);
        assert!(b.iter().all(|b| b.0 <= 3 && b.1 == 0), "{} {b:?}", h.stem());
    }
}

/// Catches: the heights of the walls set to 0, one wall only.
#[test]
fn walls_of_the_building_still_stand() {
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

/// Catches: an anchor on the tip of a wall, a beam or a lump, one left at a fixed height (in the air or in the heap), one fire for the big heaps, and all fires in
/// one place.
#[test]
fn every_fire_stands_on_the_surface_and_big_heaps_have_more_than_one() {
    for ((h, m), (_, piles)) in heaps().into_iter().zip(piles()) {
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
        for p in fires.iter().chain(&smokes) {
            assert!(p[1] >= 100, "{}: {p:?} lies on the bare ground", h.stem());
            for (lod, pile) in piles.iter().enumerate() {
                let at = |x: i32, z: i32| surface_at(&pile.bed.tris, x, z).unwrap_or(0);
                let under = p[1] - at(p[0], p[2]);
                // No higher than half a metre over anything on a ring round it: it is on no tip.
                let ring = (0..16).map(|k| {
                    let [x, z] = sf_model_gen::kit::on_circle(800, k, 16);
                    p[1] - at(p[0] + x, p[2] + z)
                });
                let over = ring.max().unwrap();
                println!(
                    "{} LOD{lod} {p:?}: {under} over the bed, {over} over its ring",
                    h.stem()
                );
                let most = [0, 300, 300][lod];
                assert!(under.abs() <= most, "{} LOD{lod}: {p:?} {under}", h.stem());
                assert!(over <= 500, "{} LOD{lod}: {p:?} {over}", h.stem());
            }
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

/// Catches: the height of a beam taken under its middle only (where the heap falls away, both its ends then float).
#[test]
fn every_beam_has_an_end_in_the_heap() {
    for (h, piles) in piles() {
        for (lod, pile) in piles.iter().enumerate() {
            let count = |v: (u32, u32, u32)| [v.0, v.1, v.2][lod] as usize;
            assert_eq!(pile.beams.len(), count(h.steel) + count(h.timber));
            for (i, b) in pile.beams.iter().enumerate() {
                let over = |p: P| p[1] - surface_at(&pile.mound.tris, p[0], p[2]).unwrap_or(0);
                let least = b.tris.iter().flat_map(|t| t.v).map(over).min().unwrap();
                assert!(least <= 0, "{} LOD{lod} beam {i}: {least} mm up", h.stem());
            }
        }
    }
}

/// The nearest place in plan to `(x, z)`, on the face of a wall of the heap that is there higher than `over`: its distance
/// (mm) and the wall. Brick and concrete alike; an arm counts only as far along as it is that high.
fn nearest_wall(h: &Heap, walls: &[Tri], [x, z]: [i32; 2], over: i32) -> Option<(i32, Corner)> {
    let thick = Config::shipped().ruin.wall.thick_mm;
    let (hx, hz) = half(h);
    let mut best: Option<(i64, Corner)> = None;
    for w in &h.walls {
        let corner = [w.0 * hx / 1000, w.1 * hz / 1000];
        for (axis, len) in [(0, w.3), (1, w.4)] {
            let place = |along: i32, across: i32| {
                let mut q = corner;
                q[axis] -= corner[axis].signum() * along;
                q[1 - axis] -= corner[1 - axis].signum() * across;
                q
            };
            for along in (0..=len).step_by(20).filter(|_| len > 0) {
                let mid = place(along, thick / 2);
                if surface_at(walls, mid[0], mid[1]).is_none_or(|y| y <= over) {
                    continue;
                }
                for across in [0, thick / 2, thick] {
                    let q = place(along, across);
                    let (dx, dz) = (i64::from(q[0] - x), i64::from(q[1] - z));
                    let d = dx * dx + dz * dz;
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((d, *w));
                    }
                }
            }
        }
    }
    best.map(|(d, w)| (d.isqrt() as i32, w))
}

/// Catches: a fire of a large heap on a thin beam, under or beside a wall of brick or of concrete, or on an edge it burns
/// off (WP11.14l-2): in a ring of 0.8 m round it the surface of the finest level drops by no more than 0.5 m (0.2 m round
/// the first two, which the game lights), and no wall within 1.2 m of it is there more than 0.3 m higher.
#[test]
fn the_fires_of_the_large_heaps_stand_on_open_ground() {
    let (c, pal) = setup(&ArchConfig::shipped(), &Config::shipped());
    let mut wrong = Vec::new();
    for (h, m) in heaps().into_iter().filter(|(h, _)| h.cells.0 >= 3) {
        let t = tris(&m, 0);
        // The same heap with nothing on it but its walls: what is left of brick and concrete is wall.
        let bare = Heap {
            shards: (0, 0, 0),
            lumps: (0, 0, 0),
            steel: (0, 0, 0),
            timber: (0, 0, 0),
            ..h.clone()
        };
        let bare = model(&c, &pal, &bare).0;
        let mut walls = of(&bare, 0, "arch_brick");
        walls.extend(of(&bare, 0, "ruin_concrete"));
        let fires = m.lods[0].children[0].children.iter();
        let fires = fires.filter(|n| n.name.starts_with("fx_fire"));
        for (i, n) in fires.enumerate() {
            let [x, y, z] = n.at;
            let ring = (0..8).map(|k| {
                let [dx, dz] = sf_model_gen::kit::on_circle(800, k, 8);
                y - surface_at(&t, x + dx, z + dz).unwrap_or(0)
            });
            let drop = ring.max().unwrap();
            let near = nearest_wall(&h, &walls, [x, z], y + 300);
            let line = format!("{} {}: drops {drop}, wall {near:?}", h.stem(), n.name);
            println!("{line}");
            let most = if i < 2 { 200 } else { 500 };
            if drop > most || near.is_none_or(|(d, _)| d < 1200) {
                wrong.push(line);
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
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

/// `text` with the first `from` after `block` replaced by `to`.
fn with(text: &str, block: &str, from: &str, to: &str) -> String {
    let i = text.find(block).unwrap();
    let bad = format!("{}{}", &text[..i], text[i..].replacen(from, to, 1));
    assert_ne!(bad, text, "{from}");
    bad
}

/// Catches: a check of the block taken out. Each of these made a run panic or wrote a broken heap.
#[test]
fn a_bad_block_is_refused() {
    for (from, to, says) in [
        ("points: (32, 16, 8)", "points: (32, 12, 8)", "mound.points"),
        (
            "rings: ([800, 560, 300]",
            "rings: ([800, 860, 300]",
            "rings",
        ),
        ("ragged_permille: 260", "ragged_permille: -60", "ragged"),
        ("rough_permille: 650", "rough_permille: 1650", "mound.rough"),
        ("hump_mm: 1100", "hump_mm: 0", "mound.hump_mm"),
        // A small heap's walls end at 2600, a large one's at 3000.
        (
            "(-740, -740, 2600,",
            "(-740, -740, 2700,",
            "2x2: a wall stands 600 to 2600",
        ),
        (
            "(-570, -570, 3000,",
            "(-570, -570, 3100,",
            "4x4: a wall stands 600 to 3000",
        ),
        (
            "grow_permille: 1500",
            "grow_permille: 3100",
            "3x4: grow_permille",
        ),
        (
            "(-300, -200, 3000, 700)",
            "(-300, -200, 0, 700)",
            "3x4: humps",
        ),
        (
            "rings: [820, 620, 420, 220]",
            "rings: [820, 860, 420, 220]",
            "3x4: its rings",
        ),
        ("2600, 2300, 1900, true", "2600, 9300, 1900, true", "an arm"),
        ("fires: [(150, -80)]", "fires: []", "1x1"),
        ("fires: [(150, -80)]", "fires: [(1500, -80)]", "1x1"),
        ("thick_mm: 360", "thick_mm: 60", "wall.thick_mm"),
        ("teeth: (5, 3, 1)", "teeth: (5, 3, 4)", "wall.teeth.2"),
        ("teeth: (5, 3, 1)", "teeth: (2, 3, 1)", "wall.teeth.1"),
        ("end_permille: 300", "end_permille: 1300", "wall.end"),
        ("jag_permille: 210", "jag_permille: -1", "wall.jag"),
        ("slope_mm: 420", "slope_mm: -1", "wall.slope"),
        ("\"ruin_rust\"", "\"ruin_iron\"", "`ruin_rust`"),
        (
            "radius_mm: (420, 1000)",
            "radius_mm: (1200, 1000)",
            "shard.radius",
        ),
        ("thick_mm: 170", "thick_mm: 0", "shard.thick_mm"),
        ("tilt: 5)", "tilt: 32)", "shard.tilt"),
        (
            "length_mm: (200, 480)",
            "length_mm: (200, 1600)",
            "half side",
        ),
        (
            "length_mm: (200, 480)",
            "length_mm: (0, 480)",
            "lump.length",
        ),
        ("roll_mm: 1300", "roll_mm: -1", "lump.roll"),
        ("by_wall_permille: 640", "by_wall_permille: 1640", "lump.by"),
        ("brick_permille: 620", "brick_permille: 1620", "lump.brick"),
        (
            "length_mm: (2000, 3600)",
            "length_mm: (4000, 3600)",
            "beam.length",
        ),
        ("steel_mm: (75, 190)", "steel_mm: (0, 190)", "beam.steel"),
        ("timber_mm: (85, 150)", "timber_mm: (85, 0)", "beam.timber"),
        ("bend_mm: 380", "bend_mm: -380", "beam.bend"),
        ("soot: (1700, 280)", "soot: (0, 280)", "soot radius"),
        ("soot: (1700, 280)", "soot: (1700, 1280)", "soot tone"),
        ("corner_mm: (120, 4)", "corner_mm: (0, 4)", "corner_mm"),
        ("side: 1024", "side: 64", "ruin.side"),
        ("cells: (1, 1)", "cells: (0, 1)", "cells"),
        ("peak_mm: 420", "peak_mm: 0", "peak_mm"),
        (
            "walls: [(-640, -640, 1700, 1300, 1000, true), (640, 620, 900, 800, 1000, true)]",
            "walls: []",
            "`walls` is empty",
        ),
    ] {
        let e = Config::parse(&with(RON, "\n    ruin: (", from, to)).unwrap_err();
        assert!(e.contains(says), "{to}: {e}");
    }
}

/// Catches: a check of the paint of the mound taken out (an empty list or a cell of 0 made the painter panic).
#[test]
fn a_bad_paint_of_the_mound_is_refused() {
    let dark = "dark: [(52, 44, 38), (66, 50, 40), (40, 36, 34)]";
    let concrete = "concrete: [(142, 134, 120), (124, 117, 104), (156, 148, 132), (106, 100, 90)]";
    let brick = "brick: [(122, 72, 56), (106, 60, 47), (136, 86, 66), (88, 53, 44), (130, 96, 80)]";
    for (from, to, says) in [
        (brick, "brick: []", "rubble.brick"),
        (concrete, "concrete: []", "rubble.concrete"),
        (dark, "dark: []", "rubble.dark"),
        (
            "(120, (45, 85), 800)",
            "(0, (45, 85), 800)",
            "rubble.layers",
        ),
        (
            "(120, (45, 85), 800)",
            "(120, (0, 85), 800)",
            "rubble.layers",
        ),
        (
            "(120, (45, 85), 800)",
            "(120, (45, 285), 800)",
            "rubble.layers",
        ),
        ("dark_share: 130", "dark_share: 1130", "rubble.dark_share"),
        ("patch_mm: 2300", "patch_mm: 0", "rubble.patch_mm"),
        ("dust_cell: 900", "dust_cell: 0", "rubble.dust_cell"),
        (
            "earth_mm: (30, 240)",
            "earth_mm: (240, 30)",
            "rubble.earth_mm",
        ),
    ] {
        let e = PaintCfg::parse(&with(PAINT_RON, "\n        rubble: (", from, to)).unwrap_err();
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
