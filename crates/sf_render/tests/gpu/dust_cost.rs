//! What the ground dust costs the GPU (WP11.11p fix round, a measurement, not a test that can fail): the scene
//! pass of a 1920 x 1080 picture at the game's nearest zoom (MSAA 4, as shipped) over level ground, with and
//! without the dust of a column, alternating, four pairs of 120 frames each (the renderer's own timestamps,
//! [`Renderer::enable_gpu_timing`]). Two cases (look-v2 plan section 6: 0.1 ms typical, 0.5 ms worst):
//!
//! * **worst**: 40 tracked vehicles at full speed on loose earth (`ore`, amount 1, the biggest and longest-lived
//!   puff), all on the screen: the dust fills its 40 % of the pool (1,638 discs).
//! * **typical**: 20 tracked vehicles at full speed on the road (amount 0.7).
//!
//! The dust is made by the pool the game uses (`ParticlePool::spawn_ground`, `update`, `emit_ground`) with the
//! shipped numbers of `effects.ron`; the sources are laid out here (the game's `FxPlayer::dust_trails` lives in
//! sf_game): two per vehicle, the shipped rate, kick and wind, the pool's share kept as the game keeps it. Needs a
//! real GPU with timestamp queries; without, it says so and returns. Relative timings only (PLAN section 13):
//!
//! `cargo test --release -p sf_render --test gpu -- dust_cost --ignored --nocapture`

use glam::Vec3;
use sf_data::effects::Effects;
use sf_data::map::Map;
use sf_render::effects::{Burst, BurstDef};
use sf_render::terrain_look::TerrainLooks;
use sf_render::{EffectInstance, EmitView, GpuOptions, ParticlePool, Renderer};

const W: u32 = 1920;
const H: u32 = 1080;
const FRAMES: usize = 120;
const WARM_UP: usize = 20;
const PAIRS: usize = 4;

/// The test map, every height 0.
fn flat_map() -> Map {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64");
    let map = Map::load(&dir).expect("committed test map loads");
    Map::from_parts(
        map.width(),
        map.height(),
        map.height_scale(),
        map.materials().to_vec(),
        vec![0; map.heights().len()],
        map.cells().to_vec(),
    )
    .expect("flat copy")
}

/// The discs of `vehicles` tracked vehicles driving east at full speed on `terrain`, in rows round `centre`,
/// after six seconds of it at 60 frames a second: the pool's ground dust as the game would draw it this frame,
/// and how many are alive.
fn column_dust(
    terrain: &str,
    vehicles: usize,
    centre: Vec3,
    view: &EmitView<'_>,
) -> (Vec<EffectInstance>, usize) {
    let effects = Effects::embedded();
    let d = &effects.dust;
    let ground = &d.by_terrain[terrain];
    let colour = d
        .puff_colour(terrain, TerrainLooks::embedded().look_for(terrain).color)
        .expect("the ground has dust");
    let def = BurstDef {
        life_s: ground.life_s,
        size_m: ground.size_m,
        colour,
        ..BurstDef::from(&effects.effects[&d.effect])
    };
    let mut pool = ParticlePool::new(&effects.limits);
    let share = pool.capacity() * d.pool_percent as usize / 100;
    // Rows of eight, 5 m apart across and 7 m along: a column abreast that fits the nearest zoom.
    let length = 6.5_f32;
    let sources: Vec<[f32; 3]> = (0..vehicles)
        .flat_map(|i| {
            let (col, row) = ((i % 8) as f32 - 3.5, (i / 8) as f32 - 2.0);
            let (x, z) = (centre.x + row * 7.0, centre.z + col * 5.0);
            [-1.0_f32, 1.0].map(|side| {
                [
                    x - d.rear_share * length,
                    centre.y + d.lift_m,
                    z + side * d.gauge_share * length,
                ]
            })
        })
        .collect();
    let rate = d.per_second_at_full * ground.amount * d.classes["tracked"];
    let dt = 1.0 / 60.0;
    let mut owed = vec![0.0_f32; sources.len()];
    for _ in 0..(6 * 60) {
        for (s, due) in sources.iter().zip(owed.iter_mut()) {
            *due += rate * dt;
            let n = due.floor() as u32;
            *due -= n as f32;
            if n == 0 || pool.len() > share {
                continue;
            }
            pool.spawn_ground(
                &Burst {
                    position: *s,
                    radius_m: d.radius_m,
                    count: n,
                    def,
                    flash: false,
                },
                [-d.kick_mps + d.wind_mps.0, 0.0, d.wind_mps.1],
            );
        }
        pool.update(dt);
    }
    let mut discs = Vec::new();
    pool.emit_ground(view, d.max_px, [1.0; 3], &mut discs);
    (discs, pool.ground_len())
}

/// Mean scene-pass ms of the frames after the warm-up.
fn scene_ms(r: &mut Renderer) -> f64 {
    let mut scene = Vec::new();
    for i in 0..(FRAMES + WARM_UP) {
        r.set_gpu_frame_tag(i as u64);
        r.render().unwrap();
        for (tag, t) in r.take_gpu_pass_times() {
            if tag as usize >= WARM_UP {
                scene.push(t.scene_ms);
            }
        }
    }
    for _ in 0..8 {
        r.render().unwrap();
        for (tag, t) in r.take_gpu_pass_times() {
            if tag as usize >= WARM_UP {
                scene.push(t.scene_ms);
            }
        }
    }
    scene.iter().sum::<f64>() / scene.len().max(1) as f64
}

#[test]
#[ignore = "a measurement, run by hand"]
fn what_the_ground_dust_costs() {
    let Ok(mut r) = Renderer::headless(W, H, &GpuOptions::test_hardware()) else {
        println!("no hardware adapter: nothing measured");
        return;
    };
    if !r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: nothing measured");
        return;
    }
    println!("adapter: {:?}", r.gpu().adapter.get_info());
    r.set_msaa(4);
    let map = flat_map();
    r.set_terrain(&map);
    let cfg = sf_render::CameraConfig {
        map_size: sf_render::camera::DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..sf_render::CameraConfig::default()
    };
    let mut c = sf_render::Camera::new(cfg, W, H);
    c.set_zoom(0.0);
    c.set_focus(sf_render::camera::DVec2::new(32.0, 32.0));
    let vp = c.view_proj();
    r.set_view_proj(vp);
    let effects = Effects::embedded();
    let view = EmitView {
        view_proj: vp,
        focal_px: 0.5 * H as f32 / (0.5 * sf_render::CameraConfig::default().fov_y as f32).tan(),
        viewport: [W as f32, H as f32],
        model_weight: 1.0,
        icon_px: 24.0,
        limits: &effects.limits,
    };
    let centre = Vec3::new(32.0, 0.0, 32.0);
    let eye = sf_render::surface::eye_from_view_proj(vp);
    let sin_pitch = (eye.y - centre.y) / (eye - centre).length();
    println!(
        "{W}x{H}, MSAA 4, zoom 0, {FRAMES} frames after {WARM_UP} warm-up, scene pass ms, off/on alternating"
    );
    for (name, terrain, vehicles) in [("worst", "ore", 40), ("typical", "road", 20)] {
        let (discs, alive) = column_dust(terrain, vehicles, centre, &view);
        // The screen area of the discs (an ellipse of the disc's width times the sine of the pitch).
        let area: f64 = discs
            .iter()
            .map(|i| {
                let clip = vp * Vec3::from(i.position).extend(1.0);
                let px = f64::from(i.size_px * view.focal_px / clip.w);
                std::f64::consts::PI * 0.25 * px * px * f64::from(sin_pitch)
            })
            .sum();
        println!(
            "{name}: {vehicles} vehicles on {terrain}, {alive} discs alive, {} drawn, {:.1} screens of disc area",
            discs.len(),
            area / f64::from(W * H)
        );
        let (mut off, mut on) = (Vec::new(), Vec::new());
        for _ in 0..PAIRS {
            r.set_ground_effects(&[]);
            off.push(scene_ms(&mut r));
            r.set_ground_effects(&discs);
            on.push(scene_ms(&mut r));
        }
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        println!(
            "  off {:?}\n  on  {:?}\n  on - off {:.3} ms",
            off.iter().map(|v| format!("{v:.3}")).collect::<Vec<_>>(),
            on.iter().map(|v| format!("{v:.3}")).collect::<Vec<_>>(),
            mean(&on) - mean(&off)
        );
    }
}
