//! The generated rifleman (WP11.7f-0) in its four states through the real renderer on a software
//! adapter, at the default zoom (about 11 px a metre: a figure is 20 px tall, so the level of detail the
//! rifle has there is the one `lod_px` of the pack picks) and close up (64 px a metre).
//!
//! Slots: 1 idle, 2 walks, 3 fires, 4 died at `DIED_FIRST` (held), 5 dies at `DIED_LATER` (half way).
//! Everything goes through the production functions the runner calls (`AnimBook::feed`, `on_fire`,
//! `set_strides` with the speed of `anim_look.ron`, `Instancer::build_frame` with an `EyeView` so the
//! level of detail is chosen as in the game). `SF_SAVE_SHOTS=<dir>` writes the images with their clock
//! in the name (`docs/screenshots/wp11.7f-0/`); the default-zoom ones are also written 4x larger.
//!
//! Adapter rules as in `match_screenshot.rs`.

use std::path::PathBuf;

use sf_data::anim_look::AnimLook;
use sf_data::shadow_look::ShadowLook;
use sf_game::anim_book::{AnimBook, DeathNote};
use sf_game::fx_events::{FxEvent, FxKind};
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::glam::{self, Mat4, Vec3};
use sf_render::glb::{self, LoadedPack};
use sf_render::image::{self, Rgba8};
use sf_render::{
    Blend, EyeView, FrameView, Frustum, GpuOptions, Instancer, Motion, Renderer, Style, UnitId,
};

const TICK: f64 = 0.05;
const NOW: f64 = 2.6;
const DIED_FIRST: f64 = 1.5;
const DIED_LATER: f64 = 2.0;
const SHOT: f64 = 2.45;
const SLOTS: u32 = 5;
/// Units stand 4 m apart; the column of a unit is 2 m either side (a falling body reaches 1.7 m back).
const HALF: f32 = 2.0;

/// A camera: pixels a metre and the size of the picture. x from -0.5, y from -0.3 (ground at 0).
#[derive(Clone, Copy)]
struct Cam {
    px: f32,
    w: u32,
    h: u32,
}

const DEFAULT_ZOOM: Cam = Cam {
    px: 11.0,
    w: 198,
    h: 28,
};
const CLOSE: Cam = Cam {
    px: 64.0,
    w: 1152,
    h: 160,
};

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn pack() -> LoadedPack {
    let config = std::fs::read_to_string(assets().join(glb::MODELS_CONFIG)).unwrap();
    glb::load_pack(&config, "anim_rifleman", &assets()).expect("the rifleman pack loads")
}

fn renderer(cam: Cam) -> Renderer {
    let mut r = Renderer::headless(cam.w, cam.h, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(cam.w, cam.h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_background([0, 0, 0]);
    r
}

fn view_proj(cam: Cam) -> Mat4 {
    let view = glam::camera::rh::view::look_at_mat4(
        Vec3::new(0.0, 0.0, 60.0),
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::Y,
    );
    let proj = glam::camera::rh::proj::directx::orthographic(
        -0.5,
        -0.5 + cam.w as f32 / cam.px,
        -0.3,
        -0.3 + cam.h as f32 / cam.px,
        0.1,
        100.0,
    );
    proj * view
}

fn save(name: &str, img: &Rgba8, scale: u32) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("shot directory");
        let (w, h) = (img.width * scale, img.height * scale);
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                px.extend_from_slice(&img.pixel(x / scale, y / scale));
            }
        }
        image::write_png(&dir.join(name), &Rgba8::new(w, h, px)).expect("save shot");
    }
}

fn unit(n: u32, x: f32, step: f32) -> Motion {
    let cells = |m: f32| Vec2::new(metres_to_cells(m), metres_to_cells(20.0));
    Motion::from_fixed(
        0,
        0,
        cells(x - step),
        cells(x),
        Facing::new(0),
        Facing::new(0),
    )
    .with_id(UnitId::from_parts(n, 0))
}

fn x_of(n: u32) -> f32 {
    1.0 + 4.0 * (n - 1) as f32
}

fn picture(cam: Cam, at: f64) -> Rgba8 {
    let pack = pack();
    let style = pack.style(&Style::embedded()).unwrap();
    let mut inst = Instancer::new(Style::embedded(), (256.0, 256.0));
    inst.set_style_and_models(style, pack.set);
    inst.set_height_range(0.0, 30.0);
    let mut shadows = ShadowLook::embedded();
    shadows.enabled = false;
    inst.set_shadow_look(shadows);
    let look = AnimLook::embedded();
    // The stride speed of the file, as the runner sets it for the trial; the walker moves at it.
    let stride = look.stride_speed_of(&look.trial.model);
    let step = stride * TICK as f32;
    let mut book = AnimBook::new(look, TICK);
    book.set_strides([(0u8, stride)]);
    let all = |gone: &[u32]| -> Vec<Motion> {
        (1..=SLOTS)
            .filter(|n| !gone.contains(n))
            .map(|n| unit(n, x_of(n), if n == 2 { step } else { 0.0 }))
            .collect()
    };
    let note = |n: u32| DeathNote {
        index: n,
        generation: 0,
        wreck: false,
        structure: false,
    };
    book.feed(&mut inst, all(&[]), &[], 1.0);
    book.feed(&mut inst, all(&[4]), &[note(4)], DIED_FIRST);
    book.feed(&mut inst, all(&[4, 5]), &[note(5)], DIED_LATER);
    let shot = FxEvent {
        tick: 0,
        kind: FxKind::Fire { slot: 0 },
        shooter: 3,
        pos: [x_of(3), 20.0],
        ..FxEvent::default()
    };
    book.on_fire(&[shot], SHOT);

    let vp = view_proj(cam);
    let frustum = Frustum::from_view_proj(vp);
    // The level of detail by the size on screen, as the game does: an eye far away with a focal length
    // that gives `cam.px` pixels a metre.
    let distance = 100.0;
    let eye = EyeView {
        eye: Vec3::new(0.5 * cam.w as f32 / cam.px, 1.0, distance),
        focal_px: cam.px * distance,
    };
    let view = FrameView::new(&frustum, 1.0, eye, Blend::MODELS, 1.0).with_anim_clock(&book, at);
    inst.build_frame(&view, |_, _| 0.0);
    let mut r = renderer(cam);
    r.set_view_proj(vp);
    r.upload_units(&inst);
    r.render_to_image().expect("renders")
}

/// The lit pixels of the column of unit `n` (a metre either side of its middle): the bounding box in
/// metres `(min x, max x, height)` relative to the unit's middle and the ground.
fn extent(cam: Cam, img: &Rgba8, n: u32) -> (f32, f32, f32) {
    let to_px = |m: f32| ((m + 0.5) * cam.px) as i32;
    let (x0, x1) = (to_px(x_of(n) - HALF), to_px(x_of(n) + HALF));
    let (mut lo, mut hi, mut top) = (i32::MAX, i32::MIN, i32::MAX);
    for y in 0..cam.h as i32 {
        for x in x0.max(0)..x1.min(cam.w as i32) {
            if img.pixel(x as u32, y as u32)[..3].iter().any(|&c| c > 6) {
                lo = lo.min(x);
                hi = hi.max(x);
                top = top.min(y);
            }
        }
    }
    assert!(lo <= hi, "unit {n} is not on the picture");
    let m = |px: i32| px as f32 / cam.px - 0.5 - x_of(n);
    (
        m(lo),
        m(hi + 1),
        (-0.3 + cam.h as f32 / cam.px) - top as f32 / cam.px,
    )
}

fn region(cam: Cam, img: &Rgba8, n: u32) -> Vec<[u8; 4]> {
    let (x0, x1) = (
        ((x_of(n) - HALF + 0.5) * cam.px) as u32,
        (((x_of(n) + HALF + 0.5) * cam.px) as u32).min(cam.w),
    );
    (0..cam.h)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .map(|(x, y)| img.pixel(x, y))
        .collect()
}

#[test]
fn close_up_the_four_states_read_as_a_soldier() {
    let img = picture(CLOSE, NOW);
    save(&format!("close_clock_{NOW:.2}s.png"), &img, 1);
    let (idle, walk, fire, die_mid, die_held) = (
        extent(CLOSE, &img, 1),
        extent(CLOSE, &img, 2),
        extent(CLOSE, &img, 3),
        extent(CLOSE, &img, 5),
        extent(CLOSE, &img, 4),
    );
    eprintln!(
        "close: idle {idle:?} walk {walk:?} fire {fire:?} die_mid {die_mid:?} held {die_held:?}"
    );
    assert!(idle.2 > 1.6 && idle.2 < 1.9, "{idle:?}");
    assert!(idle.1 > 0.4, "the rifle is in the picture: {idle:?}");
    assert!(
        fire.1 > 0.6,
        "the rifle points forward past the chest: {fire:?}"
    );
    assert!(fire.2 > 1.6, "{fire:?}");
    assert!(
        region(CLOSE, &img, 2) != region(CLOSE, &img, 1),
        "a walker is not standing"
    );
    assert!(walk.2 > 1.55, "{walk:?}");
    assert!(
        die_mid.2 < idle.2 - 0.2 && die_mid.2 > die_held.2,
        "{die_mid:?}"
    );
    assert!(die_held.2 < 0.6, "{die_held:?}");
    assert!(die_held.0 < -0.5, "head towards -x: {die_held:?}");
}

#[test]
fn at_the_default_zoom_the_rifle_is_still_there() {
    let img = picture(DEFAULT_ZOOM, NOW);
    save(&format!("default_zoom_clock_{NOW:.2}s.png"), &img, 4);
    let (idle, fire, die_held) = (
        extent(DEFAULT_ZOOM, &img, 1),
        extent(DEFAULT_ZOOM, &img, 3),
        extent(DEFAULT_ZOOM, &img, 4),
    );
    eprintln!("default: idle {idle:?} fire {fire:?} held {die_held:?}");
    assert!(idle.2 > 1.5 && idle.1 > 0.5, "{idle:?}");
    // A pixel is 0.09 m and LOD1 has a box for a rifle: the reach is 0.5 m, the close-up 0.69 m.
    assert!(
        fire.1 > 0.45,
        "the rifle points forward past the chest: {fire:?}"
    );
    assert!(die_held.2 < 0.7, "{die_held:?}");
    assert!(region(DEFAULT_ZOOM, &img, 2) != region(DEFAULT_ZOOM, &img, 1));
}

#[test]
fn the_same_clock_gives_the_same_picture_and_time_moves_the_walker() {
    let a = picture(CLOSE, NOW);
    let b = picture(CLOSE, NOW);
    assert!(a.pixels == b.pixels, "a fixed clock is a fixed picture");
    let later = picture(CLOSE, NOW + 0.25);
    assert!(
        region(CLOSE, &a, 2) != region(CLOSE, &later, 2),
        "the walker moved"
    );
    assert!(
        region(CLOSE, &a, 4) == region(CLOSE, &later, 4),
        "the held death did not"
    );
    save(&format!("close_clock_{:.2}s.png", NOW + 0.25), &later, 1);
}
