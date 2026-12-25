//! The texture painter (WP11.12a): the config, the proof tank (the Meridian heavy tank of set v5
//! geometry, painted), and the rules of the charts and the paint that the owner's look depends on.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use sf_asset_check::{Checker, Status};
use sf_model_gen::kit::{Mesh, Model, Node};
use sf_model_gen::paint::charts::{self, dominant, normal};
use sf_model_gen::paint::{Config, Painted, Painter, paint};
use sf_model_gen::units::meridian_heavy_tank;

const PNG_NAME: &str = "meridian_heavy_tank_painted.png";

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn committed_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/source/vehicles_rust")
}

fn tank() -> &'static Model {
    static M: OnceLock<Model> = OnceLock::new();
    M.get_or_init(meridian_heavy_tank)
}

/// One painted tank shared by the tests (a run takes a few seconds).
fn painted() -> &'static Painted {
    static P: OnceLock<Painted> = OnceLock::new();
    P.get_or_init(|| paint(tank(), &Config::shipped()))
}

// ---- The config -----------------------------------------------------------------------------

/// Every shipped number, as literals (a change in the RON file fails here and the doc changes with it).
#[test]
fn the_shipped_config_is_pinned() {
    use sf_model_gen::paint::config::*;
    let want = Config {
        side: 512,
        gutter: 2,
        hidden_patch: 6,
        dilate_steps: 4,
        hidden_colour: [24, 22, 20],
        seed: 11,
        noise: true,
        split: None,
        layer: Layer {
            pad_mm: 40,
            union_permille: 1300,
            union_slack_mm2: 250_000,
        },
        hide_inner_z_mm: 900,
        hide_inner_node: "hull".into(),
        hide_inner_top_mm: None,
        load_texel: 2,
        factions: vec![
            FactionLook {
                prefix: "meridian".into(),
                camo_base: [148, 138, 100],
                camo_tones: [[0, 0, 0], [-34, -26, -20], [26, -2, -12]],
                grade: Grade {
                    value: 920,
                    saturation: 780,
                },
            },
            FactionLook {
                prefix: "veyran".into(),
                camo_base: [114, 126, 134],
                camo_tones: [[0, 0, 0], [-28, -26, -22], [22, 12, 2]],
                grade: Grade {
                    value: 920,
                    saturation: 780,
                },
            },
            FactionLook {
                prefix: "neutral".into(),
                camo_base: [122, 124, 104],
                camo_tones: [[0, 0, 0], [-32, -28, -22], [26, 10, -8]],
                grade: Grade {
                    value: 900,
                    saturation: 700,
                },
            },
        ],
        models: [
            ("heavy_tank", 512, Some(900), None),
            ("light_tank", 512, Some(760), None),
            ("harvester", 512, Some(940), None),
            ("siege_artillery", 512, Some(860), Some(40)),
            ("amphibious_transport", 512, None, None),
            ("light_transport", 512, None, None),
            ("repair_truck", 512, None, None),
            ("transport_truck", 512, None, None),
            ("supply_truck", 512, None, None),
            ("gunboat", 1024, None, Some(0)),
            ("ferry", 1024, None, None),
        ]
        .into_iter()
        .map(|(role, side, hide_inner_z_mm, team_grow_mm)| ModelRule {
            role: role.into(),
            side,
            hide_inner_z_mm,
            hide_inner_top_mm: (role == "harvester").then_some(1250),
            team_grow_mm,
        })
        .collect(),
        team: Team {
            min_ny: 300,
            grey: [220, 220, 220],
            side_slot: "paint2".into(),
            grow_mm: 65,
            light_floor: 920,
        },
        grade: Grade {
            value: 920,
            saturation: 780,
        },
        camo: Camo {
            slots: vec!["paint".into()],
            base: [148, 138, 100],
            cell_mm: 1500,
            stretch_x: 1600,
            warp_mm: 450,
            warp_cell_mm: 1100,
            split_low: 380,
            split_high: 700,
            blend: 70,
            tones: [[0, 0, 0], [-34, -26, -20], [26, -2, -12]],
        },
        paint2: Cell {
            cell_mm: 900,
            amount: 60,
        },
        drift: Cell {
            cell_mm: 2600,
            amount: 90,
        },
        grain: Cell {
            cell_mm: 140,
            amount: 45,
        },
        streak: Streak {
            cell_xz_mm: 70,
            cell_y_mm: 1100,
            max_ny: 600,
            from: 500,
            ramp: 200,
            strength: 430,
        },
        drip: Drip {
            radius_mm: 900,
            length_mm: 1500,
            strength: 650,
            colour: [30, 26, 20],
            cell_xz_mm: 55,
            from: 450,
        },
        grime: Grime {
            cell_mm: 800,
            octaves: 4,
            warp_mm: 420,
            warp_cell_mm: 600,
            from: 400,
            ramp: 450,
            strength: 420,
            colour: [36, 31, 23],
            vertical_boost: 600,
            fine_cell_mm: 80,
            fine_amount: 140,
        },
        hatch_stain: HatchStain {
            radius_mm: 520,
            strength: 450,
            colour: [34, 30, 24],
            min_ny: 300,
            lid_min_ny: 700,
            min_edge_mm: 100,
            group_mm: 300,
        },
        chip: Chip {
            width_mm: 60,
            hard_cos: 850,
            cell_mm: 70,
            from: 380,
            colour: [150, 106, 70],
            steel: [172, 168, 156],
            steel_from: 740,
            gate: 200,
            strength: 800,
        },
        dust: Dust {
            up_from: 250,
            floor: 400,
            strength: 280,
            colour: [150, 132, 98],
            cell_mm: 300,
        },
        mud: Mud {
            height_mm: 800,
            ragged_mm: 260,
            strength: 800,
            rubber_boost: 380,
            colour: [66, 52, 36],
            cell_mm: 160,
        },
        soot: Soot {
            floor: 500,
            anchors: vec![("muzzle".into(), 560), ("fx_smoke".into(), 380)],
            strength: 760,
            colour: [26, 24, 22],
        },
        ao: Ao {
            reach_mm: 1400,
            offset_mm: 12,
            gain: 1900,
            floor: 360,
            cavity_reach_mm: 160,
            cavity_strength: 450,
        },
        underside: 260,
        vehicle: None,
        burnt: None,
    };
    assert_eq!(Config::shipped(), want);
}

#[test]
fn a_config_out_of_range_is_refused_with_the_field_named() {
    let ron = sf_model_gen::paint::config::PAINT_RON;
    let bad = |from: &str, to: &str| -> String {
        assert!(ron.contains(from), "{from}");
        Config::parse(&ron.replacen(from, to, 1)).expect_err(to)
    };
    assert!(bad("side: 512", "side: 500").contains("side"));
    assert!(bad("gutter: 2", "gutter: 0").contains("gutter"));
    assert!(bad("split_low: 380", "split_low: 800").contains("split_low"));
    assert!(bad("slots: [\"paint\"]", "slots: [\"glass\"]").contains("camo.slots"));
    assert!(bad("side_slot: \"paint2\"", "side_slot: \"x\"").contains("team.side_slot"));
    assert!(bad("floor: 360", "floor: 1200").contains("ao.floor"));
    assert!(bad("cavity_reach_mm: 160", "cavity_reach_mm: 2000").contains("cavity_reach_mm"));
    assert!(bad("hard_cos: 850", "hard_cos: 1200").contains("chip.hard_cos"));
    assert!(bad("        tones: ((0, 0, 0)", "        tones: ((0, 0, 200)").contains("camo.tones"));
    // WP11.12b: the per-faction and per-kind tables.
    assert!(
        bad(
            "camo_tones: ((0, 0, 0), (-28",
            "camo_tones: ((0, 0, 200), (-28"
        )
        .contains("factions.camo_tones")
    );
    assert!(bad("prefix: \"veyran\"", "prefix: \"\"").contains("factions"));
    assert!(bad("side: 1024", "side: 1000").contains("models.side"));
    assert!(bad("load_texel: 2", "load_texel: 9").contains("load_texel"));
    assert!(bad("Some(1250)", "Some(-1)").contains("models.hide_inner_top_mm"));
    assert!(bad("Some(900)", "Some(99999)").contains("models.hide_inner_z_mm"));
    assert!(bad("Some(40)", "Some(900)").contains("models.team_grow_mm"));
    assert!(bad("grow_mm: 65", "grow_mm: 900").contains("team.grow_mm"));
    assert!(bad("light_floor: 920", "light_floor: 1200").contains("team.light_floor"));
    assert!(bad("value: 920", "value: 5000").contains("grade.value"));
    assert!(bad("octaves: 4", "octaves: 0").contains("grime.octaves"));
    assert!(bad("fine_amount: 140", "fine_amount: 1400").contains("grime.fine_amount"));
    assert!(bad("length_mm: 1500", "length_mm: 5").contains("drip.length_mm"));
    // An unknown field is refused too.
    assert!(Config::parse(&ron.replacen("underside: 260,", "underside: 260, sun: 1,", 1)).is_err());
}

// ---- The proof tank -------------------------------------------------------------------------

/// The committed GLB, its PNG and their FNV-1a 64 pins: written by `cargo run -p sf_model_gen --
/// --painted` and checked here on every CI system (the bytes are integer and fixed-step maths).
const GLB_LEN: usize = 489_696;
const GLB_FNV: u64 = 0xd147_3db3_8fd4_2a27;
const PNG_LEN: usize = 222_604;
const PNG_FNV: u64 = 0x2e24_1219_0568_a6ee;

#[test]
fn two_runs_give_the_same_bytes_and_the_files_are_pinned() {
    let a = painted();
    let b = paint(tank(), &Config::shipped());
    // The way the generator paints it (through the kind's rule) is the same file.
    let c = paint(tank(), &Config::shipped().for_model("meridian_heavy_tank"));
    assert!(a.glb == c.glb, "for_model changes the proof tank");
    assert!(a.glb == b.glb, "two runs differ (glb)");
    assert!(a.png == b.png, "two runs differ (png)");
    println!(
        "glb {} {:#018x} png {} {:#018x}",
        a.glb.len(),
        fnv1a(&a.glb),
        a.png.len(),
        fnv1a(&a.png)
    );
    assert_eq!((a.glb.len(), fnv1a(&a.glb)), (GLB_LEN, GLB_FNV), "the glb");
    assert_eq!((a.png.len(), fnv1a(&a.png)), (PNG_LEN, PNG_FNV), "the png");
}

#[test]
fn the_committed_files_are_what_a_fresh_run_writes() {
    let p = painted();
    let glb = std::fs::read(committed_dir().join("meridian_heavy_tank_painted.glb"))
        .expect("the painted tank is committed");
    let png = std::fs::read(committed_dir().join(PNG_NAME)).expect("the atlas is committed");
    assert!(
        glb == p.glb,
        "out of date: cargo run -p sf_model_gen -- --painted"
    );
    assert!(
        png == p.png,
        "out of date: cargo run -p sf_model_gen -- --painted"
    );
}

#[test]
fn the_proof_tank_has_the_measured_numbers() {
    let s = &painted().stats;
    assert_eq!(s.triangles, vec![1936, 476, 132]);
    assert_eq!(s.side, 512);
    // 99,801 in round 1: the rasteriser stopped a chart taller than it is wide at the chart's width.
    assert_eq!(s.covered_texels, 103_251);
    // The mask grown by 65 mm round the stripes: 17.7 % of the LOD0 texels (checker: 17.7 % visible).
    assert!((0.17..=0.18).contains(&s.team_share), "{}", s.team_share);
    println!("{s:#?}");
}

/// The texels some UV triangle of some level covers, from the engine's own loader (not from the
/// painter's rasteriser), grown by one texel as the vehicle spike test does.
fn covered_by_loader(bytes: &[u8], side: usize) -> (Vec<bool>, sf_render::glb::LoadedModel) {
    use sf_render::glb::{AxisConvention, load_glb};
    let m = load_glb(bytes, &AxisConvention::ENGINE).expect("the engine loads the painted tank");
    let mut cov = vec![false; side * side];
    let s = side as f64;
    for level in &m.levels {
        for part in &level.parts {
            let mesh = &part.mesh;
            for tri in mesh.indices.chunks_exact(3) {
                let p = [tri[0], tri[1], tri[2]].map(|i| {
                    let uv = mesh.uvs[i as usize];
                    (f64::from(uv[0]) * s, f64::from(uv[1]) * s)
                });
                let area =
                    (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
                if area.abs() < 1e-9 {
                    continue;
                }
                let lo = |f: fn(&(f64, f64)) -> f64| p.iter().map(f).fold(f64::MAX, f64::min);
                let hi = |f: fn(&(f64, f64)) -> f64| p.iter().map(f).fold(f64::MIN, f64::max);
                let (x0, x1) = (
                    lo(|q| q.0).floor().max(0.0) as usize,
                    (hi(|q| q.0).ceil() as usize).min(side - 1),
                );
                let (y0, y1) = (
                    lo(|q| q.1).floor().max(0.0) as usize,
                    (hi(|q| q.1).ceil() as usize).min(side - 1),
                );
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let (cx, cy) = (x as f64 + 0.5, y as f64 + 0.5);
                        let e = |a: (f64, f64), b: (f64, f64)| {
                            (b.0 - a.0) * (cy - a.1) - (b.1 - a.1) * (cx - a.0)
                        };
                        let w = [e(p[1], p[2]), e(p[2], p[0]), e(p[0], p[1])];
                        let sign = area.signum();
                        if w.iter().all(|v| v * sign >= -1e-3 * area.abs().sqrt()) {
                            cov[y * side + x] = true;
                        }
                    }
                }
            }
        }
    }
    let mut grown = cov.clone();
    for y in 0..side {
        for x in 0..side {
            if cov[y * side + x] {
                for dy in y.saturating_sub(1)..=(y + 1).min(side - 1) {
                    for dx in x.saturating_sub(1)..=(x + 1).min(side - 1) {
                        grown[dy * side + dx] = true;
                    }
                }
            }
        }
    }
    (grown, m)
}

#[test]
fn no_texel_outside_the_charts_has_alpha_below_255() {
    let p = painted();
    let (cov, _) = covered_by_loader(&p.glb, 512);
    let outside: Vec<usize> = (0..512 * 512).filter(|&i| !cov[i]).collect();
    assert!(outside.len() > 512 * 512 / 10, "{}", outside.len());
    let bad = outside
        .iter()
        .filter(|&&i| p.rgba[i * 4 + 3] != 255)
        .count();
    assert_eq!(
        bad, 0,
        "{bad} texels outside the charts have alpha below 255"
    );
    // The painter's own idea of the charts agrees with the loader's: every texel it painted lies in the loader's.
    let strays = (0..512 * 512).filter(|&i| p.covered[i] && !cov[i]).count();
    assert_eq!(strays, 0);
    // And the mips the 45 px game view samples hold the mask only where the bands are.
    let png_mask = |i: usize| p.rgba[i * 4 + 3] < 128;
    let team = (0..512 * 512).filter(|&i| png_mask(i)).count();
    assert!(team > 0 && team * 4 < 512 * 512);
}

#[test]
fn the_engine_loads_one_shared_512_texture_with_a_team_mask_and_counts_it_once() {
    let p = painted();
    let (_, m) = covered_by_loader(&p.glb, 512);
    assert_eq!(m.levels.len(), 3);
    let first = m.levels[0].parts[0].mesh.texture.clone().expect("textured");
    assert_eq!((first.width(), first.height()), (512, 512));
    assert!(first.has_mask(), "the team mask");
    let meshes: Vec<_> = m
        .levels
        .iter()
        .flat_map(|l| l.parts.iter().map(|p| p.mesh.clone()))
        .collect();
    for mesh in &meshes {
        assert_eq!(mesh.texture.as_deref(), Some(&*first), "one image for all");
    }
    // The 512 px image with its full mip chain, once: the same bytes as the Blender tank.
    assert_eq!(sf_render::texture::texture_bytes(&meshes), 1_398_100);
    let names: Vec<&str> = m.levels[0].parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["hull", "turret", "barrel"]);
}

#[test]
fn the_checker_passes_a_fresh_run_with_no_finding() {
    let r = Checker::embedded().check_bytes("meridian_heavy_tank_painted.glb", &painted().glb);
    assert_eq!(r.status(), Status::Pass, "{:#?}", r.findings);
    assert!(r.findings.is_empty(), "{:#?}", r.findings);
}

// ---- Charts ---------------------------------------------------------------------------------

#[test]
fn a_piece_has_the_same_charts_in_every_level() {
    let pt = Painter::new(tank(), &Config::shipped());
    let name = |lod: usize, tri: usize| {
        pt.levels[lod].nodes[pt.levels[lod].tris[tri].node]
            .name
            .clone()
    };
    let mut lod0: std::collections::BTreeSet<usize> = Default::default();
    for (i, c) in pt.atlas.chart_of[0].iter().enumerate() {
        if let Some(c) = c {
            assert_eq!(pt.atlas.charts[*c].node, name(0, i));
            lod0.insert(*c);
        }
    }
    for lod in 1..3 {
        let mut shared = 0;
        let mut total = 0;
        for (i, c) in pt.atlas.chart_of[lod].iter().enumerate() {
            let Some(c) = c else { continue };
            let ch = &pt.atlas.charts[*c];
            // The chart is of the same piece and looks the same way as the triangle does.
            assert_eq!(ch.node, name(lod, i), "LOD{lod} tri {i}");
            let (axis, sign) = dominant(normal(&pt.levels[lod].tris[i].v));
            assert_eq!((ch.axis, ch.sign), (axis, sign), "LOD{lod} tri {i}");
            total += 1;
            shared += usize::from(lod0.contains(c));
        }
        // Every triangle of a coarser level sits in a chart LOD0 has (the packer makes no chart of
        // its own for a coarser level unless LOD0 has none of that direction).
        assert!(shared * 100 >= total * 99, "LOD{lod}: {shared} of {total}");
    }
}

#[test]
fn undersides_and_inner_track_faces_have_no_chart() {
    let pt = Painter::new(tank(), &Config::shipped());
    for (lod, level) in pt.levels.iter().enumerate() {
        for (i, t) in level.tris.iter().enumerate() {
            let n = normal(&t.v);
            if n == [0, 0, 0] {
                continue;
            }
            let (axis, sign) = dominant(n);
            if axis == 1 && sign < 0 {
                assert!(pt.atlas.chart_of[lod][i].is_none(), "LOD{lod} tri {i}");
            }
        }
    }
    assert!(pt.atlas.chart_of[0].iter().any(Option::is_none));
    assert!(pt.atlas.chart_of[0].iter().any(Option::is_some));
}

#[test]
fn charts_do_not_overlap_in_the_image() {
    let pt = Painter::new(tank(), &Config::shipped());
    let c = &pt.atlas.charts;
    for (i, a) in c.iter().enumerate() {
        assert!(a.x + a.w <= 512 && a.y + a.h <= 512);
        for b in &c[i + 1..] {
            let apart =
                a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
            assert!(apart, "{} and {} overlap", a.node, b.node);
        }
        // Nothing reaches into the hidden patch in the corner.
        let hp = 512 - 7;
        assert!(!(a.x + a.w > hp && a.y + a.h > hp));
    }
}

/// Where two triangles of different charts share an edge and their faces differ by less than 45 degrees
/// (the quads of a turned part and the bevels of a box, split between two charts by their dominant axis), the points of the
/// edge get nearly the same colour from either side: the colour is a function of the position, not of
/// the chart. The faces differ in their normals and so in the occlusion rays and the dust.
#[test]
fn a_seam_between_two_charts_has_the_same_colour_from_both_sides() {
    let pt = Painter::new(tank(), &Config::shipped());
    let level = &pt.levels[0];
    let mut edges: std::collections::BTreeMap<_, Vec<usize>> = Default::default();
    for (i, t) in level.tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let (mut pairs, mut smooth_pairs, mut worst, mut sum) = (0, 0, 0i32, 0i64);
    let mut worst_smooth = 0i32;
    for ((a, b), tris) in &edges {
        let [i, j] = tris[..] else { continue };
        let (Some(ci), Some(cj)) = (pt.atlas.chart_of[0][i], pt.atlas.chart_of[0][j]) else {
            continue;
        };
        let (ni, nj) = (pt.infos[0][i].n, pt.infos[0][j].n);
        let cos: i32 = (0..3).map(|k| ni[k] * nj[k]).sum::<i32>() / 1000;
        if ci == cj || cos < 700 || level.tris[i].mat != level.tris[j].mat {
            continue;
        }
        let smooth = cos >= 910;
        for f in [1, 2, 3] {
            let at = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * f / 4);
            let (x, y) = (pt.colour_at(0, i, at), pt.colour_at(0, j, at));
            let d = (0..4)
                .map(|k| (i32::from(x[k]) - i32::from(y[k])).abs())
                .max()
                .unwrap();
            worst = worst.max(d);
            if smooth {
                worst_smooth = worst_smooth.max(d);
            }
            sum += i64::from(d);
        }
        pairs += 1;
        smooth_pairs += usize::from(smooth);
    }
    println!(
        "seam pairs {pairs} ({smooth_pairs} smooth), worst {worst} (smooth {worst_smooth}), mean {}",
        sum as f64 / (pairs * 3).max(1) as f64
    );
    assert!(smooth_pairs >= 3, "{smooth_pairs} smooth seams");
    assert!(
        worst_smooth <= SEAM_SMOOTH_BOUND,
        "smooth worst {worst_smooth}"
    );
    assert!(pairs >= 10, "{pairs} seams to judge");
    assert!(worst <= SEAM_BOUND, "worst {worst}");
    assert!(sum as f64 / (pairs as f64 * 3.0) <= SEAM_MEAN);
}

/// Measured on the proof tank: 135 seams, 40 of them smooth; worst 29 (smooth) and 89, mean 8.0
/// (round 1: 22, 68, 7.5). The rise is the dirtier vertical faces: the grime and the streaks key on the
/// normal, and the worst pairs are a vertical wall against a 45 degree slope (normals (0,0,-1) and
/// (0,.7,-.7)), which differ by design; a chart-coordinate dependence would show on flat faces too.
const SEAM_SMOOTH_BOUND: i32 = 32;
const SEAM_BOUND: i32 = 100;
const SEAM_MEAN: f64 = 10.0;

// ---- No light direction ---------------------------------------------------------------------

fn turned(n: &Node) -> Node {
    Node {
        name: n.name.clone(),
        at: [n.at[2], n.at[1], -n.at[0]],
        mesh: Mesh {
            tris: n.mesh.clone().turned_y(1).tris,
        },
        children: n.children.iter().map(turned).collect(),
    }
}

/// A quarter turn about the vertical axis, nodes and triangles in the same order.
fn quarter_turned(m: &Model) -> Model {
    Model {
        stem: m.stem.clone(),
        materials: m.materials.clone(),
        lods: m.lods.iter().map(turned).collect(),
    }
}

#[test]
fn rotating_the_model_about_the_vertical_axis_gives_the_same_colours() {
    let cfg = Config::shipped().without_noise();
    let a = Painter::new(tank(), &cfg);
    let turned_model = quarter_turned(tank());
    let b = Painter::new(&turned_model, &cfg);
    let (mut n, mut worst, mut off) = (0, 0i32, 0);
    for (i, t) in a.levels[0].tris.iter().enumerate() {
        let c = [0, 1, 2].map(|k| t.v.iter().map(|p| p[k]).sum::<i32>() / 3);
        let rc = [c[2], c[1], -c[0]];
        // The triangle sits at the rotated place (same index).
        let tb = &b.levels[0].tris[i];
        let cb = [0, 1, 2].map(|k| tb.v.iter().map(|p| p[k]).sum::<i32>() / 3);
        assert_eq!(cb, rc);
        let (x, y) = (a.colour_at(0, i, c), b.colour_at(0, i, rc));
        let d = (0..4)
            .map(|k| (i32::from(x[k]) - i32::from(y[k])).abs())
            .max()
            .unwrap();
        worst = worst.max(d);
        off += i32::from(d > 2);
        n += 1;
    }
    println!("rotation: {n} points, worst {worst}, over 2: {off}");
    assert!(n > 1500);
    assert!(
        off * 100 <= n,
        "{off} of {n} points differ by more than 2 levels"
    );
    assert!(worst <= ROTATION_BOUND, "worst {worst}");
}

/// Measured: worst 7 levels, 9 of 1,936 points over 2 (rays that graze an edge differ in the last bit).
const ROTATION_BOUND: i32 = 10;

/// A box: the four sides get the same average colour, so no side is lit by a baked sun.
#[test]
fn the_four_sides_of_a_box_are_equally_bright() {
    use sf_model_gen::kit::{Material, cuboid};
    let mats = vec![
        Material {
            name: "paint".into(),
            srgb: [178, 160, 136],
        },
        Material {
            name: "paint2".into(),
            srgb: [94, 88, 56],
        },
        Material {
            name: "team".into(),
            srgb: [128, 128, 128],
        },
        Material {
            name: "metal".into(),
            srgb: [60, 57, 50],
        },
        Material {
            name: "rubber".into(),
            srgb: [46, 44, 40],
        },
        Material {
            name: "accent".into(),
            srgb: [62, 74, 82],
        },
    ];
    let m = Model::new("box", mats, |_| {
        vec![Node::part(
            "hull",
            [0, 0, 0],
            cuboid(
                [-1000, 800, -1000],
                [1000, 2800, 1000],
                sf_model_gen::palette::slot::PAINT,
            ),
        )]
    });
    let cfg = Config::shipped().without_noise();
    let p = Painter::new(&m, &cfg);
    let mut sums = [(0i64, 0i64); 4];
    for (i, t) in p.levels[0].tris.iter().enumerate() {
        let n = normal(&t.v);
        let (axis, sign) = dominant(n);
        // The flat faces only: the bevel strips split between two sides by a tie, and a bevel near a
        // hard edge is chipped, which the other side's bevels are not (measured: 5 apart with them).
        if axis == 1 || charts::unit_pm(n)[usize::from(axis)].abs() < 999 {
            continue;
        }
        let side = usize::from(axis == 2) * 2 + usize::from(sign > 0);
        let c = [0, 1, 2].map(|k| t.v.iter().map(|q| q[k]).sum::<i32>() / 3);
        let px = p.colour_at(0, i, c);
        sums[side].0 += i64::from(px[0]) + i64::from(px[1]) + i64::from(px[2]);
        sums[side].1 += 1;
    }
    let mean: Vec<i64> = sums.iter().map(|s| s.0 / s.1.max(1)).collect();
    assert!(mean.iter().all(|&v| v > 100), "{mean:?}");
    let (lo, hi) = (mean.iter().min().unwrap(), mean.iter().max().unwrap());
    assert!(hi - lo <= 3, "{mean:?}");
}

#[test]
fn charts_pick_the_dominant_axis() {
    assert_eq!(dominant([0, 5, 0]), (1, 1));
    assert_eq!(dominant([0, -5, 0]), (1, -1));
    assert_eq!(dominant([-7, 3, 2]), (0, -1));
    assert_eq!(dominant([1, 1, 1]), (0, 1));
    assert_eq!(dominant([0, 4, 4]), (1, 1));
    // Seen from outside, up is up on the sides, and the top has +X to the right and +Z down.
    assert_eq!(charts::project(2, 1, [100, 700, 5]), [100, -700]);
    assert_eq!(charts::project(2, -1, [100, 700, 5]), [-100, -700]);
    assert_eq!(charts::project(0, 1, [5, 700, 300]), [-300, -700]);
    assert_eq!(charts::project(1, 1, [100, 700, 300]), [100, 300]);
}

// ---- The layers ------------------------------------------------------------------------------

fn materials() -> Vec<sf_model_gen::kit::Material> {
    use sf_model_gen::kit::Material;
    let m = |name: &str, srgb: [u8; 3]| Material {
        name: name.into(),
        srgb,
    };
    vec![
        m("paint", [178, 160, 136]),
        m("paint2", [94, 88, 56]),
        m("team", [128, 128, 128]),
        m("metal", [60, 57, 50]),
        m("rubber", [46, 44, 40]),
        m("accent", [62, 74, 82]),
    ]
}

/// One big box standing on the ground (2 m high, 12 m long) in the first paint.
fn plinth() -> Model {
    Model::new("plinth", materials(), |_| {
        vec![Node::part(
            "hull",
            [0, 0, 0],
            sf_model_gen::kit::cuboid(
                [-6000, 0, -1000],
                [6000, 2000, 1000],
                sf_model_gen::palette::slot::PAINT,
            ),
        )]
    })
}

/// The first LOD0 triangle that faces exactly along the given axis and sign (not a bevel).
fn tri_facing(p: &Painter, axis: u8, sign: i8) -> usize {
    (0..p.levels[0].tris.len())
        .find(|&i| i32::from(sign) * p.infos[0][i].n[usize::from(axis)] >= 999)
        .expect("a triangle that way")
}

fn lum(c: [u8; 4]) -> i32 {
    (i32::from(c[0]) * 3 + i32::from(c[1]) * 6 + i32::from(c[2])) / 10
}

#[test]
fn dust_is_lighter_on_faces_that_point_up() {
    let on = Painter::new(&plinth(), &Config::shipped().without_noise());
    let mut cfg = Config::shipped().without_noise();
    cfg.dust.strength = 0;
    let off = Painter::new(&plinth(), &cfg);
    let (top, side) = (tri_facing(&on, 1, 1), tri_facing(&on, 2, 1));
    // Both far above the mud band, in the open.
    let (up, up0) = (
        on.colour_at(0, top, [0, 2000, 0]),
        off.colour_at(0, top, [0, 2000, 0]),
    );
    let (wall, wall0) = (
        on.colour_at(0, side, [0, 1500, 1000]),
        off.colour_at(0, side, [0, 1500, 1000]),
    );
    assert!(
        lum(up) >= lum(up0) + 3,
        "dust on the roof: {up:?} vs {up0:?}"
    );
    assert_eq!(wall, wall0, "no dust on a wall");
}

#[test]
fn the_mud_band_runs_from_the_ground_up_to_800_mm() {
    let p = Painter::new(&plinth(), &Config::shipped().without_noise());
    let side = tri_facing(&p, 2, 1);
    let at = |y: i32| p.colour_at(0, side, [0, y, 1000]);
    let (ground, mid, edge, above, high) = (at(20), at(400), at(780), at(850), at(1800));
    assert!(lum(ground) + 30 <= lum(high), "{ground:?} vs {high:?}");
    assert!(
        lum(ground) < lum(mid) && lum(mid) < lum(edge),
        "darkest at the ground"
    );
    // Above the band nothing changes with the height.
    assert!((lum(above) - lum(high)).abs() <= 2, "{above:?} {high:?}");
}

#[test]
fn chipped_paint_shows_on_a_convex_hard_edge_and_not_away_from_it() {
    let cfg = Config::shipped().without_noise();
    let mut off = cfg.clone();
    off.chip.strength = 0;
    let (a, b) = (Painter::new(&plinth(), &cfg), Painter::new(&plinth(), &off));
    // A triangle with a convex hard edge: its own edge point is chipped, a point 400 mm in is not.
    let i = (0..a.infos[0].len())
        .find(|&i| !a.infos[0][i].hard.is_empty() && a.infos[0][i].n[1].abs() < 300)
        .expect("a bevelled box has hard edges");
    let [e0, e1] = a.infos[0][i].hard[0];
    let on = [0, 1, 2].map(|k| (e0[k] + e1[k]) / 2);
    let (x, y) = (a.colour_at(0, i, on), b.colour_at(0, i, on));
    assert!((lum(x) - lum(y)).abs() >= 4, "edge: {x:?} vs {y:?}");
    // 300 mm off the edge (inside the face's plane, along the face normal's perpendicular) nothing chips.
    let far = [on[0], 1000, on[2].signum() * 1000];
    assert_eq!(a.colour_at(0, i, far), b.colour_at(0, i, far));
}

#[test]
fn soot_darkens_the_barrel_near_the_muzzle() {
    let shipped = Config::shipped().without_noise();
    let mut off = shipped.clone();
    off.soot.strength = 0;
    let (a, b) = (Painter::new(tank(), &shipped), Painter::new(tank(), &off));
    let muzzle = a
        .ctx
        .soot
        .iter()
        .find(|s| s.1 == 560)
        .expect("a muzzle anchor")
        .0;
    // The nearest triangle of the barrel to the muzzle anchor.
    let (i, c) = a.levels[0]
        .tris
        .iter()
        .enumerate()
        .filter(|(_, t)| a.levels[0].nodes[t.node].name == "barrel")
        .map(|(i, t)| {
            (
                i,
                [0, 1, 2].map(|k| t.v.iter().map(|p| p[k]).sum::<i32>() / 3),
            )
        })
        .min_by_key(|(_, c)| {
            (0..3)
                .map(|k| i64::from(c[k] - muzzle[k]).pow(2))
                .sum::<i64>()
        })
        .unwrap();
    let (x, y) = (a.colour_at(0, i, c), b.colour_at(0, i, c));
    assert!(lum(x) + 12 <= lum(y), "near the muzzle {x:?} vs {y:?}");
    // Far from it (the hull rear, more than a metre from every anchor) the soot is not there.
    let far = a.levels[0]
        .tris
        .iter()
        .position(|t| t.v[0][0] < -2000 && t.v[0][1] > 800)
        .unwrap();
    let pos = a.levels[0].tris[far].v[0];
    let near = a.ctx.soot.iter().any(|(s, r)| {
        (0..3).map(|k| i64::from(s[k] - pos[k]).pow(2)).sum::<i64>() < i64::from(*r).pow(2)
    });
    if !near {
        assert_eq!(a.colour_at(0, far, pos), b.colour_at(0, far, pos));
    }
}

#[test]
fn the_camouflage_tones_are_close_in_lightness_and_change_over_a_metre_or_two() {
    let cfg = Config::shipped();
    // The tone offsets move the lightness (0.3 R + 0.6 G + 0.1 B) by at most 30 levels of 255: a
    // muted camouflage, but one whose patches can be told apart at a glance (WP11.12a round 2).
    for t in cfg.camo.tones {
        assert!(
            (t[0] * 3 + t[1] * 6 + t[2]) / 10 >= -30 && (t[0] * 3 + t[1] * 6 + t[2]) / 10 <= 30
        );
    }
    let mut no_extras = cfg.clone();
    no_extras.dust.strength = 0;
    no_extras.mud.strength = 0;
    no_extras.streak.strength = 0;
    no_extras.hatch_stain.strength = 0;
    no_extras.grime.strength = 0;
    no_extras.grime.fine_amount = 0;
    no_extras.drip.strength = 0;
    let p = Painter::new(&plinth(), &no_extras);
    let top = tri_facing(&p, 1, 1);
    // Along the 12 m top, in steps of 50 mm: the lightness stays within a narrow band and the colour
    // takes at least three separate hues (red minus green), changing every metre or two on average.
    let line: Vec<[u8; 4]> = (-5900..5900)
        .step_by(50)
        .map(|x| p.colour_at(0, top, [x, 2000, 0]))
        .collect();
    let (lo, hi) = (
        line.iter().map(|c| lum(*c)).min().unwrap(),
        line.iter().map(|c| lum(*c)).max().unwrap(),
    );
    assert!(hi - lo <= 60, "lightness {lo}..{hi}");
    assert!(
        hi - lo >= 20,
        "the patches must differ: lightness {lo}..{hi}"
    );
    let warmth: Vec<i32> = line
        .iter()
        .map(|c| i32::from(c[0]) - i32::from(c[1]))
        .collect();
    let (wlo, whi) = (*warmth.iter().min().unwrap(), *warmth.iter().max().unwrap());
    assert!(whi - wlo >= 15, "hue spread {wlo}..{whi}");
    let mid = (wlo + whi) / 2;
    let crossings = warmth
        .windows(2)
        .filter(|w| (w[0] < mid) != (w[1] < mid))
        .count();
    assert!(
        (2..=14).contains(&crossings),
        "{crossings} tone changes along 12 m"
    );
}

#[test]
fn occlusion_is_nil_in_the_open_and_high_in_a_crevice() {
    use sf_model_gen::kit::cuboid;
    use sf_model_gen::palette::slot::PAINT;
    let m = Model::new("pair", materials(), |_| {
        vec![Node::part(
            "hull",
            [0, 0, 0],
            cuboid([-2000, 0, -1500], [-60, 1500, 1500], PAINT).with(cuboid(
                [60, 0, -1500],
                [2000, 1500, 1500],
                PAINT,
            )),
        )]
    });
    let p = Painter::new(&m, &Config::shipped().without_noise());
    let top = tri_facing(&p, 1, 1);
    let (open, _) = p.ctx.occlusion([-1000, 1500, 0], [0, 1000, 0]);
    // Facing the other box across a 120 mm gap, half way up the inner wall.
    let (gap, cavity) = p.ctx.occlusion([-60, 750, 0], [1000, 0, 0]);
    assert_eq!(open, 0, "open top");
    assert!(gap >= 200, "crevice {gap}");
    assert!(cavity >= 60, "cavity {cavity}"); // measured 83
    // And it darkens the colour there: the same wall point seen with the occlusion switched off.
    let wall = tri_facing(&p, 0, 1);
    let mut flat = Config::shipped().without_noise();
    flat.ao.gain = 0;
    flat.ao.cavity_strength = 0;
    let q = Painter::new(&m, &flat);
    let (dark, lit) = (
        p.colour_at(0, wall, [-60, 750, 0]),
        q.colour_at(0, wall, [-60, 750, 0]),
    );
    assert!(lum(dark) + 40 <= lum(lit), "{dark:?} vs {lit:?}");
    let _ = top;
}

#[test]
fn only_faces_that_point_up_are_the_team_mask() {
    let cfg = Config::shipped();
    let m = Model::new("team", materials(), |_| {
        vec![Node::part(
            "hull",
            [0, 0, 0],
            sf_model_gen::kit::cuboid(
                [-1000, 0, -1000],
                [1000, 400, 1000],
                sf_model_gen::palette::slot::TEAM,
            ),
        )]
    });
    let p = Painter::new(&m, &cfg);
    let (top, side) = (tri_facing(&p, 1, 1), tri_facing(&p, 2, 1));
    assert_eq!(
        p.colour_at(0, top, [0, 400, 0])[3],
        0,
        "the roof is the mask"
    );
    assert_eq!(
        p.colour_at(0, side, [0, 200, 1000])[3],
        255,
        "the side is paint"
    );
    // The grey under the mask keeps the shading and is bright (the colour of the player is that bright).
    assert!(p.colour_at(0, top, [0, 400, 0])[0] >= 150);
}

#[test]
fn numbers_that_enter_the_files_are_pinned_as_literals() {
    // The material slot indices the painter and the palette agree on.
    use sf_model_gen::paint::layers::Role;
    use sf_model_gen::palette::slot;
    assert_eq!(
        [
            slot::PAINT.0,
            slot::PAINT2.0,
            slot::TEAM.0,
            slot::METAL.0,
            slot::RUBBER.0,
            slot::ACCENT.0
        ],
        [0, 1, 2, 3, 4, 5]
    );
    assert_eq!(
        [
            slot::STOWAGE.0,
            slot::ORE.0,
            slot::ORE_LIGHT.0,
            slot::ORE_BED.0
        ],
        [6, 7, 8, 9]
    );
    let names = ["paint", "paint2", "team", "metal", "rubber", "accent"];
    let roles = sf_model_gen::paint::roles(tank());
    let want = [
        Role::Paint,
        Role::Paint2,
        Role::Team,
        Role::Metal,
        Role::Rubber,
        Role::Accent,
    ];
    assert_eq!(roles, want);
    for (n, r) in names.iter().zip(want) {
        assert_eq!(Role::from_name(n), Some(r));
    }
    // The dominant-axis codes in the chart keys (they decide which side a chart looks at).
    let pt = Painter::new(tank(), &Config::shipped());
    assert!(
        pt.atlas
            .charts
            .iter()
            .all(|c| c.axis <= 2 && (c.sign == 1 || c.sign == -1))
    );
    // The texel size: 32.9 mm, 30.4 texels per metre, 189 charts at 512 px (the measured proof tank).
    assert_eq!(pt.atlas.texel16, 526);
    assert_eq!(pt.atlas.charts.len(), 189);
}

// ---- WP11.12a round 2: the grade, grime, drip, grown mask and the tall-chart fix -----------

/// The first LOD0 triangle that faces up exactly and has the material `mat`.
fn top_of(p: &Painter, mat: u8) -> usize {
    (0..p.levels[0].tris.len())
        .find(|&i| p.infos[0][i].n[1] >= 999 && p.infos[0][i].mat == mat)
        .expect("an up face of that material")
}

/// A 12 m plinth (paint, top at 2 m) with a team slab on top whose top is `slab_top` high.
fn plinth_with_slab(slab_top: i32) -> Model {
    use sf_model_gen::kit::cuboid;
    use sf_model_gen::palette::slot::{PAINT, TEAM};
    Model::new("slab", materials(), move |_| {
        vec![Node::part(
            "hull",
            [0, 0, 0],
            cuboid([-6000, 0, -1000], [6000, 2000, 1000], PAINT).with(cuboid(
                [-200, 1900, -200],
                [200, slab_top, 200],
                TEAM,
            )),
        )]
    })
}

#[test]
fn the_mask_grows_round_a_team_face_on_the_same_surface_only() {
    let cfg = Config::shipped();
    assert_eq!(cfg.team.grow_mm, 65, "the shipped grow");
    // A slab 40 mm proud of the plate: the plate 40 mm beside it is mask, 100 mm beside it is paint.
    let p = Painter::new(&plinth_with_slab(2040), &cfg.without_noise());
    let top = top_of(&p, 0);
    assert_eq!(p.colour_at(0, top, [240, 2000, 0])[3], 0, "40 mm away");
    assert_eq!(
        p.colour_at(0, top, [240, 2000, 240])[3],
        0,
        "57 mm from the corner"
    );
    assert_eq!(p.colour_at(0, top, [300, 2000, 0])[3], 255, "100 mm away");
    assert_eq!(
        p.colour_at(0, top, [260, 2000, 260])[3],
        255,
        "85 mm from the corner"
    );
    assert_eq!(p.colour_at(0, top, [-4000, 2000, 0])[3], 255, "far away");
    // A side wall of the plate is never mask.
    let side = tri_facing(&p, 2, 1);
    assert_eq!(p.colour_at(0, side, [0, 1950, 1000])[3], 255);
    // A slab 300 mm higher is another surface: nothing grows onto the plate below it.
    let q = Painter::new(&plinth_with_slab(2300), &cfg.without_noise());
    assert_eq!(
        q.colour_at(0, top_of(&q, 0), [240, 2000, 0])[3],
        255,
        "a different height"
    );
    // With `grow_mm` 0 nothing grows.
    let mut off = cfg.without_noise();
    off.team.grow_mm = 0;
    let r = Painter::new(&plinth_with_slab(2040), &off);
    assert_eq!(r.colour_at(0, top_of(&r, 0), [240, 2000, 0])[3], 255);
    // The mask itself is still the slab's own top.
    assert_eq!(p.colour_at(0, top_of(&p, 2), [0, 2040, 0])[3], 0);
}

#[test]
fn the_mask_grey_is_not_shaded_below_the_light_floor() {
    use sf_model_gen::kit::cuboid;
    use sf_model_gen::palette::slot::{PAINT, TEAM};
    // A team floor at the bottom of a 300 mm wide, 1.4 m deep trench between two walls.
    let m = Model::new("trench", materials(), |_| {
        vec![Node::part(
            "hull",
            [0, 0, 0],
            cuboid([-2000, 0, -1500], [2000, 100, 1500], TEAM)
                .with(cuboid([-2000, 100, -1500], [2000, 1500, -150], PAINT))
                .with(cuboid([-2000, 100, 150], [2000, 1500, 1500], PAINT)),
        )]
    });
    let cfg = Config::shipped().without_noise();
    let p = Painter::new(&m, &cfg);
    let floor = (0..p.levels[0].tris.len())
        .find(|&i| {
            p.infos[0][i].n[1] >= 999
                && p.infos[0][i].mat == 2
                && p.levels[0].tris[i].v[0][1] == 100
        })
        .expect("the team floor");
    let at = [0, 100, 0];
    let (ao, _) = p.ctx.occlusion(at, [0, 1000, 0]);
    assert!(ao >= 300, "the trench is occluded: {ao}");
    let lit = p.colour_at(0, floor, at);
    assert_eq!(lit[3], 0);
    assert!(i32::from(lit[0]) >= 220 * 920 / 1000 - 2, "{lit:?}");
    let mut dark = cfg.clone();
    dark.team.light_floor = 0;
    let q = Painter::new(&m, &dark);
    let deep = q.colour_at(0, floor, at);
    assert!(
        i32::from(deep[0]) + 40 <= i32::from(lit[0]),
        "{deep:?} vs {lit:?}"
    );
}

#[test]
fn the_second_paint_is_taken_down_by_the_grade() {
    use sf_model_gen::kit::cuboid;
    use sf_model_gen::palette::slot::PAINT2;
    let m = Model::new("olive", materials(), |_| {
        vec![Node::part(
            "hull",
            [0, 0, 0],
            cuboid([-6000, 0, -1000], [6000, 2000, 1000], PAINT2),
        )]
    });
    let cfg = Config::shipped().without_noise();
    let mut plain = cfg.clone();
    plain.grade.value = 1000;
    plain.grade.saturation = 1000;
    let (a, b) = (Painter::new(&m, &cfg), Painter::new(&m, &plain));
    let top = top_of(&a, 1);
    let (x, y) = (
        a.colour_at(0, top, [0, 2000, 0]),
        b.colour_at(0, top, [0, 2000, 0]),
    );
    assert!(lum(x) * 100 <= lum(y) * 94, "graded {x:?} vs palette {y:?}");
    // Less saturated too: the spread between the channels shrinks.
    let spread =
        |c: [u8; 4]| i32::from(c[0].max(c[1]).max(c[2])) - i32::from(c[0].min(c[1]).min(c[2]));
    assert!(spread(x) < spread(y), "{x:?} {y:?}");
}

#[test]
fn grime_darkens_vertical_faces_more_than_roofs() {
    let cfg = Config::shipped().without_noise();
    let mut off = cfg.clone();
    off.grime.strength = 0;
    off.grime.fine_amount = 0;
    let (a, b) = (Painter::new(&plinth(), &cfg), Painter::new(&plinth(), &off));
    let (top, side) = (tri_facing(&a, 1, 1), tri_facing(&a, 2, 1));
    let d_top = lum(b.colour_at(0, top, [0, 2000, 0])) - lum(a.colour_at(0, top, [0, 2000, 0]));
    let d_wall =
        lum(b.colour_at(0, side, [0, 1500, 1000])) - lum(a.colour_at(0, side, [0, 1500, 1000]));
    assert!(d_top >= 2, "roof {d_top}");
    assert!(d_wall >= d_top + 3, "wall {d_wall} vs roof {d_top}");
    // And with the noise on, the grime is not a flat tint: along a wall the lightness varies.
    let c = Config::shipped();
    let n = Painter::new(&plinth(), &c);
    let wall = tri_facing(&n, 2, 1);
    let l: Vec<i32> = (-5000..5000)
        .step_by(100)
        .map(|x| lum(n.colour_at(0, wall, [x, 1500, 1000])))
        .collect();
    let (lo, hi) = (*l.iter().min().unwrap(), *l.iter().max().unwrap());
    assert!(hi - lo >= 12, "grime breakup {lo}..{hi}");
}

#[test]
fn dirt_runs_down_a_wall_below_a_hatch_and_not_beside_or_far_below() {
    let cfg = Config::shipped().without_noise();
    let mut off = cfg.clone();
    off.drip.strength = 0;
    let (mut a, mut b) = (Painter::new(&plinth(), &cfg), Painter::new(&plinth(), &off));
    // A hatch lid at the top edge of the long wall.
    a.ctx.hatches = vec![[0, 2000, 1000]];
    b.ctx.hatches = vec![[0, 2000, 1000]];
    let side = tri_facing(&a, 2, 1);
    let (x, y) = (
        a.colour_at(0, side, [0, 1500, 1000]),
        b.colour_at(0, side, [0, 1500, 1000]),
    );
    assert!(lum(x) + 5 <= lum(y), "below the hatch {x:?} vs {y:?}");
    // 3 m along the wall, and 1.7 m below the lid: nothing (beyond `radius_mm` / `length_mm`).
    for pos in [[3000, 1500, 1000], [0, 300, 1000]] {
        assert_eq!(
            a.colour_at(0, side, pos),
            b.colour_at(0, side, pos),
            "{pos:?}"
        );
    }
}

#[test]
fn every_triangle_of_a_tall_chart_is_rasterised_over_its_whole_height() {
    // The deck bars of the tank are 300 x 1900 mm: taller than the chart is wide. Each raster owns
    // about its area / texel^2 texels (it was 48 % before the y range was clamped by the width).
    let p = Painter::new(tank(), &Config::shipped());
    let texel_mm2 = (p.atlas.texel16 * p.atlas.texel16) as f64 / 256.0;
    let mut checked = 0;
    for (i, t) in p.levels[0].tris.iter().enumerate() {
        let info = &p.infos[0][i];
        if info.mat != 2 || info.n[1] < 999 || p.levels[0].nodes[t.node].name != "hull" {
            continue;
        }
        let area = {
            let (a, b, c) = (t.v[0], t.v[1], t.v[2]);
            (f64::from(b[0] - a[0]) * f64::from(c[2] - a[2])
                - f64::from(b[2] - a[2]) * f64::from(c[0] - a[0]))
            .abs()
                / 2.0
        };
        let owned = p
            .texels
            .iter()
            .flatten()
            .filter(|x| x.lod == 0 && x.tri as usize == i)
            .count() as f64;
        if area / texel_mm2 > 100.0 {
            checked += 1;
            assert!(
                owned >= 0.85 * area / texel_mm2,
                "tri {i}: {owned} texels of {}",
                area / texel_mm2
            );
        }
    }
    assert!(checked >= 4, "{checked} big deck triangles");
}
