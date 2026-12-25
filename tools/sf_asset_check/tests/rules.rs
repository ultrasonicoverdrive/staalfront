//! One test per rule family, each on a tiny `.glb` built in `common`.

mod common;

use common::{
    Model, Part, add_second_figure, decor, infantry, patch_json, scene_per_lod, tank, wreck,
};
use sf_asset_check::class::Class;
use sf_asset_check::{Checker, FileReport, Status};

fn check(file: &str, m: &Model) -> FileReport {
    Checker::embedded().check_bytes(file, &m.bytes())
}

fn assert_clean(r: &FileReport) {
    assert!(r.findings.is_empty(), "{:#?}", r.findings);
    assert_eq!(r.status(), Status::Pass);
}

/// The messages of the findings of one rule, for `contains` checks.
fn messages(r: &FileReport, rule: &str) -> String {
    r.findings
        .iter()
        .filter(|f| f.rule == rule)
        .map(|f| f.message.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

// ---------------------------------------------------------------- the good cases

#[test]
fn a_correct_infantry_model_has_no_findings() {
    let r = check(
        "meridian_rifleman.glb",
        &infantry("meridian_rifleman", 0.30),
    );
    assert_clean(&r);
    assert_eq!(r.facts.triangles, [72, 72, 24]);
    assert_eq!(r.facts.budget, Some([1500, 320, 60]));
    assert_eq!(r.facts.materials, 2);
    for share in &r.facts.team_share {
        assert!((share.unwrap() - 0.30).abs() < 0.02, "{share:?}");
    }
}

#[test]
fn a_correct_wreck_decor_and_tank_have_no_findings() {
    assert_clean(&check(
        "neutral_wreck_medium_vehicle.glb",
        &wreck("neutral_wreck_medium_vehicle"),
    ));
    assert_clean(&check("neutral_tree_pine.glb", &decor("neutral_tree_pine")));
    assert_clean(&check(
        "veyran_light_tank.glb",
        &tank("veyran_light_tank", 0.30),
    ));
}

// ---------------------------------------------------------------- names and classes

#[test]
fn a_bad_file_name_is_a_failure() {
    let m = infantry("meridian_rifleman", 0.30);
    for bad in ["rifleman.glb", "Meridian_rifleman.glb", "meridian_.glb"] {
        let r = check(bad, &m);
        assert!(r.failed("file-name"), "{bad}: {:#?}", r.findings);
    }
}

#[test]
fn lod_roots_must_be_named_after_the_file() {
    let r = check("meridian_scout.glb", &infantry("meridian_rifleman", 0.30));
    assert!(r.failed("lod-roots"));
    assert!(messages(&r, "lod-roots").contains("meridian_scout_LOD<n>"));
}

#[test]
fn an_unknown_role_cannot_get_a_budget_class() {
    let r = check(
        "meridian_spaceship.glb",
        &infantry("meridian_spaceship", 0.30),
    );
    assert!(r.failed("class"));
    assert_eq!(r.facts.class, None);
    // Nothing else is judged without a class, and nothing else is wrong.
    assert_eq!(r.findings.len(), 1, "{:#?}", r.findings);
}

#[test]
fn fences_cliff_edges_and_rubble_heaps_are_decor_with_the_decor_budget() {
    for stem in [
        "neutral_fence",
        "neutral_cliff_edge",
        "neutral_rubble_1x1",
        "neutral_rubble_4x5",
    ] {
        let r = check(&format!("{stem}.glb"), &decor(stem));
        assert_clean(&r);
        assert_eq!(r.facts.class, Some(Class::Decor), "{stem}");
        assert_eq!(r.facts.budget, Some([1500, 500, 150]), "{stem}");
    }
    // Over the decor budget still fails (LOD2 may have 150 triangles).
    let mut m = decor("neutral_rubble_2x2");
    m.part_mut(2, "trunk").reps = 13;
    let r = check("neutral_rubble_2x2.glb", &m);
    assert!(r.failed("budget"), "{:#?}", r.findings);
    // A fence is neutral: under a faction prefix it is only a remark.
    let r = check("veyran_fence.glb", &decor("veyran_fence"));
    assert!(!r.failed("class") && r.has("faction"), "{:#?}", r.findings);
    // Names that only start like a decor role are still unknown.
    for stem in ["neutral_fencing", "neutral_cliff", "neutral_rubbles"] {
        let r = check(&format!("{stem}.glb"), &decor(stem));
        assert!(r.failed("class"), "{stem}: {:#?}", r.findings);
    }
}

#[test]
fn a_role_for_the_other_faction_is_a_warning() {
    // The sniper is a Meridian role in unit_defs.ron.
    let r = check("veyran_sniper.glb", &infantry("veyran_sniper", 0.30));
    assert!(r.has("faction") && !r.failed("faction"));
    assert_eq!(r.status(), Status::Warn);
}

// ---------------------------------------------------------------- LODs

#[test]
fn a_missing_lod_is_a_failure_and_an_extra_one_a_warning() {
    let mut m = infantry("meridian_rifleman", 0.30);
    m.lods.pop();
    let r = check("meridian_rifleman.glb", &m);
    assert!(r.failed("lod-roots"));
    assert!(messages(&r, "lod-roots").contains("meridian_rifleman_LOD2 is missing"));

    let mut m = infantry("meridian_rifleman", 0.30);
    m.lods.push(m.lods[2].clone());
    let r = check("meridian_rifleman.glb", &m);
    assert!(
        r.has("lod-roots") && !r.failed("lod-roots"),
        "{:#?}",
        r.findings
    );
}

#[test]
fn a_scene_per_lod_is_judged_exactly_like_one_scene() {
    let checker = Checker::embedded();
    let cases = [
        ("meridian_rifleman", infantry("meridian_rifleman", 0.30)),
        ("veyran_light_tank", tank("veyran_light_tank", 0.30)),
        (
            "neutral_wreck_medium_vehicle",
            wreck("neutral_wreck_medium_vehicle"),
        ),
        ("neutral_tree_pine", decor("neutral_tree_pine")),
    ];
    for (stem, model) in cases {
        let file = format!("{stem}.glb");
        let one = model.bytes();
        let per_lod = scene_per_lod(&one);
        assert_ne!(one, per_lod, "{stem}: the fixture really has three scenes");
        assert!(
            String::from_utf8_lossy(&per_lod).contains("\"name\":\"LOD2\""),
            "{stem}"
        );
        let (a, b) = (
            checker.check_bytes(&file, &one),
            checker.check_bytes(&file, &per_lod),
        );
        assert_clean(&b);
        assert_eq!(a, b, "{stem}: same facts and findings in both layouts");
    }
}

#[test]
fn a_broken_scene_per_lod_file_is_a_failure_with_the_reason() {
    let checker = Checker::embedded();
    let bytes = infantry("meridian_rifleman", 0.30).bytes();
    // The root node numbers of scenes LOD1 and LOD2 in the fixture.
    let root = |json: &str, n: u32| {
        let head = format!("\"name\":\"LOD{n}\",\"nodes\":[");
        let from = json.find(&head).unwrap() + head.len();
        json[from..from + json[from..].find(']').unwrap()].to_owned()
    };
    let per_lod = scene_per_lod(&bytes);
    // A scene that holds another level's root, and one with two roots.
    for (swap, needle) in [
        (true, "scene LOD1 holds the root"),
        (false, "exactly one root"),
    ] {
        let broken = patch_json(&per_lod, |json| {
            let (x, y) = (root(&json, 1), root(&json, 2));
            let (lod1, lod2) = (
                format!("\"name\":\"LOD1\",\"nodes\":[{x}]"),
                format!("\"name\":\"LOD2\",\"nodes\":[{y}]"),
            );
            if swap {
                json.replace(&lod1, "LOD1_TMP")
                    .replace(&lod2, &format!("\"name\":\"LOD2\",\"nodes\":[{x}]"))
                    .replace("LOD1_TMP", &format!("\"name\":\"LOD1\",\"nodes\":[{y}]"))
            } else {
                json.replace(&lod1, &format!("\"name\":\"LOD1\",\"nodes\":[{x},{y}]"))
            }
        });
        let r = checker.check_bytes("meridian_rifleman.glb", &broken);
        assert!(r.failed("glb"), "{needle}: {:#?}", r.findings);
        assert!(messages(&r, "glb").contains(needle), "{needle}: {r:#?}");
    }
    // A file with two scenes named LOD0 and LOD1 lacks LOD2, as always.
    let mut m = infantry("meridian_rifleman", 0.30);
    m.lods.pop();
    let r = checker.check_bytes("meridian_rifleman.glb", &scene_per_lod(&m.bytes()));
    assert!(r.failed("lod-roots"), "{:#?}", r.findings);
    assert!(messages(&r, "lod-roots").contains("meridian_rifleman_LOD2 is missing"));
}

#[test]
fn every_lod_has_the_same_nodes_and_the_same_origin() {
    let mut m = infantry("meridian_rifleman", 0.30);
    m.remove_part(1, "arm_l");
    let r = check("meridian_rifleman.glb", &m);
    assert!(r.failed("lod-structure"));
    assert!(messages(&r, "lod-structure").contains("arm_l"));

    let mut m = infantry("meridian_rifleman", 0.30);
    m.lods[2].origin = [0.0, 0.0, 0.5];
    let r = check("meridian_rifleman.glb", &m);
    assert!(r.failed("lod-origin"), "{:#?}", r.findings);
}

#[test]
fn a_lod_of_another_size_is_a_warning_only() {
    let mut m = infantry("meridian_rifleman", 0.30);
    m.part_mut(2, "torso").boxes = vec![([-0.6, 0.0, -0.2], [0.6, 1.7, 0.2])];
    let r = check("meridian_rifleman.glb", &m);
    assert!(
        r.has("lod-size") && !r.failed("lod-size"),
        "{:#?}",
        r.findings
    );
    assert!(messages(&r, "lod-size").contains("LOD2"));
}

// ---------------------------------------------------------------- budgets

#[test]
fn infantry_over_the_budget_fails_on_the_level_that_is_over() {
    let mut m = infantry("meridian_rifleman", 0.30);
    m.part_mut(0, "torso").reps = 130; // 1,560 + 60 triangles
    let r = check("meridian_rifleman.glb", &m);
    assert!(r.failed("budget"));
    let said = messages(&r, "budget");
    assert!(
        said.contains("LOD0 has 1620") && !said.contains("LOD1"),
        "{said}"
    );
}

#[test]
fn the_decor_budget_is_150_for_lod2_and_the_infantry_budget_60() {
    // 12 triangles a box: 12 boxes = 144, 13 = 156.
    let mut d = decor("neutral_tree_pine");
    for lod in 0..3 {
        d.part_mut(lod, "trunk").reps = 12;
    }
    assert_clean(&check("neutral_tree_pine.glb", &d));
    for lod in 0..3 {
        d.part_mut(lod, "trunk").reps = 13;
    }
    let r = check("neutral_tree_pine.glb", &d);
    assert!(r.failed("budget"));
    assert!(messages(&r, "budget").contains("LOD2 has 156"));

    // The same 72 triangles in LOD2 of a figure are over 60.
    let mut m = infantry("meridian_rifleman", 0.30);
    m.lods[2] = m.lods[1].clone();
    let r = check("meridian_rifleman.glb", &m);
    assert!(
        messages(&r, "budget").contains("LOD2 has 72"),
        "{:#?}",
        r.findings
    );
    // ... but fine for a wreck, which has the vehicle budget.
    let mut w = wreck("neutral_wreck_light_vehicle");
    for lod in 0..3 {
        w.part_mut(lod, "hull").reps = 5; // 5 hull boxes + turret + barrel = 84
    }
    assert!(!check("neutral_wreck_light_vehicle.glb", &w).has("budget"));
}

#[test]
fn a_wreck_has_the_budget_of_a_vehicle_and_no_player_colour() {
    let mut w = wreck("meridian_wreck_heavy_tank");
    w.part_mut(0, "hull").reps = 330; // 330 boxes, turret and barrel: 3984
    let r = check("meridian_wreck_heavy_tank.glb", &w);
    assert_clean(&r);
    assert_eq!(r.facts.budget, Some([4000, 1200, 300]));
    w.part_mut(0, "hull").reps = 332;
    assert!(check("meridian_wreck_heavy_tank.glb", &w).failed("budget"));

    // A faction in its name does not ask for the team material, and the material is refused.
    let mut w = wreck("veyran_wreck_heavy_tank");
    w.materials[0].0 = "team".into();
    let r = check("veyran_wreck_heavy_tank.glb", &w);
    assert!(r.failed("team"), "{:#?}", r.findings);
}

/// A wreck with a team MASK in its texture (no `team` material) is refused too: it would show a player colour.
#[test]
fn a_team_mask_on_a_wreck_is_refused() {
    let mut w = wreck("veyran_wreck_heavy_tank");
    w.materials.truncate(1);
    for lod in 0..3 {
        for part in ["hull", "turret", "barrel"] {
            w.part_mut(lod, part).mat = 0;
        }
    }
    let bytes = w.masked_bytes(0, 128, 7, 1);
    let r = Checker::embedded().check_bytes("veyran_wreck_heavy_tank.glb", &bytes);
    assert!(r.failed("team"), "{:#?}", r.findings);
}

#[test]
fn two_figures_get_twice_the_infantry_budget() {
    let mut m = infantry("veyran_demolition_team", 0.30);
    add_second_figure(&mut m);
    m.part_mut(0, "torso").reps = 130; // 1,692 triangles in LOD0
    let r = check("veyran_demolition_team.glb", &m);
    assert!(r.facts.pair);
    assert_eq!(r.facts.budget, Some([3000, 640, 120]));
    assert!(!r.has("budget"), "{:#?}", r.findings);

    // One figure with the same triangles is over.
    let mut single = infantry("meridian_rifleman", 0.30);
    single.part_mut(0, "torso").reps = 135;
    assert!(check("meridian_rifleman.glb", &single).failed("budget"));
}

#[test]
fn the_demolition_team_must_have_its_second_figure() {
    // Named a two-figure role, but only one figure in the file.
    let r = check(
        "veyran_demolition_team.glb",
        &infantry("veyran_demolition_team", 0.30),
    );
    assert!(r.facts.pair);
    assert!(r.failed("nodes"));
    assert!(messages(&r, "nodes").contains("torso_2"));
}

// ---------------------------------------------------------------- materials and team

#[test]
fn more_than_six_materials_fails() {
    // A wreck has the node rules and the budget of vehicles, and not the decor material count.
    let mut m = wreck("neutral_wreck_medium_vehicle");
    while m.materials.len() < 6 {
        m.materials
            .push((format!("extra{}", m.materials.len()), [0.5; 3]));
    }
    assert_clean(&check("neutral_wreck_medium_vehicle.glb", &m)); // exactly 6
    m.materials.push(("one_too_many".into(), [0.5; 3]));
    let r = check("neutral_wreck_medium_vehicle.glb", &m);
    assert!(r.failed("materials"));
    assert!(messages(&r, "materials").contains("7 materials, at most 6"));
}

/// WP11.12o: decor, and so the map props (`neutral_prop_*`, role `prop`), may declare 12 materials.
#[test]
fn decor_and_props_may_have_twelve_materials() {
    for stem in ["neutral_tree_pine", "neutral_prop_pine"] {
        let mut m = decor(stem);
        for i in 1..12 {
            m.materials.push((format!("extra{i}"), [0.5; 3]));
        }
        let file = format!("{stem}.glb");
        let r = check(&file, &m);
        assert_eq!(r.facts.class, Some(Class::Decor), "{stem}");
        assert_clean(&r); // exactly 12
        m.materials.push(("one_too_many".into(), [0.5; 3]));
        let r = check(&file, &m);
        assert!(r.failed("materials"), "{stem}");
        assert!(messages(&r, "materials").contains("13 materials, at most 12"));
    }
}

// ---------------------------------------------------------------- textures (WP11.7b)

#[test]
fn a_textured_model_within_its_budget_passes() {
    let bytes = decor("neutral_tree_pine").textured_bytes(&[0], 1024);
    let r = Checker::embedded().check_bytes("neutral_tree_pine.glb", &bytes);
    assert_clean(&r);
    assert_eq!((r.facts.textures, r.facts.texture_side), (1, 1024));
    // Infantry at 512.
    let bytes = infantry("meridian_rifleman", 0.3).textured_bytes(&[0], 512);
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &bytes);
    assert_clean(&r);
}

#[test]
fn a_texture_over_the_class_budget_fails() {
    let bytes = decor("neutral_tree_pine").textured_bytes(&[0], 2048);
    let r = Checker::embedded().check_bytes("neutral_tree_pine.glb", &bytes);
    assert!(r.failed("textures"), "{:#?}", r.findings);
    assert!(
        messages(&r, "textures").contains("a 2048x2048 texture; the decor budget is 1024x1024"),
        "{}",
        messages(&r, "textures")
    );
    assert!(!r.failed("engine-load"), "the engine takes 2048");

    // Three textures on infantry (budget 2).
    let mut m = infantry("meridian_rifleman", 0.3);
    m.materials.push(("boots".into(), [0.2; 3]));
    m.materials.push(("skin".into(), [0.7; 3]));
    let torso = m.lods[0].parts[0].clone();
    // Each its own part (a node with a child is a part): one texture per part.
    for lod in &mut m.lods {
        let mut a = torso.clone().mat(2).child(Part::new("boots_end"));
        a.name = "boots".into();
        let mut b = torso.clone().mat(3).child(Part::new("skin_end"));
        b.name = "skin".into();
        lod.parts.push(a);
        lod.parts.push(b);
    }
    let r =
        Checker::embedded().check_bytes("meridian_rifleman.glb", &m.textured_bytes(&[0, 2, 3], 64));
    assert!(
        messages(&r, "textures").contains("3 textures; the infantry budget is 2"),
        "{:#?}",
        r.findings
    );
}

#[test]
fn an_external_or_oversized_image_fails_the_engine_load() {
    let bytes = decor("neutral_tree_pine").bytes();
    let external = patch_json(&bytes, |j| {
        j.replace(
            "\"buffers\"",
            "\"images\":[{\"uri\":\"a.png\"}],\"textures\":[{\"source\":0}],\"buffers\"",
        )
        .replace(
            "\"pbrMetallicRoughness\":{",
            "\"pbrMetallicRoughness\":{\"baseColorTexture\":{\"index\":0},",
        )
    });
    let r = Checker::embedded().check_bytes("neutral_tree_pine.glb", &external);
    assert!(r.failed("engine-load"), "{:#?}", r.findings);
    assert!(messages(&r, "engine-load").contains("external image URI"));

    let big = decor("neutral_tree_pine").textured_bytes(&[0], 4096);
    let r = Checker::embedded().check_bytes("neutral_tree_pine.glb", &big);
    assert!(messages(&r, "engine-load").contains("larger than 2048x2048"));
}

#[test]
fn an_emissive_material_is_a_warning() {
    let bytes = decor("neutral_tree_pine").bytes();
    let lit = patch_json(&bytes, |j| {
        j.replacen(
            "\"pbrMetallicRoughness\"",
            "\"emissiveFactor\":[1.0,0.5,0.0],\"pbrMetallicRoughness\"",
            1,
        )
    });
    let r = Checker::embedded().check_bytes("neutral_tree_pine.glb", &lit);
    assert!(
        r.has("materials") && !r.failed("materials"),
        "{:#?}",
        r.findings
    );
    assert!(messages(&r, "materials").contains("bark"));
}

#[test]
fn neutral_objects_have_no_team_material_and_factions_must() {
    let r = check("neutral_civilian.glb", &infantry("neutral_civilian", 0.30));
    assert!(r.failed("team"));
    assert!(messages(&r, "team").contains("neutral"));

    let mut m = infantry("meridian_rifleman", 0.30);
    m.materials.truncate(1);
    for lod in 0..3 {
        m.part_mut(lod, "head").mat = 0;
    }
    let r = check("meridian_rifleman.glb", &m);
    assert!(r.failed("team"));
    assert!(messages(&r, "team").contains("needs a material named team"));
}

#[test]
fn the_team_material_must_show_in_lod0() {
    let mut m = infantry("meridian_rifleman", 0.30);
    m.part_mut(0, "head").mat = 0;
    let r = check("meridian_rifleman.glb", &m);
    assert!(r.failed("team"));
    assert!(messages(&r, "team").contains("no team triangles"));
}

#[test]
fn team_must_be_twenty_to_forty_percent_of_the_top_view_of_lod0() {
    for (share, ok) in [
        (0.05, false),
        (0.19, false),
        (0.25, true),
        (0.38, true),
        (0.60, false),
    ] {
        let r = check(
            "meridian_rifleman.glb",
            &infantry("meridian_rifleman", share),
        );
        assert_eq!(
            !r.failed("team-share"),
            ok,
            "share {share}: {:#?}",
            r.findings
        );
    }
    let r = check(
        "meridian_rifleman.glb",
        &infantry("meridian_rifleman", 0.05),
    );
    assert!(messages(&r, "team-share").contains("LOD0"));
}

#[test]
fn team_outside_the_range_in_a_smaller_lod_is_a_warning() {
    let mut m = infantry("meridian_rifleman", 0.30);
    m.part_mut(2, "head").boxes = vec![([-0.3, 1.7, -0.2], [0.18, 1.75, 0.2])]; // 80 %
    let r = check("meridian_rifleman.glb", &m);
    assert!(
        r.has("team-share") && !r.failed("team-share"),
        "{:#?}",
        r.findings
    );
    assert!(messages(&r, "team-share").contains("LOD2"));
}

// ---------------------------------------------------------------- bounds

#[test]
fn the_lowest_point_must_be_on_the_ground() {
    let at = |y: f32| {
        let mut m = infantry("meridian_rifleman", 0.30);
        for lod in &mut m.lods {
            lod.origin = [0.0, y, 0.0];
        }
        check("meridian_rifleman.glb", &m)
    };
    assert!(!at(0.0).has("ground"));
    assert!(!at(0.04).has("ground"), "within 5 cm");
    let sunk = at(-0.1);
    assert!(sunk.has("ground") && !sunk.failed("ground"), "a warning");
    assert!(at(0.5).failed("ground"), "floating");
    assert!(at(-0.5).failed("ground"), "buried");
}

#[test]
fn a_vessel_floats_on_y_zero() {
    let at = |stem: &str, y: f32| {
        let mut m = wreck(stem);
        for lod in &mut m.lods {
            lod.origin = [0.0, y, 0.0];
        }
        check(&format!("{stem}.glb"), &m)
    };
    // Waterline inside the hull (Y -0.5 to 0.5): fine for a vessel ...
    let v = at("neutral_wreck_vessel", -0.5);
    assert!(v.facts.vessel);
    assert!(!v.has("ground"), "{:#?}", v.findings);
    // ... a warning when the whole hull is above the water ...
    assert!(at("neutral_wreck_vessel", 0.0).has("ground"));
    // ... and a failure for a land wreck that sinks into the ground.
    assert!(at("neutral_wreck_light_vehicle", -0.5).failed("ground"));
}

/// A part of the bridge kit hangs under the deck top on purpose, 1.2 m at most (`BRIDGE_DEPTH`).
#[test]
fn a_bridge_part_may_hang_120_cm_under_the_deck_and_no_deeper() {
    let at = |stem: &str, y: f32| {
        let mut m = decor(stem);
        for lod in &mut m.lods {
            lod.origin = [0.0, y, 0.0];
        }
        check(&format!("{stem}.glb"), &m)
    };
    for stem in ["neutral_bridge_side", "neutral_bridge_float_end"] {
        assert!(!at(stem, -1.15).has("ground"), "{stem}");
        assert!(at(stem, -1.25).failed("ground"), "{stem}");
    }
    // Other decor keeps the ground rule.
    assert!(at("neutral_tree_pine", -1.15).failed("ground"));
}

#[test]
fn vehicles_are_longer_along_x_and_infantry_stand_up() {
    let mut w = wreck("neutral_wreck_medium_vehicle");
    for lod in 0..3 {
        w.part_mut(lod, "hull").boxes = vec![([-1.0, 0.0, -2.0], [1.0, 1.0, 2.0])];
    }
    let r = check("neutral_wreck_medium_vehicle.glb", &w);
    assert!(r.failed("orientation"));
    assert!(messages(&r, "orientation").contains("+X"));

    let mut m = infantry("meridian_rifleman", 0.30);
    // Lying on its back: 1.7 m long along X, 0.55 m high.
    m.part_mut(0, "torso").boxes = vec![([-0.85, 0.0, -0.2], [0.85, 0.5, 0.2])];
    m.part_mut(0, "head").boxes = vec![([-0.85, 0.5, -0.2], [-0.5, 0.55, 0.2])];
    let r = check("meridian_rifleman.glb", &m);
    assert!(r.failed("orientation"));
    assert!(messages(&r, "orientation").contains("stand along +Y"));
}

#[test]
fn an_ore_field_fits_one_cell_and_the_origin_is_under_the_middle() {
    let mut f = decor("neutral_ore_field_stage_04");
    for lod in 0..3 {
        f.part_mut(lod, "trunk").boxes = vec![([-2.25, 0.0, -2.0], [2.25, 0.5, 2.0])];
    }
    let r = check("neutral_ore_field_stage_04.glb", &f);
    assert!(
        r.has("footprint") && !r.failed("footprint"),
        "{:#?}",
        r.findings
    );

    let mut off = decor("neutral_tree_pine");
    for lod in 0..3 {
        off.part_mut(lod, "trunk").boxes = vec![([0.0, 0.0, -1.0], [2.0, 6.0, 1.0])];
    }
    let r = check("neutral_tree_pine.glb", &off);
    assert!(r.has("origin") && !r.failed("origin"), "{:#?}", r.findings);
}

// ---------------------------------------------------------------- node names

#[test]
fn infantry_need_their_six_nodes() {
    let mut m = infantry("meridian_rifleman", 0.30);
    for lod in 0..3 {
        m.remove_part(lod, "arm_r");
    }
    let r = check("meridian_rifleman.glb", &m);
    assert!(r.failed("nodes"));
    assert!(messages(&r, "nodes").contains("arm_r"));
}

#[test]
fn a_wreck_needs_a_hull_and_empty_fx_nodes() {
    let mut m = wreck("neutral_wreck_medium_vehicle");
    for lod in 0..3 {
        m.remove_part(lod, "fx_smoke_1");
    }
    let r = check("neutral_wreck_medium_vehicle.glb", &m);
    assert!(r.failed("fx-nodes"));
    assert!(messages(&r, "fx-nodes").contains("fx_smoke_"));

    let mut m = wreck("neutral_wreck_medium_vehicle");
    for lod in 0..3 {
        *m.part_mut(lod, "fx_fire_1") = Part::new("fx_fire_1").boxed([0.0; 3], [0.1; 3]);
    }
    let r = check("neutral_wreck_medium_vehicle.glb", &m);
    assert!(messages(&r, "fx-nodes").contains("must be an empty node"));

    let mut m = wreck("neutral_wreck_medium_vehicle");
    for lod in 0..3 {
        m.remove_part(lod, "hull");
        m.lods[lod]
            .parts
            .push(Part::new("body").boxed([-2.0, 0.0, -1.0], [2.0, 1.0, 1.0]));
    }
    let r = check("neutral_wreck_medium_vehicle.glb", &m);
    assert!(messages(&r, "nodes").contains("no node called hull"));
}

#[test]
fn turret_hangs_under_hull_and_barrel_under_turret() {
    // A wreck's turret may lie off the hull, directly under the root (the
    // delivered heavy wreck): allowed, like a missing turret.
    let mut m = wreck("neutral_wreck_heavy_vehicle");
    for lod in 0..3 {
        let turret = m.part_mut(lod, "turret").clone();
        m.remove_part(lod, "turret");
        m.lods[lod].parts.push(turret);
    }
    assert_clean(&check("neutral_wreck_heavy_vehicle.glb", &m));

    // A living vehicle's turret must hang under the hull.
    let mut t = tank("veyran_light_tank", 0.30);
    for lod in 0..3 {
        t.remove_part(lod, "turret");
        t.lods[lod]
            .parts
            .push(Part::new("turret").child(Part::new("barrel")));
    }
    let r = check("veyran_light_tank.glb", &t);
    assert!(r.failed("nodes"));
    assert!(messages(&r, "nodes").contains("turret hangs under the root"));

    // The load of a bin (a harvester's ore) belongs under the hull.
    let mut h = tank("veyran_light_tank", 0.30);
    for lod in 0..3 {
        h.part_mut(lod, "turret")
            .children
            .push(Part::new("load").boxed([-0.2, 0.0, -0.2], [0.2, 0.2, 0.2]));
    }
    let r = check("veyran_light_tank.glb", &h);
    assert!(messages(&r, "nodes").contains("load hangs under turret"));

    // A barrel must hang under the turret, also on a wreck.
    let mut w = wreck("neutral_wreck_medium_vehicle");
    for lod in 0..3 {
        let barrel = w.part_mut(lod, "barrel").clone();
        w.remove_part(lod, "barrel");
        w.part_mut(lod, "hull").children.push(barrel);
    }
    let r = check("neutral_wreck_medium_vehicle.glb", &w);
    assert!(r.failed("nodes"));
    assert!(messages(&r, "nodes").contains("barrel hangs under hull"));
}

#[test]
fn a_wreck_may_lose_its_turret_but_a_vehicle_keeps_the_nodes() {
    let mut w = wreck("neutral_wreck_light_vehicle");
    for lod in 0..3 {
        w.remove_part(lod, "turret");
    }
    assert_clean(&check("neutral_wreck_light_vehicle.glb", &w));

    let mut t = tank("veyran_light_tank", 0.30);
    for lod in 0..3 {
        t.remove_part(lod, "turret");
    }
    let r = check("veyran_light_tank.glb", &t);
    assert!(r.has("nodes") && !r.failed("nodes"), "{:#?}", r.findings);
}

#[test]
fn a_turret_or_barrel_that_is_a_plain_mesh_node_is_fine() {
    // The engine loader makes a node named turret or barrel a rigged part
    // whatever it holds, so a childless mesh node needs no empty frame node
    // around it (the old `engine-parts` rule is gone).
    let mut t = tank("veyran_light_tank", 0.30);
    for lod in 0..3 {
        t.remove_part(lod, "turret");
        // A turret that is a mesh and carries a barrel that is a plain mesh.
        let mut turret = Part::new("turret")
            .at([0.0, 1.0, 0.0])
            .boxed([-0.5, 0.0, -0.5], [0.5, 0.3, 0.5]);
        turret.children.push(
            Part::new("barrel")
                .at([0.3, 0.2, 0.0])
                .boxed([0.0, -0.05, -0.05], [1.0, 0.05, 0.05]),
        );
        t.part_mut(lod, "hull").children.push(turret);
    }
    let r = check("veyran_light_tank.glb", &t);
    assert!(!r.has("engine-parts"), "{:#?}", r.findings);
    assert!(!r.failed("nodes"), "{:#?}", r.findings);
    assert_clean(&r);

    // The same for the barrel of a wreck.
    let mut w = wreck("neutral_wreck_medium_vehicle");
    for lod in 0..3 {
        *w.part_mut(lod, "barrel") = Part::new("barrel")
            .boxed([0.0, -0.05, -0.05], [1.0, 0.05, 0.05])
            .at([0.5, 0.15, 0.0]);
    }
    let r = check("neutral_wreck_medium_vehicle.glb", &w);
    assert!(!r.has("engine-parts"), "{:#?}", r.findings);
    assert_clean(&r);
}

#[test]
fn degenerate_triangles_and_zero_normals_are_warnings_with_a_count_per_lod() {
    let mut d = decor("neutral_tree_pine");
    // A flat slab: of its 12 triangles the 8 on the four faces along X have no area.
    d.part_mut(1, "trunk").boxes = vec![([0.0, 0.0, -1.0], [0.0, 6.0, 1.0])];
    // A part whose 24 vertices have zero normals.
    *d.part_mut(0, "trunk") = Part::new("trunk")
        .boxed([-1.0, 0.0, -1.0], [1.0, 6.0, 1.0])
        .zero_normals();
    let r = check("neutral_tree_pine.glb", &d);
    assert!(r.has("degenerate") && !r.failed("degenerate"));
    assert!(
        messages(&r, "degenerate").contains("LOD1 8"),
        "{}",
        messages(&r, "degenerate")
    );
    assert!(
        messages(&r, "normals").contains("LOD0 24"),
        "{}",
        messages(&r, "normals")
    );
    // A clean model has neither.
    let clean = check("neutral_tree_pine.glb", &decor("neutral_tree_pine"));
    assert!(!clean.has("degenerate") && !clean.has("normals"));
}

// ---------------------------------------------------------------- broken files

#[test]
fn files_that_are_not_models_fail_without_panicking() {
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", b"not a model");
    assert!(r.failed("glb"));
    assert_eq!(r.status(), Status::Fail);

    let bytes = infantry("meridian_rifleman", 0.30).bytes();
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &bytes[..bytes.len() / 2]);
    assert_eq!(r.status(), Status::Fail);

    let r =
        Checker::embedded().check_path(std::path::Path::new("/nonexistent/meridian_rifleman.glb"));
    assert!(r.failed("io"));
}

// ---------------------------------------------------------------- team mask (WP11.7c)

/// An infantry model whose team colour comes from the texture only: no `team` material,
/// the head slab is cloth like the rest.
fn mask_only(stem: &str) -> Model {
    let mut m = infantry(stem, 0.30);
    m.materials.truncate(1);
    for lod in 0..3 {
        m.part_mut(lod, "head").mat = 0;
    }
    m
}

#[test]
fn a_team_mask_in_the_band_replaces_the_team_material() {
    // 1 of every 7 columns masked = 14 % of the texels (inside the 3-18 % band of G-C1), over the middle 60 % of the width.
    let bytes = mask_only("meridian_rifleman").masked_bytes(0, 128, 7, 1);
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &bytes);
    assert_clean(&r);
    let share = r.facts.mask_share.expect("a mask share");
    assert!((share - 1.0 / 7.0).abs() < 0.03, "{share}");
    // The mask is the same image the texture budget counts: one texture, 128 a side.
    assert_eq!((r.facts.textures, r.facts.texture_side), (1, 128));
    // No team triangles to measure from above: the top-down share of the material is not reported.
    assert!(r.facts.team_share.is_empty());
    // The mask itself is measured from above (WP11.8a): stripes over the top of the torso, about
    // a fifth of the view, inside 5 to 40 %, so no `team-mask-top` finding (`assert_clean`).
    assert_eq!(r.facts.mask_top_share.len(), 3);
    for (n, top) in r.facts.mask_top_share.iter().enumerate() {
        let top = top.expect("something is seen from above");
        assert!((0.10..=0.25).contains(&top), "LOD{n}: {top}");
    }
}

/// A tank whose player colour is the mask alone, on the hull texture; with `lid` the turret is a
/// plain untextured slab over the whole top of the hull.
fn mask_only_tank(lid: bool) -> Model {
    let mut m = tank("meridian_heavy_tank", 0.30);
    m.materials = vec![("steel".into(), [0.3; 3]), ("plate".into(), [0.4; 3])];
    for lod in 0..3 {
        m.remove_part(lod, "plate");
        if lid {
            *m.part_mut(lod, "turret") = Part::new("turret")
                .mat(1)
                .boxed([-2.0, 1.0, -1.0], [2.0, 1.2, 1.0])
                .child(Part::new("barrel"));
        }
    }
    m
}

#[test]
fn a_team_mask_that_is_not_seen_from_above_warns() {
    let bytes = |lid| mask_only_tank(lid).masked_bytes(0, 128, 7, 1);
    // Open hull top: stripes of 14 % of the texels and about a seventh of the view from above.
    let open = Checker::embedded().check_bytes("meridian_heavy_tank.glb", &bytes(false));
    assert!(
        !open.has("team-mask-top") && !open.has("team-mask"),
        "{:#?}",
        open.findings
    );
    let top = open.facts.mask_top_share[0].unwrap();
    assert!((0.10..=0.25).contains(&top), "{top}");
    // The same texture with a plain slab over the hull: the texel share is unchanged and in the
    // band, but the player sees no mask from the game camera.
    let r = Checker::embedded().check_bytes("meridian_heavy_tank.glb", &bytes(true));
    assert_eq!(r.status(), Status::Warn, "{:#?}", r.findings);
    assert!(!r.has("team-mask"), "{:#?}", r.findings);
    assert!(r.has("team-mask-top"), "{:#?}", r.findings);
    assert_eq!(r.facts.mask_top_share, vec![Some(0.0); 3]);
    let msg = messages(&r, "team-mask-top");
    assert!(
        msg.contains("0.0 % of the top-down view of LOD0, the brief asks 5 to 40 %"),
        "{msg}"
    );
}

#[test]
fn the_top_down_mask_band_is_pinned() {
    assert_eq!(sf_asset_check::check::TEAM_MASK_TOP_SHARE, (0.05, 0.40));
}

#[test]
fn the_top_down_mask_band_edges_are_inside() {
    use sf_asset_check::check::mask_top_share_ok as ok;
    assert!(ok(0.05) && ok(0.40));
    assert!(!ok(0.0499) && !ok(0.4001) && !ok(0.0) && !ok(1.0));
}

#[test]
fn a_stray_team_material_no_part_uses_does_not_hide_a_mask_from_the_top_down_rule() {
    // The tank with a plain slab over the mask (as in `a_team_mask_that_is_not_seen_from_above_warns`)
    // and a third material named `team` that no part uses. It gives no team triangles, so the mask is
    // still judged from above; the model also fails the `team` rule (nothing of that material shows).
    let mut m = mask_only_tank(true);
    m.materials.push(("team".into(), [0.9; 3]));
    let r =
        Checker::embedded().check_bytes("meridian_heavy_tank.glb", &m.masked_bytes(0, 128, 10, 2));
    assert!(r.has("team-mask-top"), "{:#?}", r.findings);
    assert!(r.failed("team"), "{:#?}", r.findings);
}

#[test]
fn a_team_mask_outside_the_band_warns() {
    let m = mask_only("meridian_rifleman");
    // Half the columns: far too much.
    let r =
        Checker::embedded().check_bytes("meridian_rifleman.glb", &m.masked_bytes(0, 128, 10, 5));
    assert_eq!(r.status(), Status::Warn, "{:#?}", r.findings);
    let share = r.facts.mask_share.unwrap();
    assert!((share - 0.5).abs() < 0.05, "{share}");
    let msg = messages(&r, "team-mask");
    assert!(
        msg.contains("of the visible texels, the brief asks 3 to 18 %"),
        "{msg}"
    );
    // Half the top-down view is too much from above as well.
    assert!(r.has("team-mask-top"), "{:#?}", r.findings);
    // One column in 128: under a percent.
    let r =
        Checker::embedded().check_bytes("meridian_rifleman.glb", &m.masked_bytes(0, 256, 128, 1));
    assert_eq!(r.status(), Status::Warn, "{:#?}", r.findings);
    assert!(r.has("team-mask"));
    assert!(r.facts.mask_share.unwrap() < 0.03);
}

#[test]
fn the_mask_share_counts_only_the_texels_the_uvs_use() {
    // The mask sits in the left 20 % of the image (columns 0..25 of 128 masked in one block
    // of 25 = period 128, masked 25). The torso UVs run from u = 0.2 to 0.8, so the masked
    // block is almost outside the part: the share of the visible texels is far below the
    // 19.5 % of the whole image.
    let m = mask_only("meridian_rifleman");
    let r =
        Checker::embedded().check_bytes("meridian_rifleman.glb", &m.masked_bytes(0, 128, 128, 25));
    let share = r.facts.mask_share.unwrap();
    assert!(share < 0.03, "{share}");
    assert!(r.has("team-mask"), "{:#?}", r.findings);
}

#[test]
fn a_faction_model_without_team_or_mask_still_fails_and_a_neutral_one_may_not_have_a_mask() {
    let mut m = mask_only("meridian_rifleman");
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &m.bytes());
    assert!(r.failed("team"), "{:#?}", r.findings);
    assert!(messages(&r, "team").contains("needs a material named team"));
    // A neutral object with a mask.
    m = decor("neutral_tree_pine");
    let r =
        Checker::embedded().check_bytes("neutral_tree_pine.glb", &m.masked_bytes(0, 128, 10, 2));
    assert!(r.failed("team"), "{:#?}", r.findings);
    assert!(messages(&r, "team").contains("team mask"));
}

/// A cutout material (alphaMode MASK, WP11.11g) on a neutral tree: its alpha is coverage, so there is
/// no team mask, no `team` failure and no `team-mask` finding (sweep fix).
#[test]
fn a_cutout_alpha_on_a_neutral_tree_is_no_team_mask() {
    let m = decor("neutral_tree_pine");
    let r =
        Checker::embedded().check_bytes("neutral_tree_pine.glb", &m.cutout_bytes(0, 128, 10, 2));
    assert!(!r.failed("team"), "{:#?}", r.findings);
    assert_eq!(messages(&r, "team-mask"), "");
    assert_eq!(r.facts.mask_share, None);
    assert!(
        r.facts
            .mask_top_share
            .iter()
            .all(|s| s.is_none_or(|s| s == 0.0)),
        "{:?}",
        r.facts.mask_top_share
    );
}

/// A detail image in the `normalTexture` slot (WP11.11h) is read by the engine: no "reads no other
/// slot" warning, and it counts in the texture budget (sweep fix).
#[test]
fn a_detail_image_is_read_and_counts_in_the_texture_budget() {
    let m = decor("neutral_tree_pine");
    let r = Checker::embedded().check_bytes("neutral_tree_pine.glb", &m.detail_bytes(0, 64));
    assert_eq!(messages(&r, "textures"), "", "{:#?}", r.findings);
    assert_eq!(r.facts.textures, 2, "the base image and the detail image");
    assert_eq!(r.facts.texture_side, 64);
}

#[test]
fn a_faint_alpha_is_no_team_region() {
    // Alpha 200 in every texel: not a team texel (alpha < 128), so the faction model has no
    // team colour at all and still fails `team`.
    let m = mask_only("meridian_rifleman");
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &m.alpha_bytes(0, 64, 200));
    assert!(r.failed("team"), "{:#?}", r.findings);
    assert!(r.facts.mask_share.is_none());
    // Alpha 127 everywhere is all team: no `team` failure, but far above the band.
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &m.alpha_bytes(0, 64, 127));
    assert!(!r.failed("team"), "{:#?}", r.findings);
    assert_eq!(r.facts.mask_share, Some(1.0));
    assert!(r.has("team-mask"));
}

#[test]
fn a_faint_alpha_warns_because_the_shader_blends_it() {
    // Alpha 200 everywhere: no team texel (alpha < 128), so no mask share, but the shader
    // blends the colour by 200 / 255 towards the player colour. Own message.
    let m = mask_only("meridian_rifleman");
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &m.alpha_bytes(0, 64, 200));
    assert!(r.facts.mask_share.is_none());
    assert!(
        messages(&r, "team-mask").contains("never below 128"),
        "{:#?}",
        r.findings
    );
    // Also when only LOD1 and LOD2 use the textured material (LOD0 untextured).
    let mut far = mask_only("meridian_rifleman");
    far.materials = vec![("cloth".into(), [0.3; 3]), ("trim".into(), [0.5; 3])];
    for lod in 0..3 {
        for name in ["torso", "head", "arm_l", "arm_r", "leg_l", "leg_r"] {
            far.part_mut(lod, name).mat = usize::from(lod == 0);
        }
    }
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &far.alpha_bytes(0, 64, 200));
    assert!(
        messages(&r, "team-mask").contains("never below 128"),
        "{:#?}",
        r.findings
    );
    // A real mask and a fully opaque texture do not get it.
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &m.masked_bytes(0, 128, 7, 1));
    assert!(!r.has("team-mask"), "{:#?}", r.findings);
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &m.alpha_bytes(0, 64, 255));
    assert!(!messages(&r, "team-mask").contains("never below 128"));
}

/// The band edges: the share is `team / visible` in f64, the band is inclusive (a share of
/// exactly 3 % or exactly 18 % is inside, no warning), anything below 3 % or above 18 % warns.
/// A 100 x 100 mask on a texture no LOD0 part uses counts all its texels, so `k` masked columns
/// are exactly `k` %.
#[test]
fn the_band_edges_are_inside_and_just_outside_warns() {
    let mut m = infantry("meridian_rifleman", 0.30);
    m.materials = vec![("cloth".into(), [0.3; 3]), ("trim".into(), [0.5; 3])];
    for lod in 0..3 {
        for name in ["torso", "head", "arm_l", "arm_r", "leg_l", "leg_r"] {
            m.part_mut(lod, name).mat = usize::from(lod == 0);
        }
    }
    let share_and_warns = |columns: u32| {
        let r = Checker::embedded().check_bytes(
            "meridian_rifleman.glb",
            &m.masked_bytes(0, 100, 100, columns),
        );
        (r.facts.mask_share.unwrap(), r.has("team-mask"))
    };
    // The share is an f64 quotient, so it is compared with a tolerance; the warn flag is exact.
    let case = |columns: u32, share: f64, warns: bool, what: &str| {
        let (got, got_warns) = share_and_warns(columns);
        assert!(
            (got - share).abs() < 1e-9,
            "{what}: share {got}, want {share}"
        );
        assert_eq!(got_warns, warns, "{what}");
    };
    case(2, 0.02, true, "just under 3 %");
    case(3, 0.03, false, "exactly 3 % is inside");
    case(18, 0.18, false, "exactly 18 % is inside");
    case(19, 0.19, true, "just over 18 %");
}

#[test]
fn the_band_and_the_brightness_limit_are_pinned() {
    assert_eq!(sf_asset_check::check::TEAM_MASK_SHARE, (0.03, 0.18));
    assert_eq!(sf_asset_check::check::TEAM_MASK_MIN_BRIGHTNESS, 16.0);
}

#[test]
fn a_mask_whose_colour_was_dropped_to_black_warns() {
    let m = mask_only("meridian_rifleman");
    let r = Checker::embedded().check_bytes(
        "meridian_rifleman.glb",
        &m.mask_bytes_with(0, 128, 7, 1, [0, 0, 0], 0.0),
    );
    assert_eq!(r.status(), Status::Warn, "{:#?}", r.findings);
    assert!(
        messages(&r, "team-mask").contains("near black"),
        "{}",
        messages(&r, "team-mask")
    );
    // Dark but kept (mean 20 of 255) is fine; the share itself is in the band.
    let r = Checker::embedded().check_bytes(
        "meridian_rifleman.glb",
        &m.mask_bytes_with(0, 128, 7, 1, [20, 20, 20], 0.0),
    );
    assert_clean(&r);
}

#[test]
fn a_masked_texture_that_no_lod0_part_uses_counts_all_its_texels() {
    // LOD0 uses material 1 (untextured), LOD1 and LOD2 the textured material 0. The mask is the
    // left 20 of 128 columns: 15.6 % of all texels. Nothing in LOD0 covers a texel, so the
    // share is taken over the whole image (no warning); a share over zero covered texels would
    // read 0 % and warn.
    let mut m = infantry("meridian_rifleman", 0.30);
    m.materials = vec![("cloth".into(), [0.3; 3]), ("trim".into(), [0.5; 3])];
    for lod in 0..3 {
        for name in ["torso", "head", "arm_l", "arm_r", "leg_l", "leg_r"] {
            m.part_mut(lod, name).mat = usize::from(lod == 0);
        }
    }
    let r =
        Checker::embedded().check_bytes("meridian_rifleman.glb", &m.masked_bytes(0, 128, 128, 20));
    // The texel share is clean. From above no LOD shows the mask at all (LOD0 has no masked part;
    // in LOD1 and LOD2 the mask block lies outside the UVs of the parts), which the top-down
    // measure of WP11.8a reports; that is its only finding.
    assert!(r.has("team-mask-top"), "{:#?}", r.findings);
    assert!(
        r.findings.iter().all(|f| f.rule == "team-mask-top"),
        "{:#?}",
        r.findings
    );
    assert_eq!(r.facts.mask_top_share, vec![Some(0.0); 3]);
    assert!(!r.has("team-mask"), "{:#?}", r.findings);
    let share = r.facts.mask_share.unwrap();
    assert!((share - 20.0 / 128.0).abs() < 1e-9, "{share}");
}

#[test]
fn uvs_outside_the_unit_square_fold_back_into_the_image() {
    // The same mask block (columns 0..25 of 128), the torso UVs at u 0.2-0.8 in the first tile.
    // Moved by whole tiles the UVs cover the same texels: the same share (under 3 %, see
    // `the_mask_share_counts_only_the_texels_the_uvs_use`), not the whole-image fallback.
    let m = mask_only("meridian_rifleman");
    let share = |shift: f32| {
        Checker::embedded()
            .check_bytes(
                "meridian_rifleman.glb",
                &m.mask_bytes_with(0, 128, 128, 25, [90, 100, 160], shift),
            )
            .facts
            .mask_share
            .unwrap()
    };
    let base = share(0.0);
    assert!(base < 0.03, "{base}");
    assert_eq!(share(3.0), base);
    assert_eq!(share(-2.0), base);
}

#[test]
fn a_model_with_a_team_material_and_a_mask_is_measured_both_ways() {
    let m = infantry("meridian_rifleman", 0.30);
    let r = Checker::embedded().check_bytes("meridian_rifleman.glb", &m.masked_bytes(0, 128, 7, 1));
    assert_clean(&r);
    let share = r.facts.mask_share.unwrap();
    assert!((share - 1.0 / 7.0).abs() < 0.03, "{share}");
    // The team vertices (the head slab) still give the top-down share.
    assert!(r.facts.team_share[0].is_some_and(|s| s > 0.0));
    // The mask is measured from above too (45.7 % here, over the 40 % limit), but a model with a
    // `team` material is judged by that material, so there is no `team-mask-top` finding.
    let top = r.facts.mask_top_share[0].unwrap();
    assert!((0.40..0.50).contains(&top), "{top}");
    assert!(!r.has("team-mask-top"), "{:#?}", r.findings);
}

#[test]
fn the_texture_budgets_are_pinned() {
    use sf_asset_check::class::{TextureBudget, texture_budget};
    let b = |max_side, max_count| TextureBudget {
        max_side,
        max_count,
    };
    assert_eq!(texture_budget(Class::Infantry), b(1024, 2));
    assert_eq!(texture_budget(Class::Vehicle), b(1024, 4));
    assert_eq!(texture_budget(Class::Decor), b(1024, 4));
    assert_eq!(texture_budget(Class::Wreck), b(1024, 4));
    assert_eq!(texture_budget(Class::Building), b(2048, 4));
    assert_eq!(sf_render::texture::MAX_TEXTURE_SIDE, 2048);
}

#[test]
fn an_image_no_material_uses_warns_and_an_unclassified_file_skips_the_budget_with_a_warning() {
    let bytes = decor("neutral_tree_pine").textured_bytes(&[0], 64);
    // A second image entry on the same bytes that no texture uses (a normal map, say).
    let extra = patch_json(&bytes, |j| {
        let at = j.find("\"images\":[").unwrap() + "\"images\":[".len();
        let end = at + j[at..].find('}').unwrap() + 1;
        let image = j[at..end].to_owned();
        format!("{}{image},{}", &j[..at], &j[at..])
    });
    let r = Checker::embedded().check_bytes("neutral_tree_pine.glb", &extra);
    assert!(
        messages(&r, "textures").contains("2 images, 1 used as base colour"),
        "{:#?}",
        r.findings
    );
    assert_eq!(r.status(), Status::Warn, "{:#?}", r.findings);

    let r = Checker::embedded().check_bytes("neutral_no_such_role.glb", &bytes);
    assert!(
        messages(&r, "textures").contains("the texture budget is not checked"),
        "{:#?}",
        r.findings
    );
}
