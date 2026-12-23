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
/// WP11.11j4a: terracotta earth from the colour of the cracked earth round the field (empty) to a redder,
/// darker ground (full), the glints rising 0, 33, 66, 100 percent of the look's share, the minimap
/// going from a warm earth tan to a cool grey.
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
            (33, [126, 90, 60], 33, [127, 98, 78]),
            (66, [123, 83, 56], 66, [122, 98, 90]),
            (100, [120, 76, 52], 100, [114, 98, 106]),
        ]
    );
    // The glints themselves (the look's `Flecks`): colour, lattice points per tile, share of the tile,
    // ramp, clustering.
    assert_eq!(
        looks.look_for("ore").pattern,
        sf_render::terrain_look::Pattern::Flecks {
            color: [138, 144, 164],
            bright: [200, 210, 228],
            bright_percent: 10.0,
            period: 88,
            share_percent: 20.0,
            ramp: 0.08,
            cluster: 0.5,
            cluster_period: 12,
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
/// levels get cooler (blue over red) as the cell fills: more blue-grey glints on a browner ground.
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
            [-66, -49, -32, -8][i],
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

/// A glint texel: its blue is far over the blue of its level's ground (the ground's blue is 62 to 66 at
/// every level, the contrast of the look moves it by a tenth, the glint's own is 192: a texel that is at
/// least half glint is over the ground's by 63).
fn glint_texels(tex: &[u8], ground: [u8; 3]) -> usize {
    tex.chunks(4)
        .filter(|p| i32::from(p[2]) > i32::from(ground[2]) + 55)
        .count()
}

/// WP11.11j4a: the stone is dim, not white, and only a few points in it are bright. Of the stone texels of
/// the full level (blue over the ground's by 55) the share whose blue is over 200 (the bright points, blue
/// 228; the stone's own is 164) lies between 5 and 20 percent (the look asks for 10), and the mean of the
/// stone texels stays well under white (every channel under 190). With `bright_percent` at 0 the first fails,
/// with the bright colour used for the whole stone the second does.
#[test]
fn the_stone_is_dim_with_a_few_bright_points() {
    let looks = looks();
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    let level = &r.levels[3];
    let tex = look.level_texture(level);
    let stone: Vec<&[u8]> = tex
        .chunks(4)
        .filter(|p| i32::from(p[2]) > i32::from(level.color[2]) + 55)
        .collect();
    let bright = stone.iter().filter(|p| p[2] > 200).count();
    let share = 100.0 * bright as f32 / stone.len() as f32;
    println!(
        "bright share of the stone {share:.1} percent of {} texels",
        stone.len()
    );
    assert!((5.0..=20.0).contains(&share), "bright share {share}");
    for c in 0..3 {
        let m = stone.iter().map(|p| f32::from(p[c])).sum::<f32>() / stone.len() as f32;
        assert!(m < 190.0, "the stone is too light in channel {c}: {m}");
    }
}

/// An empty cell has no glints at all: its texture is the ground colour with the look's variation only.
#[test]
fn an_empty_cell_has_no_flecks() {
    let looks = looks();
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    let empty = glint_texels(&look.level_texture(&r.levels[0]), r.levels[0].color);
    let full = glint_texels(&look.level_texture(&r.levels[3]), r.levels[3].color);
    assert_eq!(empty, 0);
    assert!(full > 1000, "a full cell shows glints ({full})");
}

/// WP11.11j4a: the fill is read from the glints. The share of glint texels rises with every level by
/// about a third of the look's 20 percent of the tile (measured 0, 6.6, 13.2 and 20.0 percent of the texels whose blue is
/// over the ground's by 55 or more).
#[test]
fn ore_levels_differ_by_fleck_share() {
    let looks = looks();
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    let texels = (sf_render::terrain::TEXTURE_SIZE * sf_render::terrain::TEXTURE_SIZE) as f32;
    let share: Vec<f32> = r
        .levels
        .iter()
        .map(|l| 100.0 * glint_texels(&look.level_texture(l), l.color) as f32 / texels)
        .collect();
    println!("glint share per level: {share:?}");
    assert_eq!(share[0], 0.0);
    for i in 1..4 {
        assert!(
            share[i] >= share[i - 1] + 2.5,
            "level {i} has only {} percent against {} below",
            share[i],
            share[i - 1]
        );
    }
    assert!(
        (19.0..=21.0).contains(&share[3]),
        "a full cell is about 20 percent stone: {}",
        share[3]
    );
    // The share is the asked one, not a side effect of the noise: 33 percent of the look's 20 is 6.6.
    for (i, want) in [0.0, 6.6, 13.3, 20.0].into_iter().enumerate() {
        assert!(
            (share[i] - want).abs() <= 0.5,
            "level {i}: {} against {want}",
            share[i]
        );
    }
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
    // only 12.6 to spare), and the fuller levels move away from it, each further than the one below, the full
    // one by more than 8 (9.6 measured; sRGB byte means).
    let mut last = 0.0;
    for l in &r.levels[1..] {
        let d = lab_distance(mean(&look.level_texture(l)), earth.map(f32::from));
        assert!(d > last, "{d} is not further from the earth than {last}");
        last = d;
    }
    assert!(last > 8.0, "the full level is dE {last:.1} from the earth");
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

/// WP11.11j4a: the stone gathers in patches that stay small. The largest connected group of stone texels
/// in any level is at most 1800 texels (about 1.5 m across; a texel is 3 cm), against 591 for the blobs of
/// the old look at 24 lattice points per tile (4-connected, wrapping at the tile edge), and one patch of the
/// full level is over 60 texels.
#[test]
fn ore_fleck_blobs_are_small() {
    let looks = looks();
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    let n = sf_render::terrain::TEXTURE_SIZE as usize;
    for (i, level) in r.levels.iter().enumerate() {
        let tex = look.level_texture(level);
        let glint: Vec<bool> = tex
            .chunks(4)
            .map(|p| i32::from(p[2]) > i32::from(level.color[2]) + 55)
            .collect();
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
        println!("level {i}: largest glint group {largest} texels");
        // WP11.11j4a, second look: patches of stone, not single glints, so the bound is a patch of about
        // 1.5 m (a texel is 3 cm: 1800 texels), and the full level has real patches (over 60 texels).
        assert!(
            largest <= 1800,
            "level {i}: a stone patch of {largest} texels"
        );
        if i == 3 {
            assert!(largest > 60, "the full level has stone patches: {largest}");
        }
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
}

#[test]
fn a_bad_resource_block_is_refused() {
    const FLECKS: &str = "Flecks(color: (200, 200, 0), bright: (250, 250, 250), bright_percent: 10.0, period: 64, share_percent: 10.0, ramp: 0.1, cluster: 0.0, cluster_period: 6)";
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
    let block = |levels: &[String]| format!("(terrain: \"ore\", levels: [{}])", levels.join(","));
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

/// WP11.11j4a: the glint numbers are checked when the file loads.
#[test]
fn bad_glint_numbers_are_refused() {
    let file = |flecks: &str| {
        format!(
            "(edge: (ramp_m: 2.0, wobble_m: 0.7, shore: (0.8, 0.9, 0.9), shore_amount: 0.4),
              looks: [(terrain: \"ore\", color: (1, 2, 3), contrast: 0.2, pattern: Flecks({flecks}))])"
        )
    };
    let flecks_full = |period: u32, share: f32, ramp: f32, cluster: f32, cper: u32, bright: f32| {
        format!(
            "color: (9, 9, 9), bright: (99, 99, 99), bright_percent: {bright}, period: {period}, share_percent: {share}, ramp: {ramp}, cluster: {cluster}, cluster_period: {cper}"
        )
    };
    let flecks = |period: u32, share: f32, ramp: f32, cluster: f32| {
        flecks_full(period, share, ramp, cluster, 6, 10.0)
    };
    assert!(TerrainLooks::from_ron(&file(&flecks(88, 11.0, 0.08, 0.15))).is_ok());
    // The edges of what is allowed are allowed.
    assert!(TerrainLooks::from_ron(&file(&flecks(4, 0.0, 0.005, 0.0))).is_ok());
    assert!(TerrainLooks::from_ron(&file(&flecks(128, 50.0, 0.5, 2.0))).is_ok());
    assert!(TerrainLooks::from_ron(&file(&flecks_full(88, 10.0, 0.08, 0.5, 2, 0.0))).is_ok());
    assert!(TerrainLooks::from_ron(&file(&flecks_full(88, 10.0, 0.08, 0.5, 32, 100.0))).is_ok());
    for (what, bad) in [
        ("period under 4", flecks(3, 11.0, 0.08, 0.15)),
        (
            "period over the texture's 128 texels",
            flecks(129, 11.0, 0.08, 0.15),
        ),
        ("share over 50", flecks(88, 50.5, 0.08, 0.15)),
        ("negative share", flecks(88, -1.0, 0.08, 0.15)),
        ("ramp under 0.005", flecks(88, 11.0, 0.004, 0.15)),
        ("ramp over 0.5", flecks(88, 11.0, 0.51, 0.15)),
        ("cluster over 2", flecks(88, 11.0, 0.08, 2.1)),
        (
            "cluster period under 2",
            flecks_full(88, 11.0, 0.08, 0.5, 1, 10.0),
        ),
        (
            "cluster period over 32",
            flecks_full(88, 11.0, 0.08, 0.5, 33, 10.0),
        ),
        (
            "bright share over 100",
            flecks_full(88, 11.0, 0.08, 0.5, 6, 100.5),
        ),
    ] {
        let e = TerrainLooks::from_ron(&file(&bad)).expect_err(what);
        assert!(e.0.contains("flecks need"), "{what}: {}", e.0);
    }
    // A field that is missing is refused as well (no silent default).
    assert!(
        TerrainLooks::from_ron(&file("color: (9, 9, 9), period: 88, share_percent: 11.0")).is_err()
    );
}
