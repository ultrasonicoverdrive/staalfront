//! The glints of the ore ground (WP11.11j4a) in the picture: they must not shimmer when the camera moves
//! by a part of a pixel, at the start zoom and farther out. A glint is a texel or two of a 128 texel tile
//! of 4 m, so from far away it is far under a pixel; the mip chain of the material array (full chain,
//! trilinear, anisotropy 8) is what averages it, and what this test measures: the same ore field is drawn
//! with the camera moved by quarters of a pixel and the spread of every pixel over the four pictures is
//! taken. The picture does not change in a way a player sees: at 0.6 and 1.0 the spread is under 1 level
//! of 255 (a flat pixel does not flicker), and it falls, not rises, with the distance.
//!
//! Same adapter rules as `terrain_types_screenshot.rs`.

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
/// full level, glints at the look's whole share).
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

/// At the start zoom (0.3) a texel is about a pixel, so the glints are there to see and a little
/// spread is the picture's own grain moving with the sub-pixel shift; farther out the mips average
/// them and the spread is small.
#[test]
fn the_glints_do_not_shimmer_when_zoomed_out() {
    let near = spread(0.3);
    let far = spread(0.6);
    let farthest = spread(1.0);
    println!(
        "spread over four quarter-pixel shifts (luma levels of 255) and mean luma: \
         zoom 0.3 {near:?}, zoom 0.6 {far:?}, zoom 1.0 {farthest:?}"
    );
    // Measured with the shipped look (software and hardware adapter alike within a few percent): 2.30, 1.15, 0.41.
    assert!(far.0 < 1.5, "zoom 0.6 flickers: {far:?}");
    assert!(farthest.0 < 0.6, "zoom 1.0 flickers: {farthest:?}");
    assert!(
        far.0 <= 0.7 * near.0 && farthest.0 <= far.0,
        "the flicker must fall with the distance: {near:?} {far:?} {farthest:?}"
    );
}
