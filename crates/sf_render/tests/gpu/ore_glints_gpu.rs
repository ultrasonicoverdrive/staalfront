//! The ore ground (WP11.11j4a) in the picture: its rock must not shimmer when the camera moves by a part of a
//! pixel, the 4 m tile must not show as a grid, and the shader's repeat break must touch no other ground.
//!
//! Shimmer: a stone is 5 to 25 texels of a 128 texel tile of 4 m, so from far away it is under a pixel; the mip
//! chain of the material array (full chain, trilinear, anisotropy 8) averages it, and that is what this measures:
//! the same ore field is drawn with the camera moved by quarters of a pixel and the spread of every pixel over
//! the four pictures is taken. It falls with the distance and is small from zoom 0.6 on.
//!
//! Same adapter rules as `terrain_types_screenshot.rs`.

use glam::camera::rh;
use glam::{Mat4, Vec3};
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_render::camera::DVec2;
use sf_render::image::Rgba8;
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};

const W: u32 = 320;
const H: u32 = 180;
const ORE: u8 = 4;
const CELLS: u32 = 24;

/// A flat field of ore, 24 x 24 cells (96 m), without ore state: every cell is the plain look (the
/// full level, rock at the look's whole share).
fn field() -> Map {
    let (w, h) = (CELLS * 4, CELLS * 4);
    let m = Map::from_parts(
        w,
        h,
        64.0,
        vec!["grass".into()],
        vec![0; ((w + 1) * (h + 1)) as usize],
        vec![0; (w * h) as usize],
    )
    .expect("map");
    m.with_terrain(
        TerrainLayer::new(CELLS, CELLS, vec![ORE; (CELLS * CELLS) as usize]).expect("layer"),
        &TerrainTypes::embedded(),
    )
    .expect("terrain")
}

fn renderer(map: &Map) -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(W, H, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_terrain(map);
    r
}

fn camera(map: &Map, zoom: f64) -> Camera {
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let mut c = Camera::new(cfg, W, H);
    c.set_zoom(zoom);
    c.set_focus(DVec2::new(
        f64::from(map.width()) / 2.0,
        f64::from(map.height()) / 2.0,
    ));
    c
}

/// The picture with the camera moved by `shift_px` pixels along x (a shift of the clip space).
fn shot(r: &mut Renderer, c: &Camera, shift_px: f32) -> Rgba8 {
    let shift = Vec3::new(shift_px * 2.0 / W as f32, 0.0, 0.0);
    r.set_view_proj(Mat4::from_translation(shift) * c.view_proj());
    r.render_to_image().expect("render")
}

fn luma(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

/// The mean over the middle of the picture (all ore) of the standard deviation of a pixel's luma
/// over four shifts of a quarter pixel, and the mean luma of that part.
fn spread(zoom: f64) -> (f32, f32) {
    let map = field();
    let mut r = renderer(&map);
    let c = camera(&map, zoom);
    let images: Vec<Rgba8> = (0..4).map(|k| shot(&mut r, &c, k as f32 / 4.0)).collect();
    let (mut sum, mut light, mut n) = (0.0_f32, 0.0_f32, 0);
    for y in H / 2 - 20..H / 2 + 20 {
        for x in W / 2 - 60..W / 2 + 60 {
            let v: Vec<f32> = images.iter().map(|i| luma(i.pixel(x, y))).collect();
            let mean = v.iter().sum::<f32>() / 4.0;
            sum += (v.iter().map(|a| (a - mean).powi(2)).sum::<f32>() / 4.0).sqrt();
            light += mean;
            n += 1;
        }
    }
    (sum / n as f32, light / n as f32)
}

/// At the start zoom (0.3) a texel is about a pixel, so the stones are there to see and a little
/// spread is the picture's own grain moving with the sub-pixel shift; farther out the mips average
/// them and the spread is small.
#[test]
fn the_rock_does_not_shimmer_when_zoomed_out() {
    let near = spread(0.3);
    let far = spread(0.6);
    let farthest = spread(1.0);
    println!(
        "spread over four quarter-pixel shifts (luma levels of 255) and mean luma: \
         zoom 0.3 {near:?}, zoom 0.6 {far:?}, zoom 1.0 {farthest:?}"
    );
    // Measured with the shipped look on the software adapter: 1.81, 1.34, 0.27 (the fine speckle of this WP's first
    // round: 2.30, 1.15, 0.41).
    assert!(near.0 < 2.1, "zoom 0.3 flickers: {near:?}");
    assert!(far.0 < 1.5, "zoom 0.6 flickers: {far:?}");
    assert!(farthest.0 < 0.6, "zoom 1.0 flickers: {farthest:?}");
    assert!(
        far.0 < near.0 && farthest.0 < 0.5 * far.0,
        "the flicker must fall with the distance: {near:?} {far:?} {farthest:?}"
    );
}

/// 64 pixels to a cell of 4 m, straight down: a picture of the ground with a pixel to every other texel.
fn plan_view(at: Vec3) -> Mat4 {
    let (w, h) = (W as f32 / 32.0, H as f32 / 32.0);
    rh::proj::directx::orthographic(-w, w, -h, h, 1.0, 200.0)
        * rh::view::look_at_mat4(at + Vec3::Y * 100.0, at, Vec3::NEG_Z)
}

/// The plan picture of `map` with the repeat break on or off.
fn plan(map: &Map, repeat: bool) -> Rgba8 {
    let mut r = renderer(map);
    r.set_terrain_ground_repeat(repeat);
    r.set_terrain(map);
    let mid = map.width() as f32 / 2.0;
    r.set_view_proj(plan_view(Vec3::new(mid, 0.0, mid)));
    r.render_to_image().expect("render")
}

/// The mean difference in luma between the picture and itself `dx`, `dy` pixels over.
fn unlike(img: &Rgba8, dx: u32, dy: u32) -> f32 {
    let (mut sum, mut n) = (0.0, 0.0);
    for y in 0..H - dy {
        for x in 0..W - dx {
            sum += (luma(img.pixel(x, y)) - luma(img.pixel(x + dx, y + dy))).abs();
            n += 1.0;
        }
    }
    sum / n
}

/// Two cells of ore beside each other do not look the same. Without the break the picture repeats every 64
/// pixels (it differs from itself one cell over by almost nothing); with it, one cell over is over 0.6 as
/// unlike as any other place (17 by 29 pixels over, no multiple of the tile).
#[test]
fn the_ore_tile_does_not_repeat() {
    let map = field();
    let ratio = |repeat| {
        let img = plan(&map, repeat);
        let any = unlike(&img, 17, 29);
        assert!(any > 3.0, "there is rock to see: {any}");
        (unlike(&img, 64, 0) / any, unlike(&img, 0, 64) / any)
    };
    let (off, on) = (ratio(false), ratio(true));
    println!("unlike one cell over against anywhere (east, south): break off {off:?}, on {on:?}");
    assert!(
        off.0 < 0.1 && off.1 < 0.1,
        "the plain tile repeats: {off:?}"
    );
    assert!(on.0 > 0.6 && on.1 > 0.6, "the ore shows its tile: {on:?}");
}

/// The repeat break is for the ore layers only: every other ground, and the borders between them, is the same bit
/// for bit with it and without it; an ore cell in the same map is not.
#[test]
fn the_repeat_break_leaves_every_other_ground_alone() {
    let types = TerrainTypes::embedded();
    let others: Vec<u8> = types.iter().map(|t| t.id).filter(|&i| i != ORE).collect();
    let map = |ore: bool| {
        let mut ids: Vec<u8> = (0..CELLS * CELLS)
            .map(|i| others[((i % CELLS + i / CELLS * 2) as usize) % others.len()])
            .collect();
        if ore {
            ids[(CELLS / 2 * CELLS + CELLS / 2) as usize] = ORE;
        }
        let side = CELLS * 4;
        Map::from_parts(
            side,
            side,
            64.0,
            vec!["grass".into()],
            vec![0; ((side + 1) * (side + 1)) as usize],
            vec![0; (side * side) as usize],
        )
        .expect("map")
        .with_terrain(TerrainLayer::new(CELLS, CELLS, ids).expect("layer"), &types)
        .expect("terrain")
    };
    let without = map(false);
    assert!(
        plan(&without, true).pixels == plan(&without, false).pixels,
        "a ground that is not ore moved"
    );
    let with = map(true);
    assert!(
        plan(&with, true).pixels != plan(&with, false).pixels,
        "the ore cell did not"
    );
}
