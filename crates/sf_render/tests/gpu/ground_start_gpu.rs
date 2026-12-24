//! The ground while its pipelines are still being made (WP11.11t): nothing of it is drawn, then all of it, and the picture is
//! the one of a renderer that waited, whichever pipeline came first. A pipeline that fails is told, not waited for.
//!
//! Same adapter rules as `terrain_types_screenshot.rs`.

use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use glam::Vec3;
use glam::camera::rh;
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_render::image::Rgba8;
use sf_render::{Gates, GpuOptions, GroundState, Renderer};

const SIZE: u32 = 320;
const CELLS: u32 = 24;
const SIDE: u32 = CELLS * 4;
const SAMPLES: u32 = 4;

/// Grass, and with `water` a lake over the chunks on the right.
fn map(water: bool) -> Map {
    let ids = (0..CELLS * CELLS)
        .map(|i| if water && i % CELLS >= 12 { 2 } else { 0 })
        .collect();
    Map::from_parts(
        SIDE,
        SIDE,
        64.0,
        vec!["grass".into()],
        vec![0; ((SIDE + 1) * (SIDE + 1)) as usize],
        vec![0; (SIDE * SIDE) as usize],
    )
    .expect("map")
    .with_terrain(
        TerrainLayer::new(CELLS, CELLS, ids).expect("layer"),
        &TerrainTypes::embedded(),
    )
    .expect("terrain")
}

fn renderer() -> Renderer {
    let mut r = Renderer::headless(SIZE, SIZE, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(SIZE, SIZE, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_background([200, 40, 200]);
    let mid = SIDE as f32 / 2.0;
    let view = rh::view::look_at_mat4(
        Vec3::new(mid, 50.0, mid),
        Vec3::new(mid, 0.0, mid),
        Vec3::NEG_Z,
    );
    let proj = rh::proj::directx::orthographic(-mid, mid, -mid, mid, 1.0, 100.0);
    r.set_view_proj(proj * view);
    r
}

fn gates() -> (Sender<()>, Sender<()>, Gates) {
    let (plain, plain_gate) = channel();
    let (full, full_gate) = channel();
    (plain, full, [Some(plain_gate), Some(full_gate)])
}

/// The largest step between two colours of the picture, over all pixels and channels.
fn spread(img: &Rgba8) -> u8 {
    let first = img.pixel(0, 0);
    let pixels = img.pixels.chunks_exact(4);
    pixels
        .flat_map(|p| (0..3).map(move |c| p[c].abs_diff(first[c])))
        .max()
        .unwrap()
}

#[test]
fn the_ground_comes_whole_and_is_the_ground_of_a_renderer_that_waited() {
    let wanted = {
        let mut r = renderer();
        assert_eq!(r.set_msaa(SAMPLES), SAMPLES);
        r.set_terrain(&map(true));
        r.render_to_image().expect("render")
    };
    assert!(spread(&wanted) > 20, "the picture shows ground");

    let mut r = renderer();
    let (plain, full, gates) = gates();
    r.start_gated_ground_pipelines(SAMPLES, gates);
    // Neither of the two waits: with the gates shut they would never return.
    r.set_msaa(SAMPLES);
    r.set_terrain(&map(true));
    assert_eq!(r.poll_ground(), GroundState::Waiting);
    let none = r.render_to_image().expect("render");
    assert!(spread(&none) <= 2, "no ground yet: {}", spread(&none));
    // What the game shows meanwhile: one colour.
    let fill = [22, 24, 20];
    let filled = r.render_fill_to_image_with(fill, |_| {}).expect("render");
    for pixel in filled.pixels.chunks_exact(4) {
        assert!((0..3).all(|c| pixel[c].abs_diff(fill[c]) <= 1), "{pixel:?}");
    }

    full.send(()).unwrap();
    while r.poll_ground() == GroundState::Waiting {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(r.poll_ground(), GroundState::Ready);
    let early = r.render_to_image().expect("render");
    assert_eq!(early.pixels, wanted.pixels, "with the full pipeline alone");

    plain.send(()).unwrap();
    r.finish_ground_pipelines().expect("both");
    let both = r.render_to_image().expect("render");
    assert_eq!(both.pixels, wanted.pixels, "with both");
}

#[test]
fn a_pipeline_that_fails_is_told_and_the_other_draws_what_it_can() {
    let mut r = renderer();
    let (plain, full, gates) = gates();
    r.start_gated_ground_pipelines(1, gates);
    r.set_terrain(&map(true));
    drop(full);
    plain.send(()).unwrap();
    let error = r.finish_ground_pipelines().expect_err("one failed");
    assert!(error.contains("shores and bridges"), "{error}");
    assert_eq!(r.poll_ground(), GroundState::Failed(error));
    let none = r.render_to_image().expect("render");
    assert!(spread(&none) <= 2, "half a map: {}", spread(&none));
    // A map that needs only the pipeline that is there.
    r.set_terrain(&map(false));
    assert_eq!(r.poll_ground(), GroundState::Ready);
    let dry = r.render_to_image().expect("render");
    assert_ne!(dry.pixel(9, 9), none.pixel(9, 9), "the dry map is drawn");
}
