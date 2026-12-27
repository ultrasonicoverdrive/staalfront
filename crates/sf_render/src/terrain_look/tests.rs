use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainType, TerrainTypes};

use super::*;

fn shipped() -> (TerrainTypes, TerrainLooks) {
    (TerrainTypes::embedded(), TerrainLooks::embedded())
}

/// A flat map of `cw` x `ch` gameplay cells with the given type ids, and a
/// material map that deliberately says "sand" everywhere.
fn map_with(ids: Vec<u8>, cw: u32, ch: u32, types: &TerrainTypes) -> Map {
    let (w, h) = (cw * 4, ch * 4);
    let map = Map::from_parts(
        w,
        h,
        0.0,
        vec!["grass".into(), "sand".into()],
        vec![0; ((w + 1) * (h + 1)) as usize],
        vec![1; (w * h) as usize],
    )
    .expect("map");
    map.with_terrain(TerrainLayer::new(cw, ch, ids).expect("layer"), types)
        .expect("terrain")
}

fn mean_color(texture: &[u8]) -> [f32; 3] {
    let n = (texture.len() / 4) as f32;
    let mut sum = [0.0_f32; 3];
    for p in texture.chunks(4) {
        for c in 0..3 {
            sum[c] += f32::from(p[c]);
        }
    }
    sum.map(|s| s / n)
}

#[test]
fn every_shipped_type_has_a_look_and_every_look_a_type() {
    let (types, looks) = shipped();
    for t in types.iter() {
        assert!(looks.get(&t.name).is_some(), "no look for type {}", t.name);
    }
    for l in &looks.looks {
        assert!(
            types.id_of(&l.terrain).is_some(),
            "look for unknown type {}",
            l.terrain
        );
    }
    assert!(looks.check_names(&types).is_ok());
}

#[test]
fn looks_tile_differ_and_read_apart() {
    let (types, looks) = shipped();
    let textures: Vec<(String, Vec<u8>)> = types
        .iter()
        .map(|t| (t.name.clone(), looks.look_for(&t.name).texture()))
        .collect();
    let n = TEXTURE_SIZE as usize;
    for (name, t) in &textures {
        assert_eq!(t.len(), n * n * 4, "{name}");
        assert!(t.chunks(4).all(|p| p[3] == 255), "{name} is not opaque");
        let distinct: std::collections::BTreeSet<_> =
            t.chunks(4).map(|p| (p[0], p[1], p[2])).collect();
        assert!(distinct.len() > 30, "{name} is flat");
        // Tileable: the step across each wrap is like the typical step
        // (planks and crests have hard steps inside, so allow a generous
        // margin; a seam would be as large as the whole contrast).
        let px = |x: usize, y: usize| i32::from(t[(y * n + x) * 4 + 1]);
        // Mean step between neighbouring pixels, and the step across the wrap.
        let step_x = (0..n)
            .flat_map(|y| (1..n).map(move |x| (x, y)))
            .map(|(x, y)| (px(x, y) - px(x - 1, y)).abs())
            .sum::<i32>() as f32
            / (n * (n - 1)) as f32;
        let step_y = (1..n)
            .flat_map(|y| (0..n).map(move |x| (x, y)))
            .map(|(x, y)| (px(x, y) - px(x, y - 1)).abs())
            .sum::<i32>() as f32
            / (n * (n - 1)) as f32;
        let wrap_x = (0..n).map(|y| (px(0, y) - px(n - 1, y)).abs()).sum::<i32>() as f32 / n as f32;
        let wrap_y = (0..n).map(|x| (px(x, 0) - px(x, n - 1)).abs()).sum::<i32>() as f32 / n as f32;
        assert!(
            wrap_x <= step_x * 2.0 + 3.0,
            "{name}: seam in x ({wrap_x} vs {step_x})"
        );
        assert!(
            wrap_y <= step_y * 2.0 + 3.0,
            "{name}: seam in y ({wrap_y} vs {step_y})"
        );
    }
    // Readable apart: the mean colours of any two types are clearly different.
    for (i, (a, ta)) in textures.iter().enumerate() {
        for (b, tb) in &textures[..i] {
            let (ma, mb) = (mean_color(ta), mean_color(tb));
            let dist =
                ((ma[0] - mb[0]).powi(2) + (ma[1] - mb[1]).powi(2) + (ma[2] - mb[2]).powi(2))
                    .sqrt();
            assert!(dist > 40.0, "{a} and {b} look alike ({dist:.0})");
        }
    }
}

#[test]
fn the_looks_say_what_the_types_are() {
    let (_, looks) = shipped();
    let mean = |n: &str| mean_color(&looks.look_for(n).texture());
    let (grass, road, water, rock, ore, bridge) = (
        mean("grass"),
        mean("road"),
        mean("water"),
        mean("rock"),
        mean("ore"),
        mean("bridge"),
    );
    // WP11.6e: the muted look. Grass is dark olive (green leads, red close behind, blue far
    // behind), water a dark grey-teal (it can no longer be "blue" the way the bright water was:
    // that rule was `b > r + 40`; the teal that keeps Veyran grey-blue readable on it has
    // `b > r + 25` and a green as strong as its blue), ore warm, the bridge a dark red-brown timber.
    assert!(
        grass[1] >= grass[0] && grass[1] > grass[2] + 40.0,
        "grass is olive green"
    );
    assert!(
        water[2] > water[0] + 25.0 && water[1] >= water[2] - 5.0 && water[2] >= water[1] - 5.0,
        "water is a blue-green: {water:?}"
    );
    assert!(ore[0] > ore[2] + 30.0, "ore is warm");
    assert!(bridge[0] > bridge[2] + 20.0, "a bridge is wood");
    let lum = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    // Packed dry earth: a warm tan, lighter than the ground around it and much warmer than the rock.
    assert!(lum(road) > lum(rock), "the road is lighter than the rock");
    assert!(
        road[0] > road[2] + 50.0,
        "the road is warm, the rock is grey"
    );
    assert!(rock[0] < rock[2] + 20.0, "the rock is grey");
    // Water and the bridge deck are the level ones, only water is a liquid.
    assert!(looks.look_for("water").flat && looks.look_for("water").liquid);
    assert!(looks.look_for("bridge").flat && !looks.look_for("bridge").liquid);
    assert!(!looks.look_for("grass").flat && !looks.look_for("rock").flat);
}

#[test]
fn a_map_with_terrain_is_drawn_from_its_types_not_its_material_map() {
    let (types, looks) = shipped();
    // 3 x 2 cells: grass, water, bridge / road, rock, ore. The material map
    // says sand everywhere and must not matter.
    let map = map_with(vec![0, 2, 5, 1, 3, 4], 3, 2, &types);
    let s = terrain_surface(&map, &types, &looks);
    assert_eq!(s.size, (3, 2));
    // One layer per type, then one per fill level of the ore (WP7.1).
    // Pinned: the shipped look has 4 fill levels, so a lost `resource` block fails here.
    assert_eq!(looks.resource().map(|r| r.levels.len()), Some(4));
    assert_eq!(s.layers.len(), types.len() + 4);
    let res = s.resource.expect("the ore has fill-level layers");
    assert_eq!(res.levels, 4);
    assert_eq!(res.first_layer as usize, types.len());
    // A level the look has maps to its layer; one past the last is refused.
    assert_eq!(res.texel(0), Some([res.first_layer, res.style]));
    assert_eq!(res.texel(3), Some([res.first_layer + 3, res.style]));
    assert_eq!(res.texel(4), None);
    assert_eq!(res.texel(u8::MAX), None);
    assert_eq!(s.index.len(), 3 * 2 * 2);
    assert_eq!(s.index_meters, 4.0);
    // Layers are in id order: layer = position in the table.
    let texel = |i: usize| (s.index[2 * i], s.index[2 * i + 1]);
    assert_eq!(texel(0), (0, 0), "grass");
    assert_eq!(texel(1), (2, STYLE_FLAT | STYLE_LIQUID), "water");
    assert_eq!(texel(2), (5, STYLE_FLAT), "bridge");
    assert_eq!(texel(3), (1, 0), "road");
    assert_eq!(texel(4), (3, 0), "rock");
    assert_eq!(texel(5), (4, 0), "ore");
    // Each layer is the look of the type at that position.
    for (i, t) in types.iter().enumerate() {
        assert_eq!(s.layers[i], looks.look_for(&t.name).texture(), "{}", t.name);
    }
    // The ramp is a half-cell wide in total (2 m of 4 m), the wobble 0.7 m.
    assert!((s.ramp - 0.25).abs() < 1e-6);
    assert!((s.wobble - 0.175).abs() < 1e-6);
}

#[test]
fn a_new_type_is_drawn_before_anybody_chose_its_colours() {
    let mut list: Vec<TerrainType> = TerrainTypes::embedded().iter().cloned().collect();
    // A copy of a shipped type under a new id and name, not a struct literal:
    // a new field of TerrainType (the minimap colour of WP2.3) cannot break it.
    let mut lava: TerrainType = list[0].clone();
    lava.id = 9;
    lava.name = "lava".into();
    list.push(lava);
    let types = TerrainTypes::new(list).unwrap();
    let looks = TerrainLooks::embedded();
    assert!(looks.get("lava").is_none());
    let map = map_with(vec![9, 0, 0, 0], 2, 2, &types);
    let s = terrain_surface(&map, &types, &looks);
    assert_eq!(s.layers.len(), 7 + 4, "7 types, then the 4 ore levels");
    // id 9 sits at position 6 of the table.
    assert_eq!(s.index[0], 6);
    let lava = looks.look_for("lava");
    assert_eq!(lava, looks.look_for("lava"), "the derived colour is stable");
    assert_ne!(s.layers[6], s.layers[0]);
}

#[test]
fn a_map_without_terrain_keeps_its_material_map() {
    let (types, looks) = shipped();
    let map = Map::from_parts(
        8,
        4,
        0.0,
        vec!["grass".into(), "rock".into()],
        vec![0; 9 * 5],
        (0..32).map(|i| (i % 2) as u8).collect(),
    )
    .unwrap();
    let s = terrain_surface(&map, &types, &looks);
    assert_eq!(s.size, (8, 4), "one texel per 1 m sample");
    assert_eq!(s.index_meters, 1.0);
    assert_eq!(s.layers.len(), 2);
    assert_eq!(s.layers[1], material_texture("rock"));
    assert_eq!(
        &s.index[..6],
        &[0, 0, 1, 0, 0, 0],
        "material of each sample"
    );
    assert_eq!(s.ramp, 0.5, "full ramp, like WP1.7");
    assert_eq!(s.wobble, 0.0);
    assert_eq!(s.shore_amount, 0.0);
}

#[test]
fn a_looks_file_with_a_problem_is_refused() {
    let edge = "edge: (ramp_m: 2.0, wobble_m: 0.5, shore: (1.0, 1.0, 1.0), shore_amount: 0.4)";
    let ok = |looks: &str| TerrainLooks::from_ron(&format!("({edge}, looks: [{looks}])"));
    let grass = "(terrain: \"grass\", color: (1, 2, 3), contrast: 0.2, pattern: Noise)";
    assert!(ok(grass).is_ok());
    assert!(ok("").is_ok(), "no entries: every type gets a derived look");
    // The minimap colour is optional and written plainly, without `Some`.
    let mini = ok(
        "(terrain: \"grass\", color: (1, 2, 3), contrast: 0.2, pattern: Noise, \
                   minimap: (7, 8, 9))",
    )
    .expect("minimap override");
    assert_eq!(mini.get("grass").unwrap().minimap_color(), [7, 8, 9]);
    assert_eq!(
        ok(grass).unwrap().get("grass").unwrap().minimap_color(),
        [1, 2, 3]
    );
    assert!(
        ok(&format!("{grass}, {grass}"))
            .unwrap_err()
            .0
            .contains("twice")
    );
    assert!(
        ok("(terrain: \"a\", color: (1, 2, 3), contrast: 2.0, pattern: Noise)")
            .unwrap_err()
            .0
            .contains("contrast")
    );
    assert!(
        ok("(terrain: \"a\", color: (1, 2, 3), contrast: 0.1, pattern: Planks(count: 0))")
            .unwrap_err()
            .0
            .contains("planks")
    );
    assert!(
        TerrainLooks::from_ron(
            "(edge: (ramp_m: 9.0, wobble_m: 0.5, shore: (1.0, 1.0, 1.0), shore_amount: 0.4), looks: [])"
        )
        .unwrap_err()
        .0
        .contains("ramp_m")
    );
    // An unknown field is an error, not ignored.
    assert!(
        ok("(terrain: \"a\", color: (1, 2, 3), contrast: 0.1, pattern: Noise, shiny: true)")
            .is_err()
    );
    assert!(TerrainLooks::from_ron("(looks: [)").is_err());
    assert!(
        TerrainLooks::from_ron(
            "(edge: (ramp_m: 2.0, wobble_m: 0.5, shore: (1.0, 3.0, 1.0), shore_amount: 0.4), looks: [])"
        )
        .unwrap_err()
        .0
        .contains("shore")
    );
    // A misspelt type name parses, and is refused against the table.
    let (types, _) = shipped();
    let misspelt =
        ok("(terrain: \"gras\", color: (1, 2, 3), contrast: 0.2, pattern: Noise)").unwrap();
    assert!(misspelt.check_names(&types).unwrap_err().0.contains("gras"));
    assert!(ok(grass).unwrap().check_names(&types).is_ok());
}

/// RGB distance between two colours.
fn rgb_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// How far a minimap colour may lie from the mean of its look's texture.
const MINIMAP_DRIFT: f32 = 40.0;

/// WP2.3: the minimap colour of a type comes from its look, so it cannot
/// drift away from what the 3D view draws: it is the look's `color`, or an
/// override that lies near the mean of the texture.
#[test]
fn the_minimap_colour_stays_near_the_look() {
    let (types, looks) = shipped();
    for t in types.iter() {
        let l = looks.look_for(&t.name);
        let mini = l.minimap_color();
        match l.minimap {
            None => assert_eq!(mini, l.color, "{}: no override, so the look colour", t.name),
            Some(c) => assert_eq!(mini, c, "{}", t.name),
        }
        let d = rgb_distance(mini.map(f32::from), mean_color(&l.texture()));
        assert!(
            d <= MINIMAP_DRIFT,
            "{}: minimap colour {mini:?} is {d:.0} from the mean of its look",
            t.name
        );
    }
    // A type without a look still gets a minimap colour: the derived one.
    let new = looks.look_for("lava");
    assert_eq!(new.minimap_color(), new.color);
}

/// Every pair of minimap colours is at least 50 apart (RGB), so the types
/// can be told apart at a few pixels per cell with the relief shading on top.
#[test]
fn the_minimap_colours_are_clearly_different() {
    let (types, looks) = shipped();
    let all: Vec<(String, [f32; 3])> = types
        .iter()
        .map(|t| {
            (
                t.name.clone(),
                looks.look_for(&t.name).minimap_color().map(f32::from),
            )
        })
        .collect();
    for (i, (a, ca)) in all.iter().enumerate() {
        for (b, cb) in &all[..i] {
            let d = rgb_distance(*ca, *cb);
            assert!(
                d >= 50.0,
                "{a} and {b} are too close on the minimap ({d:.0})"
            );
        }
    }
}

/// Every fill level of the ore (WP7.1) is just as far from every other type as the types are
/// from each other: at least 50 apart on the minimap, and its texture mean more than 25 from the
/// mean of every other type's look (the bar `every_type_is_drawn_in_its_own_look` sets in 3D).
/// The ore type itself is left out: its look is the full level.
#[test]
fn the_ore_levels_are_clearly_different_from_the_other_types() {
    let (types, looks) = shipped();
    let ore = looks.look_for("ore");
    let r = looks.resource().expect("the ore has fill levels");
    for (i, level) in r.levels.iter().enumerate() {
        let mini = level.minimap.map(f32::from);
        let tex = mean_color(&ore.level_texture(level));
        for t in types.iter().filter(|t| t.name != "ore") {
            let l = looks.look_for(&t.name);
            let d = rgb_distance(mini, l.minimap_color().map(f32::from));
            let dt = rgb_distance(tex, mean_color(&l.texture()));
            println!("level {i} vs {}: minimap {d:.1}, texture {dt:.1}", t.name);
            assert!(
                d >= 50.0,
                "ore level {i} and {} are too close on the minimap ({d:.0})",
                t.name
            );
            assert!(
                dt > 25.0,
                "ore level {i} and {} look alike on the map ({dt:.0})",
                t.name
            );
        }
    }
}

/// What each minimap colour means: swapping two colours (water and bridge,
/// say) breaks it.
#[test]
fn the_minimap_colours_say_what_the_types_are() {
    let (_, looks) = shipped();
    let c = |n: &str| looks.look_for(n).minimap_color().map(i32::from);
    let (grass, road, water, rock, ore, bridge) = (
        c("grass"),
        c("road"),
        c("water"),
        c("rock"),
        c("ore"),
        c("bridge"),
    );
    let spread = |c: [i32; 3]| c.iter().max().unwrap() - c.iter().min().unwrap();
    let sum = |c: [i32; 3]| c.iter().sum::<i32>();
    // Luminance, in tenths (a plain sum would call a warm tan darker than a light grey).
    let lum = |c: [i32; 3]| 2126 * c[0] + 7152 * c[1] + 722 * c[2];
    // WP11.6e: these rules were written for the bright palette. Muted colours cannot keep every
    // old margin, so each is restated as what the muted type still has to say, and the ones that
    // went are listed here: grass `g > r + 30` (olive: g is only level with r, b is far under),
    // water `b > r + 60` and `b > g + 30` (a grey-teal), the road `sum > rock + 100` (the rock
    // is a light grey now, the road a warmer, yellower tan: the road stays the lighter by
    // luminance, no longer by 100 in the sum), the bridge `r > 160` and `r > b + 80` (the bridge is now
    // a dark red-brown timber), and `road[2] > bridge[2] + 30` (the road is still paler: below, by 80
    // in the sum instead of 200).
    assert!(
        grass[1] >= grass[0] && grass[1] > grass[2] + 40,
        "grass is olive green: {grass:?}"
    );
    assert!(
        water[2] > water[0] + 25 && (water[2] - water[1]).abs() <= 8,
        "water is a blue-green: {water:?}"
    );
    assert!(
        spread(rock) <= 20 && (90..=170).contains(&rock[1]),
        "rock is mid grey: {rock:?}"
    );
    assert!(
        ore[0] > ore[2] + 60 && ore[1] > ore[2],
        "ore is warm: {ore:?}"
    );
    assert!(sum(ore) < sum(road), "ore is darker than the road: {ore:?}");
    assert!(
        road[0] > road[2] + 50 && lum(road) > lum(rock),
        "the road is a warm tan, lighter than the rock: {road:?}"
    );
    assert!(
        bridge[0] > bridge[2] + 20 && spread(bridge) < spread(ore) && spread(bridge) > spread(rock),
        "the bridge is a dark red-brown timber: warm, greyer than the ore, browner than the rock: {bridge:?}"
    );
    assert!(
        sum(road) > sum(bridge) + 80 && lum(road) > lum(bridge),
        "the road is paler than the wood: {road:?} {bridge:?}"
    );
}

/// WP11.6e: the shipped muted look, written out. Changing `terrain_look.ron` means changing this
/// on purpose (and `tests/terrain_readability.rs`, which measures the same data as rendered).
/// Each row: type, colour, contrast, minimap override, flat, liquid.
#[test]
fn the_shipped_terrain_colours_are_pinned() {
    let (_, looks) = shipped();
    #[allow(clippy::type_complexity)]
    let want: [(&str, [u8; 3], f32, Option<[u8; 3]>, bool, bool); 6] = [
        ("grass", [81, 84, 27], 0.14, None, false, false),
        ("road", [180, 146, 92], 0.12, None, false, false),
        ("water", [48, 92, 90], 0.12, None, true, true),
        ("rock", [146, 142, 136], 0.30, None, false, false),
        ("ore", [98, 59, 38], 0.18, Some([141, 82, 36]), false, false),
        (
            "bridge",
            [88, 40, 30],
            0.10,
            Some([70, 34, 26]),
            true,
            false,
        ),
    ];
    for (name, color, contrast, minimap, flat, liquid) in want {
        let l = looks
            .get(name)
            .unwrap_or_else(|| panic!("no look for {name}"));
        assert_eq!(l.color, color, "{name} colour");
        assert_eq!(l.contrast, contrast, "{name} contrast");
        assert_eq!(l.minimap, minimap, "{name} minimap");
        assert_eq!((l.flat, l.liquid), (flat, liquid), "{name} style");
    }
    assert_eq!(
        looks.get("ore").unwrap().pattern,
        Pattern::Flecks {
            color: [226, 138, 66]
        }
    );
    assert_eq!(
        looks.get("bridge").unwrap().pattern,
        Pattern::Planks { count: 8 }
    );
    let e = looks.edge;
    assert_eq!((e.ramp_m, e.wobble_m), (2.0, 0.7));
    // The foam and the two sides of a shore (WP11.18c4); it was a light rim of 0.30 all along.
    assert_eq!((e.shore, e.shore_amount), ([0.34, 0.42, 0.40], 0.58));
    assert_eq!(
        e.bank,
        Some(Bank {
            color: [0.036, 0.027, 0.017],
            amount: 0.80,
            roughness: 0.38,
            shallow: [0.060, 0.088, 0.066],
            shallow_amount: 0.55,
            foam_share: 0.58,
            foam_m: 0.21,
            foam_off_m: 0.22,
            ragged_m: 0.45,
        })
    );
    assert_eq!(looks.get("grass").unwrap().pattern, Pattern::Noise);
    assert_eq!(looks.get("water").unwrap().pattern, Pattern::Ripples);
    assert_eq!(looks.get("rock").unwrap().pattern, Pattern::Cracks);
}

/// WP11.18c4: a number of the bank out of its range is refused by name.
#[test]
fn a_wrong_number_of_the_bank_is_refused() {
    let text = EMBEDDED_TERRAIN_LOOK.replace("\r\n", "\n");
    let at = text.find("        bank: (").unwrap();
    let (before, bank) = text.split_at(at);
    for (from, to) in [
        ("color: (0.036", "color: (1.1"),
        ("amount: 0.80", "amount: 1.1"),
        ("roughness: 0.38", "roughness: 0.03"),
        ("shallow: (0.060", "shallow: (-0.1"),
        ("shallow_amount: 0.55", "shallow_amount: 1.1"),
        ("foam_share: 0.58", "foam_share: 1.1"),
        ("foam_m: 0.21", "foam_m: 0.0"),
        ("foam_off_m: 0.22", "foam_off_m: 0.9"),
        ("ragged_m: 0.45", "ragged_m: 1.1"),
    ] {
        assert!(bank.contains(from), "{from}");
        let bad = format!("{before}{}", bank.replacen(from, to, 1));
        let e = TerrainLooks::from_ron(&bad).expect_err(to);
        let key = to.split(':').next().unwrap();
        assert!(e.0.contains(&format!("edge.bank.{key} ")), "{to}: {e}");
    }
}

/// WP11.11j1: the shipped `splat` block in `terrain_look.ron` is pinned.
#[test]
fn the_shipped_splat_look_is_pinned() {
    let (types, looks) = shipped();
    let s = looks.splat().expect("shipped terrain_look.ron has splat");
    assert!(s.enabled);
    assert_eq!(s.manifest, "terrain/splat/splat_manifest.ron");
    assert_eq!(s.family, vec!["grass"]);
    assert_eq!(s.height_sharpness, 0.10);
    assert_eq!(s.normal_strength, 1.0);
    assert_eq!(s.specular, 1.0);
    assert_eq!(s.ambient_specular, 0.5);
    assert_eq!(s.min_roughness, 0.45);
    assert_eq!(s.specular_aa, 0.5);
    assert_eq!(s.detail_from_m, 120.0);
    assert_eq!(s.detail_until_m, 320.0);
    assert_eq!((s.wear_mud_start, s.wear_mud_full), (0.45, 0.54));
    assert_eq!(
        s.repeat,
        SplatRepeat {
            far_scale: 0.137,
            far_amount: 0.45,
            vary_cell_m: 61.0,
            vary_amount: 1.0,
            vary_fine_m: 13.0,
            vary_fine_share: 0.4,
            vary_cool: [0.84, 0.92, 0.98],
            vary_warm: [1.36, 1.19, 0.96],
            field_end: 0.35,
        }
    );
    assert_eq!(
        s.fray,
        SplatFray {
            coarse_m: 1.9,
            fine_m: 0.45,
            amount: 4.0,
        }
    );
    assert_eq!(s.mud_sheen, [0.55, 0.36, 0.22]);
    assert_eq!(
        s.standing,
        StandingWater {
            deep: [0.022, 0.028, 0.012],
            silt: [0.095, 0.064, 0.020],
            scum: [0.060, 0.085, 0.020],
            ripple: 0.20,
            sheen: 0.35,
            damp: 0.40,
        }
    );
    assert_eq!(
        s.ruts,
        Ruts {
            gauge_m: 2.1,
            band_m: 0.48,
            rim_m: 0.42,
            slope: 0.50,
            dark: 0.40,
            roughness: 0.60,
            broken: 0.6,
            water: 0.55,
        }
    );
    // A track runs on from a road: the same gauge.
    assert_eq!(s.ruts.gauge_m, looks.road().unwrap().lanes.gauge_m);
    assert_eq!(
        s.puddles,
        Puddles {
            cell_m: 6.0,
            share: 0.54,
            wear_from: 0.18,
            wear_full: 0.32,
            half_min_m: 0.5,
            half_max_m: 0.95,
            width: 0.6,
            low_pull: 0.35,
            tint: [0.35, 0.31, 0.30],
            roughness: 0.10,
            sheen: [4.90, 4.60, 4.10],
            rim: 0.80,
        }
    );
    // Bit 0 is `grass` in terrain_types.ron.
    assert_eq!(looks.splat_family_mask(&types), 1);
    assert!(looks.check_names(&types).is_ok());
}

#[test]
fn splat_look_validation_rejects_bad_values_and_names() {
    let types = TerrainTypes::embedded();
    let bad = |from: &str, to: &str| {
        let text = EMBEDDED_TERRAIN_LOOK.replacen(from, to, 1);
        assert_ne!(text, EMBEDDED_TERRAIN_LOOK, "pattern not found: {from}");
        TerrainLooks::from_ron(&text)
    };
    assert!(bad("height_sharpness: 0.10", "height_sharpness: 0.0").is_err());
    assert!(bad("height_sharpness: 0.10", "height_sharpness: 1.5").is_err());
    assert!(bad("detail_until_m: 320.0", "detail_until_m: 100.0").is_err());
    assert!(bad("wear_mud_start: 0.45", "wear_mud_start: 1.0").is_err());
    assert!(bad("wear_mud_full: 0.54", "wear_mud_full: 0.45").is_err());
    assert!(bad("min_roughness: 0.45", "min_roughness: 0.01").is_err());
    assert!(bad("far_scale: 0.137", "far_scale: 0.0").is_err());
    assert!(bad("vary_cell_m: 61.0", "vary_cell_m: 0.0").is_err());
    assert!(bad("vary_fine_m: 13.0", "vary_fine_m: 0.0").is_err());
    assert!(bad("vary_fine_share: 0.4", "vary_fine_share: 1.1").is_err());
    assert!(bad("vary_cool: (0.84", "vary_cool: (0.4").is_err());
    assert!(bad("vary_warm: (1.36", "vary_warm: (1.6").is_err());
    assert!(bad("(coarse_m: 1.9", "(coarse_m: 0.0").is_err());
    assert!(bad("fine_m: 0.45, amount", "fine_m: 0.0, amount").is_err());
    assert!(bad("amount: 4.0)", "amount: 4.1)").is_err());
    assert!(bad("field_end: 0.35", "field_end: 0.0").is_err());
    assert!(bad("mud_sheen: (0.55", "mud_sheen: (1.1").is_err());
    for (from, to) in [
        ("deep: (0.022", "deep: (1.1"),
        ("silt: (0.095", "silt: (-0.1"),
        ("scum: (0.060", "scum: (1.1"),
        ("ripple: 0.20", "ripple: 1.1"),
        ("damp: 0.40", "damp: 1.1"),
        ("sheen: 0.35", "sheen: -0.1"),
    ] {
        assert!(bad(from, to).is_err(), "{to}");
    }
    assert!(bad("terrain/splat/splat_manifest.ron", "../bad.ron").is_err());
    assert!(bad(r#"family: ["grass"]"#, "family: []").is_err());
    assert!(bad(r#"family: ["grass"]"#, r#"family: ["grass", "grass"]"#).is_err());
    let unknown = bad(r#"family: ["grass"]"#, r#"family: ["swamp"]"#).unwrap();
    assert!(unknown.check_names(&types).is_err());
}

/// WP11.11j2: every number of the shipped `tufts` block.
#[test]
fn the_shipped_tuft_numbers_are_pinned() {
    let (_, looks) = shipped();
    let want = TuftLook {
        enabled: true,
        manifest: "terrain/tufts/tufts_manifest.ron".into(),
        seed: 20_261_222,
        per_m2: 2.5,
        density: TuftDensity {
            green: 1.0,
            dry: 0.8,
            stones_on_earth: 0.10,
            stones_on_stone: 0.25,
        },
        mixed_from: 48,
        border_clear_m: 2.0,
        scale_min: 0.7,
        scale_max: 1.1,
        cutoff: 0.5,
        ground_blend: 0.25,
        lean: 0.5,
        yaw_jitter_deg: 12.0,
        foot_blend: 0.7,
        foot_until: 0.35,
        vary_light: 0.18,
        vary_hue: 0.08,
        height_light: 0.30,
        mip_bias: -0.4,
        bare_from: 0.08,
        bare_until: 0.30,
        fade_from_m: 55.0,
        fade_until_m: 110.0,
        wear_from: 0.15,
        wear_cut: 0.45,
        chunk_m: 32,
        max_drawn: 48_000,
        max_total: 600_000,
    };
    assert_eq!(looks.tufts(), Some(&want));
}

/// The shipped file cut before its `tufts` block, and the block.
fn split_at_tufts() -> (String, String) {
    let text = EMBEDDED_TERRAIN_LOOK.replace("\r\n", "\n");
    let at = text.find("    tufts: (").expect("the tufts block");
    (text[..at].to_owned(), text[at..].to_owned())
}

#[test]
fn the_loader_refuses_broken_tuft_numbers() {
    let (head, block) = split_at_tufts();
    let shipped = shipped().1.tufts().unwrap().clone();
    let refused = |key: &str, to: &str, why: &str| {
        let line = block
            .lines()
            .find(|l| l.trim_start().starts_with(&format!("{key}: ")))
            .unwrap_or_else(|| panic!("no key {key}"));
        let bad = head.clone() + &block.replacen(line, &format!("{key}: {to},"), 1);
        let e = TerrainLooks::from_ron(&bad).expect_err(key).0;
        assert!(
            e.contains(why),
            "{key}: {to}: refused with '{e}', want {why}"
        );
    };
    refused(
        "fade_from_m",
        &format!("{:?}", shipped.fade_until_m),
        "tufts.fade_from_m",
    );
    refused(
        "wear_from",
        &format!("{:?}", shipped.wear_cut),
        "tufts.wear_from",
    );
    refused(
        "scale_min",
        &format!("{:?}", shipped.scale_max + 0.1),
        "tufts.scale_min",
    );
    refused("per_m2", "4.1", "tufts.per_m2");
    refused(
        "density",
        "(green: 1.1, dry: 0.7, stones_on_earth: 0.1, stones_on_stone: 0.1)",
        "tufts.density",
    );
    refused("mixed_from", "0", "tufts.mixed_from");
    refused("border_clear_m", "8.5", "tufts.border_clear_m");
    refused("ground_blend", "1.5", "tufts.ground_blend");
    refused("lean", "0.9", "tufts.lean");
    refused("lean", "-0.1", "tufts.lean");
    refused("yaw_jitter_deg", "30.5", "tufts.yaw_jitter_deg");
    refused("foot_blend", "1.1", "tufts.foot_blend");
    refused("foot_until", "0.0", "tufts.foot_until");
    refused("vary_light", "0.31", "tufts.vary_light");
    refused("vary_hue", "-0.01", "tufts.vary_hue");
    refused("height_light", "0.61", "tufts.height_light");
    refused("mip_bias", "0.1", "tufts.mip_bias");
    refused("mip_bias", "-2.1", "tufts.mip_bias");
    refused(
        "bare_from",
        &format!("{:?}", shipped.bare_until),
        "tufts.bare_from",
    );
    refused("bare_until", "1.5", "tufts.bare_from");
    refused("chunk_m", "24", "tufts.chunk_m");
    refused("max_drawn", "60001", "tufts.max_drawn");
    refused("max_total", "1000001", "tufts.max_total");
    refused("cutoff", "0.01", "tufts.cutoff");
    refused("manifest", "\"../tufts.ron\"", "tufts.manifest");
    refused("seed", "1, sead: 1", "sead");
}

#[test]
fn a_look_without_a_tufts_block_has_no_tufts() {
    let without = TerrainLooks::from_ron(&(split_at_tufts().0 + ")")).expect("still valid");
    assert_eq!(without.tufts(), None);
    let mut shipped = TerrainLooks::embedded();
    shipped.tufts = None;
    // The shipped water block stands after the tufts block, so the cut drops it too.
    shipped.water = None;
    assert_eq!(without, shipped, "nothing else changes");
}
