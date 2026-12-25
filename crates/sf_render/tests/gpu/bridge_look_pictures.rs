//! Join J3b picture: painted v6 vehicles of both factions on the generated bridge deck of
//! `assets/maps/bridge`, drawn by the engine's own renderer offscreen with the shipped `day` and
//! `overcast` light presets and their grades. Ignored unless asked, because it only writes pictures:
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test bridge_look_pictures -- --ignored`
//!
//! It writes `bridge_day.png` and `bridge_overcast.png`. No sun shadow and no occlusion: the light
//! and the grade alone, as `tests/terrain_readability.rs` measures them.

use std::path::PathBuf;

use sf_data::grade_look::GradeLook;
use sf_data::light_look::LightLook;
use sf_data::map::Map;
use sf_math::render_bridge::{METRES_PER_CELL, metres_to_cells};
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::glb::{self, AxisConvention};
use sf_render::scene::Lighting;
use sf_render::{
    Camera, CameraConfig, Frustum, GpuOptions, Instancer, Motion, Renderer, Style, UnitId,
};

const W: u32 = 960;
const H: u32 = 540;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn vehicles_of_both_factions_on_the_bridge() {
    let dir = PathBuf::from(
        std::env::var_os("SF_SAVE_SHOTS").expect("set SF_SAVE_SHOTS to the output folder"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let map = Map::load(&assets().join("maps/bridge")).expect("bridge map");
    // (model, player): player 0 is Meridian, 1 is Veyran.
    let units = [
        ("meridian_light_tank", 0u8),
        ("meridian_harvester", 0),
        ("meridian_amphibious_transport", 0),
        ("veyran_light_tank", 1),
        ("veyran_harvester", 1),
        ("veyran_heavy_tank", 1),
    ];
    let models: Vec<_> = units
        .iter()
        .map(|(s, _)| {
            glb::load_glb_file(
                &assets().join(format!("set_v6/{s}.glb")),
                &AxisConvention::ENGINE,
            )
            .unwrap()
        })
        .collect();
    let set = glb::model_set(&models, &[60.0, 30.0]).unwrap();
    // The bridge: x 44..49, rows 31..33. Meridian on the north lane, Veyran on the south lane.
    let cell = METRES_PER_CELL;
    let at = |i: usize| -> (f32, f32) {
        let lane = if i < 3 { 31.5 } else { 33.5 };
        (44.6 + 1.9 * (i % 3) as f32, lane)
    };
    let lights = LightLook::embedded();
    let grades = GradeLook::embedded();
    for name in ["day", "overcast"] {
        let preset = lights.preset(name).unwrap();
        let mut r = Renderer::headless(W, H, &GpuOptions::software())
            .or_else(|_| Renderer::headless(W, H, &GpuOptions::test_hardware()))
            .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
        r.set_scene(&[]);
        r.set_terrain(&map);
        r.set_lighting(Lighting::from_params(&preset.light));
        r.set_grade(*grades.preset(&preset.grade).unwrap());
        let mut inst = Instancer::new(Style::embedded(), (map.width() as f32, map.height() as f32));
        inst.set_models(set.clone());
        let motions: Vec<Motion> = units
            .iter()
            .enumerate()
            .map(|(i, (_, player))| {
                let (x, y) = at(i);
                let p = Vec2::new(metres_to_cells(x * cell), metres_to_cells(y * cell));
                Motion::from_fixed(i as u16, *player, p, p, Facing::new(64), Facing::new(64))
                    .with_id(UnitId::from_parts(i as u32 + 1, 0))
            })
            .collect();
        inst.update_tick(motions);
        let cfg = CameraConfig {
            map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
            far_margin: 0.25,
            ..CameraConfig::default()
        };
        let mut cam = Camera::new(cfg, W, H);
        cam.set_zoom(0.15);
        cam.set_focus(DVec2::new(f64::from(46.5 * cell), f64::from(32.5 * cell)));
        r.set_view_proj(cam.view_proj());
        inst.build(&Frustum::from_view_proj(cam.view_proj()), 0.0, |x, z| {
            map.height_at(x, z)
        });
        r.upload_units(&inst);
        let img = r.render_to_image().expect("render");
        sf_render::image::write_png(&dir.join(format!("bridge_{name}.png")), &img).unwrap();
    }
}
