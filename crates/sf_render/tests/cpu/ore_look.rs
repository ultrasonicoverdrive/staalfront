//! The fill levels of the ore look (WP7.1): which level a cell shows, that the textures and the
//! minimap colours of the levels fit together, and that a bad `resource` block is refused.

use sf_data::terrain::TerrainTypes;
use sf_render::terrain_look::{LookError, TerrainLooks};

fn looks() -> TerrainLooks {
    TerrainLooks::embedded()
}

fn mean(texture: &[u8]) -> [f32; 3] {
    let n = (texture.len() / 4) as f32;
    let mut sum = [0.0_f32; 3];
    for p in texture.chunks(4) {
        for c in 0..3 {
            sum[c] += f32::from(p[c]);
        }
    }
    sum.map(|s| s / n)
}

/// The shipped levels, written out: changing `terrain_look.ron` means changing this on purpose.
/// WP11.11j4a: brown earth of one hue, a little darker with the fill, the rock rising 0, 33, 66, 100 percent of
/// the look's share, the minimap going from a warm earth tan to a cool grey.
#[test]
fn the_shipped_levels_are_pinned() {
    let looks = looks();
    let r = looks.resource().unwrap();
    assert_eq!(r.terrain, "ore");
    let got: Vec<(u8, [u8; 3], u8, [u8; 3])> = r
        .levels
        .iter()
        .map(|l| (l.up_to_percent, l.color, l.flecks_percent, l.minimap))
        .collect();
    assert_eq!(
        got,
        vec![
            (0, [128, 96, 62], 0, [130, 98, 64]),
            (33, [132, 99, 64], 33, [127, 98, 78]),
            (66, [135, 101, 65], 66, [122, 98, 90]),
            (100, [137, 103, 66], 100, [112, 100, 106]),
        ]
    );
    // The rock itself (the look's `Flecks`).
    assert_eq!(
        looks.look_for("ore").pattern,
        sf_render::terrain_look::Pattern::Flecks {
            color: [88, 95, 110],
            period: 12,
            share_percent: 12.0,
            ramp: 0.10,
            size: 1.6,
            size_power: 2.5,
            cluster: 0.8,
            cluster_period: 3,
            relief: 0.60,
            shadow: 0.30,
        }
    );
    assert_eq!(looks.stone_color(), Some([88, 95, 110]));
    // How the repeat of the tile is hidden.
    assert_eq!(
        r.repeat,
        sf_render::terrain_look::GroundRepeat {
            patch_cell_m: 4.0,
            vary_cell_m: 6.0,
            vary_amount: 0.10,
        }
    );
}

/// Empty is level 0 and nothing else is; a non-empty cell never shows empty; the boundaries are
/// inclusive (the fill is `amount * 100 / max`, rounded down); full is the last level.
#[test]
fn a_cell_shows_the_first_level_that_holds_its_fill() {
    let looks = looks();
    let r = looks.resource().unwrap();
    let level = |amount| r.level_of(amount, 160);
    assert_eq!(level(0), 0);
    assert_eq!(level(1), 1, "one unit is not empty");
    assert_eq!(level(54), 1, "33 percent (33.75 rounded down) is level 1");
    assert_eq!(level(55), 2, "34 percent");
    assert_eq!(level(106), 2, "66 percent (66.25 rounded down)");
    assert_eq!(level(107), 2, "66 percent (66.9 rounded down)");
    assert_eq!(level(108), 3, "67 percent");
}

#[test]
fn the_top_levels_hold_a_full_cell() {
    let looks = looks();
    let r = looks.resource().unwrap();
    assert_eq!(r.level_of(160, 160), 3);
    assert_eq!(r.level_of(120, 160), 3, "the start amount is 75 percent");
    // A maximum of zero cannot divide by zero.
    assert_eq!(r.level_of(5, 0), 3);
}

/// Each level's minimap colour is near the mean of its texture (as for the types), and the
/// levels get cooler (blue over red) as the cell fills: more blue-grey rock on the same brown earth.
#[test]
fn level_textures_agree_with_their_minimap_colours_and_cool_down() {
    let looks = looks();
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    let mut last_cool = f32::MIN;
    let mut first_lum = 0.0;
    for (i, level) in r.levels.iter().enumerate() {
        let tex = look.level_texture(level);
        let m = mean(&tex);
        let d = (0..3)
            .map(|c| (m[c] - f32::from(level.minimap[c])).powi(2))
            .sum::<f32>()
            .sqrt();
        assert!(
            d < 40.0,
            "level {i}: minimap {:?} vs mean {m:?} ({d})",
            level.minimap
        );
        let cool = m[2] - m[0];
        assert!(
            cool > last_cool,
            "level {i} is not cooler than the one below"
        );
        last_cool = cool;
        // The mean luminance stays within 8 of the empty level's: the unit limits of `terrain_readability`
        // leave no darker ground, and the stone is only a little lighter than the earth.
        let lum = 0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2];
        if i == 0 {
            first_lum = lum;
        }
        assert!(
            (lum - first_lum).abs() < 8.0,
            "level {i}: luminance {lum} against {first_lum}"
        );
        // The minimap says the same: the blue gains on the red with every level.
        let mini_cool = i32::from(level.minimap[2]) - i32::from(level.minimap[0]);
        assert_eq!(
            mini_cool,
            [-66, -49, -32, -6][i],
            "level {i}: the minimap blue over red"
        );
    }
    // The full level is the look itself.
    assert_eq!(
        look.level_texture(r.levels.last().unwrap()),
        look.texture(),
        "the full level draws as the plain ore look"
    );
}

/// Whether a texel is rock: its blue is over 0.75 of its red. The earth's is 0.48 at every level and the rock's
/// 1.23, and neither the lit and dark sides of a stone nor the contrast of the look move that ratio.
fn is_rock(p: &[u8]) -> bool {
    f32::from(p[2]) > 0.75 * f32::from(p[0])
}

fn rock_texels(tex: &[u8]) -> usize {
    tex.chunks(4).filter(|p| is_rock(p)).count()
}

/// WP11.11j4a: the rock is dark blue-grey pieces with a lit and a dark side, and nothing in the ground sparkles.
/// The lighter fifth of the rock texels is at least 1.8 times the darker fifth in luminance, no texel of any level is
/// lighter than 1.65 times the colour of its earth, at most 4.5 percent of the ground is lighter than 1.3 times it, and
/// the rock as a whole is darker than the earth. With `relief` 0 the first fails; the first round's look (a fifth of
/// the ground at 1.7 times the earth, points at 2.5) fails the other three.
#[test]
fn the_rock_has_a_dark_side_and_nothing_sparkles() {
    let looks = looks();
    let look = looks.look_for("ore");
    let lum =
        |p: &[u8]| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
    let avg = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    for (i, level) in looks.resource().unwrap().levels.iter().enumerate() {
        let tex = look.level_texture(level);
        let earth = lum(&level.color);
        let top = tex.chunks(4).map(lum).fold(0.0, f32::max);
        let texels = (tex.len() / 4) as f32;
        let light = tex.chunks(4).filter(|p| lum(p) > 1.3 * earth).count() as f32 / texels;
        println!(
            "level {i}: lightest texel {top:.1} on {earth:.1}, share over 1.3 times {light:.4}"
        );
        assert!(
            top <= 1.65 * earth,
            "level {i}: a texel of {top} on earth of {earth}"
        );
        assert!(light <= 0.045, "level {i}: {light} of the ground glitters");
        let mut rock: Vec<f32> = tex.chunks(4).filter(|p| is_rock(p)).map(lum).collect();
        if i == 0 {
            assert!(rock.is_empty());
            continue;
        }
        rock.sort_by(f32::total_cmp);
        let fifth = rock.len() / 5;
        let (dark, light) = (avg(&rock[..fifth]), avg(&rock[rock.len() - fifth..]));
        println!(
            "level {i}: rock {:.1}, dark side {dark:.1}, lit side {light:.1}, earth {earth:.1}, lightest texel {top:.1}",
            avg(&rock)
        );
        assert!(light >= 1.8 * dark, "level {i}: flat rock, {light} {dark}");
        assert!(
            avg(&rock) < earth,
            "level {i}: the rock is lighter than the earth"
        );
    }
}

/// WP11.11j4a: the lit side of a stone faces up and left, where the sun of the light presets stands, and its foot on
/// the other side is dark: earth beside a stone's lower right edge is darker than earth beside its upper left one.
#[test]
fn the_rock_is_lit_from_the_upper_left() {
    let looks = looks();
    let tex = looks.look_for("ore").texture();
    let n = sf_render::terrain::TEXTURE_SIZE as usize;
    let at = |x: usize, y: usize| {
        let i = ((y % n) * n + x % n) * 4;
        &tex[i..i + 4]
    };
    let green = |x: usize, y: usize| f32::from(at(x, y)[1]);
    let (mut lit, mut dark, mut before, mut behind) = (vec![], vec![], vec![], vec![]);
    for y in 0..n {
        for x in 0..n {
            let (up, down) = ((x + n - 2, y + n - 2), (x + 2, y + 2));
            let (rock_up, rock_down) = (is_rock(at(up.0, up.1)), is_rock(at(down.0, down.1)));
            match (is_rock(at(x, y)), rock_up, rock_down) {
                (true, false, true) => lit.push(green(x, y)),
                (true, true, false) => dark.push(green(x, y)),
                (false, false, true) => before.push(green(x, y)),
                (false, true, false) => behind.push(green(x, y)),
                _ => {}
            }
        }
    }
    let avg = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let (lit, dark, before, behind) = (avg(&lit), avg(&dark), avg(&before), avg(&behind));
    println!("rock lit {lit:.1} dark {dark:.1}, earth before {before:.1} behind {behind:.1}");
    assert!(lit > 1.4 * dark, "{lit} {dark}");
    assert!(before > behind + 8.0, "{before} {behind}");
}

/// An empty cell has no rock at all: its texture is the ground colour with the look's variation only.
#[test]
fn an_empty_cell_has_no_flecks() {
    let looks = looks();
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    let empty = rock_texels(&look.level_texture(&r.levels[0]));
    let full = rock_texels(&look.level_texture(&r.levels[3]));
    assert_eq!(empty, 0);
    assert!(full > 1000, "a full cell shows rock ({full})");
}

/// WP11.11j4a: the fill is read from the rock. Its share of the tile rises with every level by a third of the
/// look's 12 percent, and the levels are apart as seen: neighbours' means are at least dE 0.9 apart, and the
/// full level is at least dE 3.5 from the empty one (sRGB byte means, CIE76; the earth keeps one hue, so the rock is
/// what tells them apart up close and the minimap from afar).
#[test]
fn ore_levels_differ_by_fleck_share() {
    let looks = looks();
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    let texels = (sf_render::terrain::TEXTURE_SIZE * sf_render::terrain::TEXTURE_SIZE) as f32;
    let share: Vec<f32> = r
        .levels
        .iter()
        .map(|l| 100.0 * rock_texels(&look.level_texture(l)) as f32 / texels)
        .collect();
    println!("rock share per level: {share:?}");
    assert_eq!(share[0], 0.0);
    for i in 1..4 {
        assert!(
            share[i] >= share[i - 1] + 3.0,
            "level {i} has only {} percent against {} below",
            share[i],
            share[i - 1]
        );
    }
    // The share is the asked one, not a side effect of the noise: 33 percent of the look's 12 is 4.
    for (i, want) in [0.0, 3.96, 7.92, 12.0].into_iter().enumerate() {
        assert!(
            (share[i] - want).abs() <= 0.7,
            "level {i}: {} against {want}",
            share[i]
        );
    }
    let means: Vec<[f32; 3]> = r
        .levels
        .iter()
        .map(|l| mean(&look.level_texture(l)))
        .collect();
    let steps: Vec<f32> = means.windows(2).map(|w| lab_distance(w[0], w[1])).collect();
    let whole = lab_distance(means[0], means[3]);
    println!("dE between neighbouring levels {steps:?}, empty to full {whole:.2}, means {means:?}");
    assert!(steps.iter().all(|&d| d >= 0.9), "{steps:?}");
    assert!(whole >= 3.5, "{whole}");
}

/// WP11.11j4a: an empty field is the cracked earth round it, so that a worked-out field fades into the
/// ground instead of ending in an edge. Level 0's mean is within dE 6 of the `far_mean` of the splat
/// layer `earth_cracked` (the colour that layer takes past the detail range), both unlit sRGB, CIE76.
#[test]
fn empty_ore_is_close_to_cracked_earth() {
    let looks = looks();
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    let manifest = sf_render::terrain_splat::SplatManifest::from_ron(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/terrain/splat/splat_manifest.ron"),
        )
        .unwrap(),
    )
    .unwrap();
    let earth = manifest
        .layers
        .iter()
        .find(|l| l.name == "earth_cracked")
        .expect("the earth layer")
        .far_mean;
    assert_eq!(earth, [116, 93, 63], "the manifest the pin was measured on");
    let m = mean(&look.level_texture(&r.levels[0]));
    let d = lab_distance(m, earth.map(f32::from));
    println!("empty ore {m:?} against earth {earth:?}: dE {d:.2}");
    assert!(
        d <= 6.0,
        "an empty field is dE {d:.1} from the cracked earth"
    );
    // The empty level lies a little to the light side of the earth on purpose (the units on the earth itself have
    // only 12.6 to spare). The fuller levels are the same earth with rock in it, so none is far from it either.
    for (i, l) in r.levels.iter().enumerate() {
        let d = lab_distance(mean(&look.level_texture(l)), earth.map(f32::from));
        println!("level {i} against the cracked earth: dE {d:.2}");
        assert!(d <= 8.0, "level {i} is dE {d:.1} from the cracked earth");
    }
}

fn lab_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let lab = |c: [f32; 3]| {
        let lin = c.map(|v| {
            let v = v / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        let x = 0.4124 * lin[0] + 0.3576 * lin[1] + 0.1805 * lin[2];
        let y = 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
        let z = 0.0193 * lin[0] + 0.1192 * lin[1] + 0.9505 * lin[2];
        let f = |t: f32| {
            if t > 216.0 / 24389.0 {
                t.cbrt()
            } else {
                (24389.0 / 27.0 * t + 16.0) / 116.0
            }
        };
        let (fx, fy, fz) = (f(x / 0.95047), f(y), f(z / 1.08883));
        [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
    };
    let (a, b) = (lab(a), lab(b));
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// WP11.11j4a: the rock is separate pieces, not a crust. The largest connected group of rock texels of every
/// level (4-connected, wrapping at the tile edge) is at most 1.3 times what was measured on the shipped look; a texel
/// is 3 cm, so the largest of the full level, a handful of stones that touch, is 0.4 square metre.
#[test]
fn ore_fleck_blobs_are_small() {
    let looks = looks();
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    let n = sf_render::terrain::TEXTURE_SIZE as usize;
    let mut groups = Vec::new();
    for (i, level) in r.levels.iter().enumerate() {
        let tex = look.level_texture(level);
        let glint: Vec<bool> = tex.chunks(4).map(is_rock).collect();
        let mut seen = vec![false; n * n];
        let mut largest = 0;
        for start in 0..n * n {
            if !glint[start] || seen[start] {
                continue;
            }
            let (mut stack, mut area) = (vec![start], 0);
            seen[start] = true;
            while let Some(at) = stack.pop() {
                area += 1;
                let (x, y) = (at % n, at / n);
                for (dx, dy) in [(1, 0), (n - 1, 0), (0, 1), (0, n - 1)] {
                    let next = (y + dy) % n * n + (x + dx) % n;
                    if glint[next] && !seen[next] {
                        seen[next] = true;
                        stack.push(next);
                    }
                }
            }
            largest = largest.max(area);
        }
        println!("level {i}: largest group of rock {largest} texels");
        groups.push(largest);
    }
    for (i, (largest, measured)) in groups.iter().zip([0, 75, 122, 440]).enumerate() {
        assert!(
            largest * 10 <= measured * 13 && largest * 13 >= measured * 10,
            "level {i}: a group of {largest} texels, {measured} measured"
        );
    }
}

#[test]
fn the_surface_has_the_level_layers_after_the_types() {
    let types = TerrainTypes::embedded();
    let looks = looks();
    let map = sf_data::map::generate::generate_cells(64, 64, 1);
    let surface = sf_render::terrain_look::terrain_surface(&map, &types, &looks);
    let res = surface.resource.expect("resource layers");
    assert_eq!(res.type_id, types.id_of("ore").unwrap());
    assert_eq!(usize::from(res.first_layer), types.len());
    assert_eq!(surface.layers.len(), types.len() + 4);
    // The level layers are the level textures.
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    for (i, level) in r.levels.iter().enumerate() {
        assert_eq!(
            surface.layers[usize::from(res.first_layer) + i],
            look.level_texture(level)
        );
    }
    // The repeat break is for the ore layer and its levels only, and only where there are any.
    let ore = types.iter().position(|t| t.name == "ore").unwrap();
    assert_eq!(surface.repeat_mask, 1 << ore | 0b1111 << res.first_layer);
    assert_eq!(surface.repeat_mask, 0b11_1101_0000);
    assert_eq!(surface.repeat, Some(r.repeat));
}

#[test]
fn a_bad_resource_block_is_refused() {
    const FLECKS: &str = "Flecks(color: (200, 200, 0), period: 12, share_percent: 10.0, ramp: 0.1, size: 1.0, size_power: 2.0, cluster: 0.0, cluster_period: 6, relief: 0.3, shadow: 0.3)";
    let base = |res: &str| {
        format!(
            "(edge: (ramp_m: 2.0, wobble_m: 0.7, shore: (0.8, 0.9, 0.9), shore_amount: 0.4),
              resource: {res},
              looks: [(terrain: \"ore\", color: (1, 2, 3), contrast: 0.2,
                       pattern: {FLECKS})])"
        )
    };
    let lvl = |up, flecks| {
        format!(
            "(up_to_percent: {up}, color: (1, 2, 3), flecks_percent: {flecks}, minimap: (1, 2, 3))"
        )
    };
    let repeating = |levels: &[String], repeat: &str| {
        format!(
            "(terrain: \"ore\", levels: [{}], repeat: ({repeat}))",
            levels.join(",")
        )
    };
    let block = |levels: &[String]| {
        repeating(
            levels,
            "patch_cell_m: 4.0, vary_cell_m: 6.0, vary_amount: 0.1",
        )
    };
    let ok = block(&[lvl(0, 0), lvl(100, 100)]);
    assert!(TerrainLooks::from_ron(&base(&ok)).is_ok());
    for (what, bad) in [
        ("empty", block(&[])),
        ("no empty level", block(&[lvl(10, 0), lvl(100, 100)])),
        ("not ending at 100", block(&[lvl(0, 0), lvl(90, 100)])),
        (
            "not rising",
            block(&[lvl(0, 0), lvl(50, 50), lvl(50, 70), lvl(100, 100)]),
        ),
        ("flecks over 100", block(&[lvl(0, 0), lvl(100, 101)])),
    ] {
        let e: Result<TerrainLooks, LookError> = TerrainLooks::from_ron(&base(&bad));
        assert!(e.is_err(), "{what} should be refused");
    }
    for bad in [
        "patch_cell_m: 0.0, vary_cell_m: 6.0, vary_amount: 0.1",
        "patch_cell_m: 4.0, vary_cell_m: 0.5, vary_amount: 0.1",
        "patch_cell_m: 4.0, vary_cell_m: 6.0, vary_amount: 0.4",
    ] {
        let e = TerrainLooks::from_ron(&base(&repeating(&[lvl(0, 0), lvl(100, 100)], bad)))
            .expect_err(bad);
        assert!(e.0.contains("repeat needs"), "{bad}: {}", e.0);
    }
    // A resource whose type has no Flecks look.
    let text = base(&ok).replace(FLECKS, "Noise");
    assert!(TerrainLooks::from_ron(&text).is_err());
    // And a resource that names no terrain type.
    let looks = TerrainLooks::from_ron(
        &base(&ok).replace("terrain: \"ore\", levels", "terrain: \"nope\", levels"),
    );
    // Without flecks look for "nope" it is already refused at parse; with the check against
    // the table it is refused too.
    assert!(looks.is_err());
}

/// WP11.11j4a: the numbers of the rock are checked when the file loads; each bad one alone is refused, its limits
/// are allowed.
#[test]
fn bad_rock_numbers_are_refused() {
    const GOOD: [(&str, &str); 9] = [
        ("period", "12"),
        ("share_percent", "14.0"),
        ("ramp", "0.1"),
        ("size", "1.6"),
        ("size_power", "2.5"),
        ("cluster", "0.8"),
        ("cluster_period", "3"),
        ("relief", "0.5"),
        ("shadow", "0.35"),
    ];
    let load = |skip: &str, change: &[(&str, &str)]| {
        let fields: Vec<String> = GOOD
            .iter()
            .filter(|(k, _)| *k != skip)
            .map(|(k, v)| {
                let v = change.iter().find(|c| c.0 == *k).map_or(*v, |c| c.1);
                format!("{k}: {v}")
            })
            .collect();
        TerrainLooks::from_ron(&format!(
            "(edge: (ramp_m: 2.0, wobble_m: 0.7, shore: (0.8, 0.9, 0.9), shore_amount: 0.4),
              looks: [(terrain: \"ore\", color: (1, 2, 3), contrast: 0.2, pattern: Flecks(color: (9, 9, 9), {}))])",
            fields.join(", ")
        ))
    };
    assert!(load("", &[]).is_ok());
    for (key, low, high, under, over) in [
        ("period", "4", "32", "3", "33"),
        ("share_percent", "0.0", "50.0", "-1.0", "50.5"),
        ("ramp", "0.005", "0.5", "0.004", "0.51"),
        ("size", "0.5", "2.0", "0.4", "2.1"),
        ("size_power", "0.5", "4.0", "0.4", "4.1"),
        ("cluster", "0.0", "2.0", "-0.1", "2.1"),
        // Patches finer than the stones themselves would mean nothing.
        ("cluster_period", "2", "12", "1", "13"),
        ("relief", "0.0", "0.8", "-0.1", "0.9"),
        ("shadow", "0.0", "0.8", "-0.1", "0.9"),
    ] {
        for v in [low, high] {
            assert!(load("", &[(key, v)]).is_ok(), "{key} {v}");
        }
        for v in [under, over] {
            let e = load("", &[(key, v)]).expect_err(key);
            assert!(e.0.contains("flecks need"), "{key} {v}: {}", e.0);
        }
        // A field that is missing is refused as well (no silent default).
        assert!(load(key, &[]).is_err(), "without {key}");
    }
}
