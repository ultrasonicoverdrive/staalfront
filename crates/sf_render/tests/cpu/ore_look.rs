//! The fill levels of the ore look (WP7.1, WP11.11j4a): which level a cell shows, what the ore tile looks like at each
//! level (measured with `SplatSet::ground_texels`, the CPU copy of the shader), that the minimap says the same, and that
//! a bad `resource` block is refused. The painted `Flecks` look is what a game without the splat tiles shows.

use std::path::PathBuf;
use std::sync::LazyLock;

use sf_data::terrain::TerrainTypes;
use sf_render::terrain_look::{GroundLay, LookError, TerrainLooks};
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatManifest, SplatSet};

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

static SPLAT: LazyLock<SplatSet> =
    LazyLock::new(|| SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).expect("the splat tiles"));

/// The mean colour of a cell of each fill level as drawn (averaged in linear light, as the mips do), sRGB.
fn level_means() -> Vec<[f32; 3]> {
    let looks = looks();
    let r = looks.resource().unwrap();
    r.levels
        .iter()
        .map(|l| {
            let px = SPLAT
                .ground_texels(0, &r.ground, l.fill)
                .expect("the ore tile");
            let n = px.len() as f32;
            std::array::from_fn(|k| {
                let v = px.iter().map(|p| p[k]).sum::<f32>() / n;
                255.0 * (1.055 * v.powf(1.0 / 2.4) - 0.055)
            })
        })
        .collect()
}

/// How much of the tile lies under each fill level, texel by texel (0 = earth, 1 = ore ground).
fn covers() -> Vec<Vec<f32>> {
    // Read off the colours: how far a texel has gone from the bare earth to the whole ore ground.
    let looks = looks();
    let r = looks.resource().unwrap();
    let at = |fill: f32| SPLAT.ground_texels(0, &r.ground, fill).unwrap();
    let (earth, ore) = (at(0.0), at(2.0));
    r.levels
        .iter()
        .map(|l| {
            at(l.fill)
                .iter()
                .zip(earth.iter().zip(&ore))
                .map(|(p, (e, o))| {
                    let (d, whole): (f32, f32) = (0..3).fold((0.0, 0.0), |(a, b), k| {
                        (a + (p[k] - e[k]) * (o[k] - e[k]), b + (o[k] - e[k]).powi(2))
                    });
                    if whole > 1e-6 { d / whole } else { 0.0 }
                })
                .collect()
        })
        .collect()
}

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
#[test]
fn the_shipped_levels_are_pinned() {
    let looks = looks();
    let r = looks.resource().unwrap();
    assert_eq!(r.terrain, "ore");
    type Level = (u8, [u8; 3], u8, [u8; 3], f32);
    let got: Vec<Level> = r
        .levels
        .iter()
        .map(|l| {
            (
                l.up_to_percent,
                l.color,
                l.flecks_percent,
                l.minimap,
                l.fill,
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (0, [102, 60, 68], 0, [121, 91, 62], 0.0),
            (33, [110, 52, 52], 30, [135, 90, 53], 0.36),
            (66, [112, 58, 46], 65, [141, 88, 45], 0.70),
            (100, [98, 59, 38], 100, [141, 82, 36], 1.15),
        ]
    );
    assert_eq!(looks.stone_color(), Some([170, 97, 32]));
    assert_eq!(
        r.ground,
        GroundLay {
            patch_cell_m: 3.6,
            vary_cell_m: 6.0,
            vary_amount: 0.12,
            edge_coarse_m: 1.8,
            edge_fine_m: 0.6,
            edge_noise: 3.0,
            edge_from: 0.16,
            edge_width: 0.62,
            soft_near: 0.05,
            soft_far: 0.50,
            height_pull: 0.10,
            far_blur: 0.36,
            far_relief: 1.0,
            far_from_lod: 1.4,
            far_until_lod: 2.0,
            dust_tint: [1.24, 0.90, 0.73],
            dust_amount: 0.45,
            specular: [0.06, 0.042, 0.026],
            min_roughness: 0.45,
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

/// Each level's minimap colour is the mean of what the cell shows (within 3 RGB steps in all), and the ground gets
/// warmer with every level (red over blue, by at least 10): more orange stone on the same earth.
#[test]
fn the_minimap_is_the_mean_of_each_level_and_the_levels_get_warmer() {
    let looks = looks();
    let r = looks.resource().unwrap();
    let mut last = f32::MIN;
    for (i, (level, m)) in r.levels.iter().zip(level_means()).enumerate() {
        let d = (0..3)
            .map(|c| (m[c] - f32::from(level.minimap[c])).powi(2))
            .sum::<f32>()
            .sqrt();
        println!(
            "level {i}: mean {m:.1?}, minimap {:?}, apart {d:.1}",
            level.minimap
        );
        assert!(
            d < 3.0,
            "level {i}: minimap {:?} vs mean {m:?}",
            level.minimap
        );
        let warm = m[0] - m[2];
        assert!(
            warm >= last + 10.0,
            "level {i}: red over blue {warm} after {last}"
        );
        last = warm;
    }
    assert_eq!(
        looks.look_for("ore").minimap_color(),
        r.levels.last().unwrap().minimap,
        "a map without ore state shows the full level"
    );
}

/// Whole stones go as a field empties and nothing moves: what a lower level shows, every higher one shows too, and
/// the share of the tile that is covered is the fill of the level (within 4 points; the full level covers all).
#[test]
fn a_field_loses_whole_stones_and_the_others_stay() {
    let covers = covers();
    let share: Vec<f32> = covers
        .iter()
        .map(|c| c.iter().sum::<f32>() / c.len() as f32)
        .collect();
    println!("covered per level: {share:.3?}");
    for (i, (got, want)) in share.iter().zip([0.0, 0.36, 0.70, 1.0]).enumerate() {
        assert!(
            (got - want).abs() <= 0.04,
            "level {i}: {got} against {want}"
        );
    }
    for (i, w) in covers.windows(2).enumerate() {
        let lost = w[0]
            .iter()
            .zip(&w[1])
            .filter(|(a, b)| **a > **b + 0.01)
            .count();
        assert_eq!(lost, 0, "level {} hides what level {i} showed", i + 1);
        // Few texels are half there: a stone is in the picture or it is not.
        let half = w[0].iter().filter(|c| (0.1..0.9).contains(*c)).count();
        let half = half as f32 / w[0].len() as f32;
        assert!(
            half < 0.12,
            "level {i}: {half} of the texels are half a stone"
        );
    }
}

/// The ore is warm orange stone and dense: the stones' colour is the one the rest of the game takes for ore, they are
/// over half the tile, and they stand out of a dark crust. The colours never reach the brightness of a light: with
/// no emissive term in the shader, a stone in the sun is a stone.
#[test]
fn the_stones_are_the_ore_colour_and_no_light() {
    let text = std::fs::read_to_string(assets().join(SPLAT_MANIFEST_PATH)).unwrap();
    let ore = SplatManifest::from_ron(&text)
        .unwrap()
        .ore
        .expect("the ore tile");
    let looks = looks();
    assert_eq!(
        looks.stone_color(),
        Some(ore.stone_mean),
        "stone_color is measured on the tile"
    );
    let [r, g, b] = ore.stone_mean.map(i32::from);
    assert!(r > g + 60 && g > b + 50, "orange: {:?}", ore.stone_mean);
    assert!(
        (50..=65).contains(&ore.stone_pct),
        "{} percent stone",
        ore.stone_pct
    );
    let tile = SPLAT.ore.as_ref().unwrap();
    let mut luma: Vec<f32> = tile
        .albedo
        .rgba()
        .chunks_exact(4)
        .map(|p| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
        .collect();
    luma.sort_by(f32::total_cmp);
    let at = |share: f32| luma[(share * (luma.len() - 1) as f32) as usize];
    println!(
        "luma at 10, 50, 90, 100 percent: {} {} {} {}",
        at(0.1),
        at(0.5),
        at(0.9),
        at(1.0)
    );
    assert!(at(0.9) > 2.0 * at(0.1), "dark gaps between light stones");
    assert!(at(1.0) < 180.0, "the lightest texel is {}", at(1.0));
}

/// An empty field is the cracked earth round it with a little ore dust, so a worked-out field does not end in an edge:
/// its mean is within dE 4 of the `far_mean` of the layer `earth_cracked` (sRGB, CIE76).
#[test]
fn empty_ore_is_close_to_cracked_earth() {
    let earth = SPLAT.layers[2].far_mean_srgb;
    assert_eq!(
        (SPLAT.layers[2].name.as_str(), earth),
        ("earth_cracked", [116, 93, 63])
    );
    let d = lab_distance(level_means()[0], earth.map(f32::from));
    println!("empty ore against the cracked earth: dE {d:.2}");
    assert!(
        d <= 4.0,
        "an empty field is dE {d:.1} from the cracked earth"
    );
}

fn lab_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let lab = |c: [f32; 3]| {
        let lin = c.map(|v| sf_render::terrain_splat::srgb_to_linear(v.round() as u8));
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
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

/// The painted look (a game without the splat tiles) still shows the fill: lighter and redder with every level, and
/// the full level is the look itself.
#[test]
fn the_painted_levels_rise_too() {
    let looks = looks();
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    let red: Vec<f32> = r
        .levels
        .iter()
        .map(|l| mean(&look.level_texture(l))[0])
        .collect();
    assert!(red.windows(2).all(|w| w[1] > w[0]), "{red:?}");
    assert_eq!(
        look.level_texture(r.levels.last().unwrap()),
        look.texture(),
        "the full level draws as the plain ore look"
    );
}

/// An empty cell has no flecks at all: its texture is the ground colour with the look's
/// variation only, so it holds far fewer distinct bright pixels than a full one.
#[test]
fn an_empty_cell_has_no_flecks() {
    let looks = looks();
    let look = looks.look_for("ore");
    let r = looks.resource().unwrap();
    // A fleck is the look's copper (226, 138, 66) blended in; the ground never gets past a red of
    // about 130 (WP11.6e: the flecks are muted, so the old green threshold of 150 no longer fits).
    let bright = |tex: &[u8]| tex.chunks(4).filter(|p| p[0] > 180 && p[1] > 110).count();
    let empty = bright(&look.level_texture(&r.levels[0]));
    let full = bright(&look.level_texture(&r.levels[3]));
    assert_eq!(empty, 0);
    assert!(full > 200, "a full cell shows flecks ({full})");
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
    // The layer a map without ore state shows: the shader draws it as the full level.
    let ore = types.iter().position(|t| t.name == "ore").unwrap();
    assert_eq!(usize::from(res.plain_layer), ore);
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
    let base = |res: &str| {
        format!(
            "(edge: (ramp_m: 2.0, wobble_m: 0.7, shore: (0.8, 0.9, 0.9), shore_amount: 0.4),
              resource: {res},
              looks: [(terrain: \"ore\", color: (1, 2, 3), contrast: 0.2,
                       pattern: Flecks(color: (200, 200, 0)))])"
        )
    };
    let filled = |up, flecks, fill: f32| {
        format!(
            "(up_to_percent: {up}, color: (1, 2, 3), flecks_percent: {flecks}, minimap: (1, 2, 3), fill: {fill:?})"
        )
    };
    let lvl = |up: u32, flecks: u32| filled(up, flecks, up as f32 / 100.0);
    const GROUND: &str = "patch_cell_m: 3.6, vary_cell_m: 6.0, vary_amount: 0.1, edge_coarse_m: 1.8, \
        edge_fine_m: 0.6, edge_noise: 3.0, edge_from: 0.2, edge_width: 0.6, soft_near: 0.05, soft_far: 0.5, \
        height_pull: 0.1, far_blur: 0.4, far_relief: 0.9, far_from_lod: 1.4, far_until_lod: 2.0, \
        dust_tint: (1.2, 0.9, 0.7), dust_amount: 0.4, specular: (0.06, 0.04, 0.03), min_roughness: 0.45";
    let laid = |levels: &[String], ground: &str| {
        format!(
            "(terrain: \"ore\", levels: [{}], stone_color: (1, 2, 3), ground: ({ground}))",
            levels.join(",")
        )
    };
    let block = |levels: &[String]| laid(levels, GROUND);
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
    // WP11.11j4a: the fills start at 0 and rise, at most 2.
    for fills in [[0.1, 1.0], [0.0, 0.0], [0.0, 2.1]] {
        let bad = block(&[filled(0, 0, fills[0]), filled(100, 100, fills[1])]);
        let e = TerrainLooks::from_ron(&base(&bad)).expect_err("fills");
        assert!(e.0.contains("fill"), "{fills:?}: {e}");
    }
    // Every number of the ground has a range, and the refusal names it.
    let two = [lvl(0, 0), lvl(100, 100)];
    for (from, to) in [
        ("patch_cell_m: 3.6", "patch_cell_m: 0.5"),
        ("vary_cell_m: 6.0", "vary_cell_m: 0.0"),
        ("vary_amount: 0.1", "vary_amount: 0.4"),
        ("edge_coarse_m: 1.8", "edge_coarse_m: 0.0"),
        ("edge_fine_m: 0.6", "edge_fine_m: 0.0"),
        ("edge_noise: 3.0", "edge_noise: 5.0"),
        ("edge_from: 0.2", "edge_from: -0.1"),
        ("edge_width: 0.6", "edge_width: 0.9"),
        ("soft_near: 0.05", "soft_near: 0.0"),
        ("soft_far: 0.5", "soft_far: 0.01"),
        ("height_pull: 0.1", "height_pull: 0.9"),
        ("far_blur: 0.4", "far_blur: 3.0"),
        ("far_relief: 0.9", "far_relief: 1.1"),
        ("far_from_lod: 1.4", "far_from_lod: 2.5"),
        ("far_until_lod: 2.0", "far_until_lod: 9.5"),
        ("dust_tint: (1.2", "dust_tint: (2.2"),
        ("dust_amount: 0.4", "dust_amount: 1.4"),
        ("specular: (0.06", "specular: (0.6"),
        ("min_roughness: 0.45", "min_roughness: 0.01"),
    ] {
        assert!(GROUND.contains(from), "{from}");
        let bad = laid(&two, &GROUND.replace(from, to));
        let e = TerrainLooks::from_ron(&base(&bad)).expect_err(to);
        let key = to.split(':').next().unwrap();
        assert!(e.0.contains(key), "{to}: {e}");
    }
    // 0 is no repeat break.
    let off = GROUND.replace("patch_cell_m: 3.6", "patch_cell_m: 0.0");
    assert!(TerrainLooks::from_ron(&base(&laid(&two, &off))).is_ok());
    // A resource whose type has no Flecks look.
    let text = base(&ok).replace("Flecks(color: (200, 200, 0))", "Noise");
    assert!(TerrainLooks::from_ron(&text).is_err());
    // And a resource that names no terrain type.
    let looks = TerrainLooks::from_ron(
        &base(&ok).replace("terrain: \"ore\", levels", "terrain: \"nope\", levels"),
    );
    // Without flecks look for "nope" it is already refused at parse; with the check against
    // the table it is refused too.
    assert!(looks.is_err());
}
