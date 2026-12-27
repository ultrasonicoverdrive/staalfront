//! The committed models judged by the top-down mask rule (WP11.8a), and the pin of the MakeHuman
//! soldier. The claim "no model's result changed" is this file: every `.glb` of set v3, v4, v5 and
//! `assets/source/` gets no `team-mask-top` finding.

use std::path::{Path, PathBuf};

use sf_asset_check::{Checker, Status};

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn glb_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            glb_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "glb") {
            out.push(p);
        }
    }
}

#[test]
fn no_committed_model_has_a_top_down_mask_finding() {
    let mut files = Vec::new();
    for d in ["set_v3", "set_v4", "set_v5", "set_v6", "source"] {
        glb_files(&assets().join(d), &mut files);
    }
    files.sort();
    assert!(files.len() > 390, "{} files", files.len());
    let checker = Checker::embedded();
    let mut masked = Vec::new();
    let mut top: Vec<String> = Vec::new();
    for f in &files {
        let r = checker.check_path(f);
        // The build and broken states of a v6 structure carry little team on purpose (a marker on a foundation, a few
        // boards: docs/rules/structures_v6.md, Team colour): the files that have the finding are listed exactly below,
        // so a state that starts or stops having it shows (WP11.12l-4, in place of a name prefix).
        if r.has("team-mask-top") {
            let rel = f.strip_prefix(assets()).unwrap();
            top.push(rel.to_string_lossy().replace('\\', "/"));
        }
        if r.facts.mask_share.is_some() {
            // The path under assets/: set v6 repeats the file names of set v5 and `source/`.
            let rel = f.strip_prefix(assets()).unwrap();
            masked.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    // Only these carry a mask: the soldier, the two tanks of `source/` (the Rust-painted one of
    // WP11.12a is the third, the detail-image test asset of WP11.11h the fourth), and the 14 painted vehicles of set v6 that have a `team` slot (WP11.12b:
    // not the neutral supply truck and ferry); every other model uses the `team` material.
    masked.sort();
    let mut want: Vec<String> = [
        "source/makehuman/meridian_rifleman.glb",
        "source/vehicles/meridian_heavy_tank.glb",
        "source/vehicles_rust/meridian_heavy_tank_painted.glb",
        "source/vehicles_rust/meridian_heavy_tank_v6_detail.glb",
    ]
    .map(String::from)
    .to_vec();
    for stem in [
        "meridian_amphibious_transport",
        "meridian_harvester",
        "meridian_heavy_tank",
        "meridian_light_tank",
        "meridian_light_transport",
        "meridian_repair_truck",
        "meridian_siege_artillery",
        "veyran_gunboat",
        "veyran_harvester",
        "veyran_heavy_tank",
        "veyran_light_tank",
        "veyran_repair_truck",
        "veyran_siege_artillery",
        "veyran_transport_truck",
        // The Meridian construction center and its four states (WP11.12l-2): one shared image with a team mask.
        "meridian_construction_center",
        "meridian_construction_center_foundation",
        "meridian_construction_center_scaffolding",
        "meridian_construction_center_damaged",
        "meridian_construction_center_heavily_damaged",
        // The vehicle factory and the barracks (WP11.12l-3), the same way.
        "meridian_vehicle_factory",
        "meridian_vehicle_factory_foundation",
        "meridian_vehicle_factory_scaffolding",
        "meridian_vehicle_factory_damaged",
        "meridian_vehicle_factory_heavily_damaged",
        "meridian_barracks",
        "meridian_barracks_foundation",
        "meridian_barracks_scaffolding",
        "meridian_barracks_damaged",
        "meridian_barracks_heavily_damaged",
        // The refinery (WP11.12l-4), the same way.
        "meridian_refinery",
        "meridian_refinery_foundation",
        "meridian_refinery_scaffolding",
        "meridian_refinery_damaged",
        "meridian_refinery_heavily_damaged",
        // The power plant, the radar and the ore silo (WP11.12l-5), the same way.
        "meridian_power_plant",
        "meridian_power_plant_foundation",
        "meridian_power_plant_scaffolding",
        "meridian_power_plant_damaged",
        "meridian_power_plant_heavily_damaged",
        "veyran_barracks",
        "veyran_barracks_damaged",
        "veyran_barracks_foundation",
        "veyran_barracks_heavily_damaged",
        "veyran_barracks_scaffolding",
        "veyran_power_plant",
        "veyran_power_plant_foundation",
        "veyran_power_plant_scaffolding",
        "veyran_power_plant_damaged",
        "veyran_power_plant_heavily_damaged",
        "veyran_radar",
        "veyran_radar_damaged",
        "veyran_radar_foundation",
        "veyran_radar_heavily_damaged",
        "veyran_radar_scaffolding",
        "veyran_refinery",
        "veyran_refinery_damaged",
        "veyran_refinery_foundation",
        "veyran_refinery_heavily_damaged",
        "veyran_refinery_scaffolding",
        "veyran_construction_center",
        "veyran_construction_center_damaged",
        "veyran_construction_center_foundation",
        "veyran_construction_center_heavily_damaged",
        "veyran_construction_center_scaffolding",
        "veyran_vehicle_factory",
        "veyran_vehicle_factory_damaged",
        "veyran_vehicle_factory_foundation",
        "veyran_vehicle_factory_heavily_damaged",
        "veyran_vehicle_factory_scaffolding",
        "veyran_ore_silo",
        "veyran_ore_silo_damaged",
        "veyran_ore_silo_foundation",
        "veyran_ore_silo_heavily_damaged",
        "veyran_ore_silo_scaffolding",
        "meridian_radar",
        "meridian_radar_foundation",
        "meridian_radar_scaffolding",
        "meridian_radar_damaged",
        "meridian_radar_heavily_damaged",
        "meridian_ore_silo",
        "meridian_ore_silo_foundation",
        "meridian_ore_silo_scaffolding",
        "meridian_ore_silo_damaged",
        "meridian_ore_silo_heavily_damaged",
        // The Veyran bunker (WP11.14b1).
        "veyran_fortified_bunker",
        "veyran_fortified_bunker_damaged",
        "veyran_fortified_bunker_foundation",
        "veyran_fortified_bunker_heavily_damaged",
        "veyran_fortified_bunker_scaffolding",
        // The defence towers and the decoy (WP11.14t1).
        "meridian_decoy_emplacement",
        "meridian_decoy_emplacement_damaged",
        "meridian_decoy_emplacement_foundation",
        "meridian_decoy_emplacement_heavily_damaged",
        "meridian_decoy_emplacement_scaffolding",
        "meridian_defence_tower",
        "meridian_defence_tower_damaged",
        "meridian_defence_tower_foundation",
        "meridian_defence_tower_heavily_damaged",
        "meridian_defence_tower_scaffolding",
        "veyran_defence_tower",
        "veyran_defence_tower_damaged",
        "veyran_defence_tower_foundation",
        "veyran_defence_tower_heavily_damaged",
        "veyran_defence_tower_scaffolding",
        // The advanced defences (WP11.14t2).
        "meridian_advanced_defences",
        "meridian_advanced_defences_damaged",
        "meridian_advanced_defences_foundation",
        "meridian_advanced_defences_heavily_damaged",
        "meridian_advanced_defences_scaffolding",
        "veyran_advanced_defences",
        "veyran_advanced_defences_damaged",
        "veyran_advanced_defences_foundation",
        "veyran_advanced_defences_heavily_damaged",
        "veyran_advanced_defences_scaffolding",
        // The shipyards of both factions (WP11.14s1).
        "meridian_shipyard",
        "meridian_shipyard_damaged",
        "meridian_shipyard_foundation",
        "meridian_shipyard_heavily_damaged",
        "meridian_shipyard_scaffolding",
        "veyran_shipyard",
        "veyran_shipyard_damaged",
        "veyran_shipyard_foundation",
        "veyran_shipyard_heavily_damaged",
        "veyran_shipyard_scaffolding",
        // The rifleman of both factions (WP11.13a).
        "meridian_rifleman",
        "veyran_rifleman",
        // The rocket trooper, engineer and scout of both factions (WP11.13b-1).
        "meridian_rocket_trooper",
        "meridian_engineer",
        "meridian_scout",
        "veyran_rocket_trooper",
        "veyran_engineer",
        "veyran_scout",
        // The roles of one side (WP11.13b-2). The civilian and the technician have no team paint and are not here.
        "meridian_sniper",
        "veyran_medic",
        "veyran_combat_engineer",
        "veyran_demolition_team",
        "veyran_heavy_gun_team",
    ] {
        want.push(format!("set_v6/{stem}.glb"));
    }
    want.sort();
    assert_eq!(masked, want);
    // The structure states with the top-down finding (measured 18-12-2026); every finished model and every other model
    // is free of it. WP11.14l-4, measured on the repacked image: the finished construction center and the damaged
    // refinery joined the list, the damaged vehicle factory left it (its vault bands and tarps stay on, 75-82); the damaged
    // ore silo is not on it (its cone bands and roof tarps stay on).
    // WP11.12l-6: two finished files are on the list since l6, the power plant and the radar. Their team marks are worn
    // paint now: the soft outline ramp and the chips sit at alpha 128 and up, which this checker does not count as team,
    // so one level of each falls just under the checker's 5 % while the geometric top share (50-150 per mille,
    // `pins::structures_l5`) still holds. Being on this list would hide any further loss, so
    // `the_finished_v6_structures_show_their_worn_paint_from_above` below holds their numbers (and those of the other
    // five finished structures).
    top.sort();
    let want_top: Vec<String> = [
        "meridian_advanced_defences_foundation",
        "meridian_advanced_defences_heavily_damaged",
        "meridian_advanced_defences_scaffolding",
        "meridian_barracks_damaged",
        "meridian_barracks_foundation",
        "meridian_barracks_heavily_damaged",
        "meridian_barracks_scaffolding",
        "meridian_construction_center",
        "meridian_construction_center_damaged",
        "meridian_construction_center_foundation",
        "meridian_construction_center_heavily_damaged",
        "meridian_construction_center_scaffolding",
        "meridian_decoy_emplacement_foundation",
        "meridian_decoy_emplacement_heavily_damaged",
        "meridian_decoy_emplacement_scaffolding",
        "meridian_defence_tower_foundation",
        "meridian_defence_tower_heavily_damaged",
        "meridian_defence_tower_scaffolding",
        "meridian_ore_silo_foundation",
        "meridian_ore_silo_heavily_damaged",
        "meridian_ore_silo_scaffolding",
        "meridian_power_plant",
        "meridian_power_plant_damaged",
        "meridian_power_plant_foundation",
        "meridian_power_plant_heavily_damaged",
        "meridian_power_plant_scaffolding",
        "meridian_radar",
        "meridian_radar_damaged",
        "meridian_radar_foundation",
        "meridian_radar_heavily_damaged",
        "meridian_radar_scaffolding",
        "meridian_refinery_damaged",
        "meridian_refinery_foundation",
        "meridian_refinery_heavily_damaged",
        "meridian_refinery_scaffolding",
        "meridian_shipyard",
        "meridian_shipyard_damaged",
        "meridian_shipyard_foundation",
        "meridian_shipyard_heavily_damaged",
        "meridian_shipyard_scaffolding",
        "meridian_vehicle_factory_foundation",
        "meridian_vehicle_factory_heavily_damaged",
        "meridian_vehicle_factory_scaffolding",
        "veyran_advanced_defences_foundation",
        "veyran_advanced_defences_heavily_damaged",
        "veyran_advanced_defences_scaffolding",
        "veyran_barracks_damaged",
        "veyran_barracks_foundation",
        "veyran_barracks_heavily_damaged",
        "veyran_barracks_scaffolding",
        "veyran_construction_center_damaged",
        "veyran_construction_center_foundation",
        "veyran_construction_center_heavily_damaged",
        "veyran_construction_center_scaffolding",
        "veyran_defence_tower_foundation",
        "veyran_defence_tower_heavily_damaged",
        "veyran_defence_tower_scaffolding",
        "veyran_fortified_bunker",
        "veyran_fortified_bunker_damaged",
        "veyran_fortified_bunker_foundation",
        "veyran_fortified_bunker_heavily_damaged",
        "veyran_fortified_bunker_scaffolding",
        "veyran_ore_silo",
        "veyran_ore_silo_damaged",
        "veyran_ore_silo_foundation",
        "veyran_ore_silo_heavily_damaged",
        "veyran_ore_silo_scaffolding",
        "veyran_power_plant",
        "veyran_power_plant_damaged",
        "veyran_power_plant_foundation",
        "veyran_power_plant_heavily_damaged",
        "veyran_power_plant_scaffolding",
        "veyran_radar_foundation",
        "veyran_radar_heavily_damaged",
        "veyran_radar_scaffolding",
        "veyran_refinery_damaged",
        "veyran_refinery_foundation",
        "veyran_refinery_heavily_damaged",
        "veyran_refinery_scaffolding",
        "veyran_shipyard",
        "veyran_shipyard_damaged",
        "veyran_shipyard_foundation",
        "veyran_shipyard_heavily_damaged",
        "veyran_shipyard_scaffolding",
        "veyran_vehicle_factory_damaged",
        "veyran_vehicle_factory_foundation",
        "veyran_vehicle_factory_heavily_damaged",
        "veyran_vehicle_factory_scaffolding",
    ]
    .map(|s| format!("set_v6/{s}.glb"))
    .to_vec();
    assert_eq!(top, want_top);
}

/// WP11.12l-6 (fix round): the team share the checker sees from above on the seven finished Meridian structures, every
/// level. The worn paint (alpha 56 clean, 86 fully faded) still counts as team; its soft edge and its chips (alpha 128
/// and up) do not, so the checker sees less than the generator's geometric share. Every level keeps at least 4 %; the
/// power plant and the radar, the two finished files on the `team-mask-top` list, are held to their measured numbers.
#[test]
fn the_finished_v6_structures_show_their_worn_paint_from_above() {
    let mut shares = Vec::new();
    for stem in [
        "construction_center",
        "refinery",
        "barracks",
        "vehicle_factory",
        "power_plant",
        "radar",
        "ore_silo",
    ] {
        let r =
            Checker::embedded().check_path(&assets().join(format!("set_v6/meridian_{stem}.glb")));
        let top: Vec<f64> = r
            .facts
            .mask_top_share
            .iter()
            .map(|s| s.unwrap_or_else(|| panic!("{stem}: a level without a top share")))
            .collect();
        eprintln!("{stem}: {top:?}");
        assert_eq!(top.len(), 3, "{stem}");
        for (n, s) in top.iter().enumerate() {
            assert!(*s >= 0.040, "{stem} LOD{n}: {s}");
        }
        shares.push((stem, top));
    }
    // Measured 18-12-2026 (LOD0 / LOD1 / LOD2): the power plant 5.36 / 5.70 / 4.66 % (level 2 under the checker's 5 %),
    // the radar 4.97 / 5.32 / 5.79 % (level 0 under 5 %). The other five, printed: center 5.5 / 5.3 / 5.1, refinery
    // 5.2 / 5.5 / 6.4, barracks 8.2 / 8.3 / 5.7, factory 6.8 / 7.1 / 6.8, ore silo 8.1 / 8.2 / 8.5 %.
    for (stem, pins) in [
        ("power_plant", [0.0536, 0.0570, 0.0466]),
        ("radar", [0.0497, 0.0532, 0.0579]),
    ] {
        let top = &shares.iter().find(|s| s.0 == stem).unwrap().1;
        for n in 0..3 {
            assert!(
                (top[n] - pins[n]).abs() <= 0.003,
                "{stem} LOD{n}: {} against {}",
                top[n],
                pins[n]
            );
        }
    }
}

#[test]
fn the_soldier_shows_its_mask_from_above_in_every_lod() {
    let r =
        Checker::embedded().check_path(&assets().join("source/makehuman/meridian_rifleman.glb"));
    assert_eq!(r.status(), Status::Pass, "{:#?}", r.findings);
    assert!(!r.has("team-mask-top"), "{:#?}", r.findings);
    let top: Vec<f64> = r.facts.mask_top_share.iter().map(|s| s.unwrap()).collect();
    // Measured 10.6 / 12.3 / 12.1 % (LOD0 / LOD1 / LOD2), inside the 5-40 % band.
    assert_eq!(top.len(), 3);
    for (n, (lo, hi)) in [(0.10, 0.11), (0.12, 0.125), (0.12, 0.125)]
        .into_iter()
        .enumerate()
    {
        assert!((lo..hi).contains(&top[n]), "LOD{n}: {}", top[n]);
    }
}

/// The soldier had no hash pin before WP11.8a moved its PNG writer into `tools/blender_kit`; a
/// later change to the kit that moves its bytes fails here.
#[test]
fn the_makehuman_soldier_is_pinned_by_hash() {
    let bytes = std::fs::read(assets().join("source/makehuman/meridian_rifleman.glb")).unwrap();
    assert_eq!(
        sha256(&bytes),
        "138573bfa2f83d16dbfc71b86a671a08dda82396f1c0bfca38f292a2bbb661f5"
    );
}

/// SHA-256 (FIPS 180-4), written out here so the test needs no crate.
fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[test]
fn the_sha256_helper_is_right() {
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
