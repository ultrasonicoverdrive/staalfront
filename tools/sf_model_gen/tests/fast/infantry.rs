//! WP11.13a: the painted rifleman of set v6 (`src/v6/infantry`, `assets/design/infantry_v6.ron`,
//! `docs/rules/infantry_v6.md`). The measures, the limb widths measured on the mesh, the triangle budgets, the muzzle and
//! the rifle at every level, the team patches from above, the outline of the two helmets, the refusal of a bad file, and
//! that the committed files are what the generator writes, pass the checker and load in the engine with the `muzzle`
//! anchor at the barrel tip at every level. CPU only.

use std::path::PathBuf;
use std::sync::LazyLock;

use sf_asset_check::{Checker, Status};
use sf_model_gen::kit::{Lod, Model, P, TEAM, Tri};
use sf_model_gen::v6::infantry::config::{Config, INFANTRY_RON};
use sf_model_gen::v6::infantry::{all, files, loft, model, ring_corners, spread_mask};
use sf_render::glb::{AxisConvention, load_glb_file};

const STEMS: [&str; 2] = ["meridian_rifleman", "veyran_rifleman"];

/// The two files by length and FNV-1a hash (the set v5 table of `pins::generator` does not cover set v6). A change of the
/// recipe, the paint or the writer lands here: look at the new pictures first, then copy the printed line.
const PINNED: [(&str, usize, u64); 2] = [
    ("meridian_rifleman.glb", 445_136, 0x9fb7_bdba_95a2_5f72),
    ("veyran_rifleman.glb", 437_344, 0x3a7a_eef3_5342_7165),
];

/// One run of the generator, shared by the tests of this file and of `infantry_rig`.
pub(crate) static MADE: LazyLock<Vec<(String, Vec<u8>)>> = LazyLock::new(files);

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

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

/// The team material's share of the figure (per mille) as the game camera sees it at the start zoom (52.6 degrees down),
/// over eight headings: a raster of 10 mm cells square to the view, the nearest triangle counting.
fn seen_team_share(m: &Model, lod: usize) -> f64 {
    let team = m.materials.iter().position(|x| x.name == TEAM).unwrap() as u8;
    let (sp, cp) = 52.6f64.to_radians().sin_cos();
    let (mut all, mut hit) = (0usize, 0usize);
    for heading in 0..8 {
        let (sy, cy) = (f64::from(heading) * 45.0 + 20.0).to_radians().sin_cos();
        let mut near = std::collections::BTreeMap::<(i64, i64), (f64, bool)>::new();
        for t in m.lods[lod].world_tris() {
            // Right, up and towards the camera.
            let v = t.v.map(|p| {
                let [x, y, z] = p.map(f64::from);
                let (fore, side) = (x * cy + z * sy, z * cy - x * sy);
                [side / 10.0, (y * cp - fore * sp) / 10.0, fore * cp + y * sp]
            });
            let area = (v[1][0] - v[0][0]) * (v[2][1] - v[0][1])
                - (v[2][0] - v[0][0]) * (v[1][1] - v[0][1]);
            let out = t.normal().map(|n| n as f64);
            if (out[0] * cy + out[2] * sy) * cp + out[1] * sp <= 0.0 || area.abs() < 1e-9 {
                continue;
            }
            let span = |k: usize| {
                let lo = v.iter().map(|p| p[k]).fold(f64::MAX, f64::min).floor() as i64;
                lo..=v.iter().map(|p| p[k]).fold(f64::MIN, f64::max).ceil() as i64
            };
            for a in span(0) {
                for b in span(1) {
                    let (px, py) = (a as f64 + 0.5, b as f64 + 0.5);
                    let w = [0, 1, 2].map(|k| {
                        let (q, r) = (v[(k + 1) % 3], v[(k + 2) % 3]);
                        ((r[0] - q[0]) * (py - q[1]) - (r[1] - q[1]) * (px - q[0])) / area
                    });
                    if w.iter().any(|w| *w < 0.0) {
                        continue;
                    }
                    let depth = (0..3).map(|k| w[k] * v[k][2]).sum::<f64>();
                    let e = near.entry((a, b)).or_insert((f64::MIN, false));
                    if depth > e.0 {
                        *e = (depth, t.mat.0 == team);
                    }
                }
            }
        }
        all += near.len();
        hit += near.values().filter(|n| n.1).count();
    }
    hit as f64 * 1000.0 / all as f64
}

#[test]
fn the_rifleman_has_these_measures() {
    let c = Config::shipped();
    // The muzzle is a joint by name, not a second copy of its numbers.
    assert_eq!((c.muzzle.as_str(), c.muzzle_at()), ("tip", [980, 1165, 45]));
    assert_eq!(c.joints["tip"], [980, 1165, 45]);
    assert_eq!(c.grow, (1000, 1050, 1080));
    assert_eq!((c.paint.side, c.paint.mask_steps), (256, 8));
    let m = models();
    assert_eq!(m.iter().map(|m| m.stem.as_str()).collect::<Vec<_>>(), STEMS);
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
    println!("shoulders {shoulders} mm, rifle {long} mm, heights {height:?}");
    assert!((880..=1000).contains(&long), "{long}");
}

/// The least width of a flat convex outline: over its edges, the furthest corner from the line of the edge.
fn least_width(ring: &[[f64; 3]]) -> f64 {
    let n = ring.len();
    (0..n)
        .filter_map(|k| {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            let e = [0, 1, 2].map(|q| b[q] - a[q]);
            let len = e.iter().map(|x| x * x).sum::<f64>().sqrt();
            (len > 1e-6).then(|| {
                ring.iter()
                    .map(|p| {
                        let d = [0, 1, 2].map(|q| p[q] - a[q]);
                        let c = [
                            d[1] * e[2] - d[2] * e[1],
                            d[2] * e[0] - d[0] * e[2],
                            d[0] * e[1] - d[1] * e[0],
                        ];
                        c.iter().map(|x| x * x).sum::<f64>().sqrt() / len
                    })
                    .fold(0.0, f64::max)
            })
        })
        .fold(f64::MAX, f64::min)
}

/// A ring as it is seen along `axis`: its corners moved into the plane square to it.
fn seen_along(ring: &[P], axis: [f64; 3]) -> Vec<[f64; 3]> {
    ring.iter()
        .map(|p| {
            let p = p.map(f64::from);
            let t = (0..3).map(|q| p[q] * axis[q]).sum::<f64>();
            [0, 1, 2].map(|q| p[q] - axis[q] * t)
        })
        .collect()
}

/// At the start zoom (level 1) a pixel is about 50 mm, so an arm or a leg is at least 100 mm through there. Measured on
/// the mesh the generator lofts, not on the half sizes in the data: every stretch of a limb between two rings is seen
/// along its own length, and the outline of both of its rings must be 100 mm at the narrowest. (A ring of four corners
/// as a circle of four was 0.71 of its half sizes, and a mitred elbow thinner again by the cosine of half the bend.)
#[test]
fn no_limb_is_thinner_than_two_pixels_at_play_distance() {
    let c = Config::shipped();
    let mut least = f64::MAX;
    for name in ["arm_l", "arm_r", "leg_l", "leg_r"] {
        let p = c.parts.iter().find(|p| p.name == name).unwrap();
        let rings = ring_corners(&c, p, Lod(1));
        assert!(rings.len() >= 2, "{name}: drawn at level 1");
        // These are the corners the mesh is made of.
        let drawn: std::collections::BTreeSet<P> =
            loft(&c, p, Lod(1)).tris.iter().flat_map(|t| t.v).collect();
        let listed: std::collections::BTreeSet<P> = rings.iter().flatten().copied().collect();
        assert_eq!(drawn, listed, "{name}");
        let middle = |r: &[P]| {
            [0, 1, 2].map(|q| r.iter().map(|p| f64::from(p[q])).sum::<f64>() / r.len() as f64)
        };
        for (i, pair) in rings.windows(2).enumerate() {
            let (a, b) = (middle(&pair[0]), middle(&pair[1]));
            let d = [0, 1, 2].map(|q| b[q] - a[q]);
            let len = d.iter().map(|x| x * x).sum::<f64>().sqrt();
            let axis = d.map(|x| x / len);
            for ring in pair {
                let w = least_width(&seen_along(ring, axis));
                least = least.min(w);
                assert!(w >= 100.0, "{name} stretch {i}: {w:.1} mm through");
            }
        }
    }
    println!("thinnest limb at level 1: {least:.1} mm");
    // And not by making everything fat: the thinnest place is a hand or an ankle of about 104 mm.
    assert!(least < 112.0, "{least:.1}");
}

/// A ring of four corners is the rectangle of its half sizes, whatever `boxy` says: the flats of the left hip at level 1
/// are 2 x 118 and 2 x 110 mm apart, where a circle of four was 0.71 of that (and 1.05 for `grow`).
#[test]
fn a_ring_of_four_corners_has_the_size_it_claims() {
    let c = Config::shipped();
    let p = c.parts.iter().find(|p| p.name == "leg_l").unwrap();
    assert_eq!((p.sides.1, p.boxy), (4, 0));
    // The hip ring: the first, square to its one stretch, half sizes 118 and 110.
    let ring = &ring_corners(&c, p, Lod(1))[0];
    assert_eq!((p.rings[0].r, ring.len()), ((118, 110), 4));
    let side = |a: P, b: P| {
        (0..3)
            .map(|q| f64::from(a[q] - b[q]).powi(2))
            .sum::<f64>()
            .sqrt()
    };
    let (one, other) = (side(ring[0], ring[1]), side(ring[1], ring[2]));
    let (short, long) = (one.min(other), one.max(other));
    assert!(
        (short - 220.0).abs() < 2.5 && (long - 236.0).abs() < 2.5,
        "{short:.1} x {long:.1}"
    );
}

/// The skin of every part at every level is wound one way: no edge is walked twice in the same direction. `loft`
/// picks the outside of each triangle by itself, so a skin that crosses itself (a frame that turns through the path,
/// a rim tilted into the ring above it) comes out with triangles facing inward, which the game culls: holes. Every
/// part of the file is walked, so both figures and all three levels of both shipped files.
#[test]
fn no_triangle_of_any_part_faces_inward() {
    let c = Config::shipped();
    let mut bad = Vec::new();
    let mut walked = 0;
    for p in &c.parts {
        for lod in 0..3u8 {
            let mut edges = std::collections::BTreeMap::<(P, P), usize>::new();
            for t in loft(&c, p, Lod(lod)).tris {
                walked += 1;
                for k in 0..3 {
                    *edges.entry((t.v[k], t.v[(k + 1) % 3])).or_default() += 1;
                }
            }
            let twice = edges.values().filter(|n| **n > 1).count();
            if twice > 0 {
                bad.push(format!(
                    "{} L{lod}: {twice} edges twice the same way",
                    p.name
                ));
            }
        }
    }
    println!("{walked} triangles walked");
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The triangles of both figures per level, pinned: a part that gains or loses a cap or a ring shows here by number.
/// Level 1 is over the 250 of before WP11.13a because every end the camera can see into is closed there too.
const TRIANGLES: [[usize; 3]; 2] = [[1312, 274, 60], [1282, 272, 60]];

#[test]
fn every_level_is_inside_the_infantry_budget() {
    let counts = models().iter().map(Model::triangles).collect::<Vec<_>>();
    println!("triangles {counts:?}");
    for (m, t) in models().iter().zip(&counts) {
        // `sf_asset_check::class::budget`, as literals.
        assert!(
            t[0] <= 1500 && t[1] <= 320 && t[2] <= 60,
            "{}: {t:?}",
            m.stem
        );
    }
    assert_eq!(counts, TRIANGLES);
}

/// What the game camera sees of a figure at a level from one side: per 10 mm cell square to the view the nearest
/// triangle, back faces included, as (whether it faces the camera, the part it belongs to). The raster of
/// [`seen_team_share`], which skips back faces as the game does; here a back face that is nearest is the finding.
pub(crate) fn nearest(
    parts: &[(usize, Vec<Tri>)],
    pitch: f64,
    heading: f64,
) -> std::collections::BTreeMap<(i64, i64), (f64, bool, usize)> {
    let (sp, cp) = pitch.to_radians().sin_cos();
    let (sy, cy) = heading.to_radians().sin_cos();
    let mut near = std::collections::BTreeMap::<(i64, i64), (f64, bool, usize)>::new();
    for (at, tris) in parts {
        for t in tris {
            // Right, up and towards the camera.
            let v = t.v.map(|p| {
                let [x, y, z] = p.map(f64::from);
                let (fore, side) = (x * cy + z * sy, z * cy - x * sy);
                [side / 10.0, (y * cp - fore * sp) / 10.0, fore * cp + y * sp]
            });
            let area = (v[1][0] - v[0][0]) * (v[2][1] - v[0][1])
                - (v[2][0] - v[0][0]) * (v[1][1] - v[0][1]);
            if area.abs() < 1e-9 {
                continue;
            }
            let out = t.normal().map(|n| n as f64);
            let front = (out[0] * cy + out[2] * sy) * cp + out[1] * sp > 0.0;
            let span = |k: usize| {
                let lo = v.iter().map(|p| p[k]).fold(f64::MAX, f64::min).floor() as i64;
                lo..=v.iter().map(|p| p[k]).fold(f64::MIN, f64::max).ceil() as i64
            };
            for a in span(0) {
                for b in span(1) {
                    let (px, py) = (a as f64 + 0.5, b as f64 + 0.5);
                    let w = [0, 1, 2].map(|k| {
                        let (q, r) = (v[(k + 1) % 3], v[(k + 2) % 3]);
                        ((r[0] - q[0]) * (py - q[1]) - (r[1] - q[1]) * (px - q[0])) / area
                    });
                    if w.iter().any(|w| *w < 0.0) {
                        continue;
                    }
                    let depth = (0..3).map(|k| w[k] * v[k][2]).sum::<f64>();
                    let e = near.entry((a, b)).or_insert((f64::MIN, true, 0));
                    if depth > e.0 {
                        *e = (depth, front, *at);
                    }
                }
            }
        }
    }
    near
}

/// The parts whose open end the game camera may see a little of: at which level, and how many cells of it at most over
/// the eight headings of one pitch. Measured: the hip tops of the legs 15 to 25 at level 1 (they stand a little out of
/// the jacket; none at levels 0 and 2), the muzzle of the rifle 14 to 17 at level 2 (closed at levels 0 and 1; level 2
/// is at its 60 triangles), and the Veyran neck skirt, a sheet with one skin, up to 6 at level 0 and 11 at level 1.
/// The hip tops are open on purpose: lids there are hidden but for these cells, and the readability test, which does not
/// know what hides what, would count them as body (12.34 instead of 12.85 on cracked earth).
const OPEN_BY_NAME: [(&str, u8, usize); 5] = [
    ("leg_l", 1, 30),
    ("leg_r", 1, 30),
    ("rifle", 2, 20),
    ("skirt_v", 0, 8),
    ("skirt_v", 1, 14),
];

/// No open end shows: from the game's angles the nearest surface of a figure is next to never a back face. The game
/// culls back faces, so a back face that is nearest is a hole the player looks through (the open shoulders of level 1
/// in the files before this test: 43 per mille of the Meridian figure). Both figures, the three levels, three pitches
/// around the game's, eight headings each. Two limits per figure, level and pitch: the back-face cells are at most
/// 2 per mille of the figure, and no part has more than 5 of them unless [`OPEN_BY_NAME`] names it.
#[test]
fn no_open_end_shows_to_the_game_camera() {
    let c = Config::shipped();
    let mut bad = Vec::new();
    for f in &c.figures {
        for lod in 0..3u8 {
            let parts = c
                .parts
                .iter()
                .enumerate()
                .filter(|(_, p)| p.only.as_ref().is_none_or(|k| *k == f.kit))
                .map(|(at, p)| (at, loft(&c, p, Lod(lod)).tris))
                .collect::<Vec<_>>();
            for pitch in [45.0, 52.6, 60.0] {
                let (mut all, mut back) = (0usize, vec![0usize; c.parts.len()]);
                for heading in 0..8 {
                    let near = nearest(&parts, pitch, f64::from(heading) * 45.0 + 20.0);
                    all += near.len();
                    for (_, front, at) in near.values() {
                        if !front {
                            back[*at] += 1;
                        }
                    }
                }
                let sum = back.iter().sum::<usize>();
                let share = sum as f64 * 1000.0 / all as f64;
                let named = back
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| **n > 0)
                    .map(|(at, n)| format!("{} {n}", c.parts[at].name))
                    .collect::<Vec<_>>();
                println!(
                    "{} L{lod} pitch {pitch}: {sum} of {all} cells, {share:.2} per mille: {named:?}",
                    f.stem
                );
                if share > 2.0 {
                    bad.push(format!(
                        "{} L{lod} pitch {pitch}: {share:.2} per mille",
                        f.stem
                    ));
                }
                for (at, n) in back.iter().enumerate() {
                    let name = c.parts[at].name.as_str();
                    let most = OPEN_BY_NAME
                        .iter()
                        .find(|(p, at, _)| *p == name && *at == lod)
                        .map_or(5, |p| p.2);
                    if *n > most {
                        bad.push(format!(
                            "{} L{lod} pitch {pitch}: {name} shows {n} cells of its inside, at most {most}",
                            f.stem
                        ));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// A cap has the material of the end ring of the part in the file, also at a level that drops that ring: at level 1
/// the first ring an arm keeps is the team patch, and the cap that closes the shoulder there is cloth like the end
/// of the arm at level 0. With the cap in the material of its own ring the shoulder would be a team-coloured lid and
/// the team share of level 1 about 15 %.
#[test]
fn a_far_cap_has_the_material_of_the_end_ring() {
    let c = Config::shipped();
    let material = |name: &str| c.materials.iter().position(|(n, _)| n == name).unwrap() as u8;
    for name in ["arm_l", "arm_r"] {
        let p = c.parts.iter().find(|p| p.name == name).unwrap();
        assert_eq!(p.rings[0].mat, "cloth", "{name}");
        // Level 1 drops the end ring; the first ring it keeps is the patch.
        assert!(p.rings[0].lod < 1 && p.rings[1].lod >= 1, "{name}");
        assert_eq!(p.rings[1].mat, TEAM, "{name}");
        let first = &ring_corners(&c, p, Lod(1))[0];
        let cap = part(name, 1)
            .into_iter()
            .filter(|t| t.v.iter().all(|v| first.contains(v)))
            .collect::<Vec<_>>();
        assert_eq!(
            cap.len(),
            first.len() - 2,
            "{name}: the shoulder is closed at level 1"
        );
        for t in &cap {
            assert_eq!(t.mat.0, material("cloth"), "{name}");
        }
        // The skin beside the cap is still the patch.
        let skin = part(name, 1)
            .into_iter()
            .filter(|t| t.v.iter().filter(|v| first.contains(v)).count() == 2)
            .collect::<Vec<_>>();
        assert!(!skin.is_empty(), "{name}");
        assert!(skin.iter().all(|t| t.mat.0 == material(TEAM)), "{name}");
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
                assert!(
                    (p[1] - at[1]).abs() < 40 && (p[2] - at[2]).abs() < 40,
                    "{p:?}"
                );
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

/// The helmet band, the shoulder patches and the pack flap: 7 to 12 % of what the camera sees at the two levels shown
/// from the start zoom in, once the strength of the paint is counted. Far away the pack's top and nothing else is team
/// material (the helmet band comes from the image it shares with level 0), so there only a floor holds.
#[test]
fn the_team_mask_shows_from_above() {
    let strength = f64::from(Config::shipped().paint.team.strength) / 1000.0;
    for m in models() {
        for lod in 0..3 {
            let share = seen_team_share(&m, lod) * strength;
            println!("{} L{lod}: {share:.1} per mille", m.stem);
            if lod < 2 {
                assert!(
                    (70.0..=120.0).contains(&share),
                    "{} L{lod}: {share:.1}",
                    m.stem
                );
            } else {
                assert!(
                    (20.0..=120.0).contains(&share),
                    "{} L{lod}: {share:.1}",
                    m.stem
                );
            }
        }
    }
}

/// The cells of 10 mm a mesh covers seen straight from above (+X the front, +Z the right side).
fn from_above(tris: &[Tri]) -> std::collections::BTreeSet<(i32, i32)> {
    let mut cells = std::collections::BTreeSet::new();
    for t in tris {
        let v =
            t.v.map(|p| [f64::from(p[0]) / 10.0, f64::from(p[2]) / 10.0]);
        let area =
            (v[1][0] - v[0][0]) * (v[2][1] - v[0][1]) - (v[2][0] - v[0][0]) * (v[1][1] - v[0][1]);
        if area.abs() < 1e-9 {
            continue;
        }
        let span = |k: usize| {
            let lo = v.iter().map(|p| p[k]).fold(f64::MAX, f64::min).floor() as i32;
            lo..=v.iter().map(|p| p[k]).fold(f64::MIN, f64::max).ceil() as i32
        };
        for a in span(0) {
            for b in span(1) {
                let (px, py) = (f64::from(a) + 0.5, f64::from(b) + 0.5);
                let inside = (0..3).all(|k| {
                    let (q, r) = (v[(k + 1) % 3], v[(k + 2) % 3]);
                    ((r[0] - q[0]) * (py - q[1]) - (r[1] - q[1]) * (px - q[0])) / area >= 0.0
                });
                if inside {
                    cells.insert((a, b));
                }
            }
        }
    }
    cells
}

/// The two factions are told apart from above by the helmet: the outline of the whole head node (the helmet, the head
/// under it and, for Veyran, the neck skirt) as the camera's plan view sees it. Both the same helmet leaves no
/// difference at all; a brim and a skirt must each show.
#[test]
fn the_two_helmets_differ_from_above() {
    let c = Config::shipped();
    let outline = |i: usize| {
        let head = model(&c, &c.figures[i]).lods[0]
            .find("head")
            .unwrap()
            .clone();
        from_above(&head.mesh.tris)
    };
    assert_eq!(
        (c.figures[0].kit.as_str(), c.figures[1].kit.as_str()),
        ("meridian", "veyran")
    );
    let (m, v) = (outline(0), outline(1));
    let only_m = m.difference(&v).count();
    let only_v = v.difference(&m).count();
    let both = m.union(&v).count();
    println!("from above: {only_m} cells only Meridian, {only_v} only Veyran, {both} in all");
    // Measured: 30 cells only Meridian (its brim is 12 mm wider than the Veyran helmet), 153 only Veyran (the neck
    // skirt), 1181 in all, so 15.5 % of the outline differs and most of that is the skirt. With one helmet for both
    // all three counts are 0.
    assert!(only_m >= 10, "the brim: {only_m} of {both}");
    assert!(only_v * 100 >= both * 10, "the skirt: {only_v} of {both}");
    assert!(
        (only_m + only_v) * 100 >= both * 12,
        "{only_m} + {only_v} of {both}"
    );
    // The skirt of the Veyran helmet reaches at least 30 mm further back.
    let back =
        |s: &std::collections::BTreeSet<(i32, i32)>| s.iter().map(|c| c.0).min().unwrap() * 10;
    assert!(back(&m) - back(&v) >= 30, "{} {}", back(&m), back(&v));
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
    let rows = [
        ("node: \"head\"", "node: \"hat\"", "node: `hat`"),
        (
            "only: Some(\"veyran\")",
            "only: Some(\"nobody\")",
            "only: no figure",
        ),
        ("sides: (10, 4, 3)", "sides: (10, 2, 3)", "sides: 2"),
        ("(j: \"hip_l\"", "(j: \"hip\"", "no joint `hip`"),
        ("r: (118, 110)", "r: (0, 110)", ".r: (0, 110)"),
        ("r: (118, 110)", "r: (118, 610)", ".r: (118, 610)"),
        ("mat: \"trousers\"", "mat: \"silk\"", "no material `silk`"),
        (
            "(\"boots\", \"plain\")",
            "(\"boots\", \"rubber\")",
            "materials.boots: `rubber` is no surface",
        ),
        ("side: 256", "side: 4096", "paint.side"),
        ("mask_steps: 8", "mask_steps: 40", "paint.mask_steps"),
        ("strength: 900", "strength: 950", "team.paint.strength"),
        ("grow: (1000,", "grow: (900,", "grow: 900"),
        // The muzzle names a joint; a joint is within 2 m.
        (
            "muzzle: \"tip\"",
            "muzzle: \"nozzle\"",
            "muzzle: no joint `nozzle`",
        ),
        ("\"tip\": (980,", "\"tip\": (9800,", "joints.tip"),
        // The part.
        ("boxy: 600", "boxy: 1600", "parts.nose.boxy: 1600"),
        (
            "sides: (8, 0, 0), up: (1, 0, 0)",
            "sides: (8, 0, 0), up: (0, 0, 0)",
            "parts.canteen.up: no direction",
        ),
        (
            "sides: (10, 0, 0), up: (0, 1, 0)",
            "sides: (10, 0, 0), up: (0, 0, 1)",
            "parts.canister.up: [0, 0, 1] lies along the path",
        ),
        (
            "r: (24, 20), lod: 0",
            "r: (24, 20), lod: 3",
            "parts.nose.rings[0].lod: 3",
        ),
        (
            "d: (5, 130, 0), r: (76, 140)",
            "d: (0, -160, 0), r: (80, 140)",
            "parts.pack.rings[1].d: on the centre of rings[0]",
        ),
        (
            "d: (30, 180, 190), r: (66, 66), lod: 1, mat: \"roll\"",
            "d: (30, 180, 190), r: (66, 66), lod: 0, mat: \"roll\"",
            "parts.roll.rings: 1 at level 1",
        ),
        // The left knee above the hip: the leg goes down, up and down again.
        (
            "(j: \"knee_l\", d: (0, 0, 0)",
            "(j: \"knee_l\", d: (-170, 600, 55)",
            "parts.leg_l.rings[1].d: the path folds back",
        ),
        // The strap as the first files had it: `up` in the plane it bends in.
        (
            "(name: \"strap_l\", node: \"torso\", bones: [\"pelvis\", \"chest\"], sides: (4, 0, 0), up: (0, 0, 1)",
            "(name: \"strap_l\", node: \"torso\", bones: [\"pelvis\", \"chest\"], sides: (4, 0, 0), up: (1, 0, 0)",
            "parts.strap_l.up: the ring frame turns 1",
        ),
        // A ring far from its joint, and one so far that the sum would not fit.
        (
            "d: (112, -52, 0)",
            "d: (112, 9000, 0)",
            "parts.nose.rings[0].d: [112, 9000, 0] puts the ring over 2 m",
        ),
        (
            "d: (112, -52, 0)",
            "d: (112, 2147483000, 0)",
            "parts.nose.rings[0].d: [112, 2147483000, 0] puts the ring over 2 m",
        ),
        (
            "name: \"pouch_r\"",
            "name: \"pouch_l\"",
            "parts: `pouch_l` twice",
        ),
        // The skeleton and the bones a part rides on (WP11.13c).
        (
            "at: \"waist\"",
            "at: \"belly\"",
            "bones.chest.at: no joint `belly`",
        ),
        (
            "at: \"neck\", on: \"chest\"",
            "at: \"neck\", on: \"pelvis\"",
            "bones.head.on: `pelvis`, it hangs on `chest`",
        ),
        (
            "(name: \"hand_l\", at: \"hand_l\", on: \"elbow_l\"),",
            "",
            "bones: [\"root\"",
        ),
        (
            "(name: \"hand_l\", at: \"hand_l\"",
            "(name: \"hand_l\", at: \"elbow_l\"",
            "bones.shoulder_l: two bones of the limb in one place",
        ),
        ("blend_mm: 60", "blend_mm: 0", "blend_mm: 0"),
        (
            "bones: [\"pelvis\", \"chest\"]",
            "bones: [\"pelvis\", \"head\"]",
            "parts.jacket.bones: `head` does not hang on `pelvis`",
        ),
        (
            "bones: [\"ankle_l\"]",
            "bones: []",
            "parts.boot_l.bones: none",
        ),
        (
            "bones: [\"ankle_l\"]",
            "bones: [\"foot\"]",
            "parts.boot_l.bones: no bone `foot`",
        ),
        // The materials and the figures.
        (
            "(\"roll\", \"sandbag\")",
            "(\"pack\", \"sandbag\")",
            "materials: `pack` twice",
        ),
        (
            "(\"team\", \"team\")",
            "(\"team\", \"plain\")",
            "materials.team: the material `team` and the surface `team` go together",
        ),
        (
            "(\"leather\", \"plain\")",
            "(\"leather\", \"team\")",
            "materials.leather: the material `team` and the surface `team` go together",
        ),
        (
            "(\"wood\", \"wood\"), (\"team\", \"team\"),",
            "(\"wood\", \"wood\"),",
            "materials: no `team`",
        ),
        (
            "stem: \"veyran_rifleman\"",
            "stem: \"meridian_rifleman\"",
            "figures: the stem `meridian_rifleman` twice",
        ),
        (
            "kit: \"veyran\"",
            "kit: \"meridian\"",
            "figures: the kit `meridian` twice",
        ),
        (
            "\"gun\": (62, 64, 70), ",
            "",
            "figures.meridian_rifleman.palette: no `gun`",
        ),
        (
            "\"gun\": (58, 60, 66), ",
            "\"gun\": (58, 60, 66), \"silk\": (1, 2, 3), ",
            "figures.veyran_rifleman.palette: `silk` is no material",
        ),
        // The paint.
        (
            "crease_cos_permille: 250",
            "crease_cos_permille: 2500",
            "paint.crease_cos_permille = 2500",
        ),
        (
            "ao_reach_mm: 260",
            "ao_reach_mm: 0",
            "paint.ao_reach_mm = 0",
        ),
        (
            "ao_offset_mm: 12",
            "ao_offset_mm: -1",
            "paint.ao_offset_mm = -1",
        ),
        (
            "ao_offset_mm: 12",
            "ao_offset_mm: 260",
            "paint.ao_offset_mm = 260",
        ),
        (
            "ao_strength: 620",
            "ao_strength: 1620",
            "paint.ao_strength = 1620",
        ),
        ("ground: 880", "ground: 1880", "paint.low.ground = 1880"),
        ("to_mm: 1000", "to_mm: 0", "paint.low.to_mm = 0"),
    ];
    // The number of cases the documents state: these rows and the two written out below.
    assert_eq!(rows.len() + 2, 50);
    for (from, to, says) in rows {
        assert!(INFANTRY_RON.contains(from), "{from}");
        let e = Config::parse(&INFANTRY_RON.replacen(from, to, 1)).expect_err(from);
        assert!(e.contains(says), "{from}: {e}");
    }
    // No figure at all, and more materials than a mesh can number.
    let (a, b) = (
        INFANTRY_RON.find("    figures: [").unwrap(),
        INFANTRY_RON
            .find("    // Material and its surface")
            .unwrap(),
    );
    let none = format!(
        "{}    figures: [],\n{}",
        &INFANTRY_RON[..a],
        &INFANTRY_RON[b..]
    );
    let e = Config::parse(&none).expect_err("no figures");
    assert!(e.contains("figures: none"), "{e}");
    let many: String = (0..250)
        .map(|i| format!("(\"m{i}\", \"plain\"), "))
        .collect();
    let from = "(\"wood\", \"wood\"),";
    assert!(INFANTRY_RON.contains(from));
    let e = Config::parse(&INFANTRY_RON.replacen(from, &format!("{from} {many}"), 1))
        .expect_err("262 materials");
    assert!(e.contains("materials: 262, at most 255"), "{e}");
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
    assert_eq!(
        [a(12), a(13), a(11), a(7), a(10), a(6)],
        [30, 255, 30, 30, 255, 255]
    );
}

#[test]
fn both_files_have_their_pinned_length_and_hash() {
    let found: Vec<_> = MADE
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.len(), fnv1a(bytes)))
        .collect();
    for (name, len, hash) in &found {
        println!("    (\"{name}\", {len}, {hash:#018x}),");
    }
    assert_eq!(found, PINNED);
}

#[test]
fn the_engine_loads_both_and_the_checker_passes_them() {
    let made = &*MADE;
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
        // The engine's loader on the written file: three levels, each with one anchor, `muzzle`, at the joint the data
        // names (millimetres there, metres and the same axes here).
        let m = load_glb_file(&path, &AxisConvention::ENGINE).expect("loads");
        assert_eq!(m.levels.len(), 3);
        let want = Config::shipped().muzzle_at().map(|v| v as f32 / 1000.0);
        assert_eq!(want, [0.98, 1.165, 0.045]);
        for (lod, level) in m.levels.iter().enumerate() {
            let names: Vec<&str> = level.anchors.iter().map(|a| a.name.as_str()).collect();
            assert_eq!(names, ["muzzle"], "{name} L{lod}");
            let a = &level.anchors[0];
            let (mut to_unit, mut parent) = (a.local, a.parent);
            while let Some(i) = parent {
                to_unit = level.parts[i].rest * to_unit;
                parent = level.parts[i].parent;
            }
            let at = to_unit.w_axis;
            for (got, want) in [at.x, at.y, at.z].into_iter().zip(want) {
                assert!((got - want).abs() < 1e-4, "{name} L{lod}: {at:?}");
            }
        }
    }
}
