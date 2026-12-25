//! GPU tests for the broken ground of the grass family (WP11.18c1): the slow fields keep every stretch of grass
//! uneven, the border of a patch is torn, mud is brown and not slate, the picture shimmers hardly more than the even ground
//! before it, and the terrain types still tell each other apart in every shipped light.
//!
//! Same adapter rules as `terrain_types_screenshot.rs`.

use std::path::PathBuf;
use std::sync::LazyLock;

use glam::camera::rh;
use glam::{Mat4, Vec3};
use sf_data::grade_look::GradeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_data::terrain_weights::{TerrainWeights, WeightMask, generate};
use sf_render::camera::DVec2;
use sf_render::image::Rgba8;
use sf_render::scene::Lighting;
use sf_render::terrain_look::{SplatLook, TerrainLooks};
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet, srgb_to_linear};
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

static SPLAT: LazyLock<SplatSet> =
    LazyLock::new(|| SplatSet::load(&assets(), SPLAT_MANIFEST_PATH).expect("the splat tiles"));

fn headless(w: u32, h: u32) -> Renderer {
    if std::env::var("SF_TEST_GPU").as_deref() == Ok("hardware") {
        return Renderer::headless(w, h, &GpuOptions::test_hardware()).expect("hardware GPU");
    }
    Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

fn shipped() -> SplatLook {
    TerrainLooks::embedded().splat().unwrap().clone()
}

/// A renderer with the shipped tiles on `map`, with this look and (if given) these weights.
fn renderer(
    (w, h): (u32, u32),
    map: &Map,
    look: SplatLook,
    weights: Option<WeightMask>,
) -> Renderer {
    let mut r = headless(w, h);
    r.set_scene(&[]);
    r.set_terrain_splat_look(Some(look));
    r.set_terrain_splat_weights(weights);
    r.set_terrain_splat(Some(SPLAT.clone()));
    r.set_terrain(map);
    r
}

/// Straight from above, without an eye (no distance fade, no reflections), `half` metres each way round `(x, z)`.
fn from_above(r: &mut Renderer, (x, z): (f32, f32), half: (f32, f32)) -> Rgba8 {
    let eye = Vec3::new(x, 200.0, z);
    let view = rh::view::look_at_mat4(eye, Vec3::new(x, 0.0, z), Vec3::NEG_Z);
    let proj = rh::proj::directx::orthographic(-half.0, half.0, -half.1, half.1, 1.0, 400.0);
    r.set_view_proj(proj * view);
    r.render_to_image().expect("render")
}

/// The mean colour (sRGB, 0 to 255) of a block of pixels, averaged in linear light.
fn mean(img: &Rgba8, x0: u32, y0: u32, w: u32, h: u32) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            let p = img.pixel(x, y);
            for (s, c) in sum.iter_mut().zip(p) {
                *s += srgb_to_linear(c);
            }
        }
    }
    sum.map(|s| {
        let l = s / (w * h) as f32;
        if l <= 0.003_130_8 {
            12.92 * l * 255.0
        } else {
            (1.055 * l.powf(1.0 / 2.4) - 0.055) * 255.0
        }
    })
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// CIE76 between two sRGB colours of 0 to 255.
fn de(a: [f32; 3], b: [f32; 3]) -> f32 {
    let lab = |c: [f32; 3]| {
        let l = c.map(|v| {
            let v = v / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        let f = |t: f32| {
            if t > 216.0 / 24389.0 {
                t.cbrt()
            } else {
                (24389.0 / 27.0 * t + 16.0) / 116.0
            }
        };
        let x = f((0.4124 * l[0] + 0.3576 * l[1] + 0.1805 * l[2]) / 0.95047);
        let y = f(0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]);
        let z = f((0.0193 * l[0] + 0.1192 * l[1] + 0.9505 * l[2]) / 1.08883);
        [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
    };
    let (a, b) = (lab(a), lab(b));
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

/// No weights at all: green grass everywhere.
fn all_green(map: &Map) -> WeightMask {
    let (w, h) = (map.width(), map.height());
    WeightMask::from_raw(w, h, vec![0; (w * h * 4) as usize])
}

/// The smallest spread (standard deviation of the luma of blocks of 4 m) over the stretches of 64 m of `map` that are
/// at least 95 percent grass.
fn evenest_stretch(map: &Map, look: SplatLook, weights: Option<WeightMask>) -> f32 {
    let (w, h) = (map.width(), map.height());
    let mut r = renderer((w, h), map, look, weights);
    let (cx, cz) = (w as f32 / 2.0, h as f32 / 2.0);
    let img = from_above(&mut r, (cx, cz), (cx, cz));
    let terrain = map.terrain().unwrap();
    let grass = TerrainTypes::embedded().id_of("grass");
    let mut least = f32::MAX;
    for z0 in (0..=h / 4 - 16).step_by(4) {
        for x0 in (0..=w / 4 - 16).step_by(4) {
            let cells: Vec<(u32, u32)> = (0..256)
                .map(|i| (x0 + i % 16, z0 + i / 16))
                .filter(|(x, z)| terrain.get(*x, *z) == grass)
                .collect();
            if cells.len() < 243 {
                continue;
            }
            let v: Vec<f32> = cells
                .iter()
                .map(|(x, z)| luma(mean(&img, x * 4, z * 4, 4, 4)))
                .collect();
            let m = v.iter().sum::<f32>() / v.len() as f32;
            let sd = (v.iter().map(|a| (a - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
            least = least.min(sd);
        }
    }
    assert!(least < f32::MAX, "no stretch of grass");
    least
}

/// No stretch of 64 m of grass is an even green carpet: neither on the map m1, nor where nothing but green grass grows.
#[test]
fn no_stretch_of_grass_is_even() {
    let map = Map::load(&assets().join("maps/m1")).unwrap();
    let mut flat = shipped();
    flat.repeat.vary_amount = 0.0;
    let on_m1 = evenest_stretch(&map, shipped(), None);
    let green = evenest_stretch(&map, shipped(), Some(all_green(&map)));
    let without = evenest_stretch(&map, flat, Some(all_green(&map)));
    println!(
        "least spread of luma over 64 m: m1 {on_m1:.2}, green only {green:.2}, without fields {without:.2}"
    );
    assert!(on_m1 >= LEAST_SPREAD_M1, "m1: {on_m1:.2}");
    assert!(green >= LEAST_SPREAD_GREEN, "green: {green:.2}");
    assert!(without < LEAST_SPREAD_GREEN, "the test sees no fields");
}
const LEAST_SPREAD_M1: f32 = 2.0;
const LEAST_SPREAD_GREEN: f32 = 0.6;

fn flat_map(cw: u32, ch: u32, id: impl Fn(u32, u32) -> u8) -> Map {
    let (w, h) = (cw * 4, ch * 4);
    let ids = (0..cw * ch).map(|i| id(i % cw, i / cw)).collect();
    Map::from_parts(
        w,
        h,
        64.0,
        vec!["grass".into()],
        vec![0; ((w + 1) * (h + 1)) as usize],
        vec![0; (w * h) as usize],
    )
    .expect("map")
    .with_terrain(
        TerrainLayer::new(cw, ch, ids).expect("layer"),
        &TerrainTypes::embedded(),
    )
    .expect("terrain")
}

/// Weights that go from green to all `channel` (0 dry, 1 earth, 2 mud) along x, between 12 and 20 m.
fn slope_to(map: &Map, channel: usize) -> WeightMask {
    let (w, h) = (map.width(), map.height());
    let mut rgba = vec![0; (w * h * 4) as usize];
    for (i, t) in rgba.chunks_exact_mut(4).enumerate() {
        let x = i as u32 % w;
        t[channel] = (x.saturating_sub(12) * 255 / 8).min(255) as u8;
    }
    WeightMask::from_raw(w, h, rgba)
}

/// The border between grass and earth is torn by metres, not a line that only the tile cuts.
#[test]
fn the_border_of_a_patch_is_torn() {
    let map = flat_map(8, 24, |_, _| 0);
    // How far the border wanders: the standard deviation, over rows of 0.5 m, of how much of the row is earth.
    let wander = |amount: f32| {
        let mut look = shipped();
        look.repeat.vary_amount = 0.0;
        look.fray.amount = amount;
        let mut r = renderer((128, 384), &map, look, Some(slope_to(&map, 1)));
        let img = from_above(&mut r, (16.0, 48.0), (16.0, 48.0));
        // Earth is redder than green grass, whatever the light.
        let earth = |x, y| {
            let p = mean(&img, x, y, 2, 2);
            p[0] > p[1]
        };
        let rows: Vec<f32> = (0..192)
            .map(|z| (0..64).filter(|x| earth(x * 2, z * 2)).count() as f32 * 0.5)
            .collect();
        let m = rows.iter().sum::<f32>() / rows.len() as f32;
        (rows.iter().map(|a| (a - m).powi(2)).sum::<f32>() / rows.len() as f32).sqrt()
    };
    let (smooth, torn) = (wander(0.0), wander(shipped().fray.amount));
    println!("the border wanders {torn:.2} m, without the tearing {smooth:.2} m");
    assert!(torn >= 0.6, "torn by {torn:.2} m only");
    assert!(torn >= 2.0 * smooth, "{torn:.2} against {smooth:.2} m");
}

/// The cool end of the fields is for green grass only: earth and dry grass that much darker come under the body limit of
/// 12. With and without it bare earth and dry grass are the same picture bit for bit, and green grass is not.
#[test]
fn only_green_grass_takes_the_cool_end() {
    let map = flat_map(32, 32, |_, _| 0);
    let all = |channel: Option<usize>| {
        let mut rgba = vec![0; 128 * 128 * 4];
        if let Some(c) = channel {
            rgba.chunks_exact_mut(4).for_each(|t| t[c] = 255);
        }
        WeightMask::from_raw(128, 128, rgba)
    };
    let mut warm_only = shipped();
    warm_only.repeat.vary_cool = [1.0; 3];
    for (name, channel, same) in [
        ("green", None, false),
        ("dry", Some(0), true),
        ("earth", Some(1), true),
    ] {
        // One renderer at a time.
        let [with, without] = [shipped(), warm_only.clone()].map(|look| {
            let mut r = renderer((256, 256), &map, look, Some(all(channel)));
            from_above(&mut r, (64.0, 64.0), (64.0, 64.0))
        });
        assert_eq!(with == without, same, "{name}");
    }
}

fn game_camera(map: &Map, focus: (f64, f64), zoom: f64) -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, W * WINDOW, H * WINDOW);
    c.set_zoom(zoom);
    c.set_focus(DVec2::new(focus.0, focus.1));
    c
}

const W: u32 = 320;
const H: u32 = 180;
/// The game window the pictures are the middle of: 1600 x 900.
const WINDOW: u32 = 5;

/// The middle of the game window (its pixels, one to one), moved by `shift_px` pixels along x.
fn shot(r: &mut Renderer, c: &Camera, shift_px: f32) -> Rgba8 {
    let k = WINDOW as f32;
    let shift = Vec3::new(shift_px * 2.0 / W as f32, 0.0, 0.0);
    r.set_view_proj(
        Mat4::from_translation(shift) * Mat4::from_scale(Vec3::new(k, k, 1.0)) * c.view_proj(),
    );
    r.render_to_image().expect("render")
}

/// Wet mud under a blue sky is dark warm earth, not slate: in every shipped light it is redder than it is blue, and
/// darker than the cracked earth beside it.
#[test]
fn mud_is_brown_and_not_slate() {
    let map = flat_map(32, 32, |_, _| 0);
    let all = |channel: usize| {
        let mut rgba = vec![0; 128 * 128 * 4];
        rgba.chunks_exact_mut(4).for_each(|t| t[channel] = 255);
        WeightMask::from_raw(128, 128, rgba)
    };
    let mut look = shipped();
    look.repeat.vary_amount = 0.0;
    let mut slate = look.clone();
    slate.mud_sheen = [1.0; 3];
    let cam = game_camera(&map, (64.0, 64.0), 0.3);
    let (lights, grades) = (LightLook::embedded(), GradeLook::embedded());
    // One renderer at a time: a second one in the same process waits for the first to be dropped.
    let pictures = [(&look, 2), (&look, 1), (&slate, 2)].map(|(l, channel)| {
        let mut r = renderer((W, H), &map, l.clone(), Some(all(channel)));
        lights
            .presets
            .iter()
            .map(|p| {
                r.set_lighting(Lighting::from_params(&p.light));
                r.set_grade(*grades.preset(&p.grade).unwrap());
                mean(&shot(&mut r, &cam, 0.0), 0, 0, W, H)
            })
            .collect::<Vec<_>>()
    });
    for (i, p) in lights.presets.iter().enumerate() {
        let [mud, earth, slate] = [0, 1, 2].map(|k| pictures[k][i]);
        println!(
            "{}: mud {mud:.0?}, with all of its reflections {slate:.0?}, earth {earth:.0?}",
            p.name
        );
        assert!(mud[0] >= 1.25 * mud[2], "{}: mud {mud:.0?}", p.name);
        assert!(luma(mud) < 0.75 * luma(earth), "{}: {mud:.0?}", p.name);
        assert!(mud[0] / mud[2] > slate[0] / slate[2], "{}", p.name);
    }
}

/// The rules of the weights before WP11.18c1: round even patches.
const EVEN_GROUND: &str = r#"(
  seed: 20261220,
  slope: (from_permille: 450, to_permille: 700, max: 255),
  bands: [
      (near: ["road"],  layer: EarthCracked, reach_dm: 30, max: 200),
      (near: ["road"],  layer: GrassDry,     reach_dm: 80, max: 150),
      (near: ["water"], layer: Mud,          reach_dm: 60, max: 230),
      (near: ["ore"],   layer: EarthCracked, reach_dm: 50, max: 255),
  ],
  patches: [
      (layer: GrassDry,     period_m: 28, from_permille: 620, to_permille: 740, max: 210, salt: 1),
      (layer: EarthCracked, period_m: 17, from_permille: 720, to_permille: 800, max: 170, salt: 2),
      (layer: Mud,          period_m: 23, from_permille: 780, to_permille: 860, max: 120, salt: 3),
  ],
)"#;

/// The mean over the picture of the standard deviation of a pixel's luma over four shifts of a quarter pixel.
fn shimmer(r: &mut Renderer, c: &Camera) -> f32 {
    let images: Vec<Rgba8> = (0..4).map(|k| shot(r, c, k as f32 / 4.0)).collect();
    let mut sum = 0.0;
    for y in 0..H {
        for x in 0..W {
            let v = [0, 1, 2, 3].map(|i: usize| {
                let p = images[i].pixel(x, y);
                luma([p[0], p[1], p[2]].map(f32::from))
            });
            let m = v.iter().sum::<f32>() / 4.0;
            sum += (v.iter().map(|a| (a - m).powi(2)).sum::<f32>() / 4.0).sqrt();
        }
    }
    sum / (W * H) as f32
}

/// How much the broken ground of m1 shimmers when the camera moves by a part of a pixel, against the even ground before
/// it (the old weights and the old numbers of the look). Most of the rise is the ground that lies there: cracked earth
/// alone shimmers a third more than green grass, whatever the shader does. So the look is held by itself, on the same
/// weights, to 1.15 times, and the whole to 1.25.
#[test]
fn broken_ground_shimmers_hardly_more_than_even_ground() {
    let map = Map::load(&assets().join("maps/m1")).unwrap();
    let types = TerrainTypes::embedded();
    let even = generate(&map, &types, &TerrainWeights::parse(EVEN_GROUND).unwrap());
    let mut before = shipped();
    before.height_sharpness = 0.15;
    before.min_roughness = 0.25;
    before.repeat.vary_cell_m = 24.0;
    before.repeat.vary_fine_share = 0.0;
    before.repeat.vary_cool = [0.92; 3];
    before.repeat.vary_warm = [1.08; 3];
    before.fray.amount = 0.0;
    before.mud_sheen = [1.0; 3];
    // The two places of the pictures of the package and one between them, at two zooms; one renderer at a time.
    let measure = |look: SplatLook, weights: Option<WeightMask>| {
        let mut r = renderer((W, H), &map, look, weights);
        [0.3, 0.6].map(|zoom| {
            [(62.0, 274.0), (40.0, 285.0), (161.0, 130.0)]
                .map(|focus| shimmer(&mut r, &game_camera(&map, focus, zoom)))
                .iter()
                .sum::<f32>()
                / 3.0
        })
    };
    let (new, old_look, old) = (
        measure(shipped(), None),
        measure(before.clone(), None),
        measure(before, Some(even)),
    );
    println!(
        "shimmer at zoom 0.3 and 0.6: {new:.3?}, the old look on the new weights {old_look:.3?}, the even ground {old:.3?}"
    );
    for i in 0..2 {
        assert!(new[i] <= 1.15 * old_look[i], "the look: {new:.3?}");
        assert!(new[i] <= 1.25 * old[i], "all of it: {new:.3?}");
    }
}

/// What the player may read from the ground, WP11.18c plan section 5: the means of windows of 16 m of road, open ground, rock,
/// water and ore in every shipped light, over a map where every type has room for the patches and the fields.
/// The nearest two windows of two types are at least 15 dE apart, and a window of one type is at most 6 dE from the mean
/// of the type. Not so open ground: its patches of earth and mud are the point of the package and move a window by up
/// to 17 dE, so it is held to 18.
/// Its water is the flat look (`--water off`); the moving water is held apart from the grounds by `moving_water_is_no_ground`.
#[test]
fn the_terrain_types_tell_each_other_apart() {
    let types = TerrainTypes::embedded();
    // Four strips of 48 m beside 192 m of open ground, 192 m long.
    let names = ["road", "rock", "water", "ore"];
    let ids = names.map(|n| types.id_of(n).unwrap());
    let map = flat_map(96, 48, |x, _| {
        if x < 48 {
            0
        } else {
            ids[(x as usize - 48) / 12]
        }
    });
    let mut r = renderer((384, 192), &map, shipped(), None);
    r.set_terrain_ore_ground(Some(TerrainLooks::embedded().resource().unwrap().ground));
    r.set_terrain(&map);
    let (lights, grades) = (LightLook::embedded(), GradeLook::embedded());
    let mut all_wrong = Vec::new();
    for p in &lights.presets {
        r.set_lighting(Lighting::from_params(&p.light));
        r.set_grade(*grades.preset(&p.grade).unwrap());
        let img = from_above(&mut r, (192.0, 96.0), (192.0, 96.0));
        // The windows of a strip, 16 m clear of its ends.
        let windows = |x0: u32, n: u32| -> Vec<[f32; 3]> {
            (0..n * 12)
                .map(|i| mean(&img, x0 + i % n * 16, i / n * 16, 16, 16))
                .collect()
        };
        let open = windows(0, 11);
        let strips: Vec<Vec<[f32; 3]>> = (0..4).map(|s| windows(192 + s * 48 + 16, 1)).collect();
        let middle = |w: &[[f32; 3]]| -> [f32; 3] {
            std::array::from_fn(|k| w.iter().map(|c| c[k]).sum::<f32>() / w.len() as f32)
        };
        let least = |a: &[[f32; 3]], b: &[[f32; 3]]| {
            a.iter()
                .flat_map(|x| b.iter().map(move |y| de(*x, *y)))
                .fold(f32::MAX, f32::min)
        };
        let far = |w: &[[f32; 3]]| w.iter().map(|c| de(*c, middle(w))).fold(0.0, f32::max);
        let mut all = vec![("open", &open)];
        all.extend(names.into_iter().zip(&strips));
        let mut line = String::new();
        let mut wrong = Vec::new();
        for (i, (a, wa)) in all.iter().enumerate() {
            let moves = far(wa);
            line += &format!(" | {a} moves {moves:.1}:");
            if moves > if *a == "open" { 18.0 } else { 6.0 } {
                wrong.push(format!("{a} moves {moves:.1}"));
            }
            for (b, wb) in &all[i + 1..] {
                let apart = least(wa, wb);
                line += &format!(" {b} {apart:.1}");
                if apart < 15.0 {
                    wrong.push(format!("{a} and {b} are {apart:.1} apart"));
                }
            }
        }
        println!("{}{line}", p.name);
        all_wrong.extend(wrong.iter().map(|w| format!("{}: {w}", p.name)));
    }
    assert!(all_wrong.is_empty(), "{all_wrong:?}");
}

/// A worn path is no road: ground that use has worn as far as it can, to earth or to mud, stays at least 10 dE from road, rock and ore, window
/// of 16 m by window, in every shipped light.
#[test]
fn worn_ground_is_no_road() {
    let wear = sf_data::decal_look::DecalLook::embedded().wear;
    let (lights, grades) = (LightLook::embedded(), GradeLook::embedded());
    let mut wrong = Vec::new();
    let cases = ["road", "rock", "ore"]
        .into_iter()
        .flat_map(|of| [(of, "earth", wear.cap), (of, "mud", wear.mud.cap)]);
    for (of, name, worn) in cases {
        let id = TerrainTypes::embedded().id_of(of).unwrap();
        let map = flat_map(48, 48, |x, _| if x < 32 { 0 } else { id });
        let mut r = renderer((192, 192), &map, shipped(), None);
        r.fill_terrain_wear((worn * 255.0).round() as u8);
        for p in &lights.presets {
            r.set_lighting(Lighting::from_params(&p.light));
            r.set_grade(*grades.preset(&p.grade).unwrap());
            let img = from_above(&mut r, (96.0, 96.0), (96.0, 96.0));
            let windows = |x0: u32, n: u32| -> Vec<[f32; 3]> {
                (0..n * 12)
                    .map(|i| mean(&img, x0 + i % n * 16, i / n * 16, 16, 16))
                    .collect()
            };
            let (worn, other) = (windows(0, 7), windows(144, 2));
            let least = worn
                .iter()
                .flat_map(|a| other.iter().map(move |b| de(*a, *b)))
                .fold(f32::MAX, f32::min);
            println!("{}: {name} {least:.1} from {of}", p.name);
            if least < 10.0 {
                wrong.push(format!("{}: {name} {least:.1} from {of}", p.name));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
