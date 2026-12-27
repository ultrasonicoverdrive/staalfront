//! The ground while its pipelines are still being made (WP11.11v): nothing of it is drawn, then all of it, and the picture is
//! the one of a renderer that waited, whichever pipeline came first. A pipeline that fails is told, not waited for.
//!
//! Same adapter rules as `terrain_types_screenshot.rs`.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use glam::Vec3;
use glam::camera::rh;
use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_render::image::Rgba8;
use sf_render::terrain_look::TerrainLooks;
use sf_render::terrain_splat::{SPLAT_MANIFEST_PATH, SplatSet};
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

/// Gates for the two pipelines of a map without moving water.
fn gates() -> (Sender<()>, Sender<()>, Gates) {
    let (plain, plain_gate) = channel();
    let (full, full_gate) = channel();
    (plain, full, [Some(plain_gate), Some(full_gate), None, None])
}

/// The splat and the moving water, as the game hands them over.
fn moving_water(r: &mut Renderer) {
    static SPLAT: LazyLock<SplatSet> = LazyLock::new(|| {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        SplatSet::load(&assets, SPLAT_MANIFEST_PATH).expect("the splat tiles")
    });
    r.set_terrain_splat(Some(SPLAT.clone()));
    r.set_terrain_water(TerrainLooks::embedded().water().cloned());
    r.set_water_time(3.0);
}

/// How long a call that must not wait for a pipeline may take: far more than the work it does itself.
const LIMIT: Duration = Duration::from_secs(20);

/// Runs `call`, which must not wait for the gates of `senders`. If it is still running after [`LIMIT`] the gates are opened
/// (their senders dropped), so that it ends and the test fails instead of hanging.
fn unless_held<S: Send>(senders: S, call: impl FnOnce()) -> S {
    let (done, wait) = channel::<()>();
    std::thread::scope(|scope| {
        let watch = scope.spawn(move || {
            let held = wait.recv_timeout(LIMIT) == Err(RecvTimeoutError::Timeout);
            (!held).then_some(senders)
        });
        // Sent also when `call` panics: `done` is dropped then.
        let called = catch_unwind(AssertUnwindSafe(call));
        drop(done);
        let kept = watch.join().expect("the watch");
        let kept = kept.unwrap_or_else(|| panic!("held for {LIMIT:?} by a pipeline"));
        called.unwrap_or_else(|cause| resume_unwind(cause));
        kept
    })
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

/// Looks until the ground can be drawn, as the start of the game does after each frame.
fn wait_until_ready(r: &mut Renderer) {
    let end = Instant::now() + 30 * LIMIT;
    while r.poll_ground() == GroundState::Waiting {
        assert!(Instant::now() < end, "the pipeline never came");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(r.poll_ground(), GroundState::Ready);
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
    // Neither of the two waits: the gates are shut, and stay so unless a call is held for `LIMIT`.
    let (plain, full) = unless_held((plain, full), || {
        r.set_msaa(SAMPLES);
        r.set_terrain(&map(true));
    });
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
    wait_until_ready(&mut r);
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
    let (plain, full) = unless_held((plain, full), || r.set_terrain(&map(true)));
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

/// Nobody asks whether the ground is there once a match runs. So another sample count in the middle of it (the F1 panel) gives
/// back a renderer that draws the ground, also while the full pipeline of the old count is still being made, or was just made.
#[test]
fn another_sample_count_never_leaves_a_drawn_map_without_its_ground() {
    let wanted = {
        let mut r = renderer();
        assert_eq!(r.set_msaa(SAMPLES), SAMPLES);
        let none = r.render_to_image().expect("render");
        r.set_terrain(&map(false));
        let ground = r.render_to_image().expect("render");
        assert_ne!(ground.pixel(9, 9), none.pixel(9, 9), "it shows ground");
        ground
    };
    for release_first in [false, true] {
        let mut r = renderer();
        let (plain, full, gates) = gates();
        r.start_gated_ground_pipelines(1, gates);
        let (plain, full) = unless_held((plain, full), || r.set_terrain(&map(false)));
        plain.send(()).unwrap();
        wait_until_ready(&mut r);
        assert_eq!(r.ground_pipelines_taken()[..2], [true, false]);
        if release_first {
            full.send(()).unwrap();
        }
        // The old pipeline is held until the end: only the new ones may be waited for.
        let full = unless_held(full, || assert_eq!(r.set_msaa(SAMPLES), SAMPLES));
        let after = r.render_to_image().expect("render");
        assert_eq!(after.pixels, wanted.pixels, "released: {release_first}");
        drop(full);
    }
}

/// The sample count in force asked for again, and the same map: no new pipeline, and no wait for the one that is still being
/// made.
#[test]
fn the_same_sample_count_waits_for_no_pipeline() {
    let mut r = renderer();
    let (plain, full, gates) = gates();
    r.start_gated_ground_pipelines(SAMPLES, gates);
    let (plain, full) = unless_held((plain, full), || {
        assert_eq!(r.set_msaa(SAMPLES), SAMPLES);
        r.set_terrain(&map(false));
    });
    plain.send(()).unwrap();
    wait_until_ready(&mut r);
    let before = r.render_to_image().expect("render");
    let started = r.ground_pipelines_started();
    let full = unless_held(full, || {
        assert_eq!(r.set_msaa(SAMPLES), SAMPLES);
        r.set_terrain(&map(false));
    });
    assert_eq!(r.ground_pipelines_started(), started, "nothing made again");
    assert_eq!(r.ground_pipelines_taken()[..2], [true, false]);
    assert_eq!(r.poll_ground(), GroundState::Ready);
    let after = r.render_to_image().expect("render");
    assert_eq!(after.pixels, before.pixels, "the same ground");
    drop(full);
}

/// The pipeline that comes when the ground is drawn already is taken by the next frame, without another call.
#[test]
fn the_later_pipeline_is_taken_by_the_frames() {
    let mut r = renderer();
    let (plain, full, gates) = gates();
    r.start_gated_ground_pipelines(1, gates);
    let (plain, full) = unless_held((plain, full), || r.set_terrain(&map(false)));
    full.send(()).unwrap();
    wait_until_ready(&mut r);
    assert_eq!(r.ground_pipelines_taken()[..2], [false, true]);
    let with_full = r.render_to_image().expect("render");
    plain.send(()).unwrap();
    let end = Instant::now() + 6 * LIMIT;
    let mut last = with_full.clone();
    while r.ground_pipelines_taken()[..2] != [true, true] {
        assert!(Instant::now() < end, "no frame took the plain pipeline");
        std::thread::sleep(Duration::from_millis(20));
        last = r.render_to_image().expect("render");
    }
    assert_eq!(last.pixels, with_full.pixels, "the same picture");
}

/// Moving water leaves the bed out where it hides it, so a ground without the pipeline of the water would have black holes:
/// there is none until it is there. A map that has no moving water does not wait for it.
#[test]
fn a_map_with_moving_water_waits_for_the_pipeline_of_the_water() {
    let wanted = {
        let mut r = renderer();
        assert_eq!(r.set_msaa(SAMPLES), SAMPLES);
        moving_water(&mut r);
        r.set_terrain(&map(true));
        let wet = r.render_to_image().expect("render");
        assert!(r.draw_stats().water_draw_calls > 0, "it shows moving water");
        assert!(r.leaves_out_the_hidden_bed());
        wet
    };
    let mut r = renderer();
    let (water, water_gate) = channel();
    r.start_gated_ground_pipelines(SAMPLES, [None, None, Some(water_gate), None]);
    let water = unless_held(water, || {
        r.set_msaa(SAMPLES);
        moving_water(&mut r);
        r.set_terrain(&map(true));
    });
    let end = Instant::now() + 30 * LIMIT;
    while r.ground_pipelines_taken() != [true, true, false] {
        assert!(
            Instant::now() < end,
            "the pipelines of the ground never came"
        );
        assert_eq!(r.poll_ground(), GroundState::Waiting);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(r.poll_ground(), GroundState::Waiting);
    let none = r.render_to_image().expect("render");
    assert!(spread(&none) <= 2, "no ground yet: {}", spread(&none));

    // The same map without the moving water (`--water off`), and a dry one.
    r.set_terrain_water(None);
    let water = unless_held(water, || r.set_terrain(&map(true)));
    assert_eq!(r.poll_ground(), GroundState::Ready);
    moving_water(&mut r);
    let water = unless_held(water, || r.set_terrain(&map(false)));
    assert_eq!(r.poll_ground(), GroundState::Ready);
    let dry = r.render_to_image().expect("render");
    assert_ne!(dry.pixel(9, 9), none.pixel(9, 9), "the dry map is drawn");

    // A ground was drawn, so nobody asks for it any more: the next map comes whole, however late the pipeline is.
    let late = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        water.send(()).unwrap();
    });
    r.set_terrain(&map(true));
    let wet = r.render_to_image().expect("render");
    late.join().unwrap();
    assert!(r.leaves_out_the_hidden_bed());
    assert_eq!(
        wet.pixels, wanted.pixels,
        "the water of a renderer that waited"
    );
}

#[test]
fn a_pipeline_of_the_water_that_fails_is_told_and_a_dry_map_is_drawn() {
    let mut r = renderer();
    let (water, water_gate) = channel::<()>();
    r.start_gated_ground_pipelines(1, [None, None, Some(water_gate), None]);
    moving_water(&mut r);
    let water = unless_held(water, || r.set_terrain(&map(true)));
    drop(water);
    let error = r.finish_ground_pipelines().expect_err("one failed");
    assert!(error.contains("moving water"), "{error}");
    assert_eq!(r.poll_ground(), GroundState::Failed(error));
    let none = r.render_to_image().expect("render");
    assert!(spread(&none) <= 2, "a bed with holes: {}", spread(&none));
    r.set_terrain(&map(false));
    assert_eq!(r.poll_ground(), GroundState::Ready);
}

/// The pipelines are the renderer's: another map with water uses them again, and only another sample count makes new ones.
#[test]
fn the_pipeline_of_the_water_is_kept_from_map_to_map() {
    let mut r = renderer();
    moving_water(&mut r);
    r.set_terrain(&map(true));
    let first = r.render_to_image().expect("render");
    assert_eq!(r.ground_pipelines_started(), 3);
    r.set_terrain(&map(false));
    r.set_terrain(&map(true));
    assert_eq!(r.ground_pipelines_started(), 3, "for the next maps");
    assert_eq!(r.render_to_image().expect("render").pixels, first.pixels);
    for (samples, made) in [(SAMPLES, 6), (1, 9)] {
        assert_eq!(r.set_msaa(samples), samples);
        assert_eq!(r.ground_pipelines_started(), made);
        let again = r.render_to_image().expect("render");
        assert!(r.draw_stats().water_draw_calls > 0, "{samples} samples");
        assert!(samples != 1 || again.pixels == first.pixels);
    }
}

/// The ground is not drawn before the pipeline of the decals is there (WP11.12t), though all of the ground's own are: the
/// game waits for it, and it is not taken for a failure.
#[test]
fn the_ground_waits_for_the_pipeline_of_the_decals() {
    let mut r = renderer();
    let (decal, decal_gate) = channel();
    r.start_gated_ground_pipelines(1, [None, None, None, Some(decal_gate)]);
    let decal = unless_held(decal, || r.set_terrain(&map(false)));
    let end = Instant::now() + 30 * LIMIT;
    while r.ground_pipelines_taken() != [true, true, true] {
        assert!(
            Instant::now() < end,
            "the pipelines of the ground never came"
        );
        r.poll_ground();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(r.poll_ground(), GroundState::Waiting);
    let none = r.render_to_image().expect("render");
    assert!(spread(&none) <= 2, "no ground yet: {}", spread(&none));
    decal.send(()).unwrap();
    wait_until_ready(&mut r);
    let ground = r.render_to_image().expect("render");
    assert_ne!(ground.pixel(9, 9), none.pixel(9, 9), "the ground is drawn");
}
