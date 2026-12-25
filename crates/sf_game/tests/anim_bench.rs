//! What unit animation costs (WP11.7e-2): 200 units in four scenes, through the functions the game
//! calls every tick and every frame. A measurement, not a test that can fail:
//!
//! * `skinned`: the trial rig, mixed states (a third walking, 10 firing every 20 ticks, about 8
//!   units lying dying at any time), `AnimBook::feed` and the animation clock;
//! * `rifleman`: the same scene with the painted rifleman of set v6 (WP11.13c, 17 joints, 191 rows): what
//!   a crowd of the shipped game pays;
//! * `rigid, update_tick only`: a rigid infantry model whose per-tick hand-over is the one of before
//!   this WP (`update_tick`, no `on_fire`, no clock);
//! * `rigid default`: the same rigid model on the path the game takes now with no skinned model
//!   (`AnimBook::feed_deaths`, `on_fire`, no clock): what every default game pays.
//!
//! Only the tick row compares old and new code. Both rigid scenes run this WP's `build_frame` and
//! `upload_units` per frame (the pre-WP per-frame code is not measured here), so the gap between
//! their frame rows is the noise of the shared container, not a cost of this WP.
//!
//! `xvfb-run -a cargo test --release -p sf_game --test anim_bench -- --ignored --nocapture`
//!
//! Per tick: the hand-over of the motions. Per frame: `on_fire`, `Instancer::build_frame` (the clip
//! and time of every instance included) and `Renderer::upload_units` (the animation buffer
//! included, the models of the pack uploaded before), then the draw counts. The scenes alternate in five rounds; the table prints the mean
//! and the min..max of the rounds per row.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use sf_data::anim_look::AnimLook;
use sf_data::shadow_look::ShadowLook;
use sf_game::anim_book::{AnimBook, DeathNote};
use sf_game::fx_events::{FxEvent, FxKind};
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::glb::{self, LoadedPack};
use sf_render::{
    Blend, Camera, CameraConfig, FrameView, Frustum, GpuOptions, Instancer, Motion, Renderer,
    Style, UnitId,
};

const N: u32 = 200;
const W: u32 = 640;
const H: u32 = 360;
const TICKS: u32 = 400;
const FRAMES_PER_TICK: u32 = 3;
const TICK: f64 = 0.05;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn pack(name: &str) -> LoadedPack {
    let config = std::fs::read_to_string(assets().join(glb::MODELS_CONFIG)).unwrap();
    glb::load_pack(&config, name, &assets()).expect("the pack loads")
}

/// The units that are destroyed at `tick` (absent for that tick): two every 25 ticks, so about 8 lie
/// dying at a time in the skinned scene (a death clip is 1.2 s and a corpse holds 4 s).
fn killed(n: u32, tick: u32) -> bool {
    tick.is_multiple_of(25) && n % 100 == (tick / 25) % 100
}

/// 200 units on a 20 x 10 grid, 2 m apart; a third walk along x by 0.1 m a tick; the killed ones are
/// absent for the tick.
fn motions(shape: u16, tick: u32) -> Vec<Motion> {
    (0..N)
        .filter(|&n| !killed(n, tick))
        .map(|n| {
            let (col, row) = ((n % 20) as f32, (n / 20) as f32);
            let walks = n % 3 == 0;
            let x = 40.0 + col * 2.0 + if walks { tick as f32 * 0.1 } else { 0.0 };
            let at = |x: f32| Vec2::new(metres_to_cells(x), metres_to_cells(40.0 + row * 2.0));
            let prev = if walks { x - 0.1 } else { x };
            Motion::from_fixed(shape, 0, at(prev), at(x), Facing::new(0), Facing::new(0))
                .with_id(UnitId::from_parts(n, 0))
        })
        .collect()
}

fn deaths(tick: u32) -> Vec<DeathNote> {
    (0..N)
        .filter(|&n| killed(n, tick))
        .map(|n| DeathNote {
            index: n,
            generation: 0,
            wreck: false,
            structure: false,
        })
        .collect()
}

fn renderer() -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|_| Renderer::headless(W, H, &GpuOptions::test_hardware()))
        .expect("an adapter");
    r.set_scene(&[]);
    r
}

#[derive(Clone, Copy, PartialEq)]
enum Scene {
    Skinned,
    Rifleman,
    RigidOld,
    RigidDefault,
}

impl Scene {
    fn label(self) -> &'static str {
        match self {
            Scene::Skinned => "skinned      ",
            Scene::Rifleman => "rifleman     ",
            Scene::RigidOld => "rigid, tick  ",
            Scene::RigidDefault => "rigid default",
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Times {
    tick: Duration,
    fire: Duration,
    build: Duration,
    upload: Duration,
    frames: u32,
    stats: Option<sf_render::renderer::DrawStats>,
    dying_peak: usize,
}

fn run(scene: Scene) -> Times {
    let (pack, shape) = match scene {
        Scene::Skinned => (pack("anim_trial"), 0),
        Scene::Rifleman => {
            let pack = pack("set_v6");
            let at = pack
                .models
                .iter()
                .position(|m| m.name == "meridian_rifleman")
                .expect("the rifleman is in the pack");
            (pack, at as u16)
        }
        // The rigid infantry model of set v3 (`meridian_rifleman.glb`, the second of the pack).
        Scene::RigidOld | Scene::RigidDefault => (pack("set_v3"), 1),
    };
    let style = pack.style(&Style::embedded()).unwrap();
    let mut inst = Instancer::new(Style::embedded(), (256.0, 256.0));
    inst.set_style_and_models(style, pack.set);
    inst.set_height_range(0.0, 30.0);
    let mut shadows = ShadowLook::embedded();
    shadows.enabled = true;
    inst.set_shadow_look(shadows);
    let mut book = AnimBook::new(AnimLook::embedded(), TICK);
    let mut r = renderer();
    let cfg = CameraConfig {
        map_size: sf_render::glam::DVec2::new(256.0, 256.0),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, W, H);
    cam.set_zoom(0.3);
    cam.set_focus(sf_render::glam::DVec2::new(60.0, 50.0));
    r.set_view_proj(cam.view_proj());
    let frustum = Frustum::from_view_proj(cam.view_proj());
    // Ten shooters, each at the place its unit stands (the book matches the shot to the unit).
    let shots = |tick: u32| -> Vec<FxEvent> {
        (0..10)
            .map(|k| {
                let n = k * 7 + 1;
                let (col, row) = ((n % 20) as f32, (n / 20) as f32);
                let walks = n % 3 == 0;
                let x = 40.0 + col * 2.0 + if walks { tick as f32 * 0.1 } else { 0.0 };
                FxEvent {
                    kind: FxKind::Fire { slot: 0 },
                    shooter: n,
                    pos: [x, 40.0 + row * 2.0],
                    ..FxEvent::default()
                }
            })
            .collect()
    };
    // The first upload also sends every model of the pack to the graphics card (seconds for the whole set v6 on a
    // software adapter). That is loading, once a game, and no part of a frame.
    let began = Instant::now();
    r.upload_units(&inst);
    println!(
        "{}: models loaded in {:.0} ms",
        scene.label(),
        began.elapsed().as_secs_f64() * 1e3
    );
    let mut t = Times::default();
    for tick in 1..=TICKS {
        let list = motions(shape, tick);
        let clock = book.clock_at(u64::from(tick), 0.0);
        let began = Instant::now();
        match scene {
            Scene::Skinned | Scene::Rifleman => {
                book.feed(&mut inst, list, &deaths(tick), clock);
            }
            // The per-tick hand-over of before this WP (the frame code below is this WP's).
            Scene::RigidOld => inst.update_tick(list),
            // The path the game takes now with no skinned model (no deaths are read).
            Scene::RigidDefault => book.feed_deaths(&mut inst, list, &[], clock),
        }
        t.tick += began.elapsed();
        t.dying_peak = t.dying_peak.max(book.dying_count());
        for f in 0..FRAMES_PER_TICK {
            let alpha = f as f32 / FRAMES_PER_TICK as f32;
            let now = book.clock_at(u64::from(tick), alpha);
            let fired = if scene != Scene::RigidOld && tick % 20 == 0 && f == 0 {
                shots(tick)
            } else {
                Vec::new()
            };
            let began = Instant::now();
            if scene != Scene::RigidOld {
                book.on_fire(&fired, now);
            }
            t.fire += began.elapsed();
            let began = Instant::now();
            let view = FrameView::models_only(&frustum, alpha);
            // As the runner builds its view: the clock only with a skinned model in the game.
            let view = if book.active() {
                view.with_anim_clock(&book, now)
            } else {
                view
            };
            inst.build_frame(
                &FrameView {
                    blend: Blend::MODELS,
                    ..view
                },
                |_, _| 0.0,
            );
            t.build += began.elapsed();
            let began = Instant::now();
            r.upload_units(&inst);
            t.upload += began.elapsed();
            t.frames += 1;
        }
    }
    r.render_to_image().unwrap();
    t.stats = Some(r.draw_stats());
    t
}

#[test]
#[ignore = "a measurement, run by hand in release"]
fn what_unit_animation_costs() {
    let us = |d: Duration, n: u32| d.as_secs_f64() * 1e6 / f64::from(n);
    let scenes = [
        Scene::Skinned,
        Scene::Rifleman,
        Scene::RigidOld,
        Scene::RigidDefault,
    ];
    for s in scenes {
        run(s);
    }
    // Per scene: the rounds' values of tick, on_fire, build_frame, upload (microseconds).
    let mut rows: Vec<Vec<[f64; 4]>> = vec![Vec::new(); scenes.len()];
    for round in 0..5 {
        for (k, &scene) in scenes.iter().enumerate() {
            let t = run(scene);
            let s = t.stats.unwrap();
            let row = [
                us(t.tick, TICKS),
                us(t.fire, t.frames),
                us(t.build, t.frames),
                us(t.upload, t.frames),
            ];
            println!(
                "round {round} {}: tick {:.1} us, on_fire {:.2} us, build_frame {:.1} us, upload {:.1} us \
                 | draws {} instances {} skinned {} dying peak {}",
                scene.label(),
                row[0],
                row[1],
                row[2],
                row[3],
                s.dynamic_draw_calls,
                s.dynamic_instances,
                s.skinned_instances,
                t.dying_peak
            );
            rows[k].push(row);
        }
    }
    println!("N = {N}, five alternating rounds, mean (min..max) in us:");
    for (k, &scene) in scenes.iter().enumerate() {
        let cell = |c: usize| {
            let v: Vec<f64> = rows[k].iter().map(|r| r[c]).collect();
            let mean = v.iter().sum::<f64>() / v.len() as f64;
            let lo = v.iter().copied().fold(f64::MAX, f64::min);
            let hi = v.iter().copied().fold(f64::MIN, f64::max);
            format!("{mean:.2} ({lo:.2}..{hi:.2})")
        };
        println!(
            "{}: tick {} | on_fire {} | build_frame {} | upload {}",
            scene.label(),
            cell(0),
            cell(1),
            cell(2),
            cell(3)
        );
    }
}
