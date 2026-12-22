//! GPU equivalence test for look hot-reload (WP1.17):
//! reloading a look through `look_reload::apply_to_renderer` produces the exact
//! same pixels as starting fresh with that look.

use sf_data::ao_look::AoLook;
use sf_data::bloom_look::BloomLook;
use sf_data::haze_look::HazeLook;
use sf_game::light_state::LightState;
use sf_game::look_reload::{Change, apply_to_renderer};
use sf_game::{Options, Preset};
use sf_render::glam::{Mat4, Vec3};
use sf_render::scene::{MeshKind, PlaceholderCamera, SceneObject};
use sf_render::{EffectInstance, GpuOptions, Renderer};

const SIZE: u32 = 128;

fn test_scene() -> (Vec<SceneObject>, Vec<EffectInstance>, Mat4, f32) {
    let dist = 14.0;
    let pitch = 25_f32.to_radians();
    let vp = PlaceholderCamera {
        eye: Vec3::new(0.0, pitch.sin(), pitch.cos()) * dist,
        target: Vec3::ZERO,
        fov_y_radians: 45_f32.to_radians(),
    }
    .view_proj(1.0);
    let objects = vec![
        SceneObject {
            mesh: MeshKind::Plane,
            transform: Mat4::from_scale(Vec3::new(4000.0, 1.0, 4000.0)),
            color: [0.2, 0.3, 0.1],
        },
        SceneObject {
            mesh: MeshKind::Cube,
            transform: Mat4::from_scale(Vec3::new(4.0, 3.0, 4.0)),
            color: [0.5, 0.45, 0.4],
        },
    ];
    let effects = vec![EffectInstance {
        position: [0.0, 4.0, 0.0],
        size_px: 14.0,
        color: [1.0, 0.7, 0.3, 0.0],
    }];
    (objects, effects, vp, dist)
}

fn make_renderer(haze: &HazeLook, bloom: &BloomLook, ao: &AoLook, light: &LightState) -> Renderer {
    let (objects, effects, vp, dist) = test_scene();
    let mut r = Renderer::headless(SIZE, SIZE, &GpuOptions::software()).unwrap();
    r.set_background([0, 0, 0]);
    r.set_msaa(4);
    r.set_scene(&objects);
    r.set_view_proj(vp);
    r.set_focus_distance(Some(dist));
    r.set_effects_with_tracers(&effects, effects.len());
    r.set_ao(Some(*ao)).unwrap();
    r.set_haze(Some(*haze)).unwrap();
    r.set_bloom(Some(*bloom)).unwrap();
    r.set_haze_light(light.haze_colours());
    r.set_bloom_light(light.bloom_light());
    r
}

#[test]
fn a_reloaded_look_draws_as_a_fresh_start_does() {
    let light = LightState::embedded(None).unwrap();
    let options = Options::parse(Preset::Game, std::iter::empty());

    let haze_x = HazeLook::embedded();
    let mut haze_y = haze_x;
    haze_y.near.start = 0.5;
    haze_y.near.reach = 1.0;
    haze_y.near.max = 0.8;
    haze_y.far.start = 0.5;
    haze_y.far.reach = 1.0;
    haze_y.far.max = 0.8;
    haze_y.sky_amount = 1.0;

    let bloom_x = BloomLook::embedded();
    let mut bloom_y = bloom_x;
    bloom_y.levels = 6;
    bloom_y.scatter = 0.95;
    bloom_y.karis_knee = 0.5;
    bloom_y.min_px = 1.0;
    bloom_y.shares.particles = 0.25;

    let ao_x = AoLook::embedded();
    let mut ao_y = ao_x;
    ao_y.radius_m = 2.8;
    ao_y.strength = 2.0;
    ao_y.bias_m = 0.01;
    ao_y.samples = 16;

    // Haze reload equivalence
    {
        let mut a = make_renderer(&haze_x, &bloom_x, &ao_x, &light);
        let img_before = a.render_to_image().unwrap();
        apply_to_renderer(&Change::Haze(haze_y), &mut a, &light, &options).unwrap();
        let img_reloaded = a.render_to_image().unwrap();
        drop(a);
        let mut b = make_renderer(&haze_y, &bloom_x, &ao_x, &light);
        let img_fresh_y = b.render_to_image().unwrap();
        assert_ne!(
            img_before, img_reloaded,
            "haze reload had no visible effect"
        );
        assert_eq!(img_reloaded, img_fresh_y, "haze mismatch");
    }

    // Bloom reload equivalence
    {
        let mut a = make_renderer(&haze_x, &bloom_x, &ao_x, &light);
        let img_before = a.render_to_image().unwrap();
        apply_to_renderer(&Change::Bloom(bloom_y), &mut a, &light, &options).unwrap();
        let img_reloaded = a.render_to_image().unwrap();
        drop(a);
        let mut b = make_renderer(&haze_x, &bloom_y, &ao_x, &light);
        let img_fresh_y = b.render_to_image().unwrap();
        assert_ne!(
            img_before, img_reloaded,
            "bloom reload had no visible effect"
        );
        assert_eq!(img_reloaded, img_fresh_y, "bloom mismatch");
    }

    // AO reload equivalence
    {
        let mut a = make_renderer(&haze_x, &bloom_x, &ao_x, &light);
        let img_before = a.render_to_image().unwrap();
        apply_to_renderer(&Change::Ao(ao_y), &mut a, &light, &options).unwrap();
        let img_reloaded = a.render_to_image().unwrap();
        drop(a);
        let mut b = make_renderer(&haze_x, &bloom_x, &ao_y, &light);
        let img_fresh_y = b.render_to_image().unwrap();
        assert_ne!(img_before, img_reloaded, "ao reload had no visible effect");
        assert_eq!(img_reloaded, img_fresh_y, "ao mismatch");
    }
}

/// A renderer with terrain, occlusion, haze and bloom, set up in the order of the game start before
/// WP0.114c (`samples_first` false: the looks and the terrain first, the sample count last) or in the order of
/// the game start now (the sample count first, the looks last). Prints the seconds the calls took.
fn start_renderer(samples_first: bool, light: &LightState) -> Renderer {
    use sf_render::camera::DVec2;
    let map_dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/test64");
    let map = sf_data::map::Map::load(&map_dir).expect("committed test map loads");
    let cfg = sf_render::CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        far_margin: 0.25,
        ..sf_render::CameraConfig::default()
    };
    let mut cam = sf_render::Camera::new(cfg, SIZE, SIZE);
    cam.set_zoom(0.0);
    cam.set_focus(DVec2::new(32.0, 40.0));
    let mut r = Renderer::headless(SIZE, SIZE, &GpuOptions::software()).unwrap();
    let started = std::time::Instant::now();
    let looks = |r: &mut Renderer| {
        r.set_ao(Some(AoLook::embedded())).unwrap();
        r.set_haze(Some(HazeLook::embedded())).unwrap();
        r.set_bloom(Some(BloomLook::embedded())).unwrap();
    };
    if samples_first {
        assert_eq!(r.set_msaa(4), 4, "the software adapter takes 4 samples");
        r.set_terrain(&map);
        looks(&mut r);
    } else {
        looks(&mut r);
        r.set_terrain(&map);
        assert_eq!(r.set_msaa(4), 4, "the software adapter takes 4 samples");
    }
    println!(
        "start setup, samples first = {samples_first}: {:.3} s",
        started.elapsed().as_secs_f64()
    );
    r.set_scene(&[]);
    r.set_view_proj(cam.view_proj());
    r.set_focus_distance(Some(cam.distance() as f32));
    r.set_haze_light(light.haze_colours());
    r.set_bloom_light(light.bloom_light());
    r
}

#[test]
fn the_sample_count_first_start_draws_the_picture_of_the_old_order() {
    let light = LightState::embedded(None).unwrap();
    let mut old = start_renderer(false, &light);
    let before = old.render_to_image().unwrap();
    assert!(old.ao_look().is_some() && old.haze_look().is_some() && old.bloom_look().is_some());
    drop(old);
    let mut new = start_renderer(true, &light);
    let after = new.render_to_image().unwrap();
    assert!(new.ao_look().is_some() && new.haze_look().is_some() && new.bloom_look().is_some());
    let first = before.pixel(0, 0);
    let flat = (0..SIZE).all(|y| (0..SIZE).all(|x| before.pixel(x, y) == first));
    assert!(!flat, "the picture shows the terrain, not one colour");
    assert_eq!(before, after, "the start order moved a pixel");
}

/// The order of the game start itself (`Runner::init`): the sample count before the terrain, the terrain
/// before the three looks, and the sample count set once. The pictures of the test above are equal either
/// way; this pins which order the game takes, because the order is what saves the pipelines built twice.
#[test]
fn the_game_start_sets_the_samples_first_and_the_looks_after_the_terrain() {
    let src = include_str!("../../src/runner.rs");
    let from = src
        .find("renderer.set_surface_look(surface);")
        .expect("the start sets the surface look");
    let to = from
        + src[from..]
            .find("renderer.watch_shader_file(")
            .expect("the start watches the shader");
    let start = &src[from..to];
    assert_eq!(
        start.matches("renderer.set_msaa(").count(),
        1,
        "the sample count is set once in the start"
    );
    let at = |needle: &str| {
        start
            .find(needle)
            .unwrap_or_else(|| panic!("the start has {needle}"))
    };
    let order = [
        at("renderer.set_msaa("),
        at("renderer.set_terrain(&self.map)"),
        at("renderer.set_ao("),
        at("renderer.set_haze("),
        at("renderer.set_bloom("),
    ];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
}
