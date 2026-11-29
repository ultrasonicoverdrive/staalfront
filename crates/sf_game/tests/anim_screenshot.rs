//! Skinned units in the states of WP11.7e-2 through the real renderer on a software adapter: six
//! units of the trial rig side by side at a fixed animation clock, in the states idle, walk (two
//! phases), fire, a death half way and a death held.
//!
//! Everything goes through the production functions the runner calls: `AnimBook::feed` (the state
//! rules), `AnimBook::on_fire`, `Instancer::build_frame` with `FrameView::with_anim_clock`, and
//! `Renderer::upload_units`. The checks look at pixels (the silhouette of each unit's column) and not
//! at the numbers the book holds. Set `SF_SAVE_SHOTS=<dir>` to write the image with its clock in the
//! name (`docs/screenshots/wp11.7e-2/`).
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
    Blend, FrameView, Frustum, GpuOptions, Instancer, Motion, Renderer, Style, UnitId,
};

const W: u32 = 768;
const H: u32 = 160;
/// 64 px a metre: x -0.5..11.5, y -0.3..2.2.
const PX: f32 = 64.0;
const TICK: f64 = 0.05;

/// The clock of the picture, and the clocks at which the events of the scene happened.
const NOW: f64 = 2.6;
const DIED_FIRST: f64 = 1.5;
const DIED_LATER: f64 = 2.0;
const SHOT: f64 = 2.45;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn pack() -> LoadedPack {
    let config = std::fs::read_to_string(assets().join(glb::MODELS_CONFIG)).unwrap();
    glb::load_pack(&config, "anim_trial", &assets()).expect("the trial pack loads")
}

fn renderer() -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(
                W,
                H,
                &GpuOptions {
                    backends: sf_render::wgpu::Backends::PRIMARY,
                    ..GpuOptions::default()
                },
            )
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_background([0, 0, 0]);
    r
}

fn view_proj() -> Mat4 {
    let view = glam::camera::rh::view::look_at_mat4(
        Vec3::new(0.0, 0.0, 60.0),
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::Y,
    );
    let proj = glam::camera::rh::proj::directx::orthographic(-0.5, 11.5, -0.3, 2.2, 0.1, 100.0);
    proj * view
}

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("shot directory");
        image::write_png(&dir.join(name), img).expect("save shot");
    }
}

/// The unit of slot `n` standing at `x` metres, having moved `step` metres over the tick.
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
    1.0 + 2.0 * (n - 1) as f32
}

/// Slots: 1 idle, 2 walks, 3 walks (another phase), 4 fires, 5 dies at `DIED_LATER`, 6 dies at
/// `DIED_FIRST`. Returns the image at the clock `at`, built the way the game builds a frame.
fn picture(at: f64) -> Rgba8 {
    let pack = pack();
    let style = pack.style(&Style::embedded()).unwrap();
    let mut inst = Instancer::new(Style::embedded(), (256.0, 256.0));
    inst.set_style_and_models(style, pack.set);
    inst.set_height_range(0.0, 30.0);
    let mut shadows = ShadowLook::embedded();
    shadows.enabled = false;
    inst.set_shadow_look(shadows);
    let mut book = AnimBook::new(AnimLook::embedded(), TICK);
    let all = |moving: &[u32], gone: &[u32]| -> Vec<Motion> {
        (1..=6)
            .filter(|n| !gone.contains(n))
            .map(|n| unit(n, x_of(n), if moving.contains(&n) { 0.1 } else { 0.0 }))
            .collect()
    };
    let note = |n: u32| DeathNote {
        index: n,
        generation: 0,
        wreck: false,
        structure: false,
    };
    // Three ticks: everybody there, unit 6 destroyed, unit 5 destroyed.
    book.feed(&mut inst, all(&[2, 3], &[]), &[], 1.0);
    book.feed(&mut inst, all(&[2, 3], &[6]), &[note(6)], DIED_FIRST);
    book.feed(&mut inst, all(&[2, 3], &[5, 6]), &[note(5)], DIED_LATER);
    // Unit 4 fires.
    let shot = FxEvent {
        tick: 0,
        kind: FxKind::Fire { slot: 0 },
        shooter: 4,
        pos: [x_of(4), 20.0],
        ..FxEvent::default()
    };
    book.on_fire(&[shot], SHOT);

    let frustum = Frustum::from_view_proj(view_proj());
    let view = FrameView::models_only(&frustum, 1.0).with_anim_clock(&book, at);
    inst.build_frame(
        &FrameView {
            blend: Blend::MODELS,
            ..view
        },
        |_, _| 0.0,
    );
    let mut r = renderer();
    r.set_view_proj(view_proj());
    r.upload_units(&inst);
    r.render_to_image().expect("renders")
}

/// The lit pixels of the column of unit `n` (a metre either side of its middle): the bounding box in
/// metres `(min x, max x, height)` relative to the unit's middle and the ground.
fn extent(img: &Rgba8, n: u32) -> (f32, f32, f32) {
    let to_px = |m: f32| ((m + 0.5) * PX) as i32;
    let (x0, x1) = (to_px(x_of(n) - 1.0), to_px(x_of(n) + 1.0));
    let (mut lo, mut hi, mut top) = (i32::MAX, i32::MIN, i32::MAX);
    for y in 0..H as i32 {
        for x in x0.max(0)..x1.min(W as i32) {
            if img.pixel(x as u32, y as u32)[..3].iter().any(|&c| c > 20) {
                lo = lo.min(x);
                hi = hi.max(x);
                top = top.min(y);
            }
        }
    }
    assert!(lo <= hi, "unit {n} is not on the picture");
    let m = |px: i32| px as f32 / PX - 0.5 - x_of(n);
    // Row 0 is y = 2.2 m; the ground is at y = 0.
    (m(lo), m(hi + 1), 2.2 - top as f32 / PX)
}

/// The pixels of the column of unit `n` (a metre either side of its middle). The units stand 2 m
/// apart, 128 px, so two units in the same pose have the same column.
fn region(img: &Rgba8, n: u32) -> Vec<[u8; 4]> {
    let (x0, x1) = (
        ((x_of(n) - 1.0 + 0.5) * PX) as u32,
        (((x_of(n) + 1.0 + 0.5) * PX) as u32).min(W),
    );
    (0..H)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .map(|(x, y)| img.pixel(x, y))
        .collect()
}

#[test]
fn the_units_show_the_pose_of_their_state() {
    let img = picture(NOW);
    save(&format!("states_clock_{NOW:.2}s.png"), &img);
    let (idle, walk_a, walk_b, fire, die_mid, die_held) = (
        extent(&img, 1),
        extent(&img, 2),
        extent(&img, 3),
        extent(&img, 4),
        extent(&img, 5),
        extent(&img, 6),
    );
    // Idle: standing, 1.7 m tall, nothing reaches forward past the body.
    assert!(idle.2 > 1.6, "{idle:?}");
    assert!(idle.1 < 0.3, "{idle:?}");
    // Fire: the arms have come up and point forward, 0.3 m or more past the chest.
    assert!(fire.1 > idle.1 + 0.2, "{fire:?} vs {idle:?}");
    // Walking: not the standing pose, and two walkers on different phases are not in the same pose
    // either (the columns are 128 px apart, so the same pose would be the same pixels).
    assert_ne!(region(&img, 2), region(&img, 1), "a walker is not standing");
    assert_ne!(region(&img, 2), region(&img, 3), "two phases, two poses");
    assert!(walk_a.2 > 1.5 && walk_b.2 > 1.5, "{walk_a:?} {walk_b:?}");
    // The death that began at 2.0 s is half way down at 2.6 s (0.6 s of 1.2 s): lower than standing,
    // higher than lying. The one that began at 1.5 s holds the last frame: lying on its back, its
    // head towards -x, nothing taller than the torso's depth.
    assert!(
        die_mid.2 < idle.2 - 0.2 && die_mid.2 > die_held.2,
        "{die_mid:?}"
    );
    assert!(die_held.2 < 0.6, "{die_held:?}");
    assert!(die_held.0 < -0.5, "head towards -x: {die_held:?}");
}

#[test]
fn the_same_clock_gives_the_same_picture_and_time_moves_the_walkers() {
    let a = picture(NOW);
    let b = picture(NOW);
    assert!(a.pixels == b.pixels, "a fixed clock is a fixed picture");
    // A later clock: the walkers moved, the idle unit moved only by its breath (2 degrees of the
    // chest), the held death not at all.
    let later = picture(NOW + 0.25);
    assert_ne!(region(&a, 2), region(&later, 2), "the walker moved");
    assert_eq!(region(&a, 6), region(&later, 6), "the held death did not");
    save(&format!("states_clock_{:.2}s.png", NOW + 0.25), &later);
}
