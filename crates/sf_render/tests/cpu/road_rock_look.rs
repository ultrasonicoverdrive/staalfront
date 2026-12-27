//! The road and the rock over the grass family (WP11.18c3): the numbers of `terrain_look.ron` that the pictures were judged
//! on, the ranges they may have, and that rock is ground no unit can stand on (its team stripe margins count on it).

use sf_data::movement::MovementCosts;
use sf_data::terrain::TerrainTypes;
use sf_data::units::TerrainCost;
use sf_render::terrain_look::{DeckKit, DeckLook, GroundLay, Lanes, Seams, TerrainLooks};
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};

fn text() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/config/terrain_look.ron"
    ))
    .unwrap()
    .replace("\r\n", "\n")
}

#[test]
fn the_shipped_road_and_rock_are_pinned() {
    let looks = TerrainLooks::embedded();
    let road = looks.road().unwrap();
    let rock = looks.rock().unwrap();
    assert_eq!(
        (road.terrain.as_str(), rock.terrain.as_str()),
        ("road", "rock")
    );
    assert_eq!(road.joins, ["bridge"]);
    assert_eq!(
        road.ground,
        GroundLay {
            patch_cell_m: 3.2,
            vary_cell_m: 5.0,
            vary_amount: 0.10,
            edge_coarse_m: 1.5,
            edge_fine_m: 0.45,
            edge_noise: 1.6,
            edge_from: 0.34,
            edge_width: 0.30,
            soft_near: 0.12,
            soft_far: 0.45,
            height_pull: 0.25,
            far_blur: 0.2,
            far_relief: 1.0,
            far_from_lod: 1.4,
            far_until_lod: 2.0,
            dust_tint: [1.12, 1.08, 1.0],
            dust_amount: 0.6,
            specular: [0.04, 0.036, 0.03],
            min_roughness: 0.45,
        }
    );
    assert_eq!(
        road.lanes,
        Lanes {
            lane_m: 6.0,
            gauge_m: 2.1,
            band_m: 0.5,
            rim_m: 0.45,
            depth: 0.42,
            wobble_m: 1.0,
            broken: 0.85,
            streak: 0.24,
            worn_tint: [1.16, 1.16, 1.15],
            worn_rough: 0.85,
            damp_tint: [0.70, 0.68, 0.68],
            damp_m: 1.9,
            lift: 1.03,
            soaked_until: 0.25,
            dry_from: 0.40,
            water_from: 0.50,
            water_full: 0.62,
            wet_tint: [0.42, 0.37, 0.32],
            wet_rough: 0.24,
            wet_sheen: 0.30,
            wet_stones: 0.9,
            rut_dark: 0.58,
            rut_until: 0.60,
            rut_gone: 0.95,
            rut_rough: 0.55,
            mud_m: 2.2,
            mud_tint: [0.58, 0.52, 0.46],
            mud_amount: 0.90,
        }
    );
    assert_eq!(
        rock.ground,
        GroundLay {
            patch_cell_m: 3.6,
            vary_cell_m: 9.0,
            vary_amount: 0.18,
            edge_coarse_m: 3.0,
            edge_fine_m: 0.8,
            edge_noise: 2.6,
            edge_from: 0.14,
            edge_width: 0.62,
            soft_near: 0.04,
            soft_far: 0.35,
            height_pull: 0.10,
            far_blur: 0.2,
            far_relief: 1.0,
            far_from_lod: 1.4,
            far_until_lod: 2.0,
            dust_tint: [0.55, 0.52, 0.50],
            dust_amount: 0.8,
            specular: [0.018, 0.016, 0.013],
            min_roughness: 0.45,
        }
    );
    assert_eq!(
        rock.seams,
        Seams {
            half: 0.03,
            soft: 0.28,
            piece_m: 7.0,
            gone: 0.80,
            lift: 1.11,
            dark: 0.70,
            roughness: 0.45,
            moss_tint: [0.66, 0.78, 0.45],
            moss_amount: 0.40,
            moss_reach: 0.34,
        }
    );
}

/// A number out of its range is refused, and the refusal names it and the terrain type.
#[test]
fn a_wrong_number_of_the_road_is_refused() {
    let text = text();
    assert!(TerrainLooks::from_ron(&text).is_ok());
    for (from, to) in [
        ("lane_m: 6.0", "lane_m: 1.0"),
        ("gauge_m: 2.1, band_m: 0.5,", "gauge_m: 0.4, band_m: 0.5,"),
        ("band_m: 0.5", "band_m: 0.0"),
        ("rim_m: 0.45", "rim_m: 0.0"),
        ("depth: 0.42", "depth: 0.9"),
        ("wobble_m: 1.0", "wobble_m: 1.1"),
        ("broken: 0.85", "broken: 1.1"),
        ("streak: 0.24", "streak: -0.1"),
        ("worn_tint: (1.16", "worn_tint: (2.1"),
        ("worn_rough: 0.85", "worn_rough: 0.1"),
        ("damp_tint: (0.70", "damp_tint: (0.2"),
        ("damp_m: 1.9", "damp_m: 0.0"),
        ("patch_cell_m: 3.2", "patch_cell_m: 0.5"),
        ("lift: 1.03", "lift: 1.4"),
        ("soaked_until: 0.25", "soaked_until: 0.40"),
        ("water_from: 0.50", "water_from: 0.62"),
        ("wet_tint: (0.42", "wet_tint: (0.2"),
        ("wet_rough: 0.24", "wet_rough: 0.03"),
        ("wet_sheen: 0.30", "wet_sheen: 1.1"),
        ("wet_stones: 0.9", "wet_stones: 1.1"),
        ("rut_dark: 0.58", "rut_dark: 0.9"),
        ("rut_gone: 0.95", "rut_gone: 0.60"),
        ("rut_rough: 0.55", "rut_rough: 0.0"),
        ("mud_m: 2.2", "mud_m: 0.0"),
        ("mud_tint: (0.58", "mud_tint: (0.2"),
        ("mud_amount: 0.90", "mud_amount: 1.1"),
    ] {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        let e = TerrainLooks::from_ron(&text.replace(from, to)).expect_err(to);
        let key = to.split(':').next().unwrap();
        assert!(e.0.contains(key) && e.0.contains("road"), "{to}: {e}");
    }
}

/// The same for the seams of rock and the puddles.
#[test]
fn a_wrong_number_of_the_seams_or_the_puddles_is_refused() {
    let text = text();
    for (from, to, of) in [
        ("half: 0.03", "half: 0.6", "rock"),
        ("piece_m: 7.0", "piece_m: 0.5", "rock"),
        (" dark: 0.70", " dark: 0.1", "rock"),
        ("soft: 0.28", "soft: 0.0", "rock"),
        ("m: 7.0, gone: 0.80", "m: 7.0, gone: 1.1", "rock"),
        ("lift: 1.11", "lift: 1.4", "rock"),
        (
            "roughness: 0.45,\n            moss",
            "roughness: 0.0,\n            moss",
            "rock",
        ),
        ("moss_tint: (0.66", "moss_tint: (0.2", "rock"),
        ("moss_amount: 0.40", "moss_amount: 1.1", "rock"),
        ("moss_reach: 0.34", "moss_reach: 0.0", "rock"),
        (
            "cell_m: 6.0, share",
            "cell_m: 3.0, share",
            "puddles.half_max_m",
        ),
        ("share: 0.54,", "share: 1.1,", "puddles"),
        ("wear_from: 0.18", "wear_from: 0.32", "puddles.wear_full"),
        ("half_min_m: 0.5", "half_min_m: 0.0", "puddles"),
        ("half_max_m: 0.95", "half_max_m: 1.9", "puddles"),
        ("width: 0.6,", "width: 0.1,", "puddles"),
        ("low_pull: 0.35", "low_pull: 2.1", "puddles"),
        ("tint: (0.35", "tint: (0.2", "puddles"),
        ("roughness: 0.10", "roughness: 0.03", "puddles"),
        ("sheen: (4.90", "sheen: (10.1", "puddles"),
        ("rim: 0.80", "rim: 1.1", "puddles"),
    ] {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        let e = TerrainLooks::from_ron(&text.replace(from, to)).expect_err(to);
        assert!(e.0.contains(of), "{to}: {e}");
    }
}

/// The ruts in the open ground (WP11.18c4).
#[test]
fn a_wrong_number_of_the_ruts_is_refused() {
    let text = text();
    let (before, ruts) = text.split_at(text.find("        ruts: (").unwrap());
    for (from, to, says) in [
        ("gauge_m: 2.1", "gauge_m: 0.4", "ruts.gauge_m"),
        ("gauge_m: 2.1", "gauge_m: 3.8", "within 2.4 m"),
        ("band_m: 0.48", "band_m: 0.0", "ruts.band_m"),
        ("rim_m: 0.42", "rim_m: 0.0", "ruts.rim_m"),
        ("slope: 0.50", "slope: 0.9", "ruts.slope"),
        ("dark: 0.40", "dark: 0.9", "ruts.dark"),
        ("roughness: 0.60", "roughness: 0.0", "ruts.roughness"),
        ("broken: 0.6", "broken: 1.1", "ruts.broken"),
        ("water: 0.55", "water: 1.1", "ruts.water"),
    ] {
        assert!(ruts.contains(from), "{from}");
        let bad = format!("{before}{}", ruts.replacen(from, to, 1));
        let e = TerrainLooks::from_ron(&bad).expect_err(to);
        assert!(e.0.contains(says), "{to}: {e}");
    }
}

/// The deck of a bridge (WP11.18c4).
#[test]
fn the_shipped_deck_is_pinned() {
    assert_eq!(
        TerrainLooks::embedded().deck().unwrap(),
        &DeckLook {
            terrain: "bridge".into(),
            beam_m: 0.33,
            beam_tint: [1.35, 1.33, 1.30],
            post_m: 2.0,
            post_side_m: 0.40,
            worn_tint: [1.12, 1.105, 1.075],
            worn_rough: 0.9,
            lift: 1.0,
            damp: 0.30,
            damp_m: 0.9,
            plank_tone: 0.35,
            foot: 0.65,
            foot_m: 0.22,
            dirt: 0.38,
            shade: 0.72,
            shade_m: 1.2,
            spill_m: 0.90,
            relief: 1.0,
            min_roughness: 0.45,
            kit: DeckKit {
                beam_m: 0.12,
                mud: [0.070, 0.046, 0.032],
                mud_amount: 0.82,
                mud_m: 1.50,
                torn_m: 0.48,
                soft_m: 0.90,
                rut_dark: 0.30,
            },
        }
    );
}

#[test]
fn a_wrong_number_of_the_deck_is_refused() {
    let text = text();
    let at = text.find("    deck: (").unwrap();
    let (before, deck) = text.split_at(at);
    for (from, to) in [
        ("beam_m: 0.33", "beam_m: 1.1"),
        ("beam_tint: (1.35", "beam_tint: (2.1"),
        ("post_m: 2.0", "post_m: 0.5"),
        ("post_side_m: 0.40", "post_side_m: 1.1"),
        ("worn_tint: (1.12", "worn_tint: (0.2"),
        ("worn_rough: 0.9", "worn_rough: 0.1"),
        ("lift: 1.0", "lift: 0.7"),
        ("damp: 0.30", "damp: 0.9"),
        ("damp_m: 0.9", "damp_m: 0.0"),
        ("plank_tone: 0.35", "plank_tone: 1.1"),
        ("foot: 0.65", "foot: 1.0"),
        ("foot_m: 0.22", "foot_m: 0.0"),
        ("dirt: 0.38", "dirt: 1.1"),
        ("shade: 0.72", "shade: 1.0"),
        ("shade_m: 1.2", "shade_m: 2.0"),
        ("spill_m: 0.90", "spill_m: 1.1"),
        ("relief: 1.0", "relief: 2.1"),
        ("min_roughness: 0.45", "min_roughness: 0.03"),
        ("rut_dark: 0.30", "rut_dark: 0.9"),
    ] {
        let bad = format!("{before}{}", deck.replacen(from, to, 1));
        assert_ne!(bad, text, "{from}");
        let e = TerrainLooks::from_ron(&bad).expect_err(to);
        let key = to
            .split(':')
            .next()
            .unwrap()
            .replace("rut_dark", "kit.rut_dark");
        assert!(e.0.contains(&format!("bridge: deck.{key} ")), "{to}: {e}");
    }
    // The name of a type that does not exist.
    let bad = format!("{before}{}", deck.replacen("\"bridge\"", "\"brigde\"", 1));
    let looks = TerrainLooks::from_ron(&bad).unwrap();
    assert!(looks.check_names(&TerrainTypes::embedded()).is_err());
}

/// The beam is the first plank of the tile laid along the side: the gap behind that plank lies where the beam ends.
#[test]
fn the_beam_is_the_first_plank_of_the_tile() {
    let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let set = SplatSet::load(&assets, SPLAT_MANIFEST_PATH).unwrap();
    let side = set.side as usize;
    let tile = set.deck.as_ref().unwrap().albedo.rgba();
    // The mean height of the rows of the first half metre.
    let rows: Vec<f32> = (0..side / 8)
        .map(|y| {
            let row = &tile[y * side * 4..(y + 1) * side * 4];
            row.chunks_exact(4).map(|t| f32::from(t[3])).sum::<f32>() / side as f32
        })
        .collect();
    let gap = (10..rows.len()).min_by(|a, b| rows[*a].total_cmp(&rows[*b]));
    let gap_m = (gap.unwrap() as f32 + 0.5) / side as f32 * set.tile_m;
    let beam = TerrainLooks::embedded().deck().unwrap().beam_m;
    assert!((gap_m - beam).abs() <= 0.03, "gap {gap_m:.3}, beam {beam}");
}

/// A team stripe may read worse on rock than elsewhere, because no unit ever stands there: every movement class but the
/// one that flies finds it closed.
#[test]
fn no_unit_stands_on_rock() {
    let rock = TerrainTypes::embedded().id_of("rock").unwrap();
    let costs = MovementCosts::embedded();
    let open: Vec<&str> = costs
        .classes()
        .iter()
        .filter(|c| c.cost_on(rock) != Some(TerrainCost::Impassable))
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(open, ["air"]);
}
