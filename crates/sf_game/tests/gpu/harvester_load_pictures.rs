//! The ore in the bins of the harvesters (`docs/rules/vehicle_look.md`, "The load of the harvester") in the picture:
//! both factions' models, as the roster loads them, on a field of ore. The first test is the check: with less ore in
//! the bins less of the picture is ore, and an empty bin shows none. The second, run by hand with
//! `SF_SAVE_SHOTS=<dir>`, writes the pictures of `docs/screenshots/wp11.12h/` with the light, grade and tiles of a match.
//!
//! Adapter rules as in `faction_models_screenshot.rs`.

use std::path::PathBuf;
use std::sync::Arc;

use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};
use sf_data::units::UnitDefs;
use sf_game::light_state::LightState;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_game::sandbox::{MERIDIAN, VEYRAN};
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::image::{self, Rgba8};
use sf_render::model::EyeView;
use sf_render::{
    Blend, Camera, CameraConfig, FrameView, Frustum, GpuOptions, Ground, Instancer, ModelSet,
    Motion, Renderer, Style, TerrainGround, UnitId,
};
use sf_sim::Kind;

const CELLS: u32 = 48;
/// The ids of `terrain_types.ron`.
const GRASS: u8 = 0;
const ORE: u8 = 4;
/// How full the harvesters of a row are, from left to right.
const FILLS: [f32; 4] = [0.0, 0.25, 0.5, 1.0];

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// A flat map: a round field of ore in the middle, grass round it.
fn field() -> Map {
    let side = CELLS * 4;
    let ids = (0..CELLS * CELLS)
        .map(|i| {
            let d = |v: u32| (v as i32 - CELLS as i32 / 2).pow(2);
            if d(i % CELLS) + d(i / CELLS) <= 81 {
                ORE
            } else {
                GRASS
            }
        })
        .collect();
    Map::from_parts(
        side,
        side,
        64.0,
        vec!["grass".into()],
        vec![0; ((side + 1) * (side + 1)) as usize],
        vec![0; (side * side) as usize],
    )
    .expect("map")
    .with_terrain(
        TerrainLayer::new(CELLS, CELLS, ids).expect("layer"),
        &TerrainTypes::embedded(),
    )
    .expect("terrain")
}

struct Scene {
    map: Map,
    ground: Arc<TerrainGround>,
    instancer: Instancer,
}

impl Scene {
    /// A row of four harvesters per faction, slots 0 to 3 and 4 to 7, side by side on the ore. They face `facing`.
    fn new(facing: Facing) -> Scene {
        let map = field();
        let ground = Arc::new(TerrainGround::new(&map));
        let defs = UnitDefs::embedded();
        let icons = sf_render::IconAtlas::load(&assets().join("icons"));
        let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
        let base = Style::embedded().scaled(3.0);
        let roster = Roster::build(&defs, &base, &icons, &assets(), &models_ron, true).unwrap();
        let placeholders = roster.style(&base);
        let pack = roster.pack().expect("the roles use glTF models");
        let style = pack.style_after(&placeholders).unwrap();
        let set = ModelSet::from_style(&placeholders)
            .concat(&pack.set)
            .unwrap();
        let mut instancer = Instancer::new(placeholders, (map.width() as f32, map.height() as f32));
        instancer.set_style_and_models(style, set);
        instancer.set_height_range(ground.min_height() as f32, ground.max_height() as f32);
        let kind = Kind(defs.kind_of("harvester").unwrap());
        instancer.update_tick((0..8u32).map(|slot| {
            let owner = if slot < 4 { MERIDIAN } else { VEYRAN };
            let shape = roster
                .shape_for(kind, sf_game::roster::faction_of_owner(owner))
                .expect("a harvester has a model");
            let at = Vec2::from_ints(39 + 6 * (slot % 4) as i32, if slot < 4 { 45 } else { 51 })
                .div_int(2);
            Motion::from_fixed(shape, owner, at, at, facing, facing)
                .with_id(UnitId::from_parts(slot, 0))
        }));
        Scene {
            map,
            ground,
            instancer,
        }
    }

    fn renderer(&self, w: u32, h: u32) -> Renderer {
        let mut r = Renderer::headless(w, h, &GpuOptions::software())
            .or_else(|software_err| {
                if std::env::var_os("CI").is_some() {
                    return Err(software_err);
                }
                Renderer::headless(w, h, &GpuOptions::test_hardware())
            })
            .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
        println!("adapter: {}", r.adapter_summary());
        r.set_scene(&[]);
        r
    }

    /// One frame; `focus` in metres from the middle of the map.
    fn shoot(
        &mut self,
        r: &mut Renderer,
        size: (u32, u32),
        zoom: f64,
        focus: (f64, f64),
        loads: impl IntoIterator<Item = (u32, f32)>,
    ) -> Rgba8 {
        let cfg = CameraConfig {
            map_size: DVec2::new(f64::from(self.map.width()), f64::from(self.map.height())),
            ..CameraConfig::default()
        };
        let mut c = Camera::new(cfg, size.0, size.1);
        c.set_ground(self.ground.clone());
        c.set_zoom(zoom);
        let mid = f64::from(CELLS) * 2.0;
        c.set_focus(DVec2::new(mid + focus.0, mid + focus.1));
        let vp = c.view_proj();
        r.set_view_proj(vp);
        let frustum = Frustum::from_view_proj(vp);
        let eye = EyeView::from_view_proj(vp, size.1 as f32);
        let ground = &self.ground;
        self.instancer.set_loads(loads);
        self.instancer.build_frame(
            &FrameView::new(&frustum, 0.0, eye, Blend::MODELS, 1.0),
            |x, z| ground.height(f64::from(x), f64::from(z)) as f32,
        );
        r.upload_units(&self.instancer);
        r.render_to_image().expect("render")
    }
}

/// How many pixels differ by more than 40 steps (summed over the channels), and the mean colour they have in `a`.
fn changed(a: &Rgba8, b: &Rgba8) -> (usize, [f64; 3]) {
    let (mut n, mut sum) = (0_usize, [0.0; 3]);
    for y in 0..a.height {
        for x in 0..a.width {
            let (p, q) = (a.pixel(x, y), b.pixel(x, y));
            let d: i32 = (0..3)
                .map(|k| (i32::from(p[k]) - i32::from(q[k])).abs())
                .sum();
            if d > 40 {
                n += 1;
                for k in 0..3 {
                    sum[k] += f64::from(p[k]);
                }
            }
        }
    }
    (n, sum.map(|s| s / n.max(1) as f64))
}

/// The bins fill: the same eight harvesters in the same frame with empty bins, a quarter, half and full, at the start
/// zoom. Every step shows clearly more ore than the one before (the picture against the empty bins), and what shows
/// is orange: red over green over blue.
#[test]
fn the_ore_in_the_bins_grows_with_the_load() {
    let mut scene = Scene::new(Facing::PLUS_X);
    let size = (960, 540);
    let mut r = scene.renderer(size.0, size.1);
    r.set_terrain(&scene.map);
    let shots = FILLS.map(|f| scene.shoot(&mut r, size, 0.3, (0.0, 0.0), (0..8).map(|s| (s, f))));
    let mut last = 0;
    for (f, img) in FILLS.iter().zip(&shots).skip(1) {
        let (n, c) = changed(img, &shots[0]);
        println!("load {f}: {n} pixels, mean {c:?}");
        assert!(
            n as f64 > 1.2 * last as f64 && n > 200,
            "load {f}: {n} pixels, {last} with less"
        );
        assert!(c[0] > c[1] && c[1] > c[2], "load {f}: {c:?} is not orange");
        last = n;
    }
}

/// Writes the pictures: the four loads of both factions and the bare field, at the start zoom and close by, by day
/// and at dusk, as a match draws them.
#[test]
#[ignore = "writes the pictures of the PR, run by hand with SF_SAVE_SHOTS"]
fn pictures_of_the_load_and_the_ore() {
    let dir = PathBuf::from(std::env::var_os("SF_SAVE_SHOTS").expect("SF_SAVE_SHOTS"));
    std::fs::create_dir_all(&dir).unwrap();
    let size = (1600, 900);
    let looks = sf_render::terrain_look::TerrainLooks::embedded();
    for light in ["day", "dusk"] {
        for (view, facing) in [("side", Facing::PLUS_X), ("rear", Facing::PLUS_Y)] {
            let mut scene = Scene::new(facing);
            let mut r = scene.renderer(size.0, size.1);
            let splat = looks.splat().expect("splat");
            let set = sf_render::terrain_splat::SplatSet::load(&assets(), &splat.manifest);
            r.set_terrain_splat(Some(set.expect("the splat tiles")));
            r.set_terrain(&scene.map);
            let mut l = LightState::embedded(None).unwrap();
            assert!(l.follow(light) || l.name() == light);
            let mut grade = sf_game::grade_state::GradeState::embedded();
            grade.choose(l.grade_name());
            r.set_grade(*grade.params());
            r.set_lighting(l.lighting());
            r.set_sun_shadow(Some(l.sun_shadow()));
            r.set_ao(Some(sf_data::ao_look::AoLook::embedded()))
                .expect("the occlusion");
            let loads = || (0..8u32).map(|s| (s, FILLS[s as usize % 4]));
            for zoom in [0.3, 0.1] {
                // Close by only a part of the rows fits: the ends one after the other.
                let spots: &[(f64, f64)] = match zoom {
                    0.3 => &[(0.0, 0.0)],
                    _ => &[(-12.0, 0.0), (12.0, 0.0)],
                };
                for (i, &at) in spots.iter().enumerate() {
                    let img = scene.shoot(&mut r, size, zoom, at, loads());
                    let name = format!("load_{light}_{view}_z{zoom}_{i}.png");
                    image::write_png(&dir.join(name), &img).unwrap();
                }
                if view == "side" {
                    let img = scene.shoot(&mut r, size, zoom, (0.0, 28.0), loads());
                    let name = format!("ground_{light}_z{zoom}.png");
                    image::write_png(&dir.join(name), &img).unwrap();
                }
            }
        }
    }
}
