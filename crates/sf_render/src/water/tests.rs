use super::*;
use crate::terrain_look::{EMBEDDED_TERRAIN_LOOK, TerrainLooks};

fn shipped() -> WaterLook {
    TerrainLooks::embedded().water().unwrap().clone()
}

#[test]
fn the_shipped_water_is_pinned() {
    let want = WaterLook {
        line: Line {
            round_m: 2,
            wave_m: 11.0,
            wander_m: 0.9,
            most_m: 0.6,
            tear_m: 0.2,
            mud_m: 1.5,
            mud_torn_m: 0.8,
            lit_level: 0.6,
        },
        bed: Bed {
            drop_m: 0.6,
            bank_m: 3.0,
            deep_m: 0.6,
            shelf_m: 1.2,
        },
        hull: Hull {
            foam: 0.45,
            width_m: 0.50,
        },
        enabled: true,
        terrain: "water".into(),
        joins: vec!["bridge".into()],
        deep: [60, 67, 38],
        shallow: [104, 98, 60],
        deep_m: 9.0,
        edge_cover: 1.0,
        cover_m: 1.6,
        edge: Edge {
            soft_m: 0.125,
            light: 0.6,
            light_m: 1.2,
            wet_m: 0.35,
            wet: 0.45,
        },
        full_sun: 0.6,
        murk: 0.20,
        murk_m: 53.0,
        ripple: Waves {
            tile_m: 9.0,
            slope: 0.15,
        },
        swell: Waves {
            tile_m: 23.0,
            slope: 0.09,
        },
        flow: Flow {
            speed: 0.8,
            period_s: 5.0,
        },
        drift: Drift {
            speed: 0.35,
            direction_deg: 28.0,
        },
        sky: Sky {
            base: 0.03,
            gain: 0.45,
            grey: 0.6,
        },
        glint: Glint {
            roughness: 0.32,
            strength: 1.0,
            max: 0.6,
            gone_px_m: 0.25,
        },
        fronts: Fronts {
            color: [0.46, 0.43, 0.36],
            amount: 0.50,
            spacing_m: 1.8,
            speed: 0.22,
            width_m: 0.45,
            reach_m: 1.8,
            share: 0.35,
        },
    };
    assert_eq!(shipped(), want);
}

#[test]
fn a_water_block_with_a_wrong_number_is_refused_by_name() {
    let text = EMBEDDED_TERRAIN_LOOK.replace("\r\n", "\n");
    let at = text.find("    water: (\n").unwrap();
    let (before, block) = text.split_at(at);
    for (from, to, key) in [
        ("deep_m: 9.0", "deep_m: 13.0", "deep_m"),
        ("most_m: 0.6", "most_m: 0.9", "line.most_m"),
        ("edge_cover: 1.0", "edge_cover: 1.1", "edge_cover"),
        ("cover_m: 1.6", "cover_m: 0.0", "cover_m"),
        ("(soft_m: 0.125", "(soft_m: 1.5", "edge.soft_m"),
        ("light: 0.6", "light: 1.6", "edge.light"),
        ("light_m: 1.2", "light_m: 0.0", "edge.light_m"),
        ("wet_m: 0.35", "wet_m: 0.6", "edge.wet_m"),
        ("wet: 0.45", "wet: 1.1", "edge.wet"),
        ("full_sun: 0.6", "full_sun: 0.0", "full_sun"),
        ("grey: 0.6", "grey: 1.1", "sky.grey"),
        ("murk: 0.20", "murk: 0.9", "murk"),
        ("murk_m: 53.0", "murk_m: 1.0", "murk_m"),
        ("(tile_m: 9.0", "(tile_m: 0.5", "ripple.tile_m"),
        ("slope: 0.09", "slope: 0.6", "swell.slope"),
        ("(speed: 0.8", "(speed: 6.0", "flow.speed"),
        ("period_s: 5.0", "period_s: 0.0", "flow.period_s"),
        ("(speed: 0.35", "(speed: -1.0", "drift.speed"),
        (
            "direction_deg: 28.0",
            "direction_deg: 361.0",
            "drift.direction_deg",
        ),
        ("(base: 0.03", "(base: 1.5", "sky.base"),
        ("gain: 0.45", "gain: 2.5", "sky.gain"),
        ("roughness: 0.32", "roughness: 0.05", "glint.roughness"),
        ("strength: 1.0", "strength: 11.0", "glint.strength"),
        ("max: 0.6", "max: 1.3", "glint.max"),
        ("gone_px_m: 0.25", "gone_px_m: 0.0", "glint.gone_px_m"),
        ("color: (0.46", "color: (1.46", "fronts.color"),
        ("amount: 0.50", "amount: 1.1", "fronts.amount"),
        ("spacing_m: 1.8", "spacing_m: 0.1", "fronts.spacing_m"),
        ("speed: 0.22", "speed: 4.0", "fronts.speed"),
        ("width_m: 0.45", "width_m: 1.0", "fronts.width_m"),
        ("reach_m: 1.8", "reach_m: 0.1", "fronts.reach_m"),
        ("share: 0.35", "share: 1.1", "fronts.share"),
        ("round_m: 2", "round_m: 5", "line.round_m"),
        ("wave_m: 11.0", "wave_m: 3.0", "line.wave_m"),
        ("wander_m: 0.9", "wander_m: 3.1", "line.wander_m"),
        ("tear_m: 0.2", "tear_m: 0.6", "line.tear_m"),
        ("mud_m: 1.5", "mud_m: 0.1", "line.mud_m"),
        ("mud_torn_m: 0.8", "mud_torn_m: 1.6", "line.mud_torn_m"),
        ("lit_level: 0.6", "lit_level: 1.1", "line.lit_level"),
        ("drop_m: 0.6", "drop_m: 1.1", "bed.drop_m"),
        ("drop_m: 0.6", "drop_m: -0.1", "bed.drop_m"),
        ("bank_m: 3.0", "bank_m: 0.4", "bed.bank_m"),
        ("bank_m: 3.0", "bank_m: 4.1", "bed.bank_m"),
        ("deep_m: 0.6", "deep_m: 0.0", "bed.deep_m"),
        ("deep_m: 0.6", "deep_m: 2.1", "bed.deep_m"),
        ("shelf_m: 1.2", "shelf_m: 0.1", "bed.shelf_m"),
        ("shelf_m: 1.2", "shelf_m: 3.1", "bed.shelf_m"),
        ("foam: 0.45", "foam: -0.1", "hull.foam"),
        ("foam: 0.45", "foam: 1.1", "hull.foam"),
        ("width_m: 0.50", "width_m: 0.01", "hull.width_m"),
        ("width_m: 0.50", "width_m: 2.1", "hull.width_m"),
    ] {
        assert!(block.contains(from), "{from}");
        let bad = format!("{before}{}", block.replacen(from, to, 1));
        let e = TerrainLooks::from_ron(&bad).expect_err(to);
        assert!(e.0.contains(&format!("water.{key} ")), "{to}: {e}");
    }
    // Numbers that are each in range and together are not, for low water; level water may have them.
    for (changes, name) in [
        (
            vec![("(soft_m: 0.125", "(soft_m: 0.31")],
            "water.edge_cover ",
        ),
        (
            vec![("edge_cover: 1.0", "edge_cover: 0.9")],
            "water.edge_cover ",
        ),
        (
            vec![
                ("(soft_m: 0.125", "(soft_m: 0.2"),
                ("tear_m: 0.2", "tear_m: 0.31"),
            ],
            "water.edge_cover ",
        ),
        (
            vec![
                (" mud_m: 1.5", " mud_m: 2.6"),
                ("mud_torn_m: 0.8", "mud_torn_m: 1.3"),
            ],
            "water.line.mud_m ",
        ),
    ] {
        let with = |more: &[(&str, &str)]| {
            let all = changes.iter().chain(more);
            let block = all.fold(block.to_owned(), |b, (from, to)| {
                assert!(b.contains(from), "{from}");
                b.replacen(from, to, 1)
            });
            TerrainLooks::from_ron(&format!("{before}{block}"))
        };
        let e = with(&[]).expect_err(name);
        assert!(e.0.contains(name), "{changes:?}: {e}");
        let level = with(&[("drop_m: 0.6", "drop_m: 0.0")]);
        assert!(level.is_ok(), "{changes:?}: {:?}", level.err());
    }
    let unknown = format!(
        "{before}{}",
        block.replacen("enabled: true", "wet: true", 1)
    );
    assert!(TerrainLooks::from_ron(&unknown).is_err());
}

#[test]
fn water_or_a_join_that_is_no_terrain_type_is_refused() {
    let types = sf_data::terrain::TerrainTypes::embedded();
    let text = EMBEDDED_TERRAIN_LOOK.replace("\r\n", "\n");
    let (before, block) = text.split_at(text.find("    water: (\n").unwrap());
    for (from, to) in [
        ("terrain: \"water\"", "terrain: \"lava\""),
        ("joins: [\"bridge\"]", "joins: [\"lava\"]"),
    ] {
        assert!(block.contains(from), "{from}");
        let bad = format!("{before}{}", block.replacen(from, to, 1));
        let looks = TerrainLooks::from_ron(&bad).unwrap();
        assert!(looks.check_names(&types).unwrap_err().0.contains("lava"));
    }
}

/// Only `water.terrain` gets water over the bed that is left out: a second liquid type would be a dark hole.
#[test]
fn a_liquid_without_moving_water_over_it_is_refused() {
    let types = sf_data::terrain::TerrainTypes::embedded();
    let text = EMBEDDED_TERRAIN_LOOK.replace("\r\n", "\n").replacen(
        "terrain: \"rock\",",
        "terrain: \"rock\", liquid: true,",
        1,
    );
    let e = TerrainLooks::from_ron(&text)
        .unwrap()
        .check_names(&types)
        .unwrap_err();
    assert!(e.0.contains("rock: a liquid"), "{e}");
    // Without moving water no bed is left out, and it may be.
    let dry = format!("{})", &text[..text.find("    water: (\n").unwrap()]);
    let looks = TerrainLooks::from_ron(&dry).unwrap();
    assert!(looks.look_for("rock").liquid && looks.check_names(&types).is_ok());
}

/// The tile repeats: the step over its edge is like any step inside it. It leans to no side, and its slope is 1 in the
/// root mean square, so that `slope` in the file is the slope of the waves.
#[test]
fn the_wave_tile_repeats_leans_nowhere_and_has_slope_one() {
    let tile = wave_tile();
    assert_eq!(tile.len(), TILE_SIDE * TILE_SIDE * 4);
    let at = |x: usize, y: usize, k: usize| {
        f32::from(tile[((y % TILE_SIDE) * TILE_SIDE + x % TILE_SIDE) * 4 + k])
    };
    let step = |x: usize| {
        (0..TILE_SIDE)
            .map(|y| (at(x + 1, y, 2) - at(x, y, 2)).abs())
            .sum::<f32>()
            / TILE_SIDE as f32
    };
    let most_inside = (0..TILE_SIDE - 1).map(step).fold(0.0, f32::max);
    let edge = step(TILE_SIDE - 1);
    println!("step over the edge {edge:.2}, the most inside {most_inside:.2}");
    assert!(edge <= most_inside * 1.1 && edge > 0.0);
    let texels = (TILE_SIDE * TILE_SIDE) as f32;
    let slope = |i: usize, k: usize| (f32::from(tile[i * 4 + k]) - 128.0) / 127.0 * SLOPE_SPAN;
    for k in 0..2 {
        let mean = (0..TILE_SIDE * TILE_SIDE).map(|i| slope(i, k)).sum::<f32>() / texels;
        assert!(mean.abs() < 0.03, "leans {mean}");
    }
    let square = (0..TILE_SIDE * TILE_SIDE)
        .map(|i| slope(i, 0).powi(2) + slope(i, 1).powi(2))
        .sum::<f32>()
        / texels;
    assert!((square.sqrt() - 1.0).abs() < 0.05, "{}", square.sqrt());
}

#[test]
fn the_same_time_is_the_same_water_and_a_later_one_is_not() {
    let look = shipped();
    let at = |t: f64| WaterFrame::new(&look, t);
    assert_eq!(at(12.5), at(12.5));
    assert_ne!(at(12.5), at(12.6));
}

/// The ripples are carried down the current: within a period the distance grows by the speed.
#[test]
fn the_ripples_go_down_the_current_at_the_speed_of_the_file() {
    let look = shipped();
    let (a, b) = (WaterFrame::new(&look, 1.0), WaterFrame::new(&look, 2.0));
    assert!((b.flow[0] - a.flow[0] - look.flow.speed).abs() < 1e-4);
    let (c, d) = (WaterFrame::new(&look, 3.0), WaterFrame::new(&look, 4.0));
    assert!((d.flow[1] - c.flow[1] - look.flow.speed).abs() < 1e-4);
}

/// The foam runs in: its place `(0.5 + k - phase) * spacing` falls as the phase grows.
#[test]
fn the_foam_lines_run_in_at_the_speed_of_the_file() {
    let look = shipped();
    let (a, b) = (WaterFrame::new(&look, 1.0), WaterFrame::new(&look, 2.0));
    let moved = (b.flow[3] - a.flow[3]) * look.fronts.spacing_m;
    assert!((moved - look.fronts.speed).abs() < 1e-4, "{moved}");
}

/// A stretch of ripples that is laid anew has no share of the picture at that moment, and before and after it the other
/// one is alone.
#[test]
fn a_stretch_is_laid_anew_only_while_it_is_not_seen() {
    let look = shipped();
    let period = f64::from(look.flow.period_s);
    for k in 1..6 {
        for (half, of_b) in [(0.0, 1.0), (0.5, 0.0)] {
            let at = (f64::from(k) + half) * period;
            let (before, after) = (
                WaterFrame::new(&look, at - 1e-4),
                WaterFrame::new(&look, at + 1e-4),
            );
            let first = if of_b == 1.0 { 0 } else { 2 };
            assert_ne!(
                before.jump[first..first + 2],
                after.jump[first..first + 2],
                "laid anew at {at}"
            );
            for f in [before, after] {
                assert!((f.flow[2] - of_b).abs() < 1e-3, "{at}: {f:?}");
            }
        }
    }
}

/// After a day of play a step of one frame is still the step it was at the start.
#[test]
fn a_long_game_keeps_the_water_smooth() {
    let look = shipped();
    let step = |t: f64| {
        let (a, b) = (WaterFrame::new(&look, t), WaterFrame::new(&look, t + 0.016));
        b.flow[0] - a.flow[0]
    };
    let late = 86_400.0 + 1.0;
    assert!((step(late) - step(1.0)).abs() < 1e-5);
    let f = WaterFrame::new(&look, late);
    // Each pair is wrapped at the tile it moves, and there the waves repeat.
    let gone = Vec2::from_angle(look.drift.direction_deg.to_radians()) * look.drift.speed;
    for (at, tile) in [(0, look.swell.tile_m), (2, look.ripple.tile_m)] {
        let g = WaterFrame::new(&look, 100.0);
        for (k, way) in [gone.x, gone.y].into_iter().enumerate() {
            assert!((0.0..tile).contains(&f.drift[at + k]));
            let off = (g.drift[at + k] - way * 100.0) / tile;
            assert!((off - off.round()).abs() < 1e-3, "{at} {k}: {off}");
        }
    }
    assert!((0.0..=1.0).contains(&f.flow[3]));
}

/// No texel of open water reaches the light at which a scene blooms, in any shipped light, seen from the sides the sun
/// mirrors towards.
#[test]
fn no_glint_is_bright_enough_to_bloom() {
    let look = shipped();
    let mut most = 0.0f32;
    for p in &sf_data::light_look::LightLook::embedded().presets {
        let light = Lighting::from_params(&p.light);
        let sun = (-light.direction).normalize();
        let facing = Vec3::new(-sun.x, sun.y, -sun.z);
        for eye in [facing, Vec3::Y, Vec3::new(0.0, 0.7, 0.7).normalize()] {
            for c in open_water(&look, &light, eye, 12.0, 4) {
                most = most.max(c.max_element());
            }
        }
    }
    println!("brightest water {most:.2}");
    assert!(most < 1.6, "{most}");
}

/// The sun is mirrored on its own side: water between the eye and the sun shines more than water with the sun behind the eye.
#[test]
fn the_sun_glitters_on_its_own_side() {
    let look = shipped();
    let lights = sf_data::light_look::LightLook::embedded();
    let p = lights
        .presets
        .iter()
        .find(|p| p.name == "low_dusk")
        .unwrap();
    let light = Lighting::from_params(&p.light);
    let sun = (-light.direction).normalize();
    let bright = |eye: Vec3| {
        let c = open_water(&look, &light, eye, 12.0, 4);
        c.iter().map(|c| c.element_sum()).sum::<f32>() / c.len() as f32
    };
    let (to, from) = (bright(Vec3::new(-sun.x, sun.y, -sun.z)), bright(sun));
    println!("towards the sun {to:.3}, away from it {from:.3}");
    assert!(to > from * 1.1);
}

/// The planks are painted, the kit stands and the floats have their foam on one type: another one in `joins` is refused.
#[test]
fn a_join_that_is_not_the_deck_is_refused() {
    let types = sf_data::terrain::TerrainTypes::embedded();
    let text = EMBEDDED_TERRAIN_LOOK.replace("\r\n", "\n");
    let (before, block) = text.split_at(text.find("    water: (\n").unwrap());
    for joins in [
        "joins: [\"road\"]",
        "joins: []",
        "joins: [\"bridge\", \"road\"]",
    ] {
        let bad = format!(
            "{before}{}",
            block.replacen("joins: [\"bridge\"]", joins, 1)
        );
        let looks = TerrainLooks::from_ron(&bad).unwrap();
        let e = looks.check_names(&types).expect_err(joins);
        assert!(e.0.contains("water.joins"), "{joins}: {e}");
    }
}

/// `ASIDE_PER_M` belongs to the camera: the flattest look at the ground there is in the game, in an upper corner of a window of 32:9,
/// sees a point of the bed less far aside than that. The bed is left out from where the torn edge hides it and so much on.
#[test]
fn the_bed_is_left_out_only_where_no_view_reaches_it() {
    use crate::camera::{Camera, DVec2};
    let settings = crate::zoom::CameraSettings::embedded();
    let cfg = settings.camera_config(DVec2::new(512.0, 512.0));
    let (up, side) = {
        let t = (cfg.fov_y / 2.0).tan();
        (t, t * 32.0 / 9.0)
    };
    let cam = Camera::new(cfg, 3840, 1080);
    let aside = (0..=100)
        .map(|z| {
            let (sin, cos) = cam.pitch_at(f64::from(z) / 100.0).sin_cos();
            (cos + up * sin).hypot(side) / (sin - up * cos)
        })
        .fold(0.0, f64::max);
    println!("a metre down is seen {aside:.2} m aside");
    assert!((4.0..=f64::from(ASIDE_PER_M)).contains(&aside), "{aside}");
    let look = shipped();
    let near = |cut: BedCut, from: f32, more: f32| {
        assert!((cut.from_m - from).abs() < 1e-5, "{cut:?}");
        assert!((cut.aside_m - more).abs() < 1e-5, "{cut:?}");
    };
    near(look.leaves_bed_out(), 0.125 + 0.2 + 0.15, 0.6 * 2.1);
    // Water at the height of its land lies on its bed: nothing is seen past its edge.
    near(look.level().leaves_bed_out(), 0.125 + 0.2 + 1.0, 0.0);
}

/// `LINE_RISE` belongs to the line of the shore: on no map of the game does it rise faster, over the stretch in which the bed can be seen.
#[test]
fn the_line_of_the_shore_rises_no_faster_than_the_cut_of_the_bed_takes_it_to() {
    let look = shipped();
    let types = sf_data::terrain::TerrainTypes::embedded();
    let id = |n: &str| types.id_of(n).unwrap();
    for name in ["m1", "m2", "m5", "m7"] {
        let map = crate::terrain::tests::shipped_map(name);
        let layer = map.terrain().unwrap();
        let line =
            crate::water_map::ShoreLine::new(layer, id(&look.terrain), &[id("bridge")], &look.line);
        let (mut most, mut seen) = (0.0_f32, 0);
        for z in 0..map.height() - 1 {
            for x in 0..map.width() - 1 {
                let at = |dx: f32, dz: f32| line.at(x as f32 + 0.5 + dx, z as f32 + 0.5 + dz);
                let here = at(0.0, 0.0);
                if (0.0..4.0).contains(&here) {
                    most = most.max((at(1.0, 0.0) - here).hypot(at(0.0, 1.0) - here));
                    seen += 1;
                }
            }
        }
        println!("{name}: the line rises {most:.2} a metre at the most, over {seen} square metres");
        assert!(
            seen > 1000 && most > 1.0 && most <= LINE_RISE,
            "{name}: {most}, {seen}"
        );
    }
}

/// What is drawn before the ground is opaque in the worst pixel: the line torn towards the water as far as it goes, and the edge as soft as the
/// largest pixel makes it (`water.wgsl`: opaque from `edge.soft_m` and half a pixel beyond the torn line).
#[test]
fn the_open_water_is_opaque_in_every_pixel() {
    let look = shipped();
    let torn = look.opaque_from_m() - look.line.tear_m;
    assert!(torn > look.edge.soft_m + 0.5 * SOFT_PX_M, "{torn}");
    let mut wider = look.clone();
    wider.edge.soft_m += 0.2;
    assert!((wider.opaque_from_m() - look.opaque_from_m() - 0.2).abs() < 1e-4);
}
