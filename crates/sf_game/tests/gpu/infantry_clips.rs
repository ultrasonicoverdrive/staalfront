//! The clips of the painted riflemen (WP11.13c) as strips: a moving thing is judged on a row of moments, not on a still.
//! For both factions and each of the four clips a strip from the side, close up (level of detail 0) and from the game's
//! own camera at its start zoom (level 1), through the shipped look of the role, the book of the run (`new_book`) and the
//! real renderer. The walker walks at the speed the simulation gives him and the picture goes with him, so the marks on
//! the ground (every half metre) go back under him: a boot that is down stays on its mark.
//!
//! Ignored: it writes pictures and checks only that the clip moves and which level it is seen at.
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_game --test gpu -- infantry_clips:: --ignored` (`docs/screenshots/wp11.13c/`).

use std::path::PathBuf;

use sf_data::shadow_look::ShadowLook;
use sf_data::units::{Faction, UnitDefs};
use sf_game::anim_book::{AnimBook, DeathNote, new_book};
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
/// The tick of the shot and of the death; the ticks before it bring the man into his state.
const EVENT: u32 = 8;
/// Where he starts, metres.
const START: (f32, f32) = (20.0, 20.0);

/// A clip and the seconds after the tick [`EVENT`] its strip shows.
#[derive(Clone, Copy, PartialEq)]
enum Clip {
    Idle,
    Walk,
    Fire,
    Die,
}

const CLIPS: [(Clip, &str, &[f64]); 4] = [
    (
        Clip::Idle,
        "idle",
        &[0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5],
    ),
    // Eighths of the cycle.
    (
        Clip::Walk,
        "walk",
        &[0.0, 0.075, 0.15, 0.225, 0.3, 0.375, 0.45, 0.525],
    ),
    // Frames 0, 1, 2, 4, 8 and 12 of the clip.
    (
        Clip::Fire,
        "fire",
        &[0.0, 1.0 / 30.0, 2.0 / 30.0, 4.0 / 30.0, 8.0 / 30.0, 0.399],
    ),
    (
        Clip::Die,
        "die",
        &[0.0, 0.13, 0.3, 0.48, 0.7, 0.85, 1.0, 1.2],
    ),
];

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// The scene of the shipped game with one rifleman.
struct Scene {
    inst: Instancer,
    book: AnimBook,
    shape: u8,
    chain: ModelLods,
    /// Metres he walks in a tick.
    step: f32,
}

fn scene(faction: Faction) -> Scene {
    let defs = UnitDefs::embedded();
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
    let kind = defs.kind_of("rifleman").unwrap();
    let shape = roster.shape_for(Kind(kind), Some(faction)).unwrap();
    let chain = set.model(shape).clone();
    let mut inst = Instancer::new(placeholders, (256.0, 256.0));
    inst.set_style_and_models(style, set);
    inst.set_height_range(0.0, 30.0);
    let mut shadows = ShadowLook::embedded();
    shadows.enabled = false;
    inst.set_shadow_look(shadows);
    let sim = defs.sim_units().iter().find(|u| u.kind == kind).unwrap();
    Scene {
        inst,
        book: new_book(Some(&roster), TICK),
        shape,
        chain,
        step: cells_to_metres(sim.speed_per_tick),
    }
}

/// Where he is at a tick, metres along x.
fn x_at(clip: Clip, step: f32, tick: f32) -> f32 {
    START.0 + if clip == Clip::Walk { step * tick } else { 0.0 }
}

/// Play the ticks up to the moment `after` seconds past the event and give the fraction of the last tick that is shown.
/// Fed as the runner feeds: the motion of a tick goes from the place before it to the place after it.
fn play(s: &mut Scene, clip: Clip, after: f64) -> (u32, f32) {
    // A moment `at` ticks after the start lies in tick `ceil(at)`.
    let at = f64::from(EVENT) + after / TICK;
    let last = (at.floor() as u32) + 1;
    let alpha = (at - at.floor()) as f32;
    let dead = |tick: u32| clip == Clip::Die && tick > EVENT;
    for tick in 1..=last {
        let place = |t: u32| {
            Vec2::new(
                metres_to_cells(x_at(clip, s.step, t as f32)),
                metres_to_cells(START.1),
            )
        };
        let man = Motion::from_fixed(
            s.shape,
            0,
            place(tick - 1),
            place(tick),
            Facing::new(0),
            Facing::new(0),
        )
        .with_id(UnitId::from_parts(1, 0));
        let gone = DeathNote {
            index: 1,
            generation: 0,
            wreck: false,
            structure: false,
        };
        let notes = if clip == Clip::Die && tick == EVENT + 1 {
            vec![gone]
        } else {
            Vec::new()
        };
        let clock = s.book.clock_at(u64::from(tick), 0.0);
        let list = if dead(tick) { Vec::new() } else { vec![man] };
        s.book.feed(&mut s.inst, list, &notes, clock);
        if clip == Clip::Fire && tick == EVENT + 1 {
            let shot = FxEvent {
                tick: 0,
                kind: FxKind::Fire { slot: 0 },
                shooter: 1,
                pos: [START.0, START.1],
                ..FxEvent::default()
            };
            s.book.on_fire(&[shot], clock);
        }
    }
    (last, alpha)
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
    r.set_background([86, 92, 62]);
    r
}

/// The marks on the ground that lie in the picture: a dark tick every half metre, 0.25 m deep, beside the man.
fn mark(img: &mut Rgba8, vp: Mat4, near: f32) {
    let (w, h) = (img.width as f32, img.height as f32);
    let first = ((near - 2.0) * 2.0).floor() as i32;
    for k in first..first + 9 {
        for along in 0..60 {
            let p = Vec3::new(k as f32 * 0.5, 0.0, START.1 + 0.25 + along as f32 / 240.0);
            let c = vp.project_point3(p);
            let (x, y) = ((c.x + 1.0) * 0.5 * w, (1.0 - c.y) * 0.5 * h);
            if (0.0..w).contains(&x) && (0.0..h).contains(&y) {
                let at = (y as usize * img.width as usize + x as usize) * 4;
                img.pixels[at..at + 3].copy_from_slice(&[30, 30, 24]);
            }
        }
    }
}

/// One moment of a clip, `w` by `h` pixels round the man, and the level of detail the chain picks at that size.
fn moment(faction: Faction, clip: Clip, after: f64, close: bool) -> (Rgba8, u8) {
    let mut s = scene(faction);
    let (last, alpha) = play(&mut s, clip, after);
    let x = x_at(clip, s.step, last as f32 - 1.0 + alpha);
    let (vp, eye, size, px_per_m) = if close {
        // From his right side, a little from above, 64 pixels a metre.
        let (size, px) = ((160u32, 160u32), 64.0);
        let to = Vec3::new(x, 0.95, START.1);
        let from = to + Vec3::new(0.0, 12.0, 60.0);
        let (hw, hh) = (size.0 as f32 / px / 2.0, size.1 as f32 / px / 2.0);
        let view = glam::camera::rh::view::look_at_mat4(from, to, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::orthographic(-hw, hw, -hh, hh, 0.1, 200.0);
        let eye = EyeView {
            eye: from,
            focal_px: px * from.distance(to),
        };
        (proj * view, eye, size, px)
    } else {
        let size = (1280u32, 720u32);
        let mut cam = Camera::new(CameraConfig::default(), size.0, size.1);
        cam.set_focus(DVec2::new(f64::from(x), f64::from(START.1)));
        let vp = cam.view_proj();
        let eye = EyeView::from_view_proj(vp, size.1 as f32);
        (vp, eye, size, eye.focal_px / cam.distance() as f32)
    };
    let clock = s.book.clock_at(u64::from(last), alpha);
    let frustum = Frustum::from_view_proj(vp);
    let view =
        FrameView::new(&frustum, alpha, eye, Blend::MODELS, 1.0).with_anim_clock(&s.book, clock);
    s.inst.build_frame(&view, |_, _| 0.0);
    let mut r = renderer(size.0, size.1);
    r.set_view_proj(vp);
    r.upload_units(&s.inst);
    let mut img = r.render_to_image().expect("renders");
    let diameter = s.chain.bounds().expect("bounds").diameter();
    let level = s.chain.ideal(diameter * px_per_m);
    if close {
        mark(&mut img, vp, x);
        return (img, level);
    }
    // The middle of the game's picture, enlarged four times.
    let (w, h, scale) = (64u32, 56u32, 4u32);
    let (x0, y0) = ((size.0 - w) / 2, (size.1 - h) / 2 - 8);
    let mut px = Vec::with_capacity((w * h * scale * scale * 4) as usize);
    for y in 0..h * scale {
        for x in 0..w * scale {
            px.extend_from_slice(&img.pixel(x0 + x / scale, y0 + y / scale));
        }
    }
    (Rgba8::new(w * scale, h * scale, px), level)
}

/// The moments side by side, two pixels apart.
fn strip(frames: &[Rgba8]) -> Rgba8 {
    let (w, h) = (frames[0].width, frames[0].height);
    let total = (w + 2) * frames.len() as u32 - 2;
    let mut px = Vec::with_capacity((total * h * 4) as usize);
    for y in 0..h {
        for (i, f) in frames.iter().enumerate() {
            if i > 0 {
                px.extend_from_slice(&[0, 0, 0, 255, 0, 0, 0, 255]);
            }
            for x in 0..w {
                px.extend_from_slice(&f.pixel(x, y));
            }
        }
    }
    Rgba8::new(total, h, px)
}

#[test]
#[ignore = "writes the strips of docs/screenshots/wp11.13c, run by hand"]
fn the_clips_of_both_riflemen_as_strips() {
    for (faction, who) in [(Faction::Meridian, "meridian"), (Faction::Veyran, "veyran")] {
        for (clip, name, moments) in CLIPS {
            for (close, from) in [(true, "side"), (false, "game_camera")] {
                let shots: Vec<(Rgba8, u8)> = moments
                    .iter()
                    .map(|t| moment(faction, clip, *t, close))
                    .collect();
                // Level 0 close up; level 1 at the start zoom, whatever the box of the model has grown to.
                for (_, level) in &shots {
                    assert_eq!(*level, u8::from(!close), "{who} {name} {from}");
                }
                let frames: Vec<Rgba8> = shots.into_iter().map(|s| s.0).collect();
                for (i, pair) in frames.windows(2).enumerate() {
                    assert!(
                        pair[0].pixels != pair[1].pixels,
                        "{who} {name} {from}: moments {i} and {} are the same picture",
                        i + 1
                    );
                }
                if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
                    let dir = PathBuf::from(dir);
                    std::fs::create_dir_all(&dir).expect("shot directory");
                    image::write_png(
                        &dir.join(format!("{who}_{name}_{from}.png")),
                        &strip(&frames),
                    )
                    .expect("save shot");
                }
            }
        }
    }
}
