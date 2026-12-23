//! The ore in the bin of the harvesters (`v6/load.rs`, `docs/rules/vehicle_look.md`): the heap fits the bin at every
//! load the game draws, stands over the rim when the bin is full, has the ore's own colour, and is painted as ore.

use std::sync::OnceLock;

use sf_data::vehicle_look::VehicleLook;
use sf_model_gen::kit::Model;
use sf_model_gen::paint::Painter;
use sf_model_gen::paint::config::Config;
use sf_model_gen::palette::slot::{ORE, ORE_BED, ORE_LIGHT};
use sf_model_gen::v6::kit::VehicleConfig;
use sf_model_gen::v6::kit::config::VEHICLE_RON;
use sf_model_gen::v6::{load, tracked};

fn harvesters() -> &'static [Model; 2] {
    static M: OnceLock<[Model; 2]> = OnceLock::new();
    M.get_or_init(|| {
        ["meridian_harvester", "veyran_harvester"].map(|s| {
            let (kind, style) = tracked::parts_of(s).unwrap();
            tracked::model(kind, style)
        })
    })
}

/// The triangles of the heap of level `lod` in the model's frame, drawn with the share `fill` of a load.
fn heap(m: &Model, lod: usize, fill: f32) -> Vec<[[f32; 3]; 3]> {
    let pose = VehicleLook::embedded().load.pose(fill).expect("not empty");
    let n = m.lods[lod].find("load").expect("a harvester has a load");
    let at = n.at.map(|v| v as f32);
    n.mesh
        .tris
        .iter()
        .map(|t| {
            t.v.map(|p| {
                [
                    at[0] + p[0] as f32 * pose.scale.0,
                    at[1] + p[1] as f32 * pose.scale.1 - pose.sink_m * 1000.0,
                    at[2] + p[2] as f32 * pose.scale.2,
                ]
            })
        })
        .collect()
}

fn top(t: &[[[f32; 3]; 3]]) -> f32 {
    t.iter().flatten().map(|p| p[1]).fold(f32::MIN, f32::max)
}

/// At every load from nearly empty to full, in every level, the heap stays at least 60 mm inside the outside of the
/// bin (its walls are 130 mm: no stone comes through) and 20 mm under the two team bars across the mouth.
#[test]
fn the_heap_stays_inside_the_walls_and_under_the_bars_at_every_load() {
    // The outside of the bin (v6/tracked.rs): 2900 x 2300 mm at 1000 mm high, 3200 x 3100 at the rim (2700), its middle
    // at x -1450, corners cut by 200 mm at the most. The bars: these x, underside at the rim.
    let half = |y: f32| {
        let t = ((y - 1000.0) / 1700.0).clamp(0.0, 1.0);
        (1450.0 + 150.0 * t, 1150.0 + 400.0 * t)
    };
    let bars = [(-2100.0, -1850.0), (-1500.0, -1250.0)];
    for m in harvesters() {
        for lod in 0..3 {
            for step in 1..=40 {
                let fill = step as f32 / 40.0;
                for t in heap(m, lod, fill) {
                    for [x, y, z] in t {
                        let (hx, hz) = half(y);
                        let (dx, dz) = ((x + 1450.0).abs(), z.abs());
                        let room = (hx - dx)
                            .min(hz - dz)
                            .min((hx + hz - 200.0 - dx - dz) / std::f32::consts::SQRT_2);
                        assert!(
                            room >= 60.0,
                            "{} LOD{lod} at {fill}: ({x}, {y}, {z}) is {room} mm inside",
                            m.stem
                        );
                    }
                    let lo = t.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
                    let hi = t.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
                    if bars.iter().any(|b| hi > b.0 && lo < b.1) {
                        assert!(
                            top(&[t]) <= 2700.0 - 20.0,
                            "{} LOD{lod} at {fill}: {t:?} reaches a bar",
                            m.stem
                        );
                    }
                }
            }
        }
    }
}

/// A full heap stands 400 to 700 mm over the rim (2700) in every level; the top falls by at least 250 mm with every
/// quarter that is gone, so the loads differ from afar; from half a load down all of it lies below the rim, and the
/// last of the ore still lies over the floor (1300) of the bin. Nothing sinks out of the bin's bottom (1000).
#[test]
fn the_heap_stands_over_the_rim_when_full_and_sinks_to_the_floor() {
    for m in harvesters() {
        for lod in 0..3 {
            let full = top(&heap(m, lod, 1.0));
            assert!((3100.0..=3400.0).contains(&full), "LOD{lod}: {full}");
            for (more, less) in [(1.0, 0.75), (0.75, 0.5), (0.5, 0.25)] {
                let (a, b) = (top(&heap(m, lod, more)), top(&heap(m, lod, less)));
                assert!(a - b >= 250.0, "LOD{lod}: {a} at {more}, {b} at {less}");
            }
            assert!(top(&heap(m, lod, 0.5)) < 2500.0, "LOD{lod}");
            let last = heap(m, lod, 0.01);
            assert!((1330.0..1600.0).contains(&top(&last)), "LOD{lod}");
            let low = last.iter().flatten().map(|p| p[1]).fold(f32::MAX, f32::min);
            assert!(low > 960.0, "LOD{lod}: {low}");
        }
    }
}

/// The heap has this many triangles per level and none of them looks down: it is seen from above only.
#[test]
fn no_triangle_of_the_heap_faces_down() {
    let m = &harvesters()[0];
    for (lod, want) in [370, 174, 36].into_iter().enumerate() {
        let n = m.lods[lod].find("load").unwrap();
        assert_eq!(n.mesh.tris.len(), want, "LOD{lod}");
        for t in &n.mesh.tris {
            // A broken side may overhang a little (12 degrees), no more.
            let nf = t.normal().map(|v| v as f64);
            let len = nf.iter().map(|v| v * v).sum::<f64>().sqrt();
            assert!(nf[1] > -0.21 * len, "LOD{lod}: {:?}", t.v);
        }
    }
}

/// The ore has one colour, the ground's (`stone_color`): the three shades are shares of it, orange, light orange and
/// brown, and follow it when it changes.
#[test]
fn the_shades_of_the_load_come_from_the_ore_s_one_colour() {
    assert_eq!(load::stone_color(), [170, 97, 32]);
    for m in harvesters() {
        let got: Vec<(&str, [u8; 3])> = [ORE, ORE_LIGHT, ORE_BED]
            .iter()
            .map(|s| &m.materials[usize::from(s.0)])
            .map(|m| (m.name.as_str(), m.srgb))
            .collect();
        assert_eq!(
            got,
            [
                ("ore", [212, 126, 38]),
                ("ore_light", [238, 145, 44]),
                ("ore_bed", [153, 85, 28]),
            ]
        );
        assert_eq!(m.materials.len(), 10);
    }
    let k = VehicleConfig::shipped();
    assert_eq!(
        load::materials(&k.load, [100, 100, 100])[0].srgb,
        [125, 130, 120]
    );
}

/// The painter leaves ore ore: no team colour beside the bars, no paint wear; its shades keep the order of the
/// materials, and the lining of the bin is painted, not left out as a face nobody sees.
#[test]
fn the_painter_paints_ore_as_ore_and_the_lining_of_the_bin() {
    let m = &harvesters()[0];
    let pt = Painter::new(m, &Config::shipped().for_model(&m.stem));
    let level = &pt.levels[0];
    let mut mean = [[0_i64; 3]; 3];
    let mut count = [0_i64; 3];
    let mut lining = 0;
    for (i, t) in level.tris.iter().enumerate() {
        let c: [i32; 3] = [0, 1, 2].map(|k| t.v.iter().map(|p| p[k]).sum::<i32>() / 3);
        if let Some(k) = [ORE, ORE_LIGHT, ORE_BED].iter().position(|s| *s == t.mat) {
            let px = pt.colour_at(0, i, c);
            assert_eq!(px[3], 255, "team colour on the ore at {c:?}");
            count[k] += 1;
            for ch in 0..3 {
                mean[k][ch] += i64::from(px[ch]);
            }
        } else if c[1] > 1300
            && c[1] < 2640
            && c[2].abs() > 940
            && i64::from(c[2].signum()) * t_normal_z(&t.v) < 0
            && (-2900..0).contains(&c[0])
        {
            lining += 1;
            assert!(
                pt.atlas.chart_of[0][i].is_some(),
                "the lining at {c:?} is hidden"
            );
        }
    }
    assert!(lining >= 4, "{lining} faces of the lining");
    let lum = |k: usize| (mean[k][0] * 3 + mean[k][1] * 6 + mean[k][2]) / count[k];
    for m in &mean {
        assert!(m[0] > m[1] && m[1] > m[2], "{m:?}");
    }
    assert!(
        lum(1) > lum(0) && lum(0) > lum(2),
        "{} {} {}",
        lum(0),
        lum(1),
        lum(2)
    );
}

/// The z of a triangle's normal, not normalised.
fn t_normal_z(v: &[[i32; 3]; 3]) -> i64 {
    let d = |a: usize, k: usize| i64::from(v[a][k] - v[0][k]);
    d(1, 0) * d(2, 1) - d(1, 1) * d(2, 0)
}

/// The numbers of the heap that are not pinned by its shape above, and refusals of a broken file.
#[test]
fn the_load_s_numbers_are_these_and_a_bad_one_is_refused() {
    let l = VehicleConfig::shipped().load;
    assert_eq!((l.floor_y, l.at), (1300, (-1450, 2560)));
    assert_eq!(
        (l.lumps.len(), l.far_lumps, l.five_sided),
        (31, (15, 4), 12)
    );
    assert_eq!((l.bed_half_z, l.bed_corner), (1370, 130));
    let first = l.lumps[0];
    assert_eq!(
        (first.at, first.r, first.h, first.turn, first.light),
        ((847, 116, 23), 432, 600, 42, true)
    );
    let err = |from: &str, to: &str| {
        assert!(VEHICLE_RON.contains(from), "{from}");
        VehicleConfig::parse(&VEHICLE_RON.replacen(from, to, 1)).unwrap_err()
    };
    for (from, to, field) in [
        ("floor_y: 1300", "floor_y: 900", "load.floor_y"),
        ("at: (-1450, 2560)", "at: (-1450, 2800)", "load.at.1"),
        ("stone: (1250,", "stone: (1700,", "load.stone"),
        (
            "(-1440, 0), (-1060, 430)",
            "(-1060, 430), (-1440, 0)",
            "load.bed_crest",
        ),
        (
            "far_lumps: (15, 4)",
            "far_lumps: (15, 16)",
            "load.far_lumps",
        ),
        (
            "five_sided: 12",
            "five_sided: 40",
            "load.far_lumps, load.five_sided",
        ),
        ("r: 432, h: 600", "r: 900, h: 600", "load.lumps.r"),
        ("turn: 42", "turn: 64", "load.lumps.turn"),
    ] {
        let e = err(from, to);
        assert!(e.contains(field), "{from} -> {to}: {e}");
    }
}
