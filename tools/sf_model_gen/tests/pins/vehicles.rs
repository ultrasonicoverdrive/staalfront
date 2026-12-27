//! WP11.12b: the painted vehicles of `assets/set_v6`. Every file is the one a fresh run writes and is
//! pinned by length and FNV-1a 64 (integer maths: the same bytes on Linux and Windows CI), passes the
//! checker with no finding at the vehicle triangle budget, loads through the engine with the parts
//! and anchors of its set v5 twin, and the whole set is counted in GPU bytes by the engine's own
//! counter. The wiring (`models.ron`, `unit_defs.ron`) is pinned here and in `sf_data`'s `units.rs`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use sf_asset_check::{Checker, Status};
use sf_model_gen::paint::Config;
use sf_model_gen::{VEHICLE_STEMS, Vehicle};
use sf_render::glb::{self, AxisConvention, LoadedModel};

/// `(stem, length, FNV-1a 64)` of every file of set v6, from `cargo run -p sf_model_gen -- --vehicles`.
/// When the painter, the kit recipes or `model_paint.ron` change, this fails until the files and
/// these numbers (and `docs/pipeline/rust_painter.md`) are updated together.
const PINS: [(&str, usize, u64); 16] = [
    (
        "meridian_amphibious_transport",
        687_132,
        0x07d5_fe0b_f4ae_bea0,
    ),
    // WP11.12h: the bin is open down to its floor and has the ore in it, the part `load`.
    ("meridian_harvester", 826_528, 0x3e12_3497_eaad_2deb),
    ("meridian_heavy_tank", 781_132, 0xb303_215c_76dc_3776),
    ("meridian_light_tank", 738_896, 0x70df_64fa_6ea6_41b9),
    ("meridian_light_transport", 616_116, 0xcd3b_73eb_c527_21a0),
    ("meridian_repair_truck", 693_428, 0x1d80_34d7_8350_6342),
    ("meridian_siege_artillery", 806_032, 0x55d4_5f66_d0a1_1589),
    ("neutral_ferry", 1_078_704, 0xa2d9_c948_9dae_af24),
    ("neutral_supply_truck", 612_924, 0xbcb9_7bfa_571b_e3cc),
    // WP11.19a: the gunboat's camo base moved to (186, 190, 218) (body dE on moving water, terrain_readability).
    ("veyran_gunboat", 1_224_804, 0x57fc_9025_1254_5bbf),
    // WP11.12h: the load, as at the Meridian harvester.
    ("veyran_harvester", 777_724, 0x4447_d6a7_b417_cff5),
    ("veyran_heavy_tank", 800_028, 0x5837_23a9_dde1_e305),
    ("veyran_light_tank", 733_872, 0x2a88_42cc_fb43_4a3f),
    ("veyran_repair_truck", 689_212, 0x4894_1361_9abe_f9c8),
    ("veyran_siege_artillery", 783_272, 0x323a_484a_bb20_d908),
    ("veyran_transport_truck", 715_744, 0x2fdf_790c_1b1f_2067),
];

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn committed(stem: &str) -> Vec<u8> {
    std::fs::read(assets().join("set_v6").join(format!("{stem}.glb")))
        .unwrap_or_else(|e| panic!("{stem}: {e}"))
}

fn fresh() -> &'static [Vehicle] {
    static V: OnceLock<Vec<Vehicle>> = OnceLock::new();
    V.get_or_init(sf_model_gen::vehicles)
}

/// The kit models of the vehicles, built once (`set::all` builds every model of set v5, which takes long).
fn models() -> &'static [sf_model_gen::kit::Model] {
    static M: OnceLock<Vec<sf_model_gen::kit::Model>> = OnceLock::new();
    M.get_or_init(|| {
        crate::fixtures::model_set()
            .iter()
            .filter(|m| VEHICLE_STEMS.contains(&m.stem.as_str()))
            .cloned()
            .collect()
    })
}

fn model(stem: &str) -> &'static sf_model_gen::kit::Model {
    models().iter().find(|m| m.stem == stem).expect(stem)
}

fn load(bytes: &[u8]) -> LoadedModel {
    glb::load_glb(bytes, &AxisConvention::ENGINE).expect("the engine loads it")
}

#[test]
fn the_vehicle_list_is_the_sixteen_vehicles_and_vessels() {
    // The literal list: 7 Meridian, 6 Veyran, the neutral supply truck and ferry, and the Veyran
    // gunboat; the heavy gun team (infantry) and the wrecks are not painted.
    assert_eq!(
        VEHICLE_STEMS,
        [
            "meridian_amphibious_transport",
            "meridian_harvester",
            "meridian_heavy_tank",
            "meridian_light_tank",
            "meridian_light_transport",
            "meridian_repair_truck",
            "meridian_siege_artillery",
            "neutral_ferry",
            "neutral_supply_truck",
            "veyran_gunboat",
            "veyran_harvester",
            "veyran_heavy_tank",
            "veyran_light_tank",
            "veyran_repair_truck",
            "veyran_siege_artillery",
            "veyran_transport_truck",
        ]
    );
    let pinned: Vec<&str> = PINS.iter().map(|p| p.0).collect();
    assert_eq!(pinned, VEHICLE_STEMS);
    // The folder holds exactly these files, the map props of WP11.12o (`neutral_prop_*`, tests/props_v6.rs) and the
    // construction center's five states of WP11.12l-2 (`meridian_construction_center*`, tests/structures_center.rs), and
    // the vehicle factory and barracks of WP11.12l-3 (tests/structures_l3.rs).
    let mut on_disk: Vec<String> = std::fs::read_dir(assets().join("set_v6"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| !is_no_vehicle(n))
        .collect();
    on_disk.sort();
    let want: Vec<String> = VEHICLE_STEMS.iter().map(|s| format!("{s}.glb")).collect();
    assert_eq!(on_disk, want);
}

#[test]
fn the_committed_files_are_what_a_fresh_run_writes_and_are_pinned() {
    for (v, (stem, len, hash)) in fresh().iter().zip(PINS) {
        assert_eq!(v.model.stem, stem);
        let bytes = committed(stem);
        assert!(
            bytes == v.painted.glb,
            "{stem}: out of date: cargo run -p sf_model_gen -- --vehicles"
        );
        println!("(\"{stem}\", {}, {:#018x}),", bytes.len(), fnv1a(&bytes));
        assert_eq!((bytes.len(), fnv1a(&bytes)), (len, hash), "{stem}");
    }
}

#[test]
fn two_runs_give_the_same_bytes() {
    // One wheeled model and one vessel built twice more the way the set builds them, and one kit model (the Veyran light
    // tank of WP11.12j2) painted twice more the way the set paints it.
    for stem in ["meridian_light_transport", "veyran_gunboat"] {
        let again = if stem == "veyran_gunboat" {
            sf_model_gen::v6::vessels::vehicle(stem)
        } else {
            sf_model_gen::v6::wheeled::vehicle(stem)
        };
        let first = fresh().iter().find(|v| v.model.stem == stem).unwrap();
        assert!(again.painted.glb == first.painted.glb, "{stem}");
    }
    let stem = "veyran_light_tank";
    let (kind, style) = sf_model_gen::v6::tracked::parts_of(stem).unwrap();
    let again = sf_model_gen::v6::tracked::vehicle(kind, style);
    let first = fresh().iter().find(|v| v.model.stem == stem).unwrap();
    assert!(again.painted.glb == first.painted.glb, "{stem}");
}

/// The image side of each file (the vessels are 18 and 21 m long and get 1024 px).
fn side_of(stem: &str) -> u32 {
    if stem.ends_with("gunboat") || stem.ends_with("ferry") {
        1024
    } else {
        512
    }
}

#[test]
fn every_file_passes_the_checker_with_no_finding_inside_the_vehicle_budget() {
    let checker = Checker::embedded();
    for (stem, ..) in PINS {
        let r = checker.check_bytes(&format!("{stem}.glb"), &committed(stem));
        assert_eq!(r.status(), Status::Pass, "{stem}: {:#?}", r.findings);
        assert!(r.findings.is_empty(), "{stem}: {:#?}", r.findings);
        let f = r.facts;
        // The vehicle budget 4000 / 1200 / 300, and the geometry of set v5 untouched.
        assert!(
            f.triangles[0] <= 4000 && f.triangles[1] <= 1200 && f.triangles[2] <= 300,
            "{stem}: {:?}",
            f.triangles
        );
        // The heavy tanks are the kit's (WP11.12h): their triangles are those of the kit model; every other
        // vehicle keeps the geometry of set v5.
        let kit_model = match sf_model_gen::v6::heavy_tank::style_of(stem) {
            Some(style) => Some(sf_model_gen::v6::heavy_tank::model(style)),
            // WP11.12j2: the light tanks, the siege artillery and the harvesters are the kit's too.
            None => sf_model_gen::v6::tracked::parts_of(stem)
                .map(|(kind, style)| sf_model_gen::v6::tracked::model(kind, style))
                // WP11.12k: the wheeled vehicles and the vessels too, so every vehicle is the kit's.
                .or_else(|| {
                    sf_model_gen::v6::wheeled::parts_of(stem)
                        .map(|_| sf_model_gen::v6::wheeled::model(stem))
                })
                .or_else(|| {
                    sf_model_gen::v6::vessels::STEMS
                        .contains(&stem)
                        .then(|| sf_model_gen::v6::vessels::model(stem))
                }),
        };
        let is_kit = kit_model.is_some();
        let want = match kit_model {
            Some(m) => m
                .triangles()
                .into_iter()
                .map(|t| t as u32)
                .collect::<Vec<_>>(),
            None => {
                checker
                    .check_path(&assets().join("set_v5").join(format!("{stem}.glb")))
                    .facts
                    .triangles
            }
        };
        assert_eq!(f.triangles, want, "{stem}: the geometry");
        assert_eq!((f.materials, f.textures), (1, 1), "{stem}");
        assert_eq!(f.texture_side, side_of(stem), "{stem}");
        // A team mask on the models with a `team` slot, none on the two neutral ones.
        assert_eq!(
            f.mask_share.is_some(),
            !stem.starts_with("neutral"),
            "{stem}"
        );
        if let Some(top) = f.mask_top_share.iter().flatten().copied().reduce(f64::max) {
            assert!(top <= 0.40, "{stem}: {top}");
        }
        // G-C1 (gate change of 17-12-2026, `docs/art-style.md`): the team mask of a kit vehicle is 10-18 % of the
        // top-down view of LOD0, measured on the shipped file (the painted mask, grown into its border), not on
        // the unpainted `team` geometry.
        if is_kit && f.mask_share.is_some() {
            let top = f.mask_top_share[0].unwrap_or_else(|| panic!("{stem}: LOD0 seen from above"));
            println!("{stem}: team mask {top:.3} of the top-down view of LOD0");
            assert!((0.10..=0.18).contains(&top), "{stem}: {top}");
        }
    }
}

#[test]
fn the_engine_loads_every_file_with_the_parts_and_anchors_of_its_set_v5_twin() {
    for (stem, ..) in PINS {
        let new = load(&committed(stem));
        let old = glb::load_glb_file(
            &assets().join("set_v5").join(format!("{stem}.glb")),
            &AxisConvention::ENGINE,
        )
        .unwrap();
        assert_eq!(new.levels.len(), 3, "{stem}");
        for (n, (a, b)) in new.levels.iter().zip(&old.levels).enumerate() {
            let names = |l: &glb::LoadedLevel| -> Vec<String> {
                l.parts.iter().map(|p| p.name.clone()).collect()
            };
            // Set v6 gave the harvesters one part more: the ore in their bin (WP11.12h).
            let mut want = names(b);
            if stem.ends_with("harvester") {
                want.push("load".into());
            }
            assert_eq!(names(a), want, "{stem} LOD{n}: the parts");
            let anchors = |l: &glb::LoadedLevel| -> Vec<(String, Option<usize>, [i64; 3])> {
                l.anchors
                    .iter()
                    .map(|k| {
                        let t = k.local.w_axis;
                        (
                            k.name.clone(),
                            k.parent,
                            [t.x, t.y, t.z].map(|c| (c * 1000.0).round() as i64),
                        )
                    })
                    .collect()
            };
            if sf_model_gen::v6::heavy_tank::style_of(stem).is_some()
                || sf_model_gen::v6::tracked::parts_of(stem).is_some()
            {
                // The kit's cannon is longer: the muzzles sit further out (pinned in `vehicle_kit.rs` and
                // `tracked.rs`); the
                // anchors, their parents and their places across and up are those of set v5.
                let drop_x = |v: Vec<(String, Option<usize>, [i64; 3])>| -> Vec<_> {
                    v.into_iter()
                        .map(|(n, p, [_, y, z])| (n, p, [y, z]))
                        .collect()
                };
                assert_eq!(
                    drop_x(anchors(a)),
                    drop_x(anchors(b)),
                    "{stem} LOD{n}: the anchors"
                );
            } else {
                assert_eq!(anchors(a), anchors(b), "{stem} LOD{n}: the anchors");
            }
        }
    }
}

/// The 512 px image with its full mip chain, and the 1024 px one (4 bytes a texel, a third more
/// for the chain), as the engine counts them.
const BYTES_512: u64 = 1_398_100;
const BYTES_1024: u64 = 5_592_404;

#[test]
fn the_whole_set_costs_the_measured_gpu_bytes_and_fits_the_budget() {
    let mut total = 0u64;
    for (stem, ..) in PINS {
        let m = load(&committed(stem));
        let first = m.levels[0].parts[0].mesh.texture.clone().expect("textured");
        assert!(first.has_mask() == !stem.starts_with("neutral"), "{stem}");
        let meshes: Vec<_> = m
            .levels
            .iter()
            .flat_map(|l| l.parts.iter().map(|p| p.mesh.clone()))
            .collect();
        for mesh in &meshes {
            assert_eq!(mesh.texture.as_deref(), Some(&*first), "{stem}: one image");
        }
        let bytes = sf_render::texture::texture_bytes(&meshes);
        let want = if side_of(stem) == 512 {
            BYTES_512
        } else {
            BYTES_1024
        };
        assert_eq!(bytes, want, "{stem}");
        total += bytes;
    }
    println!("total GPU texture bytes of set v6: {total}");
    assert_eq!(total, 14 * BYTES_512 + 2 * BYTES_1024);
    assert_eq!(total, 30_758_208); // 30.76 MB
    // The VRAM budget is 2 GB (PLAN section 13): the vehicles are 1.5 % of it.
    assert!(total * 50 < 2_000_000_000, "{total}");
}

// ---- The per-kind and per-faction rules --------------------------------------------------------

#[test]
fn the_config_resolves_per_faction_and_kind() {
    let base = Config::shipped();
    let m = base.for_model("meridian_heavy_tank");
    assert_eq!(
        (m.camo.base, m.side, m.hide_inner_z_mm),
        ([148, 138, 100], 512, 900)
    );
    assert_eq!(m.hide_inner_node, "hull");
    let v = base.for_model("veyran_heavy_tank");
    assert_eq!(v.camo.base, [114, 126, 134]);
    assert_eq!(v.camo.tones, [[0, 0, 0], [-28, -26, -22], [22, 12, 2]]);
    let n = base.for_model("neutral_supply_truck");
    assert_eq!(
        (n.camo.base, n.grade.value, n.grade.saturation),
        ([122, 124, 104], 900, 700)
    );
    // Tracked kinds hide their inner track faces from 40 to 260 mm under the track's inner edge.
    for (stem, z) in [
        ("meridian_light_tank", 760),
        ("veyran_light_tank", 760),
        ("meridian_harvester", 940),
        ("veyran_harvester", 940),
        ("meridian_siege_artillery", 860),
        ("veyran_siege_artillery", 860),
    ] {
        let c = base.for_model(stem);
        assert_eq!(
            (c.hide_inner_node.as_str(), c.hide_inner_z_mm),
            ("hull", z),
            "{stem}"
        );
    }
    // Wheeled vehicles and vessels hide nothing; the vessels are 1024 px; the artillery mask grows less.
    for stem in [
        "meridian_light_transport",
        "veyran_repair_truck",
        "meridian_amphibious_transport",
        "neutral_ferry",
        "veyran_gunboat",
    ] {
        assert!(base.for_model(stem).hide_inner_node.is_empty(), "{stem}");
    }
    assert_eq!(base.for_model("neutral_ferry").side, 1024);
    assert_eq!(base.for_model("veyran_gunboat").side, 1024);
    assert_eq!(base.for_model("veyran_siege_artillery").team.grow_mm, 40);
    assert_eq!(base.for_model("veyran_heavy_tank").team.grow_mm, 65);
    assert_eq!(base.for_model("veyran_gunboat").team.grow_mm, 0);
    // A stem no rule names hides nothing and keeps the config's own side.
    let unknown = base.for_model("meridian_barracks");
    assert!(unknown.hide_inner_node.is_empty());
    assert_eq!(unknown.side, 512);
}

fn mean_rgb(p: &sf_model_gen::paint::Painted) -> [i64; 3] {
    let (mut acc, mut n) = ([0i64; 3], 0i64);
    for (i, px) in p.rgba.chunks_exact(4).enumerate() {
        if p.covered[i] && px[3] == 255 {
            for k in 0..3 {
                acc[k] += i64::from(px[k]);
            }
            n += 1;
        }
    }
    acc.map(|a| a / n.max(1))
}

#[test]
fn a_meridian_vehicle_is_warmer_than_its_veyran_twin() {
    let mean = |stem: &str| {
        let m = mean_rgb(
            &fresh()
                .iter()
                .find(|v| v.model.stem == stem)
                .unwrap()
                .painted,
        );
        println!("{stem}: mean {m:?}");
        m
    };
    // Red minus blue of the mean paint (the dirt layers are warm brown on both, so the difference is small).
    for kind in [
        "heavy_tank",
        "light_tank",
        "harvester",
        "siege_artillery",
        "repair_truck",
    ] {
        let (m, v) = (
            mean(&format!("meridian_{kind}")),
            mean(&format!("veyran_{kind}")),
        );
        assert!(m[0] > m[2] + 8, "meridian_{kind}: {m:?}");
        assert!(
            (m[0] - m[2]) - (v[0] - v[2]) >= 8,
            "{kind}: meridian {m:?}, veyran {v:?}"
        );
    }
}

/// LOD0 triangles that the painter's own rule [`charts::hidden`] leaves without a chart although they
/// do not face down: the hidden inner faces.
fn hidden_inner(stem: &str) -> usize {
    use sf_model_gen::paint::charts::{self, FlatLevel};
    let cfg = Config::shipped().for_model(stem);
    let level = FlatLevel::new(&model(stem).lods[0]);
    level
        .tris
        .iter()
        .filter(|t| {
            let n = charts::normal(&t.v);
            n != [0, 0, 0] && charts::dominant(n) != (1, -1) && charts::hidden(&level, t, n, &cfg)
        })
        .count()
}

#[test]
fn tracked_vehicles_hide_their_inner_track_faces_and_the_others_hide_nothing() {
    for stem in [
        "meridian_heavy_tank",
        "veyran_heavy_tank",
        "meridian_light_tank",
        "veyran_light_tank",
        "meridian_harvester",
        "veyran_harvester",
        "meridian_siege_artillery",
        "veyran_siege_artillery",
    ] {
        assert!(hidden_inner(stem) > 0, "{stem}");
    }
    for stem in [
        "meridian_light_transport",
        "meridian_repair_truck",
        "veyran_transport_truck",
        "meridian_amphibious_transport",
        "neutral_supply_truck",
        "neutral_ferry",
        "veyran_gunboat",
    ] {
        assert_eq!(hidden_inner(stem), 0, "{stem}");
    }
}

// ---- The wiring ---------------------------------------------------------------------------------

fn read(rel: &str) -> String {
    std::fs::read_to_string(Path::new(&assets()).join(rel))
        .unwrap()
        .replace("\r\n", "\n")
}

#[test]
fn the_pack_set_v6_lists_exactly_the_folder_and_loads() {
    let config = read("config/models.ron");
    let file: glb::PackFile = ron::from_str(&config).unwrap();
    let spec = file.packs.get("set_v6").expect("models.ron has set_v6");
    assert_eq!(spec.dir, "set_v6");
    let listed: Vec<&str> = spec
        .models
        .iter()
        .map(|m| m.file.as_str())
        .filter(|f| !is_no_vehicle(f))
        .collect();
    let want: Vec<String> = VEHICLE_STEMS.iter().map(|s| format!("{s}.glb")).collect();
    assert_eq!(listed, want.iter().map(String::as_str).collect::<Vec<_>>());
    let pack = glb::load_pack(&config, "set_v6", &assets()).expect("pack loads");
    // 16 vehicles, the 40 props of WP11.12o and the 5 states of the construction center (WP11.12l-2), the vehicle factory
    // and the barracks (WP11.12l-3).
    // and the refinery (WP11.12l-4).
    // and the power plant, radar and ore silo (WP11.12l-5).
    // and the rifleman of both factions (WP11.13a).
    // and the rocket trooper, engineer and scout of both factions (WP11.13b-1).
    // and the seven roles of one side (WP11.13b-2).
    // and the three burnt trees (WP11.12u).
    // and the nine parts of the pontoon bridge (WP11.19b).
    // and the six pieces of the rock outcrop kit (WP11.20d-1) and its second cap, `cap_b` (WP11.20d-2).
    // and the rubble of three footprints (WP11.14l-1) and of three more (WP11.14l-2).
    assert_eq!(
        pack.set.models().len(),
        16 + 43
            + 5
            + 5
            + 5
            + 5
            + 15
            + 2
            + 6
            + 7
            + 9
            + 6
            + 1
            + 6
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 15
            + 10 // + 10: the advanced defences (WP11.14t2), + 15: the towers and the decoy (WP11.14t1), + 5: the Veyran bunker (WP11.14b1), + 5 each: the Meridian and Veyran shipyards (WP11.14s1), + 5: the Veyran ore silo (WP11.14v7), + 5: the Veyran vehicle factory (WP11.14v4), + 5: the Veyran radar (WP11.14v6), + 5: the Veyran construction center (WP11.14v5), + 5: the Veyran refinery (WP11.14v3), + 5: the Veyran barracks (WP11.14v2), + 5: the Veyran power plant (WP11.14v1)
    );
}

#[test]
fn the_vehicle_roles_name_the_set_v6_files() {
    let defs = read("config/unit_defs.ron");
    // Every vehicle file is named by a role (16 names), none is still named in set v5.
    for stem in VEHICLE_STEMS {
        assert!(
            defs.contains(&format!("Glb(\"set_v6/{stem}.glb\")")),
            "{stem}"
        );
        assert!(!defs.contains(&format!("set_v5/{stem}.glb")), "{stem}");
    }
    // (and the Meridian construction center of WP11.12l-2, the 17th name, the vehicle factory and barracks of
    // WP11.12l-3)
    // and the rifleman of both factions (WP11.13a).
    assert_eq!(
        defs.matches("set_v6/").count(),
        25 + 6 + 7 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 3 + 2
    ); // + 2: the advanced defences (WP11.14t2), + 3: the towers and the decoy (WP11.14t1), + 1: the Veyran bunker (WP11.14b1), + 1 each: the Meridian and Veyran shipyards (WP11.14s1), + 1: the Veyran vehicle factory, + 1: the Veyran radar, + 1: the Veyran construction center, + 1: the Veyran refinery, + 1: the demolition engineer wears the engineer model (WP12.9-1), + 1: the Veyran power plant, + 1: the Veyran barracks, + 1: the Veyran ore silo
    // and the rocket trooper, engineer and scout of both factions (WP11.13b-1).
    for f in ["meridian", "veyran"] {
        for r in SOLDIERS {
            assert!(
                defs.contains(&format!("Glb(\"set_v6/{f}_{r}.glb\")")),
                "{f} {r}"
            );
            assert!(!defs.contains(&format!("set_v3/{f}_{r}.glb")), "{f} {r}");
        }
    }
    // and the seven roles of one side (WP11.13b-2).
    for s in ONE_SIDE {
        assert!(defs.contains(&format!("Glb(\"set_v6/{s}.glb\")")), "{s}");
        assert!(!defs.contains(&format!("set_v3/{s}.glb")), "{s}");
        assert!(!defs.contains(&format!("set_v5/{s}.glb")), "{s}");
    }
    for s in ["power_plant", "radar", "ore_silo"] {
        assert!(
            defs.contains(&format!("Glb(\"set_v6/meridian_{s}.glb\")")),
            "{s}"
        );
    }
    assert!(defs.contains("Glb(\"set_v6/meridian_refinery.glb\")"));
    assert!(defs.contains("Glb(\"set_v6/meridian_construction_center.glb\")"));
    assert!(defs.contains("Glb(\"set_v6/meridian_vehicle_factory.glb\")"));
    assert!(defs.contains("Glb(\"set_v6/meridian_barracks.glb\")"));
    assert!(defs.contains("Glb(\"set_v6/veyran_vehicle_factory.glb\")"));
    assert!(defs.contains("Glb(\"set_v6/veyran_refinery.glb\")"));
    assert!(defs.contains("Glb(\"set_v6/veyran_barracks.glb\")"));
}

/// The painted soldiers of each faction (WP11.13a, WP11.13b-1).
const SOLDIERS: [&str; 4] = ["rifleman", "rocket_trooper", "engineer", "scout"];

/// The painted soldiers of one side (WP11.13b-2).
const ONE_SIDE: [&str; 7] = [
    "meridian_sniper",
    "neutral_civilian",
    "neutral_technician",
    "veyran_combat_engineer",
    "veyran_demolition_team",
    "veyran_heavy_gun_team",
    "veyran_medic",
];

/// The map props, the parts of the pontoon bridge (WP11.19b), the rock outcrop kit (WP11.20d-1), the v6 structures and the infantry (WP11.13a,
/// tests/fast/infantry.rs) share the folder with the vehicles.
fn is_no_vehicle(name: &str) -> bool {
    [
        "neutral_prop_",
        "neutral_bridge_",
        "neutral_outcrop_",
        // WP11.12n-2: tests/pins/wreck.rs
        "meridian_wreck_",
        "veyran_wreck_",
        "neutral_wreck_",
        // WP11.14l-1: tests/pins/ruin.rs
        "neutral_rubble_",
        "meridian_construction_center",
        "meridian_vehicle_factory",
        "meridian_barracks",
        "meridian_refinery",
        "meridian_power_plant",
        "meridian_radar",
        "meridian_ore_silo",
        // WP11.14v1: the Veyran power plant.
        "veyran_power_plant",
        "veyran_barracks",
        "veyran_refinery",
        "veyran_construction_center",
        "veyran_radar",
        "veyran_vehicle_factory",
        "veyran_ore_silo",
        "meridian_shipyard",
        "veyran_shipyard",
        "veyran_fortified_bunker",
        // WP11.14t1: the towers and the decoy.
        "meridian_defence_tower",
        "veyran_defence_tower",
        "meridian_decoy_emplacement",
        // WP11.14t2: the advanced defences.
        "meridian_advanced_defences",
        "veyran_advanced_defences",
    ]
    .iter()
    .any(|p| name.starts_with(p))
        || SOLDIERS.iter().any(|r| {
            ["meridian", "veyran"]
                .iter()
                .any(|f| name == format!("{f}_{r}.glb"))
        })
        || ONE_SIDE.iter().any(|s| name == format!("{s}.glb"))
}
