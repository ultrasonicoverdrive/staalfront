//! The ore ground (WP11.11j4a) in the picture: orange stones of the tile `ore_*.png` on the cracked earth, drawn by
//! `terrain.wgsl` `eval_ground` when the splat tiles are loaded. Whole stones go as a field empties, the edge is ragged,
//! the 4 m tile does not show as a grid, it shimmers no more than the painted ore it replaced, and every other ground
//! is the same bit for bit. Without the splat tiles ore is the painted `Flecks` look as before.
//!
//! Same adapter rules as `terrain_types_screenshot.rs`.

use std::path::PathBuf;
use std::sync::LazyLock;

use glam::camera::rh;
use glam::{Mat4, Vec3};
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_render::camera::DVec2;
use sf_render::image::Rgba8;
use sf_render::terrain_look::{GroundLay, TerrainLooks};
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};

const W: u32 = 320;
const H: u32 = 180;
/// The game window the pictures are the middle of: 1600 x 900.
const WINDOW: u32 = 5;
const GRASS: u8 = 0;
const WATER: u8 = 2;
const ROCK: u8 = 3;
const ORE: u8 = 4;
const CELLS: u32 = 24;

static SPLAT: LazyLock<SplatSet> = LazyLock::new(|| {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    SplatSet::load(&assets, SPLAT_MANIFEST_PATH).expect("the splat tiles")
});

/// How the ore is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ore {
    /// The painted look (no splat tiles at all): what the game showed before.
    Painted,
    /// The shipped ground.
    Shipped,
    /// The shipped tiles without the ore ground: every other ground as the game draws it.
    TilesOnly,
}

fn ground() -> GroundLay {
    TerrainLooks::embedded().resource().unwrap().ground
}

/// A flat map of `CELLS` x `CELLS` cells with the terrain type `id(x, y)`.
fn map_of(id: impl Fn(u32, u32) -> u8) -> Map {
    let side = CELLS * 4;
    let ids = (0..CELLS * CELLS)
        .map(|i| id(i % CELLS, i / CELLS))
        .collect();
    Map::from_parts(
        side,
        side,
        64.0,
        vec!["grass".into()],
        vec![0; ((side + 1) * (side + 1)) as usize],
        vec![0; (side * side) as usize],
    )
    .expect("map")
    .with_terrain(
        TerrainLayer::new(CELLS, CELLS, ids).expect("layer"),
        &TerrainTypes::embedded(),
    )
    .expect("terrain")
}

/// A field of ore without ore state: every cell is the full level.
fn field() -> Map {
    map_of(|_, _| ORE)
}

fn renderer(map: &Map, ore: Ore) -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(W, H, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_terrain_splat(match ore {
        Ore::Painted => None,
        Ore::Shipped => Some(SPLAT.clone()),
        Ore::TilesOnly => Some(SplatSet {
            ore: None,
            ..SPLAT.clone()
        }),
    });
    r.set_terrain(map);
    r
}

fn camera(map: &Map, zoom: f64) -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, W * WINDOW, H * WINDOW);
    c.set_zoom(zoom);
    c.set_focus(DVec2::new(
        f64::from(map.width()) / 2.0,
        f64::from(map.height()) / 2.0,
    ));
    c
}

/// The middle of the game window (its pixels, one to one), with the camera moved by `shift_px` pixels along x.
fn shot(r: &mut Renderer, c: &Camera, shift_px: f32) -> Rgba8 {
    let k = WINDOW as f32;
    let shift = Vec3::new(shift_px * 2.0 / W as f32, 0.0, 0.0);
    r.set_view_proj(
        Mat4::from_translation(shift) * Mat4::from_scale(Vec3::new(k, k, 1.0)) * c.view_proj(),
    );
    r.render_to_image().expect("render")
}

fn luma(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

/// The mean of the standard deviation of a pixel's luma over four camera shifts of a quarter pixel, and the mean
/// luma.
fn spread(ore: Ore, zoom: f64) -> (f32, f32) {
    let map = field();
    let mut r = renderer(&map, ore);
    let c = camera(&map, zoom);
    let images: Vec<Rgba8> = (0..4).map(|k| shot(&mut r, &c, k as f32 / 4.0)).collect();
    let (mut sum, mut light, mut n) = (0.0_f32, 0.0_f32, 0);
    for y in H / 2 - 60..H / 2 + 60 {
        for x in W / 2 - 100..W / 2 + 100 {
            let v: Vec<f32> = images.iter().map(|i| luma(i.pixel(x, y))).collect();
            let mean = v.iter().sum::<f32>() / 4.0;
            sum += (v.iter().map(|a| (a - mean).powi(2)).sum::<f32>() / 4.0).sqrt();
            light += mean;
            n += 1;
        }
    }
    (sum / n as f32, light / n as f32)
}

/// When the camera moves by a part of a pixel the picture may not flicker more than the painted ore did, at the
/// normal zoom (0.3) and farther out.
#[test]
fn the_ore_shimmers_no_more_than_the_painted_ore() {
    let mut worse = Vec::new();
    for zoom in [0.3, 0.45, 0.6, 0.8] {
        let (old, new) = (spread(Ore::Painted, zoom), spread(Ore::Shipped, zoom));
        println!(
            "zoom {zoom}: spread over quarter-pixel shifts and mean luma: painted {old:?}, shipped {new:?}"
        );
        if new.0 > old.0 {
            worse.push((zoom, old.0, new.0));
        }
    }
    assert!(worse.is_empty(), "(zoom, painted, shipped): {worse:?}");
}

/// The ground from straight above, `m_across` metres across the picture, round `(x, z)`: a metre is the same number of
/// pixels everywhere.
fn from_above(r: &mut Renderer, x: f32, z: f32, m_across: f32) -> Rgba8 {
    let half = m_across / 2.0;
    let up = half * H as f32 / W as f32;
    let eye = Vec3::new(x, 50.0, z);
    let view = rh::view::look_at_mat4(eye, Vec3::new(x, 0.0, z), Vec3::NEG_Z);
    let proj = rh::proj::directx::orthographic(-half, half, -up, up, 1.0, 100.0);
    r.set_view_proj(proj * view);
    r.render_to_image().expect("render")
}

/// Pixels per metre in the pictures from above.
const PX_PER_M: u32 = 10;

/// How alike the picture is to itself one tile (4 m) further along x: the correlation of the luma, 1 = the same.
fn alike_after_a_tile(img: &Rgba8) -> f32 {
    let shift = 4 * PX_PER_M;
    let pairs: Vec<(f32, f32)> = (0..H)
        .flat_map(|y| (0..W - shift).map(move |x| (x, y)))
        .map(|(x, y)| (luma(img.pixel(x, y)), luma(img.pixel(x + shift, y))))
        .collect();
    let n = pairs.len() as f32;
    let (ma, mb) = pairs
        .iter()
        .fold((0.0, 0.0), |(a, b), p| (a + p.0 / n, b + p.1 / n));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (a, b) in pairs {
        ab += (a - ma) * (b - mb);
        aa += (a - ma).powi(2);
        bb += (b - mb).powi(2);
    }
    ab / (aa * bb).sqrt()
}

/// The 4 m tile must not show as a grid: with the repeat break a field is not like itself one tile further, without
/// it (`patch_cell_m: 0`) it is the same picture again.
#[test]
fn the_ore_tile_does_not_repeat_in_the_field() {
    let map = field();
    let alike = |patch_cell_m: f32| {
        let mut r = renderer(&map, Ore::Shipped);
        r.set_terrain_ore_ground(Some(GroundLay {
            patch_cell_m,
            ..ground()
        }));
        r.set_terrain(&map);
        alike_after_a_tile(&from_above(&mut r, 48.0, 48.0, (W / PX_PER_M) as f32))
    };
    let (plain, broken) = (alike(0.0), alike(ground().patch_cell_m));
    println!("one tile further: without the repeat break {plain:.3}, with it {broken:.3}");
    assert!(plain > 0.8, "the tile repeats without the break: {plain}");
    assert!(broken < 0.35, "the tile shows as a grid: {broken}");
}

/// Ore is orange: its red is 1.5 times its green and more. The crumbs of trodden soil beside it stop at 1.3.
fn is_ore(p: [u8; 4]) -> bool {
    i32::from(p[0]) > i32::from(p[2]) + 60 && i32::from(p[0]) * 10 > i32::from(p[1]) * 14
}

/// The edge of a field is ragged, not the edge of its cells: along a straight border the last stone lies now nearer
/// and now farther (a standard deviation over 0.38 m; the outline of the stones alone gives 0.33), and never far outside the cells.
#[test]
fn the_edge_of_a_field_is_ragged() {
    let map = map_of(|x, _| if x < CELLS / 2 { ORE } else { GRASS });
    let mut r = renderer(&map, Ore::Shipped);
    // Without the slow fields of the grass family (WP11.18c1): their warm end makes earth look like ore to `is_ore`.
    let mut look = TerrainLooks::embedded().splat().unwrap().clone();
    look.repeat.vary_amount = 0.0;
    r.set_terrain_splat_look(Some(look));
    r.set_terrain(&map);
    // The border is at x = 48 m, the middle of the picture.
    let img = from_above(&mut r, 48.0, 48.0, (W / PX_PER_M) as f32);
    let ends: Vec<f32> = (0..H)
        .filter_map(|y| (0..W).rev().find(|&x| is_ore(img.pixel(x, y))))
        .map(|x| (x as f32 - W as f32 / 2.0) / PX_PER_M as f32)
        .collect();
    assert!(
        ends.len() as u32 > H * 9 / 10,
        "{} rows with ore",
        ends.len()
    );
    let n = ends.len() as f32;
    let mean = ends.iter().sum::<f32>() / n;
    let spread = (ends.iter().map(|e| (e - mean).powi(2)).sum::<f32>() / n).sqrt();
    let far = ends.iter().copied().fold(f32::MIN, f32::max);
    println!(
        "last stone against the border: mean {mean:.2} m, spread {spread:.2} m, farthest {far:.2} m"
    );
    assert!(spread > 0.38, "the edge is a line: {spread}");
    assert!(mean.abs() < 2.5 && far < 2.5, "mean {mean}, farthest {far}");
}

/// Every other ground is the same bit for bit with and without the ore ground, on a map without ore and on one with
/// ore away from the picture; a field of ore without the ore tile is the painted ore, bit for bit.
#[test]
fn only_ore_is_drawn_differently() {
    let kinds = [GRASS, WATER, ROCK, GRASS];
    let maps = [
        map_of(|x, y| kinds[((x / 3 + y / 3) % 4) as usize]),
        map_of(|x, y| {
            if y < 3 {
                ORE
            } else {
                kinds[((x / 3 + y / 3) % 4) as usize]
            }
        }),
    ];
    for (i, map) in maps.iter().enumerate() {
        let shot = |ore| from_above(&mut renderer(map, ore), 48.0, 60.0, 48.0);
        let (with, without) = (shot(Ore::Shipped), shot(Ore::TilesOnly));
        assert!(with == without, "map {i}: other ground changed");
    }
    let map = field();
    let shot = |ore| from_above(&mut renderer(&map, ore), 48.0, 48.0, 48.0);
    let (painted, tiles, shipped) = (shot(Ore::Painted), shot(Ore::TilesOnly), shot(Ore::Shipped));
    assert!(
        painted == tiles,
        "without the ore tile the ore is the painted one"
    );
    assert!(painted != shipped, "the ore tile is drawn");
}

/// What a screen full of ore costs the GPU, painted and shipped, beside a screen full of grass (a measurement, not a test that can fail):
/// 1920 x 1080 at zoom 0.1, 0.3 and 0.6, 1 and 4 samples, median of 120 frames, three rounds. Needs a real GPU with
/// timestamp queries: `cargo test --release -p sf_render --test gpu what_the_ore_ground_costs -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_the_ore_ground_costs() {
    let Ok(mut r) = Renderer::headless(1920, 1080, &GpuOptions::test_hardware()) else {
        println!("no hardware adapter: nothing measured");
        return;
    };
    if !r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: nothing measured");
        return;
    }
    // Wide enough to fill the screen at every zoom measured.
    let side = 64;
    let types = TerrainTypes::embedded();
    let filled = |id: u8| {
        Map::from_parts(
            side * 4,
            side * 4,
            64.0,
            vec!["grass".into()],
            vec![0; ((side * 4 + 1) * (side * 4 + 1)) as usize],
            vec![0; (side * side * 16) as usize],
        )
        .unwrap()
        .with_terrain(
            TerrainLayer::new(side, side, vec![id; (side * side) as usize]).unwrap(),
            &types,
        )
        .unwrap()
    };
    let (ore, grass) = (filled(ORE), filled(GRASS));
    r.set_scene(&[]);
    let mut tag = 0;
    println!("msaa zoom | scene ms: painted shipped   grass");
    for round in 0..3 {
        for msaa in [1, 4] {
            r.set_msaa(msaa);
            for zoom in [0.1, 0.3, 0.6] {
                let size = f64::from(side * 4);
                let cfg = CameraConfig {
                    map_size: DVec2::new(size, size),
                    ..CameraConfig::default()
                };
                let mut c = Camera::new(cfg, 1920, 1080);
                c.set_zoom(zoom);
                c.set_focus(DVec2::new(size / 2.0, size / 2.0));
                r.set_view_proj(c.view_proj());
                let tiles = || Some(SPLAT.clone());
                let ms = [(None, &ore), (tiles(), &ore), (tiles(), &grass)].map(|(set, map)| {
                    r.set_terrain_splat(set);
                    r.set_terrain(map);
                    let first = tag + 20;
                    let mut scene = Vec::new();
                    while scene.len() < 120 && tag < first + 1200 {
                        r.set_gpu_frame_tag(tag);
                        tag += 1;
                        r.render().unwrap();
                        let wait = sf_render::wgpu::PollType::wait_indefinitely();
                        r.gpu().device.poll(wait).unwrap();
                        let times = r.take_gpu_pass_times().into_iter();
                        scene.extend(times.filter(|t| t.0 >= first).map(|(_, t)| t.scene_ms));
                    }
                    scene.sort_by(f64::total_cmp);
                    scene.get(scene.len() / 2).copied().unwrap_or(f64::NAN)
                });
                println!(
                    "{msaa:>4} {zoom:>4} | {:>17.3} {:>7.3} {:>7.3}  (round {round})",
                    ms[0], ms[1], ms[2]
                );
            }
        }
    }
}
