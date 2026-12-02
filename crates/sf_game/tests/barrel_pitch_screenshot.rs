//! The raised barrel of the siege artillery (WP11.8b) in a real picture, through the real renderer on a
//! software adapter (Mesa lavapipe / DX12 WARP): the sandbox with the set v5 models, drawn through
//! `runner::motions_of` as the game draws it, and the same tick drawn with every barrel level. The raised
//! muzzle is higher on the screen than the level one, and the picture changes where the raised barrel is.
//! No golden image (the two software drivers differ a little). Set `SF_SAVE_SHOTS=<dir>` to write the
//! two images (`docs/screenshots/wp11.8b/`).
//!
//! Adapter rules as in `build_screenshot.rs`: a software adapter is preferred; on CI (`CI` set) a missing
//! one is a failure, locally any adapter is accepted.

use std::path::PathBuf;
use std::sync::Arc;

use sf_data::map::{Map, generate::generate_cells};
use sf_data::units::UnitDefs;
use sf_data::vehicle_look::VehicleLook;
use sf_game::looks::Looks;
use sf_game::playfield::{make_world, with_buildings, with_combat, with_movement};
use sf_game::population::Population;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_game::runner;
use sf_game::sandbox;
use sf_game::sim_snapshot::SimSnapshot;
use sf_render::camera::DVec2;
use sf_render::glam::Vec3;
use sf_render::image::{self, Rgba8};
use sf_render::model::EyeView;
use sf_render::pick::project_px;
use sf_render::{
    Camera, CameraConfig, FrameView, Frustum, GpuOptions, Ground, Instancer, ModelSet, Motion,
    Renderer, Style, TerrainGround,
};
use sf_sim::{World, WorldConfig};

const W: u32 = 960;
const H: u32 = 540;
const CELLS: u32 = 64;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn icon_set() -> sf_render::IconAtlas {
    let atlas = sf_render::IconAtlas::load(&assets().join("icons"));
    assert!(atlas.warnings().is_empty(), "{:?}", atlas.warnings());
    atlas
}

fn renderer(map: &Map) -> Renderer {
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
    println!("adapter: {}", r.adapter_summary());
    r.set_scene(&[]);
    r.set_terrain(map);
    r.set_icon_atlas(&icon_set());
    r
}

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("shot directory");
        image::write_png(&dir.join(name), img).expect("save shot");
    }
}

/// The sandbox world and the instancer with the shipped roster, as `damage_screenshot.rs` builds them.
fn scene() -> (Map, Arc<TerrainGround>, World, Looks, Instancer) {
    let map = generate_cells(CELLS, CELLS, 1);
    let ground = Arc::new(TerrainGround::new(&map));
    let defs = UnitDefs::embedded();
    let config = WorldConfig::new(1).with_map_size(CELLS, CELLS);
    let world = make_world(config, &map)
        .unwrap()
        .with_units(sf_bridge::unit_table(&defs).unwrap())
        .unwrap();
    let mut world = with_combat(with_movement(with_buildings(world, &defs), &defs), &defs);
    sandbox::schedule(&mut world, &defs);
    for _ in 0..3 {
        world.step();
    }
    let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
    let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
    let roster = Roster::build(&defs, &base, &icon_set(), &assets(), &models_ron, true)
        .expect("the roster builds");
    assert!(roster.warnings.is_empty(), "{:?}", roster.warnings);
    let placeholders = roster.style(&base);
    let pack = roster.pack().expect("the roles use glTF models");
    let style = pack.style_after(&placeholders).unwrap();
    let set = ModelSet::from_style(&placeholders)
        .concat(&pack.set)
        .unwrap();
    let mut instancer = Instancer::new(placeholders, (map.width() as f32, map.height() as f32));
    instancer.set_style_and_models(style, set);
    instancer.set_height_range(ground.min_height() as f32, ground.max_height() as f32);
    let looks = Looks::Roster {
        roster: Box::new(roster),
        crowd: Population::new(None),
    };
    (map, ground, world, looks, instancer)
}

/// Pixels of a `(2 * r + 1)` square around `c` where the two pictures differ clearly.
fn changed_around(a: &Rgba8, b: &Rgba8, c: [f32; 2], r: i64) -> usize {
    let (cx, cy) = (c[0] as i64, c[1] as i64);
    let mut n = 0;
    for y in (cy - r).max(0)..(cy + r + 1).min(i64::from(H)) {
        for x in (cx - r).max(0)..(cx + r + 1).min(i64::from(W)) {
            let (p, q) = (a.pixel(x as u32, y as u32), b.pixel(x as u32, y as u32));
            if p.iter().zip(q.iter()).any(|(s, t)| s.abs_diff(*t) > 24) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn the_siege_artillery_is_drawn_with_its_barrel_raised() {
    let (map, ground, world, looks, mut instancer) = scene();
    let snap = SimSnapshot::capture(&world);
    let gun = *snap
        .views()
        .iter()
        .find(|v| looks.name_of(v) == "siege_artillery")
        .expect("the sandbox has siege artillery");
    let raised: Vec<Motion> = runner::motions_of(&looks, &snap).collect();
    let want = VehicleLook::embedded().pitch_rad("howitzer");
    assert!(
        raised.iter().any(|m| m.barrel_pitch() == want),
        "the motions of the game raise the howitzer"
    );
    let level: Vec<Motion> = raised.iter().map(|m| m.with_barrel_pitch(0.0)).collect();

    let [gx, gz] = sf_math::render_bridge::vec2_cells_to_metres(gun.pos);
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, W, H);
    cam.set_ground(ground.clone());
    cam.set_zoom(ZOOM);
    cam.set_focus(DVec2::new(f64::from(gx), f64::from(gz)));
    let vp = cam.view_proj();
    let blend = sf_render::CameraSettings::embedded()
        .zoom
        .blend(cam.zoom() as f32);
    assert!(blend.model() >= 1.0, "close enough for models");

    let mut r = renderer(&map);
    r.set_view_proj(vp);
    let height = |x: f32, z: f32| ground.height(f64::from(x), f64::from(z)) as f32;
    let mut draw = |motions: &[Motion]| -> (Rgba8, [f32; 2]) {
        instancer.update_tick(motions.iter().copied());
        let frustum = Frustum::from_view_proj(vp);
        let eye = EyeView::from_view_proj(vp, H as f32);
        instancer.build_frame(&FrameView::new(&frustum, 1.0, eye, blend, 1.0), height);
        let muzzle = instancer
            .anchor_world(gun.id.index(), "muzzle", 0, 1.0, height)
            .expect("the set v5 siege artillery has a muzzle anchor");
        let (px, _) = project_px(&vp, Vec3::from(muzzle), [W as f32, H as f32])
            .expect("the muzzle is in front of the camera");
        r.upload_units(&instancer);
        r.set_effects(&[]);
        (r.render_to_image().expect("render"), px)
    };
    let (up_img, up_px) = draw(&raised);
    let (level_img, level_px) = draw(&level);
    save("siege_artillery_raised.png", &up_img);
    save("siege_artillery_level.png", &level_img);
    println!("muzzle on screen: raised {up_px:?}, level {level_px:?}");

    for p in [up_px, level_px] {
        assert!(
            p[0] >= 0.0 && p[1] >= 0.0 && p[0] < W as f32 && p[1] < H as f32,
            "the muzzle {p:?} is on the screen"
        );
    }
    // Raised is higher on the screen, by a visible amount.
    assert!(
        level_px[1] - up_px[1] > MIN_RISE_PX,
        "the raised muzzle is at row {}, the level one at {}",
        up_px[1],
        level_px[1]
    );
    // The pictures differ around both muzzles: the barrel left the level place and is drawn where the
    // pitch put it.
    let at_up = changed_around(&up_img, &level_img, up_px, 6);
    let at_level = changed_around(&up_img, &level_img, level_px, 6);
    assert!(at_up >= 10, "{at_up} pixels changed at the raised muzzle");
    assert!(
        at_level >= 10,
        "{at_level} pixels changed at the level muzzle"
    );
}

/// The camera's zoom: as close as `damage_screenshot.rs` looks at a power plant.
const ZOOM: f64 = 0.13;
/// How far up the screen the muzzle must move, pixels (a 2.6 m rise at this zoom is well above it).
const MIN_RISE_PX: f32 = 8.0;
