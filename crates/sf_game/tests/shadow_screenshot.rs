//! The contact shadow in the first match (WP11.7a) through the real renderer on a software adapter:
//! the army at its rally point, at the default zoom (0.30), up close (0.12) and at the farthest zoom
//! (1.0, where the models are drawn 2.5 times larger with the icons faintly over them), each with the
//! shadows off (the picture of before) and on.
//!
//! Everything goes through the production functions the runner calls: the scripted `match` scenario,
//! `SimSnapshot::capture`, `runner::view_motion` (which gives every motion its shadow class from the
//! role's category), `Instancer::build_frame` with the blend and scales of `camera.ron`'s zoom bands,
//! and `Renderer::upload_units`. The checks look at pixels: the shadows only darken ground (no pixel
//! gets lighter), the model pixels are the same with and without them, and their number is one per
//! drawn unit, in the three classes. Set `SF_SAVE_SHOTS=<dir>` to write the images with their tick in
//! the name (`docs/screenshots/wp11.7a/`).
//!
//! Adapter rules as in `match_screenshot.rs`.

use std::path::PathBuf;
use std::sync::Arc;

use sf_data::map::Map;
use sf_data::shadow_look::ShadowLook;
use sf_data::units::UnitDefs;
use sf_game::looks::Looks;
use sf_game::population::Population;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_headless::scenario::Scenario;
use sf_render::camera::DVec2;
use sf_render::image::{self, Rgba8};
use sf_render::model::EyeView;
use sf_render::zoom::CameraSettings;
use sf_render::{
    Camera, FrameView, Frustum, GpuOptions, Ground, Instancer, ModelSet, Renderer, Style,
    TerrainGround,
};
use sf_sim::World;

const W: u32 = 960;
const H: u32 = 540;
const TICK: u64 = 2300;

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
    r.set_scene(&[]);
    r.set_terrain(map);
    r
}

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("shot directory");
        image::write_png(&dir.join(name), img).expect("save shot");
    }
}

struct Scene {
    map: Map,
    ground: Arc<TerrainGround>,
    world: World,
    looks: Looks,
    instancer: Instancer,
    settings: CameraSettings,
}

impl Scene {
    fn new() -> Scene {
        let scenario = Scenario::load(&assets().join("scenarios/match.ron")).unwrap();
        let world = scenario.build_world().unwrap();
        let map = Map::load(&assets().join("maps/m1")).unwrap();
        let ground = Arc::new(TerrainGround::new(&map));
        let defs = UnitDefs::embedded();
        let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
        let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
        let roster = Roster::build(&defs, &base, &icon_set(), &assets(), &models_ron, true)
            .expect("the roster builds");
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
        Scene {
            map,
            ground,
            world,
            looks,
            instancer,
            settings: CameraSettings::embedded(),
        }
    }

    /// The middle of the local player's group of units that move, and the one of them farthest from
    /// it (the harvester at the base), in gameplay cells.
    fn army_centre(&self) -> ((f64, f64), (f64, f64)) {
        let snap = sf_game::sim_snapshot::SimSnapshot::capture(&self.world);
        let mine: Vec<_> = snap
            .views()
            .iter()
            .enumerate()
            .filter(|&(i, v)| v.owner == sf_sim::PlayerId(0) && !snap.is_structure_at(i))
            .map(|(_, v)| v.pos.cell())
            .collect();
        assert!(!mine.is_empty(), "the army exists at tick {TICK}");
        // The group round the median unit, so a harvester far away does not pull the view off the army.
        let median = |mut v: Vec<i32>| {
            v.sort_unstable();
            v[v.len() / 2]
        };
        let (mx, my) = (
            median(mine.iter().map(|c| c.0).collect()),
            median(mine.iter().map(|c| c.1).collect()),
        );
        let near: Vec<_> = mine
            .iter()
            .filter(|c| (c.0 - mx).abs() <= 8 && (c.1 - my).abs() <= 8)
            .collect();
        let n = near.len() as f64;
        let centre = (
            near.iter().map(|c| f64::from(c.0)).sum::<f64>() / n,
            near.iter().map(|c| f64::from(c.1)).sum::<f64>() / n,
        );
        let lone = mine
            .iter()
            .max_by_key(|c| (c.0 - mx).abs().max((c.1 - my).abs()))
            .map(|c| (f64::from(c.0), f64::from(c.1)))
            .unwrap();
        (centre, lone)
    }

    fn run_to(&mut self, tick: u64) {
        while self.world.tick().0 < tick {
            self.world.step();
        }
    }

    /// A camera as the game builds it (`camera.ron`) at `zoom`, looking at the gameplay cell `focus`.
    fn camera(&self, zoom: f64, focus: (f64, f64)) -> Camera {
        let size = DVec2::new(f64::from(self.map.width()), f64::from(self.map.height()));
        let mut c = Camera::new(self.settings.camera_config(size), W, H);
        c.set_ground(self.ground.clone());
        c.set_zoom(zoom);
        c.set_focus(DVec2::new(focus.0 * 4.0, focus.1 * 4.0));
        c
    }

    /// One frame as the runner builds it: the blend and the model scales of the zoom bands, the units
    /// of the snapshot as `view_motion` makes them, shadows on or off.
    fn shoot(&mut self, r: &mut Renderer, cam: &Camera, shadows: bool) -> Rgba8 {
        let snap = sf_game::sim_snapshot::SimSnapshot::capture(&self.world);
        let motions: Vec<_> = (0..snap.views().len())
            .map(|i| sf_game::runner::view_motion(&self.looks, &snap, i))
            .collect();
        self.instancer.update_tick(motions);
        let look = ShadowLook {
            enabled: shadows,
            ..ShadowLook::embedded()
        };
        self.instancer.set_shadow_look(look);
        let zoom = cam.zoom() as f32;
        let bands = &self.settings.zoom;
        let vp = cam.view_proj();
        r.set_view_proj(vp);
        let frustum = Frustum::from_view_proj(vp);
        let eye = EyeView::from_view_proj(vp, H as f32);
        let ground = &self.ground;
        self.instancer.build_frame(
            &FrameView::new(&frustum, 0.0, eye, bands.blend(zoom), 1.0)
                .with_model_scale(bands.model_scale(zoom))
                .with_structure_scale(bands.structure_scale(zoom)),
            |x, z| ground.height(f64::from(x), f64::from(z)) as f32,
        );
        r.upload_units(&self.instancer);
        r.render_to_image().expect("render")
    }
}

/// `(pixels that differ, pixels that got lighter, the largest channel step)`.
fn compare(on: &Rgba8, off: &Rgba8) -> (usize, usize, u8) {
    let (mut differ, mut lighter, mut max) = (0, 0, 0u8);
    for y in 0..on.height {
        for x in 0..on.width {
            let (a, b) = (on.pixel(x, y), off.pixel(x, y));
            if a != b {
                differ += 1;
                if (0..3).any(|k| a[k] > b[k]) {
                    lighter += 1;
                }
                max = max.max((0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap());
            }
        }
    }
    (differ, lighter, max)
}

#[test]
fn the_army_at_the_rally_point_stands_on_its_shadows_at_three_zooms() {
    let mut scene = Scene::new();
    let mut r = renderer(&scene.map);
    scene.run_to(TICK);
    let mut shadows_at = Vec::new();
    // Where the local player's army stands (the middle of its mobile units, gameplay cells).
    let (focus, lone) = scene.army_centre();
    println!("army centre at cell {focus:?}, the unit apart from it at {lone:?}");
    for (name, zoom, focus) in [
        ("default_0.30", 0.30, focus),
        ("close_0.12", 0.12, focus),
        ("farthest_1.00", 1.0, focus),
        // The unit apart from the group (a vehicle at the base), close up and at the default zoom.
        ("lone_unit_close_0.12", 0.12, lone),
        ("lone_unit_default_0.30", 0.30, lone),
    ] {
        let cam = scene.camera(zoom, focus);
        let off = scene.shoot(&mut r, &cam, false);
        assert_eq!(r.draw_stats().shadow_draw_calls, 0);
        let off_calls = r.draw_stats().total_draw_calls();
        let on = scene.shoot(&mut r, &cam, true);
        let stats = r.draw_stats();
        save(&format!("m1_t{TICK:05}_{name}_before.png"), &off);
        save(&format!("m1_t{TICK:05}_{name}_after.png"), &on);
        let (differ, lighter, max) = compare(&on, &off);
        println!(
            "{name}: {} shadows in {} call, {differ} pixels differ, {lighter} lighter, max step {max}",
            stats.shadow_instances, stats.shadow_draw_calls
        );
        assert!(stats.shadow_instances > 0, "{name}: no unit in view");
        assert_eq!(stats.shadow_draw_calls, 1, "{name}");
        assert_eq!(stats.total_draw_calls(), off_calls + 1, "{name}");
        // The exact number of shadows of this deterministic scene (units in view, no structure), measured
        // and pinned: too few shadows would not pass.
        let want = match name {
            "farthest_1.00" => 15,
            _ => 9,
        };
        assert_eq!(stats.shadow_instances, want, "{name}");
        if name == "farthest_1.00" {
            // Everything is in view: one shadow per unit that is not a structure, and of its class.
            let snap = sf_game::sim_snapshot::SimSnapshot::capture(&scene.world);
            let (mut infantry, mut vehicle) = (0, 0);
            for i in 0..snap.views().len() {
                if snap.is_structure_at(i) {
                    continue;
                }
                match sf_game::runner::view_motion(&scene.looks, &snap, i).shadow_class() {
                    sf_render::ShadowClass::Infantry => infantry += 1,
                    sf_render::ShadowClass::Vehicle => vehicle += 1,
                    other => panic!("a class the scenario should not have: {other:?}"),
                }
            }
            let look = ShadowLook::embedded();
            let count = |opacity: f32| {
                scene
                    .instancer
                    .shadow_instances()
                    .iter()
                    .filter(|s| s.centre[3] == opacity * scene.settings.zoom.blend(1.0).model())
                    .count()
            };
            assert!(infantry > 0 && vehicle > 0, "{infantry} {vehicle}");
            assert_eq!(count(look.infantry.opacity), infantry, "infantry shadows");
            assert_eq!(count(look.vehicle.opacity), vehicle, "vehicle shadows");
            assert_eq!(infantry + vehicle, 15);
        }
        // At the farthest zoom a unit is a few pixels, so its shadow is too (measured: tens of pixels).
        let least = if zoom < 0.5 { 200 } else { 10 };
        assert!(
            differ > least,
            "{name}: the shadows are nearly invisible ({differ} px)"
        );
        assert_eq!(lighter, 0, "{name}: a shadow lightened a pixel");
        shadows_at.push(stats.shadow_instances);
    }
    println!("{shadows_at:?} shadows per picture");
}
