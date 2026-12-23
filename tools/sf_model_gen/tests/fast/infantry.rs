//! WP11.13a: the painted rifleman of set v6 (`src/v6/infantry`, `assets/design/infantry_v6.ron`,
//! `docs/rules/infantry_v6.md`). The measures, the limb widths, the triangle budgets, the muzzle and the rifle at every
//! level, the team patches from above, the two helmets, the refusal of a bad file, and that the committed files are what
//! the generator writes, pass the checker and load in the engine with their anchor. CPU only.

use std::path::PathBuf;

use sf_asset_check::{Checker, Status};
use sf_model_gen::kit::{Lod, Model, P, TEAM, Tri};
use sf_model_gen::v6::infantry::config::{Config, INFANTRY_RON};
use sf_model_gen::v6::infantry::{all, files, loft, model, spread_mask};
use sf_render::glb::{AxisConvention, load_glb_file};

const STEMS: [&str; 2] = ["meridian_rifleman", "veyran_rifleman"];

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn models() -> Vec<Model> {
    all(&Config::shipped())
}

fn bounds(tris: &[Tri]) -> (P, P) {
    let v = || tris.iter().flat_map(|t| t.v);
    (
        [0, 1, 2].map(|k| v().map(|p| p[k]).min().unwrap()),
        [0, 1, 2].map(|k| v().map(|p| p[k]).max().unwrap()),
    )
}

/// The mesh of one part at a level.
fn part(name: &str, lod: u8) -> Vec<Tri> {
    let c = Config::shipped();
    let p = c.parts.iter().find(|p| p.name == name).expect(name);
    loft(&c, p, Lod(lod)).tris
}

/// Triangle corners: how many `(all, team)` columns of a 10 mm raster show from above, the highest triangle counting.
fn from_above(m: &Model, lod: usize) -> (usize, usize) {
    let team = m.materials.iter().position(|x| x.name == TEAM).unwrap() as u8;
    let mut top = std::collections::BTreeMap::<(i32, i32), (i64, bool)>::new();
    for t in m.lods[lod].world_tris() {
        let n = t.normal();
        if n[1] <= 0 {
            continue;
        }
        let r = |k: usize, f: fn(i32, i32) -> i32| t.v.iter().map(|p| p[k]).reduce(f).unwrap();
        for x in r(0, i32::min).div_euclid(10)..=r(0, i32::max).div_euclid(10) {
            for z in r(2, i32::min).div_euclid(10)..=r(2, i32::max).div_euclid(10) {
                let (px, pz) = (i64::from(x * 10 + 5), i64::from(z * 10 + 5));
                let inside = (0..3).all(|k| {
                    let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
                    let e = (i64::from(b[2] - a[2])) * (px - i64::from(a[0]))
                        - (i64::from(b[0] - a[0])) * (pz - i64::from(a[2]));
                    e >= 0
                });
                if !inside {
                    continue;
                }
                let a = t.v[0].map(i64::from);
                let y = a[1] - (n[0] * (px - a[0]) + n[2] * (pz - a[2])) / n[1];
                let e = top.entry((x, z)).or_insert((i64::MIN, false));
                if y > e.0 {
                    *e = (y, t.mat.0 == team);
                }
            }
        }
    }
    (top.len(), top.values().filter(|t| t.1).count())
}

#[test]
fn the_rifleman_has_these_measures() {
    let c = Config::shipped();
    assert_eq!(c.muzzle, [980, 1165, 45]);
    assert_eq!(c.grow, (1000, 1050, 1080));
    assert_eq!((c.paint.side, c.paint.mask_steps), (512, 8));
    let m = models();
    assert_eq!(
        m.iter().map(|m| m.stem.as_str()).collect::<Vec<_>>(),
        STEMS
    );
    let height = m
        .iter()
        .map(|m| bounds(&m.lods[0].world_tris()).1[1])
        .collect::<Vec<_>>();
    assert_eq!(height, [1752, 1738]);
    // Shoulder patch to shoulder patch, and a rifle as long as the man is wide twice over.
    let (l, r) = (bounds(&part("arm_l", 0)), bounds(&part("arm_r", 0)));
    let shoulders = r.1[2] - l.0[2];
    assert!((600..=720).contains(&shoulders), "{shoulders}");
    let rifle = bounds(&part("rifle", 0));
    let long = rifle.1[0] - rifle.0[0];
    assert!((880..=1000).contains(&long), "{long}");
}

/// At the start zoom a pixel is about 50 mm: a limb is at least 100 mm through at every ring that is drawn there.
#[test]
fn no_limb_is_thinner_than_two_pixels_at_play_distance() {
    let c = Config::shipped();
    for name in ["arm_l", "arm_r", "leg_l", "leg_r"] {
        let p = c.parts.iter().find(|p| p.name == name).unwrap();
        for (i, r) in p.rings.iter().enumerate().filter(|(_, r)| r.lod >= 1) {
            let hand_end = r.mat == "skin" && i + 1 == p.rings.len();
            let least = if hand_end { 48 } else { 50 };
            assert!(r.r.0.min(r.r.1) >= least, "{name} ring {i}: {:?}", r.r);
        }
    }
}

#[test]
fn every_level_is_inside_the_infantry_budget() {
    for m in models() {
        let t = m.triangles();
        // `sf_asset_check::class::budget`, as literals.
        assert!(t[0] <= 1500 && t[1] <= 250 && t[2] <= 60, "{}: {t:?}", m.stem);
        assert!(t[2] >= 50 && t[1] >= 200, "{}: {t:?}", m.stem);
    }
}

#[test]
fn the_muzzle_is_at_the_barrel_tip_at_every_level() {
    for m in models() {
        for (lod, root) in m.lods.iter().enumerate() {
            let at = root.find("muzzle").expect("a muzzle").at;
            let tip = bounds(&part("rifle", lod as u8)).1[0];
            assert!((at[0] - tip).abs() <= 10, "{} L{lod}: {at:?}", m.stem);
            // The front end of the barrel lies round it.
            let near: Vec<P> = part("rifle", lod as u8)
                .iter()
                .flat_map(|t| t.v)
                .filter(|p| (p[0] - at[0]).abs() < 20)
                .collect();
            assert!(near.len() >= 3);
            for p in near {
                assert!((p[1] - at[1]).abs() < 40 && (p[2] - at[2]).abs() < 40, "{p:?}");
            }
        }
    }
}

#[test]
fn the_rifle_is_kept_at_level_two() {
    let far = part("rifle", 2);
    assert!(!far.is_empty(), "no rifle at the far level");
    let (near, far) = (bounds(&part("rifle", 0)), bounds(&far));
    assert!((near.1[0] - far.1[0]).abs() < 20 && (near.0[0] - far.0[0]).abs() < 20);
}

/// The painted patches in the geometry (the checker reads the mask, this reads the material).
#[test]
fn the_team_mask_shows_from_above() {
    for m in models() {
        for lod in 0..3 {
            let (all, team) = from_above(&m, lod);
            let share = team * 1000 / all;
            println!("{} L{lod}: {share} per mille", m.stem);
            assert!((50..=300).contains(&share), "{} L{lod}: {share}", m.stem);
        }
    }
}

#[test]
fn the_two_helmets_differ_from_above() {
    let c = Config::shipped();
    let outline = |i: usize| {
        let head = model(&c, &c.figures[i]).lods[0].find("head").unwrap().clone();
        let b = bounds(&head.mesh.tris);
        [b.0[0], b.1[0], b.0[2], b.1[2]]
    };
    let (m, v) = (outline(0), outline(1));
    // The skirt of the Veyran helmet reaches at least 30 mm further back.
    assert!(m[0] - v[0] >= 30, "{m:?} {v:?}");
}

#[test]
fn the_figure_stands_on_the_ground_inside_its_cell() {
    for m in models() {
        for (lod, root) in m.lods.iter().enumerate() {
            let (lo, hi) = bounds(&root.world_tris());
            assert!((-5..=20).contains(&lo[1]), "{} L{lod}: {lo:?}", m.stem);
            for k in [0, 2] {
                assert!(lo[k] > -2000 && hi[k] < 2000, "{} L{lod}", m.stem);
            }
        }
    }
}

#[test]
fn a_bad_infantry_file_is_refused_with_the_field_named() {
    for (from, to, says) in [
        ("node: \"head\"", "node: \"hat\"", "node: `hat`"),
        ("only: Some(\"veyran\")", "only: Some(\"nobody\")", "only: no figure"),
        ("sides: (10, 4, 3)", "sides: (10, 2, 3)", "sides: 2"),
        ("(j: \"hip_l\"", "(j: \"hip\"", "no joint `hip`"),
        ("r: (118, 110)", "r: (0, 110)", ".r: (0, 110)"),
        ("mat: \"trousers\"", "mat: \"silk\"", "no material `silk`"),
        ("(\"boots\", \"plain\")", "(\"boots\", \"rubber\")", "materials.boots"),
        ("side: 512", "side: 4096", "paint.side"),
        ("mask_steps: 8", "mask_steps: 40", "paint.mask_steps"),
        ("strength: 900", "strength: 950", "team.paint.strength"),
        ("grow: (1000,", "grow: (900,", "grow: 900"),
        ("muzzle: (980,", "muzzle: (9800,", "muzzle"),
    ] {
        assert!(INFANTRY_RON.contains(from), "{from}");
        let e = Config::parse(&INFANTRY_RON.replacen(from, to, 1)).expect_err(from);
        assert!(e.contains(says), "{from}: {e}");
    }
}

/// The mask goes out into empty texels only, one texel a step.
#[test]
fn the_mask_is_carried_into_the_gaps() {
    let mut px = vec![255u8; 5 * 5 * 4];
    let mut covered = vec![false; 25];
    (px[12 * 4 + 3], covered[12]) = (30, true);
    covered[13] = true;
    spread_mask(&mut px, &covered, 5, 1);
    let a = |i: usize| px[i * 4 + 3];
    assert_eq!([a(12), a(13), a(11), a(7), a(10), a(6)], [30, 255, 30, 30, 255, 255]);
}

#[test]
fn the_engine_loads_both_and_the_checker_passes_them() {
    let made = files();
    assert_eq!(made.len(), 2);
    let checker = Checker::embedded();
    for ((name, bytes), stem) in made.iter().zip(STEMS) {
        assert_eq!(*name, format!("{stem}.glb"));
        let path = assets().join("set_v6").join(name);
        assert!(
            std::fs::read(&path).ok().as_deref() == Some(bytes.as_slice()),
            "{name} is out of date: run `cargo run -p sf_model_gen -- --set v6 --only infantry`"
        );
        let r = checker.check_bytes(name, bytes);
        assert_eq!(r.status(), Status::Pass, "{name}: {:#?}", r.findings);
        assert!(r.findings.is_empty(), "{name}: {:#?}", r.findings);
        let m = load_glb_file(&path, &AxisConvention::ENGINE).expect("loads");
        assert_eq!(m.levels.len(), 3);
    }
}
