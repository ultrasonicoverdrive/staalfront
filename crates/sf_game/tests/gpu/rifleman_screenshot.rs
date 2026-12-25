//! The generated rifleman (WP11.7f-0) in its four states through the real renderer on a software
//! adapter: close up (64 px a metre), at a far zoom (11 px a metre, a figure is 20 px tall) and from the
//! game's own camera at its start zoom.
//!
//! The scene is the one `--anim-trial` builds: the roster of `with_trial(UnitDefs)`, the book of the run
//! (`anim_book::new_book`, so the stride speed comes through `model_strides` exactly as in the runner), the
//! rifleman of the Meridian look, and a walker that moves at the speed the simulation gives the rifleman
//! (`speed_per_tick`, 2.8 m/s). Slots: 1 idle, 2 walks, 3 fires, 4 died at `DIED_FIRST` (held), 5 dies at
//! `DIED_LATER` (half way). Everything else is the production path (`AnimBook::feed`, `on_fire`,
//! `Instancer::build_frame` with an `EyeView`, `Renderer::upload_units`). `SF_SAVE_SHOTS=<dir>` writes the
//! images with their tick and clock in the name (`docs/screenshots/wp11.7f-0/`).
//!
//! Adapter rules as in `match_screenshot.rs`.

use std::path::PathBuf;

use sf_data::anim_look::AnimLook;
use sf_data::shadow_look::ShadowLook;
use sf_data::units::{Faction, UnitDefs};
use sf_game::anim_book::{AnimBook, DeathNote, new_book, with_trial};
use sf_game::fx_events::{FxEvent, FxKind};
use sf_game::roster::{MODELS_FILE, Roster};
use sf_math::render_bridge::{cells_to_metres, metres_to_cells};
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::glam::{self, Mat4, Vec3};
use sf_render::image::{self, Rgba8};
use sf_render::{
    Blend, Camera, CameraConfig, EyeView, FrameView, Frustum, GpuOptions, Instancer, ModelLods,
    ModelSet, Motion, Renderer, Style, UnitId,
};
use sf_sim::Kind;

const TICK: f64 = 0.05;
const NOW: f64 = 2.6;
const DIED_FIRST: f64 = 1.5;
const DIED_LATER: f64 = 2.0;
const SHOT: f64 = 2.45;
const SLOTS: u32 = 5;
/// Units stand 4 m apart; the column of a unit is 2 m either side (a falling body reaches 1.9 m back).
const HALF: f32 = 2.0;

/// A camera: pixels a metre and the size of the picture. x from -0.5, y from -0.3 (ground at 0).
#[derive(Clone, Copy)]
struct Cam {
    px: f32,
    w: u32,
    h: u32,
}

const FAR_ZOOM: Cam = Cam {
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

/// What the run builds for `--anim-trial`: the roster of the trial definitions, an instancer with its models,
/// the shape of the trial role (Meridian look) and the book of the run.
struct Trial {
    inst: Instancer,
    book: AnimBook,
    shape: u16,
    chain: ModelLods,
}

fn trial() -> Trial {
    let defs = with_trial(&UnitDefs::embedded());
    let atlas = sf_render::IconAtlas::load(&assets().join("icons"));
    let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
    let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
    let roster = Roster::build(&defs, &base, &atlas, &assets(), &models_ron, true).expect("builds");
    let placeholders = roster.style(&base);
    let pack = roster.pack().expect("the roles use glTF models");
    let style = pack.style_after(&placeholders).unwrap();
    let set = ModelSet::from_style(&placeholders)
        .concat(&pack.set)
        .unwrap();
    let look = AnimLook::embedded();
    let kind = Kind(defs.kind_of(&look.trial.role).unwrap());
    let shape = roster.shape_for(kind, Some(Faction::Meridian)).unwrap();
    let chain = set.model(shape).clone();
    let mut inst = Instancer::new(placeholders, (256.0, 256.0));
    inst.set_style_and_models(style, set);
    inst.set_height_range(0.0, 30.0);
    let mut shadows = ShadowLook::embedded();
    shadows.enabled = false;
    inst.set_shadow_look(shadows);
    // The book of the run: the stride speed arrives through `model_strides`, not by hand.
    let book = new_book(Some(&roster), TICK);
    Trial {
        inst,
        book,
        shape,
        chain,
    }
}

/// The metres the simulation moves the rifleman by in a tick on open ground.
fn unit_step() -> f32 {
    let defs = UnitDefs::embedded();
    let kind = defs.unit("rifleman").unwrap().kind;
    let sim = defs.sim_units().iter().find(|u| u.kind == kind).unwrap();
    cells_to_metres(sim.speed_per_tick)
}

fn renderer(w: u32, h: u32) -> Renderer {
    let mut r = Renderer::headless(w, h, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(w, h, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.set_scene(&[]);
    r.set_background([0, 0, 0]);
    r
}

fn ortho(cam: Cam) -> Mat4 {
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

/// The tick of a clock, for the file names.
fn tick_of(clock: f64) -> u64 {
    (clock / TICK).round() as u64
}

fn unit(shape: u16, n: u32, x: f32, step: f32) -> Motion {
    let cells = |m: f32| Vec2::new(metres_to_cells(m), metres_to_cells(20.0));
    Motion::from_fixed(
        shape,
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

/// The three ticks and the shot of the scene, fed as the game feeds them.
fn feed(t: &mut Trial) {
    let step = unit_step();
    let shape = t.shape;
    let all = |gone: &[u32]| -> Vec<Motion> {
        (1..=SLOTS)
            .filter(|n| !gone.contains(n))
            .map(|n| unit(shape, n, x_of(n), if n == 2 { step } else { 0.0 }))
            .collect()
    };
    let note = |n: u32| DeathNote {
        index: n,
        generation: 0,
        wreck: false,
        structure: false,
    };
    t.book.feed(&mut t.inst, all(&[]), &[], 1.0);
    t.book.feed(&mut t.inst, all(&[4]), &[note(4)], DIED_FIRST);
    t.book
        .feed(&mut t.inst, all(&[4, 5]), &[note(5)], DIED_LATER);
    let shot = FxEvent {
        tick: 0,
        kind: FxKind::Fire { slot: 0 },
        shooter: 3,
        pos: [x_of(3), 20.0],
        ..FxEvent::default()
    };
    t.book.on_fire(&[shot], SHOT);
}

fn draw(t: &mut Trial, vp: Mat4, eye: EyeView, (w, h): (u32, u32), at: f64) -> Rgba8 {
    let frustum = Frustum::from_view_proj(vp);
    let view = FrameView::new(&frustum, 1.0, eye, Blend::MODELS, 1.0).with_anim_clock(&t.book, at);
    t.inst.build_frame(&view, |_, _| 0.0);
    let mut r = renderer(w, h);
    r.set_view_proj(vp);
    r.upload_units(&t.inst);
    r.render_to_image().expect("renders")
}

/// The side view of the row at `cam.px` pixels a metre; the level of detail comes from an eye that gives
/// that scale.
fn picture(cam: Cam, at: f64) -> Rgba8 {
    let mut t = trial();
    feed(&mut t);
    let distance = 100.0;
    let eye = EyeView {
        eye: Vec3::new(0.5 * cam.w as f32 / cam.px, 1.0, distance),
        focal_px: cam.px * distance,
    };
    draw(&mut t, ortho(cam), eye, (cam.w, cam.h), at)
}

/// The game's own camera at its start zoom (`camera.ron`) on a 1280 x 720 window, looking at the row of
/// units. Returns the picture and the pixels a metre at the focus.
const GAME_VIEW: (u32, u32) = (1280, 720);
fn game_picture(at: f64) -> (Rgba8, f32, u16) {
    let mut t = trial();
    feed(&mut t);
    let mut cam = Camera::new(CameraConfig::default(), GAME_VIEW.0, GAME_VIEW.1);
    cam.set_focus(DVec2::new(f64::from(x_of(3)), 20.0));
    let vp = cam.view_proj();
    let eye = EyeView::from_view_proj(vp, GAME_VIEW.1 as f32);
    let px_per_m = eye.focal_px / cam.distance() as f32;
    let img = draw(&mut t, vp, eye, GAME_VIEW, at);
    (img, px_per_m, t.shape)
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
    save(
        &format!("close_tick{}_{NOW:.2}s.png", tick_of(NOW)),
        &img,
        1,
    );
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
fn at_a_far_zoom_the_states_still_read() {
    let img = picture(FAR_ZOOM, NOW);
    save(
        &format!("far_zoom_tick{}_{NOW:.2}s.png", tick_of(NOW)),
        &img,
        4,
    );
    let (idle, fire, die_held) = (
        extent(FAR_ZOOM, &img, 1),
        extent(FAR_ZOOM, &img, 3),
        extent(FAR_ZOOM, &img, 4),
    );
    eprintln!("far: idle {idle:?} fire {fire:?} held {die_held:?}");
    assert!(idle.2 > 1.5, "{idle:?}");
    assert!(die_held.2 < 0.7, "{die_held:?}");
    assert!(region(FAR_ZOOM, &img, 2) != region(FAR_ZOOM, &img, 1));
    assert!(fire.1 > idle.1 - 0.2, "{fire:?} vs {idle:?}");
}

impl Trial {
    /// The diameter of the model's stance in metres and the level the chain picks for it at `px_per_m`.
    fn level_at(&self, px_per_m: f32) -> (f32, u8) {
        let diameter = self
            .chain
            .bounds()
            .expect("a model with bounds")
            .rest_diameter();
        (diameter, self.chain.ideal(diameter * px_per_m))
    }
}

/// The level the figure is drawn at, by the chain of the file (`ModelLods::ideal`, the function the instancer
/// uses) with `lod_px: [60, 30]` of `models.ron`, as every other pack has it. The size is the diameter of the box of the
/// stance (2.38 m for this file; until WP11.13c that of all poses of all clips, 4.32 m, a level finer) times the pixels
/// a metre. The rifle is in levels 0 and 1; level 2 has none and starts under 12.6 px a metre, a figure about 22 px tall.
#[test]
fn the_switch_sizes_keep_the_rifle_from_the_start_zoom_to_a_far_zoom() {
    let t = trial();
    assert_eq!(t.chain.switch_px(), &[60.0, 30.0]);
    let (diameter, _) = t.level_at(1.0);
    assert!((diameter - 2.38).abs() < 0.03, "{diameter}");
    assert_eq!(t.level_at(64.0).1, 0, "close up: the full figure");
    assert_eq!(
        t.level_at(19.2).1,
        1,
        "the game's start zoom on 1280x720: the rifle box"
    );
    assert_eq!(t.level_at(13.0).1, 1);
    assert_eq!(t.level_at(11.0).1, 2, "far zoom: no rifle");
}

#[test]
fn from_the_game_camera_at_its_start_zoom() {
    let (img, px_per_m, shape) = game_picture(NOW);
    // The whole 1280 x 720 frame is mostly black: the file is the middle strip with the five units, 3x.
    let (x0, y0, w, h) = (440, 310, 400, 70);
    let mut strip = Vec::new();
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            strip.extend_from_slice(&img.pixel(x, y));
        }
    }
    save(
        &format!("game_camera_tick{}_{NOW:.2}s.png", tick_of(NOW)),
        &Rgba8::new(w, h, strip),
        3,
    );
    let t = trial();
    assert_eq!(shape, t.shape);
    let (diameter, level) = t.level_at(px_per_m);
    eprintln!(
        "game camera: {px_per_m:.1} px a metre, figure diameter {:.0} px, level {level}",
        diameter * px_per_m
    );
    let lit = (0..img.height)
        .flat_map(|y| (0..img.width).map(move |x| (x, y)))
        .filter(|&(x, y)| img.pixel(x, y)[..3].iter().any(|&c| c > 6))
        .count();
    assert!(lit > 300, "{lit}");
    // Whatever the level is at the start zoom, it has the rifle (levels 0 and 1; level 2 has none).
    assert!(level <= 1, "level {level} at {px_per_m:.1} px a metre");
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
    save(
        &format!("close_tick{}_{:.2}s.png", tick_of(NOW + 0.25), NOW + 0.25),
        &later,
        1,
    );
}
