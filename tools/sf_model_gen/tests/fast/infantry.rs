//! WP11.13a, WP11.13b: the painted soldiers of set v6 (`src/v6/infantry`, `assets/design/infantry_v6.ron`,
//! `docs/rules/infantry_v6.md`), every role of both factions. The measures, the limb widths measured on the mesh, the
//! triangle budgets, the muzzle and what he holds at every level, the team patches from above, the outlines of the
//! helmets and of the roles, the refusal of a bad file, and that the committed files are what the generator writes, pass
//! the checker and load in the engine with the `muzzle` anchor of an armed man where his shot leaves. CPU only.

use std::path::PathBuf;
use std::sync::LazyLock;

use sf_asset_check::class::{Class, budget};
use sf_asset_check::{Checker, Status};
use sf_model_gen::kit::{Lod, Model, P, TEAM, Tri};
use sf_model_gen::v6::infantry::config::{Config, Figure, INFANTRY_RON};
use sf_model_gen::v6::infantry::{all, files, loft, model, ring_corners, spread_mask};
use sf_render::glb::{AxisConvention, load_glb, load_glb_file};

const STEMS: [&str; 15] = [
    "meridian_engineer",
    "meridian_rifleman",
    "meridian_rocket_trooper",
    "meridian_scout",
    "meridian_sniper",
    "neutral_civilian",
    "neutral_technician",
    "veyran_combat_engineer",
    "veyran_demolition_team",
    "veyran_engineer",
    "veyran_heavy_gun_team",
    "veyran_medic",
    "veyran_rifleman",
    "veyran_rocket_trooper",
    "veyran_scout",
];

/// The files by length and FNV-1a hash (the set v5 table of `pins::generator` does not cover set v6). A change of the
/// recipe, the paint or the writer lands here: look at the new pictures first, then copy the printed line.
const PINNED: [(&str, usize, u64); 15] = [
    ("meridian_engineer.glb", 634524, 0xc77016973f7e0acc),
    ("meridian_rifleman.glb", 621176, 0x4ec0aeaee857b3d9),
    ("meridian_rocket_trooper.glb", 650340, 0xe6f09b6c0d45d114),
    ("meridian_scout.glb", 602088, 0x90b742d0596e61ed),
    ("meridian_sniper.glb", 619660, 0x0e45897284d81b4c),
    ("neutral_civilian.glb", 547776, 0x49a2771a80455dea),
    ("neutral_technician.glb", 550496, 0x23b5b95a550259f9),
    ("veyran_combat_engineer.glb", 632440, 0x1abbb2769d37055e),
    ("veyran_demolition_team.glb", 1019360, 0x71539064541b7e15),
    ("veyran_engineer.glb", 615320, 0xff453fecf4c43bc8),
    ("veyran_heavy_gun_team.glb", 1098400, 0xd7359ca04b3eba9f),
    ("veyran_medic.glb", 579804, 0x3b73deb4c81fe36b),
    ("veyran_rifleman.glb", 597024, 0x46087ed0206e6d2f),
    ("veyran_rocket_trooper.glb", 645784, 0x466bd2d013e16ffa),
    ("veyran_scout.glb", 590976, 0xd49818730c740658),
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

/// Every man in the order of [`STEMS`], with the file as his role needs it (what he wears, his arms bent to what he
/// holds): what the generator draws.
pub(crate) fn men() -> Vec<(Figure, Config)> {
    let c = Config::shipped();
    let mut out: Vec<(Figure, Config)> = c
        .figures
        .iter()
        .map(|f| (f.clone(), c.resolved(f).expect("checked")))
        .collect();
    out.sort_by(|a, b| a.0.stem.cmp(&b.0.stem));
    out
}

/// Every man of every file, in that order: a file of two gives two, the second under the name of his own role. What must
/// hold for a man is asked of all of these.
pub(crate) fn everyone() -> Vec<(Figure, Config)> {
    let c = Config::shipped();
    let mut out = Vec::new();
    for (f, _) in men() {
        let crew = c.crew(&f).expect("checked");
        let mate = f.mate.as_ref().map(|m| Figure {
            stem: format!("{} ({})", f.stem, m.role),
            role: m.role.clone(),
            ..f.clone()
        });
        out.extend(std::iter::once(f).chain(mate).zip(crew));
    }
    out
}

/// The part a man holds, by his role; of a medic, whose hands are empty, what tells him.
fn held(f: &Figure) -> &'static str {
    match f.role.as_str() {
        "rifleman" => "rifle",
        "rocket_trooper" => "tube",
        "engineer" => "case",
        "scout" => "pistol",
        "sniper" => "long_rifle",
        "medic" => "aid_pack",
        "combat_engineer" => "carbine",
        "demolition_team" => "charge",
        "heavy_gun_team" => "gun_barrel",
        "civilian" => "suitcase",
        "technician" => "toolbox",
        other => panic!("what does a {other} hold?"),
    }
}

/// The mesh of one part of a man at a level.
fn part_of(c: &Config, name: &str, lod: u8) -> Vec<Tri> {
    let p = c.parts.iter().find(|p| p.name == name).expect(name);
    loft(c, p, Lod(lod)).tris
}

fn bounds(tris: &[Tri]) -> (P, P) {
    let v = || tris.iter().flat_map(|t| t.v);
    (
        [0, 1, 2].map(|k| v().map(|p| p[k]).min().unwrap()),
        [0, 1, 2].map(|k| v().map(|p| p[k]).max().unwrap()),
    )
}

/// The mesh of one part at a level, in the stance of the rifleman.
fn part(name: &str, lod: u8) -> Vec<Tri> {
    part_of(&Config::shipped(), name, lod)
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

/// The top of each man, mm (the tube of a rocket trooper and the drum of an engineer count too).
const HEIGHTS: [i32; 15] = [
    1795, 1795, 1795, 1772, 1768, 1754, 1783, 1792, 1792, 1792, 1792, 1792, 1792, 1792, 1761,
];

#[test]
fn the_rifleman_has_these_measures() {
    let c = Config::shipped();
    // The muzzle is a joint by name, not a second copy of its numbers; an engineer, a medic and a civilian have none.
    let muzzles: Vec<(Option<String>, Option<P>)> = men()
        .into_iter()
        .map(|(_, c)| (c.muzzle.clone(), c.muzzle_at()))
        .collect();
    let at = |j: &str, p: P| (Some(j.to_owned()), Some(p));
    assert_eq!(
        muzzles,
        [
            (None, None),
            at("tip", [980, 1165, 45]),
            at("tube_front", [690, 1505, 250]),
            at("tip", [850, 1372, 92]),
            at("tip", [1290, 1150, 24]),
            (None, None),
            (None, None),
            at("tip", [730, 1196, 76]),
            // The front of the charge in the hands of the first of the pair, and the mouth of the gun: 0.88 m before the
            // middle of the file, where the man himself stands behind it.
            at("tip", [800, 1040, -400]),
            (None, None),
            at("tip", [882, 720, 0]),
            (None, None),
            at("tip", [980, 1165, 45]),
            // At the tip of the warhead, which stands 268 mm out of the tube.
            at("warhead_tip", [958, 1505, 250]),
            at("tip", [850, 1372, 92]),
        ]
    );
    assert_eq!(c.joints["tip"], [980, 1165, 45]);
    assert_eq!(c.grow, (1000, 1050, 1080));
    assert_eq!((c.paint.side, c.paint.mask_steps), (512, 12));
    let m = models();
    assert_eq!(m.iter().map(|m| m.stem.as_str()).collect::<Vec<_>>(), STEMS);
    let height = m
        .iter()
        .map(|m| bounds(&m.lods[0].world_tris()).1[1])
        .collect::<Vec<_>>();
    assert_eq!(height, HEIGHTS);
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
    let mut least = f64::MAX;
    for (f, c) in everyone() {
        for name in ["arm_l", "arm_r", "leg_l", "leg_r"] {
            let p = c.parts.iter().find(|p| p.name == name).unwrap();
            let rings = ring_corners(&c, p, Lod(1));
            assert!(rings.len() >= 2, "{} {name}: drawn at level 1", f.stem);
            // These are the corners the mesh is made of.
            let drawn: std::collections::BTreeSet<P> =
                loft(&c, p, Lod(1)).tris.iter().flat_map(|t| t.v).collect();
            let listed: std::collections::BTreeSet<P> = rings.iter().flatten().copied().collect();
            assert_eq!(drawn, listed, "{} {name}", f.stem);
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
                    assert!(
                        w >= 100.0,
                        "{} {name} stretch {i}: {w:.1} mm through",
                        f.stem
                    );
                }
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
/// part of every man is walked, at all three levels, with his arms where his role has them.
#[test]
fn no_triangle_of_any_part_faces_inward() {
    let mut bad = Vec::new();
    let mut walked = 0;
    let men = everyone();
    let worn = men
        .iter()
        .flat_map(|(f, c)| c.parts.iter().map(move |p| (f, c, p)));
    for (f, c, p) in worn {
        for lod in 0..3u8 {
            let mut edges = std::collections::BTreeMap::<(P, P), usize>::new();
            for t in loft(c, p, Lod(lod)).tris {
                walked += 1;
                for k in 0..3 {
                    *edges.entry((t.v[k], t.v[(k + 1) % 3])).or_default() += 1;
                }
            }
            let twice = edges.values().filter(|n| **n > 1).count();
            if twice > 0 {
                bad.push(format!(
                    "{} {} L{lod}: {twice} edges twice the same way",
                    f.stem, p.name
                ));
            }
        }
    }
    println!("{walked} triangles walked");
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The triangles of every man per level, pinned: a part that gains or loses a cap or a ring shows here by number.
/// Level 1 is over the 250 of before WP11.13a because every end the camera can see into is closed there too.
const TRIANGLES: [[usize; 3]; 15] = [
    [1439, 292, 59],
    [1307, 274, 58],
    [1483, 309, 59],
    [1259, 307, 60],
    [1343, 310, 57],
    [1195, 266, 52],
    [1155, 275, 52],
    [1429, 316, 58],
    [2562, 582, 115],
    [1409, 298, 59],
    [2946, 638, 116],
    [1301, 318, 59],
    [1277, 272, 58],
    [1493, 318, 59],
    [1249, 294, 60],
];

#[test]
fn every_level_is_inside_the_infantry_budget() {
    let counts = models().iter().map(Model::triangles).collect::<Vec<_>>();
    println!("triangles {counts:?}");
    for (m, t) in models().iter().zip(&counts) {
        // The checker's own number: it takes a file for two figures by its `_2` nodes, so the gun team is one too.
        let two = matches!(
            m.stem.as_str(),
            "veyran_demolition_team" | "veyran_heavy_gun_team"
        );
        assert_eq!(m.lods[0].find("head_2").is_some(), two, "{}", m.stem);
        let most = budget(Class::Infantry, two);
        assert!(
            t.iter().zip(most).all(|(t, most)| *t <= most as usize),
            "{}: {t:?} of {most:?}",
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
/// the jacket; none at levels 0 and 2), the Veyran neck skirt, a sheet with one skin, up to 13 at level 0 and 11 at level
/// 1, the lower rim of the Meridian helmet behind the jaw up to 13 at level 0, the crown of the head in the scout's hat up
/// to 21 at level 1, and the right shoulder of the man who holds up a tube, 9 at level 1. The muzzle of the rifle, open at
/// level 2 before WP11.13b-1, is closed: the pack has three sides there, the flat one to the back. So is
/// the pistol since WP11.13b-2: the satchel has three sides there.
/// The hip tops are open on purpose: lids there are hidden but for these cells, and the readability test, which does not
/// know what hides what, would count them as body (12.34 instead of 12.85 on cracked earth).
const OPEN_BY_NAME: [(&str, u8, usize); 7] = [
    ("leg_l", 1, 30),
    ("leg_r", 1, 30),
    ("helmet_m", 0, 16),
    ("head", 1, 24),
    ("arm_r", 1, 11),
    ("skirt_v", 0, 16),
    ("skirt_v", 1, 14),
];

/// No open end shows: from the game's angles the nearest surface of a figure is next to never a back face. The game
/// culls back faces, so a back face that is nearest is a hole the player looks through (the open shoulders of level 1
/// in the files before this test: 43 per mille of the Meridian figure). Every man, the three levels, three pitches
/// around the game's, eight headings each. Two limits per figure, level and pitch: the back-face cells are at most
/// 2 per mille of the figure, and no part has more than 5 of them unless [`OPEN_BY_NAME`] names it.
#[test]
fn no_open_end_shows_to_the_game_camera() {
    let mut bad = Vec::new();
    for (f, c) in everyone() {
        for lod in 0..3u8 {
            let parts = c
                .parts
                .iter()
                .enumerate()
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

/// Everything that rides on the bone `rifle` or on the gear that hangs on it, at a level: the weapon with all that sticks
/// out of it.
fn weapon(c: &Config, lod: u8) -> Vec<Tri> {
    let on_it = |p: &&sf_model_gen::v6::infantry::config::Part| {
        let of = |b: &String| b == "rifle" || c.gear.iter().any(|g| g.name == *b);
        p.bones.iter().all(of)
    };
    let parts = c.parts.iter().filter(on_it);
    parts.flat_map(|p| loft(c, p, Lod(lod)).tris).collect()
}

/// Every armed man has a `muzzle` where his weapon ends, whatever part of it ends there, at every level; an engineer, a
/// medic, a civilian and a technician have none. The Veyran warhead loses its last ring at level 1 and is gone at level 2,
/// where the man is under 12 pixels: there the anchor stands that far before what is drawn, never inside it. So it is with
/// the fuse of the charge at level 2.
#[test]
fn the_muzzle_is_at_the_barrel_tip_at_every_level() {
    for (m, (f, c)) in models().iter().zip(men()) {
        for (lod, root) in m.lods.iter().enumerate() {
            let Some(anchor) = root.find("muzzle") else {
                let unarmed = ["engineer", "medic", "civilian", "technician"];
                assert!(unarmed.contains(&f.role.as_str()), "{}: no muzzle", m.stem);
                continue;
            };
            let at = anchor.at;
            assert_eq!(Some(at), c.muzzle_at());
            let mesh = weapon(&c, lod as u8);
            let tip = bounds(&mesh).1[0];
            let ahead = match (m.stem.as_str(), lod) {
                ("veyran_rocket_trooper", 1) => 28,
                ("veyran_rocket_trooper", 2) => 268,
                ("veyran_demolition_team", 2) => 20,
                _ => 0,
            };
            assert!(
                (at[0] - tip - ahead).abs() <= 10,
                "{} L{lod}: {at:?}, the weapon ends at {tip}",
                m.stem
            );
            // The front end of the barrel lies round it: a tube is wider than a rifle, and right behind the fuse is the
            // whole front of the charge.
            let wide = match f.role.as_str() {
                "rocket_trooper" => 90,
                "heavy_gun_team" => 75,
                "demolition_team" => 180,
                _ => 40,
            };
            let near: Vec<P> = mesh
                .iter()
                .flat_map(|t| t.v)
                .filter(|p| (p[0] - tip).abs() < 20)
                .collect();
            assert!(near.len() >= 3);
            for p in near {
                assert!(
                    (p[1] - at[1]).abs() < wide && (p[2] - at[2]).abs() < wide,
                    "{}: {p:?}",
                    m.stem
                );
            }
        }
    }
}

/// What tells a role is still there at level 2, and as long.
#[test]
fn what_he_holds_is_kept_at_level_two() {
    for (f, c) in men() {
        let far = part_of(&c, held(&f), 2);
        assert!(!far.is_empty(), "{}: empty hands at the far level", f.stem);
        let (near, far) = (bounds(&part_of(&c, held(&f), 0)), bounds(&far));
        // Along the barrel, or across the back for the pack of the medic: with its three corners it is 41 mm less deep.
        let i = if f.role == "medic" { 2 } else { 0 };
        assert!(
            (near.1[i] - far.1[i]).abs() < 20 && (near.0[i] - far.0[i]).abs() < 20,
            "{}: {near:?} {far:?}",
            f.stem
        );
    }
}

/// What a role is told by shows at the start zoom: at level 1 it is at least 0.10 m, two pixels, in two directions.
#[test]
fn nothing_a_role_is_told_by_is_under_two_pixels() {
    let told: [(&str, &[&str]); 13] = [
        ("rocket_trooper", &["tube"]),
        ("engineer", &["drum", "case"]),
        ("scout", &["satchel"]),
        ("sniper", &["hood", "mantle", "cape"]),
        ("medic", &["aid_pack", "aid_lid", "stretcher"]),
        ("combat_engineer", &["reel", "blade"]),
        ("demolition_team", &["charge"]),
        ("demolition_carrier", &["drum", "pole_charge"]),
        ("heavy_gun_team", &["shield", "wheel_l", "wheel_r"]),
        ("heavy_gun_loader", &[]),
        ("civilian", &["coat_l", "coat_r", "flat_cap", "suitcase"]),
        ("technician", &["hard_hat", "toolbox", "drawings"]),
        ("rifleman", &[]),
    ];
    for (f, c) in everyone() {
        let (_, parts) = told
            .iter()
            .find(|(r, _)| *r == f.role)
            .unwrap_or_else(|| panic!("what is a {} told by?", f.role));
        for name in *parts {
            let (lo, hi) = bounds(&part_of(&c, name, 1));
            let mut size = [0, 1, 2].map(|k| hi[k] - lo[k]);
            size.sort_unstable();
            println!("{} {name}: {size:?}", f.stem);
            assert!(size[1] >= 100, "{} {name}: {size:?}", f.stem);
        }
    }
}

/// The emblem of the medic is two level bars, on the lid of his pack and on his bag, in mint and not in red, and nothing
/// else on him has its colour: never a cross. Per part the triangles of the emblem fall into two pieces that touch nowhere,
/// each much wider than high, side by side.
#[test]
fn the_medic_emblem_is_two_bars_and_no_cross() {
    let (f, c) = men()
        .into_iter()
        .find(|(f, _)| f.role == "medic")
        .expect("a medic");
    let mark = c.materials.iter().position(|(n, _)| n == "emblem").unwrap() as u8;
    let [red, green, blue] = f.palette["emblem"];
    assert!(red < green && red < blue, "{:?}", f.palette["emblem"]);
    // The direction the bars lie side by side in: along his back on the lid, up on the bag.
    for (name, side, lods) in [("aid_lid", 0, 2), ("aid_bag", 1, 1)] {
        for lod in 0..lods {
            let mut left: Vec<Tri> = part_of(&c, name, lod)
                .into_iter()
                .filter(|t| t.mat.0 == mark)
                .collect();
            let mut pieces: Vec<Vec<Tri>> = Vec::new();
            while let Some(t) = left.pop() {
                let mut piece = vec![t];
                loop {
                    let corners: Vec<P> = piece.iter().flat_map(|t| t.v).collect();
                    let (on, off): (Vec<Tri>, Vec<Tri>) = left
                        .into_iter()
                        .partition(|t| t.v.iter().any(|v| corners.contains(v)));
                    left = off;
                    if on.is_empty() {
                        break;
                    }
                    piece.extend(on);
                }
                pieces.push(piece);
            }
            assert_eq!(pieces.len(), 2, "{name} L{lod}: two bars");
            let mut boxes: Vec<(P, P)> = pieces.iter().map(|p| bounds(p)).collect();
            boxes.sort_by_key(|b| b.0[side]);
            let long = |b: &(P, P)| b.1[2] - b.0[2];
            for b in &boxes {
                let high = b.1[side] - b.0[side];
                assert!(long(b) > 3 * high, "{name} L{lod}: {b:?} is no bar");
            }
            assert!((long(&boxes[0]) - long(&boxes[1])).abs() < 10, "{boxes:?}");
            assert!(boxes[0].1[side] + 20 < boxes[1].0[side], "{boxes:?}");
        }
    }
    for p in &c.parts {
        let on = (0..3u8).any(|l| loft(&c, p, Lod(l)).tris.iter().any(|t| t.mat.0 == mark));
        assert_eq!(
            on,
            ["aid_lid", "aid_bag"].contains(&p.name.as_str()),
            "{}",
            p.name
        );
    }
}

/// A civilian and a technician belong to nobody: no triangle of theirs is team paint, and the mask of the written image is
/// empty.
#[test]
fn a_neutral_figure_has_no_team_paint() {
    let mut seen = 0;
    for ((name, bytes), m) in MADE.iter().zip(models()) {
        let team = m.materials.iter().position(|x| x.name == TEAM).unwrap() as u8;
        let worn = m
            .lods
            .iter()
            .any(|l| l.world_tris().iter().any(|t| t.mat.0 == team));
        let loaded = load_glb(bytes, &AxisConvention::ENGINE).expect("loads");
        let image = loaded.levels[0]
            .parts
            .iter()
            .find_map(|p| p.mesh.texture.clone())
            .expect("an image");
        let masked = image.rgba().chunks_exact(4).any(|p| p[3] != 255);
        let neutral = name.starts_with("neutral_");
        assert_eq!((worn, masked), (!neutral, !neutral), "{name}");
        seen += usize::from(neutral);
    }
    assert_eq!(seen, 2);
}

/// The helmet band, the shoulder patches and the pack flap: 7 to 12 % of what the camera sees at the two levels shown
/// from the start zoom in, once the strength of the paint is counted. Far away the pack's top and nothing else is team
/// material (the helmet band comes from the image it shares with level 0), so there only a floor holds:
/// 9 is the scout, whose satchel has a lid of 15 cm.
#[test]
fn the_team_mask_shows_from_above() {
    let strength = f64::from(Config::shipped().paint.team.strength) / 1000.0;
    let mut bad = Vec::new();
    for m in models() {
        // No side, no paint: `a_neutral_figure_has_no_team_paint`.
        if m.stem.starts_with("neutral_") {
            continue;
        }
        for lod in 0..3 {
            let share = seen_team_share(&m, lod) * strength;
            println!("{} L{lod}: {share:.1} per mille", m.stem);
            let floor = if lod < 2 { 70.0 } else { 8.0 };
            if !(floor..=120.0).contains(&share) {
                bad.push(format!("{} L{lod}: {share:.1}", m.stem));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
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

/// A role is told by his outline, not by a colour: from the game's angle at level 1, over eight headings, the outlines of
/// any two roles of a faction differ in at least this share of the cells the two cover together. (A rifleman and a
/// rifleman differ in none.)
const OWN_OUTLINE: f64 = 0.20;

#[test]
fn every_role_has_an_outline_of_his_own() {
    let men = men();
    let seen: Vec<Vec<std::collections::BTreeSet<(i64, i64)>>> = models()
        .iter()
        .map(|m| {
            let parts = [(0, m.lods[1].world_tris())];
            (0..8)
                .map(|h| {
                    nearest(&parts, 52.6, f64::from(h) * 45.0 + 20.0)
                        .into_keys()
                        .collect()
                })
                .collect()
        })
        .collect();
    let mut least = f64::MAX;
    for i in 0..men.len() {
        for j in i + 1..men.len() {
            if men[i].0.kit != men[j].0.kit {
                continue;
            }
            let (mut apart, mut all) = (0, 0);
            for (a, b) in seen[i].iter().zip(&seen[j]) {
                apart += a.symmetric_difference(b).count();
                all += a.union(b).count();
            }
            let share = apart as f64 / all as f64;
            println!("{} and {}: {share:.3}", men[i].0.stem, men[j].0.stem);
            least = least.min(share);
        }
    }
    assert!(least >= OWN_OUTLINE, "{least:.3}");
}

/// The tone of a man works on his cloth and pack: in the written files exactly the vertices of the materials `toned`
/// names carry the mark, never his face, boots, weapon or team colour.
#[test]
fn the_tone_marks_cloth_and_pack_and_nothing_else() {
    let everyone = Config::shipped();
    for ((name, bytes), (f, c)) in MADE.iter().zip(men()) {
        let crew = everyone.crew(&f).expect("checked");
        let toned = |t: &Tri| c.paint.toned.contains(&c.materials[usize::from(t.mat.0)].0);
        let m = load_glb(bytes, &AxisConvention::ENGINE).expect("loads");
        let (mut marked, mut plain) = (0, 0);
        for lod in 0..3u8 {
            // Whether a toned and an untoned material touch each place.
            let mut at = std::collections::BTreeMap::<P, (bool, bool)>::new();
            let worn = crew
                .iter()
                .flat_map(|c| c.parts.iter().map(move |p| (c, p)));
            for (c, p) in worn {
                for t in loft(c, p, Lod(lod)).tris {
                    for v in t.v {
                        let e = at.entry(v).or_default();
                        e.0 |= toned(&t);
                        e.1 |= !toned(&t);
                    }
                }
            }
            for part in &m.levels[usize::from(lod)].parts {
                for (v, s) in part.mesh.vertices.iter().zip(&part.mesh.skin) {
                    let has = s.joints[3] == sf_render::skin::TONED;
                    assert_eq!(s.weights[3], 0, "{name}: the mark pulls at nothing");
                    let (yes, no) = at[&v.position.map(|x| (x * 1000.0).round() as i32)];
                    assert!(
                        if has { yes } else { no },
                        "{name} L{lod}: {:?}",
                        v.position
                    );
                    marked += usize::from(has);
                    plain += usize::from(!has);
                }
            }
        }
        println!("{}: {marked} vertices with a tone, {plain} without", f.stem);
        assert!(marked > 300 && plain > 300, "{name}: {marked} {plain}");
    }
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
            ".only: no figure",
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
        ("side: 512", "side: 4096", "paint.side"),
        ("mask_steps: 12", "mask_steps: 40", "paint.mask_steps"),
        ("strength: 900", "strength: 950", "team.paint.strength"),
        ("grow: (1000,", "grow: (900,", "grow: 900"),
        // The muzzle names a joint; a joint is within 2 m.
        (
            "muzzle: Some(\"tip\")",
            "muzzle: Some(\"nozzle\")",
            "roles.rifleman.muzzle: no joint `nozzle`",
        ),
        (
            "muzzle: Some(\"warhead_tip\")",
            "muzzle: Some(\"fuse\")",
            "figures.veyran_rocket_trooper.muzzle: no joint `fuse`",
        ),
        (
            "role: \"engineer\"),",
            "role: \"engineer\", muzzle: Some(\"tip\")),",
            "figures.meridian_engineer.muzzle: the role `engineer` has no weapon",
        ),
        ("\"tip\": (980,", "\"tip\": (9800,", "joints.tip"),
        // Another material, more bones, a second man (WP11.13b-2).
        (
            "swap: { \"team\": \"cloth\" }",
            "swap: { \"team\": \"silk\" }",
            "roles.civilian.swap: no material `silk`",
        ),
        (
            "(name: \"wheels\", at: \"axle\"",
            "(name: \"barrel\", at: \"axle\"",
            "roles.heavy_gun_team.gear: the bone `barrel` twice",
        ),
        (
            "(name: \"wheels\", at: \"axle\"",
            "(name: \"wheels\", at: \"hub\"",
            "roles.heavy_gun_team.gear.wheels.at: no joint `hub`",
        ),
        (
            "at: (330, 0, -400)",
            "at: (330, 10, -400)",
            "figures.veyran_demolition_team.at: [330, 10, -400] must be on the ground",
        ),
        (
            "at: (-330, 0, 400)",
            "at: (-1330, 0, 400)",
            "figures.veyran_demolition_team.mate.at: [-1330, 0, 400] must be on the ground and within 1 m",
        ),
        (
            "late: (1300, 100, 100, 300)",
            "late: (1300, 150, 100, 300)",
            "figures.veyran_demolition_team.mate.late: 150",
        ),
        // The part.
        ("boxy: 350", "boxy: 1350", "parts.boot_l.boxy: 1350"),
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
            "r: (34, 24), lod: 0",
            "r: (34, 24), lod: 3",
            "parts.nose.rings[0].lod: 3",
        ),
        (
            "d: (5, 130, 0), r: (84, 148)",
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
            "(name: \"strap_l\", node: \"torso\", group: \"straps\", bones: [\"pelvis\", \"chest\"], sides: (4, 0, 0), up: (0, 0, 1)",
            "(name: \"strap_l\", node: \"torso\", group: \"straps\", bones: [\"pelvis\", \"chest\"], sides: (4, 0, 0), up: (1, 0, 0)",
            "parts.strap_l.up: the ring frame turns 1",
        ),
        // A ring far from its joint, and one so far that the sum would not fit.
        (
            "d: (104, -50, 0)",
            "d: (104, 9000, 0)",
            "parts.nose.rings[0].d: [104, 9000, 0] puts the ring over 2 m",
        ),
        (
            "d: (104, -50, 0)",
            "d: (104, 2147483000, 0)",
            "parts.nose.rings[0].d: [104, 2147483000, 0] puts the ring over 2 m",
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
            "figures: the rifleman of `meridian` twice",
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
        // Cloth that hangs (WP11.13b-2).
        ("pleats: 110", "pleats: 1100", "parts.cape.pleats: 1100"),
        (
            "ragged_mm: 55",
            "ragged_mm: 550",
            "parts.cape.ragged_mm: 550",
        ),
        (
            "sides: (12, 4, 0), up: (1, 0, 0), boxy: 300",
            "sides: (11, 4, 0), up: (1, 0, 0), boxy: 300",
            "parts.cape.pleats: every other corner",
        ),
        // The roles, the folds, the fingers, the texels and the tone (WP11.13b).
        (
            "kit: \"veyran\"",
            "kit: \"green\"",
            "figures.veyran_rifleman.kit: no palette `green`",
        ),
        (
            "role: \"rifleman\"",
            "role: \"cook\"",
            "figures.meridian_rifleman.role: no role `cook`",
        ),
        (
            "group: \"flap\"",
            "group: \"cape\"",
            "parts.flap.group: no role wears `cape`",
        ),
        (
            "\"pack\", \"flap\", \"roll\"",
            "\"pack\", \"cape\", \"roll\"",
            "parts.flap.group: no role wears `flap`",
        ),
        (
            "wears: [\"hat\", \"webbing\"",
            "wears: [\"hat\", \"cape\", \"webbing\"",
            "roles.scout.wears: no part is of `cape`",
        ),
        (
            "\"grip\": (330, 1505, 250)",
            "\"grip\": (3300, 1505, 250)",
            "roles.rocket_trooper.joints.grip: over 2 m",
        ),
        (
            "at: (480, 1385, 215)",
            "at: (4800, 1385, 215)",
            "roles.rocket_trooper.hand_l: over 2 m",
        ),
        ("step_mm: 16", "step_mm: 0", "paint.folds.step_mm = 0"),
        (
            "depth: 1500, most: 300",
            "depth: 1500, most: 1300",
            "paint.folds.most = 1300",
        ),
        (
            "node: \"arm_l\", from:",
            "node: \"hand\", from:",
            "paint.folds.gathers[0].node: `hand` is no node",
        ),
        (
            "at: \"elbow_l\", to: \"hand_l\"",
            "at: \"elbow\", to: \"hand_l\"",
            "paint.folds.gathers[0].at: no joint `elbow`",
        ),
        (
            "to: \"hand_l\", reach_mm",
            "to: \"shoulder_l\", reach_mm",
            "paint.folds.gathers[0].to: `shoulder_l` twice",
        ),
        (
            "wide_mm: 80",
            "wide_mm: 1",
            "paint.folds.gathers[0].wide_mm = 1",
        ),
        (
            "belt: (node: \"torso\"",
            "belt: (node: \"waist\"",
            "paint.folds.belt.node: `waist` is no node",
        ),
        ("pitch_mm: 25", "pitch_mm: 2", "paint.fingers.pitch_mm = 2"),
        ("line_mm: 6", "line_mm: 26", "paint.fingers.line_mm = 26"),
        ("texel: (body: 2", "texel: (body: 0", "paint.texel.body = 0"),
        (
            "of: [(\"skin\", 1)]",
            "of: [(\"silk\", 1)]",
            "paint.texel.of: no material `silk`",
        ),
        (
            "toned: [\"cloth\"",
            "toned: [\"team\"",
            "paint.toned: the team colour has no tone",
        ),
        (
            "toned: [\"cloth\"",
            "toned: [\"silk\"",
            "paint.toned: no material `silk`",
        ),
        ("gain: 360", "gain: 3600", "paint.marks[0].gain = 3600"),
        ("soft: 800", "soft: 1000", "paint.marks[0].soft = 1000"),
    ];
    // The number of cases the documents state: these rows and the three written out below.
    assert_eq!(rows.len() + 3, 84);
    for (from, to, says) in rows {
        assert!(INFANTRY_RON.contains(from), "{from}");
        let e = Config::parse(&INFANTRY_RON.replacen(from, to, 1)).expect_err(from);
        assert!(e.contains(says), "{from}: {e}");
    }
    // A role nobody has, no figure at all, and more materials than a mesh can number.
    let e = Config::parse(&INFANTRY_RON.replace("role: \"scout\"", "role: \"rocket_trooper\""))
        .expect_err("no scout");
    assert!(e.contains("twice"), "{e}");
    let e =
        Config::parse(&INFANTRY_RON.replace("\"scout\": (", "\"cook\": (")).expect_err("a cook");
    assert!(e.contains("roles.cook: no figure has it"), "{e}");
    let (a, b) = (
        INFANTRY_RON.find("    figures: [").unwrap(),
        INFANTRY_RON.find("    // The colours of a kit;").unwrap(),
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
        .expect_err("271 materials");
    assert!(e.contains("materials: 271, at most 255"), "{e}");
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
fn the_files_have_their_pinned_length_and_hash() {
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
fn the_engine_loads_them_and_the_checker_passes_them() {
    let made = &*MADE;
    assert_eq!(made.len(), STEMS.len());
    let checker = Checker::embedded();
    let mut wrong: Vec<String> = Vec::new();
    for (((name, bytes), stem), (_, own)) in made.iter().zip(STEMS).zip(men()) {
        assert_eq!(*name, format!("{stem}.glb"));
        let path = assets().join("set_v6").join(name);
        assert!(
            std::fs::read(&path).ok().as_deref() == Some(bytes.as_slice()),
            "{name} is out of date: run `cargo run -p sf_model_gen -- --set v6 --only infantry`"
        );
        let r = checker.check_bytes(name, bytes);
        // One warning by name: 60 triangles leave no cable drum on an engineer, no warhead in the Veyran tube, no poles on the
        // stretcher of the medic, no arms on the neutral two and no pole charge on the pair: 0.18 to 0.31 m of their size.
        let rules: Vec<&str> = r.findings.iter().map(|f| f.rule).collect();
        let small = [
            "engineer",
            "veyran_rocket",
            "medic",
            "demolition",
            "neutral",
        ];
        let want = if small.iter().any(|s| name.contains(s)) {
            (Status::Warn, vec!["lod-size"])
        } else {
            (Status::Pass, vec![])
        };
        println!("{name}: {:?} {rules:?}", r.status());
        if (r.status(), rules) != want {
            wrong.push(format!("{name}: {:?} {:#?}", r.status(), r.findings));
        }
        // The engine's loader on the written file: three levels, each with one anchor, `muzzle`, at the joint the data
        // names (millimetres there, metres and the same axes here), and none on a man without a weapon.
        let m = load_glb_file(&path, &AxisConvention::ENGINE).expect("loads");
        assert_eq!(m.levels.len(), 3);
        let want = own.muzzle_at().map(|at| at.map(|v| v as f32 / 1000.0));
        for (lod, level) in m.levels.iter().enumerate() {
            let names: Vec<&str> = level.anchors.iter().map(|a| a.name.as_str()).collect();
            let Some(want) = want else {
                assert!(names.is_empty(), "{name} L{lod}: {names:?}");
                continue;
            };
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
    assert!(wrong.is_empty(), "{wrong:#?}");
}
