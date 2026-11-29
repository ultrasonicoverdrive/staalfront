//! What unit animation costs (WP11.7e-2): 200 units of the skinned trial rig in mixed states (a third
//! walking, a few firing, the rest standing) against the same 200 units drawn with a rigid infantry
//! model, through the functions the game calls every tick and every frame. A measurement, not a
//! test that can fail:
//!
//! `xvfb-run -a cargo test --release -p sf_game --test anim_bench -- --ignored --nocapture`
//!
//! Per tick: `AnimBook::feed` (the state mapping and the hand-over to the instancer) against
//! `Instancer::update_tick` alone. Per frame: `AnimBook::on_fire`, `Instancer::build_frame` (the
//! clip and time of every instance included) and `Renderer::upload_units` (the animation buffer
//! included), then the draw counts of the renderer. The two scenes alternate in five rounds.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use sf_data::anim_look::AnimLook;
use sf_data::shadow_look::ShadowLook;
use sf_game::anim_book::AnimBook;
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

/// 200 units on a 20 x 10 grid, 2 m apart; unit `n` moves along x by `step` over a tick when `walks`.
fn motions(shape: u8, tick: u32) -> Vec<Motion> {
    (0..N)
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

fn renderer() -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|_| {
            Renderer::headless(
                W,
                H,
                &GpuOptions {
                    backends: sf_render::wgpu::Backends::PRIMARY,
                    ..GpuOptions::default()
                },
            )
        })
        .expect("an adapter");
    r.set_scene(&[]);
    r
}

#[derive(Default)]
struct Times {
    tick: Duration,
    fire: Duration,
    build: Duration,
    upload: Duration,
    frames: u32,
    stats: Option<sf_render::renderer::DrawStats>,
}

fn run(skinned: bool) -> Times {
    let (pack, shape) = if skinned {
        (pack("anim_trial"), 0)
    } else {
        // The rigid infantry model of set v3 (`meridian_rifleman.glb`, the second of the pack).
        (pack("set_v3"), 1)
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
    let shots: Vec<FxEvent> = (0..10)
        .map(|n| FxEvent {
            kind: FxKind::Fire { slot: 0 },
            shooter: n * 7 + 1,
            ..FxEvent::default()
        })
        .collect();
    let mut t = Times::default();
    for tick in 1..=TICKS {
        let list = motions(shape, tick);
        let clock = book.clock_at(u64::from(tick), 0.0);
        let began = Instant::now();
        if skinned {
            book.feed(&mut inst, list, &[], clock);
        } else {
            inst.update_tick(list);
        }
        t.tick += began.elapsed();
        for f in 0..FRAMES_PER_TICK {
            let alpha = f as f32 / FRAMES_PER_TICK as f32;
            let now = book.clock_at(u64::from(tick), alpha);
            let began = Instant::now();
            if skinned && tick % 20 == 0 && f == 0 {
                book.on_fire(&shots, now);
            }
            t.fire += began.elapsed();
            let began = Instant::now();
            let view = FrameView::models_only(&frustum, alpha);
            let view = if skinned {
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
    run(true);
    run(false);
    let (mut a_sum, mut b_sum) = (Times::default(), Times::default());
    for round in 0..5 {
        for skinned in [true, false] {
            let t = run(skinned);
            let label = if skinned { "skinned" } else { "rigid  " };
            let s = t.stats.unwrap();
            println!(
                "round {round} {label}: tick {:.1} us, on_fire {:.2} us, build_frame {:.1} us, upload {:.1} us \
                 | draws {} instances {} skinned {}",
                us(t.tick, TICKS),
                us(t.fire, t.frames),
                us(t.build, t.frames),
                us(t.upload, t.frames),
                s.dynamic_draw_calls,
                s.dynamic_instances,
                s.skinned_instances
            );
            let sum = if skinned { &mut a_sum } else { &mut b_sum };
            sum.tick += t.tick;
            sum.fire += t.fire;
            sum.build += t.build;
            sum.upload += t.upload;
            sum.frames += t.frames;
        }
    }
    let per = |t: &Times| {
        (
            us(t.tick, 5 * TICKS),
            us(t.fire, t.frames),
            us(t.build, t.frames),
            us(t.upload, t.frames),
        )
    };
    let (a, b) = (per(&a_sum), per(&b_sum));
    println!(
        "mean of 5 rounds, N = {N}: skinned tick {:.1} / on_fire {:.2} / build_frame {:.1} / upload {:.1} us; \
         rigid tick {:.1} / build_frame {:.1} / upload {:.1} us",
        a.0, a.1, a.2, a.3, b.0, b.2, b.3
    );
}
